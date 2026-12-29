import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';

const read = (path: string) =>
	readFileSync(new URL(path, import.meta.url), 'utf8');

test('nuxt-convex patch targets the installed version and is applied', () => {
	const pkg = JSON.parse(read('../package.json')) as {
		patchedDependencies?: Record<string, string>;
	};
	const installed = JSON.parse(
		read('../node_modules/nuxt-convex/package.json'),
	) as { version: string };
	const key = `nuxt-convex@${installed.version}`;
	expect(pkg.patchedDependencies?.[key]).toBe(`patches/${key}.patch`);
	expect(read('../.nuxtrc')).toContain(
		`setups.nuxt-convex="${installed.version}"`,
	);

	const proxy = read(
		'../node_modules/nuxt-convex/dist/runtime/server/routes/auth-proxy.js',
	);
	expect(proxy).toContain('firstForwardedHeader("x-forwarded-proto")');
});
