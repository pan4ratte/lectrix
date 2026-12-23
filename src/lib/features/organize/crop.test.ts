import { describe, expect, it } from 'vitest';

import { dragged, fits, marginText, NO_MARGINS, parseMargin, scopePages } from './crop.ts';

const MM = 72 / 25.4;

describe('crop margins', () => {
	it('are typed in the system’s unit', () => {
		expect(marginText(10 * MM, 'de-DE')).toBe('10');
		expect(marginText(12.5 * MM, 'de-DE')).toBe('12,5');
		expect(marginText(36, 'en-US')).toBe('0.5');
		expect(parseMargin('12,5', 'de-DE')).toBeCloseTo(12.5 * MM, 1);
		expect(parseMargin(' 0 ', 'en-GB')).toBe(0);
		expect(parseMargin('0.5', 'en-US')).toBe(36);
		for (const bad of ['', '-1', 'ten', '1e3']) expect(parseMargin(bad, 'en-GB')).toBeNull();
	});

	it('must leave some of the page', () => {
		expect(fits(NO_MARGINS, 595, 842)).toBe(true);
		expect(fits({ top: 0, bottom: 0, left: 300, right: 292 }, 595, 842)).toBe(true);
		expect(fits({ top: 0, bottom: 0, left: 300, right: 293 }, 595, 842)).toBe(false);
	});
});

describe('the frame dragged over the page', () => {
	const from = { top: 10, right: 20, bottom: 30, left: 40 };

	it('moves the edges it is held by', () => {
		expect(dragged(from, 'n', 5, 15, 200, 300)).toEqual({ ...from, top: 25 });
		expect(dragged(from, 'se', 5, 15, 200, 300)).toEqual({ ...from, right: 15, bottom: 15 });
		expect(dragged(from, 'w', -100, 0, 200, 300)).toEqual({ ...from, left: 0 });
	});

	it('leaves the page some width, and stays on it', () => {
		expect(dragged(from, 'e', -500, 0, 200, 300).right).toBe(200 - 40 - 3);
		expect(dragged(from, 's', 0, 500, 200, 300).bottom).toBe(0);
	});

	it('keeps its size when the whole of it is moved', () => {
		expect(dragged(from, 'move', 100, -100, 200, 300)).toEqual({ top: 0, bottom: 40, left: 60, right: 0 });
	});
});

describe('the pages a crop goes on', () => {
	it('are those picked, all, or the odd or even ones', () => {
		expect(scopePages('picked', [4, 1], 6)).toEqual([1, 4]);
		expect(scopePages('all', [4], 3)).toEqual([0, 1, 2]);
		expect(scopePages('odd', [], 5)).toEqual([0, 2, 4]);
		expect(scopePages('even', [], 5)).toEqual([1, 3]);
	});
});
