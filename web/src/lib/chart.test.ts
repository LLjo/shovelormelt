import { describe, expect, it } from 'vitest';
import type { ProjectedHour } from './api.ts';
import { depthChart, niceMax } from './chart.ts';

const START = Date.UTC(2026, 11, 10, 13); // Thu 14:00 at +01:00

function iso(ms: number): string {
	const t = new Date(ms + 3_600_000);
	const p = (n: number) => String(n).padStart(2, '0');
	return `${t.getUTCFullYear()}-${p(t.getUTCMonth() + 1)}-${p(t.getUTCDate())}T${p(t.getUTCHours())}:00:00+01:00`;
}

function hours(n: number, depth: (i: number) => number): ProjectedHour[] {
	return Array.from({ length: n }, (_, i) => ({
		time: iso(START + i * 3_600_000),
		temperature_c: 2,
		snowfall_cm: 0,
		rain_mm: 0,
		melt_cm: 0,
		snow_depth_cm: depth(i)
	}));
}

const melting = (i: number) => Math.max(0, 5 - i * 0.5);

describe('depthChart', () => {
	it('needs at least 2 points', () => {
		expect(depthChart([], null)).toBeNull();
		expect(
			depthChart(
				hours(1, () => 3),
				null
			)
		).toBeNull();
	});

	it('uses only the first 48 hours', () => {
		const c = depthChart(hours(72, melting), null);
		expect(c?.line.split('L')).toHaveLength(48);
		expect(c?.ticks.map((t) => t.x)).toEqual([0, 25.53, 51.06, 76.6, 100]);
	});

	it('draws the line and closes the area', () => {
		const c = depthChart(
			hours(2, (i) => (i === 0 ? 5 : 0)),
			null
		);
		expect(c?.line).toBe('M0,0L100,100');
		expect(c?.area).toBe('M0,0L100,100L100,100L0,100Z');
	});

	it('picks a nice max', () => {
		expect(niceMax(0)).toBe(2);
		expect(niceMax(2)).toBe(2);
		expect(niceMax(4.6)).toBe(5);
		expect(niceMax(12)).toBe(20);
		expect(niceMax(180)).toBe(200);
		expect(niceMax(240)).toBe(300);
		expect(depthChart(hours(48, melting), null)?.max).toBe(5);
	});

	it('places the 1 cm threshold', () => {
		expect(depthChart(hours(48, melting), null)?.thresholdY).toBe(80);
		expect(
			depthChart(
				hours(48, () => 0),
				null
			)?.thresholdY
		).toBe(50);
	});

	it('places the melt marker inside the window, and drops it outside', () => {
		const h = hours(48, melting);
		// Hour 9 (index 9) is Thu 23:00.
		expect(depthChart(h, iso(START + 9 * 3_600_000))?.meltX).toBe(19.15);
		expect(depthChart(h, '2026-12-10T21:30:00Z')?.meltX).toBe(19.15);
		expect(depthChart(h, iso(START + 60 * 3_600_000))?.meltX).toBeNull();
		expect(depthChart(h, null)?.meltX).toBeNull();
	});

	it('labels ticks, with primary ticks for mobile', () => {
		const c = depthChart(hours(48, melting), null);
		expect(c?.ticks).toEqual([
			{ x: 0, label: 'Now', primary: true },
			{ x: 25.53, label: 'Fri 02:00', primary: false },
			{ x: 51.06, label: 'Fri 14:00', primary: true },
			{ x: 76.6, label: 'Sat 02:00', primary: false },
			{ x: 100, label: 'Sat 13:00', primary: true }
		]);
	});

	it('handles a short window without duplicate ticks', () => {
		const c = depthChart(hours(13, melting), null);
		expect(c?.ticks.map((t) => t.label)).toEqual(['Now', 'Fri 02:00']);
		expect(c?.ticks.map((t) => t.primary)).toEqual([true, true]);
	});

	it('summarises for screen readers', () => {
		const h = hours(48, melting);
		expect(depthChart(h, iso(START + 9 * 3_600_000))?.summary).toBe(
			'Snow depth over the next 48 hours: from 5 cm to 0 cm, below 1 cm from Thu 23:00.'
		);
		expect(depthChart(h, null)?.summary).toBe(
			'Snow depth over the next 48 hours: from 5 cm to 0 cm.'
		);
	});
});
