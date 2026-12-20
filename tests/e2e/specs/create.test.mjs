// Create PDF (section 6.16): from the start screen's card, pictures and a PDF are added (a
// WebP picture is refused, named), their pages fitted on A4 and turned, a picture's page
// removed, and the new document opens unsaved; saved, its pages are the pictures' and the
// PDF's, their labels continuing the PDF's numbering. One PDF per file makes one of each.

import assert from 'node:assert/strict';
import { copyFileSync, existsSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, statusText } from '../lib/app.mjs';
import { cli, sample } from '../lib/pdfcli.mjs';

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

/** Picks `label` from the Create pane's dropdown named `name`. */
async function choose(browser, name, label) {
	await (await browser.$(`[data-create-pane] button[aria-label="${name}"]`)).click();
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
		assert.match(await bodyText(browser), /Make a PDF from pictures and PDFs/);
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
		await browser.waitUntil(async () => !(await bodyText(browser)).includes('Changing the pictures’ pages'), {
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
		const width = await browser.$('[data-create-width]');
		const height = await browser.$('[data-create-height]');
		await width.waitForDisplayed();
		// Typed in the system's unit, which the pane names.
		const inches = await browser.execute(() => document.querySelector('[data-create-height]')?.nextElementSibling?.textContent === 'in');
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
		await browser.waitUntil(async () => !(await bodyText(browser)).includes('Changing the pictures’ pages'), {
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
