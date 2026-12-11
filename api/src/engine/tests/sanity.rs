//! Sanity checks over every scenario: monotonic in snowfall and temperature, and within the
//! CPU budget.

use std::ops::Range;
use std::thread;
use std::time::{Duration as Elapsed, Instant};

use super::super::effort::{
    any_snow_or_slush, need, something_to_clear, without_snowfall, PASS_OVERHEAD_MIN,
};
use super::super::scenarios::*;
use super::super::*;

/// What the planner found for `f`.
fn best(f: &Forecast) -> plan::Outcome {
    best_shoveled(f, None)
}

/// [`best`], the snow cleared at `shoveled_at`.
fn best_shoveled(f: &Forecast, shoveled_at: Option<DateTime<Utc>>) -> plan::Outcome {
    let i = inputs::Inputs::new(f, now(), shoveled_at);
    let deadlines = vec![false; i.window + 1];
    plan::search(
        &i.init,
        &i.weather[..i.window],
        &i.weather[i.window..],
        &deadlines,
        Driveway::default(),
    )
}

/// What each of `plans` costs for `f`, as the planner prices it.
fn plan_costs(f: &Forecast, plans: &[plan::Plan]) -> Vec<f64> {
    let i = inputs::Inputs::new(f, now(), None);
    let deadlines = vec![false; i.window + 1];
    plan::costs(
        &i.init,
        &i.weather[..i.window],
        &i.weather[i.window..],
        &deadlines,
        plans,
        Driveway::default(),
    )
}

/// Doing nothing, every plan of one pass, and `count` random plans of two to four passes,
/// on `states` states.
fn some_plans(seed: u64, states: usize, count: usize) -> Vec<plan::Plan> {
    let mut rng = Lcg(!seed);
    let mut plans = vec![plan::Plan::NONE];
    plans.extend((0..states).map(|a| plan::Plan::of(&[a])));
    plans.extend((0..count).map(|_| {
        let passes = 2 + (rng.uniform() * 3.0) as usize;
        let mut hours: Vec<usize> = (0..passes)
            .map(|_| (rng.uniform() * states as f64) as usize)
            .collect();
        hours.sort_unstable();
        hours.dedup();
        plan::Plan::of(&hours)
    }));
    plans
}

/// `check` on every seed, spread over the cores: the sweeps below simulate thousands of
/// forecasts.
fn on_all_cores<T: Send>(seeds: Range<u64>, check: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let seeds: Vec<u64> = seeds.collect();
    let cores = thread::available_parallelism().map_or(1, |n| n.get());
    let check = &check;
    thread::scope(|s| {
        let runs: Vec<_> = seeds
            .chunks(seeds.len().div_ceil(cores).max(1))
            .map(|chunk| s.spawn(move || chunk.iter().map(|&seed| check(seed)).collect::<Vec<T>>()))
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().expect("a check failed"))
            .collect()
    })
}

/// The random forecasts the monotonicity sweeps run on. Earlier versions of the model were
/// tuned while looking at seeds 0..300 and 1000..1600, so these are others.
const SEEDS: Range<u64> = 20_000..22_000;
/// The snowfall after now is multiplied by each of these in turn.
const SNOWFALL_STEPS: [f64; 7] = [1.0, 1.05, 1.1, 1.25, 1.5, 2.0, 3.0];
/// How far a cost may drop when more snow is forecast: this share of the cost, or of a
/// pass's overhead when the cost is smaller. See "Monotonicity" in `docs/engine.md`.
const DROP_TOLERANCE: f64 = 0.02;

/// How far `after` is below `before`, as a share of `before` or of a pass's overhead,
/// whichever is more. Negative when it rose.
fn drop(before: f64, after: f64) -> f64 {
    (before - after) / before.max(PASS_OVERHEAD_MIN)
}

/// The biggest drop seen, and where.
#[derive(Default)]
struct Worst(f64, String);

impl Worst {
    fn see(&mut self, drop: f64, at: impl FnOnce() -> String) {
        if drop > self.0 {
            *self = Worst(drop, at());
        }
    }

    fn of(all: impl IntoIterator<Item = Worst>) -> Worst {
        all.into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or_default()
    }
}

#[test]
fn more_snowfall_never_lowers_the_total_effort() {
    for (name, f) in all() {
        let mut last = (0.0, 0.0);
        for k in [1.0, 1.2, 1.5, 2.0, 3.0] {
            let o = best(&scaled_snowfall(&f, k));
            // The least any plan costs, and all the shovelling the chosen plan takes.
            let (cost, effort) = (o.least_cost, o.best.effort());
            assert!(
                cost >= last.0 - 1e-9,
                "{name} x{k}: cost {cost} < {}",
                last.0
            );
            assert!(
                effort >= last.1 - 1e-9,
                "{name} x{k}: effort {effort} < {}",
                last.1
            );
            last = (cost, effort);
        }
    }
}

