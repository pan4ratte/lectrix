import { describe, expect, it } from 'vitest';

import type { FormField, SignatureInfo, SigningFile, SignPlace } from '#lib/ipc/index.ts';

import {
	certificateInput,
	certificateProblems,
	emptyCertificate,
	fileLabel,
	fileNote,
	limitBeforeSigning,
	placeText,
	signable,
	signatureBox
} from './signing.ts';

const file = (extra: Partial<SigningFile> = {}): SigningFile => ({
	path: 'C:\\a\\ada.pfx',
	fileName: 'ada.pfx',
	exists: true,
	name: 'Ada',
	validTo: 2000,
	valid: true,
	forSigning: true,
	selfSigned: false,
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

describe('certificate files', () => {
	it('are named by whose they are, once that is known', () => {
		expect(fileLabel(file())).toBe('Ada (ada.pfx)');
		expect(fileLabel(file({ name: null }))).toBe('ada.pfx');
	});
	it('say why they can’t sign', () => {
		expect(fileNote(file(), 1000)).toBeNull();
		expect(fileNote(file({ exists: false }), 1000)?.blocks).toBe(true);
		expect(fileNote(file({ valid: false }), 3000)).toMatchObject({ blocks: true, text: expect.stringContaining('expired') });
		expect(fileNote(file({ valid: false }), 1000)).toMatchObject({ blocks: true, text: expect.stringContaining('yet') });
		expect(fileNote(file({ selfSigned: true }), 1000)?.blocks).toBe(false);
		expect(fileNote(file({ forSigning: false }), 1000)?.blocks).toBe(false);
	});
});

describe('a certified document', () => {
	const certified = (permission: number, extra: Partial<SignatureInfo> = {}) =>
		[{ kind: 'certification', document: 'unchanged', permission, certificate: null, statedName: 'Ann', ...extra }] as unknown as SignatureInfo[];
	it('is asked about only where it doesn’t allow the signature', () => {
		const box: SignPlace = { kind: 'box', page: 0, rect: [0, 0, 1, 1] };
		const field = { kind: 'field', page: 0, id: 1 } as const;
		expect(limitBeforeSigning(null, box)).toBeNull();
		expect(limitBeforeSigning(certified(3), box)).toBeNull();
		expect(limitBeforeSigning(certified(2), field)).toBeNull();
		expect(limitBeforeSigning(certified(2), box)).toMatch(/Ann certified/);
		expect(limitBeforeSigning(certified(1), field)).toMatch(/Ann certified/);
		expect(limitBeforeSigning(certified(1, { document: 'invalid' }), field)).toBeNull();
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
