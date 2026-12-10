import { describe, expect, it } from 'vitest';
import {
	clock,
	confidence,
	dayClock,
	formatCm,
	formatEffort,
	formatWait,
	localParts,
	offsetOf,
	parseTime,
	relativeClock,
	relativeDay,
	roughCm,
	roughMinutes
} from './format.ts';

// Times, efforts, depths and confidence; the verdict's wording is in `format-verdict.test.ts`.

const GENERATED_AT = '2026-12-10T12:00:00Z';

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

describe('relativeClock', () => {
	it('drops the day for today', () => {
		expect(relativeClock('2026-12-10T18:00:00+01:00', GENERATED_AT)).toBe('18:00');
		expect(relativeClock('nope', GENERATED_AT)).toBe('');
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

	it('roughMinutes rounds the same, without "about"', () => {
		expect(roughMinutes(29.91)).toBe('30 min');
		expect(roughMinutes(64.63)).toBe('1 h');
		expect(roughMinutes(97.12)).toBe('1 h 30 min');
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

	it('never shows -0 %', () => {
		expect(Object.is(confidence(-0).percent, 0)).toBe(true);
		expect(Object.is(confidence(-0.001).percent, 0)).toBe(true);
	});
});

describe('relativeDay and roughCm', () => {
	it('names the day relative to generated_at', () => {
		expect(relativeDay('2026-12-10T23:00:00+01:00', GENERATED_AT)).toBe('');
		expect(relativeDay('2026-12-11T00:00:00+01:00', GENERATED_AT)).toBe('tomorrow');
		expect(relativeDay('2026-12-12T00:00:00+01:00', GENERATED_AT)).toBe('Sat');
		expect(relativeDay('nope', GENERATED_AT)).toBe('');
	});

	it('rounds snow for a sentence, never to 0 cm', () => {
		expect(roughCm(17.31)).toBe('17 cm');
		expect(roughCm(0.96)).toBe('1 cm');
		expect(roughCm(0.44)).toBe('0.4 cm');
		expect(roughCm(0.01)).toBe('0.1 cm');
	});
});

describe('offsetOf', () => {
	it('takes the first parseable time', () => {
		expect(offsetOf([null, undefined, 'x', '2026-12-10T08:00:00-05:00', 'Z'])).toBe(-300);
		expect(offsetOf([null])).toBeNull();
	});
});
