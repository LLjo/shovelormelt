//! The plan in `/v1/verdict`, the documented example, and the web app's mock answers, over
//! the engine's scenario forecasts.

use serde_json::Value;

use super::*;
use crate::engine::scenarios;

/// Answers every request with one parsed forecast.
struct Given(Forecast);

impl Upstream for Given {
    async fn forecast(&self, _coords: Coords) -> Result<(Forecast, CacheStatus), ApiError> {
        Ok((self.0.clone(), CacheStatus::Miss))
    }
}

#[test]
fn verdict_carries_the_plan() {
    let upstream = Given(scenarios::snow_until_afternoon());
    let r = request(
        "GET",
        "/v1/verdict?lat=59.33&lon=18.07",
        &upstream,
        scenarios::now(),
    );
    assert_documented("/v1/verdict", &r);
    let v = body(&r);
    assert_eq!(v["verdict"], "shovel_later");
    assert_eq!(v["plan"][0]["at"], "2026-12-11T15:00:00+01:00");
    assert_eq!(v["plan"][0]["condition"], "powder");
    assert_eq!(v["snow_condition_now"], Value::Null);
    let alternatives = v["alternatives"].as_array().unwrap();
    assert!(!alternatives.is_empty());
    // Numbers are rounded to 2 decimals.
    let effort = v["plan"][0]["expected_effort"].as_f64().unwrap();
    assert_eq!(effort, (effort * 100.0).round() / 100.0);
}

#[test]
fn verdict_carries_the_snowfall() {
    let upstream = Given(scenarios::snow_until_afternoon());
    let r = request(
        "GET",
        "/v1/verdict?lat=59.33&lon=18.07",
        &upstream,
        scenarios::now(),
    );
    assert_documented("/v1/verdict", &r);
    let v = body(&r);
    let spells = v["snowfall"].as_array().unwrap();
    assert_eq!(spells.len(), 1, "{v}");
    assert_eq!(spells[0]["from"], "2026-12-10T20:00:00+01:00");
    // It stops where the pass is, after the snow stops.
    assert_eq!(spells[0]["until"], v["plan"][0]["at"]);
    for key in ["snowfall_cm", "depth_cm"] {
        let x = spells[0][key].as_f64().unwrap();
        assert_eq!(x, (x * 100.0).round() / 100.0, "{key}");
    }
}

#[test]
fn the_documented_example_is_the_engines_answer() {
    let upstream = Given(scenarios::wet_then_freeze());
    let r = request(
        "GET",
        "/v1/verdict?lat=59.33&lon=18.07",
        &upstream,
        scenarios::now(),
    );
    let doc: Value = serde_json::from_str(OPENAPI_JSON).unwrap();
    assert_eq!(body(&r), doc["components"]["schemas"]["Verdict"]["example"]);
}

/// Regenerates the web app's mock answers from the engine (see `web/scripts/mock-api.mjs`):
/// `cargo test -- --ignored write_web_mock`.
#[test]
#[ignore = "writes web/scripts/mock-scenarios.json"]
fn write_web_mock() {
    let mut scenarios = serde_json::Map::new();
    for (name, forecast) in scenarios::all() {
        let upstream = Given(forecast);
        let answer = |path: &str| {
            let r = request("GET", path, &upstream, scenarios::now());
            assert_eq!(r.status, 200, "{name}: {}", r.body);
            body(&r)
        };
        // `shoveled`: the same forecast with the snow cleared now.
        let pair = serde_json::json!({
            "verdict": answer("/v1/verdict?lat=59.33&lon=18.07"),
            "forecast": answer("/v1/forecast?lat=59.33&lon=18.07"),
            "shoveled": {
                "verdict": answer("/v1/verdict?lat=59.33&lon=18.07&shoveled_at=now"),
                "forecast": answer("/v1/forecast?lat=59.33&lon=18.07&shoveled_at=now"),
            },
        });
        scenarios.insert(name.to_string(), pair);
    }
    let snapshot = serde_json::json!({
        "generated_at": scenarios::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "scenarios": scenarios,
    });
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../web/scripts/mock-scenarios.json"
    );
    std::fs::write(
        path,
        serde_json::to_string_pretty(&snapshot).unwrap() + "\n",
    )
    .unwrap();
}
