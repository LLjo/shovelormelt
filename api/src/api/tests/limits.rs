//! The limits that protect the API and Open-Meteo's free quota: the per-IP rate limit and the
//! daily cap on upstream calls.

use serde_json::Value;

use super::schema::assert_documented;
use super::*;

/// The daily cap is reached and no stale copy is cached.
struct AtCapacity;

impl Upstream for AtCapacity {
    async fn forecast(&self, _coords: Coords) -> Result<(Forecast, CacheStatus), ApiError> {
        Err(ApiError::daily_capacity(now()))
    }
}

#[test]
fn at_the_daily_cap_without_a_stale_copy_is_a_503_until_utc_midnight() {
    for path in ["/v1/verdict", "/v1/forecast"] {
        let r = get(&format!("{path}?lat=59.33&lon=18.07"), &AtCapacity);
        assert_error(&r, 503, "daily_capacity");
        // now() is 12:00 UTC.
        assert_eq!(r.header("Retry-After"), Some("43200"));
        assert_documented(path, &r);
    }
}

#[test]
fn a_stale_copy_is_a_normal_answer_marked_stale() {
    let upstream = Fixture {
        cache: CacheStatus::Stale,
        ..Fixture::stockholm()
    };
    for path in ["/v1/verdict", "/v1/forecast"] {
        let r = get(&format!("{path}?lat=59.33&lon=18.07"), &upstream);
        assert_eq!(r.status, 200, "{}", r.body);
        assert_eq!(r.header("X-Cache"), Some("STALE"));
        assert_documented(path, &r);
    }
}

#[test]
fn x_cache_values_are_documented() {
    let doc: Value = serde_json::from_str(OPENAPI_JSON).unwrap();
    let documented = &doc["components"]["headers"]["X-Cache"]["schema"]["enum"];
    let values: Vec<&str> = [CacheStatus::Hit, CacheStatus::Miss, CacheStatus::Stale]
        .into_iter()
        .map(CacheStatus::as_str)
        .collect();
    assert_eq!(documented, &serde_json::json!(values));
}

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
    let toml = include_str!("../../../wrangler.toml");
    let simple = format!("simple = {{ limit = {RATE_LIMIT_PER_MINUTE}, period = 60 }}");
    assert!(toml.contains(&simple), "wrangler.toml lacks {simple}");
    assert!(toml.contains("name = \"RATE_LIMITER\""));
}
