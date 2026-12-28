/**
 * Sales records, exports, and preorder event times all follow the event's
 * Europe/Berlin business day, independent of the browser or device timezone.
 */
export const BUSINESS_TIME_ZONE = 'Europe/Berlin';

const partsFormatter = new Intl.DateTimeFormat('en-GB', {
	timeZone: BUSINESS_TIME_ZONE,
	year: 'numeric',
	month: '2-digit',
	day: '2-digit',
	hour: '2-digit',
	minute: '2-digit',
	second: '2-digit',
	hourCycle: 'h23',
});

const timeFormatter = new Intl.DateTimeFormat('en', {
	hour: '2-digit',
	minute: '2-digit',
	timeZone: BUSINESS_TIME_ZONE,
});

type BusinessDateParts = {
	year: number;
	month: number;
	day: number;
	hour: number;
	minute: number;
	second: number;
};

function pad2(value: number) {
	return String(value).padStart(2, '0');
}

function businessDateParts(timestamp: number): BusinessDateParts {
	const parts = new Map(
		partsFormatter
			.formatToParts(timestamp)
			.map((part) => [part.type, part.value]),
	);
	return {
		year: Number(parts.get('year')),
		month: Number(parts.get('month')),
		day: Number(parts.get('day')),
		hour: Number(parts.get('hour')),
		minute: Number(parts.get('minute')),
		second: Number(parts.get('second')),
	};
}

function timeZoneOffsetMs(timestamp: number) {
	const parts = businessDateParts(timestamp);
	const wholeSecond = Math.floor(timestamp / 1000) * 1000;
	return (
		Date.UTC(
			parts.year,
			parts.month - 1,
			parts.day,
			parts.hour,
			parts.minute,
			parts.second,
		) - wholeSecond
	);
}

function wallTimeToTimestamp(year: number, month: number, day: number) {
	const wallTime = Date.UTC(year, month - 1, day);
	const candidate = wallTime - timeZoneOffsetMs(wallTime);
	// Re-check the offset at the candidate so a DST boundary between the two
	// instants resolves to the correct local midnight.
	return wallTime - timeZoneOffsetMs(candidate);
}

/** Calendar day (`YYYY-MM-DD`) of an instant in the business timezone. */
export function businessDateKey(value: Date | number = new Date()) {
	const timestamp = value instanceof Date ? value.getTime() : value;
	const { year, month, day } = businessDateParts(timestamp);
	return `${year}-${pad2(month)}-${pad2(day)}`;
}

/**
 * UTC-millisecond boundaries for one Europe/Berlin calendar day, or `null` for
 * an empty or invalid date input.
 */
export function businessDayRange(dayKey: string) {
	const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dayKey);
	if (!match) return null;
	const year = Number(match[1]);
	const month = Number(match[2]);
	const day = Number(match[3]);
	const dayStart = wallTimeToTimestamp(year, month, day);
	const startParts = businessDateParts(dayStart);
	if (
		startParts.year !== year ||
		startParts.month !== month ||
		startParts.day !== day ||
		startParts.hour !== 0 ||
		startParts.minute !== 0 ||
		startParts.second !== 0
	) {
		return null;
	}
	const nextDay = new Date(Date.UTC(year, month - 1, day + 1));
	const dayEnd = wallTimeToTimestamp(
		nextDay.getUTCFullYear(),
		nextDay.getUTCMonth() + 1,
		nextDay.getUTCDate(),
	);
	return { dayStart, dayEnd };
}

export function formatBusinessTime(timestamp: number) {
	return timeFormatter.format(timestamp);
}
