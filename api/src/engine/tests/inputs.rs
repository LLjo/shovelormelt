//! Where the planner starts: the pack on the ground now, the depth reported now, and
//! forecasts that cannot back a verdict.

use chrono::{Duration, TimeZone, Utc};

use super::super::scenarios::*;
use super::super::*;
use super::assert_well_formed;

#[test]
fn the_pack_remembers_a_recent_thaw() {
    // Same 8 cm now; one after a dry cold day, one after a day of rain then a freeze.
    let cold = fixture(|_| Some(8.0), |_, _| dry(-5.0));
    let thawed = fixture(
        |_| Some(8.0),
        |rel, _| match rel {
            -30..=-12 => rain(2.0, 1.0),
            _ => dry(-5.0),
        },
    );
    assert_eq!(
        assess(&cold, now()).snow_condition_now,
        Some(Condition::Powder)
    );
    let v = assess(&thawed, now());
    assert!(
        v.snow_condition_now >= Some(Condition::Crust),
        "{:?}",
        v.snow_condition_now
    );
    let cold_effort = assess(&cold, now()).plan[0].expected_effort;
    assert!(v.plan[0].expected_effort > 2.0 * cold_effort);
}

#[test]
fn depth_the_past_hours_do_not_explain_is_old_snow() {
    // Bare at the start of yesterday, a drizzle that glazed, no snowfall, yet 10 cm reported
    // now: the glaze stays a film on top, not 10 cm of ice.
    let cold = fixture(
        |rel| Some(if rel < -12 { 0.0 } else { 10.0 }),
        |_, _| dry(-5.0),
    );
    let drizzle = fixture(
        |rel| Some(if rel < -12 { 0.0 } else { 10.0 }),
        |rel, _| match rel {
            -30 => rain(-1.0, 1.0),
            _ => dry(-5.0),
        },
    );
    let v = assess(&drizzle, now());
    assert_well_formed(&v);
    assert_eq!(v.snow_condition_now, Some(Condition::Powder));
    let cold_effort = assess(&cold, now()).plan[0].expected_effort;
    assert!(
        v.plan[0].expected_effort < 1.5 * cold_effort,
        "{} vs {cold_effort}",
        v.plan[0].expected_effort
    );
}

#[test]
fn uses_the_snow_depth_at_the_injected_now() {
    // 10 cm until noon today, bare after that; freezing throughout.
    let f = fixture(
        |rel| Some(if rel < -6 { 10.0 } else { 0.0 }),
        |_, _| dry(-5.0),
    );
    let morning = Utc.with_ymd_and_hms(2026, 12, 10, 5, 30, 0).unwrap();
    let early = assess(&f, morning);
    assert_eq!(early.current_snow_cm, 10.0);
    assert_eq!(early.verdict, VerdictKind::ShovelNow);
    // 05:30 UTC is 06:30 local: the plan starts at the 06:00 state, the projection at 07:00.
    assert_eq!(early.plan[0].at, at(10, 6));
    assert_eq!(early.hourly_projection[0].time, at(10, 7));
    assert_eq!(assess(&f, now()).verdict, VerdictKind::NoSnow);
    // Same inputs, same answer.
    assert_eq!(assess(&f, now()), assess(&f, now()));
}

#[test]
fn missing_depth_counts_as_bare_ground_with_less_confidence() {
    let f = fixture(|_| None, |_, _| dry(-5.0));
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert!(
        v.confidence <= NO_DEPTH_CONFIDENCE,
        "confidence {}",
        v.confidence
    );
}

#[test]
fn no_future_hours_is_a_low_confidence_shovel_now() {
    let mut f = steady_freeze();
    f.hours.retain(|h| h.time <= local(10, 18));
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::ShovelNow);
    assert!(v.hourly_projection.is_empty());
    assert!(v.confidence <= 0.5, "confidence {}", v.confidence);
    // No hours ahead: no "high -inf °C", no "in 48 h".
    assert!(
        !v.reason.contains("inf") && !v.reason.contains("48 h"),
        "{}",
        v.reason
    );
}

#[test]
fn a_full_forecast_is_usable() {
    assert_eq!(check_usable(&steady_freeze(), now()), Ok(()));
}

#[test]
fn non_finite_values_are_unusable() {
    let mut f = steady_freeze();
    f.hours[60].temperature_c = f64::NAN;
    assert_eq!(check_usable(&f, now()), Err(Unusable::NonFinite));

    let mut f = steady_freeze();
    f.hours[10].snow_depth_cm = Some(f64::INFINITY);
    assert_eq!(check_usable(&f, now()), Err(Unusable::NonFinite));
}

#[test]
fn a_forecast_that_ends_by_now_is_unusable() {
    let mut f = steady_freeze();
    f.hours.retain(|h| h.time <= local(10, 18));
    assert_eq!(check_usable(&f, now()), Err(Unusable::NoFutureHours));
    // A day later, the whole fixture lies in the past.
    assert_eq!(
        check_usable(&steady_freeze(), now() + Duration::days(3)),
        Err(Unusable::NoFutureHours)
    );
}
