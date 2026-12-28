import { describe, expect, it } from 'vitest';

import type { CertificateInfo, SignatureInfo } from '#lib/ipc/index.ts';

import {
	bannerText,
	changeText,
	documentText,
	grouped,
	identityText,
	limitBeforeEdit,
	longDate,
	lookupText,
	names,
	timeText,
	toneOf,
	worstTone
} from './signatures.ts';

const certificate = (name: string, extra: Partial<CertificateInfo> = {}): CertificateInfo => ({
	fingerprint: '00ff',
	name,
	organization: null,
	email: null,
	issuer: 'Test CA',
	selfSigned: false,
	serial: '01',
	validFrom: 0,
	validTo: 1,
	key: 'RSA 2048',
	trustedByUser: false,
	...extra
});

const signature = (name = 'Ann', extra: Partial<SignatureInfo> = {}): SignatureInfo => ({
	name: 'Signature1',
	kind: 'approval',
	page: 0,
	rect: [0, 0, 10, 10],
	certificate: certificate(name),
	statedName: null,
	reason: null,
	location: null,
	time: null,
	document: 'unchanged',
	fault: null,
	identity: 'trusted',
	lookup: 'good',
	withdrawn: null,
	pending: false,
	weak: false,
	permission: null,
	changes: [],
	end: 100,
	later: false,
	...extra
});

describe('a signature', () => {
	it('is good only when the document and the signer both are', () => {
		expect(toneOf(signature())).toBe('good');
		expect(toneOf(signature('Ann', { document: 'changedAsAllowed' }))).toBe('good');
		for (const identity of ['unknown', 'expired', 'notForSigning'] as const) expect(toneOf(signature('Ann', { identity }))).toBe('caution');
		expect(toneOf(signature('Ann', { weak: true }))).toBe('caution');
		expect(toneOf(signature('Ann', { document: 'unchecked', fault: 'unknownMethod', identity: null }))).toBe('caution');
		// A signature whose signer is trusted is no better for it once it doesn't hold.
		expect(toneOf(signature('Ann', { document: 'changedAgainst' }))).toBe('bad');
		expect(toneOf(signature('Ann', { document: 'invalid', fault: 'altered', identity: null }))).toBe('bad');
		expect(toneOf(signature('Ann', { identity: 'revoked' }))).toBe('bad');
		expect(worstTone([signature(), signature('Bo', { identity: 'unknown' })])).toBe('caution');
	});

	it('is good only once its issuer had nothing against the certificate', () => {
		expect(toneOf(signature('Ann', { lookup: null, pending: true }))).toBe('pending');
		for (const lookup of ['noAnswer', 'tooLate'] as const) expect(toneOf(signature('Ann', { lookup }))).toBe('caution');
		// Nobody to ask, or told not to ask: it says so, and no more can be known.
		for (const lookup of ['notOffered', 'off', null] as const) expect(toneOf(signature('Ann', { lookup }))).toBe('good');
		// Waiting never hides what is known already.
		expect(toneOf(signature('Ann', { pending: true, document: 'changedAgainst' }))).toBe('bad');
		expect(toneOf(signature('Ann', { pending: true, identity: 'unknown' }))).toBe('caution');
		const asking = signature('Bo', { pending: true });
		expect(worstTone([signature(), asking])).toBe('pending');
		expect(worstTone([asking, signature('Cy', { identity: 'unknown' })])).toBe('caution');
	});

	it('says whether the certificate was withdrawn', () => {
		const day = Date.UTC(2026, 4, 1, 12);
		expect(lookupText(signature())).toContain('has not been withdrawn');
		expect(lookupText(signature('Ann', { lookup: null, pending: true }))).toContain('Asking');
		expect(lookupText(signature('Ann', { lookup: 'noAnswer' }))).toContain('couldn’t be looked up');
		expect(lookupText(signature('Ann', { lookup: 'off' }))).toContain('Settings');
		expect(lookupText(signature('Ann', { lookup: null }))).toBeNull();
		expect(lookupText(signature('Ann', { identity: 'unknown', lookup: null }))).toBeNull();
		expect(lookupText(signature('Ann', { withdrawn: day }))).toContain(`${longDate(day)}, after the document was signed`);

		const revoked = signature('Ann', { identity: 'revoked', lookup: null, withdrawn: day });
		expect(lookupText(revoked)).toBeNull();
		expect(identityText(revoked)).toContain(`${longDate(day)}, and no trusted time server`);
		expect(identityText({ ...revoked, time: { at: day, server: 'trusted' } })).toContain('before the document was signed');
		expect(identityText({ ...revoked, withdrawn: null })).toContain('or this computer distrusts it');
	});

	it('says why it can’t be trusted', () => {
		expect(documentText(signature('Ann', { document: 'invalid', fault: 'badRange' }))).toContain('Forged');
		expect(identityText(signature('Ann', { identity: 'unknown' }))).toContain('No authority');
		expect(identityText(signature('Ann', { identity: 'unknown', certificate: certificate('Ann', { selfSigned: true }) }))).toContain('themselves');
		expect(identityText(signature('Ann', { certificate: certificate('Ann', { trustedByUser: true }) }))).toContain('You trust');
		expect(identityText(signature('Ann', { identity: null }))).toBeNull();
	});

	it('says whose clock its time is from', () => {
		const at = Date.UTC(2026, 5, 1, 12);
		expect(timeText(signature('Ann', { time: { at, server: null } }))).toContain('signer’s computer');
		expect(timeText(signature('Ann', { time: { at, server: 'trusted' } }))).toContain('confirmed by a time server');
		expect(timeText(signature('Ann', { time: { at, server: 'unknown' } }))).toContain('isn’t trusted');
	});
});

