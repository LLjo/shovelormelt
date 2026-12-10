//! Melt engine: turns an hourly forecast into a "shovel or let it melt" verdict.
//!
//! Pure: no network, no clock. The caller injects `now`. The model and its constants
//! are explained in `docs/engine.md`.

pub mod melt;
mod reason;
#[cfg(test)]
mod tests;

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, NaiveTime, Timelike, Utc};
use serde::Serialize;

use crate::weather::{Forecast, Hour};
use melt::{melt_potential, MeltPotential};

/// Snow shallower than this needs no shovelling.
pub const CLEAR_DEPTH_CM: f64 = 1.0;
/// How far ahead a melt still counts as "soon".
pub const HORIZON_HOURS: i64 = 48;
/// "Tonight" ends at this local hour the next morning...
pub const MORNING_HOUR: u32 = 9;
/// ...but never sooner than this many hours from now.
pub const TONIGHT_MIN_HOURS: i64 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictKind {
    /// Snow stays at or above the threshold somewhere at the end of the horizon.
    Shovel,
    /// Snow drops below the threshold for good by tomorrow morning.
    MeltTonight,
    /// Snow drops below the threshold for good within the horizon.
    MeltSoon,
    /// Snow stays below the threshold for the whole horizon.
    NoSnow,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub verdict: VerdictKind,
    /// First hour from which the projected depth stays below [`CLEAR_DEPTH_CM`]
    /// for the rest of the horizon.
    pub melt_by: Option<DateTime<FixedOffset>>,
    /// 0..=1.
    pub confidence: f64,
    pub current_snow_cm: f64,
    pub new_snow_next_24h_cm: f64,
    pub reason: String,
    /// Every forecast hour after `now`, through the end of the forecast.
    pub hourly_projection: Vec<ProjectedHour>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectedHour {
    pub time: DateTime<FixedOffset>,
    pub temperature_c: f64,
    pub snowfall_cm: f64,
    pub rain_mm: f64,
    /// Snow actually melted during the hour (never more than there was).
    pub melt_cm: f64,
    /// Projected depth at the end of the hour.
    pub snow_depth_cm: f64,
}

/// Why a forecast cannot back a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unusable {
    /// A value is NaN or infinite.
    NonFinite,
    /// No forecast hour lies after the current hour.
    NoFutureHours,
}

/// Checks that `forecast` can back a verdict as of `now`. [`assess`] trusts its input and
/// answers confidently even for a forecast that fails this check.
pub fn check_usable(forecast: &Forecast, now: DateTime<Utc>) -> Result<(), Unusable> {
    let finite = |h: &Hour| {
        [
            Some(h.temperature_c),
            Some(h.precipitation_mm),
            Some(h.rain_mm),
            Some(h.snowfall_cm),
            h.snow_depth_cm,
            Some(h.shortwave_radiation_wm2),
            h.wind_speed_kmh,
            h.dew_point_c,
        ]
        .into_iter()
        .flatten()
        .all(f64::is_finite)
    };
    if !forecast.hours.iter().all(finite) {
        return Err(Unusable::NonFinite);
    }
    let (_, _, start) = local_start(forecast, now);
    if !forecast.hours.iter().any(|h| h.time > start) {
        return Err(Unusable::NoFutureHours);
    }
    Ok(())
}

