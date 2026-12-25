export const THEME_IDS = [
	'ticket',
	'phantom-bold',
	'phantom-calm',
	'nuxt',
] as const;

export type ThemeId = (typeof THEME_IDS)[number];

export const DEFAULT_THEME: ThemeId = 'ticket';

export interface ThemeOption {
	id: ThemeId;
	label: string;
	description: string;
	swatches: readonly string[];
}

export const THEME_OPTIONS: readonly ThemeOption[] = [
	{
		id: 'ticket',
		label: 'Ticket / print',
		description: 'Warm paper and ink with red, indigo, and amber accents.',
		swatches: ['#f6efe1', '#d43a22', '#1b1612', '#efb03a'],
	},
	{
		id: 'phantom-bold',
		label: 'Phantom · Bold',
		description:
			'Anton and Barlow with slanted chrome, hard shadows, and acid yellow.',
		swatches: ['#f1eee6', '#d4001f', '#0d0d0d', '#ffd21f'],
	},
	{
		id: 'phantom-calm',
		label: 'Phantom · Calm',
		description:
			'Same palette and type as Bold, with straight edges and flat controls.',
		swatches: ['#f1eee6', '#d4001f', '#0d0d0d', '#ffd21f'],
	},
	{
		id: 'nuxt',
		label: 'Nuxt UI default',
		description:
			'The original fuchsia and slate Nuxt UI look with system fonts.',
		swatches: ['#ffffff', '#c026d3', '#334155', '#e2e8f0'],
	},
];

export function isThemeId(value: unknown): value is ThemeId {
	return (
		typeof value === 'string' &&
		(THEME_IDS as readonly string[]).includes(value)
	);
}
