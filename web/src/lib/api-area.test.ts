import { describe, expect, it } from 'vitest';
import { getForecast, getVerdict } from './api.ts';

// The driveway size on the wire: `area_m2` only when it is not the default 50.

const BASE = 'https://api.test';
const AT = '2026-12-10T08:00:00+01:00';

function fakeFetch() {
	const calls: string[] = [];
	const f = (input: RequestInfo | URL) => {
		calls.push(String(input));
		return Promise.resolve(new Response('{}', { status: 200 }));
	};
	return { fetch: f as typeof fetch, calls };
}

describe('area_m2', () => {
	it('is sent only when it is not 50', async () => {
		const f = fakeFetch();
		const opts = { fetch: f.fetch, base: BASE };
		await getVerdict(59.33, 18.07, { ...opts, areaM2: 50 });
		await getVerdict(59.33, 18.07, { ...opts, areaM2: 120 });
		await getForecast(59.33, 18.07, { ...opts, areaM2: 120, shoveledAt: AT });
		await getForecast(59.33, 18.07, opts);
		expect(f.calls).toEqual([
			`${BASE}/v1/verdict?lat=59.33&lon=18.07`,
			`${BASE}/v1/verdict?lat=59.33&lon=18.07&area_m2=120`,
			`${BASE}/v1/forecast?lat=59.33&lon=18.07&shoveled_at=2026-12-10T08%3A00%3A00%2B01%3A00&area_m2=120`,
			`${BASE}/v1/forecast?lat=59.33&lon=18.07`
		]);
	});
});
