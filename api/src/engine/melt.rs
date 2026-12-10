//! Hourly melt model: how much snow one hour of weather can melt.

use crate::weather::Hour;

/// Melt per degree-hour above 0 °C, in cm of snow depth.
pub const DEGREE_HOUR_FACTOR_CM: f64 = 0.15;
/// Share of incoming shortwave radiation that snow reflects.
pub const SNOW_ALBEDO: f64 = 0.8;
/// Assumed density of lying snow, used to turn melted water into depth.
pub const SNOW_DENSITY_KG_M3: f64 = 300.0;
/// Energy needed to melt 1 kg of ice at 0 °C.
pub const LATENT_HEAT_FUSION_J_KG: f64 = 334_000.0;
/// Below this air temperature, sunshine only warms the snowpack and melts nothing.
pub const SOLAR_MIN_TEMP_C: f64 = -2.0;
/// Extra melt per mm of rain falling on snow above 0 °C, in cm of snow depth.
pub const RAIN_MELT_CM_PER_MM: f64 = 0.1;

/// Melt drivers for one hour, in cm of snow depth, before capping at the depth on the ground.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeltPotential {
    pub warmth_cm: f64,
    pub sun_cm: f64,
    pub rain_cm: f64,
}

impl MeltPotential {
    pub fn total(&self) -> f64 {
        self.warmth_cm + self.sun_cm + self.rain_cm
    }

    /// Sum of several hours' potentials.
    pub fn sum<'a>(hours: impl IntoIterator<Item = &'a MeltPotential>) -> MeltPotential {
        hours
            .into_iter()
            .fold(MeltPotential::default(), |acc, p| MeltPotential {
                warmth_cm: acc.warmth_cm + p.warmth_cm,
                sun_cm: acc.sun_cm + p.sun_cm,
                rain_cm: acc.rain_cm + p.rain_cm,
            })
    }
}

/// Snow depth melted by 1 W/m² of shortwave radiation over one hour.
fn sun_cm_per_wm2_hour() -> f64 {
    let melted_kg_per_m2 = 3600.0 * (1.0 - SNOW_ALBEDO) / LATENT_HEAT_FUSION_J_KG;
    // 1 kg/m² of water is 1 mm; spread at SNOW_DENSITY it is 1000/density mm of snow.
    melted_kg_per_m2 * (1000.0 / SNOW_DENSITY_KG_M3) / 10.0
}

/// How much snow this hour's weather could melt.
pub fn melt_potential(hour: &Hour) -> MeltPotential {
    let t = hour.temperature_c;
    MeltPotential {
        warmth_cm: DEGREE_HOUR_FACTOR_CM * t.max(0.0),
        sun_cm: if t > SOLAR_MIN_TEMP_C {
            hour.shortwave_radiation_wm2.max(0.0) * sun_cm_per_wm2_hour()
        } else {
            0.0
        },
        rain_cm: if t > 0.0 {
            RAIN_MELT_CM_PER_MM * hour.rain_mm.max(0.0)
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn hour(temp: f64, rain: f64, sun: f64) -> Hour {
        Hour {
            time: NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap(),
            temperature_c: temp,
            precipitation_mm: rain,
            rain_mm: rain,
            snowfall_cm: 0.0,
            snow_depth_cm: None,
            shortwave_radiation_wm2: sun,
            wind_speed_kmh: None,
            dew_point_c: None,
        }
    }

    #[test]
    fn nothing_melts_in_a_hard_freeze() {
        assert_eq!(melt_potential(&hour(-5.0, 0.0, 400.0)).total(), 0.0);
    }

    #[test]
    fn adds_warmth_sun_and_rain() {
        let mild = melt_potential(&hour(2.0, 3.0, 400.0));
        assert!((mild.warmth_cm - 0.3).abs() < 1e-9);
        assert!((mild.rain_cm - 0.3).abs() < 1e-9);
        // 400 W/m² for an hour, 20 % absorbed, melts ~2.9 mm of 300 kg/m³ snow.
        assert!((mild.sun_cm - 0.2874).abs() < 1e-3, "{}", mild.sun_cm);
    }

    #[test]
    fn sun_works_slightly_below_freezing_warmth_and_rain_do_not() {
        let cold_sun = melt_potential(&hour(-1.0, 3.0, 400.0));
        assert_eq!(cold_sun.warmth_cm + cold_sun.rain_cm, 0.0);
        assert!(cold_sun.sun_cm > 0.0);
    }

    #[test]
    fn sums_hours() {
        let p = melt_potential(&hour(2.0, 3.0, 0.0));
        let total = MeltPotential::sum([&p, &p]);
        assert!((total.total() - 1.2).abs() < 1e-9);
    }
}
