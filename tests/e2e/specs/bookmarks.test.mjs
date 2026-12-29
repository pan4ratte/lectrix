// Bookmarks (AGENTS.md section 6.2): add with Ctrl+B, rename inline and with F2,
// nest by dragging, undo and redo, collapse, save, reopen.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { launch, statusText, waitForDocument } from '../lib/app.mjs';
import { outlineLines, sample } from '../lib/pdfcli.mjs';

/** Visible tree rows as [title, level, expanded]. */
async function rows(browser) {
	return browser.execute(() =>
		[...document.querySelectorAll('[role=treeitem]')]
			.sort((a, b) => a.offsetTop - b.offsetTop)
			.map((r) => [r.textContent.trim(), Number(r.getAttribute('aria-level')), r.getAttribute('aria-expanded')])
	);
}

async function waitForRows(browser, expected, message) {
	await browser.waitUntil(async () => JSON.stringify(await rows(browser)) === JSON.stringify(expected), {
		timeout: 5000,
		timeoutMsg: `${message}: got ${JSON.stringify(await rows(browser))}`
	});
}

async function row(browser, title) {
	return browser.$(`.tree-row*=${title}`);
}

/** Types a new title into the inline rename field and confirms it. */
async function typeTitle(browser, title) {
	const input = await browser.$('textarea.tree-rename');
	await input.waitForDisplayed({ timeout: 5000 });
	// The field opens with its text selected, so typing replaces it.
	await browser.keys([...title]);
	await browser.keys('Enter');
}

async function goToPage(browser, page) {
	await browser.keys(['Control', 'g']);
	await browser.keys([...String(page), 'Enter']);
	await browser.waitUntil(async () => (await statusText(browser)).includes(`${page} of`), {
		timeoutMsg: `did not reach page ${page}`
	});
}

test('add, rename, nest, undo, save and reopen bookmarks', async () => {
	const path = sample('bookmarks.pdf', 5);

	let { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Bookmarks"]')).click();
		await (await browser.$('p=No bookmarks')).waitForDisplayed();

		// Ctrl+B with no text selected: titled after the page, open for renaming. (No click
		// on the page first: WebDriver would scroll it, and the bookmark records the view.)
		await browser.keys(['Control', 'b']);
		assert.equal(await (await browser.$('textarea.tree-rename')).getValue(), 'Page 1');
		await typeTitle(browser, 'Chapter One');
		await waitForRows(browser, [['Chapter One', 1, null]], 'first bookmark');
		assert.match(await statusText(browser), /Unsaved changes/);

		// A second one on page 3 goes after the selected one.
		await goToPage(browser, 3);
		await browser.keys(['Control', 'b']);
		await typeTitle(browser, 'Chapter Three');
		await waitForRows(browser, [['Chapter One', 1, null], ['Chapter Three', 1, null]], 'second bookmark');

		// F2 renames the selected bookmark.
		await (await row(browser, 'Chapter Three')).click();
		await browser.keys('F2');
		await typeTitle(browser, 'Chapter 3');
		await waitForRows(browser, [['Chapter One', 1, null], ['Chapter 3', 1, null]], 'renamed');

		// Drag "Chapter 3" onto the middle of "Chapter One": it becomes its child.
		const source = await row(browser, 'Chapter 3');
		const target = await row(browser, 'Chapter One');
		await browser
			.action('pointer')
			.move({ origin: source })
			.down()
			.move({ origin: 'pointer', x: 0, y: -8, duration: 50 })
			.move({ origin: target, duration: 100 })
			.up()
			.perform();
		await waitForRows(browser, [['Chapter One', 1, 'true'], ['Chapter 3', 2, null]], 'nested by dragging');

		// Undo and redo the move.
		await browser.keys(['Control', 'z']);
		await waitForRows(browser, [['Chapter One', 1, null], ['Chapter 3', 1, null]], 'undo');
		await browser.keys(['Control', 'y']);
		await waitForRows(browser, [['Chapter One', 1, 'true'], ['Chapter 3', 2, null]], 'redo');

		// Collapse "Chapter One" (saved with the document) and save.
		await (await (await row(browser, 'Chapter One')).$('[data-toggle]')).click();
		await waitForRows(browser, [['Chapter One', 1, 'false']], 'collapsed');
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => (await statusText(browser)).includes('All changes saved'), {
			timeout: 10_000,
			timeoutMsg: 'saving did not finish'
		});
	} finally {
		await stop();
	}

	// On disk: nested, collapsed ("+"), explicit destinations at the top of pages 1 and 3.
	assert.deepEqual(outlineLines(path), [
		'  + Chapter One -> page 1 at 0,0',
		'      Chapter 3 -> page 3 at 0,0'
	]);

	({ browser, stop } = await launch([path]));
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Bookmarks"]')).click();
		await waitForRows(browser, [['Chapter One', 1, 'false']], 'reopened collapsed');
		// Expanding is not an edit.
		await (await (await row(browser, 'Chapter One')).$('[data-toggle]')).click();
		await waitForRows(browser, [['Chapter One', 1, 'true'], ['Chapter 3', 2, null]], 'expanded');
		assert.match(await statusText(browser), /All changes saved/);
		// A click follows the bookmark.
		await (await row(browser, 'Chapter 3')).click();
		await browser.waitUntil(async () => (await statusText(browser)).includes("3 of 5"), {
			timeoutMsg: 'clicking the bookmark did not go to page 3'
		});
	} finally {
		await stop();
	}
});

