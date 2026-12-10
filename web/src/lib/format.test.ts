import { describe, expect, it } from 'vitest';
import type { PlannedPass, Verdict } from './api.ts';
import {
	cleared,
	clock,
	confidence,
	dayClock,
	formatCm,
	formatEffort,
	formatWait,
	headline,
	localParts,
	offsetOf,
	parseTime,
	passTimes,
	reasonBody,
	relativeClock
} from './format.ts';

describe('parseTime', () => {
	it('parses Z and offsets', () => {
		expect(parseTime('2026-12-10T12:00:00Z')).toEqual({
			utcMs: Date.UTC(2026, 11, 10, 12),
			offsetMinutes: 0
		});
		expect(parseTime('2026-12-10T14:00:00+01:00')).toEqual({
			utcMs: Date.UTC(2026, 11, 10, 13),
			offsetMinutes: 60
		});
		expect(parseTime('2026-12-10T07:30-05:00')).toEqual({
			utcMs: Date.UTC(2026, 11, 10, 12, 30),
			offsetMinutes: -300
		});
		expect(parseTime('2026-12-10T12:00:00.123Z')?.utcMs).toBe(Date.UTC(2026, 11, 10, 12));
	});

	it('rejects garbage', () => {
		expect(parseTime('')).toBeNull();
		expect(parseTime('tomorrow')).toBeNull();
		expect(parseTime('2026-12-10T12:00:00')).toBeNull();
		expect(parseTime('2026-12-10 12:00:00Z')).toBeNull();
	});
});

describe('clock helpers', () => {
	it('uses the offset in the string, not the browser zone', () => {
		expect(clock('2026-12-10T23:00:00+01:00')).toBe('23:00');
		expect(dayClock('2026-12-10T23:00:00+01:00')).toBe('Thu 23:00');
		expect(dayClock('2026-12-10T23:30:00Z')).toBe('Thu 23:30');
		expect(dayClock('2026-12-11T00:30:00+01:00')).toBe('Fri 00:30');
		expect(dayClock('nope')).toBe('');
	});

	it('localParts shifts by the offset', () => {
		expect(localParts(Date.UTC(2026, 11, 10, 23, 30), 60)).toEqual({
			y: 2026,
			m: 12,
			d: 11,
			weekday: 5,
			hh: 0,
			mm: 30
		});
	});
});

