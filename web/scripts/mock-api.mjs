// A dependency-free mock of the Shovel or Melt API (`api/openapi.json`) for local work on the web app.
//
//   MOCK_SCENARIO=melt_soon PORT=8787 npm run mock-api
//
// Scenarios: melt_tonight (default), melt_soon, shovel, no_snow, rate_limited, upstream_invalid,
// forecast_stale, slow (melt_tonight after 3 s), forecast_error (verdict OK, forecast 502).

import { createServer } from 'node:http';

const PORT = Number(process.env.PORT ?? 8787);
const SCENARIO = process.env.MOCK_SCENARIO ?? 'melt_tonight';
const OFFSET_MINUTES = 60; // Times carry +01:00, like Stockholm in winter.

const HOUR_MS = 3_600_000;
const pad = (n) => String(n).padStart(2, '0');

/** RFC 3339 with the mock's +01:00 offset. */
function local(ms) {
	const t = new Date(ms + OFFSET_MINUTES * 60_000);
	return (
		`${t.getUTCFullYear()}-${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}` +
		`T${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}:00+01:00`
	);
}

/** Snow depth in cm at hour `h` (1-based) for each verdict scenario. */
const DEPTH = {
	melt_tonight: (h) => Math.max(0, 5 - h * 0.55),
	melt_soon: (h) => Math.max(0, 6 - h * 0.15),
	shovel: () => 12,
	no_snow: () => 0
};

const ERRORS = {
	rate_limited: [429, 'rate_limited', 'Too many requests. Try again in a minute.'],
	upstream_invalid: [502, 'upstream_invalid', 'The weather service sent data we cannot use.'],
	forecast_stale: [503, 'forecast_stale', 'The weather service has no forecast after now.']
};

function round(n) {
	return Math.round(n * 10) / 10;
}

function build(kind, lat, lon) {
	const nowMs = Date.now();
	const hourStart = Math.floor(nowMs / HOUR_MS) * HOUR_MS;
	const depth = DEPTH[kind];
	const hourly_projection = [];
	for (let h = 1; h <= 72; h++) {
		const d = round(depth(h));
		const prev = round(depth(h - 1));
		hourly_projection.push({
			time: local(hourStart + h * HOUR_MS),
			temperature_c: kind === 'shovel' ? -6 : kind === 'no_snow' ? 2 : 4,
			snowfall_cm: kind === 'shovel' && h < 12 ? 0.5 : 0,
			rain_mm: kind.startsWith('melt') ? 0.4 : 0,
			melt_cm: round(Math.max(0, prev - d)),
			snow_depth_cm: d
		});
	}
	let melt_by = null;
	if (kind.startsWith('melt')) {
		const i = hourly_projection.findIndex((p) => p.snow_depth_cm < 1);
		melt_by = i >= 0 ? hourly_projection[i].time : null;
	}
	const current = round(depth(0));
	const reasons = {
		melt_tonight: `${current} cm on the ground. Temperatures up to +4 °C and steady rain should melt it below 1 cm by tonight.`,
		melt_soon: `${current} cm on the ground. Mild days should melt it below 1 cm within two days.`,
		shovel: `${current} cm on the ground and more on the way. Temperatures stay below freezing for the next 48 hours.`,
		no_snow: 'Less than 1 cm on the ground, and none is forecast for the next 48 hours.'
	};
	const generated_at = new Date(nowMs).toISOString().replace(/\.\d{3}Z$/, 'Z');
	const verdict = {
		latitude: lat,
		longitude: lon,
		generated_at,
		verdict: kind,
		melt_by,
		confidence: { melt_tonight: 0.93, melt_soon: 0.7, shovel: 0.88, no_snow: 0.55 }[kind],
		current_snow_cm: current,
		new_snow_next_24h_cm: kind === 'shovel' ? 5.5 : 0,
		reason: reasons[kind]
	};
	return { verdict, forecast: { latitude: lat, longitude: lon, generated_at, hourly_projection } };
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

	const error = ERRORS[SCENARIO];
	if (error) {
		const [status, code, message] = error;
		const extra = status === 429 || status === 503 ? { 'Retry-After': '60' } : {};
		return send(res, status, { error: code, message }, extra);
	}
	if (SCENARIO === 'forecast_error' && url.pathname === '/v1/forecast') {
		return send(res, 502, {
			error: 'upstream_unavailable',
			message: 'The weather service could not be reached.'
		});
	}
	if (SCENARIO === 'slow') await new Promise((r) => setTimeout(r, 3000));

	const kind = DEPTH[SCENARIO] ? SCENARIO : 'melt_tonight';
	const data = build(kind, lat, lon);
	send(res, 200, url.pathname === '/v1/verdict' ? data.verdict : data.forecast, {
		'X-Cache': 'MISS'
	});
});

server.listen(PORT, () => {
	console.log(`Mock API (${SCENARIO}) on http://localhost:${PORT}`);
});
