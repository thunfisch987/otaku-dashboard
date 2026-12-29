import { convexTest } from 'convex-test';
import type { TestConvex } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import type { Id } from './_generated/dataModel';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };
let seedTokenCounter = 0;

type Test = TestConvex<typeof schema>;

const pageArgs = { paginationOpts: { numItems: 20, cursor: null } };

async function seedProduct(
	t: Test,
	fields: {
		productname?: string;
		category?: 'onigiri' | 'food' | 'snacks' | 'other';
		price?: number;
		helperPrice?: number;
		supplyCost?: number;
		amount?: number;
		updatedAt?: number;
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

async function seedPricing(
	t: Test,
	fields: { price?: number; helperPrice?: number; updatedAt?: number } = {},
): Promise<Id<'productCategoryPricing'>> {
	return await t.run((ctx) =>
		ctx.db.insert('productCategoryPricing', {
			category: 'onigiri',
			price: fields.price ?? 3,
			...(fields.helperPrice === undefined
				? {}
				: { helperPrice: fields.helperPrice }),
			updatedAt: fields.updatedAt ?? 0,
		}),
	);
}

test('product queries and mutations require an operator identity', async () => {
	const t = convexTest(schema, modules);
	await seedPricing(t);
	const productId = await seedProduct(t);

	await expect(t.query(api.products.list, pageArgs)).rejects.toThrow(
		'Not authenticated',
	);
	await expect(t.query(api.products.listForPos, pageArgs)).rejects.toThrow(
		'Not authenticated',
	);
	await expect(
		t.query(api.products.byIds, { ids: [productId] }),
	).rejects.toThrow('Not authenticated');
	await expect(
		t.query(api.products.getById, { id: productId }),
	).rejects.toThrow('Not authenticated');
	await expect(t.query(api.products.getOnigiriPricing, {})).rejects.toThrow(
		'Not authenticated',
	);
	await expect(
		t.query(api.products.getOnigiriPricingImpact, { now: 0 }),
	).rejects.toThrow('Not authenticated');
	await expect(
		t.query(api.products.getPreorderFormUsage, { productId }),
	).rejects.toThrow('Not authenticated');
	await expect(
		t.mutation(api.products.create, {
			createToken: 'anonymous-create-token-0001',
			productname: 'New',
			category: 'other',
			price: 1,
			supplier: 'HDJ',
			amount: 1,
		}),
	).rejects.toThrow('Not authenticated!');
	await expect(
		t.mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: 0,
			price: 4,
		}),
	).rejects.toThrow('Not authenticated!');
	await expect(
		t.mutation(api.products.remove, { id: productId }),
	).rejects.toThrow('Not authenticated!');
	await expect(
		t.mutation(api.products.removeMany, { ids: [productId] }),
	).rejects.toThrow('Not authenticated!');
});

test('updateOnigiriPricing validates prices and can clear the helper price', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	await seedPricing(t, { price: 2.5, helperPrice: 2 });

	await expect(
		asOperator.mutation(api.products.updateOnigiriPricing, {
			price: 0,
			helperPrice: null,
		}),
	).rejects.toThrow('Onigiri regular price must be a number above 0');
	await expect(
		asOperator.mutation(api.products.updateOnigiriPricing, {
			price: Number.NaN,
			helperPrice: null,
		}),
	).rejects.toThrow('Onigiri regular price must be a number above 0');
	await expect(
		asOperator.mutation(api.products.updateOnigiriPricing, {
			price: 4,
			helperPrice: -1,
		}),
	).rejects.toThrow('Helper price must be a finite non-negative number');
	await expect(
		asOperator.mutation(api.products.updateOnigiriPricing, {
			price: 4,
			helperPrice: 4.5,
		}),
	).rejects.toThrow('Helper price cannot be higher than the regular price');

	const unchanged = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(unchanged).toHaveLength(1);

	await asOperator.mutation(api.products.updateOnigiriPricing, {
		price: 4.5,
		helperPrice: 3,
	});
	const rows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(rows).toHaveLength(1);
	expect(rows[0]).toMatchObject({
		category: 'onigiri',
		price: 4.5,
		helperPrice: 3,
	});

	await asOperator.mutation(api.products.updateOnigiriPricing, {
		price: 4,
		helperPrice: null,
	});
	const cleared = await asOperator.query(api.products.getOnigiriPricing, {});
	expect(cleared).toMatchObject({ price: 4 });
	expect(cleared?.helperPrice).toBeUndefined();

	await t.run((ctx) => ctx.db.delete(cleared!._id));
	await asOperator.mutation(api.products.updateOnigiriPricing, {
		price: 3.25,
		helperPrice: 2.5,
	});
	const recreated = await asOperator.query(
		api.products.getOnigiriPricing,
		{},
	);
	expect(recreated).toMatchObject({
		category: 'onigiri',
		price: 3.25,
		helperPrice: 2.5,
	});
});

