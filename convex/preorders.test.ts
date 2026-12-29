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
			createToken: 'seed-onigiri-token-0001',
			createFingerprint: 'seed-onigiri-fingerprint-0001',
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

let formTokenCounter = 0;

async function createOpenForm(t: Test, productId: Id<'products'>) {
	formTokenCounter += 1;
	return await t.withIdentity(operator).mutation(api.preorders.createForm, {
		createToken: `create-form-token-${String(formTokenCounter).padStart(6, '0')}`,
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

test('createForm is idempotent per createToken and rejects changed details', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const args = {
		createToken: 'form-create-token-1234567890',
		name: 'Event',
		eventDate: 1,
		closeAt: null,
		isActive: true,
		includeFood: false,
		includeSnacks: false,
		items: [{ productId, section: 'onigiri' as const }],
	};

	const first = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, args);
	expect(first.duplicate).toBe(false);

	const replay = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, args);
	expect(replay).toEqual({
		formId: first.formId,
		slug: first.slug,
		duplicate: true,
	});
	await t.withIdentity(operator).mutation(api.preorders.setActive, {
		formId: first.formId,
		isActive: false,
	});
	const replayAfterStatusChange = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, args);
	expect(replayAfterStatusChange).toEqual({
		formId: first.formId,
		slug: first.slug,
		duplicate: true,
	});
	expect(
		await t.run((ctx) => ctx.db.query('preorderForms').collect()),
	).toHaveLength(1);
	expect(
		await t.run((ctx) => ctx.db.query('preorderFormItems').collect()),
	).toHaveLength(1);
	expect(
		await t.run((ctx) => ctx.db.query('preorderFormTotals').collect()),
	).toHaveLength(1);
	expect(
		await t.run((ctx) => ctx.db.query('preorderFormStats').collect()),
	).toHaveLength(1);

	await expect(
		t.withIdentity(operator).mutation(api.preorders.createForm, {
			...args,
			name: 'Changed event',
		}),
	).rejects.toThrow('different form details');
	expect(
		await t.run((ctx) => ctx.db.query('preorderForms').collect()),
	).toHaveLength(1);
});

test('form-item supply cost can be corrected for this form only', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const asOperator = t.withIdentity(operator);
	await t.mutation(api.preorders.submit, {
		...submitArgs,
		slug,
		items: [{ productId, quantity: 3 }],
	});

	// Later inventory cost edits do not rewrite the form's snapshot.
	await t.run((ctx) => ctx.db.patch(productId, { supplyCost: 2 }));
	let totals = await asOperator.query(api.preorders.preparationTotals, {
		formId,
	});
	expect(totals[0]).toMatchObject({
		totalQuantity: 3,
		unitSupplyCost: 1.2,
	});
	expect(totals[0]?.totalSupplyCost).toBeCloseTo(3.6);

	await expect(
		t.mutation(api.preorders.updateFormItemSupplyCost, {
			formId,
			productId,
			supplyCost: 1.5,
		}),
	).rejects.toThrow('Not authenticated');
	await expect(
		asOperator.mutation(api.preorders.updateFormItemSupplyCost, {
			formId,
			productId,
			supplyCost: -1,
		}),
	).rejects.toThrow('Supply cost must be non-negative');
	expect(
		(await asOperator.query(api.preorders.preparationTotals, { formId }))[0]
			?.unitSupplyCost,
	).toBe(1.2);

	await asOperator.mutation(api.preorders.updateFormItemSupplyCost, {
		formId,
		productId,
		supplyCost: 1.5,
	});
	totals = await asOperator.query(api.preorders.preparationTotals, {
		formId,
	});
	expect(totals[0]).toMatchObject({
		totalQuantity: 3,
		unitSupplyCost: 1.5,
	});
	expect(totals[0]?.totalSupplyCost).toBeCloseTo(4.5);
	expect((await t.run((ctx) => ctx.db.get(productId)))?.supplyCost).toBe(2);

	// Clearing the snapshot returns the item to the unknown-cost state.
	await asOperator.mutation(api.preorders.updateFormItemSupplyCost, {
		formId,
		productId,
		supplyCost: null,
	});
	totals = await asOperator.query(api.preorders.preparationTotals, {
		formId,
	});
	expect(totals[0]).toMatchObject({
		totalQuantity: 3,
		unitSupplyCost: null,
		totalSupplyCost: null,
	});

	// A product missing a cost at creation can be given one on this form.
	const uncostedId = await t.run((ctx) =>
		ctx.db.insert('products', {
			createToken: 'uncosted-onigiri-token-0001',
			createFingerprint: 'uncosted-onigiri-fingerprint-0001',
			productname: 'Uncosted Onigiri',
			category: 'onigiri',
			supplier: 'Otaku',
			price: 3,
			amount: 5,
			updatedAt: 0,
		}),
	);
	const second = await createOpenForm(t, uncostedId);
	expect(
		(
			await asOperator.query(api.preorders.preparationTotals, {
				formId: second.formId,
			})
		)[0],
	).toMatchObject({ unitSupplyCost: null, totalSupplyCost: null });
	await asOperator.mutation(api.preorders.updateFormItemSupplyCost, {
		formId: second.formId,
		productId: uncostedId,
		supplyCost: 0.8,
	});
	expect(
		(
			await asOperator.query(api.preorders.preparationTotals, {
				formId: second.formId,
			})
		)[0],
	).toMatchObject({ unitSupplyCost: 0.8, totalSupplyCost: 0 });
	expect((await t.run((ctx) => ctx.db.get(uncostedId)))?.supplyCost).toBe(
		undefined,
	);

	await expect(
		asOperator.mutation(api.preorders.updateFormItemSupplyCost, {
			formId,
			productId: uncostedId,
			supplyCost: 1,
		}),
	).rejects.toThrow('not on the preorder form');
});

