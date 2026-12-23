import { describe, expect, it } from 'vitest';

import {
	caption,
	deleteQuestion,
	deletedMessage,
	describePage,
	extractedMessage,
	insertPlace,
	nudgeGap,
	pageList,
	pagesNamed,
	replacedMessage,
	replacementDefault,
	splitCount,
	splitMessage
} from './pages.ts';

describe('what the grid says about a page', () => {
	const labels = ['i', 'ii', '', '4', 'A-1'];

	it('shows the label, and the place where that says something else', () => {
		expect(caption(0, labels)).toBe('i (1)');
		expect(caption(3, labels)).toBe('4');
		expect(caption(4, labels)).toBe('A-1 (5)');
		// A page whose label is empty has its place alone.
		expect(caption(2, labels)).toBe('(3)');
		// Without labels, the page number.
		expect(caption(6, null)).toBe('7');
	});

	it('names a page by its place and its label', () => {
		expect(describePage(1, 5, labels)).toBe('2 of 5: page ii');
		expect(describePage(2, 5, labels)).toBe('3 of 5: page 3');
		expect(describePage(2, 5, null)).toBe('3 of 5: page 3');
	});
});

describe('inserting and extracting', () => {
	const labels = ['i', 'ii', '', '4'];

	it('says where inserted pages go, naming the page before them', () => {
		expect(insertPlace(0, 4, labels)).toBe('before the first page');
		expect(insertPlace(2, 4, labels)).toBe('after page ii');
		// A page whose label is empty is named by its number.
		expect(insertPlace(3, 4, labels)).toBe('after page 3');
		expect(insertPlace(4, 4, labels)).toBe('after the last page');
		expect(insertPlace(2, 4, null)).toBe('after page 2');
	});

	it('says how many pages went into the new document, and what could not go with them', () => {
		const report = {
			pages: 3,
			renamedDestinations: 0,
			renamedFields: 0,
			renamedAttachments: 0,
			droppedLinks: 0,
			droppedBookmarks: 0,
			bookmarksSkipped: false
		};
		const unsaved = 'It is not saved yet: save it to keep it.';
		expect(extractedMessage(report)).toEqual({
			message: 'Extracted 3 pages into a new document.',
			suggestion: unsaved
		});
		expect(extractedMessage({ ...report, pages: 1, droppedLinks: 1 })).toEqual({
			message: 'Extracted 1 page into a new document.',
			suggestion: `${unsaved} 1 link that led to pages left behind was not copied.`
		});
		expect(extractedMessage({ ...report, droppedLinks: 2, droppedBookmarks: 1 }).suggestion).toBe(
			`${unsaved} 2 links and 1 bookmark that led to pages left behind were not copied.`
		);
	});
});

describe('nudging', () => {
	it('moves the pages one place as a block', () => {
		// Pages 3 and 4 of six, earlier: before page 2. Later: after page 5.
		expect(nudgeGap([2, 3], 6, -1)).toBe(1);
		expect(nudgeGap([2, 3], 6, 1)).toBe(5);
		// Pages apart come together around the same end.
		expect(nudgeGap([1, 4], 6, -1)).toBe(0);
		expect(nudgeGap([1, 4], 6, 1)).toBe(6);
	});

	it('stops at the ends', () => {
		expect(nudgeGap([0, 1], 6, -1)).toBeNull();
		expect(nudgeGap([4, 5], 6, 1)).toBeNull();
		expect(nudgeGap([], 6, 1)).toBeNull();
	});
});

