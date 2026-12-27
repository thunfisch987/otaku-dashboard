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
	firstName: 'Ana',
	lastName: 'Lopez',
	isHelper: false,
	confirmed: true,
};

test('preorder submit is idempotent per token and never touches stock or sales', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { slug } = await createOpenForm(t, productId);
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
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissionItems').collect()),
	).toHaveLength(1);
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

	const form = await t.query(api.preorders.publicForm, { slug, now: 1 });
	expect(form?.status).toBe('closed');
	expect(form?.items).toEqual([]);
});

test('submit throttles per trusted request IP, not caller input', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { slug } = await createOpenForm(t, productId);
	const fromIp = (ip: string) => t.withRequestMetadata({ ip });
	const submitFrom = (ip: string, index: number) =>
		fromIp(ip).mutation(api.preorders.submit, {
			...submitArgs,
			submissionToken: `submission-token-${index}-abcdef`,
			slug,
			items: [{ productId, quantity: 1 }],
		});

	for (let index = 0; index < 8; index += 1) {
		await submitFrom('203.0.113.7', index);
	}
	await expect(submitFrom('203.0.113.7', 8)).rejects.toThrow(
		'Too many orders were placed from this network recently',
	);
	await expect(submitFrom('203.0.113.8', 8)).resolves.toMatchObject({
		duplicate: false,
	});
});

test('publicForm evaluates open state against the supplied timestamp', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const closeAt = Date.now() + 60_000;
	const { slug } = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, {
			name: 'Event',
			eventDate: 1,
			closeAt,
			isActive: true,
			includeFood: false,
			includeSnacks: false,
			items: [{ productId, section: 'onigiri' }],
		});

	const open = await t.query(api.preorders.publicForm, {
		slug,
		now: closeAt - 1,
	});
	expect(open?.status).toBe('open');
	expect(open?.items).toHaveLength(1);

	const closed = await t.query(api.preorders.publicForm, {
		slug,
		now: closeAt,
	});
	expect(closed?.status).toBe('closed');
	expect(closed?.items).toEqual([]);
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
