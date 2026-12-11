import type { PlannedPass, SnowCondition, Verdict } from './api.ts';

// Times are shown in the location's own time, taken from the offset in the API's strings.
// The browser's time zone is never used.

const DAY_MS = 86_400_000;
const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

export interface ParsedTime {
	utcMs: number;
	offsetMinutes: number;
}

const ISO_RE =
	/^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2})(?:\.\d+)?)?(Z|[+-]\d{2}:\d{2})$/;

/** Parses an RFC 3339 time ending in `Z` or `±HH:MM`. */
export function parseTime(iso: string): ParsedTime | null {
	const m = ISO_RE.exec(iso);
	if (!m) return null;
	const [, y, mo, d, h, mi, s, zone] = m;
	if (!y || !mo || !d || !h || !mi || !zone) return null;
	let offsetMinutes = 0;
	if (zone !== 'Z') {
		const sign = zone.startsWith('-') ? -1 : 1;
		offsetMinutes = sign * (Number(zone.slice(1, 3)) * 60 + Number(zone.slice(4, 6)));
	}
	const localMs = Date.UTC(
		Number(y),
		Number(mo) - 1,
		Number(d),
		Number(h),
		Number(mi),
		Number(s ?? 0)
	);
	if (!Number.isFinite(localMs)) return null;
	return { utcMs: localMs - offsetMinutes * 60_000, offsetMinutes };
}

export interface LocalParts {
	y: number;
	m: number;
	d: number;
	/** 0 = Sunday. */
	weekday: number;
	hh: number;
	mm: number;
}

export function localParts(utcMs: number, offsetMinutes: number): LocalParts {
	const t = new Date(utcMs + offsetMinutes * 60_000);
	return {
		y: t.getUTCFullYear(),
		m: t.getUTCMonth() + 1,
		d: t.getUTCDate(),
		weekday: t.getUTCDay(),
		hh: t.getUTCHours(),
		mm: t.getUTCMinutes()
	};
}

const pad = (n: number) => String(n).padStart(2, '0');

function weekday(index: number): string {
	return WEEKDAYS[index] ?? '';
}

/** `"23:00"`, or `""` for an unparseable time. */
export function clock(iso: string): string {
	const t = parseTime(iso);
	if (!t) return '';
	const p = localParts(t.utcMs, t.offsetMinutes);
	return `${pad(p.hh)}:${pad(p.mm)}`;
}

/** `"Thu 23:00"` for an instant shown at a UTC offset. */
export function dayClockAt(utcMs: number, offsetMinutes: number): string {
	const p = localParts(utcMs, offsetMinutes);
	return `${weekday(p.weekday).slice(0, 3)} ${pad(p.hh)}:${pad(p.mm)}`;
}

/** `"Thu 23:00"`, or `""` for an unparseable time. */
export function dayClock(iso: string): string {
	const t = parseTime(iso);
	return t ? dayClockAt(t.utcMs, t.offsetMinutes) : '';
}

function localDay(utcMs: number, offsetMinutes: number): number {
	return Math.floor((utcMs + offsetMinutes * 60_000) / DAY_MS);
}

export interface Headline {
	title: string;
	/** A second line: when the snow is gone, or the other passes. */
	detail: string | null;
}

/** Whole local days from `fromIso` to `t`, both seen at `t`'s offset; null if unparseable. */
function daysFrom(t: ParsedTime, fromIso: string): number | null {
	const from = parseTime(fromIso);
	return from ? localDay(t.utcMs, t.offsetMinutes) - localDay(from.utcMs, t.offsetMinutes) : null;
}

/** `""` on the day of `generatedAt`, `"tomorrow"` the day after, else `"Sat"`. */
export function relativeDay(iso: string, generatedAt: string): string {
	const t = parseTime(iso);
	if (!t) return '';
	const days = daysFrom(t, generatedAt);
	if (days === 0) return '';
	if (days === 1) return 'tomorrow';
	return weekday(localParts(t.utcMs, t.offsetMinutes).weekday).slice(0, 3);
}

/** `"15:00"`, `"tomorrow 07:00"` or `"Sat 09:00"`, relative to `generatedAt`. */
export function relativeClock(iso: string, generatedAt: string): string {
	const hhmm = clock(iso);
	const day = relativeDay(iso, generatedAt);
	return day && hhmm ? `${day} ${hhmm}` : hhmm;
}

/** `iso` is at or before `generatedAt`: the current hour, or earlier. */
export function startedBy(iso: string, generatedAt: string): boolean {
	const t = parseTime(iso);
	const now = parseTime(generatedAt);
	return t !== null && now !== null && t.utcMs <= now.utcMs;
}

