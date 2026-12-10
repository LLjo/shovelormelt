//! Fixture forecasts for tests: the product owner's examples and a few edge cases, shaped
//! like Open-Meteo responses. Test-only.

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

use crate::weather::{Forecast, Hour};

/// Weather for one fixture hour.
#[derive(Clone, Copy)]
pub struct W {
    pub temp: f64,
    pub snowfall: f64,
    pub rain: f64,
    pub sun: f64,
}

pub fn dry(temp: f64) -> W {
    W {
        temp,
        snowfall: 0.0,
        rain: 0.0,
        sun: 0.0,
    }
}

pub fn snow(temp: f64, cm_per_hour: f64) -> W {
    W {
        snowfall: cm_per_hour,
        ..dry(temp)
    }
}

pub fn rain(temp: f64, mm_per_hour: f64) -> W {
    W {
        rain: mm_per_hour,
        ..dry(temp)
    }
}

pub const OFFSET: i32 = 3600;

/// 18:00 local (UTC+1) on Thu 2026-12-10.
pub fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 10, 17, 0, 0).unwrap()
}

pub fn local(day: u32, hour: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day)
        .unwrap()
        .and_hms_opt(hour, 0, 0)
        .unwrap()
}

pub fn at(day: u32, hour: u32) -> DateTime<FixedOffset> {
    local(day, hour)
        .and_local_timezone(FixedOffset::east_opt(OFFSET).unwrap())
        .unwrap()
}

/// Shaped like an Open-Meteo response with `past_days=1, forecast_days=3`: hourly from
/// 2026-12-09 00:00 to 2026-12-12 23:00 local. `depth` and `weather` get the hour's
/// offset from 2026-12-10 18:00 (negative in the past); `weather` also gets its time.
pub fn fixture(
    depth: impl Fn(i64) -> Option<f64>,
    weather: impl Fn(i64, NaiveDateTime) -> W,
) -> Forecast {
    let hours = (0..96)
        .map(|i| {
            let time = local(9, 0) + Duration::hours(i);
            let rel = (time - local(10, 18)).num_hours();
            let w = weather(rel, time);
            Hour {
                time,
                temperature_c: w.temp,
                precipitation_mm: w.rain + w.snowfall / 0.7,
                rain_mm: w.rain,
                snowfall_cm: w.snowfall,
                snow_depth_cm: depth(rel),
                shortwave_radiation_wm2: w.sun,
                wind_speed_kmh: Some(10.0),
                dew_point_c: Some(w.temp - 2.0),
            }
        })
        .collect();
    Forecast {
        utc_offset_seconds: OFFSET,
        hours,
    }
}

/// Daytime sunshine shaped like a December day at mid-latitudes.
pub fn sun_at(time: NaiveDateTime, peak_wm2: f64) -> f64 {
    match time.hour() {
        9..=15 => peak_wm2 * (1.0 - (time.hour() as f64 - 12.0).abs() / 4.0),
        _ => 0.0,
    }
}

/// Wet snow until 22:00, then a hard freeze from midnight.
pub fn wet_then_freeze() -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            1..=4 => snow(0.5, 1.5),
            r if r >= 6 => dry(-6.0),
            _ => dry(0.5),
        },
    )
}

/// 15 cm of powder from last night; mild (+1 °C) all day tomorrow, then a freeze.
pub fn powder_then_mild() -> Forecast {
    fixture(
        |rel| Some(if rel < -10 { 0.0 } else { 15.0 }),
        |rel, _| match rel {
            -20..=-11 => snow(-8.0, 1.5),
            11..=26 => dry(1.0),
            r if r > 26 => dry(-3.0),
            _ => dry(-6.0),
        },
    )
}

/// 6 cm tonight, then a warm, rainy day and no more snow.
pub fn melts() -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            1..=6 => snow(-1.0, 1.0),
            r if r >= 12 => rain(6.0, 1.0),
            _ => dry(-1.0),
        },
    )
}

/// A day of rain has turned 10 cm into slush; 6 cm of new snow tonight, then a hard freeze.
pub fn slush_then_snow() -> Forecast {
    fixture(
        |_| Some(10.0),
        |rel, _| match rel {
            -20..=0 => rain(3.0, 1.0),
            1..=6 => snow(-1.0, 1.0),
            r if r > 6 => dry(-6.0),
            _ => dry(-2.0),
        },
    )
}