test('create seeds shared Onigiri pricing and rejects conflicting helper prices', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);

	await expect(
		asOperator.mutation(api.products.create, {
			createToken: 'zero-onigiri-token-0001',
			productname: 'Zero Onigiri',
			category: 'onigiri',
			price: 0,
			helperPrice: 0,
			supplier: 'HDJ',
			amount: 4,
		}),
	).rejects.toThrow('Onigiri regular price must be a number above 0');
	expect(
		await t.run((ctx) => ctx.db.query('products').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) => ctx.db.query('productCategoryPricing').collect()),
	).toHaveLength(0);

	const firstCreated = await asOperator.mutation(api.products.create, {
		createToken: 'first-onigiri-token-0001',
		productname: 'First Onigiri',
		category: 'onigiri',
		price: 3.5,
		helperPrice: 2.5,
		supplyCost: 1.2,
		supplier: 'HDJ',
		amount: 12,
	});
	const first = await t.run((ctx) => ctx.db.get(firstCreated.productId));
	expect(first).toMatchObject({
		productname: 'First Onigiri',
		price: 3.5,
		helperPrice: 2.5,
		supplyCost: 1.2,
		amount: 12,
	});
	const pricing = await asOperator.query(api.products.getOnigiriPricing, {});
	expect(pricing).toMatchObject({ price: 3.5, helperPrice: 2.5 });

	await expect(
		asOperator.mutation(api.products.create, {
			createToken: 'conflicting-onigiri-token-0001',
			productname: 'Conflicting Onigiri',
			category: 'onigiri',
			price: 9,
			helperPrice: 1,
			supplier: 'Otaku',
			amount: 5,
		}),
	).rejects.toThrow('Onigiri prices are shared by every Onigiri product');
	const products = await t.run((ctx) => ctx.db.query('products').collect());
	expect(products).toHaveLength(1);
	expect(await asOperator.query(api.products.getOnigiriPricing, {})).toEqual(
		pricing,
	);

	const sharedCreated = await asOperator.mutation(api.products.create, {
		createToken: 'shared-price-onigiri-token-0001',
		productname: 'Shared Price Onigiri',
		category: 'onigiri',
		price: 99,
		helperPrice: 2.5,
		supplier: 'Otaku',
		amount: 3,
	});
	const shared = await t.run((ctx) => ctx.db.get(sharedCreated.productId));
	expect(shared).toMatchObject({ price: 3.5, helperPrice: 2.5 });
});

test('reads apply shared Onigiri pricing to Onigiri products only', async () => {
	const t = convexTest(schema, modules);
	await seedPricing(t, { price: 3, helperPrice: 2.5 });
	const onigiriId = await seedProduct(t, {
		productname: 'Onigiri',
		category: 'onigiri',
		price: 9,
		helperPrice: 8,
	});
	const snackId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 2.25,
		helperPrice: 1.75,
	});
	const asOperator = t.withIdentity(operator);

	expect(
		await asOperator.query(api.products.getById, { id: onigiriId }),
	).toMatchObject({
		productname: 'Onigiri',
		price: 3,
		helperPrice: 2.5,
	});
	expect(
		await asOperator.query(api.products.getById, { id: snackId }),
	).toMatchObject({
		price: 2.25,
		helperPrice: 1.75,
	});
	expect(
		await asOperator.query(api.products.byIds, {
			ids: [onigiriId, snackId],
		}),
	).toMatchObject([
		{ productname: 'Onigiri', price: 3, helperPrice: 2.5 },
		{ productname: 'Snack', price: 2.25, helperPrice: 1.75 },
	]);

	const list = await asOperator.query(api.products.list, pageArgs);
	expect(list.page).toHaveLength(2);
	expect(
		list.page.find((product) => product._id === onigiriId),
	).toMatchObject({
		price: 3,
		helperPrice: 2.5,
	});
	const snacks = await asOperator.query(api.products.listForPos, {
		...pageArgs,
		category: 'snacks',
	});
	expect(snacks.page).toHaveLength(1);
	expect(snacks.page[0]).toMatchObject({
		productname: 'Snack',
		price: 2.25,
	});

	await expect(
		asOperator.query(api.products.byIds, {
			ids: Array.from({ length: 201 }, () => onigiriId),
		}),
	).rejects.toThrow('Too many products requested at once');
	expect(
		await asOperator.query(api.products.getById, { id: onigiriId }),
	).not.toBeNull();
});

