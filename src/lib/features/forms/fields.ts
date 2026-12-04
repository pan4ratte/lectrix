// Form fields on a page (section 6.15): what the field layer needs to place and drive them.
// Rust draws what a field shows; these say where its control lies and how it behaves.

import { textBoxFrame } from '#lib/features/annotations/geometry.ts';
import type { Rotation } from '#lib/features/viewer/layout.ts';
import type { FormField, KeyFilter } from '#lib/ipc/index.ts';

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

/**
 * Whether a text field takes `value` as it is typed, by its format script's keystroke
 * check (section 6.15): a number field takes digits, a sign and one decimal point (or
 * comma), as Acrobat's AFNumber_Keystroke does. The whole value is checked when the field
 * is left, by the script itself.
 */
export function keyAccepts(filter: KeyFilter, value: string): boolean {
	switch (filter) {
		case 'any':
			return true;
		case 'number':
			return /^[+-]?\d*\.?\d*$/.test(value);
		case 'numberComma':
			return /^[+-]?\d*[,.]?\d*$/.test(value);
	}
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/** The parts of a date format, as util.printd reads them: runs of one letter, an escaped
 * character, or other text. */
function dateTokens(format: string): string[] {
	return format.match(/(\\.|m+|d+|y+|H+|h+|M+|s+|t+|[^\\mdyHhMst]+)/g) ?? [];
}

const DATE_TOKENS = new Set(['d', 'dd', 'ddd', 'dddd', 'm', 'mm', 'mmm', 'mmmm', 'yy', 'yyyy']);

/** Whether a date picker can fill in a field with this date format: one of a day, a month
 * and a year, without a time. */
export function datePickable(format: string): boolean {
	const tokens = dateTokens(format);
	const has = (letter: string) => tokens.some((t) => t[0] === letter && DATE_TOKENS.has(t));
	return (
		has('d') &&
		has('m') &&
		has('y') &&
		tokens.every((t) => DATE_TOKENS.has(t) || t.startsWith('\\') || !/^[mdyHhMst]/.test(t))
	);
}

export interface CalendarDay {
	year: number;
	/** 1 to 12. */
	month: number;
	day: number;
}

/** A date written in a field's format, as util.printd writes it (the script reads it back). */
export function writeDate(format: string, date: CalendarDay): string {
	const weekday = new Date(date.year, date.month - 1, date.day).getDay();
	const days = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
	const two = (n: number) => String(n).padStart(2, '0');
	return dateTokens(format)
		.map((t) => {
			switch (t) {
				case 'mmmm':
					return MONTHS[date.month - 1];
				case 'mmm':
					return MONTHS[date.month - 1]!.slice(0, 3);
				case 'mm':
					return two(date.month);
				case 'm':
					return String(date.month);
				case 'dddd':
					return days[weekday];
				case 'ddd':
					return days[weekday]!.slice(0, 3);
				case 'dd':
					return two(date.day);
				case 'd':
					return String(date.day);
				case 'yyyy':
					return String(date.year);
				case 'yy':
					return two(date.year % 100);
				default:
					return t.startsWith('\\') ? t.slice(1) : t;
			}
		})
		.join('');
}

/** The date a field's text gives in its format, if it gives one (for the picker to start
 * at). A two-digit year is taken as this century's. */
export function readDate(format: string, text: string): CalendarDay | null {
	const parts: string[] = [];
	let pattern = '';
	for (const t of dateTokens(format)) {
		if (t === 'mmmm' || t === 'mmm' || t === 'dddd' || t === 'ddd') {
			pattern += '([A-Za-z]+)';
			parts.push(t);
		} else if (DATE_TOKENS.has(t)) {
			pattern += t === 'yyyy' ? '(\\d{4})' : '(\\d{1,2})';
			parts.push(t);
		} else {
			pattern += (t.startsWith('\\') ? t.slice(1) : t).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
		}
	}
	const found = new RegExp(`^\\s*${pattern}\\s*$`).exec(text);
	if (!found) return null;
	let year = NaN;
	let month = NaN;
	let day = NaN;
	parts.forEach((t, i) => {
		const v = found[i + 1]!;
		if (t[0] === 'y') year = t === 'yy' ? 2000 + Number(v) : Number(v);
		else if (t === 'mmmm' || t === 'mmm') month = MONTHS.findIndex((m) => m.toLowerCase().startsWith(v.toLowerCase().slice(0, 3))) + 1;
		else if (t[0] === 'm') month = Number(v);
		else if (t === 'd' || t === 'dd') day = Number(v);
	});
	const check = new Date(year, month - 1, day);
	if (!(month >= 1) || check.getFullYear() !== year || check.getMonth() !== month - 1 || check.getDate() !== day) return null;
	return { year, month, day };
}
