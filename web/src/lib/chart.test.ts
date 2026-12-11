import { describe, expect, it } from 'vitest';
import type { PlannedPass, ProjectedHour, Verdict } from './api.ts';
import { anchorAt, firstFreeze, niceMax, planChart, withPlan } from './chart.ts';

const START = Date.UTC(2026, 11, 10, 13); // Thu 14:00 at +01:00, the first projected hour

function iso(ms: number, offsetMinutes = 60): string {
	const t = new Date(ms + offsetMinutes * 60_000);
	const p = (n: number) => String(n).padStart(2, '0');
	const sign = offsetMinutes < 0 ? '-' : '+';
	const o = Math.abs(offsetMinutes);
	const zone = `${sign}${p(Math.floor(o / 60))}:${p(o % 60)}`;
	return `${t.getUTCFullYear()}-${p(t.getUTCMonth() + 1)}-${p(t.getUTCDate())}T${p(t.getUTCHours())}:00:00${zone}`;
}

function hours(n: number, depth: (i: number) => number, offsetMinutes = 60): ProjectedHour[] {
	return Array.from({ length: n }, (_, i) => ({
		time: iso(START + i * 3_600_000, offsetMinutes),
		temperature_c: 2,
		snowfall_cm: 0,
		rain_mm: 0,
		melt_cm: 0,
		snow_depth_cm: depth(i),
		swe_kg_m2: depth(i) * 2,
		condition: depth(i) > 0 ? 'wet' : null,
		shovel_effort: depth(i) >= 1 ? 15 + depth(i) * 3 : 0
	}));
}

const verdict = (over: Partial<Verdict> = {}, offsetMinutes = 60): Verdict => ({
	latitude: 59.33,
	longitude: 18.07,
	generated_at: iso(START - 3_600_000 + 20 * 60_000, offsetMinutes),
	verdict: 'shovel_later',
	plan: [],
	snow_condition_now: 'powder',
	alternatives: [],
	melt_by: null,
	snowfall: [],
	confidence: 1,
	current_snow_cm: 5,
	new_snow_next_24h_cm: 0,
	shoveled_at: null,
	reason: '',
	...over
});

const pass = (hour: number, minutes = 30, offsetMinutes = 60): PlannedPass => ({
	at: iso(START + hour * 3_600_000, offsetMinutes),
	expected_effort: minutes,
	depth_cm: 5,
	condition: 'wet',
	snow_stops: false
});

const growing = (i: number) => 5 + i * 0.5;

