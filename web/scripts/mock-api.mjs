// A dependency-free mock of the Shovel or Melt API (`api/openapi.json`) for local work on the web app.
//
//   MOCK_SCENARIO=wet_then_freeze PORT=8787 npm run mock-api
//
// The answers are the real engine's, for the fixture forecasts in `api/src/engine/scenarios.rs`,
// moved to today: "now" is 18:00 local, whatever the time, so the clock times in each `reason`
// still match. After changing the engine, regenerate them with:
//
//   cd api && cargo test -- --ignored write_web_mock
//
// Scenarios: wet_then_freeze, powder_then_mild, melts, slush_then_snow, snow_until_afternoon
// (default), heavy_snowfall, light_powder, steady_freeze, no_snow. By verdict: no_need
// (light_powder), skip_it_melts (melts), shovel_now (steady_freeze), shovel_later
// (snow_until_afternoon), shovel_twice (heavy_snowfall), no_snow. "Wait until it stops" is
// wet_then_freeze. `GET /mock?scenario=melts` switches the scenario while it runs.
// `shoveled_at` is validated like the API does (now, or RFC 3339 within the last 72 h); the answer
// is then the scenario with the snow cleared at 18:00, whatever time was given, and echoes 18:00.
// Errors: rate_limited, upstream_invalid, forecast_stale, daily_capacity (the daily cap of weather
// service calls, until 00:00 UTC), slow (the default after 3 s), forecast_error (verdict OK,
// forecast 502).
// `area_m2` (5-2000, default 50) scales every effort the way the engine roughly does: the first
// 15 minutes of a pass are setup, the rest is work that grows with the area.

import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';

const PORT = Number(process.env.PORT ?? 8787);
let SCENARIO = process.env.MOCK_SCENARIO ?? 'snow_until_afternoon';
const OFFSET_MINUTES = 60; // The fixtures are at +01:00, like Stockholm in winter.

const DAY_MS = 86_400_000;
const pad = (n) => String(n).padStart(2, '0');

const SNAPSHOT = JSON.parse(
	readFileSync(new URL('./mock-scenarios.json', import.meta.url), 'utf8')
);
const BY_VERDICT = {
	no_need: 'light_powder',
	skip_it_melts: 'melts',
	shovel_now: 'steady_freeze',
	shovel_later: 'snow_until_afternoon',
	shovel_twice: 'heavy_snowfall'
};
const DEFAULT = 'snow_until_afternoon';

const ERRORS = {
	rate_limited: [429, 'rate_limited', 'Too many requests. Try again in a minute.'],
	upstream_invalid: [502, 'upstream_invalid', 'The weather service sent data we cannot use.'],
	forecast_stale: [503, 'forecast_stale', 'The weather service has no forecast after now.'],
	daily_capacity: [
		503,
		'daily_capacity',
		"Today's budget of weather service calls is used up; try again after 00:00 UTC."
	]
};

/** Seconds until the next 00:00 UTC, like the API's `Retry-After` for `daily_capacity`. */
function untilUtcMidnight() {
	const now = new Date();
	const midnight = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + 1);
	return Math.ceil((midnight - now.getTime()) / 1000);
}

/** RFC 3339 with the mock's +01:00 offset. */
function local(ms) {
	const t = new Date(ms + OFFSET_MINUTES * 60_000);
	return (
		`${t.getUTCFullYear()}-${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}` +
		`T${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}:00+01:00`
	);
}

const TIME_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?(Z|[+-]\d{2}:\d{2})$/;

/** `value` with every timestamp in it moved by `ms`. */
function shift(value, ms) {
	if (Array.isArray(value)) return value.map((v) => shift(v, ms));
	if (value !== null && typeof value === 'object') {
		return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, shift(v, ms)]));
	}
	if (typeof value === 'string' && TIME_RE.test(value)) {
		const t = Date.parse(value) + ms;
		return value.endsWith('Z') ? new Date(t).toISOString().replace(/\.\d{3}Z$/, 'Z') : local(t);
	}
	return value;
}

/** The snapshot for `name`, moved by whole days to today, at `lat`/`lon`; cleared with `shoveled`. */
function build(name, lat, lon, shoveled) {
	const scenario = SNAPSHOT.scenarios[name];
	const { verdict, forecast } = shoveled ? scenario.shoveled : scenario;
	const day = (ms) => Math.floor((ms + OFFSET_MINUTES * 60_000) / DAY_MS);
	const ms = (day(Date.now()) - day(Date.parse(SNAPSHOT.generated_at))) * DAY_MS;
	// With `shoveled`, the answer and its `shoveled_at` echo are the snapshot's: cleared at 18:00.
	const at = { latitude: lat, longitude: lon };
	return { verdict: { ...shift(verdict, ms), ...at }, forecast: { ...shift(forecast, ms), ...at } };
}

