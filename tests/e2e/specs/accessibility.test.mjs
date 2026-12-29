// Accessibility pass (AGENTS.md section 8): every control is reachable by
// keyboard, shows where focus is, and has an accessible name; a whole session works with
// the keyboard alone.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { focused, tabWalk, unnamedControls } from '../lib/a11y.mjs';
import { launch, organizePages, statusText, waitForDocument } from '../lib/app.mjs';
import { cli, outlineLines, sample } from '../lib/pdfcli.mjs';

/** A 4-page sample with a sticky note on page 1. */
function notedSample(name) {
	const plain = sample(`${name}-plain.pdf`, 4);
	const path = plain.replace('-plain.pdf', '.pdf');
	cli('annot', 'note', plain, path, '--at', '100,100', '--text', 'A note');
	return path;
}

function describe(stop) {
	return `${stop.tag}[${stop.computedRole}] "${stop.name}" .${stop.cls}`;
}

/**
 * Every Tab stop is named and shows focus (the stop where focus leaves the page aside).
 * The page canvas has no focus ring by design (AGENTS.md section 8).
 */
function assertStops(stops, where, atLeast = 4) {
	const real = stops.filter((s) => s.tag !== 'none');
	assert.ok(real.length >= atLeast, `${where}: Tab reaches controls`);
	for (const s of real) {
		assert.ok(s.name, `${where}: unnamed Tab stop ${describe(s)}`);
		if (s.role === 'document') continue;
		assert.ok(s.visibleFocus, `${where}: focus not visible on ${describe(s)}`);
	}
	return real.map((s) => s.name);
}

async function assertAllNamed(browser, where) {
	assert.deepEqual(await unnamedControls(browser), [], `${where}: controls without an accessible name`);
}

/** Presses Tab until `match(stop)` or gives up after `max` presses. */
async function tabTo(browser, match, what, max = 60) {
	for (let i = 0; i < max; i++) {
		await browser.keys(['Tab']);
		const stop = await focused(browser);
		if (stop && match(stop)) return stop;
	}
	throw new Error(`Tab never reached ${what}`);
}

test('every Tab stop is named and shows focus, in every panel and dialog', async () => {
	let { browser, stop } = await launch([]);
	try {
		await browser.waitUntil(() => browser.execute(() => document.body.innerText.includes('Combine files')));
		const names = assertStops(await tabWalk(browser), 'start screen');
		for (const name of ['File', 'Open', 'Combine files', 'Organize pages', 'Close']) {
			assert.ok(names.includes(name), `start screen reaches ${name}`);
		}
		await assertAllNamed(browser, 'start screen');
	} finally {
		await stop();
	}

	({ browser, stop } = await launch([notedSample('a11y-stops')]));
	try {
		await waitForDocument(browser);
		const names = assertStops(await tabWalk(browser), 'document');
		for (const name of ['File', 'Pages', 'Page 1', 'Highlight', 'Text box', 'Go to page', 'Zoom in (Ctrl+=)']) {
			assert.ok(names.includes(name), `document view reaches ${name}`);
		}
		await assertAllNamed(browser, 'document');

		for (const panel of ['Bookmarks']) {
			await (await browser.$(`button[role="tab"][aria-label="${panel}"]`)).click();
			await browser.pause(200);
			assertStops(await tabWalk(browser, { max: 80 }), `${panel} panel`);
			await assertAllNamed(browser, `${panel} panel`);
		}

		// The grid of pages being organized, then the Page labels dialog over it.
		await organizePages(browser);
		await browser.pause(300);
		const organizing = assertStops(await tabWalk(browser, { max: 80 }), 'organize pages');
		for (const name of ['Done', 'Insert pages', 'Replace selected pages', 'Split document', 'Page labels', 'Larger pages']) {
			assert.ok(organizing.includes(name), `organizing pages reaches ${name}: ${JSON.stringify(organizing)}`);
		}
		await assertAllNamed(browser, 'organize pages');
		await (await browser.$('button[aria-label="Page labels"]')).click();
		await (await browser.$('[data-labels-dialog]')).waitForDisplayed();
		await browser.pause(300);
		const labelling = assertStops(await tabWalk(browser, { max: 40 }), 'page labels');
		for (const name of ['First page', 'Last page', 'Style', 'Prefix', 'Start with', 'Cancel', 'Apply']) {
			assert.ok(labelling.includes(name), `the Page labels dialog reaches ${name}: ${JSON.stringify(labelling)}`);
		}
		// (The focus stays inside the dialog: nothing of the grid's bar is reached.)
		assert.ok(!labelling.includes('Done'), 'Tab left the Page labels dialog');
		await assertAllNamed(browser, 'page labels');
		await (await browser.$('button=Cancel')).click();
		await (await browser.$('[data-labels-dialog]')).waitForExist({ reverse: true });
		await (await browser.$('button=Done')).click();
		await waitForDocument(browser);

		// The annotation pane on the right, and the edges that resize both panes.
		await (await browser.$('button[aria-label="Show right pane"]')).click();
		await browser.pause(300);
		const withPane = assertStops(await tabWalk(browser, { max: 100 }), 'annotation pane');
		for (const name of ['Hide right pane', 'Filter annotations', 'Resize left pane', 'Resize right pane']) {
			assert.ok(withPane.includes(name), `annotation pane reaches ${name}`);
		}
		await assertAllNamed(browser, 'annotation pane');

		// A selected annotation: its row has its controls (colour button, Delete) and its note.
		await (await browser.$('.annotation-row')).click();
		await browser.pause(300);
		const withRow = assertStops(await tabWalk(browser, { max: 100 }), 'selected annotation row');
		assert.ok(withRow.some((name) => name.startsWith('Colour: ')), 'the selected row reaches its colour button');
		assert.ok(withRow.includes('Delete'), 'the selected row reaches Delete');
		assert.ok(withRow.includes('Note'), 'the selected row reaches Note');
		await assertAllNamed(browser, 'selected annotation row');

		await browser.keys(['Control', 'f']);
		await browser.waitUntil(async () => (await focused(browser))?.name === 'Find in document', {
			timeoutMsg: 'Ctrl+F did not focus the search field'
		});
		assertStops(await tabWalk(browser, { max: 100 }), 'search');
		await browser.keys(['Escape']);
	} finally {
		await stop();
	}
});

