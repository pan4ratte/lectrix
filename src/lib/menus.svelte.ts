// The app's menus (section 8), laid out once: the title bar shows them on Windows and Linux
// (MenuBar.svelte), and on macOS they go to the system's menu bar, arranged as Mac apps
// arrange theirs (`NativeMenus`). Read inside a reactive context, the layout follows the
// app's state: what is enabled, checked, and what the items say.

import { commands, setViewMode, type CommandName } from '#lib/commands.ts';
import { APP_NAME } from '#lib/config.ts';
import { copiesSelection } from '#lib/features/annotations/actions.ts';
import { debugMenu } from '#lib/features/debug/menu.ts';
import { pageToCopy } from '#lib/features/export/actions.ts';
import { update } from '#lib/features/update/update.svelte.ts';
import { MAX_PANES } from '#lib/features/split/split.ts';
import { VIEW_MODES } from '#lib/features/viewer/layout.ts';
import type { MenuEntry as NativeEntry, PanelId, SystemMenuItem } from '#lib/ipc/index.ts';
import { PLATFORM, type Platform } from '#lib/platform.ts';
import { menuAccelerator, shortcutOf } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';

export type MenuEntry =
	| {
			kind: 'item';
			/** Unique across the menus: how the system's menu bar names the item chosen. */
			id: string;
			label: string;
			run: () => void;
			enabled?: boolean;
			/** A check mark, shown when true (absent: the item has none). */
			checked?: boolean;
			/** The command whose shortcut the item shows. */
			command?: CommandName;
			tip?: string;
			/** Shown in the muted text colour (a recent file that is gone). */
			muted?: boolean;
	  }
	| {
			/** One of several, checked: a radio group in the title bar's menus. */
			kind: 'radio';
			id: string;
			value: string;
			options: readonly { value: string; label: string }[];
			choose: (value: string) => void;
	  }
	| { kind: 'separator' }
	| { kind: 'submenu'; label: string; enabled?: boolean; items: MenuEntry[]; wide?: boolean }
	/** macOS's own item, which the system runs (text editing, Hide, Minimize...). */
	| { kind: 'system'; item: SystemMenuItem };

export interface AppMenu {
	label: string;
	items: MenuEntry[];
}

const separator: MenuEntry = { kind: 'separator' };

function item(id: string, label: string, run: () => void, more: Partial<Extract<MenuEntry, { kind: 'item' }>> = {}): MenuEntry {
	return { kind: 'item', id, label, run, ...more };
}

/** An item that runs a command and shows its shortcut, with the command's name as its id. */
function command(name: CommandName, label: string, enabled = true): MenuEntry {
	return item(name, label, commands[name], { enabled, command: name });
}

/** A panel's item, checked while the panel is on screen; picked then, it closes its pane. */
function panelItem(name: CommandName, label: string, panel: PanelId, reading: boolean): MenuEntry {
	return item(name, label, commands[name], { enabled: reading, checked: reading && app.isShown(panel), command: name });
}

function system(item: SystemMenuItem): MenuEntry {
	return { kind: 'system', item };
}

/** A text field has the focus (tracked on macOS, where Undo and Redo act on its text). */
export const editing = $state({ text: false });

