// Signing with a certificate (section 6.17, ADR 0052 and 0053): Document > Sign with certificate
// shows its bar; a box dragged on the page opens the dialog, where a certificate is made
// and saved, and the signature's look shows; Sign and save writes the signed document
// beside the unsigned one, which stays as it was, with the unsaved changes. A wrong
// password is said under its field. An empty signature field is signed by a click with the
// Select tool, and an invisible signature shows nothing. A document can be certified, and
// what its certification doesn't allow is asked about first. A certificate Windows keeps
// signs without a password. The time server set in Settings confirms when a document is
// signed; when it fails, the user can sign without.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, waitForDocument } from '../lib/app.mjs';
import { cli, sample, timeServer } from '../lib/pdfcli.mjs';

const PASSWORD = 'a long password';

async function pagePoint(browser, index, x, y) {
	const r = await browser.execute((i) => document.querySelector(`.page[data-page="${i}"]`).getBoundingClientRect().toJSON(), index);
	const k = r.width / 612;
	return { x: Math.round(r.left + x * k), y: Math.round(r.top + y * k) };
}

async function drag(browser, from, to) {
	await browser
		.action('pointer')
		.move({ ...from, origin: 'viewport' })
		.down()
		.move({ x: (from.x + to.x) >> 1, y: (from.y + to.y) >> 1, origin: 'viewport', duration: 30 })
		.move({ ...to, origin: 'viewport', duration: 30 })
		.up()
		.perform();
}

/** A path in the output folder where nothing is yet. */
function fresh(name) {
	const path = join(OUT, name);
	rmSync(path, { force: true });
	return path;
}

function certificate(name) {
	const path = fresh(name);
	cli('gen-certificate', path, '--name', 'Ada Example', '--password', PASSWORD);
	return path;
}

const signatures = (path) => cli('signatures', 'list', path).split('\n').filter((l) => /^\w+ name=/.test(l));

async function startSigning(browser) {
	await (await browser.$('button=Document')).click();
	await (await browser.$('div*=Sign with certificate')).click();
	await (await browser.$('[data-sign-bar]')).waitForDisplayed({ timeoutMsg: 'the bar for signing did not show' });
}

async function dialogOf(browser) {
	const dialog = await browser.$('[data-sign-dialog]');
	await dialog.waitForDisplayed({ timeoutMsg: 'the signing dialog did not open' });
	return dialog;
}

async function typeIn(browser, selector, text) {
	const field = await browser.$(selector);
	await field.click();
	await browser.keys([...text]);
}

async function waitSigned(browser) {
	await (await browser.$('[data-sign-dialog]')).waitForExist({ reverse: true, timeout: 20_000, timeoutMsg: 'the dialog did not close' });
	const banner = await browser.$('[data-signature-banner="caution"]');
	await banner.waitForDisplayed({ timeout: 15_000, timeoutMsg: 'no banner over the document just signed' });
	return banner.getText();
}

test('a certificate is made, and a document signed with it where a box is dragged', async () => {
	const path = sample('contract.pdf', 2);
	const before = readFileSync(path);
	const pfx = fresh('Ada Example.pfx');
	const target = fresh('contract-signed.pdf');
	const { browser, stop } = await launch([path], { dialogs: [pfx, null, target] });
	try {
		await waitForDocument(browser);
		await startSigning(browser);
		await browser.saveScreenshot(join(OUT, 'signing-bar.png'));
		await drag(browser, await pagePoint(browser, 0, 300, 120), await pagePoint(browser, 0, 520, 190));
		await dialogOf(browser);
		await (await browser.$('[data-sign-box]')).waitForExist();

		await (await browser.$('[data-sign-create]')).click();
		await typeIn(browser, '[data-new-certificate="name"]', 'Ada Example');
		await typeIn(browser, '[data-new-certificate="email"]', 'ada@example.com');
		await typeIn(browser, '[data-password="certificate"]', PASSWORD);
		await typeIn(browser, '[data-password="certificate-again"]', PASSWORD);
		await browser.saveScreenshot(join(OUT, 'signing-create.png'));
		await (await browser.$('[data-certificate-save]')).click();

		// The certificate made is picked, its password there, and the look shows.
		await (await browser.$('[data-sign-certificate]')).waitForDisplayed({ timeoutMsg: 'the certificate made is not listed' });
		assert.ok(existsSync(pfx), 'the certificate was not saved');
		await typeIn(browser, '[data-sign-reason]', 'I agree');
		await (await browser.$('[data-sign-preview="shown"]')).waitForDisplayed({ timeout: 10_000, timeoutMsg: 'the look does not show' });
		await browser.pause(400);
		await browser.saveScreenshot(join(OUT, 'signing-dialog.png'));
		const inside = await browser.execute(() => {
			const r = document.querySelector('[data-sign-dialog]').getBoundingClientRect();
			return r.top >= 0 && r.bottom <= innerHeight;
		});
		assert.ok(inside, 'the dialog runs past the window');

		// Cancelled in the Save dialog, everything typed is still there.
		await (await browser.$('[data-sign-save]')).click();
		await browser.pause(800);
		assert.equal(await (await browser.$('[data-sign-reason]')).getValue(), 'I agree');
		await (await browser.$('[data-sign-save]')).waitForEnabled();
		await (await browser.$('[data-sign-save]')).click();
		assert.match(await waitSigned(browser), /Signed by Ada Example, whose identity isn’t confirmed\. The document has not changed since\./);
		await browser.pause(500);
		await browser.saveScreenshot(join(OUT, 'signing-signed.png'));
		assert.equal(await (await browser.$('[data-sign-bar]')).isExisting(), false);

		assert.deepEqual(readFileSync(path), before, 'the unsigned file changed');
		const [signature, ...more] = signatures(target);
		assert.match(signature, /signer="Ada Example" document=Unchanged/);
		assert.equal(more.length, 0);
	} finally {
		await stop();
	}
});

