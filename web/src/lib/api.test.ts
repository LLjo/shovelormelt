import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import {
	describeFailure,
	ERROR_CODES,
	FORECAST_KEYS,
	ALTERNATIVE_KEYS,
	getForecast,
	getVerdict,
	isForecast,
	isVerdict,
	PLANNED_PASS_KEYS,
	PROJECTED_HOUR_KEYS,
	SNOW_CONDITIONS,
	SNOWFALL_KEYS,
	VERDICT_KEYS,
	VERDICT_KINDS,
	type ApiFailure
} from './api.ts';

const openapi: unknown = JSON.parse(
	readFileSync(new URL('../../../api/openapi.json', import.meta.url), 'utf8')
);

function schema(name: string): Record<string, unknown> {
	const s: unknown = (openapi as { components: { schemas: Record<string, unknown> } }).components
		.schemas[name];
	if (typeof s !== 'object' || s === null) throw new Error(`no schema ${name}`);
	return s as Record<string, unknown>;
}

function enumOf(schemaName: string, prop: string): unknown {
	const props = schema(schemaName).properties as Record<string, { enum?: unknown }>;
	return props[prop]?.enum;
}

const VERDICT_EXAMPLE = schema('Verdict').example;
const HOUR = {
	time: '2026-12-10T14:00:00+01:00',
	temperature_c: 3.5,
	snowfall_cm: 0,
	rain_mm: 0.8,
	melt_cm: 0.4,
	snow_depth_cm: 4.6,
	swe_kg_m2: 9.2,
	condition: 'wet',
	shovel_effort: 31.5
};
const FORECAST = {
	latitude: 59.33,
	longitude: 18.07,
	generated_at: '2026-12-10T12:00:00Z',
	shoveled_at: null,
	hourly_projection: [HOUR, { ...HOUR, time: '2026-12-10T15:00:00+01:00' }]
};

describe('openapi sync', () => {
	it('Verdict keys match the schema', () => {
		expect([...VERDICT_KEYS].sort()).toEqual([...(schema('Verdict').required as string[])].sort());
		expect(Object.keys(schema('Verdict').properties as object).sort()).toEqual(
			[...VERDICT_KEYS].sort()
		);
	});

	it('ProjectedHour keys match the schema', () => {
		expect([...PROJECTED_HOUR_KEYS].sort()).toEqual(
			[...(schema('ProjectedHour').required as string[])].sort()
		);
	});

	it('PlannedPass and Alternative keys match the schema', () => {
		expect([...PLANNED_PASS_KEYS].sort()).toEqual(
			[...(schema('PlannedPass').required as string[])].sort()
		);
		expect([...ALTERNATIVE_KEYS].sort()).toEqual(
			[...(schema('Alternative').required as string[])].sort()
		);
	});

	it('Snowfall keys match the schema', () => {
		expect([...SNOWFALL_KEYS].sort()).toEqual(
			[...(schema('Snowfall').required as string[])].sort()
		);
	});

	it('Forecast keys match the schema', () => {
		expect([...FORECAST_KEYS].sort()).toEqual(
			[...(schema('Forecast').required as string[])].sort()
		);
	});

	it('verdict and error enums match the schema', () => {
		expect(enumOf('Verdict', 'verdict')).toEqual([...VERDICT_KINDS]);
		expect(enumOf('Error', 'error')).toEqual([...ERROR_CODES]);
		expect(schema('SnowCondition').enum).toEqual([...SNOW_CONDITIONS]);
	});
});

