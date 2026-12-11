use super::*;
use crate::snowpack::{HourWeather, Layer};

const D: Driveway = Driveway {
    area_m2: Driveway::REFERENCE_M2,
};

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
    assert_eq!(clear_effort(&dusting, D), 0.0);
    assert_eq!(clear_effort(&Pack::EMPTY, D), 0.0);
    assert_eq!(nuisance(&dusting), 0.0);
    // Left, it is swept away some day: a share of a sweep.
    let left = left_over(&dusting, &[], D).cost;
    assert!(
        left > work(&dusting, D) && left < pass_effort(&dusting, D),
        "{left}"
    );
    assert_eq!(left_over(&Pack::EMPTY, &[], D).cost, 0.0);
}

#[test]
fn light_snow_costs_a_sweep_whenever_it_is_cleared() {
    // About 3.5 cm of fluff: more than a trace, less than is worth a pass.
    let light = powder(2.5);
    assert!(any_snow(&light) && !something_to_clear(&light));
    assert_eq!(nuisance(&light), 0.0);
    // So leaving it costs what clearing it now does, and a broom's overhead is less than a
    // shovel's.
    let now = pass_effort(&light, D);
    assert!((left_over(&light, &[], D).cost - now).abs() < 1e-9);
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
        (nuisance(&p), left_over(&p, &cold, D).cost)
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
    let one = clear_effort(&powder(10.0), D) - PASS_OVERHEAD_MIN;
    let two = clear_effort(&powder(20.0), D) - PASS_OVERHEAD_MIN;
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
    let effort = clear_effort(&p, D);
    assert!(effort > 25.0 && effort < 50.0, "{effort}");
}

#[test]
fn nuisance_grows_with_depth_up_to_a_cap() {
    assert!(nuisance(&powder(3.0)) < nuisance(&powder(6.0)));
    assert_eq!(nuisance(&powder(20.0)), NUISANCE_MIN_PER_H);
    assert_eq!(nuisance(&powder(40.0)), NUISANCE_MIN_PER_H);
}

#[test]
fn a_bigger_driveway_costs_more_work_and_the_same_overhead() {
    let pack = powder(10.0);
    let at = |area_m2: f64| Driveway { area_m2 };
    // 100 m² is 50 m²'s overhead, and twice its work.
    assert_eq!(
        pass_effort(&pack, at(100.0)),
        overhead(&pack) + 2.0 * work(&pack, D)
    );
    assert_eq!(overhead(&pack), overhead(&powder(10.0)));
    assert!(clear_effort(&pack, at(5.0)) < clear_effort(&pack, D));
    assert!(clear_effort(&pack, D) < clear_effort(&pack, at(2000.0)));
    // Leaving it costs more work to sweep later, too.
    let tail = [HourWeather::default(); 6];
    assert!(left_over(&pack, &tail, D).effort < left_over(&pack, &tail, at(200.0)).effort);
}