const base: Verdict = {
	latitude: 59.33,
	longitude: 18.07,
	generated_at: '2026-12-10T12:00:00Z',
	verdict: 'shovel_now',
	plan: [],
	snow_condition_now: 'powder',
	alternatives: [],
	melt_by: null,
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
	it('no_snow, no_need and shovel_now', () => {
		expect(headline({ ...base, verdict: 'no_snow' })).toEqual({
			title: 'Nothing to shovel',
			detail: null
		});
		expect(headline({ ...base, verdict: 'no_need', plan: [] })).toEqual({
			title: 'No need to shovel',
			detail: null
		});
		const now = pass('2026-12-10T13:00:00+01:00');
		expect(headline({ ...base, plan: [now] })).toEqual({ title: 'Shovel now', detail: null });
		expect(headline({ ...base, plan: [now, pass('2026-12-11T02:00:00+01:00')] }).detail).toBe(
			'Then again tomorrow 02:00'
		);
		const three = [now, pass('2026-12-11T02:00:00+01:00'), pass('2026-12-11T10:00:00+01:00')];
		expect(headline({ ...base, plan: three }).detail).toBe('Then again tomorrow 02:00 and 10:00');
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

	it('shovel_twice lists the passes', () => {
		const plan = ['2026-12-11T04:00:00+01:00', '2026-12-11T14:00:00+01:00'].map(pass);
		expect(headline({ ...base, verdict: 'shovel_twice', plan })).toEqual({
			title: 'Shovel twice',
			detail: 'tomorrow 04:00 and 14:00'
		});
		const three = [...plan, pass('2026-12-12T00:00:00+01:00')];
		expect(headline({ ...base, verdict: 'shovel_twice', plan: three })).toEqual({
			title: 'Shovel 3 times',
			detail: 'tomorrow 04:00, 14:00 and Sat 00:00'
		});
	});

	it('skip_it_melts says tonight, morning, tomorrow or a weekday from melt_by', () => {
		const skip = (melt_by: string, generated_at = base.generated_at) =>
			headline({ ...base, verdict: 'skip_it_melts', melt_by, generated_at });
		expect(skip('2026-12-10T23:00:00+01:00')).toEqual({
			title: 'Skip it — melts by tonight',
			detail: 'Melted by Thu 23:00'
		});
		expect(skip('2026-12-10T15:00:00+01:00').title).toBe('Skip it — melts by today');
		// Just past midnight still reads as tonight.
		expect(skip('2026-12-11T02:00:00+01:00').title).toBe('Skip it — melts by tonight');
		expect(skip('2026-12-11T08:00:00+01:00').title).toBe('Skip it — melts by tomorrow morning');
		expect(skip('2026-12-11T13:00:00+01:00').title).toBe('Skip it — melts by tomorrow');
		expect(skip('2026-12-12T09:00:00+01:00').title).toBe('Skip it — melts by Saturday');
		// Generated at Thu 23:30Z = Fri 00:30 local: a melt at Fri 05:00 is the same night.
		expect(skip('2026-12-11T05:00:00+01:00', '2026-12-10T23:30:00Z').title).toBe(
			'Skip it — melts by tonight'
		);
	});

	it('survives a missing or broken melt_by', () => {
		for (const melt_by of [null, 'garbage']) {
			expect(headline({ ...base, verdict: 'skip_it_melts', melt_by })).toEqual({
				title: 'Skip it — it melts',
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

describe('relativeClock', () => {
	it('drops the day for today', () => {
		expect(relativeClock('2026-12-10T18:00:00+01:00', base.generated_at)).toBe('18:00');
		expect(relativeClock('nope', base.generated_at)).toBe('');
	});
});

describe('formatWait', () => {
	it.each([
		[1, '1 s'],
		[60, '60 s'],
		[119.2, '120 s'],
		[120, '2 min'],
		[121, '3 min'],
		[7199, '120 min'],
		[7200, '2 h'],
		[16595, '5 h'],
		[86400, '24 h']
	])('%d s is %s', (seconds, label) => {
		expect(formatWait(seconds)).toBe(label);
	});
});

describe('formatEffort', () => {
	it.each([
		[2, 'about 5 min'],
		[23.05, 'about 25 min'],
		[57, 'about 55 min'],
		[64, 'about 1 h'],
		[118, 'about 2 h'],
		[166, 'about 2 h 45 min'],
		[177, 'about 3 h']
	])('%d -> %s', (n, s) => expect(formatEffort(n)).toBe(s));
});

describe('formatCm', () => {
	it.each([
		[5, '5 cm'],
		[5.0, '5 cm'],
		[0.4, '0.4 cm'],
		[12.34, '12.3 cm'],
		[0.04, '0 cm'],
		[0, '0 cm']
	])('%d -> %s', (n, s) => expect(formatCm(n)).toBe(s));
});

describe('confidence', () => {
	it.each([
		[0.93, 'High confidence', 93],
		[0.8, 'High confidence', 80],
		[0.79, 'Medium confidence', 79],
		[0.6, 'Medium confidence', 60],
		[0.59, 'Low confidence', 59],
		[0, 'Low confidence', 0]
	])('%d', (c, label, percent) => expect(confidence(c)).toEqual({ label, percent }));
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

describe('offsetOf', () => {
	it('takes the first parseable time', () => {
		expect(offsetOf([null, undefined, 'x', '2026-12-10T08:00:00-05:00', 'Z'])).toBe(-300);
		expect(offsetOf([null])).toBeNull();
	});
});
