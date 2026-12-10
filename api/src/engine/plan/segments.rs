//! Segment tables: the cost of every stretch between two passes, simulated once, so that
//! scoring a plan is a few additions.

use crate::snowpack::{HourWeather, Pack};

use super::super::effort::{
    left_over, nuisance, pass_effort, pass_possible, worth_clearing, LeftOver, DEADLINE_PENALTY_MIN,
};
use super::{Plan, Scored};

/// Segment costs for one forecast, or their mean over the ensemble. `n` states: 0..n.
/// `init_*` start from the current pack at state 0; `fresh_*[s * n + e]` start from bare
/// ground at state `s`. `*_pass[e]`: snow lying until `e`, then a pass at `e`. `*_stay`: no
/// more passes. `*_ok[e]`: there is enough snow or ice at `e` to plan a pass on. `init_gone`: with no
/// passes at all, the snow is gone by the end of the forecast.
#[derive(Debug, Clone)]
pub(super) struct Tables {
    pub(super) n: usize,
    pub(super) init_pass: Vec<f64>,
    pub(super) init_effort: Vec<f64>,
    pub(super) init_ok: Vec<bool>,
    pub(super) init_stay: f64,
    pub(super) init_left: f64,
    pub(super) init_gone: bool,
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
            init_gone: true,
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
    ) {
        let n = self.n;
        let mut init_row = Row {
            pass: &mut self.init_pass,
            effort: &mut self.init_effort,
            ok: &mut self.init_ok,
        };
        let left;
        (self.init_stay, left) = init_row.fill(*init, 0, true, weather, tail, deadlines);
        (self.init_left, self.init_gone) = (left.effort, left.gone);
        for s in 0..n {
            let r = s * n..(s + 1) * n;
            let mut row = Row {
                pass: &mut self.fresh_pass[r.clone()],
                effort: &mut self.fresh_effort[r.clone()],
                ok: &mut self.fresh_ok[r],
            };
            let left;
            (self.fresh_stay[s], left) = row.fill(Pack::EMPTY, s, false, weather, tail, deadlines);
            self.fresh_left[s] = left.effort;
        }
    }

    /// Adds `other`'s costs and efforts to these, `ok` and `init_gone` aside.
    pub(super) fn add(&mut self, other: &Tables) {
        let add = |a: &mut [f64], b: &[f64]| a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        add(&mut self.init_pass, &other.init_pass);
        add(&mut self.init_effort, &other.init_effort);
        add(&mut self.fresh_pass, &other.fresh_pass);
        add(&mut self.fresh_effort, &other.fresh_effort);
        add(&mut self.fresh_stay, &other.fresh_stay);
        add(&mut self.fresh_left, &other.fresh_left);
        self.init_stay += other.init_stay;
        self.init_left += other.init_left;
    }

    pub(super) fn scale(&mut self, f: f64) {
        for v in [
            &mut self.init_pass,
            &mut self.init_effort,
            &mut self.fresh_pass,
            &mut self.fresh_effort,
            &mut self.fresh_stay,
            &mut self.fresh_left,
        ] {
            v.iter_mut().for_each(|x| *x *= f);
        }
        self.init_stay *= f;
        self.init_left *= f;
    }

    /// The cheapest plan of at most `max_passes` passes whose first pass satisfies `first`,
    /// by dynamic programming over the segments; with `allow_none`, doing nothing competes
    /// too. Passes only go where `*_ok` allows one. Ties go to fewer, earlier passes.
    pub(super) fn cheapest(
        &self,
        max_passes: usize,
        allow_none: bool,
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
                    for e in (s + 1..n).filter(|&e| self.fresh_ok[s * n + e]) {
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
        for a in (0..n).filter(|&a| self.init_ok[a] && first(a)) {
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

/// One row of [`Tables`]: segments starting at one state.
struct Row<'a> {
    pass: &'a mut [f64],
    effort: &'a mut [f64],
    ok: &'a mut [bool],
}

impl Row<'_> {
    /// Simulates from `pack` at state `s` to the end. A pass at `s` itself is only possible
    /// when `own_start`. Returns the cost of never passing, and what is left at the end.
    fn fill(
        &mut self,
        mut pack: Pack,
        s: usize,
        own_start: bool,
        weather: &[HourWeather],
        tail: &[HourWeather],
        deadlines: &[bool],
    ) -> (f64, LeftOver) {
        // Nuisance and missed deadlines so far.
        let mut lying = 0.0;
        for e in s..=weather.len() {
            if e > s {
                pack.step(&weather[e - 1]);
                lying += nuisance(&pack);
            }
            if e > s || own_start {
                let effort = pass_effort(&pack);
                self.pass[e] = lying + effort;
                self.effort[e] = effort;
                self.ok[e] = pass_possible(&pack);
            }
            // A pass at a deadline is in time; snow still there after it is not.
            if deadlines[e] && worth_clearing(&pack) {
                lying += DEADLINE_PENALTY_MIN;
            }
        }
        let left = left_over(&pack, tail);
        (lying + left.cost, left)
    }
}
