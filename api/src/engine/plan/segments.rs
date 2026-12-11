//! Segment tables: the cost of every stretch between two passes, simulated once, so that
//! scoring a plan is a few additions.

use crate::snowpack::{HourWeather, Pack};

use super::super::effort::{
    any_snow_or_slush, left_over, need, nuisance, pass_effort, something_to_clear, Driveway,
    LeftOver, DEADLINE_PENALTY_MIN, PASS_OVERHEAD_MIN,
};
use super::{
    Plan, Scored, StillFalling, FEWER_WITHIN, LATER_WITHIN, LEAVE_WITHIN, MAX_PASSES,
    SNOWING_SAVING,
};

/// Segment costs for one forecast, or their mean over the ensemble. `n` states: 0..n.
/// `init_*` start from the current pack at state 0; `fresh_*[s * n + e]` start from bare
/// ground at state `s`. `*_pass[e]`: snow lying until `e`, then a pass at `e`. `*_stay`: no
/// more passes. `*_ok[e]`: there is more than a trace of snow, ice or slush at `e`
/// ([`any_snow_or_slush`]); the plan chosen and the alternatives pass only there.
/// `leaves_no_pass`: left alone, the snow needs no pass when the forecast ends; `stays_light`:
/// nor ever before, now or in the window. The mean over the ensemble takes `*_ok`,
/// `leaves_no_pass` and `stays_light` from the forecast as is.
#[derive(Debug, Clone)]
pub(super) struct Tables {
    pub(super) n: usize,
    pub(super) init_pass: Vec<f64>,
    pub(super) init_effort: Vec<f64>,
    pub(super) init_ok: Vec<bool>,
    pub(super) init_stay: f64,
    pub(super) init_left: f64,
    pub(super) leaves_no_pass: bool,
    pub(super) stays_light: bool,
    pub(super) fresh_pass: Vec<f64>,
    pub(super) fresh_effort: Vec<f64>,
    pub(super) fresh_ok: Vec<bool>,
    pub(super) fresh_stay: Vec<f64>,
    pub(super) fresh_left: Vec<f64>,
}

impl Tables {
    pub(super) fn zeros(n: usize) -> Tables {
        Tables {
            n,
            init_pass: vec![0.0; n],
            init_effort: vec![0.0; n],
            init_ok: vec![false; n],
            init_stay: 0.0,
            init_left: 0.0,
            leaves_no_pass: true,
            stays_light: true,
            fresh_pass: vec![0.0; n * n],
            fresh_effort: vec![0.0; n * n],
            fresh_ok: vec![false; n * n],
            fresh_stay: vec![0.0; n],
            fresh_left: vec![0.0; n],
        }
    }

    /// Fills the tables by simulating `weather` (one entry per hour of the window) from `init`.
    /// `tail` is the rest of the forecast, without snowfall, for what is left at the end.
    pub(super) fn simulate(
        &mut self,
        init: &Pack,
        weather: &[HourWeather],
        tail: &[HourWeather],
        deadlines: &[bool],
        driveway: Driveway,
    ) {
        let n = self.n;
        let mut init_row = Row {
            pass: &mut self.init_pass,
            effort: &mut self.init_effort,
            ok: &mut self.init_ok,
        };
        let run = Run {
            weather,
            tail,
            deadlines,
            driveway,
            bare: left_over(&Pack::EMPTY, tail, driveway),
        };
        let (left, needs);
        (self.init_stay, left, needs) = init_row.fill(*init, 0, true, &run);
        self.init_left = left.effort;
        self.leaves_no_pass = left.stays == 0.0;
        self.stays_light = self.leaves_no_pass && !needs;
        for s in 0..n {
            let r = s * n..(s + 1) * n;
            let mut row = Row {
                pass: &mut self.fresh_pass[r.clone()],
                effort: &mut self.fresh_effort[r.clone()],
                ok: &mut self.fresh_ok[r],
            };
            let left;
            (self.fresh_stay[s], left, _) = row.fill(Pack::EMPTY, s, false, &run);
            self.fresh_left[s] = left.effort;
        }
    }

    /// Adds `other`'s costs and efforts, times `weight`, to these, `ok` aside.
    pub(super) fn add(&mut self, other: &Tables, weight: f64) {
        let add =
            |a: &mut [f64], b: &[f64]| a.iter_mut().zip(b).for_each(|(x, y)| *x += weight * y);
        add(&mut self.init_pass, &other.init_pass);
        add(&mut self.init_effort, &other.init_effort);
        add(&mut self.fresh_pass, &other.fresh_pass);
        add(&mut self.fresh_effort, &other.fresh_effort);
        add(&mut self.fresh_stay, &other.fresh_stay);
        add(&mut self.fresh_left, &other.fresh_left);
        self.init_stay += weight * other.init_stay;
        self.init_left += weight * other.init_left;
    }

