import { expect, test } from 'vitest';
import {
	DEFAULT_DEV_LOGIN_NEXT,
	isDevLoginRouteEnabled,
	isProductionDevLoginSite,
	readDevLoginCredentials,
	safeDevLoginNextPath,
} from './utils/devLogin';

test('safeDevLoginNextPath only allows same-origin paths', () => {
	expect(safeDevLoginNextPath('/dash/dashboard')).toBe('/dash/dashboard');
	expect(safeDevLoginNextPath('/preorder/abc?next=/x')).toBe(
		'/preorder/abc?next=/x',
	);
	expect(safeDevLoginNextPath(['/dash/inventory'])).toBe('/dash/inventory');
	expect(safeDevLoginNextPath(['/dash/inventory', '/dash/forms'])).toBe(
		'/dash/inventory',
	);

	for (const unsafe of [
		undefined,
		null,
		42,
		['//evil.example', '/dash/forms'],
		'',
		'https://evil.example/dash',
		'//evil.example/dash',
		'/\\evil.example',
		'/dash\\inventory',
		'/dash\t/dashboard',
		'/dash\n/dashboard',
		'/dash\u007f/dashboard',
		'/dev/login',
		'/dev/login?next=/dash/forms',
	]) {
		expect(safeDevLoginNextPath(unsafe)).toBe(DEFAULT_DEV_LOGIN_NEXT);
	}
});

test('isProductionDevLoginSite matches only the production domain', () => {
	expect(isProductionDevLoginSite(undefined)).toBe(false);
	expect(isProductionDevLoginSite('http://localhost:3001')).toBe(false);
	expect(isProductionDevLoginSite('https://notlilbitgay.de')).toBe(false);
	expect(isProductionDevLoginSite('https://lilbitgay.de.evil.example')).toBe(
		false,
	);
	expect(isProductionDevLoginSite('not a url')).toBe(false);
	expect(isProductionDevLoginSite('https://lilbitgay.de')).toBe(true);
	expect(isProductionDevLoginSite('https://www.lilbitgay.de')).toBe(true);
	expect(isProductionDevLoginSite('https://EVENT.LILBITGAY.DE')).toBe(true);
});

test('isDevLoginRouteEnabled requires dev mode, explicit opt-in, and an explicit non-production site', () => {
	const base = {
		isDev: true,
		enableDevTools: 'true',
		siteUrl: 'http://localhost:3001',
	};
	expect(isDevLoginRouteEnabled(base)).toBe(true);
	expect(isDevLoginRouteEnabled({ ...base, siteUrl: undefined })).toBe(false);
	expect(isDevLoginRouteEnabled({ ...base, siteUrl: '' })).toBe(false);

	expect(isDevLoginRouteEnabled({ ...base, isDev: false })).toBe(false);
	for (const enableDevTools of [
		undefined,
		'',
		'false',
		'1',
		'TRUE',
		' true ',
	]) {
		expect(isDevLoginRouteEnabled({ ...base, enableDevTools })).toBe(false);
	}
	expect(
		isDevLoginRouteEnabled({
			...base,
			siteUrl: 'https://lilbitgay.de',
		}),
	).toBe(false);
	expect(
		isDevLoginRouteEnabled({
			...base,
			siteUrl: 'https://preview.lilbitgay.de',
		}),
	).toBe(false);
	expect(
		isDevLoginRouteEnabled({
			...base,
			siteUrl: 'https://preview.example.test',
		}),
	).toBe(false);
});

test('readDevLoginCredentials rejects missing values and trims the email', () => {
	expect(readDevLoginCredentials({})).toBeNull();
	expect(
		readDevLoginCredentials({
			DEV_AUTH_EMAIL: '   ',
			DEV_AUTH_PASSWORD: 'password-1234',
		}),
	).toBeNull();
	expect(
		readDevLoginCredentials({
			DEV_AUTH_EMAIL: 'dev@example.test',
			DEV_AUTH_PASSWORD: '',
		}),
	).toBeNull();
	expect(
		readDevLoginCredentials({
			DEV_AUTH_EMAIL: '  dev@example.test  ',
			DEV_AUTH_PASSWORD: ' password with spaces ',
		}),
	).toEqual({
		email: 'dev@example.test',
		password: ' password with spaces ',
	});
});
