//! The product owner's examples rebuilt from scratch and jittered, and the CPU budget.

use std::time::Instant;

use shovelormelt_api::engine::{assess, Verdict, VerdictKind};
use shovelormelt_api::weather::Forecast;

use crate::common::*;

#[test]
fn steady_freeze_with_snow_says_shovel_and_no_snow_says_no_snow() {
    let v = check("freeze", &std(10.0, |_| dry(-6.0)), now());
    assert!(
        matches!(v.verdict, VerdictKind::ShovelNow | VerdictKind::ShovelLater),
        "{:?} {}",
        v.verdict,
        v.reason
    );
    let v = check("bare", &std(0.0, |_| dry(-6.0)), now());
    assert_eq!(v.verdict, VerdictKind::NoSnow, "{}", v.reason);
    let v = check("bare mild", &std(0.0, |_| dry(5.0)), now());
    assert_eq!(v.verdict, VerdictKind::NoSnow, "{}", v.reason);
}

fn run(
    name: &str,
    n: usize,
    r: &mut Rng,
    mk: &dyn Fn(&mut Rng) -> Forecast,
    ok: &dyn Fn(&Verdict) -> bool,
) -> (usize, usize) {
    let (mut good, mut example) = (0, String::new());
    for _ in 0..n {
        let v = check(name, &mk(r), now());
        if ok(&v) {
            good += 1;
        } else if example.is_empty() {
            example = format!("{:?} {:?} -- {}", v.verdict, rel_hours(&v), v.reason);
        }
    }
    eprintln!("scenario {name}: {good}/{n} {example}");
    (good, n)
}

/// The scenarios, with random temperatures and amounts. The intuitive plan must hold across
/// the jitter.
#[test]
fn product_scenarios_hold_under_jitter() {
    let mut r = Rng(7);
    let mut res = vec![];
    res.push((
        "wet_then_freeze",
        run(
            "wet_then_freeze",
            100,
            &mut r,
            &|r| {
                let wet = (-0.3 + r.u()).min(0.4);
                let amt = 1.0 + r.u() * 1.5;
                let frz = -4.0 - r.u() * 6.0;
                std(0.0, move |rel| match rel {
                    1..=4 => snow(wet, amt),
                    x if x >= 6 => dry(frz),
                    _ => dry(wet),
                })
            },
            &|v| {
                matches!(v.verdict, VerdictKind::ShovelNow | VerdictKind::ShovelLater)
                    && rel_hours(v).iter().all(|&h| h <= 8)
            },
        ),
    ));
    res.push((
        "powder_then_mild",
        run(
            "powder_then_mild",
            100,
            &mut r,
            &|r| {
                let d = 8.0 + r.u() * 12.0;
                let mild = 0.3 + r.u() * 0.9;
                std(d, move |rel| match rel {
                    11..=26 => dry(mild),
                    x if x > 26 => dry(-3.0),
                    _ => dry(-7.0),
                })
            },
            &|v| {
                matches!(v.verdict, VerdictKind::ShovelNow | VerdictKind::ShovelLater)
                    && rel_hours(v).first().is_some_and(|&h| h <= 11)
            },
        ),
    ));
    res.push((
        "melts_away",
        run(
            "melts_away",
            100,
            &mut r,
            &|r| {
                let d = 2.0 + r.u() * 8.0;
                let warm = 5.0 + r.u() * 6.0;
                std(d, move |rel| {
                    if rel >= 3 {
                        W {
                            sun: if (8..14).contains(&(rel % 24)) {
                                150.0
                            } else {
                                0.0
                            },
                            ..rain(warm, 0.8)
                        }
                    } else {
                        dry(warm)
                    }
                })
            },
            &|v| v.verdict == VerdictKind::SkipItMelts,
        ),
    ));
    res.push((
        "slush_then_snow",
        run(
            "slush_then_snow",
            100,
            &mut r,
            &|r| {
                let d = 6.0 + r.u() * 10.0;
                let amt = 0.8 + r.u();
                std(d, move |rel| match rel {
                    -20..=0 => rain(3.0, 1.0),
                    1..=6 => snow(-1.0, amt),
                    x if x > 6 => dry(-6.0),
                    _ => dry(-2.0),
                })
            },
            &|v| v.verdict == VerdictKind::ShovelNow,
        ),
    ));
    res.push((
        "snow_until_afternoon",
        run(
            "snow_until_afternoon",
            100,
            &mut r,
            &|r| {
                let start = 2 + (r.u() * 4.0) as i64;
                let rate = 0.4 + r.u() * 0.6;
                let t = -2.0 - r.u() * 3.0;
                std(0.0, move |rel| {
                    if rel >= start && rel <= 21 {
                        snow(t, rate)
                    } else {
                        dry(-5.0)
                    }
                })
            },
            &|v| rel_hours(v).last().is_some_and(|&h| h >= 21),
        ),
    ));
    res.push((
        "heavy_two_passes",
        run(
            "heavy_two_passes",
            100,
            &mut r,
            &|r| {
                let rate = 1.2 + r.u();
                let t = -2.0 - r.u() * 5.0;
                std(0.0, move |rel| {
                    if (1..=30).contains(&rel) {
                        snow(t, rate)
                    } else {
                        dry(-6.0)
                    }
                })
            },
            &|v| v.plan.len() >= 2,
        ),
    ));
    let weak: Vec<_> = res.iter().filter(|(_, (g, n))| g * 100 < n * 90).collect();
    assert!(weak.is_empty(), "scenarios under 90%: {weak:?}");
}

