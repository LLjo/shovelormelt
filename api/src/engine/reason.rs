//! Human-readable explanations for a verdict.

use chrono::{DateTime, FixedOffset};

use super::melt::MeltPotential;
use super::{CLEAR_DEPTH_CM, HORIZON_HOURS};

fn new_snow_clause(new_snow_cm: f64) -> String {
    if new_snow_cm >= CLEAR_DEPTH_CM {
        format!(", with {new_snow_cm:.0} cm more falling in the next 24 h")
    } else {
        String::new()
    }
}

pub fn no_snow(current_cm: f64, peak_cm: f64) -> String {
    if peak_cm < 0.05 {
        format!("No snow on the ground and none expected in the next {HORIZON_HOURS} h.")
    } else if current_cm < 0.05 {
        format!(
            "No snow on the ground, and what falls in the next {HORIZON_HOURS} h \
             stays under {CLEAR_DEPTH_CM:.0} cm."
        )
    } else {
        format!(
            "Under {CLEAR_DEPTH_CM:.0} cm of snow on the ground for the next \
             {HORIZON_HOURS} h; nothing worth shovelling."
        )
    }
}

/// What the horizon looked like when the snow does not melt in time.
pub struct ShovelFacts {
    pub current_cm: f64,
    pub new_snow_cm: f64,
    pub peak_cm: f64,
    pub max_temp_c: f64,
    /// Projected depth at the end of the horizon.
    pub left_cm: f64,
    pub hours_seen: usize,
}

pub fn shovel(f: &ShovelFacts) -> String {
    let snow = format!(
        "{:.0} cm on the ground{}",
        f.current_cm,
        new_snow_clause(f.new_snow_cm)
    );
    if f.hours_seen == 0 {
        return format!("{snow}, and no forecast to say it will melt.");
    }
    if f.max_temp_c <= 0.0 {
        format!(
            "{snow}. It stays below freezing (high {:.0} °C), so it will not melt.",
            f.max_temp_c
        )
    } else if f.peak_cm > f.current_cm + CLEAR_DEPTH_CM {
        format!(
            "{snow}. Up to {:.0} cm builds up, and the thaw still leaves about {:.0} cm \
             after {} h.",
            f.peak_cm, f.left_cm, f.hours_seen
        )
    } else {
        format!(
            "{snow}. The thaw (high {:+.0} °C) is too weak: about {:.0} cm is still there \
             after {} h.",
            f.max_temp_c, f.left_cm, f.hours_seen
        )
    }
}

/// What melts the snow, up to the hour it is clear.
pub struct MeltFacts {
    pub current_cm: f64,
    pub new_snow_cm: f64,
    pub melt_by: DateTime<FixedOffset>,
    pub drivers: MeltPotential,
    pub max_temp_c: f64,
    pub rain_mm: f64,
}

pub fn melt(f: &MeltFacts) -> String {
    // A driver behind at least a tenth of the melt is worth naming.
    let total = f.drivers.total().max(f64::EPSILON);
    let mut causes = Vec::new();
    if f.drivers.warmth_cm / total >= 0.1 {
        causes.push(format!("temperatures up to {:+.0} °C", f.max_temp_c));
    }
    if f.drivers.rain_cm / total >= 0.1 {
        causes.push(format!("{:.0} mm of rain", f.rain_mm));
    }
    if f.drivers.sun_cm / total >= 0.1 {
        causes.push("sunshine".to_string());
    }
    let causes = if causes.is_empty() {
        "The thaw".to_string()
    } else {
        capitalize(&causes.join(" and "))
    };
    format!(
        "{:.0} cm on the ground{}. {causes} should melt it below {CLEAR_DEPTH_CM:.0} cm by {}.",
        f.current_cm,
        new_snow_clause(f.new_snow_cm),
        f.melt_by.format("%a %H:%M"),
    )
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