describe('guards', () => {
	it('accept the OpenAPI example and a valid forecast', () => {
		expect(isVerdict(VERDICT_EXAMPLE)).toBe(true);
		expect(isVerdict({ ...(VERDICT_EXAMPLE as object), verdict: 'skip_it_melts', plan: [] })).toBe(
			true
		);
		expect(isVerdict({ ...(VERDICT_EXAMPLE as object), snow_condition_now: 'ice' })).toBe(true);
		expect(isVerdict({ ...(VERDICT_EXAMPLE as object), snowfall: [] })).toBe(true);
		expect(
			isVerdict({
				...(VERDICT_EXAMPLE as object),
				snowfall: [{ from: '2026-12-10T18:00:00+01:00', until: null, snowfall_cm: 9, depth_cm: 12 }]
			})
		).toBe(true);
		expect(
			isVerdict({
				...(VERDICT_EXAMPLE as object),
				shoveled_at: '2026-12-10T08:00:00+01:00'
			})
		).toBe(true);
		expect(isForecast({ ...FORECAST, shoveled_at: '2026-12-10T08:00:00+01:00' })).toBe(true);
		expect(isForecast(FORECAST)).toBe(true);
		expect(isForecast({ ...FORECAST, hourly_projection: [] })).toBe(true);
	});

	it.each([
		['a missing field', (v: Record<string, unknown>) => delete v.reason],
		['a wrong enum', (v: Record<string, unknown>) => (v.verdict = 'maybe')],
		['a NaN number', (v: Record<string, unknown>) => (v.confidence = NaN)],
		['a string number', (v: Record<string, unknown>) => (v.current_snow_cm = '5')],
		['a numeric melt_by', (v: Record<string, unknown>) => (v.melt_by = 1765000000)],
		['a plan that is not a list', (v: Record<string, unknown>) => (v.plan = {})],
		[
			'a pass with an unknown condition',
			(v: Record<string, unknown>) =>
				(v.plan = [
					{ at: 'x', expected_effort: 1, depth_cm: 2, condition: 'mush', snow_stops: false }
				])
		],
		[
			'a pass without snow_stops',
			(v: Record<string, unknown>) =>
				(v.plan = [{ at: 'x', expected_effort: 1, depth_cm: 2, condition: 'wet' }])
		],
		['an unknown snow condition', (v: Record<string, unknown>) => (v.snow_condition_now = 'x')],
		['no shoveled_at echo', (v: Record<string, unknown>) => delete v.shoveled_at],
		['a numeric shoveled_at', (v: Record<string, unknown>) => (v.shoveled_at = 1765000000)],
		['no snowfall', (v: Record<string, unknown>) => delete v.snowfall],
		[
			'a spell without a depth',
			(v: Record<string, unknown>) => (v.snowfall = [{ from: 'x', until: null, snowfall_cm: 1 }])
		],
		[
			'a numeric until',
			(v: Record<string, unknown>) =>
				(v.snowfall = [{ from: 'x', until: 5, snowfall_cm: 1, depth_cm: 1 }])
		],
		[
			'an alternative without effort',
			(v: Record<string, unknown>) => (v.alternatives = [{ plan: [] }])
		]
	])('reject a verdict with %s', (_, mutate) => {
		const v: Record<string, unknown> = { ...(VERDICT_EXAMPLE as object) };
		mutate(v);
		expect(isVerdict(v)).toBe(false);
	});

	it('reject bad forecasts', () => {
		expect(isForecast(null)).toBe(false);
		expect(isForecast([])).toBe(false);
		expect(isForecast({ ...FORECAST, hourly_projection: 'x' })).toBe(false);
		expect(isForecast({ ...FORECAST, shoveled_at: 5 })).toBe(false);
		expect(
			isForecast({ ...FORECAST, hourly_projection: [{ ...HOUR, snow_depth_cm: Infinity }] })
		).toBe(false);
		expect(isForecast({ ...FORECAST, hourly_projection: [{ ...HOUR, condition: 'mush' }] })).toBe(
			false
		);
		expect(isForecast({ ...FORECAST, hourly_projection: [{ ...HOUR, condition: null }] })).toBe(
			true
		);
		const noRain: Record<string, unknown> = { ...HOUR };
		delete noRain.rain_mm;
		expect(isForecast({ ...FORECAST, hourly_projection: [noRain] })).toBe(false);
	});
});

type Responder = (url: string, init?: RequestInit) => Promise<Response>;

function fakeFetch(respond: Responder) {
	const calls: string[] = [];
	const f = (input: RequestInfo | URL, init?: RequestInit) => {
		const url = String(input);
		calls.push(url);
		return respond(url, init);
	};
	return { fetch: f as typeof fetch, calls };
}

function json(status: number, body: unknown, headers: Record<string, string> = {}): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { 'content-type': 'application/json', ...headers }
	});
}

