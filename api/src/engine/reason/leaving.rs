//! Why leave the snow: there is none to speak of, it is too little to bother, or it melts.

use crate::snowpack::Condition;

use super::{cm, in_hours, minutes, some_cm, until, Facts, PlanFacts, NOTABLE_CM};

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

/// Snow that does not melt, and the best plan is to leave it: "About 2 cm of light powder — a
/// broom will do, or just leave it." With more than a broom's worth, what `left` has at the
/// end: leaving it costs about as much as clearing it.
pub fn no_need(f: &Facts, left: &PlanFacts) -> String {
    if !f.broom {
        let kind = left.left_condition.map_or("snow", Condition::noun);
        return format!(
            "About {} of {kind} is still there {}, but clearing it costs about as much as \
             leaving it, so leave it.",
            some_cm(left.left_cm),
            in_hours(f)
        );
    }
    let what = match f.heaviest_condition {
        None | Some(Condition::Powder) => "light powder",
        Some(c) => c.noun(),
    };
    let amount = format!("About {} of {what}", some_cm(f.heaviest_cm));
    match f.heaviest_condition {
        Some(Condition::Crust | Condition::Ice) => {
            format!("{amount} — too little to shovel, so leave it.")
        }
        _ => format!("{amount} — a broom will do, or just leave it."),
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