    /// The plan to go with, by what is still to fall after each state (see [`super::snowing`]).
    /// Snow that, left alone, never needs a pass in the forecast as is (`stays_light`) is left:
    /// there, sweeping it some day costs what clearing it does, so a pass would be for the
    /// other versions alone. Otherwise its passes go where the forecast as is has snow, ice or slush (`*_ok`): a pass where it
    /// shows nothing would be for the colder versions alone. A plan that passes while snow is
    /// still falling competes only when it saves enough over the cheapest plan that does not
    /// ([`SNOWING_SAVING`]), and gives way to one that waits until flurries stop too when that
    /// costs at most [`LATER_WITHIN`] more. Of the plans that compete, the cheapest, unless
    /// leaving the snow costs at most [`LEAVE_WITHIN`] more and puts no pass off until after
    /// the forecast (`leaves_no_pass`), or fewer passes cost at most [`FEWER_WITHIN`] more
    /// (the fewest that do).
    pub(super) fn choose(&self, falling: &[StillFalling]) -> (Plan, f64) {
        if self.stays_light {
            return (Plan::NONE, self.init_stay);
        }
        let waits = |k: usize| falling[k] != StillFalling::Snow;
        let stopped = |k: usize| falling[k] == StillFalling::Nothing;
        let waiting = self.on_snow(MAX_PASSES, waits).1;
        let enough = (SNOWING_SAVING * waiting).min(PASS_OVERHEAD_MIN);
        // The cheapest plan that competes, of at most `passes` passes.
        let best = |passes: usize| {
            let any = self.on_snow(passes, |_| true);
            let (plan, cost) =
                if any.0.hours().iter().all(|&k| waits(k)) || any.1 <= waiting - enough {
                    any
                } else {
                    self.on_snow(passes, waits)
                };
            if plan.hours().iter().all(|&k| stopped(k)) {
                return (plan, cost);
            }
            let later = self.on_snow(passes, stopped);
            if later.1 <= (1.0 + LATER_WITHIN) * cost {
                later
            } else {
                (plan, cost)
            }
        };
        let (plan, cost) = best(MAX_PASSES);
        if self.leaves_no_pass && self.init_stay <= (1.0 + LEAVE_WITHIN) * cost {
            return (Plan::NONE, self.init_stay);
        }
        (1..plan.hours().len())
            .map(best)
            .find(|(_, c)| *c <= (1.0 + FEWER_WITHIN) * cost)
            .unwrap_or((plan, cost))
    }

    /// The cheapest plan of all, on the whole grid, doing nothing included.
    pub(super) fn least(&self) -> (Plan, f64) {
        self.cheapest(MAX_PASSES, true, false, |_| true, |_| true)
            .expect("doing nothing is always a plan")
    }

    /// The cheapest plan of at most `max_passes` passes, each where `*_ok` and `at`, doing
    /// nothing included.
    fn on_snow(&self, max_passes: usize, at: impl Fn(usize) -> bool) -> (Plan, f64) {
        self.cheapest(max_passes, true, true, at, |_| true)
            .expect("doing nothing is always a plan")
    }

    /// The cheapest plan that shovels, with at most `max_passes` passes, each where `*_ok`
    /// has more than a trace, the first one satisfying `first`. For alternatives.
    pub(super) fn shovelling(
        &self,
        max_passes: usize,
        first: impl Fn(usize) -> bool,
    ) -> Option<(Plan, f64)> {
        self.cheapest(max_passes, false, true, |_| true, first)
    }

