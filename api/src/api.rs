//! Public API v1: routing, validation and response bodies.
//!
//! Pure apart from the [`Upstream`] it is handed, so it runs natively in tests.
//! `lib.rs` adds what needs the Workers runtime: rate limiting, the cache, CORS.

#[cfg(test)]
mod tests;

use chrono::{DateTime, FixedOffset, SubsecRound, Utc};
use serde::Serialize;
use serde_json::json;
use worker::Url;

use crate::engine::{self, Alternative, PlannedPass, ProjectedHour, Unusable, VerdictKind};
use crate::snowpack::Condition;
use crate::weather::{self, Forecast};

pub const OPENAPI_JSON: &str = include_str!("../openapi.json");
pub const DOCS_HTML: &str = include_str!("docs.html");

/// How long a cached Open-Meteo response is reused.
pub const UPSTREAM_TTL_SECONDS: u32 = 1800;
/// Requests per minute per IP on `/v1/*`. The limit itself is set in `wrangler.toml`.
pub const RATE_LIMIT_PER_MINUTE: u32 = 60;

const NO_STORE: &str = "no-store";
/// Verdicts and projections: clients may reuse them for a while.
const V1_CACHE_CONTROL: &str = "public, max-age=600";
const STATIC_CACHE_CONTROL: &str = "public, max-age=3600";
const JSON: &str = "application/json; charset=utf-8";

/// Coordinates rounded to 2 decimals (about 1 km), for caching and privacy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coords {
    pub lat: f64,
    pub lon: f64,
}

impl Coords {
    /// Reads `lat` and `lon` from the query string.
    pub fn from_query(url: &Url) -> Result<Self, ApiError> {
        let param = |name: &str| {
            url.query_pairs()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
        };
        Ok(Coords {
            lat: coordinate(param("lat"), "lat", 90.0)?,
            lon: coordinate(param("lon"), "lon", 180.0)?,
        })
    }

    /// Identifies the rounded location, e.g. `lat=59.33&lon=18.07`.
    pub fn key(&self) -> String {
        format!("lat={:.2}&lon={:.2}", self.lat, self.lon)
    }
}

fn coordinate(raw: Option<String>, name: &str, limit: f64) -> Result<f64, ApiError> {
    let invalid = |message: String| ApiError::new(400, "invalid_coordinates", message);
    let raw = raw.ok_or_else(|| invalid(format!("{name} is required")))?;
    let value: f64 = raw
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
        .ok_or_else(|| invalid(format!("{name} must be a number")))?;
    if !(-limit..=limit).contains(&value) {
        return Err(invalid(format!(
            "{name} must be between -{limit} and {limit}"
        )));
    }
    // Adding 0.0 turns -0.0 into 0.0.
    Ok((value * 100.0).round() / 100.0 + 0.0)
}

/// A JSON error: `{"error": code, "message": message}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            message: message.into(),
        }
    }

    fn upstream_unavailable(message: impl Into<String>) -> Self {
        ApiError::new(502, "upstream_unavailable", message)
    }

    fn upstream_invalid(message: impl Into<String>) -> Self {
        ApiError::new(502, "upstream_invalid", message)
    }
}

/// Whether the forecast came from the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheStatus {
    Hit,
    Miss,
}

impl CacheStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            CacheStatus::Hit => "HIT",
            CacheStatus::Miss => "MISS",
        }
    }
}

/// Where forecasts come from: Open-Meteo through the Cache API in the Worker, fixtures in tests.
// Workers futures are not `Send`, so callers could not use a `Send` bound anyway.
#[allow(async_fn_in_trait)]
pub trait Upstream {
    async fn forecast(&self, coords: Coords) -> Result<(Forecast, CacheStatus), ApiError>;
}

/// Turns an Open-Meteo answer into a forecast, or the error the API reports for it.
pub fn parse_upstream(status: u16, body: &str) -> Result<Forecast, ApiError> {
    if status != 200 {
        return Err(ApiError::upstream_unavailable(format!(
            "the weather service answered HTTP {status}"
        )));
    }
    weather::parse_forecast(body).map_err(|e| ApiError::upstream_invalid(e.to_string()))
}

