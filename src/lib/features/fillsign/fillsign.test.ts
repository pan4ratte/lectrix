import { describe, expect, it } from 'vitest';

import type { FillSignItem, FoundField } from '#lib/ipc/index.ts';

import { cssFontStack, liftScale, liftTransform } from './fonts.ts';

import {
	ASCENT,
	LINE_HEIGHT,
	MIN_FIT,
	clampBox,
	clickText,
	fieldUnder,
	fitSize,
	handleAngle,
	initialsOf,
	lineSnapAt,
	markBox,
	moveFrame,
	normalAngle,
	padStrokes,
	scaledBox,
	sizeKind,
	shapeBox,
	snapAt,
	stepSize,
	strokesPath,
	textTop,
	todayText,
	turnPoint,
	turnedBox
} from './fillsign.ts';

function field(kind: FoundField['kind'], rect: [number, number, number, number], extra: Partial<FoundField> = {}): FoundField {
	return { page: 0, kind, rect, name: null, tooltip: '', comb: null, multiline: false, group: null, choice: null, ...extra };
}

describe('placing', () => {
	it('puts a click in the middle of new text’s first line', () => {
		const { x, y } = clickText(100, 200, 10);
		expect(x).toBe(100);
		// The first baseline a little under the click: capitals stand around it.
		expect(y + ASCENT * 10).toBeCloseTo(203.5);
	});

	it('centres marks on the click', () => {
		expect(markBox(50, 60, 10)).toEqual([45, 55, 55, 65]);
	});

	it('makes a line straight across from the press, and a clicked one an inch long', () => {
		const h = (2 * LINE_HEIGHT) / 2;
		expect(shapeBox('line', 10, 20, 90, 35, 2)).toEqual([10, 20 - h, 90, 20 + h]);
		expect(shapeBox('line', 90, 20, 10, 20, 2)).toEqual([10, 20 - h, 90, 20 + h]);
		expect(shapeBox('line', 10, 20, 11, 21, 2)).toEqual([10, 20 - h, 82, 20 + h]);
	});

	it('makes an oval of the box dragged, or a default one around a click', () => {
		expect(shapeBox('oval', 50, 50, 10, 20, 2)).toEqual([10, 20, 50, 50]);
		expect(shapeBox('oval', 50, 50, 50, 50, 2)).toEqual([14, 38, 86, 62]);
	});

	it('keeps boxes on the page', () => {
		expect(clampBox([-5, 10, 15, 20], 100, 100)).toEqual([0, 10, 20, 20]);
		expect(clampBox([90, 95, 110, 105], 100, 100)).toEqual([80, 90, 100, 100]);
	});
});

describe('found fields', () => {
	it('writes text on a found field’s line, from its left', () => {
		const snap = snapAt([field('text', [100, 100, 300, 118])], 150, 110, 'text', 12);
		expect(snap?.kind).toBe('text');
		if (snap?.kind !== 'text') return;
		expect(snap.x).toBe(102);
		expect(snap.charSpacing).toBe(0);
		// 0.75 of the field's height at most.
		expect(snap.size).toBe(12);
		const baseline = snap.y + ASCENT * snap.size;
		expect(baseline).toBeGreaterThan(109);
		expect(baseline).toBeLessThan(118);
	});

	it('puts a comb’s characters one to a box', () => {
		const snap = snapAt([field('text', [0, 0, 100, 20], { comb: 10 })], 5, 5, 'text', 12);
		expect(snap?.kind).toBe('text');
		if (snap?.kind !== 'text') return;
		// Courier is 0.6 of the size wide: each character and its spacing make a box.
		expect(0.6 * snap.size + snap.charSpacing).toBeCloseTo(10);
		expect(snap.x).toBeCloseTo(snap.charSpacing / 2);
	});

	it('puts a mark in a found box, with the text tool too', () => {
		const snap = snapAt([field('checkbox', [10, 10, 20, 20])], 15, 15, 'check', 12);
		expect(snap).toEqual({ kind: 'mark', box: [11, 11, 19, 19], side: 8 });
		expect(snapAt([field('checkbox', [10, 10, 20, 20])], 15, 15, 'text', 12)?.kind).toBe('mark');
		expect(snapAt([field('checkbox', [10, 10, 20, 20])], 15, 15, 'line', 12)).toBeNull();
	});

	it('leaves clicks outside fields, and marks on text fields, alone', () => {
		expect(snapAt([field('text', [100, 100, 300, 118])], 50, 50, 'text', 12)).toBeNull();
		expect(snapAt([field('text', [100, 100, 300, 118])], 150, 110, 'check', 12)).toBeNull();
	});
});

