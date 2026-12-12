import { describe, expect, it } from 'vitest';

import type { FlattenedSaved, FormImportReport } from '#lib/ipc/index.ts';

import { exportedMessage, flattenQuestion, flattenedMessage, importedMessage } from './formdata.ts';

const report = (r: Partial<FormImportReport>): FormImportReport => ({
	filled: 0,
	unchanged: 0,
	unknown: [],
	refused: [],
	...r
});

describe('importedMessage', () => {
	it('says how many fields were filled in, with Undo', () => {
		const m = importedMessage('data.fdf', report({ filled: 12 }));
		expect(m.message).toBe('Filled in 12 fields from data.fdf.');
		expect(m.suggestion).toBe('Undo takes it back.');
		expect(importedMessage('data.fdf', report({ filled: 1 })).message).toBe('Filled in 1 field from data.fdf.');
	});

	it('names fields the form lacks and values it refused, the first few', () => {
		const m = importedMessage('data.xfdf', report({ filled: 2, unknown: ['a', 'b', 'c', 'd', 'e'], refused: ['country'] }));
		expect(m.suggestion).toContain('A field couldn’t take its value (“country”)');
		expect(m.suggestion).toContain('5 values are for fields this form doesn’t have (“a”, “b”, “c” and 2 more).');
		expect(m.suggestion).toMatch(/Undo takes it back\.$/);
	});

	it('says when the form has the values already', () => {
		expect(importedMessage('data.fdf', report({ unchanged: 4 })).message).toBe(
			'The form has the values in data.fdf already.'
		);
	});

	it('says when nothing could be filled in, and why it may be', () => {
		const m = importedMessage('other.fdf', report({ unknown: ['x'] }));
		expect(m.message).toBe('None of the values in other.fdf could be filled in.');
		expect(m.suggestion).toMatch(/for another form/);
	});
});

describe('flattenQuestion', () => {
	it('offers fields only or with the annotations when there are both', () => {
		const q = flattenQuestion('form.pdf', { fields: 10, annotations: 3 });
		expect(q.buttons.map((b) => b.id)).toEqual(['fields', 'all', 'cancel']);
		expect(q.buttons.find((b) => 'primary' in b && b.primary)?.id).toBe('fields');
		expect(q.detail).toBe('Its 3 annotations can be drawn in too, or stay annotations.');
		expect(q.message).toContain('form.pdf stays as it is.');
		expect(q.cancel).toBe('cancel');
	});

	it('asks once for fields alone, or annotations alone', () => {
		expect(flattenQuestion('a.pdf', { fields: 4, annotations: 0 }).buttons.map((b) => b.id)).toEqual([
			'fields',
			'cancel'
		]);
		const q = flattenQuestion('a.pdf', { fields: 0, annotations: 1 });
		expect(q.buttons.map((b) => b.id)).toEqual(['all', 'cancel']);
		expect(q.message).toContain('the 1 annotation of a.pdf');
	});
});

describe('flattenedMessage', () => {
	const saved = (fields: number, annotations: number, pdfa = false) =>
		({
			name: 'form (flattened).pdf',
			opened: null,
			flattened: { fields, annotations },
			pdfaRemoved: pdfa ? { part: 2, conformance: 'B' } : null
		}) as unknown as FlattenedSaved;

	it('names what was drawn in', () => {
		expect(flattenedMessage(saved(3, 0)).message).toBe(
			'Saved form (flattened).pdf, with its form fields drawn into its pages.'
		);
		expect(flattenedMessage(saved(3, 2)).message).toContain('form fields and annotations');
		expect(flattenedMessage(saved(0, 2)).message).toContain('its annotations drawn');
	});

	it('says when the copy no longer claims PDF/A', () => {
		expect(flattenedMessage(saved(1, 0, true)).suggestion).toMatch(/no longer claims to be PDF\/A-2b/);
	});
});

describe('exportedMessage', () => {
	it('names the file and the count', () => {
		expect(exportedMessage('form.xfdf', 7).message).toBe('Exported the values of 7 fields to form.xfdf.');
	});
});
