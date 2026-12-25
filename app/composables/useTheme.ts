import type { ThemeId } from '~/utils/themes';
import { DEFAULT_THEME, THEME_OPTIONS, isThemeId } from '~/utils/themes';

const THEME_COOKIE = 'otaku-theme';
const ONE_YEAR_SECONDS = 60 * 60 * 24 * 365;

export function useTheme() {
	const cookie = useCookie<string>(THEME_COOKIE, {
		default: () => DEFAULT_THEME,
		sameSite: 'lax',
		maxAge: ONE_YEAR_SECONDS,
		watch: true,
	});

	const theme = computed<ThemeId>({
		get: () => (isThemeId(cookie.value) ? cookie.value : DEFAULT_THEME),
		set: (value) => {
			cookie.value = value;
		},
	});

	return {
		theme,
		setTheme: (value: ThemeId) => {
			theme.value = value;
		},
		themes: THEME_OPTIONS,
	};
}
