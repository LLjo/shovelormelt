# shovelormelt

Shovel or let it melt? Web app + public API that tells you when to shovel your snow, if at all, for the least effort.

## Home Assistant

[![Open your Home Assistant instance and open a repository inside the Home Assistant Community Store.](https://my.home-assistant.io/badges/hacs_repository.svg)](https://my.home-assistant.io/redirect/hacs_repository/?owner=LLjo&repository=shovelormelt&category=integration)

Install the Shovel or Melt integration with [HACS](https://hacs.xyz), no YAML:

1. In HACS, ⋮ → **Custom repositories**: add `https://github.com/LLjo/shovelormelt`, type **Integration** (or use the badge above).
2. Search HACS for **Shovel or Melt** and **Download**, then restart Home Assistant.
3. **Settings → Devices & services → Add integration → Shovel or Melt**. It starts at your home location and a 50 m² driveway.

Each location becomes a device with the verdict, the next shovel time, snow on the ground, new snow in the next 24 hours, the confidence, a "Shovel needed" binary sensor, and a "Mark as shoveled" button with a "Last shoveled" time, so the verdict counts only the snow since you cleared it. Entities, a "tell me when it is time to shovel" automation, and a YAML-only setup with the RESTful integration: [docs/home-assistant.md](docs/home-assistant.md). Weather data by [Open-Meteo](https://open-meteo.com).

## Layout

- `api/`: Rust Cloudflare Worker ([workers-rs](https://github.com/cloudflare/workers-rs)), the public API v1 (below).
  - `api/src/engine.rs`: pure shovel planner, forecast -> the plan with the least effort, and a verdict ([docs/engine.md](docs/engine.md)). `api/src/snowpack.rs`: the hourly snowpack simulation behind it. `api/src/weather.rs`: Open-Meteo URL and parser.
  - `api/src/api.rs`: routing, validation and responses (pure, tested natively over fixtures); `api/src/lib.rs`: the Workers glue (rate limit, Cache API, daily cap on Open-Meteo calls, CORS).
- `web/`: SvelteKit (Svelte 5, TypeScript strict) + Tailwind + DaisyUI, built for Cloudflare with `adapter-cloudflare`.
- `custom_components/shovelormelt/`: the Home Assistant integration (with `hacs.json`, at the repository root as HACS requires); its tests are in `tests/components/shovelormelt/`.

## Prerequisites

- Rust (stable) with the wasm target: `rustup target add wasm32-unknown-unknown`
- `cargo install worker-build`
- Node.js 22+ and npm
- A C linker (`cc`) for native `cargo test` / `cargo clippy`

## Run the API

```sh
cd api
npm install
npx wrangler dev   # builds with worker-build, serves on :8787
curl -i 'localhost:8787/v1/verdict?lat=59.33&lon=18.07'   # 200, X-Cache: MISS, then HIT
curl 'localhost:8787/v1/verdict?lat=999&lon=0'            # 400 invalid_coordinates
```

## Public API v1

Free, no key, CORS `*`. Described in [`api/openapi.json`](api/openapi.json) and browsable at `/docs`.

- `GET /v1/verdict?lat=&lon=`: `no_snow`, `no_need`, `skip_it_melts`, `shovel_now`, `shovel_later` or `shovel_twice`, plus the `plan` (when to shovel, how deep, what the snow is like, roughly how many minutes), `snow_condition_now`, two `alternatives`, `melt_by`, `confidence` and a `reason`.
- `GET /v1/forecast?lat=&lon=`: the hourly projection behind the plan, if nobody shovels: depth, weight (SWE), condition and the effort to clear it at that hour.
- `GET /health`, `GET /openapi.json`, `GET /docs`.

Coordinates are rounded to 2 decimals. The Open-Meteo response for a rounded location is cached for 30 minutes with the Workers Cache API (`X-Cache: HIT|MISS`). Each IP may make 20 requests per minute to `/v1/*` (`[[ratelimits]]` in `wrangler.toml`), after which the API answers 429. When the forecast is unusable (an upstream error, non-finite values, or no hours after now), the API answers 502 or 503 with a JSON error, never a verdict.

Deploying to Cloudflare (Workers, custom domains, GitHub Actions): [docs/deploy.md](docs/deploy.md).

Checks:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
worker-build --release
npm test   # openapi.json against the OpenAPI 3.1 schema, then end to end under wrangler dev with a mock Open-Meteo
```

## Run the web app

```sh
cd web
npm ci
npm run dev     # http://localhost:5173
```

The page calls the API at `PUBLIC_API_BASE` (default `https://api.shovelormelt.com`, see `web/.env.example`). It is inlined at build time. A dev server started without it calls the production API, and the page says "Can't reach Shovel or Melt" until that is deployed. `npm run check` and `npm run build` rewrite `.svelte-kit` with the environment they run in, and a running dev server picks that up, so run them with the same `PUBLIC_API_BASE` or restart the dev server afterwards. Against a local API:

```sh
cd api && npx wrangler dev                          # API on http://localhost:8787
cd web && PUBLIC_API_BASE=http://localhost:8787 npm run dev
```

Without cargo, `npm run mock-api` serves the API from a dependency-free mock on port 8787 (`PORT` to change it). Its answers are the real engine's for the fixture forecasts in `api/src/engine/scenarios.rs` (`web/scripts/mock-scenarios.json`), moved to today with "now" at 18:00 local. `MOCK_SCENARIO` picks the answer: `snow_until_afternoon` (default), `wet_then_freeze`, `powder_then_mild`, `melts`, `slush_then_snow`, `heavy_snowfall`, `light_powder`, `steady_freeze`, `no_snow`, or a verdict (`no_need`, `skip_it_melts`, `shovel_now`, `shovel_later`, `shovel_twice`). Errors: `rate_limited` (429), `upstream_invalid` (502), `forecast_stale` (503), `daily_capacity` (503 until 00:00 UTC, the busy-today state), `forecast_error` (verdict OK, forecast 502) or `slow` (3 s delay). `GET /mock?scenario=melts` on the mock switches the scenario without a restart. After changing the engine, regenerate the answers with `cd api && cargo test -- --ignored write_web_mock`.

```sh
cd web && MOCK_SCENARIO=wet_then_freeze npm run mock-api
cd web && PUBLIC_API_BASE=http://localhost:8787 npm run dev
```

Checks:

```sh
npm run lint    # prettier + eslint
npm run check   # svelte-check, TypeScript strict
npm test        # vitest
npm run build
```

Imports from `src/lib` use the SvelteKit 3 subpath import `#lib/...` with the file extension, e.g. `import { pageTitle } from '#lib/title.ts'`.

## CI

`.github/workflows/ci.yml` runs on every push and pull request: the API job runs fmt, clippy, test, `worker-build` and `npm test` (OpenAPI validation, end to end under `wrangler dev`); the web job runs lint, check, test and build. There is no deploy step.

`.github/workflows/home-assistant.yml` ("HACS/hassfest") checks the integration on every push, pull request and weekly: [hassfest](https://developers.home-assistant.io/blog/2020/04/16/hassfest/) (manifest, translations, icons), the [HACS action](https://hacs.xyz/docs/publish/action/) and pytest. To run the tests locally (Python 3.14):

```sh
python3.14 -m venv .venv && .venv/bin/pip install -r requirements_test.txt
.venv/bin/pytest tests/components/shovelormelt
```
