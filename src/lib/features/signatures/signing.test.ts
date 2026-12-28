import { describe, expect, it } from 'vitest';

import type { FormField, SigningCertificate } from '#lib/ipc/index.ts';

import {
	certificateInput,
	certificateLabels,
	certificateNote,
	certificateProblems,
	emptyCertificate,
	placeText,
	signable,
	signatureBox,
	timeServerHost,
	timeServerProblem,
	timeServerText
} from './signing.ts';

const file = (extra: Partial<SigningCertificate> = {}): SigningCertificate => ({
	id: 'C:\\a\\ada.pfx',
	source: 'file',
	fileName: 'ada.pfx',
	exists: true,
	name: 'Ada',
	issuer: 'Example CA',
	validTo: 2000,
	valid: true,
	forSigning: true,
	selfSigned: false,
	timeServer: null,
	...extra
});

describe('where a signature goes', () => {
	it('takes the box dragged, whichever way, kept on the page', () => {
		expect(signatureBox(100, 90, 20, 30, 600, 800)).toEqual([20, 30, 100, 90]);
		expect(signatureBox(500, 700, 700, 900, 600, 800)).toEqual([500, 700, 600, 800]);
	});
	it('puts one of the usual size where the page was clicked', () => {
		expect(signatureBox(50, 60, 52, 61, 600, 800)).toEqual([50, 60, 250, 120]);
		expect(signatureBox(590, 790, 590, 790, 600, 800)).toEqual([400, 740, 600, 800]);
		expect(signatureBox(10, 10, 10, 10, 100, 40)).toEqual([0, 0, 100, 40]);
	});
	it('says it in words', () => {
		expect(placeText({ kind: 'invisible' }, null)).toMatch(/Invisible/);
		expect(placeText({ kind: 'field', page: 1, id: 3 }, 'Buyer')).toBe('In the signature field “Buyer” on page 2.');
		expect(placeText({ kind: 'box', page: 0, rect: [0, 0, 1, 1] }, null)).toBe('On page 1.');
	});
	it('signs in empty signature fields only', () => {
		const field = (extra: Partial<FormField>) => ({ kind: 'signature', signed: false, readOnly: false, ...extra }) as FormField;
		expect(signable(field({}))).toBe(true);
		expect(signable(field({ signed: true }))).toBe(false);
		expect(signable(field({ readOnly: true }))).toBe(false);
		expect(signable(field({ kind: 'text' }))).toBe(false);
	});
});

const kept = (extra: Partial<SigningCertificate> = {}) => file({ id: 'system:01', source: 'system', fileName: null, ...extra });

describe('the certificates to sign with', () => {
	it('are named by whose they are, once that is known', () => {
		expect(certificateLabels([file(), file({ name: null })])).toEqual(['Ada (ada.pfx)', 'ada.pfx']);
		expect(certificateLabels([kept(), kept({ selfSigned: true })])).toEqual([
			'Ada (Windows, issued by Example CA)',
			'Ada (Windows, self-signed)'
		]);
	});
	it('are told apart by their last days where they are named alike', () => {
		const day = 86_400_000;
		const renewed = certificateLabels([kept({ validTo: 400 * day }), kept({ validTo: 800 * day }), file()], 'en-US');
		expect(renewed).toEqual([
			'Ada (Windows, issued by Example CA), until February 5, 1971',
			'Ada (Windows, issued by Example CA), until March 11, 1972',
			'Ada (ada.pfx)'
		]);
	});
	it('say why they can’t sign', () => {
		expect(certificateNote(file(), 1000)).toBeNull();
		expect(certificateNote(file({ exists: false }), 1000)?.blocks).toBe(true);
		expect(certificateNote(file({ valid: false }), 3000)).toMatchObject({ blocks: true, text: expect.stringContaining('expired') });
		expect(certificateNote(file({ valid: false }), 1000)).toMatchObject({ blocks: true, text: expect.stringContaining('yet') });
		expect(certificateNote(file({ selfSigned: true }), 1000)?.blocks).toBe(false);
		expect(certificateNote(file({ forSigning: false }), 1000)?.blocks).toBe(false);
	});
	it('say that Windows may ask for a PIN', () => {
		expect(certificateNote(kept(), 1000)).toMatchObject({ blocks: false, text: expect.stringContaining('PIN') });
		expect(certificateNote(kept({ selfSigned: true }), 1000)?.text).toMatch(/PIN.*unconfirmed/);
	});
});

describe('a new certificate', () => {
	const draft = { ...emptyCertificate(), name: ' Ada ', password: 'long enough', again: 'long enough' };
	it('needs a name and a password typed twice', () => {
		expect(certificateInput(emptyCertificate())).toBeNull();
		expect(certificateInput(draft)).toEqual({ name: 'Ada', organization: '', email: '', years: 5, password: 'long enough' });
		expect(certificateInput({ ...draft, again: 'other' })).toBeNull();
		expect(certificateInput({ ...draft, password: 'short', again: 'short' })).toBeNull();
	});
	it('says what is wrong once something is typed', () => {
		expect(certificateProblems(emptyCertificate())).toEqual({ email: null, password: null, again: null });
		expect(certificateProblems({ ...draft, email: 'ada' }).email).not.toBeNull();
		expect(certificateProblems({ ...draft, email: 'żó@example.com' }).email).not.toBeNull();
		expect(certificateProblems({ ...draft, email: 'ada@example.com' }).email).toBeNull();
	});
});

describe('the time server', () => {
	it('is the certificate’s own, else the one in Settings', () => {
		const own = file({ timeServer: 'http://time.example.com/tsa?a=1' });
		expect(timeServerHost(own, 'http://other.example.com')).toBe('time.example.com');
		expect(timeServerHost(file(), 'other.example.com:8080/tsa')).toBe('other.example.com:8080');
		expect(timeServerHost(file(), ' ')).toBeNull();
		expect(timeServerText(own, '')).toContain('time.example.com');
		expect(timeServerText(file(), '')).toContain('No time server');
		// Not known until the password is typed.
		expect(timeServerText(file({ name: null }), '')).toBe('');
	});
	it('needs a web address', () => {
		for (const good of ['', '  ', 'time.example.com', 'https://time.example.com/tsa', 'localhost:3000']) expect(timeServerProblem(good)).toBeNull();
		for (const bad of ['ftp://example.com', 'http://', 'two words', 'http://me:secret@example.com']) expect(timeServerProblem(bad)).not.toBeNull();
	});
});
