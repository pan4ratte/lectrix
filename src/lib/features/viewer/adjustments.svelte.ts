// The visual adjustments Settings give every document (sections 6.1 and 6.6): the pages as
// they are until changed there, with what Settings add while the dark theme is on. Set as
// settings are applied; a document without adjustments of its own is shown with these, and
// follows them as they change, the theme included.

import { MediaQuery } from 'svelte/reactivity';

import type { Appearance, PageAdjustments } from '#lib/ipc/index.ts';

import { NO_ADJUSTMENTS, inTheme, type DarkThemeAdjustments } from './adjustments.ts';

const systemDark = new MediaQuery('(prefers-color-scheme: dark)');

const set = $state<{ adjustments: PageAdjustments; dark: DarkThemeAdjustments; appearance: Appearance }>({
	adjustments: { ...NO_ADJUSTMENTS },
	dark: { sepia: 0, invert: false },
	appearance: 'system'
});

/** Puts the adjustments of Settings into effect. */
export function setPageDefaults(adjustments: PageAdjustments, dark: DarkThemeAdjustments, appearance: Appearance) {
	set.adjustments = adjustments;
	set.dark = dark;
	set.appearance = appearance;
}

/** How a document without adjustments of its own is shown now. */
export const pageDefaults = {
	get value(): PageAdjustments {
		return defaultsFor(set.adjustments, set.dark, set.appearance);
	}
};

/** The adjustments Settings give a document with these values, in the theme `appearance`
 * shows now (Settings' page preview, while a slider moves). */
export function defaultsFor(adjustments: PageAdjustments, dark: DarkThemeAdjustments, appearance: Appearance): PageAdjustments {
	const isDark = appearance === 'dark' || (appearance === 'system' && systemDark.current);
	return inTheme(adjustments, isDark ? dark : null);
}
