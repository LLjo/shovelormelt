use super::*;

fn weather(t: f64) -> HourWeather {
    HourWeather {
        temperature_c: t,
        wind_ms: DEFAULT_WIND_MS,
        ..HourWeather::default()
    }
}

fn snowing(t: f64, swe: f64) -> HourWeather {
    HourWeather {
        snowfall_kg_m2: swe,
        ..weather(t)
    }
}

fn run(pack: &mut Pack, w: HourWeather, hours: usize) {
    for _ in 0..hours {
        pack.step(&w);
    }
}

#[test]
fn hourly_factors_match_their_time_scales() {
    assert!((SETTLE_KEEP - (-1.0 / SETTLING_H).exp()).abs() < 1e-12);
    assert!((ALBEDO_KEEP_COLD - (-1.0 / ALBEDO_DECAY_COLD_H).exp()).abs() < 1e-12);
    assert!((ALBEDO_KEEP_MELT - (-1.0 / ALBEDO_DECAY_MELT_H).exp()).abs() < 1e-12);
}

#[test]
fn new_snow_is_lighter_when_colder() {
    assert!((new_snow_density(0.0) - 119.17).abs() < 0.01);
    assert!((new_snow_density(-10.0) - 69.0).abs() < 0.5);
    assert!(new_snow_density(-5.0) < new_snow_density(-1.0));
    assert!(new_snow_density(1.0) > new_snow_density(0.0));
    assert_eq!(new_snow_density(10.0), 200.0);
}

#[test]
fn cold_snowfall_piles_up_as_dry_powder() {
    let mut p = Pack::EMPTY;
    run(&mut p, snowing(-6.0, 1.0), 10);
    assert!((p.swe_kg_m2() - 10.0).abs() < 1e-9);
    // About 73 kg/m³ fresh, settling a little.
    assert!(
        p.depth_cm() > 12.0 && p.depth_cm() < 14.0,
        "{}",
        p.depth_cm()
    );
    assert_eq!(p.condition(), Some(Condition::Powder));
    assert_eq!(p.stickiness(), 0.0);
    // Similar dry snow merges into one layer.
    assert_eq!(p.layers().len(), 1);
}

#[test]
fn a_hard_freeze_only_settles_the_snow() {
    let mut p = Pack::of(Layer::old_snow(10.0));
    let swe = p.swe_kg_m2();
    run(&mut p, weather(-8.0), 48);
    assert_eq!(p.swe_kg_m2(), swe);
    assert!(
        p.depth_cm() < 10.0 && p.depth_cm() > 9.0,
        "{}",
        p.depth_cm()
    );
    assert_eq!(p.condition(), Some(Condition::Powder));
}

#[test]
fn mild_air_makes_snow_wet_and_sticky_then_melts_it() {
    let mut p = Pack::EMPTY;
    run(&mut p, snowing(-3.0, 1.0), 10);
    run(&mut p, weather(1.0), 6);
    assert_eq!(p.condition(), Some(Condition::Wet));
    assert!(p.stickiness() > 0.5, "{}", p.stickiness());
    run(&mut p, weather(6.0), 24);
    assert!(p.is_empty(), "{p:?}");
}

#[test]
fn wet_snow_refreezes_into_crust() {
    let mut p = Pack::EMPTY;
    run(&mut p, snowing(0.5, 1.5), 8);
    run(&mut p, weather(1.0), 3);
    assert_eq!(p.condition(), Some(Condition::Wet));
    run(&mut p, weather(-6.0), 6);
    assert_eq!(p.condition(), Some(Condition::Crust));
    assert!(p.layers().iter().all(|l| l.liquid_kg_m2 == 0.0));
}

#[test]
fn rain_on_snow_makes_slush_that_freezes_to_ice() {
    let mut p = Pack::of(Layer::old_snow(5.0));
    let rain = HourWeather {
        rain_mm: 2.0,
        ..weather(3.0)
    };
    run(&mut p, rain, 4);
    assert_eq!(p.condition(), Some(Condition::Slush));
    run(&mut p, weather(-5.0), 12);
    assert_eq!(p.condition(), Some(Condition::Ice));
}

