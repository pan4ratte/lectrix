// Checking a document's signatures (section 6.17): when it opens, after each save or reload,
// and when the certificates the user trusts, or whether issuers may be asked, change. Rust
// checks the file, on a thread of its own, so nothing waits for it. What can be told offline
// shows at once; whether certificates were withdrawn, once their issuers answered.

import { checkSignatures, openSignedVersion, setCertificateTrusted, toAppError, type CertificateInfo } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocModel, DocTab } from '#lib/stores/doc.svelte.ts';

/** Bumps when the certificates the user trusts change, in any window. */
export const trust = $state({ version: 0 });

/** What a check of `doc` holds for: its file, the trusted certificates and the setting. */
export const checkKey = (doc: DocModel) => `${doc.fileVersion}:${trust.version}:${app.settings?.checkCertificatesOnline ?? true}`;

/** Checks `doc`'s signatures unless they are checked, or being checked, as things are now. */
export async function checkDocument(doc: DocModel) {
	const key = checkKey(doc);
	if (doc.signaturesKey === key) return;
	doc.signaturesKey = key;
	doc.signaturesFailed = false;
	try {
		const found = await checkSignatures(doc.id, false);
		if (doc.signaturesKey !== key) return;
		doc.signatures = found;
		if (!found.some((s) => s.pending)) return;
		const asked = await checkSignatures(doc.id, true);
		if (doc.signaturesKey === key) doc.signatures = asked;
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

/** Asks the issuers that didn't answer once more. */
export async function askAgain(doc: DocModel) {
	const key = doc.signaturesKey;
	const before = doc.signatures;
	if (!before) return;
	doc.signatures = before.map((s) => (s.lookup === 'noAnswer' ? { ...s, lookup: null, pending: true } : s));
	const asked = await checkSignatures(doc.id, true).catch(() => before);
	if (doc.signaturesKey === key) doc.signatures = asked;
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
