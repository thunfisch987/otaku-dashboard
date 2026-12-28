import { afterEach, beforeEach, expect, test } from 'vitest';
import {
	getAuthAllowedHosts,
	getDevAuthEmail,
	getDevAuthEmailOrNull,
	getDevAuthPassword,
	getPlaygroundSiteUrl,
	isDevToolsEnabled,
	isGoogleAuthEnabled,
	isProductionSiteUrl,
} from './env';

const ENV_KEYS = [
	'ENABLE_DEV_TOOLS',
	'DEV_AUTH_EMAIL',
	'DEV_AUTH_PASSWORD',
	'ENABLE_DEV_AUTH_ORIGINS',
	'AUTH_ALLOWED_HOSTS',
	'ENABLE_GOOGLE_AUTH',
	'GOOGLE_CLIENT_ID',
	'GOOGLE_CLIENT_SECRET',
	'NUXT_PUBLIC_SITE_URL',
	'SITE_URL',
	'CONVEX_SITE_URL',
	'NODE_ENV',
] as const;

let previousEnv: Map<string, string | undefined>;

beforeEach(() => {
	previousEnv = new Map(ENV_KEYS.map((key) => [key, process.env[key]]));
	for (const key of ENV_KEYS) delete process.env[key];
});

afterEach(() => {
	for (const [key, value] of previousEnv) {
		if (value === undefined) delete process.env[key];
		else process.env[key] = value;
	}
});

test('getPlaygroundSiteUrl prefers explicit public, then backend, then environment defaults', () => {
	expect(getPlaygroundSiteUrl()).toBe('http://localhost:3001');

	process.env.NODE_ENV = 'production';
	expect(getPlaygroundSiteUrl()).toBe('https://www.lilbitgay.de');

	process.env.SITE_URL = 'https://event.example.test';
	expect(getPlaygroundSiteUrl()).toBe('https://event.example.test');

	process.env.NUXT_PUBLIC_SITE_URL = 'https://public.example.test';
	expect(getPlaygroundSiteUrl()).toBe('https://public.example.test');
});

test('isProductionSiteUrl matches the production apex and subdomains', () => {
	expect(isProductionSiteUrl()).toBe(false);

	for (const url of [
		'https://lilbitgay.de',
		'https://www.lilbitgay.de',
		'https://preview.event.lilbitgay.de',
		'https://WWW.LILBITGAY.DE',
	]) {
		process.env.SITE_URL = url;
		expect(isProductionSiteUrl()).toBe(true);
	}

	for (const url of [
		'http://localhost:3001',
		'https://notlilbitgay.de',
		'https://lilbitgay.de.example.test',
		'https://example.test/lilbitgay.de',
	]) {
		process.env.SITE_URL = url;
		expect(isProductionSiteUrl()).toBe(false);
	}
});

test('isDevToolsEnabled requires explicit opt-in and an explicit non-production URL', () => {
	expect(isDevToolsEnabled()).toBe(false);

	process.env.ENABLE_DEV_TOOLS = 'true';
	expect(isDevToolsEnabled()).toBe(false);

	process.env.SITE_URL = 'http://localhost:3001';
	expect(isDevToolsEnabled()).toBe(true);

	process.env.ENABLE_DEV_TOOLS = 'false';
	expect(isDevToolsEnabled()).toBe(false);
	process.env.ENABLE_DEV_TOOLS = 'TRUE';
	expect(isDevToolsEnabled()).toBe(false);

	for (const url of [
		'https://lilbitgay.de',
		'https://www.lilbitgay.de',
		'https://staging.lilbitgay.de',
	]) {
		process.env.SITE_URL = url;
		process.env.ENABLE_DEV_TOOLS = 'true';
		expect(isDevToolsEnabled()).toBe(false);
	}
});

test('getAuthAllowedHosts includes app and Convex hosts and only adds dev origins when enabled', () => {
	process.env.NUXT_PUBLIC_SITE_URL = 'https://app.example.test';
	process.env.CONVEX_SITE_URL = 'https://convex.example.test';
	expect(getAuthAllowedHosts()).toEqual([
		'app.example.test',
		'convex.example.test',
	]);

	// Duplicate hosts collapse and trailing whitespace is ignored.
	process.env.ENABLE_DEV_AUTH_ORIGINS = 'true';
	process.env.AUTH_ALLOWED_HOSTS =
		' lan.example.test , , app.example.test, lan.example.test ';
	expect(getAuthAllowedHosts()).toEqual([
		'app.example.test',
		'convex.example.test',
		'localhost:3000',
		'localhost:3001',
		'127.0.0.1:3000',
		'127.0.0.1:3001',
		'lan.example.test',
	]);

	process.env.ENABLE_DEV_AUTH_ORIGINS = 'false';
	expect(getAuthAllowedHosts()).toEqual([
		'app.example.test',
		'convex.example.test',
	]);
});

test('dev auth credentials validate presence, length, and normalization', () => {
	expect(getDevAuthEmailOrNull()).toBeNull();
	expect(() => getDevAuthEmail()).toThrow('DEV_AUTH_EMAIL is not set');

	process.env.DEV_AUTH_EMAIL = '  Dev.Operator@Example.Test ';
	expect(getDevAuthEmailOrNull()).toBe('dev.operator@example.test');
	expect(getDevAuthEmail()).toBe('dev.operator@example.test');

	process.env.DEV_AUTH_EMAIL = '   ';
	expect(getDevAuthEmailOrNull()).toBeNull();

	expect(() => getDevAuthPassword()).toThrow(
		'DEV_AUTH_PASSWORD must be set to at least 12 characters',
	);
	process.env.DEV_AUTH_PASSWORD = 'short-pass1';
	expect(() => getDevAuthPassword()).toThrow(
		'DEV_AUTH_PASSWORD must be set to at least 12 characters',
	);
	process.env.DEV_AUTH_PASSWORD = 'twelve-chars';
	expect(getDevAuthPassword()).toBe('twelve-chars');
});

test('isGoogleAuthEnabled honors explicit opt-out and credential fallback', () => {
	expect(isGoogleAuthEnabled()).toBe(false);

	process.env.GOOGLE_CLIENT_ID = 'client-id';
	expect(isGoogleAuthEnabled()).toBe(false);
	process.env.GOOGLE_CLIENT_SECRET = 'client-secret';
	expect(isGoogleAuthEnabled()).toBe(true);

	for (const value of ['0', 'false', 'FALSE', 'no', 'off']) {
		process.env.ENABLE_GOOGLE_AUTH = value;
		expect(isGoogleAuthEnabled()).toBe(false);
	}
	process.env.ENABLE_GOOGLE_AUTH = 'true';
	expect(isGoogleAuthEnabled()).toBe(true);
	process.env.ENABLE_GOOGLE_AUTH = '';
	expect(isGoogleAuthEnabled()).toBe(true);
});
