//! Effort model: what clearing the snow costs, and what leaving it on the ground costs.
//!
//! Effort is in minutes of work for a 50 m² driveway, roughly; only ratios between plans
//! matter. A pass costs an overhead plus the weight moved, each kilogram priced by how hard
//! the snow is, and the whole load priced up when it is deep. The overhead is a broom's for
//! light snow and a shovel's for snow that needs clearing. Snow left lying costs a little
//! every hour.
//!
//! How much snow and ice there is goes by its [`load`]: its weight, with ice counting more.
//! What snow left lying costs grows with the load without a jump: nothing up to
//! [`NEED_FROM_KG_M2`], in full from [`CLEAR_FROZEN_KG_M2`], in proportion between ([`need`]).
//! Snow that never needs clearing is swept away some day, at a broom's overhead from
//! [`TRACE_KG_M2`] on and a share of it below. A plan's cost then never jumps as the snow on
//! the ground crosses a line, so a little more snowfall can only make a plan a little dearer.

use crate::snowpack::{HourWeather, Layer, Pack};

use super::{CLEAR_FROZEN_KG_M2, TRACE_KG_M2};

/// Getting ready, the shovel, the edges: paid once per pass over snow that needs a shovel...
pub const PASS_OVERHEAD_MIN: f64 = 15.0;
/// ...and this much for a broom over next to nothing; in between, in proportion to the load.
pub const BRUSH_OVERHEAD_MIN: f64 = 5.0;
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

/// Ice needs clearing from this weight, less than powder: a glaze is slippery long before it
/// is deep. A refrozen layer's [`load`] counts its weight up to [`CLEAR_FROZEN_KG_M2`] / this
/// many times.
pub const CLEAR_ICE_KG_M2: f64 = 2.0;
/// Snow and ice start to need clearing from this load, half of [`CLEAR_FROZEN_KG_M2`]: about
/// 3 cm of fresh powder or 2 cm of Open-Meteo snowfall. Less is not worth a pass: a broom
/// will do, or nothing at all. See [`need`].
pub const NEED_FROM_KG_M2: f64 = 0.5 * CLEAR_FROZEN_KG_M2;

/// Snow on the ground costs this much per hour once its load is [`NUISANCE_FULL_KG_M2`]...
pub const NUISANCE_MIN_PER_H: f64 = 0.5;
/// ...and proportionally less when lighter: about 10 cm of fresh snow.
pub const NUISANCE_FULL_KG_M2: f64 = 10.0;
/// Snow the forecast does not melt is cleared when it ends, after lying this much longer.
pub const TAIL_HOURS: f64 = 24.0;
/// Missing a "clear by" time costs as much as this many minutes of shovelling.
pub const DEADLINE_PENALTY_MIN: f64 = 120.0;

/// The snow and ice of `pack` as the weight of powder that matters as much, kg/m²: its frozen
/// mass, with a refrozen layer counting up to [`CLEAR_FROZEN_KG_M2`] / [`CLEAR_ICE_KG_M2`]
/// times, by the square root of its refrozen share as in [`hardness`]. Settling leaves it as
/// it is, and more snow only adds to it.
pub fn load(pack: &Pack) -> f64 {
    load_of(pack.layers().iter().copied())
}

fn load_of(layers: impl Iterator<Item = Layer>) -> f64 {
    let ice = CLEAR_FROZEN_KG_M2 / CLEAR_ICE_KG_M2 - 1.0;
    layers
        .map(|l| l.frozen_kg_m2 * (1.0 + ice * l.refrozen_fraction().sqrt()))
        .sum()
}