test('update handles category changes and Onigiri shared pricing conflicts', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	const snackId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 4,
		helperPrice: 2.5,
	});

	await asOperator.mutation(api.products.update, {
		id: snackId,
		expectedUpdatedAt: 0,
		category: 'onigiri',
	});
	const moved = await t.run((ctx) => ctx.db.get(snackId));
	expect(moved).toMatchObject({
		category: 'onigiri',
		price: 4,
		helperPrice: 2.5,
	});
	expect(
		await asOperator.query(api.products.getOnigiriPricing, {}),
	).toMatchObject({
		price: 4,
		helperPrice: 2.5,
	});

	const updatedId = await seedProduct(t, {
		productname: 'Second Onigiri',
		category: 'onigiri',
		price: 9,
		helperPrice: 8,
	});
	await expect(
		asOperator.mutation(api.products.update, {
			id: updatedId,
			expectedUpdatedAt: 0,
			helperPrice: 1,
		}),
	).rejects.toThrow('Onigiri prices are shared by every Onigiri product');
	expect(await t.run((ctx) => ctx.db.get(updatedId))).toMatchObject({
		price: 9,
		helperPrice: 8,
	});

	const foodId = await seedProduct(t, {
		productname: 'Food',
		category: 'food',
		price: 5,
		helperPrice: 4,
	});
	await asOperator.mutation(api.products.update, {
		id: foodId,
		expectedUpdatedAt: 0,
		price: 6,
		helperPrice: null,
		supplyCost: null,
		amount: 2,
		expectedAmount: 10,
	});
	const food = await t.run((ctx) => ctx.db.get(foodId));
	expect(food).toMatchObject({ price: 6, amount: 2 });
	expect(food?.helperPrice).toBeUndefined();
	expect(food?.supplyCost).toBeUndefined();

	await expect(
		asOperator.mutation(api.products.update, {
			id: foodId,
			expectedUpdatedAt: (await t.run((ctx) => ctx.db.get(foodId)))!
				.updatedAt,
			price: -1,
		}),
	).rejects.toThrow('Price must be non-negative');
	await expect(
		asOperator.mutation(api.products.update, {
			id: foodId,
			expectedUpdatedAt: (await t.run((ctx) => ctx.db.get(foodId)))!
				.updatedAt,
			amount: 1.5,
		}),
	).rejects.toThrow('Amount must be a non-negative integer');
	await expect(
		asOperator.mutation(api.products.update, {
			id: foodId,
			expectedUpdatedAt: (await t.run((ctx) => ctx.db.get(foodId)))!
				.updatedAt,
			helperPrice: 7,
		}),
	).rejects.toThrow('Helper price cannot be higher than the regular price');
});

test('getPreorderFormUsage lists the forms using a product', async () => {
	const t = convexTest(schema, modules);
	const usedId = await seedProduct(t, { productname: 'Onigiri' });
	const unusedId = await seedProduct(t, {
		productname: 'Unused',
		category: 'other',
	});
	await createFormWithProduct(t, usedId, 'Spring Event');
	const asOperator = t.withIdentity(operator);

	expect(
		await asOperator.query(api.products.getPreorderFormUsage, {
			productId: usedId,
		}),
	).toEqual({ used: true, names: ['Spring Event'], truncated: false });
	expect(
		await asOperator.query(api.products.getPreorderFormUsage, {
			productId: unusedId,
		}),
	).toEqual({ used: false, names: [], truncated: false });
});

test('changing the category of a product used on a preorder form requires confirmation', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	await seedPricing(t, { price: 3 });
	const usedId = await seedProduct(t, {
		productname: 'Onigiri',
		category: 'onigiri',
		price: 3,
	});
	const form = await createFormWithProduct(t, usedId, 'Spring Event');

	await expect(
		asOperator.mutation(api.products.update, {
			id: usedId,
			expectedUpdatedAt: 0,
			category: 'food',
			price: 5,
		}),
	).rejects.toThrow(
		/Onigiri is used on preorder forms \(Spring Event\)\. Changing its category from Onigiri to Food/,
	);
	expect(await t.run((ctx) => ctx.db.get(usedId))).toMatchObject({
		category: 'onigiri',
		price: 3,
		updatedAt: 0,
	});
	expect(
		await asOperator.query(api.preorders.publicForm, {
			slug: form.slug,
			now: 0,
		}),
	).toMatchObject({
		items: [{ productId: usedId, section: 'onigiri', price: 3 }],
	});

	// Non-category edits on a used product, and category edits on an unused
	// product, do not need category confirmation.
	await asOperator.mutation(api.products.update, {
		id: usedId,
		expectedUpdatedAt: 0,
		productname: 'Renamed Onigiri',
		category: 'onigiri',
	});
	const renamed = await t.run((ctx) => ctx.db.get(usedId));
	const unusedId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 2,
	});
	await asOperator.mutation(api.products.update, {
		id: unusedId,
		expectedUpdatedAt: 0,
		category: 'food',
	});
	expect(await t.run((ctx) => ctx.db.get(unusedId))).toMatchObject({
		category: 'food',
	});

	await asOperator.mutation(api.products.update, {
		id: usedId,
		expectedUpdatedAt: renamed!.updatedAt,
		category: 'food',
		price: 5,
		confirmCategoryChange: true,
	});
	expect(await t.run((ctx) => ctx.db.get(usedId))).toMatchObject({
		category: 'food',
		price: 5,
	});
	// The existing form keeps its section while the public price follows the
	// product's new (non-Onigiri) category.
	expect(
		await asOperator.query(api.preorders.publicForm, {
			slug: form.slug,
			now: 0,
		}),
	).toMatchObject({
		items: [
			{
				productId: usedId,
				productname: 'Renamed Onigiri',
				section: 'onigiri',
				price: 5,
			},
		],
	});
});

