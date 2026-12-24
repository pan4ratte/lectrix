// Prepare form (section 6.15, ADR 0040): Document > Prepare form shows the bar and the
// Fields pane in place of the side panes; a text field placed with a click and named in the
// box under it, a checkbox dragged; a field moved with the arrow keys, its tooltip changed
// in its properties, one deleted and the deletion undone, one duplicated on every page;
// Done, and the fields fill in; the saved file has them as made. A number format and a
// product picked in the properties (ADR 0041): the product follows what is filled in.
// A form without fields (ADR 0042): Prepare form finds its fields by itself, Undo takes
// them away, Find fields finds them again.

import assert from 'node:assert/strict';
import { mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { launch, OUT, statusText, waitForDocument } from '../lib/app.mjs';
import { cli, sample } from '../lib/pdfcli.mjs';

/** Picks `label` from the properties' dropdown named `name`. */
async function choose(browser, name, label) {
	await (await browser.$(`[data-field-properties] button[aria-label="${name}"]`)).click();
	await (await browser.$(`[role="option"]=${label}`)).click();
}

/** A point of page `index`, in page points, as viewport pixels. */
async function pagePoint(browser, index, x, y) {
	const r = await browser.execute(
		(i) => document.querySelector(`.page[data-page="${i}"]`).getBoundingClientRect().toJSON(),
		index
	);
	const k = r.width / 612;
	return { x: Math.round(r.left + x * k), y: Math.round(r.top + y * k) };
}

async function click(browser, at) {
	await browser.action('pointer').move({ ...at, origin: 'viewport' }).down().up().perform();
}

async function drag(browser, from, to, steps = 6) {
	let action = browser.action('pointer').move({ ...from, origin: 'viewport' }).down();
	for (let i = 1; i <= steps; i++) {
		action = action.move({
			x: Math.round(from.x + ((to.x - from.x) * i) / steps),
			y: Math.round(from.y + ((to.y - from.y) * i) / steps),
			origin: 'viewport',
			duration: 20
		});
	}
	await action.up().perform();
}

/** The names in the Fields pane, in order. */
const listed = (browser) =>
	browser.execute(() =>
		[...document.querySelectorAll('[data-fields-list] [role=option]')].map((r) => r.querySelector('span.truncate')?.textContent)
	);

async function waitForListed(browser, expected, message) {
	await browser.waitUntil(async () => JSON.stringify(await listed(browser)) === JSON.stringify(expected), {
		timeout: 5000,
		timeoutMsg: `${message}: the Fields pane lists ${JSON.stringify(await listed(browser))}`
	});
}

/** The saved file's widgets, as `pdf-cli forms design` prints them. */
function design(path) {
	return cli('forms', 'design', path)
		.split('\n')
		.filter(Boolean)
		.map((line) => JSON.parse(line))
		.filter((w) => 'kind' in w);
}

test('fields are made, changed and deleted in Prepare form, and fill in after', async () => {
	const path = sample('prepare.pdf', 3);
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Prepare form')).click();
		await (await browser.$('[data-prepare-bar]')).waitForDisplayed({ timeoutMsg: 'the Prepare form bar did not show' });
		assert.ok(await (await browser.$('[data-fields-pane]')).isDisplayed(), 'the Fields pane shows');
		// It hides and comes back, by its button and the side panes' key.
		await (await browser.$('button[aria-label="Hide right pane"]')).click();
		await (await browser.$('[data-fields-pane]')).waitForExist({ reverse: true, timeoutMsg: 'the Fields pane did not hide' });
		await browser.keys('F4');
		await (await browser.$('[data-fields-pane]')).waitForExist({ timeoutMsg: 'F4 did not bring the Fields pane back' });
		await browser.saveScreenshot(join(OUT, 'prepare-form-pane.png'));

		// A text field with a click: the box under it asks for its name.
		await (await browser.$('[data-prepare-tool="text"]')).click();
		await click(browser, await pagePoint(browser, 0, 100, 150));
		const nameBox = await browser.$('.design-name-box input');
		await nameBox.waitForDisplayed({ timeoutMsg: 'no box asked for the new field’s name' });
		assert.equal(await nameBox.getValue(), 'Text1');
		await browser.keys([...'Full name', 'Enter']);
		await waitForListed(browser, ['Full name'], 'the text field was not made and named');

		// A checkbox dragged; its name kept as given.
		await (await browser.$('[data-prepare-tool="checkbox"]')).click();
		await drag(browser, await pagePoint(browser, 0, 100, 220), await pagePoint(browser, 0, 120, 236));
		await (await browser.$('.design-name-box input')).waitForDisplayed();
		await browser.keys(['Enter']);
		await waitForListed(browser, ['Full name', 'Check Box1'], 'the checkbox was not made');

		// The text field picked and moved 10 points right; its tooltip changed.
		await click(browser, await pagePoint(browser, 0, 160, 160));
		await browser.waitUntil(
			() => browser.execute(() => document.querySelector('[data-prop="name"]')?.value === 'Full name'),
			{ timeoutMsg: 'clicking the field did not show its properties' }
		);
		await browser.keys(['Shift', 'ArrowRight']);
		const tooltip = await (await browser.$('[data-field-properties]')).$('label*=Tooltip');
		await (await tooltip.$('input')).click();
		await browser.keys([...'Your name', 'Enter']);

		// The checkbox deleted, and the deletion undone.
		await click(browser, await pagePoint(browser, 0, 110, 228));
		await browser.keys(['Delete']);
		await waitForListed(browser, ['Full name'], 'Delete did not delete the checkbox');
		await browser.keys(['Control', 'z']);
		await waitForListed(browser, ['Full name', 'Check Box1'], 'Undo did not bring the checkbox back');

		// The checkbox copied and pasted through the system clipboard: a field of its own,
		// with the next free name; the copy deleted again.
		await click(browser, await pagePoint(browser, 0, 110, 228));
		await browser.keys(['Control', 'c']);
		await browser.keys(['Control', 'v']);
		await waitForListed(browser, ['Full name', 'Check Box1', 'Check Box2'], 'Ctrl+C and Ctrl+V did not paste the checkbox');
		await browser.keys(['Delete']);
		await waitForListed(browser, ['Full name', 'Check Box1'], 'Delete did not delete the pasted checkbox');

		// The text field duplicated on every page.
		await click(browser, await pagePoint(browser, 0, 170, 160));
		await (await browser.$('[data-prepare-duplicate]')).click();
		await (await browser.$('button=Duplicate')).click();
		await browser.waitUntil(async () => (await listed(browser)).filter((n) => n === 'Full name').length === 3, {
			timeout: 5000,
			timeoutMsg: 'the field was not put on the other pages'
		});

		// Done: the fields fill in, by their tooltip.
		await (await (await browser.$('[data-prepare-bar]')).$('button=Done')).click();
		const field = await browser.$('[aria-label="Your name"]');
		await field.waitForExist({ timeoutMsg: 'after Done, the field could not be filled in' });
		assert.equal(await browser.execute(() => document.querySelector('[data-prepare-bar]')), null);

		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved/.test(await statusText(browser)), {
			timeoutMsg: 'the document was not saved'
		});
	} finally {
		await stop();
	}

	const widgets = design(path);
	const names = widgets.filter((w) => w.name === 'Full name');
	assert.equal(names.length, 3, 'the text field is on each of the three pages');
	assert.deepEqual(names.map((w) => w.page), [1, 2, 3]);
	assert.equal(names[0].tooltip, 'Your name');
	assert.equal(names[0].widgets, 3, 'one field with three places');
	// Placed at x 100 and moved 10 points right with Shift+Right.
	assert.ok(Math.abs(names[0].rect[0] - 110) < 1.5, `moved to x 110 (got ${names[0].rect[0]})`);
	const check = widgets.find((w) => w.kind === 'checkbox');
	assert.equal(check?.name, 'Check Box1');
});

