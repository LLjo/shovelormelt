//! The engine's answer: the plan, its label, the plans it beat, and the snow hour by hour.
//! The API serialises these as they are.

use chrono::{DateTime, FixedOffset};
use serde::Serialize;

use crate::snowpack::Condition;

/// The plan in one word, for clients that only need a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictKind {
    /// A trace at most, under [`TRACE_KG_M2`](super::TRACE_KG_M2), for the whole horizon.
    NoSnow,
    /// There is snow, and the best plan is to leave it, though it does not melt: too little to
    /// bother, or still falling when the horizon ends.
    NoNeed,
    /// There is snow to clear, and the best plan is to leave it: it melts to too little.
    SkipItMelts,
    /// The first pass is within [`SHOVEL_NOW_HOURS`](super::SHOVEL_NOW_HOURS).
    ShovelNow,
    /// One pass, later.
    ShovelLater,
    /// Two or more passes, the first one later.
    ShovelTwice,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub verdict: VerdictKind,
    /// When to shovel. Empty: no need.
    pub plan: Vec<PlannedPass>,
    /// What the snow on the ground is like now; `None` when there is none.
    pub snow_condition_now: Option<Condition>,
    /// The next best plans that differ from `plan`, cheapest first.
    pub alternatives: Vec<Alternative>,
    /// For [`VerdictKind::SkipItMelts`]: from this hour on, too little is left to clear
    /// ([`NEED_FROM_KG_M2`](super::effort::NEED_FROM_KG_M2)). It can be after the horizon, while the forecast lasts.
    pub melt_by: Option<DateTime<FixedOffset>>,
    /// The snow that starts falling in the horizon, spell by spell, in order.
    pub snowfall: Vec<Snowfall>,
    /// 0..=1: how likely the ensemble agrees with `plan`.
    pub confidence: f64,
    pub current_snow_cm: f64,
    pub new_snow_next_24h_cm: f64,
    /// [`Preferences::shoveled_at`](super::Preferences::shoveled_at), in local time.
    pub shoveled_at: Option<DateTime<FixedOffset>>,
    pub reason: String,
    /// Every forecast hour after `now`, through the end of the forecast, if nobody shovels.
    pub hourly_projection: Vec<ProjectedHour>,
}

/// One shovel pass, described over the ensemble, as it was priced.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedPass {
    pub at: DateTime<FixedOffset>,
    /// Roughly minutes of work for a 50 m² driveway.
    pub expected_effort: f64,
    /// The mean over the ensemble, at least [`MIN_PASS_DEPTH_CM`](super::MIN_PASS_DEPTH_CM). It can be more than the
    /// projection shows: that is the forecast as is.
    pub depth_cm: f64,
    /// See `pass_condition`.
    pub condition: Condition,
    /// It snows until this pass and stays dry for a while after: "after 15:00".
    pub snow_stops: bool,
}

/// A spell of snowfall in the forecast as is, as the planner waits for it to stop: hours with
/// snowfall, fewer than [`SNOW_STOP_HOURS`](super::plan::SNOW_STOP_HOURS) dry hours apart.
/// Flurries, that add less than a trace ([`TRACE_KG_M2`](super::TRACE_KG_M2)), are left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snowfall {
    /// The start of its first hour with snowfall: the current hour, or later.
    pub from: DateTime<FixedOffset>,
    /// When it stops: the end of its last hour with snowfall. `None` when it is still snowing
    /// in the forecast's last hour.
    pub until: Option<DateTime<FixedOffset>>,
    /// The forecast's snowfall over the spell.
    pub snowfall_cm: f64,
    /// The snow on the ground when it stops (or when the forecast ends), in the forecast as
    /// is, if `plan` is followed: what a pass cleared before then is gone. Fresh powder lies
    /// deeper than its `snowfall_cm`, and wet snow shallower.
    pub depth_cm: f64,
}

/// A plan the planner did not pick.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alternative {
    pub plan: Vec<PlannedPass>,
    /// All its shovelling, including clearing what is still there when the horizon ends.
    pub expected_effort: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectedHour {
    pub time: DateTime<FixedOffset>,
    pub temperature_c: f64,
    pub snowfall_cm: f64,
    pub rain_mm: f64,
    /// Snow depth lost to melting during the hour.
    pub melt_cm: f64,
    /// Projected depth at the end of the hour.
    pub snow_depth_cm: f64,
    /// Snow water equivalent: the weight on the ground.
    pub swe_kg_m2: f64,
    pub condition: Option<Condition>,
    /// The effort to clear it at this hour; 0 under [`CLEAR_FROZEN_KG_M2`](super::CLEAR_FROZEN_KG_M2).
    pub shovel_effort: f64,
}