#[test]
fn more_snowfall_after_a_users_pass_never_lowers_the_cost() {
    // Snowfall from 6 h ago on scaled up: what fell since the pass, and what is still to come.
    let shoveled = now() - chrono::Duration::hours(6);
    for (name, f) in all() {
        let mut last = 0.0;
        for k in [1.0, 1.2, 1.5, 2.0, 3.0] {
            let mut f = f.clone();
            for h in f.hours.iter_mut().filter(|h| h.time > local(10, 12)) {
                h.snowfall_cm *= k;
            }
            let cost = best_shoveled(&f, Some(shoveled)).least_cost;
            assert!(cost >= last - 1e-9, "{name} x{k}: cost {cost} < {last}");
            last = cost;
        }
    }
}

#[test]
fn every_plan_costs_more_with_more_future_snowfall() {
    // The plans compete as a fixed set, so if each one's cost rises with the snowfall, the
    // cheapest one's does too.
    let worst = on_all_cores(22_000..22_200, |seed| {
        let f = random_forecast(seed);
        let plans = some_plans(seed, inputs::Inputs::new(&f, now(), None).window + 1, 200);
        let mut worst = Worst::default();
        let mut last: Option<(f64, Vec<f64>)> = None;
        for k in SNOWFALL_STEPS {
            let costs = plan_costs(&scaled_snowfall(&f, k), &plans);
            if let Some((lk, before)) = &last {
                for ((p, b), a) in plans.iter().zip(before).zip(&costs) {
                    worst.see(drop(*b, *a), || {
                        format!(
                            "seed {seed}, x{lk} -> x{k}: {:?} {b:.2} -> {a:.2}",
                            p.hours()
                        )
                    });
                }
            }
            last = Some((k, costs));
        }
        worst
    });
    let worst = Worst::of(worst);
    eprintln!(
        "worst drop of a plan's cost: {:.2} % ({})",
        100.0 * worst.0,
        worst.1
    );
    assert!(worst.0 <= DROP_TOLERANCE, "{}", worst.1);
}

#[test]
fn the_search_finds_the_cheapest_plan_and_chooses_within_its_rules() {
    on_all_cores(23_000..23_050, |seed| {
        for k in [1.0, 2.0] {
            let f = scaled_snowfall(&random_forecast(seed), k);
            let o = best(&f);
            let b = &o.best;
            let i = inputs::Inputs::new(&f, now(), None);
            let snowing = plan::snowing(&i.weather[..i.window], &i.weather[i.window..]);
            let plans = some_plans(seed, i.window + 1, 100);
            let costs = plan_costs(&f, &plans);
            let own = plan_costs(&f, &[b.plan])[0];
            assert!(
                (own - b.cost).abs() < 1e-9,
                "seed {seed}: {own} != {}",
                b.cost
            );
            let waits = |p: &plan::Plan| {
                (p.hours().iter()).all(|&h| snowing[h] != plan::StillFalling::Snow)
            };
            // The plan chosen passes only where the forecast as is has more than a trace of
            // snow, ice or slush.
            let on_snow = |p: &plan::Plan| {
                let (before, _) = plan::replay(&i.init, &i.weather[..i.window], p);
                before.iter().all(any_snow_or_slush)
            };
            assert!(on_snow(&b.plan), "seed {seed}: {:?}", b.plan.hours());
            // Snow that, left alone, never needs a pass in the forecast as is is left.
            let dry = i.weather[i.window..].iter().map(without_snowfall);
            let (mut pack, mut light) = (i.init, !something_to_clear(&i.init));
            for (k, w) in i.weather[..i.window].iter().copied().chain(dry).enumerate() {
                pack.step(&w);
                light &= k >= i.window || !something_to_clear(&pack);
            }
            let light = light && need(&pack) == 0.0;
            assert!(!light || b.plan.is_empty(), "seed {seed}");
            let within =
                (1.0 + plan::LEAVE_WITHIN.max(plan::FEWER_WITHIN)) * (1.0 + plan::LATER_WITHIN);
            for (p, c) in plans.iter().zip(costs) {
                let at = || {
                    format!(
                        "seed {seed}: {:?} costs {c}, {:?} {}",
                        p.hours(),
                        b.plan.hours(),
                        b.cost
                    )
                };
                assert!(o.least_cost <= c + 1e-9, "{}", at());
                // The choice costs about as much as a plan on snow that waits for the snow to
                // stop, or less; if it shovels while snow falls, it saves enough over that plan.
                if waits(p) && on_snow(p) && !light {
                    assert!(b.cost <= within * c + 1e-9, "{}", at());
                    let enough = (plan::SNOWING_SAVING * c).min(PASS_OVERHEAD_MIN);
                    if !waits(&b.plan) {
                        assert!(b.cost <= c - enough + 1e-9, "{}", at());
                    }
                }
            }
        }
    });
}

