# Issue #19: Front page redesign + driveway size (build spec)

The human picked **mockup A, "Graph first"**, with no mixing. The reference is `web/src/routes/mockups/v2-a` (served at `/mockups/v2-a`), plus its shared `Chart.svelte`, `Shell.svelte` and `v2.ts`. Build the real page to match it, and add `area_m2` to the API. Anything this spec does not settle: ask the issue lead, do not guess.

## Goal

The front page reads like mockup A: a short answer, one short "why", then "It's shoveled / Earlier…". Under that is one big chart that marks now, each shovel time with its minutes, nights, snow and rain, and when it is gone. Under the chart is one line, "about 30 min of work for your **50 m² driveway**", where the size can be changed with one tap. Everything else is folded into "More". The driveway size (default 50 m², remembered in localStorage) goes to the API as `area_m2`, which scales the work part of every effort. That can change the plan.

## Part 1: API (`api/`)

### Model

- In `engine/effort.rs`, add:
  ```rust
  /// The driveway the effort is for. Effort is minutes for this size: the overhead of a pass is
  /// the same for any driveway, the work of moving the snow grows with the area.
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct Driveway { pub area_m2: f64 }
  impl Driveway { pub const REFERENCE_M2: f64 = 50.0; pub fn work_scale(self) -> f64 { self.area_m2 / Self::REFERENCE_M2 } }
  impl Default for Driveway { /* area_m2: REFERENCE_M2 */ }
  ```
- `work`, `dry_work`, `pass_effort`, `clear_effort` and `left_over` take `d: Driveway` and multiply the **work only** by `d.work_scale()`. These stay unchanged: `overhead` (PASS/BRUSH_OVERHEAD_MIN), `nuisance`, `need`, `load`, `DEADLINE_PENALTY_MIN` and `SNOWING_SAVING`'s cap. Snow lying on the ground is a nuisance per household, not per m², and the issue scales only the per-kg work.
- Thread the driveway through: `Preferences` gets `pub driveway: Driveway`. Drop `Eq` from its derive, because f64 has no Eq; keep `PartialEq` and `Default`. Then `engine::assess_with` passes `prefs.driveway` to `plan::search`, which passes it to `ensemble` (and the test-only `costs`), then `Tables::simulate`, the `Run` struct and `Row::fill`. Also pass `clear_effort(&pack, prefs.driveway)` in the hourly projection. That is about 27 call sites, tests included. Tests pass `Driveway::default()`.
- Rejected: a global or thread-local scale, which is hidden state across requests. Also rejected: scaling the output minutes after planning, because then the planner's choice would not reflect the area, and the issue asks that it does.

### Query

- In `api/query.rs`, add `pub fn area_m2(url: &Url) -> Result<f64, ApiError>`. Absent or empty means 50. Otherwise it must be a finite number in `5..=2000` (constants `AREA_MIN_M2` and `AREA_MAX_M2`), else 400 `invalid_area` with "area_m2 must be a number" or "area_m2 must be between 5 and 2000". Round it to a whole m².
- In `api.rs::assess`, build `Preferences { shoveled_at, driveway: Driveway { area_m2 } , .. }`. Both `/v1/verdict` and `/v1/forecast` take it. Nothing else changes: the upstream cache is keyed by coordinates and is unaffected. The response is not echoed with the area; keep the bodies as they are.

### Docs and tests

- In `api/openapi.json`, add the `area_m2` query parameter to both paths (number, 5–2000, default 50, "Driveway area in m². Effort scales with it: the setup of each pass stays, the shovelling grows with the area, so the plan may change."). Add `invalid_area` to the error code enum and the 400 response. Change the `expected_effort` and `shovel_effort` descriptions from "for a 50 m² driveway" to "for `area_m2` (default 50 m²)". The `api/test/openapi.test.mjs` contract must still pass.
- `api/src/docs.html` (if it lists parameters), `docs/home-assistant.md` (the REST URL example gains `&area_m2=80` with a sentence, and the field table wording changes) and `docs/engine.md` (one paragraph on `Driveway`).
- Rust tests:
  - `query`: absent → 50; `"120"` → 120; `"4"`, `"2001"`, `"abc"`, `"NaN"` → `invalid_area`.
  - `effort`: `pass_effort` at 100 m² = overhead + 2 × work at 50 m²; `overhead` is unchanged.
  - Engine, over `scenarios::all()`: at areas `[5, 20, 50, 200, 2000]`, the best plan's total effort (`Scored::effort()`) never decreases as the area grows, and neither does `hourly_projection[k].shovel_effort`.
  - Engine, "the plan can change": find a scenario whose plan differs between 5 m² and 2000 m², for example `heavy_snowfall` (more passes when the work dominates). If no fixture does, build one with `scenarios::fixture`. Do not loosen the assertion to "may".
  - The `api/tests/tester` crate compiles unchanged, or with `Driveway::default()` added.
