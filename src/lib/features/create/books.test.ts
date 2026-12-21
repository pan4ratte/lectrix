import { describe, expect, it } from 'vitest';

import type { CombinePage } from '#lib/features/merge/pages.ts';

import { bookmarkedKinds, droppedText, layoutOf, pagesTouched, replacePages, sameLayout } from './books.ts';
import { defaultSettings } from './options.ts';

let key = 0;
const page = (source: number, number: number, rotation: CombinePage['rotation'] = 0): CombinePage => ({ key: ++key, source, page: number, rotation });
const pagesOf = (source: number, count: number) => Array.from({ length: count }, (_, i) => page(source, i));
const shown = (pages: CombinePage[]) => pages.map((p) => `${p.source}:${p.page}`).join(' ');

describe('how e-books are laid out', () => {
	const settings = defaultSettings('en-GB');

	it('is on A5 with 15 mm around and text of 11 points, until something else is picked', () => {
		const layout = layoutOf(settings);
		expect(layout).toEqual({ width: 419.53, height: 595.28, margin: 42.52, textSize: 11 });
		// As Rust keeps it.
		expect(sameLayout(layout, { width: 419.52756, height: 595.2756, margin: 42.519684, textSize: 11 })).toBe(true);
		expect(sameLayout(layout, layoutOf({ ...settings, textSize: 12 }))).toBe(false);
		expect(sameLayout(layout, layoutOf({ ...settings, bookPage: 'a4' }))).toBe(false);
	});

	it('takes the custom size only for a custom page', () => {
		const typed = { ...settings, bookWidth: 300, bookHeight: 400 };
		expect(sameLayout(layoutOf(typed), layoutOf(settings))).toBe(true);
		expect(layoutOf({ ...typed, bookPage: 'custom' })).toMatchObject({ width: 300, height: 400 });
	});
});

describe('laying a book out again', () => {
	it('undoes only what was done to its own pages', () => {
		const [a, b, c] = pagesOf(1, 3) as [CombinePage, CombinePage, CombinePage];
		const other = pagesOf(2, 2) as [CombinePage, CombinePage];
		expect(pagesTouched([a, b, c, ...other], 1, 3)).toBe(false);
		expect(pagesTouched([other[1], a, b, c], 1, 3)).toBe(false);
		// All its pages taken out: they stay out.
		expect(pagesTouched(other, 1, 3)).toBe(false);
		expect(pagesTouched([a, c, ...other], 1, 3)).toBe(true);
		expect(pagesTouched([a, c, b], 1, 3)).toBe(true);
		expect(pagesTouched([a, { ...b, rotation: 90 }, c], 1, 3)).toBe(true);
		// Another file's page among them.
		expect(pagesTouched([a, other[0], b, c], 1, 3)).toBe(true);
	});

	it('puts its new pages where its first one was', () => {
		const book = pagesOf(1, 3);
		const pdf = pagesOf(2, 2);
		const fresh = pagesOf(9, 2);
		expect(shown(replacePages([...pdf, ...book], 1, fresh))).toBe('2:0 2:1 9:0 9:1');
		expect(shown(replacePages([pdf[0]!, book[2]!, pdf[1]!, book[0]!], 1, fresh))).toBe('2:0 9:0 9:1 2:1');
		expect(shown(replacePages(pdf, 1, fresh))).toBe('2:0 2:1');
	});
});

describe('files dropped where only PDFs go', () => {
	it('are called what they are', () => {
		expect(droppedText(['a.jpg']).message).toBe('a.jpg is a picture, not a PDF.');
		expect(droppedText(['War.fb2.zip'])).toEqual({
			message: 'War.fb2.zip is an e-book, not a PDF.',
			suggestion: 'Create PDF makes a PDF of e-books.'
		});
		expect(droppedText(['a.jpg', 'b.png']).message).toBe('2 files are pictures, not PDFs.');
		expect(droppedText(['a.jpg', 'b.epub', 'c.MOBI']).message).toBe('3 files are pictures and e-books, not PDFs.');
	});
});

it('names the files whose bookmarks an option is about', () => {
	expect(bookmarkedKinds(['picture', 'pdf'])).toBe('PDF');
	expect(bookmarkedKinds(['ebook', 'picture'])).toBe('e-book');
	expect(bookmarkedKinds(['ebook', 'pdf'])).toBe('PDF or e-book');
	expect(bookmarkedKinds([])).toBe('PDF');
});
