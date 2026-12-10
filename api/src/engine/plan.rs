//! Planner: the shovel plan with the least expected effort.
//!
//! A plan is up to [`MAX_PASSES`] shovel times on the hourly grid of the planning window,
//! or none at all. Shovelling empties the pack and the simulation carries on from bare
//! ground, so a plan's cost is a sum of segments: snow lying between passes, each pass, and
//! whatever is left when the window ends. Every segment is simulated once (from the starting
//! pack, and from bare ground after a pass at each hour), and the cheapest plan of up to
//! [`MAX_PASSES`] passes is found by dynamic programming over them.
//!
//! The search runs on an ensemble of perturbed forecasts and picks the plan with the lowest
//! mean cost: a plan that is cheap in most futures beats one that is cheapest in only one.
//!
//! Which plans compete does not depend on how much snow falls: every plan on the grid, and
//! doing nothing unless the forecast as is keeps snow to clear, which more snow only ever
//! rules out. Each plan's cost only grows with the snow, so the cheapest one's does too.

mod segments;

use crate::snowpack::{HourWeather, Pack};

use super::effort::without_snowfall;
use super::ensemble::{perturb, MEMBERS};
use segments::Tables;

/// Most passes in a plan. More than two is already rare: the overhead of a pass rules it out
/// unless a lot of snow falls.
pub const MAX_PASSES: usize = 4;
/// Plans with the same number of passes, each this many hours apart or less, are the same plan.
pub const SIMILAR_HOURS: usize = 3;
/// Shovel passes, as states of the window: 0 is now, `k` is the end of the k-th hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plan {
    hours: [usize; MAX_PASSES],
    len: usize,
}

impl Plan {
    pub const NONE: Plan = Plan {
        hours: [0; MAX_PASSES],
        len: 0,
    };

    pub fn of(hours: &[usize]) -> Plan {
        let mut plan = Plan::NONE;
        plan.hours[..hours.len()].copy_from_slice(hours);
        plan.len = hours.len();
        plan
    }

    pub fn hours(&self) -> &[usize] {
        &self.hours[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Same number of passes, each within [`SIMILAR_HOURS`].
    pub fn similar(&self, other: &Plan) -> bool {
        self.len == other.len
            && self
                .hours()
                .iter()
                .zip(other.hours())
                .all(|(a, b)| a.abs_diff(*b) <= SIMILAR_HOURS)
    }
}

/// A plan, priced as the mean over the ensemble.
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    pub plan: Plan,
    /// What the planner minimises: effort plus the cost of snow lying around.
    pub cost: f64,
    /// Effort of each pass.
    pub pass_effort: Vec<f64>,
    /// Effort to clear what is still there when the window ends.
    pub left_effort: f64,
}

impl Scored {
    /// All the shovelling: the passes and what is left at the end.
    pub fn effort(&self) -> f64 {
        self.pass_effort.iter().sum::<f64>() + self.left_effort
    }
}

/// How a rejected plan differs from the best one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contrast {
    /// Its first pass comes once a pass costs [`DEGRADE_RATIO`] times as much, and more than
    /// [`SIMILAR_HOURS`] later.
    Wait,
    /// Its first pass comes more than [`SIMILAR_HOURS`] earlier.
    Sooner,
    /// It has fewer passes.
    Fewer,
    /// It shovels nothing.
    Leave,
    /// It shovels, where the best plan does not.
    Shovel,
}

/// "Waiting" means waiting until one pass costs this many times the best plan's first pass.
pub const DEGRADE_RATIO: f64 = 1.25;

/// What the search found.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub best: Scored,
    /// Up to two rejected plans, not similar to each other. The first is the contrast that
    /// best explains the choice: of waiting, going sooner and fewer passes, the one that
    /// costs the most effort, else leaving it; or, when the best plan shovels nothing, the
    /// cheapest plan that does. The second is the cheapest other one.
    pub alternatives: Vec<(Contrast, Scored)>,
    /// Share of ensemble members whose own best plan is similar to `best`.
    pub agreement: f64,
}

/// Searches the plans for `weather` (one entry per hour of the window) from `init`. `tail`
/// is the rest of the forecast after the window, for snow still there when it ends.
/// `deadlines[k]` marks the states by which the snow should be cleared; it has one more
/// entry than `weather`. Doing nothing is a plan only `may_leave`.
pub fn search(
    init: &Pack,
    weather: &[HourWeather],
    tail: &[HourWeather],
    deadlines: &[bool],
    may_leave: bool,
) -> Outcome {
    let (mean, member_best) = ensemble(init, weather, tail, deadlines);
    let (plan, cost) = mean.best(MAX_PASSES, may_leave);
    let best = mean.score(plan, cost);
    let agreeing = member_best.iter().filter(|p| p.similar(&plan)).count();
    Outcome {
        alternatives: alternatives(&mean, &best),
        best,
        agreement: agreeing as f64 / MEMBERS.len() as f64,
    }
}

