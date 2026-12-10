# Epic #11: verdict quality + clarity

Two issues, run as agent teams and landed on `epic/verdict-quality-clarity-smarter-leave-it-9b2ea4`.

## #12 Planner: "leave it" always an option, a sensible not-worth-it level, wait for snowfall to end

- "Leave it" is always a candidate plan. It wins a near-tie (within 10%) only when what it leaves
  never needs a pass in the forecast as is. Light powder (about 3 cm, ice counts up to 3x) gets the
  new `no_need` verdict: "a broom will do".
- A pass while snow is still falling must save 20% (or a pass's overhead) over waiting for it to
  stop. Flurries (under a trace still to fall) hold a pass off only when waiting costs about the same.
- The ensemble members are weighted by how likely they are. Alternatives with about the plan's
  effort are hidden.
- Two review rounds: a flurries gate that held deep snow for 30 h; monotonicity bounds loosened to
  pass; one warm member forcing a pass on 2 cm of powder.
- Accepted deviations: one named temperature-monotonicity exception (seed 30264, slush refreezes
  into ice); with more snow, the chosen plan's cost can drop by up to 37% (reported, not tested);
  light snow is left even when an outlier member would glaze it (docs/engine.md, Known limits).

## #13 UI: three mockups, the human picked B (timeline), then built

- Mockups A/B/C (ea1e6fe) were shown to the human, who picked B.
- The engine and API gained snowfall spells, using the planner's stop rule (158a9fc). The page is
  the answer, one "why" and timeline steps built from the verdict's spells, plan, melt time and
  hourly projection, with the rest behind Details (60a7bb1). `/mockups` is deleted.
- One round (e1be00c): AA contrast for the action step in dark mode, one "Now", the stop step says
  both what fell and how deep it lies, and one clearing time.

## Verified

- `cargo test` 126 + 17, fmt and clippy clean; api `npm test` 9/9; web `npm run check`, 158 vitest,
  lint. The page was driven for every verdict kind at 320/375/1280, light and dark.
- Live `/v1/verdict` for Bollnäs (61.35, 16.39) under `wrangler dev`: `shovel_later`, one pass
  after the snow stops.

## Open

- The "shovel twice" mock scenario now gives 3 passes ("Shovel 3 times"); this is engine output.
- Confidence can serialise as `-0`.
- `api/test/tester-contract.test.mjs` (outside `npm test`) fails 2 of 4 on #4's 20/min rate limit.
- Running web `npm test`/`check` with another `PUBLIC_API_BASE` rewrites the shared `.svelte-kit`
  env and re-points running dev servers.
- Release order: the web treats a verdict without snowfall spells as having none, so it is safe to
  ship the web before the API.
