//! Fixture forecasts for each verdict.

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

use super::*;
use crate::weather::{Forecast, Hour};

/// Weather for one fixture hour.
#[derive(Clone, Copy)]
struct W {
    temp: f64,
    snowfall: f64,
    rain: f64,
    sun: f64,
}

fn dry(temp: f64) -> W {
    W {
        temp,
        snowfall: 0.0,
        rain: 0.0,
        sun: 0.0,
    }
}

const OFFSET: i32 = 3600;

/// 18:00 local (UTC+1) on 2026-12-10.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, 17, 0, 0).unwrap()
}

fn local(day: u32, hour: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day)
        .unwrap()
        .and_hms_opt(hour, 0, 0)
        .unwrap()
}

fn at(day: u32, hour: u32) -> DateTime<FixedOffset> {
    local(day, hour)
        .and_local_timezone(FixedOffset::east_opt(OFFSET).unwrap())
        .unwrap()
}

/// Shaped like an Open-Meteo response with `past_days=1, forecast_days=3`: hourly from
/// 2026-12-09 00:00 to 2026-12-12 23:00 local. `depth` and `weather` get the hour's
/// offset from 2026-12-10 18:00 (negative in the past); `weather` also gets its time.
fn fixture(
    depth: impl Fn(i64) -> Option<f64>,
    weather: impl Fn(i64, NaiveDateTime) -> W,
) -> Forecast {
    let hours = (0..96)
        .map(|i| {
            let time = local(9, 0) + Duration::hours(i);
            let rel = (time - local(10, 18)).num_hours();
            let w = weather(rel, time);
            Hour {
                time,
                temperature_c: w.temp,
                precipitation_mm: w.rain + w.snowfall / 0.7,
                rain_mm: w.rain,
                snowfall_cm: w.snowfall,
                snow_depth_cm: depth(rel),
                shortwave_radiation_wm2: w.sun,
                wind_speed_kmh: Some(10.0),
                dew_point_c: Some(w.temp - 2.0),
            }
        })
        .collect();
    Forecast {
        utc_offset_seconds: OFFSET,
        hours,
    }
}

/// Daytime sunshine shaped like a December day at mid-latitudes.
fn sun_at(time: NaiveDateTime, peak_wm2: f64) -> f64 {
    match time.hour() {
        9..=15 => peak_wm2 * (1.0 - (time.hour() as f64 - 12.0).abs() / 4.0),
        _ => 0.0,
    }
}

fn assert_well_formed(v: &Verdict) {
    assert!(
        (0.0..=1.0).contains(&v.confidence),
        "confidence {} out of range",
        v.confidence
    );
    assert!(!v.reason.is_empty());
    assert!(v.hourly_projection.iter().all(|p| p.snow_depth_cm >= 0.0));
    assert!(v.hourly_projection.iter().all(|p| p.melt_cm >= 0.0));
}