/** `shoveled_at` as the API reads it: UTC milliseconds, null when absent, or an error message. */
function shoveledAt(value) {
	if (value === null || value.trim() === '') return { ms: null };
	const now = Date.now();
	const raw = value.trim();
	const rfc3339 = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/i;
	const ms = raw.toLowerCase() === 'now' ? now : rfc3339.test(raw) ? Date.parse(raw) : NaN;
	if (!Number.isFinite(ms)) {
		return { error: `shoveled_at must be now or an RFC 3339 time with an offset; got "${raw}"` };
	}
	if (ms < now - 72 * 3_600_000) return { error: 'shoveled_at must be within the last 72 hours' };
	if (ms > now + 5 * 60_000) return { error: 'shoveled_at is in the future' };
	return { ms: Math.floor(Math.min(ms, now) / 1000) * 1000 };
}

/** `area_m2` as the API reads it: a whole m² from 5 to 2000, 50 when absent or empty. */
function areaM2(value) {
	if (value === null || value.trim() === '') return { m2: 50 };
	const n = Number(value);
	if (!Number.isFinite(n)) return { error: 'area_m2 must be a number' };
	const m2 = Math.round(n);
	if (m2 < 5 || m2 > 2000) return { error: 'area_m2 must be between 5 and 2000' };
	return { m2 };
}

/** Minutes for a driveway of `m2`: the setup of a pass stays, the work scales. */
function scaleEffort(minutes, m2) {
	return minutes > 15 ? Math.round((15 + ((minutes - 15) * m2) / 50) * 100) / 100 : minutes;
}

/** `value` with every effort scaled; passes and alternatives in a verdict, hours in a forecast. */
function scaleEfforts(value, m2) {
	if (Array.isArray(value)) return value.map((v) => scaleEfforts(v, m2));
	if (value === null || typeof value !== 'object') return value;
	return Object.fromEntries(
		Object.entries(value).map(([k, v]) =>
			(k === 'expected_effort' || k === 'shovel_effort') && typeof v === 'number'
				? [k, scaleEffort(v, m2)]
				: [k, scaleEfforts(v, m2)]
		)
	);
}

const CORS = {
	'Access-Control-Allow-Origin': '*',
	'Access-Control-Allow-Methods': 'GET, OPTIONS',
	'Access-Control-Allow-Headers': '*',
	'Access-Control-Expose-Headers': 'X-Cache, Retry-After'
};

function send(res, status, body, extra = {}) {
	res.writeHead(status, { 'Content-Type': 'application/json', ...CORS, ...extra });
	res.end(JSON.stringify(body));
}

function coord(value, limit) {
	if (value === null || value.trim() === '') return null;
	const n = Number(value);
	return Number.isFinite(n) && Math.abs(n) <= limit ? Math.round(n * 100) / 100 : null;
}

const server = createServer(async (req, res) => {
	const url = new URL(req.url ?? '/', 'http://localhost');
	if (req.method === 'OPTIONS') {
		res.writeHead(204, CORS);
		res.end();
		return;
	}
	if (url.pathname === '/health') return send(res, 200, { ok: true });
	// Switches the scenario without a restart: `/mock?scenario=melts`.
	if (url.pathname === '/mock') {
		SCENARIO = url.searchParams.get('scenario') || SCENARIO;
		return send(res, 200, { scenario: SCENARIO });
	}
	if (url.pathname === '/docs') {
		res.writeHead(200, { 'Content-Type': 'text/plain', ...CORS });
		res.end('Mock API: see api/openapi.json for the real docs.');
		return;
	}
	if (url.pathname !== '/v1/verdict' && url.pathname !== '/v1/forecast') {
		return send(res, 404, { error: 'not_found', message: 'No such route.' });
	}

	const lat = coord(url.searchParams.get('lat'), 90);
	const lon = coord(url.searchParams.get('lon'), 180);
	if (lat === null || lon === null) {
		return send(res, 400, {
			error: 'invalid_coordinates',
			message: 'lat and lon must be numbers in range'
		});
	}

	const shoveled = shoveledAt(url.searchParams.get('shoveled_at'));
	if (shoveled.error) {
		return send(res, 400, { error: 'invalid_shoveled_at', message: shoveled.error });
	}

	const area = areaM2(url.searchParams.get('area_m2'));
	if (area.error) return send(res, 400, { error: 'invalid_area', message: area.error });

	const error = ERRORS[SCENARIO];
	if (error) {
		const [status, code, message] = error;
		const retryAfter = code === 'daily_capacity' ? untilUtcMidnight() : 60;
		const extra = status === 429 || status === 503 ? { 'Retry-After': String(retryAfter) } : {};
		return send(res, status, { error: code, message }, extra);
	}
	if (SCENARIO === 'forecast_error' && url.pathname === '/v1/forecast') {
		return send(res, 502, {
			error: 'upstream_unavailable',
			message: 'The weather service could not be reached.'
		});
	}
	if (SCENARIO === 'slow') await new Promise((r) => setTimeout(r, 3000));

	const name = BY_VERDICT[SCENARIO] ?? (SNAPSHOT.scenarios[SCENARIO] ? SCENARIO : DEFAULT);
	const data = build(name, lat, lon, shoveled.ms);
	const body = url.pathname === '/v1/verdict' ? data.verdict : data.forecast;
	send(res, 200, scaleEfforts(body, area.m2), { 'X-Cache': 'MISS' });
});

server.listen(PORT, () => {
	console.log(`Mock API (${SCENARIO}) on http://localhost:${PORT}`);
});
