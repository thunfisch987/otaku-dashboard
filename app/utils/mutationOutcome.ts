// Convex distinguishes a server-side rejection (the transaction rolled back;
// nothing was written) from a transport failure whose outcome is unknown. The
// browser client throws an Error whose message contains the server error for
// rejections; anything else cannot be attributed to the server.
export type MutationOutcome =
	| { kind: 'rejected'; message: string }
	| { kind: 'unconfirmed'; message: string };

const REJECTION_FALLBACK = 'The server rejected the request.';

// Formats a detail message as a sentence prefix for inline guidance copy.
export function sentencePrefix(text: string): string {
	const trimmed = text.trim().replace(/[.!?]+$/, '');
	return trimmed ? `${trimmed}. ` : '';
}

// Convex wraps server errors in function/request metadata and (on dev
// deployments) appends a server-side stack trace. Extract only the
// operator-facing reason, never "Server Error", "Called by client", or a stack
// frame.
function rejectionReason(message: string): string | undefined {
	const lines = message
		.split(/\r?\n/)
		.map((line) => line.trim())
		.filter(
			(line) =>
				line.length > 0 &&
				!/^at\s/.test(line) &&
				!/^Called by client$/i.test(line) &&
				!/\.(?:[cm]?[jt]sx?):\d+(?::\d+)?\b/i.test(line),
		);
	for (const line of lines) {
		for (const marker of [
			'Uncaught Error:',
			'Uncaught ConvexError:',
			'ArgumentValidationError:',
			'ConvexError:',
		]) {
			const index = line.indexOf(marker);
			if (index === -1) continue;
			const reason = stripMarkerPrefixes(
				line
					.slice(index + marker.length)
					.replace(/\[Request ID:[^\]]*\]/g, '')
					.trim(),
			);
			if (reason) return reason;
		}
	}
	for (const line of lines) {
		const metadataStripped = line
			.replace(/\[CONVEX [^\]]*\]/g, ' ')
			.replace(/\[Request ID:[^\]]*\]/g, ' ')
			.trim();
		const cleaned = stripMarkerPrefixes(
			metadataStripped.replace(/^Server Error:?\s*/i, '').trim(),
		);
		if (cleaned) return cleaned;
	}
	return undefined;
}

function stripMarkerPrefixes(text: string): string {
	let result = text.trim();
	for (let index = 0; index < 3; index += 1) {
		const next = result
			.replace(
				/^(?:Uncaught (?:Error|ConvexError)|ArgumentValidationError|ConvexError):?\s*/i,
				'',
			)
			.trim();
		if (next === result) break;
		result = next;
	}
	return result;
}

function isConvexRejection(message: string): boolean {
	// Client-generated action failures and fatal connection errors are not
	// server rejections: the call may still have taken effect server-side.
	if (
		message.includes('Connection lost while action was in flight') ||
		message.includes('[CONVEX FATAL ERROR]')
	) {
		return false;
	}
	return (
		/\[CONVEX [MQ]\([^)]*\)\]/.test(message) ||
		/\[Request ID:[^\]]*\]\s*Server Error\b/.test(message)
	);
}

export function describeMutationOutcome(error: unknown): MutationOutcome {
	const message = error instanceof Error ? error.message : String(error);
	if (!isConvexRejection(message)) {
		return { kind: 'unconfirmed', message };
	}
	const reason = errorDataReason(error) ?? rejectionReason(message);
	return {
		kind: 'rejected',
		message: reason ?? REJECTION_FALLBACK,
	};
}

// ConvexError carries user-facing error data separately from the stack trace,
// so use it even when the message has been redacted to "Server Error".
function errorDataReason(error: unknown): string | undefined {
	if (!error || typeof error !== 'object' || !('data' in error)) {
		return undefined;
	}
	const data = (error as { data?: unknown }).data;
	if (typeof data === 'string') return data.trim() || undefined;
	if (data && typeof data === 'object' && 'message' in data) {
		const message = (data as { message?: unknown }).message;
		if (typeof message === 'string') return message.trim() || undefined;
	}
	return undefined;
}

export type MutationFailure = {
	message: string;
	unconfirmed: boolean;
};

// Operator-facing copy for a failed mutation: a definitive server rejection
// shows its cleaned reason, while a transport failure is labelled unconfirmed
// instead of exposing the raw client error.
export function describeMutationFailure(
	error: unknown,
	unconfirmedMessage: string,
): MutationFailure {
	const outcome = describeMutationOutcome(error);
	return outcome.kind === 'rejected'
		? { message: outcome.message, unconfirmed: false }
		: { message: unconfirmedMessage, unconfirmed: true };
}

export type CheckoutErrorDescription = {
	title: string;
	message: string;
	definitive: boolean;
};

export function describeCheckoutError(
	error: unknown,
): CheckoutErrorDescription {
	const outcome = describeMutationOutcome(error);
	if (outcome.kind === 'rejected') {
		return {
			title: 'Checkout rejected — nothing was recorded',
			message: `${sentencePrefix(outcome.message)}The cart was not changed.`,
			definitive: true,
		};
	}
	// Anything else cannot be attributed to the server: do not claim either
	// outcome.
	return {
		title: 'Checkout unconfirmed — the sale may or may not be recorded',
		message:
			'The checkout result did not arrive. Do not change the cart: the retry token is kept until this checkout is confirmed or discarded, and completing checkout again with this same cart is safe — if the sale was already recorded, it is not duplicated. Check the sales records before discarding this attempt.',
		definitive: false,
	};
}

export type PreorderSubmitErrorDescription = {
	title: string;
	message: string;
	unconfirmed: boolean;
};

export function describePreorderSubmitError(
	error: unknown,
): PreorderSubmitErrorDescription {
	const outcome = describeMutationOutcome(error);
	if (outcome.kind === 'rejected') {
		return {
			title: 'Order could not be submitted',
			message: outcome.message,
			unconfirmed: false,
		};
	}
	return {
		title: 'Order submission unconfirmed',
		message:
			'The result of your order did not arrive. Check your connection and try submitting the same order again — repeating an unchanged order is safe and will not create a duplicate.',
		unconfirmed: true,
	};
}