test('remove and removeMany refuse products with sale history and delete only safe rows', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	const freeOne = await seedProduct(t, {
		productname: 'Free One',
		category: 'other',
		price: 1,
	});
	const freeTwo = await seedProduct(t, {
		productname: 'Free Two',
		category: 'other',
		price: 2,
	});
	const soldOne = await seedProduct(t, {
		productname: 'Sold One',
		category: 'other',
		price: 3,
	});
	const soldTwo = await seedProduct(t, {
		productname: 'Sold Two',
		category: 'other',
		price: 4,
	});
	await t.run(async (ctx) => {
		const saleId = await ctx.db.insert('sales', {
			checkoutId: 'seed-sale',
			operatorName: 'Operator One',
			timestamp: 1,
			total: 7,
			isHelper: false,
			itemsSnapshot: [
				{
					productsId: soldOne,
					productName: 'Sold One',
					unitPrice: 3,
					quantity: 1,
					lineTotal: 3,
				},
				{
					productsId: soldTwo,
					productName: 'Sold Two',
					unitPrice: 4,
					quantity: 1,
					lineTotal: 4,
				},
			],
		});
		await ctx.db.insert('saleItems', {
			saleId,
			productsId: soldOne,
			productName: 'Sold One',
			unitPrice: 3,
			quantity: 1,
			lineTotal: 3,
		});
		await ctx.db.insert('saleItems', {
			saleId,
			productsId: soldTwo,
			productName: 'Sold Two',
			unitPrice: 4,
			quantity: 1,
			lineTotal: 4,
		});
	});

	await expect(
		asOperator.mutation(api.products.remove, { id: soldOne }),
	).rejects.toThrow('has sale history and cannot be deleted');
	expect(await t.run((ctx) => ctx.db.get(soldOne))).not.toBeNull();

	await expect(
		asOperator.mutation(api.products.removeMany, {
			ids: [freeOne, soldTwo],
		}),
	).rejects.toThrow('No selected products were deleted');
	expect(await t.run((ctx) => ctx.db.get(freeOne))).not.toBeNull();
	expect(await t.run((ctx) => ctx.db.get(soldTwo))).not.toBeNull();

	await asOperator.mutation(api.products.removeMany, {
		ids: [freeOne, freeTwo],
	});
	expect(await t.run((ctx) => ctx.db.get(freeOne))).toBeNull();
	expect(await t.run((ctx) => ctx.db.get(freeTwo))).toBeNull();
	expect(await t.run((ctx) => ctx.db.get(soldOne))).not.toBeNull();
	expect(await t.run((ctx) => ctx.db.get(soldTwo))).not.toBeNull();

	await expect(
		asOperator.mutation(api.products.remove, { id: freeOne }),
	).rejects.toThrow('Product no longer exists');
});

test('getOnigiriPricingImpact counts onigiri products and currently open forms', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	const now = 1_000_000;
	await seedProduct(t, { productname: 'Onigiri A', category: 'onigiri' });
	await seedProduct(t, { productname: 'Onigiri B', category: 'onigiri' });
	await seedProduct(t, { productname: 'Snack', category: 'snacks' });

	await t.run(async (ctx) => {
		const insertForm = (fields: {
			isActive: boolean;
			closeAt: number | null;
		}) =>
			ctx.db.insert('preorderForms', {
				createToken: `form-token-${Math.random()}`,
				createFingerprint: `form-fingerprint-${Math.random()}`,
				name: 'Form',
				eventDate: now + 1000,
				closeAt: fields.closeAt,
				isActive: fields.isActive,
				slug: `form-${Math.random()}`,
				includeFood: false,
				includeSnacks: false,
				updatedAt: now,
			});
		await insertForm({ isActive: true, closeAt: null });
		await insertForm({ isActive: true, closeAt: now + 1 });
		await insertForm({ isActive: true, closeAt: now });
		await insertForm({ isActive: true, closeAt: now - 1 });
		await insertForm({ isActive: false, closeAt: now + 10_000 });
	});

	expect(
		await asOperator.query(api.products.getOnigiriPricingImpact, { now }),
	).toEqual({
		onigiriProductCount: 2,
		activeFormCount: 2,
		countsTruncated: false,
	});

	await expect(
		asOperator.query(api.products.getOnigiriPricingImpact, {
			now: Number.POSITIVE_INFINITY,
		}),
	).rejects.toThrow('Current time must be a finite number');
});

