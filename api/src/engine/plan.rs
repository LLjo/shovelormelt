//! Planner: the shovel plan with the least expected effort.
//!
//! A plan is up to [`MAX_PASSES`] shovel times on the hourly grid of the planning window,
//! or none at all. Shovelling empties the pack and the simulation carries on from bare
//! ground, so a plan's cost is a sum of segments: snow lying between passes, each pass, and
//! whatever is left when the window ends. Every segment is simulated once (from the starting
//! pack, and from bare ground after a pass at each hour), and the cheapest plan of up to
//! [`MAX_PASSES`] passes is found by dynamic programming over them.
//!
//! The search runs on an ensemble of perturbed forecasts and prices each plan by its expected
//! cost, each version weighted by how likely it is: a plan that is cheap in most futures beats
//! one that is cheapest in only one.
//!
//! The cheapest plan of all is over every plan on the grid, and doing nothing, however much
//! snow falls. Each plan's cost only grows with the snow, so the cheapest one's does too.
//! The plan chosen passes only where the forecast as is has more than a trace of snow, ice
//! or slush: it is the cheapest of those, unless a simpler one costs about the same (leaving it, [`LEAVE_WITHIN`],
//! or fewer passes, [`FEWER_WITHIN`]), or the cheapest shovels while snow is still falling and
//! saves too little over waiting for it to stop ([`SNOWING_SAVING`]), or waiting until
//! flurries stop too costs about the same ([`LATER_WITHIN`]).

mod segments;
mod snowfall;

use crate::snowpack::{HourWeather, Pack};

use super::effort::{without_snowfall, Driveway};
use super::ensemble::{perturb, weights, MEMBERS};
use segments::Tables;
pub use snowfall::{snowing, spells, StillFalling};

/// Most passes in a plan. More than two is already rare: the overhead of a pass rules it out
/// unless a lot of snow falls.
pub const MAX_PASSES: usize = 4;
/// Plans with the same number of passes, each this many hours apart or less, are the same plan.
pub const SIMILAR_HOURS: usize = 3;
/// Snow has stopped once this many hours after it stay dry in the forecast as is; until then,
/// it is still falling.
pub const SNOW_STOP_HOURS: usize = 6;
/// Leaving the snow is chosen when it costs at most this share more than the plan otherwise
/// chosen: going out at all has to be worth it.
pub const LEAVE_WITHIN: f64 = 0.1;
/// Fewer passes are chosen when they cost at most this share more.
pub const FEWER_WITHIN: f64 = 0.05;
/// A plan that shovels while snow is still falling is chosen only when it saves this share of
/// what the best plan that waits for the snow to stop costs, or a pass's overhead, whichever
/// is less: a few minutes off a long storm count, a few seconds off a dusting do not.
pub const SNOWING_SAVING: f64 = 0.2;
/// A plan that waits until flurries stop too is chosen when it costs at most this share more.
pub const LATER_WITHIN: f64 = 0.05;
/// Efforts this close, as a share of the larger, are about the same. A rejected plan whose
/// effort is this close to the chosen one's is not shown.
pub const SAME_EFFORT: f64 = 0.1;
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
    /// The plan chosen: see the module docs.
    pub best: Scored,
    /// The cost of the cheapest plan of all, which `best` may not be.
    pub least_cost: f64,
    /// The rejected plan that best explains the choice: of waiting, going sooner and fewer
    /// passes, the one that costs the most effort, else leaving it; or, when the best plan
    /// shovels nothing, the cheapest plan that does.
    pub contrast: Option<(Contrast, Scored)>,
    /// Up to two rejected plans worth showing: the contrast, then the cheapest other one not
    /// similar to it. A plan with about the same effort as `best` ([`SAME_EFFORT`]) is left
    /// out: it differs in when the snow lies around, not in the work.
    pub alternatives: Vec<(Contrast, Scored)>,
    /// How likely it is that the forecast is one whose own choice is similar to `best`: the
    /// weights of the ensemble members that agree.
    pub agreement: f64,
}

