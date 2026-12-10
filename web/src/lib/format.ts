import type { Verdict } from './api.ts';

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

/** `"Thu 23:00"`, or `""` for an unparseable time. */
export function dayClock(iso: string): string {
	const t = parseTime(iso);
	if (!t) return '';
	const p = localParts(t.utcMs, t.offsetMinutes);
	return `${weekday(p.weekday).slice(0, 3)} ${pad(p.hh)}:${pad(p.mm)}`;
}

function localDay(utcMs: number, offsetMinutes: number): number {
	return Math.floor((utcMs + offsetMinutes * 60_000) / DAY_MS);
}

export interface Headline {
	title: string;
	when: string | null;
}

export function headline(v: Verdict): Headline {
	switch (v.verdict) {
		case 'shovel':
			return { title: 'Shovel now', when: null };
		case 'no_snow':
			return { title: 'Nothing to shovel', when: null };
		case 'melt_tonight':
		case 'melt_soon': {
			const melt = v.melt_by === null ? null : parseTime(v.melt_by);
			const when = melt && v.melt_by !== null ? dayClock(v.melt_by) : null;
			if (v.verdict === 'melt_tonight') return { title: 'Skip it — melts by tonight', when };
			if (!melt) return { title: 'Skip it — melts soon', when: null };
			const generated = parseTime(v.generated_at);
			const days = generated
				? localDay(melt.utcMs, melt.offsetMinutes) - localDay(generated.utcMs, melt.offsetMinutes)
				: null;
			const day =
				days === 0
					? 'today'
					: days === 1
						? 'tomorrow'
						: weekday(localParts(melt.utcMs, melt.offsetMinutes).weekday);
			return { title: `Skip it — melts by ${day}`, when };
		}
	}
}

/** One decimal, without a trailing `.0`: `5 cm`, `0.4 cm`, `12.3 cm`. */
export function formatCm(n: number): string {
	const rounded = Math.round(n * 10) / 10;
	return `${Object.is(rounded, -0) ? 0 : rounded} cm`;
}

export interface Confidence {
	label: 'High confidence' | 'Medium confidence' | 'Low confidence';
	percent: number;
}

export function confidence(c: number): Confidence {
	const percent = Math.round(Math.min(1, Math.max(0, c)) * 100);
	if (c >= 0.8) return { label: 'High confidence', percent };
	if (c >= 0.6) return { label: 'Medium confidence', percent };
	return { label: 'Low confidence', percent };
}
