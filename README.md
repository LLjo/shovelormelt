# shovelormelt

Shovel or let it melt? Web app + public API telling you if your snow will melt before you need to shovel.

## Layout

- `api/`: Rust Cloudflare Worker ([workers-rs](https://github.com/cloudflare/workers-rs)), the public API v1 (below).
  - `api/src/engine.rs`: pure melt engine, forecast -> "shovel or melt" verdict ([docs/engine.md](docs/engine.md)); `api/src/weather.rs`: Open-Meteo URL and parser.
  - `api/src/api.rs`: routing, validation and responses (pure, tested natively over fixtures); `api/src/lib.rs`: the Workers glue (rate limit, Cache API, CORS).
- `web/`: SvelteKit (Svelte 5, TypeScript strict) + Tailwind + DaisyUI, built for Cloudflare with `adapter-cloudflare`.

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

- `GET /v1/verdict?lat=&lon=`: `shovel`, `melt_tonight`, `melt_soon` or `no_snow`, plus `melt_by`, `confidence` and a `reason`.
- `GET /v1/forecast?lat=&lon=`: the hourly projection behind the verdict.
- `GET /health`, `GET /openapi.json`, `GET /docs`.

Coordinates are rounded to 2 decimals. The Open-Meteo response for a rounded location is cached for 30 minutes with the Workers Cache API (`X-Cache: HIT|MISS`). Each IP may make 60 requests per minute to `/v1/*` (`[[ratelimits]]` in `wrangler.toml`), after which the API answers 429. When the forecast is unusable (an upstream error, non-finite values, or no hours after now), the API answers 502 or 503 with a JSON error, never a verdict.

Home Assistant: [docs/home-assistant.md](docs/home-assistant.md).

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

The page calls the API at `PUBLIC_API_BASE` (default `https://api.shovelormelt.com`, see `web/.env.example`). It is inlined at build time. Against a local API:

```sh
cd api && npx wrangler dev                          # API on http://localhost:8787
cd web && PUBLIC_API_BASE=http://localhost:8787 npm run dev
```

Without cargo, `npm run mock-api` serves the API's shapes from a dependency-free mock on port 8787 (`PORT` to change it). `MOCK_SCENARIO` picks the answer: `melt_tonight` (default), `melt_soon`, `shovel`, `no_snow`, `rate_limited` (429), `upstream_invalid` (502), `forecast_stale` (503), `forecast_error` (verdict OK, forecast 502) or `slow` (3 s delay).

```sh
cd web && MOCK_SCENARIO=melt_soon npm run mock-api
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
