import { convexTest } from 'convex-test';
import type { TestConvex } from 'convex-test';
import { expect, test } from 'vitest';
import { api } from './_generated/api';
import type { Id } from './_generated/dataModel';
import schema from './schema';
import { modules } from './test.setup';

const operator = { subject: 'operator-1', name: 'Operator One' };

type Test = TestConvex<typeof schema>;

async function seedOnigiri(t: Test): Promise<Id<'products'>> {
	return await t.run((ctx) =>
		ctx.db.insert('products', {
			productname: 'Onigiri',
			category: 'onigiri',
			supplier: 'Otaku',
			price: 3,
			supplyCost: 1.2,
			amount: 12,
			updatedAt: 0,
		}),
	);
}

async function createOpenForm(t: Test, productId: Id<'products'>) {
	return await t.withIdentity(operator).mutation(api.preorders.createForm, {
		name: 'Event',
		eventDate: 1,
		closeAt: null,
		isActive: true,
		includeFood: false,
		includeSnacks: false,
		items: [{ productId, section: 'onigiri' }],
	});
}

const submitArgs = {
	submissionToken: 'submission-token-1234567890',
	clientId: 'client-1',
	firstName: 'Ana',
	lastName: 'Lopez',
	isHelper: false,
	confirmed: true,
};

test('preorder submit is idempotent per token and never touches stock or sales', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const initialTotals = await t.run((ctx) =>
		ctx.db.query('preorderFormTotals').collect(),
	);
	expect(initialTotals).toHaveLength(1);
	expect(initialTotals[0]?.quantity).toBe(0);
	const initialStats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(initialStats).toHaveLength(1);
	expect(initialStats[0]?.submissionCount).toBe(0);
	const args = {
		...submitArgs,
		slug,
		items: [{ productId, quantity: 2 }],
	};

	const first = await t.mutation(api.preorders.submit, args);
	expect(first).toMatchObject({
		itemCount: 1,
		totalQuantity: 2,
		duplicate: false,
	});
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(12);
	expect(await t.run((ctx) => ctx.db.query('sales').collect())).toHaveLength(
		0,
	);
	expect(
		await t.run((ctx) => ctx.db.query('saleItems').collect()),
	).toHaveLength(0);

	const replay = await t.mutation(api.preorders.submit, args);
	expect(replay).toEqual({
		submissionId: first.submissionId,
		itemCount: 1,
		totalQuantity: 2,
		duplicate: true,
	});

	const submissions = await t.run((ctx) =>
		ctx.db.query('preorderSubmissions').collect(),
	);
	expect(submissions).toHaveLength(1);
	const submissionItems = await t.run((ctx) =>
		ctx.db.query('preorderSubmissionItems').collect(),
	);
	expect(submissionItems).toHaveLength(1);
	const listed = await t
		.withIdentity(operator)
		.query(api.preorders.listSubmissions, {
			formId,
			paginationOpts: { numItems: 10, cursor: null },
		});
	expect(listed.page).toHaveLength(1);
	expect(listed.page[0]?.items).toEqual([
		{
			_id: submissionItems[0]?._id,
			productName: 'Onigiri',
			quantity: 2,
		},
	]);
	const totals = await t.run((ctx) =>
		ctx.db.query('preorderFormTotals').collect(),
	);
	expect(totals).toHaveLength(1);
	expect(totals[0]?.quantity).toBe(2);
	const stats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(stats).toHaveLength(1);
	expect(stats[0]?.submissionCount).toBe(1);

	await expect(
		t.mutation(api.preorders.submit, {
			...args,
			items: [{ productId, quantity: 3 }],
		}),
	).rejects.toThrow('This submission attempt was already used');
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(1);
	expect(
		await t.run((ctx) => ctx.db.query('preorderFormTotals').collect()),
	).toEqual(totals);
});

test('refuses submissions and hides items for an inactive form', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { slug } = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, {
			name: 'Event',
			eventDate: 1,
			closeAt: null,
			isActive: false,
			includeFood: false,
			includeSnacks: false,
			items: [{ productId, section: 'onigiri' }],
		});

	await expect(
		t.mutation(api.preorders.submit, {
			...submitArgs,
			slug,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('This preorder form is not accepting orders');

	const form = await t.query(api.preorders.publicForm, { slug });
	expect(form?.status).toBe('closed');
	expect(form?.items).toEqual([]);
});

test('removeSubmission restores preparation totals and is safe to retry', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const submission = await t.mutation(api.preorders.submit, {
		...submitArgs,
		slug,
		items: [{ productId, quantity: 3 }],
	});
	const asOperator = t.withIdentity(operator);

	await expect(
		t.mutation(api.preorders.removeSubmission, {
			submissionId: submission.submissionId,
		}),
	).rejects.toThrow('Not authenticated');

	await asOperator.mutation(api.preorders.removeSubmission, {
		submissionId: submission.submissionId,
	});
	const totals = await asOperator.query(api.preorders.preparationTotals, {
		formId,
	});
	expect(totals).toHaveLength(1);
	expect(totals[0]).toMatchObject({
		productId,
		totalQuantity: 0,
		unitSupplyCost: 1.2,
		totalSupplyCost: 0,
	});
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissionItems').collect()),
	).toHaveLength(0);
	const stats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(stats[0]?.submissionCount).toBe(0);

	await expect(
		asOperator.mutation(api.preorders.removeSubmission, {
			submissionId: submission.submissionId,
		}),
	).resolves.toBeNull();
});

test('submit fails closed when preparation totals are missing', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { slug } = await createOpenForm(t, productId);
	await t.run(async (ctx) => {
		const totals = await ctx.db.query('preorderFormTotals').collect();
		for (const total of totals) {
			await ctx.db.delete(total._id);
		}
	});

	await expect(
		t.mutation(api.preorders.submit, {
			...submitArgs,
			slug,
			items: [{ productId, quantity: 2 }],
		}),
	).rejects.toThrow('Preparation totals for Onigiri are missing');
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissionItems').collect()),
	).toHaveLength(0);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.amount).toBe(12);
	const stats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(stats[0]?.submissionCount).toBe(0);
});

test('removeSubmission fails closed when the submission counter drifted', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const submission = await t.mutation(api.preorders.submit, {
		...submitArgs,
		slug,
		items: [{ productId, quantity: 3 }],
	});
	await t.run(async (ctx) => {
		const stats = await ctx.db
			.query('preorderFormStats')
			.withIndex('by_formId', (q) => q.eq('formId', formId))
			.unique();
		if (!stats) throw new Error('Seeded form stats are missing');
		await ctx.db.patch(stats._id, { submissionCount: 0 });
	});

	await expect(
		t.withIdentity(operator).mutation(api.preorders.removeSubmission, {
			submissionId: submission.submissionId,
		}),
	).rejects.toThrow('Submission counter is inconsistent');
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(1);
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissionItems').collect()),
	).toHaveLength(1);
	const totals = await t.run((ctx) =>
		ctx.db.query('preorderFormTotals').collect(),
	);
	expect(totals[0]?.quantity).toBe(3);
});
