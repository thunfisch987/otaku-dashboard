import { convexTest } from 'convex-test';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { internal } from './_generated/api';
import schema from './schema';
import { modules } from './test.setup';

const ENV_KEYS = [
	'ENABLE_DEV_TOOLS',
	'NUXT_PUBLIC_SITE_URL',
	'SITE_URL',
] as const;

let previousEnv: Map<string, string | undefined>;

beforeEach(() => {
	previousEnv = new Map(ENV_KEYS.map((key) => [key, process.env[key]]));
	for (const key of ENV_KEYS) delete process.env[key];
});

afterEach(() => {
	for (const [key, value] of previousEnv) {
		if (value === undefined) delete process.env[key];
		else process.env[key] = value;
	}
});

function enableDevTools() {
	process.env.NUXT_PUBLIC_SITE_URL = 'http://localhost:3001';
	process.env.ENABLE_DEV_TOOLS = 'true';
}

test('dev seed mutations refuse to run without the explicit non-production opt-in', async () => {
	const t = convexTest(schema, modules);

	await expect(
		t.mutation(internal.devSeed.insertDemoData, {}),
	).rejects.toThrow('Dev tools are disabled');
	await expect(
		t.mutation(internal.devSeed.clearDemoData, {}),
	).rejects.toThrow('Dev tools are disabled');
	await expect(
		t.mutation(internal.devSeed.purgeDevAuthUser, { authId: 'auth-1' }),
	).rejects.toThrow('Dev tools are disabled');
	await expect(
		t.mutation(internal.devSeed.markDevAuthUserReady, { authId: 'auth-1' }),
	).rejects.toThrow('Dev tools are disabled');
	await expect(
		t.query(internal.devSeed.findDevAuthUser, {
			email: 'dev@example.test',
		}),
	).rejects.toThrow('Dev tools are disabled');
	await expect(t.action(internal.devSeed.seed, {})).rejects.toThrow(
		'Dev tools are disabled',
	);

	process.env.ENABLE_DEV_TOOLS = 'true';
	process.env.SITE_URL = 'https://www.lilbitgay.de';
	await expect(
		t.mutation(internal.devSeed.insertDemoData, {}),
	).rejects.toThrow('Dev tools are disabled');
	expect(
		await t.run((ctx) => ctx.db.query('products').collect()),
	).toHaveLength(0);
}, 90_000);