#[test]
fn water_pools_on_a_glaze_as_on_the_pavement() {
    // A glaze has no pores, and a sliver of snow too few to hold the pool: the water ponds
    // in the snow above them instead of running off.
    let rain = HourWeather {
        rain_mm: 2.0,
        ..weather(1.0)
    };
    let water = |bottom: Option<Layer>| {
        let mut p = Pack::EMPTY;
        if let Some(b) = bottom {
            p.push(b);
        }
        p.push(Layer::old_snow(5.0));
        run(&mut p, rain, 3);
        p.swe_kg_m2() - p.frozen_kg_m2()
    };
    let on_pavement = water(None);
    assert!(on_pavement > POND_KG_M2, "{on_pavement}");
    for bottom in [Layer::glaze(1.0), Layer::old_snow(0.01)] {
        let held = water(Some(bottom));
        assert!(
            (held - on_pavement).abs() < 0.1,
            "{bottom:?}: {held} vs {on_pavement}"
        );
    }
}

#[test]
fn freezing_rain_glazes_bare_ground() {
    let mut p = Pack::EMPTY;
    let freezing_rain = HourWeather {
        rain_mm: 1.0,
        ..weather(-1.0)
    };
    run(&mut p, freezing_rain, 2);
    assert_eq!(p.condition(), Some(Condition::Ice));
    assert!((p.swe_kg_m2() - 2.0).abs() < 1e-9);
    assert!(p.depth_cm() < 0.5);
    assert_eq!(p.layers().len(), 1);
}

#[test]
fn sun_melts_slightly_below_freezing_but_not_in_deep_cold() {
    let sunny = |t| HourWeather {
        shortwave_wm2: 400.0,
        ..weather(t)
    };
    let aged = || {
        let mut p = Pack::of(Layer::old_snow(10.0));
        p.albedo = 0.6;
        p
    };
    let mild = aged().step(&sunny(-1.0));
    assert!(mild.melt_cm > 0.0);
    assert!(mild.melted.sun_kg_m2 > 0.0 && mild.melted.warmth_kg_m2 == 0.0);
    assert_eq!(aged().step(&sunny(-12.0)).melt_cm, 0.0);
}

#[test]
fn warmer_and_windier_melts_faster() {
    let melt = |t: f64, wind: f64| {
        let mut p = Pack::of(Layer::old_snow(10.0));
        p.step(&HourWeather {
            wind_ms: wind,
            ..weather(t)
        })
        .melt_cm
    };
    assert!(melt(4.0, 3.0) > melt(2.0, 3.0));
    assert!(melt(2.0, 8.0) > melt(2.0, 1.0));
    assert_eq!(melt(-1.0, 3.0), 0.0);
}

#[test]
fn melt_is_credited_to_its_sources() {
    let mut p = Pack::of(Layer::old_snow(10.0));
    let r = p.step(&HourWeather {
        rain_mm: 3.0,
        ..weather(4.0)
    });
    assert!(r.melted.warmth_kg_m2 > r.melted.rain_kg_m2);
    assert!(r.melted.rain_kg_m2 > 0.0);
    assert_eq!(r.melted.sun_kg_m2, 0.0);
}

#[test]
fn layers_are_capped_and_mass_is_kept() {
    let mut p = Pack::EMPTY;
    // Alternate cold and warm snow so nothing merges on arrival.
    for i in 0..20 {
        let t = if i % 2 == 0 { -10.0 } else { 1.5 };
        p.step(&snowing(t, 0.5));
    }
    assert!(p.layers().len() <= MAX_LAYERS);
    // A little melted and ran off at +1.5 °C; the rest is all there.
    assert!(
        p.swe_kg_m2() > 9.0 && p.swe_kg_m2() <= 10.0 + 1e-9,
        "{}",
        p.swe_kg_m2()
    );
}

#[test]
fn scaling_keeps_the_kind_of_snow() {
    let mut p = Pack::EMPTY;
    run(&mut p, snowing(0.5, 1.5), 8);
    run(&mut p, weather(1.0), 3);
    let before = p.condition();
    p.scale_to_depth(4.0);
    assert!((p.depth_cm() - 4.0).abs() < 1e-9);
    assert_eq!(p.condition(), before);
    p.scale_to_depth(0.0);
    assert!(p.is_empty());
    p.scale_to_depth(7.0);
    assert!((p.swe_kg_m2() - 0.07 * OLD_SNOW_DENSITY_KG_M3).abs() < 1e-9);
}

#[test]
fn stickiness_peaks_for_moist_snow() {
    let with_liquid = |share: f64| Layer {
        frozen_kg_m2: 10.0 * (1.0 - share),
        liquid_kg_m2: 10.0 * share,
        thickness_m: 0.05,
        ..Layer::EMPTY
    };
    assert_eq!(with_liquid(0.0).stickiness(), 0.0);
    assert_eq!(with_liquid(0.05).stickiness(), 1.0);
    assert!((with_liquid(0.3).stickiness() - 0.5).abs() < 1e-9);
}
