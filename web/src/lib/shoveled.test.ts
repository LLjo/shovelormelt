import { describe, expect, it } from 'vitest';
import {
	clearShoveled,
	fromLocalInput,
	isFresh,
	loadShoveled,
	MAX_AGE_MS,
	placeKey,
	saveShoveled,
	SHOVELED_KEY,
	toLocalInput
} from './shoveled.ts';

function memoryStorage() {
	const data = new Map<string, string>();
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v)
	} as unknown as Storage & { data: Map<string, string> };
}

const STOCKHOLM = { name: 'Stockholm, Sweden', latitude: 59.3293, longitude: 18.0686 };
const OSLO = { name: 'Oslo, Norway', latitude: 59.91, longitude: 10.75 };
const NOW = Date.UTC(2026, 11, 10, 12);
const HOUR = 3_600_000;

describe('saveShoveled / loadShoveled / clearShoveled', () => {
	it('round-trips per place, keyed by the rounded coordinates', () => {
		const s = memoryStorage();
		saveShoveled(s, STOCKHOLM, NOW - 2 * HOUR, NOW);
		expect(loadShoveled(s, STOCKHOLM, NOW)).toBe(NOW - 2 * HOUR);
		expect(loadShoveled(s, { ...STOCKHOLM, name: 'Elsewhere', latitude: 59.33 }, NOW)).toBe(
			NOW - 2 * HOUR
		);
		expect(loadShoveled(s, OSLO, NOW)).toBeNull();
		expect(JSON.parse(s.data.get(SHOVELED_KEY) ?? '')).toEqual({
			'59.33,18.07': '2026-12-10T10:00:00.000Z'
		});
		expect(placeKey(OSLO)).toBe('59.91,10.75');
	});

	it('keeps other places when one is saved or undone', () => {
		const s = memoryStorage();
		saveShoveled(s, STOCKHOLM, NOW - HOUR, NOW);
		saveShoveled(s, OSLO, NOW - 3 * HOUR, NOW);
		clearShoveled(s, STOCKHOLM, NOW);
		expect(loadShoveled(s, STOCKHOLM, NOW)).toBeNull();
		expect(loadShoveled(s, OSLO, NOW)).toBe(NOW - 3 * HOUR);
	});

	it('expires after 72 hours, and drops expired places on the next save', () => {
		const s = memoryStorage();
		saveShoveled(s, STOCKHOLM, NOW, NOW);
		expect(loadShoveled(s, STOCKHOLM, NOW + MAX_AGE_MS - 1)).toBe(NOW);
		expect(loadShoveled(s, STOCKHOLM, NOW + MAX_AGE_MS)).toBeNull();
		saveShoveled(s, OSLO, NOW + MAX_AGE_MS, NOW + MAX_AGE_MS);
		expect(Object.keys(JSON.parse(s.data.get(SHOVELED_KEY) ?? ''))).toEqual(['59.91,10.75']);
	});

	it('ignores garbage and never throws when storage does', () => {
		const s = memoryStorage();
		s.data.set(SHOVELED_KEY, '{not json');
		expect(loadShoveled(s, STOCKHOLM, NOW)).toBeNull();
		s.data.set(SHOVELED_KEY, JSON.stringify({ '59.33,18.07': 5, '59.91,10.75': 'x' }));
		expect(loadShoveled(s, STOCKHOLM, NOW)).toBeNull();
		expect(loadShoveled(s, OSLO, NOW)).toBeNull();
		const throwing = {
			getItem: () => {
				throw new Error('SecurityError');
			},
			setItem: () => {
				throw new Error('QuotaExceededError');
			}
		} as unknown as Storage;
		expect(loadShoveled(throwing, STOCKHOLM, NOW)).toBeNull();
		expect(() => saveShoveled(throwing, STOCKHOLM, NOW, NOW)).not.toThrow();
		expect(() => clearShoveled(throwing, STOCKHOLM, NOW)).not.toThrow();
	});
});

describe('isFresh', () => {
	it('takes the API range: the last 72 h, up to 5 min ahead', () => {
		expect(isFresh(NOW, NOW)).toBe(true);
		expect(isFresh(NOW - MAX_AGE_MS + 1, NOW)).toBe(true);
		expect(isFresh(NOW - MAX_AGE_MS, NOW)).toBe(false);
		expect(isFresh(NOW + 5 * 60_000, NOW)).toBe(true);
		expect(isFresh(NOW + 5 * 60_000 + 1, NOW)).toBe(false);
		expect(isFresh(NaN, NOW)).toBe(false);
	});
});

describe('datetime-local values', () => {
	it('are read and written at the location offset, not the browser zone', () => {
		expect(toLocalInput(NOW, 60)).toBe('2026-12-10T13:00');
		expect(toLocalInput(NOW, -300)).toBe('2026-12-10T07:00');
		expect(fromLocalInput('2026-12-10T13:00', 60)).toBe(NOW);
		expect(fromLocalInput('2026-12-10T13:00:30', 60)).toBe(NOW);
		expect(fromLocalInput('2026-12-10T07:00', -300)).toBe(NOW);
	});

	it('reject malformed values', () => {
		expect(fromLocalInput('', 60)).toBeNull();
		expect(fromLocalInput('2026-12-10', 60)).toBeNull();
		expect(fromLocalInput('yesterday', 60)).toBeNull();
	});
});
