import { fileURLToPath } from 'node:url';
import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vitest/config';

const root = fileURLToPath(new URL('.', import.meta.url)).replace(/\/$/, '');
const app = fileURLToPath(new URL('./app', import.meta.url));

// Nuxt/Vue tests (`*.nuxt.test.ts`, `bun run test:nuxt`). Kept separate from
// the edge-runtime Convex config so each runner has the right environment.
// This project compiles Vue SFCs with Vite's Vue plugin in happy-dom; tests
// stub Nuxt composables/components they touch instead of booting a full app.
export default defineConfig({
	plugins: [vue()],
	resolve: {
		alias: [
			{ find: /^~~\/(.*)/, replacement: `${root}/$1` },
			{ find: /^@@\/(.*)/, replacement: `${root}/$1` },
			{ find: /^~\/(.*)/, replacement: `${app}/$1` },
			{ find: /^@\/(.*)/, replacement: `${app}/$1` },
			{ find: '~~', replacement: root },
			{ find: '@@', replacement: root },
			{ find: '~', replacement: app },
			{ find: '@', replacement: app },
			{
				find: /^#convex\/api$/,
				replacement: `${root}/convex/_generated/api`,
			},
		],
	},
	test: {
		environment: 'happy-dom',
		include: ['test/nuxt/**/*.nuxt.test.ts'],
	},
});
