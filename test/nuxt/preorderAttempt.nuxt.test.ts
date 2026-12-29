import { beforeEach, expect, test, vi } from 'vitest';
import {
	clearStoredPreorderAttempt,
	parseStoredPreorderAttempt,
	preorderAttemptStorageKey,
	readStoredPreorderAttempt,
	resolveSubmissionAttempt,
	writeStoredPreorderAttempt,
} from '../../app/utils/preorderAttempt';

beforeEach(() => {
	window.sessionStorage.clear();
});

test('reuses the stored attempt token for an unchanged order after a reload', () => {
	const signature = JSON.stringify({
		firstName: 'Ana',
		lastName: 'Lopez',
		isHelper: false,
		items: [{ productId: 'product-1', quantity: 2 }],
	});
	let tokenCounter = 0;
	const generateToken = vi.fn(() => {
		tokenCounter += 1;
		return `submission-token-${String(tokenCounter).padStart(6, '0')}`;
	});

	const first = resolveSubmissionAttempt(null, signature, generateToken);
	expect(first).toEqual({
		signature,
		token: 'submission-token-000001',
	});
	expect(writeStoredPreorderAttempt('form-a', first)).toBe(true);

	// Simulate a reload: in-memory state is gone, only sessionStorage remains.
	const restored = readStoredPreorderAttempt('form-a');
	expect(restored).toEqual(first);

	const unchanged = resolveSubmissionAttempt(
		restored,
		signature,
		generateToken,
	);
	expect(unchanged).toEqual(first);
	expect(generateToken).toHaveBeenCalledTimes(1);

	const editedSignature = JSON.stringify({
		firstName: 'Ana',
		lastName: 'Lopez',
		isHelper: false,
		items: [{ productId: 'product-1', quantity: 3 }],
	});
	const edited = resolveSubmissionAttempt(
		restored,
		editedSignature,
		generateToken,
	);
	expect(edited).toEqual({
		signature: editedSignature,
		token: 'submission-token-000002',
	});
	expect(generateToken).toHaveBeenCalledTimes(2);

	clearStoredPreorderAttempt('form-a');
	expect(readStoredPreorderAttempt('form-a')).toBeNull();
});

test('keeps attempts per form slug and ignores invalid stored data', () => {
	const first = {
		signature: 'order-a',
		token: 'submission-token-aaaaaaaaaa',
	};
	const second = {
		signature: 'order-b',
		token: 'submission-token-bbbbbbbbbb',
	};
	expect(writeStoredPreorderAttempt('form-a', first)).toBe(true);
	expect(writeStoredPreorderAttempt('form-b', second)).toBe(true);
	expect(readStoredPreorderAttempt('form-a')).toEqual(first);
	expect(readStoredPreorderAttempt('form-b')).toEqual(second);

	window.sessionStorage.setItem(
		preorderAttemptStorageKey('form-b'),
		'{not json',
	);
	expect(readStoredPreorderAttempt('form-b')).toBeNull();
	expect(
		parseStoredPreorderAttempt(
			JSON.stringify({ signature: 'order', token: 'too-short' }),
		),
	).toBeNull();
});