#[test]
fn more_future_snowfall_never_lowers_the_cost_of_a_random_forecast() {
    let start = Instant::now();
    let found = on_all_cores(SEEDS, |seed| {
        let f = random_forecast(seed);
        let (mut cost, mut chosen, mut effort, mut traded) = Default::default();
        let mut last: Option<(f64, plan::Outcome)> = None;
        for k in SNOWFALL_STEPS {
            let o = best(&scaled_snowfall(&f, k));
            if let Some((lk, lo)) = &last {
                let (l, b) = (&lo.best, &o.best);
                let at = || {
                    format!(
                        "seed {seed}, x{lk} -> x{k}: least cost {:.2} -> {:.2}, cost {:.2} -> \
                         {:.2}, effort {:.2} -> {:.2}, plan {:?} -> {:?}",
                        lo.least_cost,
                        o.least_cost,
                        l.cost,
                        b.cost,
                        l.effort(),
                        b.effort(),
                        l.plan.hours(),
                        b.plan.hours()
                    )
                };
                Worst::see(&mut cost, drop(lo.least_cost, o.least_cost), at);
                // The plan chosen can cost less once more snow makes a dearer, simpler plan
                // give way to the cheapest: reported, not checked.
                Worst::see(&mut chosen, drop(l.cost, b.cost), at);
                // A plan that lets the snow lie longer can win with less shovelling, as long
                // as its cost is higher. The same plan never takes less.
                let effort_drop = drop(l.effort(), b.effort());
                if b.plan == l.plan {
                    Worst::see(&mut effort, effort_drop, at);
                } else {
                    Worst::see(&mut traded, effort_drop, at);
                }
            }
            last = Some((k, o));
        }
        (cost, chosen, effort, traded)
    });
    let mut all = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (c, h, e, t) in found {
        all.0.push(c);
        all.1.push(h);
        all.2.push(e);
        all.3.push(t);
    }
    let (cost, chosen, effort, traded) = (
        Worst::of(all.0),
        Worst::of(all.1),
        Worst::of(all.2),
        Worst::of(all.3),
    );
    eprintln!(
        "{} forecasts in {:?}. Worst drop of the least cost: {:.2} % ({}); of the chosen \
         plan's cost: {:.2} % ({}); of its effort, same plan: {:.2} % ({}); of its effort, \
         another plan: {:.2} % ({})",
        SEEDS.end - SEEDS.start,
        start.elapsed(),
        100.0 * cost.0,
        cost.1,
        100.0 * chosen.0,
        chosen.1,
        100.0 * effort.0,
        effort.1,
        100.0 * traded.0,
        traded.1
    );
    assert!(cost.0 <= DROP_TOLERANCE, "{}", cost.1);
    assert!(effort.0 <= DROP_TOLERANCE, "{}", effort.1);
}

#[test]
fn a_pass_is_never_on_0_cm() {
    // Passes are described over the ensemble, and can go where the forecast as is has
    // almost nothing.
    on_all_cores(24_000..24_500, |seed| {
        let v = assess(&random_forecast(seed), now());
        let passes = v
            .plan
            .iter()
            .chain(v.alternatives.iter().flat_map(|a| &a.plan));
        for p in passes {
            assert!(p.depth_cm >= MIN_PASS_DEPTH_CM, "seed {seed}: {p:?}");
        }
        assert!(
            !v.reason.contains(" 0 cm") && !v.reason.contains(" 0.0 cm"),
            "seed {seed}: {}",
            v.reason
        );
    });
}

#[test]
fn a_plan_that_shovels_clears_everything_unless_passes_run_out() {
    // A plan that leaves the snow leaves its clearing for later: light snow is swept some day.
    for (name, f) in all() {
        let b = best(&f).best;
        assert!(
            b.plan.is_empty() || b.left_effort == 0.0,
            "{name}: {} effort left at the end",
            b.left_effort
        );
    }
}

#[test]
fn a_colder_forecast_never_makes_a_melt_more_likely() {
    for (name, f) in all() {
        // From 3 °C warmer to 3 °C colder: once it does not melt, colder never melts.
        let melts: Vec<bool> = (-6..=6)
            .rev()
            .map(|i| {
                assess(&shifted(&f, i as f64 * 0.5), now()).verdict == VerdictKind::SkipItMelts
            })
            .collect();
        assert!(
            melts.windows(2).all(|w| w[0] || !w[1]),
            "{name}: melts from warm to cold {melts:?}"
        );
    }
}

#[test]
fn a_verdict_fits_the_cpu_budget() {
    // Workers allow 50 ms of CPU per request, and WASM runs slower than native code. `cargo
    // test` builds with little optimisation (Cargo.toml) and runs the other tests alongside,
    // which is slower still, so passing here leaves margin.
    let mut slowest = Elapsed::ZERO;
    for (name, f) in all() {
        let start = Instant::now();
        let runs = 3;
        for _ in 0..runs {
            assess(&f, now());
        }
        let each = start.elapsed() / runs;
        eprintln!("{name}: {each:?} per verdict");
        slowest = slowest.max(each);
    }
    let budget = if cfg!(debug_assertions) { 50 } else { 10 };
    assert!(
        slowest < Elapsed::from_millis(budget),
        "slowest verdict took {slowest:?}"
    );
}