fn bench(name: &str, f: &Forecast, runs: u32) -> f64 {
    let _ = assess(f, now());
    let t = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(assess(std::hint::black_box(f), now()));
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
    eprintln!("PERF {name:30} {ms:7.3} ms");
    ms
}

/// Native timings of the worst forecasts I could build. Run with --release.
#[test]
fn perf_worst_cases() {
    let mut worst = (0.0f64, String::new());
    let cases: Vec<(&str, Forecast)> = vec![
        ("heavy snow 96h", std(0.0, |_| snow(-2.0, 2.0))),
        (
            "heavy snow 96h at 0C on 30cm",
            std(30.0, |_| snow(0.0, 2.0)),
        ),
        (
            "sleet flipping T",
            std(15.0, |r| W {
                snow: 1.0,
                rain: 1.0,
                sun: 100.0,
                ..dry(if r % 3 == 0 { 1.0 } else { -1.0 })
            }),
        ),
        (
            "deep pack 100cm melt/freeze",
            std(100.0, |r| {
                let h = r.rem_euclid(24);
                W {
                    sun: if (8..15).contains(&h) { 400.0 } else { 0.0 },
                    ..dry(if (8..18).contains(&h) { 3.0 } else { -4.0 })
                }
            }),
        ),
        (
            "diurnal snow+rain",
            std(10.0, |r| W {
                snow: if r % 5 == 0 { 1.5 } else { 0.0 },
                rain: if r % 7 == 0 { 2.0 } else { 0.0 },
                sun: 200.0,
                ..dry(((r as f64) * 0.5).sin() * 4.0)
            }),
        ),
    ];
    for (n, f) in &cases {
        let ms = bench(n, f, 20);
        if ms > worst.0 {
            worst = (ms, n.to_string());
        }
    }
    let mut slow = (0.0f64, 0u64);
    for seed in 0..300u64 {
        let f = random(seed);
        let t = Instant::now();
        let _ = assess(&f, now());
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if ms > slow.0 {
            slow = (ms, seed);
        }
    }
    eprintln!(
        "PERF slowest random seed {}: {:.3} ms (one call)",
        slow.1, slow.0
    );
    if slow.0 > worst.0 {
        worst = (slow.0, format!("seed {}", slow.1));
    }
    eprintln!("PERF worst = {} {:.3} ms", worst.1, worst.0);
    let budget = if cfg!(debug_assertions) { 200.0 } else { 15.0 };
    assert!(worst.0 < budget, "{worst:?}");
}

/// Searches for the slowest forecast: flipping sleet at several periods and depths, then
/// 3,000 random seeds. Prints the worst; the budget is 50 ms on Workers, so native release
/// should stay far below it.
#[test]
fn perf_search_for_the_slowest() {
    let mut worst = (0.0f64, String::new());
    let mut time = |name: String, f: &Forecast| {
        let t = Instant::now();
        std::hint::black_box(assess(f, now()));
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if ms > worst.0 {
            worst = (ms, name);
        }
    };
    for period in [2i64, 3, 4, 5, 6, 8] {
        for depth in [0.0, 15.0, 60.0] {
            for hot in [0.5, 1.0, 2.0] {
                let f = std(depth, move |r| W {
                    snow: 1.0,
                    rain: 1.0,
                    sun: 100.0,
                    ..dry(if r.rem_euclid(period) == 0 { hot } else { -hot })
                });
                time(format!("sleet p{period} d{depth} t{hot}"), &f);
            }
        }
    }
    for seed in 0..3000u64 {
        time(format!("seed {seed}"), &random(seed));
    }
    eprintln!("PERF slowest found: {} {:.3} ms", worst.1, worst.0);
    assert!(
        worst.0 < if cfg!(debug_assertions) { 200.0 } else { 15.0 },
        "{worst:?}"
    );
}
