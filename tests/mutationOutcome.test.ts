import { expect, test } from 'bun:test';
import {
	describeCheckoutError,
	describeMutationFailure,
	describeMutationOutcome,
	describePreorderSubmitError,
	sentencePrefix,
} from '../app/utils/mutationOutcome';

const CONVEX_DETAILS = {
	reason: 'Not enough stock for Noods',
	stack: '    at handler (../convex/transactions.ts:78:15)',
	client: '  Called by client',
	request: '[Request ID: 7f3a9c]',
	prefix: '[CONVEX M(transactions:checkout)]',
};

function convexRejection() {
	return new Error(
		`${CONVEX_DETAILS.prefix} ${CONVEX_DETAILS.request} Server Error\nUncaught Error: ${CONVEX_DETAILS.reason}\n${CONVEX_DETAILS.stack}\n${CONVEX_DETAILS.client}`,
	);
}

test('classifies a Convex server rejection with its reason', () => {
	const error = new Error(
		'[CONVEX M(products:create)] Server Error\nUncaught Error: Price must be non-negative\n    at handler (convex/products.ts:282:11)',
	);
	expect(describeMutationOutcome(error)).toEqual({
		kind: 'rejected',
		message: 'Price must be non-negative',
	});
});

test('extracts the reason from request-ID and stack-line formats', () => {
	expect(describeMutationOutcome(convexRejection())).toEqual({
		kind: 'rejected',
		message: CONVEX_DETAILS.reason,
	});

	const requestOnly = new Error(
		`${CONVEX_DETAILS.request} Server Error\nUncaught Error: ${CONVEX_DETAILS.reason}\n${CONVEX_DETAILS.client}`,
	);
	expect(describeMutationOutcome(requestOnly)).toEqual({
		kind: 'rejected',
		message: CONVEX_DETAILS.reason,
	});
});

test('never returns Server Error, Called by client, or a stack frame as the reason', () => {
	const redacted = new Error(
		`${CONVEX_DETAILS.prefix} ${CONVEX_DETAILS.request} Server Error\n${CONVEX_DETAILS.client}`,
	);
	expect(describeMutationOutcome(redacted)).toEqual({
		kind: 'rejected',
		message: 'The server rejected the request.',
	});

	const stackOnly = new Error(
		`${CONVEX_DETAILS.prefix} ${CONVEX_DETAILS.request} Server Error\n${CONVEX_DETAILS.stack}\n${CONVEX_DETAILS.client}`,
	);
	expect(describeMutationOutcome(stackOnly)).toEqual({
		kind: 'rejected',
		message: 'The server rejected the request.',
	});
});

test('strips a nested validation error prefix from the reason', () => {
	const error = new Error(
		`${CONVEX_DETAILS.prefix} Server Error\nUncaught Error: ArgumentValidationError: Value does not match validator\n${CONVEX_DETAILS.client}`,
	);
	expect(describeMutationOutcome(error)).toEqual({
		kind: 'rejected',
		message: 'Value does not match validator',
	});
});

test('extracts an Uncaught ConvexError reason and query rejections', () => {
	expect(
		describeMutationOutcome(
			new Error(
				`${CONVEX_DETAILS.prefix} Server Error\nUncaught ConvexError: This preorder form is closed\n${CONVEX_DETAILS.client}`,
			),
		),
	).toEqual({
		kind: 'rejected',
		message: 'This preorder form is closed',
	});

	expect(
		describeMutationOutcome(
			new Error(
				'[CONVEX Q(preorders:publicForm)] Server Error\nUncaught Error: Preorder form not found\n  Called by client',
			),
		),
	).toEqual({
		kind: 'rejected',
		message: 'Preorder form not found',
	});
});

test('reads user-facing reason from ConvexError data when message is redacted', () => {
	const redacted = Object.assign(
		new Error(
			`${CONVEX_DETAILS.prefix} ${CONVEX_DETAILS.request} Server Error\n${CONVEX_DETAILS.client}`,
		),
		{
			data: 'Onigiri is used on preorder forms (Spring Event) and cannot be deleted.',
		},
	);
	expect(describeMutationOutcome(redacted)).toEqual({
		kind: 'rejected',
		message:
			'Onigiri is used on preorder forms (Spring Event) and cannot be deleted.',
	});
	expect(
		describeMutationFailure(
			redacted,
			'Connection failed before confirmation.',
		),
	).toEqual({
		message:
			'Onigiri is used on preorder forms (Spring Event) and cannot be deleted.',
		unconfirmed: false,
	});
});

