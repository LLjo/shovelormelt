//! Where forecasts come from, and which upstream answers can back a verdict.

use chrono::{DateTime, Utc};

use super::{ApiError, Coords};
use crate::engine::{self, Unusable};
use crate::weather::{self, Forecast};

/// How long a cached Open-Meteo response is reused.
pub const UPSTREAM_TTL_SECONDS: u32 = 1800;
/// How long a copy is kept to fall back on once the daily cap of upstream calls is reached.
pub const STALE_TTL_SECONDS: u32 = 6 * 3600;

/// Whether the forecast came from the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheStatus {
    Hit,
    Miss,
    /// The longer-lived copy, served because the daily cap of upstream calls is reached.
    Stale,
}

impl CacheStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            CacheStatus::Hit => "HIT",
            CacheStatus::Miss => "MISS",
            CacheStatus::Stale => "STALE",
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

pub(super) fn check_usable(forecast: &Forecast, now: DateTime<Utc>) -> Result<(), ApiError> {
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
