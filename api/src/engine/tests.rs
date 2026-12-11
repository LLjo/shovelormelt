//! The product owner's examples, edge cases, monotonicity and the CPU budget.
//! Nothing in the engine knows these scenarios: each plan falls out of the model.

use chrono::{FixedOffset, NaiveTime};

mod driveway;
mod inputs;
mod leave_it;
mod sanity;
mod shoveled;
mod snowfall;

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
        assert!(p.depth_cm > 0.0, "a pass on {} cm", p.depth_cm);
        assert!(p.expected_effort > 0.0);
    }
    assert!(v.plan.windows(2).all(|w| w[0].at < w[1].at));
    assert!(v.alternatives.len() <= 2);
    assert!(v.alternatives.iter().all(|a| a.plan != v.plan));
    assert_eq!(
        v.plan.is_empty(),
        matches!(
            v.verdict,
            VerdictKind::NoSnow | VerdictKind::NoNeed | VerdictKind::SkipItMelts
        )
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
    // The snow stops at 22:00 and the freeze starts at midnight. Shovelling at 22:00 and at
    // 23:00 cost the same to within 8 seconds, so this asks for what matters, not the hour:
    // the snow is cleared once it stops and while it is still wet, before the pack refreezes.
    let refrozen = v
        .hourly_projection
        .iter()
        .find(|p| p.condition >= Some(Condition::Crust))
        .expect("it freezes");
    assert!(
        pass.at >= at(10, 22) && pass.at <= refrozen.time,
        "{} (crust from {})",
        pass.at,
        refrozen.time
    );
    assert!(v.reason.contains("before it freezes"), "{}", v.reason);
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
    // Leaving it means the same shovelling later, so it is no alternative to show (#12); the
    // reason still says why not.
    assert!(v.alternatives.iter().all(|a| !a.plan.is_empty()));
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
    assert!(v.reason.contains("too little to shovel"), "{}", v.reason);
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
        v.hourly_projection.iter().any(|p| p.shovel_effort == 0.0),
        "the snow does melt at first"
    );
    assert!(!v.plan.is_empty());
    assert!(v.plan.iter().all(|p| p.at > at(11, 6)), "{:?}", v.plan);
}

#[test]
fn freezing_rain_on_snow_is_cleared_once_with_the_glaze() {
    let f = fixture(
        |_| Some(5.0),
        |rel, _| match rel {
            8..=12 => rain(-1.0, 1.5),
            _ => dry(-4.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    let glazed = v
        .hourly_projection
        .iter()
        .find(|p| p.time == at(11, 8))
        .unwrap();
    assert_eq!(glazed.condition, Some(Condition::Ice));
    // Clearing the snow before the freezing rain leaves the glaze on the pavement to chip off:
    // as much work as clearing both at once (#12 lets the tie go to fewer passes; before, the
    // snow was cleared first). Either way the ice goes as soon as the rain stops.
    let [pass] = v.plan.as_slice() else {
        panic!("one pass: {:?}", v.plan)
    };
    assert_eq!(pass.condition, Condition::Ice);
    assert!((12..=14).contains(&hours_from_now(pass.at)), "{}", pass.at);
    assert!(v.reason.contains("saves little"), "{}", v.reason);
}

#[test]
fn snow_that_goes_on_past_the_window_has_not_stopped() {
    let f = fixture(
        |_| Some(0.0),
        |rel, _| if rel >= 1 { snow(-4.0, 0.5) } else { dry(-4.0) },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert!(!v.plan.is_empty());
    assert!(!v.reason.contains("when the snow stops"), "{}", v.reason);
}

#[test]
fn a_clear_by_time_pulls_a_pass_before_it() {
    let prefs = Preferences {
        clear_by: NaiveTime::from_hms_opt(7, 30, 0),
        ..Preferences::default()
    };
    let v = assess_with(&snow_until_afternoon(), now(), &prefs);
    assert_well_formed(&v);
    // Without the deadline the only pass is at 15:00.
    assert!(v.plan.iter().any(|p| p.at <= at(11, 7)), "{:?}", v.plan);
    assert_eq!(v.plan.last().unwrap().at, at(11, 15));
}

#[test]
fn snow_that_melts_just_after_the_window_is_left() {
    // 6 cm, frozen for 42 h, then a warm rain that clears it about 3 h past the window.
    let f = fixture(
        |_| Some(6.0),
        |rel, _| if rel >= 42 { rain(8.0, 2.0) } else { dry(-1.0) },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::SkipItMelts, "{}", v.reason);
    let melt_by = v.melt_by.unwrap();
    assert!(hours_from_now(melt_by) > HORIZON_HOURS, "{melt_by}");
}

#[test]
fn freezing_rain_on_bare_ground_is_ice_not_no_snow() {
    // 8.4 mm of freezing rain: under 1 cm of glaze, but 8 kg/m² of ice.
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            2..=8 => rain(-1.0, 1.2),
            _ => dry(-5.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert!(!v.plan.is_empty(), "{:?}: {}", v.verdict, v.reason);
    assert_eq!(v.plan[0].condition, Condition::Ice);
    assert!(v.plan[0].depth_cm < 1.0);
}

#[test]
fn settling_is_never_melting() {
    // Light snow at -10 °C settles for two days and loses no weight.
    let light = |cm: f64| {
        fixture(
            |_| Some(0.0),
            move |rel, _| match rel {
                1 => snow(-10.0, cm),
                _ => dry(-10.0),
            },
        )
    };
    // 4.3 kg/m², 6 cm of fluff that settles to about 3 cm: it stays, so it is shovelled.
    let v = assess(&light(3.0), now());
    assert_well_formed(&v);
    assert!(!v.plan.is_empty(), "{:?}: {}", v.verdict, v.reason);
    // 1.4 kg/m², 2 cm that settles to 1 cm: not worth a pass, and it does not melt either.
    let v = assess(&light(1.0), now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoNeed, "{}", v.reason);
    // 0.7 kg/m²: a trace from the start, even when it is 1 cm deep.
    let v = assess(&light(0.5), now());
    assert_eq!(v.verdict, VerdictKind::NoSnow, "{}", v.reason);
    assert!(v.hourly_projection[0].snow_depth_cm >= 0.9);
}

// --- Serialization ---

#[test]
fn verdict_serializes_for_the_api() {
    let v = assess(&wet_then_freeze(), now());
    let json = serde_json::to_value(&v).unwrap();
    assert_eq!(json["verdict"], "shovel_later");
    // RFC 3339, with the location's offset.
    let at = json["plan"][0]["at"].as_str().unwrap();
    assert_eq!(at, v.plan[0].at.to_rfc3339());
    assert!(
        at.starts_with("2026-12-10T2") && at.ends_with(":00:00+01:00"),
        "{at}"
    );
    assert_eq!(json["plan"][0]["condition"], "wet");
    assert!(json["plan"][0]["expected_effort"].is_number());
    assert_eq!(json["snow_condition_now"], serde_json::Value::Null);
    assert!(json["alternatives"][0]["expected_effort"].is_number());
    assert_eq!(json["melt_by"], serde_json::Value::Null);
    let hour = &json["hourly_projection"][6];
    assert_eq!(hour["condition"], "crust");
    assert!(hour["swe_kg_m2"].is_number() && hour["shovel_effort"].is_number());
}
