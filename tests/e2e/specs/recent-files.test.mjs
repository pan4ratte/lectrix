// Recent files and the remembered view of each file (AGENTS.md section 6.1).
// E2E runs keep app state in memory (LECTRIX_EPHEMERAL), so this happens in one session:
// close a document, open it again from the start screen's recent files (as a grid).
// Also the start screen shown over open documents, from the title bar's icon and name, and
// recent files dragged onto the tools.

import assert from 'node:assert/strict';
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, launch, waitForDocument } from '../lib/app.mjs';
import { sample } from '../lib/pdfcli.mjs';

const pageBox = (browser) => browser.execute(() => document.querySelector('#page-box')?.value ?? null);
const zoomText = (browser) =>
	browser.execute(() => document.querySelector('[data-zoom-box]')?.value ?? null);

const startButton = (browser) => browser.$('button[aria-label="Lectrix: start screen"]');
const selectedTabs = (browser) =>
	browser.execute(() => [...document.querySelectorAll('[role=tablist][aria-label="Open documents"] [role=tab][aria-selected="true"]')].length);

/** A tool card's look: how far it is lifted (0 at rest, -3 px under the pointer), and
 * whether its border has the colour it takes under the pointer. */
const toolLook = (browser) =>
	browser.execute(() => {
		const probe = document.createElement('span');
		probe.style.color = 'var(--lectrix-card-hover-line)';
		document.body.append(probe);
		const hoverLine = getComputedStyle(probe).color;
		probe.remove();
		const style = getComputedStyle(document.querySelector('[data-tool="open"]'));
		return { lift: style.transform === 'none' ? 0 : new DOMMatrix(style.transform).m42, blue: style.borderTopColor === hoverLine };
	});

