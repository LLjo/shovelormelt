import { describe, expect, it } from 'vitest';
import {
	geolocationPermission,
	loadPlace,
	locate,
	PLACE_KEY,
	savePlace,
	startupAction
} from './location.ts';

function memoryStorage() {
	const data = new Map<string, string>();
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v)
	};
}

const PLACE = { name: 'Stockholm, Sweden', latitude: 59.33, longitude: 18.07 };

describe('loadPlace / savePlace', () => {
	it('round-trips a place', () => {
		const s = memoryStorage();
		savePlace(s, PLACE);
		expect(s.data.has(PLACE_KEY)).toBe(true);
		expect(loadPlace(s)).toEqual(PLACE);
	});

	it('returns null for nothing, corrupt JSON or an invalid place', () => {
		const s = memoryStorage();
		expect(loadPlace(s)).toBeNull();
		s.data.set(PLACE_KEY, '{not json');
		expect(loadPlace(s)).toBeNull();
		s.data.set(PLACE_KEY, JSON.stringify({ name: 'X', latitude: 200, longitude: 0 }));
		expect(loadPlace(s)).toBeNull();
		s.data.set(PLACE_KEY, JSON.stringify({ name: 'X', latitude: '1', longitude: 0 }));
		expect(loadPlace(s)).toBeNull();
	});

	it('never throws when storage does', () => {
		const throwing = {
			getItem: () => {
				throw new Error('SecurityError');
			},
			setItem: () => {
				throw new Error('QuotaExceededError');
			}
		};
		expect(loadPlace(throwing)).toBeNull();
		expect(() => savePlace(throwing, PLACE)).not.toThrow();
	});
});

function fakeGeo(outcome: { coords: { latitude: number; longitude: number } } | { code: number }) {
	let options: PositionOptions | undefined;
	const geo = {
		getCurrentPosition: (
			ok: PositionCallback,
			fail?: PositionErrorCallback | null,
			opts?: PositionOptions
		) => {
			options = opts;
			if ('coords' in outcome) ok(outcome as GeolocationPosition);
			else fail?.(outcome as GeolocationPositionError);
		}
	} as Geolocation;
	return { geo, options: () => options };
}

describe('locate', () => {
	it('returns a rounded place', async () => {
		const g = fakeGeo({ coords: { latitude: 59.334591, longitude: 18.06324 } });
		expect(await locate(g.geo)).toEqual({
			ok: true,
			place: { name: 'Your location', latitude: 59.33, longitude: 18.06 }
		});
		expect(g.options()).toEqual({ enableHighAccuracy: false, timeout: 10000, maximumAge: 1800000 });
	});

	it.each([
		[1, 'denied'],
		[2, 'unavailable'],
		[3, 'timeout']
	])('maps error code %i to %s', async (code, reason) => {
		expect(await locate(fakeGeo({ code }).geo)).toEqual({ ok: false, reason });
	});

	it('reports a missing Geolocation API as unsupported', async () => {
		expect(await locate(undefined)).toEqual({ ok: false, reason: 'unsupported' });
	});
});

describe('startupAction', () => {
	it('uses a saved place without asking, whatever the permission', () => {
		for (const p of ['granted', 'prompt', 'denied', 'unsupported'] as const) {
			expect(startupAction(PLACE, p)).toBe('saved');
		}
	});

	it('locates when there is no saved place and the permission is granted or prompt', () => {
		expect(startupAction(null, 'granted')).toBe('locate');
		expect(startupAction(null, 'prompt')).toBe('locate');
	});

	it('shows the search when there is no saved place and the permission is denied or unsupported', () => {
		expect(startupAction(null, 'denied')).toBe('search');
		expect(startupAction(null, 'unsupported')).toBe('search');
	});
});

describe('geolocationPermission', () => {
	const geolocation = {} as Geolocation;
	const permissions = (state: PermissionState) =>
		({ query: async () => ({ state }) }) as unknown as Permissions;

	it('reports the browser state', async () => {
		for (const state of ['granted', 'prompt', 'denied'] as const) {
			expect(await geolocationPermission({ geolocation, permissions: permissions(state) })).toBe(
				state
			);
		}
	});

	it('is unsupported without geolocation, the Permissions API or a window', async () => {
		expect(await geolocationPermission(undefined)).toBe('unsupported');
		expect(
			await geolocationPermission({ permissions: permissions('prompt') } as unknown as Navigator)
		).toBe('unsupported');
		expect(await geolocationPermission({ geolocation } as unknown as Navigator)).toBe(
			'unsupported'
		);
	});

	it('is unsupported when the query rejects', async () => {
		const rejecting = {
			query: async () => {
				throw new TypeError('not a valid permission');
			}
		} as unknown as Permissions;
		expect(await geolocationPermission({ geolocation, permissions: rejecting })).toBe(
			'unsupported'
		);
	});
});