describe('sizes', () => {
	it('steps a font size along the usual sizes', () => {
		expect(stepSize('text', 12, 1)).toBe(14);
		expect(stepSize('text', 12, -1)).toBe(11);
		expect(stepSize('text', 13, 1)).toBe(14);
		expect(stepSize('text', 13, -1)).toBe(12);
		expect(stepSize('text', 144, 1)).toBe(144);
		expect(stepSize('text', 4, -1)).toBe(4);
	});

	it('steps marks by a fifth and strokes by half a point', () => {
		expect(stepSize('check', 10, 1)).toBe(12);
		expect(stepSize('check', 12, -1)).toBe(10);
		expect(stepSize('line', 2, 1)).toBe(2.5);
		expect(stepSize('oval', 0.25, -1)).toBe(0.25);
	});

	it('scales a box from its opposite corner, keeping its shape', () => {
		expect(scaledBox([10, 10, 30, 20], 'se', 50, 25, 2)).toEqual([10, 10, 50, 30]);
		expect(scaledBox([10, 10, 30, 20], 'nw', 0, 0, 2)).toEqual([-10, 0, 30, 20]);
	});
});

describe('text', () => {
	it('places the first baseline ASCENT sizes under the top', () => {
		expect(textTop(100, 10)).toBeCloseTo(100 - ASCENT * 10);
	});

	it('writes today’s date in digits', () => {
		const text = todayText(new Date(2026, 11, 13), 'short', 'en-GB');
		expect(text).toBe('13/12/2026');
	});

	it('writes today’s date in the form chosen', () => {
		const d = new Date(2026, 0, 5);
		expect(todayText(d, 'iso')).toBe('2026-01-05');
		expect(todayText(d, 'dayMonthYearDots')).toBe('05.01.2026');
		expect(todayText(d, 'dayMonthYear')).toBe('05/01/2026');
		expect(todayText(d, 'monthDayYear')).toBe('01/05/2026');
		expect(todayText(d, 'long', 'en-GB')).toBe('5 January 2026');
	});

	it('makes initials of a name', () => {
		expect(initialsOf('Mark Twain')).toBe('MT');
		expect(initialsOf('jean-paul sartre')).toBe('JPS');
		expect(initialsOf('Анна Каренина')).toBe('АК');
	});
});

describe('drawn signatures', () => {
	it('crops the strokes to what was drawn, with room for the pen', () => {
		const ink = padStrokes(
			[
				[
					[100, 50],
					[140, 70]
				],
				[[120, 90]]
			],
			2
		);
		expect(ink).toEqual({
			kind: 'strokes',
			width: 42,
			height: 42,
			pen: 2,
			lines: [
				[
					[1, 1],
					[41, 21]
				],
				[[21, 41]]
			]
		});
		expect(padStrokes([], 2)).toBeNull();
	});

	it('draws a dot as a short stroke', () => {
		expect(strokesPath([[[1, 2]]])).toBe('M1.0 2.0l0.01 0');
		expect(
			strokesPath([
				[
					[0, 0],
					[3, 4]
				]
			])
		).toBe('M0.0 0.0L3.0 4.0');
	});
});