const BASE = 'https://api.test';

describe('getVerdict / getForecast', () => {
	it('builds the URL with 2-decimal coordinates and returns the data', async () => {
		const f = fakeFetch(async () => json(200, VERDICT_EXAMPLE));
		const res = await getVerdict(59.33459, 18.0686, { fetch: f.fetch, base: BASE });
		expect(f.calls).toEqual([`${BASE}/v1/verdict?lat=59.33&lon=18.07`]);
		expect(res).toEqual({ ok: true, data: VERDICT_EXAMPLE });
	});

	it('reads a verdict from before snowfall as one with no spells', async () => {
		const older: Record<string, unknown> = { ...(VERDICT_EXAMPLE as object) };
		delete older.snowfall;
		const f = fakeFetch(async () => json(200, older));
		const res = await getVerdict(59.33, 18.07, { fetch: f.fetch, base: BASE });
		expect(res).toEqual({ ok: true, data: { ...older, snowfall: [] } });
		// Anything else wrong still is.
		const bad = fakeFetch(async () => json(200, { ...older, snowfall: 'x' }));
		const r = await getVerdict(59.33, 18.07, { fetch: bad.fetch, base: BASE });
		expect(r.ok).toBe(false);
	});

	it('sends shoveled_at, encoded, only when given', async () => {
		const f = fakeFetch(async (url) =>
			json(200, url.includes('forecast') ? FORECAST : VERDICT_EXAMPLE)
		);
		const at = '2026-12-10T08:00:00+01:00';
		await getVerdict(59.33, 18.07, { fetch: f.fetch, base: BASE, shoveledAt: at });
		await getForecast(59.33, 18.07, { fetch: f.fetch, base: BASE, shoveledAt: at });
		await getVerdict(59.33, 18.07, { fetch: f.fetch, base: BASE, shoveledAt: null });
		expect(f.calls).toEqual([
			`${BASE}/v1/verdict?lat=59.33&lon=18.07&shoveled_at=2026-12-10T08%3A00%3A00%2B01%3A00`,
			`${BASE}/v1/forecast?lat=59.33&lon=18.07&shoveled_at=2026-12-10T08%3A00%3A00%2B01%3A00`,
			`${BASE}/v1/verdict?lat=59.33&lon=18.07`
		]);
	});

	it('fetches the forecast', async () => {
		const f = fakeFetch(async () => json(200, FORECAST));
		const res = await getForecast(-33.9, 151.2, { fetch: f.fetch, base: BASE });
		expect(f.calls).toEqual([`${BASE}/v1/forecast?lat=-33.90&lon=151.20`]);
		expect(res.ok).toBe(true);
	});

	it.each([
		[400, 'invalid_coordinates', {}, null],
		[429, 'rate_limited', { 'Retry-After': '42' }, 42],
		[502, 'upstream_invalid', {}, null],
		[503, 'forecast_stale', { 'Retry-After': '60' }, 60],
		[503, 'daily_capacity', { 'Retry-After': '16595' }, 16595]
	] as const)('maps HTTP %i %s', async (status, code, headers, retry) => {
		const f = fakeFetch(async () => json(status, { error: code, message: 'nope' }, headers));
		const res = await getVerdict(1, 2, { fetch: f.fetch, base: BASE });
		expect(res).toEqual({
			ok: false,
			error: { kind: 'http', status, code, message: 'nope', retryAfterSeconds: retry }
		});
	});

	it('maps a non-JSON 500 to an unknown code', async () => {
		const f = fakeFetch(async () => new Response('<html>oops</html>', { status: 500 }));
		const res = await getVerdict(1, 2, { fetch: f.fetch, base: BASE });
		expect(res).toEqual({
			ok: false,
			error: {
				kind: 'http',
				status: 500,
				code: 'unknown',
				message: 'HTTP 500',
				retryAfterSeconds: null
			}
		});
	});

	it('ignores a non-integer Retry-After', async () => {
		const f = fakeFetch(async () =>
			json(429, { error: 'rate_limited', message: 'x' }, { 'Retry-After': 'soon' })
		);
		const res = await getVerdict(1, 2, { fetch: f.fetch, base: BASE });
		expect(!res.ok && res.error.kind === 'http' && res.error.retryAfterSeconds).toBeNull();
	});

	it('maps a thrown fetch to network', async () => {
		const f = fakeFetch(async () => {
			throw new TypeError('Failed to fetch');
		});
		const res = await getVerdict(1, 2, { fetch: f.fetch, base: BASE });
		expect(res).toEqual({ ok: false, error: { kind: 'network', message: 'Failed to fetch' } });
	});

	it('maps the caller aborting to aborted', async () => {
		const caller = new AbortController();
		const f = fakeFetch(
			(_, init) =>
				new Promise((_resolve, reject) => {
					init?.signal?.addEventListener('abort', () =>
						reject(new DOMException('aborted', 'AbortError'))
					);
				})
		);
		const pending = getVerdict(1, 2, { fetch: f.fetch, base: BASE, signal: caller.signal });
		caller.abort();
		expect(await pending).toEqual({ ok: false, error: { kind: 'aborted' } });
	});

	it('maps the 10 s timeout to network', async () => {
		vi.useFakeTimers();
		try {
			const f = fakeFetch(
				(_, init) =>
					new Promise((_resolve, reject) => {
						init?.signal?.addEventListener('abort', () =>
							reject(new DOMException('aborted', 'AbortError'))
						);
					})
			);
			const pending = getVerdict(1, 2, { fetch: f.fetch, base: BASE });
			await vi.advanceTimersByTimeAsync(10_000);
			expect(await pending).toEqual({
				ok: false,
				error: { kind: 'network', message: 'The request timed out.' }
			});
		} finally {
			vi.useRealTimers();
		}
	});

	it('maps a 200 with a bad body or non-JSON to invalid_response', async () => {
		const bad = fakeFetch(async () => json(200, { verdict: 'shovel_now' }));
		const res = await getVerdict(1, 2, { fetch: bad.fetch, base: BASE });
		expect(!res.ok && res.error.kind).toBe('invalid_response');
		const text = fakeFetch(async () => new Response('not json', { status: 200 }));
		const res2 = await getForecast(1, 2, { fetch: text.fetch, base: BASE });
		expect(!res2.ok && res2.error.kind).toBe('invalid_response');
	});
});

