// Filling in forms (section 6.15): the sample form (pdf-cli gen-form) filled in with the
// mouse and the keyboard, Tab from field to field and on to the next page, Undo, saving,
// and Edit > Clear form, a form's scripts, and form data in and out and a flattened copy
// (the file dialogs answered by LECTRIX_DIALOG). What was filled in is read back from the
// saved file.

import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, launch, statusText, waitForDocument } from '../lib/app.mjs';
import { cli } from '../lib/pdfcli.mjs';

function formSample(name) {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, name);
	rmSync(path, { force: true });
	cli('gen-form', path);
	return path;
}

/** The saved fields, by name: the first widget's value (a radio button field: the number of
 * its button that is on, from 1, or 0). */
function savedFields(path) {
	const widgets = cli('forms', 'list', path)
		.split('\n')
		.filter(Boolean)
		.map((line) => JSON.parse(line));
	const out = {};
	for (const w of widgets) {
		if (w.kind === 'radio') {
			const group = widgets.filter((g) => g.name === w.name);
			out[w.name] = group.findIndex((g) => g.value) + 1;
		} else if (!(w.name in out)) out[w.name] = w.value;
	}
	return out;
}

const control = (browser, name) => browser.$(`[aria-label="${name}"]`);

async function save(browser) {
	await browser.keys(['Control', 's']);
	await browser.waitUntil(async () => /All changes saved/.test(await statusText(browser)), {
		timeoutMsg: 'the document was not saved'
	});
}

test('fields are filled in with the mouse and the keyboard, and saved', async () => {
	const path = formSample('form.pdf');
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		// The tooltip of a field is its accessible name; a required one says so.
		const name = await control(browser, 'Full name');
		await name.waitForExist({ timeoutMsg: 'the form’s fields were not laid over the page' });

		await name.click();
		await browser.keys([...'Ada Lovelace']);
		// Tab sends the text and goes on to the next field.
		await browser.keys(['Tab']);
		await browser.waitUntil(async () => /Unsaved changes/.test(await statusText(browser)), {
			timeoutMsg: 'leaving the field did not fill it in'
		});
		assert.equal(await browser.execute(() => document.activeElement?.getAttribute('aria-label')), 'notes');
		await browser.keys([...'Line one', 'Enter', ...'Line two', 'Tab']);
		assert.equal(await browser.execute(() => document.activeElement?.getAttribute('aria-label')), 'code');
		await browser.keys([...'AB12CD99', 'Enter']);

		// A checkbox with the mouse, one with the keyboard.
		await (await control(browser, 'agree')).click();
		await (await control(browser, 'plain')).click();
		await browser.waitUntil(async () => (await (await control(browser, 'plain')).getAttribute('aria-checked')) === 'true', {
			timeoutMsg: 'the checkbox without appearances was not checked'
		});
		await browser.keys([' ']);
		await browser.waitUntil(async () => (await (await control(browser, 'plain')).getAttribute('aria-checked')) === 'false', {
			timeoutMsg: 'Space did not uncheck the checkbox'
		});

		// Radio buttons: Tab stops at the one that is on (Green); arrows move and turn on.
		await browser.keys(['Tab']);
		assert.equal(await browser.execute(() => document.activeElement?.getAttribute('aria-checked')), 'true');
		await browser.keys(['ArrowRight']);
		await browser.waitUntil(
			async () =>
				(await browser.execute(() => [...document.querySelectorAll('[role="radio"]')].map((r) => r.getAttribute('aria-checked')).join())) ===
				'false,false,true',
			{ timeoutMsg: 'the arrow did not turn the next radio button on' }
		);

		// A dropdown: its list, an item picked.
		await (await control(browser, 'country')).click();
		await (await browser.$('//*[@role="option"][contains(., "Poland")]')).click();

		// A list allowing several: Ctrl+click adds; leaving it sends the choice.
		const langs = await control(browser, 'langs');
		// The first click chooses the item under it (the list's middle row: German).
		await langs.click();
		assert.equal(await (await browser.$('//*[@role="option"][contains(., "German")]')).getAttribute('aria-selected'), 'true');
		await (await browser.$('//*[@role="option"][contains(., "French")]')).click();
		// In a list that allows several, the arrows move the mark and Space adds the item.
		await browser.keys(['ArrowDown', 'ArrowDown', 'ArrowDown', ' ']);

		// The address shows on both pages: Tab from the PIN, the last field of page 1, goes on
		// to page 2.
		await (await control(browser, 'address')).click();
		await browser.keys([...'10 Downing Street', 'Tab']);
		await browser.keys([...'1234', 'Tab']);
		// Page 2 begins with the address's other widget, which shows what was typed.
		const focusedField = () => browser.execute(() => document.activeElement?.closest('[data-form-field]')?.getAttribute('data-form-field'));
		await browser.waitUntil(async () => /:1:36$/.test((await focusedField()) ?? ''), {
			timeoutMsg: 'Tab did not go on to the first field of page 2'
		});
		assert.equal(await browser.execute(() => /** @type {HTMLInputElement} */ (document.activeElement).value), '10 Downing Street');
		await browser.keys(['Tab']);
		assert.equal(await browser.execute(() => document.activeElement?.getAttribute('aria-label')), 'city (required)');
		await browser.keys([...'London', 'Tab']);

		await save(browser);
	} finally {
		await stop();
	}
	const saved = savedFields(path);
	assert.equal(saved.name, 'Ada Lovelace');
	assert.equal(saved.notes, 'Line one\nLine two');
	assert.equal(saved.code, 'AB12CD', 'cut to the comb’s six cells');
	assert.equal(saved.agree, true);
	assert.equal(saved.plain, false);
	assert.equal(saved.colour, 3);
	assert.deepEqual(saved.country, ['pl']);
	assert.equal(saved.address, '10 Downing Street');
	assert.equal(saved.pin, '1234');
	assert.equal(saved.city, 'London');
	assert.equal(saved.locked, 'Fixed value');
	assert.deepEqual(saved.langs, ['French', 'Russian']);
});

