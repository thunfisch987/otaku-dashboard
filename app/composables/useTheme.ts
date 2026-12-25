import type { PrimaryColorId, ThemeId } from '~/utils/themes';
import {
	DEFAULT_PRIMARY_COLOR,
	DEFAULT_THEME,
	PRIMARY_COLOR_OPTIONS,
	THEME_OPTIONS,
	isPrimaryColorId,
	isThemeId,
} from '~/utils/themes';

const THEME_COOKIE = 'otaku-theme';
const PRIMARY_COLOR_COOKIE = 'otaku-primary';
const ONE_YEAR_SECONDS = 60 * 60 * 24 * 365;

export function useTheme() {
	const cookie = useCookie<string>(THEME_COOKIE, {
		default: () => DEFAULT_THEME,
		sameSite: 'lax',
		maxAge: ONE_YEAR_SECONDS,
		watch: true,
	});

	const primaryCookie = useCookie<string>(PRIMARY_COLOR_COOKIE, {
		default: () => DEFAULT_PRIMARY_COLOR,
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

	const primaryColor = computed<PrimaryColorId>({
		get: () =>
			isPrimaryColorId(primaryCookie.value)
				? primaryCookie.value
				: DEFAULT_PRIMARY_COLOR,
		set: (value) => {
			primaryCookie.value = value;
		},
	});

	return {
		theme,
		setTheme: (value: ThemeId) => {
			theme.value = value;
		},
		themes: THEME_OPTIONS,
		primaryColor,
		setPrimaryColor: (value: PrimaryColorId) => {
			primaryColor.value = value;
		},
		primaryColors: PRIMARY_COLOR_OPTIONS,
	};
}