describe('lines and fitting', () => {
	it('puts text clicked above a line the page draws on the line, from the click', () => {
		const snap = lineSnapAt([[100, 300, 200]], 150, 190, 12);
		expect(snap?.kind).toBe('text');
		if (snap?.kind !== 'text') return;
		expect(snap.x).toBe(150);
		expect(snap.room).toBe(150);
		expect(snap.detected).toBe(false);
		// Its descenders clear the line.
		const baseline = snap.y + ASCENT * 12;
		expect(baseline).toBeLessThan(200 - 2);
		expect(baseline).toBeGreaterThan(200 - 6);
	});

	it('leaves clicks away from lines alone', () => {
		expect(lineSnapAt([[100, 300, 200]], 150, 150, 12)).toBeNull();
		expect(lineSnapAt([[100, 300, 200]], 50, 195, 12)).toBeNull();
		expect(lineSnapAt([[100, 300, 200]], 150, 210, 12)).toBeNull();
		// The nearer of two lines.
		const snap = lineSnapAt(
			[
				[100, 300, 200],
				[100, 300, 215]
			],
			150,
			212,
			12
		);
		expect(snap?.kind === 'text' && snap.room).toBe(150);
	});

	it('makes text smaller only as far as its line needs, in half points', () => {
		expect(fitSize(12, 5, 100)).toBe(12);
		expect(fitSize(12, 10, 100)).toBe(10);
		expect(fitSize(12, 11, 100)).toBe(9);
		expect(fitSize(12, 100, 100)).toBe(MIN_FIT);
		expect(fitSize(4, 100, 100)).toBe(4);
		expect(fitSize(12, 100, null)).toBe(12);
	});

	it('gives a found line field room to its end', () => {
		const snap = snapAt([field('text', [100, 100, 300, 116])], 150, 108, 'text', 12);
		expect(snap?.kind === 'text' && snap.room).toBe(196);
		const comb = snapAt([field('text', [100, 100, 200, 116], { comb: 5 })], 150, 108, 'text', 12);
		expect(comb?.kind === 'text' && comb.room).toBeNull();
	});

	it('finds the field a text item was put on, to fit it again', () => {
		const item = { kind: 'text', angle: 0, charSpacing: 0, rect: [102, 100, 160, 116] } as unknown as FillSignItem;
		const under = fieldUnder([field('text', [100, 100, 300, 116])], item);
		expect(under?.room).toBe(196);
		expect(fieldUnder([field('text', [100, 300, 300, 316])], item)).toBeNull();
	});
});

describe('turning', () => {
	it('keeps angles in (-180, 180]', () => {
		expect(normalAngle(270)).toBe(-90);
		expect(normalAngle(-180)).toBe(180);
		expect(normalAngle(360)).toBe(0);
		expect(normalAngle(45)).toBe(45);
	});

	it('turns with the handle, settling on quarter turns, by 15° with Shift', () => {
		// The handle straight above the centre: not turned; to its right: a quarter turn.
		expect(handleAngle(100, 100, 100, 50, false)).toBe(0);
		expect(handleAngle(100, 100, 150, 100, false)).toBe(90);
		expect(handleAngle(100, 100, 150, 97, false)).toBe(90);
		expect(handleAngle(100, 100, 150, 70, false)).toBeCloseTo(59, 0);
		expect(handleAngle(100, 100, 150, 70, true)).toBe(60);
		expect(handleAngle(100, 100, 50, 100, false)).toBe(-90);
	});

	it('turns points clockwise on the page', () => {
		const [x, y] = turnPoint(110, 100, 100, 100, 90);
		expect(x).toBeCloseTo(100);
		expect(y).toBeCloseTo(110);
	});

	it('shows a frame turned as its bounding box', () => {
		const b = turnedBox([0, 0, 40, 10], 90);
		expect(b[0]).toBeCloseTo(15);
		expect(b[1]).toBeCloseTo(-15);
		expect(b[2]).toBeCloseTo(25);
		expect(b[3]).toBeCloseTo(25);
		expect(turnedBox([0, 0, 40, 10], 0)).toEqual([0, 0, 40, 10]);
	});

	it('moves a turned frame as far as what it shows stays on the page', () => {
		// Turned a quarter, a frame 40 wide shows 40 high: it stops 20 above its centre.
		const f = moveFrame([0, 30, 40, 40], 90, 0, -100, 500, 500);
		expect(f[1] + 5).toBeCloseTo(20);
		expect(moveFrame([10, 10, 50, 20], 0, 5, 5, 500, 500)).toEqual([15, 15, 55, 25]);
	});
});