test('a number format and a product are set in the properties, and work when filled in', async () => {
	const blank = sample('prepare-calc-blank.pdf', 1);
	const path = blank.replace('-blank', '');
	cli('forms', 'add', blank, path, '--field', 'text:1:100,100,200,120:Price', '--field', 'text:1:100,140,200,160:Qty', '--field', 'text:1:100,180,200,200:Total');
	const { browser, stop } = await launch([path]);
	const picked = (name) =>
		browser.waitUntil(() => browser.execute((n) => document.querySelector('[data-prop="name"]')?.value === n, name), {
			timeoutMsg: `clicking ${name} did not show its properties`
		});
	try {
		await waitForDocument(browser);
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Prepare form')).click();
		await (await browser.$('[data-prepare-bar]')).waitForDisplayed({ timeoutMsg: 'the Prepare form bar did not show' });

		// Price: a number in dollars, with an example of how it shows.
		await click(browser, await pagePoint(browser, 0, 150, 110));
		await picked('Price');
		await choose(browser, 'Format', 'Number');
		await choose(browser, 'Currency', 'Dollar ($)');
		const properties = await browser.$('[data-field-properties]');
		await browser.waitUntil(async () => /Example: -\$1,234\.50/.test(await properties.getText()), {
			timeoutMsg: 'the properties show no example of the dollar format'
		});

		// Total: the product of Price and Qty, first in the calculation order.
		await click(browser, await pagePoint(browser, 0, 150, 190));
		await picked('Total');
		await choose(browser, 'Calculate the value', 'Product (×)');
		const fields = await properties.$('[role="group"][aria-label="Fields"]');
		await fields.waitForDisplayed({ timeoutMsg: 'no list of fields to multiply' });
		await (await fields.$('label*=Price')).click();
		await (await fields.$('label*=Qty')).click();
		const order = await properties.$('button*=Calculation order: 1 of 1');
		await order.waitForDisplayed({ timeoutMsg: 'Total is not in the calculation order' });
		await order.click();
		await waitForListed(browser, ['Total'], 'the calculation order does not list Total alone');

		// Done: the product follows what is filled in.
		await (await (await browser.$('[data-prepare-bar]')).$('button=Done')).click();
		const price = await browser.$('[aria-label="Price"]');
		await price.waitForExist({ timeoutMsg: 'after Done, Price could not be filled in' });
		await price.click();
		await browser.keys([...'12.5', 'Tab', ...'3', 'Enter']);
		await browser.waitUntil(async () => (await (await browser.$('[aria-label="Total"]')).getValue()) === '37.5', {
			timeoutMsg: 'Total did not show the product'
		});
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved/.test(await statusText(browser)), {
			timeoutMsg: 'the document was not saved'
		});
	} finally {
		await stop();
	}

	const values = Object.fromEntries(
		cli('forms', 'list', path)
			.split('\n')
			.filter(Boolean)
			.map((line) => JSON.parse(line))
			.map((w) => [w.name, w.value])
	);
	assert.deepEqual(values, { Price: '12.5', Qty: '3', Total: '37.5' });
	const widgets = design(path);
	assert.match(widgets.find((w) => w.name === 'Price').format, /Number\(.*currency: "\$"/);
	assert.match(widgets.find((w) => w.name === 'Total').calculation, /Simple \{ op: Product, fields: \["Price", "Qty"\] \}/);
	const order = cli('forms', 'design', path)
		.split('\n')
		.filter(Boolean)
		.map((line) => JSON.parse(line))
		.find((l) => 'calculationOrder' in l);
	assert.deepEqual(order?.calculationOrder, ['Total']);
});

