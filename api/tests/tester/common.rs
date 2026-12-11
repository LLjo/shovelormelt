//! Forecast generators and API-contract invariants of the Tester's own, independent of the
//! crate's fixtures.

#![allow(dead_code)]

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;
use shovelormelt_api::engine::{assess, Verdict, VerdictKind};
use shovelormelt_api::weather::{Forecast, Hour};

#[derive(Clone, Copy, Debug)]
pub struct W {
    pub t: f64,
    pub snow: f64,
    pub rain: f64,
    pub sun: f64,
}
pub fn dry(t: f64) -> W {
    W {
        t,
        snow: 0.0,
        rain: 0.0,
        sun: 0.0,
    }
}
pub fn snow(t: f64, s: f64) -> W {
    W { snow: s, ..dry(t) }
}
pub fn rain(t: f64, r: f64) -> W {
    W { rain: r, ..dry(t) }
}

pub fn base() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 9)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}
/// "now" = rel 0 is 2026-12-10 18:00 local.
pub fn now_local() -> NaiveDateTime {
    base() + Duration::hours(42)
}
pub fn now_utc(offset: i32) -> DateTime<Utc> {
    Utc.from_utc_datetime(&(now_local() - Duration::seconds(offset as i64)))
}
pub fn now() -> DateTime<Utc> {
    now_utc(3600)
}

pub fn build(
    offset: i32,
    n: usize,
    depth: impl Fn(i64) -> Option<f64>,
    w: impl Fn(i64) -> W,
) -> Forecast {
    let hours = (0..n as i64)
        .map(|i| {
            let rel = i - 42;
            let x = w(rel);
            Hour {
                time: base() + Duration::hours(i),
                temperature_c: x.t,
                precipitation_mm: x.rain + x.snow / 0.7,
                rain_mm: x.rain,
                snowfall_cm: x.snow,
                snow_depth_cm: depth(rel),
                shortwave_radiation_wm2: x.sun,
                wind_speed_kmh: Some(10.0),
                dew_point_c: Some(x.t - 2.0),
            }
        })
        .collect();
    Forecast {
        utc_offset_seconds: offset,
        hours,
    }
}
/// Like Open-Meteo with past_days=1, forecast_days=3, in UTC+1.
pub fn std(depth: f64, w: impl Fn(i64) -> W) -> Forecast {
    build(3600, 96, move |_| Some(depth), w)
}

pub struct Rng(pub u64);
impl Rng {
    pub fn u(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut x = self.0;
        x ^= x >> 33;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Random forecast: spells of 3..15 h, each dry/snow/rain/sleet at a random temperature.
pub fn random(seed: u64) -> Forecast {
    let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) ^ 0xABCDEF);
    let mut spells = vec![];
    let mut s = -42i64;
    while s < 60 {
        let e = s + 3 + (r.u() * 12.0) as i64;
        let t = -12.0 + r.u() * 20.0;
        let kind = r.u();
        let amt = r.u();
        let sun = if r.u() < 0.5 { 0.0 } else { r.u() * 300.0 };
        spells.push((s, e, t, kind, amt, sun));
        s = e;
    }
    let depth = if r.u() < 0.4 {
        0.0
    } else {
        (r.u() * 30.0).round()
    };
    std(depth, move |rel| {
        let &(_, _, t, kind, amt, sun) = spells.iter().find(|s| rel >= s.0 && rel < s.1).unwrap();
        let mut w = if kind < 0.4 {
            snow(t, amt * 2.0)
        } else if kind < 0.55 {
            rain(t, amt * 3.0)
        } else if kind < 0.65 {
            W {
                snow: amt,
                rain: amt,
                ..dry(t)
            }
        } else {
            dry(t)
        };
        w.sun = sun;
        w
    })
}

pub fn after_now(f: &Forecast) -> Vec<usize> {
    let n = now_local();
    (0..f.hours.len())
        .filter(|&i| f.hours[i].time > n)
        .collect()
}
pub fn scale_snow(f: &Forecast, k: f64) -> Forecast {
    let mut f = f.clone();
    for i in after_now(&f) {
        f.hours[i].precipitation_mm += f.hours[i].snowfall_cm * (k - 1.0) / 0.7;
        f.hours[i].snowfall_cm *= k;
    }
    f
}
pub fn shift_t(f: &Forecast, dt: f64) -> Forecast {
    let mut f = f.clone();
    for h in &mut f.hours {
        h.temperature_c += dt;
        h.dew_point_c = h.dew_point_c.map(|d| d + dt);
    }
    f
}

