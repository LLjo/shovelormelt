//! The query string of `/v1/*`: the location and the user's pass, validated.

use chrono::{DateTime, Duration, SubsecRound, Utc};
use worker::Url;

use super::ApiError;
use crate::engine::effort::Driveway;

/// `shoveled_at` may go back this far: the forecast fetched has this much history.
pub const SHOVELED_MAX_AGE_HOURS: i64 = 72;
/// `shoveled_at` may be this far ahead of the server's clock, for clients whose clock runs fast.
pub const SHOVELED_SKEW_MINUTES: i64 = 5;

/// `area_m2` may be this small...
pub const AREA_MIN_M2: f64 = 5.0;
/// ...and this large.
pub const AREA_MAX_M2: f64 = 2000.0;

/// Coordinates rounded to 2 decimals (about 1 km), for caching and privacy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coords {
    pub lat: f64,
    pub lon: f64,
}

impl Coords {
    /// Reads `lat` and `lon` from the query string.
    pub fn from_query(url: &Url) -> Result<Self, ApiError> {
        Ok(Coords {
            lat: coordinate(param(url, "lat"), "lat", 90.0)?,
            lon: coordinate(param(url, "lon"), "lon", 180.0)?,
        })
    }

    /// Identifies the rounded location, e.g. `lat=59.33&lon=18.07`.
    pub fn key(&self) -> String {
        format!("lat={:.2}&lon={:.2}", self.lat, self.lon)
    }
}

fn param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

/// Reads `shoveled_at` from the query string: an RFC 3339 time with an offset, or `now`. Empty
/// is the same as absent. It must lie within the last [`SHOVELED_MAX_AGE_HOURS`]; up to
/// [`SHOVELED_SKEW_MINUTES`] ahead of `now` counts as now.
pub fn shoveled_at(url: &Url, now: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, ApiError> {
    let invalid = |message: String| ApiError::new(400, "invalid_shoveled_at", message);
    let Some(raw) = param(url, "shoveled_at").filter(|v| !v.trim().is_empty()) else {
        return Ok(None);
    };
    let mut raw = raw.trim().to_string();
    // A `+` left unencoded in a query string arrives as a space: `08:00:00 01:00`.
    if let Some(i) = raw
        .len()
        .checked_sub(6)
        .filter(|&i| raw.as_bytes()[i] == b' ')
    {
        raw.replace_range(i..=i, "+");
    }
    let at = if raw.eq_ignore_ascii_case("now") {
        now
    } else {
        DateTime::parse_from_rfc3339(&raw)
            .map_err(|_| {
                invalid(format!(
                    "shoveled_at must be now or an RFC 3339 time with an offset, \
like 2026-12-10T08:00:00+01:00; got {raw:?}"
                ))
            })?
            .with_timezone(&Utc)
    };
    if at < now - Duration::hours(SHOVELED_MAX_AGE_HOURS) {
        return Err(invalid(format!(
            "shoveled_at must be within the last {SHOVELED_MAX_AGE_HOURS} hours"
        )));
    }
    if at > now + Duration::minutes(SHOVELED_SKEW_MINUTES) {
        return Err(invalid("shoveled_at is in the future".to_string()));
    }
    Ok(Some(at.min(now).trunc_subsecs(0)))
}

/// Reads `area_m2` from the query string: the driveway's area, a number from [`AREA_MIN_M2`] to
/// [`AREA_MAX_M2`], rounded to a whole m². Empty or absent is the reference 50 m².
pub fn area_m2(url: &Url) -> Result<f64, ApiError> {
    let invalid = |message: String| ApiError::new(400, "invalid_area", message);
    let Some(raw) = param(url, "area_m2").filter(|v| !v.trim().is_empty()) else {
        return Ok(Driveway::REFERENCE_M2);
    };
    let value: f64 = raw
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
        .ok_or_else(|| invalid("area_m2 must be a number".to_string()))?;
    if !(AREA_MIN_M2..=AREA_MAX_M2).contains(&value) {
        return Err(invalid(format!(
            "area_m2 must be between {AREA_MIN_M2} and {AREA_MAX_M2}"
        )));
    }
    Ok(value.round())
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
