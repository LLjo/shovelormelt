//! The driveway's area: more of it never takes less work, and it can change the plan.

use chrono::FixedOffset;

use super::super::scenarios::*;
use super::super::*;

const AREAS: [f64; 5] = [5.0, 20.0, 50.0, 200.0, 2000.0];

fn assess_area(f: &Forecast, area_m2: f64) -> Verdict {
    let prefs = Preferences {
        driveway: Driveway { area_m2 },
        ..Preferences::default()
    };
    assess_with(f, now(), &prefs)
}

fn passes(v: &Verdict) -> Vec<DateTime<FixedOffset>> {
    v.plan.iter().map(|p| p.at).collect()
}

#[test]
fn a_bigger_driveway_never_takes_less_work() {
    for (name, f) in all() {
        let mut last: Option<(f64, f64, Vec<f64>)> = None;
        for area in AREAS {
            let i = inputs::Inputs::new(&f, now(), None);
            let deadlines = vec![false; i.window + 1];
            let driveway = Driveway { area_m2: area };
            let best = plan::search(
                &i.init,
                &i.weather[..i.window],
                &i.weather[i.window..],
                &deadlines,
                driveway,
            )
            .best;
            let hourly: Vec<f64> = assess_area(&f, area)
                .hourly_projection
                .iter()
                .map(|p| p.shovel_effort)
                .collect();
            if let Some((a, effort, before)) = &last {
                assert!(
                    best.effort() >= effort - 1e-9,
                    "{name}: {a} m² takes {effort}, {area} m² takes {}",
                    best.effort()
                );
                for (k, (now, then)) in hourly.iter().zip(before).enumerate() {
                    assert!(
                        now >= &(then - 1e-9),
                        "{name} hour {k}: {a} m² to {area} m²"
                    );
                }
            }
            last = Some((area, best.effort(), hourly));
        }
    }
}

#[test]
fn the_default_driveway_is_the_one_the_constants_are_for() {
    for (name, f) in all() {
        assert_eq!(assess_area(&f, 50.0), assess(&f, now()), "{name}");
    }
}

#[test]
fn the_plan_can_change_with_the_area() {
    // Heavy snow for a day: on a small driveway one pass at the end is the cheapest, on a
    // large one the work dominates and it pays to clear it in small steps.
    let f = heavy_snowfall();
    let (small, large) = (assess_area(&f, 5.0), assess_area(&f, 2000.0));
    assert_ne!(passes(&small), passes(&large));
    assert!(
        large.plan.len() > small.plan.len(),
        "{:?} vs {:?}",
        small.plan,
        large.plan
    );
    // And the work of the plan chosen grows with the area.
    let work = |v: &Verdict| v.plan.iter().map(|p| p.expected_effort).sum::<f64>();
    assert!(work(&large) > 10.0 * work(&small));
}

#[test]
fn a_pass_costs_its_setup_on_any_driveway() {
    // The same snow, a tenth of the area: the work shrinks, the setup of a pass does not.
    let f = steady_freeze();
    let (small, large) = (assess_area(&f, 5.0), assess_area(&f, 50.0));
    let (small, large) = (small.plan[0].expected_effort, large.plan[0].expected_effort);
    assert!(
        small > effort::PASS_OVERHEAD_MIN * 0.9 && small < large,
        "{small} vs {large}"
    );
    assert!(small > large / 10.0, "{small} vs {large}");
}
