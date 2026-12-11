//! The snowfall the verdict lists, spell by spell: when it starts and stops, by the planner's
//! own rule, and how deep it lies then along the plan (#13).

use super::super::plan::SNOW_STOP_HOURS;
use super::super::scenarios::*;
use super::super::*;
use super::assert_well_formed;

/// Snow at -4 °C, `cm` an hour in the hours `rel` (from now) where `snowy` holds; dry before.
fn snow_when(snowy: impl Fn(i64) -> bool, cm: f64) -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| {
            if rel >= 1 && snowy(rel) {
                snow(-4.0, cm)
            } else {
                dry(-4.0)
            }
        },
    )
}

/// The verdict at 18:00, well formed.
fn verdict(f: &Forecast) -> Verdict {
    let v = assess(f, now());
    assert_well_formed(&v);
    v
}

#[test]
fn the_snowfall_starts_and_stops_where_the_planner_has_it() {
    // Wet snow from now until 22:00, and a pass after 22:00, when it stops.
    let v = verdict(&wet_then_freeze());
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    assert_eq!((s.from, s.until), (at(10, 18), Some(at(10, 22))));
    assert!((s.snowfall_cm - 6.0).abs() < 1e-9, "{s:?}");
    assert!(v.plan[0].snow_stops && s.until == Some(v.plan[0].at));
    // No pass before it stops: the depth is the projection's.
    assert!((s.depth_cm - v.hourly_projection[3].snow_depth_cm).abs() < 1e-9);
    assert!(
        (s.depth_cm - v.plan[0].depth_cm).abs() < 1.0,
        "{s:?} {:?}",
        v.plan
    );

    // An Open-Meteo hour's snowfall falls in the hour before its time: from 20:00.
    let v = verdict(&snow_until_afternoon());
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    assert_eq!((s.from, s.until), (at(10, 20), Some(at(11, 15))));
    assert_eq!(s.until, Some(v.plan[0].at));

    let v = verdict(&light_powder());
    assert_eq!(v.verdict, VerdictKind::NoNeed);
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    assert_eq!((s.from, s.until), (at(11, 0), Some(at(11, 14))));
    assert!((2.0..3.5).contains(&s.depth_cm), "{s:?}");

    for f in [steady_freeze(), no_snow(), powder_then_mild()] {
        assert!(verdict(&f).snowfall.is_empty());
    }
}

#[test]
fn the_depth_when_it_stops_counts_only_what_fell_after_the_last_pass() {
    let v = verdict(&heavy_snowfall());
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    let last = v.plan.last().unwrap();
    assert_eq!(s.until, Some(last.at));
    assert!(v.plan.len() >= 2, "{:?}", v.plan);
    // Left alone, over 60 cm lie there when it stops; along the plan, what the last pass clears.
    let alone = v.hourly_projection.iter().find(|h| Some(h.time) == s.until);
    assert!(alone.unwrap().snow_depth_cm > 60.0);
    assert!((s.depth_cm - last.depth_cm).abs() < 2.0, "{s:?} {last:?}");

    // Slush shovelled now, then new snow until midnight: only the new snow lies there.
    let v = verdict(&slush_then_snow());
    let s = &v.snowfall[0];
    assert!(v.plan[0].at == at(10, 18) && s.until == Some(at(11, 0)));
    assert!(s.depth_cm < v.current_snow_cm, "{s:?}");
}

#[test]
fn snow_after_six_dry_hours_is_a_new_spell() {
    let gap = |dry: i64| {
        snow_when(
            move |rel| rel <= 3 || (4 + dry..7 + dry).contains(&rel),
            1.0,
        )
    };
    let v = verdict(&gap(SNOW_STOP_HOURS as i64));
    assert_eq!(v.snowfall.len(), 2, "{:?}", v.snowfall);
    assert_eq!(v.snowfall[0].until, Some(at(10, 21)));
    assert_eq!(v.snowfall[1].from, at(11, 3));
    assert!(v
        .snowfall
        .iter()
        .all(|s| (s.snowfall_cm - 3.0).abs() < 1e-9));

    let v = verdict(&gap(SNOW_STOP_HOURS as i64 - 1));
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    assert_eq!((s.from, s.until), (at(10, 18), Some(at(11, 5))));
    assert!((s.snowfall_cm - 6.0).abs() < 1e-9);
}

#[test]
fn flurries_are_left_out() {
    // 0.3 cm in all is under a trace: no spell. 1 cm is one.
    let v = verdict(&snow_when(|rel| rel <= 3, 0.1));
    assert!(v.snowfall.is_empty(), "{:?}", v.snowfall);
    let v = verdict(&snow_when(|rel| rel <= 4, 0.25));
    assert_eq!(v.snowfall.len(), 1, "{:?}", v.snowfall);
}

#[test]
fn snow_that_goes_on_past_the_forecast_has_no_stop() {
    let v = verdict(&snow_when(|rel| rel >= 47, 0.5));
    let [s] = v.snowfall.as_slice() else {
        panic!("one spell: {:?}", v.snowfall)
    };
    assert_eq!((s.from, s.until), (at(12, 16), None));
    // No pass: the depth is the projection's when the forecast ends.
    assert!(v.plan.is_empty(), "{:?}", v.plan);
    let end = v.hourly_projection.last().unwrap();
    assert!((s.depth_cm - end.snow_depth_cm).abs() < 1e-9);

    // Snow that starts after the 48 h horizon is not listed.
    assert!(verdict(&snow_when(|rel| rel > 48, 1.0)).snowfall.is_empty());
}

#[test]
fn a_pass_after_the_snow_stops_is_where_a_spell_ends() {
    // The rule `snow_stops` had before spells: it snowed in the hour before, and the
    // next `SNOW_STOP_HOURS` (as far as the forecast goes) are dry.
    for seed in 24_000..24_100 {
        let f = random_forecast(seed);
        let i = inputs::Inputs::new(&f, now(), None);
        let snowing = |k: usize| k >= 1 && i.weather[k - 1].snowfall_kg_m2 > 0.0;
        let n = i.weather.len();
        let spells = plan::spells(&i.weather);
        for k in 0..=n {
            let stops = snowing(k) && !(k + 1..=n.min(k + SNOW_STOP_HOURS)).any(snowing);
            assert_eq!(stops, spells.iter().any(|s| s.end == k), "seed {seed}, {k}");
        }
        let v = verdict(&f);
        // Every pass after the snow stops ends a listed spell, unless it was flurries.
        for p in v.plan.iter().filter(|p| p.snow_stops) {
            if v.snowfall.iter().any(|s| s.until == Some(p.at)) {
                continue;
            }
            let k = i.times.iter().position(|t| *t == p.at.naive_local());
            let spell = spells.iter().find(|s| Some(s.end) == k).unwrap();
            let fallen: f64 = i.weather[spell.clone()]
                .iter()
                .map(|w| w.snowfall_kg_m2)
                .sum();
            assert!(fallen < TRACE_KG_M2, "seed {seed}: {p:?}");
        }
    }
}
