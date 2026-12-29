// Digital signatures (section 6.17): a signed document has a banner that says who signed it
// and whether it is what they signed, and a Signatures panel, which no other document has;
// the user trusts a certificate, and Settings lists it; the signed version opens for reading
// only; and changing a signed document asks first, then the panel tells of the change.

import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, statusText, waitForDocument } from '../lib/app.mjs';
import { sample } from '../lib/pdfcli.mjs';

const SIGNED = join(ROOT, 'crates', 'pdf-core', 'tests', 'signatures');

/** A copy of a signed sample, for the app to open and change. */
function signed(name) {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, `signed-${name}.pdf`);
	copyFileSync(join(SIGNED, `${name}.pdf`), path);
	return path;
}

const banner = (browser) => browser.$('[data-signature-banner]');
const panel = (browser) => browser.$('ul[aria-label="Signatures"]');

async function waitForBanner(browser, tone) {
	await (await browser.$(`[data-signature-banner="${tone}"]`)).waitForDisplayed({
		timeout: 15_000,
		timeoutMsg: `no ${tone} banner over a signed document`
	});
	return (await banner(browser)).getText();
}

test('the user trusts a signer, and Settings takes it back', async () => {
	const { browser, stop } = await launch([signed('self-signed')]);
	try {
		await waitForDocument(browser);
		assert.match(await waitForBanner(browser, 'caution'), /Signed by Solo Example, whose identity isn’t confirmed\. The document has not changed since\./);

		await (await browser.$('button=Show signatures')).click();
		await (await panel(browser)).waitForDisplayed({ timeoutMsg: 'the Signatures panel did not open' });
		assert.match(await (await panel(browser)).getText(), /made the certificate themselves/);
		await browser.saveScreenshot(join(OUT, 'signatures-caution.png'));

		await (await browser.$('button*=Certificate…')).click();
		const dialog = await browser.$('[data-certificate-dialog]');
		await dialog.waitForDisplayed();
		assert.match(await dialog.getText(), /Solo Example[\s\S]*Fingerprint/);
		await browser.saveScreenshot(join(OUT, 'signatures-certificate.png'));
		await (await dialog.$('button=Trust this certificate')).click();
		await dialog.waitForExist({ reverse: true });
		assert.match(await waitForBanner(browser, 'good'), /Signed by Solo Example\. The document has not changed since\./);
		assert.match(await (await panel(browser)).getText(), /You trust the signer’s certificate\./);

		await browser.keys(['Control', ',']);
		const tab = await browser.$('//*[@role="tab"][contains(., "Forms and signatures")][contains(@class, "settings-tab")]');
		await tab.waitForDisplayed({ timeoutMsg: 'Settings has no Forms and signatures group' });
		await tab.click();
		const row = await browser.$('[data-trusted-certificate="Solo Example"]');
		await row.waitForDisplayed({ timeoutMsg: 'Settings does not list the certificate' });
		await browser.saveScreenshot(join(OUT, 'signatures-settings.png'));
		await (await row.$('button=Stop trusting')).click();
		await (await browser.$('[data-no-trusted-certificates]')).waitForDisplayed();
		await browser.keys(['Escape']);
		await waitForBanner(browser, 'caution');
	} finally {
		await stop();
	}
});

