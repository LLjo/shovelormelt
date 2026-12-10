//! Sanity checks over every scenario: monotonic in snowfall and temperature, and within the
//! CPU budget.

use std::time::{Duration as Elapsed, Instant};

use super::super::scenarios::*;
use super::super::*;

/// The best plan for `f`, as the planner scores it.
fn best(f: &Forecast) -> plan::Scored {
    let i = inputs::Inputs::new(f, now());
    let deadlines = vec![false; i.window + 1];
    plan::search(
        &i.init,
        &i.weather[..i.window],
        &i.weather[i.window..],
        &deadlines,
    )
    .best
}

#[test]
fn more_snowfall_never_lowers_the_total_effort() {
    for (name, f) in all() {
        let mut last = (0.0, 0.0);
        for k in [1.0, 1.2, 1.5, 2.0, 3.0] {
            let b = best(&scaled_snowfall(&f, k));
            // What the planner minimises, and all the shovelling it plans.
            let (cost, effort) = (b.cost, b.effort());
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

/// How far the best plan's cost and effort may drop when more snow is forecast: see
/// "Monotonicity" in `docs/engine.md` for why it can drop at all.
const DROP_TOLERANCE: f64 = 0.02;

#[test]
fn more_future_snowfall_never_lowers_the_cost_of_a_random_forecast() {
    let (mut dropped, mut checked, mut too_far) = (0, 0, Vec::new());
    for seed in 0..300 {
        let f = random_forecast(seed);
        let mut last: Option<(f64, plan::Scored)> = None;
        for k in [1.0, 1.1, 1.25, 1.5, 2.0] {
            let b = best(&scaled_snowfall(&f, k));
            if let Some((lk, l)) = &last {
                checked += 1;
                dropped += usize::from(b.cost < l.cost - 1e-9 || b.effort() < l.effort() - 1e-9);
                if b.cost < l.cost * (1.0 - DROP_TOLERANCE) - 1e-9
                    || b.effort() < l.effort() * (1.0 - DROP_TOLERANCE) - 1e-9
                {
                    too_far.push(format!(
                        "seed {seed}, snowfall x{lk} -> x{k}: cost {:.2} -> {:.2}, effort {:.2} \
                         -> {:.2}, plan {:?} -> {:?}",
                        l.cost,
                        b.cost,
                        l.effort(),
                        b.effort(),
                        l.plan.hours(),
                        b.plan.hours()
                    ));
                }
            }
            last = Some((k, b));
        }
    }
    eprintln!(
        "{dropped} of {checked} steps dropped, {} by more than {DROP_TOLERANCE}",
        too_far.len()
    );
    assert!(too_far.is_empty(), "{}", too_far.join("\n"));
}

#[test]
fn the_plan_clears_everything_unless_passes_run_out() {
    for (name, f) in all() {
        let b = best(&f);
        assert!(
            b.left_effort == 0.0,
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
    // Workers allow 50 ms of CPU per request, and WASM runs slower than native code. This
    // runs unoptimised (cargo test), which is slower still, so passing here leaves margin.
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