test('an empty signature field is signed by a click, then the document once more, invisibly', async () => {
	const path = fresh('to-sign.pdf');
	cli('forms', 'add', sample('to-sign-plain.pdf', 1), path, '--field', 'signature:1:300,300,480,350:Buyer');
	const pfx = certificate('buyer.pfx');
	const target = fresh('to-sign-signed.pdf');
	const { browser, stop } = await launch([path], { dialogs: [pfx, target, target] });
	try {
		await waitForDocument(browser);
		const field = await browser.$('[data-sign-field]');
		await field.waitForDisplayed({ timeoutMsg: 'the signature field cannot be clicked' });
		await field.click();
		const dialog = await dialogOf(browser);
		assert.match(await dialog.getText(), /In the signature field “Buyer” on page 1\./);
		await (await browser.$('[data-sign-choose]')).click();
		await (await browser.$('[data-sign-certificate]')).waitForDisplayed();

		await typeIn(browser, '[data-password="sign"]', 'wrong');
		await (await browser.$('[data-sign-save]')).click();
		await (await browser.$('[data-sign-password-error]')).waitForDisplayed({ timeoutMsg: 'a wrong password is not said' });
		await (await browser.$('[data-password="sign"]')).click();
		await browser.keys(['Control', 'a']);
		await browser.keys([...PASSWORD]);
		await (await browser.$('[data-sign-save]')).click();
		await waitSigned(browser);
		await browser.waitUntil(async () => !(await (await browser.$('[data-sign-field]')).isExisting()), {
			timeoutMsg: 'the signed field can still be clicked'
		});

		// Again, onto the same file: the first signature still holds.
		await startSigning(browser);
		await (await browser.$('[data-sign-invisible]')).click();
		await dialogOf(browser);
		assert.equal(await (await browser.$('[data-sign-preview]')).isExisting(), false);
		await typeIn(browser, '[data-password="sign"]', PASSWORD);
		await (await browser.$('[data-sign-save]')).click();
		await waitSigned(browser);
		await browser.waitUntil(() => signatures(target).length === 2, { timeoutMsg: 'there is no second signature' });
		const [first, second] = signatures(target);
		assert.match(first, /document=(Unchanged|ChangedAsAllowed)/);
		assert.match(second, /document=Unchanged/);
	} finally {
		await stop();
	}
});

