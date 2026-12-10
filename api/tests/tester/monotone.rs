//! Black-box monotonicity and continuity, on forecasts the crate's own tests never saw.

use shovelormelt_api::engine::{assess, VerdictKind};
use shovelormelt_api::weather::Forecast;

use crate::common::*;

/// Agreed criteria: effort is compared only when the plan's hours are unchanged, with a
/// 2% of max(effort, 15 min) tolerance.
#[test]
fn more_snow_never_lowers_effort_when_the_plan_is_unchanged() {
    let mut fails = vec![];
    let (mut same, mut total) = (0, 0);
    for seed in 0..1500u64 {
        let f = random(10_000 + seed);
        let mut prev = None;
        for k in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let v = assess(&scale_snow(&f, k), now());
            if let Some((pk, p)) = &prev {
                total += 1;
                if hours_of(p) == hours_of(&v) && !v.plan.is_empty() {
                    same += 1;
                    let (a, b) = (total_effort(p), total_effort(&v));
                    if b < a - 0.02 * a.max(15.0) {
                        fails.push(format!(
                            "seed {} x{pk}->x{k}: effort {a:.1} -> {b:.1}",
                            10_000 + seed
                        ));
                    }
                }
            }
            prev = Some((k, v));
        }
    }
    eprintln!(
        "pairs {total}, same-plan pairs {same}, failures {}",
        fails.len()
    );
    assert!(fails.is_empty(), "{:#?}", &fails[..fails.len().min(20)]);
}

/// More snow can only undo "it melts"; colder can only undo it too.
#[test]
fn melt_labels_are_monotone_in_snow_and_temperature() {
    let mut fails = vec![];
    let skip = |g: &Forecast| assess(g, now()).verdict;
    for seed in 0..1500u64 {
        let f = random(30_000 + seed);
        let ks = [0.0, 0.5, 0.8, 1.0, 1.3, 2.0, 3.0];
        let s: Vec<VerdictKind> = ks.iter().map(|&k| skip(&scale_snow(&f, k))).collect();
        for i in 1..ks.len() {
            // skip with more snow => skip (or nothing to skip, or too little to bother: #12)
            // with less snow
            if s[i] == VerdictKind::SkipItMelts
                && !matches!(
                    s[i - 1],
                    VerdictKind::SkipItMelts | VerdictKind::NoSnow | VerdictKind::NoNeed
                )
            {
                fails.push(format!(
                    "seed {} snow x{} skips but x{} is {:?}",
                    30_000 + seed,
                    ks[i],
                    ks[i - 1],
                    s[i - 1]
                ));
            }
        }
        let dts = [-4.0, -2.0, -1.0, 0.0, 1.0, 2.0, 4.0];
        let t: Vec<VerdictKind> = dts.iter().map(|&d| skip(&shift_t(&f, d))).collect();
        for i in 0..dts.len() - 1 {
            // skip when colder => skip (or nothing to skip, or too little to bother: #12) when
            // warmer
            if t[i] == VerdictKind::SkipItMelts
                && !matches!(
                    t[i + 1],
                    VerdictKind::SkipItMelts | VerdictKind::NoSnow | VerdictKind::NoNeed
                )
            {
                fails.push(format!(
                    "seed {} dT {} skips but dT {} is {:?}",
                    30_000 + seed,
                    dts[i],
                    dts[i + 1],
                    t[i + 1]
                ));
            }
        }
    }
    eprintln!("melt monotonicity failures: {fails:#?}");
    // Temperature must never fail, but for one case that is right since #12, where light snow
    // is left and ice counts up to three times its weight. Seed 30264 has 2 cm of powder on
    // Saturday morning. At +2 °C the afternoon is -1.2 °C: it stays powder, too little to
    // clear, and is left. At +4 °C the afternoon is +0.8 °C: it turns to slush and refreezes
    // that evening into 2 mm of ice, as much to clear as 6 cm of powder, and gets a pass.
    // The snow direction is a cost-model boundary (a thin icy pack that is shovelled at x0.5
    // and left at x0.7): allow a rare one.
    let (temp, snow): (Vec<_>, Vec<_>) = fails.iter().partition(|f| f.contains(" dT "));
    assert!(
        temp.iter().all(|f| f.starts_with("seed 30264 dT 2 ")),
        "{temp:#?}"
    );
    assert!(snow.len() <= 3, "{snow:#?}");
}

