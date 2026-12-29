import { describe, expect, it } from 'vitest';

import type { Settings } from '#lib/ipc/index.ts';

import { CHECK_UPDATES_ROW, RESET_ROW, SETTING_GROUPS, toDraft, toInput, type SettingRow } from './schema.ts';

/** Every stored setting, as Rust sends them (a new field in Rust fails to compile here). */
const STORED: Settings = {
	author: 'Ada',
	defaultAuthor: 'ada',
	appearance: 'system',
	scrollMode: 'singlePageContinuous',
	toolbarStyle: 'floating',
	toolbarDock: 'top',
	toolbarPosition: 'bottom',
	toolbarVisibility: 'always',
	startLayout: 'adaptive',
	quickBar: true,
	quickTools: ['highlight', 'copy'],
	webLookups: ['google', 'jstor'],
	lookupLanguage: 'system',
	lookupShortenedNotice: true,
	checkForUpdates: true,
	checkCertificatesOnline: true,
	timeServer: '',
	smoothZoom: true,
	smoothAnnotationScroll: true,
	smoothPageTurn: true,
	smoothBookmarkScroll: true,
	smoothSearchScroll: true,
	searchMarkers: true,
	searchFollowsView: false,
	tooltipDelayMs: 300,
	openCommentAfterMarkup: false,
	rememberAnnotationStyle: true,
	rememberAnnotationSort: true,
	annotationSort: { sort: 'author', order: 'desc' },
	selectionHandles: false,
	pdfaReadOnly: true,
	highlightLinks: true,
	linkPreviews: true,
	highlightFields: true,
	runFormScripts: true,
	fillSignDateFormat: 'short',
	presentationTransitions: true,
	presentationTiming: false,
	presenterView: true,
	copyImageDpi: 150,
	pageAdjustments: { brightness: 100, contrast: 100, invert: false, grayscale: false, sepia: 0 },
	darkThemeSepia: 0,
	darkThemeInvert: false,
	colorPanelOnHover: true,
	presetColors: { 2: '#12ab34' },
	shortcuts: { save: ['Ctrl+Alt+S'], copy: [] }
};

const rows = SETTING_GROUPS.flatMap((g) => g.sections.flatMap((s) => [...s.rows, ...(s.action ? [s.action] : [])]));
const row = (id: string): SettingRow => {
	const found = rows.find((r) => r.id === id);
	if (!found) throw new Error(`no row ${id}`);
	return found;
};

