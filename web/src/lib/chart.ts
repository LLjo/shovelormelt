import type { PlannedPass, ProjectedHour, SnowCondition } from './api.ts';
import { dayClock, dayClockAt, formatCm, parseTime, round2 } from './format.ts';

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

/** A shovel pass, numbered as in the plan. */
export interface PassMark {
	x: number;
	n: number;
	label: string;
}

/** A run of hours in one snow condition, for the band under the chart. */
export interface Band {
	x: number;
	width: number;
	condition: SnowCondition;
}

/** One point of the chart, for the hover readout and the table. */
export interface ChartPoint {
	x: number;
	label: string;
	cm: number;
	condition: SnowCondition | null;
	/** Effort to clear it at that hour; null for "now", which the projection does not price. */
	effort: number | null;
}

export interface DepthChart {
	area: string;
	line: string;
	max: number;
	thresholdY: number;
	meltX: number | null;
	passes: PassMark[];
	/** When the user cleared the snow: at the last point at or before it, or the left edge. */
	cleared: { x: number; label: string } | null;
	bands: Band[];
	points: ChartPoint[];
	ticks: Tick[];
	summary: string;
}

export interface ChartExtras {
	/** The verdict's plan, marked on the chart. */
	plan?: PlannedPass[];
	/** The verdict's condition now, for the "now" point. */
	nowCondition?: SnowCondition | null;
	/** When the user cleared the snow, as the verdict echoes it. */
	shoveledAt?: string | null;
}

interface Point {
	utcMs: number;
	offsetMinutes: number;
	cm: number;
	condition: SnowCondition | null;
	effort: number | null;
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
	nowCm: number | null = null,
	{ plan = [], nowCondition = null, shoveledAt = null }: ChartExtras = {}
): DepthChart | null {
	const points: Point[] = [];
	for (const h of hours.slice(0, WINDOW_HOURS)) {
		const t = parseTime(h.time);
		if (t) {
			points.push({ ...t, cm: h.snow_depth_cm, condition: h.condition, effort: h.shovel_effort });
		}
	}
	const firstHour = points[0];
	if (nowCm !== null && firstHour) {
		points.unshift({
			...firstHour,
			utcMs: firstHour.utcMs - HOUR_MS,
			cm: nowCm,
			condition: nowCondition,
			effort: null
		});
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

	/** The first point at or after `iso`, if the chart reaches it. */
	const indexOf = (iso: string): number | null => {
		const t = parseTime(iso);
		const index = t ? points.findIndex((p) => p.utcMs >= t.utcMs) : -1;
		return index >= 0 ? index : null;
	};

	let meltX: number | null = null;
	let meltLabel = '';
	const meltIndex = meltBy === null ? null : indexOf(meltBy);
	if (meltBy !== null && meltIndex !== null) {
		meltX = xAt(meltIndex);
		meltLabel = dayClock(meltBy);
	}

	const passes: PassMark[] = [];
	plan.forEach((pass, i) => {
		const index = indexOf(pass.at);
		if (index !== null) passes.push({ x: xAt(index), n: i + 1, label: dayClock(pass.at) });
	});

	// At the last point at or before it: "Now" for any time up to now.
	const clearedAt = shoveledAt === null ? null : parseTime(shoveledAt);
	const cleared =
		shoveledAt !== null && clearedAt
			? {
					x: xAt(
						Math.max(
							0,
							points.findLastIndex((p) => p.utcMs <= clearedAt.utcMs)
						)
					),
					label: dayClock(shoveledAt)
				}
			: null;

	const label = (p: Point, i: number) =>
		i === 0 && nowCm !== null ? 'Now' : dayClockAt(p.utcMs, p.offsetMinutes);
	const chartPoints = points.map((p, i) => ({
		x: xAt(i),
		label: label(p, i),
		cm: p.cm,
		condition: p.condition,
		effort: p.effort
	}));

	// Runs of neighbouring points in one condition; each point owns the half-hour either side.
	const runs: { from: number; to: number; condition: SnowCondition }[] = [];
	points.forEach((p, i) => {
		const last = runs[runs.length - 1];
		if (p.condition === null) return;
		if (last && last.condition === p.condition && last.to === i - 1) last.to = i;
		else runs.push({ from: i, to: i, condition: p.condition });
	});
	const edge = (i: number) => Math.min(100, Math.max(0, ((i - 0.5) / lastIndex) * 100));
	const bands: Band[] = runs.map((r) => ({
		x: round2(edge(r.from)),
		width: round2(edge(r.to + 1) - edge(r.from)),
		condition: r.condition
	}));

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
	summary += meltX !== null ? `, melted by ${meltLabel}.` : '.';
	if (passes.length > 0) {
		summary += ` Shovel at ${passes.map((p) => p.label).join(', then ')}.`;
	}
	if (cleared) summary += ` You cleared it ${cleared.label}.`;

	return {
		area,
		line,
		max,
		thresholdY: yAt(THRESHOLD_CM),
		meltX,
		passes,
		cleared,
		bands,
		points: chartPoints,
		ticks,
		summary
	};
}
