// Fill & Sign (section 6.15, ADR 0045): Document > Fill & Sign shows its bar; text typed
// where the page is clicked, today's date, a check mark, a cross, a line dragged and an
// oval; a typed signature made in the dialog and placed where the page is clicked; the text
// changed by a double-click, the check mark moved with the arrow keys, the cross deleted
// and the deletion undone; Done, saved, and the file has the items as Acrobat writes them.
// A drawn signature and a picture's, kept for next time, are there again after a restart.
// Items turned, copied and pasted; the date in the form picked from Add date's menu.

import assert from 'node:assert/strict';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { deflateSync } from 'node:zlib';

import { launch, OUT, statusText, waitForDocument } from '../lib/app.mjs';
import { cli, sample } from '../lib/pdfcli.mjs';

/** A point of page `index`, in page points, as viewport pixels. */
async function pagePoint(browser, index, x, y) {
	const r = await browser.execute((i) => document.querySelector(`.page[data-page="${i}"]`).getBoundingClientRect().toJSON(), index);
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

/** The kinds of the items on the pages, in order. */
const kinds = (browser) => browser.execute(() => [...document.querySelectorAll('[data-fill-item]')].map((e) => e.dataset.fillKind).sort());

async function waitForKinds(browser, expected, message) {
	const want = [...expected].sort();
	await browser.waitUntil(async () => JSON.stringify(await kinds(browser)) === JSON.stringify(want), {
		timeout: 8000,
		timeoutMsg: `${message}: the pages have ${JSON.stringify(await kinds(browser))}`
	});
}

/** The saved file's items, as `pdf-cli fill-sign list` prints them. */
function items(path) {
	return cli('fill-sign', 'list', path)
		.split('\n')
		.filter(Boolean)
		.map((line) => JSON.parse(line));
}

async function openFillSign(browser) {
	await (await browser.$('button=Document')).click();
	await (await browser.$('div*=Fill & Sign')).click();
	await (await browser.$('[data-fill-sign-bar]')).waitForDisplayed({ timeoutMsg: 'the Fill & Sign bar did not show' });
}

/** Picks how the signature dialog makes it: Type, Draw or Image. */
async function chooseWay(browser, label) {
	const done = await browser.execute((label) => {
		const way = [...document.querySelectorAll('[data-signature-dialog] [role=radio]')].find((e) => e.textContent.trim() === label);
		way?.click();
		return Boolean(way);
	}, label);
	assert.ok(done, `the dialog has no ${label}`);
}

async function save(browser) {
	await browser.keys(['Control', 's']);
	await browser.waitUntil(async () => /All changes saved/.test(await statusText(browser)), {
		timeoutMsg: 'the document was not saved'
	});
}

/** A PNG of a dark scrawl on white paper, `w` by `h`. */
function scrawlPng(w, h) {
	const crc = (buf) => {
		let c = ~0;
		for (const b of buf) {
			c ^= b;
			for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
		}
		return ~c >>> 0;
	};
	const chunk = (type, data) => {
		const head = Buffer.alloc(8);
		head.writeUInt32BE(data.length, 0);
		head.write(type, 4, 'ascii');
		const tail = Buffer.alloc(4);
		tail.writeUInt32BE(crc(Buffer.concat([Buffer.from(type, 'ascii'), data])), 0);
		return Buffer.concat([head, data, tail]);
	};
	const rows = [];
	for (let y = 0; y < h; y++) {
		const row = Buffer.alloc(1 + w * 3, 255);
		row[0] = 0;
		for (let x = 0; x < w; x++) {
			const wave = h / 2 + Math.sin(x / 6) * (h / 4);
			if (x > w * 0.15 && x < w * 0.85 && Math.abs(y - wave) < 2) row.fill(20, 1 + x * 3, 4 + x * 3);
		}
		rows.push(row);
	}
	const ihdr = Buffer.alloc(13);
	ihdr.writeUInt32BE(w, 0);
	ihdr.writeUInt32BE(h, 4);
	ihdr[8] = 8;
	ihdr[9] = 2;
	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk('IHDR', ihdr),
		chunk('IDAT', deflateSync(Buffer.concat(rows))),
		chunk('IEND', Buffer.alloc(0))
	]);
}

