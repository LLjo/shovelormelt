import { SNOW_CONDITIONS, type ProjectedHour, type SnowCondition, type Verdict } from './api.ts';
import { WINDOW_HOURS } from './chart.ts';
import {
	CONDITION_LABELS,
	cleared,
	clock,
	formatEffort,
	capitalize,
	parseTime,
	relativeDay,
	roughCm,
	sameTime,
	startedBy
} from './format.ts';

// The verdict as a short timeline: the snow now, when snow starts and stops, each pass, and
// what the snow does. Every step comes from the verdict (`snowfall`, `plan`, `melt_by`) or the
// hourly projection; nothing is keyed on a scenario.

export interface Step {
	/** `"Now"`, `"Then"` (at the same time as the step before), or `"15:00"`. */
	time: string;
	/** `"Tomorrow"` or `"Sat"` for a later day; empty otherwise. */
	day: string;
	text: string;
	/** The user's own step: a pass, or leaving the snow. */
	action: boolean;
}

/** In time order; at the same time, by `rank`. */
interface Event {
	/** UTC ms; -Infinity for now, Infinity for no particular time. */
	at: number;
	iso: string | null;
	rank: number;
	text: string;
	action: boolean;
}

const TURNS_INTO: Record<SnowCondition, string> = {
	powder: 'settles',
	wet: 'gets wet and heavy',
	slush: 'turns to slush',
	crust: 'freezes into a crust',
	ice: 'freezes into ice'
};

const condition = (c: SnowCondition | null) => (c ? CONDITION_LABELS[c].toLowerCase() : 'snow');
const hardness = (c: SnowCondition | null) => (c === null ? -1 : SNOW_CONDITIONS.indexOf(c));

/** `"−6 °C"`, `"+1 °C"`, `"0 °C"`. */
function degrees(t: number): string {
	const r = Math.round(t);
	return `${r > 0 ? '+' : r < 0 ? '−' : ''}${Math.abs(r)} °C`;
}

/** The snow now: what lies there (or what fell since the user cleared it), and whether it snows. */
function nowText(v: Verdict, snowing: boolean, endless: boolean): string {
	const since = cleared(v);
	const cm = Math.round(v.current_snow_cm * 10) / 10;
	const lies = `${roughCm(cm)} of ${condition(v.snow_condition_now)}`;
	let text: string;
	if (since) text = snowing ? `Snowing. ${since}` : since;
	else if (snowing)
		text = cm > 0 ? `Snowing, ${lies} so far` : 'Snowing, nothing on the ground yet';
	else if (cm > 0) text = `${lies} on the ground`;
	else text = 'No snow on the ground';
	if (endless) text += ', and still falling when the forecast ends';
	else if (!snowing && !since && cm > 0 && v.snowfall.length === 0) text += ', no more on the way';
	return text;
}

/**
 * The first hour after the first pass, in the next 48 h, where the snow left alone turns harder
 * than it was at the pass: it freezes, or turns wet. That is why the pass is not later.
 */
function leftAlone(v: Verdict, hours: ProjectedHour[]): Event | null {
	const first = v.plan[0];
	const at = first ? parseTime(first.at) : null;
	if (!first || !at) return null;
	const window = hours.slice(0, WINDOW_HOURS);
	const was = startedBy(first.at, v.generated_at)
		? v.snow_condition_now
		: (window.find((h) => sameTime(h.time, first.at))?.condition ?? first.condition);
	const later = window.find((h) => {
		const t = parseTime(h.time);
		return t !== null && t.utcMs > at.utcMs && hardness(h.condition) > hardness(was);
	});
	if (!later?.condition) return null;
	return {
		at: parseTime(later.time)?.utcMs ?? Infinity,
		iso: later.time,
		rank: 5,
		text: `Left alone, it ${TURNS_INTO[later.condition]} (${degrees(later.temperature_c)})`,
		action: false
	};
}

/**
 * The steps of `v`, in order. `hours` is the hourly projection, when it loaded: it adds when
 * the snow, left alone, would freeze or turn wet after the first pass.
 */
export function timeline(v: Verdict, hours: ProjectedHour[] | null): Step[] {
	const nowMs = parseTime(v.generated_at)?.utcMs ?? 0;
	const at = (iso: string) => Math.max(nowMs, parseTime(iso)?.utcMs ?? nowMs);
	const snowing = v.snowfall.find((s) => startedBy(s.from, v.generated_at));
	const events: Event[] = [
		{
			at: -Infinity,
			iso: null,
			rank: 0,
			text: nowText(v, snowing !== undefined, snowing !== undefined && snowing.until === null),
			action: false
		}
	];

	for (const s of v.snowfall) {
		if (s !== snowing) {
			const text =
				s.until === null ? 'Snow starts, still falling when the forecast ends' : 'Snow starts';
			events.push({ at: at(s.from), iso: s.from, rank: 1, text, action: false });
		}
		if (s.until !== null) {
			const text = s.depth_cm >= 0.05 ? `Snow stops at about ${roughCm(s.depth_cm)}` : 'Snow stops';
			events.push({ at: at(s.until), iso: s.until, rank: 2, text, action: false });
		}
	}

	v.plan.forEach((p, i) => {
		const again = i > 0 ? ' again' : '';
		// When the snow stops then, that step already says how deep it is.
		const stops = v.snowfall.some((s) => s.until !== null && sameTime(s.until, p.at));
		const what = stops
			? `Shovel the ${condition(p.condition)}${again}`
			: `Shovel${i > 0 ? ' again:' : ''} ${roughCm(p.depth_cm)} of ${condition(p.condition)}`;
		events.push({
			at: at(p.at),
			iso: p.at,
			rank: 3,
			text: `${what}, ${formatEffort(p.expected_effort)}`,
			action: true
		});
	});

	switch (v.verdict) {
		case 'skip_it_melts':
			events.push({
				at: v.melt_by ? at(v.melt_by) : Infinity,
				iso: v.melt_by,
				rank: 4,
				text: 'Melted: too little left to clear',
				action: true
			});
			break;
		case 'no_need':
			events.push({ at: Infinity, iso: null, rank: 4, text: 'Leave it', action: true });
			break;
		case 'no_snow':
			events.push({
				at: Infinity,
				iso: null,
				rank: 4,
				text: 'Nothing to clear in the next 48 h',
				action: false
			});
			break;
		default: {
			const turn = hours ? leftAlone(v, hours) : null;
			if (turn) events.push(turn);
		}
	}

	events.sort((a, b) => a.at - b.at || a.rank - b.rank);
	return events.map((e, i) => {
		const before = events[i - 1];
		if (e.at <= nowMs) return { time: 'Now', day: '', text: e.text, action: e.action };
		if (e.iso === null || (before && before.at === e.at)) {
			return { time: 'Then', day: '', text: e.text, action: e.action };
		}
		return {
			time: clock(e.iso),
			day: capitalize(relativeDay(e.iso, v.generated_at)),
			text: e.text,
			action: e.action
		};
	});
}
