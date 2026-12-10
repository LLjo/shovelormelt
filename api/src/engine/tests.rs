//! The product owner's examples, edge cases, monotonicity and the CPU budget.
//! Nothing in the engine knows these scenarios: each plan falls out of the model.

use chrono::{Duration, NaiveTime, TimeZone, Utc};

mod sanity;

use super::scenarios::*;
use super::*;

fn assert_well_formed(v: &Verdict) {
    assert!(
        (0.0..=1.0).contains(&v.confidence),
        "confidence {} out of range",
        v.confidence
    );
    assert!(!v.reason.is_empty());
    for p in &v.hourly_projection {
        assert!(p.snow_depth_cm >= 0.0 && p.swe_kg_m2 >= 0.0 && p.melt_cm >= 0.0);
        assert!(p.shovel_effort >= 0.0);
    }
    for p in &v.plan {
        assert!(p.depth_cm >= CLEAR_DEPTH_CM, "a pass on {} cm", p.depth_cm);
        assert!(p.expected_effort > 0.0);
    }
    assert!(v.plan.windows(2).all(|w| w[0].at < w[1].at));
    assert!(v.alternatives.len() <= 2);
    assert!(v.alternatives.iter().all(|a| a.plan != v.plan));
    assert_eq!(
        v.plan.is_empty(),
        matches!(v.verdict, VerdictKind::NoSnow | VerdictKind::SkipItMelts)
    );
    assert_eq!(v.melt_by.is_some(), v.verdict == VerdictKind::SkipItMelts);
}

fn hours_from_now(t: DateTime<FixedOffset>) -> i64 {
    (t.naive_local() - local(10, 18)).num_hours()
}

// --- The product owner's examples ---

