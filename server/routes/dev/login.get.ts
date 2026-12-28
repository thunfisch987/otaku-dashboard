/**
 * Dev-only convenience login for automated browser checks.
 *
 * Only exists while running `nuxt dev` and only when ENABLE_DEV_TOOLS is set
 * for a non-production site URL. It signs in as the seeded operator account
 * through the normal same-origin /api/auth proxy, so the session cookie stays
 * first-party and nuxt-convex's cookie→JWT exchange keeps working exactly like
 * a human login.
 *
 * Helpers come from `nuxt/server` (Nitro v3 / h3 v2) rather than `h3`: the
 * upstream `Set-Cookie` headers are forwarded by returning a `Response`, which
 * keeps the Better Auth cookie attributes exactly as the proxy emitted them.
 *
 * Usage: http://localhost:3001/dev/login?next=/dash/dashboard
 */
import {
	createError,
	defineHandler,
	getQuery,
	getRequestURL,
} from 'nuxt/server';
import {
	isDevLoginRouteEnabled,
	readDevLoginCredentials,
	safeDevLoginNextPath,
} from '../../utils/devLogin';

export default defineHandler(async (event) => {
	const siteUrl = process.env.NUXT_PUBLIC_SITE_URL ?? process.env.SITE_URL;
	if (
		!isDevLoginRouteEnabled({
			isDev: import.meta.dev,
			enableDevTools: process.env.ENABLE_DEV_TOOLS,
			siteUrl,
		})
	) {
		throw createError({ status: 404, statusText: 'Not Found' });
	}

	const credentials = readDevLoginCredentials(process.env);
	if (!credentials) {
		throw createError({
			status: 500,
			statusText: 'Dev login is not configured',
			message:
				'Set DEV_AUTH_EMAIL and DEV_AUTH_PASSWORD in .env.local, then ' +
				'restart Nuxt. See AGENTS.md, "Verifying signed-in web surfaces in dev".',
		});
	}
	const { email, password } = credentials;

	const next = safeDevLoginNextPath(getQuery(event).next);
	// h3 v1 read `x-forwarded-proto` unconditionally; h3 v2 needs the opt-in.
	// `bun run dev:tail` forwards HTTPS from Tailscale to the plaintext dev
	// server, so without this the origin would claim `http://…:8443` and the
	// sign-in fetch below would fail.
	const origin = getRequestURL(event, { xForwardedProto: true }).origin;

	const response = await fetch(`${origin}/api/auth/sign-in/email`, {
		method: 'POST',
		headers: { 'content-type': 'application/json', origin },
		body: JSON.stringify({ email, password }),
	});

	if (!response.ok) {
		const data = (await response.json().catch(() => null)) as {
			message?: string;
		} | null;
		throw createError({
			status: 401,
			statusText: 'Dev login failed',
			message:
				data?.message ??
				'Check that the dev operator exists (bun run seed:dev) and that ' +
					'the password matches DEV_AUTH_PASSWORD.',
		});
	}

	const headers = new Headers({ location: next });
	for (const cookie of response.headers.getSetCookie()) {
		headers.append('set-cookie', cookie);
	}

	return new Response(null, { status: 302, headers });
});
