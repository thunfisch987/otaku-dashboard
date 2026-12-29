import { convexTest } from 'convex-test';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { ref } from 'vue';
import { api } from '../../convex/_generated/api';
import schema from '../../convex/schema';
import { modules } from '../../convex/test.setup';
import {
	prepareEditForm,
	rebaseEditFormOnLiveProduct,
} from '../../app/components/Inventory/forms';
import { parseProductMoney } from '../../app/components/Inventory/types';
import type {
	PatchProductSchema,
	ProductSchema,
} from '../../app/components/Inventory/types';
import type { Row } from '@tanstack/vue-table';

const operator = { subject: 'operator-1', name: 'Operator One' };
const states = new Map<string, { value: unknown }>();

function stateValue<T>(key: string): T {
	return states.get(key)?.value as T;
}

beforeEach(() => {
	states.clear();
	vi.stubGlobal('useState', <T>(key: string, init?: () => T) => {
		if (!states.has(key)) {
			states.set(key, ref(init ? init() : {}) as { value: unknown });
		}
		return states.get(key);
	});
});

afterEach(() => {
	vi.unstubAllGlobals();
});

test('rebases on the live product only after a concurrent change and saves with refreshed values', async () => {
	const t = convexTest(schema, modules);
	const productId = await t.run((ctx) =>
		ctx.db.insert('products', {
			createToken: 'rebase-edit-token-000001',
			createFingerprint: 'rebase-edit-fingerprint-000001',
			productname: 'Yakisoba',
			category: 'food',
			supplier: 'Otaku',
			price: 2.5,
			amount: 8,
			updatedAt: 100,
		}),
	);
	const opened: ProductSchema = {
		_id: String(productId),
		productname: 'Yakisoba',
		price: 2.5,
		category: 'food',
		supplier: 'Otaku',
		amount: 8,
		picture: '',
		updatedAt: 100,
	};

	prepareEditForm({ original: opened } as Row<ProductSchema>);
	const state = stateValue<PatchProductSchema>('editProductState');
	state.productname = 'Yakisoba draft';
	state.price = '3,50';
	state.amount = 5;

	// Backing out without a concurrent change keeps the operator's entries.
	expect(rebaseEditFormOnLiveProduct(opened)).toBe(false);
	expect(state).toMatchObject({
		productname: 'Yakisoba draft',
		price: '3,50',
		amount: 5,
		updatedAt: 100,
	});
	expect(stateValue<number>('editProductOriginalAmount')).toBe(8);

	const asOperator = t.withIdentity(operator);
	await asOperator.mutation(api.transactions.checkout, {
		checkoutId: 'rebase-edit-sale',
		expectedTotal: 5,
		items: [{ productId, quantity: 2 }],
	});
	const liveDoc = await t.run((ctx) => ctx.db.get(productId));
	if (!liveDoc) throw new Error('seeded product missing after checkout');
	const liveProduct: ProductSchema = {
		_id: String(liveDoc._id),
		productname: liveDoc.productname,
		price: liveDoc.price,
		category: liveDoc.category,
		supplier: liveDoc.supplier,
		amount: liveDoc.amount,
		picture: liveDoc.picture ?? '',
		updatedAt: liveDoc.updatedAt,
	};

	const staleArgs = {
		id: productId,
		expectedUpdatedAt: state.updatedAt,
		expectedAmount: stateValue<number>('editProductOriginalAmount'),
		productname: state.productname,
		supplier: state.supplier,
		price: parseProductMoney(state.price)!,
		category: state.category,
		helperPrice: parseProductMoney(state.helperPrice) ?? null,
		picture: state.picture,
		supplyCost: parseProductMoney(state.supplyCost) ?? null,
		amount: state.amount,
	};
	await expect(
		asOperator.mutation(api.products.update, staleArgs),
	).rejects.toThrow('changed while you were editing');

	expect(rebaseEditFormOnLiveProduct(liveProduct)).toBe(true);
	expect(state).toMatchObject({
		productname: 'Yakisoba',
		price: '2,50',
		amount: liveDoc.amount,
		updatedAt: liveDoc.updatedAt,
	});
	const refreshedOriginalAmount = stateValue<number>(
		'editProductOriginalAmount',
	);
	expect(refreshedOriginalAmount).toBe(liveDoc.amount);

	state.amount = 5;
	await asOperator.mutation(api.products.update, {
		id: productId,
		expectedUpdatedAt: state.updatedAt,
		expectedAmount: refreshedOriginalAmount,
		productname: state.productname,
		supplier: state.supplier,
		price: parseProductMoney(state.price)!,
		category: state.category,
		helperPrice: parseProductMoney(state.helperPrice) ?? null,
		picture: state.picture,
		supplyCost: parseProductMoney(state.supplyCost) ?? null,
		amount: state.amount,
	});

	expect(await t.run((ctx) => ctx.db.get(productId))).toMatchObject({
		amount: 5,
	});
});
