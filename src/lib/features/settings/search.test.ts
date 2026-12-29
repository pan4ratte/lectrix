import { describe, expect, it } from 'vitest';

import { SETTING_GROUPS, type Draft } from './schema.ts';
import { findSettings, marked, words } from './search.ts';

/** What the rows' notes and the shortcuts read of the settings. */
const draft = { shortcuts: {}, defaultAuthor: 'ada', presetColors: {} } as unknown as Draft;

const found = (query: string) =>
	findSettings(query, draft).flatMap((g) => g.hits.map((h) => ('setting' in h.target ? h.target.setting : h.target.command)));

describe('the search of Settings', () => {
	it('finds nothing with nothing typed, or nothing that has every word', () => {
		expect(findSettings('  ', draft)).toEqual([]);
		expect(found('toolbar zebra')).toEqual([]);
	});

	it('finds a setting by its name, its note, its keywords and its options, whatever the case', () => {
		expect(found('TOOLTIP delay')).toEqual(['tooltipDelayMs']);
		expect(found('keep their hue')).toEqual(['darkThemeInvert']);
		expect(found('javascript')).toEqual(['runFormScripts']);
		expect(found('two pages, continuous')).toContain('scrollMode');
		expect(found('floating')).toContain('toolbarPlace');
		expect(found('grayscale')).toEqual(['pageAdjustments-grayscale']);
		expect(found('restore colors')).toEqual(['resetPresetColors']);
	});

	it('finds the members of a section by what it is about', () => {
		expect(found('smooth')).toEqual(['smoothZoom', 'smoothPageTurn', 'smoothSearchScroll', 'smoothBookmarkScroll', 'smoothAnnotationScroll']);
	});

	it('finds the certificates, and commands by their name', () => {
		expect(found('trusted certificates')).toContain('trustedCertificates');
		const save = findSettings('save', draft).find((g) => g.id === 'shortcuts');
		expect(save?.hits.map((h) => h.target)).toContainEqual({ command: 'save' });
	});

	it('gives results by group, in the dialog’s order', () => {
		const order = SETTING_GROUPS.map((g) => g.id);
		const groups = findSettings('page', draft).map((g) => g.id);
		expect(groups.length).toBeGreaterThan(1);
		expect(groups).toEqual(order.filter((id) => groups.includes(id)));
	});

	it('marks the words in a text, and takes them as plain text', () => {
		expect(marked('Show where a link leads', words('LINK show'))).toEqual([
			{ text: 'Show', hit: true },
			{ text: ' where a ', hit: false },
			{ text: 'link', hit: true },
			{ text: ' leads', hit: false }
		]);
		expect(marked('Restore defaults (all)', words('(all)')).at(-1)).toEqual({ text: '(all)', hit: true });
		expect(marked('Theme', [])).toEqual([{ text: 'Theme', hit: false }]);
	});
});
