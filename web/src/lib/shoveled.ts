import { isRecord } from './api.ts';
import type { Place } from './geocode.ts';

// When the user last cleared the snow, per place, kept in localStorage for as long as the API
// takes it: 72 hours.

export const SHOVELED_KEY = 'shovelormelt:shoveled';
const HOUR_MS = 3_600_000;
/** The API takes `shoveled_at` up to 72 h back. */
export const MAX_AGE_MS = 72 * HOUR_MS;
/** ...and up to 5 min ahead of its clock. */
const SKEW_MS = 5 * 60_000;

/** A place's key: its coordinates as the API rounds them. */
export function placeKey(place: Place): string {
	return `${place.latitude.toFixed(2)},${place.longitude.toFixed(2)}`;
}

/** Whether a time the user cleared the snow is one the API still takes at `nowMs`. */
export function isFresh(utcMs: number, nowMs: number): boolean {
	return Number.isFinite(utcMs) && utcMs > nowMs - MAX_AGE_MS && utcMs <= nowMs + SKEW_MS;
}

/** Every stored time, by place key, as UTC milliseconds; expired ones dropped. */
function readAll(storage: Pick<Storage, 'getItem'>, nowMs: number): Record<string, number> {
	try {
		const raw = storage.getItem(SHOVELED_KEY);
		const value: unknown = raw === null ? null : JSON.parse(raw);
		if (!isRecord(value)) return {};
		const fresh: Record<string, number> = {};
		for (const [key, iso] of Object.entries(value)) {
			const ms = typeof iso === 'string' ? Date.parse(iso) : NaN;
			if (isFresh(ms, nowMs)) fresh[key] = ms;
		}
		return fresh;
	} catch {
		return {};
	}
}

function writeAll(storage: Pick<Storage, 'setItem'>, all: Record<string, number>): void {
	const value = Object.fromEntries(
		Object.entries(all).map(([key, ms]) => [key, new Date(ms).toISOString()])
	);
	try {
		storage.setItem(SHOVELED_KEY, JSON.stringify(value));
	} catch {
		// Quota exceeded or storage disabled: the time just won't survive a reload.
	}
}

/** When the user cleared the snow at `place`, in UTC milliseconds; null if never or expired. */
export function loadShoveled(
	storage: Pick<Storage, 'getItem'>,
	place: Place,
	nowMs: number
): number | null {
	return readAll(storage, nowMs)[placeKey(place)] ?? null;
}

/** Remembers that the user cleared the snow at `place` at `utcMs`; expired entries go. */
export function saveShoveled(storage: Storage, place: Place, utcMs: number, nowMs: number): void {
	writeAll(storage, { ...readAll(storage, nowMs), [placeKey(place)]: utcMs });
}

/** Forgets the time for `place` (undo). */
export function clearShoveled(storage: Storage, place: Place, nowMs: number): void {
	const all = readAll(storage, nowMs);
	delete all[placeKey(place)];
	writeAll(storage, all);
}

const pad = (n: number) => String(n).padStart(2, '0');

/** `utcMs` as a `datetime-local` value, `"2026-12-10T08:00"`, at a UTC offset. */
export function toLocalInput(utcMs: number, offsetMinutes: number): string {
	const t = new Date(utcMs + offsetMinutes * 60_000);
	return (
		`${t.getUTCFullYear()}-${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}` +
		`T${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}`
	);
}

const LOCAL_INPUT_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?$/;

/** A `datetime-local` value read at a UTC offset, as UTC milliseconds; null if malformed. */
export function fromLocalInput(value: string, offsetMinutes: number): number | null {
	const m = LOCAL_INPUT_RE.exec(value);
	if (!m) return null;
	const [, y, mo, d, h, mi] = m.map(Number);
	if ([y, mo, d, h, mi].some((n) => n === undefined || !Number.isFinite(n))) return null;
	const local = Date.UTC(y ?? 0, (mo ?? 1) - 1, d ?? 1, h ?? 0, mi ?? 0);
	return local - offsetMinutes * 60_000;
}
