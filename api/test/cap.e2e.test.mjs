// The daily cap on Open-Meteo calls end to end: `wrangler dev` with UPSTREAM_DAILY_CAP=3, so the
// UpstreamBudget Durable Object runs for real. Run with `npm test`.

import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';

import { startWorker } from './worker.mjs';

let worker;
let base;
let upstream;

before(async () => {
	worker = await startWorker({ UPSTREAM_DAILY_CAP: '3' });
	base = worker.base;
	upstream = worker.upstream;
});

after(() => worker?.stop());

const verdict = (lat, lon) => fetch(`${base}/v1/verdict?lat=${lat}&lon=${lon}`);

/** Seconds from now until the next 00:00 UTC. */
function untilUtcMidnight() {
	const now = new Date();
	const midnight = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + 1);
	return (midnight - now.getTime()) / 1000;
}

test('3 locations fetch upstream, the 4th is a 503 daily_capacity, cached ones still answer', async () => {
	// Cache hits in between do not count: were they counted, the 3rd location would be refused.
	for (const [lat, cache] of [
		[1, 'MISS'],
		[1, 'HIT'],
		[1, 'HIT'],
		[2, 'MISS'],
		[3, 'MISS']
	]) {
		const res = await verdict(lat, 30);
		assert.equal(res.status, 200, `${lat}: ${await res.text()}`);
		assert.equal(res.headers.get('x-cache'), cache, `${lat}`);
	}
	assert.equal(upstream.calls.length, 3);

	const refused = await verdict(4, 30);
	assert.equal(refused.status, 503);
	const body = await refused.json();
	assert.equal(body.error, 'daily_capacity');
	assert.equal(typeof body.message, 'string');
	assert.equal(refused.headers.get('access-control-allow-origin'), '*');
	assert.equal(refused.headers.get('cache-control'), 'no-store');
	const retryAfter = Number(refused.headers.get('retry-after'));
	assert.ok(Number.isInteger(retryAfter), refused.headers.get('retry-after'));
	assert.ok(Math.abs(retryAfter - untilUtcMidnight()) < 30, `Retry-After ${retryAfter}`);
	assert.equal(upstream.calls.length, 3, 'a refused call does not reach Open-Meteo');

	// /v1/forecast shares the budget.
	const forecast = await fetch(`${base}/v1/forecast?lat=5&lon=30`);
	assert.equal(forecast.status, 503);
	assert.equal((await forecast.json()).error, 'daily_capacity');

	// A location fetched earlier is still answered from the cache.
	for (const path of ['verdict', 'forecast']) {
		const again = await fetch(`${base}/v1/${path}?lat=1&lon=30`);
		assert.equal(again.status, 200, await again.text());
		assert.ok(['HIT', 'STALE'].includes(again.headers.get('x-cache')));
	}
	assert.equal(upstream.calls.length, 3);
});