describe('planChart', () => {
	it('needs at least one projected hour', () => {
		expect(planChart(verdict(), [])).toBeNull();
	});

	it('picks a nice max with room above the peak', () => {
		expect(niceMax(0)).toBe(2);
		expect(niceMax(4.6)).toBe(5);
		expect(niceMax(12)).toBe(20);
		expect(niceMax(240)).toBe(300);
		// 5 cm * 1.15 is over 5.
		expect(
			planChart(
				verdict(),
				hours(2, () => 5)
			)?.max
		).toBe(10);
	});

	it('draws "now" an hour before the first projected hour, over a 48 h window', () => {
		const c = planChart(verdict(), hours(72, growing));
		expect(c?.windowHours).toBe(48);
		// Now, then 48 hours: 49 points, the last at the right edge.
		expect(c?.leave.split('L')).toHaveLength(49);
		expect(c?.points).toHaveLength(49);
		expect(c?.points.at(-1)?.x).toBe(100);
		expect(c?.points[0]).toEqual({ x: 0, label: 'Now', cm: 5, condition: 'powder', effort: null });
		expect(c?.points[1]).toMatchObject({ x: 2.08, label: 'Thu 14:00', cm: 5, effort: 30 });
	});

	it('clips to 30 hours for a phone', () => {
		const c = planChart(verdict(), hours(72, growing), 30);
		expect(c?.windowHours).toBe(30);
		expect(c?.leave.split('L')).toHaveLength(31);
		expect(c?.points.at(-1)?.x).toBe(100);
		// 5 + 29 * 0.5 = 19.5 at the end; the 48 h peak would be 28.5.
		expect(c?.max).toBe(50);
		expect(c?.parts.reduce((sum, p) => sum + p.hours, 0)).toBe(30);
		expect(c?.summary).toContain('over the next 30 hours');
	});

	it('draws the plan as a line that drops to 0 at each pass', () => {
		const c = planChart(verdict({ plan: [pass(9), pass(19)] }), hours(48, growing));
		// Hour 9 is point 10 (x 20.83, 10 cm of 20 max); it drops to 0 there, then grows from 0.
		const cm = (n: number) => 100 - (n / 50) * 100;
		expect(c?.max).toBe(50);
		expect(c?.hasPlan).toBe(true);
		expect(c?.line.startsWith(`M0 ${cm(5)} L2.08 ${cm(5)}`)).toBe(true);
		expect(c?.line).toContain(`L20.83 ${cm(9.5)} L20.83 100 L22.92 ${cm(0.5)}`);
		// The leave-it line keeps rising.
		expect(c?.leave).toContain(`L22.92 ${cm(10)}`);
		expect(c?.area).toBe(`${c?.line} L100 100 L0 100 Z`);
	});

	it('is the leave-it line when there is no plan', () => {
		const c = planChart(verdict(), hours(48, growing));
		expect(c?.hasPlan).toBe(false);
		expect(c?.line).toBe(c?.leave);
		expect(c?.passes).toEqual([]);
	});

	it('withPlan starts over from what lies at the pass', () => {
		expect(withPlan([0, 50, 100], [4, 6, 9], [1])).toEqual([
			[0, 4],
			[50, 6],
			[50, 0],
			[100, 3]
		]);
		// A pass at "now" drops to 0 at the left edge.
		expect(withPlan([0, 100], [4, 6], [0])).toEqual([
			[0, 4],
			[0, 0],
			[100, 2]
		]);
	});

	it('marks each pass with its time and minutes, and drops one beyond the window', () => {
		const c = planChart(
			verdict({ plan: [pass(-1, 50), pass(9, 28), pass(60)] }),
			hours(48, growing)
		);
		expect(c?.passes).toEqual([
			{ x: 0, anchor: 'start', time: 'now', minutes: '50 min' },
			{ x: 20.83, anchor: 'center', time: '23:00', minutes: '30 min' }
		]);
		expect(c?.summary).toBe(
			'Snow on the driveway over the next 48 hours: 5 cm now, shovel now and 23:00.'
		);
	});

	it('names another day on a callout, short', () => {
		const c = planChart(verdict({ plan: [pass(18)] }), hours(48, growing));
		expect(c?.passes[0]).toMatchObject({ time: 'Fri 08:00' });
	});

	it('anchors a callout left under 12 %, right over 88 %, else centre', () => {
		expect(anchorAt(0)).toBe('start');
		expect(anchorAt(11.9)).toBe('start');
		expect(anchorAt(12)).toBe('center');
		expect(anchorAt(88)).toBe('center');
		expect(anchorAt(88.1)).toBe('end');
		const c = planChart(verdict({ plan: [pass(44)] }), hours(48, growing));
		expect(c?.passes[0]?.anchor).toBe('end');
	});

	it('marks when the snow is gone, inside the window only', () => {
		const h = hours(48, (i) => Math.max(0, 5 - i * 0.5));
		const gone = (at: string | null) => planChart(verdict({ melt_by: at }), h)?.gone;
		expect(gone(iso(START + 9 * 3_600_000))).toEqual({
			x: 20.83,
			anchor: 'center',
			time: '23:00',
			minutes: null
		});
		expect(gone(iso(START + 60 * 3_600_000))).toBeNull();
		expect(gone(null)).toBeNull();
		expect(planChart(verdict({ melt_by: iso(START + 9 * 3_600_000) }), h)?.summary).toContain(
			'all gone by 23:00'
		);
	});

	it('shows the snow spells and the rain', () => {
		const h = hours(48, growing).map((x, i) => ({ ...x, rain_mm: i >= 4 && i <= 6 ? 1 : 0 }));
		const c = planChart(
			verdict({
				snowfall: [
					// From before now, to 18:00: clipped at the left edge.
					{
						from: iso(START - 5 * 3_600_000),
						until: iso(START + 4 * 3_600_000),
						snowfall_cm: 3,
						depth_cm: 3
					},
					// Still falling when the forecast ends.
					{ from: iso(START + 40 * 3_600_000), until: null, snowfall_cm: 3, depth_cm: 3 }
				]
			}),
			h
		);
		expect(c?.weather).toEqual([
			{ kind: 'snow', x: 0, width: 10.42 },
			{ kind: 'snow', x: 85.42, width: 14.58 },
			{ kind: 'rain', x: 9.38, width: 6.25 }
		]);
	});

	it('shades the nights and names the day parts at the location offset', () => {
		const parts = (offsetMinutes: number) =>
			planChart(verdict({}, offsetMinutes), hours(48, growing, offsetMinutes))?.parts.map(
				(p) => `${p.label}${p.night ? '*' : ''} ${p.hours}`
			);
		// The window starts at Thu 13:00 at +01:00.
		expect(parts(60)).toEqual(['Today 5', 'Tonight* 12', 'Tomorrow 12', 'Night* 12', 'Sat 7']);
		// The same instants at -05:00 start at Thu 07:00.
		expect(parts(-300)).toEqual(['Today 11', 'Tonight* 12', 'Tomorrow 12', 'Night* 12', 'Sat 1']);
		const first = planChart(verdict(), hours(48, growing))?.parts;
		expect(first?.map((p) => p.x)).toEqual([0, 10.42, 35.42, 60.42, 85.42]);
		expect(first?.map((p) => p.width)).toEqual([10.42, 25, 25, 25, 14.58]);
	});

	it('calls the night before the morning "Night"', () => {
		const early = (offsetMinutes: number) =>
			planChart(verdict({}, offsetMinutes), hours(48, growing, offsetMinutes))?.parts.map(
				(p) => p.label
			);
		// Thu 01:00 local: the rest of the night, then the day.
		expect(early(-660)).toEqual(['Night', 'Today', 'Tonight', 'Tomorrow', 'Night']);
		// Thu 15:00 local: the window reaches Sat.
		expect(early(180)).toEqual(['Today', 'Tonight', 'Tomorrow', 'Night', 'Sat']);
	});

	it('labels the clock every 6 hours, with the 12 h ones primary', () => {
		const c = planChart(verdict(), hours(48, growing));
		expect(c?.ticks.slice(0, 4)).toEqual([
			{ x: 10.42, label: '18:00', primary: false },
			{ x: 22.92, label: '00:00', primary: true },
			{ x: 35.42, label: '06:00', primary: false },
			{ x: 47.92, label: '12:00', primary: true }
		]);
		expect(c?.ticks.map((t) => t.label)).toEqual([
			'18:00',
			'00:00',
			'06:00',
			'12:00',
			'18:00',
			'00:00',
			'06:00'
		]);
	});

	it('notes where the snow freezes, once', () => {
		const h = hours(48, growing).map((x, i) => ({
			...x,
			condition: i < 10 ? ('wet' as const) : i < 14 ? ('crust' as const) : ('wet' as const)
		}));
		const c = planChart(verdict(), h);
		expect(c?.notes).toEqual([{ x: 22.92, anchor: 'center', text: 'Freezes' }]);
		expect(planChart(verdict(), hours(48, growing))?.notes).toEqual([]);
	});

	it('firstFreeze needs a change from something softer, after the time given', () => {
		const h = hours(6, growing).map((x, i) => ({
			...x,
			condition: i < 2 ? ('slush' as const) : ('ice' as const)
		}));
		expect(firstFreeze(h, 'powder')?.time).toBe(h[2]?.time);
		expect(firstFreeze(h, 'powder', START + 5 * 3_600_000)).toBeNull();
		expect(firstFreeze(h, 'ice')).not.toBeNull();
		expect(firstFreeze(h.slice(2), 'ice')).toBeNull();
		expect(firstFreeze(h.slice(2), null)).toBeNull();
	});

	it('puts the "now" dot at the current depth', () => {
		const c = planChart(
			verdict({ current_snow_cm: 4 }),
			hours(48, () => 8)
		);
		expect(c?.now).toEqual({ y: 60, label: 'Now 4 cm' });
	});
});
