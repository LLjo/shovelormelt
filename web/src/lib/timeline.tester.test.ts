import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { isForecast, isVerdict, type Forecast, type Verdict } from './api.ts';
import { timeline } from './timeline.ts';

// Tester's probes of timeline(): not keyed on the scenario's dates or offset, odd shapes.
const SNAPSHOT = JSON.parse(
	readFileSync(new URL('../../scripts/mock-scenarios.json', import.meta.url), 'utf8')
) as { scenarios: Record<string, { verdict: Verdict; forecast: Forecast }> };

const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?(Z|[+-]\d{2}:\d{2})$/;
/** `v` with every timestamp moved by `ms`, the offset rewritten to `offset` (e.g. `-07:00`). */
function move<T>(v: T, ms: number, offsetMin: number): T {
	const walk = (x: unknown): unknown => {
		if (Array.isArray(x)) return x.map(walk);
		if (x && typeof x === 'object')
			return Object.fromEntries(Object.entries(x).map(([k, y]) => [k, walk(y)]));
		if (typeof x === 'string' && TIME.test(x)) {
			const t = Date.parse(x) + ms;
			if (x.endsWith('Z')) return new Date(t).toISOString().replace(/\.\d{3}Z$/, 'Z');
			const l = new Date(t + offsetMin * 60_000).toISOString().slice(0, 19);
			const s = offsetMin < 0 ? '-' : '+';
			const a = Math.abs(offsetMin);
			const p = (n: number) => String(n).padStart(2, '0');
			return `${l}${s}${p(Math.floor(a / 60))}:${p(a % 60)}`;
		}
		return x;
	};
	return walk(v) as T;
}

const text = (name: string, ms: number, off: number) => {
	const s = SNAPSHOT.scenarios[name]!;
	const v = move(s.verdict, ms, off);
	const f = move(s.forecast, ms, off);
	expect(isVerdict(v)).toBe(true);
	expect(isForecast(f)).toBe(true);
	return timeline(v, f.hourly_projection).map((x) => `${x.day} ${x.time} ${x.text}`);
};

describe('timeline is not keyed on the fixture date or offset', () => {
	for (const name of Object.keys(SNAPSHOT.scenarios)) {
		it(`${name}: same steps 100 days later at -07:00 shifted by the offset difference`, () => {
			const base = text(name, 0, 60);
			// Moving the instant by (60 - (-420)) min keeps the same local wall-clock times.
			const moved = text(name, 100 * 86_400_000 + 480 * 60_000, -420);
			// "Fri"/"Sat" names differ by weekday only for >1 day steps; compare without day names.
			const strip = (a: string[]) => a.map((s) => s.replace(/^(Tomorrow|[A-Z][a-z]{2})? /, ''));
			expect(strip(moved)).toEqual(strip(base));
		});
	}
});