async function createFormWithProduct(
	t: Test,
	productId: Id<'products'>,
	name: string,
) {
	return await t.withIdentity(operator).mutation(api.preorders.createForm, {
		createToken: `create-form-token-${name}-1234567890`,
		name,
		eventDate: 1,
		closeAt: null,
		isActive: true,
		includeFood: false,
		includeSnacks: false,
		items: [{ productId, section: 'onigiri' }],
	});
}

test('refuses a stale stock overwrite and leaves the product unchanged', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
	});

	await expect(
		t.withIdentity(operator).mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: 0,
			productname: 'Renamed after stale stock',
			amount: 4,
			expectedAmount: 8,
		}),
	).rejects.toThrow(/stock changed from 8 to 10/);

	expect(await t.run((ctx) => ctx.db.get(productId))).toMatchObject({
		productname: 'Yakisoba',
		amount: 10,
		updatedAt: 0,
	});
});

test('rejects an unguarded or invalid stock update without changing the product', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
	});
	const asOperator = t.withIdentity(operator);

	await expect(
		asOperator.mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: 0,
			amount: 4,
		}),
	).rejects.toThrow(/require the current stock quantity/);
	await expect(
		asOperator.mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: 0,
			amount: 4,
			expectedAmount: -1,
		}),
	).rejects.toThrow(/non-negative integer/);

	expect(await t.run((ctx) => ctx.db.get(productId))).toMatchObject({
		amount: 10,
		updatedAt: 0,
	});
});

test('applies a confirmed stock change when the expected amount matches', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
	});

	await t.withIdentity(operator).mutation(api.products.update, {
		id: productId,
		expectedUpdatedAt: 0,
		amount: 6,
		expectedAmount: 10,
	});

	const product = await t.run((ctx) => ctx.db.get(productId));
	expect(product?.amount).toBe(6);
	expect(product?.updatedAt).toBeGreaterThan(0);
});

test('remove refuses a product used on a preorder form and keeps it intact', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, { productname: 'Onigiri' });
	await createFormWithProduct(t, productId, 'Spring Event');

	await expect(
		t
			.withIdentity(operator)
			.mutation(api.products.remove, { id: productId }),
	).rejects.toThrow(
		'Onigiri is used on preorder forms (Spring Event) and cannot be deleted',
	);
	expect(await t.run((ctx) => ctx.db.get(productId))).not.toBeNull();
	expect(
		await t.run((ctx) => ctx.db.query('preorderFormItems').collect()),
	).toHaveLength(1);
});

test('removeMany refuses the whole request when any selected product is used on a preorder form', async () => {
	const t = convexTest(schema, modules);
	const unusedId = await seedProduct(t, { productname: 'Unused' });
	const usedId = await seedProduct(t, { productname: 'Used' });
	await createFormWithProduct(t, usedId, 'Summer Fair');

	await expect(
		t.withIdentity(operator).mutation(api.products.removeMany, {
			ids: [unusedId, usedId],
		}),
	).rejects.toThrow(
		'Used is used on preorder forms (Summer Fair) and cannot be deleted. No selected products were deleted.',
	);
	expect(await t.run((ctx) => ctx.db.get(unusedId))).not.toBeNull();
	expect(await t.run((ctx) => ctx.db.get(usedId))).not.toBeNull();
});

test('removeMany treats stale product ids as already deleted and removes the rest', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	const staleId = await seedProduct(t, { productname: 'Stale' });
	const freshId = await seedProduct(t, { productname: 'Fresh' });

	await t.run((ctx) => ctx.db.delete(staleId));

	await asOperator.mutation(api.products.removeMany, {
		ids: [staleId, freshId],
	});
	expect(await t.run((ctx) => ctx.db.get(freshId))).toBeNull();

	await asOperator.mutation(api.products.removeMany, { ids: [staleId] });
});

