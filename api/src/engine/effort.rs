//! Effort model: what clearing the snow costs, and what leaving it on the ground costs.
//!
//! Effort is in minutes of work for a 50 m² driveway, roughly; only ratios between plans
//! matter. A pass costs a fixed overhead plus the weight moved, each kilogram priced by how
//! hard the snow is, and the whole load priced up when it is deep. Snow left lying costs a
//! little every hour.

use crate::snowpack::{Layer, Pack};

use super::CLEAR_DEPTH_CM;

/// Getting ready, the tools, the edges: paid once per pass.
pub const PASS_OVERHEAD_MIN: f64 = 15.0;
/// Pushing 1 kg/m² of powder off the driveway.
pub const MIN_PER_KG_M2: f64 = 1.0;
/// Snow up to this bulk density can be pushed...
pub const PUSH_DENSITY_KG_M3: f64 = 150.0;
/// ...from this one on it has to be lifted.
pub const LIFT_DENSITY_KG_M3: f64 = 400.0;
/// Extra effort per kg when lifting instead of pushing.
pub const LIFT_EXTRA: f64 = 1.0;
/// Extra effort per kg for fully sticky snow (it clings to the shovel).
pub const STICKY_EXTRA: f64 = 1.0;
/// Extra effort per kg for solid ice (chipping), scaled by √(refrozen share).
pub const ICE_EXTRA: f64 = 10.0;
/// A pass costs (1 + depth / this) times more: deep snow is thrown, not pushed.
pub const THROW_DEPTH_CM: f64 = 30.0;

/// Snow on the ground costs this much per hour once it is [`NUISANCE_FULL_CM`] deep...
pub const NUISANCE_MIN_PER_H: f64 = 0.5;
/// ...and proportionally less when shallower.
pub const NUISANCE_FULL_CM: f64 = 10.0;
/// Snow still there when the forecast ends is cleared then, after lying this much longer.
pub const TAIL_HOURS: f64 = 24.0;
/// Missing a "clear by" time costs as much as this many minutes of shovelling.
pub const DEADLINE_PENALTY_MIN: f64 = 120.0;

/// Whether there is enough snow to bother: [`CLEAR_DEPTH_CM`] or more.
pub fn worth_clearing(pack: &Pack) -> bool {
    pack.depth_cm() >= CLEAR_DEPTH_CM
}

/// Effort per kg of this layer, relative to pushing powder: 1 for powder, about 2–3 for wet,
/// sticky or slushy snow, 3–7 for crust and 7–12 for ice (12 for glaze).
pub fn hardness(layer: &Layer) -> f64 {
    let lift = ((layer.density_kg_m3() - PUSH_DENSITY_KG_M3)
        / (LIFT_DENSITY_KG_M3 - PUSH_DENSITY_KG_M3))
        .clamp(0.0, 1.0);
    1.0 + LIFT_EXTRA * lift
        + STICKY_EXTRA * layer.stickiness()
        + ICE_EXTRA * layer.refrozen_fraction().sqrt()
}

/// Effort to clear `pack` in one pass; zero when there is too little to bother.
pub fn clear_effort(pack: &Pack) -> f64 {
    if !worth_clearing(pack) {
        return 0.0;
    }
    let work: f64 = pack
        .layers()
        .iter()
        .map(|l| l.mass_kg_m2() * hardness(l))
        .sum();
    PASS_OVERHEAD_MIN + MIN_PER_KG_M2 * work * (1.0 + pack.depth_cm() / THROW_DEPTH_CM)
}

/// Cost of leaving `pack` on the ground for an hour.
pub fn nuisance(pack: &Pack) -> f64 {
    if !worth_clearing(pack) {
        return 0.0;
    }
    NUISANCE_MIN_PER_H * (pack.depth_cm() / NUISANCE_FULL_CM).min(1.0)
}

/// Cost of `pack` still being there when the forecast ends.
pub fn left_over(pack: &Pack) -> f64 {
    clear_effort(pack) + TAIL_HOURS * nuisance(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snowpack::{HourWeather, Layer};

    fn powder(swe: f64) -> Pack {
        Pack::of(Layer::new_snow(swe, -6.0))
    }

    #[test]
    fn too_little_snow_costs_nothing() {
        let dusting = powder(0.5);
        assert!(dusting.depth_cm() < CLEAR_DEPTH_CM);
        assert_eq!(clear_effort(&dusting), 0.0);
        assert_eq!(nuisance(&dusting), 0.0);
        assert_eq!(clear_effort(&Pack::EMPTY), 0.0);
    }

    #[test]
    fn harder_snow_costs_more_per_kg() {
        let powder = Layer::new_snow(10.0, -6.0);
        let wet = Layer {
            liquid_kg_m2: 0.5,
            ..powder
        };
        let crust = Layer {
            refrozen_kg_m2: 0.5,
            ..powder
        };
        let ice = Layer::glaze(10.0);
        assert_eq!(hardness(&powder), 1.0);
        assert!(hardness(&wet) > 1.8, "{}", hardness(&wet));
        assert!(hardness(&crust) > hardness(&wet));
        assert!(hardness(&ice) > 10.0);
    }

    #[test]
    fn deeper_snow_costs_more_than_in_proportion() {
        let one = clear_effort(&powder(10.0)) - PASS_OVERHEAD_MIN;
        let two = clear_effort(&powder(20.0)) - PASS_OVERHEAD_MIN;
        assert!(two > 2.0 * one);
    }

    #[test]
    fn ten_cm_of_powder_is_about_half_an_hour() {
        // 10 cm of Open-Meteo snowfall, as it falls.
        let mut p = Pack::EMPTY;
        p.step(&HourWeather {
            temperature_c: -6.0,
            snowfall_kg_m2: 10.0 * crate::snowpack::SWE_PER_SNOWFALL_CM,
            ..HourWeather::default()
        });
        let effort = clear_effort(&p);
        assert!(effort > 25.0 && effort < 50.0, "{effort}");
    }

    #[test]
    fn nuisance_grows_with_depth_up_to_a_cap() {
        assert!(nuisance(&powder(3.0)) < nuisance(&powder(6.0)));
        assert_eq!(nuisance(&powder(20.0)), NUISANCE_MIN_PER_H);
        assert_eq!(nuisance(&powder(40.0)), NUISANCE_MIN_PER_H);
    }
}