test('rename from the menu, and the properties beside the bookmark with its colour', async () => {
	const path = sample('bookmark-properties.pdf', 3);

	let { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Bookmarks"]')).click();
		await browser.keys(['Control', 'b']);
		await typeTitle(browser, 'Intro');
		await waitForRows(browser, [['Intro', 1, null]], 'bookmark added');

		// Rename in the context menu opens the field and keeps it open for typing.
		await (await row(browser, 'Intro')).click({ button: 'right' });
		await (await browser.$('.menu-item*=Rename')).click();
		await typeTitle(browser, 'Introduction');
		await waitForRows(browser, [['Introduction', 1, null]], 'renamed from the menu');

		// Properties float beside the row, over the pages, with no Go to button.
		await (await row(browser, 'Introduction')).click({ button: 'right' });
		await (await browser.$('.menu-item*=Properties')).click();
		const inspector = await browser.$('aside[aria-label="Bookmark properties"]');
		await inspector.waitForDisplayed();
		const placed = () =>
			browser.execute(() => {
				const r = document.querySelector('.tree-row[aria-selected="true"]').getBoundingClientRect();
				const p = document.querySelector('aside[aria-label="Bookmark properties"]').getBoundingClientRect();
				const middle = (r.top + r.bottom) / 2;
				return p.left >= r.right && p.left - r.right < 80 && p.top <= middle && p.bottom >= middle;
			});
		await browser.waitUntil(placed, { timeoutMsg: 'the properties are not beside the bookmark' });
		const labels = await browser.execute(() =>
			[...document.querySelectorAll('aside[aria-label="Bookmark properties"] button')].map((b) => b.textContent.trim())
		);
		assert.ok(!labels.includes('Go to'), `buttons: ${labels.join(', ')}`);

		// A colour colours the title in the panel.
		await (await inspector.$('[data-color-button]')).click();
		const panel = await browser.$('.color-panel');
		await panel.waitForDisplayed();
		await (await panel.$('.swatch[aria-label="Blue"]')).click();
		await browser.keys('Escape');
		const titleColor = () =>
			browser.execute(() => document.querySelector('.tree-row[aria-selected="true"] .tree-title').style.color);
		await browser.waitUntil(async () => (await titleColor()) !== '', { timeoutMsg: 'the title took no colour' });
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => (await statusText(browser)).includes('All changes saved'), {
			timeout: 10_000,
			timeoutMsg: 'saving did not finish'
		});
	} finally {
		await stop();
	}

	assert.deepEqual(outlineLines(path), ['    Introduction -> page 1 at 0,0 (colour #0000ff)']);
});

test('a long title wraps onto more lines, and the rows below make room for it', async () => {
	const path = sample('bookmark-wrap.pdf', 3);

	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Bookmarks"]')).click();
		await (await browser.$('p=No bookmarks')).waitForDisplayed();
		const long = 'A bookmark whose title is far too long to fit on one line of the pane, so it wraps';
		await browser.keys(['Control', 'b']);
		await typeTitle(browser, long);
		await goToPage(browser, 2);
		await browser.keys(['Control', 'b']);
		await typeTitle(browser, 'Short');
		await waitForRows(browser, [[long, 1, null], ['Short', 1, null]], 'two bookmarks');

		const boxes = await browser.execute(() => {
			const [first, second] = [...document.querySelectorAll('.tree-row')].sort((a, b) => a.offsetTop - b.offsetTop);
			const title = first.querySelector('.tree-title');
			return {
				first: first.getBoundingClientRect().toJSON(),
				second: second.getBoundingClientRect().toJSON(),
				secondHeight: second.offsetHeight,
				cut: title.scrollWidth > title.clientWidth
			};
		});
		assert.ok(boxes.first.height > 40, `the long title's row is ${boxes.first.height} px high`);
		assert.equal(boxes.cut, false, 'the long title is cut off');
		assert.equal(boxes.secondHeight, 28, 'a one-line title is not one line high');
		assert.ok(boxes.second.top >= boxes.first.bottom - 0.5, `rows overlap: ${boxes.first.bottom} and ${boxes.second.top}`);
	} finally {
		await stop();
	}
});

