// What the Settings dialog shows (section 6.6): groups, listed as tabs down its left side,
// each holding sections of rows, one setting per row, a section to a card. The dialog renders
// this list and nothing else, and its search looks through it (search.ts), so a new setting
// is a field in Rust's `Settings` plus one row here.
//
// Notes (`description`) say what the label can't, on one line if they can, and are left out
// when it says it all. `keywords` are words someone may search by that neither has.
//
// A row reads and writes its value on the dialog's draft (`read` and `write`), so one setting
// can show as several rows (each quick tool is a switch) and a two-value setting can show as
// a switch (the floating toolbar's visibility). Booleans, and choices between "the usual" and
// one alternative, are switches; switches that are members of one set (the quick tools, the
// websites) are tick boxes in a grid (`tick`); choices between peers are dropdowns, or a pill
// of segments. The toolbar's place and the colour panel's presets are rows of their own kinds.
import {
	BookOpen,
	FileBadge,
	Highlighter,
	Keyboard,
	Monitor,
	Moon,
	Palette,
	PanelBottom,
	SlidersHorizontal,
	Sun,
	TextSearch
} from '@lucide/svelte';
import type { Component } from 'svelte';

import { APP_NAME } from '#lib/config.ts';
import { MAX_TIP_DELAY_MS } from '#lib/features/annotations/bars.ts';
import { DPI_PRESETS } from '#lib/features/export/export.ts';
import { DATE_FORMATS, dateFormatLabel } from '#lib/features/fillsign/fillsign.ts';
import { QUICK_TOOLS } from '#lib/features/annotations/tools.ts';
import { timeServerProblem } from '#lib/features/signatures/signing.ts';
import { LOOKUP_LANGUAGES, LOOKUP_SITES, SYSTEM_LANGUAGE, systemLanguageName, type LookupSite } from '#lib/features/viewer/lookups.ts';
import { ADJUST_MAX, ADJUST_MIN, ADJUST_STEP, SEPIA_MAX, isAdjusted } from '#lib/features/viewer/adjustments.ts';
import type {
	Appearance,
	PageAdjustments,
	QuickTool,
	ScrollMode,
	Settings,
	SettingsInput,
	ToolbarDock,
	ToolbarPosition
} from '#lib/ipc/index.ts';
import { PLATFORM, type Platform } from '#lib/platform.ts';

/** The dialog's working copy: the stored settings, with `author` empty when it is the default. */
export type Draft = Settings;

type KeyOf<V> = { [K in keyof SettingsInput]: SettingsInput[K] extends V ? K : never }[keyof SettingsInput];

type Icon = Component<{ size?: number; 'aria-hidden'?: boolean | 'true' }>;

interface RowText {
	/** Unique in the dialog; the control's element id is `setting-<id>`. */
	id: string;
	label: string;
	/** Shown before the label: what the setting puts on screen (a quick tool's button). */
	icon?: Icon;
	description?: string | ((draft: Draft) => string);
	/** Words to find it by that its label and description don't have. */
	keywords?: string;
	/** Shown, but not changeable, while another setting makes it moot. */
	disabled?: (draft: Draft) => boolean;
}

interface RowBase extends RowText {
	/** The setting it changes, for the test that every setting has a row. */
	key: keyof SettingsInput;
}

/** Something to do, not a value: a button, which the dialog acts on by the row's id. */
export interface ActionRow extends RowText {
	kind: 'action';
	button: string;
	/** It can't be undone: the button's text is in the destructive colour. */
	danger?: boolean;
	/** The version running stands after its label. */
	showsVersion?: boolean;
}

/** Where the annotation toolbar is: docked at a side of the pages, or floating over them. */
export type ToolbarPlace = ToolbarDock | 'floating';

export const TOOLBAR_PLACES: readonly { value: ToolbarPlace; label: string }[] = [
	{ value: 'top', label: 'Top' },
	{ value: 'left', label: 'Left' },
	{ value: 'right', label: 'Right' },
	{ value: 'floating', label: 'Floating' }
];

