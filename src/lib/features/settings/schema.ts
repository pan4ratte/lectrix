// What the Settings dialog shows (section 6.6): groups, listed as tabs down its left side,
// each holding sections of rows, one setting per row. The dialog renders this list and
// nothing else, so a new setting is a field in Rust's `Settings` plus one row here.
//
// A row reads and writes its value on the dialog's draft (`read` and `write`), so one setting
// can show as several rows (each quick tool is a switch) and a two-value setting can show as
// a switch (the floating toolbar's visibility). Booleans, and choices between "the usual" and
// one alternative, are switches; choices between peers are dropdowns. The colour panel's
// presets are a row of their own kind.
import { BookOpen, FileBadge, Highlighter, Keyboard, Monitor, Moon, Palette, PanelBottom, SlidersHorizontal, Sun } from '@lucide/svelte';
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
	ToolbarPosition,
	ToolbarStyle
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
	/** Shown, but not changeable, while another setting makes it moot. */
	disabled?: (draft: Draft) => boolean;
}

interface RowBase extends RowText {
	/** The setting it changes, for the test that every setting has a row. */
	key: keyof SettingsInput;
}

export type SettingRow =
	| (RowBase & { kind: 'switch'; read: (d: Draft) => boolean; write: (d: Draft, on: boolean) => void })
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
	| (RowText & {
			/** Something to do, not a value: a button, which the dialog acts on by the row's id. */
			kind: 'action';
			button: string;
			/** It can't be undone: the button is in the destructive colour. */
			danger?: boolean;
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
	/** Untitled sections run on from the group's title. */
	title?: string;
	description?: string;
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

type Extra = Pick<RowBase, 'description' | 'disabled'>;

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

/** A switch per quick tool, writing the chosen ones in the bar's order. */
function quickTool(tool: QuickTool, label: string, icon: Icon): SettingRow {
	return {
		kind: 'switch',
		id: `quickTools-${tool}`,
		key: 'quickTools',
		label,
		icon,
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

/** A switch per website the right-click menu of selected text looks the text up on. */
function lookupSite(site: LookupSite): SettingRow {
	return {
		kind: 'switch',
		id: `webLookups-${site.id}`,
		key: 'webLookups',
		label: site.label,
		read: (d) => d.webLookups.includes(site.id),
		write: (d, on) => {
			const chosen = new Set(d.webLookups);
			if (on) chosen.add(site.id);
			else chosen.delete(site.id);
			d.webLookups = LOOKUP_SITES.map((s) => s.id).filter((id) => chosen.has(id));
		}
	};
}

const docked = (d: Draft) => d.toolbarStyle === 'panel';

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
					toggle('pdfaReadOnly', 'Open PDF/A files for reading only', {
						description:
							'Files made for long-term archiving open protected from changes, until you choose Enable editing.'
					})
				]
			},
			{
				title: 'Updates',
				rows: [
					toggle('checkForUpdates', 'Check for updates automatically', {
						description: 'Once a day, from GitHub, to tell you about new versions. Nothing about you or your files is sent.'
					}),
					{
						kind: 'action',
						id: CHECK_UPDATES_ROW,
						label: 'Check for updates now',
						description: 'Settings closes, so that an update found can be installed.',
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
						description: 'Shortcuts and author name included. Recent files and panes stay as they are.',
						button: 'Restore defaults…',
						danger: true
					}
				]
			}
		]
	},
	{
		id: 'viewing',
		label: 'Viewing',
		icon: BookOpen,
		sections: [
			{
				title: 'Pages',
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
						{
							description:
								'How pages are laid out when a document opens. View > Page display changes it for the open document.'
						}
					)
				]
			},
			{
				title: 'Selected text',
				rows: [
					toggle('selectionHandles', 'Show handles on selected text', {
						description:
							'Handles to drag at the start and end of a selection. Without them, the ends can still be dragged.'
					})
				]
			},
			{
				title: 'Look up selected text',
				description:
					'Websites in the right-click menu of selected text. Each opens in your browser, which sends it the text to translate or search for.',
				rows: [
					{
						kind: 'choice',
						id: 'lookupLanguage',
						key: 'lookupLanguage',
						label: 'Translate into',
						description: () =>
							`The language Google Translate and DeepL translate into, and the Wikipedia searched. System language is ${systemLanguageName()}.`,
						options: [{ value: SYSTEM_LANGUAGE, label: 'System language' }, ...LOOKUP_LANGUAGES],
						read: (d) => d.lookupLanguage,
						write: (d, value) => {
							if (value === SYSTEM_LANGUAGE || LOOKUP_LANGUAGES.some((l) => l.value === value)) d.lookupLanguage = value;
						}
					},
					...LOOKUP_SITES.map(lookupSite),
					toggle('lookupShortenedNotice', 'Say when text is too long to look up whole', {
						description: 'A website takes only so much text: a notice says when only its start was sent.'
					})
				]
			},
			{
				title: 'Search',
				rows: [
					toggle('searchMarkers', 'Mark matches beside the scrollbar', {
						description: 'While you search a document, a mark beside its scrollbar shows where each match is.'
					}),
					toggle('searchFollowsView', 'Counter follows the view', {
						description: 'As you scroll, the match counter moves to the matches on screen, and next and previous go on from there.'
					})
				]
			},
			{
				title: 'Links',
				rows: [
					toggle('highlightLinks', 'Highlight the link under the pointer', {
						description: 'A link in the text is tinted while the pointer is on it. Links work either way.'
					}),
					toggle('linkPreviews', 'Show where a link leads', {
						description: 'A tooltip on the link under the pointer names the page it goes to, or its web address.'
					})
				]
			},
			{
				title: 'Forms',
				rows: [
					toggle('highlightFields', 'Highlight form fields', {
						description: 'Fields you can fill in are tinted, and required ones outlined. View > Highlight form fields switches it too.'
					}),
					toggle('runFormScripts', 'Run scripts in forms', {
						description:
							'A form’s scripts check and format what you type, calculate totals and show or hide fields. They can’t send the form or open files; a web page opens only if you agree.'
					}),
					choice(
						'fillSignDateFormat',
						'Date in Fill & Sign',
						DATE_FORMATS.map((f) => ({ value: f, label: dateFormatLabel(f) })),
						{ description: 'How Add date writes today’s date. The menu beside Add date in the Fill & Sign bar changes it too.' }
					)
				]
			},
			{
				title: 'Presentation',
				rows: [
					toggle('presenterView', 'Presenter view on a second screen', {
						description:
							'With a second screen, View > Presentation shows the pages there, and the page, the next page, its notes and a timer on this one.'
					}),
					toggle('presentationTransitions', 'Play page transitions', {
						description: 'Pages come on screen with the transitions the document gives them, such as a wipe or a fade.'
					}),
					toggle('presentationTiming', 'Turn pages after the time the document sets', {
						description: 'When the document shows a page for a set time, the next page comes by itself once it is up.'
					})
				]
			},
			{
				title: 'Copy page as image',
				rows: [
					{
						kind: 'choice',
						id: 'copyImageDpi',
						key: 'copyImageDpi',
						label: 'Resolution',
						description:
							'Copy page as image, in Edit and in a page’s right-click menu, draws the page at this resolution. 150 dpi suits documents and slides; 300 dpi, printing.',
						options: DPI_PRESETS.map((dpi) => ({ value: String(dpi), label: `${dpi} dpi` })),
						read: (d) => String(d.copyImageDpi),
						write: (d, value) => {
							const dpi = DPI_PRESETS.find((p) => String(p) === value);
							if (dpi) d.copyImageDpi = dpi;
						}
					}
				]
			},
			{
				title: 'Tooltips',
				rows: [
					{
						kind: 'range',
						id: 'tooltipDelayMs',
						key: 'tooltipDelayMs',
						label: 'Tooltip delay',
						description: 'How long the pointer rests on a comment or a link before its tooltip shows.',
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
				title: 'Motion',
				description: SYSTEM.motion,
				rows: [
					toggle('smoothZoom', 'Smooth zooming', {
						description: 'Zoom glides to the new size. A touchpad pinch always follows your fingers.'
					}),
					toggle('smoothPageTurn', 'Smooth scrolling to the next and previous page', {
						description: 'The view glides there when you press the Previous page or Next page button.'
					}),
					toggle('smoothBookmarkScroll', 'Smooth scrolling to bookmarks and links', {
						description: 'The view glides to the place a bookmark or a link in the text leads to.'
					}),
					toggle('smoothSearchScroll', 'Smooth scrolling to search results', {
						description: 'The view glides to the next or previous match of a search.'
					}),
					toggle('smoothAnnotationScroll', 'Smooth scrolling to annotations', {
						description: 'The page glides to an annotation picked in the list.'
					})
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
				rows: [
					segments(
						'appearance',
						'Theme',
						[
							{ value: 'system', label: 'System', icon: Monitor },
							{ value: 'light', label: 'Light', icon: Sun },
							{ value: 'dark', label: 'Dark', icon: Moon }
						] satisfies { value: Appearance; label: string; icon: Icon }[],
						{ description: SYSTEM.theme }
					)
				]
			},
			{
				title: 'Start screen',
				rows: [
					toggleBetween('startLayout', 'adaptive', 'oneColumn', 'Recent files always under the tools', {
						description: 'Otherwise, in a wide window, they are beside the tools.'
					})
				]
			},
			{
				title: 'Visual adjustments',
				description:
					'How the pages of every document look. A document you adjust by itself, with the Visual adjustments button above its pages, keeps its own. Files are never changed.',
				rows: [
					adjustment('brightness', 'Brightness', ADJUST_MIN, ADJUST_MAX),
					adjustment('contrast', 'Contrast', ADJUST_MIN, ADJUST_MAX),
					adjustment('sepia', 'Sepia', 0, SEPIA_MAX, { description: 'The tone of old paper, as in an e-book.' }),
					adjustmentSwitch('invert', 'Invert colours', { description: 'Dark pages with light text. Colours keep their hue.' }),
					adjustmentSwitch('grayscale', 'Greyscale'),
					{
						kind: 'action',
						id: RESET_ADJUSTMENTS_ROW,
						label: 'Reset visual adjustments',
						description: 'Documents are shown as they are again, except the ones adjusted by themselves.',
						button: 'Reset',
						disabled: (d) => !isAdjusted(d.pageAdjustments)
					}
				]
			},
			{
				title: 'In the dark theme',
				description:
					'Added to the visual adjustments above while the dark theme is on, so pages do not glare. Documents adjusted by themselves keep their own.',
				rows: [
					{
						kind: 'range',
						id: 'darkThemeSepia',
						key: 'darkThemeSepia',
						label: 'Sepia',
						description: 'The tone of old paper, as in an e-book.',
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
		id: 'annotations',
		label: 'Annotations',
		icon: Highlighter,
		sections: [
			{
				rows: [
					{
						kind: 'text',
						id: 'author',
						key: 'author',
						label: 'Author name',
						description: (d) => `Shown on annotations you add. Leave empty to use ${SYSTEM.userName} (${d.defaultAuthor}).`,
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
					toggle('openCommentAfterMarkup', 'Add a comment after marking text', {
						description: 'A new highlight, underline, strikeout or squiggly opens its comment, ready to type.'
					}),
					toggle('rememberAnnotationStyle', 'Use the last colour and opacity for new annotations', {
						description: `One colour for every tool, and an opacity for each. When off, the defaults return each time ${APP_NAME} starts.`
					})
				]
			},
			{
				title: 'Colours',
				rows: [
					{
						kind: 'presets',
						id: 'presetColors',
						key: 'presetColors',
						label: 'Preset colours',
						description: 'The colours every tool offers. Click one to give it another colour.',
						read: (d) => d.presetColors,
						write: (d, value) => (d.presetColors = value)
					},
					{
						kind: 'action',
						id: RESET_COLORS_ROW,
						label: 'Default preset colours',
						description: 'Puts back the colours Lectrix comes with.',
						button: 'Restore colours',
						disabled: (d) => Object.keys(d.presetColors).length === 0
					},
					toggle('colorPanelOnHover', 'Open the colours when the pointer is on their button', {
						description: 'When off, a colour button shows its colours when you click it.'
					})
				]
			},
			{
				title: 'Annotation list',
				rows: [
					toggle('rememberAnnotationSort', 'Keep the list’s sort for every document', {
						description: `The order last picked in the annotation list, in every file and after ${APP_NAME} restarts. When off, each document starts sorted by page.`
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
					choice(
						'toolbarStyle',
						'Placement',
						[
							{ value: 'panel', label: 'Docked beside the pages' },
							{ value: 'floating', label: 'Floating over the pages' }
						] satisfies { value: ToolbarStyle; label: string }[],
						{ description: 'In full screen it always floats, with the page and zoom controls.' }
					),
					choice(
						'toolbarDock',
						'Where it is docked',
						[
							{ value: 'top', label: 'Top' },
							{ value: 'left', label: 'Left' },
							{ value: 'right', label: 'Right' }
						] satisfies { value: ToolbarDock; label: string }[],
						{
							description:
								'At the top, in the bar above the pages. At a side, in a bar of its own, with the tools stacked.',
							disabled: (d) => !docked(d)
						}
					)
				]
			},
			{
				// Changeable while the toolbar is docked too, since full screen floats it.
				title: 'Floating toolbar',
				description: 'Also used in full screen, where the toolbar always floats.',
				rows: [
					choice(
						'toolbarPosition',
						'Where it floats',
						[
							{ value: 'bottom', label: 'Bottom' },
							{ value: 'top', label: 'Top' },
							{ value: 'left', label: 'Left' },
							{ value: 'right', label: 'Right' }
						] satisfies { value: ToolbarPosition; label: string }[],
						{ description: 'At a side, the tools are stacked.' }
					),
					toggleBetween('toolbarVisibility', 'always', 'onHover', 'Show only when the pointer is near', {
						description: 'The toolbar also shows while it has keyboard focus, and briefly after you pick a tool.'
					})
				]
			},
			{
				title: 'Quick tools',
				rows: [
					toggle('quickBar', 'Show quick tools over selected text', {
						description: 'Buttons over text you select with the Select tool. The ones switched on below stay so while this is off.'
					}),
					...QUICK_TOOLS.map((t) => quickTool(t.id, t.label, t.icon))
				]
			}
		]
	},
	{
		id: 'signatures',
		label: 'Signatures',
		icon: FileBadge,
		sections: [
			{
				title: 'Going online',
				rows: [
					toggle('checkCertificatesOnline', 'Look up whether certificates were withdrawn', {
						description:
							'When you open a signed document, the issuer of the signer’s certificate is asked. It can see your internet address, and which certificate you ask about, but nothing of the document. Only issuers this computer or you trust are asked.'
					}),
					{
						kind: 'text',
						id: 'timeServer',
						key: 'timeServer',
						label: 'Time server',
						description:
							'Confirms when you signed a document, so that the signature stays valid once your certificate expires. It is used when the certificate names no server of its own, and is sent only a hash of the signature.',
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