test('the title bar shows the start screen over open documents, which stay open', async () => {
	const first = sample('start-a.pdf', 8);
	const second = sample('start-b.pdf', 2);
	const { browser, stop } = await launch([first, second]);
	try {
		await waitForDocument(browser);
		await browser.keys(['Control', 'g']);
		await browser.keys(['Control', 'a']);
		await browser.keys(['2', 'Enter']);
		await browser.waitUntil(async () => (await pageBox(browser)) === '2', { timeoutMsg: 'did not go to page 2' });
		await browser.keys(['Escape']);

		// Another tab and back: the document is where it was.
		await browser.keys(['Control', 'Tab']);
		await browser.waitUntil(async () => (await browser.$('[role=tab][aria-selected="true"]').getText()).includes('start-a.pdf'), {
			timeoutMsg: 'Ctrl+Tab did not show the other document'
		});
		await browser.keys(['Control', 'Tab']);
		await browser.waitUntil(async () => (await browser.$('[role=tab][aria-selected="true"]').getText()).includes('start-b.pdf'));
		await waitForDocument(browser);
		await browser.waitUntil(async () => (await pageBox(browser)) === '2', { timeoutMsg: 'the document went back to its first page behind another tab' });

		// The icon and name: the start screen, with both tabs still there and neither shown.
		const start = await startButton(browser);
		assert.equal(await start.getAttribute('aria-pressed'), 'false');
		await start.click();
		await (await browser.$('h2=Recent files')).waitForDisplayed({ timeoutMsg: 'the title bar did not show the start screen' });
		assert.equal(await start.getAttribute('aria-pressed'), 'true');
		// On the start screen the button is plain, though the pointer is still on it.
		assert.equal(
			await browser.execute((el) => getComputedStyle(el).backgroundColor, start),
			'rgba(0, 0, 0, 0)',
			'the title bar button is filled while the start screen shows'
		);
		assert.equal((await browser.$$('[role=tablist][aria-label="Open documents"] [role=tab]')).length, 2, 'a tab closed');
		assert.equal(await selectedTabs(browser), 0, 'a tab is shown as on screen behind the start screen');
		assert.equal(await pageBox(browser), null, 'the document is still on screen');
		// The recent files show without the animation of a change of view.
		assert.equal(await browser.execute(() => document.querySelector('.recent-enter')), null, 'the recent files were animated as the start screen showed');

		// The tools lie flat at rest, and lift with a blue border under the pointer.
		const rest = await toolLook(browser);
		assert.deepEqual(rest, { lift: 0, blue: false }, 'a tool is lifted at rest');
		const tile = await (await browser.$('[data-tool="open"]')).getLocation();
		await browser.action('pointer').move({ x: Math.round(tile.x + 40), y: Math.round(tile.y + 30), origin: 'viewport' }).perform();
		await browser.waitUntil(async () => {
			const look = await toolLook(browser);
			return look.lift === -3 && look.blue;
		}, { timeoutMsg: `the tool under the pointer is ${JSON.stringify(await toolLook(browser))}` });
		await browser.action('pointer').move({ x: Math.round(tile.x + 40), y: Math.round(tile.y - 40), origin: 'viewport' }).perform();
		await browser.waitUntil(async () => {
			const look = await toolLook(browser);
			return look.lift === 0 && !look.blue;
		}, { timeoutMsg: 'the tool stayed lifted after the pointer left' });

		// The same click goes back to the document, where it was.
		await start.click();
		await waitForDocument(browser);
		await browser.waitUntil(async () => (await pageBox(browser)) === '2', { timeoutMsg: 'the document did not come back on page 2' });
		assert.equal(await start.getAttribute('aria-pressed'), 'false');
		assert.equal(await selectedTabs(browser), 1);

		// From the start screen, a tab goes to its document; Ctrl+Tab, to the one it was shown over.
		await start.click();
		await (await browser.$('h2=Recent files')).waitForDisplayed();
		await (await browser.$('.doc-tab*=start-a.pdf')).click();
		await waitForDocument(browser);
		await browser.waitUntil(async () => (await browser.$('[role=tab][aria-selected="true"]').getText()).includes('start-a.pdf'), {
			timeoutMsg: 'the tab clicked on the start screen did not show'
		});
		await start.click();
		await (await browser.$('h2=Recent files')).waitForDisplayed();
		await browser.keys(['Control', 'Tab']);
		await waitForDocument(browser);
		assert.match(await browser.$('[role=tab][aria-selected="true"]').getText(), /start-a\.pdf/, 'Ctrl+Tab did not go back to the document');

		// A tab closed from the start screen leaves the start screen; a recent file that is
		// open goes to its tab.
		await start.click();
		await (await browser.$('h2=Recent files')).waitForDisplayed();
		// A row opens its file wherever it is clicked, and its button reaches no further: the
		// tools above stay theirs (in WebKit, an overlay on the row covered the whole screen).
		const hits = await browser.execute(() => {
			const hit = (/** @type {Element | null} */ el) => {
				// In view first: with four rows of tools, the list starts below a short window's fold.
				el?.scrollIntoView({ block: 'center' });
				const box = el?.getBoundingClientRect();
				return box ? document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2) : null;
			};
			const row = document.querySelector('.recent-row');
			return {
				size: hit(row?.querySelector('.recent-file-size') ?? null) === row?.querySelector('.recent-open'),
				tool: hit(document.querySelector('[data-tool="open"]'))?.closest('[data-tool]')?.getAttribute('data-tool') ?? null
			};
		});
		assert.equal(hits.size, true, 'a click on a recent file’s size does not open it');
		assert.equal(hits.tool, 'open', 'something covers the Open tile');
		await (await browser.$('button[aria-label="Close start-b.pdf"]')).click();
		await browser.waitUntil(async () => (await browser.$$('[role=tablist][aria-label="Open documents"] [role=tab]')).length === 1, {
			timeoutMsg: 'the tab did not close'
		});
		assert.equal(await (await browser.$('h2=Recent files')).isDisplayed(), true, 'closing a tab left the start screen');
		await (await browser.$('button*=start-a.pdf')).click();
		await waitForDocument(browser);
		assert.equal((await browser.$$('[role=tablist][aria-label="Open documents"] [role=tab]')).length, 1, 'the open file opened again');
	} finally {
		await stop();
	}
});