test('remove and removeMany still delete products with no sales or preorder form usage', async () => {
	const t = convexTest(schema, modules);
	const singleId = await seedProduct(t, { productname: 'Single' });
	const firstBatchId = await seedProduct(t, { productname: 'Batch A' });
	const secondBatchId = await seedProduct(t, { productname: 'Batch B' });
	const asOperator = t.withIdentity(operator);

	await asOperator.mutation(api.products.remove, { id: singleId });
	await asOperator.mutation(api.products.removeMany, {
		ids: [firstBatchId, secondBatchId],
	});

	expect(await t.run((ctx) => ctx.db.get(singleId))).toBeNull();
	expect(await t.run((ctx) => ctx.db.get(firstBatchId))).toBeNull();
	expect(await t.run((ctx) => ctx.db.get(secondBatchId))).toBeNull();
});
const productArgs = {
	createToken: 'product-create-token-1234567890',
	productname: 'Yakisoba',
	category: 'food' as const,
	supplier: 'HDJ' as const,
	price: 5,
	helperPrice: 4,
	supplyCost: 2,
	amount: 12,
};

test('create is idempotent per createToken and rejects changed details', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);

	const first = await asOperator.mutation(api.products.create, productArgs);
	expect(first.duplicate).toBe(false);

	const replay = await asOperator.mutation(api.products.create, productArgs);
	expect(replay).toEqual({ productId: first.productId, duplicate: true });

	// A later sale or edit changes the live product row; an unchanged retry
	// still matches the committed create inputs.
	await t.run((ctx) => ctx.db.patch(first.productId, { amount: 3 }));
	const replayAfterSale = await asOperator.mutation(
		api.products.create,
		productArgs,
	);
	expect(replayAfterSale).toEqual({
		productId: first.productId,
		duplicate: true,
	});

	const products = await t.run((ctx) => ctx.db.query('products').collect());
	expect(products).toHaveLength(1);
	expect(products[0]).toMatchObject({
		_id: first.productId,
		productname: 'Yakisoba',
		price: 5,
		helperPrice: 4,
		supplyCost: 2,
		amount: 3,
		createToken: productArgs.createToken,
	});

	await expect(
		asOperator.mutation(api.products.create, {
			...productArgs,
			productname: 'Changed name',
		}),
	).rejects.toThrow('different product details');
	await expect(
		asOperator.mutation(api.products.create, {
			...productArgs,
			price: 6,
			helperPrice: 5,
		}),
	).rejects.toThrow('different product details');
	expect(
		await t.run((ctx) => ctx.db.query('products').collect()),
	).toHaveLength(1);

	await expect(
		t.mutation(api.products.create, {
			...productArgs,
			createToken: 'anonymous-product-token-0001',
		}),
	).rejects.toThrow('Not authenticated');
});

test('replaying a first onigiri create does not duplicate shared pricing', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	const args = {
		createToken: 'onigiri-create-token-1234567890',
		productname: 'Onigiri Tuna',
		category: 'onigiri' as const,
		supplier: 'Otaku' as const,
		price: 3,
		helperPrice: 2.5,
		amount: 20,
	};

	const first = await asOperator.mutation(api.products.create, args);
	const replay = await asOperator.mutation(api.products.create, args);
	expect(replay).toEqual({ productId: first.productId, duplicate: true });

	expect(
		await t.run((ctx) => ctx.db.query('products').collect()),
	).toHaveLength(1);
	const pricingRows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(pricingRows).toHaveLength(1);
	expect(pricingRows[0]).toMatchObject({ price: 3, helperPrice: 2.5 });

	// Shared pricing changes do not make an unchanged retry look like a
	// different create request.
	await t.run(async (ctx) => {
		await ctx.db.patch(pricingRows[0]!._id, {
			price: 3.5,
			helperPrice: 2.75,
		});
	});
	const afterPricingChange = await asOperator.mutation(
		api.products.create,
		args,
	);
	expect(afterPricingChange).toEqual({
		productId: first.productId,
		duplicate: true,
	});
});

test('rejects a stale edit after a checkout changed stock and keeps the sale stock', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
		price: 2.5,
		amount: 5,
		updatedAt: 100,
	});
	const asOperator = t.withIdentity(operator);

	await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'edit-race',
		expectedTotal: 5,
		items: [{ productId, quantity: 2 }],
	});
	const afterCheckout = await t.run((ctx) => ctx.db.get(productId));
	expect(afterCheckout?.amount).toBe(3);

	await expect(
		asOperator.mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: 100,
			productname: 'Yakisoba',
			category: 'food',
			supplier: 'Otaku',
			price: 4,
			amount: 5,
		}),
	).rejects.toThrow('changed while you were editing');

	const afterRejectedEdit = await t.run((ctx) => ctx.db.get(productId));
	expect(afterRejectedEdit?.amount).toBe(3);
	expect(afterRejectedEdit?.price).toBe(2.5);
	expect(afterRejectedEdit?.updatedAt).toBe(afterCheckout?.updatedAt);
});

