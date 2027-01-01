// https://nuxt.com/docs/api/configuration/nuxt-config
import {
	PRIMARY_COLOR_OPTIONS,
	THEME_OPTIONS,
} from './app/theme/catalog.generated.ts';

// Apply the persisted theme cookies before first paint on prerendered pages,
// where the server cannot know the visitor's theme and the default would flash.
const themeBootScript = `(() => {
	const root = document.documentElement;
	const cookies = document.cookie.split('; ');
	const read = (name) => {
		const prefix = name + '=';
		const entry = cookies.find((item) => item.startsWith(prefix));
		if (!entry) return null;
		const value = entry.slice(prefix.length);
		try {
			return decodeURIComponent(value);
		} catch {
			return value;
		}
	};
	const themes = ${JSON.stringify(THEME_OPTIONS.map((option) => option.id))};
	const theme = read('otaku-theme');
	if (theme && themes.includes(theme)) root.dataset.theme = theme;
	const primaries = ${JSON.stringify(PRIMARY_COLOR_OPTIONS.map((color) => color.id))};
	const primary = read('otaku-primary');
	if (primary && primaries.includes(primary)) root.dataset.primary = primary;
})();`;

export default defineNuxtConfig({
	modules: [
		'@nuxt/eslint',
		'@nuxt/image',
		'nuxt-typed-router',
		'@nuxt/ui',
		'nuxt-convex',
		'@vite-pwa/nuxt',
		'@nuxtjs/better-auth',
	],
	css: ['~/assets/css/main.css'],
	convex: {
		url: process.env.CONVEX_URL,
		// Upstream nuxt-convex's Better Auth integration: the auth server runs
		// inside Convex (@convex-dev/better-auth), and nuxt-convex registers
		// the built-in /api/auth/** proxy to it and exchanges session cookies
		// for Convex JWTs (SSR + server routes + its client token plugin,
		// which detects @nuxtjs/better-auth). @nuxtjs/better-auth itself runs
		// in clientOnly mode so it adds no auth server route of its own.
		auth: { provider: 'better-auth', proxy: true },
	},
	devtools: { enabled: process.env.NODE_ENV !== 'production' },
	app: {
		head: {
			charset: 'utf-8',
			viewport: 'width=device-width, initial-scale=1',
			title: 'Otaku-Dashboard',
			htmlAttrs: {
				lang: 'en',
			},
			meta: [{ name: 'description', content: 'Otaku Dashboard' }],
			script: [{ innerHTML: themeBootScript }],
		},
	},
	devServer: { port: 3001 },
	future: {
		compatibilityVersion: 5,
	},
	features: {
		asyncContext: true,
	},
	experimental: {
		writeEarlyHints: true,
		extractAsyncDataHandlers: true,
		typescriptPlugin: true,
		buildCache: true,
	},
	compatibilityDate: '2026-08-30',
	nitro: {
		experimental: {
			tasks: true,
			openAPI: true,
		},
	},
	ui: {
		colorMode: true,
		experimental: {
			componentDetection: true,
		},
	},
	colorMode: {
		// Persist only when the visitor changes the preference, so someone who
		// never chose keeps following the configured/system preference.
		persistOnLoad: false,
	},
	pwa: {
		useCredentials: true,
		// No prompt UI handles waiting updates; activate a new worker immediately
		// so an outdated worker cannot keep intercepting auth callbacks.
		registerType: 'autoUpdate',
		generateSW: {
			// Without this, the navigation fallback serves the cached operator
			// app shell for every top-level navigation. Keep server-handled and
			// public routes out of the fallback so the OAuth callback
			// (`/api/auth/callback/google`) completes sign-in and `/preorder/...`
			// links load their own public page instead of the cached shell.
			navigateFallbackDenylist: [
				/^\/api(?:\/|$)/,
				/^\/auth(?:\/|$)/,
				/^\/preorder(?:\/|$)/,
			],
		},
		manifest: {
			id: '/',
			name: 'Otaku Dashboard',
			short_name: 'Otaku Dashboard',
			description: 'Otaku Dashboard',
			start_url: '/',
			scope: '/',
			display: 'standalone',
			background_color: '#f6efe1',
			theme_color: '#d43a22',
			icons: [
				{
					src: '/pwa-192x192.png',
					sizes: '192x192',
					type: 'image/png',
				},
				{
					src: '/pwa-512x512.png',
					sizes: '512x512',
					type: 'image/png',
				},
				{
					src: '/maskable-icon-512x512.png',
					sizes: '512x512',
					type: 'image/png',
					purpose: 'maskable',
				},
			],
		},
		registerWebManifestInRouteRules: true,
	},
	vite: {
		server: {
			allowedHosts: process.env.NUXT_DEV_ALLOWED_HOSTS?.split(',')
				.map((host) => host.trim())
				.filter(Boolean),
		},
		optimizeDeps: {
			include: [
				'@internationalized/date',
				'@tanstack/vue-table',
				'convex/browser',
				'convex/server',
				'convex/values',
				'maska/vue',
				'vue-convex',
				'vue-convex/advanced',
				'vue-convex/storage',
				'zod/mini',
			],
		},
	},
	routeRules: {
		'/': {
			prerender: true,
		},
	},
	runtimeConfig: {
		public: {
			siteUrl: process.env.NUXT_PUBLIC_SITE_URL,
		},
	},
	auth: {
		clientOnly: true,
		redirects: {
			login: '/',
			logout: '/',
		},
	},
});
