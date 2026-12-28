// The Debug menu's rehearsals (development builds, or LECTRIX_DEBUG=1): each shows a
// notification, notice or prompt as users see it, worded as the app words it, and changes
// nothing in Rust or on disk. An update rehearsal brings what CHANGELOG.md lists under
// Unreleased, so the next release's notes can be read as users will read them.
import { getVersion } from '@tauri-apps/api/app';

import { notifyLookupShortened } from '#lib/features/annotations/actions.ts';
import { showUpdated } from '#lib/features/changelog/announce.ts';
import { changelogMarkdown, hasChanges, parseChangelog } from '#lib/features/changelog/changelog.ts';
import { areaCopiedMessage, areaSavedMessage, copiedMessage, doneMessage, SHOW_IN_FOLDER } from '#lib/features/export/export.ts';
import { notifyFillSignRefused } from '#lib/features/fillsign/actions.ts';
import { askTimeServer, notifySigningRefused } from '#lib/features/signatures/sign.ts';
import { hintFullScreen } from '#lib/features/fullscreen/actions.ts';
import {
	notifyFieldsFound,
	notifyFillRefused,
	notifyFormChangeRefused,
	notifyNoFieldsFound,
	notifyNoFieldsToPaste,
	notifyXfaRemoved
} from '#lib/features/forms/actions.ts';
import {
	exportedMessage,
	flattenQuestion,
	flattenedMessage,
	importedMessage,
	nothingToFlattenMessage
} from '#lib/features/forms/formdata.ts';
import { notifyScriptRefused, scriptQuestions } from '#lib/features/forms/scripts.svelte.ts';
import { notifyDeleted } from '#lib/features/organize/notify.ts';
import { checkKey } from '#lib/features/signatures/check.svelte.ts';
import { replacedMessage, splitMessage } from '#lib/features/organize/pages.ts';
import { recoveryQuestion } from '#lib/features/recovery/recovery.ts';
import { notifyUpToDate, update } from '#lib/features/update/update.svelte.ts';
import type { PdfaLevel, RecoveredDocument, UpdateInfo, XfaForm } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { BannerKind } from '#lib/stores/doc.svelte.ts';

/** How long a rehearsed "Checking for updates…" lasts before the update shows. */
const CHECKING_MS = 1500;

function runningVersion(): Promise<string> {
	return getVersion().catch(() => '1.0.0');
}

/** The minor version after `version`: 1.0.0 -> 1.1.0. */
export function nextVersion(version: string): string {
	const [major = 0, minor = 0] = version.split(/[.-]/).map(Number);
	return `${major}.${minor + 1}.0`;
}

/** The update a rehearsal offers: the next version, bringing what `changelog` lists under
 * Unreleased; when that is empty, its newest version, as if the one before it ran. */
