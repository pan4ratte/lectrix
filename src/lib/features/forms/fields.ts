// Form fields on a page (section 6.15): what the field layer needs to place and drive them.
// Rust draws what a field shows; these say where its control lies and how it behaves.

import { textBoxFrame } from '#lib/features/annotations/geometry.ts';
import type { Rotation } from '#lib/features/viewer/layout.ts';
import type { FormField } from '#lib/ipc/index.ts';

/** Inset of a field's text from its edge, in points, as Rust draws it for a 1 pt border. */
export const FIELD_PADDING = 2;

/** Largest size of automatically sized wrapped text (Acrobat's, as Rust draws it). */
const MAX_WRAPPED_AUTO_SIZE = 12;
const MIN_AUTO_SIZE = 4;

/** Whether the user can fill a field in: shown, not read-only, and of a kind that has a
 * value (a signature is signed, not filled in). */
export function fillable(f: FormField): boolean {
	return !f.readOnly && f.kind !== 'signature' && f.kind !== 'button';
}

/** A field's accessible name: what the form says it is for, else its name. */
export function fieldLabel(f: FormField): string {
	const name = f.tooltip?.trim() || f.name.split('.').at(-1) || f.name;
	return f.required ? `${name} (required)` : name;
}

/** Where a field's control lies, in page points: its corner, its size along and across its
 * text, and how far it is turned (as a text box's editor is laid out). */
export function fieldFrame(f: FormField): { x: number; y: number; across: number; down: number; turn: Rotation } {
	const turn = (f.turn % 360) as Rotation;
	const r = f.rect;
	return { ...textBoxFrame([r[0], r[1], r[2], r[3]], turn), turn };
}

/** The text size an editor over a field types in, in points: the field's own, or what fits
 * its height (one line) or Acrobat's size for wrapped text (several), as Rust lays it out. */
export function editorFontSize(f: FormField, down: number): number {
	if (f.fontSize > 0) return f.fontSize;
	if (f.multiline) return MAX_WRAPPED_AUTO_SIZE;
	return Math.max(MIN_AUTO_SIZE, down - 2 * FIELD_PADDING);
}

/** The radio buttons of one field on a page, in Tab order. */
export function radioGroup(fields: readonly FormField[], f: FormField): FormField[] {
	return fields.filter((g) => g.kind === 'radio' && g.name === f.name && fillable(g));
}

/** The value a list box shows chosen while it is being changed: the item clicked (with
 * Ctrl, or in a list that allows several, added or taken away). */
export function toggleChoice(selected: readonly string[], value: string, multi: boolean, add: boolean): string[] {
	if (!multi || !add) return [value];
	return selected.includes(value) ? selected.filter((v) => v !== value) : [...selected, value];
}

/** Whether two lists of chosen values are the same choice (order aside). */
export function sameChoice(a: readonly string[], b: readonly string[]): boolean {
	return a.length === b.length && a.every((v) => b.includes(v));
}

/** The items of an editable dropdown that match what is typed (all of them for nothing). */
export function suggestions(f: FormField, typed: string): FormField['options'] {
	const t = typed.trim().toLocaleLowerCase();
	if (!t) return f.options;
	return f.options.filter((o) => o.label.toLocaleLowerCase().includes(t));
}
