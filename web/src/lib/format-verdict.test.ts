import { describe, expect, it } from 'vitest';
import type { PlannedPass, Verdict } from './api.ts';
import { cleared, headline, passTimes, plainReason, reasonBody, workText } from './format.ts';

// What the page says about a verdict: the headline, the plan's times, the reason, the clearing.

const base: Verdict = {
	latitude: 59.33,
	longitude: 18.07,
	generated_at: '2026-12-10T12:00:00Z',
	verdict: 'shovel_now',
	plan: [],
	snow_condition_now: 'powder',
	alternatives: [],
	melt_by: null,
	snowfall: [],
	confidence: 0.9,
	current_snow_cm: 5,
	new_snow_next_24h_cm: 0,
	shoveled_at: null,
	reason: ''
};

const pass = (at: string): PlannedPass => ({
	at,
	expected_effort: 30,
	depth_cm: 8,
	condition: 'powder',
	snow_stops: true
});

describe('headline', () => {
	it('no_snow and no_need', () => {
		expect(headline({ ...base, verdict: 'no_snow' })).toEqual({
			title: 'Nothing to shovel',
			detail: null
		});
		expect(headline({ ...base, verdict: 'no_need', plan: [] })).toEqual({
			title: 'No need to shovel',
			detail: null
		});
	});

	it('shovel_now says when the next ones are', () => {
		const now = pass('2026-12-10T13:00:00+01:00');
		expect(headline({ ...base, plan: [now] })).toEqual({ title: 'Shovel now', detail: null });
		expect(headline({ ...base, plan: [now, pass('2026-12-10T22:00:00+01:00')] }).detail).toBe(
			'Then again at 22:00'
		);
		expect(headline({ ...base, plan: [now, pass('2026-12-11T07:00:00+01:00')] }).detail).toBe(
			'Then again tomorrow at 07:00'
		);
		const three = [
			now,
			pass('2026-12-10T22:00:00+01:00'),
			pass('2026-12-11T02:00:00+01:00'),
			pass('2026-12-11T10:00:00+01:00')
		];
		expect(headline({ ...base, plan: three }).detail).toBe(
			'Then again at 22:00, tomorrow at 02:00 and 10:00'
		);
	});

	it('shovel_later says when, relative to the local day', () => {
		const later = (at: string, generated_at = base.generated_at) =>
			headline({ ...base, verdict: 'shovel_later', plan: [pass(at)], generated_at }).title;
		expect(later('2026-12-10T15:00:00+01:00')).toBe('Shovel after 15:00');
		expect(later('2026-12-11T07:00:00+01:00')).toBe('Shovel tomorrow after 07:00');
		expect(later('2026-12-12T09:00:00+01:00')).toBe('Shovel Sat after 09:00');
		// 23:30Z is already Friday 00:30 at +01:00, so Friday 15:00 is today.
		expect(later('2026-12-11T15:00:00+01:00', '2026-12-10T23:30:00Z')).toBe('Shovel after 15:00');
		// "after" only when the snow stops then.
		const at22 = { ...pass('2026-12-10T22:00:00+01:00'), snow_stops: false };
		expect(headline({ ...base, verdict: 'shovel_later', plan: [at22] }).title).toBe(
			'Shovel at 22:00'
		);
		const tomorrow = { ...pass('2026-12-11T07:00:00+01:00'), snow_stops: false };
		expect(headline({ ...base, verdict: 'shovel_later', plan: [tomorrow] }).title).toBe(
			'Shovel tomorrow at 07:00'
		);
	});

	it('shovel_later never says "wait until it stops": the why says when it stops', () => {
		const at22 = pass('2026-12-10T22:00:00+01:00');
		const spell = {
			from: '2026-12-10T13:00:00+01:00',
			until: '2026-12-10T22:00:00+01:00',
			snowfall_cm: 4,
			depth_cm: 5
		};
		expect(headline({ ...base, verdict: 'shovel_later', plan: [at22], snowfall: [spell] })).toEqual(
			{ title: 'Shovel after 22:00', detail: null }
		);
	});

	it('shovel_twice lists the passes', () => {
		const plan = ['2026-12-11T04:00:00+01:00', '2026-12-11T14:00:00+01:00'].map(pass);
		expect(headline({ ...base, verdict: 'shovel_twice', plan })).toEqual({
			title: 'Shovel twice',
			detail: 'Tomorrow 04:00 and 14:00'
		});
		const today = ['2026-12-10T13:00:00+01:00', '2026-12-11T07:00:00+01:00'].map(pass);
		expect(headline({ ...base, verdict: 'shovel_twice', plan: today }).detail).toBe(
			'Now and tomorrow 07:00'
		);
		const three = [...plan, pass('2026-12-12T00:00:00+01:00')];
		expect(headline({ ...base, verdict: 'shovel_twice', plan: three })).toEqual({
			title: 'Shovel 3 times',
			detail: 'Tomorrow 04:00, 14:00 and Sat 00:00'
		});
	});

	it('skip_it_melts says when it is gone', () => {
		const skip = (melt_by: string, generated_at = base.generated_at) =>
			headline({ ...base, verdict: 'skip_it_melts', melt_by, generated_at });
		expect(skip('2026-12-10T23:00:00+01:00')).toEqual({
			title: 'Leave it, it melts',
			detail: 'Gone by 23:00 tonight'
		});
		expect(skip('2026-12-10T15:00:00+01:00').detail).toBe('Gone by 15:00 today');
		expect(skip('2026-12-11T09:00:00+01:00').detail).toBe('Gone by tomorrow 09:00');
		expect(skip('2026-12-12T14:00:00+01:00').detail).toBe('Gone by Sat 14:00');
		// Generated at Thu 23:30Z = Fri 00:30 local: Fri 05:00 is the same day, at night.
		expect(skip('2026-12-11T05:00:00+01:00', '2026-12-10T23:30:00Z').detail).toBe(
			'Gone by 05:00 tonight'
		);
	});

	it('survives a missing or broken melt_by', () => {
		for (const melt_by of [null, 'garbage']) {
			expect(headline({ ...base, verdict: 'skip_it_melts', melt_by })).toEqual({
				title: 'Leave it, it melts',
				detail: null
			});
		}
	});
});

