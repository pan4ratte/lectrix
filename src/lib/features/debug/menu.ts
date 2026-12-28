// The Debug menu, after Help, in development builds or with LECTRIX_DEBUG=1: shows each
// notification, notice and prompt on demand (rehearse.ts), so they can be looked at and
// clicked through without an update, a crash or another program.

import { toAppError } from '#lib/ipc/index.ts';
import type { AppMenu, MenuEntry } from '#lib/menus.svelte.ts';
import { app } from '#lib/stores/app.svelte.ts';

import {
	clearRehearsals,
	rehearseArea,
	rehearseBanner,
	rehearseCertified,
	rehearseCopied,
	rehearseError,
	rehearseExported,
	rehearseForms,
	rehearseFullScreen,
	rehearseInfo,
	rehearseLookupShortened,
	rehearsePagesDeleted,
	rehearsePagesReplaced,
	rehearsePdfa,
	rehearsePdfaRemoved,
	rehearsePicturesDropped,
	rehearseRecovery,
	rehearseUpdate,
	rehearseUpdated,
	rehearseUpdateError,
	rehearseUpToDate,
	rehearseScripts,
	rehearseSigned,
	rehearseTimeServer,
	rehearseSplit,
	rehearseXfa
} from './rehearse.ts';

/** Runs a rehearsal, saying so when it fails rather than showing nothing. */
function run(rehearsal: () => Promise<unknown>) {
	return () => void rehearsal().catch((e: unknown) => app.showError(toAppError(e)));
}

function item(id: string, label: string, onSelect: () => void, enabled = true): MenuEntry {
	return { kind: 'item', id: `debug:${id}`, label, run: onSelect, enabled };
}

function submenu(label: string, items: MenuEntry[], enabled = true): MenuEntry {
	return { kind: 'submenu', label, items, enabled };
}

const separator: MenuEntry = { kind: 'separator' };

