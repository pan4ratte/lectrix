// Prepare form (section 6.15, ADR 0040): what the mode works out on its own, without the
// document — the field tools, where a field goes, aligning, spacing and sizing several,
// copies in a grid. Boxes are page points in view space (top-left origin, y down).

import type { CalcOp, CurrencyPlace, DesignWidget, FieldFormat, FieldKind, NewFieldKind, SpecialKind, TabOrder } from '#lib/ipc/index.ts';

export type Box = [number, number, number, number];

/** What the pointer does on the pages: selects fields, or makes one of a kind. */
export type PrepareTool = 'select' | NewFieldKind;

/** The kinds of field the bar makes, in its order, with their names. */
export const FIELD_TOOLS: readonly { kind: NewFieldKind; label: string }[] = [
	{ kind: 'text', label: 'Text field' },
	{ kind: 'date', label: 'Date field' },
	{ kind: 'checkbox', label: 'Checkbox' },
	{ kind: 'radio', label: 'Radio button' },
	{ kind: 'combo', label: 'Dropdown' },
	{ kind: 'list', label: 'List box' },
	{ kind: 'button', label: 'Button' },
	{ kind: 'signature', label: 'Signature field' }
];

/** The size a click makes a field of `kind`, in points (a drag makes it the size dragged). */
export function defaultSize(kind: NewFieldKind): [number, number] {
	switch (kind) {
		case 'checkbox':
		case 'radio':
			return [14, 14];
		case 'date':
			return [100, 22];
		case 'list':
			return [150, 60];
		case 'button':
			return [72, 22];
		case 'signature':
			return [180, 36];
		default:
			return [150, 22];
	}
}

/** Smallest a drag makes a field, in points: anything less is a click. */
export const MIN_DRAG = 4;

/** The box a click at (x, y) makes: the kind's size with its top left corner there, kept on
 * a page `w` × `h`. */
export function clickBox(kind: NewFieldKind, x: number, y: number, w: number, h: number): Box {
	const [fw, fh] = defaultSize(kind);
	return clamp([x, y, x + fw, y + fh], w, h);
}

/** The box dragged from (x0, y0) to (x1, y1), on the page. A checkbox or radio button is
 * square, as Acrobat makes them. */
export function dragBox(kind: NewFieldKind, x0: number, y0: number, x1: number, y1: number, w: number, h: number): Box {
	let b: Box = [Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)];
	if (kind === 'checkbox' || kind === 'radio') {
		const side = Math.max(b[2] - b[0], b[3] - b[1]);
		b = [x1 >= x0 ? x0 : x0 - side, y1 >= y0 ? y0 : y0 - side, 0, 0];
		b[2] = b[0] + side;
		b[3] = b[1] + side;
	}
	return [Math.max(0, b[0]), Math.max(0, b[1]), Math.min(w, b[2]), Math.min(h, b[3])];
}