export type SettingRow =
	| (RowBase & {
			kind: 'switch';
			/** One of a set: a tick box in a grid with the others, in place of a row, under
			 * `column`'s name where the set has kinds. */
			tick?: { column?: string };
			read: (d: Draft) => boolean;
			write: (d: Draft, on: boolean) => void;
	  })
	| (RowBase & {
			kind: 'choice';
			options: readonly { value: string; label: string }[];
			read: (d: Draft) => string;
			write: (d: Draft, value: string) => void;
	  })
	| (RowBase & {
			/** A few peers, all shown: one pill with a segment each. */
			kind: 'segments';
			options: readonly { value: string; label: string; icon?: Icon }[];
			read: (d: Draft) => string;
			write: (d: Draft, value: string) => void;
	  })
	| ActionRow
	| (RowBase & {
			/** Where the annotation toolbar is, docked or floating: a picture of each. It is
			 * two settings, the second in `with`. */
			kind: 'places';
			with: keyof SettingsInput;
			read: (d: Draft) => ToolbarPlace;
			write: (d: Draft, value: ToolbarPlace) => void;
	  })
	| (RowBase & {
			kind: 'text';
			placeholder?: (d: Draft) => string;
			/** What is wrong with what is typed, said under the setting; null for nothing. */
			problem?: (d: Draft) => string | null;
			maxLength: number;
			read: (d: Draft) => string;
			write: (d: Draft, value: string) => void;
	  })
	| (RowBase & {
			/** The colour panel's presets, each changeable. */
			kind: 'presets';
			read: (d: Draft) => Readonly<Record<number, string>>;
			write: (d: Draft, value: Record<number, string>) => void;
	  })
	| (RowBase & {
			kind: 'range';
			min: number;
			max: number;
			step: number;
			/** The value as shown beside the slider and read out by screen readers. */
			format: (value: number) => string;
			read: (d: Draft) => number;
			write: (d: Draft, value: number) => void;
	  });

export interface SettingSection {
	title: string;
	description?: string;
	/** Words to find all its rows by. */
	keywords?: string;
	/** Puts its settings back, from the section's title; offered while something is changed. */
	action?: ActionRow;
	/** A small page beside the rows shows what they do. */
	preview?: boolean;
	rows: SettingRow[];
}

export interface SettingGroup {
	id: string;
	label: string;
	icon: Icon;
	sections: SettingSection[];
	/** A group the dialog shows with a panel of its own instead of rows, and the setting
	 * that panel changes (the trusted certificates are not one: Rust keeps them apart). */
	panel?: { kind: 'shortcuts'; key: keyof SettingsInput } | { kind: 'certificates' };
}

type Extra = Pick<RowBase, 'description' | 'disabled' | 'keywords'>;

/** A tick box for a boolean setting that is one of a set. */
function tick(key: KeyOf<boolean>, label: string): SettingRow {
	return { kind: 'switch', id: key, key, label, tick: {}, read: (d) => d[key], write: (d, on) => (d[key] = on) };
}

/** A switch for a boolean setting. */
function toggle(key: KeyOf<boolean>, label: string, extra: Extra = {}): SettingRow {
	return { kind: 'switch', id: key, key, label, ...extra, read: (d) => d[key], write: (d, on) => (d[key] = on) };
}

/** A switch for a setting with two values: off is the usual one. */
function toggleBetween<K extends KeyOf<string>>(
	key: K,
	off: SettingsInput[K],
	on: SettingsInput[K],
	label: string,
	extra: Extra = {}
): SettingRow {
	return {
		kind: 'switch',
		id: key,
		key,
		label,
		...extra,
		read: (d) => d[key] === on,
		write: (d, value) => ((d as SettingsInput)[key] = value ? on : off)
	};
}

/** A dropdown for a setting with several values. */
function choice<K extends KeyOf<string>>(
	key: K,
	label: string,
	options: readonly { value: SettingsInput[K]; label: string }[],
	extra: Extra = {}
): SettingRow {
	return {
		kind: 'choice',
		id: key,
		key,
		label,
		options,
		...extra,
		read: (d) => d[key],
		write: (d, value) => {
			const option = options.find((o) => o.value === value);
			if (option) (d as SettingsInput)[key] = option.value;
		}
	};
}