- Node e2e (`api/test/e2e.test.mjs` via `worker.mjs`): `?area_m2=120` → 200 and larger efforts than without it on the same fixture; `?area_m2=3` → 400 `invalid_area`.

## Part 2: Web (`web/`)

### Driveway size

- New `web/src/lib/area.ts` with tests: `AREA_KEY = 'shovelormelt:area'`, `AREA_DEFAULT = 50`, `AREA_MIN = 5`, `AREA_MAX = 2000`, `clampArea(n)` (rounds; NaN gives the default), `loadArea(storage)` and `saveArea(storage, n)`. It is one size for all places, not per place, and storage errors are swallowed, as in `location.ts`.
- `api.ts`: `RequestOptions.areaM2?: number`. Append `&area_m2=N` only when it is not 50, so default users' URLs stay as they are. Add `invalid_area` to `ERROR_CODES` in `schema.ts`. `describeFailure` needs no special copy, since the client clamps.
- `+page.svelte`: `area` state, loaded on mount and passed to both fetches. `setArea(n)` saves it and calls `refresh(place)`; the shoveled time is kept.

### Layout (match `/mockups/v2-a`)

`VerdictCard.svelte` is rewritten. In order:

1. `h2` answer (`text-4xl sm:text-5xl font-black`), an optional second line (`text-xl font-semibold`), the why (`text-lg text-base-content/80`), the low-confidence line "The forecast is unsure. Check again later." when confidence < 0.6, then `<Shoveled>` (unchanged component).
2. A card with the new chart (`PlanChart.svelte`) and, under a top border, the effort line:
   - With a plan: "**about 1 h 15 min of work** for your **[50 m² driveway]**". The minutes are the sum of `plan[].expected_effort`, through `formatEffort`.
   - Melts: "**Saves you about 40 min** for your [50 m² driveway]". The minutes are the smallest `expected_effort` among `alternatives` with a non-empty plan. With no such alternative, write "No work" for your…
   - No need or no snow: "**No work today** for your [50 m² driveway]".
   - `[50 m² driveway]` is a link-styled button. It turns into a form with a number input (min 5, max 2000, `inputmode="numeric"`, an `m²` suffix inside a DaisyUI `label.input input-sm`, with the sr-only label "Driveway size") and a "Done" button. Changing the value commits on `change`/submit, never on every keystroke, so each fetch is one change.
3. `More` (a collapse, closed by default and kept open across reloads like `detailsOpen` today) contains three tiles: "Snow now" (`current_snow_cm`), "New snow, 24 h" (`new_snow_next_24h_cm`), and "How sure" ("Very likely" ≥ 0.8, "Likely" ≥ 0.6, "Not sure yet"). Then the chart's "Show as a table" and "Times are local to the location."

Header and footer stay as they are. The page's skeleton is resized to: answer, a chart card about `h-80`, and the More bar.

### Chart (`PlanChart.svelte` + `chart.ts`)

Port the mockup's `Chart.svelte` with `tall days` and callouts, fed from the real data. Delete `DepthChart.svelte`.

