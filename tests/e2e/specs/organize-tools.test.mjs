// Organize pages' tools beyond moving, turning and deleting (AGENTS.md section 6.7): blank
// pages from the bar's Insert menu, of the size of the page they follow; pages replaced by
// another file's, one undo step, the pages keeping their places; and the document split into
// files in a folder, without changing it; pages cropped in the Crop dialog, and a split by
// size. And the Combine view taking a picture among PDFs (section 6.4), at its own size.

import assert from 'node:assert/strict';
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, organizePages, waitForDocument } from '../lib/app.mjs';
import { cli, sample } from '../lib/pdfcli.mjs';

const PICTURES = join(ROOT, 'crates', 'pdf-core', 'tests', 'fixtures', 'pictures');

const bodyText = (browser) => browser.execute(() => document.body.innerText);

/** The pages of the grid in order, by their keys (a page keeps its key wherever it goes). */
async function keys(browser) {
	return browser.execute(() =>
		[...document.querySelectorAll('[data-key][role=option]')]
			.sort((a, b) => a.offsetTop - b.offsetTop || a.offsetLeft - b.offsetLeft)
			.map((c) => Number(c.dataset.key))
	);
}

async function clickPage(browser, index) {
	await (await browser.$(`[role=option][aria-posinset="${index + 1}"]`)).click();
}

async function waitForCount(browser, text) {
	const count = await browser.$('[data-organize-count]');
	await browser.waitUntil(async () => (await count.getText()) === text, {
		timeout: 10_000,
		timeoutMsg: `expected "${text}", the bar says "${await count.getText()}"`
	});
}

async function waitForText(browser, text, message) {
	await browser.waitUntil(async () => (await bodyText(browser)).includes(text), { timeout: 10_000, timeoutMsg: message });
}

const pages = (path) => Number(/^pages: (\d+)$/m.exec(cli('info', path))?.[1]);

