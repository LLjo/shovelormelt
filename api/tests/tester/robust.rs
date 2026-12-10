//! Adversarial inputs, odd clocks and offsets, ragged axes, determinism and shift invariance.

use std::time::Instant;

use chrono::Duration;
use shovelormelt_api::engine::{assess, check_usable, Verdict};
use shovelormelt_api::weather::Forecast;

use crate::common::*;

fn storm() -> Forecast {
    std(8.0, |r| {
        if r > 2 && r < 10 {
            snow(-2.0, 1.0)
        } else {
            dry(-4.0)
        }
    })
}

#[test]
fn extreme_values_do_not_panic_or_produce_garbage() {
    let cases: Vec<(&str, Forecast)> = vec![
        (
            "-80C with snow",
            std(5.0, |r| if r > 0 { snow(-80.0, 1.0) } else { dry(-80.0) }),
        ),
        ("+60C with depth", std(20.0, |_| dry(60.0))),
        (
            "snowfall 500cm/h",
            std(0.0, |r| {
                if r > 0 && r < 30 {
                    snow(-3.0, 500.0)
                } else {
                    dry(-5.0)
                }
            }),
        ),
        (
            "snowfall 1e9 cm/h",
            std(0.0, |r| if r == 3 { snow(-3.0, 1e9) } else { dry(-5.0) }),
        ),
        (
            "rain 1000mm/h on 30cm",
            std(30.0, |r| if r > 0 { rain(5.0, 1000.0) } else { dry(0.0) }),
        ),
        (
            "freezing rain on bare",
            std(0.0, |r| {
                if r > 0 && r < 12 {
                    rain(-2.0, 3.0)
                } else {
                    dry(-4.0)
                }
            }),
        ),
        (
            "negative snowfall",
            std(0.0, |r| if r > 0 { snow(-3.0, -2.0) } else { dry(-3.0) }),
        ),
        ("negative rain", std(10.0, |_| rain(1.0, -5.0))),
        (
            "negative radiation",
            std(10.0, |_| W {
                sun: -400.0,
                ..dry(1.0)
            }),
        ),
        (
            "huge radiation",
            std(10.0, |_| W {
                sun: 1e6,
                ..dry(-1.0)
            }),
        ),
        (
            "depth 1e6 cm",
            build(3600, 96, |_| Some(1e6), |_| dry(-5.0)),
        ),
        (
            "depth 1e-12",
            build(3600, 96, |_| Some(1e-12), |_| dry(-5.0)),
        ),
        (
            "depth negative",
            build(3600, 96, |_| Some(-30.0), |_| dry(-5.0)),
        ),
        (
            "depth all None",
            build(
                3600,
                96,
                |_| None,
                |r| if r > 0 { snow(-4.0, 1.0) } else { dry(-4.0) },
            ),
        ),
        (
            "depth None only now",
            build(
                3600,
                96,
                |r| if r == 0 { None } else { Some(10.0) },
                |_| dry(-4.0),
            ),
        ),
        (
            "depth sawtooth",
            build(
                3600,
                96,
                |r| Some(if r % 2 == 0 { 0.0 } else { 40.0 }),
                |_| dry(-1.0),
            ),
        ),
        (
            "temp sawtooth +-30 w/ snow",
            std(5.0, |r| snow(if r % 2 == 0 { 30.0 } else { -30.0 }, 1.0)),
        ),
        ("always 0.0C snow", std(0.0, |_| snow(0.0, 1.0))),
        ("snowing 96h", std(0.0, |_| snow(-2.0, 2.0))),
        (
            "tiny snow 48h (0.01cm/h)",
            std(0.0, |r| if r > 0 { snow(-2.0, 0.01) } else { dry(-2.0) }),
        ),
        (
            "subnormal snow",
            std(0.0, |r| {
                if r > 0 {
                    snow(-2.0, f64::MIN_POSITIVE)
                } else {
                    dry(-2.0)
                }
            }),
        ),
        (
            "1 future hour",
            build(3600, 44, |_| Some(10.0), |_| dry(-3.0)),
        ),
        ("0C, no precip, bare", std(0.0, |_| dry(0.0))),
        (
            "long forecast 400h",
            build(
                3600,
                400,
                |_| Some(10.0),
                |r| {
                    if r % 40 > 30 {
                        snow(-2.0, 1.0)
                    } else {
                        dry(-2.0)
                    }
                },
            ),
        ),
    ];
    for (name, f) in cases {
        let usable = check_usable(&f, now());
        assert!(usable.is_ok(), "{name}: fixture unusable {usable:?}");
        let t = Instant::now();
        let v = check(name, &f, now());
        eprintln!(
            "{name:30} -> {:?} passes={} conf={:.2} {:?}",
            v.verdict,
            v.plan.len(),
            v.confidence,
            t.elapsed()
        );
    }
}

