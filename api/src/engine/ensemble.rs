//! The ensemble: perturbed versions of the forecast, so the planner can prefer plans that
//! hold up when the forecast is a little off.

use crate::snowpack::HourWeather;

/// Precipitation falls as snow at or below this temperature...
pub const SNOW_ONLY_C: f64 = 0.0;
/// ...as rain at or above this one, and as a mix in between.
pub const RAIN_ONLY_C: f64 = 2.0;

/// One perturbed version of the forecast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Member {
    pub temperature_offset_c: f64,
    pub snowfall_scale: f64,
}

const fn member(temperature_offset_c: f64, snowfall_scale: f64) -> Member {
    Member {
        temperature_offset_c,
        snowfall_scale,
    }
}

/// The forecast as is, then temperature ±0.5 and ±1.5 °C with snowfall -30 %, as is and +30 %.
pub const MEMBERS: [Member; 13] = [
    member(0.0, 1.0),
    member(-1.5, 0.7),
    member(-1.5, 1.0),
    member(-1.5, 1.3),
    member(-0.5, 0.7),
    member(-0.5, 1.0),
    member(-0.5, 1.3),
    member(0.5, 0.7),
    member(0.5, 1.0),
    member(0.5, 1.3),
    member(1.5, 0.7),
    member(1.5, 1.0),
    member(1.5, 1.3),
];

/// Share of precipitation that falls as snow at `t`, by temperature alone.
fn snow_share(t: f64) -> f64 {
    ((RAIN_ONLY_C - t) / (RAIN_ONLY_C - SNOW_ONLY_C)).clamp(0.0, 1.0)
}

/// `w` as `m` sees it. Shifting the temperature moves precipitation between rain and snow as
/// far as the shift crosses the rain/snow band; then snowfall is scaled.
pub fn perturb(w: &HourWeather, m: &Member) -> HourWeather {
    let t = w.temperature_c + m.temperature_offset_c;
    let precipitation = w.snowfall_kg_m2 + w.rain_mm;
    let mut snowfall = w.snowfall_kg_m2;
    let mut rain = w.rain_mm;
    if precipitation > 0.0 {
        let share = snowfall / precipitation;
        let shifted = (share + snow_share(t) - snow_share(w.temperature_c)).clamp(0.0, 1.0) - share;
        snowfall += precipitation * shifted;
        rain -= precipitation * shifted;
    }
    HourWeather {
        temperature_c: t,
        snowfall_kg_m2: (snowfall * m.snowfall_scale).max(0.0),
        rain_mm: rain.max(0.0),
        ..*w
    }
}
