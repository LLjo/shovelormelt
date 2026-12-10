//! Open-Meteo forecast client.
//!
//! Parsing is pure and tested natively; only [`fetch_forecast`] touches the network
//! (through `worker::Fetch`, so it runs in the Workers runtime).

use std::fmt;

use chrono::NaiveDateTime;
use serde::Deserialize;

pub const OPEN_METEO_URL: &str = "https://api.open-meteo.com/v1/forecast";

const HOURLY_VARIABLES: &str = "temperature_2m,precipitation,rain,snowfall,snow_depth,\
shortwave_radiation,wind_speed_10m,dew_point_2m";

/// Hourly forecast for one location, in the location's local wall-clock time.
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    /// Offset of the local times in `hours` from UTC.
    pub utc_offset_seconds: i32,
    /// Sorted by `time`, one entry per hour.
    pub hours: Vec<Hour>,
}

/// One forecast hour. Instantaneous values (temperature, depth, wind, dew point) are
/// at `time`; sums (precipitation, rain, snowfall) and the radiation mean cover the
/// hour that ends at `time`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    pub time: NaiveDateTime,
    pub temperature_c: f64,
    pub precipitation_mm: f64,
    pub rain_mm: f64,
    pub snowfall_cm: f64,
    pub snow_depth_cm: Option<f64>,
    pub shortwave_radiation_wm2: f64,
    pub wind_speed_kmh: Option<f64>,
    pub dew_point_c: Option<f64>,
}

#[derive(Debug)]
pub enum ForecastError {
    Json(serde_json::Error),
    Time(String),
    Shape(&'static str),
}

impl fmt::Display for ForecastError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForecastError::Json(e) => write!(f, "invalid forecast JSON: {e}"),
            ForecastError::Time(t) => write!(f, "invalid forecast time {t:?}"),
            ForecastError::Shape(field) => {
                write!(f, "forecast field {field} does not match the time axis")
            }
        }
    }
}

impl std::error::Error for ForecastError {}

/// Request URL for a 3-day hourly forecast (plus yesterday) at `lat`/`lon`.
pub fn forecast_url(lat: f64, lon: f64) -> String {
    format!(
        "{OPEN_METEO_URL}?latitude={lat}&longitude={lon}&hourly={HOURLY_VARIABLES}\
&past_days=1&forecast_days=3&timezone=auto"
    )
}

#[derive(Deserialize)]
struct RawForecast {
    utc_offset_seconds: i32,
    hourly: RawHourly,
}

#[derive(Deserialize)]
struct RawHourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    precipitation: Vec<Option<f64>>,
    rain: Vec<Option<f64>>,
    snowfall: Vec<Option<f64>>,
    snow_depth: Vec<Option<f64>>,
    shortwave_radiation: Vec<Option<f64>>,
    wind_speed_10m: Vec<Option<f64>>,
    dew_point_2m: Vec<Option<f64>>,
}

/// Parses an Open-Meteo response requested with [`forecast_url`].
///
/// Hours without a temperature are dropped. Missing sums count as zero. Snow depth
/// is converted from metres to centimetres.
pub fn parse_forecast(json: &str) -> Result<Forecast, ForecastError> {
    let raw: RawForecast = serde_json::from_str(json).map_err(ForecastError::Json)?;
    let h = raw.hourly;
    let n = h.time.len();
    let columns = [
        ("temperature_2m", h.temperature_2m.len()),
        ("precipitation", h.precipitation.len()),
        ("rain", h.rain.len()),
        ("snowfall", h.snowfall.len()),
        ("snow_depth", h.snow_depth.len()),
        ("shortwave_radiation", h.shortwave_radiation.len()),
        ("wind_speed_10m", h.wind_speed_10m.len()),
        ("dew_point_2m", h.dew_point_2m.len()),
    ];
    if let Some((field, _)) = columns.iter().find(|(_, len)| *len != n) {
        return Err(ForecastError::Shape(field));
    }

    let mut hours = Vec::with_capacity(n);
    for (i, t) in h.time.iter().enumerate() {
        let time = NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M")
            .map_err(|_| ForecastError::Time(t.clone()))?;
        let Some(temperature_c) = h.temperature_2m[i] else {
            continue;
        };
        hours.push(Hour {
            time,
            temperature_c,
            precipitation_mm: h.precipitation[i].unwrap_or(0.0),
            rain_mm: h.rain[i].unwrap_or(0.0),
            snowfall_cm: h.snowfall[i].unwrap_or(0.0),
            snow_depth_cm: h.snow_depth[i].map(|m| m * 100.0),
            shortwave_radiation_wm2: h.shortwave_radiation[i].unwrap_or(0.0),
            wind_speed_kmh: h.wind_speed_10m[i],
            dew_point_c: h.dew_point_2m[i],
        });
    }
    hours.sort_by_key(|hour| hour.time);
    Ok(Forecast {
        utc_offset_seconds: raw.utc_offset_seconds,
        hours,
    })
}

