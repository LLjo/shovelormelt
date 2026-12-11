//! Shovel planner: turns an hourly forecast into the shovelling plan that costs the least
//! effort, which may be no shovelling at all.
//!
//! Pure: no network, no clock. The caller injects `now`. The snow on the ground is simulated
//! hour by hour (`crate::snowpack`), priced by the effort model (`effort`), and the cheapest
//! plan is searched over an ensemble of perturbed forecasts (`plan`). Every verdict, time and
//! sentence follows from that plan. The model and its constants: `docs/engine.md`.

pub mod effort;
pub mod ensemble;
mod inputs;
mod left_alone;
pub mod plan;
mod reason;
#[cfg(test)]
pub mod scenarios;
#[cfg(test)]
mod tests;
mod verdict;

use std::iter;

use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};

use crate::snowpack::{Condition, MeltDrivers, Pack};
use crate::weather::{Forecast, Hour};
use effort::{clear_effort, load, something_to_clear, Driveway};
use ensemble::weights;
use inputs::{deadlines, local_start, Inputs};
use left_alone::LeftAlone;
use plan::{Outcome, Scored};
pub use verdict::{Alternative, PlannedPass, ProjectedHour, Snowfall, Verdict, VerdictKind};

/// Snow and ice need a shovel from this [`effort::load`] (kg/m² of frozen water, ice counting
/// more): about 6 cm of fresh powder, 4 cm of Open-Meteo snowfall or 2 mm of ice. From half
/// of it down ([`effort::NEED_FROM_KG_M2`]) it is not worth a pass: a broom will do.
pub const CLEAR_FROZEN_KG_M2: f64 = 6.0;
/// Less snow and ice than this [`effort::load`] is a trace, no snow to speak of: about 1 cm of
/// fresh snow, 0.7 cm of Open-Meteo snowfall or a third of a millimetre of ice.
pub const TRACE_KG_M2: f64 = 1.0;
/// Shovel times are planned this far ahead.
pub const HORIZON_HOURS: i64 = 48;
/// A first pass this many hours ahead or sooner is "shovel now".
pub const SHOVEL_NOW_HOURS: usize = 2;
/// A pass is never shown on less snow than this: a glaze of ice thinner than that shows it.
pub const MIN_PASS_DEPTH_CM: f64 = 0.1;
/// Confidence is scaled by this when the forecast reports no snow depth.
pub const NO_DEPTH_CONFIDENCE: f64 = 0.7;

/// What the person shovelling needs, and what they did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Preferences {
    /// Every day, the snow should be cleared by this local time (say, 07:30 to drive off).
    /// A hook for later; the API leaves it unset.
    pub clear_by: Option<NaiveTime>,
    /// The user shovelled at this time, at or before `now`: a pass at the hour it falls in
    /// clears the pack, and only what falls or changes after it counts.
    pub shoveled_at: Option<DateTime<Utc>>,
    /// The driveway the effort is for: its work grows with the area, the setup of a pass does
    /// not, so the plan may change with it.
    pub driveway: Driveway,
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

/// Assesses the snow at the forecast's location as of `now`, with default preferences.
pub fn assess(forecast: &Forecast, now: DateTime<Utc>) -> Verdict {
    assess_with(forecast, now, &Preferences::default())
}

