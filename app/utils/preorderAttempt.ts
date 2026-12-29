import { createRequestId } from './requestId';

export interface PreorderSubmissionAttempt {
	signature: string;
	token: string;
}

const PREORDER_ATTEMPT_STORAGE_PREFIX = 'otaku-preorder-attempt:';
const MIN_SUBMISSION_TOKEN_LENGTH = 16;
const MAX_SUBMISSION_TOKEN_LENGTH = 120;

export function preorderAttemptStorageKey(slug: string): string {
	return `${PREORDER_ATTEMPT_STORAGE_PREFIX}${slug}`;
}

function getSessionStorage(): Storage | null {
	if (typeof window === 'undefined') return null;
	try {
		return window.sessionStorage;
	} catch {
		return null;
	}
}

export function parseStoredPreorderAttempt(
	raw: string | null,
): PreorderSubmissionAttempt | null {
	if (!raw) return null;
	try {
		const parsed: unknown = JSON.parse(raw);
		if (typeof parsed !== 'object' || parsed === null) return null;
		const { signature, token } = parsed as Record<string, unknown>;
		if (
			typeof signature !== 'string' ||
			signature.length === 0 ||
			typeof token !== 'string'
		) {
			return null;
		}
		const trimmedToken = token.trim();
		if (
			trimmedToken.length < MIN_SUBMISSION_TOKEN_LENGTH ||
			trimmedToken.length > MAX_SUBMISSION_TOKEN_LENGTH
		) {
			return null;
		}
		return { signature, token: trimmedToken };
	} catch {
		return null;
	}
}

export function readStoredPreorderAttempt(
	slug: string,
): PreorderSubmissionAttempt | null {
	const storage = getSessionStorage();
	if (!storage) return null;
	try {
		return parseStoredPreorderAttempt(
			storage.getItem(preorderAttemptStorageKey(slug)),
		);
	} catch {
		return null;
	}
}

export function writeStoredPreorderAttempt(
	slug: string,
	attempt: PreorderSubmissionAttempt,
): boolean {
	const storage = getSessionStorage();
	if (!storage) return false;
	try {
		storage.setItem(
			preorderAttemptStorageKey(slug),
			JSON.stringify(attempt),
		);
		return true;
	} catch {
		return false;
	}
}

export function clearStoredPreorderAttempt(slug: string): void {
	const storage = getSessionStorage();
	if (!storage) return;
	try {
		storage.removeItem(preorderAttemptStorageKey(slug));
	} catch {
		// Nothing depends on removal succeeding.
	}
}

/**
 * Reuse the attempt token for an unchanged order so a retry after a failed or
 * interrupted submission is idempotent; a changed order gets a fresh token.
 */
export function resolveSubmissionAttempt(
	existing: PreorderSubmissionAttempt | null,
	signature: string,
	generateToken: () => string = createRequestId,
): PreorderSubmissionAttempt {
	if (existing?.signature === signature) return existing;
	return { signature, token: generateToken() };
}
