// What the interface says about digital signatures (section 6.17): whether the document is
// what was signed, and who signed it, kept apart as Rust keeps them. Only when both are good
// does a signature show as valid.

import type { SignatureChange, SignatureInfo } from '#lib/ipc/index.ts';

/** How a signature shows: `good` needs the document unchanged (or changed as allowed) and
 * the signer confirmed; `bad` is a signature that doesn't hold; `pending` one that is good
 * unless its issuer, still being asked, withdrew the certificate; the rest is `caution`. */
export type Tone = 'good' | 'pending' | 'caution' | 'bad';

export function toneOf(s: SignatureInfo): Tone {
	if (s.document === 'invalid' || s.document === 'changedAgainst' || s.identity === 'revoked') return 'bad';
	if (s.document === 'unchecked' || s.identity !== 'trusted' || s.weak) return 'caution';
	if (s.lookup === 'noAnswer' || s.lookup === 'tooLate') return 'caution';
	return s.pending ? 'pending' : 'good';
}

/** The tone of several: the worst of them. */
export function worstTone(list: readonly SignatureInfo[]): Tone {
	const tones = list.map(toneOf);
	return (['bad', 'caution', 'pending'] as const).find((t) => tones.includes(t)) ?? 'good';
}

const isStamp = (s: SignatureInfo) => s.kind === 'timestamp';

export function signerName(s: SignatureInfo): string {
	return s.certificate?.name || s.statedName || (isStamp(s) ? 'Unknown time server' : 'Unknown signer');
}

/** What kind of signature it is, under the signer's name. */
export function kindText(s: SignatureInfo): string {
	if (s.kind === 'timestamp') return 'Time stamp';
	return s.kind === 'certification' ? 'Certified the document' : 'Signed the document';
}

/** Nothing but more signatures (and what is kept to check them) came after it. */
const onlySignedSince = (s: SignatureInfo) =>
	s.changes.every((c) => c.allowed && ['signed', 'signatureAdded', 'validationData', 'details'].includes(c.kind));

/** Whether the document is what was signed. */
export function documentText(s: SignatureInfo): string {
	switch (s.document) {
		case 'unchanged':
			return 'The document has not changed since.';
		case 'changedAsAllowed':
			return onlySignedSince(s)
				? 'The document has not changed since, except that it was signed again.'
				: 'The document has changed since, only in ways the signature allows.';
		case 'changedAgainst':
			return 'The document has changed since, in ways the signature doesn’t allow.';
		default:
			return faultText(s);
	}
}

function faultText(s: SignatureInfo): string {
	switch (s.fault) {
		case 'altered':
			return 'The signed part of the file was changed after it was signed.';
		case 'badSignature':
			return 'The signature doesn’t match the certificate it came with.';
		case 'badRange':
			return 'The signature doesn’t cover the document as a signature must. Forged signatures are made this way.';
		case 'noCertificate':
			return 'The signature came without the signer’s certificate, so it can’t be checked.';
		case 'unknownMethod':
			return 'The signature was made with a method Lectrix doesn’t know, so it can’t be checked.';
		case 'damaged':
			return 'The file is damaged and was rebuilt to open it, so its signatures can’t be checked.';
		default:
			return 'The signature is damaged and can’t be read.';
	}
}

/** Who signed, as far as anyone vouches for it; null when the signature itself doesn't hold. */
export function identityText(s: SignatureInfo): string | null {
	const who = isStamp(s) ? 'time server' : 'signer';
	switch (s.identity) {
		case null:
			return null;
		case 'trusted':
			return s.certificate?.trustedByUser
				? `You trust the ${who}’s certificate.`
				: `The ${who}’s identity is confirmed by an authority this computer trusts.`;
		case 'expired':
			return s.time?.server === 'trusted'
				? `The ${who}’s certificate was not valid when the document was signed.`
				: `The ${who}’s certificate has expired, and no trusted time server confirms that it was valid when the document was signed.`;
		case 'revoked':
			return s.withdrawn === null
				? `The ${who}’s certificate was withdrawn, or this computer distrusts it.`
				: `The ${who}’s certificate was withdrawn on ${longDate(s.withdrawn)}${stampedAfter(s) ? ', before the document was signed' : ', and no trusted time server confirms that the document was signed before that'}.`;
		case 'notForSigning':
			return isStamp(s) ? 'The certificate is not one of a time server.' : 'The signer’s certificate is not one for signing documents.';
		default:
			return s.certificate?.selfSigned
				? `The ${who} made the certificate themselves, so nobody else confirms who they are.`
				: `No authority this computer trusts confirms who the ${who} is.`;
	}
}

