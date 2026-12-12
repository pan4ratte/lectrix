// Filling in forms (section 6.15): each change is one undo step in Rust, which draws what
// the field shows. Clear form puts every field back to its default.

import type { FieldValueInput, FormField } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { fillable, radioGroup } from './fields.ts';

/** How many pages Tab looks ahead (or back) for the next field. */
const TAB_REACH = 200;

/** Whether the document's fields can be filled in now, telling the user why not if not. */
export function refuseFill(tab: DocTab): boolean {
	if (app.refuseReadOnly(tab)) return true;
	if (tab.flags.canFillForms) return false;
	notifyFillRefused();
	return true;
}

/** Says that the document's permissions don't allow filling its form in. */
export function notifyFillRefused() {
	app.notify({
		kind: 'info',
		message: 'This document’s security settings don’t allow filling in its form.',
		suggestion: 'Unlock it to remove its restrictions (File > Unlock…).'
	});
}

/** Fills field `f` on `page` in with `value`. */
export async function fill(tab: DocTab, page: number, f: FormField, value: FieldValueInput): Promise<void> {
	if (refuseFill(tab)) return;
	const change = await app.apply(tab, { kind: 'setFieldValue', page, id: f.id, value });
	if (change?.xfaRemoved) toldXfaRemoved(tab);
}

/** Says, once a session, that filling in took the form's XFA version out. */
export function toldXfaRemoved(tab: DocTab) {
	if (tab.doc.xfaRemovalTold) return;
	tab.doc.xfaRemovalTold = true;
	notifyXfaRemoved();
}

/** Says that the document's permissions don't allow changing its form's fields (Prepare
 * form). */
export function notifyFormChangeRefused() {
	app.notify({
		kind: 'info',
		message: 'This document’s security settings don’t allow changing its form.',
		suggestion: 'Unlock it to remove its restrictions (File > Unlock…).'
	});
}

/** Says that Paste found no fields on the clipboard (section 6.15). */
export function notifyNoFieldsToPaste() {
	app.notify({
		kind: 'info',
		message: 'There are no form fields on the clipboard.',
		suggestion: 'Select fields in Prepare form and copy them (Ctrl+C) first.'
	});
}

/** Says what Find fields found: how many fields on how many pages, to check, with Undo
 * taking them all away. */
export function notifyFieldsFound(fields: number, pages: number, undo: () => void) {
	const many = fields === 1 ? '1 field' : `${fields.toLocaleString()} fields`;
	const where = pages === 1 ? '' : ` on ${pages.toLocaleString()} pages`;
	app.notify({
		kind: 'info',
		message: `Lectrix found ${many}${where} and added ${fields === 1 ? 'it' : 'them'} to the form.`,
		suggestion: 'Check their names and places; Undo takes them all away.',
		action: { label: 'Undo', run: undo }
	});
}

/** Says that Find fields found none. */
export function notifyNoFieldsFound() {
	app.notify({
		kind: 'info',
		message: 'Lectrix found no fields to add.',
		suggestion: 'Fields are found from lines, boxes and their labels; a scanned page has none until its text is recognized. Add fields with the tools in the bar.'
	});
}

/** Says that filling in took the form's XFA version out. */
export function notifyXfaRemoved() {
	app.notify({
		kind: 'info',
		message: 'This form also had an XFA version, which Lectrix took out so that every app shows what you fill in.',
		suggestion: 'Undo brings it back. Apps that showed the XFA version now show these fields, as Lectrix does.'
	});
}

/** Presses the push button `id` on `page`: its Reset Form action, or its script (with the
 * form's scripts on), as one undo step. */
export async function pressButton(tab: DocTab, page: number, id: number): Promise<void> {
	if (refuseFill(tab)) return;
	const change = await app.apply(tab, { kind: 'pressButton', page, id });
	if (change?.xfaRemoved) toldXfaRemoved(tab);
}

/** Edit > Clear form: every field back to its default value, as one undo step. */
export async function clearForm(tab: DocTab): Promise<void> {
	if (refuseFill(tab)) return;
	const before = tab.state.revision;
	const change = await app.apply(tab, { kind: 'resetForm' });
	if (!change) return;
	if (change.state.revision === before) {
		app.notify({ kind: 'info', message: 'The form’s fields have their default values already.' });
	} else if (change.xfaRemoved) {
		toldXfaRemoved(tab);
	}
}

/** The control that takes the focus for field `id` on `page` in this view, once it is on
 * screen: the field's own element, or the input, button or list inside it. */
export function fieldControl(tab: DocTab, page: number, id: number): HTMLElement | null {
	const box = document.querySelector<HTMLElement>(`[data-form-field="${tab.key}:${page}:${id}"]`);
	return box?.matches('[tabindex], input, textarea, button')
		? box
		: (box?.querySelector<HTMLElement>('input, textarea, button, [tabindex]') ?? null);
}

/**
 * Tab past the last field of a page (Shift+Tab before the first): the first fillable field
 * of the next page that has one (the last of the previous), scrolled to and focused.
 * Returns false when there is none within reach.
 */
export async function focusAcrossPages(tab: DocTab, page: number, step: 1 | -1): Promise<boolean> {
	for (let p = page + step, n = 0; p >= 0 && p < tab.pageCount && n < TAB_REACH; p += step, n++) {
		const text = await tab.loadText(p);
		const list = (text?.fields ?? []).filter(fillable);
		let f = step > 0 ? list[0] : list.at(-1);
		// A radio button field takes the focus at its button that is on (else its first).
		if (f?.kind === 'radio') {
			const group = radioGroup(list, f);
			f = group.find((g) => g.checked) ?? group[0];
		}
		if (!f) continue;
		tab.viewer?.reveal(p, f.rect);
		// The page is laid out once it is near the screen: wait a few frames for it.
		for (let frame = 0; frame < 30; frame++) {
			const el = fieldControl(tab, p, f.id);
			if (el) {
				el.focus();
				return true;
			}
			await new Promise((resolve) => requestAnimationFrame(resolve));
		}
		return false;
	}
	return false;
}
