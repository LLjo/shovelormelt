import type { PlannedPass, ProjectedHour, SnowCondition, Verdict } from './api.ts';
import {
	clock,
	dayClock,
	dayClockAt,
	formatCm,
	parseTime,
	passTimes,
	relativeDay,
	roughMinutes,
	round2,
	startedBy
} from './format.ts';

// Geometry for the snow chart, in a 0..100 x 0..100 box with y pointing down. The SVG stretches
// it to any size; the labels are HTML positioned by percent. x is time: 0 is now, 100 is the end
// of the window.

export const WINDOW_HOURS = 48;
/** A phone shows fewer hours, so the first ones are not squeezed into a corner. */
export const PHONE_WINDOW_HOURS = 30;
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;
const NICE_MAX = [2, 5, 10, 20, 50, 100, 200];
/** Nights run from 18:00 to 06:00 local. */
const NIGHT_FROM = 18;
const NIGHT_TO = 6;
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const FROZEN: (SnowCondition | null)[] = ['crust', 'ice'];

export type Anchor = 'start' | 'center' | 'end';

/** Left-align a label near the left edge, right-align near the right edge, else centre it. */
export function anchorAt(x: number): Anchor {
	return x < 12 ? 'start' : x > 88 ? 'end' : 'center';
}

/** A label above the plot: a shovel time with its minutes, or "Gone". */
export interface Callout {
	x: number;
	anchor: Anchor;
	/** `"15:00"`, `"now"`, `"tomorrow 07:00"`. */
	time: string;
	/** `"30 min"`; null for "Gone". */
	minutes: string | null;
}

/** A spell of snow or rain, as a bar under the callouts. */
export interface Weather {
	x: number;
	width: number;
	kind: 'snow' | 'rain';
}

/** Today, tonight, tomorrow: a stretch of the window with a name; nights are shaded. */
export interface DayPart {
	x: number;
	width: number;
	/** How many hours wide, to hide the name on a phone when it does not fit. */
	hours: number;
	label: string;
	night: boolean;
}

export interface Tick {
	x: number;
	label: string;
	/** Every 12 h; the others are hidden on a narrow chart. */
	primary: boolean;
}

export interface Note {
	x: number;
	anchor: Anchor;
	text: string;
}

/** One point of the chart, for the hover readout and the table. */
export interface ChartPoint {
	x: number;
	label: string;
	cm: number;
	condition: SnowCondition | null;
	/** Minutes to clear it at that hour; null for "now", which the projection does not price. */
	effort: number | null;
}

export interface PlanChart {
	windowHours: number;
	/** The top of the y axis, in cm. */
	max: number;
	/** Snow if you shovel: the line, and the fill under it. Equals `leave` with no plan. */
	line: string;
	area: string;
	/** Snow if you leave it. */
	leave: string;
	hasPlan: boolean;
	/** The dot at the left edge: `y` is percent from the top. */
	now: { y: number; label: string };
	passes: Callout[];
	gone: Callout | null;
	weather: Weather[];
	parts: DayPart[];
	notes: Note[];
	ticks: Tick[];
	points: ChartPoint[];
	summary: string;
}

interface Point {
	utcMs: number;
	offsetMinutes: number;
	cm: number;
	condition: SnowCondition | null;
	effort: number | null;
}

/** `"15:00"` today, `"Fri 07:00"` another day: short, for a label on the chart. */
function chartClock(iso: string, generatedAt: string): string {
	return relativeDay(iso, generatedAt) === '' ? clock(iso) : dayClock(iso);
}

export function niceMax(peak: number): number {
	return NICE_MAX.find((m) => m >= peak) ?? Math.ceil(peak / 100) * 100;
}

/**
 * The first hour whose snow is crust or ice after being something else, if nobody shovels:
 * "it freezes". `before` is the condition ahead of the first hour; only hours after `afterMs`
 * count.
 */
export function firstFreeze(
	hours: ProjectedHour[],
	before: SnowCondition | null,
	afterMs = -Infinity
): ProjectedHour | null {
	let prev = before;
	for (const h of hours) {
		const t = parseTime(h.time);
		if (
			t !== null &&
			t.utcMs > afterMs &&
			FROZEN.includes(h.condition) &&
			prev !== null &&
			!FROZEN.includes(prev)
		) {
			return h;
		}
		prev = h.condition;
	}
	return null;
}

