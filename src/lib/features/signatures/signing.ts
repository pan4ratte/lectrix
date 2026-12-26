// What signing with a certificate shows and asks (section 6.17), without the interface: the
// certificate files' names and problems, where a signature goes, and the form that makes a
// certificate.

import type { FormField, NewCertificateInput, SignatureInfo, SigningFile, SignPlace } from '#lib/ipc/index.ts';

import { limitBeforeEdit, longDate } from './signatures.ts';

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

/** A certificate file as the list names it. */
export function fileLabel(file: SigningFile): string {
	return file.name ? `${file.name} (${file.fileName})` : file.fileName;
}

/** Why a certificate file can't sign, or what to know of it; null for nothing. */
export function fileNote(file: SigningFile, now = Date.now()): { text: string; blocks: boolean } | null {
	if (!file.exists) return { text: 'The file is no longer where it was. Choose it again, or another one.', blocks: true };
	if (!file.valid && file.validTo !== null) {
		return file.validTo < now
			? { text: `This certificate expired on ${longDate(file.validTo)}, so it can’t sign.`, blocks: true }
			: { text: 'This certificate isn’t valid yet, so it can’t sign.', blocks: true };
	}
	if (!file.forSigning) return { text: 'This certificate isn’t meant for signing documents, and other apps may say so.', blocks: false };
	if (file.selfSigned) return { text: 'You made this certificate yourself, so others see you as an unconfirmed signer until they trust it.', blocks: false };
	return null;
}

/** What a certification of the document says against the signature about to be made, to ask
 * about first; null if it is allowed. (After a signature that isn't one, signing always is.) */
export function limitBeforeSigning(list: readonly SignatureInfo[] | null, place: SignPlace): string | null {
	// What signing needs a certification to allow: signing in a field that was there or that
	// shows nothing, or adding one that shows.
	const needs = place.kind === 'box' ? 3 : 2;
	const forbids = list?.some((s) => s.kind === 'certification' && s.document !== 'invalid' && (s.permission ?? 3) < needs);
	return forbids ? limitBeforeEdit(list) : null;
}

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
