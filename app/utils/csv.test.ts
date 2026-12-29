import { expect, test } from 'vitest';
import { formatCurrency } from './currency';
import {
	buildPreorderOrdersCsv,
	buildPreorderTotalsCsv,
	buildSalesCsv,
	buildStockCsv,
	csvCell,
	csvFromRows,
	formatCsvDateTime,
	formatDateInput,
	preorderCsvFilename,
	salesCsvFilename,
	stockCsvFilename,
} from './csv';

test('csvCell quotes values and neutralizes spreadsheet formulas', () => {
	expect(csvCell('plain')).toBe('"plain"');
	expect(csvCell('a,b')).toBe('"a,b"');
	expect(csvCell('say "hi"')).toBe('"say ""hi"""');
	expect(csvCell(null)).toBe('""');
	expect(csvCell(undefined)).toBe('""');
	expect(csvCell(2.5)).toBe('"2.5"');

	for (const value of ['=1+1', '+SUM(A1)', '-2', '@cmd', '\tx', '\rx']) {
		expect(csvCell(value)).toBe(`"'${value}"`);
	}

	expect(
		csvFromRows(
			['A', 'B'],
			[
				['1', 'a"b'],
				['=x', 2],
			],
		),
	).toBe('"A","B"\r\n"1","a""b"\r\n"\'=x","2"');
});

test('CSV filenames use the Europe/Berlin date and safe form names', () => {
	// 22:30 UTC on July 1 is already July 2 in Europe/Berlin (CEST).
	const date = new Date(Date.UTC(2026, 6, 1, 22, 30));
	expect(formatDateInput(date)).toBe('2026-07-02');
	expect(stockCsvFilename(date)).toBe('stock-2026-07-02.csv');
	expect(salesCsvFilename('2026-12-27')).toBe('sales-2026-12-27.csv');
	expect(preorderCsvFilename('Demo Matsuri!', 'totals', date)).toBe(
		'preorder-demo-matsuri-2026-07-02-totals.csv',
	);
	expect(preorderCsvFilename(undefined, 'orders', date)).toBe(
		'preorder-form-2026-07-02-orders.csv',
	);
	expect(preorderCsvFilename('***', 'orders', date)).toBe(
		'preorder-form-2026-07-02-orders.csv',
	);
});

test('formatCsvDateTime renders Europe/Berlin time in CSV order', () => {
	expect(formatCsvDateTime(Date.UTC(2026, 6, 1, 22, 30))).toBe(
		'2026-07-02 00:30',
	);
	expect(formatCsvDateTime(Date.UTC(2026, 0, 1, 22, 30))).toBe(
		'2026-01-01 23:30',
	);
});

test('buildStockCsv keeps fixed column order, optional columns, and money formatting', () => {
	const minimal = buildStockCsv([
		{
			_id: 'p1',
			productname: '=Onigiri',
			price: 3.5,
			category: 'onigiri',
			supplier: 'HDJ',
			amount: 4,
			updatedAt: 0,
		},
	]);
	expect(minimal.split('\r\n')[0]).toBe(
		'"productname","price","category","supplier","amount","_id"',
	);
	expect(minimal).toContain('"\'=Onigiri"');
	expect(minimal).toContain(formatCurrency(3.5));
	expect(minimal).not.toContain('picture');
	expect(minimal).not.toContain('helperPrice');

	const full = buildStockCsv([
		{
			_id: 'p1' as never,
			productname: 'Onigiri "Tuna"',
			price: 3,
			category: 'onigiri',
			supplier: 'Otaku',
			amount: 10,
			picture: 'https://example.test/a.png',
			helperPrice: 2.5,
			supplyCost: 1.2,
			futureField: 'x',
		} as never,
	]);
	const [headers, row] = full.split('\r\n');
	expect(headers).toBe(
		'"productname","price","category","supplier","amount","picture","helperPrice","supplyCost","_id","futureField"',
	);
	expect(row).toContain('"Onigiri ""Tuna"""');
	expect(row).toContain(formatCurrency(2.5));
	expect(row).toContain(formatCurrency(1.2));
	expect(row).toContain('"10"');
	expect(row).toContain('"x"');
});

test('buildSalesCsv uses the selected-day headers and escapes operator text', () => {
	const csv = buildSalesCsv([
		{
			Time: '12:05',
			'Sale ID': 'sale-1',
			Operator: '=Evil',
			Helper: 'No',
			Product: 'Onigiri "Tuna"',
			Quantity: 2,
			'Unit price': formatCurrency(3),
			'Line total': formatCurrency(6),
			'Sale total': formatCurrency(6),
		},
	]);
	const [headers, row] = csv.split('\r\n');
	expect(headers).toBe(
		'"Time","Sale ID","Operator","Helper","Product","Quantity","Unit price","Line total","Sale total"',
	);
	expect(row).toContain('"\'=Evil"');
	expect(row).toContain('"Onigiri ""Tuna"""');
	expect(row).toContain(formatCurrency(6));
	expect(csv.split('\r\n')).toHaveLength(2);
	expect(buildSalesCsv([])).toBe(headers);
});

test('buildPreorderTotalsCsv renders section labels, quantities, and unknown costs', () => {
	const csv = buildPreorderTotalsCsv([
		{
			section: 'onigiri',
			productName: 'Onigiri Tuna',
			totalQuantity: 3,
			unitSupplyCost: 1.1,
			totalSupplyCost: 3.3,
		},
		{
			section: 'food',
			productName: '=Takoyaki',
			totalQuantity: 2,
			unitSupplyCost: null,
			totalSupplyCost: null,
		},
	]);
	const [headers, first, second] = csv.split('\r\n');
	expect(headers).toBe(
		'"Section","Product","Ordered quantity","Unit supply cost","Total supply cost"',
	);
	expect(first).toBe(
		`"Onigiri","Onigiri Tuna","3","${formatCurrency(1.1)}","${formatCurrency(3.3)}"`,
	);
	expect(second).toBe('"Food","\'=Takoyaki","2","Unknown","Unknown"');
});

test('buildPreorderOrdersCsv flattens order lines and skips submissions without items', () => {
	const timestamp = Date.UTC(2026, 6, 1, 22, 30);
	const { csv, rowCount } = buildPreorderOrdersCsv([
		{
			_creationTime: timestamp,
			firstName: 'Aiko',
			lastName: '=Tanaka',
			isHelper: false,
			items: [
				{ productName: 'Onigiri Tuna', quantity: 2 },
				{ productName: 'Ramune', quantity: 1 },
			],
		},
		{
			_creationTime: timestamp + 60_000,
			firstName: 'Empty',
			lastName: 'Order',
			isHelper: true,
			items: [],
		},
	]);
	expect(rowCount).toBe(2);
	const [headers, first, second] = csv.split('\r\n');
	expect(headers).toBe(
		'"Order time","First name","Last name","Helper","Product","Quantity","Items in order"',
	);
	expect(first).toBe(
		'"2026-07-02 00:30","Aiko","\'=Tanaka","No","Onigiri Tuna","2","3"',
	);
	expect(second).toBe(
		'"2026-07-02 00:30","Aiko","\'=Tanaka","No","Ramune","1","3"',
	);

	const empty = buildPreorderOrdersCsv([]);
	expect(empty.rowCount).toBe(0);
	expect(empty.csv).toBe(headers);
});
