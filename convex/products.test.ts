import { convexTest } from 'convex-test';
import type { TestConvex } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import type { Id } from './_generated/dataModel';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

type Test = TestConvex<typeof schema>;

async function seedProduct(t: Test, amount = 10): Promise<Id<'products'>> {
	return await t.run((ctx) =>
		ctx.db.insert('products', {
			productname: 'Yakisoba',
			category: 'food',
			supplier: 'Otaku',
			price: 2.5,
			amount,
			updatedAt: 0,
		}),
	);
}

test('refuses a stale stock overwrite and leaves the product unchanged', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t);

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
	const productId = await seedProduct(t);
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
	const productId = await seedProduct(t);

	await t.withIdentity(operator).mutation(api.products.update, {
		id: productId,
		amount: 6,
		expectedAmount: 10,
	});

	const product = await t.run((ctx) => ctx.db.get(productId));
	expect(product?.amount).toBe(6);
	expect(product?.updatedAt).toBeGreaterThan(0);
});
