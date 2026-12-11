import type { ProjectedHour, Verdict } from './api.ts';
import { firstFreeze } from './chart.ts';
import { clock, localParts, parseTime, plainReason, relativeDay, roughCm } from './format.ts';

// The one short "why" under the headline, in everyday words. Built from the verdict's fields and
// the hourly projection, never from `reason`, which is for scripts; `reason` is the fallback.

/** The first sentence of `plainReason`, for a verdict none of the rules below fit. */
function firstSentence(v: Verdict): string {
	const text = plainReason(v);
	const end = /\.(\s|$)/.exec(text);
	return end ? text.slice(0, end.index + 1) : text;
}

/** The most snow on the ground in the next 24 h if nobody shovels, else the snow now. */
function peakCm(v: Verdict, hours: ProjectedHour[] | null): number {
	const next = (hours ?? []).slice(0, 24).map((h) => h.snow_depth_cm);
	return Math.max(v.current_snow_cm, ...next);
}

function meltWhy(v: Verdict, hours: ProjectedHour[] | null): string {
	const until = v.melt_by === null ? null : parseTime(v.melt_by);
	const rains = (hours ?? []).some((h) => {
		const t = parseTime(h.time);
		return h.rain_mm >= 0.1 && t !== null && (until === null || t.utcMs <= until.utcMs);
	});
	return rains ? 'Rain and mild air melt it.' : 'Mild air melts it.';
}

/** When the snow, left alone, freezes hard after the first pass: "Tonight it freezes hard." */
function freezeSentence(
	v: Verdict,
	hours: ProjectedHour[] | null,
	afterStop: boolean
): string | null {
	const first = v.plan[0];
	const pass = first ? parseTime(first.at) : null;
	if (!first || !pass || !hours) return null;
	const frozen = firstFreeze(hours, v.snow_condition_now, pass.utcMs);
	const at = frozen ? parseTime(frozen.time) : null;
	if (!frozen || !at) return null;
	const { hh } = localParts(at.utcMs, at.offsetMinutes);
	const day = relativeDay(frozen.time, v.generated_at);
	const night = hh >= 18 || hh < 6;
	return night && (day === '' || (day === 'tomorrow' && hh < 6))
		? 'Tonight it freezes hard.'
		: afterStop
			? 'Then it freezes hard.'
			: 'It freezes hard later.';
}

/** "tonight", "tomorrow" or "Sat": the day the snow stops falling, or the last pass if it does not. */
function untilDay(v: Verdict): string | null {
	const ends = v.snowfall.flatMap((s) => (s.until === null ? [] : [s.until]));
	const last =
		ends.length > 0 ? ends.reduce((a, b) => (laterThan(b, a) ? b : a)) : v.plan.at(-1)?.at;
	if (!last) return null;
	return relativeDay(last, v.generated_at) || 'tonight';
}

function laterThan(a: string, b: string): boolean {
	return (parseTime(a)?.utcMs ?? 0) > (parseTime(b)?.utcMs ?? 0);
}

function shovelWhy(v: Verdict, hours: ProjectedHour[] | null): string | null {
	const [first] = v.plan;
	if (!first) return null;
	if (v.plan.length > 1) {
		const day = untilDay(v);
		const jobs = v.plan.length === 2 ? 'Two small jobs are' : 'Small jobs are';
		return day ? `Lots of snow until ${day}. ${jobs} easier than one big one.` : null;
	}
	const sentences = [
		first.snow_stops ? `The snow stops at ${clock(first.at)}.` : null,
		freezeSentence(v, hours, first.snow_stops)
	].filter((x): x is string => x !== null);
	return sentences.length > 0 ? sentences.join(' ') : null;
}

/** One or two short sentences on why the headline says what it says. */
export function why(v: Verdict, hours: ProjectedHour[] | null): string {
	return reasonFor(v, hours) ?? firstSentence(v);
}

function reasonFor(v: Verdict, hours: ProjectedHour[] | null): string | null {
	switch (v.verdict) {
		case 'no_snow':
			return 'No snow on the way.';
		case 'no_need': {
			const peak = peakCm(v, hours);
			return peak >= 0.05 ? `Just ${roughCm(peak)} of light snow. Sweep it if you like.` : null;
		}
		case 'skip_it_melts':
			return meltWhy(v, hours);
		default:
			return shovelWhy(v, hours);
	}
}