test('a closed document reopens from the recent list where it was left', async () => {
	const first = sample('recent-a.pdf', 8);
	const second = sample('recent-b.pdf', 2);
	const { browser, stop } = await launch([first, second]);
	try {
		await waitForDocument(browser);
		// The second file is active; go back to the first, then to page 6 and zoom in twice.
		await browser.keys(['Control', 'Tab']);
		await browser.waitUntil(async () => (await browser.getTitle()).includes('recent-a') || (await pageBox(browser)) !== null);
		await browser.keys(['Control', 'g']);
		await browser.keys(['Control', 'a']);
		await browser.keys(['6', 'Enter']);
		await browser.waitUntil(async () => (await pageBox(browser)) === '6', { timeoutMsg: 'did not go to page 6' });
		await browser.keys(['Escape']);
		await browser.keys(['Control', '=']);
		await browser.keys(['Control', '=']);
		await browser.pause(300);
		const zoom = await zoomText(browser);
		// The second step, pressed while the first still glides, goes on from where that was
		// heading, and both land on presets.
		assert.match(zoom ?? '', /^(50|75|100|125|150|200|300|400)%$/, `zoom after two steps: ${zoom}`);

		// Close both (the view is remembered on closing), and reopen the first from the list.
		await browser.keys(['Control', 'w']);
		await browser.keys(['Control', 'w']);
		await (await browser.$('button*=recent-a.pdf')).waitForDisplayed({ timeoutMsg: 'recent-a.pdf is not in the recent list' });
		// A list: the name over when it was opened, the size and the folder; newest first.
		const rows = await browser.execute(() =>
			[...document.querySelectorAll('.recent-row')].map((row) => [
				row.querySelector('.recent-file-name')?.textContent?.trim() ?? '',
				row.querySelector('.recent-file-details > :first-child')?.textContent?.trim() ?? '',
				row.querySelector('.recent-file-size')?.textContent?.trim() ?? ''
			])
		);
		const order = rows.map((r) => r[0]);
		assert.ok(order[0] === 'recent-b.pdf' && order[1] === 'recent-a.pdf', `newest first: ${order.join(' | ')}`);
		assert.match(rows[1][1], /^Today, \d{1,2}:\d{2}/, `opened: ${rows[1][1]}`);
		assert.match(rows[1][2], /^[\d.,]+ (bytes|KB)$/, `size: ${rows[1][2]}`);

		// The grid: each file's first page, then its name, then when it was opened and its size.
		// Changing the view brings the files in animated (the table, shown first, was not), and
		// the mark of the view shown goes to the button picked.
		assert.equal(await browser.execute(() => document.querySelector('.recent-enter')), null, 'the recent files were animated at first');
		await (await browser.$('button[aria-label="Grid"]')).click();
		assert.equal(await browser.execute(() => document.querySelector('.recent-grid.recent-enter') !== null), true, 'the grid came in without its animation');
		await browser.waitUntil(
			() =>
				browser.execute(() => {
					const mark = document.querySelector('[aria-label="Show recent files as"] .tool-mark').getBoundingClientRect();
					const grid = document.querySelector('button[aria-label="Grid"]').getBoundingClientRect();
					return Math.abs(mark.left - grid.left) < 1 && Math.abs(mark.width - grid.width) < 1;
				}),
			{ timeoutMsg: 'the mark did not go to the Grid button' }
		);
		await browser.waitUntil(
			() =>
				browser.execute(() => {
					const pages = [...document.querySelectorAll('.recent-card img.recent-page')];
					return pages.length === 2 && pages.every((img) => img.complete && img.naturalWidth > 0);
				}),
			{ timeoutMsg: 'the first pages did not show in the grid' }
		);
		const cards = await browser.execute(() =>
			[...document.querySelectorAll('.recent-card')].map((card) => ({
				name: card.querySelector('.recent-name')?.textContent?.trim() ?? '',
				details: card.querySelector('.recent-details')?.textContent?.replace(/\s+/g, ' ').trim() ?? '',
				ratio: (() => {
					const img = card.querySelector('img.recent-page');
					return img ? img.naturalHeight / img.naturalWidth : 0;
				})()
			}))
		);
		assert.deepEqual(
			cards.map((c) => c.name),
			['recent-b.pdf', 'recent-a.pdf'],
			'the grid is newest first'
		);
		assert.match(cards[1].details, /^Today, \d{1,2}:\d{2}.* · [\d.,]+ (bytes|KB)$/, `details: ${cards[1].details}`);
		// The sample pages are US Letter, 612 x 792 pt.
		assert.ok(Math.abs(cards[1].ratio - 792 / 612) < 0.02, `the preview has the page's shape: ${cards[1].ratio}`);

		const card = await (await browser.$('.recent-card*=recent-a.pdf')).$('button.recent-open');
		await card.click();
		await waitForDocument(browser);
		await browser.waitUntil(async () => (await pageBox(browser)) === '6', {
			timeoutMsg: 'the document did not reopen on page 6'
		});
		assert.equal(await zoomText(browser), zoom, 'the zoom is remembered too');
	} finally {
		await stop();
	}
});

