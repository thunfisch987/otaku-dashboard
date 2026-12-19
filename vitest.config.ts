import { defineConfig } from 'vitest/config';

// Runtime-fidelity check for Convex functions (`bun run test:edge`). The fast
// default is `bun run test`. Nuxt/Vue tests need their own Vitest config/project
// once they exist; they cannot run in this edge-runtime environment.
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
