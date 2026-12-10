//! The snow in the forecast as is, if nobody shovels: whether there is any to clear, and
//! when it is gone for good. The verdict's label and `melt_by` come from it, and so does the
//! planner's rule for leaving the snow, so the two always agree.

use crate::snowpack::{HourWeather, Pack};

use super::effort::{without_snowfall, worth_clearing};

/// What the snow does in the forecast as is, if nobody shovels.
pub(super) struct LeftAlone {
    /// There is snow to clear at some state of the window.
    pub seen: bool,
    /// The state after the last one with snow to clear, if the snow goes for good: in the
    /// window, or (with no new snow, as the planner prices it) in the rest of the forecast.
    pub clear_from: Option<usize>,
}

impl LeftAlone {
    /// `weather` from `init`; passes are planned in its first `window` hours.
    pub fn new(init: &Pack, weather: &[HourWeather], window: usize) -> LeftAlone {
        let mut pack = *init;
        let mut last = worth_clearing(&pack).then_some(0);
        for (k, w) in weather[..window].iter().enumerate() {
            pack.step(w);
            if worth_clearing(&pack) {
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
                    !worth_clearing(&pack)
                })
                .map(|j| window + j + 1),
        };
        LeftAlone {
            seen: last.is_some(),
            clear_from,
        }
    }

    /// Leaving the snow is a plan when there is none to clear, or when it melts: so
    /// `skip_it_melts` always has a `melt_by`. More snow only ever rules it out.
    pub fn may_leave(&self) -> bool {
        !self.seen || self.clear_from.is_some()
    }
}