export function rehearsedUpdate(changelog: string, running: string): UpdateInfo {
	const releases = parseChangelog(changelog);
	const unreleased = releases.find((r) => r.version === null);
	if (unreleased && hasChanges(unreleased)) {
		const version = nextVersion(running);
		return { version, currentVersion: running, notes: changelog.replace(/^## Unreleased *$/m, `## ${version}`) };
	}
	const [newest, previous] = releases.filter((r) => r.version !== null);
	return {
		version: newest?.version ?? nextVersion(running),
		currentVersion: previous?.version ?? running,
		notes: changelog
	};
}

export type UpdateRehearsal = 'checking' | 'available' | 'downloading' | 'ready' | 'installed';

/** Shows the update dialog at a stage; its buttons then carry on from there. */
export async function rehearseUpdate(stage: UpdateRehearsal) {
	const info = rehearsedUpdate(await changelogMarkdown(), await runningVersion());
	switch (stage) {
		case 'checking':
			update.simulate({ kind: 'checking' });
			setTimeout(() => {
				if (update.stage.kind === 'checking') update.simulate({ kind: 'available', info });
			}, CHECKING_MS);
			break;
		case 'available':
			update.simulate({ kind: 'available', info });
			break;
		case 'downloading':
			update.simulate({ kind: 'downloading', info, progress: null, stopping: false });
			break;
		case 'ready':
		case 'installed': {
			const installed = stage === 'installed';
			update.simulate({ kind: 'ready', info, installed, restarting: false }, installed);
			break;
		}
	}
}

export async function rehearseUpToDate() {
	notifyUpToDate(await runningVersion());
}

/** The errors Rust gives when GitHub can't be reached (update.rs). */
export function rehearseUpdateError(what: 'check' | 'download') {
	app.showError({
		message: what === 'check' ? 'Lectrix couldn’t check for updates.' : 'The update couldn’t be downloaded.',
		suggestion: 'Check your internet connection, then try again from Help > Check for updates.',
		code: 'general'
	});
}

export async function rehearseUpdated(where: 'start screen' | 'notification') {
	await showUpdated(await runningVersion(), where);
}

export function rehearseInfo() {
	app.notify({ kind: 'info', message: 'Lectrix is combining files.', suggestion: 'Stop it first, or wait for it to finish.' });
}

/** What full screen says the first time it starts. */
export function rehearseFullScreen() {
	hintFullScreen();
}

/** A save refused because another program holds the file (ipc.rs, TargetLocked). */
export function rehearseError(withAction: boolean) {
	const name = app.active?.name ?? 'report.pdf';
	app.showError(
		{
			message: `${name} is open in another program.`,
			suggestion: 'Close it there and try again, or save under another name.',
			code: 'fileLocked'
		},
		...(withAction
			? [
					{ label: 'Try again', run: () => rehearseError(true) },
					{ label: 'Save as…', run: () => rehearseInfoAbout('Save as would open now.') }
				]
			: [])
	);
}

/** Undo in a notification, which takes nothing back here. */
const UNDO = { label: 'Undo', run: () => rehearseInfoAbout('the change would be undone.') };

function rehearseInfoAbout(what: string) {
	app.notify({ kind: 'info', message: `Rehearsal: ${what}`, suggestion: 'Nothing was changed.' });
}

/** The banner of a document another program changed or removed (needs one open). */
export function rehearseBanner(kind: BannerKind) {
	if (app.active) app.active.banner = kind;
}

/** The notification once pages are exported as images (section 6.14): as files, or as one
 * TIFF file. Its button only says what it would show. */
export function rehearseExported(oneFile: boolean) {
	const name = app.active?.name ?? 'report.pdf';
	const done = oneFile
		? { pages: 12, files: 1, folder: 'Pictures', first: 'report.tif', token: 0 }
		: { pages: 12, files: 12, folder: 'Pictures', first: 'report-01.png', token: 0 };
	app.notify({
		...doneMessage(name, done, oneFile ? 'tiff' : 'png'),
		actions: [{ label: SHOW_IN_FOLDER, run: () => rehearseInfoAbout(`the system would show ${done.first} in its folder.`) }]
	});
}

/** The notification once a page is copied as an image (section 6.14): at the resolution
 * Settings gives, or lower for a large page. */
export function rehearseCopied(large: boolean) {
	app.notify(large ? copiedMessage('3', 212, 300) : copiedMessage('iv', 150, 150));
}

/** The notice after a lookup of selected text sent only its start. Its button changes no
 * setting here. */
export function rehearseLookupShortened() {
	notifyLookupShortened(() => rehearseInfoAbout('the notice would not show again.'));
}

/** The notification after a save that took the PDF/A claim out of a file. */
export function rehearsePdfaRemoved() {
	app.notifyPdfaRemoved(app.active?.name ?? 'report.pdf', { part: 1, conformance: 'B' });
}

/** The note for pictures and e-books dropped where only PDFs go (section 6.16): a picture,
 * an e-book, or several of both. Its button opens the Create view, without the files. */
export function rehearsePicturesDropped(names: string[]) {
	app.picturesDropped({ token: 0, names }, () => app.openCreate());
}

/** The notification after pages are deleted, with what went with them. Its button does
 * nothing here. */
export function rehearsePagesDeleted() {
	notifyDeleted({ pages: 3, links: 2, bookmarks: 1, fields: 0 }, UNDO, () => {});
}

/** The notification once pages are replaced (section 6.7). */
export function rehearsePagesReplaced() {
	app.notify({ kind: 'done', message: replacedMessage([3, 4], [0, 1], 'Chapter 2 revised.pdf', ['i', 'ii', 'iii', '1', '2']) });
}

/** The notification once a document is split (section 6.7): plainly, or with names that
 * were taken, links left out and pages larger than the size asked for. Its button only
 * says what it would show. */
export function rehearseSplit(withNotes: boolean) {
	const stem = (app.active?.name ?? 'report.pdf').replace(/\.pdf$/i, '');
	const outcome = {
		parts: 6,
		folder: 'Documents',
		first: `${stem} - part 1.pdf`,
		renamed: withNotes ? 2 : 0,
		dropped: withNotes ? 14 : 0,
		over: withNotes ? 1 : 0,
		token: 0
	};
	app.notify({
		kind: 'done',
		...splitMessage(outcome),
		actions: [{ label: SHOW_IN_FOLDER, run: () => rehearseInfoAbout(`the system would show ${outcome.first} in its folder.`) }]
	});
}

/** The notifications of forms (section 6.15): the XFA version taken out, filling or
 * changing fields refused by the document's permissions, fields found or none, characters
 * no font can write, form data imported (some of it refused) or none of it, a file that
 * isn't form data, form data exported, the flattened copy's question (its answer does
 * nothing here), the copy saved, and a document with nothing to flatten. Found fields'
 * Undo does nothing here. */
export function rehearseForms(
	what:
		| 'xfaRemoved'
		| 'refused'
		| 'changeRefused'
		| 'noFieldsToPaste'
		| 'found'
		| 'noneFound'
		| 'unwritable'
		| 'imported'
		| 'importedNone'
		| 'notFormData'
		| 'exportedData'
		| 'flattenQuestion'
		| 'flattened'
		| 'nothingToFlatten'
		| 'fillSignRefused'
		| 'signingRefused'
		| 'unwritableOnPage'
) {
	const name = app.active?.name ?? 'Application.pdf';
	if (what === 'imported')
		app.notify({
			...importedMessage('Application.xfdf', {
				filled: 18,
				unchanged: 2,
				unknown: ['Spouse name', 'Spouse birth date'],
				refused: ['Country']
			}),
			actions: [UNDO]
		});
	else if (what === 'importedNone')
		app.notify(importedMessage('Other form.fdf', { filled: 0, unchanged: 0, unknown: ['a', 'b'], refused: [] }));
	else if (what === 'notFormData')
		app.showError({
			message: 'This file isn’t form data (FDF or XFDF), or it is damaged.',
			suggestion: 'Pick a file that Acrobat or another app exported as form data (.fdf or .xfdf).',
			code: 'general'
		});
	else if (what === 'exportedData') app.notify(exportedMessage('Application.fdf', 20));
	else if (what === 'flattenQuestion') void app.ask(flattenQuestion(name, { fields: 20, annotations: 3 }));
	else if (what === 'flattened')
		app.notify(
			flattenedMessage({
				name: 'Application (flattened).pdf',
				opened: { kind: 'opened', id: 0 } as never,
				flattened: { fields: 20, annotations: 0 },
				pdfaRemoved: null
			})
		);
	else if (what === 'nothingToFlatten') app.notify(nothingToFlattenMessage(name));
	else if (what === 'xfaRemoved') notifyXfaRemoved(UNDO);
	else if (what === 'found') notifyFieldsFound(26, 2, UNDO);
	else if (what === 'noneFound') notifyNoFieldsFound();
	else if (what === 'refused') notifyFillRefused(app.active);
	else if (what === 'changeRefused') notifyFormChangeRefused(app.active);
	else if (what === 'noFieldsToPaste') notifyNoFieldsToPaste();
	else if (what === 'fillSignRefused') notifyFillSignRefused(app.active);
	else if (what === 'signingRefused') notifySigningRefused(app.active);
	else if (what === 'unwritableOnPage')
		app.showError({
			message: 'Lectrix can’t write these characters on the page: שלום',
			suggestion: 'Lectrix can’t write Arabic, Hebrew or Indic text yet. For other characters, install a font that has them and try again.',
			code: 'general'
		});
	else
		app.showError({
			message: 'Lectrix can’t write these characters into the form field: مرحبا',
			suggestion:
				'Form fields can’t hold Arabic, Hebrew or Indic text in Lectrix yet. For other characters, install a font that has them and try again.',
			code: 'general'
		});
}

/** What forms' scripts ask (section 6.15): a message, a question with a checkbox, a web
 * page to open, and a request Lectrix refuses. Nothing waits on the answers. */
export function rehearseScripts(what: 'alert' | 'question' | 'link' | 'refused') {
	const name = app.active?.name ?? 'Application.pdf';
	if (what === 'refused') {
		notifyScriptRefused(name, { kind: 'submit' });
	} else if (what === 'link') {
		scriptQuestions.add({
			kind: 'link',
			name,
			link: { token: 0, document: 0, url: 'https://www.example.com/forms/help?section=3', site: 'example.com' }
		});
	} else {
		const question = what === 'question';
		scriptQuestions.add({
			kind: 'alert',
			name,
			alert: {
				token: 0,
				document: 0,
				message: question
					? 'You haven’t filled in your date of birth. Send the form anyway?'
					: 'The value entered (150) must be greater than or equal to 0 and less than or equal to 100.',
				title: question ? 'Application form' : null,
				icon: question ? 'question' : 'error',
				buttons: question ? 'yesNoCancel' : 'ok',
				checkBox: question ? 'Don’t ask me again' : null,
				checked: false
			}
		});
	}
}

/** The documents shown as dynamic XFA forms by a rehearsal, with what they really are. */
const rehearsedXfa = new Map<number, XfaForm>();

/** The banner of a dynamic XFA form (needs a document open). */
export function rehearseXfa() {
	const tab = app.active;
	if (!tab) return;
	if (!rehearsedXfa.has(tab.id)) rehearsedXfa.set(tab.id, tab.xfa);
	tab.doc.xfa = 'dynamic';
	tab.doc.xfaBannerDismissed = false;
}

/** The documents shown for reading only by a rehearsal, with what they really claim. */
const rehearsedPdfa = new Map<number, { pdfa: PdfaLevel | null; editLimit: number | null }>();

/**
 * The banner of a file that claims PDF/A, opened for reading only (needs a document open):
 * the document can't be changed until Enable editing, as with a real one.
 */
export function rehearsePdfa() {
	const tab = app.active;
	if (!tab || tab.readOnly) return;
	const { pdfa, editLimit } = tab.fileFlags;
	if (!rehearsedPdfa.has(tab.id)) rehearsedPdfa.set(tab.id, { pdfa, editLimit });
	tab.fileFlags = { ...tab.fileFlags, pdfa: pdfa ?? { part: 1, conformance: 'B' } };
	tab.readOnly = true;
}

/** The banner of a document certified with no changes allowed (needs a document open), which
 * asks before it lets the document be edited. */
export function rehearseCertified() {
	const tab = app.active;
	if (!tab || tab.readOnly) return;
	const { pdfa, editLimit } = tab.fileFlags;
	if (!rehearsedPdfa.has(tab.id)) rehearsedPdfa.set(tab.id, { pdfa, editLimit });
	tab.fileFlags = { ...tab.fileFlags, editLimit: 1 };
	tab.readOnly = true;
}

/** The signatures of documents shown as signed by a rehearsal, and whether they really are. */
const rehearsedSigned = new Map<number, boolean>();

/** The banner and panel of a signed document (needs a document open), with a signature that
 * holds, one whose signer nobody confirms, or one that was broken; or one whose certificate's
 * issuer is being asked, doesn't answer, or withdrew it. */
export function rehearseSigned(tone: 'good' | 'caution' | 'bad' | 'asking' | 'noAnswer' | 'withdrawn') {
	const tab = app.active;
	if (!tab) return;
	const doc = tab.doc;
	if (!rehearsedSigned.has(doc.id)) rehearsedSigned.set(doc.id, doc.fileFlags.signed);
	const made = Date.now() - 3 * 86_400_000;
	doc.signatures = [
		{
			name: 'Signature1',
			kind: 'approval',
			page: 0,
			rect: null,
			certificate: {
				fingerprint: '3f'.repeat(32),
				name: 'Ada Example',
				organization: 'Example Ltd',
				email: 'ada@example.com',
				issuer: tone === 'caution' ? 'Ada Example' : 'Example CA',
				selfSigned: tone === 'caution',
				serial: '0a1b2c',
				validFrom: made - 100 * 86_400_000,
				validTo: made + 600 * 86_400_000,
				key: 'RSA 2048',
				trustedByUser: false
			},
			statedName: null,
			reason: 'I agree',
			location: 'Berlin',
			time: { at: made, server: tone === 'good' ? 'trusted' : null },
			document: tone === 'bad' ? 'changedAgainst' : 'unchanged',
			fault: null,
			identity: tone === 'caution' ? 'unknown' : tone === 'withdrawn' ? 'revoked' : 'trusted',
			lookup: tone === 'noAnswer' ? 'noAnswer' : tone === 'good' || tone === 'bad' ? 'good' : null,
			withdrawn: tone === 'withdrawn' ? made - 86_400_000 : null,
			pending: tone === 'asking',
			weak: false,
			permission: null,
			changes: tone === 'bad' ? [{ kind: 'pageContent', page: 0, field: null, count: 1, allowed: false }] : [],
			end: 0,
			later: false
		}
	];
	// Not checked again, as the file has nothing of this.
	doc.signaturesKey = checkKey(doc);
	doc.signatureBannerDismissed = false;
	doc.fileFlags = { ...doc.fileFlags, signed: true };
}

/** The question after a time server failed while a document was being signed. */
export async function rehearseTimeServer() {
	const choice = await askTimeServer('timestamp.example.com');
	rehearseInfoAbout(`you chose “${{ again: 'Try again', without: 'Sign without a time stamp' }[choice] ?? 'Cancel'}”.`);
}

/** The offer to restore unsaved changes a crash left behind, for one or several documents. */
export async function rehearseRecovery(count: 1 | 3) {
	const now = Date.now();
	const found: RecoveredDocument[] = [
		{ slot: 'a', name: 'Annual report.pdf', folder: 'C:\\Users\\you\\Documents', savedAt: now - 5 * 60_000, exists: true },
		{ slot: 'b', name: 'Thesis draft.pdf', folder: 'D:\\Studies', savedAt: now - 3 * 3_600_000, exists: true },
		{ slot: 'c', name: 'Scan 0042.pdf', folder: 'C:\\Users\\you\\Downloads', savedAt: now - 26 * 3_600_000, exists: false }
	].slice(0, count);
	const question = recoveryQuestion(found, now);
	const choice = await app.ask(question);
	const label = question.buttons.find((b) => b.id === choice)?.label.replace(/…$/, '') ?? choice;
	rehearseInfoAbout(`you chose “${label}”.`);
}

/** Takes every rehearsal (and any real notification) off the screen. */
export function clearRehearsals() {
	app.notifications.clear();
	app.updatedTo = null;
	update.endRehearsal();
	for (const tab of app.tabs) {
		tab.banner = null;
		const signed = rehearsedSigned.get(tab.id);
		if (signed !== undefined) {
			tab.doc.fileFlags = { ...tab.doc.fileFlags, signed };
			tab.doc.signatures = null;
			tab.doc.signaturesKey = null;
			tab.doc.fileVersion++;
		}
		const xfa = rehearsedXfa.get(tab.id);
		if (xfa !== undefined) tab.doc.xfa = xfa;
		if (!rehearsedPdfa.has(tab.id)) continue;
		tab.readOnly = false;
		tab.fileFlags = { ...tab.fileFlags, ...rehearsedPdfa.get(tab.id) };
	}
	rehearsedPdfa.clear();
	rehearsedXfa.clear();
	rehearsedSigned.clear();
}

/** The notifications of the Snapshot tool (section 6.14): its area copied (at a lower
 * resolution, `large`), or saved, with Open file location, which does nothing here but say so. */
export function rehearseArea(what: 'copied' | 'copiedLarge' | 'saved') {
	if (what !== 'saved') {
		app.notify(what === 'copiedLarge' ? areaCopiedMessage(212, 300) : areaCopiedMessage(150, 150));
		return;
	}
	const done = { pages: 1, files: 1, folder: 'Pictures', first: 'report-iv.png', token: 0 };
	app.notify({
		...areaSavedMessage(done),
		actions: [{ label: SHOW_IN_FOLDER, run: () => rehearseInfoAbout(`the system would show ${done.first} in its folder.`) }]
	});
}
