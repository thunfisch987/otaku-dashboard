import {
	DEFAULT_THEME,
	THEME_OPTIONS,
	type ThemeId,
	type ThemeOption,
} from '../theme/catalog.generated';

export { DEFAULT_THEME, THEME_OPTIONS };
export type { ThemeId, ThemeOption };

export function isThemeId(value: unknown): value is ThemeId {
	return (
		typeof value === 'string' &&
		THEME_OPTIONS.some((option) => option.id === value)
	);
}
