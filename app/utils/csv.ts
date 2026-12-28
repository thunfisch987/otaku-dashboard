import type { ProductSchema } from '../components/Inventory/types';
import { formatCurrency } from './currency';

const CSV_FORMULA_PREFIX = /^[=+@\-\t\r]/;

/** Quote every CSV cell and neutralize spreadsheet formula prefixes. */
export function csvCell(value: unknown): string {
	let text = String(value ?? '');
	if (CSV_FORMULA_PREFIX.test(text)) text = `'${text}`;
	return `"${text.replaceAll('"', '""')}"`;
}

export function csvFromRows(
	headers: readonly string[],
	rows: readonly (readonly unknown[])[],
): string {
	return [
		headers.map(csvCell).join(','),
		...rows.map((row) => row.map(csvCell).join(',')),
	].join('\r\n');
}

export function formatDateInput(date: Date): string {
	const year = date.getFullYear();
	const month = String(date.getMonth() + 1).padStart(2, '0');
	const day = String(date.getDate()).padStart(2, '0');
	return `${year}-${month}-${day}`;
}

export function downloadCsv(csv: string, filename: string) {
	const blob = new Blob(['\ufeff', csv], { type: 'text/csv;charset=utf-8' });
	const url = URL.createObjectURL(blob);
	const anchor = document.createElement('a');
	anchor.href = url;
	anchor.download = filename;
	anchor.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// Money columns are exported in the same German notation the operator sees.
const STOCK_CSV_CURRENCY_KEYS = new Set(['price', 'helperPrice', 'supplyCost']);

function stockCsvValue(key: string, value: unknown) {
	return STOCK_CSV_CURRENCY_KEYS.has(key) && typeof value === 'number'
		? formatCurrency(value)
		: value;
}

// Fixed CSV column order so exports stay comparable between runs. Optional
// fields (picture, helperPrice, supplyCost) only appear when at least one
// exported product has a value, and any future field is appended after these.
const STOCK_CSV_COLUMN_ORDER = [
	'productname',
	'price',
	'category',
	'supplier',
	'amount',
	'picture',
	'helperPrice',
	'supplyCost',
	'_id',
] as const;
const STOCK_CSV_COLUMN_KEYS = new Set<string>([
	...STOCK_CSV_COLUMN_ORDER,
	'updatedAt',
]);

export function buildStockCsv(rows: readonly ProductSchema[]): string {
	const rowKeys = [...new Set(rows.flatMap((row) => Object.keys(row)))];
	const headers = [
		...STOCK_CSV_COLUMN_ORDER.filter((key) =>
			rows.some((row) => key in row),
		),
		...rowKeys.filter((key) => !STOCK_CSV_COLUMN_KEYS.has(key)),
	];
	return csvFromRows(
		headers,
		rows.map((row) =>
			headers.map((key) =>
				stockCsvValue(key, row[key as keyof ProductSchema]),
			),
		),
	);
}

export function stockCsvFilename(date = new Date()): string {
	return `stock-${formatDateInput(date)}.csv`;
}

export const SALES_CSV_HEADERS = [
	'Time',
	'Sale ID',
	'Operator',
	'Helper',
	'Product',
	'Quantity',
	'Unit price',
	'Line total',
	'Sale total',
] as const;

export type SalesCsvRow = {
	Time: string;
	'Sale ID': string;
	Operator: string;
	Helper: string;
	Product: string;
	Quantity: number;
	'Unit price': string;
	'Line total': string;
	'Sale total': string;
};

export function buildSalesCsv(rows: readonly SalesCsvRow[]): string {
	return csvFromRows(
		SALES_CSV_HEADERS,
		rows.map((row) => SALES_CSV_HEADERS.map((header) => row[header])),
	);
}

export function salesCsvFilename(selectedDay: string): string {
	return `sales-${selectedDay}.csv`;
}

export type PreorderTotalsCsvItem = {
	section: 'onigiri' | 'food' | 'snacks';
	productName: string;
	totalQuantity: number;
	unitSupplyCost: number | null;
	totalSupplyCost: number | null;
};

const PREORDER_TOTALS_HEADERS = [
	'Section',
	'Product',
	'Ordered quantity',
	'Unit supply cost',
	'Total supply cost',
] as const;

export function buildPreorderTotalsCsv(
	items: readonly PreorderTotalsCsvItem[],
): string {
	return csvFromRows(
		PREORDER_TOTALS_HEADERS,
		items.map((item) => [
			item.section.charAt(0).toUpperCase() + item.section.slice(1),
			item.productName,
			item.totalQuantity,
			item.unitSupplyCost === null
				? 'Unknown'
				: formatCurrency(item.unitSupplyCost),
			item.totalSupplyCost === null
				? 'Unknown'
				: formatCurrency(item.totalSupplyCost),
		]),
	);
}

export type PreorderOrdersCsvSubmission = {
	_creationTime: number;
	firstName: string;
	lastName: string;
	isHelper: boolean;
	items: { productName: string; quantity: number }[];
};

const PREORDER_ORDERS_HEADERS = [
	'Order time',
	'First name',
	'Last name',
	'Helper',
	'Product',
	'Quantity',
	'Items in order',
] as const;

const csvDateTimeFormatter = new Intl.DateTimeFormat('en-GB', {
	year: 'numeric',
	month: '2-digit',
	day: '2-digit',
	hour: '2-digit',
	minute: '2-digit',
	hourCycle: 'h23',
	timeZone: 'Europe/Berlin',
});

export function formatCsvDateTime(timestamp: number): string {
	const parts = new Map(
		csvDateTimeFormatter
			.formatToParts(timestamp)
			.map((entry) => [entry.type, entry.value]),
	);
	return `${parts.get('year')}-${parts.get('month')}-${parts.get('day')} ${parts.get('hour')}:${parts.get('minute')}`;
}

export function buildPreorderOrdersCsv(
	submissions: readonly PreorderOrdersCsvSubmission[],
): { csv: string; rowCount: number } {
	const rows = submissions.flatMap((submission) => {
		const itemsInOrder = submission.items.reduce(
			(total, item) => total + item.quantity,
			0,
		);
		const helper = submission.isHelper ? 'Yes' : 'No';
		const orderTime = formatCsvDateTime(submission._creationTime);
		return submission.items.map((item) => [
			orderTime,
			submission.firstName,
			submission.lastName,
			helper,
			item.productName,
			item.quantity,
			itemsInOrder,
		]);
	});
	return {
		csv: csvFromRows(PREORDER_ORDERS_HEADERS, rows),
		rowCount: rows.length,
	};
}

export function preorderExportFileBase(
	formName: string | undefined,
	date = new Date(),
): string {
	const name = (formName ?? 'form')
		.toLowerCase()
		.replace(/[^a-z0-9]+/g, '-')
		.replace(/^-+|-+$/g, '')
		.slice(0, 40)
		.replace(/-+$/g, '');
	return `preorder-${name || 'form'}-${formatDateInput(date)}`;
}

export function preorderCsvFilename(
	formName: string | undefined,
	kind: 'totals' | 'orders',
	date = new Date(),
): string {
	return `${preorderExportFileBase(formName, date)}-${kind}.csv`;
}