test('menus, tabs and lists move with arrow keys; dialogs keep focus inside', async () => {
	const { browser, stop } = await launch([notedSample('a11y-arrows')]);
	try {
		await waitForDocument(browser);

		// Sidebar tabs: one Tab stop, arrows move between them.
		await (await browser.$('button[role="tab"][aria-label="Pages"]')).click();
		await browser.keys(['ArrowRight']);
		assert.equal((await focused(browser)).name, 'Bookmarks');
		await browser.keys(['ArrowLeft']);
		assert.equal((await focused(browser)).name, 'Pages');

		// Thumbnails: Down moves to the next page.
		const thumbs = await tabTo(browser, (s) => s.computedRole === 'option' && s.name.startsWith('Page'), 'the thumbnails');
		await browser.keys(['ArrowDown']);
		const next = await focused(browser);
		assert.notEqual(next.name, thumbs.name, 'Down moves to another thumbnail');
		assert.ok(next.visibleFocus, 'the thumbnail shows focus');

		// Context menus open from the keyboard: a thumbnail's, then a bookmark's.
		const menuText = () => browser.execute(() => document.querySelector('[role="menu"]')?.textContent ?? null);
		await browser.keys(['Shift', 'F10']);
		await browser.waitUntil(async () => (await menuText())?.includes('Rotate'), {
			timeoutMsg: 'Shift+F10 did not open the thumbnail menu'
		});
		await browser.keys(['Escape']);
		await browser.keys(['Control', 'b']);
		await browser.waitUntil(async () => (await focused(browser))?.tag === 'textarea', { timeoutMsg: 'no rename field after Ctrl+B' });
		await browser.keys(['Enter']);
		await browser.waitUntil(async () => (await focused(browser))?.computedRole === 'tree');
		// (WebDriver has no code for the Menu key; contextmenu.test.ts covers it.)
		await browser.keys(['Shift', 'F10']);
		await browser.waitUntil(async () => (await menuText())?.includes('Properties'), {
			timeoutMsg: 'Shift+F10 did not open the bookmark menu'
		});
		await browser.keys(['Escape']);

		// The sidebar's edge, after its content: arrows resize it, Home goes to the narrowest.
		await tabTo(browser, (s) => s.name === 'Resize left pane', 'the sidebar edge');
		const sidebarWidth = () =>
			browser.execute(() => Number(document.querySelector('[role="separator"][aria-label="Resize left pane"]').getAttribute('aria-valuenow')));
		const before = await sidebarWidth();
		await browser.keys(['ArrowRight']);
		assert.equal(await sidebarWidth(), before + 16, 'Right widens the sidebar');
		await browser.keys(['Home']);
		assert.equal(await sidebarWidth(), 180, 'Home makes it narrowest');

		// Menu bar: Enter opens a menu, arrows move through items with visible focus.
		const file = await browser.$('button[role="menuitem"]');
		await file.click();
		await browser.keys(['ArrowDown']);
		const item = await focused(browser);
		assert.equal(item.computedRole, 'menuitem');
		assert.ok(item.visibleFocus, `focus is visible on menu item "${item.name}"`);
		await browser.keys(['ArrowRight']);
		assert.equal((await focused(browser)).computedRole, 'menuitem', 'Right opens the next menu');
		await browser.keys(['Escape']);

		// Settings: Tab stays inside the dialog; Escape closes it.
		await browser.keys(['Control', ',']);
		await browser.waitUntil(() => browser.execute(() => document.querySelector('[role="dialog"]') !== null));
		const stops = await tabWalk(browser, { max: 30 });
		assertStops(stops, 'Settings');
		const outside = await browser.execute(() => !document.activeElement?.closest('[role="dialog"]'));
		assert.equal(outside, false, 'focus stayed in the Settings dialog');
		// The groups are vertical tabs: Down moves to the next one and shows its settings.
		await (await browser.$('button[role="tab"]*=General')).click();
		await browser.keys(['ArrowDown']);
		const group = await focused(browser);
		assert.equal(group.computedRole, 'tab');
		assert.equal(group.name, 'Appearance', 'Down moved to the next settings group');
		assert.ok(await (await browser.$('#setting-appearance')).isDisplayed(), 'the Appearance settings show');
		await browser.keys(['Escape']);
		await browser.waitUntil(() => browser.execute(() => document.querySelector('[role="dialog"]') === null), {
			timeoutMsg: 'Escape did not close Settings'
		});

		// Help > About: the version and its author, the license, and the button to the source
		// code (AGPL section 6). The author and the button aren't pressed here: they open the
		// browser.
		await (await browser.$('button[role="menuitem"]=Help')).click();
		await (await browser.$('[role="menuitem"]*=About')).click();
		// The version comes from Rust; the dialog may open before it does.
		await browser.waitUntil(
			() => browser.execute(() => document.querySelector('[role="dialog"]')?.textContent?.includes('Version') ?? false),
			{ timeoutMsg: 'About did not show the version' }
		);
		const about = await browser.execute(() => ({
			text: document.querySelector('[role="dialog"]')?.textContent ?? '',
			source: [...document.querySelectorAll('[role="dialog"] button')].find((b) => b.textContent.includes('GitHub'))?.dataset.tip ?? ''
		}));
		assert.match(about.text, /Version \d+\.\d+\.\d+\S* · by Mark Ingrem/);
		assert.match(about.text, /GNU Affero\s+General\s+Public License/);
		assert.match(about.source, /^https:\/\/github\.com\//);
		const aboutStops = assertStops(await tabWalk(browser, { max: 20 }), 'About', 3);
		assert.ok(
			['Mark Ingrem', 'Source code on GitHub', 'Close'].every((s) => aboutStops.includes(s)),
			`About reaches ${aboutStops.join(', ')}`
		);
		await browser.keys(['Escape']);
		await browser.waitUntil(() => browser.execute(() => document.querySelector('[role="dialog"]') === null), {
			timeoutMsg: 'Escape did not close About'
		});
	} finally {
		await stop();
	}
});

test('a keyboard-only session: go to a page, bookmark it, edit a note, save', async () => {
	const path = notedSample('a11y-keyboard');
	const { browser, stop } = await launch([path]);
	try {
		await waitForDocument(browser);

		await browser.keys(['Control', 'g']);
		assert.equal((await focused(browser)).name, 'Go to page');
		await browser.keys(['Control', 'a']);
		await browser.keys(['3', 'Enter']);
		await browser.waitUntil(async () => (await statusText(browser)).includes('3 of 4') || (await browser.execute(() => document.querySelector('#page-box')?.value)) === '3', {
			timeoutMsg: 'Ctrl+G and Enter did not go to page 3'
		});

		// Ctrl+B adds a bookmark here and opens it for renaming.
		await browser.keys(['Escape']);
		await browser.keys(['Control', 'b']);
		await browser.waitUntil(async () => (await focused(browser))?.tag === 'textarea', { timeoutMsg: 'no rename field after Ctrl+B' });
		await browser.keys(['Control', 'a']);
		await browser.keys([...'Chapter three', 'Enter']);

		// Open the annotation pane and reach its list, by Tab and Enter only.
		await tabTo(browser, (s) => s.name === 'Show right pane', 'the annotation pane button');
		await browser.keys(['Enter']);
		await tabTo(browser, (s) => s.computedRole === 'listbox' && s.name === 'Annotations', 'the annotation list');
		await browser.keys(['ArrowDown']);
		await browser.waitUntil(() => browser.execute(() => document.querySelector('.annotation-row[aria-selected="true"]') !== null), {
			timeoutMsg: 'Down did not select the note'
		});
		// The selected row's note text is the next stop.
		const note = await tabTo(browser, (s) => s.tag === 'textarea', 'the note text', 5);
		assert.equal(note.name, 'Note');
		await browser.keys(['Control', 'a']);
		await browser.keys([...'Edited by keyboard']);

		// Saving straight from the note field commits the text first.
		await browser.keys(['Control', 's']);
		await browser.waitUntil(async () => (await statusText(browser)).includes('All changes saved'), {
			timeout: 10_000,
			timeoutMsg: 'saving did not finish'
		});
	} finally {
		await stop();
	}

	assert.ok(
		outlineLines(path).some((l) => l.includes('Chapter three') && l.includes('page 3')),
		`bookmark on page 3: ${outlineLines(path).join(' | ')}`
	);
	assert.match(cli('annot', 'list', path), /Edited by keyboard/);
});
