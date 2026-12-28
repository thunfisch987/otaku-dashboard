import { describe, expect, test } from 'vitest';
import {
	businessDateKey,
	businessDayRange,
	formatBusinessTime,
} from './businessTime';

describe('businessDateKey', () => {
	test('uses the Europe/Berlin calendar day, not UTC or the local timezone', () => {
		expect(businessDateKey(Date.UTC(2026, 6, 1, 22, 30))).toBe(
			'2026-07-02',
		);
		expect(businessDateKey(Date.UTC(2026, 6, 1, 21, 59, 59))).toBe(
			'2026-07-01',
		);
		expect(businessDateKey(Date.UTC(2026, 0, 1, 23, 30))).toBe(
			'2026-01-02',
		);
		expect(businessDateKey(Date.UTC(2026, 0, 1, 22, 59, 59))).toBe(
			'2026-01-01',
		);
		expect(businessDateKey(new Date(Date.UTC(2026, 6, 1, 22, 30)))).toBe(
			'2026-07-02',
		);
	});
});

describe('businessDayRange', () => {
	test('returns midnight-to-midnight Europe/Berlin ranges in winter and summer', () => {
		expect(businessDayRange('2026-01-15')).toEqual({
			dayStart: Date.UTC(2026, 0, 14, 23),
			dayEnd: Date.UTC(2026, 0, 15, 23),
		});
		expect(businessDayRange('2026-07-15')).toEqual({
			dayStart: Date.UTC(2026, 6, 14, 22),
			dayEnd: Date.UTC(2026, 6, 15, 22),
		});
	});

	test('handles daylight-saving transitions', () => {
		const spring = businessDayRange('2026-03-29');
		expect(spring).toEqual({
			dayStart: Date.UTC(2026, 2, 28, 23),
			dayEnd: Date.UTC(2026, 2, 29, 22),
		});
		expect((spring?.dayEnd ?? 0) - (spring?.dayStart ?? 0)).toBe(
			23 * 60 * 60 * 1000,
		);

		const autumn = businessDayRange('2026-10-25');
		expect(autumn).toEqual({
			dayStart: Date.UTC(2026, 9, 24, 22),
			dayEnd: Date.UTC(2026, 9, 25, 23),
		});
		expect((autumn?.dayEnd ?? 0) - (autumn?.dayStart ?? 0)).toBe(
			25 * 60 * 60 * 1000,
		);
	});

	test('rejects malformed or impossible dates', () => {
		expect(businessDayRange('')).toBeNull();
		expect(businessDayRange('2026-7-1')).toBeNull();
		expect(businessDayRange('2026-02-30')).toBeNull();
		expect(businessDayRange('2026-13-01')).toBeNull();
		expect(businessDayRange('2026-07-15T00:00')).toBeNull();
	});
});

describe('formatBusinessTime', () => {
	test('formats sale times in Europe/Berlin', () => {
		expect(formatBusinessTime(Date.UTC(2026, 0, 1, 23, 5))).toBe(
			'12:05 AM',
		);
		expect(formatBusinessTime(Date.UTC(2026, 0, 1, 12, 15))).toBe(
			'01:15 PM',
		);
		expect(formatBusinessTime(Date.UTC(2026, 6, 1, 22, 30))).toBe(
			'12:30 AM',
		);
		expect(formatBusinessTime(Date.UTC(2026, 6, 1, 12, 15))).toBe(
			'02:15 PM',
		);
	});
});
