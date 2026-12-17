// Fill & Sign (section 6.15): the fonts text is written in, as CSS shows them, and how the
// drawings of items lifted off their page follow their outlines.

import type { Box } from './fillsign.ts';

/** The standard fonts every reader has, which Rust writes without embedding them. */
export const STANDARD_FONTS = ['Helvetica', 'Times', 'Courier'] as const;

const SANS = 'Helvetica, Arial, "Liberation Sans", "Nimbus Sans", sans-serif';
const SERIF = '"Times New Roman", Times, "Liberation Serif", "Nimbus Roman", serif';
const MONO = '"Courier New", Courier, "Liberation Mono", "Nimbus Mono PS", monospace';

/** The CSS `font-family` that shows text written in `font` (an item's font: a standard
 * font's name or an installed family), falling back on Helvetica's stand-ins as Rust falls
 * back on Helvetica. */
export function cssFontStack(font: string): string {
	switch (font) {
		case 'Helvetica':
			return SANS;
		case 'Times':
			return SERIF;
		case 'Courier':
			return MONO;
		default:
			return `"${font.replace(/["\\]/g, '')}", ${SANS}`;
	}
}

/** The scale the images of a lifted page are rendered at: sharp on screen (`k` CSS pixels
 * a point, `dpr` device pixels a CSS pixel), at most 16 million pixels. */
export function liftScale(k: number, dpr: number, width: number, height: number): number {
	const most = Math.sqrt(16e6 / Math.max(1, width * height));
	return Math.round(Math.min(k * dpr, most, 64) * 1000) / 1000;
}

/** The CSS transform (origin at the page's top-left corner, `k` CSS pixels a point) that
 * takes an item's drawing from its frame `from`, turned `fromAngle`, to `to`, turned
 * `toAngle`: round the old centre, unturned, stretched to the new frame's size, turned
 * again and put on the new centre. */
export function liftTransform(from: Box, fromAngle: number, to: Box, toAngle: number, k: number): string {
	const c0: [number, number] = [((from[0] + from[2]) / 2) * k, ((from[1] + from[3]) / 2) * k];
	const c1: [number, number] = [((to[0] + to[2]) / 2) * k, ((to[1] + to[3]) / 2) * k];
	const ratio = (a: number, b: number) => (Math.abs(b) > 1e-6 ? a / b : 1);
	const sx = ratio(to[2] - to[0], from[2] - from[0]);
	const sy = ratio(to[3] - to[1], from[3] - from[1]);
	return `translate(${c1[0]}px, ${c1[1]}px) rotate(${toAngle}deg) scale(${sx}, ${sy}) rotate(${-fromAngle}deg) translate(${-c0[0]}px, ${-c0[1]}px)`;
}
