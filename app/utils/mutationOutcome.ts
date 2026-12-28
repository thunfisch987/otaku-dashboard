// Convex distinguishes a server-side rejection (the transaction rolled back;
// nothing was written) from a transport failure whose outcome is unknown. The
// browser client throws an Error whose message contains the server error for
// rejections; anything else cannot be attributed to the server.
export type MutationOutcome =
	| { kind: 'rejected'; message: string }
	| { kind: 'unconfirmed'; message: string };

// Formats a detail message as a sentence prefix for inline guidance copy.
export function sentencePrefix(text: string): string {
	const trimmed = text.trim().replace(/[.!?]+$/, '');
	return trimmed ? `${trimmed}. ` : '';
}

export function describeMutationOutcome(error: unknown): MutationOutcome {
	const message = error instanceof Error ? error.message : String(error);
	const uncaught = /Uncaught Error: ([^\n]+)/.exec(message);
	const convexDetail =
		/\[CONVEX [^\]]*\]\s*(?:\[Request ID:[^\]]*\]\s*)?Server Error\s*([^\n]*)/.exec(
			message,
		);
	const reason = (uncaught?.[1] ?? convexDetail?.[1])?.trim();
	if (reason || message.includes('[CONVEX ')) {
		return {
			kind: 'rejected',
			message: reason || 'The server rejected the request.',
		};
	}
	return { kind: 'unconfirmed', message };
}
