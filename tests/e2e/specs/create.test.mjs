// Create PDF (section 6.16): from the start screen's card, pictures and a PDF are added (a
// WebP picture is refused, named), their pages fitted on A4 and turned, a picture's page
// removed, and the new document opens unsaved; saved, its pages are the pictures' and the
// PDF's, their labels continuing the PDF's numbering. One PDF per file makes one of each.
// E-books are laid out on pages, again for other options, and keep their contents.

import assert from 'node:assert/strict';
import { copyFileSync, existsSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, statusText } from '../lib/app.mjs';
import { cli, outlineLines, sample, sampleBook } from '../lib/pdfcli.mjs';

const PICTURES = join(ROOT, 'crates', 'pdf-core', 'tests', 'fixtures', 'pictures');

/** The cells of the grid in order, as their names say. */
async function cells(browser) {
	return browser.execute(() =>
		[...document.querySelectorAll('[data-key][role=option]')]
			.sort((a, b) => a.offsetTop - b.offsetTop || a.offsetLeft - b.offsetLeft)
			.map((c) => c.getAttribute('aria-label').replace(/^\d+ of \d+: /, ''))
	);
}

async function waitForCells(browser, expected, message) {
	await browser.waitUntil(async () => JSON.stringify(await cells(browser)) === JSON.stringify(expected), {
		timeout: 10_000,
		timeoutMsg: `${message}: got ${JSON.stringify(await cells(browser))}`
	});
}

async function bodyText(browser) {
	return browser.execute(() => document.body.innerText);
}

async function activeTab(browser) {
	return browser.execute(() => document.querySelector('[role="tab"][aria-selected="true"]')?.textContent ?? '');
}

/** Picks `label` from the dropdown named `name` in the Create view's settings. */
async function choose(browser, name, label) {
	await (await browser.$(`[data-view-settings] button[aria-label="${name}"]`)).click();
	await (await browser.$(`[role="option"]=${label}`)).click();
}

/** The pictures, copied where the test's files are. */
function pictures() {
	const png = join(OUT, 'create-quad.png');
	const tif = join(OUT, 'create-pages.tif');
	copyFileSync(join(PICTURES, 'quad.png'), png);
	copyFileSync(join(PICTURES, 'pages.tif'), tif);
	const webp = join(OUT, 'create-photo.webp');
	writeFileSync(webp, Buffer.from('RIFF\x24\0\0\0WEBPVP8 ', 'latin1'));
	return { png, tif, webp };
}

