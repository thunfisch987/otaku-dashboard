import { expect, test } from 'vitest';
import {
	getAuthAllowedHosts,
	getDevAuthEmail,
	getDevAuthEmailOrNull,
	getDevAuthPassword,
	getPlaygroundSiteUrl,
	isDevSiteUrl,
	isDevToolsEnabled,
	isGoogleAuthEnabled,
	isProductionSiteUrl,
} from './env';

const ISOLATED_ENV_KEYS = [
	'AUTH_ALLOWED_HOSTS',
	'CONVEX_SITE_URL',
	'DEV_AUTH_EMAIL',
	'DEV_AUTH_PASSWORD',
	'ENABLE_DEV_AUTH_ORIGINS',
	'ENABLE_DEV_TOOLS',
	'ENABLE_GOOGLE_AUTH',
	'GOOGLE_CLIENT_ID',
	'GOOGLE_CLIENT_SECRET',
	'NUXT_PUBLIC_SITE_URL',
	'SITE_URL',
] as const;

type EnvKey = (typeof ISOLATED_ENV_KEYS)[number] | 'NODE_ENV';

function withEnv(
	overrides: Partial<Record<EnvKey, string | undefined>>,
	run: () => void,
) {
	const overriddenKeys = Object.keys(overrides) as EnvKey[];
	const keys = new Set<EnvKey>([...ISOLATED_ENV_KEYS, ...overriddenKeys]);
	const previous = new Map<EnvKey, string | undefined>();
	for (const key of keys) previous.set(key, process.env[key]);
	for (const key of ISOLATED_ENV_KEYS) delete process.env[key];
	for (const [key, value] of Object.entries(overrides)) {
		if (value === undefined) delete process.env[key];
		else process.env[key] = value;
	}
	try {
		run();
	} finally {
		for (const key of keys) {
			const value = previous.get(key);
			if (value === undefined) delete process.env[key];
			else process.env[key] = value;
		}
	}
}

test('dev tools require an explicit loopback site URL', () => {
	for (const siteUrl of [
		'http://localhost:3001',
		'http://127.0.0.1:3001',
		'http://[::1]:3001',
	]) {
		withEnv({ ENABLE_DEV_TOOLS: 'true', SITE_URL: siteUrl }, () => {
			expect(isDevSiteUrl()).toBe(true);
			expect(isDevToolsEnabled()).toBe(true);
		});
	}

	for (const siteUrl of [
		'https://www.lilbitgay.de',
		'https://otaku-dashboard-git-review.vercel.app',
	]) {
		withEnv({ ENABLE_DEV_TOOLS: 'true', SITE_URL: siteUrl }, () => {
			expect(isDevSiteUrl()).toBe(false);
			expect(isDevToolsEnabled()).toBe(false);
		});
	}

	withEnv({ ENABLE_DEV_TOOLS: 'true' }, () => {
		expect(isDevSiteUrl()).toBe(false);
		expect(isDevToolsEnabled()).toBe(false);
	});

	withEnv(
		{
			ENABLE_DEV_TOOLS: 'true',
			NUXT_PUBLIC_SITE_URL: 'https://preview.example.test',
			SITE_URL: 'http://localhost:3001',
		},
		() => {
			expect(isDevToolsEnabled()).toBe(false);
		},
	);

	withEnv(
		{
			ENABLE_DEV_TOOLS: undefined,
			SITE_URL: 'http://localhost:3001',
		},
		() => {
			expect(isDevToolsEnabled()).toBe(false);
		},
	);
});

