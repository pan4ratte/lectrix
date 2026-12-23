// Puts settings from Rust into effect (startup, a change in Settings, a reset): the store
// the rest of the app reads, the theme, the annotation tools' memory and preset colours,
// the visual adjustments every document is shown with (in the dark theme too), and the
// shortcuts. Also the theme switched from the keyboard.

import { tools } from '#lib/features/annotations/state.svelte.ts';
import { setPageDefaults } from '#lib/features/viewer/adjustments.svelte.ts';
import { normalizeAdjustments } from '#lib/features/viewer/adjustments.ts';
import { setSettings, toAppError, type DateFormat, type Settings } from '#lib/ipc/index.ts';
import { setShortcuts } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';
import { applyAppearance } from '#lib/theme.ts';

import { toDraft, toInput } from './schema.ts';

export function applySettings(s: Settings) {
	app.settings = s;
	applyAppearance(s.appearance);
	tools.setRemember(s.rememberAnnotationStyle);
	tools.setPresets(s.presetColors);
	setPageDefaults(normalizeAdjustments(s.pageAdjustments), { sepia: s.darkThemeSepia, invert: s.darkThemeInvert }, s.appearance);
	setShortcuts(s.shortcuts);
}

/** View > Highlight form fields: switches the tint on fillable fields (section 6.15), as
 * Settings' Forms > Highlight form fields does, and stored the same way. */
export async function toggleFieldHighlight() {
	const s = app.settings;
	if (!s) return;
	try {
		applySettings(await setSettings(toInput({ ...toDraft(s), highlightFields: !s.highlightFields })));
	} catch (e) {
		app.showError(toAppError(e));
	}
}

/** Whether Lectrix looks for new versions by itself, from the offer of one (ADR 0011): stored
 * as Settings' Updates > Check for updates automatically is. */
export async function setUpdateChecks(on: boolean) {
	const s = app.settings;
	if (!s || s.checkForUpdates === on) return;
	try {
		applySettings(await setSettings(toInput({ ...toDraft(s), checkForUpdates: on })));
	} catch (e) {
		app.showError(toAppError(e));
	}
}

/** How Fill & Sign's Add date writes the date, chosen from its menu (section 6.15): stored as
 * Settings' Forms > Date in Fill & Sign is. */
export async function setFillSignDateFormat(format: DateFormat) {
	const s = app.settings;
	if (!s || s.fillSignDateFormat === format) return;
	try {
		applySettings(await setSettings(toInput({ ...toDraft(s), fillSignDateFormat: format })));
	} catch (e) {
		app.showError(toAppError(e));
	}
}

/** Switches from the theme on screen to the other one, light or dark (a command without a
 * default shortcut). It is Settings' Appearance, stored as a choice made there is, so a
 * theme that followed the system no longer does until System is chosen again. */
export async function toggleTheme() {
	const s = app.settings;
	if (!s) return;
	const dark = s.appearance === 'dark' || (s.appearance === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
	try {
		applySettings(await setSettings(toInput({ ...toDraft(s), appearance: dark ? 'light' : 'dark' })));
	} catch (e) {
		app.showError(toAppError(e));
	}
}