/** Whether a time that can be relied on says it was signed after the withdrawal. */
const stampedAfter = (s: SignatureInfo) => isStamp(s) || s.time?.server === 'trusted';

/** Whether the certificate of a confirmed signer was withdrawn, as its issuer says; null
 * where nobody is asked. */
export function lookupText(s: SignatureInfo): string | null {
	if (s.identity !== 'trusted') return null;
	if (s.withdrawn !== null) return `The certificate was withdrawn on ${longDate(s.withdrawn)}, after ${isStamp(s) ? 'the time stamp was made' : 'the document was signed'}.`;
	if (s.pending) return 'Asking the certificate’s issuer whether it was withdrawn…';
	switch (s.lookup) {
		case 'good':
			return 'The certificate has not been withdrawn, its issuer says.';
		case 'noAnswer':
			return 'Whether the certificate was withdrawn couldn’t be looked up: its issuer didn’t answer, or this computer is offline.';
		case 'tooLate':
			return 'The certificate has expired since, and its issuer no longer says whether it was withdrawn before.';
		case 'notOffered':
			return 'The certificate’s issuer offers no way to look up whether it was withdrawn.';
		case 'off':
			return 'Whether the certificate was withdrawn was not looked up, as Settings has it.';
		default:
			return null;
	}
}

/** The time it was signed, and by whose clock. */
export function timeText(s: SignatureInfo, locale?: string): string | null {
	if (!s.time) return null;
	const at = new Date(s.time.at).toLocaleString(locale, { dateStyle: 'long', timeStyle: 'short' });
	if (isStamp(s)) return at;
	if (s.time.server === null) return `${at}, by the clock of the signer’s computer`;
	return s.time.server === 'trusted' ? `${at}, confirmed by a time server` : `${at}, by a time server that isn’t trusted`;
}

/** What a certified document allows after it; null for other signatures. */
export function permissionText(s: SignatureInfo): string | null {
	if (s.kind !== 'certification') return null;
	switch (s.permission) {
		case 1:
			return 'No changes are allowed.';
		case 2:
			return 'Only filling in forms and signing are allowed.';
		default:
			return 'Only filling in forms, signing and commenting are allowed.';
	}
}

const several = (n: number, one: string, many: string) => (n === 1 ? one : `${n.toLocaleString()} ${many}`);

/** What a change saved after a signature was. `page` names the pages. */
export function changeText(c: SignatureChange, page: (index: number) => string): string {
	const on = c.page === null ? '' : ` on page ${page(c.page)}`;
	const field = c.field === null ? null : `“${c.field}”`;
	switch (c.kind) {
		case 'pages':
			return 'Pages were added, deleted or moved';
		case 'pageContent':
			return c.page === null ? 'What pages show was changed' : `What page ${page(c.page)} shows was changed`;
		case 'fieldAdded':
			return field ? `Form field ${field} added${on}` : `${several(c.count, 'Form field', 'form fields')} added${on}`;
		case 'fieldChanged':
			return field ? `Form field ${field} changed or removed${on}` : `${several(c.count, 'Form field', 'form fields')} changed or removed${on}`;
		case 'fieldFilled':
			return field ? `${field} filled in${on}` : `${several(c.count, 'Form field', 'form fields')} filled in${on}`;
		case 'signed':
			return field ? `Signed again, in ${field}${on}` : `Signed again${on}`;
		case 'signatureAdded':
			return `Signed again${on}, in a field added for it`;
		case 'annotationAdded':
			return `${several(c.count, 'Annotation', 'annotations')} added${on}`;
		case 'annotationChanged':
			return `${several(c.count, 'Annotation', 'annotations')} changed${on}`;
		case 'annotationRemoved':
			return `${several(c.count, 'Annotation', 'annotations')} deleted${on}`;
		case 'bookmarks':
			return 'Bookmarks changed';
		case 'pageLabels':
			return 'Page labels changed';
		case 'tags':
			return 'The structure for screen readers changed';
		case 'details':
			return 'The document’s title, author or dates changed';
		case 'validationData':
			return 'Data to check the signatures later was added';
		default:
			return c.page === null ? 'Something else in the document changed' : `Something else changed${on}`;
	}
}

/** "Ann", "Ann and Bo", "Ann, Bo and 2 others". */
export function names(list: readonly string[]): string {
	const unique = [...new Set(list)];
	if (unique.length <= 1) return unique[0] ?? '';
	if (unique.length <= 3) return `${unique.slice(0, -1).join(', ')} and ${unique.at(-1)}`;
	return `${unique.slice(0, 2).join(', ')} and ${unique.length - 2} others`;
}