/// Whether there is enough snow and ice to need a shovel: a [`load`] of
/// [`CLEAR_FROZEN_KG_M2`] or more.
pub fn worth_clearing(pack: &Pack) -> bool {
    load(pack) >= CLEAR_FROZEN_KG_M2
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

/// How much `pack` needs clearing, 0..=1, by its [`load`]: 0 up to [`NEED_FROM_KG_M2`], 1
/// from [`CLEAR_FROZEN_KG_M2`], linear in between.
pub fn need(pack: &Pack) -> f64 {
    ((load(pack) - NEED_FROM_KG_M2) / (CLEAR_FROZEN_KG_M2 - NEED_FROM_KG_M2)).clamp(0.0, 1.0)
}

/// Whether there is something to clear: a [`load`] of [`NEED_FROM_KG_M2`] or more.
pub fn something_to_clear(pack: &Pack) -> bool {
    load(pack) >= NEED_FROM_KG_M2
}

/// Whether there is more than a trace of snow or ice: a [`load`] of [`TRACE_KG_M2`] or more.
pub fn any_snow(pack: &Pack) -> bool {
    load(pack) >= TRACE_KG_M2
}

/// Whether there is more than a trace of snow or ice, its water counted as the ice it turns
/// into when it freezes: slush that is about to freeze is there to clear, even when its snow
/// alone is a trace.
pub fn any_snow_or_slush(pack: &Pack) -> bool {
    let frozen = pack.layers().iter().map(|l| Layer {
        frozen_kg_m2: l.frozen_kg_m2 + l.liquid_kg_m2,
        refrozen_kg_m2: l.refrozen_kg_m2 + l.liquid_kg_m2,
        liquid_kg_m2: 0.0,
        ..*l
    });
    load_of(frozen) >= TRACE_KG_M2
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

/// The overhead of a pass over `pack`: a broom's over next to nothing, rising with the
/// [`load`] to a shovel's at [`CLEAR_FROZEN_KG_M2`]. It rises less than in proportion, so two
/// passes always cost more overhead than one over the same snow.
pub fn overhead(pack: &Pack) -> f64 {
    BRUSH_OVERHEAD_MIN
        + (PASS_OVERHEAD_MIN - BRUSH_OVERHEAD_MIN) * (load(pack) / CLEAR_FROZEN_KG_M2).min(1.0)
}

/// Effort of a pass over `pack`, however little is there: the overhead and the work.
pub fn pass_effort(pack: &Pack) -> f64 {
    overhead(pack) + work(pack)
}

/// Effort to clear `pack` in one pass; zero for a trace.
pub fn clear_effort(pack: &Pack) -> f64 {
    if any_snow(pack) {
        pass_effort(pack)
    } else {
        0.0
    }
}

/// Cost of leaving `pack` on the ground for an hour, as far as it [`need`]s clearing.
pub fn nuisance(pack: &Pack) -> f64 {
    need(pack) * NUISANCE_MIN_PER_H * (load(pack) / NUISANCE_FULL_KG_M2).min(1.0)
}

/// What is left on the ground when the planning window ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeftOver {
    /// What it costs, nuisance included.
    pub cost: f64,
    /// The shovelling it takes.
    pub effort: f64,
    /// How far it still [`need`]s clearing when the forecast ends: 0 when it melts or stays
    /// light enough for a broom.
    pub stays: f64,
}

/// What `pack`, still on the ground when the planning window ends, costs. `tail` is the rest
/// of the forecast without new snow, and the snow costs its nuisance through all of it. As
/// far as the snow still needs clearing when the forecast ends ([`need`]), it is cleared as
/// it was when the window ended, after lying [`TAIL_HOURS`] longer. The rest is not worth a
/// pass of its own: it is swept away some day, at a pass's overhead (a share of it under
/// [`TRACE_KG_M2`]) and its work, its water drained. So snow that falls after the last pass
/// costs a sweep, as leaving light snow does, and a pass while it still snows pays for it.
pub fn left_over(pack: &Pack, tail: &[HourWeather]) -> LeftOver {
    let mut later = *pack;
    let mut lying = 0.0;
    for w in tail {
        later.step(w);
        lying += nuisance(&later);
    }
    let stays = need(&later);
    let sweep = (load(&later) / TRACE_KG_M2).min(1.0) * overhead(&later) + dry_work(&later);
    let effort = stays * pass_effort(pack) + (1.0 - stays) * sweep;
    LeftOver {
        cost: lying + stays * TAIL_HOURS * nuisance(pack) + effort,
        effort,
        stays,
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
    fn a_trace_costs_next_to_nothing() {
        // 0.8 kg/m² of cold fluff: over 1 cm deep, and still a trace.
        let dusting = powder(0.8);
        assert!(
            dusting.depth_cm() > 1.0,
            "{} cm of fluff",
            dusting.depth_cm()
        );
        assert!(!any_snow(&dusting));
        assert_eq!(clear_effort(&dusting), 0.0);
        assert_eq!(clear_effort(&Pack::EMPTY), 0.0);
        assert_eq!(nuisance(&dusting), 0.0);
        // Left, it is swept away some day: a share of a sweep.
        let left = left_over(&dusting, &[]).cost;
        assert!(
            left > work(&dusting) && left < pass_effort(&dusting),
            "{left}"
        );
        assert_eq!(left_over(&Pack::EMPTY, &[]).cost, 0.0);
    }

    #[test]
    fn light_snow_costs_a_sweep_whenever_it_is_cleared() {
        // About 3.5 cm of fluff: more than a trace, less than is worth a pass.
        let light = powder(2.5);
        assert!(any_snow(&light) && !something_to_clear(&light));
        assert_eq!(nuisance(&light), 0.0);
        // So leaving it costs what clearing it now does, and a broom's overhead is less than a
        // shovel's.
        let now = pass_effort(&light);
        assert!((left_over(&light, &[]).cost - now).abs() < 1e-9);
        assert!(
            overhead(&light) < PASS_OVERHEAD_MIN - 2.0,
            "{}",
            overhead(&light)
        );
        assert_eq!(overhead(&powder(CLEAR_FROZEN_KG_M2)), PASS_OVERHEAD_MIN);
    }

    #[test]
    fn two_passes_cost_more_overhead_than_one() {
        // So splitting snow into small, cheap sweeps never beats one pass.
        for a in [0.0, 0.5, 1.0, 2.0, 3.0, 5.0] {
            for b in [0.5, 1.0, 2.0, 3.0, 5.0] {
                let (one, two) = (
                    overhead(&powder(a + b)),
                    overhead(&powder(a)) + overhead(&powder(b)),
                );
                assert!(one < two, "{a} + {b} kg/m²: {one} vs {two}");
            }
        }
    }

    #[test]
    fn ice_counts_more_than_powder() {
        let ice = |kg: f64| Pack::of(Layer::glaze(kg));
        assert_eq!(load(&ice(1.0)), CLEAR_FROZEN_KG_M2 / CLEAR_ICE_KG_M2);
        assert!(something_to_clear(&ice(1.0)) && !something_to_clear(&powder(1.0)));
        assert_eq!(need(&ice(CLEAR_ICE_KG_M2)), 1.0);
        assert!(any_snow(&ice(0.4)));
        // Wet snow counts as its snow; once it refreezes, as crust.
        let wet = Pack::of(Layer {
            liquid_kg_m2: 0.3,
            ..Layer::new_snow(3.0, 0.0)
        });
        let crust = Pack::of(Layer {
            refrozen_kg_m2: 0.3,
            ..Layer::new_snow(3.0, 0.0)
        });
        assert_eq!(load(&wet), 3.0);
        assert!(load(&crust) > 4.0, "{}", load(&crust));
        // Slush counts its water as the ice it can turn into, so a trace of snow in 1 kg/m² of
        // water is there to clear.
        let slush = Pack::of(Layer {
            liquid_kg_m2: 1.0,
            ..Layer::new_snow(0.3, 0.0)
        });
        assert!(!any_snow(&slush) && any_snow_or_slush(&slush));
        assert!(!any_snow_or_slush(&powder(0.8)) && !any_snow_or_slush(&Pack::EMPTY));
    }

    #[test]
    fn leaving_snow_costs_more_with_every_gram() {
        // Across the lines and the ramps between them, the cost of leaving snow never jumps.
        let cold = [HourWeather {
            temperature_c: -6.0,
            ..HourWeather::default()
        }; 12];
        let cost = |swe: f64| {
            let p = powder(swe);
            (nuisance(&p), left_over(&p, &cold).cost)
        };
        let mut last = cost(0.0);
        for i in 1..=1600 {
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
