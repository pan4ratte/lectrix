# 0052: Documents are signed inside the atomic save, with keys read by Lectrix

- Status: accepted
- Date: 2026-12-27

## Context

The second of the four jobs on digital signatures (`docs/status/planned-signatures.md`):
signing with a PFX file, or with a certificate made in Lectrix. Needed: the key read out of
a PKCS#12 file, certificates made, the signature container (CMS) and the field written, and
all of it done so that no failure can harm the document.

## Decision

1. **What is written** is a PAdES baseline B-B signature: `/Filter /Adobe.PPKLite`,
   `/SubFilter /ETSI.CAdES.detached`, `/M`, `/Name`, `/Reason`, `/Location`, and
   `/AcroForm /SigFlags 3`. The container carries the certificates of the file and the
   signed attributes CAdES asks for (the content type, the hash, the certificate's hash);
   the time is in `/M` alone, as PAdES has it. SHA-256, or SHA-384 with a P-384 key, since
   ECDSA wants a hash as long as the key and `ring` signs with no other. Signing in a field
   with a `/Lock` writes its limits as `/FieldMDP`.
2. **Signing happens inside the atomic save** (`save_atomic_finished`). MuPDF appends to the
   temporary file with a `/Contents` of zeros and a `/ByteRange` of numbers as wide as any
   can be. Then Rust finds the dictionary by its object's place in the file, writes the
   range, hashes everything around the room, signs, fills the room in and flushes. Then the
   new signature is checked by the same code that checks any signature, and only if it holds
   does the file replace the target. Whatever fails before leaves the target, the original
   and the open document as they were. MuPDF's own signer (`pdf_pkcs7_signer`) isn't used:
   it signs in a callback in the middle of writing, where job 3's PIN prompt and job 4's
   time server would be waited for.
3. **Unsaved changes are saved with the signature,** under it: they are appended to a
   file beside the target, and the signature to that. The document gets a new revision, unlike
   after other saves, since the page and the field signed look different.
4. **The PKCS#12 reader and the DER writer are our own** (`pkcs12.rs`, `der.rs`), on the
   reader of ADR 0051, in place of the crates agreed to. `p12-keystore` would have brought
   106 packages into the tree. What a PKCS#12 file needs beyond a DER reader is two ways to
   derive a key, a MAC and three ciphers: `ring` has PBKDF2 and the hashes, MuPDF AES, and
   the small crates `des` and `rc2` the two that old files use (RC2 is what Windows 7 and
   old OpenSSL protect certificates with). Files that ask for more than 10 million rounds
   are refused, so that a file can't hang the app.
5. **Certificates made in Lectrix have a P-256 key.** `ring` makes no RSA keys; the `rsa`
   crate does, with an open advisory on its timing (RUSTSEC-2023-0071). Acrobat, pyHanko and
   Lectrix accept P-256. The file is written with AES-256 and PBKDF2 (200,000 rounds of
   SHA-256), which Windows 10 (1809), macOS and OpenSSL read.
6. **Keys and passwords:** a password is never stored, logged or sent back to the webview.
   The buffers they and the decrypted key pass through are wiped (`zeroize`). The key inside
   `ring`'s own type isn't, because `ring` offers no way to; it lives as long as the signing
   does. Lectrix remembers the files used, with their public certificate, nothing else.
7. **PDF/A:** an invisible signature keeps a claim to PDF/A-1b, 2b, 2u, 3b or 3u. What is
   written was held against the parts of ISO 19005 that bear on it:

   | Rule | How it is met |
   | --- | --- |
   | A widget has an appearance (`/AP /N` only) and no `/A` or `/AA` | an empty form, 0 × 0 |
   | Its `/F` has Print set, and neither Hidden, Invisible nor NoView | `/F 132` |
   | No `/NeedAppearances true` | never set by Lectrix |
   | Part 1: no transparency, no object or cross-reference streams | the empty form has none; an appended save keeps the file's own kind of table |
   | Parts 2 and 3: the byte range covers the whole file, a PKCS#7 container with one signer and its certificate | as written; checked after each signing |
   | Hexadecimal strings have an even number of digits; the header and the file's end stay | an appended save |

   Level A also wants every field in the document's structure, where Lectrix doesn't put it,
   and part 4 was not checked: both lose the claim, as does any file with a visible
   signature, whose fonts and transparency are not looked at.
8. **An expired certificate, or one not valid yet, doesn't sign.** One that isn't meant for
   signing documents does, with a warning: many company certificates say so and are used.

## Consequences

- New in `lectrix.exe`: `des`, `rc2` and the two small crates they share (`cipher`,
  `inout`), all MIT or Apache-2.0; `zeroize` becomes a direct dependency. The
  measured size is in `docs/status/performance.md`.
- The reader of PKCS#12 files is ours to keep right. It is tested on files OpenSSL and
  Windows wrote, in the protections apps use (`crates/pdf-core/tests/signatures/pfx/`).
- Signing restarts the undo history, as every save does (ADR 0003), and can't be undone.
- Can't sign: keys Lectrix can't check either (P-521, Brainpool, GOST), and files that would
  be over 2 GB.
- `/SV`, a signature field's wishes for its signature (a reason from a list, a certain
  issuer), is not read.

## Alternatives considered

- **`p12-keystore`, `der`, `x509-cert`:** above.
- **OpenSSL through MuPDF's `pkcs7-openssl`:** as in ADR 0051.
- **`/SubFilter /adbe.pkcs7.detached`:** the older form, which every reader knows too; the
  signed attribute that ties the certificate to the signature would be optional.
- **Signing the file after it was saved:** a failure in between would leave a document saved
  but not signed, or half signed.
