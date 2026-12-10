import { describe, expect, it } from 'vitest';

import type { DesignWidget, FieldFormat } from '#lib/ipc/index.ts';

import {
	alignBoxes,
	centerBoxes,
	clickBox,
	copyFields,
	distributeBoxes,
	dragBox,
	formatExample,
	formatNumber,
	gridBoxes,
	kindLabel,
	matchSizes,
	moveItem,
	nameTree,
	newFormat,
	notationName,
	pastedFields,
	printDate,
	printNumber,
	typedNumber,
	type Box
} from './prepare.ts';

describe('placing a field', () => {
	it('a click makes the kind’s size from the point, kept on the page', () => {
		expect(clickBox('text', 10, 20, 600, 800)).toEqual([10, 20, 160, 42]);
		expect(clickBox('checkbox', 595, 795, 600, 800)).toEqual([586, 786, 600, 800]);
	});

	it('a drag makes its size; checkboxes stay square', () => {
		expect(dragBox('text', 100, 100, 50, 80, 600, 800)).toEqual([50, 80, 100, 100]);
		expect(dragBox('checkbox', 10, 10, 30, 20, 600, 800)).toEqual([10, 10, 30, 30]);
		expect(dragBox('radio', 30, 30, 20, 10, 600, 800)).toEqual([10, 10, 30, 30]);
	});
});

describe('arranging fields', () => {
	const a: Box = [10, 10, 60, 30];
	const b: Box = [100, 50, 120, 60];
	const c: Box = [40, 200, 90, 220];

	it('aligns on the first field’s edges and centre lines', () => {
		expect(alignBoxes([a, b], 'left', a)[1]).toEqual([10, 50, 30, 60]);
		expect(alignBoxes([a, b], 'right', a)[1]).toEqual([40, 50, 60, 60]);
		expect(alignBoxes([a, b], 'top', a)[1]).toEqual([100, 10, 120, 20]);
		expect(alignBoxes([a, b], 'bottom', a)[1]).toEqual([100, 20, 120, 30]);
		expect(alignBoxes([a, b], 'centerX', a)[1]).toEqual([25, 50, 45, 60]);
		expect(alignBoxes([a, b], 'centerY', a)[1]).toEqual([100, 15, 120, 25]);
	});

	it('spreads fields evenly between the outer ones, by their centres', () => {
		const out = distributeBoxes([a, c, b], 'y');
		expect(out[0]).toEqual(a);
		expect(out[1]).toEqual(c);
		// Halfway between 20 and 210.
		expect((out[2]![1] + out[2]![3]) / 2).toBe(115);
		// Two fields stay where they are.
		expect(distributeBoxes([a, b], 'x')).toEqual([a, b]);
	});

	it('matches sizes from the top left corner', () => {
		expect(matchSizes([b], 'width', a)).toEqual([[100, 50, 150, 60]]);
		expect(matchSizes([b], 'height', a)).toEqual([[100, 50, 120, 70]]);
		expect(matchSizes([b], 'both', a)).toEqual([[100, 50, 150, 70]]);
	});

	it('centres what the fields cover on the page', () => {
		const out = centerBoxes([a, b], 'x', 200, 300);
		// They cover 10..120 (110 wide): centred, 45..155.
		expect(out[0]![0]).toBe(45);
		expect(out[1]![2]).toBe(155);
		expect(out[0]![1]).toBe(10);
	});

	it('makes a grid of copies right and down of the original', () => {
		const grid = gridBoxes([0, 0, 10, 5], 2, 3, 2, 1);
		expect(grid).toHaveLength(5);
		expect(grid[0]).toEqual({ box: [12, 0, 22, 5], row: 0, column: 1 });
		expect(grid[4]).toEqual({ box: [24, 6, 34, 11], row: 1, column: 2 });
	});
});

describe('lists', () => {
	it('moves an item one place', () => {
		expect(moveItem([1, 2, 3], 2, -1)).toEqual([2, 1, 3]);
		expect(moveItem([1, 2, 3], 3, 1)).toEqual([1, 2, 3]);
	});

	it('makes a tree of names by their dots', () => {
		const w = (name: string, id: number) => ({ name, id }) as DesignWidget;
		const tree = nameTree([w('b', 1), w('address.zip', 2), w('address.city', 3), w('a10', 4), w('a9', 5)]);
		expect(tree.map((n) => n.part)).toEqual(['a9', 'a10', 'address', 'b']);
		expect(tree[2]!.children.map((n) => n.name)).toEqual(['address.city', 'address.zip']);
		expect(tree[2]!.widgets).toEqual([]);
	});
});

