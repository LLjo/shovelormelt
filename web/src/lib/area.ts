// The driveway size in m², remembered in `localStorage`. One size for every place.

export const AREA_KEY = 'shovelormelt:area';
export const AREA_DEFAULT = 50;
export const AREA_MIN = 5;
export const AREA_MAX = 2000;

/** A whole number of m² within the API's range; the default for anything that is not a number. */
export function clampArea(n: number): number {
	if (!Number.isFinite(n)) return AREA_DEFAULT;
	return Math.min(AREA_MAX, Math.max(AREA_MIN, Math.round(n)));
}

/** The saved size, or the default if none or the stored value is unusable. */
export function loadArea(storage: Pick<Storage, 'getItem'>): number {
	try {
		const raw = storage.getItem(AREA_KEY);
		if (raw === null || raw.trim() === '') return AREA_DEFAULT;
		return clampArea(Number(raw));
	} catch {
		return AREA_DEFAULT;
	}
}

export function saveArea(storage: Pick<Storage, 'setItem'>, n: number): void {
	try {
		storage.setItem(AREA_KEY, String(clampArea(n)));
	} catch {
		// Quota exceeded or storage disabled: the size just won't be remembered.
	}
}
