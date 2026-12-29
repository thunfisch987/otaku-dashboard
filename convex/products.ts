import { query, mutation } from './_generated/server';
import type { MutationCtx, QueryCtx } from './_generated/server';
import {
	paginationOptsValidator,
	paginationResultValidator,
} from 'convex/server';
import { v } from 'convex/values';
import type { Doc, Id } from './_generated/dataModel';
import schema, { productCategoryValidator } from './schema';

type ProductContext = QueryCtx | MutationCtx;

const MAX_REPORTED_PREORDER_FORMS = 10;

type PreorderFormUsage = {
	used: boolean;
	names: string[];
	truncated: boolean;
};

async function findPreorderFormsUsingProduct(
	ctx: ProductContext,
	productId: Id<'products'>,
): Promise<PreorderFormUsage> {
	const items = await ctx.db
		.query('preorderFormItems')
		.withIndex('by_productId', (q) => q.eq('productId', productId))
		.take(MAX_REPORTED_PREORDER_FORMS + 1);
	if (items.length === 0) {
		return { used: false, names: [], truncated: false };
	}
	const truncated = items.length > MAX_REPORTED_PREORDER_FORMS;
	const formIds = [
		...new Set(
			items
				.slice(0, MAX_REPORTED_PREORDER_FORMS)
				.map((item) => item.formId),
		),
	];
	const forms = await Promise.all(
		formIds.map((formId) => ctx.db.get(formId)),
	);
	return {
		used: true,
		names: forms.flatMap((form) => (form ? [form.name] : [])),
		truncated,
	};
}

function formatPreorderFormList(usage: PreorderFormUsage): string {
	const nameList = usage.truncated
		? [...usage.names, 'and more'].join(', ')
		: usage.names.join(', ');
	return nameList ? ` (${nameList})` : '';
}

function preorderUsageError(
	productName: string,
	usage: PreorderFormUsage,
	bulk: boolean,
): string {
	const formList = formatPreorderFormList(usage);
	const scope = bulk ? ' No selected products were deleted.' : '';
	return (
		`${productName} is used on preorder forms${formList} and cannot ` +
		`be deleted.${scope} Keep it in inventory so existing preorder ` +
		'forms and preparation totals stay valid.'
	);
}

function productCategoryLabel(category: string): string {
	switch (category) {
		case 'onigiri':
			return 'Onigiri';
		case 'food':
			return 'Food';
		case 'snacks':
			return 'Snacks';
		default:
			return 'Other';
	}
}

function categoryChangeUsageError(
	productName: string,
	previousCategory: string,
	nextCategory: string,
	usage: PreorderFormUsage,
): string {
	const formList = formatPreorderFormList(usage);
	return (
		`${productName} is used on preorder forms${formList}. Changing its ` +
		`category from ${productCategoryLabel(previousCategory)} to ` +
		`${productCategoryLabel(nextCategory)} leaves it in its existing ` +
		'preorder section on those forms while pricing follows the new ' +
		'category. The category change was not saved. Review the affected ' +
		'preorder forms and retry the category change to confirm it.'
	);
}

function requireFiniteNumberArg(value: number) {
	if (!Number.isFinite(value)) {
		throw new Error('Current time must be a finite number');
	}
	return value;
}

const MAX_CREATE_TOKEN_LENGTH = 120;

function requireCreateToken(value: string): string {
	const token = value.trim();
	if (token.length < 16 || token.length > MAX_CREATE_TOKEN_LENGTH) {
		throw new Error('This create attempt is not valid');
	}
	return token;
}

function requireProductName(value: string): string {
	const name = value.trim();
	if (!name) {
		throw new Error('Product name is required');
	}
	return name;
}

function productCreateFingerprint(args: {
	productname: string;
	picture?: string;
	price: number;
	helperPrice?: number;
	supplyCost?: number;
	category: string;
	supplier: string;
	amount: number;
}): string {
	return JSON.stringify([
		args.productname,
		args.picture ?? null,
		args.price,
		args.helperPrice ?? null,
		args.supplyCost ?? null,
		args.category,
		args.supplier,
		args.amount,
	]);
}