/** `"now"` for a pass in the current hour, else as [`relativeClock`]. */
export function passClock(pass: PlannedPass, generatedAt: string): string {
	return startedBy(pass.at, generatedAt) ? 'now' : relativeClock(pass.at, generatedAt);
}

/** `"at 22:00"`, `"tomorrow at 07:00"`, `"Sat at 09:00"`; `"after"` for `at` when `word` says so. */
function whenPhrase(clockText: string, word: 'at' | 'after'): string {
	const space = clockText.lastIndexOf(' ');
	return space < 0
		? `${word} ${clockText}`
		: `${clockText.slice(0, space)} ${word} ${clockText.slice(space + 1)}`;
}

/**
 * `"now"` for the current hour, else `"at 22:00"` or `"tomorrow at 07:00"`; `"after 15:00"`
 * when the snow stops then.
 */
function shovelWhen(pass: PlannedPass, generatedAt: string): string {
	const text = passClock(pass, generatedAt);
	return text === 'now' ? text : whenPhrase(text, pass.snow_stops ? 'after' : 'at');
}

/**
 * Pass times for a sentence: `"now, 15:00 and tomorrow 03:00"`; a day is named once. With `at`,
 * each day's first time reads `"at 15:00"` / `"tomorrow at 03:00"`.
 */
export function passTimes(passes: PlannedPass[], generatedAt: string, at = false): string {
	let day = '';
	const times = passes.map((p) => {
		const text = passClock(p, generatedAt);
		const space = text.lastIndexOf(' ');
		const thisDay = space < 0 ? '' : text.slice(0, space);
		const same = thisDay === day;
		day = thisDay;
		if (same && space >= 0) return text.slice(space + 1);
		return at && text !== 'now' ? whenPhrase(text, 'at') : text;
	});
	return list(times);
}

export function capitalize(s: string): string {
	return s.charAt(0).toUpperCase() + s.slice(1);
}