test('each fill is one undo step, and Clear form puts the defaults back', async () => {
	const path = formSample('form-clear.pdf');
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		const name = await control(browser, 'Full name');
		await name.waitForExist({ timeoutMsg: 'the form’s fields were not laid over the page' });
		await name.click();
		await browser.keys([...'Grace', 'Enter']);
		await (await control(browser, 'agree')).click();
		await browser.waitUntil(async () => (await (await control(browser, 'agree')).getAttribute('aria-checked')) === 'true');

		// Undo takes the checkbox back, then the text.
		await browser.keys(['Control', 'z']);
		await browser.waitUntil(async () => (await (await control(browser, 'agree')).getAttribute('aria-checked')) === 'false', {
			timeoutMsg: 'Undo did not uncheck the checkbox'
		});
		await (await control(browser, 'agree')).click();

		await (await browser.$('button[role="menuitem"]=Edit')).click();
		await (await browser.$('//*[@role="menuitem"][contains(., "Clear form")]')).click();
		await browser.waitUntil(async () => (await (await control(browser, 'agree')).getAttribute('aria-checked')) === 'false', {
			timeoutMsg: 'Clear form did not uncheck the checkbox'
		});
		await save(browser);
	} finally {
		await stop();
	}
	const saved = savedFields(path);
	assert.equal(saved.name, '');
	assert.equal(saved.agree, false);
	assert.equal(saved.colour, 2, 'the radio buttons are back on their default');
	assert.deepEqual(saved.country, ['fr']);
	assert.equal(saved.locked, 'Fixed value', 'a read-only field keeps its value');
});

test('a form’s scripts check what is typed, show messages and add up a total', async () => {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, 'form-scripts.pdf');
	rmSync(path, { force: true });
	cli('gen-form', '--scripts', path);
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		const a = await control(browser, 'a');
		await a.waitForExist({ timeoutMsg: 'the form’s fields were not laid over the page' });
		// A number field takes no letter.
		await a.click();
		await browser.keys([...'12x34.5']);
		assert.equal(await browser.execute(() => /** @type {HTMLInputElement} */ (document.activeElement).value), '1234.5');
		await browser.keys(['Tab', ...'10', 'Enter']);
		await browser.waitUntil(async () => /Unsaved changes/.test(await statusText(browser)), {
			timeoutMsg: 'the numbers were not filled in'
		});

		// A value the form refuses: its message, and the field as it was.
		await (await control(browser, 'v')).click();
		await browser.keys([...'150', 'Enter']);
		const dialog = await browser.$('[data-script-dialog]');
		await dialog.waitForDisplayed({ timeoutMsg: 'the form’s message did not show' });
		assert.match(await dialog.getText(), /Message from the form/);
		assert.match(await dialog.getText(), /less than or equal to 100/);
		await (await dialog.$('button=OK')).click();
		await dialog.waitForDisplayed({ reverse: true, timeoutMsg: 'OK did not close the message' });
		await browser.waitUntil(async () => (await (await control(browser, 'v')).getValue()) === '', {
			timeoutMsg: 'the refused value stayed in the field'
		});
		await save(browser);
	} finally {
		await stop();
	}
	const saved = savedFields(path);
	assert.equal(saved.a, '1234.5', 'the value as typed');
	assert.equal(saved.v, '');
	assert.equal(saved.total, '1244.5', 'the sum, on page 2');
	assert.equal(saved.twice, '2469', 'a function of the document-level script');
});