async function readOnigiriPricing(ctx: ProductContext) {
	return await ctx.db
		.query('productCategoryPricing')
		.withIndex('by_category', (q) => q.eq('category', 'onigiri'))
		.unique();
}

function applyOnigiriPricing<
	T extends { category: string; price: number; helperPrice?: number },
>(product: T, pricing: Awaited<ReturnType<typeof readOnigiriPricing>>): T {
	if (product.category !== 'onigiri' || !pricing) return product;
	const { helperPrice: _storedHelperPrice, ...productFields } = product;
	return {
		...productFields,
		price: pricing.price,
		...(pricing.helperPrice === undefined
			? {}
			: { helperPrice: pricing.helperPrice }),
	} as T;
}

export const list = query({
	args: { paginationOpts: paginationOptsValidator },
	returns: paginationResultValidator(schema.doc('products')),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}

		const page = await ctx.db
			.query('products')
			.order('desc')
			.paginate(args.paginationOpts);
		const pricing = await readOnigiriPricing(ctx);
		return {
			...page,
			page: page.page.map((product) =>
				applyOnigiriPricing(product, pricing),
			),
		};
	},
});

/**
 * POS catalogue: ordered by category, then name, so a paginated load stays
 * category-contiguous and the grid can group items without reordering.
 * `category` narrows the catalogue to one section.
 */
export const listForPos = query({
	args: {
		paginationOpts: paginationOptsValidator,
		category: v.optional(productCategoryValidator),
	},
	returns: paginationResultValidator(schema.doc('products')),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}

		const { category } = args;
		const products = category
			? ctx.db
					.query('products')
					.withIndex('by_category', (q) => q.eq('category', category))
			: ctx.db.query('products').withIndex('by_category');
		const page = await products.order('asc').paginate(args.paginationOpts);
		const pricing = await readOnigiriPricing(ctx);
		return {
			...page,
			page: page.page.map((product) =>
				applyOnigiriPricing(product, pricing),
			),
		};
	},
});

/**
 * Current prices and stock for the products in the cart. The POS keeps cart
 * snapshots, and in filter mode the cart can hold products the visible
 * category query no longer returns, so those snapshots need their own
 * subscription to stay truthful before checkout.
 */
export const byIds = query({
	args: { ids: v.array(v.id('products')) },
	returns: v.array(schema.doc('products')),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		if (args.ids.length > 200) {
			throw new Error('Too many products requested at once');
		}

		const pricing = await readOnigiriPricing(ctx);
		const products: Doc<'products'>[] = [];
		for (const id of args.ids) {
			const product = await ctx.db.get(id);
			if (product) products.push(applyOnigiriPricing(product, pricing));
		}
		return products;
	},
});

export const getById = query({
	args: { id: v.id('products') },
	returns: v.union(v.null(), schema.doc('products')),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}

		const product = await ctx.db.get(args.id);
		if (!product) return null;
		return applyOnigiriPricing(product, await readOnigiriPricing(ctx));
	},
});

/** Read the shared price used by every product categorized as Onigiri. */
export const getOnigiriPricing = query({
	args: {},
	returns: v.union(v.null(), schema.doc('productCategoryPricing')),
	handler: async (ctx) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		return await readOnigiriPricing(ctx);
	},
});

/** How much a shared Onigiri price change would affect, shown before saving. */
export const getOnigiriPricingImpact = query({
	args: { now: v.number() },
	returns: v.object({
		onigiriProductCount: v.number(),
		activeFormCount: v.number(),
		countsTruncated: v.boolean(),
	}),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		requireFiniteNumberArg(args.now);

		// The operator tables are small (a single event's inventory), so a
		// bounded scan is exact in practice. When a rescan hits the bound the
		// counts are floors, reported to the client so it can say "at least".
		const BOUND = 2000;
		const products = await ctx.db.query('products').take(BOUND);
		const onigiriProductCount = products.filter(
			(product) => product.category === 'onigiri',
		).length;
		const forms = await ctx.db.query('preorderForms').take(BOUND);
		// Forms currently accepting orders (marked active and not past their
		// close time); the client passes its clock so no wall-clock read is
		// needed here. Onigiri-section items of these forms use the shared
		// price wherever the product is still categorized as onigiri.
		const activeFormCount = forms.filter(
			(form) =>
				form.isActive &&
				(form.closeAt === null || form.closeAt > args.now),
		).length;
		const countsTruncated =
			products.length === BOUND || forms.length === BOUND;

		return { onigiriProductCount, activeFormCount, countsTruncated };
	},
});