test('text, marks and a typed signature are put on the pages, changed and saved', async () => {
	const path = sample('fill-sign.pdf', 2);
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await openFillSign(browser);
		// Add text is the tool to start with, as in Acrobat.
		assert.equal(await (await browser.$('[data-fill-tool="text"]')).getAttribute('aria-pressed'), 'true');

		// Text typed where the page is clicked, on two lines; Esc writes it.
		await click(browser, await pagePoint(browser, 0, 100, 150));
		const editor = await browser.$('[data-fill-editor]');
		await editor.waitForDisplayed({ timeoutMsg: 'clicking the page did not start new text' });
		await browser.keys([...'Jane Doe', 'Enter', ...'Main St']);
		await browser.keys(['Escape']);
		await waitForKinds(browser, ['text'], 'the text was not written');

		// Today's date, a check mark, a cross, a line dragged and an oval.
		await (await browser.$('[data-fill-tool="date"]')).click();
		await click(browser, await pagePoint(browser, 0, 400, 150));
		await (await browser.$('[data-fill-tool="check"]')).click();
		await click(browser, await pagePoint(browser, 0, 100, 250));
		await (await browser.$('[data-fill-tool="cross"]')).click();
		await click(browser, await pagePoint(browser, 0, 150, 250));
		await (await browser.$('[data-fill-tool="line"]')).click();
		await drag(browser, await pagePoint(browser, 0, 100, 300), await pagePoint(browser, 0, 250, 300));
		await (await browser.$('[data-fill-tool="oval"]')).click();
		await click(browser, await pagePoint(browser, 0, 400, 300));
		await waitForKinds(browser, ['text', 'text', 'check', 'cross', 'line', 'oval'], 'the date and the marks were not placed');

		// A typed signature, made in the dialog (not kept), placed where the page is clicked.
		await (await browser.$('[data-fill-sign]')).click();
		await (await browser.$('[data-fill-make="signature"]')).click();
		await (await browser.$('[data-signature-dialog]')).waitForDisplayed({ timeoutMsg: 'the signature dialog did not open' });
		await (await browser.$('[data-signature-text]')).setValue('Jane Doe');
		await (await browser.$('[data-signature-keep]')).click();
		await (await browser.$('[data-signature-done]')).click();
		await browser.waitUntil(async () => (await (await browser.$('[data-fill-tool="select"]')).getAttribute('aria-pressed')) === 'false', {
			timeoutMsg: 'making the signature did not pick it to place'
		});
		await click(browser, await pagePoint(browser, 0, 300, 380));
		await waitForKinds(browser, ['text', 'text', 'check', 'cross', 'line', 'oval', 'signature'], 'the signature was not placed');

		// The text changed: a double-click types in it.
		await (await browser.$('[data-fill-tool="select"]')).click();
		const text = await pagePoint(browser, 0, 110, 155);
		await browser.action('pointer').move({ ...text, origin: 'viewport' }).down().up().pause(40).down().up().perform();
		// (Looked for again: the box Esc closed is gone.)
		await (await browser.$('[data-fill-editor]')).waitForDisplayed({ timeoutMsg: 'a double-click on the text did not type in it' });
		await browser.keys(['Control', 'End']);
		await browser.keys([...', Springfield']);
		await browser.keys(['Control', 'Enter']);

		// The check mark moved 10 points right with the keys.
		await click(browser, await pagePoint(browser, 0, 100, 250));
		await browser.keys(['Shift', 'ArrowRight']);

		// The cross deleted, and the deletion undone.
		await click(browser, await pagePoint(browser, 0, 150, 250));
		await browser.keys(['Delete']);
		await waitForKinds(browser, ['text', 'text', 'check', 'line', 'oval', 'signature'], 'Delete did not delete the cross');
		await browser.keys(['Control', 'z']);
		await waitForKinds(browser, ['text', 'text', 'check', 'cross', 'line', 'oval', 'signature'], 'Undo did not bring the cross back');

		// Done, and saved.
		await (await (await browser.$('[data-fill-sign-bar]')).$('button=Done')).click();
		await (await browser.$('[data-fill-sign-bar]')).waitForExist({ reverse: true, timeoutMsg: 'Done did not leave Fill & Sign' });
		await save(browser);
	} finally {
		await stop();
	}

	const saved = items(path);
	const of = (kind) => saved.filter((i) => i.kind === kind);
	assert.deepEqual(saved.map((i) => i.kind).sort(), ['check', 'line', 'roundrect', 'signature', 'text', 'text', 'x']);
	const texts = of('text').map((i) => i.text);
	assert.ok(texts.includes('Jane Doe\nMain St, Springfield'), `the text was changed: ${JSON.stringify(texts)}`);
	assert.ok(texts.some((t) => /\d/.test(t) && t !== 'Jane Doe\nMain St, Springfield'), `the date was written: ${JSON.stringify(texts)}`);
	const check = of('check')[0];
	assert.ok(Math.abs((check.rect[0] + check.rect[2]) / 2 - 110) < 1, `the check mark moved 10 points: ${JSON.stringify(check.rect)}`);
	assert.ok(of('signature')[0].rect[3] - of('signature')[0].rect[1] > 20, 'the signature has its height');
});

