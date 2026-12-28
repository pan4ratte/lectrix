// Form data and the flattened copy (section 6.15): File > Import form data… fills the form
// in from an FDF or XFDF file, as one undo step; File > Export > Form data… writes every
// field's value to one; File > Export > Flattened copy… writes a copy whose fields (and, if
// asked, annotations) are drawn into its pages as they print, and opens it. Rust picks and
// reads the files; the webview never names a path.

import {
	exportFormData,
	flattenInfo,
	pickFormData,
	saveFlattenedCopy,
	toAppError,
	type FlattenInfo
} from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { refuseFill, toldXfaRemoved } from './actions.ts';
import {
	exportedMessage,
	flattenQuestion,
	flattenedMessage,
	importedMessage,
	nothingToFlattenMessage
} from './formdata.ts';

/** File > Import form data…: a file's values filled in by field name, as one undo step
 * ("Import form data"). Read-only fields are filled too, as Acrobat's import does. */
export async function importFormData(tab: DocTab): Promise<void> {
	if (refuseFill(tab)) return;
	let file;
	try {
		file = await pickFormData();
	} catch (e) {
		app.showError(toAppError(e));
		return;
	}
	if (!file) return;
	const change = await app.apply(tab, { kind: 'importFormData', values: file.values });
	if (!change?.formImport) return;
	const said = importedMessage(file.name, change.formImport);
	app.notify({ ...said, actions: said.kind === 'done' ? [app.undoAction(tab)] : undefined });
	if (change.xfaRemoved) toldXfaRemoved(tab);
}

/** File > Export > Form data…: every field's value written to an FDF or XFDF file. */
export async function exportFormDataOf(tab: DocTab): Promise<void> {
	// Values on their way to Rust are part of the form.
	await app.settled();
	try {
		const done = await exportFormData(tab.id);
		if (done) app.notify(exportedMessage(done.name, done.fields));
	} catch (e) {
		app.showError(toAppError(e));
	}
}

/** File > Export > Flattened copy…: asks what to draw in, then where to save the copy, and
 * opens it. The document itself doesn't change. */
export async function flattenedCopy(tab: DocTab): Promise<void> {
	if (tab.saving) return;
	await app.settled();
	let info: FlattenInfo;
	try {
		info = await flattenInfo(tab.id);
	} catch (e) {
		app.showError(toAppError(e));
		return;
	}
	if (info.fields === 0 && info.annotations === 0) {
		app.notify(nothingToFlattenMessage(tab.name));
		return;
	}
	const choice = await app.ask(flattenQuestion(tab.name, info));
	if (choice !== 'fields' && choice !== 'all') return;
	tab.saving = true;
	try {
		const saved = await saveFlattenedCopy(tab.id, choice === 'all');
		if (!saved) return;
		app.handleOpenResults([saved.opened]);
		app.notify(flattenedMessage(saved));
	} catch (e) {
		app.showError(toAppError(e));
	} finally {
		tab.saving = false;
	}
}