test('production site URL checks fail closed for unset or malformed URLs', () => {
	withEnv({ NODE_ENV: 'production' }, () => {
		expect(isProductionSiteUrl()).toBe(true);
		expect(isDevSiteUrl()).toBe(false);
	});

	withEnv({ SITE_URL: 'not-a-url' }, () => {
		expect(isProductionSiteUrl()).toBe(true);
		expect(isDevSiteUrl()).toBe(false);
	});

	for (const siteUrl of [
		'https://lilbitgay.de',
		'https://www.lilbitgay.de',
		'https://preview.lilbitgay.de',
	]) {
		withEnv({ SITE_URL: siteUrl }, () => {
			expect(isProductionSiteUrl()).toBe(true);
			expect(isDevSiteUrl()).toBe(false);
		});
	}

	for (const siteUrl of [
		'https://notlilbitgay.de',
		'https://preview.example.test',
		'http://localhost:3001',
	]) {
		withEnv({ SITE_URL: siteUrl }, () => {
			expect(isProductionSiteUrl()).toBe(false);
		});
	}
});

test('getPlaygroundSiteUrl prefers explicit public, then backend, then environment defaults', () => {
	withEnv({}, () => {
		expect(getPlaygroundSiteUrl()).toBe('https://www.lilbitgay.de');
	});

	withEnv({ NODE_ENV: 'development' }, () => {
		expect(getPlaygroundSiteUrl()).toBe('http://localhost:3001');
	});

	withEnv({ NODE_ENV: 'production' }, () => {
		expect(getPlaygroundSiteUrl()).toBe('https://www.lilbitgay.de');
	});

	withEnv({ SITE_URL: 'https://event.example.test' }, () => {
		expect(getPlaygroundSiteUrl()).toBe('https://event.example.test');
	});

	withEnv(
		{
			NUXT_PUBLIC_SITE_URL: 'https://public.example.test',
			SITE_URL: 'https://event.example.test',
		},
		() => {
			expect(getPlaygroundSiteUrl()).toBe('https://public.example.test');
		},
	);
});

test('dev auth origins cannot add localhost hosts in production', () => {
	withEnv(
		{
			NODE_ENV: 'production',
			ENABLE_DEV_AUTH_ORIGINS: 'true',
			AUTH_ALLOWED_HOSTS: 'extra.example.test',
			CONVEX_SITE_URL: 'https://dev-project.convex.site',
			SITE_URL: 'https://www.lilbitgay.de',
		},
		() => {
			const hosts = getAuthAllowedHosts();
			expect(hosts).toEqual([
				'www.lilbitgay.de',
				'dev-project.convex.site',
			]);
		},
	);

	withEnv(
		{
			NODE_ENV: 'production',
			ENABLE_DEV_AUTH_ORIGINS: 'true',
			AUTH_ALLOWED_HOSTS: 'extra.example.test',
			CONVEX_SITE_URL: 'https://dev-project.convex.site',
		},
		() => {
			const hosts = getAuthAllowedHosts();
			expect(hosts).toEqual([
				'www.lilbitgay.de',
				'dev-project.convex.site',
			]);
		},
	);

	withEnv(
		{
			ENABLE_DEV_AUTH_ORIGINS: 'true',
			AUTH_ALLOWED_HOSTS: 'extra.example.test',
			CONVEX_SITE_URL: 'https://dev-project.convex.site',
			SITE_URL: 'http://localhost:3001',
		},
		() => {
			const hosts = getAuthAllowedHosts();
			expect(hosts).toContain('localhost:3001');
			expect(hosts).toContain('localhost:3000');
			expect(hosts).toContain('127.0.0.1:3001');
			expect(hosts).toContain('extra.example.test');
		},
	);
});

