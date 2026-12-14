import { describe, expect, it } from 'vitest';

import type { FoundField } from '#lib/ipc/index.ts';

import {
	ASCENT,
	LINE_HEIGHT,
	clampBox,
	clickText,
	initialsOf,
	markBox,
	padStrokes,
	scaledBox,
	shapeBox,
	snapAt,
	stepSize,
	strokesPath,
	textTop,
	todayText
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
		const text = todayText(new Date(2026, 11, 13), 'en-GB');
		expect(text).toBe('13/12/2026');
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
