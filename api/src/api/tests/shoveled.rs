//! `shoveled_at`: validation, the echo, and that it reaches the engine but not the upstream.

use serde_json::Value;

use super::*;

#[test]
fn shoveled_now_is_echoed_and_clears_the_ground() {
    let upstream = Fixture::stockholm();
    let r = get("/v1/verdict?lat=59.33&lon=18.07&shoveled_at=now", &upstream);
    assert_eq!(r.status, 200, "{}", r.body);
    assert_documented("/v1/verdict", &r);
    let v = body(&r);
    // 13:00 local in Stockholm.
    assert_eq!(v["shoveled_at"], "2026-12-10T13:00:00+01:00");
    assert_eq!(v["snowfall_since_shoveled_cm"], 0.0);
    assert_eq!(v["current_snow_cm"], 0.0);
    assert!(!r.body.contains("-0.0"), "{}", r.body);
    // The same forecast is asked for, whatever the pass.
    assert_eq!(upstream.asked.borrow().len(), 1);
    assert_eq!(upstream.asked.borrow()[0].key(), "lat=59.33&lon=18.07");
}

#[test]
fn without_shoveled_at_the_echo_is_null() {
    for query in ["", "&shoveled_at=", "&shoveled_at=%20"] {
        let r = get(
            &format!("/v1/verdict?lat=59.33&lon=18.07{query}"),
            &Fixture::stockholm(),
        );
        assert_eq!(r.status, 200, "{query}: {}", r.body);
        let v = body(&r);
        assert_eq!(v["shoveled_at"], Value::Null, "{query}");
        assert_eq!(v["snowfall_since_shoveled_cm"], Value::Null, "{query}");
        assert!(v["current_snow_cm"].as_f64().unwrap() > 5.0, "{query}");
    }
}

#[test]
fn a_time_is_echoed_in_the_locations_offset() {
    for (given, echoed) in [
        ("2026-12-10T08:30:00%2B01:00", "2026-12-10T08:30:00+01:00"),
        // An unencoded `+` arrives as a space.
        ("2026-12-10T08:30:00+01:00", "2026-12-10T08:30:00+01:00"),
        ("2026-12-10T07:30:00Z", "2026-12-10T08:30:00+01:00"),
        ("2026-12-10T07:30:00.250Z", "2026-12-10T08:30:00+01:00"),
        ("2026-12-10T02:30:00-05:00", "2026-12-10T08:30:00+01:00"),
        // A client clock up to 5 minutes fast counts as now.
        ("2026-12-10T12:04:00Z", "2026-12-10T13:00:00+01:00"),
        // 72 hours back is still fine.
        ("2026-12-07T12:00:00Z", "2026-12-07T13:00:00+01:00"),
    ] {
        let r = get(
            &format!("/v1/verdict?lat=59.33&lon=18.07&shoveled_at={given}"),
            &Fixture::stockholm(),
        );
        assert_eq!(r.status, 200, "{given}: {}", r.body);
        assert_eq!(body(&r)["shoveled_at"], echoed, "{given}");
    }
}

#[test]
fn the_forecast_echoes_shoveled_at_and_starts_from_bare_ground() {
    let r = get(
        "/v1/forecast?lat=59.33&lon=18.07&shoveled_at=now",
        &Fixture::stockholm(),
    );
    assert_eq!(r.status, 200, "{}", r.body);
    assert_documented("/v1/forecast", &r);
    let v = body(&r);
    assert_eq!(v["shoveled_at"], "2026-12-10T13:00:00+01:00");
    let plain = body(&get(
        "/v1/forecast?lat=59.33&lon=18.07",
        &Fixture::stockholm(),
    ));
    assert_eq!(plain["shoveled_at"], Value::Null);
    let first = |v: &Value| v["hourly_projection"][0]["snow_depth_cm"].as_f64().unwrap();
    assert!(
        first(&v) < first(&plain),
        "{} vs {}",
        first(&v),
        first(&plain)
    );
}

fn assert_invalid(query: &str, message: &str) {
    for path in ["/v1/verdict", "/v1/forecast"] {
        let upstream = Fixture::stockholm();
        let r = get(
            &format!("{path}?lat=59.33&lon=18.07&shoveled_at={query}"),
            &upstream,
        );
        assert_error(&r, 400, "invalid_shoveled_at");
        assert_documented(path, &r);
        let got = body(&r)["message"].as_str().unwrap().to_string();
        assert!(got.contains(message), "{query}: {got}");
        assert!(
            upstream.asked.borrow().is_empty(),
            "{query} reached upstream"
        );
    }
}

#[test]
fn garbage_is_a_400() {
    for query in [
        "yesterday",
        "2026-12-10",
        "2026-12-10T08:00:00",
        "2026-12-10%2008:00",
        "1765350000",
        "2026-13-10T08:00:00Z",
    ] {
        assert_invalid(query, "must be now or an RFC 3339 time");
    }
}

#[test]
fn more_than_72_hours_ago_is_a_400() {
    for query in ["2026-12-07T11:59:59Z", "2000-01-01T00:00:00Z"] {
        assert_invalid(query, "within the last 72 hours");
    }
}

#[test]
fn the_future_is_a_400() {
    for query in ["2026-12-10T12:05:01Z", "2026-12-11T08:00:00%2B01:00"] {
        assert_invalid(query, "in the future");
    }
}

#[test]
fn coordinates_are_checked_first() {
    let r = get(
        "/v1/verdict?lat=999&lon=0&shoveled_at=garbage",
        &Fixture::stockholm(),
    );
    assert_error(&r, 400, "invalid_coordinates");
}