/// Searches the plans for `weather` (one entry per hour of the window) from `init`. `tail`
/// is the rest of the forecast after the window, for snow still there when it ends.
/// `deadlines[k]` marks the states by which the snow should be cleared; it has one more
/// entry than `weather`.
pub fn search(
    init: &Pack,
    weather: &[HourWeather],
    tail: &[HourWeather],
    deadlines: &[bool],
    driveway: Driveway,
) -> Outcome {
    let snowing = snowing(weather, tail);
    let (mean, member_best) = ensemble(init, weather, tail, deadlines, &snowing, driveway);
    let (plan, cost) = mean.choose(&snowing);
    let best = mean.score(plan, cost);
    let agreement = member_best
        .iter()
        .zip(weights())
        .filter(|(p, _)| p.similar(&plan))
        .map(|(_, w)| w)
        .sum();
    let (contrast, alternatives) = alternatives(&mean, &best);
    Outcome {
        contrast,
        alternatives,
        least_cost: mean.least().1,
        best,
        agreement,
    }
}

/// The segment tables averaged over the ensemble, each member weighted by how likely it is,
/// and the plan each member would choose on its own. Passes in alternatives go where the
/// forecast as is has more than a trace of snow (`ok`).
fn ensemble(
    init: &Pack,
    weather: &[HourWeather],
    tail: &[HourWeather],
    deadlines: &[bool],
    snowing: &[StillFalling],
    driveway: Driveway,
) -> (Tables, Vec<Plan>) {
    let n = weather.len() + 1;
    assert_eq!(deadlines.len(), n, "one deadline flag per state");
    let mut mean = Tables::zeros(n);
    let mut tables = Tables::zeros(n);
    let mut member_best = Vec::with_capacity(MEMBERS.len());
    let mut perturbed = Vec::with_capacity(weather.len());
    let mut perturbed_tail = Vec::with_capacity(tail.len());
    for (i, (m, w)) in MEMBERS.iter().zip(weights()).enumerate() {
        perturbed.clear();
        perturbed.extend(weather.iter().map(|w| perturb(w, m)));
        perturbed_tail.clear();
        perturbed_tail.extend(tail.iter().map(|w| without_snowfall(&perturb(w, m))));
        tables.simulate(init, &perturbed, &perturbed_tail, deadlines, driveway);
        if i == 0 {
            mean.init_ok.clone_from(&tables.init_ok);
            mean.leaves_no_pass = tables.leaves_no_pass;
            mean.stays_light = tables.stays_light;
            mean.fresh_ok.clone_from(&tables.fresh_ok);
        }
        member_best.push(tables.choose(snowing).0);
        mean.add(&tables, w);
    }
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
    driveway: Driveway,
) -> Vec<f64> {
    let (mean, _) = ensemble(
        init,
        weather,
        tail,
        deadlines,
        &snowing(weather, tail),
        driveway,
    );
    plans.iter().map(|p| mean.cost(p)).collect()
}

/// The rejected plan that explains `best`, and those worth showing next to it; see
/// [`Outcome::contrast`] and [`Outcome::alternatives`].
type Rejected = (Option<(Contrast, Scored)>, Vec<(Contrast, Scored)>);

fn alternatives(mean: &Tables, best: &Scored) -> Rejected {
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
        return (None, Vec::new());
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
    let effort = best.effort();
    let shown = std::iter::once(&lead)
        .chain(&rest)
        .filter(|(_, s)| (s.effort() - effort).abs() > SAME_EFFORT * s.effort().max(effort))
        .take(2)
        .cloned()
        .collect();
    (Some(lead), shown)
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
    let path = path(init, weather, plan);
    let before = plan.hours().iter().map(|&k| path[k]).collect();
    let end = match plan.hours().last() {
        Some(&k) if k == weather.len() => Pack::EMPTY,
        _ => path[weather.len()],
    };
    (before, end)
}

/// The pack at every state along `plan` in `weather` as is, before a pass at that state: one
/// more entry than `weather`.
pub fn path(init: &Pack, weather: &[HourWeather], plan: &Plan) -> Vec<Pack> {
    let mut pack = *init;
    let mut states = Vec::with_capacity(weather.len() + 1);
    let mut passes = plan.hours().iter().peekable();
    for k in 0..=weather.len() {
        if k > 0 {
            pack.step(&weather[k - 1]);
        }
        states.push(pack);
        if passes.next_if_eq(&&k).is_some() {
            pack = Pack::EMPTY;
        }
    }
    states
}
