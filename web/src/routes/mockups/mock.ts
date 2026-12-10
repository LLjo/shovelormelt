// Mock situations for the verdict-page mockups (issue #13). Plain data, no engine: each one is
// what the page would say, already in everyday words. Delete with the mockups once one is built.

export type Kind = 'no_need' | 'shovel_after' | 'wait' | 'shovel_twice' | 'melts' | 'shovel_now';

/** Traffic-light reading: leave it, not yet, act now. */
export type Light = 'green' | 'amber' | 'red';

export interface Pass {
	/** "Today 14:00" */
	at: string;
	depthCm: number;
	snow: string;
	minutes: number;
	tool: 'broom' | 'shovel';
}

export interface Step {
	/** "Now", "14:00", "Fri" */
	time: string;
	text: string;
	/** The step that is the user's action. */
	action?: boolean;
}

export interface Situation {
	id: Kind;
	/** Switcher label. */
	label: string;
	/** The big answer. */
	answer: string;
	/** Optional second line of the answer: when. */
	when: string | null;
	/** One everyday "why". */
	why: string;
	light: Light;
	/** Short word for the light: "Leave it", "Not yet", "Now". */
	lightWord: string;
	steps: Step[];
	plan: Pass[];
	otherOptions: { text: string; cost: string }[];
	sure: 'Very likely' | 'Likely' | 'Unsure';
	onGroundCm: number;
	condition: string;
	newSnow24hCm: number;
	meltBy: string | null;
	/** Snow depth every 3 h for the next 24 h, from now. `snowing` marks falling snow. */
	depth: { time: string; cm: number; snowing: boolean; shovel?: boolean }[];
}

const H = ['Now', '13', '16', '19', '22', '01', '04', '07', '10'];

function series(cm: number[], snowing: number[], shovel: number[] = []): Situation['depth'] {
	return cm.map((c, i) => ({
		time: H[i] ?? '',
		cm: c,
		snowing: snowing.includes(i),
		shovel: shovel.includes(i)
	}));
}

