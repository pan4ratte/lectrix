import { describe, expect, it } from 'vitest';

import {
	bookMarginOptions,
	defaultSettings,
	marginForPage,
	marginOptions,
	pagePaperLabel,
	parseSize,
	regionPaper,
	sizeLimitsText,
	sizeText,
	sizeUnit,
	textSizeOptions
} from './options.ts';

describe('the paper of the system’s region', () => {
	it('is Letter where Letter is used, A4 elsewhere', () => {
		expect(regionPaper('en-US')).toBe('letter');
		expect(regionPaper('es-MX')).toBe('letter');
		expect(regionPaper('fr-CA')).toBe('letter');
		expect(regionPaper('en-GB')).toBe('a4');
		expect(regionPaper('ru-RU')).toBe('a4');
		expect(regionPaper('de')).toBe('a4');
		// A language alone stands for its likeliest region.
		expect(regionPaper('en')).toBe('letter');
		expect(regionPaper('not a locale')).toBe('a4');
	});

	it('starts each picture at its own size, without margins, as it is, in one PDF', () => {
		expect(defaultSettings('en-GB')).toEqual({
			pageSize: 'picture',
			paper: 'a4',
			customWidth: 595.28,
			customHeight: 841.89,
			margin: 0,
			quality: 'original',
			bookPage: 'a5',
			bookWidth: 419.53,
			bookHeight: 595.28,
			bookMargin: 42.52,
			textSize: 11,
			perFile: false
		});
	});
});

describe('margins', () => {
	it('are offered in the system’s units', () => {
		expect(marginOptions('en-US', 0).options.map((o) => o.label)).toEqual(['None', 'Small (¼ in)', 'Medium (½ in)', 'Large (1 in)']);
		expect(marginOptions('de-DE', 0).options.map((o) => o.label)).toEqual(['None', 'Small (5 mm)', 'Medium (10 mm)', 'Large (20 mm)']);
	});

	it('find the one picked though Rust keeps it a little off', () => {
		const { options, value } = marginOptions('de-DE', 28.346457);
		expect(options).toHaveLength(4);
		expect(value).toBe(28.35);
		expect(marginOptions('en-US', 36.00001).value).toBe(36);
	});

	it('show one kept from other units among them', () => {
		const { options, value } = marginOptions('en-US', 28.35);
		expect(value).toBe(28.35);
		expect(options.map((o) => o.label)).toEqual(['None', 'Small (¼ in)', '0.39 in', 'Medium (½ in)', 'Large (1 in)']);
	});
});

describe('e-books’ pages', () => {
	it('begin with the margins there are in the system’s units', () => {
		expect(bookMarginOptions('de-DE', 42.519684).value).toBe(42.52);
		expect(bookMarginOptions('de-DE', 42.519684).options).toHaveLength(5);
		expect(bookMarginOptions('en-US', 42.519684).options.map((o) => o.label)).toEqual([
			'None',
			'Small (0.2 in)',
			'Medium (0.6 in)',
			'Large (1 in)'
		]);
	});

	it('have small margins on an e-reader’s, unless others were picked', () => {
		expect(marginForPage('a5', 'ereader', 42.519684)).toBe(14.17);
		expect(marginForPage('ereader', 'a4', 14.17)).toBe(42.52);
		expect(marginForPage('a5', 'ereader', 0)).toBe(0);
		expect(marginForPage('a5', 'a4', 14.17)).toBe(14.17);
	});

	it('list a text size that is not among those offered', () => {
		expect(textSizeOptions(11)).toMatchObject({ value: 11 });
		const { options, value } = textSizeOptions(15);
		expect(value).toBe(15);
		expect(options.map((o) => o.value)).toEqual([8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 24]);
	});
});

describe('a custom paper size', () => {
	it('starts as the region’s paper', () => {
		expect(defaultSettings('en-US')).toMatchObject({ customWidth: 612, customHeight: 792 });
		expect(defaultSettings('de-DE')).toMatchObject({ customWidth: 595.28, customHeight: 841.89 });
	});

	it('is typed in the system’s unit', () => {
		expect(sizeUnit('en-US')).toBe('in');
		expect(sizeUnit('en-GB')).toBe('mm');
		expect(sizeText(612, 'en-US')).toBe('8.5');
		expect(sizeText(595.28, 'en-GB')).toBe('210');
		expect(parseSize('8.5', 'en-US')).toBe(612);
		expect(parseSize(' 210 ', 'en-GB')).toBe(595.28);
		expect(parseSize('100,5', 'de-DE')).toBe(284.88);
	});

	it('is a number between an inch and 200 inches', () => {
		expect(parseSize('25.4', 'en-GB')).toBe(72);
		expect(parseSize('5080', 'en-GB')).toBe(14400);
		expect(parseSize('20', 'en-GB')).toBeNull();
		expect(parseSize('201', 'en-US')).toBeNull();
		expect(parseSize('', 'en-GB')).toBeNull();
		expect(parseSize('1e3', 'en-GB')).toBeNull();
		expect(parseSize('-50', 'en-GB')).toBeNull();
		expect(sizeLimitsText('en-GB')).toBe('Between 25.4 and 5080 mm.');
		expect(sizeLimitsText('en-US')).toBe('Between 1 and 200 in.');
	});
});

describe('the paper of a page in the document', () => {
	it('is named by the page, with its size in the system’s unit', () => {
		expect(pagePaperLabel('iv', 612, 792, 'en-US')).toBe('Same as page iv (8.5 × 11 in)');
		expect(pagePaperLabel('3', 595.28, 841.89, 'en-GB')).toBe('Same as page 3 (210 × 297 mm)');
	});
});
