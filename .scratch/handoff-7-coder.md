# Handoff: 7-coder (issue #7 smart shovel planner)

## Goal
Implement issue #7 per spec (barista_get_item 24394191-b3b8-4eaf-8eea-a4732d3cf8a0): snowpack simulation, effort model,
ensemble DP planner, new verdict labels/fields in API + OpenAPI + web UI + HA docs + docs/engine.md. Report commit shas to 7-issue-lead.

## Done (branch coder/issue-7-smart-shovel-planner-snowpack-simulation-24394191)
- 3ec542f: engine + API + web (first checkpoint). Next commit (this one): mock shifts by whole days, pass-time lists, effort wording, handoff.
- api/src/snowpack.rs (+ snowpack/layer.rs, snowpack/tests.rs): layered pack, Hedström–Pomeroy, FSM settling/albedo, energy-balance melt, HBV holding + pond, refreeze, freezing rain.
- api/src/engine/effort.rs (overhead 15 min, hardness = lift+sticky+ice, depth throw factor, nuisance, tail), ensemble.rs (13 members), inputs.rs (spin-up from past hours), plan.rs + plan/segments.rs (segment tables, DP up to MAX_PASSES=4, contrasts Wait/Sooner/Fewer/Leave/Shovel), reason.rs, scenarios.rs (test fixtures), tests.rs + tests/sanity.rs.
- api.rs: VerdictBody plan/snow_condition_now/alternatives; ForecastBody hourly_projection gains swe_kg_m2/condition/shovel_effort. openapi.json updated (PlannedPass, Alternative, SnowCondition, anyOf); schema checker supports anyOf/maxItems; example verified by test. api/tests/plan.rs has Given upstream + ignored write_web_mock.
- web: api.ts types/guards, format.ts headline/passTimes/formatEffort/CONDITION_LABELS, chart.ts passes/bands/points, VerdictCard (plan list, Instead, stats), DepthChart (markers, condition band, legend, hover/keyboard readout, table), app.css condition ramp (validated with dataviz ordinal checks), mock-api.mjs serves engine snapshots (web/scripts/mock-scenarios.json, prettier-ignored).
- e2e test updated for new labels.

## State
- All passing at last run: cargo test 70 (+1 ignored), clippy native+wasm -D warnings, web vitest 99, npm run check 0/0, lint ok, build ok.
- Servers running via barista_serve: mock-api port 8797 (MOCK_SCENARIO=melts, shell cwd = web/), web dev port 5187 with PUBLIC_API_BASE=http://shovelormelt-7-smart-shovel-planner-snowpack-s-2439--port-8797.preview.localhost:37600 (shell cwd = web/, so restart commands must NOT `cd web`). Close/stop them when done.
- Browser page 10 (isolatedContext 7-coder), localStorage place set; currently 375x812 and showing "Can't reach" for melts: console says net::ERR_NAME_NOT_RESOLVED (preview host intermittently not resolving?). Direct fetch from the page to the mock works. Not yet diagnosed.

## Next
1. Diagnose the melts screenshot failure (reload again / resize back to 1280x900); screenshot every scenario (melts, slush_then_snow, snow_until_afternoon, steady_freeze, powder_then_mild, no_snow) incl. one dark-mode and mobile shot.
2. Docs: rewrite docs/engine.md (model, equations, constants + sources: Hedström & Pomeroy 1998, Essery 2015 FSM, HBV CWH, bulk transfer; effort model; planner/DP; ensemble; confidence; known limits: no cold content, no insulation of buried layers, dew point unused, uncalibrated). Update docs/home-assistant.md (new labels, plan attribute, template timestamp sensor + time-trigger "notify at next plan time" automation), README.md + api/README.md (labels, projection lives on /v1/forecast, mock regenerate one-liner `cd api && cargo test -- --ignored write_web_mock`).
3. Re-run write_web_mock if engine changes; cargo fmt/clippy/test; web check/lint/test/build; commit.
4. Run /code-review as FOREGROUND Agent (unnamed) on the diff range epic base..HEAD; fix findings.
5. barista_done, then SendMessage 7-issue-lead with commit shas.

## Decisions (approved by lead)
- Projection on /v1/forecast (not /v1/verdict). Label precedence: first pass <=2 h -> shovel_now; else >=2 passes -> shovel_twice; else shovel_later; empty -> skip_it_melts if snow >=1 cm in window else no_snow. Mock = engine snapshots.
- MAX_PASSES raised 3 -> 4 (DP); leftover snow is counted in effort and the reason says so (tell lead).
- Alternatives: [contrast the reason uses, cheapest other]; documented in openapi.
- Pass validity from the base member; sub-1 cm passes cost 0 in other members (guarantees empty plan => base melts).