/** `"a, b and c"`. */
function list(items: string[]): string {
	return items.length <= 1
		? (items[0] ?? '')
		: `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}

/** `"Gone by 20:00 tonight"`, `"Gone by tomorrow 09:00"`, `"Gone by Sat 14:00"`. */
function meltHeadline(v: Verdict): Headline {
	const title = 'Leave it, it melts';
	const melt = v.melt_by === null ? null : parseTime(v.melt_by);
	if (!melt || v.melt_by === null) return { title, detail: null };
	const day = relativeDay(v.melt_by, v.generated_at);
	if (day) return { title, detail: `Gone by ${relativeClock(v.melt_by, v.generated_at)}` };
	const { hh } = localParts(melt.utcMs, melt.offsetMinutes);
	return {
		title,
		detail: `Gone by ${clock(v.melt_by)} ${hh >= 17 || hh < 6 ? 'tonight' : 'today'}`
	};
}

/**
 * The plan as a headline: "Shovel after 15:00", "Leave it, it melts". The second line is when
 * the snow is gone, or the other times to shovel.
 */
export function headline(v: Verdict): Headline {
	const [first, second] = v.plan;
	switch (v.verdict) {
		case 'no_snow':
			return { title: 'Nothing to shovel', detail: null };
		case 'no_need':
			return { title: 'No need to shovel', detail: null };
		case 'skip_it_melts':
			return meltHeadline(v);
		case 'shovel_now': {
			return {
				title: 'Shovel now',
				detail: second ? `Then again ${passTimes(v.plan.slice(1), v.generated_at, true)}` : null
			};
		}
		case 'shovel_later':
			return {
				title: first ? `Shovel ${shovelWhen(first, v.generated_at)}` : 'Shovel later',
				detail: null
			};
		case 'shovel_twice':
			return {
				title: v.plan.length > 2 ? `Shovel ${v.plan.length} times` : 'Shovel twice',
				detail: capitalize(passTimes(v.plan, v.generated_at))
			};
	}
}

/**
 * `"Cleared at 08:00 · 1.4 cm of new snow since"`, `"Cleared yesterday at 22:00 · no new snow
 * since"`. The depth is `current_snow_cm`, all of which came after the clearing, so it matches
 * "On the ground".
 */
export function cleared(v: Verdict): string | null {
	const when = clearedWhen(v);
	const fell = newSnowSince(v);
	return when && `Cleared ${when} · ${fell ? `${fell} of new snow` : 'no new snow'} since`;
}

/** When the user cleared the snow: `"at 08:00"`, `"yesterday at 22:00"`, `"Tue at 07:00"`. */
export function clearedWhen(v: Verdict): string | null {
	const t = v.shoveled_at === null ? null : parseTime(v.shoveled_at);
	if (!t) return null;
	const p = localParts(t.utcMs, t.offsetMinutes);
	const hhmm = `${pad(p.hh)}:${pad(p.mm)}`;
	const days = daysFrom(t, v.generated_at);
	if (days === 0) return `at ${hhmm}`;
	if (days === -1) return `yesterday at ${hhmm}`;
	return `${weekday(p.weekday).slice(0, 3)} at ${hhmm}`;
}

/** `current_snow_cm` after a clearing, all of it new: `"1.4 cm"`, or null under 0.05 cm. */
export function newSnowSince(v: Verdict): string | null {
	return Math.round(v.current_snow_cm * 10) > 0 ? formatCm(v.current_snow_cm) : null;
}

/**
 * `reason` for under the headline. A shovel verdict's reason opens with the plan the headline
 * already says ("Shovel now. …"), so that sentence goes; the API keeps it for clients that show
 * `reason` alone. Empty when nothing is left.
 */
export function reasonBody(v: Verdict): string {
	if (!v.verdict.startsWith('shovel_') || !v.reason.startsWith('Shovel')) return v.reason;
	const end = /\.(\s+|$)/.exec(v.reason);
	return end ? v.reason.slice(end.index + end[0].length) : v.reason;
}

/**
 * [`reasonBody`] in everyday words: an effort ratio ("means 1.6× the effort", "means 15% more
 * effort") becomes "means much more work" or "means more work". The numbers are in Details.
 */
export function plainReason(v: Verdict): string {
	return reasonBody(v)
		.replace(/(\d+(?:\.\d+)?)× the effort/g, (_, x: string) =>
			Number(x) >= 2 ? 'far more work' : 'much more work'
		)
		.replace(/\d+% more effort/g, 'more work');
}

/** The UTC offset of the first parseable time among `times`, in minutes; null if none. */
export function offsetOf(times: (string | null | undefined)[]): number | null {
	for (const iso of times) {
		const t = iso ? parseTime(iso) : null;
		if (t) return t.offsetMinutes;
	}
	return null;
}

export const CONDITION_LABELS: Record<SnowCondition, string> = {
	powder: 'Powder',
	wet: 'Wet snow',
	slush: 'Slush',
	crust: 'Crust',
	ice: 'Ice'
};

/** `"about 25 min"`, `"about 2 h 45 min"`: effort is rough, so are the words. */
export function formatEffort(minutes: number): string {
	return `about ${roughMinutes(minutes)}`;
}

/** `"25 min"`, `"2 h 45 min"`: to 5 minutes under an hour, then to the quarter hour. */
export function roughMinutes(minutes: number): string {
	if (minutes < 58) return `${Math.max(5, Math.round(minutes / 5) * 5)} min`;
	const quarters = Math.round(minutes / 15);
	const h = Math.floor(quarters / 4);
	const m = (quarters % 4) * 15;
	return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

/**
 * How much work, for the line under the chart: `"about 1 h 15 min of work"`; when it melts,
 * what leaving it saves, as the cheapest way to shovel it instead.
 */
export function workText(v: Verdict): string {
	if (v.plan.length > 0) {
		return `${formatEffort(v.plan.reduce((sum, p) => sum + p.expected_effort, 0))} of work`;
	}
	if (v.verdict !== 'skip_it_melts') return 'No work today';
	const shoveling = v.alternatives.filter((a) => a.plan.length > 0).map((a) => a.expected_effort);
	return shoveling.length > 0 ? `Saves you ${formatEffort(Math.min(...shoveling))}` : 'No work';
}

/** A countdown, rounded up: `"42 s"` under 2 minutes, `"5 min"` under 2 hours, then `"5 h"`. */
export function formatWait(seconds: number): string {
	if (seconds < 120) return `${Math.ceil(seconds)} s`;
	if (seconds < 7200) return `${Math.ceil(seconds / 60)} min`;
	return `${Math.ceil(seconds / 3600)} h`;
}

/** Rounds to 2 decimals. */
export function round2(n: number): number {
	return Math.round(n * 100) / 100;
}

/** Snow that is there, for a sentence: `17 cm`, and under 1 cm `0.4 cm`, never `0 cm`. */
export function roughCm(n: number): string {
	return n < 0.95 ? `${Math.max(0.1, Math.round(n * 10) / 10)} cm` : `${Math.round(n)} cm`;
}

/** One decimal, without a trailing `.0`: `5 cm`, `0.4 cm`, `12.3 cm`. */
export function formatCm(n: number): string {
	const rounded = Math.round(n * 10) / 10;
	return `${Object.is(rounded, -0) ? 0 : rounded} cm`;
}

/** How sure the forecast is, in a few words: `"Very likely"`, `"Likely"`, `"Not sure yet"`. */
export function howSure(c: number): 'Very likely' | 'Likely' | 'Not sure yet' {
	if (c >= 0.8) return 'Very likely';
	if (c >= 0.6) return 'Likely';
	return 'Not sure yet';
}