test('getAuthAllowedHosts includes app and Convex hosts and only adds dev origins when enabled', () => {
	withEnv(
		{
			NUXT_PUBLIC_SITE_URL: 'https://app.example.test',
			CONVEX_SITE_URL: 'https://convex.example.test',
		},
		() => {
			expect(getAuthAllowedHosts()).toEqual([
				'app.example.test',
				'convex.example.test',
			]);
		},
	);

	withEnv(
		{
			NUXT_PUBLIC_SITE_URL: 'https://app.example.test',
			CONVEX_SITE_URL: 'https://convex.example.test',
			ENABLE_DEV_AUTH_ORIGINS: 'true',
			AUTH_ALLOWED_HOSTS:
				' lan.example.test , , app.example.test, lan.example.test ',
		},
		() => {
			expect(getAuthAllowedHosts()).toEqual([
				'app.example.test',
				'convex.example.test',
				'localhost:3000',
				'localhost:3001',
				'127.0.0.1:3000',
				'127.0.0.1:3001',
				'lan.example.test',
			]);
		},
	);

	withEnv(
		{
			NUXT_PUBLIC_SITE_URL: 'https://app.example.test',
			CONVEX_SITE_URL: 'https://convex.example.test',
			ENABLE_DEV_AUTH_ORIGINS: 'false',
		},
		() => {
			expect(getAuthAllowedHosts()).toEqual([
				'app.example.test',
				'convex.example.test',
			]);
		},
	);
});

test('dev auth credentials validate presence, length, and normalization', () => {
	withEnv({}, () => {
		expect(getDevAuthEmailOrNull()).toBeNull();
		expect(() => getDevAuthEmail()).toThrow('DEV_AUTH_EMAIL is not set');
	});

	withEnv({ DEV_AUTH_EMAIL: '  Dev.Operator@Example.Test ' }, () => {
		expect(getDevAuthEmailOrNull()).toBe('dev.operator@example.test');
		expect(getDevAuthEmail()).toBe('dev.operator@example.test');
	});

	withEnv({ DEV_AUTH_EMAIL: '   ' }, () => {
		expect(getDevAuthEmailOrNull()).toBeNull();
	});

	withEnv({}, () => {
		expect(() => getDevAuthPassword()).toThrow(
			'DEV_AUTH_PASSWORD must be set to at least 12 characters',
		);
	});
	withEnv({ DEV_AUTH_PASSWORD: 'short-pass1' }, () => {
		expect(() => getDevAuthPassword()).toThrow(
			'DEV_AUTH_PASSWORD must be set to at least 12 characters',
		);
	});
	withEnv({ DEV_AUTH_PASSWORD: 'twelve-chars' }, () => {
		expect(getDevAuthPassword()).toBe('twelve-chars');
	});
});

test('isGoogleAuthEnabled honors explicit opt-out and credential fallback', () => {
	withEnv({}, () => {
		expect(isGoogleAuthEnabled()).toBe(false);
	});
	withEnv({ GOOGLE_CLIENT_ID: 'client-id' }, () => {
		expect(isGoogleAuthEnabled()).toBe(false);
	});
	withEnv(
		{
			GOOGLE_CLIENT_ID: 'client-id',
			GOOGLE_CLIENT_SECRET: 'client-secret',
		},
		() => {
			expect(isGoogleAuthEnabled()).toBe(true);
		},
	);
	for (const value of ['0', 'false', 'FALSE', 'no', 'off']) {
		withEnv(
			{
				GOOGLE_CLIENT_ID: 'client-id',
				GOOGLE_CLIENT_SECRET: 'client-secret',
				ENABLE_GOOGLE_AUTH: value,
			},
			() => {
				expect(isGoogleAuthEnabled()).toBe(false);
			},
		);
	}
	withEnv(
		{
			GOOGLE_CLIENT_ID: 'client-id',
			GOOGLE_CLIENT_SECRET: 'client-secret',
			ENABLE_GOOGLE_AUTH: 'true',
		},
		() => {
			expect(isGoogleAuthEnabled()).toBe(true);
		},
	);
	withEnv(
		{
			GOOGLE_CLIENT_ID: 'client-id',
			GOOGLE_CLIENT_SECRET: 'client-secret',
			ENABLE_GOOGLE_AUTH: '',
		},
		() => {
			expect(isGoogleAuthEnabled()).toBe(true);
		},
	);
});
