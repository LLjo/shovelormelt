//! The API end to end over Open-Meteo fixtures, checked against `openapi.json`.

mod plan;
mod schema;

use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::Value;

use super::*;
use schema::{assert_documented, assert_valid};

/// A real Open-Meteo response for Stockholm, 2026-12-09 to 2026-12-12 (UTC+1).
const STOCKHOLM: &str = include_str!("../../fixtures/open-meteo-stockholm.json");

/// 13:00 local in Stockholm on 2026-12-10, inside the fixture.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap()
}

/// Answers every request with one Open-Meteo status and body, and records the coordinates asked for.
struct Fixture {
    status: u16,
    body: String,
    cache: CacheStatus,
    /// Applied to the parsed forecast, for data JSON cannot carry (NaN).
    edit: fn(&mut Forecast),
    asked: RefCell<Vec<Coords>>,
}

impl Fixture {
    fn new(status: u16, body: &str) -> Self {
        Fixture {
            status,
            body: body.to_string(),
            cache: CacheStatus::Miss,
            edit: |_| {},
            asked: RefCell::new(Vec::new()),
        }
    }

    fn stockholm() -> Self {
        Fixture::new(200, STOCKHOLM)
    }
}

impl Upstream for Fixture {
    async fn forecast(&self, coords: Coords) -> Result<(Forecast, CacheStatus), ApiError> {
        self.asked.borrow_mut().push(coords);
        let mut forecast = parse_upstream(self.status, &self.body)?;
        (self.edit)(&mut forecast);
        Ok((forecast, self.cache))
    }
}

/// Runs a future that never waits: the fixture upstream answers at once.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the fixture upstream never waits"),
    }
}

fn request(method: &str, path: &str, upstream: &impl Upstream, now: DateTime<Utc>) -> ApiResponse {
    let url = Url::parse(&format!("https://api.shovelormelt.com{path}")).unwrap();
    block_on(handle(method, &url, upstream, now))
}

fn get(path: &str, upstream: &Fixture) -> ApiResponse {
    request("GET", path, upstream, now())
}

fn body(r: &ApiResponse) -> Value {
    serde_json::from_str(&r.body).unwrap_or_else(|e| panic!("{e}: {}", r.body))
}

fn assert_error(r: &ApiResponse, status: u16, code: &str) {
    assert_eq!(r.status, status, "{}", r.body);
    assert_eq!(body(r)["error"], code);
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
}

// --- Successful answers ---

#[test]
fn verdict_answers_from_the_forecast() {
    let upstream = Fixture::stockholm();
    let r = get("/v1/verdict?lat=59.3289&lon=18.072357", &upstream);
    assert_eq!(r.status, 200, "{}", r.body);
    assert_documented("/v1/verdict", &r);
    assert_eq!(r.header("X-Cache"), Some("MISS"));
    assert_eq!(r.header("Cache-Control"), Some("public, max-age=600"));

    let v = body(&r);
    assert_eq!(v["latitude"], 59.33);
    assert_eq!(v["longitude"], 18.07);
    assert_eq!(v["generated_at"], "2026-12-10T12:00:00Z");
    assert!(v["current_snow_cm"].as_f64().unwrap() > 5.0, "{v}");
    assert!(v.get("hourly_projection").is_none());
    // Open-Meteo is asked for the rounded location.
    let rounded = Coords {
        lat: 59.33,
        lon: 18.07,
    };
    assert_eq!(upstream.asked.borrow().as_slice(), &[rounded]);
}

#[test]
fn verdict_matches_the_engine() {
    let r = get("/v1/verdict?lat=59.33&lon=18.07", &Fixture::stockholm());
    let forecast = weather::parse_forecast(STOCKHOLM).unwrap();
    let expected = engine::assess(&forecast, now());
    let v = body(&r);
    assert_eq!(
        v["verdict"],
        serde_json::to_value(expected.verdict).unwrap()
    );
    assert_eq!(
        v["melt_by"],
        serde_json::to_value(expected.melt_by).unwrap()
    );
    assert_eq!(v["reason"], expected.reason);
    assert!((v["confidence"].as_f64().unwrap() - expected.confidence).abs() <= 0.005);
}

#[test]
fn forecast_answers_the_projection_after_now() {
    let upstream = Fixture {
        cache: CacheStatus::Hit,
        ..Fixture::stockholm()
    };
    let r = get("/v1/forecast?lat=59.33&lon=18.07", &upstream);
    assert_eq!(r.status, 200, "{}", r.body);
    assert_documented("/v1/forecast", &r);
    assert_eq!(r.header("X-Cache"), Some("HIT"));

    let hours = body(&r)["hourly_projection"].as_array().unwrap().clone();
    // 13:00 local on the 10th: hours 14:00 on the 10th through 23:00 on the 12th.
    assert_eq!(hours.len(), 10 + 48);
    assert_eq!(hours[0]["time"], "2026-12-10T14:00:00+01:00");
}

