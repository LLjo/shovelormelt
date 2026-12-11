// Mock situations for the front-page mockups (issue #19). Plain data, no engine: each one is
// what the page would say, in everyday words. Delete with the mockups once one is built.
//
// The clock starts "now", Thursday 10:00, and runs 48 hours, one point an hour.

export const HOURS = 48;
const NOW_HOUR = 10;

export const AREA_KEY = 'shovelormelt:area';
export const AREA_DEFAULT = 50;
export const AREA_MIN = 5;
export const AREA_MAX = 2000;

export type Kind = 'no_need' | 'shovel_after' | 'shovel_twice' | 'melts';

/** One go with the shovel: setup is the same for any driveway, work grows with its size. */
export interface Go {
	/** Hours from now. */
	at: number;
	/** Minutes: getting out, the tools, the edges. */
	setup: number;
	/** Minutes of shovelling for 50 m². */
	work: number;
}

export interface Plan {
	/** The big answer: "Shovel after 15:00". */
	answer: string;
	/** A second line, or null. */
	when: string | null;
	/** One short "why". */
	why: string;
	/** One word for mockup C: "Shovel", "Leave it". */
	word: string;
	/** Under the word: "after 15:00". */
	wordSub: string;
	goes: Go[];
	/** Now, later today, tonight, tomorrow: a few words each. */
	strip: [string, string, string, string];
	/** Which strip slots are the user's job. */
	act: number[];
}

export interface Situation {
	id: Kind;
	label: string;
	/** The planner's choices: the one with the least work for the driveway wins. */
	plans: Plan[];
	/** cm on the driveway each hour if nobody shovels, 0..HOURS. */
	depth: number[];
	/** When snow or rain falls, in hours from now. */
	weather: { from: number; to: number; kind: 'snow' | 'rain' }[];
	/** Hours from now when it has all melted. */
	meltAt: number | null;
	/** Small words on the chart: "Freezes". */
	notes: { at: number; text: string }[];
	/** What a go would cost, for "saves you". */
	saves: Go | null;
	newSnowCm: number;
	sure: 'Very likely' | 'Likely' | 'Not sure yet';
}

/** Straight lines through `[hour, cm]` points, held flat after the last one. */
function curve(points: [number, number][]): number[] {
	const out: number[] = [];
	for (let h = 0; h <= HOURS; h++) {
		const j = points.findIndex(([at]) => at >= h);
		const b = points[j === -1 ? points.length - 1 : j]!;
		const a = points[Math.max(0, j - 1)]!;
		const t = b[0] === a[0] || j === -1 ? 1 : (h - a[0]) / (b[0] - a[0]);
		out.push(a[1] + (b[1] - a[1]) * t);
	}
	return out;
}

const twice: Plan = {
	answer: 'Shovel twice',
	when: '13:00 and tomorrow 07:00',
	why: 'Lots of snow until tomorrow. Two small jobs are easier than one big one.',
	word: 'Shovel twice',
	wordSub: '13:00 and tomorrow 07:00',
	goes: [
		{ at: 3, setup: 15, work: 20 },
		{ at: 21, setup: 15, work: 25 }
	],
	strip: ['Heavy snow', 'Shovel at 13:00', 'More snow', 'Shovel at 07:00'],
	act: [1, 3]
};

const onceLater: Plan = {
	answer: 'Shovel tomorrow at 07:00',
	when: null,
	why: 'Lots of snow until tomorrow. Your driveway is small, so one go at the end is quickest.',
	word: 'Shovel',
	wordSub: 'tomorrow at 07:00',
	goes: [{ at: 21, setup: 15, work: 70 }],
	strip: ['Heavy snow', 'Let it fall', 'More snow', 'Shovel at 07:00'],
	act: [3]
};

