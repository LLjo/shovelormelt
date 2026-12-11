import { describe, expect, it } from 'vitest';
import {
	AREA_DEFAULT,
	AREA_KEY,
	AREA_MAX,
	AREA_MIN,
	clampArea,
	loadArea,
	saveArea
} from './area.ts';

function memoryStorage() {
	const data = new Map<string, string>();
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		setItem: (k: string, v: string) => void data.set(k, v)
	};
}

describe('clampArea', () => {
	it('rounds and keeps the size within the API range', () => {
		expect(clampArea(120)).toBe(120);
		expect(clampArea(49.6)).toBe(50);
		expect(clampArea(1)).toBe(AREA_MIN);
		expect(clampArea(-30)).toBe(AREA_MIN);
		expect(clampArea(99_999)).toBe(AREA_MAX);
		// What the page sends for what was typed: never a 400 from the API.
		expect([1, 5000, 49.6, 4.4].map(clampArea)).toEqual([5, 2000, 50, 5]);
	});

	it('gives the default for anything that is not a number', () => {
		expect(clampArea(Number.NaN)).toBe(AREA_DEFAULT);
		expect(clampArea(Infinity)).toBe(AREA_DEFAULT);
	});
});

describe('loadArea / saveArea', () => {
	it('round-trips a size', () => {
		const s = memoryStorage();
		saveArea(s, 120);
		expect(s.data.get(AREA_KEY)).toBe('120');
		expect(loadArea(s)).toBe(120);
	});

	it('saves a size the API would take', () => {
		const s = memoryStorage();
		saveArea(s, 4);
		expect(loadArea(s)).toBe(AREA_MIN);
	});

	it('gives 50 for nothing, junk or an empty value', () => {
		const s = memoryStorage();
		expect(loadArea(s)).toBe(50);
		s.data.set(AREA_KEY, 'big');
		expect(loadArea(s)).toBe(50);
		s.data.set(AREA_KEY, '');
		expect(loadArea(s)).toBe(50);
	});

	it('swallows storage errors', () => {
		const broken = {
			getItem: () => {
				throw new Error('blocked');
			},
			setItem: () => {
				throw new Error('quota');
			}
		};
		expect(loadArea(broken)).toBe(50);
		expect(() => saveArea(broken, 80)).not.toThrow();
	});
});