test('the selected bookmark follows the pages, and a title keeps its lines while it is renamed', async () => {
	const path = sample('bookmark-follow.pdf', 8);

	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Bookmarks"]')).click();
		await (await browser.$('p=No bookmarks')).waitForDisplayed();
		const long = 'A second chapter whose title is far too long to fit on one line of the pane, so it wraps';
		for (const [page, title] of [[2, 'First'], [4, long], [6, 'Third']]) {
			await goToPage(browser, page);
			await browser.keys(['Control', 'b']);
			await typeTitle(browser, title);
		}
		await waitForRows(browser, [['First', 1, null], [long, 1, null], ['Third', 1, null]], 'three bookmarks');

		const selected = () =>
			browser.execute(() => document.querySelector('.tree-row[aria-selected="true"]')?.textContent.trim() ?? null);
		const waitForSelected = (title, message) =>
			browser.waitUntil(async () => (await selected()) === title, { timeoutMsg: `${message}: another bookmark is selected` });
		const scrollBy = (pages) =>
			browser.execute((n) => {
				const [a, b] = [...document.querySelectorAll('[data-page]')].map((p) => p.getBoundingClientRect().top).sort((x, y) => x - y);
				document.querySelector('.viewer-scroll').scrollTop += n * (b - a);
			}, pages);

		// Up into the chapter before, further up in it, and down again.
		await scrollBy(-1);
		await waitForSelected(long, 'page 5');
		await scrollBy(-1.5);
		await waitForSelected('First', 'page 3');
		await scrollBy(3);
		await waitForSelected('Third', 'page 6');
		await goToPage(browser, 1);
		await waitForSelected(null, 'before the first bookmark');

		// A bookmark clicked is selected once the view is there, and one picked with the
		// arrow keys stays selected while the view doesn't leave its chapter.
		await (await row(browser, 'Third')).click();
		await browser.waitUntil(async () => (await statusText(browser)).includes('6 of'));
		await browser.pause(300);
		assert.equal(await selected(), 'Third');
		await browser.keys('ArrowUp');
		await scrollBy(0.3);
		await browser.pause(300);
		assert.equal(await selected(), long, 'scrolling inside a chapter took the selection back');

		// The field's lines are where the title's were.
		const lines = (selector) =>
			browser.execute((s) => {
				const el = document.querySelector(`.tree-row[aria-selected="true"] ${s}`);
				const css = getComputedStyle(el);
				const box = el.getBoundingClientRect();
				const px = (v) => parseFloat(v);
				return {
					left: Math.round(box.left + px(css.borderLeftWidth) + px(css.paddingLeft)),
					top: Math.round(box.top + px(css.borderTopWidth) + px(css.paddingTop)),
					lines: Math.round((el.clientHeight - px(css.paddingTop) - px(css.paddingBottom)) / 18) || Math.round((box.height - px(css.paddingTop)) / 18),
					row: el.closest('.tree-row').offsetHeight
				};
			}, selector);
		const title = await lines('.tree-title');
		await (await row(browser, long)).doubleClick();
		await (await browser.$('textarea.tree-rename')).waitForDisplayed();
		await browser.pause(300);
		const field = await lines('.tree-rename');
		assert.ok(title.lines > 1, `the title is on ${title.lines} line`);
		assert.deepEqual(field, title);
		// It grows as it is typed in, and Enter ends the edit.
		await browser.keys('End');
		await browser.keys([...' and onto more lines still, as its author had much to say']);
		assert.ok((await lines('.tree-rename')).lines > title.lines, 'the field did not grow');
		await browser.keys('Enter');
		await waitForSelected(`${long} and onto more lines still, as its author had much to say`, 'renamed');
	} finally {
		await stop();
	}
});