/** The menus, as the platform has them. */
export function appMenus(platform: Platform = PLATFORM): AppMenu[] {
	const mac = platform === 'macos';
	const tab = app.active;
	const hasDoc = tab !== null;
	/** A document is being read: its pages are not being organized (section 6.7), where the
	 * viewer and the side panes are not on screen, nor its form prepared (section 6.15),
	 * where the side panes are not. */
	const reading = tab !== null && !tab.organize && !tab.prepare;
	/** The pages are on screen: they are not being organized. */
	const viewing = tab !== null && !tab.organize;
	const copiesPage = tab !== null && pageToCopy(tab) !== null;
	const hasForm = !!tab?.hasForm && tab.flags.canFillForms;
	/** The Snapshot tool (section 6.14), which has no button in the toolbar: a plain item, as
	 * Edit's others are; not while Fill & Sign or signing has the pages, nor while comparing. */
	const snapshot = command('toolSnapshot', 'Take a snapshot', reading && !tab.fillSign && !tab.signing && !tab.comparing);
	/** The tab shown, which can be several documents side by side (section 6.1). */
	const group = app.activeGroup;
	const joined = !!group?.joined && hasDoc;
	const groupIndex = group ? app.groups.indexOf(group) : -1;
	const nextTab = group ? (app.groups[groupIndex + 1] ?? app.groups[groupIndex - 1] ?? null) : null;

	const recent: MenuEntry = {
		kind: 'submenu',
		label: 'Open recent',
		enabled: app.recent.length > 0,
		wide: true,
		items: app.recent.map((file) =>
			item(`recent:${file.index}`, file.name, () => void app.openRecent(file.index), {
				tip: `${file.folder}\\${file.name}`,
				muted: !file.exists
			})
		)
	};

	const grid = app.combineActive ? app.combine : app.createActive ? app.create : null;
	const undoName = grid ? null : tab?.state.undoName;
	const redoName = grid ? null : tab?.state.redoName;
	const canUndo = grid ? grid.canUndo : !!undoName;
	const canRedo = grid ? grid.canRedo : !!redoName;
	// On macOS, Undo and Redo also edit a text field that has the focus, since the menu bar
	// gets their keys there; they then name no step of the document.
	const text = mac && editing.text;
	const undo = command('undo', undoName && !text ? `Undo ${undoName.toLowerCase()}` : 'Undo', canUndo || text);
	const redo = command('redo', redoName && !text ? `Redo ${redoName.toLowerCase()}` : 'Redo', canRedo || text);

	const file: AppMenu = {
		label: 'File',
		items: mac
			? [
					command('open', 'Open…'),
					recent,
					command('reopenClosedTab', 'Reopen closed tab', app.closedTabs > 0),
					command('createPdf', 'Create PDF…'),
					command('combineFiles', 'Combine files…'),
					command('compareFiles', 'Compare documents…'),
					command('unlockFile', 'Unlock…'),
					command('protectFile', 'Protect…'),
					command('compressFile', 'Compress…'),
					separator,
					command('closeTab', 'Close', hasDoc || app.combineActive || app.createActive || app.compareActive),
					command('save', 'Save', hasDoc),
					command('saveAs', 'Save as…', hasDoc),
					command('saveAsOptimized', 'Save as (optimized)…', hasDoc),
					separator,
					command('print', 'Print…', hasDoc),
					{
						kind: 'submenu',
						label: 'Export',
						enabled: hasDoc,
						items: [
							command('exportImages', 'Pages as images…', hasDoc),
							command('exportEmbeddedImages', 'Images in the document…', hasDoc),
							separator,
							command('exportFormData', 'Form data…', hasDoc && !!tab?.hasForm),
							command('exportFlattened', 'Flattened copy…', hasDoc)
						]
					},
					command('importFormData', 'Import form data…', reading && hasForm),
					separator,
					command('reload', 'Reload from disk', hasDoc && !tab?.untitled)
				]
			: [
					command('open', 'Open…'),
					recent,
					command('reopenClosedTab', 'Reopen closed tab', app.closedTabs > 0),
					command('createPdf', 'Create PDF…'),
					command('combineFiles', 'Combine files…'),
					command('compareFiles', 'Compare documents…'),
					command('unlockFile', 'Unlock…'),
					command('protectFile', 'Protect…'),
					command('compressFile', 'Compress…'),
					separator,
					command('save', 'Save', hasDoc),
					command('saveAs', 'Save as…', hasDoc),
					command('saveAsOptimized', 'Save as (optimized)…', hasDoc),
					separator,
					command('print', 'Print…', hasDoc),
					{
						kind: 'submenu',
						label: 'Export',
						enabled: hasDoc,
						items: [
							command('exportImages', 'Pages as images…', hasDoc),
							command('exportEmbeddedImages', 'Images in the document…', hasDoc),
							separator,
							command('exportFormData', 'Form data…', hasDoc && !!tab?.hasForm),
							command('exportFlattened', 'Flattened copy…', hasDoc)
						]
					},
					command('importFormData', 'Import form data…', reading && hasForm),
					separator,
					command('reload', 'Reload from disk', hasDoc && !tab?.untitled),
					command('closeTab', 'Close', hasDoc || app.combineActive || app.createActive || app.compareActive),
					command('moveTabToNewWindow', 'Move tab to new window', !!group && hasDoc && !app.isOnlyGroup(group)),
					separator,
					command('settings', 'Settings…'),
					separator,
					command('exit', 'Exit')
				]
	};

	const edit: AppMenu = {
		label: 'Edit',
		items: mac
			? [
					undo,
					redo,
					separator,
					system('cut'),
					system('copy'),
					system('paste'),
					system('selectAll'),
					command('copyPageImage', 'Copy page as image', copiesPage),
					snapshot,
					separator,
					command('clearForm', 'Clear form', reading && hasForm),
					separator,
					{
						kind: 'submenu',
						label: 'Find',
						enabled: reading,
						items: [
							command('find', 'Find…', reading),
							command('findNext', 'Find next', reading),
							command('findPrevious', 'Find previous', reading)
						]
					}
				]
			: [
					undo,
					redo,
					separator,
					command('copy', 'Copy', !!tab && (copiesSelection(tab) || !!tab.fillSign?.selection.length)),
					command('copyPageImage', 'Copy page as image', copiesPage),
					snapshot,
					command('find', 'Find…', reading),
					separator,
					command('clearForm', 'Clear form', reading && hasForm)
				]
	};

	const view: AppMenu = {
		label: 'View',
		items: [
			item('toggleLeftPane', 'Left pane', commands.toggleLeftPane, {
				enabled: app.viewPanes ? app.viewPanes.left !== null : reading && app.shownPanels.left.length > 0,
				checked: app.viewPanes ? app.viewPaneOpen('left') : reading && app.isOpen('left'),
				command: 'toggleLeftPane'
			}),
			item('toggleRightPane', 'Right pane', commands.toggleRightPane, {
				enabled: app.viewPanes ? app.viewPanes.right !== null : reading && app.shownPanels.right.length > 0,
				checked: app.viewPanes ? app.viewPaneOpen('right') : reading && app.isOpen('right'),
				command: 'toggleRightPane'
			}),
			item('toggleSidePanes', 'Side panes', commands.toggleSidePanes, {
				enabled: app.viewPanes !== null || (reading && (app.shownPanels.left.length > 0 || app.shownPanels.right.length > 0)),
				checked: app.viewPanes ? app.viewPaneOpen() : reading && (app.isOpen('left') || app.isOpen('right')),
				command: 'toggleSidePanes'
			}),
			separator,
			panelItem('showPages', 'Pages', 'pages', reading),
			panelItem('showBookmarks', 'Bookmarks', 'bookmarks', reading),
			panelItem('showAnnotations', 'Annotations', 'annotations', reading),
			panelItem('showSignatures', 'Signatures', 'signatures', reading && !!tab?.fileFlags.signed),
			separator,
			command('zoomIn', 'Zoom in', hasDoc || app.combineActive || app.createActive),
			command('zoomOut', 'Zoom out', hasDoc || app.combineActive || app.createActive),
			command('fitWidth', 'Fit width', viewing),
			command('fitPage', 'Fit page', viewing),
			separator,
			{
				kind: 'submenu',
				label: 'Page display',
				enabled: viewing,
				items: [
					{
						kind: 'radio',
						id: 'viewMode',
						value: tab?.mode ?? '',
						options: VIEW_MODES.map((m) => ({ value: m.id, label: m.label })),
						choose: (value) => {
							const mode = VIEW_MODES.find((m) => m.id === value);
							if (mode) setViewMode(mode.id);
						}
					},
					separator,
					item('toggleCoverPage', 'Cover page alone', commands.toggleCoverPage, {
						enabled: tab?.columns === 2,
						checked: tab?.cover ?? false,
						command: 'toggleCoverPage'
					})
				]
			},
			item('toggleFieldHighlight', 'Highlight form fields', commands.toggleFieldHighlight, {
				enabled: !!app.settings,
				checked: app.settings?.highlightFields !== false,
				command: 'toggleFieldHighlight'
			}),
			command('rotateViewClockwise', 'Rotate view clockwise', viewing),
			command('rotateViewCounterClockwise', 'Rotate view counter-clockwise', viewing),
			{
				kind: 'submenu',
				label: 'Side by side',
				enabled: hasDoc,
				wide: true,
				items: [
					command('showTwice', 'Show this document twice', reading && !group?.full),
					command(
						'showNextTabBeside',
						'Show the next tab beside this one',
						reading && !!nextTab && !!group && group.views.length + nextTab.views.length <= MAX_PANES
					),
					command('separateTabs', 'Separate', joined),
					separator,
					item('syncScrolling', 'Synchronize scrolling', commands.syncScrolling, {
						enabled: joined && reading,
						checked: joined && !!group?.locked,
						command: 'syncScrolling'
					}),
					item('syncZoom', 'Synchronize zoom', commands.syncZoom, {
						enabled: joined && reading,
						checked: joined && !!group?.zoomLocked,
						command: 'syncZoom'
					}),
					command('nextPane', 'Next pane', joined),
					command('previousPane', 'Previous pane', joined)
				]
			},
			command('fullScreen', 'Full screen', reading),
			command('presentation', 'Presentation', reading),
			separator,
			command('goToPage', 'Go to page…', viewing),
			command('back', 'Back', viewing && !!tab?.history.canGoBack),
			command('forward', 'Forward', viewing && !!tab?.history.canGoForward)
		]
	};

	const documentMenu: AppMenu = {
		label: 'Document',
		items: [
			command('organizePages', tab?.organize ? 'Finish organizing pages' : 'Organize pages', hasDoc),
			command('insertPages', 'Insert pages from file…', hasDoc && !!tab?.flags.canAssemble),
			command('insertBlankPages', 'Insert blank pages…', hasDoc && !!tab?.flags.canAssemble),
			command('replacePages', 'Replace pages…', hasDoc && !!tab?.flags.canAssemble),
			command('cropPages', 'Crop pages…', hasDoc && !!tab?.flags.canAssemble),
			command('splitDocument', 'Split document…', hasDoc && !!tab?.flags.canCopy && (tab?.pageCount ?? 0) > 1),
			command('prepareForm', tab?.prepare ? 'Finish preparing form' : 'Prepare form', hasDoc),
			command('fillSign', tab?.fillSign ? 'Finish Fill & Sign' : 'Fill & Sign', hasDoc),
			command('signWithCertificate', tab?.signing ? 'Cancel signing' : 'Sign with certificate', hasDoc),
			separator,
			command('addBookmark', 'Add bookmark', reading && !!tab?.canEditBookmarks),
			separator,
			command('repairAnnotations', 'Repair annotations…', !!tab?.flags.canAnnotate && tab.allAnnotations.length > 0),
			separator,
			command('documentProperties', 'Properties…', hasDoc)
		]
	};

	const checking = update.stage.kind === 'checking';
	// Both open a page on GitHub, in the browser.
	const feedback = [command('reportBug', 'Report a bug'), command('discuss', 'Suggestions and discussions')];
	const help: AppMenu = {
		label: 'Help',
		items: mac
			? [command('whatsNew', 'What’s new'), separator, ...feedback]
			: [
					command('whatsNew', 'What’s new'),
					command('checkForUpdates', 'Check for updates…', !checking),
					separator,
					...feedback,
					separator,
					command('about', `About ${APP_NAME}`)
				]
	};

	const debug = app.startup?.debugMenu ? [debugMenu()] : [];
	if (!mac) return [file, edit, view, documentMenu, help, ...debug];

	// The application menu, named after the app by the system, and the Window menu.
	const appMenu: AppMenu = {
		label: APP_NAME,
		items: [
			command('about', `About ${APP_NAME}`),
			command('checkForUpdates', 'Check for updates…', !checking),
			separator,
			command('settings', 'Settings…'),
			separator,
			system('services'),
			separator,
			system('hide'),
			system('hideOthers'),
			system('showAll'),
			separator,
			command('exit', `Quit ${APP_NAME}`)
		]
	};
	const windowMenu: AppMenu = {
		label: 'Window',
		items: [
			system('minimize'),
			system('zoom'),
			separator,
			command('previousTab', 'Show previous tab', app.groups.length > 1),
			command('nextTab', 'Show next tab', app.groups.length > 1),
			command('moveTabToNewWindow', 'Move tab to new window', !!group && hasDoc && !app.isOnlyGroup(group)),
			separator,
			system('bringAllToFront')
		]
	};
	return [appMenu, file, edit, view, documentMenu, windowMenu, help, ...debug];
}

