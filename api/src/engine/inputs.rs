//! What the planner starts from: the forecast hours after now, the pack on the ground now,
//! and the hourly weather the simulation runs on.

use std::iter;

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, NaiveTime, Timelike, Utc};

use super::HORIZON_HOURS;
use crate::snowpack::{HourWeather, Layer, Pack, DEFAULT_WIND_MS, SWE_PER_SNOWFALL_CM};
use crate::weather::{Forecast, Hour};

/// A forecast, ready to plan on.
pub(super) struct Inputs<'a> {
    pub offset: FixedOffset,
    pub now_local: NaiveDateTime,
    /// The latest reported snow depth at or before the current hour.
    pub observed_depth: Option<f64>,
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
    pub fn new(forecast: &'a Forecast, now: DateTime<Utc>) -> Inputs<'a> {
        let (offset, now_local, start) = local_start(forecast, now);
        let observed_depth = forecast
            .hours
            .iter()
            .rev()
            .filter(|h| h.time <= start)
            .find_map(|h| h.snow_depth_cm);
        let current_snow_cm = observed_depth.unwrap_or(0.0).max(0.0);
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
            current_snow_cm,
            new_snow_next_24h_cm,
            init: spin_up(forecast, start, current_snow_cm),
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
    let start = now_local
        .date()
        .and_time(NaiveTime::from_hms_opt(now_local.hour(), 0, 0).expect("valid hour"));
    (offset, now_local, start)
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

/// The pack at `start`: the depth reported at the forecast's first hour as settled snow,
/// carried through the past hours' weather (so recent thaws and freezes show), then matched to
/// `current_cm`, the depth reported now. Depth the past hours do not explain is settled snow
/// underneath; scaling a thin pack up instead would turn a film of glaze into 10 cm of ice.
fn spin_up(forecast: &Forecast, start: NaiveDateTime, current_cm: f64) -> Pack {
    let mut past = forecast.hours.iter().take_while(|h| h.time <= start);
    let mut pack = Pack::EMPTY;
    if let Some(first) = past.next() {
        pack.scale_to_depth(first.snow_depth_cm.unwrap_or(0.0).max(0.0));
    }
    for h in past {
        pack.step(&hour_weather(h));
    }
    let missing = current_cm - pack.depth_cm();
    if missing > 0.0 {
        pack.put_under(Layer::old_snow(missing));
    } else {
        pack.scale_to_depth(current_cm);
    }
    pack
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