test('refuses submissions and hides items for an inactive form', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { slug } = await t
		.withIdentity(operator)
		.mutation(api.preorders.createForm, {
			createToken: 'inactive-form-token-0001',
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
			createToken: 'public-form-token-1234567890',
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

test('closed forms withhold items and refuse submissions without recording anything', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const closeAt = Date.now() - 60_000;
	await t.run((ctx) => ctx.db.patch(formId, { closeAt }));

	const justBeforeClose = await t.query(api.preorders.publicForm, {
		slug,
		now: closeAt - 1,
	});
	expect(justBeforeClose?.status).toBe('open');
	expect(justBeforeClose?.items).toHaveLength(1);

	const atClose = await t.query(api.preorders.publicForm, {
		slug,
		now: closeAt,
	});
	expect(atClose?.status).toBe('closed');
	expect(atClose?.items).toEqual([]);

	await expect(
		t.mutation(api.preorders.submit, {
			...submitArgs,
			submissionToken: 'closed-form-token-1234567890',
			slug,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('This preorder form is not accepting orders');

	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissionItems').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) =>
			ctx.db.query('preorderFormSubmissionWindows').collect(),
		),
	).toHaveLength(0);
	const totals = await t.run((ctx) =>
		ctx.db.query('preorderFormTotals').collect(),
	);
	expect(totals).toHaveLength(1);
	expect(totals[0]?.quantity).toBe(0);
	const stats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(stats[0]?.submissionCount).toBe(0);
});

test('rate-limits submissions per network window without consuming slots on rejects or replays', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const ip = '203.0.113.7';
	const otherIp = '203.0.113.8';
	const argsFor = (index: number) => ({
		...submitArgs,
		submissionToken: `window-token-${String(index).padStart(2, '0')}-abcdef`,
		slug,
		items: [{ productId, quantity: 1 }],
	});
	const submitFrom = (networkIp: string, index: number) =>
		t
			.withRequestMetadata({ ip: networkIp })
			.mutation(api.preorders.submit, argsFor(index));

	for (let index = 0; index < 8; index += 1) {
		const result = await submitFrom(ip, index);
		expect(result.duplicate).toBe(false);
	}

	const windowsAfterLimit = await t.run((ctx) =>
		ctx.db.query('preorderFormSubmissionWindows').collect(),
	);
	expect(windowsAfterLimit).toHaveLength(1);
	expect(windowsAfterLimit[0]).toMatchObject({ formId });
	expect(windowsAfterLimit[0]?.submissionCount).toBe(8);

	await expect(submitFrom(ip, 8)).rejects.toThrow(
		'Too many orders were placed from this network recently',
	);

	const replay = await submitFrom(ip, 0);
	expect(replay.duplicate).toBe(true);

	const stateAfterRejects = await t.run(async (ctx) => ({
		submissions: await ctx.db.query('preorderSubmissions').collect(),
		windows: await ctx.db.query('preorderFormSubmissionWindows').collect(),
		stats: await ctx.db.query('preorderFormStats').collect(),
		totals: await ctx.db.query('preorderFormTotals').collect(),
	}));
	expect(stateAfterRejects.submissions).toHaveLength(8);
	expect(stateAfterRejects.windows).toHaveLength(1);
	expect(stateAfterRejects.windows[0]?.submissionCount).toBe(8);
	expect(stateAfterRejects.stats[0]?.submissionCount).toBe(8);
	expect(stateAfterRejects.totals[0]?.quantity).toBe(8);

	// Operator removal frees form capacity but not the blocked network's
	// rate-limit window, so the same network stays blocked until it expires.
	const removed = await t
		.withIdentity(operator)
		.mutation(api.preorders.removeSubmission, {
			submissionId: replay.submissionId,
		});
	expect(removed).toBeNull();
	await expect(submitFrom(ip, 8)).rejects.toThrow(
		'Too many orders were placed from this network recently',
	);
	const windowsAfterRemoval = await t.run((ctx) =>
		ctx.db.query('preorderFormSubmissionWindows').collect(),
	);
	expect(windowsAfterRemoval).toHaveLength(1);
	expect(windowsAfterRemoval[0]?.submissionCount).toBe(8);

	const otherNetwork = await submitFrom(otherIp, 9);
	expect(otherNetwork.duplicate).toBe(false);
	const windowsAfterOtherNetwork = await t.run((ctx) =>
		ctx.db.query('preorderFormSubmissionWindows').collect(),
	);
	expect(windowsAfterOtherNetwork).toHaveLength(2);
	expect(
		windowsAfterOtherNetwork.filter((doc) => doc.submissionCount === 1),
	).toHaveLength(1);
});

test('expired or duplicate client windows are consolidated safely', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	const ip = '203.0.113.9';
	const digest = await crypto.subtle.digest(
		'SHA-256',
		new TextEncoder().encode(ip),
	);
	const clientId = Array.from(new Uint8Array(digest), (byte) =>
		byte.toString(16).padStart(2, '0'),
	).join('');
	const now = Date.now();

	await t.run(async (ctx) => {
		await ctx.db.insert('preorderFormSubmissionWindows', {
			formId,
			clientId,
			windowStart: now - 11 * 60 * 1000,
			submissionCount: 8,
		});
		await ctx.db.insert('preorderFormSubmissionWindows', {
			formId,
			clientId,
			windowStart: now,
			submissionCount: 2,
		});
		await ctx.db.insert('preorderFormSubmissionWindows', {
			formId,
			clientId,
			windowStart: now,
			submissionCount: 3,
		});
	});

	const accepted = await t
		.withRequestMetadata({ ip })
		.mutation(api.preorders.submit, {
			...submitArgs,
			submissionToken: 'window-consolidate-token-123456',
			slug,
			items: [{ productId, quantity: 1 }],
		});
	expect(accepted.duplicate).toBe(false);

	const windows = await t.run((ctx) =>
		ctx.db.query('preorderFormSubmissionWindows').collect(),
	);
	expect(windows).toHaveLength(1);
	expect(windows[0]).toMatchObject({
		formId,
		clientId,
		submissionCount: 6,
	});
	expect(windows[0]!.windowStart).toBeGreaterThan(now - 60 * 1000);
});

test('refuses submissions once the per-form submission cap is reached', async () => {
	const t = convexTest(schema, modules);
	const productId = await seedOnigiri(t);
	const { formId, slug } = await createOpenForm(t, productId);
	await t.run(async (ctx) => {
		const stats = await ctx.db
			.query('preorderFormStats')
			.withIndex('by_formId', (q) => q.eq('formId', formId))
			.unique();
		expect(stats).not.toBeNull();
		await ctx.db.patch(stats!._id, { submissionCount: 2_000 });
	});

	await expect(
		t.mutation(api.preorders.submit, {
			...submitArgs,
			submissionToken: 'capped-form-token-1234567890',
			slug,
			items: [{ productId, quantity: 1 }],
		}),
	).rejects.toThrow('reached its order limit');

	expect(
		await t.run((ctx) => ctx.db.query('preorderSubmissions').collect()),
	).toHaveLength(0);
	expect(
		await t.run((ctx) =>
			ctx.db.query('preorderFormSubmissionWindows').collect(),
		),
	).toHaveLength(0);
	const stats = await t.run((ctx) =>
		ctx.db.query('preorderFormStats').collect(),
	);
	expect(stats[0]?.submissionCount).toBe(2_000);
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
