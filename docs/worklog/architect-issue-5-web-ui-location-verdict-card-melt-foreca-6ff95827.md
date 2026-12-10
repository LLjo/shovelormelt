# Issue #5: Web UI, location -> verdict card + melt forecast (spec)

The Coder implements this spec as written. Anything it does not settle: ask `5-issue-lead`, do not guess.

## Goal

One prerendered page at `/`. The user allows location or searches a city and sees at once **"Shovel now"** or **"Skip it — melts by tonight / Thursday"**, with the API's one-line reason, a confidence badge, three stats, and a 48 h snow-depth chart. It works on mobile first, has light and dark themes, is accessible, and has loading and error states. The copy is in English.

## What is there (verified on this branch)

- SvelteKit **3.5.2**, Svelte 5 (runes), Tailwind 4, DaisyUI 5, `adapter-cloudflare`. The config lives in `web/vite.config.ts`, not `svelte.config.js`.
- Import from `src/lib` as `#lib/<file>.ts`, with the extension.
- `web/tsconfig.json`: `strict` plus `noUncheckedIndexedAccess`. `arr[i]` is `T | undefined`, so handle it (no `!` to silence it).
- **SvelteKit 3 env is not SvelteKit 2.** `$env/static/public` and `$env/dynamic/public` no longer exist (an import is silently `undefined`). Variables are declared in `src/env.ts` with `defineEnvVars` and imported from `$app/env/public`. I prototyped the snippet below: `npm run build` and `npm run check` pass, and the value is inlined into the prerendered HTML (default without the var, overridden with `PUBLIC_API_BASE=... npm run build`).
- `web/.gitignore` ignores `.env` and `.env.*`, except `.env.example`.
- The API from #4 (`api/openapi.json` is the source of truth):
  - `GET /v1/verdict?lat&lon` → `Verdict`
  - `GET /v1/forecast?lat&lon` → `Forecast` with `hourly_projection` ("every forecast hour after now", often more than 48)
  - Errors are JSON `{error, message}`: 400 `invalid_coordinates`, 429 `rate_limited` (+`Retry-After`), 502 `upstream_unavailable|upstream_invalid`, 503 `forecast_stale` (+`Retry-After`).
  - CORS `*`, with `Access-Control-Expose-Headers: X-Cache, Retry-After`, so the browser **can** read `Retry-After`.
