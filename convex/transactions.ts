import { query, mutation } from './_generated/server';
import {
	paginationOptsValidator,
	paginationResultValidator,
} from 'convex/server';
import { v } from 'convex/values';
import schema from './schema';
import type { Doc, Id } from './_generated/dataModel';

export const checkout = mutation({
	args: {
		checkoutId: v.string(),
		isHelper: v.optional(v.boolean()),
		expectedTotal: v.number(),
		items: v.array(
			v.object({
				productId: v.id('products'),
				quantity: v.number(),
			}),
		),
	},
	returns: v.object({
		saleId: v.id('sales'),
		total: v.number(),
		duplicate: v.boolean(),
	}),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		if (!args.checkoutId.trim()) {
			throw new Error('Checkout identifier is required');
		}
		if (!Number.isFinite(args.expectedTotal) || args.expectedTotal < 0) {
			throw new Error(
				'Expected total must be a finite non-negative number',
			);
		}
		if (args.items.length === 0 || args.items.length > 100) {
			throw new Error(
				'A checkout must contain between 1 and 100 products',
			);
		}

		const quantities = new Map<Id<'products'>, number>();
		for (const item of args.items) {
			if (!Number.isInteger(item.quantity) || item.quantity <= 0) {
				throw new Error(
					'Product quantities must be positive whole numbers',
				);
			}
			quantities.set(
				item.productId,
				(quantities.get(item.productId) ?? 0) + item.quantity,
			);
		}
		const isHelper = args.isHelper ?? false;

		const existingSale = await ctx.db
			.query('sales')
			.withIndex('by_checkoutId', (q) =>
				q.eq('checkoutId', args.checkoutId),
			)
			.unique();
		if (existingSale) {
			const recordedQuantities = new Map<Id<'products'>, number>();
			for (const item of existingSale.itemsSnapshot) {
				recordedQuantities.set(
					item.productsId,
					(recordedQuantities.get(item.productsId) ?? 0) +
						item.quantity,
				);
			}
			const sameItems =
				quantities.size === recordedQuantities.size &&
				[...quantities].every(
					([productId, quantity]) =>
						recordedQuantities.get(productId) === quantity,
				);
			if (!sameItems || isHelper !== existingSale.isHelper) {
				throw new Error(
					'This checkout attempt was already used with different items or helper status. Check the sales records before trying again.',
				);
			}
			return {
				saleId: existingSale._id,
				total: existingSale.total,
				duplicate: true,
			};
		}
		const checkoutItems = [];
		let totalCents = 0;
		let onigiriPricingLoaded = false;
		let onigiriPricing: Doc<'productCategoryPricing'> | null = null;
		for (const [productId, quantity] of quantities) {
			const product = await ctx.db.get(productId);
			if (!product) {
				throw new Error('A product in this checkout no longer exists');
			}
			if (product.amount < quantity) {
				throw new Error(`Not enough stock for ${product.productname}`);
			}

			// Helper sales use the product's helper price when one is configured;
			// otherwise they fall back to the ordinary price.
			let unitPrice = product.price;
			let helperPrice = product.helperPrice;
			if (product.category === 'onigiri') {
				if (!onigiriPricingLoaded) {
					onigiriPricing = await ctx.db
						.query('productCategoryPricing')
						.withIndex('by_category', (q) =>
							q.eq('category', 'onigiri'),
						)
						.unique();
					onigiriPricingLoaded = true;
				}
				if (onigiriPricing) {
					unitPrice = onigiriPricing.price;
					helperPrice = onigiriPricing.helperPrice;
				}
			}
			if (isHelper && helperPrice !== undefined) {
				if (!Number.isFinite(helperPrice) || helperPrice < 0) {
					throw new Error(
						`Helper price for ${product.productname} is invalid`,
					);
				}
				unitPrice = helperPrice;
			}
			unitPrice = Math.round(unitPrice * 100) / 100;

			const lineTotal = (Math.round(unitPrice * 100) * quantity) / 100;
			checkoutItems.push({ product, quantity, unitPrice, lineTotal });
			totalCents += Math.round(unitPrice * 100) * quantity;
		}

		const total = totalCents / 100;
		const expectedCents = Math.round(args.expectedTotal * 100);
		if (expectedCents !== totalCents) {
			const confirmed = (expectedCents / 100).toFixed(2);
			const current = (totalCents / 100).toFixed(2);
			throw new Error(
				`Prices changed while you were confirming checkout (confirmed €${confirmed}, current total €${current}). Nothing was recorded — review the updated cart and confirm again.`,
			);
		}
		const timestamp = Date.now();
		const saleId = await ctx.db.insert('sales', {
			checkoutId: args.checkoutId,
			operatorName: identity.name || identity.email || 'Operator',
			timestamp,
			total,
			isHelper,
			itemsSnapshot: checkoutItems.map(
				({ product, quantity, unitPrice, lineTotal }) => ({
					productsId: product._id,
					productName: product.productname,
					unitPrice,
					quantity,
					lineTotal,
				}),
			),
		});

		for (const {
			product,
			quantity,
			unitPrice,
			lineTotal,
		} of checkoutItems) {
			const updatedAmount = product.amount - quantity;
			await ctx.db.patch(product._id, {
				amount: updatedAmount,
				// Advance monotonically so an edit started before this sale cannot
				// pass its updatedAt precondition in the same millisecond.
				updatedAt: Math.max(timestamp, product.updatedAt + 1),
			});
			await ctx.db.insert('saleItems', {
				saleId,
				productsId: product._id,
				productName: product.productname,
				unitPrice,
				quantity,
				lineTotal,
			});
		}

		return { saleId, total, duplicate: false };
	},
});

