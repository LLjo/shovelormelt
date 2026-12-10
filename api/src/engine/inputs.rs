//! What the planner starts from: the forecast hours after now, the pack on the ground now,
//! and the hourly weather the simulation runs on.

use std::iter;

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, NaiveTime, Timelike, Utc};

use super::plan::{self, Plan};
use super::HORIZON_HOURS;
use crate::snowpack::{HourWeather, Layer, Pack, DEFAULT_WIND_MS, SWE_PER_SNOWFALL_CM};
use crate::weather::{Forecast, Hour};

/// A forecast, ready to plan on.
pub(super) struct Inputs<'a> {
    pub offset: FixedOffset,
    pub now_local: NaiveDateTime,
    /// The latest reported snow depth at or before the current hour.
    pub observed_depth: Option<f64>,
    /// When the user shovelled, in local time, as given.
    pub shoveled_at: Option<NaiveDateTime>,
    /// Snowfall in the hours after the user's pass, up to the current hour.
    pub snowfall_since_shoveled_cm: Option<f64>,
    pub current_snow_cm: f64,
    pub new_snow_next_24h_cm: f64,
    /// Forecast hours after the current hour.
    pub future: Vec<&'a Hour>,
    /// The pack now.
    pub init: Pack,
    /// One entry per hour of `future`.
    pub weather: Vec<HourWeather>,
    /// Local time of each state: state 0 is the current hour, state k the end of `future[k - 1]`.
    pub times: Vec<NaiveDateTime>,
    /// Hours of `future` within [`HORIZON_HOURS`]: shovel passes are planned at states
    /// `0..=window`.
    pub window: usize,
}

impl<'a> Inputs<'a> {
    /// The forecast as of `now`, the snow cleared at `shoveled_at` if given.
    pub fn new(
        forecast: &'a Forecast,
        now: DateTime<Utc>,
        shoveled_at: Option<DateTime<Utc>>,
    ) -> Inputs<'a> {
        let (offset, now_local, start) = local_start(forecast, now);
        let observed_depth = forecast
            .hours
            .iter()
            .rev()
            .filter(|h| h.time <= start)
            .find_map(|h| h.snow_depth_cm);
        let reported_cm = observed_depth.unwrap_or(0.0).max(0.0);
        let shoveled_at = shoveled_at.map(|t| t.with_timezone(&offset).naive_local());
        let SpunUp { init, pass } = spin_up(
            forecast,
            start,
            reported_cm,
            shoveled_at.map(|t| hour_of(t).min(start)),
        );
        let current_snow_cm = match pass {
            Some(_) => init.depth_cm(),
            None => reported_cm,
        };
        let snowfall_since_shoveled_cm = pass.map(|pass| {
            forecast
                .hours
                .iter()
                .filter(|h| h.time > pass && h.time <= start)
                // Folding from +0.0: an empty sum of f64 is -0.0.
                .fold(0.0, |sum, h| sum + h.snowfall_cm.max(0.0))
        });
        let future: Vec<&Hour> = forecast.hours.iter().filter(|h| h.time > start).collect();
        let new_snow_next_24h_cm = future
            .iter()
            .filter(|h| h.time <= start + Duration::hours(24))
            .map(|h| h.snowfall_cm.max(0.0))
            .sum();
        let window = future
            .iter()
            .take_while(|h| h.time <= start + Duration::hours(HORIZON_HOURS))
            .count();
        Inputs {
            offset,
            now_local,
            observed_depth,
            shoveled_at,
            snowfall_since_shoveled_cm,
            current_snow_cm,
            new_snow_next_24h_cm,
            init,
            weather: future.iter().map(|h| hour_weather(h)).collect(),
            times: iter::once(start)
                .chain(future.iter().map(|h| h.time))
                .collect(),
            window,
            future,
        }
    }
}

/// The forecast's offset, `now` in local time, and the start of the current local hour.
pub(super) fn local_start(
    forecast: &Forecast,
    now: DateTime<Utc>,
) -> (FixedOffset, NaiveDateTime, NaiveDateTime) {
    let offset = FixedOffset::east_opt(forecast.utc_offset_seconds)
        .unwrap_or_else(|| FixedOffset::east_opt(0).expect("zero offset is valid"));
    let now_local = now.with_timezone(&offset).naive_local();
    (offset, now_local, hour_of(now_local))
}

