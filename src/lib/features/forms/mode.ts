// Starting and leaving Prepare form (section 6.15), for the command, the start screen and
// the bar's Done.

import { tools } from '#lib/features/annotations/state.svelte.ts';
import { fullscreen } from '#lib/features/fullscreen/fullscreen.svelte.ts';
import { leaveOrganize } from '#lib/features/organize/actions.ts';
import { isTextInput } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { PrepareState } from './prepare.svelte.ts';

/** Shows the document's form fields as boxes to make, move and change. */
export async function prepareForm(tab: DocTab) {
	if (tab.prepare) return;
	if (app.refuseReadOnly(tab)) return;
	// A field being filled in, or a comment, is written when it is left.
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
	if (fullscreen.on) await fullscreen.leave().catch(() => {});
	if (tab.organize) leaveOrganize(tab);
	// Fill & Sign is left for it (the text being typed is written first, on blur above).
	tab.fillSign = null;
	tab.signing = false;
	tools.tool = 'select';
	tab.draft = null;
	tab.selection = null;
	tab.caret = null;
	tab.selectedAnnotation = null;
	tab.snapshot = null;
	if (tab.search.open) {
		tab.search.open = false;
		tab.search.clear();
	}
	tab.prepare = new PrepareState(tab);
}

/** Back to reading, the fields fillable again. */
export function leavePrepare(tab: DocTab) {
	if (!tab.prepare) return;
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
	tab.prepare = null;
}

export function togglePrepare(tab: DocTab) {
	if (tab.prepare) leavePrepare(tab);
	else void prepareForm(tab);
}

/** The start screen's Prepare form: asks for a file (or takes the recent file at index
 * `recent`) and shows its fields to prepare. A file that is open already is prepared in its
 * tab. */
export const prepareFile = (recent: number | null = null) => app.openFor(prepareForm, recent);