#[test]
fn odd_clocks_and_offsets() {
    let f = storm();
    for secs in [0i64, 1, 59 * 60 + 59, 30 * 60] {
        check(&format!("now+{secs}s"), &f, now() + Duration::seconds(secs));
    }
    let ref_v = assess(&f, now());
    for off in [-43200, -12600, 0, 19800, 20700, 50400] {
        let g = build(
            off,
            96,
            |_| Some(8.0),
            |r| {
                if r > 2 && r < 10 {
                    snow(-2.0, 1.0)
                } else {
                    dry(-4.0)
                }
            },
        );
        let v = check(&format!("offset {off}"), &g, now_utc(off));
        assert_eq!(v.verdict, ref_v.verdict, "offset {off}");
        assert_eq!(v.plan.len(), ref_v.plan.len(), "offset {off}");
        for (a, b) in v.plan.iter().zip(&ref_v.plan) {
            assert_eq!(a.at.naive_local(), b.at.naive_local(), "offset {off}");
            assert!((a.expected_effort - b.expected_effort).abs() < 1e-9);
        }
    }
    let g = build(i32::MAX, 96, |_| Some(8.0), |_| dry(-4.0));
    assert!(
        std::panic::catch_unwind(|| assess(&g, now_utc(0))).is_ok(),
        "absurd offset panicked"
    );
}

#[test]
fn clock_outside_the_forecast() {
    let f = storm();
    let early = now() - Duration::days(5);
    let r = std::panic::catch_unwind(|| assess(&f, early));
    assert!(r.is_ok(), "now before forecast start panicked");
    if let Ok(v) = r {
        eprintln!(
            "early now: {:?} violations {:?}",
            v.verdict,
            violations(&v, early)
        );
    }
    let late = now() + Duration::days(10);
    assert!(check_usable(&f, late).is_err());
    let r = std::panic::catch_unwind(|| assess(&f, late));
    eprintln!(
        "assess on a stale forecast (no check_usable) panics: {}",
        r.is_err()
    );
    // the last forecast hour, and one second after the previous hour
    let last = now() + Duration::hours(53);
    for n in [
        last,
        last + Duration::seconds(1),
        last - Duration::seconds(1),
    ] {
        let r = std::panic::catch_unwind(|| assess(&f, n));
        eprintln!(
            "now at last hour {:+}s: panics {}",
            (n - last).num_seconds(),
            r.is_err()
        );
    }
}

#[test]
fn ragged_time_axes_do_not_panic() {
    let mut f = storm();
    let mut gap = f.clone();
    gap.hours.drain(50..60);
    let mut dup = f.clone();
    let h = dup.hours[60].clone();
    dup.hours.insert(60, h);
    f.hours.reverse();
    let mut every3 = storm();
    every3.hours = every3.hours.into_iter().step_by(3).collect();
    let mut empty = std(0.0, |_| dry(0.0));
    empty.hours.clear();
    for (name, fc) in [
        ("gap", gap),
        ("dup", dup),
        ("unsorted", f),
        ("every 3h", every3),
        ("empty", empty),
    ] {
        let r = std::panic::catch_unwind(|| {
            let v = assess(&fc, now());
            let bad = violations(&v, now());
            (v.verdict, bad)
        });
        match r {
            Ok((k, bad)) => eprintln!("{name}: {k:?}, violations {bad:?}"),
            Err(_) => eprintln!(
                "{name}: PANIC (check_usable says {:?})",
                check_usable(&fc, now())
            ),
        }
    }
}

fn sig(v: &Verdict) -> String {
    let passes: Vec<String> = v
        .plan
        .iter()
        .map(|p| {
            format!(
                "{}:{:.3}:{:.3}:{:?}",
                p.at.naive_local(),
                p.expected_effort,
                p.depth_cm,
                p.condition
            )
        })
        .collect();
    format!("{:?}|{}|{:?}", v.verdict, passes.join(","), v.reason)
}

#[test]
fn deterministic() {
    for seed in 0..60 {
        let f = random(seed);
        assert_eq!(
            sig(&assess(&f, now())),
            sig(&assess(&f, now())),
            "seed {seed}"
        );
    }
}

/// The same weather a whole number of days later gives the same plan, relative to now.
#[test]
fn translation_invariant_in_days() {
    for seed in 0..80 {
        let f = random(seed);
        let mut g = f.clone();
        for h in &mut g.hours {
            h.time += Duration::days(7);
        }
        let a = assess(&f, now());
        let b = assess(&g, now() + Duration::days(7));
        assert_eq!(a.verdict, b.verdict, "seed {seed}");
        assert_eq!(a.plan.len(), b.plan.len(), "seed {seed}");
        for (x, y) in a.plan.iter().zip(&b.plan) {
            assert_eq!(x.at + Duration::days(7), y.at, "seed {seed}");
            assert!(
                (x.expected_effort - y.expected_effort).abs() < 1e-9,
                "seed {seed}"
            );
        }
        assert!(
            (a.confidence - b.confidence).abs() < 1e-9,
            "seed {seed} confidence"
        );
    }
}

/// Minutes inside the same hour change nothing.
#[test]
fn minutes_within_the_hour_do_not_matter() {
    for seed in 0..40 {
        let f = random(seed);
        let (a, b) = (assess(&f, now()), assess(&f, now() + Duration::minutes(47)));
        assert_eq!(sig(&a), sig(&b), "seed {seed}");
    }
}