test('always advances updatedAt across checkout and edit writes for precondition checks', async () => {
	const t = convexTest(schema, modules);
	const previous = Date.now() + 60_000;
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
		price: 2.5,
		amount: 5,
		updatedAt: previous,
	});
	const asOperator = t.withIdentity(operator);

	await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'monotonic-checkout',
		expectedTotal: 5,
		items: [{ productId, quantity: 2 }],
	});
	const afterCheckout = await t.run((ctx) => ctx.db.get(productId));
	if (!afterCheckout) throw new Error('product missing after checkout');
	expect(afterCheckout.amount).toBe(3);
	expect(afterCheckout.updatedAt).toBe(previous + 1);

	await expect(
		asOperator.mutation(api.products.update, {
			id: productId,
			expectedUpdatedAt: previous,
			productname: 'Yakisoba',
			category: 'food',
			supplier: 'Otaku',
			price: 4,
			amount: 5,
		}),
	).rejects.toThrow('changed while you were editing');

	await asOperator.mutation(api.products.update, {
		id: productId,
		expectedUpdatedAt: afterCheckout.updatedAt,
		expectedAmount: 3,
		productname: 'Yakisoba',
		category: 'food',
		supplier: 'Otaku',
		price: 4,
		amount: 7,
	});
	const afterEdit = await t.run((ctx) => ctx.db.get(productId));
	expect(afterEdit?.updatedAt).toBe(previous + 2);
});

test('accepts an edit whose expectedUpdatedAt matches the current product', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t, {
		productname: 'Yakisoba',
		category: 'food',
		price: 2.5,
		amount: 5,
		updatedAt: 100,
	});
	const before = await t.run((ctx) => ctx.db.get(productId));
	if (!before) throw new Error('seeded product missing');

	await t.withIdentity(operator).mutation(api.products.update, {
		id: productId,
		expectedUpdatedAt: before.updatedAt,
		expectedAmount: before.amount,
		productname: 'Renamed Yakisoba',
		category: 'food',
		supplier: 'Otaku',
		price: 4,
		amount: 7,
	});

	const after = await t.run((ctx) => ctx.db.get(productId));
	expect(after).toMatchObject({
		productname: 'Renamed Yakisoba',
		price: 4,
		amount: 7,
	});
	expect(after?.updatedAt).toBeGreaterThan(before.updatedAt);
});
test('shared Onigiri pricing stays canonical and rejects a zero regular price', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);

	const firstCreated = await asOperator.mutation(api.products.create, {
		createToken: 'shared-pricing-onigiri-a-token-0001',
		productname: 'Onigiri A',
		category: 'onigiri',
		price: 3,
		helperPrice: 2.5,
		supplier: 'HDJ',
		amount: 10,
	});
	const firstId = firstCreated.productId;
	expect(
		await asOperator.query(api.products.getOnigiriPricing, {}),
	).toMatchObject({ price: 3, helperPrice: 2.5 });

	// Later Onigiri products take the shared regular and helper prices.
	const secondCreated = await asOperator.mutation(api.products.create, {
		createToken: 'shared-pricing-onigiri-b-token-0001',
		productname: 'Onigiri B',
		category: 'onigiri',
		price: 9,
		supplier: 'Otaku',
		amount: 5,
	});
	const secondId = secondCreated.productId;
	expect(
		(await asOperator.query(api.products.getById, { id: secondId }))?.price,
	).toBe(3);
	expect(
		(await asOperator.query(api.products.getById, { id: secondId }))
			?.helperPrice,
	).toBe(2.5);

	await expect(
		asOperator.mutation(api.products.create, {
			createToken: 'shared-pricing-onigiri-c-token-0001',
			productname: 'Onigiri C',
			category: 'onigiri',
			price: 3,
			helperPrice: 1,
			supplier: 'Otaku',
			amount: 5,
		}),
	).rejects.toThrow('Onigiri prices are shared');

	await expect(
		asOperator.mutation(api.products.updateOnigiriPricing, {
			price: 0,
			helperPrice: null,
		}),
	).rejects.toThrow('Onigiri regular price must be a number above 0');

	await asOperator.mutation(api.products.updateOnigiriPricing, {
		price: 4,
		helperPrice: 3,
	});
	expect(
		(
			await asOperator.query(api.products.getById, {
				id: firstId,
			})
		)?.price,
	).toBe(4);
	expect(
		await t.run((ctx) => ctx.db.query('productCategoryPricing').collect()),
	).toHaveLength(1);
});

