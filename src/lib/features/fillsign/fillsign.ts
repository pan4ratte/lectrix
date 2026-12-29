// Fill & Sign (section 6.15, ADR 0045): what the mode works out without Rust: where a new
// item goes for a click or a drag, the steps of its size, where a field found on the page
// puts text or a mark, and a text item's box as it is typed. Every box is in page points,
// in view space (the page as it is shown, at zoom 1), as Rust has them.

import type { DateFormat, FillSignItem, FillSignKind, FoundField, SignatureInkInput } from '#lib/ipc/index.ts';

export type Box = [number, number, number, number];

/** What the pointer does on the pages: picks and moves items, or places one. Date is text
 * with today's date; Signature and Initials place the kept or made signature. */
export type FillTool = 'select' | 'text' | 'date' | 'check' | 'cross' | 'dot' | 'line' | 'oval' | 'signature' | 'initials';

/** The tools that place a mark, and the kind of item each makes. */
export const MARK_TOOLS = [
	{ tool: 'check', label: 'Check mark' },
	{ tool: 'cross', label: 'Cross' },
	{ tool: 'dot', label: 'Dot' },
	{ tool: 'line', label: 'Line' },
	{ tool: 'oval', label: 'Oval' }
] as const satisfies readonly { tool: FillTool & FillSignKind; label: string }[];

/** A text item's lines as Rust draws them (`fillsign/draw.rs`): its box from 0.325 of the
 * size under the last baseline to 1.04 above the first, the lines a size apart. */
export const ASCENT = 1.04;
export const DESCENT = 0.325;
/** A line's box is this many strokes high, the line across its middle. */
export const LINE_HEIGHT = 5.1;

/** Sizes Rust accepts, in points. */
export const MIN_TEXT = 4;
export const MAX_TEXT = 144;
export const MIN_SIDE = 2;
export const MAX_SIDE = 2000;
const MIN_STROKE = 0.25;
const MAX_STROKE = 50;

/** What a new item is when nothing else says: a text's font size, a mark's side, a line's or
 * an oval's stroke, a signature's and initials' height, in points. */
export const DEFAULTS = {
	text: 12,
	mark: 12,
	stroke: 2,
	signature: 30,
	initials: 24
} as const;
/** A line or an oval placed by a click, in points. */
const CLICK_LINE = 72;
const CLICK_OVAL: [number, number] = [72, 24];
/** How far the pointer goes before a press becomes a drag, in points. */
export const MIN_DRAG = 4;

/** The font sizes A+ and A− step through; between two, to the next. */
const TEXT_SIZES = [4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 42, 48, 60, 72, 96, 120, 144];

export function itemKey(item: { page: number; id: number }): string {
	return `${item.page}:${item.id}`;
}

export function clampNumber(v: number, lo: number, hi: number): number {
	return Math.min(hi, Math.max(lo, v));
}

/** `b` moved, as little as can be, to lie on a page `width` by `height` (one larger than the
 * page keeps its top-left corner on it). */
export function clampBox(b: Box, width: number, height: number): Box {
	const w = b[2] - b[0];
	const h = b[3] - b[1];
	const x0 = clampNumber(b[0], 0, Math.max(0, width - w));
	const y0 = clampNumber(b[1], 0, Math.max(0, height - h));
	return [x0, y0, x0 + w, y0 + h];
}

/** The top of a text whose first baseline is at `baseline`. */
export function textTop(baseline: number, size: number): number {
	return baseline - ASCENT * size;
}

/** Where a click at (x, y) puts new text of `size`: its first line's middle at the click. */
export function clickText(x: number, y: number, size: number): { x: number; y: number } {
	return { x, y: textTop(y + 0.35 * size, size) };
}

/** A text item's box for `lines` of text, `width` across at most, from its top-left corner. */
export function textBox(x: number, y: number, size: number, lines: number, width: number): Box {
	return [x, y, x + width, y + (ASCENT + DESCENT) * size + (Math.max(1, lines) - 1) * size];
}

/** A mark of side `side` centred on (x, y). */
export function markBox(x: number, y: number, side: number): Box {
	const h = side / 2;
	return [x - h, y - h, x + h, y + h];
}

