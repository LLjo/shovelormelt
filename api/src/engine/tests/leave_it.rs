//! Leaving the snow is always a plan, and wins when clearing it saves too little; light snow
//! is not worth a pass; a pass while snow is still falling has to save enough, and flurries
//! are not worth waiting for; no pass goes where the forecast as is shows nothing; rejected
//! plans with the chosen plan's effort are not shown (#12).

use chrono::{Duration, FixedOffset, NaiveDateTime, TimeZone};

use super::super::plan::{SAME_EFFORT, SNOW_STOP_HOURS};
use super::super::scenarios::*;
use super::super::*;
use super::assert_well_formed;
use crate::weather;

/// Open-Meteo's answer for Bollnäs (61.35, 16.39), fetched at 21:50 local on Thu 2026-12-10:
/// 3 cm on the ground from the night before, then 1.9 cm of snowfall from midnight to 14:00
/// on Friday at -4.9 to -0.4 °C, and dry and cold after.
const BOLLNAS: &str = include_str!("../../../fixtures/open-meteo-bollnas.json");

fn bollnas() -> Forecast {
    weather::parse_forecast(BOLLNAS).expect("a real Open-Meteo answer")
}

/// `day` and `hour` in December 2026 in Bollnäs (UTC+1), as UTC.
fn bollnas_time(day: u32, hour: u32) -> DateTime<Utc> {
    FixedOffset::east_opt(3600)
        .unwrap()
        .from_local_datetime(&local(day, hour))
        .unwrap()
        .with_timezone(&Utc)
}

/// Whether the forecast as is has snowfall in the hours after `t`: snow still falling.
fn still_snowing(f: &Forecast, t: NaiveDateTime) -> bool {
    let until = t + Duration::hours(SNOW_STOP_HOURS as i64);
    f.hours
        .iter()
        .filter(|h| h.time > t && h.time <= until)
        .any(|h| h.snowfall_cm > 0.0)
}

/// No rejected plan shown takes about the same effort as the chosen one.
fn assert_alternatives_differ(v: &Verdict) {
    let effort: f64 = v.plan.iter().map(|p| p.expected_effort).sum();
    for a in &v.alternatives {
        let gap = (a.expected_effort - effort).abs();
        assert!(
            gap > SAME_EFFORT * a.expected_effort.max(effort),
            "{a:?} takes about the {effort} min of the plan"
        );
    }
}

#[test]
fn bollnas_is_left_or_shovelled_once_the_snow_stops() {
    let f = bollnas();
    // From the afternoon before the snowfall to its last hours.
    for (day, hour) in [(10, 16), (10, 19), (10, 22), (11, 3), (11, 7), (11, 10)] {
        let v = assess(&f, bollnas_time(day, hour));
        assert_well_formed(&v);
        let at = format!("{day} Dec {hour}:00: {:?}: {}", v.verdict, v.reason);
        match v.plan.as_slice() {
            [] => assert!(
                matches!(v.verdict, VerdictKind::NoNeed | VerdictKind::SkipItMelts),
                "{at}"
            ),
            [pass] => {
                // The last snow falls in the hour to 14:00 on Friday.
                assert!(pass.at.naive_local() >= local(11, 14), "{at}");
                assert!(!still_snowing(&f, pass.at.naive_local()), "{at}");
                assert!(pass.snow_stops, "{at}");
            }
            passes => panic!("{at}: {passes:?}"),
        }
        assert_alternatives_differ(&v);
    }
}