test('insertDemoData creates coherent fixtures and is idempotent', async () => {
	enableDevTools();
	const t = convexTest(schema, modules);

	const first = await t.mutation(internal.devSeed.insertDemoData, {});
	expect(first).toEqual({
		products: 6,
		sales: 11,
		submissions: 2,
		formSlug: 'dev-demo',
	});

	const data = await t.run(async (ctx) => ({
		products: await ctx.db.query('products').collect(),
		pricing: await ctx.db.query('productCategoryPricing').collect(),
		sales: await ctx.db.query('sales').collect(),
		saleItems: await ctx.db.query('saleItems').collect(),
		forms: await ctx.db.query('preorderForms').collect(),
		formItems: await ctx.db.query('preorderFormItems').collect(),
		formTotals: await ctx.db.query('preorderFormTotals').collect(),
		submissions: await ctx.db.query('preorderSubmissions').collect(),
		submissionItems: await ctx.db
			.query('preorderSubmissionItems')
			.collect(),
		stats: await ctx.db.query('preorderFormStats').collect(),
	}));

	expect(data.pricing).toHaveLength(1);
	expect(data.pricing[0]).toMatchObject({
		category: 'onigiri',
		price: 3,
		helperPrice: 2.5,
	});
	expect(data.products).toHaveLength(6);
	expect(
		Object.fromEntries(
			data.products.map((product) => [product.productname, product]),
		),
	).toMatchObject({
		'[demo] Onigiri Tuna Mayo': { amount: 24, category: 'onigiri' },
		'[demo] Onigiri Salmon': { amount: 0, category: 'onigiri' },
		'[demo] Ramune': { amount: 18, category: 'snacks' },
		'[demo] Pocky': { amount: 4, category: 'snacks' },
		'[demo] Takoyaki': { amount: 12, category: 'food' },
		'[demo] Manga Print': { amount: 3, category: 'other' },
	});

	expect(data.sales).toHaveLength(11);
	expect(data.saleItems).toHaveLength(20);
	for (const sale of data.sales) {
		const items = data.saleItems.filter((item) => item.saleId === sale._id);
		expect(sale.checkoutId.startsWith('dev-seed-')).toBe(true);
		expect(items.length).toBeGreaterThan(0);
		expect(sale.itemsSnapshot).toHaveLength(items.length);
		expect(sale.total).toBe(
			Math.round(
				items.reduce((sum, item) => sum + item.lineTotal, 0) * 100,
			) / 100,
		);
		for (const item of items) {
			expect(item.lineTotal).toBe(
				Math.round(item.unitPrice * 100 * item.quantity) / 100,
			);
		}
	}
	const helperOnigiriSale = data.sales.find(
		(sale) => sale.checkoutId === 'dev-seed-1',
	);
	expect(helperOnigiriSale).toMatchObject({ isHelper: true, total: 11.5 });
	const nonHelperOnigiriSale = data.sales.find(
		(sale) => sale.checkoutId === 'dev-seed-0',
	);
	expect(nonHelperOnigiriSale).toMatchObject({
		isHelper: false,
		total: 13,
	});

	expect(data.forms).toHaveLength(1);
	expect(data.forms[0]).toMatchObject({
		slug: 'dev-demo',
		name: 'Demo Matsuri',
		isActive: true,
		includeFood: true,
		includeSnacks: true,
	});
	expect(data.formItems).toHaveLength(5);
	expect(data.formTotals).toHaveLength(5);
	const totalsByProduct = new Map(
		data.formTotals.map((total) => [total.productId, total.quantity]),
	);
	expect(
		data.formItems.map((item) => ({
			productName: item.productName,
			quantity: totalsByProduct.get(item.productId),
		})),
	).toEqual(
		expect.arrayContaining([
			{ productName: '[demo] Onigiri Tuna Mayo', quantity: 2 },
			{ productName: '[demo] Ramune', quantity: 1 },
			{ productName: '[demo] Takoyaki', quantity: 2 },
		]),
	);
	expect(data.submissions).toHaveLength(2);
	expect(data.submissionItems).toHaveLength(3);
	expect(
		data.submissions.map((submission) => ({
			firstName: submission.firstName,
			lastName: submission.lastName,
			isHelper: submission.isHelper,
		})),
	).toEqual([
		{ firstName: 'Aiko', lastName: 'Tanaka', isHelper: false },
		{ firstName: 'Ben', lastName: 'Okafor', isHelper: true },
	]);
	expect(data.stats).toHaveLength(1);
	expect(data.stats[0]?.submissionCount).toBe(2);

	const second = await t.mutation(internal.devSeed.insertDemoData, {});
	expect(second).toEqual({
		products: 6,
		sales: 0,
		submissions: 0,
		formSlug: 'dev-demo',
	});
	const counts = await t.run(async (ctx) => ({
		products: (await ctx.db.query('products').collect()).length,
		pricing: (await ctx.db.query('productCategoryPricing').collect())
			.length,
		sales: (await ctx.db.query('sales').collect()).length,
		saleItems: (await ctx.db.query('saleItems').collect()).length,
		formItems: (await ctx.db.query('preorderFormItems').collect()).length,
		totals: (await ctx.db.query('preorderFormTotals').collect()).length,
		submissions: (await ctx.db.query('preorderSubmissions').collect())
			.length,
		stats: (await ctx.db.query('preorderFormStats').collect()).length,
	}));
	expect(counts).toEqual({
		products: 6,
		pricing: 1,
		sales: 11,
		saleItems: 20,
		formItems: 5,
		totals: 5,
		submissions: 2,
		stats: 1,
	});
}, 90_000);