/** One pill with a segment per value, for a setting with a few. */
function segments<K extends KeyOf<string>>(
	key: K,
	label: string,
	options: readonly { value: SettingsInput[K]; label: string; icon?: Icon }[],
	extra: Extra = {}
): SettingRow {
	return {
		kind: 'segments',
		id: key,
		key,
		label,
		options,
		...extra,
		read: (d) => d[key],
		write: (d, value) => {
			const option = options.find((o) => o.value === value);
			if (option) (d as SettingsInput)[key] = option.value;
		}
	};
}

/** A tick box per quick tool, writing the chosen ones in the bar's order. */
function quickTool(tool: QuickTool, label: string, icon: Icon): SettingRow {
	return {
		kind: 'switch',
		id: `quickTools-${tool}`,
		key: 'quickTools',
		label,
		icon,
		tick: {},
		disabled: (d) => !d.quickBar,
		read: (d) => d.quickTools.includes(tool),
		write: (d, on) => {
			const chosen = new Set(d.quickTools);
			if (on) chosen.add(tool);
			else chosen.delete(tool);
			d.quickTools = QUICK_TOOLS.map((t) => t.id).filter((id) => chosen.has(id));
		}
	};
}

/** What each kind of website is for, over its tick boxes. */
const LOOKUP_COLUMNS: Record<LookupSite['group'], string> = { translate: 'Translate', search: 'Search', scholar: 'Research' };

/** A tick box per website the right-click menu of selected text looks the text up on. */
function lookupSite(site: LookupSite): SettingRow {
	return {
		kind: 'switch',
		id: `webLookups-${site.id}`,
		key: 'webLookups',
		label: site.name,
		tick: { column: LOOKUP_COLUMNS[site.group] },
		read: (d) => d.webLookups.includes(site.id),
		write: (d, on) => {
			const chosen = new Set(d.webLookups);
			if (on) chosen.add(site.id);
			else chosen.delete(site.id);
			d.webLookups = LOOKUP_SITES.map((s) => s.id).filter((id) => chosen.has(id));
		}
	};
}

/** What the rows that follow the system say of it, on each. */
const SYSTEM_WORDS: Record<Platform, { theme: string; motion: string; userName: string }> = {
	windows: {
		theme: 'System follows Windows.',
		motion: 'Off while animations are turned off in Windows.',
		userName: 'your Windows user name'
	},
	macos: {
		theme: 'System follows macOS.',
		motion: 'Off while Reduce motion is on in macOS.',
		userName: 'your user name'
	},
	linux: {
		theme: 'System follows your desktop’s theme.',
		motion: 'Off while your desktop has animations turned off.',
		userName: 'your user name'
	}
};
const SYSTEM = SYSTEM_WORDS[PLATFORM];

/** A slider for one of the visual adjustments every document is shown with. */
function adjustment(part: 'brightness' | 'contrast' | 'sepia', label: string, min: number, max: number, extra: Extra = {}): SettingRow {
	return {
		kind: 'range',
		id: `pageAdjustments-${part}`,
		key: 'pageAdjustments',
		label,
		...extra,
		min,
		max,
		step: ADJUST_STEP,
		format: (value) => `${value}%`,
		read: (d) => d.pageAdjustments[part],
		write: (d, value) => (d.pageAdjustments = { ...d.pageAdjustments, [part]: value })
	};
}

/** A switch for one of them. */
function adjustmentSwitch(part: 'invert' | 'grayscale', label: string, extra: Extra = {}): SettingRow {
	return {
		kind: 'switch',
		id: `pageAdjustments-${part}`,
		key: 'pageAdjustments',
		label,
		...extra,
		read: (d) => d.pageAdjustments[part],
		write: (d, on) => (d.pageAdjustments = { ...d.pageAdjustments, [part]: on })
	};
}

/** The id of the row that restores the defaults. */
export const RESET_ROW = 'resetSettings';
/** The id of the row that shows every document as it is again. */
export const RESET_ADJUSTMENTS_ROW = 'resetPageAdjustments';
/** The id of the row that puts the default preset colours back. */
export const RESET_COLORS_ROW = 'resetPresetColors';
/** The id of the row that checks for updates now, as the Help menu does. */
export const CHECK_UPDATES_ROW = 'checkForUpdatesNow';

