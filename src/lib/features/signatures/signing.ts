// What signing with a certificate shows and asks (section 6.17), without the interface: the
// certificates' names and problems, where a signature goes, and the form that makes a
// certificate.

import type { FormField, NewCertificateInput, SigningCertificate, SignPlace } from '#lib/ipc/index.ts';

import { longDate } from './signatures.ts';

export type Box = [number, number, number, number];

/** A signature's size where the page was clicked, not dragged on, in points. */
export const CLICK_SIZE: readonly [number, number] = [200, 60];
/** The smallest box a drag makes, in points; a shorter drag is a click. */
export const MIN_SIDE = 12;

/** The box a drag from (x0, y0) to (x1, y1) makes on a page `w` × `h`; after a click, one of
 * the usual size with its top left corner there, kept on the page. */
export function signatureBox(x0: number, y0: number, x1: number, y1: number, w: number, h: number): Box {
	const b: Box = [Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)];
	if (b[2] - b[0] >= MIN_SIDE && b[3] - b[1] >= MIN_SIDE) return [Math.max(0, b[0]), Math.max(0, b[1]), Math.min(w, b[2]), Math.min(h, b[3])];
	const width = Math.min(CLICK_SIZE[0], w);
	const height = Math.min(CLICK_SIZE[1], h);
	const x = Math.min(Math.max(0, x0), w - width);
	const y = Math.min(Math.max(0, y0), h - height);
	return [x, y, x + width, y + height];
}

/** Whether a field is a signature field to sign: empty, and open to change. */
export const signable = (f: FormField): boolean => f.kind === 'signature' && !f.signed && !f.readOnly;

/** Where the signature goes, said in the dialog. */
export function placeText(place: SignPlace, field: string | null): string {
	if (place.kind === 'invisible') return 'Invisible: nothing shows on the pages, and the signature is in the file.';
	if (place.kind === 'field' && field) return `In the signature field “${field}” on page ${place.page + 1}.`;
	return `On page ${place.page + 1}.`;
}

/** The certificates as the list names them: whose, and the file, or that Windows keeps it.
 * Two alike, as when one was renewed, are told apart by their last days. */
export function certificateLabels(list: readonly SigningCertificate[], locale?: string): string[] {
	const labels = list.map((c) => {
		if (c.source === 'file') return c.name ? `${c.name} (${c.fileName})` : (c.fileName ?? '');
		return `${c.name} (Windows, ${c.selfSigned ? 'self-signed' : `issued by ${c.issuer}`})`;
	});
	return labels.map((label, i) => {
		const until = list[i]!.validTo;
		return until !== null && labels.filter((l) => l === label).length > 1 ? `${label}, until ${longDate(until, locale)}` : label;
	});
}

/** Why a certificate can't sign, or what to know of it; null for nothing. */
export function certificateNote(c: SigningCertificate, now = Date.now()): { text: string; blocks: boolean } | null {
	if (!c.exists) return { text: 'The file is no longer where it was. Choose it again, or another one.', blocks: true };
	if (!c.valid && c.validTo !== null) {
		return c.validTo < now
			? { text: `This certificate expired on ${longDate(c.validTo)}, so it can’t sign.`, blocks: true }
			: { text: 'This certificate isn’t valid yet, so it can’t sign.', blocks: true };
	}
	const notes: string[] = [];
	if (c.source === 'system') notes.push('Windows keeps this certificate, and may ask for a PIN or for your permission to sign with it.');
	if (!c.forSigning) notes.push('This certificate isn’t meant for signing documents, and other apps may say so.');
	else if (c.selfSigned) notes.push('Nobody but its owner vouches for this certificate, so others see an unconfirmed signer until they trust it.');
	return notes.length ? { text: notes.join(' '), blocks: false } : null;
}

/** The address of a time server as Settings has it, which may lack its "http://"; null for
 * none, or what isn't one. */
function timeServerAddress(text: string): URL | null {
	const typed = text.trim();
	if (!typed) return null;
	const url = URL.parse(typed.includes('://') ? typed : `http://${typed}`);
	return url && /^https?:$/.test(url.protocol) && url.hostname && !url.username && !url.password ? url : null;
}

/** What is wrong with the address typed in Settings; null for nothing, or an empty field. */
export const timeServerProblem = (text: string): string | null =>
	!text.trim() || timeServerAddress(text) ? null : 'Enter a web address, such as http://time.example.com.';

/** The time server that confirms when a document is signed, by its host: the one the
 * certificate names, else the one in Settings; null for none. */
export const timeServerHost = (c: SigningCertificate | null, setting: string): string | null =>
	timeServerAddress(c?.timeServer ?? setting)?.host ?? null;

/** What the dialog says of it. */
export function timeServerText(c: SigningCertificate | null, setting: string): string {
	const host = timeServerHost(c, setting);
	if (host) return `${host} confirms the time, and is sent only a hash.`;
	// (A file's certificate isn't known until its password is typed.)
	return c && !c.name ? '' : 'No time server confirms the time.';
}

/** What a certified document can allow after it (section 6.17), as Rust numbers it. */
export const ALLOWED_AFTER = [
	{ value: 1, label: 'No changes' },
	{ value: 2, label: 'Filling in forms and signing' },
	{ value: 3, label: 'Forms, signing and comments' }
] as const;

export interface CertificateDraft {
	name: string;
	organization: string;
	email: string;
	years: number;
	password: string;
	again: string;
}

export const YEARS = [1, 2, 3, 5, 10] as const;
/** The shortest password, as Rust asks for. */
export const MIN_PASSWORD = 8;

export const emptyCertificate = (): CertificateDraft => ({ name: '', organization: '', email: '', years: 5, password: '', again: '' });

/** What to say under the fields, once something is typed in them. */
export function certificateProblems(d: CertificateDraft): { email: string | null; password: string | null; again: string | null } {
	const email = d.email.trim();
	return {
		// (An address in a certificate is plain ASCII.)
		// eslint-disable-next-line no-control-regex
		email: email && !/^[\x21-\x7e]+@[\x21-\x7e]+$/.test(email) ? 'This isn’t an email address a certificate can hold.' : null,
		password: d.password && [...d.password].length < MIN_PASSWORD ? `Use at least ${MIN_PASSWORD} characters.` : null,
		again: d.again && d.again !== d.password ? 'The passwords are not the same.' : null
	};
}

/** The certificate to make, or null while something is missing or wrong. */
export function certificateInput(d: CertificateDraft): NewCertificateInput | null {
	const wrong = certificateProblems(d);
	if (!d.name.trim() || !d.password || d.again !== d.password || wrong.email || wrong.password) return null;
	return { name: d.name.trim(), organization: d.organization.trim(), email: d.email.trim(), years: d.years, password: d.password };
}