- Time formats: `generated_at` is UTC (`2026-12-10T12:00:00Z`). `melt_by` and `hourly_projection[].time` carry the location's offset (`2026-12-10T14:00:00+01:00`). Accept both `Z` and `±HH:MM` everywhere.
- Geocoding (checked live): `https://geocoding-api.open-meteo.com/v1/search?name=Stockholm&count=5&language=en&format=json` → `{results?: [{id, name, latitude, longitude, country?, country_code?, admin1?, timezone?, ...}], generationtime_ms}`. `results` is **absent** when nothing matches.
- In this sandbox the API cannot run under `wrangler dev` (no cargo or worker-build), and `api.shovelormelt.com` is not deployed yet (#6). Hence the mock API below.

## Design decisions (and what I rejected)

1. **The page is prerendered (`export const prerender = true`). Data is fetched in the browser.** Location comes from the browser (geolocation and localStorage), so server rendering has nothing to add. A static shell gives the best Lighthouse score. Rejected: SSR in the Worker (needs coordinates the server doesn't have) and `ssr = false` (blank first paint).
2. **`PUBLIC_API_BASE` is a static public env var with a production default** (`https://api.shovelormelt.com`). There are no committed `.env` files (they are gitignored on purpose), so CI builds with no env set. For local work run `PUBLIC_API_BASE=http://localhost:8787 npm run dev`, and document it in `web/.env.example`. Rejected: a `dev ? localhost : prod` default, which hides misconfiguration and makes `npm run dev` useless without a local API.
3. **The API types are hand-written in `api.ts` and kept honest by a test against `api/openapi.json`.** No codegen dependency, because the schema is 4 small objects. Responses are validated at runtime with type guards. There is no `any`, no `as` on response bodies, and every body is parsed as `unknown`.
4. **Verdict and forecast are fetched in parallel but rendered independently.** The verdict shows as soon as it lands. The chart shows a skeleton until the forecast arrives. If the forecast fails, only the chart card shows "Chart unavailable" and the verdict stays. A failed verdict is the page-level error.
5. **The chart is plain SVG with HTML labels.** The SVG draws only marks (`preserveAspectRatio="none"` + `vector-effect="non-scaling-stroke"`), so it stretches to any width without distorting text. The axis labels are HTML, so they stay at 12px on a 375px and a 1280px screen. No chart library. The geometry is a pure, tested `chart.ts`.
6. **The page never asks for location on load.** Lighthouse flags it, and so do users. A saved place loads immediately. Otherwise the page shows "Use my location" and the city search.
7. **Times are always shown in the location's local time,** from the offset in the API strings. The browser's time zone is never used. Intl with an IANA zone is rejected: the geolocation path has no zone, and the offset is already in the data.
8. **Theme.** DaisyUI `light` (default) and `dark` (`--prefersdark`). A toggle stores an explicit choice in localStorage. An inline script in `app.html` applies it before first paint, so there is no flash.
9. **A tiny Node mock API (`web/scripts/mock-api.mjs`, no deps) serves the OpenAPI shapes with scenarios.** It lets the Coder and Tester exercise every state (all 4 verdicts, 429, 502, 503, slow) without cargo, and it doubles as the Verify fallback.

## Files

All new unless marked. Svelte 5 runes only (`$state`, `$derived`, `$props`, `$effect`), not stores. Prettier style is tabs, single quotes, width 100: run `npm run format`.

### Config and shell
- `web/src/env.ts`:
  ```ts
  import { defineEnvVars } from '@sveltejs/kit/env';

  export const variables = defineEnvVars({
  	PUBLIC_API_BASE: {
  		public: true,
  		static: true,
  		description: 'Base URL of the Shovel or Melt API, without a trailing slash.',
  		schema: (value) => (value || 'https://api.shovelormelt.com').replace(/\/+$/, '')
  	}
  });
  ```
  Use it as `import { PUBLIC_API_BASE } from '$app/env/public';`. `dev`/`browser` come from `$app/env` if you need them.
- `web/.env.example`: `PUBLIC_API_BASE=http://localhost:8787` with a comment line. It is not loaded, it is documentation.
- `web/src/routes/+page.ts`: `export const prerender = true;`
- `web/src/app.html` (modify):
  - Remove `data-theme="light"` from `<html>`.
  - Add `<meta name="description" content="Should you shovel the snow, or will it melt on its own? A verdict for where you are.">` and `<meta name="theme-color" content="#ffffff">`.
  - Add an inline `<script>` before `%sveltekit.head%`: `try { const t = localStorage.getItem('shovelormelt:theme'); if (t === 'light' || t === 'dark') document.documentElement.dataset.theme = t; } catch {}`.
- `web/src/app.css` (modify): `@plugin 'daisyui' { themes: light --default, dark --prefersdark; }`.

### Library (pure TS, unit-tested, no DOM needed except the injected bits)
- `web/src/lib/api.ts`:
  - Types mirroring the schema: `VerdictKind = 'shovel' | 'melt_tonight' | 'melt_soon' | 'no_snow'`, `Verdict`, `ProjectedHour`, `Forecast`, `ErrorCode` (the 7 enum values).
  - Guards: `isVerdict(x: unknown): x is Verdict`, `isForecast(x: unknown): x is Forecast`. They check every required field, its type, finite numbers, the enum, and `melt_by` as string or null.
  - The result types:
    ```ts
    export type ApiFailure =
    	| { kind: 'http'; status: number; code: ErrorCode | 'unknown'; message: string; retryAfterSeconds: number | null }
    	| { kind: 'network'; message: string } // fetch threw, or the 10 s timeout fired
    	| { kind: 'invalid_response'; message: string } // 2xx whose body fails the guard, or non-JSON
    	| { kind: 'aborted' }; // the caller's signal; the UI ignores it
    export type ApiResult<T> = { ok: true; data: T } | { ok: false; error: ApiFailure };
    interface RequestOptions { fetch?: typeof fetch; signal?: AbortSignal; base?: string }
    export function getVerdict(lat: number, lon: number, opts?: RequestOptions): Promise<ApiResult<Verdict>>;
    export function getForecast(lat: number, lon: number, opts?: RequestOptions): Promise<ApiResult<Forecast>>;
    ```
  - URL: `${base ?? PUBLIC_API_BASE}/v1/verdict?lat=${lat.toFixed(2)}&lon=${lon.toFixed(2)}`. Rounding matches the API's cache key.
  - Timeout: 10 s, implemented with an internal AbortController linked to `opts.signal`. Telling apart "caller aborted" and "timed out" decides `aborted` versus `network`.
  - Non-2xx: parse the body as `{error, message}` when possible, otherwise `code: 'unknown'` and a generic message. `retryAfterSeconds` comes from `Retry-After` (an integer number of seconds, otherwise `null`).
  - `describeFailure(f: ApiFailure): { title: string; detail: string; retryAfterSeconds: number | null }` holds the copy:
    | failure | title | detail |
    |---|---|---|
    | 400 any | That location doesn't look right | Try searching for a city instead. |
    | 429 | Too many requests | Please wait a moment and try again. |
    | 502 / 503 / 5xx other | The weather service is having trouble | We couldn't get a forecast we trust. Try again in a few minutes. |
    | other 4xx / unknown | Something went wrong | Please try again. |
    | network | Can't reach Shovel or Melt | Check your connection and try again. |
    | invalid_response | The forecast came back garbled | Please try again in a few minutes. |
- `web/src/lib/geocode.ts`:
  - `export interface Place { name: string; latitude: number; longitude: number }`. Here `name` is a display label such as "Stockholm, Stockholm County, Sweden". It joins `name`, `admin1` and `country`, drops empty parts and consecutive duplicates.
  - `searchCities(query: string, opts?: { fetch?, signal? }): Promise<ApiResult<Place[]>>`. It trims the query and returns `ok: true, data: []` for an empty query without calling fetch. It uses `count=5&language=en&format=json`, treats missing `results` as `[]`, and skips results that fail a guard. It reuses `ApiFailure`.
- `web/src/lib/location.ts`:
  - `loadPlace(storage: Pick<Storage,'getItem'>): Place | null`: key `shovelormelt:place`, JSON, validated. Corrupt or invalid data gives `null`, never a throw.
  - `savePlace(storage: Pick<Storage,'setItem'>, place: Place): void`: it swallows quota or privacy errors.
  - `locate(geo: Geolocation | undefined): Promise<{ ok: true; place: Place } | { ok: false; reason: 'unsupported' | 'denied' | 'unavailable' | 'timeout' }>`. It calls `getCurrentPosition` with `{ enableHighAccuracy: false, timeout: 10000, maximumAge: 1800000 }`. The name is `Your location`, and coordinates are rounded to 2 decimals.
- `web/src/lib/format.ts` (pure):
  - `parseTime(iso: string): { utcMs: number; offsetMinutes: number } | null` accepts `Z` and `±HH:MM`.
  - `localParts(utcMs, offsetMinutes) → { y, m, d, weekday /*0-6*/, hh, mm }`: shift by the offset, then use the `getUTC*` getters.
  - `clock(iso)` → `"23:00"`. `dayClock(iso)` → `"Thu 23:00"`.
  - `headline(v: Verdict): { title: string; when: string | null }`:
    - `shovel` → `Shovel now`.
    - `no_snow` → `Nothing to shovel`.
    - `melt_tonight` → `Skip it — melts by tonight`.
    - `melt_soon` → `Skip it — melts by <day>`. `<day>` compares the local date of `melt_by` with the local date of `generated_at` (shifted by `melt_by`'s offset): 0 days gives `today`, 1 gives `tomorrow`, otherwise the full weekday (`Thursday`).
    - `when` = `dayClock(melt_by)` for both melt verdicts, else `null`.
    - Defensive: a melt verdict with a null or unparseable `melt_by` still gets its title (`melts soon`) with `when: null`.
  - `formatCm(n)`: 1 decimal, drop `.0` → `5 cm`, `0.4 cm`, `12.3 cm`.
  - `confidence(c)` → `{ label: 'High confidence' | 'Medium confidence' | 'Low confidence'; percent: number }`. The thresholds are ≥ 0.8 and ≥ 0.6.
- `web/src/lib/chart.ts` (pure):
  - `depthChart(hours: ProjectedHour[], meltBy: string | null)` → `null` if fewer than 2 hours, otherwise:
    - `area` and `line` are SVG path `d` strings in a 0..100 × 0..100 box, with y flipped.
    - `max` is the nice y max in cm: the smallest of 2, 5, 10, 20, 50, 100, 200 that is ≥ the peak.
    - `thresholdY` is the y of 1 cm.
    - `meltX` is the x of the first hour ≥ `melt_by`, or null if outside the window.
    - `ticks: { x: number; label: string; primary: boolean }[]` at hour indices 0, 12, 24, 36 and the last. The first label is `Now`, the rest use `dayClock`. `primary` marks 0, 24 and the last, the ones shown on mobile.
    - `summary` is for `aria-label`, e.g. `Snow depth over the next 48 hours: from 5 cm to 0 cm, below 1 cm from Thu 23:00.` (the last clause only if `meltX`).
  - Only the first 48 hours are used.

### Components (`web/src/lib/components/`)
- `ThemeToggle.svelte`: `btn btn-ghost btn-circle` with inline sun and moon SVGs (`aria-hidden`). Its `aria-label` is "Switch to dark theme" or "Switch to light theme". The initial state comes from `document.documentElement.dataset.theme`, else `matchMedia('(prefers-color-scheme: dark)')`. On click it sets `dataset.theme` and localStorage `shovelormelt:theme`.
- `LocationPicker.svelte`: props `{ place: Place | null; busy: boolean; onpick: (p: Place) => void }`.
  - A "Use my location" `btn btn-primary` calls `locate()`. On `denied` it shows an inline `alert alert-warning`, "Location access is off. Search for a city instead.", and focuses the search input. `unavailable`/`timeout`/`unsupported` get similar copy.
  - A `<form role="search">` with a labelled `input input-bordered` (`<label>` visible: "Or search for a city") and a `btn` "Search". On submit it calls `searchCities` and lists up to 5 results as full-width `btn btn-ghost justify-start` buttons in a `<ul>`. "No places found for "X"." shows when empty, and the search errors use `describeFailure`. Picking a place calls `onpick`, clears the list and keeps focus sane (focus is not lost to `body`).
  - When a place is set, it collapses to a row: `<place name>` + `btn btn-sm btn-ghost` "Change", which expands the picker again.
- `VerdictCard.svelte`: props `{ verdict: Verdict }`.
  - A DaisyUI `card` coloured by verdict. These are literal class strings in a `Record<VerdictKind, string>` so Tailwind sees them: `shovel: 'bg-warning text-warning-content'`, `melt_tonight: 'bg-success text-success-content'`, `melt_soon: 'bg-info text-info-content'`, `no_snow: 'bg-base-300 text-base-content'`.
  - Content: the `h2` title (`text-4xl sm:text-5xl font-black`), `when` as "Below 1 cm by Thu 23:00" (melt only), the `reason`, and a `badge badge-outline` with "High confidence · 93%".
  - Under the card, a `stats stats-vertical sm:stats-horizontal w-full bg-base-100 shadow` with "On the ground" `formatCm(current_snow_cm)`, "New snow, next 24 h" `formatCm(new_snow_next_24h_cm)`, and "Melts below 1 cm" `dayClock(melt_by)` or `—`.
  - The small print is "Times are local to the location."
- `DepthChart.svelte`: props `{ forecast: Forecast | null; meltBy: string | null; state: 'loading' | 'ready' | 'error' }`.
  - A `card bg-base-100 shadow` titled "Snow depth, next 48 h".
  - It contains a `<figure>` with an SVG `role="img"` `aria-label={summary}` `viewBox="0 0 100 100" preserveAspectRatio="none" class="h-40 sm:h-56 w-full"`. The area uses `fill="currentColor" fill-opacity="0.15"` and the line `stroke="currentColor"` `stroke-width="2" vector-effect="non-scaling-stroke"`, both in `text-primary`. The 1 cm line is dashed, `text-base-content/50`. The melt marker is a vertical dashed line in `text-success`.
  - HTML labels: y labels `{max} cm` at top-left, `0` at bottom-left, `1 cm` beside the threshold (absolutely positioned by %). The x ticks are a row below, with non-primary ticks `hidden sm:block`.
  - States: `skeleton h-40 sm:h-56` while loading. "Chart unavailable right now." on error or when `depthChart` returns null.

### Page
- `web/src/routes/+page.svelte` (rewrite), states: `place: Place | null`, `verdict: {status:'idle'|'loading'|'ready'|'error', data?, failure?}`, `forecast: same`, plus `retryAt` for the countdown.
  - On mount: `loadPlace(localStorage)`. If there is a place, load it.
  - `load(place)` saves the place, aborts the previous AbortController, and fires `getVerdict` and `getForecast` in parallel, updating each state when its own promise settles. It ignores `aborted`.
  - Error panel: `alert alert-error` with an explicit `role="alert"`, with `describeFailure`'s title and detail and a "Try again" button. With `retryAfterSeconds` the button is disabled and reads "Try again in 42 s" (1 s interval, cleared on unmount and on success).
  - Live region: a `<div aria-live="polite" aria-atomic="true">` that **exists in the prerendered HTML** and wraps the verdict title text, plus a visually hidden "Checking the forecast…" while loading. Put only the short headline in it, not the whole card.
  - Loading: a `skeleton` block the same height as the verdict card, and the `loading loading-spinner` inside the button that triggered it.
  - The results region has `min-h-[24rem]`, so the footer does not jump between idle, loading and ready (CLS).
- `web/src/routes/+layout.svelte` (modify): `<svelte:head><title>` stays on the page. No other change needed.

### Mock API and docs
- `web/scripts/mock-api.mjs`: Node `http`, no deps.
  - `PORT` (default 8787) and `MOCK_SCENARIO` (default `melt_tonight`; also `melt_soon`, `shovel`, `no_snow`, `rate_limited`, `upstream_invalid`, `forecast_stale`, `slow` = melt_tonight after 3 s).
  - It serves `/v1/verdict` and `/v1/forecast` in the exact OpenAPI shapes. The times are generated from now with a `+01:00` offset: 72 hourly points with a depth curve that fits the scenario, e.g. 5 cm falling below 1 cm in about 8 h for `melt_tonight`, below 1 cm in about 36 h for `melt_soon`, flat 12 cm for `shovel`, all 0 for `no_snow`.
  - Errors send the JSON error body plus `Retry-After: 60` for 429 and 503.
  - Every response has `Access-Control-Allow-Origin: *` and `Access-Control-Expose-Headers: X-Cache, Retry-After`, and it answers OPTIONS.
  - Add `"mock-api": "node scripts/mock-api.mjs"` to `web/package.json` scripts.
- `README.md` (modify, "Run the web app"): `PUBLIC_API_BASE` (default prod), `PUBLIC_API_BASE=http://localhost:8787 npm run dev` against `wrangler dev`, and `npm run mock-api` with `MOCK_SCENARIO`.
- Footer links (in `+page.svelte`):
  - "API docs" → `${PUBLIC_API_BASE}/docs`
  - "Home Assistant guide" → `https://github.com/LLjo/shovelormelt/blob/main/docs/home-assistant.md`
  - "Weather data by Open-Meteo.com" → `https://open-meteo.com/` (its CC BY 4.0 licence requires attribution)

### Tests (vitest, `web/src/lib/*.test.ts`, node env, inject fakes, no new deps)
- `api.test.ts`:
  - Guards accept the OpenAPI examples and reject a missing field, a wrong enum, a NaN or string number, and a `melt_by` that is a number.
  - A fake fetch drives 200, 400, 429 with `Retry-After: 42` (→ 42), 502, 503, non-JSON 500, a thrown fetch (→ network), the caller abort (→ aborted), and a 200 with a bad body (→ invalid_response).
  - `describeFailure` covers every row of the table.
  - **Sync test:** read `../../../api/openapi.json` via `fs` + `import.meta.url`. Assert that `Verdict.required`, `ProjectedHour.required`, the verdict enum and the error enum equal the key lists or unions exported from `api.ts` (export `VERDICT_KEYS`, `VERDICT_KINDS`, `ERROR_CODES` and similar as `const` arrays the guards use).
- `geocode.test.ts`: the URL and params, empty query → no fetch, missing `results` → `[]`, label joining and dedupe, bad entries skipped.
- `location.test.ts`: load/save roundtrip with a fake storage, corrupt JSON → null, a storage that throws, and `locate` mapping error codes 1/2/3 and undefined geolocation.
- `format.test.ts`:
  - `parseTime` with `Z`, `+01:00`, `-05:00` and garbage.
  - `headline` for all 4 verdicts. `melt_soon` gives tomorrow, a weekday, and "today" across a date line. `generated_at` is UTC but the location is +01:00, so 23:30Z is already the next local day.
  - `formatCm`, and the `confidence` thresholds.
- `chart.test.ts`: fewer than 2 points → null, 72 points cut to 48, the nice max choice, `thresholdY`, `meltX` inside and outside the window, tick labels and primary flags, and the summary text.

## Mockup

375 px (single column, `mx-auto max-w-2xl px-4 py-6`, `space-y-4`):

```
+-----------------------------------+
| Shovel or Melt              [moon] |  navbar: h1 text-2xl font-bold, ThemeToggle
| Should you shovel, or will it     |  text-base-content/80, text-sm
| melt on its own?                  |
+-----------------------------------+
| Stockholm, Stockholm County,  Change|  (collapsed picker when a place is set)
+-----------------------------------+
| ################################# |  VerdictCard, bg-success (melt_tonight)
| #  Skip it — melts by tonight   # |  h2, inside aria-live
| #  Below 1 cm by Thu 23:00      # |  text-lg font-semibold
| #  5 cm on the ground. Temps up # |  reason, text-base
| #  to +5 °C and 8 mm of rain... # |
| #  ( High confidence · 93% )    # |  badge badge-outline
| ################################# |
| On the ground          5 cm       |  stats-vertical on mobile
| New snow, next 24 h    0 cm       |
| Melts below 1 cm       Thu 23:00  |
| Times are local to the location.  |  text-xs
+-----------------------------------+
| Snow depth, next 48 h             |  DepthChart card
| 5 cm |\                           |
|      | \__                        |
| 1 cm |- - -\- - - - - - - - - - - |  dashed threshold
|    0 |      |\___________________ |  dashed melt marker
|  Now        Fri 17:00    Sat 16:00|  primary ticks only
+-----------------------------------+
| API docs · Home Assistant guide · |  footer footer-center text-sm
| Weather data by Open-Meteo.com    |
+-----------------------------------+
```

Idle state (no saved place), in place of the card and chart:

```
| Find out if your snow will melt   |  card bg-base-100
| before you need to shovel.        |
| [  Use my location  ]  (primary)  |
| Or search for a city              |  <label>
| [ Stockholm____________ ][Search] |  join
|  > Stockholm, Stockholm County, Sweden   |  result buttons
|  > Stockholm, Maine, United States       |
```

1280 px: the same column, centred, `max-w-2xl`. The stats become horizontal (`sm:stats-horizontal`), all 5 ticks show, and the chart is `h-56`. The page background is `bg-base-200`, and the cards are `bg-base-100 shadow`. Error state: `alert alert-error` in the card's slot: title bold, detail, and the `Try again` / `Try again in 42 s` button on the right (stacked on mobile).

## Out of scope

- Accounts, notifications and i18n (issue).
- Reverse geocoding (Open-Meteo has none, so GPS shows "Your location").
- Deep links (`?lat=&lon=`), auto-refresh, a service worker or PWA.
- Any change to `api/`.
- Deploying the web app (#6).
- OpenAPI codegen.

## Acceptance

1. With a saved place, or after "Use my location" is granted, the verdict card renders in under 2 s against a warm API cache (mock API: about 100 ms). Location denied → the warning shows, focus moves to the search, and "Stockholm" → pick → the verdict renders.
2. The place persists across reloads (localStorage), and so does the theme, with no flash.
3. Every verdict kind renders with its colour and headline. `melt_soon` says tomorrow or a weekday. The chart shows 48 h, the 1 cm line and the melt marker.
4. 400 / 429 (countdown from `Retry-After`) / 502 / 503 / network each show their copy. A failing forecast leaves the verdict visible with "Chart unavailable right now."
5. `npm run lint`, `npm run check` (0 errors, 0 warnings), `npm test` and `npm run build` pass in `web/`. There is no `any`, no `@ts-ignore`, and no non-null `!` on indexed access.
6. Lighthouse mobile on the built preview: Performance ≥ 90, Accessibility ≥ 95, on both the idle page and a page with a verdict.
7. It looks right at 375 px and 1280 px: no horizontal scroll, no clipped text, readable chart labels.

## Verify

1. `cd web && npm ci && npm run lint && npm run check && npm test && npm run build`. All pass.
2. Mock path (works in the sandbox):
   - Run `MOCK_SCENARIO=melt_tonight PORT=<free> npm run mock-api` and `PUBLIC_API_BASE=http://localhost:<port> npm run dev`, both via `barista_serve`.
   - Open `/`, search "Stockholm" (live Open-Meteo geocoding), and pick the first result. The verdict card and chart render.
   - Screenshot at 375×812 and 1280×800.
   - Reload: the place loads without a prompt.
   - Toggle dark and reload: dark sticks.
   - Restart the mock with `melt_soon`, `shovel`, `no_snow`, `rate_limited`, `upstream_invalid` and `forecast_stale`, and screenshot each state at 375.
3. Real API path (where cargo/worker-build exist, e.g. the human's machine): `cd api && npx wrangler dev`, then `cd web && PUBLIC_API_BASE=http://localhost:8787 npm run dev`, and repeat the Stockholm step.
4. Lighthouse: run `npm run build && npm run preview` (via `barista_serve`), then `lighthouse_audit` mobile on `/`, both fresh and with a saved place pointing at the mock. Record the scores.

## Risks / unsure

- The exact DaisyUI 5 colours for `warning` and `info` versus their `-content` in dark mode: confirm the contrast with Lighthouse. If a pair fails, switch that verdict to `bg-*-content`-safe classes and note it.
- `defineEnvVars` is new in SvelteKit 3. The snippet above is verified to build and check. If `npm run check` complains about the `schema` return type, keep the function form and return `string`.