/** Preorder forms that reference a product, shown before category changes. */
export const getPreorderFormUsage = query({
	args: { productId: v.id('products') },
	returns: v.object({
		used: v.boolean(),
		names: v.array(v.string()),
		truncated: v.boolean(),
	}),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		return await findPreorderFormsUsingProduct(ctx, args.productId);
	},
});

/** Update the shared regular/helper prices for all Onigiri products. */
export const updateOnigiriPricing = mutation({
	args: {
		price: v.number(),
		helperPrice: v.union(v.number(), v.null()),
	},
	returns: v.null(),
	handler: async (ctx, args) => {
		const identity = await ctx.auth.getUserIdentity();
		if (!identity) {
			throw new Error('Not authenticated');
		}
		if (!Number.isFinite(args.price) || args.price <= 0) {
			throw new Error(
				'Onigiri regular price must be a number above 0. ' +
					'The save was rejected and every Onigiri product keeps its ' +
					'current price.',
			);
		}
		if (
			args.helperPrice !== null &&
			(!Number.isFinite(args.helperPrice) || args.helperPrice < 0)
		) {
			throw new Error(
				'Helper price must be a finite non-negative number',
			);
		}
		if (args.helperPrice !== null && args.helperPrice > args.price) {
			throw new Error(
				'Helper price cannot be higher than the regular price',
			);
		}

		const pricing = await readOnigiriPricing(ctx);
		const updatedAt = Date.now();
		if (pricing) {
			await ctx.db.patch(pricing._id, {
				price: args.price,
				helperPrice:
					args.helperPrice === null ? undefined : args.helperPrice,
				updatedAt,
			});
		} else {
			await ctx.db.insert('productCategoryPricing', {
				category: 'onigiri',
				price: args.price,
				...(args.helperPrice === null
					? {}
					: { helperPrice: args.helperPrice }),
				updatedAt,
			});
		}
		return null;
	},
});

