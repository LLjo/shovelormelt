# Issue #9: daily cap on Open-Meteo calls

## Plan

- `api/src/budget.rs` (new): `UpstreamBudget`, a SQLite-backed Durable Object, one instance per UTC date
  (`get_by_name("2026-12-10")`). Its `fetch` takes one call if `used < cap` in a single synchronous
  SQL read and write (no await between them, so atomic within the object), warns once when the count
  first passes 80% of the cap, and sets an alarm 48 h after its first call that deletes its storage.
  The decision (`take(used, cap)`) and `seconds_until_utc_midnight(now)` are pure and unit tested.
- `api/src/lib.rs`: `CachedOpenMeteo` keeps a 6 h "stale" copy beside the 30 min fresh one. On a fresh
  miss it asks the budget; allowed (or budget broken: warn, fail open) fetches as before and stores
  both copies; refused serves the stale copy (`X-Cache: STALE`) or 503 `daily_capacity`. Cache hits
  never reach the budget. Cap from the `UPSTREAM_DAILY_CAP` var (default 8000).
- `api/src/api.rs`: `CacheStatus::Stale`, `ApiError` gets an optional Retry-After so
  `daily_capacity` carries the seconds until 00:00 UTC (other 503s keep 1800).
- `api/wrangler.toml`: DO binding + `new_sqlite_classes` migration + `[vars]`, repeated under
  `env.preview` (preview cap 1000, so production 8000 + preview stays under 10k).
- `openapi.json` (503 `daily_capacity`, `X-Cache: STALE`), `api/README.md`, `docs/deploy.md`.
- Web: `daily_capacity` in `ERROR_CODES`, `describeFailure` gives "We're busy today", the retry
  countdown reads minutes/hours for long waits, mock scenario `daily_capacity`; tests for each.
- Tests: Rust unit tests for the pure parts and the 503/STALE responses; an e2e test file that starts
  `wrangler dev --var UPSTREAM_DAILY_CAP:3` (3 MISS, 4th 503 with Retry-After, #1 still 200, a cache
  hit does not count).

## Unsure

- Whether miniflare runs a workers-rs Durable Object alarm cleanly; if not, drop the alarm (one tiny
  row per day is negligible) and say so.

## Done

- As planned. Extras: `wasm-bindgen` is a direct dependency (the `#[durable_object]` macro names
  it); the e2e harness moved to `api/test/worker.mjs`, shared by `e2e.test.mjs` and the new
  `cap.e2e.test.mjs`, which run one at a time (`--test-concurrency=1`, one `build/`).
- `formatWait` in `web/src/lib/format.ts`: the retry buttons read "Try again in 5 h" instead of
  "16595 s".
- To stay under the 400-line file cap: `src/api/upstream.rs` (CacheStatus, Upstream, the TTLs,
  parse/usable_upstream) split out of `src/api.rs`, and `src/api/tests/limits.rs` (rate limit and
  daily cap tests) out of `src/api/tests.rs`. Paths are re-exported, so callers are unchanged.
- An alarm that cannot be set only logs a warning; the take still counts.

## Verified

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (92 + 17 pass),
  `worker-build --release`.
- `api: npm test`: 8 pass, including the cap e2e (cap 3: MISS, HIT, HIT, MISS, MISS, then a 503
  `daily_capacity` with Retry-After within 30 s of 00:00 UTC, no upstream call; location 1 still 200).
- STALE by hand, not committed: fresh TTL temporarily 5 s, cap 1, under `wrangler dev`: MISS, then
  after 7 s `200 STALE` for /v1/verdict and /v1/forecast, a new location 503 with Retry-After 16595,
  1 upstream call, and the 80% warning logged once.
- `web: npm run check`, `npm test` (111 pass), `npm run lint`. The busy state is shown in the browser
  with `MOCK_SCENARIO=daily_capacity`: "We're busy today", button "Try again in 5 h".

## Not done

- The 48 h alarm that clears an old day's object was not seen firing (it cannot be waited for in a
  test). If it never fires, each day leaves one one-row object behind.
- STALE is not in the committed e2e: the 30-minute fresh TTL cannot be waited out in a test.