test('a drawn signature and initials from a picture are kept for next time', async () => {
	mkdirSync(OUT, { recursive: true });
	const state = join(OUT, 'fill-sign-state');
	rmSync(state, { recursive: true, force: true });
	mkdirSync(state, { recursive: true });
	const picture = join(OUT, 'fill-sign-initials.png');
	writeFileSync(picture, scrawlPng(120, 40));
	const env = { LECTRIX_STATE_FILE: join(state, 'state.json') };
	const path = sample('fill-sign-kept.pdf', 1);

	let launched = await launch([path], { env, dialogs: [picture] });
	try {
		const { browser } = launched;
		await waitForDocument(browser);
		await openFillSign(browser);

		// A signature drawn on the pad, kept.
		await (await browser.$('[data-fill-sign]')).click();
		await (await browser.$('[data-fill-make="signature"]')).click();
		await (await browser.$('[data-signature-dialog]')).waitForDisplayed();
		await chooseWay(browser, 'Draw');
		const pad = await (await browser.$('[data-signature-pad]')).getLocation();
		await drag(browser, { x: Math.round(pad.x + 60), y: Math.round(pad.y + 80) }, { x: Math.round(pad.x + 300), y: Math.round(pad.y + 50) }, 10);
		await (await browser.$('[data-signature-done]')).click();
		await click(browser, await pagePoint(browser, 0, 300, 200));

		// Initials from a picture (the Open dialog answered), kept.
		await (await browser.$('[data-fill-sign]')).click();
		await (await browser.$('[data-fill-make="initials"]')).click();
		await chooseWay(browser, 'Image');
		await (await browser.$('[data-signature-pick]')).click();
		await (await browser.$('[data-signature-dialog] img')).waitForExist({ timeoutMsg: 'the picture was not shown' });
		await (await browser.$('[data-signature-done]')).click();
		await click(browser, await pagePoint(browser, 0, 300, 300));
		await waitForKinds(browser, ['signature', 'signature'], 'the drawn signature and the initials were not placed');
		await save(browser);
	} finally {
		await launched.stop();
	}

	launched = await launch([path], { env });
	try {
		const { browser } = launched;
		await waitForDocument(browser);
		await openFillSign(browser);
		await waitForKinds(browser, ['signature', 'signature'], 'the saved signatures were not read back');
		await (await browser.$('[data-fill-sign]')).click();
		await (await browser.$('[data-fill-place="signature"]')).waitForDisplayed({ timeoutMsg: 'the signature was not kept' });
		assert.ok(await (await browser.$('[data-fill-place="initials"]')).isDisplayed(), 'the initials were kept');
		// Forgotten again.
		await (await browser.$('[data-fill-forget="signature"]')).click();
		await (await browser.$('[data-fill-sign]')).click();
		await (await browser.$('[data-fill-make="signature"]')).waitForDisplayed({ timeoutMsg: 'Remove signature did not forget it' });
		await browser.keys(['Escape']);
	} finally {
		await launched.stop();
	}
	assert.equal(items(path).filter((i) => i.kind === 'signature').length, 2);
});