/** The banner over a signed document: one or two sentences on all its signatures, `lead`
 * in stronger type and `text` after it. */
export function bannerText(list: readonly SignatureInfo[]): { lead: string; text: string } {
	const people = list.filter((s) => !isStamp(s));
	const shown = people.length > 0 ? people : list;
	const bad = shown.filter((s) => toneOf(s) === 'bad');
	const by = names(shown.map(signerName));
	if (bad.length > 0) {
		const whose = names(bad.map(signerName));
		if (bad.every((s) => s.document === 'changedAgainst'))
			return {
				lead: `This document was changed after ${whose} signed it,`,
				text: `in ways the ${bad.length === 1 ? 'signature doesn’t' : 'signatures don’t'} allow.`
			};
		if (bad.length > 1) return { lead: `The signatures of ${whose} are not valid.`, text: '' };
		return { lead: `The signature of ${whose} is not valid.`, text: whyNotValid(bad[0]!) };
	}
	const stampBad = list.find((s) => isStamp(s) && toneOf(s) === 'bad');
	if (stampBad) return { lead: 'This document’s time stamp is not valid.', text: whyNotValid(stampBad) };
	if (shown.some((s) => s.document === 'unchecked'))
		return shown.length === 1
			? { lead: `The signature of ${by} can’t be checked.`, text: documentText(shown[0]!) }
			: { lead: 'Some of this document’s signatures can’t be checked.', text: '' };

	const verb = people.length === 0 ? 'Time stamped' : people[0]!.kind === 'certification' && people.length === 1 ? 'Certified' : 'Signed';
	const unknown = shown.filter((s) => s.identity !== 'trusted');
	const doubt =
		unknown.length === 0 ? '' : shown.length === 1 ? 'whose identity isn’t confirmed.' : 'not all of whose identities are confirmed.';
	const changedSince = shown.some((s) => s.document === 'changedAsAllowed' && !onlySignedSince(s));
	const weak = shown.some((s) => s.weak) ? 'It was signed with an old method, which can be forged.' : '';
	const allows = shown.length === 1 ? 'signature allows' : 'signatures allow';
	const open = shown.some((s) => s.identity === 'trusted' && (s.lookup === 'noAnswer' || s.lookup === 'tooLate'));
	const lookup = open ? `but whether ${shown.length === 1 ? 'the' : 'a'} certificate was withdrawn couldn’t be looked up.` : '';
	// What isn't known goes on from the names, one of the two; both as sentences of their own
	// would bury it.
	const but = doubt || lookup;
	const document = changedSince
		? `The document has changed since, only in ways the ${allows}.`
		: lookup && !doubt
			? ''
			: 'The document has not changed since.';
	const also = doubt && lookup ? 'Whether a certificate was withdrawn couldn’t be looked up.' : '';
	const pending = shown.some((s) => s.pending) && !but ? 'Checking the certificate…' : '';
	return { lead: `${verb} by ${by}${but ? ',' : '.'}`, text: [but, document, weak, also, pending].filter(Boolean).join(' ') };
}

/** Why a signature doesn't hold: the document isn't what was signed, or the signer isn't who
 * they were. */
const whyNotValid = (s: SignatureInfo) => (s.identity === 'revoked' && s.document !== 'invalid' ? (identityText(s) ?? '') : documentText(s));

/** What the signers allow in a document about to be changed, for the question before it;
 * null without a certification. */
export function limitBeforeEdit(list: readonly SignatureInfo[] | null): string | null {
	const certified = list?.find((s) => s.kind === 'certification' && s.document !== 'invalid');
	const allows = certified && permissionText(certified);
	if (!allows) return null;
	const change = certified.permission === 1 ? 'any change' : 'any other change';
	const only = allows.replace(/^No changes are allowed\.$/, 'no changes').replace(/^Only (.*) are allowed\.$/, 'only $1');
	return `${signerName(certified)} certified this document and allows ${only}. After ${change}, Lectrix and other apps show the signature as broken.`;
}

/** A day, as a certificate's dates are written. */
export const longDate = (ms: number, locale?: string) => new Date(ms).toLocaleDateString(locale, { dateStyle: 'long' });

/** A certificate's fingerprint in groups of four, to compare by eye. */
export const grouped = (hex: string) => hex.toUpperCase().replace(/(.{4})(?=.)/g, '$1 ');