#[test]
fn light_powder_needs_no_shovel() {
    let v = assess(&light_powder(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoNeed, "{}", v.reason);
    assert!(v.melt_by.is_none());
    assert!(
        v.reason.contains("light powder") && v.reason.contains("a broom will do"),
        "{}",
        v.reason
    );
    assert_alternatives_differ(&v);
}

#[test]
fn light_snow_in_a_freeze_is_left_and_more_is_shovelled() {
    // One hour of snowfall tonight, then dry at -5 °C for days.
    let snowfall = |cm: f64| {
        fixture(
            |_| Some(0.0),
            move |rel, _| match rel {
                3 => snow(-5.0, cm),
                _ => dry(-5.0),
            },
        )
    };
    for cm in [0.3, 1.0, 1.5, 2.0] {
        let v = assess(&snowfall(cm), now());
        assert_well_formed(&v);
        assert!(v.plan.is_empty(), "{cm} cm: {}", v.reason);
        let expected = if cm < 0.7 {
            VerdictKind::NoSnow
        } else {
            VerdictKind::NoNeed
        };
        assert_eq!(v.verdict, expected, "{cm} cm: {}", v.reason);
    }
    for cm in [3.5, 6.0] {
        let v = assess(&snowfall(cm), now());
        assert_well_formed(&v);
        assert_eq!(v.plan.len(), 1, "{cm} cm: {}", v.reason);
        assert!(!still_snowing(&snowfall(cm), v.plan[0].at.naive_local()));
    }
}

#[test]
fn a_thin_glaze_still_counts() {
    // 0.6 mm of freezing drizzle on bare ground: far less than powder that needs a pass, and
    // still more than a trace.
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            2..=3 => rain(-1.0, 0.3),
            _ => dry(-5.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_ne!(v.verdict, VerdictKind::NoSnow, "{}", v.reason);
}

#[test]
fn no_alternative_takes_the_plans_effort() {
    // All of each plan's shovelling, what is left at the end included.
    for seed in 25_000..25_300 {
        let f = random_forecast(seed);
        let i = inputs::Inputs::new(&f, now(), None);
        let o = plan::search(
            &i.init,
            &i.weather[..i.window],
            &i.weather[i.window..],
            &vec![false; i.window + 1],
            Driveway::default(),
        );
        let effort = o.best.effort();
        for (_, a) in &o.alternatives {
            let gap = (a.effort() - effort).abs();
            assert!(
                gap > SAME_EFFORT * a.effort().max(effort),
                "seed {seed}: {:?} takes {} min, the plan {effort}",
                a.plan.hours(),
                a.effort()
            );
            assert!(a.plan != o.best.plan, "seed {seed}");
        }
    }
}

#[test]
fn flurries_do_not_hold_off_a_pass() {
    // Snow on the ground in a freeze, and a flurry of 0.05 cm every 3 hours until Saturday
    // 00:00: half a centimetre in all, nothing to wait for.
    for depth in [8.0, 15.0] {
        let f = fixture(
            move |_| Some(depth),
            |rel, _| match rel {
                1..=30 if rel % 3 == 0 => snow(-5.0, 0.05),
                _ => dry(-5.0),
            },
        );
        let v = assess(&f, now());
        assert_well_formed(&v);
        let at = format!("{depth} cm: {:?}: {}", v.verdict, v.reason);
        assert_eq!(v.plan.len(), 1, "{at}");
        assert!(v.plan[0].at.naive_local() < local(11, 12), "{at}");
        assert!(!v.reason.contains("snow"), "{at}");
    }
}

#[test]
fn no_pass_where_the_forecast_shows_nothing() {
    // Rain at +1.5 °C on bare ground tonight, then a hard freeze. As forecast it runs off; a
    // degree or two colder, it would be snow, then ice. A pass would be for those versions
    // alone.
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            4..=12 => rain(1.5, 1.0),
            r if r > 12 => dry(-6.0),
            _ => dry(1.5),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert!(v.plan.is_empty(), "{:?}: {}", v.plan, v.reason);
    assert_eq!(v.verdict, VerdictKind::NoSnow, "{}", v.reason);
}

#[test]
fn light_powder_near_freezing_is_left_whatever_the_warm_versions_do() {
    // 1.5 or 2 cm of powder from midnight to 14:00 at -1 °C, then -3 °C. As forecast it stays
    // powder, too little for a pass; only the +1.5 °C versions turn it to slush that refreezes
    // into a glaze.
    for cm in [1.5, 2.0] {
        let f = fixture(
            |_| Some(0.0),
            move |rel, _| match rel {
                6..=19 => snow(-1.0, cm / 14.0),
                _ => dry(-3.0),
            },
        );
        let v = assess(&f, now());
        assert_well_formed(&v);
        let at = format!("{cm} cm: {:?}: {}", v.verdict, v.reason);
        assert!(v.plan.is_empty(), "{at}");
        assert_eq!(v.verdict, VerdictKind::NoNeed, "{at}");
        assert!(v.reason.contains("a broom will do"), "{at}");
        assert_alternatives_differ(&v);
    }
}
