//! Effort model: what clearing the snow costs, and what leaving it on the ground costs.
//!
//! Effort is in minutes of work for a 50 m² driveway, roughly; only ratios between plans
//! matter. A pass costs a fixed overhead plus the weight moved, each kilogram priced by how
//! hard the snow is, and the whole load priced up when it is deep. Snow left lying costs a
//! little every hour.
//!
//! What snow left lying costs grows with its weight without a jump: nothing up to
//! [`NEED_FROM_KG_M2`], in full from [`CLEAR_FROZEN_KG_M2`], in proportion between ([`need`]).
//! A plan's cost then never jumps as the snow on the ground crosses a line, so a little more
//! snowfall can only make a plan a little dearer.

use crate::snowpack::{HourWeather, Layer, Pack};

use super::CLEAR_FROZEN_KG_M2;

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

/// Snow and ice start to need clearing from this weight, half of [`CLEAR_FROZEN_KG_M2`]; see
/// [`need`]. Alternatives only shovel this much or more.
pub const NEED_FROM_KG_M2: f64 = 0.5 * CLEAR_FROZEN_KG_M2;

/// Snow on the ground costs this much per hour once it is [`NUISANCE_FULL_CM`] deep...
pub const NUISANCE_MIN_PER_H: f64 = 0.5;
/// ...and proportionally less when shallower.
pub const NUISANCE_FULL_CM: f64 = 10.0;
/// Snow the forecast does not melt is cleared when it ends, after lying this much longer.
pub const TAIL_HOURS: f64 = 24.0;
/// Missing a "clear by" time costs as much as this many minutes of shovelling.
pub const DEADLINE_PENALTY_MIN: f64 = 120.0;

/// Whether there is enough snow and ice to bother: [`CLEAR_FROZEN_KG_M2`] or more. It goes by
/// weight, so settling never clears snow away and a glaze of ice counts.
pub fn worth_clearing(pack: &Pack) -> bool {
    pack.frozen_kg_m2() >= CLEAR_FROZEN_KG_M2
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

/// How much `pack` needs clearing, 0..=1, by the weight of its snow and ice: 0 up to
/// [`NEED_FROM_KG_M2`], 1 from [`CLEAR_FROZEN_KG_M2`], linear in between.
pub fn need(pack: &Pack) -> f64 {
    ((pack.frozen_kg_m2() - NEED_FROM_KG_M2) / (CLEAR_FROZEN_KG_M2 - NEED_FROM_KG_M2))
        .clamp(0.0, 1.0)
}

/// Whether there is something to clear: [`NEED_FROM_KG_M2`] or more.
pub fn something_to_clear(pack: &Pack) -> bool {
    pack.frozen_kg_m2() >= NEED_FROM_KG_M2
}

/// The work of moving `pack`, without the overhead of a pass.
pub fn work(pack: &Pack) -> f64 {
    work_of(pack.layers().iter().copied(), pack.depth_cm())
}

/// The work of moving the snow and ice of `pack`, its water drained.
fn dry_work(pack: &Pack) -> f64 {
    let dry = pack.layers().iter().map(|l| Layer {
        liquid_kg_m2: 0.0,
        ..*l
    });
    work_of(dry, pack.depth_cm())
}

fn work_of(layers: impl Iterator<Item = Layer>, depth_cm: f64) -> f64 {
    let kg: f64 = layers.map(|l| l.mass_kg_m2() * hardness(&l)).sum();
    MIN_PER_KG_M2 * kg * (1.0 + depth_cm / THROW_DEPTH_CM)
}

/// Effort of a shovel pass over `pack`, however little is there: the overhead and the work.
pub fn pass_effort(pack: &Pack) -> f64 {
    PASS_OVERHEAD_MIN + work(pack)
}

/// Effort to clear `pack` in one pass; zero when there is too little to bother.
pub fn clear_effort(pack: &Pack) -> f64 {
    if worth_clearing(pack) {
        pass_effort(pack)
    } else {
        0.0
    }
}

/// Cost of leaving `pack` on the ground for an hour, as far as it [`need`]s clearing.
pub fn nuisance(pack: &Pack) -> f64 {
    need(pack) * NUISANCE_MIN_PER_H * (pack.depth_cm() / NUISANCE_FULL_CM).min(1.0)
}

/// What is left on the ground when the planning window ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeftOver {
    /// What it costs, nuisance included.
    pub cost: f64,
    /// The shovelling it takes.
    pub effort: f64,
}

/// What `pack`, still on the ground when the planning window ends, costs. `tail` is the rest
/// of the forecast without new snow, and the snow costs its nuisance through all of it. As
/// far as the snow still needs clearing when the forecast ends ([`need`]), it is cleared as
/// it was when the window ended, after lying [`TAIL_HOURS`] longer. The rest is not worth a
/// pass of its own: it costs its share of the work, its water drained, as it will be cleared
/// with the next snow.
pub fn left_over(pack: &Pack, tail: &[HourWeather]) -> LeftOver {
    let mut later = *pack;
    let mut lying = 0.0;
    for w in tail {
        later.step(w);
        lying += nuisance(&later);
    }
    let stays = need(&later);
    let effort = stays * pass_effort(pack) + (1.0 - stays) * dry_work(&later);
    LeftOver {
        cost: lying + stays * TAIL_HOURS * nuisance(pack) + effort,
        effort,
    }
}

/// `w` without its snowfall: the tail after the window only decides whether the snow already
/// there melts. Snow that falls later is the next plan's.
pub fn without_snowfall(w: &HourWeather) -> HourWeather {
    HourWeather {
        snowfall_kg_m2: 0.0,
        ..*w
    }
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
        let dusting = powder(0.8);
        assert!(
            dusting.depth_cm() > 1.0,
            "{} cm of fluff",
            dusting.depth_cm()
        );
        assert_eq!(clear_effort(&dusting), 0.0);
        assert_eq!(clear_effort(&Pack::EMPTY), 0.0);
        let trace = powder(0.4);
        assert_eq!(nuisance(&trace), 0.0);
        assert_eq!(left_over(&trace, &[]).cost, work(&trace));
    }

    #[test]
    fn leaving_snow_costs_more_with_every_gram() {
        // Across the line and the ramp below it, the cost of leaving snow never jumps.
        let cold = [HourWeather {
            temperature_c: -6.0,
            ..HourWeather::default()
        }; 12];
        let cost = |swe: f64| {
            let p = powder(swe);
            (nuisance(&p), left_over(&p, &cold).cost)
        };
        let mut last = cost(0.0);
        for i in 1..=400 {
            let now = cost(i as f64 * 0.005);
            assert!(now.0 >= last.0 && now.1 >= last.1, "{now:?} < {last:?}");
            assert!(now.1 - last.1 < 0.5, "{} kg/m²: jumps", i as f64 * 0.005);
            last = now;
        }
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