/** The box a line or an oval gets from a press at (x0, y0) let go at (x1, y1), or from a
 * click there (the two points the same). A line goes straight across from the press. */
export function shapeBox(kind: 'line' | 'oval', x0: number, y0: number, x1: number, y1: number, stroke: number): Box {
	const dragged = Math.abs(x1 - x0) >= MIN_DRAG || Math.abs(y1 - y0) >= MIN_DRAG;
	if (kind === 'line') {
		const h = (stroke * LINE_HEIGHT) / 2;
		if (!dragged) return [x0, y0 - h, x0 + CLICK_LINE, y0 + h];
		return [Math.min(x0, x1), y0 - h, Math.max(x0, x1, Math.min(x0, x1) + stroke * 3), y0 + h];
	}
	if (!dragged) {
		const [w, h] = CLICK_OVAL;
		return [x0 - w / 2, y0 - h / 2, x0 + w / 2, y0 + h / 2];
	}
	const min = stroke * 3;
	return [Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1, Math.min(x0, x1) + min), Math.max(y0, y1, Math.min(y0, y1) + min)];
}

/** The next size up (1) or down (-1) for A+ and A−: a text's font size along the usual
 * sizes, a mark's side and a signature's height by a fifth, a stroke by a half point. */
export function stepSize(kind: FillSignKind, size: number, direction: 1 | -1): number {
	switch (kind) {
		case 'text': {
			if (direction > 0) return TEXT_SIZES.find((s) => s > size + 0.01) ?? MAX_TEXT;
			return [...TEXT_SIZES].reverse().find((s) => s < size - 0.01) ?? MIN_TEXT;
		}
		case 'line':
		case 'oval':
			return clampNumber(Math.round((size + direction * 0.5) * 2) / 2, MIN_STROKE, MAX_STROKE);
		default: {
			const next = direction > 0 ? size * 1.2 : size / 1.2;
			return clampNumber(Math.round(next * 10) / 10, MIN_SIDE, MAX_SIDE);
		}
	}
}

/** Today's date as Add date writes it: the system's short form with digits, its long form,
 * or a fixed one (Settings > Forms and signatures, or the menu of Add date). */
export function todayText(now: Date = new Date(), format: DateFormat = 'short', locale?: string): string {
	const dd = String(now.getDate()).padStart(2, '0');
	const mm = String(now.getMonth() + 1).padStart(2, '0');
	const yyyy = String(now.getFullYear()).padStart(4, '0');
	switch (format) {
		case 'long':
			return now.toLocaleDateString(locale, { year: 'numeric', month: 'long', day: 'numeric' });
		case 'iso':
			return `${yyyy}-${mm}-${dd}`;
		case 'dayMonthYearDots':
			return `${dd}.${mm}.${yyyy}`;
		case 'dayMonthYear':
			return `${dd}/${mm}/${yyyy}`;
		case 'monthDayYear':
			return `${mm}/${dd}/${yyyy}`;
		default:
			return now.toLocaleDateString(locale, { year: 'numeric', month: '2-digit', day: '2-digit' });
	}
}

/** The date formats Add date offers, in the order shown. */
export const DATE_FORMATS: readonly DateFormat[] = ['short', 'long', 'iso', 'dayMonthYearDots', 'dayMonthYear', 'monthDayYear'];

/** A date format as menus name it: today's date written in it, and whose form it is. */
export function dateFormatLabel(format: DateFormat, now: Date = new Date()): string {
	const sample = todayText(now, format);
	if (format === 'short') return `${sample} (system, short)`;
	if (format === 'long') return `${sample} (system, long)`;
	return sample;
}

/** What a found field or a line on the page makes of a click: text that fits its line (a
 * comb's characters one to a box), with `room` points for it to its line's right end (null:
 * no limit), or a mark in its box. Text on a found field is `detected`. */
export type Snap =
	| { kind: 'text'; x: number; y: number; size: number; charSpacing: number; room: number | null; detected: boolean }
	| { kind: 'mark'; box: Box; side: number };

/** Courier's characters are this many sizes wide; comb text is written in it. */
const COURIER_WIDTH = 0.6;
/** Room left of text in a field, in points. */
const FIELD_INSET = 2;

