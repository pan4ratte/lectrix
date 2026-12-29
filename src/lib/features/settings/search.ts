// The search of Settings (section 6.6): the settings, and the commands of Shortcuts, whose
// name, note or keywords have every word typed, group by group in the dialog's order.
import { SHORTCUT_GROUPS, displayShortcut, keysOf } from '#lib/shortcuts.ts';

import { SETTING_GROUPS, type Draft, type SettingRow, type SettingSection } from './schema.ts';

export interface Hit {
	/** The group it is in. */
	group: string;
	/** What to go to: a row's or the certificates' element (`setting-<id>`), or a command's
	 * row in Shortcuts. */
	target: { setting: string } | { command: string };
	label: string;
	/** Its section, or a command's menu. */
	section: string;
	note: string;
}

export interface HitGroup {
	id: string;
	label: string;
	hits: Hit[];
}

/** The words of a query, in lower case and spelt as Lectrix spells them. */
export const words = (query: string) =>
	query.toLowerCase().replaceAll('color', 'colour').replaceAll('gray', 'grey').split(/\s+/).filter(Boolean);

/** Each part of `text`, and whether it is one of the words. */
export function marked(text: string, of: readonly string[]): { text: string; hit: boolean }[] {
	if (of.length === 0) return [{ text, hit: false }];
	// The longest first, so that of "link" and "links" the whole word is marked.
	const escaped = [...of].sort((a, b) => b.length - a.length).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
	return text
		.split(new RegExp(`(${escaped.join('|')})`, 'gi'))
		.map((part, i) => ({ text: part, hit: i % 2 === 1 }))
		.filter((part) => part.text !== '');
}

function noteOf(row: SettingRow, draft: Draft): string {
	return (typeof row.description === 'function' ? row.description(draft) : row.description) ?? '';
}

function rowText(row: SettingRow, section: SettingSection, draft: Draft): string {
	const options = row.kind === 'choice' || row.kind === 'segments' ? row.options.map((o) => o.label).join(' ') : '';
	return `${row.label} ${noteOf(row, draft)} ${row.keywords ?? ''} ${section.keywords ?? ''} ${options}`;
}

export function findSettings(query: string, draft: Draft): HitGroup[] {
	const of = words(query);
	if (of.length === 0) return [];
	const has = (text: string) => {
		const lower = text.toLowerCase();
		return of.every((w) => lower.includes(w));
	};
	return SETTING_GROUPS.map((g) => {
		const hits: Hit[] = g.sections.flatMap((s) =>
			[...s.rows, ...(s.action ? [s.action] : [])]
				.filter((r) => has(rowText(r, s, draft)))
				.map((r) => ({ group: g.id, target: { setting: r.id }, label: r.label, section: s.title, note: noteOf(r, draft) }))
		);
		if (g.panel?.kind === 'certificates' && has('Trusted certificates signatures trust')) {
			hits.push({ group: g.id, target: { setting: 'trustedCertificates' }, label: 'Trusted certificates', section: g.label, note: '' });
		}
		if (g.panel?.kind === 'shortcuts') {
			for (const menu of SHORTCUT_GROUPS) {
				for (const c of menu.commands) {
					const keys = keysOf(c.command, draft.shortcuts).map((k) => displayShortcut(k)).join(', ');
					if (has(`${c.label} ${keys} shortcut`)) {
						hits.push({ group: g.id, target: { command: c.command }, label: c.label, section: menu.title, note: keys });
					}
				}
			}
		}
		return { id: g.id, label: g.label, hits };
	}).filter((g) => g.hits.length > 0);
}