test('insertDemoData preserves operator pricing and clearDemoData removes only demo rows', async () => {
	enableDevTools();
	const t = convexTest(schema, modules);
	const real = await t.run(async (ctx) => {
		await ctx.db.insert('productCategoryPricing', {
			category: 'onigiri',
			price: 4.5,
			helperPrice: 3.5,
			updatedAt: 1,
		});
		const productId = await ctx.db.insert('products', {
			createToken: 'dev-seed-test-product-token-0001',
			createFingerprint: 'dev-seed-test-product-fingerprint-0001',
			productname: 'Real Onigiri',
			category: 'onigiri',
			supplier: 'HDJ',
			price: 99,
			amount: 5,
			updatedAt: 1,
		});
		const saleId = await ctx.db.insert('sales', {
			checkoutId: 'real-sale',
			operatorName: 'Operator One',
			timestamp: 1,
			total: 4.5,
			isHelper: false,
			itemsSnapshot: [
				{
					productsId: productId,
					productName: 'Real Onigiri',
					unitPrice: 4.5,
					quantity: 1,
					lineTotal: 4.5,
				},
			],
		});
		await ctx.db.insert('saleItems', {
			saleId,
			productsId: productId,
			productName: 'Real Onigiri',
			unitPrice: 4.5,
			quantity: 1,
			lineTotal: 4.5,
		});
		return { productId, saleId };
	});

	await t.mutation(internal.devSeed.insertDemoData, {});
	const pricingDuringSeed = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(pricingDuringSeed).toHaveLength(1);
	expect(pricingDuringSeed[0]).toMatchObject({
		price: 4.5,
		helperPrice: 3.5,
	});
	const demoOnigiriSale = await t.run((ctx) =>
		ctx.db
			.query('sales')
			.withIndex('by_checkoutId', (q) => q.eq('checkoutId', 'dev-seed-0'))
			.first(),
	);
	expect(demoOnigiriSale?.total).toBe(16);

	const cleared = await t.mutation(internal.devSeed.clearDemoData, {});
	expect(cleared).toEqual({ products: 6, sales: 11, forms: 1 });

	const after = await t.run(async (ctx) => ({
		products: await ctx.db.query('products').collect(),
		sales: await ctx.db.query('sales').collect(),
		saleItems: await ctx.db.query('saleItems').collect(),
		pricing: await ctx.db.query('productCategoryPricing').collect(),
		forms: await ctx.db.query('preorderForms').collect(),
		formItems: await ctx.db.query('preorderFormItems').collect(),
		totals: await ctx.db.query('preorderFormTotals').collect(),
		submissions: await ctx.db.query('preorderSubmissions').collect(),
		submissionItems: await ctx.db
			.query('preorderSubmissionItems')
			.collect(),
		stats: await ctx.db.query('preorderFormStats').collect(),
		windows: await ctx.db.query('preorderFormSubmissionWindows').collect(),
	}));
	expect(after.products.map((product) => product._id)).toEqual([
		real.productId,
	]);
	expect(after.sales.map((sale) => sale._id)).toEqual([real.saleId]);
	expect(after.saleItems).toHaveLength(1);
	expect(after.saleItems[0]?.productsId).toBe(real.productId);
	expect(after.pricing).toHaveLength(1);
	expect(after.pricing[0]).toMatchObject({
		price: 4.5,
		helperPrice: 3.5,
	});
	expect(after.forms).toHaveLength(0);
	expect(after.formItems).toHaveLength(0);
	expect(after.totals).toHaveLength(0);
	expect(after.submissions).toHaveLength(0);
	expect(after.submissionItems).toHaveLength(0);
	expect(after.stats).toHaveLength(0);
	expect(after.windows).toHaveLength(0);

	expect(await t.mutation(internal.devSeed.clearDemoData, {})).toEqual({
		products: 0,
		sales: 0,
		forms: 0,
	});
}, 90_000);
