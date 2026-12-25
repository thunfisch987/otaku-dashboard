import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const COLOR_TOKENS = [
	'canvas',
	'surface',
	'surfaceAlt',
	'surfaceMuted',
	'surfaceAccented',
	'ink',
	'inkSecondary',
	'inkMuted',
	'inkDimmed',
	'inkInverted',
	'border',
	'borderMuted',
	'borderAccented',
	'borderInverted',
	'primary',
	'primaryHover',
	'primarySoft',
	'onPrimary',
	'info',
	'infoHover',
	'infoSoft',
	'onInfo',
	'success',
	'successHover',
	'successSoft',
	'onSuccess',
	'warning',
	'warningText',
	'warningHover',
	'warningSoft',
	'onWarning',
	'danger',
	'dangerHover',
	'dangerSoft',
	'onDanger',
	'ring',
	'selection',
	'rowHover',
	'rowActive',
	'tableHead',
	'tableHeadFg',
	'overlay',
] as const;

export type ColorToken = (typeof COLOR_TOKENS)[number];
export type Mode = 'light' | 'dark';
export type Palette = Record<ColorToken, string>;

/**
 * Primary palettes offered for the web's "Nuxt UI default" theme. The selected
 * palette swaps the generated fuchsia ramp for Tailwind's matching color ramp
 * without touching the other three shared themes.
 *
 * `lightShade` is the lightest step that still clears 4.5:1 against white
 * (`--ui-text-inverted` in light mode). Dark mode uses 400 with the dark
 * mode's dark inverted text, matching Nuxt UI's own 500/400 recipe.
 */
export const PRIMARY_COLORS = [
	{ id: 'red', label: 'Red', lightShade: 600 },
	{ id: 'orange', label: 'Orange', lightShade: 700 },
	{ id: 'amber', label: 'Amber', lightShade: 700 },
	{ id: 'yellow', label: 'Yellow', lightShade: 700 },
	{ id: 'lime', label: 'Lime', lightShade: 700 },
	{ id: 'green', label: 'Green', lightShade: 700 },
	{ id: 'emerald', label: 'Emerald', lightShade: 700 },
	{ id: 'teal', label: 'Teal', lightShade: 700 },
	{ id: 'cyan', label: 'Cyan', lightShade: 700 },
	{ id: 'sky', label: 'Sky', lightShade: 700 },
	{ id: 'blue', label: 'Blue', lightShade: 600 },
	{ id: 'indigo', label: 'Indigo', lightShade: 500 },
	{ id: 'violet', label: 'Violet', lightShade: 600 },
	{ id: 'purple', label: 'Purple', lightShade: 600 },
	{ id: 'fuchsia', label: 'Fuchsia', lightShade: 600 },
	{ id: 'pink', label: 'Pink', lightShade: 600 },
	{ id: 'rose', label: 'Rose', lightShade: 600 },
] as const;

export const DEFAULT_PRIMARY_COLOR = 'fuchsia';

export interface Fonts {
	sans: string;
	display: string;
	condensed: string;
	mono: string;
}

export interface Shape {
	uiRadiusRem: number;
	radiusPx: number;
	radiusLgPx: number;
	radiusScale: number;
	shadow: boolean;
	uppercaseHeadings: boolean;
}

export interface ThemeDef {
	id: string;
	label: string;
	description: string;
	swatches: string[];
	palette: string;
	fonts: Fonts;
	shape: Shape;
	colors: Record<Mode, Palette>;
}

interface TokensFile {
	defaultTheme: string;
	palettes: Record<string, Record<Mode, Palette>>;
	themes: (Omit<ThemeDef, 'colors' | 'swatches'> & { swatches: string[] })[];
}

const ROOT = fileURLToPath(new URL('..', import.meta.url));
export const TOKENS_PATH = join(ROOT, 'design', 'tokens.json');
export const CSS_PATH = join(
	ROOT,
	'app',
	'assets',
	'css',
	'generated',
	'tokens.css',
);
export const RUST_PATH = join(ROOT, 'desktop', 'src', 'ui', 'tokens.rs');
export const WEB_CATALOG_PATH = join(
	ROOT,
	'app',
	'theme',
	'catalog.generated.ts',
);

