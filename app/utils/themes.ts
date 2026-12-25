import {
	DEFAULT_PRIMARY_COLOR,
	DEFAULT_THEME,
	PRIMARY_COLOR_OPTIONS,
	THEME_OPTIONS,
	type PrimaryColorId,
	type PrimaryColorOption,
	type ThemeId,
	type ThemeOption,
} from '../theme/catalog.generated';

export {
	DEFAULT_PRIMARY_COLOR,
	DEFAULT_THEME,
	PRIMARY_COLOR_OPTIONS,
	THEME_OPTIONS,
};
export type { PrimaryColorId, PrimaryColorOption, ThemeId, ThemeOption };

export function isThemeId(value: unknown): value is ThemeId {
	return (
		typeof value === 'string' &&
		THEME_OPTIONS.some((option) => option.id === value)
	);
}

export function isPrimaryColorId(value: unknown): value is PrimaryColorId {
	return (
		typeof value === 'string' &&
		PRIMARY_COLOR_OPTIONS.some((option) => option.id === value)
	);
}