/// Snow from 21:00 tonight until 15:00 tomorrow, then dry and cold.
pub fn snow_until_afternoon() -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            3..=21 => snow(-3.0, 0.6),
            _ => dry(-5.0),
        },
    )
}

/// 30 hours of heavy snow (1.5 cm/h) from now, then cold.
pub fn heavy_snowfall() -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            1..=30 => snow(-4.0, 1.5),
            _ => dry(-6.0),
        },
    )
}

/// 2 cm of powder from midnight to 14:00 tomorrow, from -0.5 °C down to -2 °C, then -3 °C:
/// light snow like the product owner's Bollnäs forecast, on bare ground.
pub fn light_powder() -> Forecast {
    fixture(
        |_| Some(0.0),
        |rel, _| match rel {
            7..=20 => snow(-0.5 - 1.5 * (rel - 7) as f64 / 13.0, 2.0 / 14.0),
            r if r > 20 => dry(-3.0),
            _ => dry(-2.0),
        },
    )
}

/// 10 cm on the ground and -6 °C for days.
pub fn steady_freeze() -> Forecast {
    fixture(
        |_| Some(10.0),
        |_, t| W {
            sun: sun_at(t, 250.0),
            ..dry(-6.0)
        },
    )
}

/// Bare ground and mild, sunny days.
pub fn no_snow() -> Forecast {
    fixture(
        |_| Some(0.0),
        |_, t| W {
            sun: sun_at(t, 200.0),
            ..dry(2.0)
        },
    )
}

/// Every named scenario, for sweeps and for the web mock.
pub fn all() -> Vec<(&'static str, Forecast)> {
    vec![
        ("wet_then_freeze", wet_then_freeze()),
        ("powder_then_mild", powder_then_mild()),
        ("melts", melts()),
        ("slush_then_snow", slush_then_snow()),
        ("snow_until_afternoon", snow_until_afternoon()),
        ("heavy_snowfall", heavy_snowfall()),
        ("light_powder", light_powder()),
        ("steady_freeze", steady_freeze()),
        ("no_snow", no_snow()),
    ]
}

/// `f` with the snowfall of every hour after [`now`] times `k`. The past stays as it was: it
/// is what the snow on the ground now came from.
pub fn scaled_snowfall(f: &Forecast, k: f64) -> Forecast {
    let mut f = f.clone();
    for h in f.hours.iter_mut().filter(|h| h.time > local(10, 18)) {
        h.precipitation_mm += h.snowfall_cm * (k - 1.0) / 0.7;
        h.snowfall_cm *= k;
    }
    f
}

/// A forecast made of random spells of 6 to 18 hours, each dry, snowy or rainy at a random
/// temperature from -8 to +6 °C, over a random depth now. The same `seed` gives the same
/// forecast.
pub fn random_forecast(seed: u64) -> Forecast {
    let mut rng = Lcg(seed);
    let mut next = move || rng.uniform();
    let mut spells = Vec::new();
    let mut start = -42;
    while start < 60 {
        let end = start + 6 + (next() * 12.0) as i64;
        let (temp, kind, amount) = (-8.0 + next() * 14.0, next(), next());
        spells.push((start, end, temp, kind, amount));
        start = end;
    }
    let depth = if next() < 0.5 {
        0.0
    } else {
        (next() * 20.0).round()
    };
    fixture(
        move |_| Some(depth),
        move |rel, t| {
            let &(_, _, temp, kind, amount) = spells
                .iter()
                .find(|s| rel >= s.0 && rel < s.1)
                .expect("the spells cover the forecast");
            let w = if kind < 0.4 {
                snow(temp, amount * 1.5)
            } else if kind < 0.55 {
                rain(temp, amount * 2.0)
            } else {
                dry(temp)
            };
            W {
                sun: sun_at(t, 250.0),
                ..w
            }
        },
    )
}

/// A linear congruential generator: enough for test data, and no dependency. The same seed
/// gives the same numbers.
pub struct Lcg(pub u64);

impl Lcg {
    /// The next number, from 0 up to 1.
    pub fn uniform(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `f` with every hour `dt` °C warmer (colder when negative).
pub fn shifted(f: &Forecast, dt: f64) -> Forecast {
    let mut f = f.clone();
    for h in &mut f.hours {
        h.temperature_c += dt;
        h.dew_point_c = h.dew_point_c.map(|d| d + dt);
    }
    f
}