/** The field found on the page under (x, y), as `tool` would fill it in; null for none. */
export function snapAt(fields: readonly FoundField[], x: number, y: number, tool: FillTool, size: number): Snap | null {
	const field = fields.find((f) => x >= f.rect[0] && x <= f.rect[2] && y >= f.rect[1] && y <= f.rect[3]);
	if (!field) return null;
	const [x0, y0, x1, y1] = field.rect;
	const w = x1 - x0;
	const h = y1 - y0;
	const boxy = field.kind === 'checkbox' || field.kind === 'radio';
	if (boxy) {
		if (tool === 'line' || tool === 'oval' || tool === 'signature' || tool === 'initials') return null;
		const side = clampNumber(Math.min(w, h) * 0.8, MIN_SIDE, MAX_SIDE);
		return { kind: 'mark', box: markBox((x0 + x1) / 2, (y0 + y1) / 2, side), side };
	}
	if (tool !== 'text' && tool !== 'date') return null;
	if (field.kind !== 'text' && field.kind !== 'date') return null;
	const middle = (y0 + y1) / 2;
	if (field.comb && field.comb > 1) {
		const cell = w / field.comb;
		const s = clampNumber(Math.min(size, cell / COURIER_WIDTH, h * 0.7), MIN_TEXT, MAX_TEXT);
		const charSpacing = Math.max(0, cell - COURIER_WIDTH * s);
		return { kind: 'text', x: x0 + charSpacing / 2, y: textTop(middle + 0.35 * s, s), size: s, charSpacing, room: null, detected: true };
	}
	const s = clampNumber(Math.min(size, h * 0.75), MIN_TEXT, MAX_TEXT);
	// A tall box (several lines) is written from its top; a line's from the middle.
	const tall = field.multiline && h > 3 * s;
	const baseline = tall ? y0 + FIELD_INSET + ASCENT * s : middle + 0.35 * s;
	const room = tall ? null : Math.max(0, w - 2 * FIELD_INSET);
	return { kind: 'text', x: x0 + FIELD_INSET, y: textTop(baseline, s), size: s, charSpacing: 0, room, detected: true };
}

/** The found field a text item stands on, as it was snapped there: the room to its right
 * end from the item's start, and the largest size it allows; null for none. */
export function fieldUnder(fields: readonly FoundField[], item: FillSignItem): { room: number; size: number } | null {
	if (item.kind !== 'text' || item.angle !== 0 || item.charSpacing > 0) return null;
	const [x, y0, , y1] = item.rect;
	const mid = (y0 + y1) / 2;
	const field = fields.find(
		(f) => (f.kind === 'text' || f.kind === 'date') && !f.comb && x >= f.rect[0] - 1 && x <= f.rect[2] && mid >= f.rect[1] - 2 && mid <= f.rect[3] + 2
	);
	if (!field) return null;
	return { room: Math.max(0, field.rect[2] - FIELD_INSET - x), size: clampNumber((field.rect[3] - field.rect[1]) * 0.75, MIN_TEXT, MAX_TEXT) };
}

/** A line to write on that the page draws: `[x0, x1, y]` in page points. */
export type WritingLine = readonly [number, number, number];

/** How far above a line a click puts text on it: this many font sizes, and at least this many
 * points; and how far under it. */
const LINE_REACH = 1.8;
const LINE_REACH_MIN = 14;
const LINE_UNDER = 3;
/** Text on a line stands this far above it, in points, so its descenders clear the line. */
const LINE_GAP = 1.5;

/** Text clicked just above a line the page draws (where no field was found): it stands on
 * the line from the click, with the room left to the line's end. Null for no line there. */
export function lineSnapAt(lines: readonly WritingLine[], x: number, y: number, size: number): Snap | null {
	const reach = Math.max(LINE_REACH_MIN, LINE_REACH * size);
	let best: WritingLine | null = null;
	for (const line of lines) {
		const [x0, x1, ly] = line;
		if (x < x0 - 2 || x > x1 - 4 || y < ly - reach || y > ly + LINE_UNDER) continue;
		if (!best || Math.abs(ly - y) < Math.abs(best[2] - y)) best = line;
	}
	if (!best) return null;
	const [x0, x1, ly] = best;
	const left = Math.max(x0, x);
	// The descenders' depth (Helvetica's is about 0.21 of the size) over the line.
	const baseline = ly - LINE_GAP - 0.21 * size;
	return { kind: 'text', x: left, y: textTop(baseline, size), size, charSpacing: 0, room: Math.max(0, x1 - left), detected: false };
}

