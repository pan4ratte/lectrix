// The Debug menu (AGENTS.md section 9): hidden in release builds unless LECTRIX_DEBUG=1,
// it shows notifications and notices on demand. Here it rehearses a whole update, the
// notice's What's new included, which a test can't reach otherwise without a newer release.

import assert from 'node:assert/strict';
import { join } from 'node:path';
import { test } from 'node:test';

import { OUT, launch } from '../lib/app.mjs';

/** Picks Debug > `submenu` > `item`. */
async function debugMenu(browser, submenu, item) {
	await (await browser.$('button=Debug')).click();
	const trigger = await browser.$(`//*[@role="menuitem"][contains(., "${submenu}")]`);
	await trigger.click();
	await (await browser.$(`//*[@role="menuitem"][normalize-space(.)="${item}"]`)).click();
}

test('release builds show no Debug menu', async () => {
	const { browser, stop } = await launch();
	try {
		await (await browser.$('button=Help')).waitForClickable({ timeout: 15000 });
		assert.equal(await (await browser.$('button=Debug')).isExisting(), false);
	} finally {
		await stop();
	}
});

test('the Debug menu rehearses an update from notice to restart', async () => {
	const { browser, stop } = await launch([], { env: { LECTRIX_DEBUG: '1' } });
	try {
		await (await browser.$('button=Debug')).waitForClickable({ timeout: 15000 });
		await debugMenu(browser, 'Update', 'Update available');
		// The offer is a dialog, with the version and its headline.
		// (Looked up each time: it is a new element each time it comes.)
		const offered = async (timeoutMsg) => {
			const dialog = await browser.$('.update-dialog[data-state="open"]');
			await dialog.waitForDisplayed({ timeoutMsg });
			return dialog;
		};
		let offer = await offered('no offer of the update');
		assert.match(await (await offer.$('[role=heading]')).getText(), /^Lectrix \d+\.\d+\.\d+ is available$/);
		assert.ok((await (await offer.$('[data-update-headline]')).getText()).length > 20, 'the offer has no headline');
		assert.equal(await browser.execute(() => document.activeElement?.classList.contains('update-dialog')), true, 'a button has the focus');
		const mute = await offer.$('[data-update-mute]');
		assert.equal(await mute.isSelected(), false);
		await mute.click();
		assert.equal(await mute.isSelected(), true);
		await browser.saveScreenshot(join(OUT, 'debug-update-offer.png'));
		await mute.click();

		// What's new takes its place, and closed, gives it back.
		await (await offer.$('button=See what’s new')).click();
		await browser.waitUntil(async () => (await browser.$$('[role=dialog] li')).length > 0, {
			timeoutMsg: 'What’s new shows nothing before updating'
		});
		await browser.saveScreenshot(join(OUT, 'debug-whats-new-before-update.png'));
		assert.equal(await (await browser.$('.update-dialog[data-state="open"]')).isExisting(), false, 'two dialogs at once');
		await browser.keys('Escape');
		offer = await offered('the offer did not come back after What’s new');
		await (await offer.$('button=See what’s new')).click();
		await (await browser.$('//*[contains(@class, "whats-new")]//button[normalize-space(.)="Update"]')).click();

		const title = await browser.$('#update-title');
		await browser.waitUntil(async () => /^Downloading/.test(await title.getText()), { timeoutMsg: 'no download' });
		await browser.pause(1000);
		await browser.saveScreenshot(join(OUT, 'debug-update-downloading.png'));
		// Hidden, the download goes on, and the dialog comes back by itself when it is done.
		await (await browser.$('button=Hide')).click();
		await title.waitForExist({ reverse: true, timeout: 1000, timeoutMsg: 'Hide did not put the dialog away' });
		const stage = () => browser.execute(() => document.querySelector('#update-title')?.textContent?.trim() ?? '');
		await browser.waitUntil(async () => /ready to install$/i.test(await stage()), {
			timeout: 10000,
			timeoutMsg: 'the rehearsed download did not finish'
		});
		await browser.saveScreenshot(join(OUT, 'debug-update-ready.png'));
		await (await browser.$('button=Restart now')).click();
		const told = await browser.$('//*[@role="status"][contains(., "Rehearsal: Lectrix would restart now.")]');
		await told.waitForDisplayed({ timeoutMsg: 'Restart now did not say what it would do' });
		// (It fades out first.)
		await browser.waitUntil(async () => (await stage()) === '', { timeout: 2000, timeoutMsg: 'the dialog did not go away' });

		// Escape is Not now.
		await debugMenu(browser, 'Update', 'Update available');
		await offered('no second offer');
		await browser.keys('Escape');
		await browser.waitUntil(async () => !(await (await browser.$('.update-dialog')).isExisting()), {
			timeout: 2000,
			timeoutMsg: 'Esc did not close the offer'
		});

		// From one stage to the next, the dialog keeps the focus, not the first button of the
		// new stage: Enter must not restart Lectrix as the download ends.
		const focus = () =>
			browser.execute(() => {
				const el = document.activeElement;
				return el?.classList.contains('update-dialog') ? 'dialog' : (el?.textContent?.trim() ?? null);
			});
		await debugMenu(browser, 'Update', 'Update available');
		offer = await offered('no third offer');
		await (await offer.$('button=Update')).click();
		await browser.waitUntil(async () => /^Downloading/.test(await stage()), { timeoutMsg: 'no second download' });
		assert.equal(await focus(), 'dialog', 'a button has the focus as the download starts');
		// Only the download: what the offer said of the version is gone.
		assert.equal(await (await browser.$('[data-update-headline]')).isExisting(), false, 'the headline stays while downloading');
		assert.equal(await (await browser.$('button=See what’s new')).isExisting(), false, 'See what’s new stays while downloading');
		await browser.keys('Tab');
		assert.equal(await focus(), 'Hide');
		await browser.waitUntil(async () => /ready to install$/i.test(await stage()), { timeout: 10000, timeoutMsg: 'the second download did not finish' });
		assert.equal(await focus(), 'dialog', 'a button has the focus as the download ends');
		assert.equal(await stage(), 'Ready to install');
		await browser.keys('Escape');
		await browser.waitUntil(async () => (await stage()) === '', { timeout: 2000, timeoutMsg: 'Esc did not put the restart off' });

		await debugMenu(browser, 'After an update', 'On the start screen');
		await (await browser.$('.start-update')).waitForDisplayed({ timeoutMsg: 'no note beside the name' });
		await (await browser.$('button=Debug')).click();
		await (await browser.$('//*[@role="menuitem"][normalize-space(.)="Clear all"]')).click();
		await browser.waitUntil(async () => !(await (await browser.$('.start-update')).isExisting()), {
			timeoutMsg: 'Clear all left the note'
		});
		await browser.waitUntil(async () => (await browser.$$('[role=status]')).length === 0, {
			timeout: 2000,
			timeoutMsg: 'Clear all left notifications'
		});
	} finally {
		await stop();
	}
});
