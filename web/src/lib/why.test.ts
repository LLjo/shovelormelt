import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { Forecast, PlannedPass, Verdict } from './api.ts';
import { headline } from './format.ts';
import { why } from './why.ts';

// The one short "why" under the headline, and that no page text uses the engine's words.

const base: Verdict = {
	latitude: 59.33,
	longitude: 18.07,
	generated_at: '2026-12-10T12:00:00Z', // Thu 13:00 at +01:00
	verdict: 'shovel_later',
	plan: [],
	snow_condition_now: 'powder',
	alternatives: [],
	melt_by: null,
	snowfall: [],
	confidence: 0.9,
	current_snow_cm: 5,
	new_snow_next_24h_cm: 0,
	shoveled_at: null,
	reason: 'Shovel later. Something plain. And then something else.'
};

const pass = (at: string, snow_stops = true): PlannedPass => ({
	at,
	expected_effort: 30,
	depth_cm: 8,
	condition: 'powder',
	snow_stops
});

const hour = (time: string, over: Partial<Forecast['hourly_projection'][number]> = {}) => ({
	time,
	temperature_c: 0,
	snowfall_cm: 0,
	rain_mm: 0,
	melt_cm: 0,
	snow_depth_cm: 5,
	swe_kg_m2: 10,
	condition: 'wet' as const,
	shovel_effort: 20,
	...over
});

