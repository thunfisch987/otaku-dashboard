import { convexTest } from 'convex-test';
import type { TestConvex } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import type { Id } from './_generated/dataModel';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

type Test = TestConvex<typeof schema>;

let seedTokenCounter = 0;

async function seedProduct(
	t: Test,
	fields: {
		productname?: string;
		category?: 'onigiri' | 'food' | 'snacks' | 'other';
		price?: number;
		helperPrice?: number;
		amount?: number;
	} = {},
): Promise<Id<'products'>> {
	seedTokenCounter += 1;
	return await t.run((ctx) =>
		ctx.db.insert('products', {
			createToken: `seed-product-token-${String(seedTokenCounter).padStart(6, '0')}`,
			createFingerprint: `seed-product-fingerprint-${String(seedTokenCounter).padStart(6, '0')}`,
			productname: 'Onigiri',
			category: 'onigiri',
			supplier: 'Otaku',
			price: 3,
			amount: 10,
			updatedAt: 0,
			...fields,
		}),
	);
}

test('records the sale, line items, and stock decrement together', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
		price: 2.5,
		amount: 5,
	});

	const result = await t
		.withIdentity(operator)
		.mutation(api.transactions.checkout, {
			checkoutId: 'checkout-1',
			expectedTotal: 5,
			items: [{ productId, quantity: 2 }],
		});

	expect(result).toMatchObject({ total: 5, duplicate: false });
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(3);

	const sales = await t.run((ctx) => ctx.db.query('sales').collect());
	expect(sales).toHaveLength(1);
	expect(sales[0]).toMatchObject({
		_id: result.saleId,
		checkoutId: 'checkout-1',
		operatorName: 'Operator One',
		total: 5,
		isHelper: false,
		itemsSnapshot: [
			{
				productsId: productId,
				productName: 'Yakisoba',
				unitPrice: 2.5,
				quantity: 2,
				lineTotal: 5,
			},
		],
	});

	const items = await t.run((ctx) => ctx.db.query('saleItems').collect());
	expect(items).toHaveLength(1);
	expect(items[0]).toMatchObject({
		saleId: result.saleId,
		productsId: productId,
		productName: 'Yakisoba',
		unitPrice: 2.5,
		quantity: 2,
		lineTotal: 5,
	});
});

test('replaying a checkoutId returns the original sale without charging stock twice', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, { price: 2.5, amount: 2 });
	const asOperator = t.withIdentity(operator);
	const args = {
		checkoutId: 'retry-token',
		expectedTotal: 5,
		items: [{ productId, quantity: 2 }],
	};

	const first = await asOperator.mutation(api.transactions.checkout, args);
	expect(first.duplicate).toBe(false);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(0);

	// A price change after the sale must not block resolving the same attempt.
	await t.run((ctx) => ctx.db.patch(productId, { price: 4 }));

	// Stock is now empty; the replay must still resolve to the recorded sale
	// rather than failing the stock check or creating a second sale.
	const replay = await asOperator.mutation(api.transactions.checkout, args);
	expect(replay).toEqual({
		saleId: first.saleId,
		total: first.total,
		duplicate: true,
	});
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(0);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		1,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(1);
});

test('rejects replaying a checkoutId with different items or helper status', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, { price: 2.5, amount: 5 });
	const secondId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 1.5,
		amount: 5,
	});
	const asOperator = t.withIdentity(operator);
	const first = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'mismatch-token',
		expectedTotal: 5,
		items: [{ productId, quantity: 2 }],
	});
	expect(first.duplicate).toBe(false);

	// A stale retry token with a different cart must fail instead of reporting
	// success for an unrecorded cart.
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'mismatch-token',
			expectedTotal: 5,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('already used with different items or helper status');
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'mismatch-token',
			expectedTotal: 5,
			items: [
				{ productId, quantity: 1 },
				{ productId: secondId, quantity: 1 },
			],
		}),
	).rejects.toThrow('already used with different items or helper status');
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'mismatch-token',
			isHelper: true,
			expectedTotal: 5,
			items: [{ productId, quantity: 2 }],
		}),
	).rejects.toThrow('already used with different items or helper status');

	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(3);
	expect((await t.run((ctx) => ctx.db.get(secondId)))?.amount).toBe(5);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		1,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(1);

	// Equivalent normalized carts (split lines or explicit false) remain
	// idempotent retries.
	const equivalent = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'mismatch-token',
		isHelper: false,
		expectedTotal: 999,
		items: [
			{ productId, quantity: 1 },
			{ productId, quantity: 1 },
		],
	});
	expect(equivalent).toEqual({
		saleId: first.saleId,
		total: first.total,
		duplicate: true,
	});
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(3);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		1,
	);
});

