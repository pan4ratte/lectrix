// Signing with a certificate (section 6.17): starting it, for the command, the start screen
// and an empty signature field, and leaving it.

import { tools } from '#lib/features/annotations/state.svelte.ts';
import { toldXfaRemoved } from '#lib/features/forms/actions.ts';
import { leavePrepare } from '#lib/features/forms/mode.ts';
import { fullscreen } from '#lib/features/fullscreen/fullscreen.svelte.ts';
import { leaveOrganize } from '#lib/features/organize/actions.ts';
import { checkSigning, signDocument, toAppError, type SignedSave, type SignPlace, type SignRequestInput } from '#lib/ipc/index.ts';
import { isTextInput } from '#lib/shortcuts.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { limitBeforeEdit } from './signatures.ts';

/** Says that the document's permissions don't allow signing it. */
export function notifySigningRefused() {
	app.notify({
		kind: 'info',
		message: 'This document’s security settings don’t allow signing it.',
		suggestion: 'Unlock it to remove its restrictions (File > Unlock…).'
	});
}

/** Whether the document can't be signed now, telling the user why not. */
function refuseSigning(tab: DocTab, field: boolean): boolean {
	if (app.refuseReadOnly(tab)) return true;
	if (tab.xfa === 'dynamic') {
		app.notify({
			kind: 'info',
			message: 'This form can’t be signed in Lectrix, which can’t show it.',
			suggestion: 'Open it in Adobe Acrobat Reader.'
		});
		return true;
	}
	if (tab.flags.canAnnotate || (field && tab.flags.canFillForms)) return false;
	notifySigningRefused();
	return true;
}

/** What is being typed on the page is written when it is left. */
function leaveFields() {
	const field = document.activeElement;
	if (field instanceof HTMLElement && isTextInput(field)) field.blur();
}

/** Shows the bar and lets the user say where the signature goes. */
export async function signWithCertificate(tab: DocTab) {
	if (tab.signing || refuseSigning(tab, true)) return;
	leaveFields();
	if (fullscreen.on) await fullscreen.leave().catch(() => {});
	if (tab.organize) leaveOrganize(tab);
	if (tab.prepare) leavePrepare(tab);
	tab.fillSign = null;
	tools.tool = 'select';
	tab.draft = null;
	tab.selection = null;
	tab.caret = null;
	tab.selectedAnnotation = null;
	tab.snapshot = null;
	tab.signing = true;
}

export function leaveSigning(tab: DocTab) {
	tab.signing = false;
	tab.viewer?.focus();
}

export function toggleSigning(tab: DocTab) {
	if (tab.signing) leaveSigning(tab);
	else void signWithCertificate(tab);
}

/** The start screen's Sign with certificate: asks for a file (or takes the recent file at
 * index `recent`) and starts signing it. */
export const signFile = (recent: number | null = null) => app.openFor(signWithCertificate, recent);

/** The place is chosen: asks for the certificate and the rest. `size` is the signature's
 * box, along and across its text, in points; null for an invisible one. */
export async function askToSign(tab: DocTab, place: SignPlace, size: [number, number] | null, field: string | null = null) {
	if (refuseSigning(tab, place.kind === 'field')) return;
	leaveFields();
	let anyway = false;
	try {
		await checkSigning(tab.id, place);
	} catch (e) {
		const error = toAppError(e);
		if (error.code !== 'signatureLimits') return app.showError(error);
		const choice = await app.ask({
			title: 'This document’s certification doesn’t allow this signature',
			message: 'Other apps, and Lectrix, will show the certification as broken.',
			detail: limitBeforeEdit(tab.doc.signatures) ?? undefined,
			buttons: [
				{ id: 'sign', label: 'Sign anyway', primary: true },
				{ id: 'cancel', label: 'Cancel' }
			],
			cancel: 'cancel'
		});
		if (choice !== 'sign') return;
		anyway = true;
	}
	app.signRequest = { tab, place, size, field, anyway };
}

/** Asks what to do after the time server `host` failed. */
export const askTimeServer = (host: string | null) =>
	app.ask({
		title: 'The time server didn’t answer as it should',
		message: `${host ?? 'The time server'} didn’t confirm when you signed, so the document isn’t signed yet.`,
		detail: 'Without a time stamp, the signature may no longer show as valid once your certificate expires.',
		buttons: [
			{ id: 'again', label: 'Try again', primary: true },
			{ id: 'without', label: 'Sign without a time stamp' },
			{ id: 'cancel', label: 'Cancel' }
		],
		cancel: 'cancel'
	});

/** Signs and saves, where the user picks; false if they didn't. If the time server fails,
 * they choose how to go on. Throws what else Rust says. */
export async function signAndSave(tab: DocTab, request: SignRequestInput, timeServer: string | null): Promise<boolean> {
	let signed: SignedSave | null;
	for (let attempt = request; ; ) {
		try {
			const now = attempt;
			signed = await app.saveSigned(tab, () => signDocument(tab.id, now));
			break;
		} catch (e) {
			if (toAppError(e).code !== 'timeServer') throw e;
			const choice = await askTimeServer(timeServer);
			if (choice === 'cancel') return false;
			attempt = { ...request, timeStamp: choice === 'again', again: true };
		}
	}
	if (!signed) return false;
	tab.signing = false;
	if (signed.xfaRemoved) toldXfaRemoved(tab);
	return true;
}