export function loadThemes(): { defaultTheme: string; themes: ThemeDef[] } {
	const file = JSON.parse(readFileSync(TOKENS_PATH, 'utf8')) as TokensFile;
	const themes = file.themes.map((theme) => {
		const colors = file.palettes[theme.palette];
		if (!colors) {
			throw new Error(
				`Theme "${theme.id}" references unknown palette "${theme.palette}"`,
			);
		}
		for (const mode of ['light', 'dark'] as const) {
			for (const token of COLOR_TOKENS) {
				if (!colors[mode][token]) {
					throw new Error(
						`Palette "${theme.palette}" (${mode}) is missing "${token}"`,
					);
				}
			}
		}
		const swatches = theme.swatches.map((role) => {
			if (!(COLOR_TOKENS as readonly string[]).includes(role)) {
				throw new Error(
					`Theme "${theme.id}" swatches reference unknown token "${role}"`,
				);
			}
			return colors.light[role as ColorToken];
		});
		return { ...theme, colors, swatches };
	});
	return { defaultTheme: file.defaultTheme, themes };
}

function parseHex(hex: string): [number, number, number, number] {
	const value = hex.trim().replace(/^#/, '');
	if (!/^[0-9a-fA-F]+$/.test(value) || ![3, 4, 6, 8].includes(value.length)) {
		throw new Error(`Invalid hex color: ${hex}`);
	}
	const full =
		value.length <= 4
			? value
					.split('')
					.map((c) => c + c)
					.join('')
			: value;
	const channel = (offset: number) =>
		Number.parseInt(full.slice(offset, offset + 2), 16) / 255;
	return [
		channel(0),
		channel(2),
		channel(4),
		full.length === 8 ? channel(6) : 1,
	];
}

function toHex(channels: [number, number, number, number]): string {
	return `#${channels
		.slice(0, 3)
		.map((channel) =>
			Math.round(Math.min(1, Math.max(0, channel)) * 255)
				.toString(16)
				.padStart(2, '0'),
		)
		.join('')}`;
}

export function mix(a: string, b: string, amount: number): string {
	const [ar, ag, ab] = parseHex(a);
	const [br, bg, bb] = parseHex(b);
	return toHex([
		ar + (br - ar) * amount,
		ag + (bg - ag) * amount,
		ab + (bb - ab) * amount,
		1,
	]);
}

const SHADES = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950] as const;

function colorRamp(base: string): Record<number, string> {
	const ramp: Record<number, string> = {};
	const lighter: Record<number, number> = {
		50: 0.92,
		100: 0.84,
		200: 0.68,
		300: 0.48,
		400: 0.24,
	};
	const darker: Record<number, number> = {
		600: 0.12,
		700: 0.26,
		800: 0.4,
		900: 0.54,
		950: 0.68,
	};
	for (const shade of SHADES) {
		if (shade === 500) ramp[shade] = base;
		else if (shade in lighter)
			ramp[shade] = mix(base, '#ffffff', lighter[shade]);
		else ramp[shade] = mix(base, '#000000', darker[shade]);
	}
	return ramp;
}

function neutralRamp(palette: Palette, mode: Mode): Record<number, string> {
	const factors: Record<number, number> = {
		50: 0.04,
		100: 0.08,
		200: 0.14,
		300: 0.24,
		400: 0.42,
		500: 0.56,
		600: 0.68,
		700: 0.78,
		800: 0.86,
		900: 0.94,
		950: 0.98,
	};
	const ramp: Record<number, string> = {};
	for (const shade of SHADES) {
		const f = factors[shade];
		ramp[shade] =
			mode === 'light'
				? mix(palette.surface, palette.ink, f)
				: mix(palette.ink, palette.canvas, f);
	}
	return ramp;
}

