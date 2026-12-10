import { describe, expect, it } from 'vitest';
import { GEOCODING_URL, placeLabel, searchCities } from './geocode.ts';

function fakeFetch(body: unknown, status = 200) {
	const calls: string[] = [];
	const f = async (input: RequestInfo | URL) => {
		calls.push(String(input));
		return new Response(JSON.stringify(body), { status });
	};
	return { fetch: f as typeof fetch, calls };
}

const STOCKHOLM = {
	id: 2673730,
	name: 'Stockholm',
	latitude: 59.32938,
	longitude: 18.06871,
	country: 'Sweden',
	country_code: 'SE',
	admin1: 'Stockholm County'
};

describe('searchCities', () => {
	it('calls Open-Meteo geocoding with the right params', async () => {
		const f = fakeFetch({ results: [STOCKHOLM], generationtime_ms: 1 });
		const res = await searchCities('  Stockholm ', { fetch: f.fetch });
		expect(f.calls).toHaveLength(1);
		const url = new URL(f.calls[0] ?? '');
		expect(`${url.origin}${url.pathname}`).toBe(GEOCODING_URL);
		expect(Object.fromEntries(url.searchParams)).toEqual({
			name: 'Stockholm',
			count: '5',
			language: 'en',
			format: 'json'
		});
		expect(res).toEqual({
			ok: true,
			data: [
				{ name: 'Stockholm, Stockholm County, Sweden', latitude: 59.32938, longitude: 18.06871 }
			]
		});
	});

	it('returns [] for an empty query without a request', async () => {
		const f = fakeFetch({});
		expect(await searchCities('   ', { fetch: f.fetch })).toEqual({ ok: true, data: [] });
		expect(f.calls).toHaveLength(0);
	});

	it('treats missing results as no matches', async () => {
		const f = fakeFetch({ generationtime_ms: 0.5 });
		expect(await searchCities('Xyzzy', { fetch: f.fetch })).toEqual({ ok: true, data: [] });
	});

	it('skips bad entries', async () => {
		const f = fakeFetch({
			results: [
				null,
				{ name: 'No coords' },
				{ name: '', latitude: 1, longitude: 2 },
				{ name: 'Bad lat', latitude: '59', longitude: 18 },
				{ name: 'Kiruna', latitude: 67.86, longitude: 20.23 }
			]
		});
		const res = await searchCities('k', { fetch: f.fetch });
		expect(res).toEqual({
			ok: true,
			data: [{ name: 'Kiruna', latitude: 67.86, longitude: 20.23 }]
		});
	});

	it('fails on a body that is not an object, or an HTTP error', async () => {
		const res = await searchCities('x', { fetch: fakeFetch([1, 2]).fetch });
		expect(!res.ok && res.error.kind).toBe('invalid_response');
		const res2 = await searchCities('x', { fetch: fakeFetch({ reason: 'x' }, 500).fetch });
		expect(!res2.ok && res2.error.kind).toBe('http');
	});
});

describe('placeLabel', () => {
	it('joins parts and drops empty parts and consecutive duplicates', () => {
		expect(placeLabel(['Stockholm', 'Stockholm County', 'Sweden'])).toBe(
			'Stockholm, Stockholm County, Sweden'
		);
		expect(placeLabel(['Singapore', 'Singapore', 'Singapore'])).toBe('Singapore');
		expect(placeLabel(['Oslo', '', 'Norway'])).toBe('Oslo, Norway');
	});
});
