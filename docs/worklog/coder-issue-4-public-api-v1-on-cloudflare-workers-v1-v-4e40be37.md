# Issue #4: public API v1 (worklog)

## Plan

Files:
- `api/src/api.rs` (new): pure request handling, testable natively. Routing (`GET /v1/verdict`, `/v1/forecast`, `/health`, `/openapi.json`, `/docs`, OPTIONS preflight, JSON 404/405), lat/lon validation and rounding to 2 decimals, JSON errors, `Cache-Control` per route, and an `Upstream` trait the forecast comes through.
- `api/src/lib.rs`: Workers glue only. Rate limit `/v1/*` per `CF-Connecting-IP` with the `[[ratelimits]]` binding (60/min, 429 JSON + `Retry-After`), the Cache API upstream (`caches.default`, keyed by rounded coords, `max-age=1800`, `X-Cache: HIT|MISS`), CORS `*` on every response.
- `api/src/engine.rs`: add `check_usable(forecast, now)`. A forecast with non-finite values answers 502 `upstream_invalid`. One with no hours after now answers 503 `forecast_stale`. Never a verdict.
- `api/openapi.json` (OpenAPI 3.1, served via `include_str!`), `/docs` as a Scalar page that loads it.
- `api/wrangler.toml`: `[[ratelimits]]` binding. No KV.
- `docs/home-assistant.md`: a `rest` sensor (`scan_interval: 1800`) and a shovel-only notify automation.

Response shape: `/v1/verdict` returns the engine `Verdict` without `hourly_projection`, plus `latitude`, `longitude` and `generated_at`. `/v1/forecast` returns the same coordinates and timestamp plus `hourly_projection`.

Tests (cargo, with Open-Meteo JSON fixtures through a fixture `Upstream`):
- 200 verdict and forecast.
- 400 bad, missing and out-of-range coordinates.
- 502 on upstream error or bad JSON, 502 on NaN, 503 on a stale forecast.
- CORS preflight, 404 and 405.
- A small schema checker that asserts the responses match `openapi.json`.
- If time allows: a node e2e against `wrangler dev` with a mock upstream (cache HIT, 429).

Unsure: whether miniflare simulates the rate-limit binding locally (check with `wrangler dev`). If the binding is missing, the limiter fails open and logs a warning.

## Local build note

Same as #3: put `/tmp/issue3-shims` first on `PATH` (zig `cc`/`ar`). `worker-build --release` works locally.

## Done

- As planned. The e2e test became required: `api/test/e2e.test.mjs` starts `wrangler dev` on free ports against a mock Open-Meteo that serves the fixture, shifted to today. `api/test/openapi.test.mjs` validates `openapi.json` with `@seriousme/openapi-schema-validator` (the official 3.1 schema). Both run with `npm test`, which is also a new CI step in the api job.
- `weather::fetch_forecast` is gone. The Worker fetches through `CachedOpenMeteo` in `lib.rs`. `forecast_url_from(base, ..)` lets the `OPEN_METEO_URL` var point at a mock.
- The rate limiter fails open (logs a warning) when the binding is missing or errors.

## Verification

- `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, and clippy for wasm32: clean. `cargo test`: 44 pass. `worker-build --release`: ok.
- `npm test` (api): 6 pass, in about 25 s.
- By hand, `wrangler dev` against the real Open-Meteo:

```
$ curl -i 'localhost/v1/verdict?lat=59.33&lon=18.07'
HTTP/1.1 200 OK
Content-Type: application/json; charset=utf-8
Access-Control-Allow-Origin: *
Cache-Control: public, max-age=600
X-Cache: MISS
{"latitude":59.33,"longitude":18.07,"generated_at":"2026-12-10T14:30:56Z","verdict":"shovel","melt_by":null,"confidence":0.82,"current_snow_cm":7.0,"new_snow_next_24h_cm":0.7,"reason":"7 cm on the ground. The thaw (high +1 °C) is too weak: about 5 cm is still there after 48 h."}
$ (same again)                     -> 200, X-Cache: HIT
$ curl 'localhost/v1/verdict?lat=999&lon=0'
HTTP/1.1 400 Bad Request
{"error":"invalid_coordinates","message":"lat must be between -90 and 90"}
$ 70 more calls in a burst         -> {"200":57,"429":13}
HTTP/1.1 429 Too Many Requests
Retry-After: 60
{"error":"rate_limited","message":"too many requests: the limit is 60 per minute per IP"}
```

- `/docs` renders the Scalar reference in the preview: all 5 operations and the 200/400/429/502/503 response tabs.