export const SETTING_GROUPS: readonly SettingGroup[] = [
	{
		id: 'general',
		label: 'General',
		icon: SlidersHorizontal,
		sections: [
			{
				title: 'Opening files',
				rows: [
					choice(
						'scrollMode',
						'Page display',
						[
							{ value: 'document', label: 'As the document asks' },
							{ value: 'singlePage', label: 'Single page' },
							{ value: 'singlePageContinuous', label: 'Single page, continuous' },
							{ value: 'twoPage', label: 'Two pages' },
							{ value: 'twoPageContinuous', label: 'Two pages, continuous' }
						] satisfies { value: ScrollMode; label: string }[],
						{ description: 'View > Page display changes the open document.', keywords: 'layout scroll mode' }
					),
					toggle('pdfaReadOnly', 'Open PDF/A files as read-only', {
						description: 'These archive files stay protected until you choose Enable editing.',
						keywords: 'pdfa protected'
					})
				]
			},
			{
				title: 'Updates',
				rows: [
					toggle('checkForUpdates', 'Check for updates once a day', {
						description: 'From GitHub. Nothing about you or your files is sent.',
						keywords: 'automatically new version'
					}),
					{
						kind: 'action',
						id: CHECK_UPDATES_ROW,
						label: APP_NAME,
						showsVersion: true,
						// The update dialog waits for Settings to close.
						description: 'Checking closes Settings.',
						keywords: 'check for updates now version',
						button: 'Check now'
					}
				]
			},
			{
				title: 'Reset',
				rows: [
					{
						kind: 'action',
						id: RESET_ROW,
						label: 'Restore default settings',
						description: 'Shortcuts and your author name too. Recent files and panes stay.',
						keywords: 'reset',
						button: 'Restore defaults…',
						danger: true
					}
				]
			}
		]
	},
	{
		id: 'appearance',
		label: 'Appearance',
		icon: Palette,
		sections: [
			{
				title: 'Window',
				rows: [
					segments(
						'appearance',
						'Theme',
						[
							{ value: 'system', label: 'System', icon: Monitor },
							{ value: 'light', label: 'Light', icon: Sun },
							{ value: 'dark', label: 'Dark', icon: Moon }
						] satisfies { value: Appearance; label: string; icon: Icon }[],
						{ description: SYSTEM.theme, keywords: 'dark light mode colours' }
					),
					toggleBetween('startLayout', 'adaptive', 'oneColumn', 'Keep recent files below the tools', {
						description: 'On the start screen. When off, a wide window shows them beside the tools.'
					})
				]
			},
			{
				title: 'Visual adjustments',
				description: 'For every document without adjustments of its own. Files are never changed.',
				keywords: 'visual adjustments pages',
				preview: true,
				action: {
					kind: 'action',
					id: RESET_ADJUSTMENTS_ROW,
					label: 'Reset visual adjustments',
					button: 'Reset',
					disabled: (d) => !isAdjusted(d.pageAdjustments)
				},
				rows: [
					adjustment('brightness', 'Brightness', ADJUST_MIN, ADJUST_MAX),
					adjustment('contrast', 'Contrast', ADJUST_MIN, ADJUST_MAX),
					adjustment('sepia', 'Sepia', 0, SEPIA_MAX, { keywords: 'old paper tone e-book' }),
					adjustmentSwitch('invert', 'Invert colours', { keywords: 'dark pages night' }),
					adjustmentSwitch('grayscale', 'Greyscale', { keywords: 'black and white' })
				]
			},
			{
				title: 'Extra in the dark theme',
				description: 'Added to the adjustments above, so that white pages don’t glare.',
				keywords: 'dark theme visual adjustments pages',
				rows: [
					{
						kind: 'range',
						id: 'darkThemeSepia',
						key: 'darkThemeSepia',
						label: 'Sepia',
						min: 0,
						max: SEPIA_MAX,
						step: ADJUST_STEP,
						format: (value) => `${value}%`,
						read: (d) => d.darkThemeSepia,
						write: (d, value) => (d.darkThemeSepia = value)
					},
					toggle('darkThemeInvert', 'Invert colours', { description: 'Dark pages with light text. Colours keep their hue.' })
				]
			}
		]
	},
	{
		id: 'reading',
		label: 'Reading',
		icon: BookOpen,
		sections: [
			{
				title: 'Text and links',
				rows: [
					toggle('selectionHandles', 'Show handles on selected text', { description: 'Without them, you can still drag the ends.' }),
					toggle('highlightLinks', 'Highlight the link under the pointer'),
					toggle('linkPreviews', 'Show where a link leads', { description: 'A tooltip names the page or the web address.' }),
					{
						kind: 'range',
						id: 'tooltipDelayMs',
						key: 'tooltipDelayMs',
						label: 'Tooltip delay',
						description: 'For links and comments.',
						min: 0,
						max: MAX_TIP_DELAY_MS,
						step: 100,
						format: (ms) => `${(ms / 1000).toFixed(1)} s`,
						read: (d) => d.tooltipDelayMs,
						write: (d, ms) => (d.tooltipDelayMs = ms)
					}
				]
			},
			{
				title: 'Search',
				keywords: 'search find',
				rows: [
					toggle('searchMarkers', 'Mark matches beside the scrollbar'),
					toggle('searchFollowsView', 'Match counter follows the page', {
						description: 'Next and Previous continue from the matches on screen.'
					})
				]
			},
			{
				title: 'Glide smoothly to',
				description: SYSTEM.motion,
				keywords: 'smooth scrolling zooming motion animation',
				rows: [
					tick('smoothZoom', 'New zoom levels'),
					tick('smoothPageTurn', 'Next and previous page'),
					tick('smoothSearchScroll', 'Search results'),
					tick('smoothBookmarkScroll', 'Bookmarks and links'),
					tick('smoothAnnotationScroll', 'Annotations in the list')
				]
			},
			{
				title: 'Presentation',
				keywords: 'presentation slides',
				rows: [
					toggle('presenterView', 'Presenter view on a second screen', {
						description: 'Pages show there. This screen has your notes, the next page and a timer.'
					}),
					toggle('presentationTransitions', 'Play page transitions', { description: 'When the document has them.' }),
					toggle('presentationTiming', 'Turn pages automatically', { description: 'When the document sets a time for each page.' })
				]
			},
			{
				title: 'Copy page as image',
				keywords: 'copy page as image snapshot dpi',
				rows: [
					{
						kind: 'choice',
						id: 'copyImageDpi',
						key: 'copyImageDpi',
						label: 'Resolution',
						description: '150 dpi suits documents and slides, 300 dpi printing.',
						options: DPI_PRESETS.map((dpi) => ({ value: String(dpi), label: `${dpi} dpi` })),
						read: (d) => String(d.copyImageDpi),
						write: (d, value) => {
							const dpi = DPI_PRESETS.find((p) => String(p) === value);
							if (dpi) d.copyImageDpi = dpi;
						}
					}
				]
			}
		]
	},
	{
		id: 'lookup',
		label: 'Look up',
		icon: TextSearch,
		sections: [
			{
				title: 'Websites',
				description: 'Offered when you right-click selected text. Your browser opens the website and sends it the text.',
				keywords: 'look up websites web translate search',
				rows: LOOKUP_SITES.map(lookupSite)
			},
			{
				title: 'Language and length',
				keywords: 'look up websites web',
				rows: [
					{
						kind: 'choice',
						id: 'lookupLanguage',
						key: 'lookupLanguage',
						label: 'Translate into',
						description: 'Also sets which Wikipedia is searched.',
						keywords: 'language',
						options: [{ value: SYSTEM_LANGUAGE, label: `System language (${systemLanguageName()})` }, ...LOOKUP_LANGUAGES],
						read: (d) => d.lookupLanguage,
						write: (d, value) => {
							if (value === SYSTEM_LANGUAGE || LOOKUP_LANGUAGES.some((l) => l.value === value)) d.lookupLanguage = value;
						}
					},
					toggle('lookupShortenedNotice', 'Tell me when text was too long', {
						description: 'Websites take only so much. A notice says when only the start was sent.'
					})
				]
			}
		]
	},
	{
		id: 'annotations',
		label: 'Annotations',
		icon: Highlighter,
		sections: [
			{
				title: 'Author',
				rows: [
					{
						kind: 'text',
						id: 'author',
						key: 'author',
						label: 'Your name',
						description: `Shown on annotations you add. Leave empty to use ${SYSTEM.userName}.`,
						keywords: 'author',
						placeholder: (d) => d.defaultAuthor,
						maxLength: 200,
						read: (d) => d.author,
						write: (d, value) => (d.author = value)
					}
				]
			},
			{
				title: 'New annotations',
				rows: [
					toggle('openCommentAfterMarkup', 'Open a comment after marking text', {
						description: 'After a highlight, underline, strikeout or squiggly underline.',
						keywords: 'note'
					}),
					toggle('rememberAnnotationStyle', 'Remember the last colour and opacity', {
						description: `When off, the defaults return each time ${APP_NAME} starts.`
					})
				]
			},
			{
				title: 'Colours',
				action: {
					kind: 'action',
					id: RESET_COLORS_ROW,
					label: 'Restore colours',
					keywords: 'preset defaults reset',
					button: 'Restore colours',
					disabled: (d) => Object.keys(d.presetColors).length === 0
				},
				rows: [
					{
						kind: 'presets',
						id: 'presetColors',
						key: 'presetColors',
						label: 'Preset colours',
						description: 'Offered by every tool. Click one to change it.',
						read: (d) => d.presetColors,
						write: (d, value) => (d.presetColors = value)
					},
					toggle('colorPanelOnHover', 'Show colours on hover', { description: 'When off, click the colour button to see them.' })
				]
			},
			{
				title: 'Annotation list',
				rows: [
					toggle('rememberAnnotationSort', 'Use the same sort for every document', {
						description: 'When off, each document starts sorted by page.',
						keywords: 'annotation list order'
					})
				]
			}
		]
	},
	{
		id: 'toolbars',
		label: 'Toolbars',
		icon: PanelBottom,
		sections: [
			{
				title: 'Annotation toolbar',
				rows: [
					{
						kind: 'places',
						id: 'toolbarPlace',
						key: 'toolbarStyle',
						with: 'toolbarDock',
						label: 'Annotation toolbar',
						keywords: 'position placement docked floating top left right',
						read: (d) => (d.toolbarStyle === 'panel' ? d.toolbarDock : 'floating'),
						write: (d, place) => {
							d.toolbarStyle = place === 'floating' ? 'floating' : 'panel';
							// Floating keeps where it was docked.
							if (place !== 'floating') d.toolbarDock = place;
						}
					}
				]
			},
			{
				// Changeable while the toolbar is docked too, since full screen floats it.
				title: 'When it floats',
				description: 'In full screen it always floats.',
				keywords: 'annotation toolbar floating full screen',
				rows: [
					segments('toolbarPosition', 'Edge of the window', [
						{ value: 'bottom', label: 'Bottom' },
						{ value: 'top', label: 'Top' },
						{ value: 'left', label: 'Left' },
						{ value: 'right', label: 'Right' }
					] satisfies { value: ToolbarPosition; label: string }[]),
					toggleBetween('toolbarVisibility', 'always', 'onHover', 'Show only when the pointer is near', {
						description: 'It also shows for keyboard focus, and briefly after you pick a tool.',
						keywords: 'hide'
					})
				]
			},
			{
				title: 'Quick tools',
				keywords: 'quick tools selected text',
				rows: [toggle('quickBar', 'Show quick tools over selected text'), ...QUICK_TOOLS.map((t) => quickTool(t.id, t.label, t.icon))]
			}
		]
	},
	{
		id: 'forms',
		label: 'Forms and signatures',
		icon: FileBadge,
		sections: [
			{
				title: 'Filling in forms',
				rows: [
					toggle('highlightFields', 'Highlight form fields', { description: 'Required fields get an outline.' }),
					toggle('runFormScripts', 'Run scripts in forms', {
						description:
							'They check entries, add up totals and show or hide fields. They can’t send the form or open files, and a web page opens only if you agree.',
						keywords: 'javascript'
					}),
					choice(
						'fillSignDateFormat',
						'Date in Fill & Sign',
						DATE_FORMATS.map((f) => ({ value: f, label: dateFormatLabel(f) })),
						{ description: 'How Add date writes today’s date.', keywords: 'format' }
					)
				]
			},
			{
				title: 'Checking signatures',
				rows: [
					toggle('checkCertificatesOnline', 'Ask issuers if a certificate was withdrawn', {
						description:
							'The issuer sees your internet address and which certificate it is, never the document. Only trusted issuers are asked.',
						keywords: 'revoked online signature'
					})
				]
			},
			{
				title: 'Signing',
				rows: [
					{
						kind: 'text',
						id: 'timeServer',
						key: 'timeServer',
						label: 'Time server',
						description:
							'Proves when you signed, so that the signature outlasts your certificate. Used when the certificate names no server; it gets only a hash.',
						keywords: 'timestamp signature',
						placeholder: () => 'None',
						problem: (d) => timeServerProblem(d.timeServer),
						maxLength: 500,
						read: (d) => d.timeServer,
						write: (d, value) => (d.timeServer = value)
					}
				]
			}
		],
		panel: { kind: 'certificates' }
	},
	{
		id: 'shortcuts',
		label: 'Shortcuts',
		icon: Keyboard,
		sections: [],
		panel: { kind: 'shortcuts', key: 'shortcuts' }
	}
];

