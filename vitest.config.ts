import { defineConfig } from 'vitest/config';

// Runtime-fidelity check for Convex functions (`bun run test:edge`). The fast
// default is `bun run test`. Nuxt/Vue tests (`*.nuxt.test.ts`) use the Nuxt
// environment config in `vitest.nuxt.config.ts` (`bun run test:nuxt`); they
// need Nuxt's Vite transforms and cannot run in this edge-runtime environment.
export default defineConfig({
	test: {
		environment: 'edge-runtime',
		include: ['convex/**/*.test.ts'],
		server: {
			deps: {
				inline: ['convex-test'],
			},
		},
	},
});
