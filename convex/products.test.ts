import { convexTest } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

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
