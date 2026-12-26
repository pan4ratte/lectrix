// Starting and leaving Fill & Sign (section 6.15), for the command, the start screen and the
// bar's Done, and what it tells the user.

import { tools } from '#lib/features/annotations/state.svelte.ts';
import { leavePrepare } from '#lib/features/forms/mode.ts';
import { fullscreen } from '#lib/features/fullscreen/fullscreen.svelte.ts';
import { leaveOrganize } from '#lib/features/organize/actions.ts';
import { isTextInput } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { signatures } from './signatures.svelte.ts';
import { FillSignState } from './state.svelte.ts';

/** Says that the document's permissions don't allow Fill & Sign. */
export function notifyFillSignRefused() {
	app.notify({
		kind: 'info',
		message: 'This document’s security settings don’t allow adding text or a signature.',
		suggestion: 'Unlock it to remove its restrictions (File > Unlock…).'
	});
}

/** Says that the clipboard holds no Fill & Sign items to paste. */
export function notifyNothingToPaste() {
	app.notify({
		kind: 'info',
		message: 'There are no Fill & Sign items on the clipboard.',
		suggestion: 'Select text, marks or a signature in Fill & Sign and copy them (Ctrl+C) first.'
	});
}

/** Shows the Fill & Sign bar: text, marks and a signature go anywhere on the pages. */
export async function fillAndSign(tab: DocTab) {
	if (tab.fillSign) return;
	if (app.refuseReadOnly(tab)) return;
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
	if (fullscreen.on) await fullscreen.leave().catch(() => {});
	if (tab.organize) leaveOrganize(tab);
	if (tab.prepare) leavePrepare(tab);
	tab.signing = false;
	tools.tool = 'select';
	tab.draft = null;
	tab.selection = null;
	tab.caret = null;
	tab.selectedAnnotation = null;
	tab.snapshot = null;
	void signatures.load();
	tab.fillSign = new FillSignState(tab);
}

/** Back to reading; the text being typed is written first. */
export async function leaveFillSign(tab: DocTab) {
	const fill = tab.fillSign;
	if (!fill) return;
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
	await fill.commitText();
	if (tab.fillSign === fill) tab.fillSign = null;
}

export function toggleFillSign(tab: DocTab) {
	if (tab.fillSign) void leaveFillSign(tab);
	else void fillAndSign(tab);
}

/** The start screen's Fill & Sign: asks for a file (or takes the recent file at index
 * `recent`) and shows the bar on it. */
export const fillSignFile = (recent: number | null = null) => app.openFor(fillAndSign, recent);