test('a recent file can be pinned to the top of the list, and its menu shows it in its folder', async () => {
	const first = sample('pin-a.pdf', 1);
	const second = sample('pin-b.pdf', 1);
	const shownLog = join(OUT, 'pin-folder.log');
	rmSync(shownLog, { force: true });
	const { browser, stop } = await launch([first, second], { env: { LECTRIX_FOLDER_LOG: shownLog } });
	try {
		await waitForDocument(browser);
		await browser.keys(['Control', 'w']);
		await browser.keys(['Control', 'w']);
		await (await browser.$('button*=pin-a.pdf')).waitForDisplayed({ timeoutMsg: 'pin-a.pdf is not in the recent list' });
		const names = () =>
			browser.execute(() => [...document.querySelectorAll('.recent-row .recent-file-name')].map((n) => n.textContent?.trim() ?? ''));
		/** Each row's star button: pinned or not, whether it shows, and the mark on its icon. */
		const stars = () =>
			browser.execute(() =>
				[...document.querySelectorAll('.recent-pin')].map((b) => ({
					pressed: b.getAttribute('aria-pressed'),
					opacity: getComputedStyle(b).opacity,
					mark: (() => {
						const mark = b.closest('.recent-row')?.querySelector('.recent-pin-mark');
						return mark ? getComputedStyle(mark).opacity : null;
					})()
				}))
			);
		assert.deepEqual(await names(), ['pin-b.pdf', 'pin-a.pdf']);

		// The star shows under the pointer; pressed, the file goes to the top and its icon keeps a star,
		// which gives way to the button under the pointer.
		const row = await browser.$('.recent-row*=pin-a.pdf');
		await row.moveTo();
		await (await browser.$('button[aria-label="Pin pin-a.pdf"]')).click();
		await browser.waitUntil(async () => (await names())[0] === 'pin-a.pdf', { timeoutMsg: 'the pinned file did not go to the top' });
		await (await browser.$('.recent-row*=pin-a.pdf')).moveTo();
		await browser.waitUntil(async () => (await stars())[0].opacity === '1' && (await stars())[0].mark === '0', {
			timeoutMsg: `under the pointer, the stars are ${JSON.stringify(await stars())}`
		});
		await (await browser.$('h2=Recent files')).moveTo();
		await browser.waitUntil(
			async () => {
				const [pinned, other] = await stars();
				return pinned.pressed === 'true' && pinned.opacity === '0' && pinned.mark === '1' && other.pressed === 'false' && other.opacity === '0' && other.mark === null;
			},
			{ timeoutMsg: `the stars are ${JSON.stringify(await stars())}` }
		);

		// The text runs under the buttons, which take clicks only while they show; the folder
		// button shows the file in its folder.
		const reach = () =>
			browser.execute(() => {
				const other = [...document.querySelectorAll('.recent-row')].find((r) => r.textContent.includes('pin-b.pdf'));
				const text = other.querySelector('.recent-file-text').getBoundingClientRect();
				const actions = other.querySelector('.recent-actions').getBoundingClientRect();
				return {
					full: Math.abs(text.right - actions.right) < 1,
					clicks: getComputedStyle(other.querySelector('.recent-remove')).pointerEvents,
					faded: getComputedStyle(other.querySelector('.recent-file-text')).maskImage !== 'none'
				};
			});
		assert.deepEqual(await reach(), { full: true, clicks: 'none', faded: false });
		await (await browser.$('.recent-row*=pin-b.pdf')).moveTo();
		await browser.waitUntil(async () => (await reach()).faded, { timeoutMsg: 'the text does not make way for the buttons' });
		assert.deepEqual(await reach(), { full: true, clicks: 'auto', faded: true });
		await browser.saveScreenshot(join(OUT, 'recent-list-hover.png'));
		await (await browser.$('button[aria-label="Open file location: pin-b.pdf"]')).click();
		await browser.waitUntil(() => existsSync(shownLog) && readFileSync(shownLog, 'utf8').trim() !== '', { timeoutMsg: 'the folder button showed nothing' });
		assert.equal(readFileSync(shownLog, 'utf8').trim().toLowerCase().replaceAll('\\', '/'), second.toLowerCase().replaceAll('\\', '/'));
		rmSync(shownLog, { force: true });

		// In the grid, the star is at the preview's top left, remove at its top right.
		await (await browser.$('button[aria-label="Grid"]')).click();
		await (await browser.$('.recent-card')).waitForDisplayed();
		const corners = await browser.execute(() => {
			const card = document.querySelector('.recent-card');
			const box = card.getBoundingClientRect();
			const pin = card.querySelector('.recent-pin').getBoundingClientRect();
			const remove = card.querySelector('.recent-remove').getBoundingClientRect();
			return { pin: [pin.left - box.left, pin.top - box.top], remove: [box.right - remove.right, remove.top - box.top] };
		});
		assert.ok(corners.pin.every((d) => d >= 0 && d <= 16), `the star is not at the top left: ${corners.pin}`);
		assert.ok(corners.remove.every((d) => d >= 0 && d <= 16), `remove is not at the top right: ${corners.remove}`);
		assert.equal(await browser.execute(() => document.querySelector('.recent-card .recent-name').textContent.trim()), 'pin-a.pdf');

		// A right-click offers what can be done with the file; Open file location shows it.
		await (await browser.$('.recent-card*=pin-b.pdf')).click({ button: 'right' });
		const menu = await browser.$('[role=menu]');
		await menu.waitForDisplayed({ timeoutMsg: 'no context menu on a recent file' });
		const items = await browser.execute(() => [...document.querySelectorAll('[role=menu] [role=menuitem]')].map((i) => i.textContent.trim()));
		assert.deepEqual(items, ['Open', 'Pin to the top of the list', 'Open file location', 'Remove from the list']);
		await (await browser.$('//*[@role="menuitem"][contains(., "Open file location")]')).click();
		await browser.waitUntil(() => existsSync(shownLog) && readFileSync(shownLog, 'utf8').trim() !== '', { timeoutMsg: 'nothing was shown in its folder' });
		const shown = readFileSync(shownLog, 'utf8').trim();
		assert.equal(shown.toLowerCase().replaceAll('\\', '/'), second.toLowerCase().replaceAll('\\', '/'), `shown: ${shown}`);

		// From the keyboard (Shift+F10 on a file), Unpin.
		await browser.execute(() => document.querySelector('.recent-card .recent-open').focus());
		await browser.keys(['Shift', 'F10']);
		await (await browser.$('[role=menu]')).waitForDisplayed({ timeoutMsg: 'Shift+F10 did not open the menu' });
		await (await browser.$('//*[@role="menuitem"][contains(., "Unpin")]')).click();
		await browser.waitUntil(
			() => browser.execute(() => [...document.querySelectorAll('.recent-pin')].every((b) => b.getAttribute('aria-pressed') === 'false')),
			{ timeoutMsg: 'Unpin left the file pinned' }
		);
		const order = await browser.execute(() => [...document.querySelectorAll('.recent-card .recent-name')].map((n) => n.textContent.trim()));
		assert.deepEqual(order, ['pin-b.pdf', 'pin-a.pdf'], 'unpinned, the file did not go back by when it was opened');
	} finally {
		await stop();
	}
});

