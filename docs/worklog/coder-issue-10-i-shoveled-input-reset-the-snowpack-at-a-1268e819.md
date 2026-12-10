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
