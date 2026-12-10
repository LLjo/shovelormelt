import { isFiniteNumber, isRecord } from './api.ts';
import type { Place } from './geocode.ts';

export const PLACE_KEY = 'shovelormelt:place';

export function isPlace(x: unknown): x is Place {
	return (
		isRecord(x) &&
		typeof x.name === 'string' &&
		x.name.length > 0 &&
		isFiniteNumber(x.latitude) &&
		isFiniteNumber(x.longitude) &&
		Math.abs(x.latitude) <= 90 &&
		Math.abs(x.longitude) <= 180
	);
}

/** The last place the user picked, or null if none or the stored value is unusable. */
export function loadPlace(storage: Pick<Storage, 'getItem'>): Place | null {
	try {
		const raw = storage.getItem(PLACE_KEY);
		if (raw === null) return null;
		const value: unknown = JSON.parse(raw);
		return isPlace(value) ? value : null;
	} catch {
		return null;
	}
}

export function savePlace(storage: Pick<Storage, 'setItem'>, place: Place): void {
	try {
		storage.setItem(PLACE_KEY, JSON.stringify(place));
	} catch {
		// Quota exceeded or storage disabled: the place just won't be remembered.
	}
}

export type LocateFailure = 'unsupported' | 'denied' | 'unavailable' | 'timeout';
export type LocateResult = { ok: true; place: Place } | { ok: false; reason: LocateFailure };

const round2 = (n: number) => Math.round(n * 100) / 100;

/** Asks the browser for the current position. */
export function locate(geo: Geolocation | undefined): Promise<LocateResult> {
	if (!geo) return Promise.resolve({ ok: false, reason: 'unsupported' });
	return new Promise((resolve) => {
		geo.getCurrentPosition(
			(pos) =>
				resolve({
					ok: true,
					place: {
						name: 'Your location',
						latitude: round2(pos.coords.latitude),
						longitude: round2(pos.coords.longitude)
					}
				}),
			(err) => {
				// GeolocationPositionError codes: 1 PERMISSION_DENIED, 2 POSITION_UNAVAILABLE, 3 TIMEOUT.
				const reason: LocateFailure =
					err.code === 1 ? 'denied' : err.code === 3 ? 'timeout' : 'unavailable';
				resolve({ ok: false, reason });
			},
			{ enableHighAccuracy: false, timeout: 10000, maximumAge: 1800000 }
		);
	});
}
