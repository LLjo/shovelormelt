// End to end under `wrangler dev`, with a mock Open-Meteo serving the Stockholm fixture.
// Covers what only the Workers runtime does: the Cache API, the rate limit binding, CORS.
// Needs worker-build on PATH (wrangler runs it). Run with `npm test`.

import { spawn } from 'node:child_process';
import { readFileSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';

const fixture = JSON.parse(
	readFileSync(new URL('../fixtures/open-meteo-stockholm.json', import.meta.url), 'utf8')
);

/** The fixture, moved so that it starts at 00:00 local `daysAgo` days ago. */
function shiftedFixture(daysAgo) {
	const offsetMs = fixture.utc_offset_seconds * 1000;
	const local = new Date(Date.now() + offsetMs);
	const start = Date.UTC(local.getUTCFullYear(), local.getUTCMonth(), local.getUTCDate() - daysAgo);
	const time = fixture.hourly.time.map((_, i) =>
		new Date(start + i * 3600_000).toISOString().slice(0, 16)
	);
	return { ...fixture, hourly: { ...fixture.hourly, time } };
}

function listen(server) {
	return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server.address().port)));
}

/** A port that was free a moment ago. */
async function freePort() {
	const server = createServer();
	const port = await listen(server);
	await new Promise((resolve) => server.close(resolve));
	return port;
}

/** What the mock Open-Meteo answers. */
const answers = {
	// Like a live response: from yesterday 00:00 local.
	good: () => [200, JSON.stringify(shiftedFixture(1))],
	// Ended a week ago.
	stale: () => [200, JSON.stringify(shiftedFixture(10))],
	garbage: () => [200, '<html>'],
	down: () => [500, 'oops']
};
let answer = 'good';
let upstream;
let upstreamCalls = [];
let wrangler;
let base;
let persistDir;
let output = '';

before(async () => {
	upstream = createServer((req, res) => {
		upstreamCalls.push(req.url);
		const [status, body] = answers[answer]();
		res.writeHead(status, { 'content-type': 'application/json' });
		res.end(body);
	});
	const upstreamPort = await listen(upstream);
	const port = await freePort();
	const inspectorPort = await freePort();
	persistDir = mkdtempSync(join(tmpdir(), 'shovelormelt-e2e-'));
	wrangler = spawn(
		'npx',
		[
			'wrangler',
			'dev',
			'--ip',
			'127.0.0.1',
			'--port',
			String(port),
			'--inspector-port',
			String(inspectorPort),
			'--persist-to',
			persistDir,
			'--show-interactive-dev-session=false',
			'--var',
			`OPEN_METEO_URL:http://127.0.0.1:${upstreamPort}/v1/forecast`
		],
		{ cwd: new URL('..', import.meta.url), stdio: ['ignore', 'pipe', 'pipe'], detached: true }
	);
	wrangler.stdout.on('data', (d) => (output += d));
	wrangler.stderr.on('data', (d) => (output += d));
	base = `http://127.0.0.1:${port}`;

	const deadline = Date.now() + 240_000;
	for (;;) {
		try {
			if ((await fetch(`${base}/health`)).ok) break;
		} catch {
			// not up yet
		}
		if (wrangler.exitCode !== null || Date.now() > deadline) {
			throw new Error(`wrangler dev did not start:\n${output}`);
		}
		await new Promise((resolve) => setTimeout(resolve, 500));
	}
});

after(() => {
	if (wrangler && wrangler.exitCode === null) process.kill(-wrangler.pid, 'SIGTERM');
	upstream?.close();
	if (persistDir) rmSync(persistDir, { recursive: true, force: true });
});