test('items are turned, copied and pasted, and the date written in the form picked', async () => {
	const path = sample('fill-sign-turned.pdf', 2);
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);
		await openFillSign(browser);

		// The date as ISO, picked from Add date's menu (which picks the tool too).
		await (await browser.$('[data-fill-date-format]')).click();
		await (await browser.$('[data-fill-date="iso"]')).click();
		assert.equal(await (await browser.$('[data-fill-tool="date"]')).getAttribute('aria-pressed'), 'true');
		await click(browser, await pagePoint(browser, 0, 100, 150));
		await waitForKinds(browser, ['text'], 'the date was not written');

		// Picked (Add date picks what it placed), turned a quarter clockwise from the bar.
		await (await browser.$('[data-fill-tool="select"]')).click();
		await click(browser, await pagePoint(browser, 0, 105, 150));
		await (await browser.$('[data-fill-rotate]')).click();
		await browser.waitUntil(async () => (await (await browser.$('[data-fill-item]')).getAttribute('data-fill-angle')) === '90', {
			timeoutMsg: 'Rotate did not turn the date'
		});
		// The round handle is there to turn it further.
		assert.ok(await (await browser.$('[data-fill-turn]')).isDisplayed(), 'the item picked has no rotate handle');
		// Back a quarter counter-clockwise, and clockwise again.
		await (await browser.$('[data-fill-rotate-ccw]')).click();
		await browser.waitUntil(async () => (await (await browser.$('[data-fill-item]')).getAttribute('data-fill-angle')) === null, {
			timeoutMsg: 'Rotate counter-clockwise did not turn the date back'
		});
		await (await browser.$('[data-fill-rotate]')).click();
		await browser.waitUntil(async () => (await (await browser.$('[data-fill-item]')).getAttribute('data-fill-angle')) === '90', {
			timeoutMsg: 'Rotate did not turn the date again'
		});

		// Written in Times, picked from the font box, which shows it.
		const fontBox = await browser.$('[data-fill-font] input');
		await fontBox.click();
		await browser.keys(['Control', 'a']);
		await browser.keys([...'Times', 'Enter']);
		await browser.waitUntil(async () => (await browser.execute(() => document.querySelector('[data-fill-font] input').value)) === 'Times', {
			timeoutMsg: 'the font box does not show Times'
		});

		// Dragged: the date leaves the page as it moves (the page drawn without it, the date
		// alone over it, following its outline), and lands where it was let go.
		const before = await browser.execute(() => {
			const r = document.querySelector('[data-fill-item]').getBoundingClientRect();
			return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
		});
		await browser
			.action('pointer')
			.move({ x: before.x, y: before.y })
			.down()
			.move({ x: before.x + 20, y: before.y + 10, duration: 100 })
			.move({ x: before.x + 40, y: before.y + 20, duration: 100 })
			.perform(true);
		await browser.waitUntil(async () => browser.execute(() => document.querySelector('[data-fill-lift-page]') !== null && document.querySelector('[data-fill-lifted]') !== null), {
			timeoutMsg: 'the date was not lifted off the page while dragged'
		});
		await browser.action('pointer').up().perform();
		await browser.waitUntil(async () => browser.execute(() => document.querySelector('[data-fill-lift-page]') === null), {
			timeout: 8000,
			timeoutMsg: 'the page still shows the date lifted after it was let go'
		});

		// Copied and pasted: a second one, turned too, a little lower and to the right. (Let go
		// and picked again, so the keys go to the pages, not the bar's button: a click on text
		// already picked would open it for typing.)
		await click(browser, await pagePoint(browser, 0, 300, 250));
		await browser.waitUntil(async () => !(await (await browser.$('[data-fill-item]')).getAttribute('class')).includes('fill-item-picked'), {
			timeoutMsg: 'a click beside the date did not let it go'
		});
		const centre = await browser.execute(() => {
			const r = document.querySelector('[data-fill-item]').getBoundingClientRect();
			return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
		});
		await click(browser, centre);
		await browser.keys(['Control', 'c']);
		await browser.keys(['Control', 'v']);
		await waitForKinds(browser, ['text', 'text'], 'Paste did not add the copy');
		const angles = await browser.execute(() => [...document.querySelectorAll('[data-fill-item]')].map((e) => e.dataset.fillAngle));
		assert.deepEqual(angles, ['90', '90']);
		await (await (await browser.$('[data-fill-sign-bar]')).$('button=Done')).click();
		await save(browser);
	} finally {
		await stop();
	}

	const saved = items(path);
	assert.equal(saved.length, 2);
	for (const item of saved) {
		assert.match(item.text ?? '', /^\d{4}-\d{2}-\d{2}$/, `the date is ISO: ${JSON.stringify(item)}`);
		assert.ok(Math.abs(item.angle - 90) < 0.01, `the item is turned: ${JSON.stringify(item)}`);
		assert.equal(item.font, 'Times', `the item is in Times: ${JSON.stringify(item)}`);
	}
	const [a, b] = saved.map((i) => i.rect).sort((p, q) => p[0] - q[0]);
	assert.ok(Math.abs(b[0] - a[0] - 12) < 0.5 && Math.abs(b[1] - a[1] - 12) < 0.5, `pasted 12 points lower and to the right: ${JSON.stringify(saved)}`);
});