fn nulls(v: &Value, path: &str, out: &mut Vec<String>) {
    match v {
        Value::Null => out.push(path.to_string()),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, x)| nulls(x, &format!("{path}[{i}]"), out)),
        Value::Object(o) => o
            .iter()
            .for_each(|(k, x)| nulls(x, &format!("{path}.{k}"), out)),
        _ => {}
    }
}

/// Everything the API contract promises; returns the violations.
pub fn violations(v: &Verdict, now: DateTime<Utc>) -> Vec<String> {
    let mut bad = vec![];
    let json = serde_json::to_value(v).unwrap();
    let mut ns = vec![];
    nulls(&json, "v", &mut ns);
    for n in ns {
        let ok = n.ends_with(".snow_condition_now")
            || n.ends_with(".melt_by")
            || n.ends_with(".condition")
            || n.ends_with(".shoveled_at")
            || n.ends_with(".until");
        if !ok {
            bad.push(format!("null (NaN?) at {n}"));
        }
    }
    if !(0.0..=1.0).contains(&v.confidence) || !v.confidence.is_finite() {
        bad.push(format!("confidence {}", v.confidence));
    }
    if v.reason.trim().is_empty() {
        bad.push("empty reason".into());
    }
    if v.reason.contains("NaN") || v.reason.contains("inf") {
        bad.push(format!("reason: {}", v.reason));
    }
    if v.plan.windows(2).any(|w| w[0].at >= w[1].at) {
        bad.push("plan times not increasing".into());
    }
    if v.plan.len() > 4 {
        bad.push(format!("{} passes", v.plan.len()));
    }
    for p in &v.plan {
        if p.depth_cm.is_nan()
            || p.depth_cm <= 0.0
            || p.expected_effort.is_nan()
            || p.expected_effort <= 0.0
            || !p.expected_effort.is_finite()
        {
            bad.push(format!("pass {:?}", p));
        }
        if p.at.with_timezone(&Utc) < now - Duration::hours(1) {
            bad.push(format!("pass in the past: {}", p.at));
        }
        if p.at.with_timezone(&Utc) > now + Duration::hours(49) {
            bad.push(format!("pass beyond the horizon: {}", p.at));
        }
    }
    if v.alternatives.len() > 2 {
        bad.push("more than 2 alternatives".into());
    }
    for a in &v.alternatives {
        let ats = |p: &[shovelormelt_api::engine::PlannedPass]| {
            p.iter().map(|x| x.at).collect::<Vec<_>>()
        };
        if ats(&a.plan) == ats(&v.plan) {
            bad.push("alternative equals plan".into());
        }
        if !a.expected_effort.is_finite() || a.expected_effort < 0.0 {
            bad.push(format!("alt effort {}", a.expected_effort));
        }
    }
    // `no_need` (#12): leave it, too little to bother.
    if v.plan.is_empty()
        != matches!(
            v.verdict,
            VerdictKind::NoSnow | VerdictKind::NoNeed | VerdictKind::SkipItMelts
        )
    {
        bad.push(format!("label {:?} vs {} passes", v.verdict, v.plan.len()));
    }
    if v.melt_by.is_some() != (v.verdict == VerdictKind::SkipItMelts) {
        bad.push(format!("melt_by {:?} vs {:?}", v.melt_by, v.verdict));
    }
    for p in &v.hourly_projection {
        if !(p.snow_depth_cm >= 0.0
            && p.swe_kg_m2 >= 0.0
            && p.melt_cm >= 0.0
            && p.shovel_effort >= 0.0)
        {
            bad.push(format!("projection {:?}", p));
        }
    }
    if v.hourly_projection
        .windows(2)
        .any(|w| w[0].time >= w[1].time)
    {
        bad.push("projection times not increasing".into());
    }
    bad
}

pub fn check(name: &str, f: &Forecast, now: DateTime<Utc>) -> Verdict {
    let v = assess(f, now);
    let bad = violations(&v, now);
    assert!(
        bad.is_empty(),
        "{name}: {bad:#?}\nverdict {:?}, reason {:?}",
        v.verdict,
        v.reason
    );
    v
}

pub fn total_effort(v: &Verdict) -> f64 {
    v.plan.iter().map(|p| p.expected_effort).sum()
}
pub fn hours_of(v: &Verdict) -> Vec<NaiveDateTime> {
    v.plan.iter().map(|p| p.at.naive_local()).collect()
}
pub fn rel_hours(v: &Verdict) -> Vec<i64> {
    v.plan
        .iter()
        .map(|p| (p.at.naive_local() - now_local()).num_hours())
        .collect()
}
