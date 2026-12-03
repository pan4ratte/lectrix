import { describe, expect, it } from 'vitest';

import type { FormField } from '#lib/ipc/index.ts';

import { editorFontSize, fieldFrame, fieldLabel, fillable, radioGroup, sameChoice, suggestions, toggleChoice } from './fields.ts';

function field(more: Partial<FormField> = {}): FormField {
	return {
		id: 1,
		name: 'person.name',
		kind: 'text',
		rect: [100, 50, 300, 72],
		turn: 0,
		tooltip: null,
		readOnly: false,
		required: false,
		text: '',
		checked: false,
		canUncheck: true,
		options: [],
		selected: [],
		multiline: false,
		password: false,
		comb: false,
		scrolls: true,
		editable: false,
		multiSelect: false,
		maxLen: null,
		topIndex: 0,
		align: 'left',
		fontSize: 12,
		color: null,
		background: null,
		...more
	};
}

describe('form fields', () => {
	it('fills in what has a value and is not read-only', () => {
		expect(fillable(field())).toBe(true);
		expect(fillable(field({ readOnly: true }))).toBe(false);
		expect(fillable(field({ kind: 'signature' }))).toBe(false);
	});

	it('names a field by its tooltip, else the last part of its name', () => {
		expect(fieldLabel(field())).toBe('name');
		expect(fieldLabel(field({ tooltip: 'Full name', required: true }))).toBe('Full name (required)');
	});

	it('lays a turned field out as a text box editor', () => {
		expect(fieldFrame(field())).toEqual({ x: 100, y: 50, across: 200, down: 22, turn: 0 });
		// Turned a quarter: the text runs up the field from its lower-left corner.
		expect(fieldFrame(field({ rect: [100, 50, 122, 250], turn: 90 }))).toEqual({ x: 100, y: 250, across: 200, down: 22, turn: 90 });
	});

	it('types at the field’s size, or one that fits it', () => {
		expect(editorFontSize(field(), 22)).toBe(12);
		expect(editorFontSize(field({ fontSize: 0 }), 22)).toBe(18);
		expect(editorFontSize(field({ fontSize: 0, multiline: true }), 100)).toBe(12);
		expect(editorFontSize(field({ fontSize: 0 }), 5)).toBe(4);
	});

	it('groups radio buttons by field', () => {
		const a = field({ id: 1, kind: 'radio', name: 'colour' });
		const b = field({ id: 2, kind: 'radio', name: 'colour', readOnly: true });
		const c = field({ id: 3, kind: 'radio', name: 'colour' });
		const d = field({ id: 4, kind: 'radio', name: 'size' });
		expect(radioGroup([a, b, c, d], a).map((f) => f.id)).toEqual([1, 3]);
	});

	it('chooses list items one at a time, or several with Ctrl', () => {
		expect(toggleChoice(['a'], 'b', false, true)).toEqual(['b']);
		expect(toggleChoice(['a'], 'b', true, false)).toEqual(['b']);
		expect(toggleChoice(['a'], 'b', true, true)).toEqual(['a', 'b']);
		expect(toggleChoice(['a', 'b'], 'a', true, true)).toEqual(['b']);
		expect(sameChoice(['a', 'b'], ['b', 'a'])).toBe(true);
		expect(sameChoice(['a'], ['a', 'b'])).toBe(false);
	});

	it('offers an editable dropdown’s items that match what is typed', () => {
		const f = field({
			kind: 'combo',
			editable: true,
			options: [
				{ value: 'fr', label: 'France' },
				{ value: 'de', label: 'Germany' }
			]
		});
		expect(suggestions(f, '')).toHaveLength(2);
		expect(suggestions(f, 'germ').map((o) => o.value)).toEqual(['de']);
	});
});
