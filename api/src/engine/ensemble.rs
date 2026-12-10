//! The ensemble: perturbed versions of the forecast, so the planner can prefer plans that
//! hold up when the forecast is a little off. Each version counts as much as it is likely.

use crate::snowpack::HourWeather;

/// Precipitation falls as snow at or below this temperature...
pub const SNOW_ONLY_C: f64 = 0.0;
/// ...as rain at or above this one, and as a mix in between.
pub const RAIN_ONLY_C: f64 = 2.0;
/// The forecast's temperature error is taken to be normal with this standard deviation...
pub const TEMPERATURE_SD_C: f64 = 1.0;
/// ...and its snowfall error, as a factor, with this one.
pub const SNOWFALL_SD: f64 = 0.3;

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

/// How likely each member is, summing to 1. Each temperature offset counts as a normal error
/// of [`TEMPERATURE_SD_C`] makes it, shared among its members by their snowfall scale as one
/// of [`SNOWFALL_SD`] does. The forecast as is stands alone for its offset, so it is the most
/// likely member, and the ±1.5 °C members are the tails, not half of the futures.
pub fn weights() -> [f64; MEMBERS.len()] {
    let normal = |x: f64, sd: f64| (-0.5 * (x / sd).powi(2)).exp();
    let scale = |m: &Member| normal(m.snowfall_scale - 1.0, SNOWFALL_SD);
    let mut w = MEMBERS.map(|m| {
        let offset: f64 = MEMBERS
            .iter()
            .filter(|o| o.temperature_offset_c == m.temperature_offset_c)
            .map(scale)
            .sum();
        normal(m.temperature_offset_c, TEMPERATURE_SD_C) * scale(&m) / offset
    });
    let total: f64 = w.iter().sum();
    w.iter_mut().for_each(|x| *x /= total);
    w
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forecast_as_is_is_the_likeliest_member_and_the_tails_the_least() {
        let w = weights();
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        let by_offset = |dt: f64| -> f64 {
            MEMBERS
                .iter()
                .zip(w)
                .filter(|(m, _)| m.temperature_offset_c == dt)
                .map(|(_, w)| w)
                .sum()
        };
        // As likely warmer as colder, and less likely the further off.
        assert_eq!(by_offset(0.5), by_offset(-0.5));
        assert_eq!(by_offset(1.5), by_offset(-1.5));
        assert!(by_offset(0.0) > by_offset(0.5) && by_offset(0.5) > 2.0 * by_offset(1.5));
        assert!(w.iter().skip(1).all(|&x| x < w[0]));
        // The ±1.5 °C members stand for about a fifth of the futures, not half.
        let tails = by_offset(1.5) + by_offset(-1.5);
        assert!(tails > 0.15 && tails < 0.25, "{tails}");
    }
}