/** One pointer for a whole drag, which takes several actions. */
const pointer = (browser) => browser.action('pointer', { id: 'drag' });
const letGo = (browser) => pointer(browser).up().perform();

/** The middle of a recent file's button, scrolled into view. */
const recentAt = (browser, name) =>
	browser.execute((wanted) => {
		const el = [...document.querySelectorAll('.recent-open')].find((e) => e.textContent.includes(wanted));
		el.scrollIntoView({ block: 'nearest' });
		const box = el.getBoundingClientRect();
		return { x: Math.round(box.left + box.width / 2), y: Math.round(box.top + box.height / 2) };
	}, name);

/** Where a tool's card is, and whether its middle is in sight. */
const toolAt = (browser, tool) =>
	browser.execute((id) => {
		const screen = document.querySelector('.start-screen').getBoundingClientRect();
		const box = document.querySelector(`[data-tool="${id}"]`).getBoundingClientRect();
		const y = Math.round(box.top + box.height / 2);
		return { x: Math.round(box.left + box.width / 2), y, shown: y > screen.top + 41 && y < screen.bottom - 41, top: Math.round(screen.top) };
	}, tool);

/** Presses on a recent file and drags it over a tool's card; the button stays down. With
 * the card out of sight, the file is held at the top edge until the start screen has
 * scrolled to it. */