export const revertSale = mutation({
	args: {
		saleId: v.id('sales'),
	},
	returns: v.null(),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}

		const sale = await ctx.db.get(args.saleId);
		if (!sale) {
			// A retry after a lost response can reach a sale that was already
			// reverted. Treat the missing sale as success so the operator
			// does not retry a completed revert and no stock is restored twice.
			return null;
		}

		const items = await ctx.db
			.query('saleItems')
			.withIndex('by_saleId', (q) => q.eq('saleId', args.saleId))
			.collect();

		// Restore stock for every product in the sale, then track the items
		// for deletion so the whole sale is reverted as one unit.
		for (const item of items) {
			const product = await ctx.db.get(item.productsId);
			if (!product) {
				throw new Error(
					`Product ${item.productName} no longer exists; stock cannot be restored`,
				);
			}
			await ctx.db.patch(product._id, {
				amount: product.amount + item.quantity,
				updatedAt: Math.max(Date.now(), product.updatedAt + 1),
			});
		}

		for (const item of items) {
			await ctx.db.delete(item._id);
		}
		await ctx.db.delete(args.saleId);
		return null;
	},
});

const saleLineValidator = v.object({
	productsId: v.id('products'),
	productName: v.string(),
	unitPrice: v.number(),
	quantity: v.number(),
	lineTotal: v.number(),
});

export const listSalesForDay = query({
	args: {
		dayStart: v.number(),
		dayEnd: v.number(),
		paginationOpts: paginationOptsValidator,
	},
	returns: paginationResultValidator(
		schema
			.doc('sales')
			.omit('itemsSnapshot')
			.extend({
				items: v.array(saleLineValidator),
			}),
	),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		if (
			!Number.isFinite(args.dayStart) ||
			!Number.isFinite(args.dayEnd) ||
			args.dayEnd <= args.dayStart
		) {
			throw new Error('Invalid selected day');
		}

		const results = await ctx.db
			.query('sales')
			.withIndex('by_timestamp', (q) =>
				q.gte('timestamp', args.dayStart).lt('timestamp', args.dayEnd),
			)
			.order('desc')
			.paginate(args.paginationOpts);

		return {
			...results,
			page: results.page.map((sale) => {
				const { itemsSnapshot, ...saleFields } = sale;
				return { ...saleFields, items: itemsSnapshot };
			}),
		};
	},
});
