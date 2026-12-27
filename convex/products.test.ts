import { convexTest } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

test('shared Onigiri pricing stays canonical and rejects a zero regular price', async () => {
	const t = convexTest(schema, modules);
	const asOperator = t.withIdentity(operator);

	const firstId = await asOperator.mutation(api.products.create, {
		productname: 'Onigiri A',
		category: 'onigiri',
		price: 3,
		helperPrice: 2.5,
		supplier: 'HDJ',
		amount: 10,
	});
	expect(
		await asOperator.query(api.products.getOnigiriPricing, {}),
	).toMatchObject({ price: 3, helperPrice: 2.5 });

	// Later Onigiri products take the shared regular and helper prices.
	const secondId = await asOperator.mutation(api.products.create, {
		productname: 'Onigiri B',
		category: 'onigiri',
		price: 9,
		supplier: 'Otaku',
		amount: 5,
	});
	expect(
		(await asOperator.query(api.products.getById, { id: secondId }))?.price,
	).toBe(3);
	expect(
		(await asOperator.query(api.products.getById, { id: secondId }))
			?.helperPrice,
	).toBe(2.5);

	await expect(
		asOperator.mutation(api.products.create, {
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
