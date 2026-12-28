/**
 * Pure guards for the dev-only `/dev/login` route.
 *
 * Kept out of the Nitro handler so the production and opt-in checks can be
 * tested without a running Nuxt server.
 */
export const DEFAULT_DEV_LOGIN_NEXT = '/dash/dashboard';
const PRODUCTION_HOST_SUFFIX = 'lilbitgay.de';

export function safeDevLoginNextPath(value: unknown): string {
	const raw = Array.isArray(value) ? value[0] : value;
	if (typeof raw !== 'string') return DEFAULT_DEV_LOGIN_NEXT;
	// Only same-origin paths. Reject absolute/protocol-relative URLs and
	// backslashes, which browsers normalize to "/" in a Location header.
	// Control characters such as tabs are stripped while browsers parse a
	// URL, so "/<TAB>/host" would resolve to the external "//host".
	if (!raw.startsWith('/') || raw.startsWith('//') || raw.includes('\\')) {
		return DEFAULT_DEV_LOGIN_NEXT;
	}
	if ([...raw].some((char) => isControlCharacter(char))) {
		return DEFAULT_DEV_LOGIN_NEXT;
	}
	if (raw.split('?')[0] === '/dev/login') return DEFAULT_DEV_LOGIN_NEXT;
	return raw;
}

function isControlCharacter(char: string): boolean {
	const code = char.charCodeAt(0);
	return code <= 0x1f || code === 0x7f;
}

export function isProductionDevLoginSite(siteUrl: string | undefined): boolean {
	if (!siteUrl) return false;
	try {
		const host = new URL(siteUrl).hostname.toLowerCase();
		return (
			host === PRODUCTION_HOST_SUFFIX ||
			host.endsWith(`.${PRODUCTION_HOST_SUFFIX}`)
		);
	} catch {
		return false;
	}
}

const DEV_LOGIN_HOSTNAMES = new Set(['localhost', '127.0.0.1', '::1', '[::1]']);

function isLoopbackDevLoginSite(siteUrl: string): boolean {
	try {
		const url = new URL(siteUrl);
		if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
		return DEV_LOGIN_HOSTNAMES.has(url.hostname.toLowerCase());
	} catch {
		return false;
	}
}

export function isDevLoginRouteEnabled(options: {
	isDev: boolean;
	enableDevTools: string | undefined;
	siteUrl: string | undefined;
}): boolean {
	return (
		options.isDev &&
		options.enableDevTools === 'true' &&
		Boolean(options.siteUrl) &&
		!isProductionDevLoginSite(options.siteUrl) &&
		isLoopbackDevLoginSite(options.siteUrl ?? '')
	);
}

export function readDevLoginCredentials(env: {
	DEV_AUTH_EMAIL?: string;
	DEV_AUTH_PASSWORD?: string;
}): { email: string; password: string } | null {
	const email = env.DEV_AUTH_EMAIL?.trim();
	const password = env.DEV_AUTH_PASSWORD;
	if (!email || !password) return null;
	return { email, password };
}