function fontStack(family: string, kind: keyof Fonts): string {
	if (family === 'system-ui' || family === 'ui-monospace') {
		return kind === 'mono' || family === 'ui-monospace'
			? 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace'
			: 'ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, sans-serif';
	}
	switch (family) {
		case 'DM Mono':
			return "'DM Mono', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
		case 'Anton':
			return "'Anton', 'Arial Narrow', ui-sans-serif, sans-serif";
		case 'Barlow Condensed':
			return "'Barlow Condensed', 'Arial Narrow', ui-sans-serif, sans-serif";
		case 'Barlow':
			return "'Barlow', ui-sans-serif, system-ui, sans-serif";
		case 'Bricolage Grotesque':
			return "'Bricolage Grotesque', ui-sans-serif, system-ui, sans-serif";
		default:
			throw new Error(`Unknown font family "${family}"`);
	}
}

function cssVarBlock(selector: string, theme: ThemeDef, mode: Mode): string {
	const palette = theme.colors[mode];
	const lines: string[] = [];
	lines.push(`${selector} {`);
	lines.push(`\t--ui-radius: ${theme.shape.uiRadiusRem}rem;`);
	const uiMapping: [string, ColorToken][] = [
		['--ui-bg', 'surface'],
		['--ui-bg-muted', 'surfaceMuted'],
		['--ui-bg-elevated', 'surfaceAlt'],
		['--ui-bg-accented', 'surfaceAccented'],
		['--ui-bg-inverted', 'ink'],
		['--ui-text-dimmed', 'inkDimmed'],
		['--ui-text-muted', 'inkMuted'],
		['--ui-text-toned', 'inkSecondary'],
		['--ui-text', 'ink'],
		['--ui-text-highlighted', 'ink'],
		['--ui-text-inverted', 'inkInverted'],
		['--ui-border', 'border'],
		['--ui-border-muted', 'borderMuted'],
		['--ui-border-accented', 'borderAccented'],
		['--ui-border-inverted', 'borderInverted'],
		['--ui-primary', 'primary'],
		['--ui-secondary', 'info'],
		['--ui-success', 'success'],
		['--ui-info', 'info'],
		['--ui-warning', 'warning'],
		['--ui-error', 'danger'],
	];
	for (const [name, token] of uiMapping) {
		lines.push(`\t${name}: ${palette[token]};`);
	}
	const ramps: [string, Record<number, string>][] = [
		['primary', colorRamp(palette.primary)],
		['secondary', colorRamp(palette.info)],
		['success', colorRamp(palette.success)],
		['info', colorRamp(palette.info)],
		['warning', colorRamp(palette.warning)],
		['error', colorRamp(palette.danger)],
		['neutral', neutralRamp(palette, mode)],
	];
	for (const [key, ramp] of ramps) {
		for (const shade of SHADES) {
			lines.push(`\t--ui-color-${key}-${shade}: ${ramp[shade]};`);
		}
	}
	for (const token of COLOR_TOKENS) {
		const kebab = token.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
		lines.push(`\t--app-${kebab}: ${palette[token]};`);
	}
	lines.push(`\t--font-sans: ${fontStack(theme.fonts.sans, 'sans')};`);
	lines.push(`\t--font-mono: ${fontStack(theme.fonts.mono, 'mono')};`);
	lines.push(
		`\t--font-display: ${fontStack(theme.fonts.display, 'display')};`,
	);
	lines.push(
		`\t--font-condensed: ${fontStack(theme.fonts.condensed, 'condensed')};`,
	);
	lines.push('}');
	return lines.join('\n');
}

