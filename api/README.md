# api

The Shovel or Melt public API v1, a Rust Cloudflare Worker. [`openapi.json`](openapi.json) describes it, and the Worker serves that file at `/openapi.json` and as a browsable reference at `/docs`. The repository [README](../README.md) covers setup and checks. [docs/home-assistant.md](../docs/home-assistant.md) has a Home Assistant example.

## Layout

- `src/api.rs`: routing, validation, response bodies and error JSON. Pure, and tested natively over Open-Meteo fixtures (`src/api/tests.rs`, schema checks in `src/api/tests/schema.rs`).
- `src/lib.rs`: Workers glue. Rate limit, Open-Meteo through the Cache API, CORS.
- `src/engine.rs`, `src/weather.rs`: the melt engine and the Open-Meteo parser ([docs/engine.md](../docs/engine.md)).
- `src/docs.html`: the `/docs` page.
- `test/`: `npm test`. Validates `openapi.json` against the OpenAPI 3.1 schema, then runs end to end under `wrangler dev` with a mock Open-Meteo.

## Choices

- **`/v1/verdict` has no hourly projection.** The engine's `Verdict` includes `hourly_projection`, but `/v1/verdict` leaves it out and adds `latitude`, `longitude` and `generated_at`. Clients that poll, such as Home Assistant, get a response of about 300 bytes. `/v1/forecast` serves the projection for charts.
- **The rate limiter fails open.** `/v1/*` is limited to 60 requests per minute per `CF-Connecting-IP`, using the `RATE_LIMITER` binding (`[[ratelimits]]` in `wrangler.toml`). If the binding is missing, or the limiter itself errors, the request goes through and the Worker logs a warning (`console.warn`). A broken limiter must not take the API down. The cost is that the API is unlimited until the warning is noticed.
- **Cache.** The Open-Meteo response for a rounded location (2 decimals) is stored in `caches.default` for 30 minutes. Only an answer that parses and can back a verdict (finite values, hours after now) is cached, so a bad upstream answer is retried on the next request instead of being served for 30 minutes. A cache hit is checked the same way. `X-Cache: HIT|MISS` says which one served the request. No KV.
- **Unusable forecasts.** Non-finite values answer 502 `upstream_invalid`. A forecast with no hours after now answers 503 `forecast_stale`. Neither ever gets a verdict.
- **`/docs` loads Scalar from jsdelivr,** pinned to one version and checked with a subresource integrity hash (see the comment in `src/docs.html` for how to upgrade).
- **`OPEN_METEO_URL`** (optional var) points the Worker at another Open-Meteo-compatible endpoint. The e2e test uses it for its mock.
