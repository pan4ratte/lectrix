// Checking a document's signatures (section 6.17): when it opens, after each save or reload,
// and when the certificates the user trusts change. Rust checks the file, on a thread of its
// own, so nothing waits for it.

import { checkSignatures, openSignedVersion, setCertificateTrusted, toAppError, type CertificateInfo } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocModel, DocTab } from '#lib/stores/doc.svelte.ts';

/** Bumps when the certificates the user trusts change, in any window. */
export const trust = $state({ version: 0 });

/** Checks `doc`'s signatures unless they are checked, or being checked, as the file and the
 * trusted certificates are now. */
export async function checkDocument(doc: DocModel) {
	const key = `${doc.fileVersion}:${trust.version}`;
	if (doc.signaturesKey === key) return;
	doc.signaturesKey = key;
	doc.signaturesFailed = false;
	try {
		const found = await checkSignatures(doc.id);
		if (doc.signaturesKey === key) doc.signatures = found;
	} catch {
		// (Rust logged why. A document closed meanwhile has nobody to tell.)
		if (doc.signaturesKey !== key) return;
		doc.signatures = null;
		doc.signaturesFailed = true;
	}
}

export function checkAgain(doc: DocModel) {
	doc.signaturesKey = null;
	void checkDocument(doc);
}

/** Opens the version a signature is over in a tab of its own, for reading only. */
export async function viewSignedVersion(tab: DocTab, end: number) {
	try {
		app.handleOpenResults([await openSignedVersion(tab.id, end)]);
	} catch (e) {
		app.showError(toAppError(e));
	}
}

/** Trusts a certificate, or stops trusting it. Returns the user's list, null if it failed. */
export async function trustCertificate(fingerprint: string, trusted: boolean): Promise<CertificateInfo[] | null> {
	try {
		return await setCertificateTrusted(fingerprint, trusted);
	} catch (e) {
		app.showError(toAppError(e));
		return null;
	}
}