function primaryColorCssBlock(color: (typeof PRIMARY_COLORS)[number]): string {
	const base = `html[data-theme="nuxt"][data-primary="${color.id}"]`;
	const lines: string[] = [`${base} {`];
	for (const shade of SHADES) {
		lines.push(
			`\t--ui-color-primary-${shade}: var(--color-${color.id}-${shade});`,
		);
	}
	lines.push(
		`\t--ui-primary: var(--color-${color.id}-${color.lightShade});`,
		`\t--app-primary: var(--color-${color.id}-${color.lightShade});`,
		`\t--app-primary-hover: var(--color-${color.id}-${color.lightShade + 100});`,
		`\t--app-primary-soft: var(--color-${color.id}-100);`,
		'\t--app-on-primary: #ffffff;',
		`\t--app-ring: var(--color-${color.id}-${color.lightShade});`,
		`\t--app-selection: var(--color-${color.id}-100);`,
		`\t--app-row-active: var(--color-${color.id}-100);`,
		'}',
		'',
		`${base}.dark {`,
		`\t--ui-primary: var(--color-${color.id}-400);`,
		`\t--app-primary: var(--color-${color.id}-400);`,
		`\t--app-primary-hover: var(--color-${color.id}-300);`,
		`\t--app-primary-soft: var(--color-${color.id}-950);`,
		'\t--app-on-primary: var(--color-slate-900);',
		`\t--app-ring: var(--color-${color.id}-400);`,
		`\t--app-selection: var(--color-${color.id}-950);`,
		`\t--app-row-active: var(--color-${color.id}-900);`,
		'}',
	);
	return lines.join('\n');
}

const FONT_FACES = `@font-face {
	font-family: 'Bricolage Grotesque';
	src: url('/fonts/bricolage-grotesque.woff2') format('woff2');
	font-weight: 200 800;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'DM Mono';
	src: url('/fonts/dm-mono-400.woff2') format('woff2');
	font-weight: 400;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'DM Mono';
	src: url('/fonts/dm-mono-500.woff2') format('woff2');
	font-weight: 500;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Anton';
	src: url('/fonts/anton-400.woff2') format('woff2');
	font-weight: 400;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow';
	src: url('/fonts/barlow-400.woff2') format('woff2');
	font-weight: 400;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow';
	src: url('/fonts/barlow-500.woff2') format('woff2');
	font-weight: 500;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow';
	src: url('/fonts/barlow-600.woff2') format('woff2');
	font-weight: 600;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow';
	src: url('/fonts/barlow-700.woff2') format('woff2');
	font-weight: 700;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow Condensed';
	src: url('/fonts/barlow-condensed-600.woff2') format('woff2');
	font-weight: 600;
	font-style: normal;
	font-display: swap;
}

@font-face {
	font-family: 'Barlow Condensed';
	src: url('/fonts/barlow-condensed-700.woff2') format('woff2');
	font-weight: 700;
	font-style: normal;
	font-display: swap;
}`;

export function generateCss(): string {
	const { themes } = loadThemes();
	const blocks: string[] = [
		'/* Generated by design/generate.ts from design/tokens.json. Do not edit by hand. */',
		'',
		FONT_FACES,
		'',
	];
	for (const theme of themes) {
		blocks.push(
			cssVarBlock(`html[data-theme="${theme.id}"]`, theme, 'light'),
		);
		blocks.push('');
		blocks.push(
			cssVarBlock(`html[data-theme="${theme.id}"].dark`, theme, 'dark'),
		);
		blocks.push('');
	}
	for (const color of PRIMARY_COLORS) {
		blocks.push(primaryColorCssBlock(color));
		blocks.push('');
	}
	return blocks.join('\n');
}

function tsString(value: string): string {
	return `'${value.replaceAll('\\', '\\\\').replaceAll("'", "\\'")}'`;
}