test('make a PDF of pictures and a PDF, then save it', async () => {
	const doc = sample('create-doc.pdf', 2);
	const labelled = doc.replace('.pdf', '-l.pdf');
	cli('labels', 'set', doc, labelled, '--rule', '1:roman-lower');
	const { png, tif, webp } = pictures();
	const out = join(OUT, 'created.pdf');
	rmSync(out, { force: true });

	const { browser, stop } = await launch([], { dialogs: [[labelled, png, tif, webp], out] });
	try {
		await (await browser.$('[data-tool="create"]')).click();
		await (await browser.$('div[role=tab][data-tip="Create PDF"]')).waitForDisplayed();
		assert.match(await bodyText(browser), /Make a PDF from pictures, e-books and PDFs/);
		await (await browser.$('button*=Add files')).click();
		await waitForCells(
			browser,
			[
				'create-doc-l.pdf, page i (1)',
				'create-doc-l.pdf, page ii (2)',
				'create-quad.png',
				'create-pages.tif (1)',
				'create-pages.tif (2)',
				'create-pages.tif (3)'
			],
			'files added'
		);
		await browser.waitUntil(async () => (await bodyText(browser)).includes('Lectrix can’t read WebP pictures'), {
			timeoutMsg: 'the WebP picture was not refused by name'
		});
		const files = await browser.execute(() => document.querySelector('[aria-label=Files]')?.textContent ?? '');
		assert.doesNotMatch(files, /webp/, 'the WebP picture is in the list');

		// On A4 without margins: the pictures are made again, their pages kept.
		await (await browser.$('label*=Fit on paper')).click();
		await choose(browser, 'Paper', 'A4 (210 × 297 mm)');
		await choose(browser, 'Margins', 'None');
		await browser.waitUntil(async () => !(await bodyText(browser)).includes('Changing the pages'), {
			timeoutMsg: 'the pictures were not made again'
		});
		// Turn the PNG's page, remove the TIFF's second.
		await (await browser.$('[role=option][aria-posinset="3"]')).click();
		await browser.keys('r');
		await (await browser.$('[role=option][aria-posinset="5"]')).click();
		await browser.keys('Delete');
		await waitForCells(
			browser,
			[
				'create-doc-l.pdf, page i (1)',
				'create-doc-l.pdf, page ii (2)',
				'create-quad.png, turned 90°',
				'create-pages.tif (1)',
				'create-pages.tif (3)'
			],
			'arranged'
		);
		await browser.saveScreenshot(join(OUT, 'create-view.png'));

		await (await browser.$('button=Create')).click();
		await browser.waitUntil(async () => (await activeTab(browser)).includes('New PDF.pdf'), {
			timeoutMsg: `the new document did not open: ${await activeTab(browser)}`
		});
		const said = await bodyText(browser);
		assert.match(said, /Created a PDF of 5 pages\./);
		assert.match(said, /It is not saved yet: save it to keep it\./);
		assert.match(await statusText(browser), /Unsaved changes$/);
		assert.equal(existsSync(out), false, 'a file was written before saving');

		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved$/.test(await statusText(browser)), { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}

	const report = cli('info', out);
	assert.match(report, /^pages: 5$/m);
	// A4 (595.28 × 841.89 pt), turned to each picture: the PNG's landscape, shown portrait
	// as the user turned it; the TIFF's pages portrait.
	assert.match(report, /^first page sizes \(pt\): 612x792 612x792 595.28x841.89 595.28x841.89 595.28x841.89$/m);
	assert.match(report, /rotated pages \(page:degrees\): 3:90$/m);
	assert.match(report, /first labels: i ii iii iv v$/m);
});

test('the files and the settings are in panes that hide, by their buttons and the side panes’ key', async () => {
	const { png, tif } = pictures();
	const { browser, stop } = await launch([], { dialogs: [[png, tif]] });
	const panes = () => browser.execute(() => [...document.querySelectorAll('[data-pane]')].map((p) => `${p.dataset.pane}: ${p.getAttribute('aria-label')}`));
	const waitForPanes = (expected, message) =>
		browser.waitUntil(async () => JSON.stringify(await panes()) === JSON.stringify(expected), { timeoutMsg: message });
	try {
		await browser.keys(['Control', 'n']);
		await (await browser.$('button*=Add files')).click();
		await waitForCells(
			browser,
			['create-quad.png', 'create-pages.tif (1)', 'create-pages.tif (2)', 'create-pages.tif (3)'],
			'pictures added'
		);
		const both = ['left: Files', 'right: Settings'];
		await waitForPanes(both, 'the two panes are not there at first');
		// The files have no colours here, as they have in the Combine view.
		assert.equal(await browser.execute(() => document.querySelector('[data-files-view]').innerHTML.includes('--lectrix-source-')), false);
		await browser.saveScreenshot(join(OUT, 'create-panes.png'));

		// The files the other way round, with their pages, and back in one step.
		await (await browser.$('button[aria-label="Reverse the order of the files"]')).click();
		await waitForCells(
			browser,
			['create-pages.tif (1)', 'create-pages.tif (2)', 'create-pages.tif (3)', 'create-quad.png'],
			'files reversed'
		);
		const listed = () => browser.execute(() => [...document.querySelectorAll('[data-file]')].map((f) => f.getAttribute('aria-label')));
		assert.deepEqual(await listed(), ['create-pages.tif, 3 pages', 'create-quad.png, 1 page']);
		await browser.keys(['Control', 'z']);
		await waitForCells(
			browser,
			['create-quad.png', 'create-pages.tif (1)', 'create-pages.tif (2)', 'create-pages.tif (3)'],
			'reversing undone'
		);
		assert.deepEqual(await listed(), ['create-quad.png, 1 page', 'create-pages.tif, 3 pages']);

		await (await browser.$('button[aria-label="Hide right pane"]')).click();
		await waitForPanes(['left: Files'], 'the settings did not hide');
		await (await browser.$('button[aria-label="Hide left pane"]')).click();
		await waitForPanes([], 'the files did not hide');
		// Create stays, in the toolbar.
		assert.ok(await (await browser.$('[data-files-view] [role=toolbar]')).$('button=Create').isDisplayed());
		await browser.saveScreenshot(join(OUT, 'create-panes-hidden.png'));
		await browser.keys('F4');
		await waitForPanes(both, 'F4 did not show both panes');
		await browser.keys('F4');
		await waitForPanes([], 'F4 did not hide both panes');
		await (await browser.$('button[aria-label="Show right pane"]')).click();
		await waitForPanes(['right: Settings'], 'the settings did not come back');
	} finally {
		await stop();
	}
});

test('several files are selected with Ctrl and Shift, and move and go together', async () => {
	const names = ['a', 'b', 'c', 'd'].map((n) => `create-${n}.png`);
	const files = names.map((n) => join(OUT, n));
	for (const file of files) copyFileSync(join(PICTURES, 'quad.png'), file);
	const { browser, stop } = await launch([], { dialogs: [files] });
	const [a, b, c, d] = names;
	const row = (name) => browser.$(`[data-file][aria-label^="${name}"]`);
	const selected = () =>
		browser.execute(() => [...document.querySelectorAll('[data-file][aria-selected=true]')].map((f) => f.getAttribute('aria-label').split(',')[0]));
	/** Clicks a file with a key held. */
	const click = async (name, key) => {
		const actions = browser.action('pointer').move({ origin: await row(name) }).down().up();
		if (!key) return actions.perform();
		await browser.action('key').down(key).perform(true);
		await actions.perform(true);
		await browser.action('key').up(key).perform();
	};
	try {
		await browser.keys(['Control', 'n']);
		await (await browser.$('button*=Add files')).click();
		await waitForCells(browser, names, 'pictures added');

		await click(a);
		assert.deepEqual(await selected(), [a]);
		await click(c, '\uE009');
		assert.deepEqual(await selected(), [a, c]);
		await click(c, '\uE009');
		assert.deepEqual(await selected(), [a]);
		// (Shift extends from the file clicked last.)
		await click(a);
		await click(c, '\uE008');
		assert.deepEqual(await selected(), [a, b, c]);
		await browser.saveScreenshot(join(OUT, 'create-files-selected.png'));

		// Dragged by one of them, they go to the end together.
		await browser
			.action('pointer')
			.move({ origin: await row(b) })
			.down()
			.move({ origin: await row(b), y: 12 })
			.move({ origin: await row(d), y: 16, duration: 100 })
			.up()
			.perform();
		await waitForCells(browser, [d, a, b, c], 'the selected files did not move together');
		assert.deepEqual(await selected(), [a, b, c]);
		// Back up by the keyboard, as a block.
		await browser.keys(['Alt', 'Shift', 'ArrowUp']);
		await waitForCells(browser, [a, b, c, d], 'the selected files did not go up together');

		// A click on one of them selects it alone; Shift and the arrows extend; Delete leaves
		// all of them out, in one step.
		await click(b);
		assert.deepEqual(await selected(), [b]);
		await browser.keys(['Shift', 'ArrowDown']);
		assert.deepEqual(await selected(), [b, c]);
		await browser.keys('Delete');
		await waitForCells(browser, [a, d], 'the selected files were not left out');
		await browser.keys(['Control', 'z']);
		await waitForCells(browser, names, 'leaving out was not undone');
	} finally {
		await stop();
	}
});

test('one PDF per file', async () => {
	const { png, tif } = pictures();
	const { browser, stop } = await launch([], { dialogs: [[png, tif]] });
	try {
		await browser.keys(['Control', 'n']);
		await (await browser.$('div[role=tab][data-tip="Create PDF"]')).waitForDisplayed();
		await (await browser.$('button*=Add files')).click();
		await waitForCells(
			browser,
			['create-quad.png', 'create-pages.tif (1)', 'create-pages.tif (2)', 'create-pages.tif (3)'],
			'pictures added'
		);
		await (await browser.$('label*=One PDF per file')).click();
		await (await browser.$('button=Create')).click();
		await browser.waitUntil(async () => (await bodyText(browser)).includes('Created 2 PDFs.'), {
			timeoutMsg: 'the two PDFs were not made'
		});
		const tabs = await browser.execute(() => [...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent.trim()));
		assert.ok(tabs.some((t) => t.includes('create-quad.pdf')), JSON.stringify(tabs));
		assert.ok(tabs.some((t) => t.includes('create-pages.pdf')), JSON.stringify(tabs));
		assert.match(await bodyText(browser), /Created 2 PDFs/);
	} finally {
		await stop();
	}
});

test('pictures fitted on paper of a custom size', async () => {
	const { png } = pictures();
	const out = join(OUT, 'created-custom.pdf');
	rmSync(out, { force: true });
	const { browser, stop } = await launch([], { dialogs: [[png], out] });
	try {
		await browser.keys(['Control', 'n']);
		await (await browser.$('button*=Add files')).click();
		await waitForCells(browser, ['create-quad.png'], 'picture added');
		await (await browser.$('label*=Fit on paper')).click();
		await choose(browser, 'Paper', 'Custom size');
		const width = await browser.$('[data-size-field=create-width]');
		const height = await browser.$('[data-size-field=create-height]');
		await width.waitForDisplayed();
		// Typed in the system's unit, which the pane names.
		const inches = await browser.execute(() => document.querySelector('[data-size-field=create-height]')?.nextElementSibling?.textContent === 'in');
		const [w, h] = inches ? ['4', '6'] : ['100', '150'];

		// Too small: said, and not taken.
		await width.setValue('0.5');
		await browser.keys('Enter');
		await browser.waitUntil(async () => (await bodyText(browser)).includes('Between '), { timeoutMsg: 'a side too small was taken' });
		assert.equal(await width.getAttribute('aria-invalid'), 'true');
		await browser.saveScreenshot(join(OUT, 'create-custom-size.png'));

		await width.setValue(w);
		await browser.keys('Enter');
		await height.setValue(h);
		await browser.keys('Enter');
		await browser.waitUntil(async () => !(await bodyText(browser)).includes('Between '), { timeoutMsg: 'the sizes were not taken' });
		await browser.waitUntil(async () => !(await bodyText(browser)).includes('Changing the pages'), {
			timeoutMsg: 'the picture was not made again'
		});
		await (await browser.$('button=Create')).click();
		await browser.waitUntil(async () => (await activeTab(browser)).includes('create-quad.pdf'), {
			timeoutMsg: `the new document did not open: ${await activeTab(browser)}`
		});
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved$/.test(await statusText(browser)), { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}
	// The landscape picture on the paper turned landscape: 6 × 4 in, or 150 × 100 mm.
	assert.match(cli('info', out), /^first page sizes \(pt\): (432x288|425\.2x283\.46)$/m);
});

test('pictures inserted into a document, on paper the size of its pages, in one undo step', async () => {
	const doc = sample('insert-pictures-into.pdf', 3);
	const from = sample('insert-pictures-from.pdf', 2);
	const { png, tif, webp } = pictures();
	const { browser, stop } = await launch([doc], { dialogs: [[png, webp], [png, tif, from]] });
	const count = async () => (await browser.$('[data-organize-count]')).getText();
	const dialogText = () => browser.execute(() => document.querySelector('[role=dialog]')?.innerText ?? '');
	const insert = async () => {
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Insert pages from file')).click();
		await (await browser.$('[role=dialog]')).waitForDisplayed();
	};
	try {
		await (await browser.$('[data-page="0"]')).waitForExist({ timeout: 10_000 });

		// One picture (the WebP one is refused, named): no pages, bookmarks or labels to ask
		// about. At its own size, as the first time.
		await insert();
		let asked = await dialogText();
		assert.match(asked, /Insert pages from create-quad\.png/);
		assert.match(asked, /after page 1\. Each picture becomes a page\./);
		assert.doesNotMatch(asked, /Bookmarks|Page labels|annotations/);
		assert.equal(await (await browser.$('input[aria-label="Pages to insert"]')).isExisting(), false);
		assert.match(await bodyText(browser), /Lectrix can’t read WebP pictures/);
		await (await browser.$('[role=dialog] button[type=submit]')).click();
		await browser.waitUntil(async () => (await count()) === '1 of 4 pages selected', {
			timeoutMsg: `the picture did not arrive: ${await count()}`
		});

		// Two pictures and a PDF, on paper: that of the page they go after is offered first.
		await browser.keys(['Control', 'z']);
		await browser.waitUntil(async () => (await count()).includes('3 pages'), { timeoutMsg: 'undo did not take the picture back' });
		await insert();
		asked = await dialogText();
		assert.match(asked, /Insert pages from 3 files/);
		assert.match(asked, /Undo takes them all back at once/);
		assert.match(asked, /One bookmark for the PDF/);
		await (await (await browser.$('[role=dialog]')).$('label*=Fit on paper')).click();
		const paper = await browser.$('[role=dialog] button[aria-label="Paper"]');
		await paper.waitForDisplayed();
		await browser.saveScreenshot(join(OUT, 'insert-pictures.png'));
		assert.match(await paper.getText(), /^Same as page \d+ \((8[.,]5 × 11 in|215[.,]9 × 279[.,]4 mm)\)$/);
		// The whole dialog is on screen.
		const fits = await browser.execute(() => {
			const r = document.querySelector('[role=dialog]').getBoundingClientRect();
			return r.top >= 0 && r.bottom <= window.innerHeight;
		});
		assert.ok(fits, 'the dialog is taller than the window');
		await (await browser.$('[role=dialog] button[type=submit]')).click();
		await browser.waitUntil(async () => (await count()) === '6 of 9 pages selected', {
			timeoutMsg: `the pages did not arrive: ${await count()}`
		});
		assert.match(await bodyText(browser), /Inserted 6 pages from 3 files\./);
		await browser.saveScreenshot(join(OUT, 'insert-pictures-grid.png'));

		await browser.keys(['Control', 'z']);
		await browser.waitUntil(async () => (await count()).includes('3 pages'), { timeoutMsg: 'undo did not take all of it back' });
		await browser.keys(['Control', 'y']);
		await browser.waitUntil(async () => (await count()).includes('9 pages'), { timeoutMsg: 'redo did not bring it again' });
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved$/.test(await statusText(browser)), { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}
	const report = cli('info', doc);
	assert.match(report, /^pages: 9$/m);
	// (After page 1 or another: Letter all through, the landscape picture on its side.)
	assert.match(report, /^first page sizes \(pt\): (612x792 )*792x612( 612x792)*/m);
});

test('files that take a while to read are counted, and Stop gives the insertion up', async () => {
	const doc = sample('insert-slow-into.pdf', 2);
	// Noise, which compresses slowly: 24 pictures of 12 million pixels.
	const [w, h] = [4000, 3000];
	const big = join(OUT, 'insert-slow.ppm');
	const noise = Buffer.alloc(w * h * 3);
	for (let i = 0, x = 1; i < noise.length; i += 4) {
		x = (Math.imul(x, 1103515245) + 12345) >>> 0;
		noise.writeUInt32LE(x, i);
	}
	writeFileSync(big, Buffer.concat([Buffer.from(`P6\n${w} ${h}\n255\n`, 'latin1'), noise]));
	const { browser, stop } = await launch([doc], { dialogs: [Array(24).fill(big), [big]] });
	try {
		await (await browser.$('[data-page="0"]')).waitForExist({ timeout: 10_000 });
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Insert pages from file')).click();
		const progress = await browser.$('[role=alertdialog]');
		await progress.waitForDisplayed({ timeout: 10_000, timeoutMsg: 'no progress was shown' });
		assert.match(await progress.getText(), /Inserting pages\s+Reading the files: \d+ of 24/);
		await browser.saveScreenshot(join(OUT, 'insert-reading.png'));
		await (await progress.$('button=Stop')).click();
		await progress.waitForExist({ reverse: true, timeout: 20_000, timeoutMsg: 'Stop did not end it' });
		// Back to reading, without the options asked.
		assert.equal(await (await browser.$('[role=dialog]')).isExisting(), false);
		await browser.waitUntil(async () => !(await (await browser.$('[data-organize-view]')).isExisting()), {
			timeoutMsg: 'giving the insertion up did not go back to reading'
		});
		// And it can be started again.
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Insert pages from file')).click();
		const dialog = await browser.$('[role=dialog]');
		await dialog.waitForDisplayed({ timeout: 20_000 });
		assert.match(await dialog.getText(), /Insert pages from insert-slow\.ppm/);
	} finally {
		await stop();
		rmSync(big, { force: true });
	}
});

test('make a PDF of an e-book, laid out again with larger text', async () => {
	const epub = sampleBook('create-book.epub', 'epub');
	const shop = sampleBook('create-shop.epub', 'protected-epub');
	const out = join(OUT, 'created-book.pdf');
	rmSync(out, { force: true });
	const { browser, stop } = await launch([], { dialogs: [[epub, shop], out] });
	const count = async () => (await cells(browser)).length;
	const again = () => browser.$('[data-view-settings]').$('button=Lay out again');
	try {
		await browser.keys(['Control', 'n']);
		await (await browser.$('button*=Add files')).click();
		await browser.waitUntil(async () => (await count()) > 3, { timeout: 15_000, timeoutMsg: 'the e-book was not added' });
		const before = await count();
		assert.equal((await cells(browser))[0], 'create-book.epub, page 1');
		await browser.waitUntil(async () => (await bodyText(browser)).includes('This e-book is protected by its shop'), {
			timeoutMsg: 'the protected e-book was not refused'
		});
		// Only an e-book's options are there, and those of its bookmarks.
		let pane = await browser.execute(() => document.querySelector('[data-view-settings]').innerText);
		assert.match(pane, /E-book pages/);
		assert.doesNotMatch(pane, /Picture pages|Lay out again/);
		assert.match(pane, /One bookmark per e-book/);
		await browser.saveScreenshot(join(OUT, 'create-book.png'));

		// Larger text, laid out when asked: more pages.
		await choose(browser, 'E-book text size', '16 pt');
		await (await again()).waitForDisplayed();
		assert.equal(await count(), before);
		await (await again()).click();
		await browser.waitUntil(async () => (await count()) > before, { timeout: 15_000, timeoutMsg: 'the e-book was not laid out again' });
		await (await again()).waitForExist({ reverse: true });
		const larger = await count();

		// A page removed, then other options: the pane says it would come back. Creating asks
		// about it, and can keep the pages as they are.
		await (await browser.$('[role=option][aria-posinset="2"]')).click();
		await browser.keys('Delete');
		await browser.waitUntil(async () => (await count()) === larger - 1, { timeoutMsg: 'the page was not removed' });
		await choose(browser, 'E-book text size', '11 pt');
		await browser.waitUntil(async () => (await bodyText(browser)).includes('pages you removed come back'), {
			timeoutMsg: 'nothing says that the removed page would come back'
		});
		await browser.saveScreenshot(join(OUT, 'create-book-again.png'));
		await (await browser.$('button=Create')).click();
		const ask = await browser.$('[role=alertdialog]');
		await ask.waitForDisplayed();
		assert.match(await ask.getText(), /Lay out the e-books again\?/);
		await (await ask.$('button=Lay out again')).click();
		await browser.waitUntil(async () => (await activeTab(browser)).includes('create-book.pdf'), {
			timeout: 15_000,
			timeoutMsg: `the new document did not open: ${await activeTab(browser)}`
		});
		assert.match(await bodyText(browser), new RegExp(`Created a PDF of ${before} pages\\.`));
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved$/.test(await statusText(browser)), { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}
	const report = cli('info', out);
	assert.match(report, /^first page sizes \(pt\): 419\.53x595\.28/m);
	// The book's contents, not under a bookmark that names the file.
	assert.match(outlineLines(out)[0], /One: The Stairs -> page 2/);
});

test('an e-book inserted into a document', async () => {
	const doc = sample('insert-book-into.pdf', 3);
	const fb2 = sampleBook('insert-book.fb2', 'fb2');
	const { browser, stop } = await launch([doc], { dialogs: [[fb2]] });
	const count = async () => (await browser.$('[data-organize-count]')).getText();
	try {
		await (await browser.$('[data-page="0"]')).waitForExist({ timeout: 10_000 });
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Insert pages from file')).click();
		const dialog = await browser.$('[role=dialog]');
		await dialog.waitForDisplayed({ timeout: 15_000 });
		const asked = await dialog.getText();
		assert.match(asked, /Insert pages from insert-book\.fb2/);
		assert.match(asked, /The e-book is laid out on pages, with its links\./);
		assert.match(asked, /E-book pages/);
		assert.doesNotMatch(asked, /Picture pages/);
		await (await dialog.$('button[aria-label="E-book page"]')).click();
		await (await browser.$('[role="option"]=E-reader (90 × 122 mm)')).click();
		// (An e-reader's small page has small margins.)
		assert.match(await (await dialog.$('button[aria-label="E-book margins"]')).getText(), /^Small/);
		await browser.saveScreenshot(join(OUT, 'insert-book.png'));
		await (await dialog.$('button[type=submit]')).click();
		await browser.waitUntil(async () => /^\d+ of \d+ pages selected$/.test(await count()), {
			timeout: 15_000,
			timeoutMsg: `the pages did not arrive: ${await count()}`
		});
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved$/.test(await statusText(browser)), { timeoutMsg: 'not saved' });
	} finally {
		await stop();
	}
	const report = cli('info', doc);
	assert.match(report, /^first page sizes \(pt\): .*255\.12x345\.83/m);
	assert.ok(outlineLines(doc).length > 1, 'the book’s contents are not among the bookmarks');
});