test('blank pages, pages replaced and the document split, from the bar', async () => {
	const doc = sample('tools-doc.pdf', 4);
	const other = sample('tools-other.pdf', 3);
	const folder = join(OUT, 'tools-split');
	rmSync(folder, { recursive: true, force: true });
	mkdirSync(folder, { recursive: true });

	// The file dialogs: the file to replace pages with, then the folder for the parts.
	const { browser, stop } = await launch([doc], { dialogs: [[other], [folder]] });
	try {
		await waitForDocument(browser);
		await organizePages(browser);
		await waitForCount(browser, '4 pages');
		// (The grid lays its cells out once it knows its width.)
		await browser.waitUntil(async () => (await keys(browser)).length === 4, { timeoutMsg: 'not every page is in the grid' });
		const before = await keys(browser);

		// Two blank pages after page 2, from the bar's Insert menu.
		await clickPage(browser, 1);
		await (await browser.$('[data-organize-insert]')).click();
		await (await browser.$('[data-insert-blank]')).click();
		const blank = await browser.$('[data-blank-dialog]');
		await blank.waitForDisplayed();
		assert.match(await blank.getText(), /Into tools-doc\.pdf, after page 2\./);
		assert.match(await blank.getText(), /Same as page 2/);
		await browser.saveScreenshot(join(OUT, 'organize-blank.png'));
		await (await browser.$('[data-blank-count]')).setValue('2');
		await (await browser.$('[data-blank-dialog] button[type=submit]')).click();
		await waitForCount(browser, '2 of 6 pages selected');
		const now = await keys(browser);
		assert.deepEqual([now[0], now[1], now[4], now[5]], before, 'the document’s own pages moved');

		// Page 1 replaced by page 3 of the other file: it keeps its place in the grid.
		await clickPage(browser, 0);
		await (await browser.$('[data-organize-replace]')).click();
		const replace = await browser.$('[data-replace-dialog]');
		await replace.waitForDisplayed();
		assert.match(await replace.getText(), /Replace page 1/);
		assert.equal(await (await browser.$('[data-replace-range]')).getValue(), '1');
		await (await browser.$('[data-replace-range]')).setValue('3');
		await (await browser.$('[data-replace-dialog] button[type=submit]')).click();
		await waitForText(browser, 'Replaced page 1 with page 3 of tools-other.pdf.', 'nothing said about the replacement');
		assert.deepEqual(await keys(browser), now, 'replacing moved the pages');

		// Split every 2 pages: three files in the folder, and the document as it was.
		await (await browser.$('[data-organize-split]')).click();
		const split = await browser.$('[data-split-dialog]');
		await split.waitForDisplayed();
		await (await browser.$('[data-split-every]')).setValue('2');
		await browser.waitUntil(async () => (await (await browser.$('[data-split-files]')).getText()).includes('Makes 3 files'), {
			timeoutMsg: 'the dialog does not say how many files'
		});
		await browser.saveScreenshot(join(OUT, 'organize-split.png'));
		await (await browser.$('[data-split-dialog] button[type=submit]')).click();
		await waitForText(browser, 'Split into 3 files in tools-split.', 'nothing said about the split');
		for (const n of [1, 2, 3]) {
			const part = join(folder, `tools-doc - part ${n}.pdf`);
			assert.ok(existsSync(part), `part ${n} is missing`);
			assert.equal(pages(part), 2, `part ${n}`);
		}
		await waitForCount(browser, '1 of 6 pages selected');

		// Saved: six pages.
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => pages(doc) === 6, { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}
});

test('pages cropped in the Crop dialog, and a document split by size', async () => {
	const doc = sample('crop-doc.pdf', 40);
	const folder = join(OUT, 'crop-split');
	rmSync(folder, { recursive: true, force: true });
	mkdirSync(folder, { recursive: true });
	const { browser, stop } = await launch([doc], { dialogs: [[folder]] });
	try {
		await waitForDocument(browser);
		await organizePages(browser);
		await waitForCount(browser, '40 pages');
		await clickPage(browser, 0);
		await (await browser.$('[data-organize-crop]')).click();
		const dialog = await browser.$('[data-crop-dialog]');
		await dialog.waitForDisplayed();
		await (await browser.$('[data-crop-preview]')).waitForDisplayed({ timeoutMsg: 'the page is not drawn' });
		const field = (side) => browser.$(`[data-crop-margin="${side}"]`);
		assert.equal(await (await field('top')).getValue(), '0');

		// Remove white margins finds some; No crop takes them back.
		await (await browser.$('[data-crop-white]')).click();
		await browser.waitUntil(async () => (await (await field('left')).getValue()) !== '0', { timeoutMsg: 'no white margins found' });
		await (await browser.$('[data-crop-none]')).click();
		assert.equal(await (await field('left')).getValue(), '0');

		// Half an inch on every side, in the unit the dialog asks for, on all the odd pages.
		const inches = (await dialog.getText()).includes('Margins, in inches');
		for (const side of ['top', 'bottom', 'left', 'right']) await (await field(side)).setValue(inches ? '0.5' : '12.7');
		const frame = await browser.$('[data-crop-frame]');
		assert.ok(Number.parseFloat(await frame.getCSSProperty('left').then((p) => String(p.value))) > 0, 'the frame did not move');
		await (await browser.$('[data-crop-dialog] button[aria-label="Pages to crop"]')).click();
		const odd = await browser.$('[role=listbox] [role=option][data-value=odd]');
		await odd.waitForDisplayed({ timeoutMsg: 'the list of pages to crop did not open' });
		await odd.click();
		await browser.saveScreenshot(join(OUT, 'organize-crop.png'));
		await (await browser.$('[data-crop-submit]')).click();
		await dialog.waitForDisplayed({ reverse: true, timeoutMsg: 'the dialog stayed' });

		// Split into files of at most 0.1 MB.
		await (await browser.$('[data-organize-split]')).click();
		const split = await browser.$('[data-split-dialog]');
		await split.waitForDisplayed();
		await (await browser.$('[data-split-size]')).setValue('0.1');
		assert.match(await (await browser.$('[data-split-files]')).getText(), /As many files as that takes/);
		await (await browser.$('[data-split-dialog] button[type=submit]')).click();
		await waitForText(browser, 'files in crop-split.', 'nothing said about the split');
		const parts = readdirSync(folder).filter((f) => f.endsWith('.pdf'));
		assert.ok(parts.length >= 2, `${parts.length} files`);
		let total = 0;
		for (const part of parts) {
			assert.ok(statSync(join(folder, part)).size <= 0.1 * 1024 * 1024, `${part} is too large`);
			total += pages(join(folder, part));
		}
		assert.equal(total, 40);

		// Saved: the odd pages are an inch smaller each way, the even ones as they were.
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => cli('info', doc).includes('540x720 612x792 540x720'), {
			timeoutMsg: `not cropped: ${cli('info', doc)}`
		});
	} finally {
		await stop();
	}
});

test('the Combine view takes a picture among PDFs, at its own size', async () => {
	const pdf = sample('combine-with-picture.pdf', 2);
	const png = join(OUT, 'combine-quad.png');
	copyFileSync(join(PICTURES, 'quad.png'), png);
	const { browser, stop } = await launch([], { dialogs: [[pdf, png]] });
	try {
		await (await browser.$('button*=Combine files')).click();
		await (await browser.$('div[role=tab][data-tip="Combine files"]')).waitForDisplayed();
		await (await browser.$('button*=Add files')).click();
		await browser.waitUntil(async () => (await keys(browser)).length === 3, { timeoutMsg: 'the files were not added' });
		const names = await browser.execute(() => document.querySelector('[aria-label=Files]')?.textContent ?? '');
		assert.match(names, /combine-quad\.png/);
		await (await browser.$('[data-combine-converted]')).waitForDisplayed({ timeoutMsg: 'no word on Create PDF' });
		assert.match(await (await browser.$('[data-combine-converted]')).getText(), /use Create PDF/);
	} finally {
		await stop();
	}
});
