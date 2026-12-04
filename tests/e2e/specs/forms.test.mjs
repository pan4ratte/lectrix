// Filling in forms (section 6.15): the sample form (pdf-cli gen-form) filled in with the
// mouse and the keyboard, Tab from field to field and on to the next page, Undo, saving,
// and Edit > Clear form, and a form's scripts. What was filled in is read back from the
// saved file.

import assert from 'node:assert/strict';
import { mkdirSync, rmSync } from 'node:fs';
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