async function dragRecent(browser, name, tool) {
	await (await browser.$(`.recent-open*=${name}`)).waitForExist({ timeoutMsg: `${name} is not in the recent list` });
	const from = await recentAt(browser, name);
	await pointer(browser)
		.move({ ...from, origin: 'viewport' })
		.down()
		.move({ x: from.x + 3, y: from.y - 12, origin: 'viewport', duration: 50 })
		.perform(true);
	await (await browser.$('.recent-drag-ghost')).waitForExist({ timeoutMsg: 'the file is not dragged' });
	let to = await toolAt(browser, tool);
	if (!to.shown) {
		await pointer(browser).move({ x: from.x, y: to.top + 4, origin: 'viewport', duration: 50 }).perform(true);
		await browser.waitUntil(async () => (await toolAt(browser, tool)).shown, { timeoutMsg: 'the start screen did not scroll to the tools' });
		to = await toolAt(browser, tool);
	}
	// Away from the edge the scrolling ends; the card is where it came to rest.
	await pointer(browser).move({ x: to.x, y: to.y, origin: 'viewport', duration: 50 }).perform(true);
	await browser.pause(50);
	to = await toolAt(browser, tool);
	await pointer(browser).move({ x: to.x, y: to.y, origin: 'viewport', duration: 20 }).perform(true);
	await browser.waitUntil(
		() => browser.execute((id) => document.querySelector('.start-tool-drop')?.getAttribute('data-tool') === id, tool),
		{ timeoutMsg: `${tool} does not show that the file can be dropped on it` }
	);
}

async function dropRecent(browser, name, tool) {
	await dragRecent(browser, name, tool);
	await letGo(browser);
}

/** Back to the start screen, from a document or a view. */
async function toStart(browser) {
	await (await startButton(browser)).click();
	await (await browser.$('h2=Recent files')).waitForExist({ timeoutMsg: 'the start screen did not show' });
}

const openTabs = async (browser) => (await browser.$$('.doc-tab')).length;

/** Two samples opened and closed again, so that they are in the recent list; a file dialog
 * shown by mistake is given up. */
async function withRecent(prefix) {
	const files = [sample(`${prefix}-a.pdf`, 3), sample(`${prefix}-b.pdf`, 2)];
	const app = await launch(files, { dialogs: [null, null] });
	await waitForDocument(app.browser);
	await app.browser.keys(['Control', 'w']);
	await app.browser.keys(['Control', 'w']);
	return app;
}

test('a recent file dropped on Protect, Compress or Unlock is the file they work on', async () => {
	const { browser, stop } = await withRecent('drop-dialog');
	try {
		// Given up with Esc, or let go of over the file itself, a drag does nothing: the
		// file does not open either.
		await dragRecent(browser, 'drop-dialog-a.pdf', 'open');
		const opacity = () =>
			browser.execute(() =>
				Object.fromEntries(
					[...document.querySelectorAll('.recent-row')].map((r) => [r.querySelector('.recent-file-name').textContent.trim(), getComputedStyle(r).opacity])
				)
			);
		await browser.waitUntil(async () => (await opacity())['drop-dialog-b.pdf'] === '0.5', { timeoutMsg: 'the other files did not fade' });
		assert.equal((await opacity())['drop-dialog-a.pdf'], '1', 'the file dragged faded');
		await browser.saveScreenshot(join(OUT, 'recent-drag.png'));
		const other = await recentAt(browser, 'drop-dialog-b.pdf');
		await pointer(browser).move({ ...other, origin: 'viewport', duration: 50 }).perform(true);
		await browser.pause(200);
		const over = await browser.execute(() => {
			const row = [...document.querySelectorAll('.recent-row')].find((r) => r.textContent.includes('drop-dialog-b.pdf'));
			return { hovered: row.matches(':hover'), background: getComputedStyle(row).backgroundColor, opacity: getComputedStyle(row).opacity };
		});
		assert.deepEqual(over, { hovered: false, background: 'rgba(0, 0, 0, 0)', opacity: '0.5' }, 'another file reacts to the drag over it');
		await browser.keys(['Escape']);
		await (await browser.$('.recent-drag-ghost')).waitForExist({ reverse: true, timeoutMsg: 'Esc did not end the drag' });
		await letGo(browser);
		const row = await recentAt(browser, 'drop-dialog-a.pdf');
		await pointer(browser)
			.move({ ...row, origin: 'viewport' })
			.down()
			.move({ x: row.x + 30, y: row.y, origin: 'viewport', duration: 50 })
			.up()
			.perform();
		await browser.pause(300);
		assert.equal(await openTabs(browser), 0, 'a file let go of where it was opened');

		for (const tool of ['protect', 'compress']) {
			await dropRecent(browser, 'drop-dialog-a.pdf', tool);
			const dialog = await browser.$(`[data-${tool}-dialog]`);
			await dialog.waitForDisplayed({ timeoutMsg: `${tool} did not open` });
			await browser.waitUntil(async () => (await dialog.getText()).includes('drop-dialog-a.pdf'), {
				timeoutMsg: `${tool} does not name the file dropped`
			});
			await browser.keys(['Escape']);
			await dialog.waitForExist({ reverse: true, timeoutMsg: `${tool} did not close` });
		}

		await dropRecent(browser, 'drop-dialog-b.pdf', 'unlock');
		await browser.waitUntil(
			() => browser.execute(() => [...document.querySelectorAll('[role="status"]')].some((n) => n.textContent.includes('drop-dialog-b.pdf'))),
			{ timeoutMsg: 'Unlock said nothing of the file dropped' }
		);

		// A plain click still opens a file.
		await (await browser.$('.recent-open*=drop-dialog-a.pdf')).click();
		await waitForDocument(browser);
	} finally {
		await stop();
	}
});