    /// The cheapest plan of at most `max_passes` passes, each where `at`, whose first pass
    /// satisfies `first`, by dynamic programming over the segments; with `allow_none`, doing
    /// nothing competes too, and with `gated`, passes only go where `*_ok`. Ties go to fewer,
    /// earlier passes.
    fn cheapest(
        &self,
        max_passes: usize,
        allow_none: bool,
        gated: bool,
        at: impl Fn(usize) -> bool,
        first: impl Fn(usize) -> bool,
    ) -> Option<(Plan, f64)> {
        let n = self.n;
        let none = allow_none.then_some((Plan::NONE, self.init_stay));
        if max_passes == 0 {
            return none;
        }
        // on[k][s]: the cheapest way on from bare ground at state s with at most k more
        // passes, and where the next one goes (None: no more).
        let mut on: Vec<Vec<(f64, Option<usize>)>> = Vec::with_capacity(max_passes);
        on.push(self.fresh_stay.iter().map(|&c| (c, None)).collect());
        for k in 1..max_passes {
            let row = (0..n)
                .map(|s| {
                    let mut best = (self.fresh_stay[s], None);
                    for e in (s + 1..n).filter(|&e| (!gated || self.fresh_ok[s * n + e]) && at(e)) {
                        let cost = self.fresh_pass[s * n + e] + on[k - 1][e].0;
                        if cost < best.0 {
                            best = (cost, Some(e));
                        }
                    }
                    best
                })
                .collect();
            on.push(row);
        }
        let mut best = none;
        for a in (0..n).filter(|&a| (!gated || self.init_ok[a]) && at(a) && first(a)) {
            let cost = self.init_pass[a] + on[max_passes - 1][a].0;
            if best.is_none_or(|(_, c)| cost < c) {
                let mut hours = vec![a];
                // on[0] never passes again, so k stops at 0.
                let (mut s, mut k) = (a, max_passes - 1);
                while let Some(e) = on[k][s].1 {
                    hours.push(e);
                    (s, k) = (e, k - 1);
                }
                best = Some((Plan::of(&hours), cost));
            }
        }
        best
    }

    /// What `plan` costs: the sum of its segments.
    #[cfg(test)]
    pub(super) fn cost(&self, plan: &Plan) -> f64 {
        let n = self.n;
        let Some((&first, _)) = plan.hours().split_first() else {
            return self.init_stay;
        };
        let between: f64 = plan
            .hours()
            .windows(2)
            .map(|w| self.fresh_pass[w[0] * n + w[1]])
            .sum();
        let last = plan.hours()[plan.hours().len() - 1];
        self.init_pass[first] + between + self.fresh_stay[last]
    }

    pub(super) fn score(&self, plan: Plan, cost: f64) -> Scored {
        let n = self.n;
        let hours = plan.hours();
        let pass_effort = hours
            .iter()
            .enumerate()
            .map(|(i, &e)| match i {
                0 => self.init_effort[e],
                _ => self.fresh_effort[hours[i - 1] * n + e],
            })
            .collect();
        let left_effort = hours.last().map_or(self.init_left, |&s| self.fresh_left[s]);
        Scored {
            plan,
            cost,
            pass_effort,
            left_effort,
        }
    }
}

/// The forecast every row is simulated in.
struct Run<'a> {
    weather: &'a [HourWeather],
    tail: &'a [HourWeather],
    deadlines: &'a [bool],
    driveway: Driveway,
    /// What bare ground at the end of the window costs: the same for every row that ends so.
    bare: LeftOver,
}

/// One row of [`Tables`]: segments starting at one state.
struct Row<'a> {
    pass: &'a mut [f64],
    effort: &'a mut [f64],
    ok: &'a mut [bool],
}

impl Row<'_> {
    /// Simulates from `pack` at state `s` to the end. A pass at `s` itself is only possible
    /// when `own_start`. Returns the cost of never passing, what is left at the end, and, when
    /// `own_start`, whether there is something to clear at any state.
    fn fill(
        &mut self,
        mut pack: Pack,
        s: usize,
        own_start: bool,
        run: &Run,
    ) -> (f64, LeftOver, bool) {
        // Nuisance and missed deadlines so far.
        let mut lying = 0.0;
        let mut needs = false;
        for e in s..=run.weather.len() {
            if e > s {
                pack.step(&run.weather[e - 1]);
                lying += nuisance(&pack);
            }
            if e > s || own_start {
                let effort = pass_effort(&pack, run.driveway);
                self.pass[e] = lying + effort;
                self.effort[e] = effort;
                self.ok[e] = any_snow_or_slush(&pack);
                needs |= own_start && something_to_clear(&pack);
            }
            // A pass at a deadline is in time; snow still there after it is not.
            if run.deadlines[e] {
                lying += DEADLINE_PENALTY_MIN * need(&pack);
            }
        }
        // An empty pack goes on the same, whatever it was before.
        let left = if pack.is_empty() {
            run.bare
        } else {
            left_over(&pack, run.tail, run.driveway)
        };
        (lying + left.cost, left, needs)
    }
}