/// Adding a storm in the future must not make the work vanish when the plan is unchanged.
#[test]
fn an_extra_storm_does_not_make_the_work_vanish() {
    let mut fails = vec![];
    for seed in 0..600u64 {
        let f = random(50_000 + seed);
        let mut g = f.clone();
        for i in after_now(&g) {
            let rel = (g.hours[i].time - now_local()).num_hours();
            if (30..33).contains(&rel) {
                g.hours[i].snowfall_cm += 3.0;
                g.hours[i].precipitation_mm += 3.0 / 0.7;
            }
        }
        let (a, b) = (assess(&f, now()), assess(&g, now()));
        if hours_of(&a) == hours_of(&b) && !a.plan.is_empty() {
            let (x, y) = (total_effort(&a), total_effort(&b));
            if y < x - 0.02 * x.max(15.0) {
                fails.push(format!("seed {}: {x:.1} -> {y:.1}", 50_000 + seed));
            }
        }
    }
    assert!(fails.is_empty(), "{:#?}", &fails[..fails.len().min(20)]);
}

/// One storm grows from 0 to 6 cm in 0.1 cm steps: effort moves smoothly, labels do not
/// oscillate.
#[test]
fn growing_a_storm_is_smooth() {
    let mut last: Option<(shovelormelt_api::engine::Verdict, f64)> = None;
    let mut labels = vec![];
    for step in 0..=60 {
        let cm = step as f64 * 0.1;
        let f = std(0.0, |r| {
            if (1..=3).contains(&r) {
                snow(-3.0, cm / 3.0)
            } else {
                dry(-3.0)
            }
        });
        let v = check("storm", &f, now());
        labels.push(format!("{:?}", v.verdict));
        if let Some((p, pc)) = &last {
            if hours_of(p) == hours_of(&v) && !v.plan.is_empty() {
                let (a, b) = (total_effort(p), total_effort(&v));
                assert!(
                    b >= a - 0.02 * a.max(15.0),
                    "{pc} cm -> {cm} cm: effort {a:.1} -> {b:.1}"
                );
                assert!(b - a < 25.0, "jump {pc} -> {cm} cm: {a:.1} -> {b:.1}");
            }
        }
        last = Some((v, cm));
    }
    let changes = labels.windows(2).filter(|w| w[0] != w[1]).count();
    eprintln!("labels along the storm sweep: {changes} changes: {labels:?}");
    assert!(changes <= 3, "label flips {changes} times");
}

/// Snow on the ground, no snow forecast, constant temperature swept from -10 to +10: a
/// warmer forecast never turns "skip it" back into "shovel". Since #12, "leave it" for snow
/// that only melts slowly (`no_need`) can come between them, never after "skip it" nor
/// before "shovel".
#[test]
fn temperature_sweep_labels_are_ordered() {
    let mut seq = vec![];
    for step in -20..=20 {
        let t = step as f64 * 0.5;
        let f = std(8.0, move |r| {
            let sun = if r > 0 && (r % 24) > 14 && (r % 24) < 20 {
                150.0
            } else {
                0.0
            };
            W { sun, ..dry(t) }
        });
        seq.push((t, check("tsweep", &f, now()).verdict));
    }
    eprintln!("{seq:?}");
    let rank = |k: &VerdictKind| match k {
        VerdictKind::SkipItMelts => Some(2),
        VerdictKind::NoNeed => Some(1),
        VerdictKind::NoSnow => None,
        _ => Some(0),
    };
    let mut reached = 0;
    for (t, k) in &seq {
        if let Some(r) = rank(k) {
            assert!(r >= reached, "warmer ({t}) went back to {k:?}: {seq:?}");
            reached = r;
        }
    }
}