describe('fields on the clipboard', () => {
	const field = (name: string, kind: DesignWidget['kind'] = 'text'): DesignWidget =>
		({ page: 2, id: 7, field: 7, name, kind, rect: [10, 20, 110, 40], widgets: 1, signed: false, props: { format: { kind: 'none' }, validation: { kind: 'none' }, calculation: { kind: 'none' } } }) as unknown as DesignWidget;

	it('come back as they went, with their names as the text', () => {
		const widgets = [field('a.b'), field('c', 'radio'), field('c', 'radio')];
		const { data, names } = copyFields(3, widgets);
		expect(names).toBe('a.b\nc');
		expect(pastedFields(data)).toEqual({ version: 2, doc: 3, page: 2, widgets });
	});

	it('anything else is no fields', () => {
		const good = JSON.parse(copyFields(3, [field('a')]).data) as Record<string, unknown>;
		const bad = (change: Record<string, unknown>) => JSON.stringify({ ...good, ...change });
		expect(pastedFields(null)).toBeNull();
		expect(pastedFields('not json')).toBeNull();
		expect(pastedFields('[1]')).toBeNull();
		expect(pastedFields(bad({ version: 1 }))).toBeNull();
		expect(pastedFields(bad({ widgets: [] }))).toBeNull();
		expect(pastedFields(bad({ widgets: [{ ...field('a'), kind: 'slider' }] }))).toBeNull();
		expect(pastedFields(bad({ widgets: [{ ...field('a'), rect: [10, 20, 5, 40] }] }))).toBeNull();
		expect(pastedFields(bad({ widgets: [{ ...field('a'), name: '' }] }))).toBeNull();
		expect(pastedFields(bad({ widgets: [{ ...field('a'), props: null }] }))).toBeNull();
		expect(pastedFields(bad({ widgets: [{ ...field('a'), props: { dateFormat: null } }] }))).toBeNull();
	});
});

describe('formats', () => {
	const number: Extract<FieldFormat, { kind: 'number' }> = { kind: 'number', decimals: 2, separator: 0, parentheses: false, red: false, currency: '', currencyPlace: 'before' };

	it('start a number format as Acrobat does', () => {
		expect(newFormat('number')).toEqual(number);
	});

	it('print numbers in each of Acrobat\'s separator styles', () => {
		expect([0, 1, 2, 3, 4].map((s) => printNumber(1234567.891, 2, s))).toEqual(['1,234,567.89', '1234567.89', '1.234.567,89', '1234567,89', "1'234'567.89"]);
		expect(printNumber(-0.004, 2, 0)).toBe('0.00');
		expect(printNumber(-12, 0, 0)).toBe('-12');
	});

	it('show negative numbers and currencies as Acrobat\'s AFNumber_Format does', () => {
		expect(formatNumber(-1234.5, number)).toEqual({ text: '-1,234.50', red: false });
		expect(formatNumber(-1234.5, { ...number, currency: '$' })).toEqual({ text: '-$1,234.50', red: false });
		expect(formatNumber(-1234.5, { ...number, currency: '€', currencyPlace: 'afterSpace', separator: 2 })).toEqual({ text: '-1.234,50 €', red: false });
		expect(formatNumber(-1234.5, { ...number, parentheses: true, red: true })).toEqual({ text: '(1,234.50)', red: true });
		expect(formatNumber(-5, { ...number, red: true, decimals: 0 })).toEqual({ text: '5', red: true });
		expect(formatNumber(5, { ...number, red: true, decimals: 0 })).toEqual({ text: '5', red: false });
	});

	it('print dates and times as util.printd does', () => {
		const d = new Date(2026, 10, 5, 14, 3, 9);
		expect(printDate('dd.mm.yyyy', d)).toBe('05.11.2026');
		expect(printDate('mmmm d, yyyy', d)).toBe('November 5, 2026');
		expect(printDate('ddd d-mmm-yy', d)).toBe('Thu 5-Nov-26');
		expect(printDate('h:MM tt', d)).toBe('2:03 pm');
		expect(printDate('HH:MM:ss', d)).toBe('14:03:09');
		expect(printDate('\\d\\a\\y d', d)).toBe('day 5');
	});

	it('give an example of each kind', () => {
		const now = new Date(2026, 10, 5, 14, 30);
		expect(formatExample(newFormat('percent'), now)).toEqual({ text: '12.50%', red: false });
		expect(formatExample(newFormat('date'), now)?.text).toBe('11/05/2026');
		expect(formatExample(newFormat('time'), now)?.text).toBe('14:30');
		expect(formatExample(newFormat('special'), now)?.text).toBe('12345');
		expect(formatExample(newFormat('none'), now)).toBeNull();
	});

	it('read numbers typed for a range', () => {
		expect(typedNumber(' ')).toBeNull();
		expect(typedNumber('1,5')).toBe(1.5);
		expect(typedNumber('-.25')).toBe(-0.25);
		expect(typedNumber('ten')).toBeNaN();
	});

	it('write field names for a formula', () => {
		expect(notationName('Unit price (net)')).toBe('Unit\\ price\\ \\(net\\)');
		expect(notationName('items.1')).toBe('items.1');
	});

	it('make a text field with a date format a date field', () => {
		expect(kindLabel({ kind: 'text', props: { format: newFormat('date') } })).toBe('Date field');
		expect(kindLabel({ kind: 'text', props: { format: newFormat('number') } })).toBe('Text field');
	});
});
