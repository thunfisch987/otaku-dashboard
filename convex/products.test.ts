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
		price?: number;
		amount?: number;
		updatedAt?: number;
	} = {},
): Promise<Id<'products'>> {
	return await t.run((ctx) =>
		ctx.db.insert('products', {
			productname: 'Yakisoba',
			category: 'food',
			supplier: 'Otaku',
			price: 2.5,
			amount: 5,
			updatedAt: 100,
			...fields,
		}),
	);
}

test('rejects a stale edit after a checkout changed stock and keeps the sale stock', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedProduct(t);
	const asOperator = t.withIdentity(operator);

	await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'edit-race',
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
	const productId = await seedProduct(t, { updatedAt: previous });
	const asOperator = t.withIdentity(operator);

	await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'monotonic-checkout',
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
	const productId = await seedProduct(t);
	const before = await t.run((ctx) => ctx.db.get(productId));
	if (!before) throw new Error('seeded product missing');

	await t.withIdentity(operator).mutation(api.products.update, {
		id: productId,
		expectedUpdatedAt: before.updatedAt,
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
