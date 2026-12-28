# 0053: Windows signs with its own keys, and what a signature forbids is refused before it is done

- Status: accepted
- Date: 2026-12-28

## Context

The third of the four jobs on digital signatures (`docs/status/planned-signatures.md`):
signing with the certificates Windows keeps, those on smart cards and tokens included;
certifying a document; and keeping to what the signers of a document allow. So far a
certified document could be changed in any way after the question every signed document asks,
and only the Signatures panel said, once it was saved, that the signature was broken.

## Decision

1. **A key Windows keeps never enters Lectrix.** `platform::KeyStore` lists the certificates
   of the user's store that have a private key and has a hash signed. On Windows it calls CNG
   (`NCryptSignHash`), or CryptoAPI (`CryptSignHashW`) for the keys only an older driver
   knows. Listing never touches a key, so no card is asked for before the user signs.
   Elsewhere the store is empty.
2. **Windows asks once.** A PIN or a permission can be asked for at every use of a key, so
   the room for the signature is computed, no longer measured by signing an empty hash
   (ADR 0052). Windows' question opens over Lectrix's window, while the signing runs on the
   document's own thread: the window stays alive, and the document's next pages wait. Refused, nothing is written and nothing more is said.
3. **Which certificates are offered:** valid now, meant for signing documents, with a key
   Lectrix signs with (RSA of 2048 to 8192 bits, P-256, P-384), and whose name doesn't end in
   a GUID, as those Windows and apps give a computer or an account do. Those somebody else
   vouches for come first. The certificates between the signer's and the root are added to
   the signature from what the computer has; nothing is fetched.
4. **Certifying** writes `/DocMDP` (`/P` 1, 2 or 3, `/V /1.2`) in the signature's
   `/Reference` and points the catalog's `/Perms /DocMDP` at it. Only a document without any
   signature can be certified, as the standard asks.
5. **The limits are checked in the session, by the rules that judge a signature.**
   `Operation::change_kind` says what each operation is among the kinds of change
   `changes.rs` tells apart, and `limits.rs` asks the same `Limits::allow` before the
   operation. A test makes every operation under every certification and holds the
   refusal against the verdict of the checker on the saved file, so the two can't drift
   apart. What a form's scripts and calculations reach is only known afterwards: the locked
   fields are compared after the operation, which is taken back if one changed.
6. **Only limits somebody stated count:** a certification, a `/Lock` with `/P`, and the fields
   a signature locks. An ordinary signature forbids nothing by itself; the question before
   the first edit stays.
7. **A certification that allows nothing** opens the document for reading only, as PDF/A
   files open, from the moment it is certified. That needs no operation to be refused, and
   the tools say so before something is drawn in vain.
8. **Edit anyway** lifts the limits for as long as the document is open, or until it is signed
   again. The refusal has a code of its own (`signatureLimits`), so the interface asks and
   makes the same change again.
9. **Bookmarks expanded or collapsed** are no longer written into a signed document at a save.
   They were an unrequested change to the outline, which broke the certification.

## Consequences

- No new dependency: Windows' functions come from the `windows` crate, which was there.
- A document stays limited when its certification is broken already, by Lectrix or by
  another app: finding that out means checking the whole file before it opens. **Edit
  anyway** is asked again after it is reopened.
- `pdf-cli`'s commands that write to a file without a session (`annot markup`, `outline`)
  don't keep to the limits.
- The certificates of the user's store only, not those of the computer's: these belong to
  services, and need an administrator.
- The test that signs with Windows' keys makes certificates in the user's store, and removes
  them with their keys. It is a test executable of its own, since PowerShell, which makes
  them, inherits the files other tests have open.

## Alternatives considered

- **Windows' own signature functions** (`CryptSignMessage`): they write the container too,
  in another form than ADR 0052's, without the attribute that ties the certificate to the
  signature.
- **Windows' certificate picker** (`CryptUIDlgSelectCertificateFromStore`): one more dialog,
  apart from the certificate files, and it offers certificates that can't sign documents.
- **Checking the limits in the interface only:** every new way to change a document would
  have to remember them.
- **Hiding the tools a certification forbids:** a document then changes what the app looks
  like, without a word on why. Only reading, which has its banner, does so.
