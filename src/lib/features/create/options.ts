// The options of pictures' and e-books' pages (section 6.16), in words: paper sizes, margins
// in the system's units, picture quality and text sizes; for the Create view and for files
// inserted into a document.

import type { BookPage, CreatePaper, CreateQuality, CreateSettings } from '#lib/ipc/index.ts';
import { usesInches } from '#lib/features/properties/properties.ts';

/** Regions whose paper is Letter. */
const LETTER_REGIONS = new Set(['US', 'CA', 'MX', 'PH', 'PR', 'CL', 'CO', 'VE', 'GT', 'CR', 'PA', 'DO', 'SV']);

/** The paper of the system's region: Letter in the Americas that use it, A4 elsewhere. */
export function regionPaper(locale: string): 'a4' | 'letter' {
	let region: string | undefined;
	try {
		region = new Intl.Locale(locale).maximize().region;
	} catch {
		region = undefined;
	}
	return region && LETTER_REGIONS.has(region) ? 'letter' : 'a4';
}

/** The options the first time: each picture at its own size, the region's paper (and as
 * the custom size), no margins, pictures as they are, e-books on A5, one PDF. */
export function defaultSettings(locale: string): CreateSettings {
	const paper = regionPaper(locale);
	const [customWidth, customHeight] = PAPER_SIZES[paper];
	const [bookWidth, bookHeight] = BOOK_SIZES.a5;
	return {
		pageSize: 'picture',
		paper,
		customWidth,
		customHeight,
		margin: 0,
		quality: 'original',
		bookPage: 'a5',
		bookWidth,
		bookHeight,
		bookMargin: BOOK_MARGIN,
		textSize: 11,
		perFile: false
	};
}

export const PAPERS: readonly { value: CreatePaper; label: string }[] = [
	{ value: 'a4', label: 'A4 (210 × 297 mm)' },
	{ value: 'letter', label: 'Letter (8.5 × 11 in)' },
	{ value: 'legal', label: 'Legal (8.5 × 14 in)' },
	{ value: 'a3', label: 'A3 (297 × 420 mm)' },
	{ value: 'a5', label: 'A5 (148 × 210 mm)' },
	{ value: 'custom', label: 'Custom size' }
];

const MM = 72 / 25.4;

/** Each standard paper's size, portrait, in points (pdf-core's `Paper::size`). */
const PAPER_SIZES: Record<Exclude<CreatePaper, 'custom'>, [number, number]> = {
	a4: [round(210 * MM), round(297 * MM)],
	letter: [612, 792],
	legal: [612, 1008],
	a3: [round(297 * MM), round(420 * MM)],
	a5: [round(148 * MM), round(210 * MM)]
};

/** A standard paper's size, portrait, in points. */
export function paperPoints(paper: Exclude<CreatePaper, 'custom'>): [number, number] {
	return PAPER_SIZES[paper];
}

export const BOOK_PAGES: readonly { value: BookPage; label: string }[] = [
	{ value: 'a5', label: 'A5 (148 × 210 mm)' },
	{ value: 'a4', label: 'A4 (210 × 297 mm)' },
	{ value: 'letter', label: 'Letter (8.5 × 11 in)' },
	{ value: 'ereader', label: 'E-reader (90 × 122 mm)' },
	{ value: 'custom', label: 'Custom size' }
];

/** Each e-book page's size, in points (Rust's `CreateSettings::book_layout`). */
export const BOOK_SIZES: Record<Exclude<BookPage, 'custom'>, [number, number]> = {
	a4: PAPER_SIZES.a4,
	a5: PAPER_SIZES.a5,
	letter: PAPER_SIZES.letter,
	ereader: [round(90 * MM), round(122 * MM)]
};

/** An e-book's margins to begin with (pdf-core's `Layout::default`), and on the small page
 * of an e-reader. */
export const BOOK_MARGIN = round(15 * MM);
const READER_MARGIN = round(5 * MM);

/** The margins once e-books' page goes from `from` to `to`: an e-reader's are small, unless
 * the user picked others. */
export function marginForPage(from: BookPage, to: BookPage, margin: number): number {
	const is = (points: number) => Math.abs(margin - points) < 0.05;
	if (to === 'ereader' && is(BOOK_MARGIN)) return READER_MARGIN;
	if (from === 'ereader' && to !== 'ereader' && is(READER_MARGIN)) return BOOK_MARGIN;
	return margin;
}

/** A custom paper's sides, in points: an inch to the 200 inches a PDF page may have
 * (pdf-core's `PageSize::custom`). */
export const CUSTOM_LIMITS = { min: 72, max: 14400 };

/** The unit custom sizes are typed in: inches where the system measures in them. */
export function sizeUnit(locale: string): 'in' | 'mm' {
	return usesInches(locale) ? 'in' : 'mm';
}

/** A side of `points`, in the system's unit, as it is typed: millimetres to a tenth,
 * inches to a hundredth, without trailing zeros. */