/// The segment tables averaged over the ensemble, and each member's own best plan. Passes
/// in alternatives go where the forecast as is has something to clear (`ok`).
fn ensemble(
    init: &Pack,
    weather: &[HourWeather],
    tail: &[HourWeather],
    deadlines: &[bool],
) -> (Tables, Vec<Plan>) {
    let n = weather.len() + 1;
    assert_eq!(deadlines.len(), n, "one deadline flag per state");
    let mut mean = Tables::zeros(n);
    let mut tables = Tables::zeros(n);
    let mut member_best = Vec::with_capacity(MEMBERS.len());
    let mut perturbed = Vec::with_capacity(weather.len());
    let mut perturbed_tail = Vec::with_capacity(tail.len());
    for (i, m) in MEMBERS.iter().enumerate() {
        perturbed.clear();
        perturbed.extend(weather.iter().map(|w| perturb(w, m)));
        perturbed_tail.clear();
        perturbed_tail.extend(tail.iter().map(|w| without_snowfall(&perturb(w, m))));
        tables.simulate(init, &perturbed, &perturbed_tail, deadlines);
        if i == 0 {
            mean.init_ok.clone_from(&tables.init_ok);
            mean.fresh_ok.clone_from(&tables.fresh_ok);
        }
        member_best.push(tables.best(MAX_PASSES, true).0);
        mean.add(&tables);
    }
    mean.scale(1.0 / MEMBERS.len() as f64);
    (mean, member_best)
}

/// What each of `plans` costs, as [`search`] prices it: the mean over the ensemble.
#[cfg(test)]
pub fn costs(
    init: &Pack,
    weather: &[HourWeather],
    tail: &[HourWeather],
    deadlines: &[bool],
    plans: &[Plan],
) -> Vec<f64> {
    let (mean, _) = ensemble(init, weather, tail, deadlines);
    plans.iter().map(|p| mean.cost(p)).collect()
}

/// The rejected plans worth showing next to `best`; see [`Outcome::alternatives`].
fn alternatives(mean: &Tables, best: &Scored) -> Vec<(Contrast, Scored)> {
    let plan = &best.plan;
    let mut found: Vec<(Contrast, Plan, f64)> = Vec::new();
    let mut add = |contrast, cheapest: Option<(Plan, f64)>| {
        if let Some((p, c)) = cheapest {
            found.push((contrast, p, c));
        }
    };
    match plan.hours().first().copied() {
        None => add(Contrast::Shovel, mean.shovelling(MAX_PASSES, |_| true)),
        Some(w1) => {
            let at_w1 = mean.init_effort[w1];
            let worse = (w1 + SIMILAR_HOURS + 1..mean.n)
                .find(|&k| mean.init_effort[k] >= DEGRADE_RATIO * at_w1);
            if let Some(worse) = worse {
                add(Contrast::Wait, mean.shovelling(MAX_PASSES, |a| a >= worse));
            }
            add(
                Contrast::Sooner,
                mean.shovelling(MAX_PASSES, |a| a + SIMILAR_HOURS < w1),
            );
            if plan.hours().len() >= 2 {
                add(
                    Contrast::Fewer,
                    mean.shovelling(plan.hours().len() - 1, |_| true),
                );
            }
            add(Contrast::Leave, Some((Plan::NONE, mean.init_stay)));
        }
    }
    let scored: Vec<(Contrast, Scored)> = found
        .into_iter()
        .filter(|(_, p, _)| !p.similar(plan))
        .map(|(contrast, p, c)| (contrast, mean.score(p, c)))
        .collect();
    let lead = scored
        .iter()
        .filter(|(c, _)| matches!(c, Contrast::Wait | Contrast::Sooner | Contrast::Fewer))
        .max_by(|a, b| a.1.effort().total_cmp(&b.1.effort()))
        .or_else(|| scored.first())
        .cloned();
    let Some(lead) = lead else {
        return Vec::new();
    };
    let mut rest: Vec<(Contrast, Scored)> = scored
        .into_iter()
        .filter(|(_, s)| !s.plan.similar(&lead.1.plan))
        .collect();
    if rest.is_empty() && lead.0 == Contrast::Shovel {
        let lead_first = lead.1.plan.hours().first().copied().unwrap_or(0);
        let second = mean.shovelling(MAX_PASSES, |a| a.abs_diff(lead_first) > SIMILAR_HOURS);
        rest.extend(second.map(|(p, c)| (Contrast::Shovel, mean.score(p, c))));
    }
    rest.sort_by(|a, b| a.1.cost.total_cmp(&b.1.cost));
    std::iter::once(lead).chain(rest).take(2).collect()
}

/// The pack just before each pass of `plan`, in every version of the forecast: one list per
/// pass, one pack per member, as the planner priced them.
pub fn replay_ensemble(init: &Pack, weather: &[HourWeather], plan: &Plan) -> Vec<Vec<Pack>> {
    let mut by_pass = vec![Vec::with_capacity(MEMBERS.len()); plan.hours().len()];
    let mut perturbed = Vec::with_capacity(weather.len());
    for m in &MEMBERS {
        perturbed.clear();
        perturbed.extend(weather.iter().map(|w| perturb(w, m)));
        let (before, _) = replay(init, &perturbed, plan);
        by_pass
            .iter_mut()
            .zip(before)
            .for_each(|(packs, p)| packs.push(p));
    }
    by_pass
}

/// The pack along `plan` in `weather` as is: just before each pass, and at the end.
pub fn replay(init: &Pack, weather: &[HourWeather], plan: &Plan) -> (Vec<Pack>, Pack) {
    let mut pack = *init;
    let mut before = Vec::with_capacity(plan.hours().len());
    let mut passes = plan.hours().iter().peekable();
    for k in 0..=weather.len() {
        if k > 0 {
            pack.step(&weather[k - 1]);
        }
        if passes.next_if_eq(&&k).is_some() {
            before.push(pack);
            pack = Pack::EMPTY;
        }
    }
    (before, pack)
}
