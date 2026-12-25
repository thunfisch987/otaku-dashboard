import type { ThemeId } from './themes';

export type ThemeUiSlots = Record<string, Record<string, string>>;

/**
 * Component-level shape differences passed to `<UTheme :ui="...">`.
 *
 * Colors, fonts, and radii come from the generated CSS variables in
 * `app/assets/css/generated/tokens.css`. Anything here changes which Tailwind
 * classes Nuxt UI components resolve to so Phantom themes get their sharp,
 * condensed chrome through Nuxt UI's own theming surface instead of
 * overriding internal DOM slots with hand-written CSS.
 */
const PHANTOM_LABELS =
	'[font-family:var(--font-condensed)] font-bold tracking-[0.06em] uppercase';

const PHANTOM_BOLD: ThemeUiSlots = {
	button: {
		base: `${PHANTOM_LABELS} rounded-none border-2 border-[color:var(--app-border)] shadow-[2px_2px_0_var(--app-border)] [transform:skewX(-6deg)]`,
	},
	badge: {
		base: `${PHANTOM_LABELS} rounded-none [transform:skewX(-8deg)]`,
	},
	card: {
		root: 'shadow-[4px_4px_0_var(--app-border)]',
	},
};

const PHANTOM_CALM: ThemeUiSlots = {
	button: {
		base: `${PHANTOM_LABELS} rounded-none border-2 border-[color:var(--app-border)]`,
	},
	badge: {
		base: `${PHANTOM_LABELS} rounded-none`,
	},
};

const TICKET: ThemeUiSlots = {
	popover: {
		content: 'shadow-none',
	},
	dropdownMenu: {
		content: 'shadow-none',
	},
};

const THEME_UI: Record<ThemeId, ThemeUiSlots> = {
	ticket: TICKET,
	'phantom-bold': PHANTOM_BOLD,
	'phantom-calm': PHANTOM_CALM,
	nuxt: {},
};

export function getThemeUi(theme: ThemeId): ThemeUiSlots {
	return THEME_UI[theme];
}
