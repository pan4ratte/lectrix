// The first start after an update (section 6.6). On the start screen, a block beside the
// app's name is a button to What's new; with documents open, a notification has one. Both
// give the version's headline, and stay until dismissed or followed.
import { getVersion } from '@tauri-apps/api/app';

import { APP_NAME, LOCALE } from '#lib/config.ts';
import { app } from '#lib/stores/app.svelte.ts';

import { headlineOf, loadChangelog } from './changelog.ts';

export function openWhatsNew() {
	app.whatsNewUpdate = null;
	app.whatsNewOpen = true;
}

/** Says Lectrix was updated to `version` ('' if unknown): beside the name on the start
 * screen, or in a notification. */
export async function showUpdated(version: string, where: 'start screen' | 'notification') {
	const headline = headlineOf(await loadChangelog(LOCALE).catch(() => []), version);
	if (where === 'start screen') {
		app.updatedTo = { version, headline };
		return;
	}
	app.notify(
		{
			kind: 'info',
			news: true,
			message: version ? `${APP_NAME} was updated to ${version}` : `${APP_NAME} was updated`,
			suggestion: headline || null,
			action: { label: 'See what’s new', run: openWhatsNew }
		},
		0
	);
}

export async function announceUpdate() {
	const version = await getVersion().catch(() => '');
	await showUpdated(version, app.tabs.length === 0 && !app.combine && !app.create ? 'start screen' : 'notification');
}