test('a signature that does not hold says so, and the signed version opens for reading only', async () => {
	const { browser, stop } = await launch([signed('page-replaced')]);
	try {
		await waitForDocument(browser);
		assert.match(await waitForBanner(browser, 'bad'), /changed after Ada Example signed it, in ways the signature doesn’t allow/);
		await (await browser.$('button=Show signatures')).click();
		const change = await browser.$('button=What page 2 shows was changed');
		await change.waitForDisplayed({ timeoutMsg: 'the panel does not say what changed' });
		await browser.saveScreenshot(join(OUT, 'signatures-bad.png'));
		await change.click();
		await browser.waitUntil(async () => /Page 2 of 2|2 \/ 2/.test(await statusText(browser)) || (await browser.execute(() => document.querySelector('.page[data-page="1"]') !== null)), {
			timeoutMsg: 'the change did not lead to its page'
		});

		await (await browser.$('button=View signed version')).click();
		await (await browser.$('[data-version-banner]')).waitForDisplayed({ timeoutMsg: 'the signed version did not open' });
		await waitForDocument(browser);
		// As it was signed, nothing has changed since; the certificate authority is a test's.
		assert.match(await waitForBanner(browser, 'caution'), /The document has not changed since\./);
		await browser.saveScreenshot(join(OUT, 'signatures-version.png'));
		const highlight = await browser.$('button[aria-label="Highlight"]');
		assert.equal(await highlight.getAttribute('aria-disabled'), 'true', 'it can’t be changed');
		// It closes without a question: nothing in it is unsaved.
		await browser.keys(['Control', 'w']);
		await (await browser.$('[data-version-banner]')).waitForExist({ reverse: true, timeoutMsg: 'the signed version did not close' });
	} finally {
		await stop();
	}
});

test('a change saved after a signature is asked about, then told of', async () => {
	const path = signed('certified-1');
	const before = readFileSync(path);
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		assert.match(await waitForBanner(browser, 'caution'), /^Certified by Ada Example/);
		// It allows no changes: open for reading only, until the user breaks it knowingly.
		const banner = await browser.$('[data-certified-banner]');
		assert.match(await banner.getText(), /certified and allows no changes/);
		await browser.keys(['Control', 'b']);
		await (await browser.$('//*[contains(@class, "notice-plain")][contains(., "is open for reading only.")]')).waitForDisplayed({
			timeoutMsg: 'nothing says why no bookmark is added'
		});
		await (await banner.$('button=Edit anyway…')).click();
		const question = await browser.$('[role="alertdialog"]');
		await question.waitForDisplayed({ timeoutMsg: 'nothing was asked before the first edit' });
		assert.match(await question.getText(), /Ada Example certified this document and allows no changes\./);
		await browser.pause(300);
		await browser.saveScreenshot(join(OUT, 'signatures-question.png'));
		await (await question.$('button=Cancel')).click();
		await question.waitForExist({ reverse: true });
		assert.ok(await banner.isDisplayed(), 'the document can be edited although the question was cancelled');
		await (await banner.$('button=Edit anyway…')).click();
		await (await browser.$('[role="alertdialog"]').$('button=Edit anyway')).click();
		await banner.waitForExist({ reverse: true });
		await browser.keys(['Control', 'b']);
		const rename = await browser.$('textarea.tree-rename');
		await rename.waitForDisplayed({ timeoutMsg: 'no bookmark was added' });
		await browser.keys([...'Mine', 'Enter']);
		await browser.waitUntil(async () => /Unsaved changes/.test(await statusText(browser)));
		await (await browser.$('button=Show signatures')).click();
		await (await browser.$('//*[@role="status"][contains(., "Your changes are not saved yet")]')).waitForDisplayed({
			timeoutMsg: 'the panel does not say that it is about the saved file'
		});
		await browser.keys(['Control', 's']);
		await waitForBanner(browser, 'bad');
		assert.match(await (await panel(browser)).getText(), /Bookmarks changed/);
	} finally {
		await stop();
	}
	// Added to the end: what was signed is still there, byte for byte.
	const after = readFileSync(path);
	assert.ok(after.length > before.length && after.subarray(0, before.length).equals(before), 'the signed bytes changed');
});

test('a document without signatures has neither the banner nor the panel', async () => {
	const { browser, stop } = await launch([sample('unsigned.pdf', 2)]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button[aria-label="Show right pane"]')).click();
		await (await browser.$('[data-panel-tab="annotations"]')).waitForDisplayed();
		assert.equal(await (await browser.$('[data-panel-tab="signatures"]')).isExisting(), false);
		assert.equal(await (await banner(browser)).isExisting(), false);
	} finally {
		await stop();
	}
});