export const create = mutation({
	args: {
		createToken: v.string(),
		productname: v.string(),
		picture: v.optional(v.string()),
		price: v.number(),
		helperPrice: v.optional(v.number()),
		supplyCost: v.optional(v.number()),
		category: productCategoryValidator,
		supplier: v.union(v.literal('HDJ'), v.literal('Otaku')),
		amount: v.number(),
	},
	returns: v.object({
		productId: v.id('products'),
		duplicate: v.boolean(),
	}),
	handler: async (ctx, args) => {
		const userId = await ctx.auth.getUserIdentity();
		if (!userId) {
			throw new Error('Not authenticated!');
		}
		const createToken = requireCreateToken(args.createToken);
		const productname = requireProductName(args.productname);
		const createFingerprint = productCreateFingerprint({
			...args,
			productname,
		});

		const existing = await ctx.db
			.query('products')
			.withIndex('by_createToken', (q) =>
				q.eq('createToken', createToken),
			)
			.first();
		if (existing) {
			if (existing.createFingerprint !== createFingerprint) {
				throw new Error(
					'This create attempt was already used with different product details. Refresh inventory to check whether the product was saved before trying again.',
				);
			}
			return { productId: existing._id, duplicate: true };
		}

		if (args.price < 0) {
			throw new Error('Price must be non-negative');
		}
		if (!Number.isFinite(args.price)) {
			throw new Error('Price must be a finite number');
		}
		if (
			args.helperPrice !== undefined &&
			(!Number.isFinite(args.helperPrice) || args.helperPrice < 0)
		) {
			throw new Error(
				'Helper price must be a finite non-negative number',
			);
		}
		if (
			args.supplyCost !== undefined &&
			(!Number.isFinite(args.supplyCost) || args.supplyCost < 0)
		) {
			throw new Error('Supply cost must be a finite non-negative number');
		}
		if (!Number.isInteger(args.amount) || args.amount < 0) {
			throw new Error('Amount must be a non-negative integer');
		}

		const now = Date.now();
		const { category } = args;
		let price = args.price;
		let helperPrice = args.helperPrice;
		let onigiriPricing: Doc<'productCategoryPricing'> | null = null;
		if (category === 'onigiri') {
			onigiriPricing = await readOnigiriPricing(ctx);
			if (onigiriPricing) {
				// Shared pricing wins for the regular price; conflicting
				// helper-price input is rejected, never applied globally or
				// silently discarded.
				if (
					args.helperPrice !== undefined &&
					args.helperPrice !== onigiriPricing.helperPrice
				) {
					throw new Error(
						'Onigiri prices are shared by every Onigiri ' +
							'product and currently exist. Change the helper ' +
							'price in the Shared Onigiri prices card in ' +
							'Inventory; the product was not created.',
					);
				}
				price = onigiriPricing.price;
				helperPrice = onigiriPricing.helperPrice;
			} else if (price <= 0) {
				// The first onigiri product seeds the shared pricing row; a
				// zero regular price would zero every future onigiri product.
				throw new Error(
					'Onigiri regular price must be a number above 0. ' +
						'The product was not created.',
				);
			}
		}
		if (helperPrice !== undefined && helperPrice > price) {
			throw new Error(
				'Helper price cannot be higher than the regular price',
			);
		}
		const {
			createToken: _createToken,
			helperPrice: _inputHelperPrice,
			productname: _inputProductname,
			...productFields
		} = args;
		if (category === 'onigiri' && !onigiriPricing) {
			// Seed the shared pricing row from the operator's input.
			await ctx.db.insert('productCategoryPricing', {
				category: 'onigiri',
				price,
				...(helperPrice === undefined ? {} : { helperPrice }),
				updatedAt: now,
			});
		}
		const productId = await ctx.db.insert('products', {
			...productFields,
			productname,
			createToken,
			createFingerprint,
			category,
			price,
			...(helperPrice === undefined ? {} : { helperPrice }),
			...(args.supplyCost === undefined
				? {}
				: { supplyCost: args.supplyCost }),
			updatedAt: now,
		});
		return { productId, duplicate: false };
	},
});