describe('why', () => {
	it('says there is no snow', () => {
		expect(why({ ...base, verdict: 'no_snow' }, null)).toBe('No snow on the way.');
	});

	it('no_need names the most snow in the next 24 h', () => {
		const v = { ...base, verdict: 'no_need' as const, current_snow_cm: 1 };
		const hours = [hour('2026-12-10T14:00:00+01:00', { snow_depth_cm: 2.4 })];
		expect(why(v, hours)).toBe('Just 2 cm of light snow. Sweep it if you like.');
		expect(why(v, null)).toBe('Just 1 cm of light snow. Sweep it if you like.');
		expect(why({ ...v, current_snow_cm: 0.3 }, null)).toBe(
			'Just 0.3 cm of light snow. Sweep it if you like.'
		);
	});

	it('skip_it_melts says rain only when rain falls before it is gone', () => {
		const v = { ...base, verdict: 'skip_it_melts' as const, melt_by: '2026-12-10T20:00:00+01:00' };
		const dry = [hour('2026-12-10T14:00:00+01:00')];
		const rain = (time: string) => [hour(time, { rain_mm: 0.4 })];
		expect(why(v, dry)).toBe('Mild air melts it.');
		expect(why(v, rain('2026-12-10T15:00:00+01:00'))).toBe('Rain and mild air melt it.');
		expect(why(v, rain('2026-12-10T21:00:00+01:00'))).toBe('Mild air melts it.');
		expect(why(v, [hour('2026-12-10T15:00:00+01:00', { rain_mm: 0.05 })])).toBe(
			'Mild air melts it.'
		);
		expect(why(v, null)).toBe('Mild air melts it.');
	});

	it('shovel_later says when the snow stops, then that it freezes', () => {
		const v = { ...base, plan: [pass('2026-12-10T15:00:00+01:00')] };
		expect(why(v, null)).toBe('The snow stops at 15:00.');
		const freezing = [
			hour('2026-12-10T16:00:00+01:00'),
			hour('2026-12-10T17:00:00+01:00', { condition: 'crust' })
		];
		// 17:00 is not night yet.
		expect(why(v, freezing)).toBe('The snow stops at 15:00. Then it freezes hard.');
		const night = [
			hour('2026-12-10T16:00:00+01:00'),
			hour('2026-12-10T19:00:00+01:00', { condition: 'ice' })
		];
		expect(why(v, night)).toBe('The snow stops at 15:00. Tonight it freezes hard.');
		const small = [
			hour('2026-12-11T04:00:00+01:00', { condition: 'wet' }),
			hour('2026-12-11T05:00:00+01:00', { condition: 'ice' })
		];
		expect(why(v, small)).toBe('The snow stops at 15:00. Tonight it freezes hard.');
		const morning = [
			hour('2026-12-11T09:00:00+01:00', { condition: 'wet' }),
			hour('2026-12-11T10:00:00+01:00', { condition: 'ice' })
		];
		expect(why(v, morning)).toBe('The snow stops at 15:00. Then it freezes hard.');
	});

	it('does not say the snow freezes if it already had before the pass', () => {
		const v = { ...base, plan: [pass('2026-12-10T20:00:00+01:00', false)] };
		const hours = [
			hour('2026-12-10T15:00:00+01:00'),
			hour('2026-12-10T16:00:00+01:00', { condition: 'crust' })
		];
		// No "stops" and no freeze after the pass: the first sentence of the reason.
		expect(why(v, hours)).toBe('Something plain.');
	});

	it('says why two or more passes are better, up to the day the snow stops', () => {
		const plan = [pass('2026-12-10T22:00:00+01:00', false), pass('2026-12-11T07:00:00+01:00')];
		const spell = (until: string | null) => ({
			from: '2026-12-10T13:00:00+01:00',
			until,
			snowfall_cm: 20,
			depth_cm: 25
		});
		const twice = { ...base, verdict: 'shovel_twice' as const, plan };
		const lots = (day: string) =>
			`Lots of snow until ${day}. Two small jobs are easier than one big one.`;
		expect(why({ ...twice, snowfall: [spell('2026-12-11T07:00:00+01:00')] }, null)).toBe(
			lots('tomorrow')
		);
		expect(why({ ...twice, snowfall: [spell('2026-12-12T00:00:00+01:00')] }, null)).toBe(
			lots('Sat')
		);
		expect(why({ ...twice, snowfall: [spell('2026-12-10T22:00:00+01:00')] }, null)).toBe(
			lots('tonight')
		);
		// Still falling when the forecast ends: the last pass.
		expect(why({ ...twice, snowfall: [spell(null)] }, null)).toBe(lots('tomorrow'));
	});

	it('says "later" when the freeze is the only sentence, and for three passes', () => {
		const v = { ...base, plan: [pass('2026-12-10T20:00:00+01:00', false)] };
		const hours = [
			hour('2026-12-10T21:00:00+01:00'),
			hour('2026-12-11T10:00:00+01:00', { condition: 'ice' })
		];
		expect(why(v, hours)).toBe('It freezes hard later.');
		const three = [
			'2026-12-10T20:00:00+01:00',
			'2026-12-11T07:00:00+01:00',
			'2026-12-11T20:00:00+01:00'
		];
		const plan = three.map((at) => pass(at, false));
		expect(why({ ...base, plan }, null)).toBe(
			'Lots of snow until tomorrow. Small jobs are easier than one big one.'
		);
	});

	it('falls back to the first sentence of the reason, in plain words', () => {
		const v = {
			...base,
			reason: 'Shovel later. Waiting means 1.6× the effort, as it freezes. More.'
		};
		expect(why(v, null)).toBe('Waiting means much more work, as it freezes.');
	});
});

// The words of the engine have no place on the page. The scenarios are the real engine's answers.
const JARGON = /passes|\bpass\b|effort|ratio|ensemble|\bswe\b|condition|%|confidence/i;

interface Scenario {
	verdict: Verdict;
	forecast: Forecast;
}
const snapshot = JSON.parse(
	readFileSync(new URL('../../scripts/mock-scenarios.json', import.meta.url), 'utf8')
) as { scenarios: Record<string, Scenario & { shoveled: Scenario }> };

describe('the words on the page', () => {
	const cases = Object.entries(snapshot.scenarios).flatMap(
		([name, s]) =>
			[
				[name, s],
				[`${name} (shoveled)`, s.shoveled]
			] as const
	);

	it.each(cases)('%s uses no jargon', (_name, s) => {
		const head = headline(s.verdict);
		const text = [head.title, head.detail ?? '', why(s.verdict, s.forecast.hourly_projection)];
		for (const t of text) expect(t).not.toMatch(JARGON);
		expect(why(s.verdict, s.forecast.hourly_projection).length).toBeGreaterThan(0);
		// Without the forecast, too.
		expect(why(s.verdict, null)).not.toMatch(JARGON);
	});
});