test('a verdict, then the same verdict from the cache', async () => {
	const first = await fetch(`${base}/v1/verdict?lat=59.3289&lon=18.0724`);
	assert.equal(first.status, 200, await first.clone().text());
	assert.equal(first.headers.get('x-cache'), 'MISS');
	assert.equal(first.headers.get('access-control-allow-origin'), '*');
	assert.match(first.headers.get('cache-control'), /max-age=600/);
	const verdict = await first.json();
	assert.equal(verdict.latitude, 59.33);
	assert.equal(verdict.longitude, 18.07);
	assert.ok(
		['no_snow', 'skip_it_melts', 'shovel_now', 'shovel_later', 'shovel_twice'].includes(
			verdict.verdict
		)
	);
	assert.ok(Array.isArray(verdict.plan) && Array.isArray(verdict.alternatives));
	assert.ok(verdict.confidence >= 0 && verdict.confidence <= 1);

	// Different raw coordinates that round to the same location share the cache entry.
	const second = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07`);
	assert.equal(second.status, 200);
	assert.equal(second.headers.get('x-cache'), 'HIT');
	assert.equal(upstreamCalls.length, 1);
	assert.match(upstreamCalls[0], /latitude=59\.33&longitude=18\.07/);

	const forecast = await fetch(`${base}/v1/forecast?lat=59.33&lon=18.07`);
	assert.equal(forecast.status, 200);
	assert.equal(forecast.headers.get('x-cache'), 'HIT');
	const hours = (await forecast.json()).hourly_projection;
	assert.ok(hours.length > 0);
	assert.equal(typeof hours[0].shovel_effort, 'number');
	assert.equal(upstreamCalls.length, 1);
});

test('a bad upstream answer is not cached: the next call after recovery is a 200', async () => {
	const cases = [
		['stale', 503, 'forecast_stale'],
		['garbage', 502, 'upstream_invalid'],
		['down', 502, 'upstream_unavailable']
	];
	for (const [i, [bad, status, error]] of cases.entries()) {
		// A location of its own, so no earlier test has cached it.
		const url = `${base}/v1/verdict?lat=${10 + i}&lon=20`;
		const calls = upstreamCalls.length;
		answer = bad;
		try {
			const failed = await fetch(url);
			assert.equal(failed.status, status, bad);
			assert.equal((await failed.json()).error, error);
		} finally {
			answer = 'good';
		}
		const recovered = await fetch(url);
		assert.equal(recovered.status, 200, `${bad}: ${await recovered.clone().text()}`);
		assert.equal(recovered.headers.get('x-cache'), 'MISS', bad);
		assert.equal(upstreamCalls.length, calls + 2, bad);
	}
});

test('bad coordinates are a 400 JSON error', async () => {
	const res = await fetch(`${base}/v1/verdict?lat=999&lon=0`);
	assert.equal(res.status, 400);
	assert.equal(res.headers.get('access-control-allow-origin'), '*');
	assert.deepEqual(await res.json(), {
		error: 'invalid_coordinates',
		message: 'lat must be between -90 and 90'
	});
});

test('CORS preflight', async () => {
	const res = await fetch(`${base}/v1/verdict`, {
		method: 'OPTIONS',
		headers: { origin: 'https://shovelormelt.com', 'access-control-request-method': 'GET' }
	});
	assert.equal(res.status, 204);
	assert.equal(res.headers.get('access-control-allow-origin'), '*');
	assert.match(res.headers.get('access-control-allow-methods'), /GET/);
});

test('openapi.json is served', async () => {
	const res = await fetch(`${base}/openapi.json`);
	assert.equal(res.status, 200);
	assert.equal((await res.json()).openapi, '3.1.0');
});

// Last: it uses up this IP's requests for the minute.
test('a burst is a 429 JSON error', async () => {
	const responses = await Promise.all(
		Array.from({ length: 80 }, () => fetch(`${base}/v1/verdict?lat=999&lon=0`))
	);
	const limited = responses.filter((r) => r.status === 429);
	assert.ok(limited.length > 0, `no 429 in ${responses.map((r) => r.status)}`);
	assert.equal(limited[0].headers.get('retry-after'), '60');
	assert.equal(limited[0].headers.get('access-control-allow-origin'), '*');
	assert.equal((await limited[0].json()).error, 'rate_limited');
	// Only /v1/* is limited.
	assert.equal((await fetch(`${base}/health`)).status, 200);
});
