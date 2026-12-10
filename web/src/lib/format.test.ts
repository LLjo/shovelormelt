import { describe, expect, it } from 'vitest';
import type { Verdict } from './api.ts';
import {
	clock,
	confidence,
	dayClock,
	formatCm,
	headline,
	localParts,
	parseTime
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
	verdict: 'shovel',
	melt_by: null,
	confidence: 0.9,
	current_snow_cm: 5,
	new_snow_next_24h_cm: 0,
	reason: ''
};

describe('headline', () => {
	it('shovel and no_snow', () => {
		expect(headline(base)).toEqual({ title: 'Shovel now', when: null });
		expect(headline({ ...base, verdict: 'no_snow' })).toEqual({
			title: 'Nothing to shovel',
			when: null
		});
	});

	it('melt_tonight says tonight, morning or tomorrow from melt_by', () => {
		const tonight = (melt_by: string, generated_at = base.generated_at) =>
			headline({ ...base, verdict: 'melt_tonight', melt_by, generated_at });
		expect(tonight('2026-12-10T23:00:00+01:00')).toEqual({
			title: 'Skip it — melts by tonight',
			when: 'Thu 23:00'
		});
		// Just past midnight still reads as tonight.
		expect(tonight('2026-12-11T02:00:00+01:00').title).toBe('Skip it — melts by tonight');
		expect(tonight('2026-12-11T05:00:00+01:00', '2026-12-10T22:30:00Z')).toEqual({
			title: 'Skip it — melts by tonight',
			when: 'Fri 05:00'
		});
		expect(tonight('2026-12-11T08:00:00+01:00').title).toBe('Skip it — melts by morning');
		expect(tonight('2026-12-11T13:00:00+01:00').title).toBe('Skip it — melts by tomorrow');
		// Generated at Thu 23:30Z = Fri 00:30 local: a melt at Fri 05:00 is the same night.
		expect(tonight('2026-12-11T05:00:00+01:00', '2026-12-10T23:30:00Z').title).toBe(
			'Skip it — melts by tonight'
		);
	});

	it('melt_soon says today, tomorrow or a weekday', () => {
		const soon = (melt_by: string, generated_at = base.generated_at) =>
			headline({ ...base, verdict: 'melt_soon', melt_by, generated_at });
		expect(soon('2026-12-10T22:00:00+01:00')).toEqual({
			title: 'Skip it — melts by today',
			when: 'Thu 22:00'
		});
		expect(soon('2026-12-11T15:00:00+01:00')).toEqual({
			title: 'Skip it — melts by tomorrow',
			when: 'Fri 15:00'
		});
		expect(soon('2026-12-12T09:00:00+01:00')).toEqual({
			title: 'Skip it — melts by Saturday',
			when: 'Sat 09:00'
		});
	});

	it('melt_soon compares local dates across midnight', () => {
		// 23:30Z is already Friday 00:30 at +01:00, so a melt at Friday 18:00 is "today".
		expect(
			headline({
				...base,
				verdict: 'melt_soon',
				generated_at: '2026-12-10T23:30:00Z',
				melt_by: '2026-12-11T18:00:00+01:00'
			}).title
		).toBe('Skip it — melts by today');
	});

	it('survives a missing or broken melt_by', () => {
		expect(headline({ ...base, verdict: 'melt_soon', melt_by: null })).toEqual({
			title: 'Skip it — melts soon',
			when: null
		});
		expect(headline({ ...base, verdict: 'melt_soon', melt_by: 'garbage' })).toEqual({
			title: 'Skip it — melts soon',
			when: null
		});
		expect(headline({ ...base, verdict: 'melt_tonight', melt_by: null })).toEqual({
			title: 'Skip it — melts by tonight',
			when: null
		});
	});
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
