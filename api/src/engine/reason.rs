//! Human-readable explanations: the winning plan, and the contrast that explains it.

use chrono::NaiveDateTime;

use super::plan::Contrast;
use crate::snowpack::{Condition, MeltDrivers};

/// A pass "comes after the snow stops" when this many hours after it stay dry.
pub const SNOW_STOP_HOURS: usize = 6;
/// Snowfall, or a difference in depth, worth mentioning in a sentence.
const NOTABLE_CM: f64 = 1.0;

/// The forecast, as the explanations need it. Times are local.
pub struct Facts {
    pub now: NaiveDateTime,
    pub current_cm: f64,
    /// Snowfall in the next 24 h, cm.
    pub new_snow_cm: f64,
    /// Deepest the snow gets in the horizon if nobody shovels.
    pub peak_cm: f64,
    /// Hours the horizon covers: 48, unless the forecast ends sooner.
    pub hours: i64,
    /// Warmest hour in the horizon; -inf when it has none.
    pub max_temp_c: f64,
    /// From this time on there is too little left to shovel, if the forecast melts it.
    pub clear_from: Option<NaiveDateTime>,
    /// What melts the snow until it is gone (or the horizon ends).
    pub melted: MeltDrivers,
    pub thaw_max_temp_c: f64,
    pub thaw_rain_mm: f64,
    /// The most a single pass would take in the horizon if nobody shovels.
    pub peak_effort: f64,
}

/// One pass of a plan.
pub struct PassFacts {
    pub at: NaiveDateTime,
    /// The pass is at the current hour.
    pub now: bool,
    pub condition: Condition,
    pub depth_cm: f64,
    /// It snows until this pass, and not for a while after.
    pub snow_stops: bool,
}

/// A plan as the explanations need it.
pub struct PlanFacts {
    pub passes: Vec<PassFacts>,
    /// All its shovelling.
    pub effort: f64,
    /// What is still on the ground when the horizon ends, and whether it is worth clearing.
    pub left_cm: f64,
    pub left: bool,
    pub left_condition: Option<Condition>,
}

/// `"Thu "`, `"tomorrow "`, or nothing on the same day as `since`.
fn day(t: NaiveDateTime, since: NaiveDateTime) -> String {
    match (t.date() - since.date()).num_days() {
        0 => String::new(),
        1 => "tomorrow ".to_string(),
        _ => t.format("%a ").to_string(),
    }
}

/// `"now"`, `"at 15:00"`, `"after 15:00"` (when the snow stops), `"tomorrow at 07:00"`.
fn when(p: &PassFacts, now: NaiveDateTime) -> String {
    when_after(p, now, day(p.at, now))
}

/// Like [`when`], for a pass that follows one at `previous`: `"again Sat at 07:00"`.
fn when_after(p: &PassFacts, previous: NaiveDateTime, day: String) -> String {
    if p.now {
        return "now".to_string();
    }
    let day = if p.at.date() == previous.date() {
        String::new()
    } else {
        day
    };
    let word = if p.snow_stops { "after" } else { "at" };
    format!("{day}{word} {}", p.at.format("%H:%M"))
}

/// `"15:00"`, `"tomorrow 07:00"`.
fn until(t: NaiveDateTime, now: NaiveDateTime) -> String {
    format!("{}{}", day(t, now), t.format("%H:%M"))
}

fn cm(x: f64) -> String {
    format!("{:.0} cm", x.max(0.0))
}

/// Like [`cm`], for snow that is there: with a decimal under 1 cm, and never "0 cm".
fn some_cm(x: f64) -> String {
    if x < 0.95 {
        format!("{:.1} cm", x.max(0.1))
    } else {
        cm(x)
    }
}

/// `"about 25 min"`, to the nearest 5 minutes.
fn minutes(effort: f64) -> String {
    format!("about {:.0} min", (effort / 5.0).round().max(1.0) * 5.0)
}

/// How much more `other` costs than `base`: "3× the effort", "40% more effort".
fn more_effort(other: f64, base: f64) -> Option<String> {
    if base <= 0.0 {
        return None;
    }
    let ratio = other / base;
    if ratio >= 2.0 {
        Some(format!("{ratio:.0}× the effort"))
    } else if ratio >= 1.45 {
        Some(format!("{ratio:.1}× the effort"))
    } else if ratio >= 1.1 {
        Some(format!("{:.0}% more effort", (ratio - 1.0) * 100.0))
    } else {
        None
    }
}