/** The smallest font size text is shrunk to, to fit its line. */
export const MIN_FIT = 6;

/** The font size text of `base` points takes to fit `room` points, its widest line
 * `widthAt1` points wide at 1 point: `base` if it fits, else smaller by half points, down to
 * `MIN_FIT` (or `base`, if that is smaller). A null room is no limit. */
export function fitSize(base: number, widthAt1: number, room: number | null): number {
	if (room === null || widthAt1 <= 0 || widthAt1 * base <= room) return base;
	const fit = Math.floor((room / widthAt1) * 2) / 2;
	return Math.max(Math.min(MIN_FIT, base), Math.min(base, fit));
}

// ----- turning -----

/** `deg` in (-180, 180]. */
export function normalAngle(deg: number): number {
	let d = ((deg % 360) + 360) % 360;
	if (d > 180) d -= 360;
	return Math.abs(d) < 1e-9 ? 0 : d;
}

/** The angle the rotate handle, dragged to (x, y), gives an item centred on (cx, cy) (the
 * handle stands above an item not turned): with `steps` (Shift) by 15°, else to a tenth of a
 * degree, settling on a quarter turn within 4° of one. */
export function handleAngle(cx: number, cy: number, x: number, y: number, steps: boolean): number {
	const raw = (Math.atan2(y - cy, x - cx) * 180) / Math.PI + 90;
	if (steps) return normalAngle(Math.round(raw / 15) * 15);
	const quarter = Math.round(raw / 90) * 90;
	return normalAngle(Math.abs(raw - quarter) < 4 ? quarter : Math.round(raw * 10) / 10);
}

/** (x, y) turned by `deg` clockwise round (cx, cy) (page points, y down). */
export function turnPoint(x: number, y: number, cx: number, cy: number, deg: number): [number, number] {
	const r = (deg * Math.PI) / 180;
	const c = Math.cos(r);
	const s = Math.sin(r);
	const dx = x - cx;
	const dy = y - cy;
	return [cx + dx * c - dy * s, cy + dx * s + dy * c];
}

