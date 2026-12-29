import { expect, test } from 'vitest';
import { insertProductSchema, productSchema } from './types';

const validProduct = {
	productname: '  Onigiri  ',
	price: '3,50',
	category: 'onigiri' as const,
	supplier: 'Otaku' as const,
	amount: 3,
};

test('product schema trims names and rejects blank ones', () => {
	const parsed = insertProductSchema.safeParse(validProduct);
	expect(parsed.success).toBe(true);
	if (parsed.success) {
		expect(parsed.data.productname).toBe('Onigiri');
	}

	for (const productname of ['', '   ', '\t\n']) {
		const blank = insertProductSchema.safeParse({
			...validProduct,
			productname,
		});
		expect(blank.success).toBe(false);
	}

	// Existing rows must remain readable so one blank legacy name does not
	// hide the whole product list; editing it still enforces the write schema.
	const stored = productSchema.safeParse({
		...validProduct,
		productname: '   ',
		_id: 'product-1',
		price: 3.5,
		updatedAt: 0,
	});
	expect(stored.success).toBe(true);
});
