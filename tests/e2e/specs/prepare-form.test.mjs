// Prepare form (section 6.15, ADR 0040): Document > Prepare form shows the bar and the
// Fields pane in place of the side panes; a text field placed with a click and named in the
// box under it, a checkbox dragged; a field moved with the arrow keys, its tooltip changed
// in its properties, one deleted and the deletion undone, one duplicated on every page;
// Done, and the fields fill in; the saved file has them as made.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { launch, statusText, waitForDocument } from '../lib/app.mjs';
import { cli, sample } from '../lib/pdfcli.mjs';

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