describe('passTimes', () => {
	it('names each day once', () => {
		const at = (iso: string): PlannedPass => ({ ...pass(iso) });
		expect(
			passTimes(
				[
					at('2026-12-10T13:00:00+01:00'),
					at('2026-12-10T22:00:00+01:00'),
					at('2026-12-11T03:00:00+01:00'),
					at('2026-12-11T09:00:00+01:00')
				],
				base.generated_at
			)
		).toBe('now, 22:00, tomorrow 03:00 and 09:00');
	});
});

describe('cleared', () => {
	const at = (shoveled_at: string, current_snow_cm: number) => ({
		...base,
		shoveled_at,
		current_snow_cm
	});

	it('is null without a pass', () => {
		expect(cleared(base)).toBeNull();
		expect(cleared({ ...base, shoveled_at: 'garbage' })).toBeNull();
	});

	it('says when, in the local day of the verdict, and the depth on the ground since', () => {
		// generated_at is 13:00 local on Thu the 10th.
		expect(cleared(at('2026-12-10T08:00:00+01:00', 8.1))).toBe(
			'Cleared at 08:00 · 8.1 cm of new snow since'
		);
		expect(cleared(at('2026-12-09T22:30:00+01:00', 0.04))).toBe(
			'Cleared yesterday at 22:30 · no new snow since'
		);
		expect(cleared(at('2026-12-08T07:00:00+01:00', 12.34))).toBe(
			'Cleared Tue at 07:00 · 12.3 cm of new snow since'
		);
	});
});

