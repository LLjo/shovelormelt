// End to end under `wrangler dev`, with a mock Open-Meteo serving the Stockholm fixture.
// Covers what only the Workers runtime does: the Cache API, the rate limit binding, CORS.
// Needs worker-build on PATH (wrangler runs it). Run with `npm test`.

import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';

import { startWorker } from './worker.mjs';

let worker;
let base;
/** The mock Open-Meteo: `answer` picks its reply, `calls` lists what it was asked. */
let upstream;

before(async () => {
	worker = await startWorker();
	base = worker.base;
	upstream = worker.upstream;
});

after(() => worker?.stop());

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
		['no_snow', 'no_need', 'skip_it_melts', 'shovel_now', 'shovel_later', 'shovel_twice'].includes(
			verdict.verdict
		)
	);
	assert.ok(Array.isArray(verdict.plan) && Array.isArray(verdict.alternatives));
	assert.ok(verdict.confidence >= 0 && verdict.confidence <= 1);

	// Different raw coordinates that round to the same location share the cache entry.
	const second = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07`);
	assert.equal(second.status, 200);
	assert.equal(second.headers.get('x-cache'), 'HIT');
	assert.equal(upstream.calls.length, 1);
	assert.match(upstream.calls[0], /latitude=59\.33&longitude=18\.07/);

	const forecast = await fetch(`${base}/v1/forecast?lat=59.33&lon=18.07`);
	assert.equal(forecast.status, 200);
	assert.equal(forecast.headers.get('x-cache'), 'HIT');
	const hours = (await forecast.json()).hourly_projection;
	assert.ok(hours.length > 0);
	assert.equal(typeof hours[0].shovel_effort, 'number');
	assert.equal(upstream.calls.length, 1);
});

test('shoveled_at shares the cached forecast, is echoed, and a bad one is a 400', async () => {
	const calls = upstream.calls.length;
	const res = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07&shoveled_at=now`);
	assert.equal(res.status, 200, await res.clone().text());
	assert.equal(res.headers.get('x-cache'), 'HIT');
	const verdict = await res.json();
	assert.match(verdict.shoveled_at, /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}[+-]\d{2}:\d{2}$/);
	assert.equal(verdict.current_snow_cm, 0);
	assert.equal(upstream.calls.length, calls);

	const old = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07&shoveled_at=2000-01-01T00:00:00Z`);
	assert.equal(old.status, 400);
	assert.equal((await old.json()).error, 'invalid_shoveled_at');
});

test('area_m2 scales the effort, shares the cached forecast, and a bad one is a 400', async () => {
	const calls = upstream.calls.length;
	const effort = async (query) => {
		const res = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07${query}`);
		assert.equal(res.status, 200, await res.clone().text());
		return (await res.json()).plan.reduce((sum, pass) => sum + pass.expected_effort, 0);
	};
	const normal = await effort('');
	assert.ok(normal > 0);
	assert.ok((await effort('&area_m2=120')) > normal);
	assert.equal(upstream.calls.length, calls);

	const small = await fetch(`${base}/v1/verdict?lat=59.33&lon=18.07&area_m2=3`);
	assert.equal(small.status, 400);
	assert.equal((await small.json()).error, 'invalid_area');
	const forecast = await fetch(`${base}/v1/forecast?lat=59.33&lon=18.07&area_m2=abc`);
	assert.equal(forecast.status, 400);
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
		const calls = upstream.calls.length;
		upstream.answer = bad;
		try {
			const failed = await fetch(url);
			assert.equal(failed.status, status, bad);
			assert.equal((await failed.json()).error, error);
		} finally {
			upstream.answer = 'good';
		}
		const recovered = await fetch(url);
		assert.equal(recovered.status, 200, `${bad}: ${await recovered.clone().text()}`);
		assert.equal(recovered.headers.get('x-cache'), 'MISS', bad);
		assert.equal(upstream.calls.length, calls + 2, bad);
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
