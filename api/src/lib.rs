pub mod api;
pub mod engine;
pub mod snowpack;
pub mod weather;

use chrono::{DateTime, Utc};
use worker::{
    console_log, console_warn, event, Cache, Context, Env, Fetch, Headers, Request, Response,
    Result, Url,
};

use api::{ApiError, ApiResponse, CacheStatus, Coords, Upstream};
use weather::Forecast;

/// Binding of the `[[ratelimits]]` entry in `wrangler.toml`.
const RATE_LIMITER: &str = "RATE_LIMITER";

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let method = req.method().to_string();
    let response = if api::is_rate_limited_path(&method, url.path()) && over_limit(&req, &env).await
    {
        api::rate_limited()
    } else {
        let now = now();
        let upstream = CachedOpenMeteo {
            now,
            origin: url.origin().ascii_serialization(),
            base: env
                .var("OPEN_METEO_URL")
                .map(|v| v.to_string())
                .unwrap_or_else(|_| weather::OPEN_METEO_URL.to_string()),
        };
        api::handle(&method, &url, &upstream, now).await
    };
    into_response(response)
}

fn now() -> DateTime<Utc> {
    let millis = worker::Date::now().as_millis() as i64;
    DateTime::from_timestamp_millis(millis).expect("the clock is in range")
}

/// Whether the caller's IP has used up its requests. Fails open: a missing binding or a
/// limiter error lets the request through.
async fn over_limit(req: &Request, env: &Env) -> bool {
    let limiter = match env.rate_limiter(RATE_LIMITER) {
        Ok(limiter) => limiter,
        Err(e) => {
            console_warn!(
                "no {RATE_LIMITER} binding, so no rate limit: letting the request through ({e})"
            );
            return false;
        }
    };
    let ip = req
        .headers()
        .get("CF-Connecting-IP")
        .ok()
        .flatten()
        .unwrap_or_else(|| "unknown".to_string());
    match limiter.limit(ip).await {
        Ok(outcome) => !outcome.success,
        Err(e) => {
            console_warn!("the rate limiter failed, letting the request through: {e}");
            false
        }
    }
}

fn into_response(r: ApiResponse) -> Result<Response> {
    let headers = Headers::new();
    for (name, value) in &r.headers {
        headers.set(name, value)?;
    }
    headers.set("Access-Control-Allow-Origin", "*")?;
    headers.set("Access-Control-Expose-Headers", "X-Cache, Retry-After")?;
    let response = if r.body.is_empty() {
        Response::empty()?
    } else {
        Response::ok(r.body)?
    };
    Ok(response.with_status(r.status).with_headers(headers))
}

/// Open-Meteo behind the Workers Cache API, keyed by rounded coordinates.
struct CachedOpenMeteo {
    /// What a forecast must still cover to be cached or reused.
    now: DateTime<Utc>,
    /// Origin of the incoming request; cache keys live under it.
    origin: String,
    base: String,
}

impl Upstream for CachedOpenMeteo {
    async fn forecast(
        &self,
        coords: Coords,
    ) -> std::result::Result<(Forecast, CacheStatus), ApiError> {
        let key = format!("{}/__cache/open-meteo/v1?{}", self.origin, coords.key());
        let cache = Cache::default();
        if let Some(mut hit) = cache.get(&key, false).await.ok().flatten() {
            if let Ok(body) = hit.text().await {
                if let Ok(forecast) = api::usable_upstream(200, &body, self.now) {
                    console_log!("open-meteo cache HIT {}", coords.key());
                    return Ok((forecast, CacheStatus::Hit));
                }
            }
        }
        console_log!("open-meteo cache MISS {}", coords.key());

        let url = Url::parse(&weather::forecast_url_from(
            &self.base, coords.lat, coords.lon,
        ))
        .map_err(api::upstream_unreachable)?;
        let mut response = Fetch::Url(url)
            .send()
            .await
            .map_err(api::upstream_unreachable)?;
        let body = response.text().await.map_err(api::upstream_unreachable)?;
        // Only forecasts that can back a verdict are cached, so a bad answer is retried on the
        // next request instead of being served for the whole TTL.
        let forecast = api::usable_upstream(response.status_code(), &body, self.now)?;

        let headers = Headers::new();
        let cache_control = format!("public, max-age={}", api::UPSTREAM_TTL_SECONDS);
        let stored = headers
            .set("Cache-Control", &cache_control)
            .and_then(|_| Response::ok(body))
            .map(|r| r.with_headers(headers));
        match stored {
            Ok(stored) => {
                if let Err(e) = cache.put(&key, stored).await {
                    console_warn!("caching the forecast failed: {e}");
                }
            }
            Err(e) => console_warn!("caching the forecast failed: {e}"),
        }
        Ok((forecast, CacheStatus::Miss))
    }
}