export const SITUATIONS: Situation[] = [
	{
		id: 'no_need',
		label: 'No need',
		plans: [
			{
				answer: 'No need to shovel',
				when: null,
				why: 'Just 2 cm of light snow. Sweep it if you like.',
				word: 'Leave it',
				wordSub: 'only 2 cm',
				goes: [],
				strip: ['Light snow', 'Stops at 14:00', 'Stays light', 'Nothing to do'],
				act: []
			}
		],
		depth: curve([
			[0, 1],
			[4, 2],
			[48, 1.6]
		]),
		weather: [{ from: 0, to: 4, kind: 'snow' }],
		meltAt: null,
		notes: [],
		saves: null,
		newSnowCm: 1,
		sure: 'Very likely'
	},
	{
		id: 'shovel_after',
		label: 'Shovel after 15:00',
		plans: [
			{
				answer: 'Shovel after 15:00',
				when: null,
				why: 'The snow stops at 15:00. Tonight it freezes hard.',
				word: 'Shovel',
				wordSub: 'after 15:00',
				goes: [{ at: 5, setup: 15, work: 15 }],
				strip: ['Snowing', 'Shovel after 15:00', 'Freezes hard', 'Dry and clear'],
				act: [1]
			}
		],
		depth: curve([
			[0, 4],
			[5, 12],
			[10, 11],
			[48, 10]
		]),
		weather: [{ from: 0, to: 5, kind: 'snow' }],
		meltAt: null,
		notes: [{ at: 12, text: 'Freezes' }],
		saves: null,
		newSnowCm: 8,
		sure: 'Likely'
	},
	{
		id: 'shovel_twice',
		label: 'Shovel twice',
		plans: [twice, onceLater],
		depth: curve([
			[0, 6],
			[3, 12],
			[12, 24],
			[21, 32],
			[24, 33],
			[48, 30]
		]),
		weather: [{ from: 0, to: 21, kind: 'snow' }],
		meltAt: null,
		notes: [],
		saves: null,
		newSnowCm: 26,
		sure: 'Likely'
	},
	{
		id: 'melts',
		label: 'Melts',
		plans: [
			{
				answer: 'Leave it, it melts',
				when: 'Gone by 20:00 tonight',
				why: 'Rain and mild air melt it today.',
				word: 'Leave it',
				wordSub: 'gone by 20:00',
				goes: [],
				strip: ['8 cm, wet', 'Rain, melting', 'Gone by 20:00', 'Dry and clear'],
				act: []
			}
		],
		depth: curve([
			[0, 8],
			[4, 6],
			[8, 2],
			[10, 0]
		]),
		weather: [{ from: 1, to: 9, kind: 'rain' }],
		meltAt: 10,
		notes: [],
		saves: { at: 0, setup: 15, work: 25 },
		newSnowCm: 0,
		sure: 'Very likely'
	}
];

/** Minutes for one go on a driveway of `area` m². */
export function goMinutes(go: Go, area: number): number {
	return go.setup + (go.work * area) / 50;
}

export function planMinutes(plan: Plan, area: number): number {
	return plan.goes.reduce((sum, g) => sum + goMinutes(g, area), 0);
}

/** The plan with the least work for this driveway; the first on a tie. */
export function planFor(s: Situation, area: number): Plan {
	return s.plans.reduce((best, p) => (planMinutes(p, area) < planMinutes(best, area) ? p : best));
}

/** `"15:00"` for hours from now. */
export function clockAt(h: number): string {
	return `${String((NOW_HOUR + h) % 24).padStart(2, '0')}:00`;
}

/** Day parts across the chart, in hours from now. */
export const DAY_PARTS: { from: number; to: number; label: string; night: boolean }[] = [
	{ from: 0, to: 8, label: 'Today', night: false },
	{ from: 8, to: 20, label: 'Tonight', night: true },
	{ from: 20, to: 32, label: 'Tomorrow', night: false },
	{ from: 32, to: 44, label: 'Night', night: true },
	{ from: 44, to: 48, label: 'Sat', night: false }
];

/** Depth with the plan followed: back to 0 at each go, as `[hour, cm]` with the drop drawn. */
export function withPlan(depth: number[], goes: Go[]): [number, number][] {
	const out: [number, number][] = [];
	let base = 0;
	depth.forEach((cm, h) => {
		const go = goes.find((g) => g.at === h);
		if (go) {
			out.push([h, Math.max(0, cm - base)]);
			base = cm;
		}
		out.push([h, Math.max(0, cm - base)]);
	});
	return out;
}

export function clampArea(n: number): number {
	return Math.min(AREA_MAX, Math.max(AREA_MIN, Math.round(n)));
}