test('recent files dropped on Combine files and Compare go into their views, one after another', async () => {
	const { browser, stop } = await withRecent('drop-view');
	const cells = async () => (await browser.$$('.page-cell')).length;
	const pane = (side) => browser.execute((s) => document.querySelector(`[data-compare-pane="${s}"]`)?.textContent ?? '', side);
	try {
		await dropRecent(browser, 'drop-view-a.pdf', 'combine');
		await browser.waitUntil(async () => (await cells()) === 3, { timeoutMsg: 'the file is not in the Combine view' });
		// From the grid, as from the list.
		await toStart(browser);
		await (await browser.$('button[aria-label="Grid"]')).click();
		await dropRecent(browser, 'drop-view-b.pdf', 'combine');
		await browser.waitUntil(async () => (await cells()) === 5, { timeoutMsg: 'the second file was not added' });

		await toStart(browser);
		await dropRecent(browser, 'drop-view-a.pdf', 'compare');
		await browser.waitUntil(async () => (await pane('old')).includes('drop-view-a.pdf'), { timeoutMsg: 'the file is not the first document' });
		await toStart(browser);
		await dropRecent(browser, 'drop-view-b.pdf', 'compare');
		await browser.waitUntil(async () => (await pane('new')).includes('drop-view-b.pdf'), { timeoutMsg: 'the file is not the second document' });
		assert.ok((await pane('old')).includes('drop-view-a.pdf'), 'the first document was replaced');
	} finally {
		await stop();
	}
});

test('a recent file dropped on a tool that works in a tab opens there with the tool', async () => {
	const { browser, stop } = await withRecent('drop-tab');
	try {
		await dropRecent(browser, 'drop-tab-a.pdf', 'open');
		await waitForDocument(browser);
		for (const [tool, shown] of [
			['organize', '[data-organize-bar]'],
			['fillSign', '[data-fill-sign-bar]'],
			['prepare', '[data-prepare-bar]']
		]) {
			await toStart(browser);
			await dropRecent(browser, 'drop-tab-a.pdf', tool);
			await (await browser.$(shown)).waitForDisplayed({ timeoutMsg: `${tool} did not start` });
			assert.equal(await openTabs(browser), 1, `${tool} opened the file again`);
		}
	} finally {
		await stop();
	}
});

test('a protected recent file dropped on a tool starts it once its password is given', async () => {
	const locked = sample('drop-locked.pdf', 2, ['--password', 'user', '--owner-password', 'owner']);
	const { browser, stop } = await launch([locked]);
	const givePassword = async () => {
		const field = await browser.$('input[type="password"]');
		await field.waitForDisplayed({ timeoutMsg: 'no password was asked for' });
		// The owner's, which allows every change.
		await field.setValue('owner');
		await browser.keys(['Enter']);
	};
	try {
		await givePassword();
		await waitForDocument(browser);
		await browser.keys(['Control', 'w']);
		await dropRecent(browser, 'drop-locked.pdf', 'fillSign');
		await givePassword();
		await (await browser.$('[data-fill-sign-bar]')).waitForDisplayed({ timeoutMsg: 'Fill & Sign did not start after the password' });
	} finally {
		await stop();
	}
});