export function sizeText(points: number, locale: string): string {
	const inches = sizeUnit(locale) === 'in';
	return (inches ? points / 72 : points / MM).toLocaleString(locale, {
		maximumFractionDigits: inches ? 2 : 1,
		useGrouping: false
	});
}

/** A side typed in the system's unit, in points; null for what isn't a size, or one
 * outside `CUSTOM_LIMITS`. A comma is a decimal point too. */
export function parseSize(text: string, locale: string): number | null {
	const trimmed = text.trim().replace(',', '.');
	if (!/^\d+(\.\d*)?$|^\.\d+$/.test(trimmed)) return null;
	const value = Number(trimmed) * (sizeUnit(locale) === 'in' ? 72 : MM);
	if (value < CUSTOM_LIMITS.min - 0.01 || value > CUSTOM_LIMITS.max + 0.01) return null;
	return round(Math.min(Math.max(value, CUSTOM_LIMITS.min), CUSTOM_LIMITS.max));
}

/** The paper of a page of `width` × `height` points, for pictures put after it: "Same as
 * page iv (210 × 297 mm)". */
export function pagePaperLabel(name: string, width: number, height: number, locale: string): string {
	return `Same as page ${name} (${sizeText(width, locale)} × ${sizeText(height, locale)} ${sizeUnit(locale)})`;
}

/** What a custom side may be, in words: "Between 25.4 and 5080 mm." */
export function sizeLimitsText(locale: string): string {
	const unit = sizeUnit(locale);
	return `Between ${sizeText(CUSTOM_LIMITS.min, locale)} and ${sizeText(CUSTOM_LIMITS.max, locale)} ${unit}.`;
}

/** Margins offered, in points, with their names in the system's units, and which of them
 * is `current` (Rust keeps it as a 32-bit number, a little off). A margin kept from
 * elsewhere (another region's units) is offered too, so the list shows it. */
export function marginOptions(locale: string, current: number): { options: { value: number; label: string }[]; value: number } {
	const options = usesInches(locale)
		? [
				{ value: 0, label: 'None' },
				{ value: 18, label: 'Small (¼ in)' },
				{ value: 36, label: 'Medium (½ in)' },
				{ value: 72, label: 'Large (1 in)' }
			]
		: [
				{ value: 0, label: 'None' },
				{ value: round(5 * MM), label: 'Small (5 mm)' },
				{ value: round(10 * MM), label: 'Medium (10 mm)' },
				{ value: round(20 * MM), label: 'Large (20 mm)' }
			];
	return withCurrent(options, locale, current);
}

/** The margins offered for e-books' pages, as `marginOptions`. */
export function bookMarginOptions(locale: string, current: number): { options: { value: number; label: string }[]; value: number } {
	const options = usesInches(locale)
		? [
				{ value: 0, label: 'None' },
				{ value: READER_MARGIN, label: 'Small (0.2 in)' },
				{ value: BOOK_MARGIN, label: 'Medium (0.6 in)' },
				{ value: 72, label: 'Large (1 in)' }
			]
		: [
				{ value: 0, label: 'None' },
				{ value: READER_MARGIN, label: 'Small (5 mm)' },
				{ value: round(10 * MM), label: 'Narrow (10 mm)' },
				{ value: BOOK_MARGIN, label: 'Medium (15 mm)' },
				{ value: round(20 * MM), label: 'Large (20 mm)' }
			];
	return withCurrent(options, locale, current);
}

/** `options` with the one that is `current`, which is added if it isn't there. */
function withCurrent(options: { value: number; label: string }[], locale: string, current: number) {
	const near = options.find((o) => Math.abs(o.value - current) < 0.05);
	if (near) return { options, value: near.value };
	const shown = usesInches(locale)
		? `${(current / 72).toLocaleString(locale, { maximumFractionDigits: 2 })} in`
		: `${(current / MM).toLocaleString(locale, { maximumFractionDigits: 0 })} mm`;
	options.push({ value: current, label: shown });
	options.sort((a, b) => a.value - b.value);
	return { options, value: current };
}

function round(points: number): number {
	return Math.round(points * 100) / 100;
}

/** The text sizes offered for e-books, in points, and which of them is `current`; one kept
 * from elsewhere is offered too. */
export function textSizeOptions(current: number): { options: { value: number; label: string }[]; value: number } {
	const sizes = [8, 9, 10, 11, 12, 13, 14, 16, 18, 20, 24];
	const near = sizes.find((size) => Math.abs(size - current) < 0.05);
	if (near === undefined) sizes.push(current);
	return {
		options: sizes.sort((a, b) => a - b).map((value) => ({ value, label: `${value.toLocaleString()} pt` })),
		value: near ?? current
	};
}

export const QUALITIES: readonly { value: CreateQuality; label: string; detail: string }[] = [
	{ value: 'original', label: 'Original', detail: 'Every picture as it is: photos keep their JPEG data, the rest is stored without loss.' },
	{ value: 'balanced', label: 'Balanced', detail: 'For reading on screen and sharing: pictures at 150 dpi, JPEG quality 75.' },
	{ value: 'compact', label: 'Compact', detail: 'For email: pictures at 96 dpi, JPEG quality 50.' }
];
