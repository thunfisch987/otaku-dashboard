import { expect, test } from 'vitest';
import {
	getAuthAllowedHosts,
	isDevSiteUrl,
	isDevToolsEnabled,
	isProductionSiteUrl,
} from './env';

const ISOLATED_ENV_KEYS = [
	'CONVEX_SITE_URL',
	'ENABLE_DEV_AUTH_ORIGINS',
	'ENABLE_DEV_TOOLS',
	'NUXT_PUBLIC_SITE_URL',
	'SITE_URL',
	'AUTH_ALLOWED_HOSTS',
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