test('a signature drawn in the dialog shows in place of the name, and Esc closes one dialog at a time', async () => {
	const pfx = certificate('drawn.pfx');
	const target = fresh('drawn-signed.pdf');
	const { browser, stop } = await launch([sample('drawn.pdf', 1)], { dialogs: [pfx, target] });
	try {
		await waitForDocument(browser);
		await startSigning(browser);
		// A click without a drag puts a box of the usual size.
		const at = await pagePoint(browser, 0, 330, 60);
		await browser.action('pointer').move({ ...at, origin: 'viewport' }).down().up().perform();
		const dialog = await dialogOf(browser);
		await (await browser.$('[data-sign-choose]')).click();
		await typeIn(browser, '[data-password="sign"]', PASSWORD);

		const drawn = () => browser.$('//*[@data-sign-dialog]//*[@role="radio"][normalize-space()="My signature"]');
		await (await drawn()).click();
		const maker = () => browser.$('[data-signature-dialog]');
		await (await maker()).waitForDisplayed({ timeoutMsg: 'the dialog that makes a signature did not open' });
		await browser.keys('Escape');
		await (await maker()).waitForExist({ reverse: true });
		assert.ok(await dialog.isDisplayed(), 'Esc closed both dialogs');
		assert.equal(await (await drawn()).getAttribute('aria-checked'), 'false');

		await (await drawn()).click();
		await (await maker()).waitForDisplayed({ timeoutMsg: 'the dialog that makes a signature did not open again' });
		await (await browser.$('//*[@data-signature-dialog]//*[@role="radio"][normalize-space()="Draw"]')).click();
		const pad = await (await browser.$('[data-signature-pad]')).getLocation();
		const from = { x: Math.round(pad.x) + 60, y: Math.round(pad.y) + 40 };
		await drag(browser, from, { x: from.x + 160, y: from.y + 50 });
		await (await browser.$('[data-signature-done]')).click();
		await (await maker()).waitForExist({ reverse: true });
		assert.equal(await (await drawn()).getAttribute('aria-checked'), 'true');
		await (await browser.$('[data-sign-preview="shown"]')).waitForDisplayed({ timeout: 10_000 });
		await browser.pause(500);
		await browser.saveScreenshot(join(OUT, 'signing-drawn.png'));
		await (await browser.$('[data-sign-save]')).click();
		await waitSigned(browser);
		assert.equal(signatures(target).length, 1);
	} finally {
		await stop();
	}
});

const question = (browser) => browser.$('[role="alertdialog"]');

test('a document is certified, and a change it doesn’t allow is asked about first', async () => {
	const pfx = certificate('certifier.pfx');
	const target = fresh('certified-signed.pdf');
	const { browser, stop } = await launch([sample('to-certify.pdf', 2)], { dialogs: [pfx, target] });
	try {
		await waitForDocument(browser);
		await startSigning(browser);
		await drag(browser, await pagePoint(browser, 0, 300, 120), await pagePoint(browser, 0, 520, 190));
		await dialogOf(browser);
		await (await browser.$('[data-sign-choose]')).click();
		await typeIn(browser, '[data-password="sign"]', PASSWORD);
		await (await browser.$('//label[normalize-space()="Certify the document"]')).click();
		const allowed = await browser.$('[data-sign-allowed]');
		await allowed.waitForDisplayed({ timeoutMsg: 'nothing asks what is allowed afterwards' });
		assert.match(await allowed.getText(), /Filling in forms and signing/);
		await (await browser.$('[data-sign-preview="shown"]')).waitForDisplayed({ timeout: 10_000 });
		await browser.pause(400);
		await browser.saveScreenshot(join(OUT, 'signing-certify.png'));
		const inside = await browser.execute(() => {
			const dialog = document.querySelector('[data-sign-dialog]');
			const r = dialog.getBoundingClientRect();
			return r.top >= 0 && r.bottom <= innerHeight && dialog.scrollHeight <= dialog.clientHeight;
		});
		assert.ok(inside, 'the dialog runs past the window, or has to scroll');
		await (await browser.$('[data-sign-save]')).click();
		assert.match(await waitSigned(browser), /^Certified by Ada Example/);
		assert.match(signatures(target)[0], /^Certification name=.* document=Unchanged/);

		// A bookmark is a change it doesn't allow.
		await browser.keys(['Control', 'b']);
		await (await question(browser)).waitForDisplayed({ timeoutMsg: 'nothing was asked before the change' });
		const text = await (await question(browser)).getText();
		assert.match(text, /This change breaks the signature/);
		assert.match(text, /allows only filling in forms and signing/i);
		await (await (await question(browser)).$('button=Cancel')).click();
		await (await question(browser)).waitForExist({ reverse: true });
		assert.equal(await (await browser.$('textarea.tree-rename')).isExisting(), false);
		await browser.keys(['Control', 'b']);
		await (await (await question(browser)).$('button=Edit anyway')).click();
		await (await browser.$('textarea.tree-rename')).waitForDisplayed({ timeoutMsg: 'no bookmark was added' });
		await browser.keys(['Enter']);

		// Asked once.
		await browser.keys(['Control', 'b']);
		await (await browser.$('textarea.tree-rename')).waitForDisplayed({ timeoutMsg: 'no second bookmark was added' });
		await browser.keys(['Enter']);
	} finally {
		await stop();
	}
});

