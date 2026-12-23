// What the Crop dialog works out (section 6.7): margins typed in the system's unit, the
// frame dragged over the page, and the pages a crop goes on.
import { sizeUnit } from '#lib/features/create/options.ts';
import type { CropMargins } from '#lib/ipc/index.ts';

const MM = 72 / 25.4;

/** The least a page may keep of a side, in points (pdf-core's `organize::MIN_SIDE`). */
export const MIN_SIDE = 3;

export type Side = keyof CropMargins;

/** No crop. */
export const NO_MARGINS: CropMargins = { top: 0, right: 0, bottom: 0, left: 0 };

/** A margin of `points` as it is typed, in the system's unit: millimetres to a tenth,
 * inches to a hundredth, without trailing zeros. */
export function marginText(points: number, locale: string): string {
	const inches = sizeUnit(locale) === 'in';
	return (inches ? points / 72 : points / MM).toLocaleString(locale, {
		maximumFractionDigits: inches ? 2 : 1,
		useGrouping: false
	});
}

/** A margin typed in the system's unit, in points; null for what isn't a number from 0.
 * A comma is a decimal point too. */
export function parseMargin(text: string, locale: string): number | null {
	const trimmed = text.trim().replace(',', '.');
	if (!/^\d+(\.\d*)?$|^\.\d+$/.test(trimmed)) return null;
	const value = Number(trimmed) * (sizeUnit(locale) === 'in' ? 72 : MM);
	return Number.isFinite(value) ? Math.round(value * 100) / 100 : null;
}

/** Whether `margins` leave enough of a page of `width` × `height` points (its MediaBox as
 * it shows). */
export function fits(margins: CropMargins, width: number, height: number): boolean {
	return width - margins.left - margins.right >= MIN_SIDE && height - margins.top - margins.bottom >= MIN_SIDE;
}

/** What is dragged of the frame: an edge, a corner, or the whole frame. */
export type Grip = 'n' | 's' | 'e' | 'w' | 'nw' | 'ne' | 'sw' | 'se' | 'move';

/**
 * The margins once `grip` of the frame is dragged by `dx`, `dy` points (right and down) on
 * a page of `width` × `height` points, from the frame of `from`. Edges stop at the page's
 * and leave at least `MIN_SIDE` between them; the whole frame keeps its size.
 */
export function dragged(from: CropMargins, grip: Grip, dx: number, dy: number, width: number, height: number): CropMargins {
	if (grip === 'move') {
		const x = Math.min(Math.max(dx, -from.left), from.right);
		const y = Math.min(Math.max(dy, -from.top), from.bottom);
		return { top: from.top + y, bottom: from.bottom - y, left: from.left + x, right: from.right - x };
	}
	const m = { ...from };
	if (grip.includes('n')) m.top = clamp(from.top + dy, 0, height - from.bottom - MIN_SIDE);
	if (grip.includes('s')) m.bottom = clamp(from.bottom - dy, 0, height - from.top - MIN_SIDE);
	if (grip.includes('w')) m.left = clamp(from.left + dx, 0, width - from.right - MIN_SIDE);
	if (grip.includes('e')) m.right = clamp(from.right - dx, 0, width - from.left - MIN_SIDE);
	return m;
}

function clamp(v: number, lo: number, hi: number): number {
	return Math.min(Math.max(v, lo), Math.max(lo, hi));
}

/** Which pages a crop goes on: those it was opened for, all, or the odd or even ones (by
 * their place in the document: 1, 3, 5… and 2, 4, 6…). */
export type CropScope = 'picked' | 'all' | 'odd' | 'even';

/** The pages (0-based, in order) of `scope` in a document of `pageCount` pages, the
 * dialog opened for `picked`. */
export function scopePages(scope: CropScope, picked: readonly number[], pageCount: number): number[] {
	if (scope === 'picked') return [...picked].sort((a, b) => a - b);
	const all = Array.from({ length: pageCount }, (_, i) => i);
	if (scope === 'all') return all;
	return all.filter((i) => (scope === 'odd' ? i % 2 === 0 : i % 2 === 1));
}