- **Window**: 48 h from the first projected hour, or 30 h below 640 px (`<svelte:window bind:innerWidth>`), so the first hours are not squeezed on a phone.
- **"If you leave it"** (the dashed line) is `hourly_projection[].snow_depth_cm`, with `current_snow_cm` as the "now" point, as `depthChart` does today.
- **"Snow if you shovel"** (the solid line and the fill): the same depths, but after each `plan[i].at` it is `max(0, depth[h] − depth[at pass])`, dropping straight to 0 at the pass. That is what `withPlan` in `mockups/v2.ts` does. It is a drawing approximation, because the API has no with-plan projection. Put it in `chart.ts` with a doc comment saying so. A `plan_projection` field from the engine (`plan::path`) is a possible follow-up, not part of this issue.
- **Callouts** above the plot: one per pass, "Shovel 15:00" + "30 min" (`roughMinutes(expected_effort)`), with the word "Shovel" hidden below `sm`. A day other than today gets a prefix, e.g. "Fri 07:00", via `relativeClock`. `melt_by` in the window gets a green "Gone" + time. Use the anchor rule: left-align under 12 %, right-align over 88 %, centre otherwise.
- **Weather row**: "Snow" bars from `verdict.snowfall` spells (`from` → `until`, or the window's end) and "Rain" bars from runs of `rain_mm ≥ 0.1`. Colours as in the mockup: rain uses `bg-base-content/15`, not `bg-base-300`, which disappears in dark mode.
- **Day parts**: nights are local 18:00–06:00, shaded `bg-base-content/6`. Labels are "Today", "Tonight", "Tomorrow", "Night", then weekday short names. A label is hidden below `sm` when its part is under 6 h wide.
- **Notes**: at most one, "Freezes", at the first hour the leave-it projection's condition becomes `crust` or `ice` after being something else.
- **Now**: a dot and the label "Now 4 cm" at the left edge.
- **Axis**: `{max} cm` and 0 at the left (`niceMax(peak × 1.15)`). Times every 6 h, every 12 h on a phone at 48 h.
- **Legend**: "Snow if you shovel" and "If you leave it". With no plan it is only "Snow on the ground".
- Keep the a11y of today's chart: `role="img"` with a summary, the keyboard/hover slider readout (it reads the leave-it value: "If you leave it: 12 cm, wet snow · about 30 min to clear"), and the table (moved into More).
- The condition colour band and its legend go, and so do the `--condition-*` CSS variables in `app.css`. Keep `--step-action`, which the callouts use.
- `chart.ts` keeps being pure and unit-tested. New tests cover the with-plan line, the 30-hour window clipping, the day parts at a non-zero UTC offset, and the callout anchors.

### Copy (plain words, few per line)

`format.ts::headline`:

| verdict | title | second line |
|---|---|---|
| no_snow | Nothing to shovel | — |
| no_need | No need to shovel | — |
| skip_it_melts | Leave it, it melts | Gone by 20:00 tonight / by tomorrow 09:00 / by Sat 14:00 |
| shovel_now | Shovel now | Then again at 22:00 / tomorrow at 07:00 (2+ passes) |
| shovel_later | Shovel after 15:00 (`snow_stops`) / Shovel at 22:00 / Shovel tomorrow at 07:00 | — |
| shovel_twice | Shovel twice / Shovel 3 times | 13:00 and tomorrow 07:00 |

The "Wait until it stops" title goes, because the why now says when it stops.

New `web/src/lib/why.ts` with tests: one or two short sentences from the structured fields, falling back to the first sentence of `plainReason(v)`.

- no_snow: "No snow on the way."
- no_need: "Just {roughCm(peak)} of light snow. Sweep it if you like." (peak = the largest leave-it depth in 24 h, else `current_snow_cm`.)
- skip_it_melts: "Rain and mild air melt it." if any `rain_mm ≥ 0.1` before `melt_by`, else "Mild air melts it."
- shovel_*: "The snow stops at {clock}." when the first pass has `snow_stops`. Then, if the leave-it projection turns crust or ice after the first pass, "Then it freezes hard." ("Tonight it freezes hard." when that hour is 18–06 today). For 2+ passes: "Lots of snow until {day}. Two small jobs are easier than one big one." With no sentence from these rules, use the fallback.
- No "passes", "effort", "ratio", "ensemble", "SWE", "condition" or percentages anywhere on the page. A grep test in `why.test.ts` over the generated strings for all mock scenarios guards it.

### Delete

`web/src/routes/mockups/` (all of it), `Timeline.svelte`, `timeline.ts`, `timeline.test.ts`, `timeline.tester.test.ts` and `DepthChart.svelte`. `cleared()` / `clearedWhen()` stay in `format.ts`, because `Shoveled` uses them. Move any helper still needed from `timeline.ts` to `format.ts`.

### Mock API (`web/scripts/mock-api.mjs`)

Read `area_m2`: absent means 50; outside 5–2000 or non-numeric gives 400 `invalid_area`. Scale every `expected_effort` and `shovel_effort` as `15 + (e − 15) × area / 50` when e > 15, else unchanged. This roughly matches the model, and lets the page be checked without cargo.

## Out of scope

Accounts, area per place, a with-plan projection from the API, any engine change other than the area scale, and a new location picker.

## Acceptance

- `/` matches `/mockups/v2-a` (until it is deleted, compare against commit `f97a928`) at 375 px and 1280 px, in light and dark, for the verdicts no_need, shovel_later, shovel_twice and skip_it_melts.
- The size is 50 by default and survives a reload. Changing it refetches once, and the minutes change. A small vs a large driveway can show a different plan (the API test proves it, and the mock shows the minutes).
- No jargon on the page (the grep test).
- `cd api && cargo test && cargo clippy --all-targets -- -D warnings`, `npm test` in `api/`, and `cd web && npm run check && npm run lint && npm test && npm run build` all pass.

## Verify

1. `cd web && npm run mock-api` and `PUBLIC_API_BASE=http://localhost:8787 npm run dev`. Open `/` with each mock scenario at 375 and 1280, in light and dark. Set the size to 120, reload, and it is still 120. The request URLs carry `area_m2=120`. At 50 there is no `area_m2`.
2. With the real API (`cd api && npx wrangler dev`, where cargo exists): `curl 'localhost:8787/v1/verdict?lat=59.33&lon=18.07&area_m2=120'` → 200, with `plan[].expected_effort` larger than without it whenever there is a plan. `curl '…&area_m2=3'` → 400 `{"error":"invalid_area",…}`.

## Roles

Two Coders can work in parallel, since `api/` and `web/` do not touch: **Coder API** (Part 1) and **Coder Web** (Part 2, mock API included). Then a **Tester** for the end-to-end check at both widths and themes, and for the jargon and area-persistence checks.
