import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { isForecast, isVerdict, type Forecast, type Verdict } from './api.ts';
import { timeline, type Step } from './timeline.ts';

// The engine's own answers for its fixture forecasts (`cargo test -- --ignored write_web_mock`),
// at 18:00 on Thu 2026-12-10 (+01:00).
const SNAPSHOT: unknown = JSON.parse(
	readFileSync(new URL('../../scripts/mock-scenarios.json', import.meta.url), 'utf8')
);

interface Answer {
	verdict: Verdict;
	forecast: Forecast;
}

function scenario(name: string, shoveled = false): Answer {
	const all = (SNAPSHOT as { scenarios: Record<string, Answer & { shoveled: Answer }> }).scenarios;
	const s = all[name];
	if (!s) throw new Error(`no scenario ${name}`);
	const answer = shoveled ? s.shoveled : s;
	if (!isVerdict(answer.verdict) || !isForecast(answer.forecast)) throw new Error(name);
	return answer;
}

/** `[time, text]`, the day in front: `"Tomorrow 15:00"`; `*` marks the user's steps. */
function steps(name: string, withHours = true): string[][] {
	const { verdict, forecast } = scenario(name);
	return timeline(verdict, withHours ? forecast.hourly_projection : null).map(show);
}

function show(s: Step): string[] {
	return [s.day ? `${s.day} ${s.time}` : s.time, `${s.action ? '* ' : ''}${s.text}`];
}

describe('timeline', () => {
	it('no_need: the snow comes and stops, and you leave it', () => {
		expect(steps('light_powder')).toEqual([
			['Now', 'No snow on the ground'],
			['Tomorrow 00:00', 'Snow starts'],
			['Tomorrow 14:00', 'Snow stops after about 2 cm, 3 cm deep on the ground'],
			['Then', '* Leave it']
		]);
	});

	it('shovel after it stops: when it starts, when it stops, then the pass', () => {
		expect(steps('snow_until_afternoon')).toEqual([
			['Now', 'No snow on the ground'],
			['20:00', 'Snow starts'],
			['Tomorrow 15:00', 'Snow stops after about 11 cm, 17 cm deep on the ground'],
			['Then', '* Shovel the powder, about 40 min']
		]);
	});

	it('wait until it stops, and what happens to snow left after the pass', () => {
		expect(steps('wet_then_freeze')).toEqual([
			['Now', 'Snowing, nothing on the ground yet'],
			['22:00', 'Snow stops after about 6 cm'],
			['Then', '* Shovel the wet snow, about 30 min'],
			['Tomorrow 00:00', 'Left alone, it freezes into a crust (−6 °C)']
		]);
		// Without the projection, the steps the verdict carries.
		expect(steps('wet_then_freeze', false)).toHaveLength(3);
	});

	it('shovel twice: passes while it snows, and one when it stops', () => {
		expect(steps('heavy_snowfall')).toEqual([
			['Now', 'Snowing, nothing on the ground yet'],
			['Tomorrow 04:00', '* Shovel 25 cm of powder, about 55 min'],
			['Tomorrow 14:00', '* Shovel again: 25 cm of powder, about 55 min'],
			['Sat 00:00', 'Snow stops, about 25 cm since the last pass'],
			['Then', '* Shovel the powder again, about 55 min']
		]);
	});

	it('melts: it stops, and melts on its own', () => {
		expect(steps('melts')).toEqual([
			['Now', 'Snowing, nothing on the ground yet'],
			['Tomorrow 00:00', 'Snow stops after about 6 cm, 8 cm deep on the ground'],
			['Tomorrow 11:00', '* Melted: too little left to clear']
		]);
	});

	it('shovel now: the snow now, the pass, and why not later', () => {
		expect(steps('steady_freeze')).toEqual([
			['Now', '10 cm of powder on the ground, no more on the way'],
			['Then', '* Shovel 10 cm of powder, about 1 h']
		]);
		expect(steps('powder_then_mild')).toEqual([
			['Now', '15 cm of powder on the ground, no more on the way'],
			['Then', '* Shovel 15 cm of powder, about 35 min'],
			['Tomorrow 06:00', 'Left alone, it gets wet and heavy (+1 °C)']
		]);
		expect(steps('slush_then_snow')).toEqual([
			['Now', 'Snowing, 10 cm of slush so far'],
			['Then', '* Shovel 10 cm of slush, about 1 h 30 min'],
			['21:00', 'Left alone, it freezes into a crust (−1 °C)'],
			['Tomorrow 00:00', 'Snow stops after about 6 cm, 8 cm deep on the ground'],
			['Then', '* Shovel the powder again, about 25 min']
		]);
	});

	it('says "Now" once, in every scenario', () => {
		const names = Object.keys((SNAPSHOT as { scenarios: object }).scenarios);
		for (const name of names) {
			for (const shoveled of [false, true]) {
				const { verdict, forecast } = scenario(name, shoveled);
				const steps = timeline(verdict, forecast.hourly_projection);
				expect(
					steps.filter((s) => s.time === 'Now'),
					name
				).toHaveLength(1);
				expect(steps[0]?.time, name).toBe('Now');
			}
		}
	});

	it('no_snow says there is nothing to do', () => {
		expect(steps('no_snow')).toEqual([
			['Now', 'No snow on the ground'],
			['Then', 'Nothing to clear in the next 48 h']
		]);
	});

	it('after the user cleared it, now is what fell since', () => {
		const { verdict, forecast } = scenario('snow_until_afternoon', true);
		const [now] = timeline(verdict, forecast.hourly_projection);
		expect(now?.text).toBe('Cleared at 18:00 · no new snow since');
		const wet = scenario('wet_then_freeze', true);
		// Snowing, and nothing has settled since: one time, one depth, no contradiction.
		expect(timeline(wet.verdict, null)[0]?.text).toBe(
			'Snowing, nothing on the ground yet since you cleared it at 18:00'
		);
		const since = { ...wet.verdict, current_snow_cm: 1.44 };
		expect(timeline(since, null)[0]?.text).toBe(
			'Snowing: 1.4 cm of new snow since you cleared it at 18:00'
		);
	});

	it('snow still falling when the forecast ends has no stop', () => {
		const { verdict } = scenario('light_powder');
		const spell = { ...verdict.snowfall[0]!, until: null };
		const later = timeline({ ...verdict, snowfall: [spell] }, null);
		expect(later.map((s) => s.text)).toEqual([
			'No snow on the ground',
			'Snow starts, still falling when the forecast ends',
			'Leave it'
		]);
		const now = { ...spell, from: '2026-12-10T18:00:00+01:00' };
		expect(timeline({ ...verdict, snowfall: [now] }, null)[0]?.text).toBe(
			'Snowing, nothing on the ground yet, and still falling when the forecast ends'
		);
	});
});
