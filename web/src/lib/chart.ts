import type { ProjectedHour } from './api.ts';
import { dayClockAt, formatCm, parseTime, round2 } from './format.ts';

// Geometry for the snow-depth chart, in a 0..100 x 0..100 box with y pointing down.
// The SVG stretches it to any size; the labels are HTML positioned by percent.

export const WINDOW_HOURS = 48;
export const THRESHOLD_CM = 1;
const HOUR_MS = 3_600_000;
const NICE_MAX = [2, 5, 10, 20, 50, 100, 200];
const TICK_INDICES = [0, 12, 24, 36];

export interface Tick {
	x: number;
	label: string;
	/** Shown on narrow screens too. */
	primary: boolean;
}

export interface DepthChart {
	area: string;
	line: string;
	max: number;
	thresholdY: number;
	meltX: number | null;
	ticks: Tick[];
	summary: string;
}

interface Point {
	utcMs: number;
	offsetMinutes: number;
	cm: number;
}

export function niceMax(peak: number): number {
	return NICE_MAX.find((m) => m >= peak) ?? Math.ceil(peak / 100) * 100;
}

/**
 * The chart for the next 48 hours. Each projected hour is the depth at the END of that hour,
 * so the first one is up to an hour ahead; `nowCm` (the verdict's current depth) is drawn one
 * hour before it as "Now".
 */
export function depthChart(
	hours: ProjectedHour[],
	meltBy: string | null,
	nowCm: number | null = null
): DepthChart | null {
	const points: Point[] = [];
	for (const h of hours.slice(0, WINDOW_HOURS)) {
		const t = parseTime(h.time);
		if (t) points.push({ ...t, cm: h.snow_depth_cm });
	}
	const firstHour = points[0];
	if (nowCm !== null && firstHour) {
		points.unshift({ ...firstHour, utcMs: firstHour.utcMs - HOUR_MS, cm: nowCm });
	}
	const first = points[0];
	const last = points[points.length - 1];
	if (points.length < 2 || !first || !last) return null;

	const lastIndex = points.length - 1;
	const max = niceMax(Math.max(...points.map((p) => p.cm)));
	const xAt = (i: number) => round2((i / lastIndex) * 100);
	const yAt = (cm: number) => round2(100 - (Math.min(Math.max(cm, 0), max) / max) * 100);

	const coords = points.map((p, i) => `${xAt(i)},${yAt(p.cm)}`);
	const line = `M${coords.join('L')}`;
	const area = `${line}L100,100L0,100Z`;

	let meltX: number | null = null;
	let meltLabel = '';
	const melt = meltBy === null ? null : parseTime(meltBy);
	if (melt) {
		const index = points.findIndex((p) => p.utcMs >= melt.utcMs);
		if (index >= 0) {
			meltX = xAt(index);
			meltLabel = dayClockAt(melt.utcMs, melt.offsetMinutes);
		}
	}

	const ticks: Tick[] = [...TICK_INDICES.filter((i) => i < lastIndex), lastIndex].map((i) => {
		const p = points[i];
		return {
			x: xAt(i),
			label: i === 0 ? 'Now' : p ? dayClockAt(p.utcMs, p.offsetMinutes) : '',
			primary: i === 0 || i === 24 || i === lastIndex
		};
	});

	const span = Math.round((last.utcMs - first.utcMs) / HOUR_MS) + (nowCm === null ? 1 : 0);
	let summary = `Snow depth over the next ${span} hours: from ${formatCm(first.cm)} to ${formatCm(last.cm)}`;
	summary += meltX !== null ? `, below 1 cm from ${meltLabel}.` : '.';

	return { area, line, max, thresholdY: yAt(THRESHOLD_CM), meltX, ticks, summary };
}