export const update = mutation({
	args: {
		id: v.id('products'),
		expectedUpdatedAt: v.number(),
		productname: v.optional(v.string()),
		picture: v.optional(v.string()),
		price: v.optional(v.number()),
		helperPrice: v.optional(v.union(v.number(), v.null())),
		supplyCost: v.optional(v.union(v.number(), v.null())),
		category: v.optional(productCategoryValidator),
		supplier: v.optional(v.union(v.literal('HDJ'), v.literal('Otaku'))),
		amount: v.optional(v.number()),
		// Current stock the caller reviewed before changing `amount`. Rejects a
		// stale absolute overwrite (for example, after a sale or another edit).
		expectedAmount: v.optional(v.number()),
		// Explicit operator confirmation for changing the category of a product
		// that is used on preorder forms.
		confirmCategoryChange: v.optional(v.boolean()),
	},
	returns: v.null(),
	handler: async (ctx, args) => {
		const userId = await ctx.auth.getUserIdentity();
		if (!userId) {
			throw new Error('Not authenticated!');
		}

		const {
			id,
			expectedUpdatedAt,
			expectedAmount,
			confirmCategoryChange,
			...updates
		} = args;
		const existingProduct = await ctx.db.get(id);
		if (!existingProduct) {
			throw new Error('Product not found');
		}
		if (existingProduct.updatedAt !== expectedUpdatedAt) {
			throw new Error(
				'This product changed while you were editing (for example, a ' +
					'sale or another operator changed its stock). Nothing was ' +
					'saved. Refresh the product, review the latest values, and ' +
					'try again.',
			);
		}

		if (updates.productname !== undefined) {
			updates.productname = requireProductName(updates.productname);
		}
		if (updates.price !== undefined && updates.price < 0) {
			throw new Error('Price must be non-negative');
		}
		if (updates.price !== undefined && !Number.isFinite(updates.price)) {
			throw new Error('Price must be a finite number');
		}
		if (
			updates.helperPrice !== undefined &&
			updates.helperPrice !== null &&
			(!Number.isFinite(updates.helperPrice) || updates.helperPrice < 0)
		) {
			throw new Error(
				'Helper price must be a finite non-negative number',
			);
		}
		if (
			updates.supplyCost !== undefined &&
			updates.supplyCost !== null &&
			(!Number.isFinite(updates.supplyCost) || updates.supplyCost < 0)
		) {
			throw new Error('Supply cost must be a finite non-negative number');
		}
		if (
			updates.amount !== undefined &&
			(!Number.isInteger(updates.amount) || updates.amount < 0)
		) {
			throw new Error('Amount must be a non-negative integer');
		}
		if (
			expectedAmount !== undefined &&
			(!Number.isInteger(expectedAmount) || expectedAmount < 0)
		) {
			throw new Error('Expected amount must be a non-negative integer');
		}
		if (updates.amount !== undefined && expectedAmount === undefined) {
			throw new Error(
				'Stock changes require the current stock quantity ' +
					'(expectedAmount) so concurrent sales or edits are not ' +
					'overwritten. Nothing was saved.',
			);
		}
		if (
			expectedAmount !== undefined &&
			existingProduct.amount !== expectedAmount
		) {
			throw new Error(
				`${existingProduct.productname} stock changed from ` +
					`${expectedAmount} to ${existingProduct.amount} while ` +
					`you were editing. Nothing was saved; review the current ` +
					`stock and try again.`,
			);
		}

		const existingPricing =
			existingProduct.category === 'onigiri'
				? await readOnigiriPricing(ctx)
				: null;
		const effectiveCurrentPrice =
			existingPricing?.price ?? existingProduct.price;
		const effectiveCurrentHelperPrice = existingPricing
			? existingPricing.helperPrice
			: existingProduct.helperPrice;
		const category = updates.category ?? existingProduct.category;
		if (
			category !== existingProduct.category &&
			confirmCategoryChange !== true
		) {
			const preorderUsage = await findPreorderFormsUsingProduct(ctx, id);
			if (preorderUsage.used) {
				throw new Error(
					categoryChangeUsageError(
						existingProduct.productname,
						existingProduct.category,
						category,
						preorderUsage,
					),
				);
			}
		}
		let price = updates.price ?? effectiveCurrentPrice;
		let helperPrice =
			updates.helperPrice === null
				? undefined
				: (updates.helperPrice ?? effectiveCurrentHelperPrice);

		let onigiriPricing: Doc<'productCategoryPricing'> | null = null;
		if (category === 'onigiri') {
			// Reuse the read made for the effective current values when the
			// product was already onigiri; only a newly-onigiri product needs
			// a fresh read.
			onigiriPricing =
				existingProduct.category === 'onigiri'
					? existingPricing
					: await readOnigiriPricing(ctx);
			if (onigiriPricing) {
				// Shared pricing wins for the regular price; conflicting
				// helper-price input is rejected, never applied globally or
				// silently discarded.
				if (updates.helperPrice !== undefined) {
					const entered =
						updates.helperPrice === null
							? undefined
							: updates.helperPrice;
					if (entered !== onigiriPricing.helperPrice) {
						throw new Error(
							'Onigiri prices are shared by every Onigiri ' +
								'product and currently exist. Change the ' +
								'helper price in the Shared Onigiri prices ' +
								'card in Inventory; the product was not ' +
								'changed.',
						);
					}
					helperPrice = entered;
				} else {
					helperPrice = onigiriPricing.helperPrice;
				}
				price = onigiriPricing.price;
			} else if (price <= 0) {
				// This update would seed the shared pricing row; a zero
				// regular price would zero every onigiri product.
				throw new Error(
					'Onigiri regular price must be a number above 0. ' +
						'The product was not changed.',
				);
			}
		}

		if (price < 0 || !Number.isFinite(price)) {
			throw new Error('Price must be a finite non-negative number');
		}
		if (
			helperPrice !== undefined &&
			(!Number.isFinite(helperPrice) || helperPrice < 0)
		) {
			throw new Error(
				'Helper price must be a finite non-negative number',
			);
		}
		if (helperPrice !== undefined && helperPrice > price) {
			throw new Error(
				'Helper price cannot be higher than the regular price',
			);
		}

		if (category === 'onigiri' && !onigiriPricing) {
			// Seed the shared pricing row from this update.
			await ctx.db.insert('productCategoryPricing', {
				category: 'onigiri',
				price,
				...(helperPrice === undefined ? {} : { helperPrice }),
				updatedAt: Date.now(),
			});
		}

		const productUpdates: Record<string, unknown> = {};
		for (const [key, value] of Object.entries(updates)) {
			if (value !== undefined) {
				productUpdates[key] =
					key === 'supplyCost' && value === null ? undefined : value;
			}
		}
		await ctx.db.patch(id, {
			...productUpdates,
			category,
			price,
			helperPrice,
			// Always advance the precondition value, even if this write lands in
			// the same millisecond as the previous product change.
			updatedAt: Math.max(Date.now(), existingProduct.updatedAt + 1),
		});
		return null;
	},
});