describe('describeFailure', () => {
	const http = (status: number, retryAfterSeconds: number | null = null): ApiFailure => ({
		kind: 'http',
		status,
		code: 'unknown',
		message: '',
		retryAfterSeconds
	});

	it.each([
		[http(400), "That location doesn't look right", 'Try searching for a city instead.'],
		[
			{ ...http(400), code: 'invalid_shoveled_at' } as ApiFailure,
			"That shovelling time doesn't look right",
			'Pick a time within the last 72 hours.'
		],
		[http(429, 42), 'Too many requests', 'Please wait a moment and try again.'],
		[
			http(502),
			'The weather service is having trouble',
			"We couldn't get a forecast we trust. Try again in a few minutes."
		],
		[
			http(503, 60),
			'The weather service is having trouble',
			"We couldn't get a forecast we trust. Try again in a few minutes."
		],
		[
			http(500),
			'The weather service is having trouble',
			"We couldn't get a forecast we trust. Try again in a few minutes."
		],
		[
			{ ...http(503, 16595), code: 'daily_capacity' } as ApiFailure,
			"We're busy today",
			"So many people are checking their snow that we've reached today's forecast limit. Please try again later."
		],
		[http(404), 'Something went wrong', 'Please try again.'],
		[
			{ kind: 'network', message: 'x' } as ApiFailure,
			"Can't reach Shovel or Melt",
			'Check your connection and try again.'
		],
		[
			{ kind: 'invalid_response', message: 'x' } as ApiFailure,
			'The forecast came back garbled',
			'Please try again in a few minutes.'
		]
	])('%o', (failure, title, detail) => {
		const copy = describeFailure(failure);
		expect(copy.title).toBe(title);
		expect(copy.detail).toBe(detail);
	});

	it('passes Retry-After through', () => {
		expect(describeFailure(http(429, 42)).retryAfterSeconds).toBe(42);
		expect(describeFailure(http(502)).retryAfterSeconds).toBeNull();
	});
});