/// The start of the hour `t` falls in.
fn hour_of(t: NaiveDateTime) -> NaiveDateTime {
    t.date()
        .and_time(NaiveTime::from_hms_opt(t.hour(), 0, 0).expect("valid hour"))
}

/// The simulation's input for one forecast hour.
fn hour_weather(h: &Hour) -> HourWeather {
    HourWeather {
        temperature_c: h.temperature_c,
        snowfall_kg_m2: h.snowfall_cm.max(0.0) * SWE_PER_SNOWFALL_CM,
        rain_mm: h.rain_mm.max(0.0),
        shortwave_wm2: h.shortwave_radiation_wm2.max(0.0),
        wind_ms: h
            .wind_speed_kmh
            .map_or(DEFAULT_WIND_MS, |v| v.max(0.0) / 3.6),
    }
}

/// The pack at `start`, and the hour of the user's pass if there was one.
struct SpunUp {
    init: Pack,
    pass: Option<NaiveDateTime>,
}

/// The pack at `start`. The depth reported at midnight at the start of yesterday (or at the
/// forecast's first hour after it) becomes settled snow, carried through the past hours'
/// weather, so recent thaws and freezes show.
///
/// With a user's pass at the hour `shoveled`, the simulation starts there if that is earlier,
/// and clears the pack at that hour the way a planned pass does ([`plan::replay`]): what lies
/// now is what fell, melted and froze since. The depth reported now still counts the snow that
/// was shovelled away, so the pack is not matched to it. A pass before the forecast's first
/// hour clears at that hour.
///
/// Without one, the pack is matched to `current_cm`, the depth reported now. Depth the past
/// hours do not explain is settled snow underneath; scaling a thin pack up instead would turn
/// a film of glaze into 10 cm of ice.
fn spin_up(
    forecast: &Forecast,
    start: NaiveDateTime,
    current_cm: f64,
    shoveled: Option<NaiveDateTime>,
) -> SpunUp {
    let yesterday = start.date() - Duration::days(1);
    let from = yesterday
        .and_time(NaiveTime::MIN)
        .min(shoveled.unwrap_or(NaiveDateTime::MAX));
    let past: Vec<&Hour> = forecast
        .hours
        .iter()
        .filter(|h| h.time >= from && h.time <= start)
        .collect();
    let mut pack = Pack::EMPTY;
    if let Some(first) = past.first() {
        pack.scale_to_depth(first.snow_depth_cm.unwrap_or(0.0).max(0.0));
    }
    let weather: Vec<HourWeather> = past.iter().skip(1).map(|h| hour_weather(h)).collect();
    let Some(at) = shoveled else {
        let (_, mut pack) = plan::replay(&pack, &weather, &Plan::NONE);
        let missing = current_cm - pack.depth_cm();
        if missing > 0.0 {
            pack.put_under(Layer::old_snow(missing));
        } else {
            pack.scale_to_depth(current_cm);
        }
        return SpunUp {
            init: pack,
            pass: None,
        };
    };
    // State k is the pack at `past[k].time`.
    let k = past.iter().rposition(|h| h.time <= at).unwrap_or(0);
    let (_, init) = plan::replay(&pack, &weather, &Plan::of(&[k]));
    SpunUp {
        init,
        pass: Some(past.get(k).map_or(start, |h| h.time)),
    }
}

/// Flags, per state, whether a daily `clear_by` time falls between it and the next state.
pub(super) fn deadlines(times: &[NaiveDateTime], clear_by: Option<NaiveTime>) -> Vec<bool> {
    let mut flags = vec![false; times.len()];
    let Some(clear_by) = clear_by else {
        return flags;
    };
    for (k, pair) in times.windows(2).enumerate() {
        let mut due = pair[0].date().and_time(clear_by);
        if due < pair[0] {
            due += Duration::days(1);
        }
        flags[k] = due < pair[1];
    }
    flags
}
