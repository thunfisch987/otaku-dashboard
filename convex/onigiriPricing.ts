import type { MutationCtx, QueryCtx } from './_generated/server';
import type { Doc } from './_generated/dataModel';

type PricingContext = QueryCtx | MutationCtx;

// Convex indexes cannot be declared unique, so two transactions that both see
// a missing shared Onigiri pricing row can each insert one and commit. Reads
// therefore tolerate duplicates and pick the canonical row; mutations use
// `consolidateOnigiriPricing` to delete accidental extras. The bound keeps
// repair work small; any extras beyond it are cleaned on a later write.
const MAX_ONIGIRI_PRICING_DOCS = 8;

async function loadOnigiriPricingDocs(ctx: PricingContext) {
	return await ctx.db
		.query('productCategoryPricing')
		.withIndex('by_category', (q) => q.eq('category', 'onigiri'))
		.take(MAX_ONIGIRI_PRICING_DOCS);
}

/**
 * Prefer the most recently updated row so a concurrent save is not replaced by
 * an older duplicate; equal timestamps keep the first row in index order for a
 * deterministic read.
 */
function selectCanonicalPricing(
	docs: Doc<'productCategoryPricing'>[],
): Doc<'productCategoryPricing'> | null {
	let canonical: Doc<'productCategoryPricing'> | null = null;
	for (const doc of docs) {
		if (!canonical || doc.updatedAt > canonical.updatedAt) {
			canonical = doc;
		}
	}
	return canonical;
}

/** Read the canonical Onigiri pricing row without throwing on duplicates. */
export async function readOnigiriPricing(
	ctx: PricingContext,
): Promise<Doc<'productCategoryPricing'> | null> {
	return selectCanonicalPricing(await loadOnigiriPricingDocs(ctx));
}

/**
 * Return the canonical Onigiri pricing row and delete any duplicate rows so
 * the table converges back to a singleton. Callers patch the returned row or
 * insert a replacement when it is null.
 */
export async function consolidateOnigiriPricing(
	ctx: MutationCtx,
): Promise<Doc<'productCategoryPricing'> | null> {
	const docs = await loadOnigiriPricingDocs(ctx);
	const canonical = selectCanonicalPricing(docs);
	for (const doc of docs) {
		if (doc._id !== canonical?._id) {
			await ctx.db.delete(doc._id);
		}
	}
	return canonical;
}