function copyShortcuts(shortcuts: Settings['shortcuts']): Settings['shortcuts'] {
	return Object.fromEntries(Object.entries(shortcuts).map(([command, keys]) => [command, [...keys]]));
}

/** What `setSettings` takes, from the draft. */
export function toInput(d: Draft): SettingsInput {
	return {
		author: d.author.trim(),
		appearance: d.appearance,
		scrollMode: d.scrollMode,
		toolbarStyle: d.toolbarStyle,
		toolbarDock: d.toolbarDock,
		toolbarPosition: d.toolbarPosition,
		toolbarVisibility: d.toolbarVisibility,
		startLayout: d.startLayout,
		quickBar: d.quickBar,
		quickTools: [...d.quickTools],
		webLookups: [...d.webLookups],
		lookupLanguage: d.lookupLanguage,
		lookupShortenedNotice: d.lookupShortenedNotice,
		checkForUpdates: d.checkForUpdates,
		checkCertificatesOnline: d.checkCertificatesOnline,
		timeServer: d.timeServer.trim(),
		smoothZoom: d.smoothZoom,
		smoothAnnotationScroll: d.smoothAnnotationScroll,
		smoothPageTurn: d.smoothPageTurn,
		smoothBookmarkScroll: d.smoothBookmarkScroll,
		smoothSearchScroll: d.smoothSearchScroll,
		searchMarkers: d.searchMarkers,
		searchFollowsView: d.searchFollowsView,
		tooltipDelayMs: Number(d.tooltipDelayMs),
		openCommentAfterMarkup: d.openCommentAfterMarkup,
		rememberAnnotationStyle: d.rememberAnnotationStyle,
		rememberAnnotationSort: d.rememberAnnotationSort,
		annotationSort: { ...d.annotationSort },
		selectionHandles: d.selectionHandles,
		pdfaReadOnly: d.pdfaReadOnly,
		highlightLinks: d.highlightLinks,
		linkPreviews: d.linkPreviews,
		highlightFields: d.highlightFields,
		runFormScripts: d.runFormScripts,
		fillSignDateFormat: d.fillSignDateFormat,
		presentationTransitions: d.presentationTransitions,
		presentationTiming: d.presentationTiming,
		presenterView: d.presenterView,
		copyImageDpi: d.copyImageDpi,
		pageAdjustments: { ...d.pageAdjustments } satisfies PageAdjustments,
		darkThemeSepia: Number(d.darkThemeSepia),
		darkThemeInvert: d.darkThemeInvert,
		colorPanelOnHover: d.colorPanelOnHover,
		presetColors: { ...d.presetColors },
		shortcuts: copyShortcuts(d.shortcuts)
	};
}

/** The draft for stored settings: the author left empty when it is the Windows user name. */
export function toDraft(s: Settings): Draft {
	return {
		...s,
		quickTools: [...s.quickTools],
		webLookups: [...s.webLookups],
		presetColors: { ...s.presetColors },
		pageAdjustments: { ...s.pageAdjustments },
		annotationSort: { ...s.annotationSort },
		shortcuts: copyShortcuts(s.shortcuts),
		author: s.author === s.defaultAuthor ? '' : s.author
	};
}
