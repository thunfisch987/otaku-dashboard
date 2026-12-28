import { defineSchema, defineTable } from 'convex/server';
import { v } from 'convex/values';

/** The three preorder menu sections. Onigiri is always required. */
export const preorderSectionValidator = v.union(
	v.literal('food'),
	v.literal('snacks'),
	v.literal('onigiri'),
);

export const productCategoryValidator = v.union(
	v.literal('onigiri'),
	v.literal('food'),
	v.literal('snacks'),
	v.literal('other'),
);

const applicationTables = {
	products: defineTable({
		// Client-generated idempotency token for the create session; a retried
		// create with the same token returns the committed product instead of
		// inserting a duplicate.
		createToken: v.string(),
		// Normalized create inputs captured at commit time, so later edits and
		// sales do not make an unchanged retry look like a different request.
		createFingerprint: v.string(),
		productname: v.string(),
		picture: v.optional(v.string()),
		price: v.number(),
		// Optional price used only for helper checkouts at the POS. Never
		// exposed through the public preorder endpoints.
		helperPrice: v.optional(v.number()),
		// Optional cost to prepare one unit; absent costs remain unknown.
		supplyCost: v.optional(v.number()),
		category: productCategoryValidator,
		supplier: v.union(v.literal('HDJ'), v.literal('Otaku')),
		amount: v.number(),
		updatedAt: v.number(),
	})
		.index('by_createToken', ['createToken'])
		.index('by_productname', ['productname'])
		.index('by_category', ['category', 'productname'])
		.index('by_supplier', ['supplier']),

	productCategoryPricing: defineTable({
		category: v.literal('onigiri'),
		price: v.number(),
		helperPrice: v.optional(v.number()),
		updatedAt: v.number(),
	}).index('by_category', ['category']),

	// Cached avatar bytes and the source URL only; Better Auth remains the
	// source of truth for user profile data.
	userAvatarCache: defineTable({
		authId: v.string(),
		sourceUrl: v.string(),
		storageId: v.optional(v.id('_storage')),
		pendingUrl: v.optional(v.string()),
	}).index('by_authId', ['authId']),

	sales: defineTable({
		checkoutId: v.string(),
		operatorName: v.string(),
		timestamp: v.number(),
		total: v.number(),
		// Optional so legacy sales remain readable. New sales always record it.
		isHelper: v.optional(v.boolean()),
		// Bounded snapshot for list views; saleItems remains the source for
		// product history and reverts. Older sales fall back to that child table.
		itemsSnapshot: v.optional(
			v.array(
				v.object({
					productsId: v.id('products'),
					productName: v.string(),
					unitPrice: v.number(),
					quantity: v.number(),
					lineTotal: v.number(),
				}),
			),
		),
	})
		.index('by_checkoutId', ['checkoutId'])
		.index('by_timestamp', ['timestamp']),

	saleItems: defineTable({
		saleId: v.id('sales'),
		productsId: v.id('products'),
		productName: v.string(),
		unitPrice: v.number(),
		quantity: v.number(),
		lineTotal: v.number(),
	})
		.index('by_saleId', ['saleId'])
		.index('by_productsId', ['productsId']),

	preorderForms: defineTable({
		// Client-generated idempotency token for the create session; a retried
		// create with the same token returns the committed form instead of
		// inserting a duplicate.
		createToken: v.string(),
		// Normalized create inputs captured at commit time, so later edits and
		// status changes do not make an unchanged retry look like a different
		// request.
		createFingerprint: v.string(),
		name: v.string(),
		eventDate: v.number(),
		closeAt: v.union(v.number(), v.null()),
		isActive: v.boolean(),
		slug: v.string(),
		includeFood: v.boolean(),
		includeSnacks: v.boolean(),
		updatedAt: v.number(),
	})
		.index('by_createToken', ['createToken'])
		.index('by_slug', ['slug']),

	preorderFormItems: defineTable({
		formId: v.id('preorderForms'),
		productId: v.id('products'),
		// Snapshot so historical forms remain readable if a product is renamed.
		productName: v.string(),
		section: preorderSectionValidator,
		// Snapshot the operator's cost when this form is planned.
		supplyCost: v.optional(v.number()),
	})
		.index('by_formId', ['formId'])
		.index('by_formId_and_productId', ['formId', 'productId'])
		.index('by_productId', ['productId']),

	preorderSubmissions: defineTable({
		formId: v.id('preorderForms'),
		// Optional to keep any submissions from before idempotency was added readable.
		submissionToken: v.optional(v.string()),
		firstName: v.string(),
		lastName: v.string(),
		isHelper: v.boolean(),
		confirmed: v.boolean(),
		// Bounded read snapshot for submission lists. preorderSubmissionItems
		// remains authoritative for removal/totals; older submissions fall back
		// to that child table.
		itemsSnapshot: v.optional(
			v.array(
				v.object({
					_id: v.id('preorderSubmissionItems'),
					productName: v.string(),
					quantity: v.number(),
				}),
			),
		),
	})
		.index('by_formId', ['formId'])
		.index('by_formId_and_submissionToken', ['formId', 'submissionToken']),

	// Updated in the same transaction as each public submission. This bounds
	// anonymous writes without scanning the submissions table.
	preorderFormStats: defineTable({
		formId: v.id('preorderForms'),
		submissionCount: v.number(),
	}).index('by_formId', ['formId']),

	// Coarse abuse throttling for the unauthenticated submit endpoint: one
	// sliding-reset window counter per (form, network key). `clientId` is a
	// server-derived hash of the trusted request IP from Convex request
	// metadata, never a caller-supplied value, so callers cannot switch
	// buckets. The operator removal mutation remains the recovery path.
	preorderFormSubmissionWindows: defineTable({
		formId: v.id('preorderForms'),
		clientId: v.string(),
		windowStart: v.number(),
		submissionCount: v.number(),
	}).index('by_formId_and_clientId', ['formId', 'clientId']),

	preorderSubmissionItems: defineTable({
		formId: v.id('preorderForms'),
		submissionId: v.id('preorderSubmissions'),
		productId: v.id('products'),
		productName: v.string(),
		section: preorderSectionValidator,
		quantity: v.number(),
	})
		.index('by_submissionId', ['submissionId'])
		.index('by_formId', ['formId'])
		.index('by_formId_and_productId', ['formId', 'productId']),

	// Denormalized preparation counters, written in the same transaction as a
	// submission. Kept out of preorderForms so submissions do not rewrite the
	// form document.
	preorderFormTotals: defineTable({
		formId: v.id('preorderForms'),
		productId: v.id('products'),
		quantity: v.number(),
		updatedAt: v.number(),
	})
		.index('by_formId', ['formId'])
		.index('by_formId_and_productId', ['formId', 'productId']),
};

export default defineSchema({
	...applicationTables,
});
