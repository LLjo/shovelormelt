//! A pass the user reports: it clears the pack at its hour, and only what falls or changes
//! after it counts.

use chrono::Duration;

use super::super::scenarios::*;
use super::super::*;
use super::assert_well_formed;
use crate::snowpack::{HourWeather, SWE_PER_SNOWFALL_CM};

fn shoveled(hours_ago: i64) -> Preferences {
    Preferences {
        shoveled_at: Some(now() - Duration::hours(hours_ago)),
        ..Preferences::default()
    }
}

/// 20 cm of old snow, `weather` on top.
fn on_old_snow(weather: impl Fn(i64) -> W) -> Forecast {
    fixture(|_| Some(20.0), |rel, _| weather(rel))
}

#[test]
fn shovelled_now_with_no_snow_ahead_is_no_snow() {
    let f = on_old_snow(|_| dry(-5.0));
    assert_eq!(assess(&f, now()).verdict, VerdictKind::ShovelNow);
    let v = assess_with(&f, now(), &shoveled(0));
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert!(v.plan.is_empty());
    assert_eq!(v.current_snow_cm, 0.0);
    assert!(v.hourly_projection.iter().all(|p| p.snow_depth_cm == 0.0));
    assert_eq!(v.shoveled_at, Some(at(10, 18)));
    assert_eq!(v.snowfall_since_shoveled_cm, Some(0.0));
}

#[test]
fn shovelled_6_h_ago_plans_for_the_snow_since() {
    // 5 cm in the 5 hours to 18:00, then a hard freeze.
    let f = on_old_snow(|rel| match rel {
        -4..=0 => snow(-4.0, 1.0),
        r if r > 0 => dry(-8.0),
        _ => dry(-4.0),
    });
    let fresh = {
        let mut p = Pack::EMPTY;
        for _ in 0..5 {
            p.step(&HourWeather {
                temperature_c: -4.0,
                snowfall_kg_m2: SWE_PER_SNOWFALL_CM,
                wind_ms: 10.0 / 3.6,
                ..HourWeather::default()
            });
        }
        p
    };
    let left = assess(&f, now());
    let v = assess_with(&f, now(), &shoveled(6));
    assert_well_formed(&v);
    assert_eq!(v.snowfall_since_shoveled_cm, Some(5.0));
    assert_eq!(v.shoveled_at, Some(at(10, 12)));
    assert!(
        (v.current_snow_cm - fresh.depth_cm()).abs() < 1e-9,
        "{} cm, not the {} cm fallen since",
        v.current_snow_cm,
        fresh.depth_cm()
    );
    assert_eq!(v.plan.len(), 1, "{:?}", v.plan);
    let pass = &v.plan[0];
    assert!(
        pass.depth_cm <= fresh.depth_cm() + 1e-9 && pass.depth_cm > 0.8 * fresh.depth_cm(),
        "a pass on {} cm",
        pass.depth_cm
    );
    assert_eq!(pass.condition, Condition::Powder);
    let all_of_it = left.plan.iter().map(|p| p.expected_effort).sum::<f64>();
    assert!(
        pass.expected_effort < 0.5 * all_of_it,
        "{} min vs {all_of_it} min for the old snow too",
        pass.expected_effort
    );
}

#[test]
fn a_pass_before_a_long_snowfall_only_changes_the_starting_depth() {
    // A day of heavy snow from 19:00, dry before. Shovelled now or at noon, the pack is empty
    // now: every pass after that is as on ground that was bare all along.
    let weather = |rel: i64| match rel {
        1..=24 => snow(-5.0, 1.5),
        _ => dry(-5.0),
    };
    let bare = assess(&fixture(|_| Some(0.0), |rel, _| weather(rel)), now());
    assert_eq!(bare.verdict, VerdictKind::ShovelTwice);
    let old = on_old_snow(weather);
    assert_ne!(assess(&old, now()).plan, bare.plan);
    for hours_ago in [0, 6] {
        let v = assess_with(&old, now(), &shoveled(hours_ago));
        assert_eq!(v.current_snow_cm, 0.0);
        assert_eq!(v.verdict, bare.verdict, "{hours_ago} h ago");
        assert_eq!(v.plan, bare.plan, "{hours_ago} h ago");
        assert_eq!(v.alternatives, bare.alternatives, "{hours_ago} h ago");
        assert_eq!(v.hourly_projection, bare.hourly_projection);
        assert_eq!(v.confidence, bare.confidence);
    }
}

#[test]
fn melt_and_refreeze_go_on_after_the_pass() {
    // Shovelled at noon, then 3 cm of wet snow and a freeze: the pack now is crust, not powder.
    let f = on_old_snow(|rel| match rel {
        -5..=-3 => snow(0.5, 1.0),
        -2..=0 => dry(-6.0),
        _ => dry(-6.0),
    });
    let v = assess_with(&f, now(), &shoveled(6));
    assert_eq!(v.snowfall_since_shoveled_cm, Some(3.0));
    assert!(v.current_snow_cm > 0.0 && v.current_snow_cm < 5.0);
    assert_ne!(v.snow_condition_now, Some(Condition::Powder));
}

#[test]
fn the_pass_goes_at_the_start_of_its_hour() {
    let f = on_old_snow(|rel| match rel {
        -4..=0 => snow(-4.0, 1.0),
        _ => dry(-4.0),
    });
    let at_noon = assess_with(&f, now(), &shoveled(6));
    let prefs = Preferences {
        shoveled_at: Some(now() - Duration::minutes(6 * 60 - 40)),
        ..Preferences::default()
    };
    let v = assess_with(&f, now(), &prefs);
    assert_eq!(v.plan, at_noon.plan);
    assert_eq!(v.current_snow_cm, at_noon.current_snow_cm);
    assert_eq!(
        v.shoveled_at,
        Some(at(10, 12) + Duration::minutes(40)),
        "the time as given"
    );
}

#[test]
fn a_pass_before_the_forecast_clears_at_its_first_hour() {
    let f = on_old_snow(|rel| match rel {
        -40..=-38 => snow(-4.0, 1.0),
        _ => dry(-4.0),
    });
    let v = assess_with(&f, now(), &shoveled(70));
    assert_well_formed(&v);
    assert!(v.current_snow_cm > 0.0 && v.current_snow_cm < 5.0);
    assert_eq!(v.snowfall_since_shoveled_cm, Some(3.0));
}
