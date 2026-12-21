// E-books among the files of the Create view (section 6.16): how their pages are laid out,
// and what becomes of the pages in the grid when they are laid out again.

import type { BookLayout, CreateKind, CreateSettings } from '#lib/ipc/index.ts';
import type { CombinePage } from '#lib/features/merge/pages.ts';

import { BOOK_SIZES } from './options.ts';

/** How `settings` lay e-books out (Rust's `CreateSettings::book_layout`). */
export function layoutOf(settings: CreateSettings): BookLayout {
	const [width, height] = settings.bookPage === 'custom' ? [settings.bookWidth, settings.bookHeight] : BOOK_SIZES[settings.bookPage];
	return { width, height, margin: settings.bookMargin, textSize: settings.textSize };
}

/** Whether two layouts are the same (Rust's numbers are 32-bit ones, a little off). */
export function sameLayout(a: BookLayout, b: BookLayout): boolean {
	const near = (x: number, y: number) => Math.abs(x - y) < 0.05;
	return near(a.width, b.width) && near(a.height, b.height) && near(a.margin, b.margin) && near(a.textSize, b.textSize);
}

/** Whether the pages of `source` in the list are not simply all of its `count` pages, one
 * after another and upright: laying it out again would undo that. */
export function pagesTouched(pages: readonly CombinePage[], source: number, count: number): boolean {
	const first = pages.findIndex((p) => p.source === source);
	const own = pages.filter((p) => p.source === source);
	if (own.length === 0) return false;
	return own.length !== count || own.some((p, i) => p.page !== i || p.rotation !== 0 || pages[first + i] !== p);
}

/** `pages` with those of `source` replaced as a block by `fresh`, where its first page was.
 * A file that has no pages in the list gets none. */
export function replacePages(pages: readonly CombinePage[], source: number, fresh: readonly CombinePage[]): CombinePage[] {
	const first = pages.findIndex((p) => p.source === source);
	if (first < 0) return [...pages];
	const rest = pages.filter((p) => p.source !== source);
	return [...rest.slice(0, first), ...fresh, ...rest.slice(first)];
}

/** Whether `name` is a file name of an e-book, rather than of a picture. */
export function isBookName(name: string): boolean {
	return /\.(epub|fb2|fb2\.zip|mobi|azw|azw3|azw4|kf8|kfx|prc|tpz)$/i.test(name);
}

/** What files dropped where only PDFs go are, for the notification that offers Create PDF. */
export function droppedText(names: readonly string[]): { message: string; suggestion: string } {
	const books = names.filter(isBookName).length;
	const kinds = books === 0 ? 'pictures' : books === names.length ? 'e-books' : 'pictures and e-books';
	const one = kinds === 'pictures' ? 'a picture' : 'an e-book';
	return {
		message: names.length === 1 ? `${names[0]} is ${one}, not a PDF.` : `${names.length} files are ${kinds}, not PDFs.`,
		suggestion: `Create PDF makes a PDF of ${kinds}.`
	};
}

/** "PDF", "PDF or e-book": whose bookmarks and page labels an option is about. */
export function bookmarkedKinds(kinds: Iterable<CreateKind>): string {
	const all = new Set(kinds);
	if (!all.has('ebook')) return 'PDF';
	return all.has('pdf') ? 'PDF or e-book' : 'e-book';
}