/// Assesses the snow at the forecast's location as of `now`, for `prefs`.
pub fn assess_with(forecast: &Forecast, now: DateTime<Utc>, prefs: &Preferences) -> Verdict {
    let Inputs {
        offset,
        now_local,
        observed_depth,
        shoveled_at,
        current_snow_cm,
        new_snow_next_24h_cm,
        future,
        init,
        weather,
        times,
        window,
    } = Inputs::new(forecast, now, prefs.shoveled_at);
    let local = |t: NaiveDateTime| {
        t.and_local_timezone(offset)
            .single()
            .expect("fixed offsets are unambiguous")
    };
    let alone = LeftAlone::new(&init, &weather, window);
    let outcome = plan::search(
        &init,
        &weather[..window],
        &weather[window..],
        &deadlines(&times[..=window], prefs.clear_by),
        prefs.driveway,
    );

    // What the snow does if nobody shovels, and the most of it in the window.
    let mut pack = init;
    let mut heaviest = init;
    let mut melted = Vec::with_capacity(future.len());
    let hourly_projection: Vec<ProjectedHour> = future
        .iter()
        .zip(&weather)
        .enumerate()
        .map(|(k, (h, w))| {
            let step = pack.step(w);
            melted.push(step.melted);
            if k < window && load(&pack) > load(&heaviest) {
                heaviest = pack;
            }
            ProjectedHour {
                time: local(h.time),
                temperature_c: h.temperature_c,
                snowfall_cm: h.snowfall_cm,
                rain_mm: h.rain_mm,
                melt_cm: step.melt_cm,
                snow_depth_cm: pack.depth_cm(),
                swe_kg_m2: pack.swe_kg_m2(),
                condition: pack.condition(),
                shovel_effort: clear_effort(&pack, prefs.driveway),
            }
        })
        .collect();
    let depths: Vec<f64> = iter::once(current_snow_cm)
        .chain(hourly_projection[..window].iter().map(|p| p.snow_depth_cm))
        .collect();

    // It snowed in the hour before, and stays dry for a while after (past the window too).
    let spells = plan::spells(&weather);
    let snow_stops = |k: usize| spells.iter().any(|s| s.end == k);
    let detail = |scored: &Scored| {
        let (before, left) = plan::replay(&init, &weather[..window], &scored.plan);
        let members = plan::replay_ensemble(&init, &weather[..window], &scored.plan);
        let passes: Vec<PlannedPass> = scored
            .plan
            .hours()
            .iter()
            .zip(before.iter().zip(&members))
            .zip(&scored.pass_effort)
            .map(|((&k, (pack, packs)), &effort)| PlannedPass {
                at: local(times[k]),
                expected_effort: effort,
                depth_cm: packs
                    .iter()
                    .zip(weights())
                    .map(|(p, w)| w * p.depth_cm())
                    .sum::<f64>()
                    .max(MIN_PASS_DEPTH_CM),
                // Every pass goes where the forecast as is has snow, ice or slush.
                condition: pack.condition().unwrap_or(Condition::Powder),
                snow_stops: snow_stops(k),
            })
            .collect();
        (passes, left)
    };
    let Outcome {
        best,
        contrast,
        alternatives,
        agreement,
        ..
    } = outcome;
    let (plan, best_left) = detail(&best);
    // The snow that starts in the window, through the whole forecast, along the plan.
    let along = plan::path(&init, &weather, &best.plan);
    let snowfall = spells
        .iter()
        .filter(|s| s.start < window)
        .filter(|s| {
            weather[s.start..s.end]
                .iter()
                .map(|w| w.snowfall_kg_m2)
                .sum::<f64>()
                >= TRACE_KG_M2
        })
        .map(|s| Snowfall {
            from: local(times[s.start]),
            until: (s.end < weather.len()).then(|| local(times[s.end])),
            snowfall_cm: future[s.start..s.end]
                .iter()
                .map(|h| h.snowfall_cm.max(0.0))
                .sum(),
            depth_cm: along[s.end].depth_cm(),
        })
        .collect();
    let others: Vec<(Vec<PlannedPass>, Pack)> =
        alternatives.iter().map(|(_, a)| detail(a)).collect();

    let LeftAlone { seen, clear_from } = alone;
    let kind = match best.plan.hours() {
        [] if !seen => VerdictKind::NoSnow,
        [] if clear_from.is_some() => VerdictKind::SkipItMelts,
        [] => VerdictKind::NoNeed,
        [first, ..] if *first <= SHOVEL_NOW_HOURS => VerdictKind::ShovelNow,
        [_] => VerdictKind::ShovelLater,
        _ => VerdictKind::ShovelTwice,
    };
    let melt_by = match kind {
        VerdictKind::SkipItMelts => clear_from.map(|k| local(times[k])),
        _ => None,
    };

    let coverage = 0.5 + 0.5 * (window as f64 / HORIZON_HOURS as f64).min(1.0);
    // After a pass the user reported, the pack does not depend on the reported depth.
    let observed = if observed_depth.is_some() || shoveled_at.is_some() {
        1.0
    } else {
        NO_DEPTH_CONFIDENCE
    };
    let confidence = (agreement * coverage * observed).clamp(0.0, 1.0);

    // Hours until the snow is gone (or the window ends), for what melts it.
    let thaw = clear_from.unwrap_or(window);
    let facts = reason::Facts {
        now: now_local,
        current_cm: current_snow_cm,
        new_snow_cm: new_snow_next_24h_cm,
        peak_cm: depths.iter().copied().fold(0.0, f64::max),
        hours: (times[window] - times[0]).num_hours(),
        max_temp_c: max_temperature(&future[..window]),
        clear_from: clear_from.map(|k| times[k]),
        melted: melted[..thaw]
            .iter()
            .fold(MeltDrivers::default(), |mut acc, m| {
                acc.add(m);
                acc
            }),
        thaw_max_temp_c: max_temperature(&future[..thaw]),
        thaw_rain_mm: future[..thaw].iter().map(|h| h.rain_mm.max(0.0)).sum(),
        peak_effort: hourly_projection[..window]
            .iter()
            .map(|p| p.shovel_effort)
            .fold(0.0, f64::max),
        heaviest_cm: heaviest.depth_cm(),
        heaviest_condition: heaviest.condition(),
        broom: !something_to_clear(&heaviest),
    };
    let plan_facts = |scored: &Scored, passes: &[PlannedPass], left: &Pack| reason::PlanFacts {
        passes: passes
            .iter()
            .zip(scored.plan.hours())
            .map(|(p, &k)| reason::PassFacts {
                at: times[k],
                now: k == 0,
                condition: p.condition,
                depth_cm: p.depth_cm,
                snow_stops: p.snow_stops,
            })
            .collect(),
        effort: scored.effort(),
        left_cm: left.depth_cm(),
        left: something_to_clear(left),
        left_condition: left.condition(),
    };
    let winner = plan_facts(&best, &plan, &best_left);
    let contrast = contrast.map(|(c, a)| {
        let (passes, left) = detail(&a);
        (c, plan_facts(&a, &passes, &left))
    });
    let reason = match kind {
        VerdictKind::NoSnow => reason::no_snow(&facts),
        VerdictKind::NoNeed => reason::no_need(&facts, &winner),
        VerdictKind::SkipItMelts => reason::skip(&facts),
        _ => reason::shovel(&facts, &winner, contrast.as_ref()),
    };
    let alternatives = alternatives
        .iter()
        .zip(others)
        .map(|((_, a), (plan, _))| Alternative {
            plan,
            expected_effort: a.effort(),
        })
        .collect();

    Verdict {
        verdict: kind,
        plan,
        snow_condition_now: init.condition(),
        alternatives,
        melt_by,
        snowfall,
        confidence,
        current_snow_cm,
        new_snow_next_24h_cm,
        shoveled_at: shoveled_at.map(local),
        reason,
        hourly_projection,
    }
}

fn max_temperature(hours: &[&Hour]) -> f64 {
    hours
        .iter()
        .map(|h| h.temperature_c)
        .fold(f64::NEG_INFINITY, f64::max)
}
