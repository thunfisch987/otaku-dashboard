import { expect, test } from 'bun:test';
import {
	describeMutationOutcome,
	sentencePrefix,
} from '../app/utils/mutationOutcome';

test('classifies a Convex server rejection with its reason', () => {
	const error = new Error(
		'[CONVEX M(products:create)] Server Error\nUncaught Error: Price must be non-negative\n    at handler (convex/products.ts:282:11)',
	);
	expect(describeMutationOutcome(error)).toEqual({
		kind: 'rejected',
		message: 'Price must be non-negative',
	});
});

test('treats a transport failure as unconfirmed', () => {
	expect(describeMutationOutcome(new Error('WebSocket closed'))).toEqual({
		kind: 'unconfirmed',
		message: 'WebSocket closed',
	});
});

test('formats detail text as a sentence prefix', () => {
	expect(sentencePrefix('WebSocket closed')).toBe('WebSocket closed. ');
	expect(sentencePrefix('Timed out.')).toBe('Timed out. ');
	expect(sentencePrefix('  ')).toBe('');
});
