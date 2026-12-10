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
		snow_depth_cm: depth(i),
		swe_kg_m2: depth(i) * 2,
		condition: depth(i) > 0 ? (i < 4 ? 'powder' : 'wet') : null,
		shovel_effort: depth(i) >= 1 ? 15 + depth(i) * 3 : 0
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
			'Snow depth over the next 48 hours: from 5 cm to 0 cm, melted by Thu 23:00.'
		);
		expect(depthChart(h, null)?.summary).toBe(
			'Snow depth over the next 48 hours: from 5 cm to 0 cm.'
		);
	});

	it('draws the current depth as "Now", an hour before the first projected hour', () => {
		const c = depthChart(hours(72, melting), null, 5.4);
		// 1 "now" point + 48 hours, so the window spans exactly 48 h.
		expect(c?.line.split('L')).toHaveLength(49);
		expect(c?.line.startsWith('M0,0L')).toBe(false);
		expect(c?.max).toBe(10);
		expect(c?.ticks).toEqual([
			{ x: 0, label: 'Now', primary: true },
			{ x: 25, label: 'Fri 01:00', primary: false },
			{ x: 50, label: 'Fri 13:00', primary: true },
			{ x: 75, label: 'Sat 01:00', primary: false },
			{ x: 100, label: 'Sat 13:00', primary: true }
		]);
		expect(c?.summary).toBe('Snow depth over the next 48 hours: from 5.4 cm to 0 cm.');
	});

	it('places the melt marker with a "now" point', () => {
		const h = hours(48, melting);
		// Hour index 9 becomes point index 10 of 49.
		expect(depthChart(h, iso(START + 9 * 3_600_000), 5)?.meltX).toBe(20.83);
	});

	it('draws "now" plus a single projected hour', () => {
		expect(
			depthChart(
				hours(1, () => 0),
				null,
				5
			)?.line
		).toBe('M0,0L100,100');
		expect(depthChart([], null, 3)).toBeNull();
	});

	it('marks each pass of the plan, numbered, with the time', () => {
		const h = hours(48, melting);
		const pass = (i: number) => ({
			at: iso(START + i * 3_600_000),
			expected_effort: 20,
			depth_cm: 3,
			condition: 'powder' as const,
			snow_stops: false
		});
		const c = depthChart(h, null, 5, { plan: [pass(-1), pass(9), pass(60)] });
		// The pass now sits on "now"; the one beyond the window is dropped.
		expect(c?.passes).toEqual([
			{ x: 0, n: 1, label: 'Thu 13:00' },
			{ x: 20.83, n: 2, label: 'Thu 23:00' }
		]);
		expect(c?.summary).toContain('Shovel at Thu 13:00, then Thu 23:00.');
	});

	it('marks the user\'s clearing apart from the passes, at "now" for any time up to now', () => {
		const h = hours(48, melting);
		const c = depthChart(h, null, 0, { shoveledAt: '2026-12-10T08:00:00+01:00' });
		expect(c?.cleared).toEqual({ x: 0, label: 'Thu 08:00' });
		expect(c?.passes).toEqual([]);
		expect(c?.summary).toContain('You cleared it Thu 08:00.');
		// Inside the chart, it goes at the last point at or before it.
		const later = depthChart(h, null, 0, { shoveledAt: '2026-12-10T16:30:00+01:00' });
		expect(later?.cleared?.x).toBe(6.25);
		expect(depthChart(h, null, 0)?.cleared).toBeNull();
		expect(depthChart(h, null, 0, { shoveledAt: 'garbage' })?.cleared).toBeNull();
	});

	it('bands the hours by condition, merging neighbours', () => {
		const c = depthChart(hours(48, melting), null, 5, { nowCondition: 'powder' });
		// Powder for "now" and hours 0-3, wet for 4-9, bare after.
		expect(c?.bands).toEqual([
			{ x: 0, width: 9.38, condition: 'powder' },
			{ x: 9.38, width: 12.5, condition: 'wet' }
		]);
	});

	it('keeps each point for the readout', () => {
		const c = depthChart(hours(48, melting), null, 5, { nowCondition: 'powder' });
		expect(c?.points[0]).toEqual({ x: 0, label: 'Now', cm: 5, condition: 'powder', effort: null });
		expect(c?.points[1]).toEqual({
			x: 2.08,
			label: 'Thu 14:00',
			cm: 5,
			condition: 'powder',
			effort: 30
		});
		expect(c?.points).toHaveLength(49);
	});
});
