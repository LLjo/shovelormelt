//! The snow in the forecast as is, if nobody shovels: whether there is more than a trace, and
//! when it is down to too little to clear for good. When the plan is to leave the snow, the
//! verdict's label and `melt_by` come from it.

use crate::snowpack::{HourWeather, Pack};

use super::effort::{any_snow, something_to_clear, without_snowfall};

/// What the snow does in the forecast as is, if nobody shovels.
pub(super) struct LeftAlone {
    /// There is more than a trace of snow or ice at some state of the window.
    pub seen: bool,
    /// The state after the last one with something to clear, if there is any and it melts to
    /// less for good: in the window, or (with no new snow, as the planner prices it) in the
    /// rest of the forecast.
    pub clear_from: Option<usize>,
}

impl LeftAlone {
    /// `weather` from `init`; passes are planned in its first `window` hours.
    pub fn new(init: &Pack, weather: &[HourWeather], window: usize) -> LeftAlone {
        let mut pack = *init;
        let mut seen = any_snow(&pack);
        let mut last = something_to_clear(&pack).then_some(0);
        for (k, w) in weather[..window].iter().enumerate() {
            pack.step(w);
            seen |= any_snow(&pack);
            if something_to_clear(&pack) {
                last = Some(k + 1);
            }
        }
        let clear_from = match last {
            None => None,
            Some(last) if last < window => Some(last + 1),
            Some(_) => weather[window..]
                .iter()
                .position(|w| {
                    pack.step(&without_snowfall(w));
                    !something_to_clear(&pack)
                })
                .map(|j| window + j + 1),
        };
        LeftAlone { seen, clear_from }
    }
}