describe('the banner', () => {
	const said = (signatures: Parameters<typeof bannerText>[0]) => {
		const { lead, text } = bannerText(signatures);
		return `${lead} ${text}`;
	};

	it('names the signers and says whether the document is what they signed', () => {
		expect(said([signature()])).toBe('Signed by Ann. The document has not changed since.');
		expect(said([signature('Ann', { kind: 'certification' })])).toMatch(/^Certified by Ann\./);
		expect(said([signature('Ann', { identity: 'unknown' })])).toBe(
			'Signed by Ann, whose identity isn’t confirmed. The document has not changed since.'
		);
		expect(said([signature('Ann', { kind: 'timestamp' })])).toMatch(/^Time stamped by Ann\./);
	});

	it('does not count a second signature as a change', () => {
		const signed = { kind: 'signed', page: 0, field: 'Signature2', count: 1, allowed: true } as const;
		const first = signature('Ann', { document: 'changedAsAllowed', changes: [signed], later: true });
		expect(said([first, signature('Bo')])).toBe('Signed by Ann and Bo. The document has not changed since.');
		const filled = { ...signed, kind: 'fieldFilled' } as const;
		expect(said([{ ...first, changes: [signed, filled] }, signature('Bo')])).toContain('only in ways the signatures allow');
	});

	it('tells of the signature that does not hold before any that does', () => {
		const broken = signature('Bo', { document: 'invalid', fault: 'altered', identity: null });
		expect(said([signature(), broken])).toBe('The signature of Bo is not valid. The signed part of the file was changed after it was signed.');
		expect(said([signature('Ann', { document: 'changedAgainst' })])).toContain('changed after Ann signed it');
		expect(said([signature(), signature('T', { ...broken, kind: 'timestamp' })])).toContain('time stamp is not valid');
		expect(said([signature('Ann', { document: 'unchecked', fault: 'damaged', identity: null })])).toContain('can’t be checked');
	});
});

it('describes what changed, on the page it is on', () => {
	const page = (i: number) => ['iv', '1'][i]!;
	expect(changeText({ kind: 'annotationAdded', page: 0, field: null, count: 2, allowed: true }, page)).toBe('2 annotations added on page iv');
	expect(changeText({ kind: 'pageContent', page: 1, field: null, count: 1, allowed: false }, page)).toBe('What page 1 shows was changed');
	expect(changeText({ kind: 'fieldFilled', page: 1, field: 'City', count: 1, allowed: true }, page)).toBe('“City” filled in on page 1');
});

it('warns of a certification’s limits before an edit', () => {
	expect(limitBeforeEdit(null)).toBeNull();
	expect(limitBeforeEdit([signature()])).toBeNull();
	expect(limitBeforeEdit([signature('Ann', { kind: 'certification', permission: 1 })])).toMatch(/^Ann certified this document and allows no changes\. After any change, /);
	expect(limitBeforeEdit([signature('Ann', { kind: 'certification', permission: 2 })])).toMatch(/After any other change, /);
});

it('joins names, and groups a fingerprint', () => {
	expect(names(['Ann', 'Ann'])).toBe('Ann');
	expect(names(['Ann', 'Bo', 'Cy'])).toBe('Ann, Bo and Cy');
	expect(names(['Ann', 'Bo', 'Cy', 'Di'])).toBe('Ann, Bo and 2 others');
	expect(grouped('00ffab12c')).toBe('00FF AB12 C');
});