describe('settings schema', () => {
	it('has a row for every setting, and unique ids', () => {
		// A setting shows as a row, or in a group's own panel (the shortcuts).
		const shown = new Set<string>([...rows.flatMap((r) => ('key' in r ? [r.key, ...('with' in r ? [r.with] : [])] : [])), ...SETTING_GROUPS.flatMap((g) => (g.panel && 'key' in g.panel ? [g.panel.key] : []))]);
		// Kept with the settings, but picked elsewhere: the annotation list's sort, in the list.
		const pickedElsewhere = new Set(['annotationSort']);
		for (const key of Object.keys(toInput(toDraft(STORED)))) if (!pickedElsewhere.has(key)) expect(shown, key).toContain(key);
		expect(new Set(rows.map((r) => r.id)).size).toBe(rows.length);
		expect(new Set(SETTING_GROUPS.map((g) => g.id)).size).toBe(SETTING_GROUPS.length);
	});

	it('has no empty group or section', () => {
		for (const g of SETTING_GROUPS) {
			if (!g.panel) expect(g.sections.length, g.id).toBeGreaterThan(0);
			for (const s of g.sections) expect(s.rows.length, `${g.id} ${s.title}`).toBeGreaterThan(0);
		}
	});

	it('leaves the author empty when it is the default, and trims it on save', () => {
		expect(toDraft({ ...STORED, author: 'ada' }).author).toBe('');
		const draft = toDraft(STORED);
		const author = row('author');
		if (author.kind !== 'text') throw new Error('author is not a text field');
		author.write(draft, '  Grace  ');
		expect(toInput(draft).author).toBe('Grace');
	});

	it('keeps the preset colours that were changed, as a copy', () => {
		const draft = toDraft(STORED);
		expect(draft.presetColors).toEqual({ 2: '#12ab34' });
		expect(draft.presetColors).not.toBe(STORED.presetColors);
		const presets = row('presetColors');
		if (presets.kind !== 'presets') throw new Error('presetColors is not a presets row');
		presets.write(draft, { ...presets.read(draft), 5: '#abcdef' });
		expect(toInput(draft).presetColors).toEqual({ 2: '#12ab34', 5: '#abcdef' });
		// Restoring them is offered only while some are changed.
		const restore = row('resetPresetColors');
		expect(restore.disabled?.(draft)).toBe(false);
		presets.write(draft, {});
		expect(restore.disabled?.(draft)).toBe(true);
	});

	it('switches booleans and two-value settings', () => {
		const draft = toDraft(STORED);
		const zoom = row('smoothZoom');
		if (zoom.kind !== 'switch') throw new Error('smoothZoom is not a switch');
		zoom.write(draft, false);
		expect(draft.smoothZoom).toBe(false);

		const visibility = row('toolbarVisibility');
		if (visibility.kind !== 'switch') throw new Error('toolbarVisibility is not a switch');
		expect(visibility.read(draft)).toBe(false);
		visibility.write(draft, true);
		expect(draft.toolbarVisibility).toBe('onHover');
		visibility.write(draft, false);
		expect(draft.toolbarVisibility).toBe('always');

		const layout = row('startLayout');
		if (layout.kind !== 'switch') throw new Error('startLayout is not a switch');
		expect(layout.read(draft)).toBe(false);
		layout.write(draft, true);
		expect(draft.startLayout).toBe('oneColumn');
		expect(toInput(draft).startLayout).toBe('oneColumn');
	});

	it('keeps the floating options while the toolbar is docked, in a section that says what they are for', () => {
		// Full screen floats the toolbar whatever its placement (section 6.1).
		const draft = toDraft({ ...STORED, toolbarStyle: 'panel' });
		const floating = SETTING_GROUPS.flatMap((g) => g.sections).find((s) => s.title === 'When it floats');
		expect(floating?.description).toMatch(/full screen/);
		expect(floating?.rows.map((r) => r.id)).toEqual(['toolbarPosition', 'toolbarVisibility']);
		for (const id of ['toolbarPosition', 'toolbarVisibility']) expect(row(id).disabled?.(draft) ?? false, id).toBe(false);
	});

	it('puts the toolbar at a side or floating in one choice, and floating keeps the side', () => {
		const place = row('toolbarPlace');
		if (place.kind !== 'places') throw new Error('toolbarPlace is not a row of pictures');
		const draft = toDraft({ ...STORED, toolbarStyle: 'panel', toolbarDock: 'left' });
		expect(place.read(draft)).toBe('left');
		place.write(draft, 'right');
		expect(toInput(draft)).toMatchObject({ toolbarStyle: 'panel', toolbarDock: 'right' });
		place.write(draft, 'floating');
		expect(place.read(draft)).toBe('floating');
		expect(toInput(draft)).toMatchObject({ toolbarStyle: 'floating', toolbarDock: 'right' });
		// It floats at any edge of the pages.
		const position = row('toolbarPosition');
		if (position.kind !== 'segments') throw new Error('toolbarPosition is not a pill of segments');
		expect(position.options.map((o) => o.value)).toEqual(['bottom', 'top', 'left', 'right']);
	});

	it('shows the members of a set as tick boxes', () => {
		for (const id of ['quickTools-copy', 'webLookups-jstor', 'smoothZoom']) {
			const r = row(id);
			expect(r.kind === 'switch' && r.tick, id).toBeTruthy();
		}
		const bar = row('quickBar');
		expect(bar.kind === 'switch' && bar.tick).toBeFalsy();
	});

	it('keeps quick tools in the bar’s order whatever order they are switched on', () => {
		const draft = toDraft(STORED);
		for (const id of ['quickTools-bookmark', 'quickTools-underline']) {
			const r = row(id);
			if (r.kind === 'switch') r.write(draft, true);
		}
		const copy = row('quickTools-copy');
		if (copy.kind === 'switch') copy.write(draft, false);
		expect(draft.quickTools).toEqual(['highlight', 'underline', 'bookmark']);
	});

	it('keeps the quick tools chosen while their bar is off, and offers them only while it is on', () => {
		const draft = toDraft(STORED);
		const bar = row('quickBar');
		if (bar.kind !== 'switch') throw new Error('quickBar is not a switch');
		expect(row('quickTools-copy').disabled?.(draft)).toBe(false);
		bar.write(draft, false);
		expect(row('quickTools-copy').disabled?.(draft)).toBe(true);
		expect(toInput(draft)).toMatchObject({ quickBar: false, quickTools: ['highlight', 'copy'] });
	});

	it('switches each web lookup on and off by itself, in the menu’s order, and picks their language', () => {
		const draft = toDraft(STORED);
		const lookup = (id: string) => {
			const r = row(`webLookups-${id}`);
			if (r.kind !== 'switch') throw new Error(`${id} is not a switch`);
			return r;
		};
		expect(lookup('jstor').read(draft)).toBe(true);
		expect(lookup('deepl').read(draft)).toBe(false);
		lookup('jstor').write(draft, false);
		lookup('wikipedia').write(draft, true);
		lookup('deepl').write(draft, true);
		expect(toInput(draft).webLookups).toEqual(['deepl', 'google', 'wikipedia']);
		// The language: the system's, or one of the list.
		const language = row('lookupLanguage');
		if (language.kind !== 'choice') throw new Error('lookupLanguage is not a dropdown');
		expect(language.options[0]?.value).toBe('system');
		language.write(draft, 'zh-TW');
		language.write(draft, 'klingon');
		expect(toInput(draft).lookupLanguage).toBe('zh-TW');
	});

	it('offers to restore the defaults and to check for updates with buttons, not values', () => {
		for (const id of [RESET_ROW, CHECK_UPDATES_ROW]) {
			const action = row(id);
			expect(action.kind, id).toBe('action');
			expect('key' in action, id).toBe(false);
		}
	});

	it('sends the shortcuts as its own copy', () => {
		const draft = toDraft(STORED);
		const input = toInput(draft);
		expect(input.shortcuts).toEqual({ save: ['Ctrl+Alt+S'], copy: [] });
		expect(input.shortcuts).not.toBe(draft.shortcuts);
	});

	it('ignores a choice that is not offered', () => {
		const draft = toDraft(STORED);
		const theme = row('appearance');
		if (theme.kind !== 'segments') throw new Error('appearance is not a pill of segments');
		expect(theme.options.map((o) => o.value)).toEqual(['system', 'light', 'dark']);
		theme.write(draft, 'sepia');
		expect(draft.appearance).toBe('system');
		theme.write(draft, 'dark');
		expect(draft.appearance).toBe('dark');
	});
});