export const remove = mutation({
	args: { id: v.id('products') },
	returns: v.null(),
	handler: async (ctx, args) => {
		const userId = await ctx.auth.getUserIdentity();
		if (!userId) {
			throw new Error('Not authenticated!');
		}

		const product = await ctx.db.get(args.id);
		if (!product) {
			throw new Error('Product no longer exists');
		}
		const saleItem = await ctx.db
			.query('saleItems')
			.withIndex('by_productsId', (q) => q.eq('productsId', args.id))
			.first();
		if (saleItem) {
			throw new Error(
				`${product.productname} has sale history and cannot be deleted. Keep it in inventory so related sales can be reverted.`,
			);
		}
		const preorderUsage = await findPreorderFormsUsingProduct(ctx, args.id);
		if (preorderUsage.used) {
			throw new Error(
				preorderUsageError(product.productname, preorderUsage, false),
			);
		}
		await ctx.db.delete(args.id);
		return null;
	},
});

export const removeMany = mutation({
	args: { ids: v.array(v.id('products')) },
	returns: v.null(),
	handler: async (ctx, args) => {
		const userId = await ctx.auth.getUserIdentity();
		if (!userId) {
			throw new Error('Not authenticated!');
		}
		const products = await Promise.all(
			args.ids.map((id) => ctx.db.get(id)),
		);
		const saleItems = await Promise.all(
			products.map((product) =>
				product
					? ctx.db
							.query('saleItems')
							.withIndex('by_productsId', (q) =>
								q.eq('productsId', product._id),
							)
							.first()
					: null,
			),
		);
		for (const [index, saleItem] of saleItems.entries()) {
			const product = products[index];
			if (!product || !saleItem) continue;
			throw new Error(
				`${product.productname} has sale history and cannot be deleted. No selected products were deleted. Keep it in inventory so related sales can be reverted.`,
			);
		}
		for (const product of products) {
			if (!product) continue;
			const preorderUsage = await findPreorderFormsUsingProduct(
				ctx,
				product._id,
			);
			if (!preorderUsage.used) continue;
			throw new Error(
				preorderUsageError(product.productname, preorderUsage, true),
			);
		}
		const idsToDelete = [
			...new Set(
				products.flatMap((product) => (product ? [product._id] : [])),
			),
		];
		await Promise.all(idsToDelete.map((id) => ctx.db.delete(id)));
		return null;
	},
});
