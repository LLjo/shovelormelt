import type { ProjectedHour } from './api.ts';
import { dayClock, formatCm, parseTime } from './format.ts';

// Geometry for the snow-depth chart, in a 0..100 x 0..100 box with y pointing down.
// The SVG stretches it to any size; the labels are HTML positioned by percent.

export const WINDOW_HOURS = 48;
export const THRESHOLD_CM = 1;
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

const r2 = (n: number) => Math.round(n * 100) / 100;

export function niceMax(peak: number): number {
	return NICE_MAX.find((m) => m >= peak) ?? Math.ceil(peak / 100) * 100;
}

export function depthChart(hours: ProjectedHour[], meltBy: string | null): DepthChart | null {
	const points = hours.slice(0, WINDOW_HOURS);
	const first = points[0];
	const last = points[points.length - 1];
	if (points.length < 2 || !first || !last) return null;

	const lastIndex = points.length - 1;
	const max = niceMax(Math.max(...points.map((h) => h.snow_depth_cm)));
	const xAt = (i: number) => r2((i / lastIndex) * 100);
	const yAt = (cm: number) => r2(100 - (Math.min(Math.max(cm, 0), max) / max) * 100);

	const coords = points.map((h, i) => `${xAt(i)},${yAt(h.snow_depth_cm)}`);
	const line = `M${coords.join('L')}`;
	const area = `${line}L100,100L0,100Z`;

	let meltX: number | null = null;
	const melt = meltBy === null ? null : parseTime(meltBy);
	if (melt) {
		const index = points.findIndex((h) => {
			const t = parseTime(h.time);
			return t !== null && t.utcMs >= melt.utcMs;
		});
		if (index >= 0) meltX = xAt(index);
	}

	const ticks: Tick[] = [...TICK_INDICES.filter((i) => i < lastIndex), lastIndex].map((i) => ({
		x: xAt(i),
		label: i === 0 ? 'Now' : dayClock(points[i]?.time ?? ''),
		primary: i === 0 || i === 24 || i === lastIndex
	}));

	let summary = `Snow depth over the next ${points.length} hours: from ${formatCm(first.snow_depth_cm)} to ${formatCm(last.snow_depth_cm)}`;
	summary += meltX !== null && meltBy !== null ? `, below 1 cm from ${dayClock(meltBy)}.` : '.';

	return { area, line, max, thresholdY: yAt(THRESHOLD_CM), meltX, ticks, summary };
}
