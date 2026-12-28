// Convex-runtime compatible env helpers (no node:process import)
const DEFAULT_DEV_SITE_URL = 'http://localhost:3001';
const DEFAULT_SITE_URL = 'https://www.lilbitgay.de';
const PRODUCTION_HOST_SUFFIX = 'lilbitgay.de';
const DISABLED_VALUES = new Set(['0', 'false', 'no', 'off']);
const DEV_HOSTNAMES = new Set(['localhost', '127.0.0.1', '::1', '[::1]']);
const LOCAL_AUTH_HOSTS = [
	'localhost:3000',
	'localhost:3001',
	'127.0.0.1:3000',
	'127.0.0.1:3001',
];

function getConfiguredSiteUrl(): string | undefined {
	const raw = process.env.NUXT_PUBLIC_SITE_URL || process.env.SITE_URL;
	const trimmed = raw?.trim();
	return trimmed || undefined;
}

function parseConfiguredSiteUrl(): URL | undefined {
	const siteUrl = getConfiguredSiteUrl();
	if (!siteUrl) return undefined;
	try {
		const url = new URL(siteUrl);
		return url.protocol === 'http:' || url.protocol === 'https:'
			? url
			: undefined;
	} catch {
		return undefined;
	}
}

function isLoopbackHostname(hostname: string): boolean {
	return DEV_HOSTNAMES.has(hostname.toLowerCase());
}

export function getPlaygroundSiteUrl(): string {
	// Runtime fallback only: dev-tool gates require an explicit configured URL.
	return (
		getConfiguredSiteUrl() ??
		(process.env.NODE_ENV === 'development'
			? DEFAULT_DEV_SITE_URL
			: DEFAULT_SITE_URL)
	);
}

export function getAuthAllowedHosts(): string[] {
	const siteHost = new URL(getPlaygroundSiteUrl()).host;
	const convexSiteHost = process.env.CONVEX_SITE_URL
		? new URL(process.env.CONVEX_SITE_URL).host
		: undefined;
	const deploymentHosts = convexSiteHost ? [convexSiteHost] : [];
	const appHosts = [siteHost, ...deploymentHosts];

	if (
		process.env.ENABLE_DEV_AUTH_ORIGINS !== 'true' ||
		isProductionSiteUrl()
	) {
		return [...new Set(appHosts)];
	}

	const extraHosts = (process.env.AUTH_ALLOWED_HOSTS ?? '')
		.split(',')
		.map((host) => host.trim())
		.filter(Boolean);

	return [...new Set([...appHosts, ...LOCAL_AUTH_HOSTS, ...extraHosts])];
}

/**
 * True when the configured site URL points at the production domain, or is
 * missing/malformed (fail closed). Dev-only features check this so a stray env
 * var on a production deployment cannot open them up.
 */
export function isProductionSiteUrl(): boolean {
	const url = parseConfiguredSiteUrl();
	if (!url) return true;
	const host = url.hostname.toLowerCase().replace(/\.$/, '');
	// Match the apex and every subdomain, so a mis-set SITE_URL (e.g. the
	// apex or a preview host under the same domain) still fails closed.
	return (
		host === PRODUCTION_HOST_SUFFIX ||
		host.endsWith(`.${PRODUCTION_HOST_SUFFIX}`)
	);
}

/**
 * True only when the configured site URL is an explicit loopback dev host.
 * Missing, production, preview, or arbitrary deployed URLs all fail closed.
 */
export function isDevSiteUrl(): boolean {
	const url = parseConfiguredSiteUrl();
	return Boolean(url && isLoopbackHostname(url.hostname));
}

/**
 * Dev-only tooling (email/password login for a seeded operator, demo seed
 * commands). Requires an explicit opt-in and a loopback dev site URL.
 */
export function isDevToolsEnabled(): boolean {
	return process.env.ENABLE_DEV_TOOLS === 'true' && isDevSiteUrl();
}

export function getDevAuthEmail(): string {
	const email = getDevAuthEmailOrNull();
	if (!email) {
		throw new Error(
			'DEV_AUTH_EMAIL is not set on this Convex deployment. Set it with ' +
				'`bunx convex env set DEV_AUTH_EMAIL` (see AGENTS.md, ' +
				'"Verifying signed-in web surfaces in dev").',
		);
	}
	return email;
}

/** Non-throwing variant for config hooks that must not fail module load. */
export function getDevAuthEmailOrNull(): string | null {
	const email = process.env.DEV_AUTH_EMAIL?.trim().toLowerCase();
	return email || null;
}

export function getDevAuthPassword(): string {
	const password = process.env.DEV_AUTH_PASSWORD;
	if (!password || password.length < 12) {
		throw new Error(
			'DEV_AUTH_PASSWORD must be set to at least 12 characters on this ' +
				'Convex deployment. Set it with ' +
				'`bunx convex env set DEV_AUTH_PASSWORD` (see AGENTS.md, ' +
				'"Verifying signed-in web surfaces in dev").',
		);
	}
	return password;
}

export function isGoogleAuthEnabled(): boolean {
	const explicit = process.env.ENABLE_GOOGLE_AUTH;
	if (explicit != null && explicit !== '') {
		return !DISABLED_VALUES.has(explicit.toLowerCase());
	}

	return Boolean(
		process.env.GOOGLE_CLIENT_ID && process.env.GOOGLE_CLIENT_SECRET,
	);
}