describe('reasonBody', () => {
	const shovel = (verdict: Verdict['verdict'], reason: string) => ({ ...base, verdict, reason });

	it('drops the opening sentence a shovel headline already says', () => {
		expect(
			reasonBody(
				shovel(
					'shovel_now',
					'Shovel now. It stays below freezing (high -6 °C): left alone, 10 cm is still there in 48 h.'
				)
			)
		).toBe('It stays below freezing (high -6 °C): left alone, 10 cm is still there in 48 h.');
		expect(
			reasonBody(
				shovel(
					'shovel_later',
					'Shovel at 23:00, before it freezes. Waiting until tomorrow 03:00 means 1.5× the effort.'
				)
			)
		).toBe('Waiting until tomorrow 03:00 means 1.5× the effort.');
		expect(
			reasonBody(
				shovel(
					'shovel_twice',
					'Shovel 3 times: tomorrow at 04:00, at 14:00, and Sat after 00:00, when the snow stops. Shovelling only twice takes about as long.'
				)
			)
		).toBe('Shovelling only twice takes about as long.');
		expect(reasonBody(shovel('shovel_now', 'Shovel now.'))).toBe('');
	});

	it('keeps no_snow, no_need and skip_it_melts reasons, which do not repeat the headline', () => {
		const none = 'No snow on the ground and none expected in the next 48 h.';
		expect(reasonBody(shovel('no_snow', none))).toBe(none);
		const light = 'About 3 cm of light powder — a broom will do, or just leave it.';
		expect(reasonBody(shovel('no_need', light))).toBe(light);
		const melts =
			'6 cm of snow on the way in the next 24 h. Temperatures up to +6 °C should melt it by tomorrow 13:00, so leave it.';
		expect(reasonBody(shovel('skip_it_melts', melts))).toBe(melts);
	});
});

describe('plainReason', () => {
	const shovel = (reason: string) => ({ ...base, verdict: 'shovel_later' as const, reason });

	it('puts effort ratios in words', () => {
		expect(
			plainReason(
				shovel(
					'Shovel after 22:00, when the snow stops. Waiting until tomorrow 03:00 means 1.6× the effort, because it freezes into a crust by then.'
				)
			)
		).toBe(
			'Waiting until tomorrow 03:00 means much more work, because it freezes into a crust by then.'
		);
		expect(plainReason(shovel('Shovel now. Waiting until 22:00 means 3× the effort.'))).toBe(
			'Waiting until 22:00 means far more work.'
		);
		expect(
			plainReason(
				shovel(
					'Shovel tomorrow after 15:00. Shovelling at 22:00 and again Fri after 15:00 means 15% more effort, as snow keeps falling until tomorrow 15:00.'
				)
			)
		).toBe(
			'Shovelling at 22:00 and again Fri after 15:00 means more work, as snow keeps falling until tomorrow 15:00.'
		);
		const plain = 'Shovelling only twice takes about as long, but lets up to 37 cm pile up.';
		expect(plainReason(shovel(`Shovel 3 times. ${plain}`))).toBe(plain);
	});
});

describe('workText', () => {
	const alt = (n: number, effort: number) => ({
		plan: Array.from({ length: n }, () => pass('2026-12-10T15:00:00+01:00')),
		expected_effort: effort
	});

	it('adds up the passes of the plan', () => {
		const plan = [pass('2026-12-10T15:00:00+01:00'), pass('2026-12-11T07:00:00+01:00')];
		expect(workText({ ...base, plan })).toBe('about 1 h of work');
		expect(workText({ ...base, plan: [pass('2026-12-10T15:00:00+01:00')] })).toBe(
			'about 30 min of work'
		);
	});

	it('says what leaving it saves when it melts: the cheapest way to shovel it', () => {
		const melts = {
			...base,
			verdict: 'skip_it_melts' as const,
			alternatives: [alt(0, 12), alt(2, 70), alt(1, 40)]
		};
		expect(workText(melts)).toBe('Saves you about 40 min');
		expect(workText({ ...melts, alternatives: [alt(0, 12)] })).toBe('No work');
		expect(workText({ ...melts, alternatives: [] })).toBe('No work');
	});

	it('says no work for no need and no snow', () => {
		expect(workText({ ...base, verdict: 'no_need' })).toBe('No work today');
		expect(workText({ ...base, verdict: 'no_snow' })).toBe('No work today');
	});
});