describe('deleting pages', () => {
	it('asks first, naming one page by its label', () => {
		const one = deleteQuestion([1], ['i', 'ii', '1']);
		expect(one.title).toBe('Delete page ii?');
		expect(one.message).toBe('Links and bookmarks that lead to it are deleted with it.');
		expect(one.buttons[0]).toEqual({ id: 'delete', label: 'Delete', danger: true });
		expect(one.cancel).toBe('cancel');
		const many = deleteQuestion([0, 1, 2], null);
		expect(many.title).toBe('Delete 3 pages?');
		expect(many.message).toBe('Links and bookmarks that lead to them are deleted with them.');
	});

	it('says what went with the pages, and that they stay in the file', () => {
		const stays = 'The pages stay inside the file, where they can be recovered, until you save with Save As (optimized).';
		expect(deletedMessage({ pages: 2, links: 0, bookmarks: 0, fields: 0 })).toEqual({
			message: 'Deleted 2 pages.',
			suggestion: stays
		});
		expect(deletedMessage({ pages: 2, links: 3, bookmarks: 1, fields: 2 }).suggestion).toBe(
			`3 links and 1 bookmark that led to them were deleted too. 2 form fields on them were deleted too. ${stays}`
		);
		expect(deletedMessage({ pages: 1, links: 0, bookmarks: 1, fields: 0 })).toEqual({
			message: 'Deleted 1 page.',
			suggestion:
				'1 bookmark that led to it was deleted too. The page stays inside the file, where it can be recovered, until you save with Save As (optimized).'
		});
	});
});

describe('replacing and splitting', () => {
	const labels = ['i', 'ii', '1', '2', '3', '4', '5'];

	it('names pages, runs of three or more as a range', () => {
		const number = (i: number) => String(i + 1);
		expect(pageList([4], number)).toBe('5');
		expect(pageList([1, 2], number)).toBe('2 and 3');
		expect(pageList([6, 0, 1, 2, 3], number)).toBe('1–4 and 7');
		expect(pageList([0, 2, 4], number)).toBe('1, 3 and 5');
		expect(pagesNamed([0], labels)).toBe('page i');
		expect(pagesNamed([2, 3, 4], labels)).toBe('pages 1–3');
	});

	it('says what replaced what', () => {
		expect(replacedMessage([1], [0], 'scan.pdf', labels)).toBe('Replaced page ii with page 1 of scan.pdf.');
		expect(replacedMessage([2, 3, 4], [4, 5, 6], 'new.pdf', labels)).toBe('Replaced pages 1–3 with pages 5–7 of new.pdf.');
	});

	it('offers as many pages of the file as are replaced', () => {
		expect(replacementDefault(1, 10)).toBe('1');
		expect(replacementDefault(3, 10)).toBe('1-3');
		expect(replacementDefault(3, 2)).toBe('1-2');
		expect(replacementDefault(3, 1)).toBe('1');
	});

	it('counts the files a split makes', () => {
		expect(splitCount(7, { kind: 'pageCount', pages: 3 }, [])).toBe(3);
		expect(splitCount(7, { kind: 'pageCount', pages: 0 }, [])).toBe(0);
		expect(splitCount(7, { kind: 'bookmarks' }, [2, 2, 5])).toBe(3);
		expect(splitCount(7, { kind: 'bookmarks' }, [0, 4])).toBe(2);
		expect(splitCount(7, { kind: 'atPages', pages: [3] }, [])).toBe(2);
		expect(splitCount(7, { kind: 'size', megabytes: 5 }, [])).toBeNull();
	});

	it('says what a split made', () => {
		const outcome = { parts: 3, folder: 'Reports', first: 'a - part 1.pdf', renamed: 0, dropped: 0, over: 0, token: 1 };
		expect(splitMessage(outcome)).toEqual({ message: 'Split into 3 files in Reports.', suggestion: undefined });
		expect(splitMessage({ ...outcome, renamed: 1, dropped: 2 }).suggestion).toBe(
			'1 name was taken already, so it got a number. 2 links and bookmarks that led to another part were left out.'
		);
		expect(splitMessage({ ...outcome, over: 1 }).suggestion).toBe('1 page larger than that has a file of its own.');
		expect(splitMessage({ ...outcome, over: 2 }).suggestion).toBe('2 pages larger than that have files of their own.');
	});
});