/**
 * The depth if the passes are shovelled: after each pass it is what fell since, so the line
 * drops straight to 0 at the pass. A drawing of the plan, not an engine projection: it takes
 * the leave-it depths and subtracts the depth at the last pass, which is close because the
 * snow that is left alone melts and settles about the same either way. `passAt` are indices
 * into `xs`/`cms`.
 */
export function withPlan(xs: number[], cms: number[], passAt: number[]): [number, number][] {
	const out: [number, number][] = [];
	let base = 0;
	cms.forEach((cm, i) => {
		const x = xs[i] ?? 0;
		if (passAt.includes(i)) {
			out.push([x, Math.max(0, cm - base)]);
			base = cm;
		}
		out.push([x, Math.max(0, cm - base)]);
	});
	return out;
}

/** Day parts across `[startMs, endMs]`, named for the day of `startMs` at `offsetMinutes`. */
function dayParts(startMs: number, endMs: number, offsetMinutes: number): DayPart[] {
	const shift = offsetMinutes * 60_000;
	const start = startMs + shift;
	const end = endMs + shift;
	const startDay = Math.floor(start / DAY_MS);
	const edges = [start];
	for (let d = startDay; d * DAY_MS < end; d++) {
		for (const h of [NIGHT_TO, NIGHT_FROM]) {
			const at = d * DAY_MS + h * HOUR_MS;
			if (at > start && at < end) edges.push(at);
		}
	}
	edges.push(end);
	const span = end - start;
	const parts: DayPart[] = [];
	for (let i = 0; i < edges.length - 1; i++) {
		const from = edges[i] ?? start;
		const to = edges[i + 1] ?? end;
		const day = Math.floor(from / DAY_MS);
		const hourOfDay = (from - day * DAY_MS) / HOUR_MS;
		const night = hourOfDay >= NIGHT_FROM || hourOfDay < NIGHT_TO;
		const date = night && hourOfDay < NIGHT_TO ? day - 1 : day;
		const ahead = date - startDay;
		const label = night
			? ahead === 0
				? 'Tonight'
				: 'Night'
			: ahead === 0
				? 'Today'
				: ahead === 1
					? 'Tomorrow'
					: (WEEKDAYS[new Date(from).getUTCDay()] ?? '');
		parts.push({
			x: round2(((from - start) / span) * 100),
			width: round2(((to - from) / span) * 100),
			hours: (to - from) / HOUR_MS,
			label,
			night
		});
	}
	return parts;
}

/** Time labels every 6 hours on the local clock: `"12:00"`. */
function ticks(startMs: number, endMs: number, offsetMinutes: number): Tick[] {
	const shift = offsetMinutes * 60_000;
	const span = endMs - startMs;
	const out: Tick[] = [];
	const first = Math.ceil((startMs + shift) / (6 * HOUR_MS)) * 6 * HOUR_MS;
	for (let at = first; at < endMs + shift; at += 6 * HOUR_MS) {
		const x = round2(((at - shift - startMs) / span) * 100);
		if (x < 3 || x > 97) continue;
		const hh = new Date(at).getUTCHours();
		out.push({ x, label: `${String(hh).padStart(2, '0')}:00`, primary: hh % 12 === 0 });
	}
	return out;
}

/** Runs of hours with rain, each hour owning the half-hour either side. */
function rainRuns(hours: ProjectedHour[]): [number, number][] {
	const runs: [number, number][] = [];
	let open: [number, number] | null = null;
	for (const h of hours) {
		const t = parseTime(h.time);
		if (!t || h.rain_mm < 0.1) {
			open = null;
			continue;
		}
		if (open) open[1] = t.utcMs + HOUR_MS / 2;
		else runs.push((open = [t.utcMs - HOUR_MS / 2, t.utcMs + HOUR_MS / 2]));
	}
	return runs;
}

/**
 * The chart for the next `windowHours` hours: the first projected hour is up to an hour
 * ahead (each depth is at the END of its hour), so "now" is drawn one hour before it.
 */