test('rejects a checkout whose expected total does not match current prices before writing', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
		price: 2.5,
		amount: 5,
	});
	const asOperator = t.withIdentity(operator);

	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'stale-total',
			expectedTotal: 4,
			items: [{ productId, quantity: 2 }],
		}),
	).rejects.toThrow('Prices changed while you were confirming checkout');
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(5);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(0);

	// A price change after the quote must also reject the stale confirmed total
	// atomically, leaving stock and records untouched.
	await t.run((ctx) => ctx.db.patch(productId, { price: 3 }));
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'stale-total',
			expectedTotal: 5,
			items: [{ productId, quantity: 2 }],
		}),
	).rejects.toThrow('Prices changed while you were confirming checkout');
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(5);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);

	const committed = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'stale-total',
		expectedTotal: 6,
		items: [{ productId, quantity: 2 }],
	});
	expect(committed.total).toBe(6);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(3);
});

test('rejects a stale expected total when shared onigiri pricing changed', async () => {
	const t = convexTest(schema, modules);
	const pricingId = await t.run((ctx) =>
		ctx.db.insert('productCategoryPricing', {
			category: 'onigiri',
			price: 3,
			helperPrice: 2.5,
			updatedAt: 0,
		}),
	);
	const productId = await seedProduct(t, { price: 2, amount: 10 });
	const asOperator = t.withIdentity(operator);

	await t.run((ctx) => ctx.db.patch(pricingId, { price: 3.5 }));
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'stale-onigiri',
			expectedTotal: 6,
			items: [{ productId, quantity: 2 }],
		}),
	).rejects.toThrow('Prices changed while you were confirming checkout');
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(10);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);

	// The new shared price is accepted, proving the mutation used it rather
	// than the stale product document price.
	const committed = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'stale-onigiri',
		expectedTotal: 7,
		items: [{ productId, quantity: 2 }],
	});
	expect(committed.total).toBe(7);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(8);
});

test('refuses an insufficient-stock checkout without changing stock or recording a sale', async () => {
	const t = convexTest(schema, modules);
	const availableId = await seedProduct(t, {
		productname: 'Available',
		amount: 5,
	});
	const shortId = await seedProduct(t, {
		productname: 'Short',
		amount: 1,
	});

	await expect(
		t.withIdentity(operator).mutation(api.transactions.checkout, {
			checkoutId: 'too-much',
			expectedTotal: 12,
			items: [
				{ productId: availableId, quantity: 2 },
				{ productId: shortId, quantity: 2 },
			],
		}),
	).rejects.toThrow('Not enough stock for Short');

	expect((await t.run((ctx) => ctx.db.get(availableId)))?.amount).toBe(5);
	expect((await t.run((ctx) => ctx.db.get(shortId)))?.amount).toBe(1);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(0);
});

test('merges repeated product lines and rounds money to whole cents', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 1.1,
		amount: 10,
	});

	const result = await t
		.withIdentity(operator)
		.mutation(api.transactions.checkout, {
			checkoutId: 'duplicate-lines',
			expectedTotal: 3.3,
			items: [
				{ productId, quantity: 1 },
				{ productId, quantity: 2 },
			],
		});

	expect(result.total).toBe(3.3);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(7);
	const items = await t.run((ctx) => ctx.db.query('saleItems').collect());
	expect(items).toHaveLength(1);
	expect(items[0]).toMatchObject({
		productsId: productId,
		unitPrice: 1.1,
		quantity: 3,
		lineTotal: 3.3,
	});
});

test('prices onigiri from the shared productCategoryPricing row', async () => {
	const t = convexTest(schema, modules);
	await t.run((ctx) =>
		ctx.db.insert('productCategoryPricing', {
			category: 'onigiri',
			price: 3,
			helperPrice: 2.5,
			updatedAt: 0,
		}),
	);
	const productId = await seedProduct(t, { price: 2, amount: 10 });
	const asOperator = t.withIdentity(operator);

	const regular = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'onigiri-regular',
		expectedTotal: 6,
		items: [{ productId, quantity: 2 }],
	});
	expect(regular.total).toBe(6);
	const regularItems = await t.run((ctx) =>
		ctx.db
			.query('saleItems')
			.withIndex('by_saleId', (q) => q.eq('saleId', regular.saleId))
			.collect(),
	);
	expect(regularItems[0]?.unitPrice).toBe(3);

	const helper = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'onigiri-helper',
		isHelper: true,
		expectedTotal: 2.5,
		items: [{ productId, quantity: 1 }],
	});
	expect(helper.total).toBe(2.5);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(7);
});

