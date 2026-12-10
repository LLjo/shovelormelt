# Issue #10: "I shoveled" input

## Plan

- Engine (`engine/inputs.rs`): `Preferences` gets `shoveled_at: Option<DateTime<Utc>>`. The spin-up
  of the pack now runs the user's pass through `plan::replay` (the planner's own pass: the pack
  empties, the simulation carries on from bare ground) at the hour `shoveled_at` falls in (floored,
  like `now`). With a pass, the pack is not matched to the reported depth any more (that depth still
  counts the snow that was shovelled away), `current_snow_cm` is the simulated depth, and the "no
  reported depth" confidence penalty does not apply. Without one, nothing changes: the spin-up still
  starts at midnight yesterday.
- `Verdict` gains `shoveled_at` (echo, location's offset) and `snowfall_since_shoveled_cm` (Open-Meteo
  snowfall in the hours after the pass up to now; the card's "1 cm fallen since"). Not named in the
  spec, but the web cannot know past snowfall otherwise.
- Upstream: `past_days=1` -> `past_days=3` so 72 h of history is there; cache key `v1` -> `v2` so
  old 1-day bodies are not reused. The cache key still holds coordinates only. A `shoveled_at` older
  than the forecast's first hour (should not happen) clears at the first hour.
- API: `shoveled_at` = RFC 3339 with offset or `now`; empty = not given; older than 72 h, later than
  now + 5 min, or unparseable -> 400 `invalid_shoveled_at`. Up to 5 min ahead is clamped to now.
  Checked before the upstream fetch. Echoed on `/v1/verdict` and `/v1/forecast`.
- Web: `shoveled.ts` (localStorage `shovelormelt:shoveled`, per place key `lat,lon`, expires 72 h);
  card row "It's shoveled" / "Earlier…" (`datetime-local`, hourly, last 72 h, in the location's
  offset) or "Cleared at Thu 08:00 · 1 cm fallen since · Undo"; chart marks the clearing at its left
  edge in a distinct dashed style with its own legend entry; 400 `invalid_shoveled_at` drops the stored
  time and refetches. Mock API validates and echoes `shoveled_at` and serves a shoveled-now snapshot.
- Docs: `openapi.json`, `api/README.md`, `docs/engine.md`, `docs/home-assistant.md`.

## Tests

- Engine: shoveled now + no new snow -> no_snow; shoveled 6 h ago, 5 cm since, freeze ahead -> one
  plan on the 5 cm only; shoveled now before a long snowfall -> same plan as the same forecast on
  bare ground; monotonicity of cost in snowfall after `shoveled_at`.
- API: garbage / > 72 h / future -> 400 JSON each; `now` echoes, empty is absent, 5 min skew is ok.
- Web: `shoveled.ts` round-trip, expiry, per place, undo; schema sync; chart marker; format text.

## Done

- As planned. The spin-up still starts at midnight yesterday without a pass, so every existing
  fixture (shaped like `past_days=1`, starting exactly there) and test gives the same answer;
  `cargo test` (124) and the tester's suite pass unchanged apart from the tester's list of fields
  allowed to be null (`tests/tester/common.rs`), which now has the two new ones.
- `past_days=3`: the Open-Meteo answer goes from 96 to 144 hours, about 1.5 times the bytes (the
  Stockholm fixture is 6.7 kB for 96 hours, so about 10 kB per location), cached as before. Parsing and the spin-up cost stay negligible next
  to the planner's ensemble.
- Query parsing moved to `src/api/query.rs` (`Coords`, `shoveled_at`) to keep `src/api.rs` under the
  400-line cap. An unencoded `+` in `shoveled_at` (it arrives as a space) is read as `+`, for
  hand-written Home Assistant templates.
- An empty `f64` sum is `-0.0`: `snowfall_since_shoveled_cm` folds from `+0.0` (the e2e test caught
  it as `-0` in JSON).
- Web: the chart marks the clearing as a dotted accent line with its own legend entry; a badge in
  the pass row overlapped pass 1 at 375 px, so it went. The time picker is `datetime-local` read in
  the location's offset (from the forecast's times). A 400 `invalid_shoveled_at` (the API's clock
  says the stored time expired) drops the stored time and refetches.
- Mock API: `shoveled_at` is validated and echoed; the answer is the scenario's `shoveled` snapshot
  (cleared at the snapshot's 18:00), so "fallen since" is always 0 there.

## Fix round 1

- "6 cm fallen since" next to "On the ground 8.1 cm" disagreed: Open-Meteo snowfall is not the
  model's depth (fresh snow lies lighter, then settles). `snowfall_since_shoveled_cm` is gone from
  the API, the schemas and the docs; after a pass `current_snow_cm` already is the depth gained
  since, so the card says "Cleared at 13:00 · 8.1 cm of new snow since", the same number as
  "On the ground".
- "Shovel now" headline over "Shovel now. …": the card drops the opening sentence of a shovel
  verdict's reason (`reasonBody` in `format.ts`). The API's `reason` is unchanged, since the Home
  Assistant guide sends it on its own as a notification. `no_snow` and `skip_it_melts` reasons do
  not repeat their headline and stay whole.
