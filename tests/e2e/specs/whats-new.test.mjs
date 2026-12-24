// What's new (AGENTS.md section 6.6). The first start after an update says so: beside the
// app's name on the start screen, or in a notification when documents open; both lead to
// the changelog. The next start doesn't; Help > What's new opens it at any time.
// LECTRIX_STATE_FILE gives these runs a state file of their own, recording an older
// version as the last one that started.

import assert from 'node:assert/strict';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, ROOT, launch, waitForDocument } from '../lib/app.mjs';
import { sample } from '../lib/pdfcli.mjs';

const STATE = join(OUT, 'whats-new-state.json');
const { version } = JSON.parse(readFileSync(join(ROOT, 'package.json'), 'utf8'));

/** The sections of the newest version in the changelog, which is the one shown open. */
const newest = readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8').split(/^## /m)[1];
const SECTIONS = [...newest.matchAll(/^### (.+?)\r?$/gm)].map((m) => m[1]);

/** The running version's headline: the paragraph under its heading. */
const running = readFileSync(join(ROOT, 'CHANGELOG.md'), 'utf8').split(`\n## ${version}`)[1];
const HEADLINE = running.split(/\r?\n/).slice(1).find((l) => l.trim());

/** A state file left by an older version. */
function updatedState() {
	rmSync(STATE, { force: true });
	writeFileSync(STATE, JSON.stringify({ last_version: '0.9.0' }));
	return { LECTRIX_STATE_FILE: STATE };
}

/** The version headings and section headings the dialog shows. */
function dialogHeadings(browser) {
	return browser.execute(() => ({
		versions: [...document.querySelectorAll('[role=dialog] h3')].map((h) => h.textContent?.trim()),
		sections: [...document.querySelectorAll('[role=dialog] h4')].map((h) => h.textContent?.trim()),
		items: document.querySelectorAll('[role=dialog] li').length,
		open: [...document.querySelectorAll('[role=dialog] h3 button')].map((b) => b.getAttribute('aria-expanded') === 'true'),
		headlines: document.querySelectorAll('[role=dialog] .whats-new-intro').length,
		focused: document.activeElement?.getAttribute('aria-label')
	}));
}

async function waitForChanges(browser, what) {
	await browser.waitUntil(async () => (await dialogHeadings(browser)).items > 0, { timeoutMsg: `${what} shows no changes` });
	return dialogHeadings(browser);
}

test('on the start screen, the update is told beside the name, once', async () => {
	const env = updatedState();
	let run = await launch([], { env });
	try {
		const { browser } = run;
		const block = await browser.$(`//*[@role="status"][contains(., "What’s new in ${version}")]`);
		await block.waitForDisplayed({ timeout: 15000, timeoutMsg: 'no note beside the name after the update' });
		await browser.saveScreenshot(join(OUT, 'whats-new-start-screen.png'));
		const beside = await browser.execute(() => {
			const name = document.querySelector('h1')?.getBoundingClientRect();
			const tools = document.querySelectorAll('.start-tool');
			const second = tools[1]?.getBoundingClientRect();
			const third = tools[2]?.getBoundingClientRect();
			const note = document.querySelector('.start-update')?.getBoundingClientRect();
			return name && second && third && note
				? {
						right: note.left > name.right,
						level: note.top < name.bottom && note.bottom > name.top,
						left: Math.round(note.left - second.left),
						end: Math.round(note.right - third.right)
					}
				: null;
		});
		assert.deepEqual(beside, { right: true, level: true, left: 0, end: 0 }, 'the note is over the second and third columns, as wide as both');
		const toolsTop = () => browser.execute(() => document.querySelector('.start-tool')?.getBoundingClientRect().top);
		const topWithNote = await toolsTop();
		assert.equal(await (await browser.$('//*[@role="status"][contains(., "was updated to")]')).isExisting(), false, 'no notification as well');
		assert.equal(await browser.execute(() => document.querySelector('.start-update-headline')?.textContent), HEADLINE, 'the note gives the headline');
		// All of it is the button, but the close button.
		const hits = await browser.execute(() => {
			const r = document.querySelector('.start-update').getBoundingClientRect();
			const at = (x, y) => document.elementFromPoint(x, y)?.closest('button')?.getAttribute('aria-label') ?? document.elementFromPoint(x, y)?.closest('button')?.className;
			return [at(r.left + 3, r.top + r.height / 2), at(r.left + r.width / 2, r.top + 3), at(r.right - 3, r.top + r.height / 2), at(r.right - 22, r.top + r.height / 2)];
		});
		assert.deepEqual(hits, ['start-update-open', 'start-update-open', 'start-update-open', 'Dismiss']);

		await (await block.$('.start-update-open')).click();
		const shown = await waitForChanges(browser, 'What’s new');
		await browser.saveScreenshot(join(OUT, 'whats-new.png'));
		assert.ok(shown.versions.includes(`Version ${version}`), `versions shown: ${shown.versions.join(', ')}`);
		assert.ok(SECTIONS.length > 0);
		assert.deepEqual(shown.sections, SECTIONS, 'the newest version shows its sections, in order');
		assert.equal(shown.focused, 'Changes by version', 'the list takes the focus, to scroll from the keyboard');

		// The newest version is open, the others closed to their number and headline.
		assert.ok(shown.versions.length > 1);
		assert.deepEqual(shown.open, shown.versions.map((_, i) => i === 0), 'only the newest version starts open');
		assert.equal(shown.headlines, shown.versions.length, 'every version shows its headline');
		// Anywhere on a version's header closes or opens it, the headline included.
		const headers = await browser.$$('.whats-new-release-header');
		await headers[0].click();
		await browser.waitUntil(async () => (await dialogHeadings(browser)).items === 0, {
			timeoutMsg: 'a click did not close the newest version'
		});
		await browser.saveScreenshot(join(OUT, 'whats-new-closed.png'));
		await headers[1].click();
		const opened = await waitForChanges(browser, 'An earlier version');
		assert.deepEqual(opened.open, shown.versions.map((_, i) => i === 1), 'the version clicked opens');
		// It fades out first.
		await browser.waitUntil(async () => !(await block.isExisting()), { timeout: 2000, timeoutMsg: 'following it put the note away' });
		assert.equal(await toolsTop(), topWithNote, 'the tools stay where they were without the note');
		assert.equal(JSON.parse(readFileSync(STATE, 'utf8')).last_version, version, 'the running version is recorded');
	} finally {
		await run.stop();
	}

	// The next start: nothing. Help > What's new still opens it.
	run = await launch([], { env });
	try {
		const { browser } = run;
		await (await browser.$('button*=Open')).waitForDisplayed({ timeout: 15000 });
		await browser.pause(1000);
		assert.equal(await (await browser.$('.start-update')).isExisting(), false);

		await (await browser.$('button=Help')).click();
		await (await browser.$('//*[@role="menuitem"][contains(., "What’s new")]')).click();
		await waitForChanges(browser, 'Help > What’s new');
		await browser.keys('Escape');
		await browser.waitUntil(async () => !(await (await browser.$('[role=dialog]')).isExisting()), {
			timeoutMsg: 'Esc did not close What’s new'
		});
	} finally {
		await run.stop();
	}
});

test('with a document open, a notification tells the update', async () => {
	const env = updatedState();
	const { browser, stop } = await launch([sample('whats-new.pdf', 2)], { env });
	try {
		await waitForDocument(browser);
		const notice = await browser.$(`//*[@role="status"][contains(., "Lectrix was updated to ${version}")]`);
		await notice.waitForDisplayed({ timeout: 15000, timeoutMsg: 'no notification after the update' });
		await browser.saveScreenshot(join(OUT, 'whats-new-notification.png'));
		// One row across the notification, its words in full, the headline under it, as wide,
		// and the link last.
		const row = await browser.execute(() => {
			const box = document.querySelector('.notice-news').getBoundingClientRect();
			const detail = document.querySelector('.notice-news-detail');
			const parts = [...document.querySelector('.notice-news').children].slice(0, 3).map((e) => e.getBoundingClientRect());
			const link = document.querySelector('.notice-news .notice-link').getBoundingClientRect();
			const text = document.querySelector('.notice-news p');
			const under = detail.getBoundingClientRect();
			return {
				inOrder: parts.every((r, i) => i === 0 || r.left >= parts[i - 1].right),
				level: parts.every((r) => Math.abs(r.top + r.height / 2 - parts[0].top - parts[0].height / 2) < 1),
				ends: box.right - parts.at(-1).right < 18 && parts[0].left - box.left < 18,
				whole: text.scrollWidth <= text.clientWidth,
				under: under.top >= parts[2].bottom && under.left - box.left < 18 && box.right - under.right < 18,
				link: link.top >= under.bottom && Math.abs(link.left - under.left) < 1,
				headline: detail.textContent
			};
		});
		assert.deepEqual(row, { inOrder: true, level: true, ends: true, whole: true, under: true, link: true, headline: HEADLINE });
		await (await notice.$('button=See what’s new')).click();
		await waitForChanges(browser, 'What’s new');
		// (It takes a moment to go: it sinks out of its place.)
		await notice.waitForExist({ reverse: true, timeout: 2000, timeoutMsg: 'the button did not dismiss the notification' });
	} finally {
		await stop();
	}
});