export function debugMenu(): AppMenu {
	const hasDoc = app.active !== null;
	/** The start screen is on screen: no document, and not the Combine or Create view. */
	const onStartScreen = app.active === null && !app.combineActive && !app.createActive;
	return {
		label: 'Debug',
		items: [
			submenu('Update', [
				item('update-checking', 'Checking for updates', run(() => rehearseUpdate('checking'))),
				item('update-available', 'Update available', run(() => rehearseUpdate('available'))),
				item('update-downloading', 'Downloading', run(() => rehearseUpdate('downloading'))),
				item('update-ready', 'Ready to install (Windows)', run(() => rehearseUpdate('ready'))),
				item('update-installed', 'Installed (macOS, Linux)', run(() => rehearseUpdate('installed'))),
				separator,
				item('up-to-date', 'Up to date', run(() => rehearseUpToDate())),
				item('check-failed', 'Check failed', () => rehearseUpdateError('check')),
				item('download-failed', 'Download failed', () => rehearseUpdateError('download'))
			]),
			submenu('After an update', [
				item('updated-start', 'On the start screen', run(() => rehearseUpdated('start screen')), onStartScreen),
				item('updated-notification', 'As a notification', run(() => rehearseUpdated('notification')))
			]),
			submenu('Notification', [
				item('info', 'Information', rehearseInfo),
				item('error', 'Error', () => rehearseError(false)),
				item('error-button', 'Error with a button', () => rehearseError(true)),
				item('pdfa-removed', 'PDF/A claim removed', rehearsePdfaRemoved),
				item('full-screen', 'Full screen started', rehearseFullScreen),
				item('pages-deleted', 'Pages deleted', rehearsePagesDeleted),
				item('pages-replaced', 'Pages replaced', rehearsePagesReplaced),
				item('split', 'Document split', () => rehearseSplit(false)),
				item('split-notes', 'Document split, with notes on names, links and large pages', () => rehearseSplit(true)),
				item('picture-dropped', 'Picture dropped where only PDFs go', () => rehearsePicturesDropped(['IMG_0412.jpg'])),
				item('ebook-dropped', 'E-book dropped where only PDFs go', () => rehearsePicturesDropped(['War and Peace.epub'])),
				item('files-dropped', 'Pictures and an e-book dropped where only PDFs go', () =>
					rehearsePicturesDropped(['IMG_0412.jpg', 'scan.tif', 'War and Peace.epub'])
				),
				item('exported', 'Pages exported as images', () => rehearseExported(false)),
				item('exported-tiff', 'Pages exported as one TIFF file', () => rehearseExported(true)),
				item('copied', 'Page copied as an image', () => rehearseCopied(false)),
				item('copied-large', 'Large page copied as an image', () => rehearseCopied(true)),
				item('area-copied', 'Snapshot copied', () => rehearseArea('copied')),
				item('area-copied-large', 'Large snapshot copied', () => rehearseArea('copiedLarge')),
				item('area-saved', 'Snapshot saved', () => rehearseArea('saved')),
				item('lookup-shortened', 'Text too long to look up whole', rehearseLookupShortened),
				item('xfa-removed', 'XFA version taken out of a form', () => rehearseForms('xfaRemoved')),
				item('fill-refused', 'Filling in not allowed', () => rehearseForms('refused')),
				item('form-change-refused', 'Changing a form not allowed', () => rehearseForms('changeRefused')),
				item('form-nothing-to-paste', 'No fields to paste', () => rehearseForms('noFieldsToPaste')),
				item('form-fields-found', 'Fields found', () => rehearseForms('found')),
				item('form-no-fields-found', 'No fields found', () => rehearseForms('noneFound')),
				item('unwritable', 'Characters a form field can’t take', () => rehearseForms('unwritable')),
				item('form-data-imported', 'Form data imported', () => rehearseForms('imported')),
				item('form-data-imported-none', 'Form data for another form', () => rehearseForms('importedNone')),
				item('form-data-not', 'File that isn’t form data', () => rehearseForms('notFormData')),
				item('form-data-exported', 'Form data exported', () => rehearseForms('exportedData')),
				item('flatten-question', 'Flattened copy: what to draw in', () => rehearseForms('flattenQuestion')),
				item('flattened', 'Flattened copy saved', () => rehearseForms('flattened')),
				item('nothing-to-flatten', 'Nothing to flatten', () => rehearseForms('nothingToFlatten')),
				item('fill-sign-refused', 'Fill & Sign not allowed', () => rehearseForms('fillSignRefused')),
				item('signing-refused', 'Signing not allowed', () => rehearseForms('signingRefused')),
				item('unwritable-on-page', 'Characters Fill & Sign can’t write', () => rehearseForms('unwritableOnPage')),
				item('script-refused', 'Form script asked for what Lectrix refuses', () => rehearseScripts('refused'))
			]),
			submenu('Form scripts', [
				item('script-alert', 'Message', () => rehearseScripts('alert')),
				item('script-question', 'Question with a checkbox', () => rehearseScripts('question')),
				item('script-link', 'Web page to open', () => rehearseScripts('link'))
			]),
			submenu(
				'File changed on disk',
				[
					item('changed', 'Changed', () => rehearseBanner('changedOnDisk')),
					item('changed-dirty', 'Changed, with unsaved changes', () => rehearseBanner('changedOnDiskDirty')),
					item('removed', 'Removed', () => rehearseBanner('deletedOnDisk'))
				],
				hasDoc
			),
			item('pdfa', 'PDF/A file, for reading only', rehearsePdfa, hasDoc),
			item('certified', 'Certified, no changes allowed', rehearseCertified, hasDoc),
			item('xfa', 'Dynamic XFA form', rehearseXfa, hasDoc),
			submenu(
				'Signed document',
				[
					item('signed-good', 'Valid signature', () => rehearseSigned('good')),
					item('signed-caution', 'Signer not confirmed', () => rehearseSigned('caution')),
					item('signed-bad', 'Changed against the signature', () => rehearseSigned('bad')),
					item('signed-asking', 'Asking the certificate’s issuer', () => rehearseSigned('asking')),
					item('signed-no-answer', 'Issuer doesn’t answer', () => rehearseSigned('noAnswer')),
					item('signed-withdrawn', 'Certificate withdrawn', () => rehearseSigned('withdrawn')),
					item('time-server', 'Time server fails', () => void rehearseTimeServer())
				],
				hasDoc
			),
			submenu('Crash recovery', [
				item('recovery-one', 'One document', run(() => rehearseRecovery(1))),
				item('recovery-several', 'Several documents', run(() => rehearseRecovery(3)))
			]),
			separator,
			item('clear', 'Clear all', clearRehearsals)
		]
	};
}