export function centreOf(b: Box): [number, number] {
	return [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
}

/** The box shown of a frame turned by `deg` round its centre. */
export function turnedBox(frame: Box, deg: number): Box {
	if (!deg) return frame;
	const [cx, cy] = centreOf(frame);
	const corners: [number, number][] = [
		[frame[0], frame[1]],
		[frame[2], frame[1]],
		[frame[2], frame[3]],
		[frame[0], frame[3]]
	];
	const pts = corners.map(([x, y]) => turnPoint(x, y, cx, cy, deg));
	const xs = pts.map((p) => p[0]);
	const ys = pts.map((p) => p[1]);
	return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** A frame turned by `deg`, moved by (dx, dy) as far as the box it shows stays on a page
 * `width` by `height`. */
export function moveFrame(frame: Box, deg: number, dx: number, dy: number, width: number, height: number): Box {
	const shown = turnedBox([frame[0] + dx, frame[1] + dy, frame[2] + dx, frame[3] + dy], deg);
	const kept = clampBox(shown, width, height);
	const mx = dx + kept[0] - shown[0];
	const my = dy + kept[1] - shown[1];
	return [frame[0] + mx, frame[1] + my, frame[2] + mx, frame[3] + my];
}

/** Where a corner handle drags a box that keeps its shape (text, marks, signatures): the
 * opposite corner stays, and the box grows or shrinks as far as the pointer leads. */
export function scaledBox(b: Box, corner: 'nw' | 'ne' | 'se' | 'sw', x: number, y: number, minHeight: number): Box {
	const w = b[2] - b[0];
	const h = b[3] - b[1];
	if (w <= 0 || h <= 0) return b;
	const ax = corner.includes('w') ? b[2] : b[0];
	const ay = corner.includes('n') ? b[3] : b[1];
	const k = Math.max(minHeight / h, Math.max(Math.abs(x - ax) / w, Math.abs(y - ay) / h));
	const nw = w * k;
	const nh = h * k;
	const x0 = corner.includes('w') ? ax - nw : ax;
	const y0 = corner.includes('n') ? ay - nh : ay;
	return [x0, y0, x0 + nw, y0 + nh];
}

/** The size an item has once resized from `from` to `to` (as Rust works it out). */
export function resizedSize(item: FillSignItem, from: Box, to: Box): number {
	const k = (to[3] - to[1]) / Math.max(1e-6, from[3] - from[1]);
	if (item.kind === 'text') return clampNumber(item.size * k, MIN_TEXT, MAX_TEXT);
	if (item.kind === 'line' || item.kind === 'oval') return item.size;
	return item.size * k;
}

/** The kinds as the step names and the list say them. */
export function kindLabel(kind: FillSignKind): string {
	switch (kind) {
		case 'text':
			return 'Text';
		case 'check':
			return 'Check mark';
		case 'cross':
			return 'Cross';
		case 'dot':
			return 'Dot';
		case 'line':
			return 'Line';
		case 'oval':
			return 'Oval';
		case 'signature':
			return 'Signature';
	}
}

/** A drawn signature's strokes as an SVG path, in its own units (y down). */
export function strokesPath(lines: readonly (readonly [number, number])[][]): string {
	return lines
		.map((line) => {
			if (!line.length) return '';
			const [first, ...rest] = line;
			const head = `M${first![0].toFixed(1)} ${first![1].toFixed(1)}`;
			// A dot (one point) is drawn as a short stroke, so its round cap shows.
			if (!rest.length) return `${head}l0.01 0`;
			return head + rest.map(([x, y]) => `L${x.toFixed(1)} ${y.toFixed(1)}`).join('');
		})
		.join('');
}

/** What a drawn signature sends to Rust: its strokes moved to the corner of the box they
 * fill with their pen, in tenths of a unit; null with nothing drawn. */
export function padStrokes(lines: readonly (readonly [number, number])[][], pen: number): SignatureInkInput | null {
	const drawn = lines.filter((l) => l.length > 0);
	if (!drawn.length) return null;
	let x0 = Infinity;
	let y0 = Infinity;
	let x1 = -Infinity;
	let y1 = -Infinity;
	for (const line of drawn) {
		for (const [x, y] of line) {
			x0 = Math.min(x0, x);
			y0 = Math.min(y0, y);
			x1 = Math.max(x1, x);
			y1 = Math.max(y1, y);
		}
	}
	const m = pen / 2;
	const round = (v: number) => Math.round(v * 10) / 10;
	return {
		kind: 'strokes',
		width: round(x1 - x0 + pen),
		height: round(y1 - y0 + pen),
		pen,
		lines: drawn.map((line) => line.map(([x, y]) => [round(x - x0 + m), round(y - y0 + m)] as [number, number]))
	};
}

/** The initials of a name: the first letter of each word, as capitals ("Mark Twain" → "MT"). */
export function initialsOf(name: string): string {
	return name
		.split(/[\s\-.]+/u)
		.map((w) => [...w][0] ?? '')
		.join('')
		.toLocaleUpperCase()
		.slice(0, 4);
}

/** What Smaller and Larger change (section 6.15): text's size, a stroke's width, or the
 * size of marks and signatures; for the text being typed, the items picked (several kinds:
 * each by its own, shown as sizes), or what the tool places next. */
export function sizeKind(typing: boolean, picked: readonly { kind: string }[], tool: FillTool): 'text' | 'stroke' | 'scale' {
	const of = (kind: string) => (kind === 'text' || kind === 'date' ? 'text' : kind === 'line' || kind === 'oval' ? 'stroke' : 'scale');
	if (typing) return 'text';
	if (picked.length) {
		const kinds = new Set(picked.map((i) => of(i.kind)));
		return kinds.size === 1 ? [...kinds][0]! : 'scale';
	}
	return of(tool);
}