/// [`parse_upstream`], and the forecast can back a verdict at `now`. Only an answer that
/// passes this is worth caching: anything else would keep failing after Open-Meteo recovers.
pub fn usable_upstream(status: u16, body: &str, now: DateTime<Utc>) -> Result<Forecast, ApiError> {
    let forecast = parse_upstream(status, body)?;
    check_usable(&forecast, now)?;
    Ok(forecast)
}

fn check_usable(forecast: &Forecast, now: DateTime<Utc>) -> Result<(), ApiError> {
    engine::check_usable(forecast, now).map_err(|e| match e {
        Unusable::NonFinite => {
            ApiError::upstream_invalid("the weather service sent values that are not numbers")
        }
        Unusable::NoFutureHours => ApiError::new(
            503,
            "forecast_stale",
            "the weather service has no forecast after the current hour",
        ),
    })
}

/// The error for an upstream that could not be reached at all.
pub fn upstream_unreachable(detail: impl std::fmt::Display) -> ApiError {
    ApiError::upstream_unavailable(format!(
        "the weather service could not be reached: {detail}"
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApiResponse {
    pub status: u16,
    /// Everything but CORS, which the Worker adds to every response.
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

impl ApiResponse {
    fn new(status: u16, content_type: &str, cache_control: &str, body: String) -> Self {
        ApiResponse {
            status,
            headers: vec![
                ("Content-Type", content_type.to_string()),
                ("Cache-Control", cache_control.to_string()),
            ],
            body,
        }
    }

    fn json(status: u16, cache_control: &str, body: &impl Serialize) -> Self {
        let body = serde_json::to_string(body).expect("API bodies serialize");
        ApiResponse::new(status, JSON, cache_control, body)
    }

    fn with_header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

impl From<ApiError> for ApiResponse {
    fn from(e: ApiError) -> Self {
        let response = ApiResponse::json(
            e.status,
            NO_STORE,
            &json!({ "error": e.code, "message": e.message }),
        );
        match e.status {
            503 => response.with_header("Retry-After", UPSTREAM_TTL_SECONDS.to_string()),
            _ => response,
        }
    }
}

/// The 429 answer when a client goes over [`RATE_LIMIT_PER_MINUTE`].
pub fn rate_limited() -> ApiResponse {
    ApiResponse::from(ApiError::new(
        429,
        "rate_limited",
        format!("too many requests: the limit is {RATE_LIMIT_PER_MINUTE} per minute per IP"),
    ))
    .with_header("Retry-After", "60")
}

/// Whether a request to `path` counts against the rate limit.
pub fn is_rate_limited_path(method: &str, path: &str) -> bool {
    method != "OPTIONS" && path.starts_with("/v1/")
}

const PATHS: [&str; 5] = [
    "/v1/verdict",
    "/v1/forecast",
    "/health",
    "/openapi.json",
    "/docs",
];

/// Answers one request. `now` is the current time.
pub async fn handle(
    method: &str,
    url: &Url,
    upstream: &impl Upstream,
    now: DateTime<Utc>,
) -> ApiResponse {
    let path = url.path();
    if method == "OPTIONS" {
        return ApiResponse::new(204, "text/plain", STATIC_CACHE_CONTROL, String::new())
            .with_header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
            .with_header("Access-Control-Allow-Headers", "*")
            .with_header("Access-Control-Max-Age", "86400");
    }
    if path == "/" {
        return ApiResponse::new(302, "text/plain", STATIC_CACHE_CONTROL, String::new())
            .with_header("Location", "/docs");
    }
    if !PATHS.contains(&path) {
        return ApiError::new(404, "not_found", format!("no such endpoint: {path}")).into();
    }
    if method != "GET" && method != "HEAD" {
        return ApiResponse::from(ApiError::new(
            405,
            "method_not_allowed",
            format!("{path} only answers GET"),
        ))
        .with_header("Allow", "GET, HEAD, OPTIONS");
    }
    match path {
        "/v1/verdict" => verdict(url, upstream, now).await,
        "/v1/forecast" => forecast(url, upstream, now).await,
        "/health" => ApiResponse::json(200, NO_STORE, &json!({ "ok": true })),
        "/openapi.json" => {
            ApiResponse::new(200, JSON, STATIC_CACHE_CONTROL, OPENAPI_JSON.to_string())
        }
        _ => ApiResponse::new(
            200,
            "text/html; charset=utf-8",
            STATIC_CACHE_CONTROL,
            DOCS_HTML.to_string(),
        ),
    }
}

/// Body of `GET /v1/verdict`: the engine's verdict without the hourly projection.
#[derive(Serialize)]
struct VerdictBody {
    latitude: f64,
    longitude: f64,
    generated_at: DateTime<Utc>,
    verdict: VerdictKind,
    plan: Vec<PlannedPass>,
    snow_condition_now: Option<Condition>,
    alternatives: Vec<Alternative>,
    melt_by: Option<DateTime<FixedOffset>>,
    confidence: f64,
    current_snow_cm: f64,
    new_snow_next_24h_cm: f64,
    reason: String,
}

/// Body of `GET /v1/forecast`: the hourly projection behind the verdict.
#[derive(Serialize)]
struct ForecastBody {
    latitude: f64,
    longitude: f64,
    generated_at: DateTime<Utc>,
    hourly_projection: Vec<ProjectedHour>,
}

async fn verdict(url: &Url, upstream: &impl Upstream, now: DateTime<Utc>) -> ApiResponse {
    match assess(url, upstream, now).await {
        Ok((coords, v, cache)) => {
            let body = VerdictBody {
                latitude: coords.lat,
                longitude: coords.lon,
                generated_at: now.trunc_subsecs(0),
                verdict: v.verdict,
                plan: v.plan.into_iter().map(round_pass).collect(),
                snow_condition_now: v.snow_condition_now,
                alternatives: v
                    .alternatives
                    .into_iter()
                    .map(|a| Alternative {
                        plan: a.plan.into_iter().map(round_pass).collect(),
                        expected_effort: round2(a.expected_effort),
                    })
                    .collect(),
                melt_by: v.melt_by,
                confidence: round2(v.confidence),
                current_snow_cm: round2(v.current_snow_cm),
                new_snow_next_24h_cm: round2(v.new_snow_next_24h_cm),
                reason: v.reason,
            };
            ApiResponse::json(200, V1_CACHE_CONTROL, &body).with_header("X-Cache", cache.as_str())
        }
        Err(e) => e.into(),
    }
}

async fn forecast(url: &Url, upstream: &impl Upstream, now: DateTime<Utc>) -> ApiResponse {
    match assess(url, upstream, now).await {
        Ok((coords, v, cache)) => {
            let hourly_projection = v
                .hourly_projection
                .into_iter()
                .map(|p| ProjectedHour {
                    melt_cm: round2(p.melt_cm),
                    snow_depth_cm: round2(p.snow_depth_cm),
                    swe_kg_m2: round2(p.swe_kg_m2),
                    shovel_effort: round2(p.shovel_effort),
                    ..p
                })
                .collect();
            let body = ForecastBody {
                latitude: coords.lat,
                longitude: coords.lon,
                generated_at: now.trunc_subsecs(0),
                hourly_projection,
            };
            ApiResponse::json(200, V1_CACHE_CONTROL, &body).with_header("X-Cache", cache.as_str())
        }
        Err(e) => e.into(),
    }
}

async fn assess(
    url: &Url,
    upstream: &impl Upstream,
    now: DateTime<Utc>,
) -> Result<(Coords, engine::Verdict, CacheStatus), ApiError> {
    let coords = Coords::from_query(url)?;
    let (forecast, cache) = upstream.forecast(coords).await?;
    check_usable(&forecast, now)?;
    Ok((coords, engine::assess(&forecast, now), cache))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn round_pass(p: PlannedPass) -> PlannedPass {
    PlannedPass {
        expected_effort: round2(p.expected_effort),
        depth_cm: round2(p.depth_cm),
        ..p
    }
}