test('Prepare form finds the fields of a form without them, and Undo takes them away', async () => {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, 'prepare-flat.pdf');
	rmSync(path, { force: true });
	cli('forms', 'gen-flat', path);
	const { browser, stop } = await launch([path]);
	const count = () => browser.execute(() => document.querySelectorAll('[data-fields-list] [role=option]').length);
	const notices = () =>
		browser.execute(() => [...document.querySelectorAll('[role="status"]')].map((n) => n.textContent.trim()).join('\n'));
	try {
		await waitForDocument(browser);
		await (await browser.$('button=Document')).click();
		await (await browser.$('div*=Prepare form')).click();
		await (await browser.$('[data-prepare-bar]')).waitForDisplayed({ timeoutMsg: 'the Prepare form bar did not show' });

		// Opened without fields, Prepare form looks for them by itself and adds them.
		await browser.waitUntil(async () => (await count()) === 26, {
			timeout: 15000,
			timeoutMsg: 'Prepare form did not find the sample form’s 26 fields'
		});
		await browser.waitUntil(async () => /Lectrix found 26 fields and added them to the form/.test(await notices()), {
			timeoutMsg: 'no notice said what was found'
		});
		const names = await listed(browser);
		for (const name of ['Name', 'Date', 'Date2', 'Postal code', 'Employed', 'Contact by', 'DescriptionRow1', 'Comments'])
			assert.ok(names.includes(name), `${name} was not found (found ${JSON.stringify(names)})`);

		// One undo takes them all away; Find fields finds them again.
		await browser.keys(['Control', 'z']);
		await browser.waitUntil(async () => (await count()) === 0, { timeoutMsg: 'Undo did not take the found fields away' });
		await (await browser.$('[data-prepare-find]')).click();
		await browser.waitUntil(async () => (await count()) === 26, {
			timeout: 15000,
			timeoutMsg: 'Find fields did not find the fields again'
		});

		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => /All changes saved/.test(await statusText(browser)), {
			timeoutMsg: 'the document was not saved'
		});
	} finally {
		await stop();
	}

	const widgets = design(path);
	assert.equal(widgets.length, 26, 'the saved file has the 26 fields');
	const radios = widgets.filter((w) => w.kind === 'radio' && w.name === 'Contact by');
	assert.deepEqual(radios.map((w) => w.export), ['Email', 'Phone', 'Post'], 'one radio group, valued by its labels');
	assert.equal(widgets.find((w) => w.name === 'Full legal name')?.tooltip, '1 Full legal name (as on your passport)');
});