/// Fetches and parses the forecast for `lat`/`lon` from Open-Meteo.
pub async fn fetch_forecast(lat: f64, lon: f64) -> worker::Result<Forecast> {
    let url = worker::Url::parse(&forecast_url(lat, lon))?;
    let mut response = worker::Fetch::Url(url).send().await?;
    let status = response.status_code();
    if status != 200 {
        return Err(worker::Error::RustError(format!(
            "Open-Meteo answered HTTP {status}"
        )));
    }
    let body = response.text().await?;
    parse_forecast(&body).map_err(|e| worker::Error::RustError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESPONSE: &str = r#"{
        "latitude": 59.33, "longitude": 18.06, "utc_offset_seconds": 3600,
        "timezone": "Europe/Stockholm",
        "hourly_units": {"time": "iso8601", "snow_depth": "m", "snowfall": "cm"},
        "hourly": {
            "time": ["2026-12-10T00:00", "2026-12-10T01:00", "2026-12-10T02:00"],
            "temperature_2m": [-1.5, null, 0.4],
            "precipitation": [0.3, 0.0, null],
            "rain": [0.0, 0.0, 0.2],
            "snowfall": [0.21, 0.0, 0.0],
            "snow_depth": [0.12, 0.12, null],
            "shortwave_radiation": [0.0, 0.0, 0.0],
            "wind_speed_10m": [11.2, 9.0, null],
            "dew_point_2m": [-3.0, -3.1, -1.0]
        }
    }"#;

    #[test]
    fn url_requests_the_variables_the_engine_needs() {
        let url = forecast_url(59.33, 18.06);
        assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?"));
        for param in [
            "latitude=59.33",
            "longitude=18.06",
            "temperature_2m",
            "snowfall",
            "snow_depth",
            "shortwave_radiation",
            "dew_point_2m",
            "past_days=1",
            "forecast_days=3",
            "timezone=auto",
        ] {
            assert!(url.contains(param), "{url} lacks {param}");
        }
    }

    #[test]
    fn parses_hours_units_and_nulls() {
        let f = parse_forecast(RESPONSE).unwrap();
        assert_eq!(f.utc_offset_seconds, 3600);
        // The hour with a null temperature is dropped.
        assert_eq!(f.hours.len(), 2);
        let first = &f.hours[0];
        assert_eq!(first.time.to_string(), "2026-12-10 00:00:00");
        assert_eq!(first.snow_depth_cm, Some(12.0));
        assert_eq!(first.snowfall_cm, 0.21);
        assert_eq!(first.wind_speed_kmh, Some(11.2));
        let last = &f.hours[1];
        assert_eq!(last.time.to_string(), "2026-12-10 02:00:00");
        assert_eq!(last.precipitation_mm, 0.0);
        assert_eq!(last.snow_depth_cm, None);
        assert_eq!(last.wind_speed_kmh, None);
    }

    #[test]
    fn rejects_ragged_columns_and_bad_times() {
        let ragged = RESPONSE.replace("[0.0, 0.0, 0.2]", "[0.0, 0.2]");
        assert!(matches!(
            parse_forecast(&ragged),
            Err(ForecastError::Shape("rain"))
        ));
        let bad_time = RESPONSE.replace("2026-12-10T01:00", "yesterday");
        assert!(matches!(
            parse_forecast(&bad_time),
            Err(ForecastError::Time(_))
        ));
        assert!(matches!(parse_forecast("{}"), Err(ForecastError::Json(_))));
    }
}
