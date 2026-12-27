import { convexTest } from 'convex-test';
import type { TestConvex } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import type { Id } from './_generated/dataModel';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

type Test = TestConvex<typeof schema>;

async function seedProduct(
	t: Test,
	fields: {
		productname?: string;
		category?: 'onigiri' | 'food' | 'snacks' | 'other';
		amount?: number;
	} = {},
): Promise<Id<'products'>> {
	return await t.run((ctx) =>
		ctx.db.insert('products', {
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

async function createFormWithProduct(
	t: Test,
	productId: Id<'products'>,
	name: string,
) {
	return await t.withIdentity(operator).mutation(api.preorders.createForm, {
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
			amount: 4,
		}),
	).rejects.toThrow(/require the current stock quantity/);
	await expect(
		asOperator.mutation(api.products.update, {
			id: productId,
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