/// What happens to snow that turns into `to`.
fn turns_into(to: Condition) -> &'static str {
    match to {
        Condition::Powder => "settles",
        Condition::Wet => "gets wet and heavy",
        Condition::Slush => "turns to slush",
        Condition::Crust => "freezes into a crust",
        Condition::Ice => "freezes into ice",
    }
}

/// `"5 cm on the ground, with 3 cm more falling in the next 24 h"`, or what is coming.
fn snow_now(f: &Facts) -> String {
    let more = if f.new_snow_cm >= NOTABLE_CM {
        format!(", with {} more falling in the next 24 h", cm(f.new_snow_cm))
    } else {
        String::new()
    };
    if f.current_cm >= 0.5 {
        format!("{} on the ground{more}", some_cm(f.current_cm))
    } else if f.new_snow_cm >= NOTABLE_CM {
        format!("{} of snow on the way in the next 24 h", cm(f.new_snow_cm))
    } else {
        format!("Up to {} of snow on the way", some_cm(f.peak_cm))
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `"the next 48 h"`, or `"the rest of the forecast"` when it has no full hour left.
fn ahead(f: &Facts) -> String {
    if f.hours > 0 {
        format!("the next {} h", f.hours)
    } else {
        "the rest of the forecast".to_string()
    }
}

pub fn no_snow(f: &Facts) -> String {
    let ahead = ahead(f);
    if f.peak_cm < 0.05 {
        format!("No snow on the ground and none expected in {ahead}.")
    } else if f.current_cm < 0.05 {
        format!("No snow on the ground, and what falls in {ahead} is too little to shovel.")
    } else {
        format!("Too little snow to shovel on the ground for {ahead}.")
    }
}

/// Snow on the ground, and the best plan is to let it melt.
pub fn skip(f: &Facts) -> String {
    // A driver behind at least a tenth of the melt is worth naming.
    let total = f.melted.total().max(f64::EPSILON);
    let mut causes = Vec::new();
    if f.melted.warmth_kg_m2 / total >= 0.1 {
        causes.push(format!("temperatures up to {:+.0} °C", f.thaw_max_temp_c));
    }
    if f.melted.rain_kg_m2 / total >= 0.1 && f.thaw_rain_mm >= 0.5 {
        causes.push(format!("{:.0} mm of rain", f.thaw_rain_mm));
    }
    if f.melted.sun_kg_m2 / total >= 0.1 {
        causes.push("sunshine".to_string());
    }
    let causes = if causes.is_empty() {
        "The thaw".to_string()
    } else {
        capitalize(&causes.join(" and "))
    };
    let by = f
        .clear_from
        .map(|t| format!(" by {}", until(t, f.now)))
        .unwrap_or_default();
    let mut s = format!("{}. {causes} should melt it{by}, so leave it.", snow_now(f));
    if f.peak_effort > 0.0 {
        s += &format!(
            " That saves up to {} of shovelling.",
            minutes(f.peak_effort)
        );
    }
    s
}

/// When each pass is: `["at 21:00", "tomorrow after 15:00"]`. A later pass names its day
/// only when it differs from the pass before.
fn pass_times(passes: &[PassFacts], now: NaiveDateTime) -> Vec<String> {
    passes
        .iter()
        .enumerate()
        .map(|(i, p)| match i {
            0 => when(p, now),
            _ => when_after(p, passes[i - 1].at, p.at.format("%a ").to_string()),
        })
        .collect()
}

/// `"at 21:00"`, `"at 21:00 and again Fri after 15:00"`, `"at 21:00, 03:00 and 09:00"`.
fn joined(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and again {second}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The best plan shovels: when, and the contrast that explains it.
pub fn shovel(f: &Facts, plan: &PlanFacts, contrast: Option<&(Contrast, PlanFacts)>) -> String {
    let mut parts = pass_times(&plan.passes, f.now);
    for (i, (p, part)) in plan.passes.iter().zip(&mut parts).enumerate() {
        if p.snow_stops {
            *part += ", when the snow stops";
        } else if let Some((Contrast::Wait, r)) = contrast.filter(|_| i == 0) {
            let later = r.passes.first().map_or(p.condition, |r| r.condition);
            if later >= Condition::Crust && p.condition < Condition::Crust {
                *part += ", before it freezes";
            } else if p.condition == Condition::Powder && later > Condition::Powder {
                *part += ", while it is still powder";
            }
        }
    }
    let what = match parts.as_slice() {
        [] => String::new(),
        [one] => format!("Shovel {one}."),
        [first, second] => format!("Shovel {first}, and again {second}."),
        [first, middle @ .., last] => format!(
            "Shovel {} times: {first}, {}, and {last}.",
            parts.len(),
            middle.join(", ")
        ),
    };
    let mut s = match contrast {
        Some((c, r)) => format!("{what} {}", why_not(f, plan, *c, r)),
        None => what,
    };
    if plan.left {
        s += &format!(
            " Even so, about {} is still on the ground in {} h.",
            some_cm(plan.left_cm),
            f.hours
        );
    }
    s
}

/// Why `r` loses to `plan`.
fn why_not(f: &Facts, plan: &PlanFacts, contrast: Contrast, r: &PlanFacts) -> String {
    let effort = more_effort(r.effort, plan.effort);
    let (Some(w1), Some(r1)) = (plan.passes.first(), r.passes.first()) else {
        return leave(f, r);
    };
    match contrast {
        Contrast::Wait => {
            let because = if r1.condition > w1.condition {
                format!(", because it {} by then", turns_into(r1.condition))
            } else if r1.depth_cm >= w1.depth_cm + NOTABLE_CM {
                ", because more snow falls on top".to_string()
            } else {
                String::new()
            };
            let waiting = format!("Waiting until {}", until(r1.at, f.now));
            match effort {
                Some(e) => format!("{waiting} means {e}{because}."),
                None => format!("{waiting} saves nothing, and the snow lies there longer."),
            }
        }
        Contrast::Sooner => {
            let early = format!("Shovelling {}", joined(&pass_times(&r.passes, f.now)));
            match (effort, w1.snow_stops) {
                (Some(e), true) => format!(
                    "{early} means {e}, as snow keeps falling until {}.",
                    until(w1.at, f.now)
                ),
                (None, true) => format!(
                    "{early} is wasted while snow keeps falling until {}.",
                    until(w1.at, f.now)
                ),
                (Some(e), false) => format!("{early} means {e}."),
                (None, false) => format!("{early} gains nothing."),
            }
        }
        Contrast::Fewer => {
            let times = match r.passes.len() {
                1 => "once".to_string(),
                2 => "twice".to_string(),
                n => format!("{n} times"),
            };
            let deepest = some_cm(r.passes.iter().map(|p| p.depth_cm).fold(0.0, f64::max));
            let pile_up = if r.passes.len() == 1 {
                "first"
            } else {
                "in between"
            };
            match effort {
                Some(e) => format!(
                    "Shovelling only {times} means {e}, with up to {deepest} to move at once."
                ),
                None => format!(
                    "Shovelling only {times} takes about as long, but lets up to {deepest} \
                     pile up {pile_up}."
                ),
            }
        }
        Contrast::Leave | Contrast::Shovel => leave(f, r),
    }
}

/// Why not leave it: what is still there when the horizon ends, or that melting takes too long.
fn leave(f: &Facts, r: &PlanFacts) -> String {
    if r.left && f.clear_from.is_none() {
        let kind = match r.left_condition {
            Some(c) if c >= Condition::Crust => format!(" of {}", c.noun()),
            _ => String::new(),
        };
        let melt = if !f.max_temp_c.is_finite() {
            "Nothing in the forecast melts it".to_string()
        } else if f.max_temp_c <= 0.0 {
            format!("It stays below freezing (high {:+.0} °C)", f.max_temp_c)
        } else {
            "The thaw is too weak".to_string()
        };
        let then = if f.hours > 0 {
            format!("in {} h", f.hours)
        } else {
            "when the forecast ends".to_string()
        };
        return format!(
            "{melt}: left alone, {}{kind} is still there {then}.",
            some_cm(r.left_cm)
        );
    }
    match f.clear_from {
        Some(t) => format!(
            "It would melt by {}, but lying there until then costs more than clearing it.",
            until(t, f.now)
        ),
        None => "Leaving it costs more than clearing it.".to_string(),
    }
}
