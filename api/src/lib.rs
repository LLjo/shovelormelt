pub mod api;
pub mod budget;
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
    // `wrangler dev` reports the route's http host, so also require Cloudflare's own scheme header.
    let visitor_is_http = req
        .headers()
        .get("CF-Visitor")
        .ok()
        .flatten()
        .is_some_and(|v| v.contains(r#""scheme":"http""#));
    if let Some(location) = visitor_is_http.then(|| https_redirect(&url)).flatten() {
        // Redirect responses have immutable headers, so build this one by hand.
        let headers = Headers::new();
        headers.set("Location", &location)?;
        headers.set("Access-Control-Allow-Origin", "*")?;
        return Ok(Response::empty()?.with_status(301).with_headers(headers));
    }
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
            cap: daily_cap(&env),
            env: &env,
        };
        api::handle(&method, &url, &upstream, now).await
    };
    into_response(response)
}

/// Where a plain-HTTP request to a shovelormelt.com host should go instead. Local and
/// `workers.dev` requests are left alone.
fn https_redirect(url: &Url) -> Option<String> {
    let on_site = url
        .host_str()
        .is_some_and(|h| h == "shovelormelt.com" || h.ends_with(".shovelormelt.com"));
    if url.scheme() != "http" || !on_site {
        return None;
    }
    let mut secure = url.clone();
    secure.set_scheme("https").ok()?;
    let _ = secure.set_port(None);
    Some(secure.to_string())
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

/// `UPSTREAM_DAILY_CAP`, or the default if it is missing or not a whole number.
fn daily_cap(env: &Env) -> u32 {
    let Ok(raw) = env.var(budget::CAP_VAR) else {
        return budget::DEFAULT_DAILY_CAP;
    };
    budget::parse_cap(&raw.to_string()).unwrap_or_else(|| {
        console_warn!(
            "{} is not a whole number, using {}",
            budget::CAP_VAR,
            budget::DEFAULT_DAILY_CAP
        );
        budget::DEFAULT_DAILY_CAP
    })
}

/// Asks today's [`budget::UpstreamBudget`] for one Open-Meteo call. Fails open, like the rate
/// limiter: a missing binding or a failing object lets the call through.
async fn take_upstream_call(env: &Env, now: DateTime<Utc>, cap: u32) -> bool {
    let asked = async {
        let stub = env
            .durable_object(budget::BINDING)?
            .get_by_name(&budget::day_key(now))?;
        let mut response = stub
            .fetch_with_str(&format!("https://budget/take?cap={cap}"))
            .await?;
        if response.status_code() != 200 {
            return Err(worker::Error::RustError(format!(
                "HTTP {}: {}",
                response.status_code(),
                response.text().await.unwrap_or_default()
            )));
        }
        response.json::<budget::Take>().await
    };
    match asked.await {
        Ok(take) => take.allowed,
        Err(e) => {
            console_warn!("the upstream budget failed, letting the call through: {e}");
            true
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

/// Open-Meteo behind the Workers Cache API, keyed by rounded coordinates, and behind the daily
/// budget of upstream calls.
struct CachedOpenMeteo<'a> {
    /// What a forecast must still cover to be cached or reused.
    now: DateTime<Utc>,
    /// Origin of the incoming request; cache keys live under it.
    origin: String,
    base: String,
    /// Upstream calls allowed per UTC day.
    cap: u32,
    env: &'a Env,
}

impl CachedOpenMeteo<'_> {
    /// The cache key for `coords`: `kind` is `open-meteo` for the fresh copy, `open-meteo-stale`
    /// for the one kept for when the daily cap is reached. `v2`: forecasts with 3 past days.
    fn key(&self, kind: &str, coords: Coords) -> String {
        format!("{}/__cache/{kind}/v2?{}", self.origin, coords.key())
    }

    /// A cached answer under `key` that can still back a verdict.
    async fn cached(&self, cache: &Cache, key: &str) -> Option<Forecast> {
        let mut hit = cache.get(key, false).await.ok().flatten()?;
        let body = hit.text().await.ok()?;
        api::usable_upstream(200, &body, self.now).ok()
    }
}

/// Stores `body` under `key` for `ttl_seconds`. A failure only costs a later cache miss.
async fn store(cache: &Cache, key: &str, body: &str, ttl_seconds: u32) {
    let headers = Headers::new();
    let cache_control = format!("public, max-age={ttl_seconds}");
    let stored = headers
        .set("Cache-Control", &cache_control)
        .and_then(|_| Response::ok(body))
        .map(|r| r.with_headers(headers));
    match stored {
        Ok(stored) => {
            if let Err(e) = cache.put(key, stored).await {
                console_warn!("caching the forecast failed: {e}");
            }
        }
        Err(e) => console_warn!("caching the forecast failed: {e}"),
    }
}

impl Upstream for CachedOpenMeteo<'_> {
    async fn forecast(
        &self,
        coords: Coords,
    ) -> std::result::Result<(Forecast, CacheStatus), ApiError> {
        let fresh_key = self.key("open-meteo", coords);
        let stale_key = self.key("open-meteo-stale", coords);
        let cache = Cache::default();
        if let Some(forecast) = self.cached(&cache, &fresh_key).await {
            console_log!("open-meteo cache HIT {}", coords.key());
            return Ok((forecast, CacheStatus::Hit));
        }
        // Only a call that reaches Open-Meteo counts against the daily cap.
        if !take_upstream_call(self.env, self.now, self.cap).await {
            if let Some(forecast) = self.cached(&cache, &stale_key).await {
                console_log!("open-meteo daily cap reached, cache STALE {}", coords.key());
                return Ok((forecast, CacheStatus::Stale));
            }
            console_log!(
                "open-meteo daily cap of {} reached, no stale copy of {}",
                self.cap,
                coords.key()
            );
            return Err(ApiError::daily_capacity(self.now));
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

        store(&cache, &fresh_key, &body, api::UPSTREAM_TTL_SECONDS).await;
        store(&cache, &stale_key, &body, api::STALE_TTL_SECONDS).await;
        Ok((forecast, CacheStatus::Miss))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redirect(url: &str) -> Option<String> {
        https_redirect(&Url::parse(url).unwrap())
    }

    #[test]
    fn plain_http_on_the_site_goes_to_https_keeping_path_and_query() {
        assert_eq!(
            redirect("http://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07").as_deref(),
            Some("https://api.shovelormelt.com/v1/verdict?lat=59.33&lon=18.07")
        );
    }

    #[test]
    fn https_local_and_workers_dev_are_left_alone() {
        assert_eq!(redirect("https://api.shovelormelt.com/docs"), None);
        assert_eq!(redirect("http://localhost:8787/health"), None);
        assert_eq!(
            redirect("http://shovelormelt-api-preview.x.workers.dev/"),
            None
        );
        assert_eq!(redirect("http://evilshovelormelt.com/"), None);
    }
}