export const SITUATIONS: Situation[] = [
	{
		id: 'no_need',
		label: 'No need',
		answer: 'No need to shovel',
		when: null,
		why: 'Only about 2 cm of light powder. A broom will do, or just leave it.',
		light: 'green',
		lightWord: 'Leave it',
		steps: [
			{ time: 'Now', text: 'Light snow, about 1 cm so far' },
			{ time: '14:00', text: 'Snow stops at about 2 cm' },
			{ time: 'Tonight', text: 'Stays light and powdery', action: true },
			{ time: 'Sat', text: 'Melts in the mild spell' }
		],
		plan: [],
		otherOptions: [{ text: 'Sweep it with a broom after 14:00', cost: 'about 5 min' }],
		sure: 'Very likely',
		onGroundCm: 1,
		condition: 'Powder',
		newSnow24hCm: 1,
		meltBy: 'Sat',
		depth: series([1, 2, 2, 2, 2, 2, 2, 2, 2], [0, 1])
	},
	{
		id: 'shovel_after',
		label: 'Shovel after 14:00',
		answer: 'Shovel after 14:00',
		when: 'Today, once it stops snowing',
		why: 'It snows until about 14:00. Wait for it to stop, then clear it before it freezes tonight.',
		light: 'amber',
		lightWord: 'Not yet',
		steps: [
			{ time: 'Now', text: 'Wet snow falling, 4 cm so far' },
			{ time: '14:00', text: 'Snow stops at about 8 cm' },
			{ time: '14–17', text: 'Shovel once, about 20 min', action: true },
			{ time: 'Tonight', text: 'Freezes hard (−7°)' }
		],
		plan: [{ at: 'Today 14:00', depthCm: 8, snow: 'wet snow', minutes: 20, tool: 'shovel' }],
		otherOptions: [
			{ text: 'Shovel now and again at 14:00', cost: 'about 30 min in all' },
			{ text: 'Leave it', cost: 'turns to ice tonight' }
		],
		sure: 'Likely',
		onGroundCm: 4,
		condition: 'Wet snow',
		newSnow24hCm: 4,
		meltBy: null,
		depth: series([4, 7, 8, 8, 8, 8, 8, 8, 8], [0, 1], [2])
	},
	{
		id: 'wait',
		label: 'Wait until it stops',
		answer: 'Wait until it stops',
		when: 'Then shovel tomorrow, around 07:00',
		why: 'Heavy snow until about 03:00 tonight. Shovelling now means doing it all again tomorrow.',
		light: 'amber',
		lightWord: 'Not yet',
		steps: [
			{ time: 'Now', text: 'Snowing, 6 cm so far' },
			{ time: '03:00', text: 'Snow stops at about 22 cm' },
			{ time: '07:00', text: 'Shovel once, about 45 min', action: true },
			{ time: 'Fri', text: 'Dry and cold, nothing more falls' }
		],
		plan: [{ at: 'Fri 07:00', depthCm: 22, snow: 'powder', minutes: 45, tool: 'shovel' }],
		otherOptions: [
			{ text: 'Shovel tonight and again at 07:00', cost: 'about 60 min in all' },
			{ text: 'Shovel now and tomorrow', cost: 'about 70 min in all' }
		],
		sure: 'Likely',
		onGroundCm: 6,
		condition: 'Powder',
		newSnow24hCm: 16,
		meltBy: null,
		depth: series([6, 9, 12, 15, 18, 21, 22, 22, 22], [0, 1, 2, 3, 4, 5], [7])
	},
	{
		id: 'shovel_twice',
		label: 'Shovel twice',
		answer: 'Shovel twice',
		when: 'Today at 16:00 and tomorrow at 08:00',
		why: 'About 30 cm comes in two waves. That is too heavy to clear in one go.',
		light: 'amber',
		lightWord: 'Not yet',
		steps: [
			{ time: 'Now', text: 'First wave, 8 cm so far' },
			{ time: '16:00', text: 'Shovel the first 15 cm, about 35 min', action: true },
			{ time: 'Night', text: 'Second wave, another 15 cm' },
			{ time: '08:00', text: 'Shovel again, about 35 min', action: true }
		],
		plan: [
			{ at: 'Today 16:00', depthCm: 15, snow: 'wet snow', minutes: 35, tool: 'shovel' },
			{ at: 'Fri 08:00', depthCm: 15, snow: 'powder', minutes: 35, tool: 'shovel' }
		],
		otherOptions: [{ text: 'Shovel once, tomorrow at 08:00', cost: 'about 95 min, heavy work' }],
		sure: 'Likely',
		onGroundCm: 8,
		condition: 'Wet snow',
		newSnow24hCm: 22,
		meltBy: null,
		depth: series([8, 12, 15, 2, 6, 10, 14, 15, 15], [0, 1, 4, 5, 6], [2, 7])
	},
	{
		id: 'melts',
		label: 'Melts',
		answer: 'Skip it, it melts',
		when: 'Gone by Saturday',
		why: 'Only 3 cm, and it turns mild (+4°) tomorrow. Shovelling saves you nothing.',
		light: 'green',
		lightWord: 'Leave it',
		steps: [
			{ time: 'Now', text: '3 cm of wet snow' },
			{ time: 'Tonight', text: 'Stays around 0°, no new snow' },
			{ time: 'Fri', text: 'Mild, +4°: it starts to melt' },
			{ time: 'Sat', text: 'Gone on its own', action: true }
		],
		plan: [],
		otherOptions: [{ text: 'Shovel it today', cost: 'about 10 min' }],
		sure: 'Very likely',
		onGroundCm: 3,
		condition: 'Wet snow',
		newSnow24hCm: 0,
		meltBy: 'Sat',
		depth: series([3, 3, 3, 3, 3, 3, 2.5, 2, 1.5], [])
	},
	{
		id: 'shovel_now',
		label: 'Shovel now',
		answer: 'Shovel now',
		when: 'Before 17:00',
		why: 'The wet snow freezes to ice tonight (−9°). It is far easier to clear while it is soft.',
		light: 'red',
		lightWord: 'Now',
		steps: [
			{ time: 'Now', text: '10 cm of wet snow, no more coming' },
			{ time: 'Now', text: 'Shovel, about 25 min', action: true },
			{ time: '17:00', text: 'Temperature drops fast' },
			{ time: 'Tonight', text: 'Anything left turns to ice' }
		],
		plan: [{ at: 'Now', depthCm: 10, snow: 'wet snow', minutes: 25, tool: 'shovel' }],
		otherOptions: [{ text: 'Leave it until tomorrow', cost: 'about 60 min of ice-chipping' }],
		sure: 'Very likely',
		onGroundCm: 10,
		condition: 'Wet snow',
		newSnow24hCm: 0,
		meltBy: null,
		depth: series([10, 10, 10, 10, 10, 10, 10, 10, 10], [], [0])
	}
];