const notices = (browser) =>
	browser.execute(() =>
		[...document.querySelectorAll('[role="status"], [role="alert"]')].map((n) => n.textContent.trim()).join('\n')
	);

/** Clicks the File menu's item whose text contains `text`, in the Export submenu if
 * `submenu`; found again if the menu is redrawn meanwhile. */
async function fileMenu(browser, text, submenu = false) {
	for (let tries = 0; ; tries++) {
		try {
			await (await browser.$('button[role="menuitem"]=File')).click();
			if (submenu) await (await browser.$('//*[@role="menuitem"][normalize-space(.)="Export"]')).click();
			const item = await browser.$(`//*[@role="menuitem"][contains(., "${text}")]`);
			await item.waitForExist({ timeout: 1500 });
			await item.click();
			return;
		} catch (e) {
			if (tries >= 4) throw e;
			await browser.keys(['Escape']);
		}
	}
}

async function dismissNotices(browser) {
	for (const button of await browser.$$('button[aria-label="Dismiss"]')) await button.click();
	await browser.waitUntil(async () => (await notices(browser)) === '', { timeoutMsg: 'the notifications stayed' });
}

test('form data is imported and exported, and a flattened copy is saved and opened', async () => {
	const path = formSample('form-data.pdf');
	const answers = join(OUT, 'answers.xfdf');
	writeFileSync(
		answers,
		`<?xml version="1.0" encoding="UTF-8"?>
<xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve">
<fields>
<field name="name"><value>Ada &amp; Charles</value></field>
<field name="agree"><value>Yes</value></field>
<field name="colour"><value>Blue</value></field>
<field name="locked"><value>Imported</value></field>
<field name="nothere"><value>x</value></field>
</fields>
</xfdf>
`
	);
	const exported = join(OUT, 'form-data-export.fdf');
	const flat = join(OUT, 'form-data-flat.pdf');
	rmSync(exported, { force: true });
	rmSync(flat, { force: true });
	const { browser, stop } = await launch([path], { dialogs: [answers, exported, flat] });
	try {
		await waitForDocument(browser);
		await (await control(browser, 'Full name')).waitForExist({ timeoutMsg: 'the form’s fields were not laid over the page' });

		// Import: four fields filled, the read-only one too; the name the form lacks is told.
		await fileMenu(browser, 'Import form data');
		await browser.waitUntil(async () => (await notices(browser)).includes('Filled in 4 fields from answers.xfdf.'), {
			timeoutMsg: `nothing said the form was filled in: ${await notices(browser)}`
		});
		assert.match(await notices(browser), /1 value is for fields this form doesn’t have \(“nothere”\)/);
		await browser.waitUntil(async () => (await (await control(browser, 'agree')).getAttribute('aria-checked')) === 'true', {
			timeoutMsg: 'the imported checkbox was not checked'
		});
		assert.match(await statusText(browser), /Unsaved changes/);
		await dismissNotices(browser);

		// Export: every field with a value, as FDF.
		await fileMenu(browser, 'Form data', true);
		await browser.waitUntil(async () => (await notices(browser)).includes('Exported the values of 13 fields to form-data-export.fdf.'), {
			timeoutMsg: `nothing said the form data was exported: ${await notices(browser)}`
		});
		const fdf = readFileSync(exported, 'latin1');
		assert.ok(fdf.startsWith('%FDF-1.2'), 'not an FDF file');
		for (const part of ['(Ada & Charles)', '(Imported)', '/Blue', '/Yes']) assert.ok(fdf.includes(part), `the FDF lacks ${part}`);
		await dismissNotices(browser);

		// The flattened copy: the sample has fields only, so one button saves it; it opens in a
		// new tab, without fields, and the document keeps its unsaved changes.
		await fileMenu(browser, 'Flattened copy', true);
		const question = await browser.$('[role=alertdialog]');
		await question.waitForDisplayed({ timeoutMsg: 'the flattened copy was not asked about' });
		assert.match(await question.getText(), /Save a flattened copy\?/);
		await (await browser.$('button=Save copy…')).click();
		await browser.waitUntil(async () => (await notices(browser)).includes('Saved form-data-flat.pdf, with its form fields drawn into its pages.'), {
			timeout: 30_000,
			timeoutMsg: `nothing said the copy was saved: ${await notices(browser)}`
		});
		await browser.waitUntil(async () => (await browser.$$('[data-tab]')).length === 2, { timeoutMsg: 'the copy did not open in a tab' });
		assert.ok(existsSync(flat));
	} finally {
		await stop();
	}
	assert.deepEqual(cli('forms', 'list', flat).trim(), '', 'the copy still has fields');
	const original = savedFields(path);
	assert.equal(original.name, '', 'the document itself was not saved');
});
