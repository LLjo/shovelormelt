//! `area_m2`: validation, and that it reaches the engine but not the upstream.

use super::*;

fn url(query: &str) -> Url {
    Url::parse(&format!("https://api.shovelormelt.com/v1/verdict?{query}")).unwrap()
}

#[test]
fn the_area_defaults_to_50_and_is_rounded() {
    assert_eq!(area_m2(&url("lat=59.33&lon=18.07")), Ok(50.0));
    for empty in ["area_m2=", "area_m2=%20"] {
        assert_eq!(area_m2(&url(empty)), Ok(50.0), "{empty}");
    }
    assert_eq!(area_m2(&url("area_m2=120")), Ok(120.0));
    assert_eq!(area_m2(&url("area_m2=120.4")), Ok(120.0));
    assert_eq!(area_m2(&url("area_m2=5")), Ok(5.0));
    assert_eq!(area_m2(&url("area_m2=2000")), Ok(2000.0));
}

#[test]
fn an_area_out_of_range_or_not_a_number_is_invalid() {
    for bad in ["4", "4.9", "2001", "-50", "0", "abc", "NaN", "inf", "1e9"] {
        let e = area_m2(&url(&format!("area_m2={bad}"))).unwrap_err();
        assert_eq!((e.status, e.code), (400, "invalid_area"), "{bad}");
    }
}

#[test]
fn an_invalid_area_is_a_documented_400_before_the_forecast_is_fetched() {
    for path in ["/v1/verdict", "/v1/forecast"] {
        for bad in ["3", "5000", "big"] {
            let upstream = Fixture::stockholm();
            let r = get(
                &format!("{path}?lat=59.33&lon=18.07&area_m2={bad}"),
                &upstream,
            );
            assert_error(&r, 400, "invalid_area");
            assert_documented(path, &r);
            assert!(upstream.asked.borrow().is_empty(), "{path} {bad}");
        }
    }
}

fn total_effort(v: &Value) -> f64 {
    v["plan"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["expected_effort"].as_f64().unwrap())
        .sum()
}

#[test]
fn a_bigger_area_takes_more_work_and_asks_for_the_same_forecast() {
    let upstream = Fixture::stockholm();
    let ask = |query: &str| {
        let r = get(
            &format!("/v1/verdict?lat=59.33&lon=18.07{query}"),
            &upstream,
        );
        assert_eq!(r.status, 200, "{query}: {}", r.body);
        assert_documented("/v1/verdict", &r);
        body(&r)
    };
    let (default, big) = (ask(""), ask("&area_m2=120"));
    assert_eq!(ask("&area_m2=50"), default);
    assert!(!default["plan"].as_array().unwrap().is_empty());
    assert!(total_effort(&big) > total_effort(&default));
    // The cached Open-Meteo answer does not depend on it.
    let keys: Vec<String> = upstream.asked.borrow().iter().map(Coords::key).collect();
    assert!(keys.iter().all(|k| k == "lat=59.33&lon=18.07"), "{keys:?}");
}

#[test]
fn the_forecast_projection_scales_with_the_area_too() {
    let effort = |query: &str| {
        let r = get(
            &format!("/v1/forecast?lat=59.33&lon=18.07{query}"),
            &Fixture::stockholm(),
        );
        assert_eq!(r.status, 200, "{}", r.body);
        assert_documented("/v1/forecast", &r);
        let v = body(&r);
        v["hourly_projection"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["shovel_effort"].as_f64().unwrap())
            .fold(0.0, f64::max)
    };
    assert!(effort("&area_m2=200") > effort(""));
}
