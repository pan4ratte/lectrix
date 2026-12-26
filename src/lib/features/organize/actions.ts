// Starting and leaving the page organizing tool (section 6.7), for the command, the view
// bar's button and the grid.

import { tools } from '#lib/features/annotations/state.svelte.ts';
import { fullscreen } from '#lib/features/fullscreen/fullscreen.svelte.ts';
import type { CreateSource } from '#lib/ipc/index.ts';
import { isTextInput } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { OrganizeState } from './organize.svelte.ts';

/** Shows the document's pages as a grid to organize, in place of the viewer. */
export async function organizePages(tab: DocTab) {
	if (tab.organize) return;
	// A comment or a name being typed is written when its field is left.
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
	// Full screen shows the pages alone; the grid has a bar of its own.
	if (fullscreen.on) await fullscreen.leave().catch(() => {});
	// Prepare form and Fill & Sign are left for it (section 6.15).
	tab.prepare = null;
	tab.fillSign = null;
	tab.signing = false;
	tools.tool = 'select';
	tab.draft = null;
	tab.selection = null;
	tab.caret = null;
	tab.selectedAnnotation = null;
	if (tab.search.open) {
		tab.search.open = false;
		tab.search.clear();
	}
	app.rememberView(tab);
	tab.organize = new OrganizeState(tab);
}

/** Back to reading: where the document was, or at the top of `page`. */
export function leaveOrganize(tab: DocTab, page?: number) {
	if (!tab.organize) return;
	tab.organize.zoom.stopZoom();
	tab.organize = null;
	if (page !== undefined) {
		tab.currentPage = page;
		tab.pendingPosition = { page, offset: 0 };
	}
}

/**
 * Insert pages from files (section 6.4): asks for the files, then for the options. The
 * pages go into the grid of pages, which is shown for it if it is not yet (and left again
 * if the insertion is given up): before page `at`, or else after the selected pages, or
 * the page the document is at.
 */
export async function insertFromFile(tab: DocTab, at?: number) {
	if (app.inserting || !app.canInsert(tab)) return;
	const started = !tab.organize;
	if (started) {
		await organizePages(tab);
		if (at !== undefined && at > 0) tab.organize?.show(at - 1, false);
	}
	const organize = tab.organize;
	if (!organize) return;
	await app.insertFromFile(tab, at ?? organize.insertGap(), started ? () => leaveOrganize(tab) : undefined);
}

/** Shows the grid of pages for a command that works there, if it isn't shown: `true` if it
 * was started for it (and is to be left again if the command is given up). */
async function inGrid(tab: DocTab): Promise<boolean> {
	if (tab.organize) return false;
	await organizePages(tab);
	return true;
}

/**
 * Insert blank pages (section 6.7): asks how many and of what size; they go before page
 * `at`, or else after the selected pages, or the page the document is at.
 */
export async function insertBlankPages(tab: DocTab, at?: number) {
	if (app.inserting || app.blankRequest || !app.canInsert(tab)) return;
	await inGrid(tab);
	const organize = tab.organize;
	if (!organize) return;
	app.blankRequest = { tabId: tab.id, at: Math.min(at ?? organize.insertGap(), tab.pageCount) };
}

/**
 * Replace pages (section 6.7): asks for a file, then which of its pages go over the
 * selected pages (`pages`, 0-based, if given), one for each. Without a selection, the
 * page the document is at is replaced.
 */
export async function replacePages(tab: DocTab, pages?: number[]) {
	if (app.inserting || !app.canInsert(tab)) return;
	const started = await inGrid(tab);
	const organize = tab.organize;
	if (!organize) return;
	const picked = pages ?? organize.indexes(organize.selected);
	const replaced = picked.length ? picked : [organize.anchorPage];
	await app.insertFromFile(tab, replaced[0]!, started ? () => leaveOrganize(tab) : undefined, replaced);
}

/**
 * Crop pages (section 6.7): asks for the margins, and which pages they go on, at first
 * the selected pages in the grid (`pages`, 0-based, if given), or the page the document
 * is at.
 */
export function cropPages(tab: DocTab, pages?: number[]) {
	if (app.cropRequest || !app.canChangePages(tab)) return;
	const organize = tab.organize;
	const picked = pages ?? (organize ? organize.indexes(organize.selected) : []);
	const fallback = organize ? organize.anchorPage : tab.currentPage;
	app.cropRequest = { tabId: tab.id, pages: picked.length ? picked : [fallback] };
}

/** Split the document into files (section 6.7): asks how, then for a folder. */
export async function splitDocument(tab: DocTab) {
	if (app.splitRequest || tab.organize?.splitting) return;
	if (tab.pageCount < 2) {
		app.notify({ kind: 'info', message: 'A document of one page can’t be split.' });
		return;
	}
	await inGrid(tab);
	const organize = tab.organize;
	if (!organize) return;
	app.splitRequest = { tabId: tab.id, selected: organize.indexes(organize.selected) };
}

/** Files dropped on the grid of pages were opened: their pages are inserted where they
 * were dropped, after the options are asked. */
export function insertDropped(tab: DocTab, added: CreateSource[]) {
	app.insertOpened(tab, added, tab.organize?.takeDrop() ?? tab.currentPage + 1);
}

export function toggleOrganize(tab: DocTab) {
	if (tab.organize) leaveOrganize(tab);
	else void organizePages(tab);
}

/** The start screen's Organize pages: asks for a file (or takes the recent file at index
 * `recent`) and shows its pages as a grid to organize. A file that is open already is
 * organized in its tab. */
export const organizeFile = (recent: number | null = null) => app.openFor(organizePages, recent);