export function generateWebCatalog(): string {
	const { defaultTheme, themes } = loadThemes();
	const ids = themes.map((theme) => tsString(theme.id)).join(' | ');
	const lines: string[] = [
		'// Generated by design/generate.ts from design/tokens.json. Do not edit by hand.',
		'',
		`export type ThemeId = ${ids};`,
		'',
		`export const DEFAULT_THEME: ThemeId = ${tsString(defaultTheme)};`,
		'',
		'export interface ThemeOption {',
		'\tid: ThemeId;',
		'\tlabel: string;',
		'\tdescription: string;',
		'\tswatches: readonly string[];',
		'}',
		'',
		'export const THEME_OPTIONS: readonly ThemeOption[] = [',
	];
	for (const theme of themes) {
		lines.push('\t{');
		lines.push(`\t\tid: ${tsString(theme.id)},`);
		lines.push(`\t\tlabel: ${tsString(theme.label)},`);
		lines.push(`\t\tdescription: ${tsString(theme.description)},`);
		lines.push(
			`\t\tswatches: [${theme.swatches.map(tsString).join(', ')}],`,
		);
		lines.push('\t},');
	}
	lines.push('];');
	lines.push('');
	const colorIds = PRIMARY_COLORS.map((color) => tsString(color.id)).join(
		' | ',
	);
	lines.push(`export type PrimaryColorId = ${colorIds};`);
	lines.push('');
	lines.push(
		`export const DEFAULT_PRIMARY_COLOR: PrimaryColorId = ${tsString(DEFAULT_PRIMARY_COLOR)};`,
	);
	lines.push('');
	lines.push('export interface PrimaryColorOption {');
	lines.push('\tid: PrimaryColorId;');
	lines.push('\tlabel: string;');
	lines.push('}');
	lines.push('');
	lines.push(
		'export const PRIMARY_COLOR_OPTIONS: readonly PrimaryColorOption[] = [',
	);
	for (const color of PRIMARY_COLORS) {
		lines.push(
			`\t{ id: ${tsString(color.id)}, label: ${tsString(color.label)} },`,
		);
	}
	lines.push('];');
	lines.push('');
	return lines.join('\n');
}

function snake(token: string): string {
	return token.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
}

function rustFloat(value: number): string {
	const fixed = value.toFixed(4);
	return fixed === '1.0000' ? '1.0' : fixed === '0.0000' ? '0.0' : fixed;
}

function rustRgba(hex: string): string {
	const [r, g, b, a] = parseHex(hex);
	return `Rgba { r: ${rustFloat(r)}, g: ${rustFloat(g)}, b: ${rustFloat(b)}, a: ${rustFloat(a)} }`;
}

function staticName(id: string, suffix: string): string {
	return `${id.replace(/[^a-zA-Z0-9]/g, '_').toUpperCase()}_${suffix}`;
}

function rustFont(family: string, kind: keyof Fonts): string {
	if (family === 'system-ui') return '.SystemUIFont';
	if (family === 'ui-monospace') return 'DM Mono';
	if (kind === 'mono') return 'DM Mono';
	return family;
}