#[test]
fn coordinates_round_to_two_decimals_and_drop_negative_zero() {
    let upstream = Fixture::stockholm();
    get("/v1/verdict?lat=-0.001&lon=-179.996", &upstream);
    assert_eq!(upstream.asked.borrow()[0].key(), "lat=0.00&lon=-180.00");
}

// --- Client errors ---

#[test]
fn bad_coordinates_are_a_400() {
    for (query, message) in [
        ("", "lat is required"),
        ("?lat=59.33", "lon is required"),
        ("?lon=18.07", "lat is required"),
        ("?lat=999&lon=0", "lat must be between -90 and 90"),
        ("?lat=-90.01&lon=0", "lat must be between -90 and 90"),
        ("?lat=0&lon=180.5", "lon must be between -180 and 180"),
        ("?lat=abc&lon=0", "lat must be a number"),
        ("?lat=NaN&lon=0", "lat must be a number"),
        ("?lat=0&lon=inf", "lon must be a number"),
        ("?lat=&lon=0", "lat must be a number"),
    ] {
        let upstream = Fixture::stockholm();
        let r = get(&format!("/v1/verdict{query}"), &upstream);
        assert_error(&r, 400, "invalid_coordinates");
        assert_eq!(body(&r)["message"], message, "{query}");
        assert_documented("/v1/verdict", &r);
        assert!(
            upstream.asked.borrow().is_empty(),
            "{query} reached upstream"
        );
    }
    let r = get("/v1/forecast?lat=91&lon=0", &Fixture::stockholm());
    assert_error(&r, 400, "invalid_coordinates");
    assert_documented("/v1/forecast", &r);
}

#[test]
fn edge_coordinates_are_accepted() {
    for query in [
        "?lat=90&lon=180",
        "?lat=-90&lon=-180",
        "?lat=%2059.33&lon=18.07",
    ] {
        let r = get(&format!("/v1/verdict{query}"), &Fixture::stockholm());
        assert_eq!(r.status, 200, "{query}: {}", r.body);
    }
}

// --- Upstream problems ---

#[test]
fn an_upstream_http_error_is_a_502() {
    let r = get(
        "/v1/verdict?lat=59.33&lon=18.07",
        &Fixture::new(500, "oops"),
    );
    assert_error(&r, 502, "upstream_unavailable");
    assert_documented("/v1/verdict", &r);
}

#[test]
fn an_unparsable_upstream_answer_is_a_502() {
    let r = get(
        "/v1/verdict?lat=59.33&lon=18.07",
        &Fixture::new(200, "<html>"),
    );
    assert_error(&r, 502, "upstream_invalid");
    assert_documented("/v1/verdict", &r);

    let ragged = STOCKHOLM.replacen("\"rain\": [", "\"rain\": [0.0, ", 1);
    let r = get(
        "/v1/forecast?lat=59.33&lon=18.07",
        &Fixture::new(200, &ragged),
    );
    assert_error(&r, 502, "upstream_invalid");
}

#[test]
fn non_finite_upstream_values_are_a_502_not_a_verdict() {
    let edits: [fn(&mut Forecast); 3] = [
        |f| f.hours[50].temperature_c = f64::NAN,
        |f| f.hours[60].snowfall_cm = f64::INFINITY,
        |f| f.hours[20].snow_depth_cm = Some(f64::NAN),
    ];
    for edit in edits {
        for path in ["/v1/verdict", "/v1/forecast"] {
            let upstream = Fixture {
                edit,
                ..Fixture::stockholm()
            };
            let r = get(&format!("{path}?lat=59.33&lon=18.07"), &upstream);
            assert_error(&r, 502, "upstream_invalid");
            assert_documented(path, &r);
        }
    }
}

#[test]
fn a_forecast_that_ends_before_now_is_a_503_not_a_verdict() {
    // The fixture's last hour is 2026-12-12 23:00 local, 22:00 UTC.
    let later = Utc.with_ymd_and_hms(2026, 12, 12, 22, 30, 0).unwrap();
    for path in ["/v1/verdict", "/v1/forecast"] {
        let query = format!("{path}?lat=59.33&lon=18.07");
        let r = request("GET", &query, &Fixture::stockholm(), later);
        assert_error(&r, 503, "forecast_stale");
        assert_eq!(r.header("Retry-After"), Some("1800"));
        assert_documented(path, &r);
    }
    // An hour earlier, the last hour is still ahead.
    let earlier = later - Duration::hours(1);
    let r = request(
        "GET",
        "/v1/verdict?lat=59.33&lon=18.07",
        &Fixture::stockholm(),
        earlier,
    );
    assert_eq!(r.status, 200, "{}", r.body);
}