#[test]
fn wet_snow_then_a_freeze_is_shovelled_before_it_freezes() {
    let v = assess(&wet_then_freeze(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::ShovelLater);
    let [pass] = v.plan.as_slice() else {
        panic!("one pass: {:?}", v.plan)
    };
    // The snow stops at 22:00 and the freeze starts at midnight.
    assert_eq!(pass.at, at(10, 22));
    assert_eq!(pass.condition, Condition::Wet);
    // Waiting costs more: the projection turns to crust.
    let frozen = v
        .hourly_projection
        .iter()
        .find(|p| p.time == at(11, 6))
        .unwrap();
    assert_eq!(frozen.condition, Some(Condition::Crust));
    assert!(frozen.shovel_effort > 1.3 * pass.expected_effort);
    assert!(v.reason.contains("freezes"), "{}", v.reason);
}

#[test]
fn powder_before_a_mild_spell_is_shovelled_while_light() {
    let v = assess(&powder_then_mild(), now());
    assert_well_formed(&v);
    assert_eq!(v.snow_condition_now, Some(Condition::Powder));
    let first = &v.plan[0];
    // Before the mild spell starts at 05:00 tomorrow.
    assert!(hours_from_now(first.at) <= 10, "{}", first.at);
    assert_eq!(first.condition, Condition::Powder);
    let wet = v
        .hourly_projection
        .iter()
        .find(|p| p.time == at(11, 12))
        .unwrap();
    assert_eq!(wet.condition, Some(Condition::Wet));
    assert!(wet.shovel_effort > first.expected_effort);
    assert!(v.reason.contains("powder"), "{}", v.reason);
}

#[test]
fn snow_that_melts_with_no_more_coming_is_left() {
    let v = assess(&melts(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::SkipItMelts);
    assert!(v.plan.is_empty());
    let melt_by = v.melt_by.expect("melts in the horizon");
    assert!(melt_by > at(11, 6) && melt_by < at(11, 18), "{melt_by}");
    // Every rejected plan shovels for nothing.
    assert!(v
        .alternatives
        .iter()
        .all(|a| !a.plan.is_empty() && a.expected_effort > 0.0));
    assert!(v.reason.contains("melt"), "{}", v.reason);
}

#[test]
fn old_slush_under_new_snow_is_shovelled_now() {
    let v = assess(&slush_then_snow(), now());
    assert_well_formed(&v);
    assert_eq!(v.snow_condition_now, Some(Condition::Slush));
    assert_eq!(v.verdict, VerdictKind::ShovelNow);
    assert_eq!(v.plan[0].at, at(10, 18));
    assert_eq!(v.plan[0].condition, Condition::Slush);
}

#[test]
fn snow_until_the_afternoon_is_shovelled_once_it_stops() {
    let v = assess(&snow_until_afternoon(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::ShovelLater);
    let [pass] = v.plan.as_slice() else {
        panic!("one pass: {:?}", v.plan)
    };
    // The last snow falls in the hour to 15:00.
    assert_eq!(pass.at, at(11, 15));
    assert!(
        v.reason.contains("after 15:00, when the snow stops"),
        "{}",
        v.reason
    );
    // Shovelling in the morning as well costs more.
    let twice = v
        .alternatives
        .iter()
        .find(|a| a.plan.len() == 2)
        .expect("a two-pass option");
    assert!(twice.expected_effort > pass.expected_effort);
}

#[test]
fn a_long_heavy_snowfall_takes_more_than_one_pass() {
    let v = assess(&heavy_snowfall(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::ShovelTwice);
    assert!(v.plan.len() >= 2, "{:?}", v.plan);
    // The last pass is once the snow stops (Sat 00:00), the others during the snowfall.
    assert_eq!(v.plan.last().unwrap().at, at(12, 0));
    assert!(v.plan[0].at < at(12, 0));
    // Fewer passes cost more effort.
    let fewer = v
        .alternatives
        .iter()
        .find(|a| a.plan.len() < v.plan.len())
        .expect("a plan with fewer passes");
    let total: f64 = v.plan.iter().map(|p| p.expected_effort).sum();
    assert!(
        fewer.expected_effort > total,
        "{} vs {total}",
        fewer.expected_effort
    );
}

// --- Edge cases ---

#[test]
fn a_steady_freeze_means_shovel_now() {
    let v = assess(&steady_freeze(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::ShovelNow);
    assert_eq!(v.plan.len(), 1);
    assert_eq!(v.current_snow_cm, 10.0);
    assert!(v.confidence > 0.9, "confidence {}", v.confidence);
    assert!(v.reason.contains("below freezing"), "{}", v.reason);
    assert_eq!(v.alternatives[0].plan, vec![], "the contrast is leaving it");
}

#[test]
fn no_snow_means_no_snow() {
    let v = assess(&no_snow(), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert_eq!(v.snow_condition_now, None);
    assert_eq!(v.current_snow_cm, 0.0);
    assert_eq!(v.new_snow_next_24h_cm, 0.0);
    assert!(v.alternatives.is_empty());
    assert!(v.confidence >= 0.9, "confidence {}", v.confidence);
    assert!(v.hourly_projection.iter().all(|p| p.snow_depth_cm == 0.0));
}

#[test]
fn a_dusting_below_the_clearing_depth_is_no_snow() {
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            3..=4 => snow(-1.0, 0.3),
            _ => dry(-1.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert!(v.reason.contains("stays under 1 cm"), "{}", v.reason);
}

#[test]
fn a_melt_followed_by_fresh_snow_is_not_a_melt() {
    let f = fixture(
        |_| Some(3.0),
        |rel, _| match rel {
            1..=10 => dry(6.0),
            20..=24 => snow(-3.0, 1.0),
            _ => dry(-3.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert!(
        v.hourly_projection
            .iter()
            .any(|p| p.snow_depth_cm < CLEAR_DEPTH_CM),
        "the snow does melt at first"
    );
    assert!(!v.plan.is_empty());
    assert!(v.plan.iter().all(|p| p.at > at(11, 6)), "{:?}", v.plan);
}

#[test]
fn freezing_rain_on_snow_is_cleared_before_it_glazes() {
    let f = fixture(
        |_| Some(5.0),
        |rel, _| match rel {
            8..=12 => rain(-1.0, 1.5),
            _ => dry(-4.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert!(hours_from_now(v.plan[0].at) < 8, "{:?}", v.plan);
    let glazed = v
        .hourly_projection
        .iter()
        .find(|p| p.time == at(11, 8))
        .unwrap();
    assert_eq!(glazed.condition, Some(Condition::Ice));
}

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
}

#[test]
fn a_clear_by_time_pulls_a_pass_before_it() {
    let prefs = Preferences {
        clear_by: NaiveTime::from_hms_opt(7, 30, 0),
    };
    let v = assess_with(&snow_until_afternoon(), now(), &prefs);
    assert_well_formed(&v);
    // Without the deadline the only pass is at 15:00.
    assert!(v.plan.iter().any(|p| p.at <= at(11, 7)), "{:?}", v.plan);
    assert_eq!(v.plan.last().unwrap().at, at(11, 15));
}

// --- Usability and serialization ---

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

#[test]
fn verdict_serializes_for_the_api() {
    let json = serde_json::to_value(assess(&wet_then_freeze(), now())).unwrap();
    assert_eq!(json["verdict"], "shovel_later");
    assert_eq!(json["plan"][0]["at"], "2026-12-10T22:00:00+01:00");
    assert_eq!(json["plan"][0]["condition"], "wet");
    assert!(json["plan"][0]["expected_effort"].is_number());
    assert_eq!(json["snow_condition_now"], serde_json::Value::Null);
    assert!(json["alternatives"][0]["expected_effort"].is_number());
    assert_eq!(json["melt_by"], serde_json::Value::Null);
    let hour = &json["hourly_projection"][6];
    assert_eq!(hour["condition"], "crust");
    assert!(hour["swe_kg_m2"].is_number() && hour["shovel_effort"].is_number());
}
