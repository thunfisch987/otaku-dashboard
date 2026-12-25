import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import {
	COLOR_TOKENS,
	CSS_PATH,
	RUST_PATH,
	WEB_CATALOG_PATH,
	generateCss,
	generateRust,
	generateWebCatalog,
	loadThemes,
	mix,
} from './generate';

const REQUIRED_TEXT_PAIRS: [string, string, number][] = [
	['ink', 'canvas', 4.5],
	['ink', 'surface', 4.5],
	['inkSecondary', 'surface', 4.5],
	['inkSecondary', 'surfaceAlt', 4.5],
	['inkMuted', 'canvas', 4.5],
	['inkMuted', 'surface', 4.5],
	['inkMuted', 'surfaceMuted', 4.5],
	['ink', 'surfaceMuted', 4.5],
	['ink', 'rowHover', 4.5],
	['ink', 'rowActive', 4.5],
	['inkInverted', 'ink', 4.5],
	['tableHeadFg', 'tableHead', 4.5],
	['onPrimary', 'primary', 4.5],
	['onPrimary', 'primaryHover', 4.5],
	['onInfo', 'info', 4.5],
	['onInfo', 'infoHover', 4.5],
	['onSuccess', 'success', 4.5],
	['onSuccess', 'successHover', 4.5],
	['onWarning', 'warning', 4.5],
	['onWarning', 'warningHover', 4.5],
	['onDanger', 'danger', 4.5],
	['onDanger', 'dangerHover', 4.5],
	['info', 'surface', 4.5],
	['success', 'surface', 4.5],
	['danger', 'surface', 4.5],
	['warningText', 'surface', 4.5],
	['warningText', 'canvas', 4.5],
	['primary', 'surface', 3],
];

function channelLuminance(value: number): number {
	return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function luminance(hex: string): number {
	const clean = hex.replace('#', '').slice(0, 6);
	const [r, g, b] = [0, 2, 4].map((offset) =>
		channelLuminance(
			Number.parseInt(clean.slice(offset, offset + 2), 16) / 255,
		),
	);
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
	const [hi, lo] = [luminance(a), luminance(b)].toSorted((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

describe('design tokens', () => {
	test('generated CSS, web catalog, and Rust are current', () => {
		expect(readFileSync(CSS_PATH, 'utf8')).toBe(generateCss());
		expect(readFileSync(WEB_CATALOG_PATH, 'utf8')).toBe(
			generateWebCatalog(),
		);
		expect(readFileSync(RUST_PATH, 'utf8')).toBe(generateRust());
	});

	test('every theme and mode defines every color token and metadata', () => {
		const { defaultTheme, themes } = loadThemes();
		const ids = themes.map((theme) => theme.id);
		expect(new Set(ids).size).toBe(ids.length);
		expect(ids).toContain(defaultTheme);
		for (const theme of themes) {
			expect(theme.label.trim()).not.toBe('');
			expect(theme.description.trim()).not.toBe('');
			expect(theme.swatches.length).toBe(4);
			for (const swatch of theme.swatches) {
				expect(swatch).toMatch(/^#[0-9a-f]{6,8}$/);
			}
			for (const mode of ['light', 'dark'] as const) {
				for (const token of COLOR_TOKENS) {
					expect(theme.colors[mode][token]).toMatch(
						/^#[0-9a-f]{6,8}$/,
					);
				}
			}
		}
	});

	test('short hex colors normalize before mixing', () => {
		expect(mix('#888', '#000', 0)).toBe('#888888');
		expect(mix('#8888', '#000000', 0)).toBe('#888888');
	});

	test('text and solid-control pairs meet contrast targets', () => {
		const { themes } = loadThemes();
		const failures: string[] = [];
		for (const theme of themes) {
			for (const mode of ['light', 'dark'] as const) {
				const colors = theme.colors[mode];
				for (const [fg, bg, minimum] of REQUIRED_TEXT_PAIRS) {
					const ratio = contrast(colors[fg], colors[bg]);
					if (ratio < minimum) {
						failures.push(
							`${theme.id} ${mode}: ${fg} on ${bg} is ${ratio.toFixed(2)} (needs ${minimum})`,
						);
					}
				}
			}
		}
		expect(failures).toEqual([]);
	});
});