#[test]
fn only_usable_upstream_answers_are_worth_caching() {
    assert!(usable_upstream(200, STOCKHOLM, now()).is_ok());
    let later = now() + Duration::days(3);
    assert_eq!(
        usable_upstream(200, STOCKHOLM, later).unwrap_err().code,
        "forecast_stale"
    );
    // Every temperature null: parsing drops every hour.
    let mut all_null: Value = serde_json::from_str(STOCKHOLM).unwrap();
    let hours = all_null["hourly"]["time"].as_array().unwrap().len();
    all_null["hourly"]["temperature_2m"] = Value::Array(vec![Value::Null; hours]);
    assert_eq!(
        usable_upstream(200, &all_null.to_string(), now())
            .unwrap_err()
            .code,
        "forecast_stale"
    );
    assert_eq!(
        usable_upstream(200, "<html>", now()).unwrap_err().code,
        "upstream_invalid"
    );
    assert_eq!(
        usable_upstream(500, STOCKHOLM, now()).unwrap_err().code,
        "upstream_unavailable"
    );
}

// --- Rate limit ---

#[test]
fn rate_limited_is_a_documented_429() {
    let r = rate_limited();
    assert_error(&r, 429, "rate_limited");
    assert_eq!(r.header("Retry-After"), Some("60"));
    assert_documented("/v1/verdict", &r);
    assert_documented("/v1/forecast", &r);
}

#[test]
fn only_v1_counts_against_the_rate_limit() {
    assert!(is_rate_limited_path("GET", "/v1/verdict"));
    assert!(is_rate_limited_path("GET", "/v1/forecast"));
    assert!(is_rate_limited_path("POST", "/v1/nope"));
    assert!(!is_rate_limited_path("OPTIONS", "/v1/verdict"));
    assert!(!is_rate_limited_path("GET", "/health"));
    assert!(!is_rate_limited_path("GET", "/docs"));
}

#[test]
fn the_rate_limit_matches_wrangler_toml() {
    let toml = include_str!("../../wrangler.toml");
    let simple = format!("simple = {{ limit = {RATE_LIMIT_PER_MINUTE}, period = 60 }}");
    assert!(toml.contains(&simple), "wrangler.toml lacks {simple}");
    assert!(toml.contains("name = \"RATE_LIMITER\""));
}

// --- Other routes ---

#[test]
fn health_is_ok() {
    let r = get("/health", &Fixture::stockholm());
    assert_eq!(r.body, r#"{"ok":true}"#);
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
    assert_documented("/health", &r);
}

#[test]
fn openapi_and_docs_are_served() {
    let r = get("/openapi.json", &Fixture::stockholm());
    assert_eq!(r.status, 200);
    assert_eq!(body(&r)["openapi"], "3.1.0");
    assert_documented("/openapi.json", &r);

    let r = get("/docs", &Fixture::stockholm());
    assert_eq!(r.status, 200);
    assert!(r.body.contains("/openapi.json"));
    // Scalar is pinned to one version and checked with a subresource integrity hash.
    assert!(r.body.contains("@scalar/api-reference@1.88.0/"));
    assert!(r.body.contains(r#"integrity="sha384-"#));
    assert!(r.body.contains(r#"crossorigin="anonymous""#));
    assert_documented("/docs", &r);

    let r = get("/", &Fixture::stockholm());
    assert_eq!(r.status, 302);
    assert_eq!(r.header("Location"), Some("/docs"));
}

#[test]
fn preflight_allows_any_get() {
    let r = request("OPTIONS", "/v1/verdict", &Fixture::stockholm(), now());
    assert_eq!(r.status, 204);
    assert!(r.body.is_empty());
    assert_eq!(
        r.header("Access-Control-Allow-Methods"),
        Some("GET, HEAD, OPTIONS")
    );
    assert_eq!(r.header("Access-Control-Allow-Headers"), Some("*"));
}

#[test]
fn head_answers_like_get() {
    let r = request(
        "HEAD",
        "/v1/verdict?lat=59.33&lon=18.07",
        &Fixture::stockholm(),
        now(),
    );
    assert_eq!(r.status, 200);
}

#[test]
fn unknown_paths_and_methods_are_json_errors() {
    let r = get("/v2/verdict", &Fixture::stockholm());
    assert_error(&r, 404, "not_found");
    assert_valid("/components/schemas/Error", &body(&r));

    let r = request("POST", "/v1/verdict", &Fixture::stockholm(), now());
    assert_error(&r, 405, "method_not_allowed");
    assert_eq!(r.header("Allow"), Some("GET, HEAD, OPTIONS"));
    assert_valid("/components/schemas/Error", &body(&r));
}