describe('sizes and fonts', () => {
	it('names what Smaller and Larger change', () => {
		expect(sizeKind(true, [{ kind: 'check' }], 'select')).toBe('text');
		expect(sizeKind(false, [{ kind: 'line' }, { kind: 'oval' }], 'text')).toBe('stroke');
		expect(sizeKind(false, [{ kind: 'text' }, { kind: 'line' }], 'text')).toBe('scale');
		expect(sizeKind(false, [], 'date')).toBe('text');
		expect(sizeKind(false, [], 'oval')).toBe('stroke');
		expect(sizeKind(false, [], 'signature')).toBe('scale');
	});

	it('shows fonts with Helvetica’s stand-ins behind them', () => {
		expect(cssFontStack('Helvetica')).toMatch(/^Helvetica, Arial/);
		expect(cssFontStack('Times')).toMatch(/^"Times New Roman"/);
		expect(cssFontStack('Courier')).toMatch(/^"Courier New"/);
		expect(cssFontStack('Segoe "UI"')).toMatch(/^"Segoe UI", Helvetica/);
	});
});

describe('items lifted off the page', () => {
	it('renders sharp but within 16 million pixels', () => {
		expect(liftScale(1.5, 2, 612, 792)).toBe(3);
		const s = liftScale(8, 2, 612, 792);
		expect(612 * s * 792 * s).toBeLessThanOrEqual(16e6 + 1e4);
	});

	it('moves, resizes and turns a drawing with its outline', () => {
		// The transform's functions applied to a point, the last first, as CSS does.
		const at = (t: string, x: number, y: number): [number, number] => {
			const fns = [...t.matchAll(/(\w+)\(([^)]*)\)/g)].reverse();
			for (const [, name, args] of fns) {
				const v = args!.split(',').map((a) => parseFloat(a));
				if (name === 'translate') [x, y] = [x + v[0]!, y + v[1]!];
				else if (name === 'scale') [x, y] = [x * v[0]!, y * v[1]!];
				else if (name === 'rotate') {
					const r = (v[0]! * Math.PI) / 180;
					[x, y] = [x * Math.cos(r) - y * Math.sin(r), x * Math.sin(r) + y * Math.cos(r)];
				}
			}
			return [Math.round(x * 1000) / 1000 + 0, Math.round(y * 1000) / 1000 + 0];
		};
		// Moved by (10, 5) points at 2 px a point.
		expect(at(liftTransform([0, 0, 10, 10], 0, [10, 5, 20, 15], 0, 2), 0, 0)).toEqual([20, 10]);
		// Twice as large, its top-left corner kept.
		expect(at(liftTransform([0, 0, 10, 10], 0, [0, 0, 20, 20], 0, 1), 10, 10)).toEqual([20, 20]);
		// A quarter turn round its centre: the top-left corner goes to the top-right.
		expect(at(liftTransform([0, 0, 10, 10], 0, [0, 0, 10, 10], 90, 1), 0, 0)).toEqual([10, 0]);
		// Back from a turn to upright.
		expect(at(liftTransform([0, 0, 10, 10], 90, [0, 0, 10, 10], 0, 1), 10, 0)).toEqual([0, 0]);
	});
});