#[test]
fn steady_freeze_means_shovel() {
    let f = fixture(
        |_| Some(10.0),
        |_, t| W {
            sun: sun_at(t, 250.0),
            ..dry(-6.0)
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::Shovel);
    assert_eq!(v.melt_by, None);
    assert_eq!(v.current_snow_cm, 10.0);
    assert!(v.confidence > 0.9, "confidence {}", v.confidence);
    assert!(v.reason.contains("below freezing"), "{}", v.reason);
    assert!(v.hourly_projection.iter().all(|p| p.snow_depth_cm == 10.0));
}

#[test]
fn warm_rain_overnight_means_melt_tonight() {
    let f = fixture(
        |_| Some(5.0),
        |rel, _| match rel {
            1..=14 => W {
                rain: 1.5,
                ..dry(5.0)
            },
            r if r > 14 => dry(2.0),
            _ => dry(-1.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::MeltTonight);
    // 0.75 cm from warmth + 0.15 cm from rain per hour: 5 cm is under 1 cm after 5 h.
    assert_eq!(v.melt_by, Some(at(10, 23)));
    assert!(v.reason.contains("rain"), "{}", v.reason);
    assert!(v.reason.contains("+5 °C"), "{}", v.reason);
    assert!(v.confidence > 0.7, "confidence {}", v.confidence);
}

#[test]
fn thaw_on_day_two_means_melt_soon() {
    let f = fixture(
        |_| Some(8.0),
        |_, t| {
            if t >= local(12, 0) {
                W {
                    sun: sun_at(t, 300.0),
                    ..dry(4.0)
                }
            } else {
                dry(-4.0)
            }
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::MeltSoon);
    let melt_by = v.melt_by.expect("melts within the horizon");
    assert!(melt_by > at(12, 0) && melt_by <= at(12, 18), "{melt_by}");
    assert_eq!(melt_by.offset().local_minus_utc(), OFFSET);
    // Nothing melts while it is freezing.
    assert!(v
        .hourly_projection
        .iter()
        .filter(|p| p.time < at(12, 0))
        .all(|p| p.snow_depth_cm == 8.0));
}

#[test]
fn no_snow_means_no_snow() {
    let f = fixture(
        |_| Some(0.0),
        |_, t| W {
            sun: sun_at(t, 200.0),
            ..dry(2.0)
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert_eq!(v.melt_by, None);
    assert_eq!(v.current_snow_cm, 0.0);
    assert_eq!(v.new_snow_next_24h_cm, 0.0);
    assert!(v.confidence >= 0.9, "confidence {}", v.confidence);
}

#[test]
fn a_dusting_below_the_threshold_is_no_snow() {
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            3..=4 => W {
                snowfall: 0.3,
                ..dry(-1.0)
            },
            _ => dry(-1.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert!(v.confidence < 0.9, "a trace lowers confidence");
}

#[test]
fn heavy_snowfall_outweighs_a_mild_thaw() {
    let f = fixture(
        |_| Some(2.0),
        |rel, _| match rel {
            1..=10 => W {
                snowfall: 2.5,
                ..dry(-1.0)
            },
            r if r > 10 => dry(3.0),
            _ => dry(-1.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::Shovel);
    assert!((v.new_snow_next_24h_cm - 25.0).abs() < 1e-9);
    let peak = v
        .hourly_projection
        .iter()
        .map(|p| p.snow_depth_cm)
        .fold(0.0, f64::max);
    assert!((peak - 27.0).abs() < 1e-9, "peak {peak}");
    assert!(v.reason.contains("25 cm more"), "{}", v.reason);
}

#[test]
fn snowfall_then_strong_thaw_melts_after_the_snow_stops() {
    // Bare ground now, 6 cm tonight, then a warm rainy day tomorrow.
    let f = fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            1..=6 => W {
                snowfall: 1.0,
                ..dry(-1.0)
            },
            r if r >= 12 => W {
                rain: 2.0,
                ..dry(6.0)
            },
            _ => dry(-1.0),
        },
    );
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.current_snow_cm, 0.0);
    assert_eq!(v.verdict, VerdictKind::MeltSoon);
    // 1.1 cm/h from 06:00 tomorrow: under 1 cm at 10:00, after tomorrow morning.
    assert_eq!(v.melt_by, Some(at(11, 10)));
}

#[test]
fn a_melt_followed_by_fresh_snow_is_not_a_melt() {
    let f = fixture(
        |_| Some(3.0),
        |rel, _| match rel {
            1..=6 => dry(5.0),
            20..=24 => W {
                snowfall: 1.0,
                ..dry(-3.0)
            },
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
    assert_eq!(v.verdict, VerdictKind::Shovel);
    assert_eq!(v.melt_by, None);
}

#[test]
fn uses_the_snow_depth_at_the_injected_now() {
    // 10 cm until noon today, bare after that; freezing throughout.
    let f = fixture(
        |rel| Some(if rel < -6 { 10.0 } else { 0.0 }),
        |_, _| dry(-5.0),
    );
    let morning = Utc.with_ymd_and_hms(2026, 12, 10, 5, 30, 0).unwrap();
    let evening = now();
    let early = assess(&f, morning);
    assert_eq!(early.current_snow_cm, 10.0);
    assert_eq!(early.verdict, VerdictKind::Shovel);
    // 05:30 UTC is 06:30 local: the projection starts with the 07:00 hour.
    assert_eq!(early.hourly_projection[0].time, at(10, 7));
    assert_eq!(assess(&f, evening).verdict, VerdictKind::NoSnow);
    // Same inputs, same answer.
    assert_eq!(assess(&f, evening), assess(&f, evening));
}

#[test]
fn melt_tonight_window_starts_from_now() {
    // At 02:00 local, a melt by 12:00 is after 09:00 but within the 12 h minimum window.
    let f = fixture(
        |_| Some(6.0),
        |rel, _| if rel >= -14 { dry(4.0) } else { dry(-2.0) },
    );
    let two_am = Utc.with_ymd_and_hms(2026, 12, 10, 1, 0, 0).unwrap();
    let v = assess(&f, two_am);
    assert_eq!(v.verdict, VerdictKind::MeltTonight);
    assert_eq!(v.melt_by, Some(at(10, 12)));
}

#[test]
fn missing_depth_counts_as_bare_ground_with_less_confidence() {
    let f = fixture(|_| None, |_, _| dry(-5.0));
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::NoSnow);
    assert!(v.confidence < 0.7, "confidence {}", v.confidence);
}

#[test]
fn no_future_hours_is_a_low_confidence_shovel() {
    let mut f = fixture(|_| Some(5.0), |_, _| dry(3.0));
    f.hours.retain(|h| h.time <= local(10, 18));
    let v = assess(&f, now());
    assert_well_formed(&v);
    assert_eq!(v.verdict, VerdictKind::Shovel);
    assert!(v.hourly_projection.is_empty());
    assert!(v.confidence <= 0.5, "confidence {}", v.confidence);
}

#[test]
fn a_full_forecast_is_usable() {
    let f = fixture(|_| Some(5.0), |_, _| dry(-3.0));
    assert_eq!(check_usable(&f, now()), Ok(()));
}

#[test]
fn non_finite_values_are_unusable() {
    let mut f = fixture(|_| Some(5.0), |_, _| dry(-3.0));
    f.hours[60].temperature_c = f64::NAN;
    assert_eq!(check_usable(&f, now()), Err(Unusable::NonFinite));

    let mut f = fixture(|_| Some(5.0), |_, _| dry(-3.0));
    f.hours[10].snow_depth_cm = Some(f64::INFINITY);
    assert_eq!(check_usable(&f, now()), Err(Unusable::NonFinite));
}

#[test]
fn a_forecast_that_ends_by_now_is_unusable() {
    let mut f = fixture(|_| Some(5.0), |_, _| dry(3.0));
    f.hours.retain(|h| h.time <= local(10, 18));
    assert_eq!(check_usable(&f, now()), Err(Unusable::NoFutureHours));
    // A day later, the whole fixture lies in the past.
    let f = fixture(|_| Some(5.0), |_, _| dry(3.0));
    assert_eq!(
        check_usable(&f, now() + Duration::days(3)),
        Err(Unusable::NoFutureHours)
    );
}

#[test]
fn verdict_serializes_for_the_api() {
    let f = fixture(
        |_| Some(5.0),
        |_, _| W {
            rain: 1.5,
            ..dry(5.0)
        },
    );
    let json = serde_json::to_value(assess(&f, now())).unwrap();
    assert_eq!(json["verdict"], "melt_tonight");
    assert_eq!(json["melt_by"], "2026-12-10T23:00:00+01:00");
    assert!(json["hourly_projection"][0]["snow_depth_cm"].is_number());
}