test('uses helperPrice for helper checkout and regular price when absent', async () => {
	const t = convexTest(schema, modules);
	const discountedId = await seedProduct(t, {
		productname: 'Discounted',
		category: 'snacks',
		price: 4,
		helperPrice: 2.5,
		amount: 10,
	});
	const plainId = await seedProduct(t, {
		productname: 'Plain',
		category: 'food',
		price: 4,
		amount: 10,
	});
	const asOperator = t.withIdentity(operator);

	const helper = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'helper-checkout',
		isHelper: true,
		expectedTotal: 6.5,
		items: [
			{ productId: discountedId, quantity: 1 },
			{ productId: plainId, quantity: 1 },
		],
	});
	expect(helper.total).toBe(6.5);

	const regular = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'regular-checkout',
		expectedTotal: 8,
		items: [
			{ productId: discountedId, quantity: 1 },
			{ productId: plainId, quantity: 1 },
		],
	});
	expect(regular.total).toBe(8);
});

test('lists a day of sales from the stored items snapshot', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 2.5,
		amount: 5,
	});
	const asOperator = t.withIdentity(operator);
	const before = Date.now();
	const result = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'day-sale',
		expectedTotal: 5,
		isHelper: true,
		items: [{ productId, quantity: 2 }],
	});
	const after = Date.now();

	const page = await asOperator.query(api.transactions.listSalesForDay, {
		dayStart: before,
		dayEnd: after + 1000,
		paginationOpts: { numItems: 10, cursor: null },
	});
	expect(page.page).toHaveLength(1);
	expect(page.page[0]).toMatchObject({
		_id: result.saleId,
		isHelper: true,
		total: 5,
		items: [
			{
				productsId: productId,
				productName: 'Snack',
				unitPrice: 2.5,
				quantity: 2,
				lineTotal: 5,
			},
		],
	});
});

test('refuses checkout and revertSale when unauthenticated', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, { amount: 5 });

	await expect(
		t.mutation(api.transactions.checkout, {
			checkoutId: 'anonymous',
			expectedTotal: 3,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('Not authenticated');
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(5);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);

	const sale = await t
		.withIdentity(operator)
		.mutation(api.transactions.checkout, {
			checkoutId: 'operator-sale',
			expectedTotal: 3,
			items: [{ productId, quantity: 1 }],
		});
	await expect(
		t.mutation(api.transactions.revertSale, { saleId: sale.saleId }),
	).rejects.toThrow('Not authenticated');
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		1,
	);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(4);
});

test('revertSale restores stock and deletes the sale with its line items', async () => {
	const t = convexTest(schema, modules);
	const firstId = await seedProduct(t, { productname: 'First', amount: 5 });
	const secondId = await seedProduct(t, {
		productname: 'Second',
		category: 'food',
		amount: 4,
	});
	const asOperator = t.withIdentity(operator);
	const sale = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'to-revert',
		expectedTotal: 15,
		items: [
			{ productId: firstId, quantity: 2 },
			{ productId: secondId, quantity: 3 },
		],
	});
	expect((await t.run((ctx) => ctx.db.get(firstId)))?.amount).toBe(3);
	expect((await t.run((ctx) => ctx.db.get(secondId)))?.amount).toBe(1);

	await asOperator.mutation(api.transactions.revertSale, {
		saleId: sale.saleId,
	});
	expect((await t.run((ctx) => ctx.db.get(firstId)))?.amount).toBe(5);
	expect((await t.run((ctx) => ctx.db.get(secondId)))?.amount).toBe(4);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(0);

	// Retrying after a lost response must succeed without restoring stock
	// again or recreating records.
	await expect(
		asOperator.mutation(api.transactions.revertSale, {
			saleId: sale.saleId,
		}),
	).resolves.toBeNull();
	expect((await t.run((ctx) => ctx.db.get(firstId)))?.amount).toBe(5);
	expect((await t.run((ctx) => ctx.db.get(secondId)))?.amount).toBe(4);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(0);
});

test('rejects invalid quantities and empty carts without recording anything', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, { amount: 5 });
	const asOperator = t.withIdentity(operator);

	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'zero-quantity',
			expectedTotal: 3,
			items: [{ productId, quantity: 0 }],
		}),
	).rejects.toThrow('Product quantities must be positive whole numbers');
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'empty-cart',
			expectedTotal: 0,
			items: [],
		}),
	).rejects.toThrow('A checkout must contain between 1 and 100 products');
	await expect(
		asOperator.mutation(api.transactions.checkout, {
			checkoutId: 'negative-total',
			expectedTotal: -1,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('Expected total must be a finite non-negative number');

	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(5);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
});