test('drops path-like fallback lines instead of leaking file paths', () => {
	const error = new Error(
		`${CONVEX_DETAILS.prefix} Server Error\nFailed at /home/app/convex/x.ts:12\n${CONVEX_DETAILS.client}`,
	);
	expect(describeMutationOutcome(error)).toEqual({
		kind: 'rejected',
		message: 'The server rejected the request.',
	});
});

test('treats client-generated fatal and action connection errors as unconfirmed', () => {
	for (const message of [
		'[CONVEX FATAL ERROR] Something went wrong',
		'[CONVEX A(checkout:run)] Connection lost while action was in flight\n  Called by client',
	]) {
		expect(describeMutationOutcome(new Error(message))).toEqual({
			kind: 'unconfirmed',
			message,
		});
		const checkout = describeCheckoutError(new Error(message));
		expect(checkout.definitive).toBe(false);
	}
});

test('keeps action server errors outside the mutation/query rejection scope', () => {
	const message = `[CONVEX A(checkout:run)] Server Error\nUncaught Error: Action failed\n${CONVEX_DETAILS.client}`;
	expect(describeMutationOutcome(new Error(message))).toEqual({
		kind: 'unconfirmed',
		message,
	});
	expect(describeCheckoutError(new Error(message)).definitive).toBe(false);
});

test('treats a transport failure as unconfirmed', () => {
	expect(describeMutationOutcome(new Error('WebSocket closed'))).toEqual({
		kind: 'unconfirmed',
		message: 'WebSocket closed',
	});
});

test('POS checkout rejects with a clean reason and no Convex metadata', () => {
	expect(describeCheckoutError(convexRejection())).toEqual({
		title: 'Checkout rejected — nothing was recorded',
		message: `${CONVEX_DETAILS.reason}. The cart was not changed.`,
		definitive: true,
	});
});

test('POS checkout transport failure stays unconfirmed', () => {
	const description = describeCheckoutError(new Error('WebSocket closed'));
	expect(description.definitive).toBe(false);
	expect(description.title).toContain('Checkout unconfirmed');
	expect(description.message).toContain('retry token');
	expect(description.message).not.toContain('WebSocket closed');
});

test('public preorder shows clean rejection reasons and explicit unconfirmed copy', () => {
	const rejected = describePreorderSubmitError(convexRejection());
	expect(rejected).toEqual({
		title: 'Order could not be submitted',
		message: CONVEX_DETAILS.reason,
		unconfirmed: false,
	});
	for (const leaked of [
		'[CONVEX ',
		'Request ID',
		'Called by client',
		'at handler',
		'Server Error',
	]) {
		expect(rejected.message).not.toContain(leaked);
	}

	const unconfirmed = describePreorderSubmitError(
		new Error('WebSocket closed'),
	);
	expect(unconfirmed.title).toBe('Order submission unconfirmed');
	expect(unconfirmed.unconfirmed).toBe(true);
	expect(unconfirmed.message).toContain('same order again');
	expect(unconfirmed.message).not.toContain('WebSocket closed');
});

test('operator mutation failure uses the clean reason or unconfirmed copy', () => {
	const rejected = describeMutationFailure(
		convexRejection(),
		'Connection failed before confirmation.',
	);
	expect(rejected).toEqual({
		message: CONVEX_DETAILS.reason,
		unconfirmed: false,
	});

	expect(
		describeMutationFailure(
			new Error('WebSocket closed'),
			'Connection failed before confirmation.',
		),
	).toEqual({
		message: 'Connection failed before confirmation.',
		unconfirmed: true,
	});
});

test('formats detail text as a sentence prefix', () => {
	expect(sentencePrefix('WebSocket closed')).toBe('WebSocket closed. ');
	expect(sentencePrefix('Timed out.')).toBe('Timed out. ');
	expect(sentencePrefix('  ')).toBe('');
});