test('a certificate Windows keeps signs without a password', { skip: process.platform !== 'win32' }, async () => {
	const powershell = (script) => {
		const { PSModulePath, ...env } = process.env;
		execFileSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', `$ErrorActionPreference = 'Stop'; ${script}`], { env });
	};
	// Nobody's certificates but this test's are named so.
	const name = 'Lectrix e2e test of signing';
	const remove = () =>
		powershell(
			`Get-ChildItem Cert:\\CurrentUser\\My | Where-Object { $_.Subject -eq 'CN=${name}' } | ForEach-Object { Remove-Item -LiteralPath $_.PSPath -DeleteKey }`
		);
	remove();
	const target = fresh('windows-signed.pdf');
	try {
		powershell(
			`New-SelfSignedCertificate -Subject 'CN=${name}' -CertStoreLocation Cert:\\CurrentUser\\My -NotAfter (Get-Date).AddDays(1) -Type Custom -KeyUsage DigitalSignature -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.36' | Out-Null`
		);
		const { browser, stop } = await launch([sample('windows.pdf', 1)], { dialogs: [target] });
		try {
			await waitForDocument(browser);
			await startSigning(browser);
			await drag(browser, await pagePoint(browser, 0, 300, 120), await pagePoint(browser, 0, 520, 190));
			await dialogOf(browser);
			const list = await browser.$('[data-sign-certificate] button');
			await list.waitForDisplayed({ timeoutMsg: 'no certificate is listed' });
			if (!(await list.getText()).includes(name)) {
				await list.click();
				await (await browser.$(`//*[@role="option"][contains(., "${name}")]`)).click();
			}
			assert.match(await list.getText(), /\(Windows, self-signed\)/);
			assert.equal(await (await browser.$('[data-password="sign"]')).isExisting(), false);
			await (await browser.$('[data-sign-preview="shown"]')).waitForDisplayed({ timeout: 10_000, timeoutMsg: 'the look does not show' });
			await browser.pause(400);
			await browser.saveScreenshot(join(OUT, 'signing-windows.png'));
			await (await browser.$('[data-sign-save]')).click();
			await waitSigned(browser);
			assert.match(signatures(target)[0], new RegExp(`signer="${name}" document=Unchanged`));
		} finally {
			await stop();
		}
	} finally {
		remove();
	}
});

test('a time server confirms when a document is signed, and one that fails is asked about', async () => {
	const server = await timeServer(join(ROOT, 'crates/pdf-core/tests/signatures/pfx/time-server.p12'), 'secret');
	const pfx = certificate('stamped.pfx');
	const [first, second] = [fresh('stamped-signed.pdf'), fresh('stamped-again.pdf')];
	const { browser, stop } = await launch([sample('stamped.pdf', 1)], { dialogs: [pfx, first, second] });
	const signInvisibly = async (choose) => {
		await startSigning(browser);
		await (await browser.$('[data-sign-invisible]')).click();
		await dialogOf(browser);
		if (choose) await (await browser.$('button=Choose…')).click();
		await (await browser.$('[data-password="sign"]')).waitForDisplayed();
		await typeIn(browser, '[data-password="sign"]', PASSWORD);
	};
	try {
		await waitForDocument(browser);
		await browser.keys(['Control', ',']);
		const tab = await browser.$('//*[@role="tab"][contains(., "Forms and signatures")][contains(@class, "settings-tab")]');
		await tab.waitForDisplayed();
		await tab.click();
		const field = await browser.$('#setting-timeServer');
		await field.click();
		await browser.keys([...'ftp://time']);
		await (await browser.$('#setting-timeServer-problem')).waitForDisplayed({ timeoutMsg: 'nothing says that the address is wrong' });
		await browser.saveScreenshot(join(OUT, 'signing-settings.png'));
		await browser.keys(['Control', 'a']);
		await browser.keys([...server.address.replace('http://', '')]);
		await (await browser.$('#setting-timeServer-problem')).waitForExist({ reverse: true });
		await browser.keys(['Escape']);

		await signInvisibly(true);
		assert.match(await (await browser.$('[data-sign-time-server]')).getText(), /127\.0\.0\.1:\d+ confirms the time/);
		await (await browser.$('[data-sign-save]')).click();
		await waitSigned(browser);
		assert.match(signatures(first)[0], /document=Unchanged .* by=Server\(Unknown\)/);

		// With the server gone nothing is written until the user chooses to do without it.
		server.stop();
		await signInvisibly(false);
		await (await browser.$('[data-sign-save]')).click();
		const without = await browser.$('button=Sign without a time stamp');
		await without.waitForDisplayed({ timeout: 20_000, timeoutMsg: 'nothing asks what to do without the time server' });
		await browser.pause(300);
		await browser.saveScreenshot(join(OUT, 'signing-time-server.png'));
		assert.equal(existsSync(second), false, 'a file was written before the user chose');
		await without.click();
		await waitSigned(browser);
		assert.match(signatures(second)[1], /document=Unchanged .* by=Signer/);
	} finally {
		server.stop();
		await stop();
	}
});