/** `b` moved to lie on a page `w` × `h`, as far as it fits. */
export function clamp(b: Box, w: number, h: number): Box {
	const dx = b[0] < 0 ? -b[0] : b[2] > w ? Math.max(w - b[2], -b[0]) : 0;
	const dy = b[1] < 0 ? -b[1] : b[3] > h ? Math.max(h - b[3], -b[1]) : 0;
	return [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
}

export function widgetKey(w: { page: number; id: number }): string {
	return `${w.page}:${w.id}`;
}

/** What `kindLabel` and `newKindOf` read of a widget. */
type KindOf = Pick<DesignWidget, 'kind'> & { props: { format: Pick<FieldFormat, 'kind'> } };

/** A widget's kind in words ("Text field"; a text field with a date format, "Date field"). */
export function kindLabel(w: KindOf): string {
	if (w.kind === 'text' && w.props.format.kind === 'date') return 'Date field';
	return KIND_LABELS[w.kind];
}

const KIND_LABELS: Record<FieldKind, string> = {
	text: 'Text field',
	checkbox: 'Checkbox',
	radio: 'Radio button',
	combo: 'Dropdown',
	list: 'List box',
	button: 'Button',
	signature: 'Signature field'
};

/** The kind to make a copy of a widget as. */
export function newKindOf(w: KindOf): NewFieldKind {
	if (w.kind === 'text' && w.props.format.kind === 'date') return 'date';
	return w.kind;
}

export type AlignEdge = 'left' | 'right' | 'top' | 'bottom' | 'centerX' | 'centerY';

/** Boxes aligned on `anchor`'s edge (or its centre line), as Acrobat aligns fields on the
 * one picked first. */
export function alignBoxes(boxes: readonly Box[], edge: AlignEdge, anchor: Box): Box[] {
	return boxes.map((b) => {
		const w = b[2] - b[0];
		const h = b[3] - b[1];
		switch (edge) {
			case 'left':
				return [anchor[0], b[1], anchor[0] + w, b[3]];
			case 'right':
				return [anchor[2] - w, b[1], anchor[2], b[3]];
			case 'top':
				return [b[0], anchor[1], b[2], anchor[1] + h];
			case 'bottom':
				return [b[0], anchor[3] - h, b[2], anchor[3]];
			case 'centerX': {
				const c = (anchor[0] + anchor[2]) / 2;
				return [c - w / 2, b[1], c + w / 2, b[3]];
			}
			case 'centerY': {
				const c = (anchor[1] + anchor[3]) / 2;
				return [b[0], c - h / 2, b[2], c + h / 2];
			}
		}
	});
}

/** Boxes spread evenly between the first and the last along `axis` (by their centres, as
 * Acrobat distributes fields); their order otherwise kept. */
export function distributeBoxes(boxes: readonly Box[], axis: 'x' | 'y'): Box[] {
	if (boxes.length < 3) return boxes.map((b) => [...b] as Box);
	const i0 = axis === 'x' ? 0 : 1;
	const i1 = axis === 'x' ? 2 : 3;
	const centre = (b: Box) => (b[i0] + b[i1]) / 2;
	const order = boxes.map((b, i) => i).sort((a, b) => centre(boxes[a]!) - centre(boxes[b]!));
	const first = centre(boxes[order[0]!]!);
	const last = centre(boxes[order[order.length - 1]!]!);
	const step = (last - first) / (order.length - 1);
	const out = boxes.map((b) => [...b] as Box);
	order.forEach((index, n) => {
		const b = out[index]!;
		const d = first + step * n - centre(b);
		b[i0] += d;
		b[i1] += d;
	});
	return out;
}

/** Boxes given `anchor`'s width, height or both, their top left corners kept. */
export function matchSizes(boxes: readonly Box[], which: 'width' | 'height' | 'both', anchor: Box): Box[] {
	const w = anchor[2] - anchor[0];
	const h = anchor[3] - anchor[1];
	return boxes.map((b) => [b[0], b[1], which === 'height' ? b[2] : b[0] + w, which === 'width' ? b[3] : b[1] + h]);
}

/** Boxes moved together so that what they cover is centred on a page `w` × `h`, across,
 * down or both. */
export function centerBoxes(boxes: readonly Box[], axis: 'x' | 'y' | 'both', w: number, h: number): Box[] {
	if (!boxes.length) return [];
	const x0 = Math.min(...boxes.map((b) => b[0]));
	const y0 = Math.min(...boxes.map((b) => b[1]));
	const x1 = Math.max(...boxes.map((b) => b[2]));
	const y1 = Math.max(...boxes.map((b) => b[3]));
	const dx = axis === 'y' ? 0 : (w - (x1 - x0)) / 2 - x0;
	const dy = axis === 'x' ? 0 : (h - (y1 - y0)) / 2 - y0;
	return boxes.map((b) => [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy]);
}

/** The boxes of a grid of copies of `b`: `columns` across and `rows` down, `gapX` and
 * `gapY` points apart, the original at the top left (not among them). */
export function gridBoxes(b: Box, rows: number, columns: number, gapX: number, gapY: number): { box: Box; row: number; column: number }[] {
	const w = b[2] - b[0];
	const h = b[3] - b[1];
	const out: { box: Box; row: number; column: number }[] = [];
	for (let row = 0; row < rows; row++) {
		for (let column = 0; column < columns; column++) {
			if (row === 0 && column === 0) continue;
			const x = b[0] + column * (w + gapX);
			const y = b[1] + row * (h + gapY);
			out.push({ box: [x, y, x + w, y + h], row, column });
		}
	}
	return out;
}

/** Whether every box of a grid lies on a page `w` × `h`. */
export function fitsOnPage(boxes: readonly Box[], w: number, h: number): boolean {
	return boxes.every((b) => b[0] >= -0.01 && b[1] >= -0.01 && b[2] <= w + 0.01 && b[3] <= h + 0.01);
}

/** The tab orders in words, for the Fields pane's menu. */
export const TAB_ORDERS: readonly { value: TabOrder; label: string }[] = [
	{ value: 'rows', label: 'By rows' },
	{ value: 'columns', label: 'By columns' },
	{ value: 'structure', label: 'By document structure' },
	{ value: 'manual', label: 'By hand' }
];

/** A list moved one place: `item` swapped with its neighbour before (-1) or after (1). */
export function moveItem<T>(list: readonly T[], item: T, step: -1 | 1): T[] {
	const i = list.indexOf(item);
	const j = i + step;
	if (i < 0 || j < 0 || j >= list.length) return [...list];
	const out = [...list];
	[out[i], out[j]] = [out[j]!, out[i]!];
	return out;
}

/** Field names as a tree, by the dots in them: groups first in name order, then fields. */
export interface NameNode {
	/** The part of the name at this level. */
	part: string;
	/** The full name. */
	name: string;
	/** The widgets of the field with this name (none for a group). */
	widgets: DesignWidget[];
	children: NameNode[];
}

export function nameTree(widgets: readonly DesignWidget[]): NameNode[] {
	const root: NameNode = { part: '', name: '', widgets: [], children: [] };
	for (const w of widgets) {
		let node = root;
		const parts = w.name.split('.');
		parts.forEach((part, i) => {
			const name = parts.slice(0, i + 1).join('.');
			let child = node.children.find((c) => c.part === part);
			if (!child) {
				child = { part, name, widgets: [], children: [] };
				node.children.push(child);
			}
			node = child;
		});
		node.widgets.push(w);
	}
	const sort = (nodes: NameNode[]) => {
		nodes.sort((a, b) => a.part.localeCompare(b.part, undefined, { numeric: true, sensitivity: 'base' }));
		for (const n of nodes) sort(n.children);
	};
	sort(root.children);
	return root.children;
}

/** The date formats a date field offers, as Acrobat's Format tab lists them. */
export const DATE_FORMATS: readonly string[] = [
	'm/d',
	'm/d/yy',
	'm/d/yyyy',
	'mm/dd/yy',
	'mm/dd/yyyy',
	'mm/yy',
	'mm/yyyy',
	'd-mmm',
	'd-mmm-yy',
	'd-mmm-yyyy',
	'dd-mmm-yy',
	'dd-mmm-yyyy',
	'yy-mm-dd',
	'yyyy-mm-dd',
	'mmm-yy',
	'mmm-yyyy',
	'mmm d, yyyy',
	'mmmm d, yyyy',
	'mmmm-yy',
	'mmmm-yyyy',
	'dd.mm.yyyy',
	'dd/mm/yyyy'
];

/** The text a number field holds, as a whole number from `min` up; null if it isn't one. */
export function wholeNumber(text: string, min: number): number | null {
	const t = text.trim();
	if (!/^\d+$/.test(t)) return null;
	const n = Number(t);
	return n >= min ? n : null;
}

/** Fields copied in Prepare form, as they go on the system clipboard (`version` changes
 * when what a widget carries does, so an older Lectrix's fields aren't misread). */
export interface CopiedFields {
	version: typeof COPIED_VERSION;
	/** The document they were copied from, for a radio button to join its group there. */
	doc: number;
	/** The page the first was on, for pasting there a little lower and to the right. */
	page: number;
	widgets: DesignWidget[];
}

export const COPIED_VERSION = 2;

const KINDS: readonly FieldKind[] = ['text', 'checkbox', 'radio', 'combo', 'list', 'button', 'signature'];

/** What `copyFields` puts on the clipboard: the fields as JSON, and their names as the
 * clipboard's text, for pasting into another app. */
export function copyFields(doc: number, widgets: readonly DesignWidget[]): { data: string; names: string } {
	const copied: CopiedFields = { version: COPIED_VERSION, doc, page: widgets[0]?.page ?? 0, widgets: [...widgets] };
	return { data: JSON.stringify(copied), names: [...new Set(widgets.map((w) => w.name))].join('\n') };
}

/** The fields in what the clipboard held, or null when it isn't fields this Lectrix can
 * paste. */
export function pastedFields(data: string | null): CopiedFields | null {
	if (!data) return null;
	let value: unknown;
	try {
		value = JSON.parse(data);
	} catch {
		return null;
	}
	if (!isObject(value) || value.version !== COPIED_VERSION || !isWhole(value.doc) || !isWhole(value.page)) return null;
	const widgets = value.widgets;
	if (!Array.isArray(widgets) || !widgets.length || !widgets.every(isWidget)) return null;
	return { version: COPIED_VERSION, doc: value.doc, page: value.page, widgets };
}

function isObject(v: unknown): v is Record<string, unknown> {
	return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function isWhole(v: unknown): v is number {
	return typeof v === 'number' && Number.isInteger(v) && v >= 0;
}

function isWidget(v: unknown): v is DesignWidget {
	if (!isObject(v)) return false;
	const { page, id, field, name, kind, rect, props } = v;
	return (
		isWhole(page) &&
		isWhole(id) &&
		isWhole(field) &&
		typeof name === 'string' &&
		name.length > 0 &&
		KINDS.includes(kind as FieldKind) &&
		Array.isArray(rect) &&
		rect.length === 4 &&
		rect.every((n) => typeof n === 'number' && Number.isFinite(n)) &&
		rect[2] > rect[0] &&
		rect[3] > rect[1] &&
		isObject(props) &&
		isObject(props.format) &&
		typeof props.format.kind === 'string' &&
		isObject(props.validation) &&
		isObject(props.calculation)
	);
}

// ----- Format, Validate and Calculate (ADR 0041) -----

/** Acrobat's time formats, in its Format tab's order. */
export const TIME_FORMATS: readonly string[] = ['HH:MM', 'h:MM tt', 'HH:MM:ss', 'h:MM:ss tt'];

/** Acrobat's separator styles, by number. */
export const SEPARATORS: readonly { value: number; label: string }[] = [
	{ value: 0, label: '1,234.56' },
	{ value: 1, label: '1234.56' },
	{ value: 2, label: '1.234,56' },
	{ value: 3, label: '1234,56' },
	{ value: 4, label: "1'234.56" }
];

/** Acrobat's currency menu: the symbols it writes, in its order. */
export const CURRENCIES: readonly { value: string; label: string }[] = [
	{ value: '', label: 'None' },
	{ value: '$', label: 'Dollar ($)' },
	{ value: '€', label: 'Euro (€)' },
	{ value: 'CHF', label: 'Swiss franc (CHF)' },
	{ value: 'kr', label: 'Krona (kr)' },
	{ value: 'TL', label: 'Lira (TL)' },
	{ value: '£', label: 'Pound (£)' },
	{ value: 'R', label: 'Rand (R)' },
	{ value: '¥', label: 'Yen (¥)' },
	{ value: 'zł', label: 'Złoty (zł)' },
	{ value: 'R$', label: 'Real (R$)' },
	{ value: 'NT$', label: 'New Taiwan dollar (NT$)' },
	{ value: '₩', label: 'Won (₩)' },
	{ value: 'Kč', label: 'Koruna (Kč)' },
	{ value: 'Ft', label: 'Forint (Ft)' },
	{ value: 'Lt', label: 'Litas (Lt)' },
	{ value: 'Ls', label: 'Lats (Ls)' },
	{ value: 'лв', label: 'Lev (лв)' },
	{ value: 'lei', label: 'Leu (lei)' },
	{ value: '₴', label: 'Hryvnia (₴)' },
	{ value: 'руб', label: 'Ruble (руб)' },
	{ value: 'р.', label: 'Ruble (р.)' },
	{ value: 'kn', label: 'Kuna (kn)' }
];

export const CURRENCY_PLACES: readonly { value: CurrencyPlace; label: string }[] = [
	{ value: 'before', label: 'Before, no space' },
	{ value: 'beforeSpace', label: 'Before, with a space' },
	{ value: 'after', label: 'After, no space' },
	{ value: 'afterSpace', label: 'After, with a space' }
];

export const SPECIALS: readonly { value: SpecialKind; label: string }[] = [
	{ value: 'zipCode', label: 'ZIP code' },
	{ value: 'zipCode4', label: 'ZIP code + 4' },
	{ value: 'phone', label: 'Phone number' },
	{ value: 'ssn', label: 'Social security number' },
	{ value: 'mask', label: 'Mask' }
];

export const CALC_OPS: readonly { value: CalcOp; label: string }[] = [
	{ value: 'sum', label: 'Sum (+)' },
	{ value: 'product', label: 'Product (×)' },
	{ value: 'average', label: 'Average' },
	{ value: 'min', label: 'Minimum' },
	{ value: 'max', label: 'Maximum' }
];

/** A format of `kind` as it starts when picked (Acrobat's defaults). */
export function newFormat(kind: FieldFormat['kind']): FieldFormat {
	switch (kind) {
		case 'number':
			return { kind, decimals: 2, separator: 0, parentheses: false, red: false, currency: '', currencyPlace: 'before' };
		case 'percent':
			return { kind, decimals: 2, separator: 0 };
		case 'date':
			return { kind, format: DATE_FORMATS[4]! };
		case 'time':
			return { kind, format: TIME_FORMATS[0]! };
		case 'special':
			return { kind, special: 'zipCode', mask: '' };
		case 'custom':
			return { kind, format: '', keystroke: '' };
		default:
			return { kind: 'none' };
	}
}

/** A number as Acrobat's printf writes it with a separator style: `decimals` after the
 * mark, the sign kept. */
export function printNumber(value: number, decimals: number, separator: number): string {
	const seps: [string, string][] = [
		[',', '.'],
		['', '.'],
		['.', ','],
		['', ','],
		["'", '.']
	];
	const [group, mark] = seps[separator] ?? seps[0]!;
	const text = Math.abs(value).toFixed(decimals);
	const [whole, frac] = text.split('.') as [string, string | undefined];
	let out = '';
	for (let i = 0; i < whole.length; i++) {
		if (i > 0 && (whole.length - i) % 3 === 0) out += group;
		out += whole[i];
	}
	if (frac !== undefined) out += mark + frac;
	return (value < 0 && Number(text) !== 0 ? '-' : '') + out;
}

/** `value` as a number format shows it (Acrobat's `AFNumber_Format`), and whether in red. */
export function formatNumber(value: number, f: Extract<FieldFormat, { kind: 'number' }>): { text: string; red: boolean } {
	const negative = value < 0;
	const symbol = f.currency.trim();
	const before = !symbol || f.currencyPlace === 'before' || f.currencyPlace === 'beforeSpace';
	const currency = !symbol ? '' : f.currencyPlace === 'beforeSpace' ? `${symbol} ` : f.currencyPlace === 'afterSpace' ? ` ${symbol}` : symbol;
	let text = printNumber(value, f.decimals, f.separator);
	if ((f.parentheses || f.red || before) && text.startsWith('-')) text = text.slice(1);
	let out = negative && before && !f.parentheses && !f.red ? '-' : '';
	if (negative && f.parentheses) out += '(';
	out += before ? currency + text : text + currency;
	if (negative && f.parentheses) out += ')';
	return { text: out, red: negative && f.red };
}

const MONTH_NAMES = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const DAY_NAMES = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

/** `date` as a date or time format writes it (Acrobat's `util.printd`): mmmm, mmm, mm, m,
 * dddd, ddd, dd, d, yyyy, yy, HH, H, hh, h, MM, M, ss, s, tt, t; a backslash keeps the
 * character after it. */
export function printDate(format: string, date: Date): string {
	const two = (n: number) => String(n).padStart(2, '0');
	const hours12 = ((date.getHours() + 11) % 12) + 1;
	const tokens: Record<string, () => string> = {
		mmmm: () => MONTH_NAMES[date.getMonth()]!,
		mmm: () => MONTH_NAMES[date.getMonth()]!.slice(0, 3),
		mm: () => two(date.getMonth() + 1),
		m: () => String(date.getMonth() + 1),
		dddd: () => DAY_NAMES[date.getDay()]!,
		ddd: () => DAY_NAMES[date.getDay()]!.slice(0, 3),
		dd: () => two(date.getDate()),
		d: () => String(date.getDate()),
		yyyy: () => String(date.getFullYear()),
		yy: () => two(date.getFullYear() % 100),
		HH: () => two(date.getHours()),
		H: () => String(date.getHours()),
		hh: () => two(hours12),
		h: () => String(hours12),
		MM: () => two(date.getMinutes()),
		M: () => String(date.getMinutes()),
		ss: () => two(date.getSeconds()),
		s: () => String(date.getSeconds()),
		tt: () => (date.getHours() < 12 ? 'am' : 'pm'),
		t: () => (date.getHours() < 12 ? 'a' : 'p')
	};
	const names = Object.keys(tokens).sort((a, b) => b.length - a.length);
	let out = '';
	for (let i = 0; i < format.length; ) {
		if (format[i] === '\\' && i + 1 < format.length) {
			out += format[i + 1];
			i += 2;
			continue;
		}
		const name = names.find((n) => format.startsWith(n, i));
		if (name) {
			out += tokens[name]!();
			i += name.length;
		} else {
			out += format[i];
			i++;
		}
	}
	return out;
}

/** An example of what a format shows, for the properties ("-1,234.56"), or null. */
export function formatExample(f: FieldFormat, now: Date): { text: string; red: boolean } | null {
	switch (f.kind) {
		case 'number':
			return formatNumber(-1234.5, f);
		case 'percent':
			return { text: printNumber(12.5, f.decimals, f.separator) + '%', red: false };
		case 'date':
		case 'time':
			return f.format.trim() ? { text: printDate(f.format, now), red: false } : null;
		case 'special': {
			const examples: Record<SpecialKind, string> = {
				zipCode: '12345',
				zipCode4: '12345-6789',
				phone: '(555) 123-4567',
				ssn: '123-45-6789',
				mask: ''
			};
			return f.special === 'mask' ? null : { text: examples[f.special], red: false };
		}
		default:
			return null;
	}
}

/** A number typed in a properties box, or null when the box is empty; NaN when it isn't a
 * number. A decimal comma is taken as a point. */
export function typedNumber(text: string): number | null {
	const t = text.trim().replace(',', '.');
	if (!t) return null;
	return /^[+-]?(\d+\.?\d*|\.\d+)$/.test(t) ? Number(t) : NaN;
}

/** A field name as simplified field notation writes it: a backslash before a space, a
 * sign, a bracket or a backslash in it ("Unit\ Price"). */
export function notationName(name: string): string {
	return name.replace(/[\s+\-*/()\\]/g, (c) => '\\' + c);
}