/// The forecast's offset, `now` in local time, and the start of the current local hour.
fn local_start(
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

/// Assesses whether the snow at the forecast's location needs shovelling, as of `now`.
pub fn assess(forecast: &Forecast, now: DateTime<Utc>) -> Verdict {
    let (offset, now_local, start) = local_start(forecast, now);
    let local = |t: NaiveDateTime| {
        t.and_local_timezone(offset)
            .single()
            .expect("fixed offsets are unambiguous")
    };
    let horizon_end = start + Duration::hours(HORIZON_HOURS);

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

    let mut depth = current_snow_cm;
    let mut hourly_projection = Vec::with_capacity(future.len());
    let mut potentials = Vec::with_capacity(future.len());
    for hour in &future {
        let potential = melt_potential(hour);
        let with_new_snow = depth + hour.snowfall_cm.max(0.0);
        let melt_cm = potential.total().min(with_new_snow);
        depth = with_new_snow - melt_cm;
        potentials.push(potential);
        hourly_projection.push(ProjectedHour {
            time: local(hour.time),
            temperature_c: hour.temperature_c,
            snowfall_cm: hour.snowfall_cm,
            rain_mm: hour.rain_mm,
            melt_cm,
            snow_depth_cm: depth,
        });
    }

    // Decide over the horizon only; the projection beyond it is informational.
    let in_horizon = future.iter().take_while(|h| h.time <= horizon_end).count();
    let horizon = &hourly_projection[..in_horizon];
    let horizon_potential = &potentials[..in_horizon];
    let peak_cm = horizon
        .iter()
        .map(|p| p.snow_depth_cm)
        .fold(current_snow_cm, f64::max);

    let (kind, melt_by, confidence, reason) = 'decide: {
        // Index of the first hour after the last one at or above the threshold.
        let clear_from = match horizon
            .iter()
            .rposition(|p| p.snow_depth_cm >= CLEAR_DEPTH_CM)
        {
            Some(last_deep) => last_deep + 1,
            None if current_snow_cm >= CLEAR_DEPTH_CM => 0,
            None => {
                let kind = VerdictKind::NoSnow;
                break 'decide (
                    kind,
                    None,
                    confidence(kind, peak_cm, 0.0, in_horizon, observed_depth),
                    reason::no_snow(current_snow_cm, peak_cm),
                );
            }
        };

        let snowfall_cm: f64 = horizon.iter().map(|p| p.snowfall_cm.max(0.0)).sum();
        let supply = MeltPotential::sum(horizon_potential);
        // Above 1, the weather could melt everything on the ground plus everything that falls.
        let melt_ratio = supply.total() / (current_snow_cm + snowfall_cm).max(CLEAR_DEPTH_CM);

        let Some(clear) = horizon.get(clear_from) else {
            let kind = VerdictKind::Shovel;
            let facts = reason::ShovelFacts {
                current_cm: current_snow_cm,
                new_snow_cm: new_snow_next_24h_cm,
                peak_cm,
                max_temp_c: max_temperature(horizon),
                left_cm: horizon.last().map_or(current_snow_cm, |p| p.snow_depth_cm),
                hours_seen: in_horizon,
            };
            break 'decide (
                kind,
                None,
                confidence(kind, peak_cm, melt_ratio, in_horizon, observed_depth),
                reason::shovel(&facts),
            );
        };

        let melt_by = clear.time;
        let next_morning = {
            let today = start.date().and_time(
                NaiveTime::from_hms_opt(MORNING_HOUR, 0, 0).expect("MORNING_HOUR is an hour"),
            );
            if today > now_local {
                today
            } else {
                today + Duration::days(1)
            }
        };
        let tonight_ends = next_morning.max(now_local + Duration::hours(TONIGHT_MIN_HOURS));
        let kind = if melt_by.naive_local() <= tonight_ends {
            VerdictKind::MeltTonight
        } else {
            VerdictKind::MeltSoon
        };
        let until_clear = &horizon[..=clear_from];
        let facts = reason::MeltFacts {
            current_cm: current_snow_cm,
            new_snow_cm: new_snow_next_24h_cm,
            melt_by,
            drivers: MeltPotential::sum(&horizon_potential[..=clear_from]),
            max_temp_c: max_temperature(until_clear),
            rain_mm: until_clear.iter().map(|p| p.rain_mm).sum(),
        };
        (
            kind,
            Some(melt_by),
            confidence(kind, peak_cm, melt_ratio, clear_from + 1, observed_depth)
                * lead_time_factor(clear_from + 1),
            reason::melt(&facts),
        )
    };

    Verdict {
        verdict: kind,
        melt_by,
        confidence,
        current_snow_cm,
        new_snow_next_24h_cm,
        reason,
        hourly_projection,
    }
}

fn max_temperature(hours: &[ProjectedHour]) -> f64 {
    hours
        .iter()
        .map(|p| p.temperature_c)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Confidence before lead time: how decisive the projection is, and how much data backs it.
fn confidence(
    kind: VerdictKind,
    peak_cm: f64,
    melt_ratio: f64,
    hours_used: usize,
    observed_depth: Option<f64>,
) -> f64 {
    let decisiveness = match kind {
        // Even a trace close to the threshold makes "no snow" less certain.
        VerdictKind::NoSnow => 0.95 - 0.35 * (peak_cm / CLEAR_DEPTH_CM).clamp(0.0, 1.0),
        // Twice the melt needed is a comfortable margin.
        VerdictKind::MeltTonight | VerdictKind::MeltSoon => {
            0.55 + 0.4 * (melt_ratio - 1.0).clamp(0.0, 1.0)
        }
        // No melt at all is a sure shovel; nearly enough melt is a coin flip.
        VerdictKind::Shovel => 0.55 + 0.4 * (1.0 - melt_ratio).clamp(0.0, 1.0),
    };
    // A shovel or no-snow verdict rests on the whole horizon; a short forecast weakens it.
    let coverage = match kind {
        VerdictKind::Shovel | VerdictKind::NoSnow => {
            0.5 + 0.5 * (hours_used as f64 / HORIZON_HOURS as f64).min(1.0)
        }
        VerdictKind::MeltTonight | VerdictKind::MeltSoon => 1.0,
    };
    // Without a reported depth the starting point is a guess.
    let observed = if observed_depth.is_some() { 1.0 } else { 0.7 };
    (decisiveness * coverage * observed).clamp(0.0, 1.0)
}

/// Forecasts further out are less reliable: a melt at the horizon loses a quarter.
fn lead_time_factor(hours_ahead: usize) -> f64 {
    1.0 - 0.25 * (hours_ahead as f64 / HORIZON_HOURS as f64).min(1.0)
}