export function planChart(
	v: Verdict,
	allHours: ProjectedHour[],
	windowHours: number = WINDOW_HOURS
): PlanChart | null {
	const hours = allHours.slice(0, windowHours);
	const points: Point[] = [];
	for (const h of hours) {
		const t = parseTime(h.time);
		if (t) {
			points.push({ ...t, cm: h.snow_depth_cm, condition: h.condition, effort: h.shovel_effort });
		}
	}
	const firstHour = points[0];
	if (!firstHour) return null;
	const origin = firstHour.utcMs - HOUR_MS;
	const windowMs = windowHours * HOUR_MS;
	const end = origin + windowMs;
	const offset = firstHour.offsetMinutes;
	points.unshift({
		...firstHour,
		utcMs: origin,
		cm: v.current_snow_cm,
		condition: v.snow_condition_now,
		effort: null
	});

	const xOf = (ms: number) => round2(Math.min(100, Math.max(0, ((ms - origin) / windowMs) * 100)));
	const xs = points.map((p) => xOf(p.utcMs));
	const max = niceMax(Math.max(...points.map((p) => p.cm)) * 1.15);
	const yOf = (cm: number) => round2(100 - (Math.min(Math.max(cm, 0), max) / max) * 100);
	const path = (pts: [number, number][]) =>
		pts.map(([x, cm], i) => `${i ? 'L' : 'M'}${x} ${yOf(cm)}`).join(' ');

	// The first point at or after each pass; a pass that has begun is at the left edge.
	const planned: { pass: PlannedPass; index: number }[] = [];
	for (const pass of v.plan) {
		const t = parseTime(pass.at);
		const index = t ? points.findIndex((p) => p.utcMs >= t.utcMs) : -1;
		if (index >= 0) planned.push({ pass, index });
	}
	const hasPlan = planned.length > 0;
	const leave = path(points.map((p, i) => [xs[i] ?? 0, p.cm]));
	const line = hasPlan
		? path(
				withPlan(
					xs,
					points.map((p) => p.cm),
					planned.map((p) => p.index)
				)
			)
		: leave;

	const passes: Callout[] = planned.map(({ pass, index }) => {
		const x = xs[index] ?? 0;
		return {
			x,
			anchor: anchorAt(x),
			time: startedBy(pass.at, v.generated_at) ? 'now' : chartClock(pass.at, v.generated_at),
			minutes: roughMinutes(pass.expected_effort)
		};
	});

	const meltAt = v.melt_by === null ? null : parseTime(v.melt_by);
	let gone: Callout | null = null;
	if (v.melt_by !== null && meltAt && meltAt.utcMs <= end) {
		const x = xOf(meltAt.utcMs);
		gone = {
			x,
			anchor: anchorAt(x),
			time: chartClock(v.melt_by, v.generated_at),
			minutes: null
		};
	}

	const weather: Weather[] = [];
	const bar = (kind: Weather['kind'], from: number, to: number) => {
		const a = Math.max(from, origin);
		const b = Math.min(to, end);
		if (b > a) weather.push({ kind, x: xOf(a), width: round2(((b - a) / windowMs) * 100) });
	};
	for (const s of v.snowfall) {
		const from = parseTime(s.from);
		const until = s.until === null ? { utcMs: end } : parseTime(s.until);
		if (from && until) bar('snow', from.utcMs, until.utcMs);
	}
	for (const [from, to] of rainRuns(hours)) bar('rain', from, to);

	const notes: Note[] = [];
	const frozen = firstFreeze(hours, v.snow_condition_now);
	const frozenAt = frozen ? parseTime(frozen.time) : null;
	if (frozenAt) {
		const x = xOf(frozenAt.utcMs);
		notes.push({ x, anchor: anchorAt(x), text: 'Freezes' });
	}

	const chartPoints: ChartPoint[] = points.map((p, i) => ({
		x: xs[i] ?? 0,
		label: i === 0 ? 'Now' : dayClockAt(p.utcMs, p.offsetMinutes),
		cm: p.cm,
		condition: p.condition,
		effort: p.effort
	}));

	let summary = `Snow on the driveway over the next ${windowHours} hours: ${formatCm(v.current_snow_cm)} now`;
	if (hasPlan) {
		summary += `, shovel ${passTimes(
			planned.map((p) => p.pass),
			v.generated_at
		)}`;
	}
	if (gone) summary += `, all gone by ${gone.time}`;
	summary += '.';

	return {
		windowHours,
		max,
		line,
		area: `${line} L100 100 L0 100 Z`,
		leave,
		hasPlan,
		now: { y: yOf(v.current_snow_cm), label: `Now ${formatCm(v.current_snow_cm)}` },
		passes,
		gone,
		weather,
		parts: dayParts(origin, end, offset),
		notes,
		ticks: ticks(origin, end, offset),
		points: chartPoints,
		summary
	};
}