test('duplicate shared Onigiri pricing rows do not break reads, forms, or checkout', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	await seedPricing(t, { price: 3, helperPrice: 2.5 });
	const newestId = await seedPricing(t, {
		price: 9,
		helperPrice: 8,
		updatedAt: 10,
	});
	const onigiriId = await seedProduct(t, {
		productname: 'Onigiri',
		category: 'onigiri',
		price: 99,
		helperPrice: 88,
	});

	const pricing = await asOperator.query(api.products.getOnigiriPricing, {});
	expect(pricing?._id).toBe(newestId);
	expect(pricing).toMatchObject({ price: 9, helperPrice: 8 });

	expect(
		await asOperator.query(api.products.getById, { id: onigiriId }),
	).toMatchObject({ price: 9, helperPrice: 8 });
	const list = await asOperator.query(api.products.list, pageArgs);
	expect(list.page[0]).toMatchObject({ price: 9, helperPrice: 8 });
	expect(
		await asOperator.query(api.products.byIds, { ids: [onigiriId] }),
	).toMatchObject([{ price: 9, helperPrice: 8 }]);

	const form = await asOperator.mutation(api.preorders.createForm, {
		createToken: 'duplicate-pricing-form-token-0001',
		name: 'Event',
		eventDate: 1,
		closeAt: null,
		isActive: true,
		includeFood: false,
		includeSnacks: false,
		items: [{ productId: onigiriId, section: 'onigiri' }],
	});
	const publicForm = await t.query(api.preorders.publicForm, {
		slug: form.slug,
		now: 0,
	});
	expect(publicForm?.items[0]).toMatchObject({
		productId: onigiriId,
		price: 9,
	});

	const sale = await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'duplicate-pricing-checkout',
		expectedTotal: 18,
		items: [{ productId: onigiriId, quantity: 2 }],
	});
	expect(sale.total).toBe(18);
	// Checkout reads the canonical row without repairing the table; pricing
	// mutations own recovery.
	const rows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(rows).toHaveLength(2);
});

test('Onigiri pricing mutations consolidate duplicate shared pricing rows', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);
	await seedPricing(t, { price: 3, helperPrice: 2.5 });
	await seedPricing(t, { price: 9, helperPrice: 8, updatedAt: 10 });

	const created = await asOperator.mutation(api.products.create, {
		createToken: 'consolidate-create-token-0001',
		productname: 'Onigiri One',
		category: 'onigiri',
		price: 5,
		helperPrice: 8,
		supplier: 'Otaku',
		amount: 4,
	});
	expect(await t.run((ctx) => ctx.db.get(created.productId))).toMatchObject({
		price: 9,
		helperPrice: 8,
	});
	let rows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(rows).toHaveLength(1);
	expect(rows[0]).toMatchObject({ price: 9, helperPrice: 8 });

	await seedPricing(t, { price: 7, helperPrice: 6, updatedAt: 20 });
	const snackId = await seedProduct(t, {
		productname: 'Snack',
		category: 'snacks',
		price: 4,
		helperPrice: 2,
	});
	await asOperator.mutation(api.products.update, {
		id: snackId,
		expectedUpdatedAt: 0,
		category: 'onigiri',
	});
	rows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(rows).toHaveLength(1);
	expect(rows[0]).toMatchObject({ price: 7, helperPrice: 6 });
	expect(await t.run((ctx) => ctx.db.get(snackId))).toMatchObject({
		price: 7,
		helperPrice: 6,
	});

	await seedPricing(t, { price: 99, helperPrice: 88, updatedAt: 30 });
	await asOperator.mutation(api.products.updateOnigiriPricing, {
		price: 4.5,
		helperPrice: 3,
	});
	rows = await t.run((ctx) =>
		ctx.db.query('productCategoryPricing').collect(),
	);
	expect(rows).toHaveLength(1);
	expect(rows[0]).toMatchObject({ price: 4.5, helperPrice: 3 });
});

test('create and update trim product names and reject blank ones', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);

	await expect(
		asOperator.mutation(api.products.create, {
			...productArgs,
			createToken: 'blank-product-name-token-0001',
			productname: '   \t ',
		}),
	).rejects.toThrow('Product name is required');
	expect(
		await t.run((ctx) => ctx.db.query('products').collect()),
	).toHaveLength(0);

	const created = await asOperator.mutation(api.products.create, {
		...productArgs,
		createToken: 'padded-product-name-token-0001',
		productname: '  Padded Snack  ',
	});
	const saved = (await t.run((ctx) => ctx.db.get(created.productId)))!;
	expect(saved).toMatchObject({ productname: 'Padded Snack' });

	await expect(
		asOperator.mutation(api.products.update, {
			id: created.productId,
			expectedUpdatedAt: saved.updatedAt,
			productname: '   ',
		}),
	).rejects.toThrow('Product name is required');
	expect(await t.run((ctx) => ctx.db.get(created.productId))).toMatchObject({
		productname: 'Padded Snack',
		updatedAt: saved.updatedAt,
	});

	await asOperator.mutation(api.products.update, {
		id: created.productId,
		expectedUpdatedAt: saved.updatedAt,
		productname: '  Renamed Snack  ',
	});
	expect(await t.run((ctx) => ctx.db.get(created.productId))).toMatchObject({
		productname: 'Renamed Snack',
	});
});
