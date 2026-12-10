//! When the snow falls and when it stops, in the forecast as is: the planner waits for it to
//! stop, and the verdict lists its spells.

use std::ops::Range;

use crate::snowpack::HourWeather;

use super::super::TRACE_KG_M2;
use super::SNOW_STOP_HOURS;

/// What is still to fall after a state, in the forecast as is, of snow that stops later in
/// the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StillFalling {
    /// Nothing: the next [`SNOW_STOP_HOURS`] are dry, or the snow goes on past the window and
    /// has no stop to wait for.
    Nothing,
    /// Less than a trace ([`TRACE_KG_M2`]) until it stops: flurries, worth waiting for only
    /// when that costs about the same ([`LATER_WITHIN`](super::LATER_WITHIN)).
    Flurries,
    /// A trace or more until it stops: a pass now pays for clearing what falls after it.
    Snow,
}

/// Per state, what is still to fall. Snow is falling at a state when the forecast as is has
/// snowfall in the [`SNOW_STOP_HOURS`] after it (the tail included), and it stops at the
/// first later state where it is not.
pub fn snowing(weather: &[HourWeather], tail: &[HourWeather]) -> Vec<StillFalling> {
    let falls: Vec<f64> = weather
        .iter()
        .chain(tail)
        .map(|w| w.snowfall_kg_m2.max(0.0))
        .collect();
    let falling = |k: usize| {
        falls[k..(k + SNOW_STOP_HOURS).min(falls.len())]
            .iter()
            .any(|&s| s > 0.0)
    };
    let mut still = vec![StillFalling::Nothing; weather.len() + 1];
    let mut start = 0;
    for stop in (0..=weather.len()).filter(|&k| !falling(k)) {
        for k in start..stop {
            still[k] = if falls[k..stop].iter().sum::<f64>() >= TRACE_KG_M2 {
                StillFalling::Snow
            } else {
                StillFalling::Flurries
            };
        }
        start = stop + 1;
    }
    still
}

/// The spells of snowfall in `weather`, each as the hours `a..b` from its first hour with
/// snowfall to its last. Two hours of one spell have fewer than [`SNOW_STOP_HOURS`] dry hours
/// between them, so the snow is falling at states `a..b`, as [`snowing`] has it, and stops at
/// state `b`.
pub fn spells(weather: &[HourWeather]) -> Vec<Range<usize>> {
    let mut spells: Vec<Range<usize>> = Vec::new();
    let snowy = weather
        .iter()
        .enumerate()
        .filter(|(_, w)| w.snowfall_kg_m2 > 0.0);
    for (h, _) in snowy {
        match spells.last_mut() {
            Some(last) if h - last.end < SNOW_STOP_HOURS => last.end = h + 1,
            _ => spells.push(h..h + 1),
        }
    }
    spells
}