/** Words a title leaves in lower case, after its first. */
const MINOR_WORDS = new Set(['a', 'an', 'and', 'at', 'by', 'for', 'from', 'in', 'of', 'on', 'or', 'the', 'to', 'with']);

/** A label in title case, as Mac menus write theirs: "Save as (optimized)…" is "Save As
 * (Optimized)…", "Insert pages from file…" "Insert Pages from File…". */
export function titleCase(label: string): string {
	return label
		.split(' ')
		.map((word, i) =>
			i > 0 && MINOR_WORDS.has(word) ? word : word.replace(/(^|-)([^A-Za-z0-9]*)([a-z])/g, (_, dash: string, lead: string, letter: string) => dash + lead + letter.toUpperCase())
		)
		.join(' ');
}

/**
 * The menus as the system's menu bar takes them: ids, labels in title case (not file
 * names, nor the Debug menu's), states and shortcuts, without what the items run. While a
 * dialog is open, nothing in them acts on the window, but Undo and Redo still edit a text
 * field.
 */
export function nativeMenus(menus: readonly AppMenu[], modal: boolean): NativeEntry[] {
	const label = (id: string, text: string) => (id.startsWith('recent:') || id.startsWith('debug:') ? text : titleCase(text));
	const entries = (items: readonly MenuEntry[]): NativeEntry[] =>
		items.flatMap((entry): NativeEntry[] => {
			switch (entry.kind) {
				case 'item': {
					const keys = entry.command ? shortcutOf(entry.command, app.settings?.shortcuts, 'macos') : '';
					const textEdit = editing.text && (entry.id === 'undo' || entry.id === 'redo');
					return [
						{
							kind: 'item',
							id: entry.id,
							label: label(entry.id, entry.label),
							enabled: (entry.enabled ?? true) && (!modal || textEdit),
							checked: entry.checked ?? null,
							accelerator: keys ? menuAccelerator(keys) : null
						}
					];
				}
				case 'radio':
					return entry.options.map((option) => ({
						kind: 'item',
						id: `${entry.id}:${option.value}`,
						label: titleCase(option.label),
						enabled: !modal,
						checked: option.value === entry.value,
						accelerator: null
					}));
				case 'separator':
					return [{ kind: 'separator' }];
				case 'submenu':
					return [{ kind: 'submenu', label: titleCase(entry.label), enabled: (entry.enabled ?? true) && !modal, items: entries(entry.items) }];
				case 'system':
					return [{ kind: 'system', item: entry.item }];
			}
		});
	return menus.map((menu) => ({ kind: 'submenu', label: menu.label, enabled: true, items: entries(menu.items) }));
}

/** Runs the item the system's menu bar names, as the menus now have it; false if none. */
export function runMenuItem(menus: readonly AppMenu[], id: string): boolean {
	for (const entry of menus.flatMap((m) => m.items)) {
		if (find(entry, id)) return true;
	}
	return false;
}

function find(entry: MenuEntry, id: string): boolean {
	switch (entry.kind) {
		case 'item':
			if (entry.id !== id) return false;
			entry.run();
			return true;
		case 'radio': {
			const option = entry.options.find((o) => `${entry.id}:${o.value}` === id);
			if (!option) return false;
			entry.choose(option.value);
			return true;
		}
		case 'submenu':
			return entry.items.some((child) => find(child, id));
		default:
			return false;
	}
}