export function generateRust(): string {
	const { themes } = loadThemes();
	const lines: string[] = [
		'// Generated by design/generate.ts from design/tokens.json. Do not edit by hand.',
		'#![allow(dead_code)]',
		'',
		'use gpui_kit::Rgba;',
		'',
		'#[derive(Clone, Copy)]',
		'pub struct Palette {',
	];
	for (const token of COLOR_TOKENS) {
		lines.push(`\tpub ${snake(token)}: Rgba,`);
	}
	lines.push('}');
	lines.push('');
	lines.push('#[derive(Clone, Copy)]');
	lines.push('pub struct Fonts {');
	lines.push("\tpub sans: &'static str,");
	lines.push("\tpub display: &'static str,");
	lines.push("\tpub condensed: &'static str,");
	lines.push("\tpub mono: &'static str,");
	lines.push('}');
	lines.push('');
	lines.push('#[derive(Clone, Copy)]');
	lines.push('pub struct Shape {');
	lines.push('\tpub radius_scale: f32,');
	lines.push('\tpub radius: f32,');
	lines.push('\tpub radius_lg: f32,');
	lines.push('\tpub hard_shadow: bool,');
	lines.push('\tpub uppercase_headings: bool,');
	lines.push('}');
	lines.push('');
	lines.push('#[derive(Clone, Copy)]');
	lines.push('pub struct ThemeMeta {');
	lines.push("\tpub key: &'static str,");
	lines.push("\tpub label: &'static str,");
	lines.push("\tpub description: &'static str,");
	lines.push('\tpub swatches: [u32; 4],');
	lines.push('}');
	lines.push('');
	for (const theme of themes) {
		for (const mode of ['light', 'dark'] as const) {
			const palette = theme.colors[mode];
			lines.push(
				`pub static ${staticName(theme.id, mode.toUpperCase())}: Palette = Palette {`,
			);
			for (const token of COLOR_TOKENS) {
				lines.push(`\t${snake(token)}: ${rustRgba(palette[token])},`);
			}
			lines.push('};');
			lines.push('');
		}
		lines.push(
			`pub static ${staticName(theme.id, 'FONTS')}: Fonts = Fonts {`,
		);
		lines.push(`\tsans: "${rustFont(theme.fonts.sans, 'sans')}",`);
		lines.push(`\tdisplay: "${rustFont(theme.fonts.display, 'display')}",`);
		lines.push(
			`\tcondensed: "${rustFont(theme.fonts.condensed, 'condensed')}",`,
		);
		lines.push(`\tmono: "${rustFont(theme.fonts.mono, 'mono')}",`);
		lines.push('};');
		lines.push('');
		lines.push(
			`pub static ${staticName(theme.id, 'SHAPE')}: Shape = Shape {`,
		);
		lines.push(`\tradius_scale: ${rustFloat(theme.shape.radiusScale)},`);
		lines.push(`\tradius: ${rustFloat(theme.shape.radiusPx)},`);
		lines.push(`\tradius_lg: ${rustFloat(theme.shape.radiusLgPx)},`);
		lines.push(`\thard_shadow: ${theme.shape.shadow ? 'true' : 'false'},`);
		lines.push(
			`\tuppercase_headings: ${theme.shape.uppercaseHeadings ? 'true' : 'false'},`,
		);
		lines.push('};');
		lines.push('');
		lines.push(
			`pub static ${staticName(theme.id, 'META')}: ThemeMeta = ThemeMeta {`,
		);
		lines.push(`\tkey: ${JSON.stringify(theme.id)},`);
		lines.push(`\tlabel: ${JSON.stringify(theme.label)},`);
		lines.push(`\tdescription: ${JSON.stringify(theme.description)},`);
		lines.push(`\tswatches: [${theme.swatches.map(hexU32).join(', ')}],`);
		lines.push('};');
		lines.push('');
	}
	const metaNames = themes
		.map((theme) => staticName(theme.id, 'META'))
		.join(', ');
	lines.push(
		`pub static THEME_METAS: [ThemeMeta; ${themes.length}] = [${metaNames}];`,
	);
	lines.push('');
	return formatRust(lines.join('\n'));
}

function hexU32(hex: string): string {
	const [r, g, b] = parseHex(hex);
	const value =
		(Math.round(r * 255) << 16) |
		(Math.round(g * 255) << 8) |
		Math.round(b * 255);
	return `0x${value.toString(16).padStart(6, '0')}`;
}

function formatRust(source: string): string {
	const result = spawnSync('rustfmt', ['--edition', '2024'], {
		input: source,
		encoding: 'utf8',
	});
	if (result.status === 0 && result.stdout.trim()) return result.stdout;
	throw new Error(
		`rustfmt could not format desktop/src/ui/tokens.rs: ${result.stderr}`,
	);
}

export function writeGeneratedFiles(): void {
	writeFileSync(CSS_PATH, generateCss());
	writeFileSync(WEB_CATALOG_PATH, generateWebCatalog());
	writeFileSync(RUST_PATH, generateRust());
}

if (import.meta.main) {
	writeGeneratedFiles();
	console.log(`Wrote ${CSS_PATH}`);
	console.log(`Wrote ${WEB_CATALOG_PATH}`);
	console.log(`Wrote ${RUST_PATH}`);
}
