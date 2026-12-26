# 0051: Digital signatures are checked by Lectrix, offline, with a reader of its own

- Status: accepted
- Date: 2026-12-26

## Context

Digital signing was outside version 1. The user agreed to it on 2026-12-26, in four jobs
(`docs/status/planned-signatures.md`); this is the first, checking signatures. Needed: the
signature container (CMS), certificates (X.509) and time stamps (RFC 3161) read, the
cryptography, the trust in a certificate, and what later revisions of the file changed.

Attacks on readers are well known (pdf-insecurity.org): signatures whose byte range leaves
out more than the signature, revisions appended that replace what is shown, and content
prepared before signing. Most readers tested there were fooled by some.

## Decision

1. **`pdf-core/src/signature/`** does all of it, without Tauri. `asn1.rs`, `cms.rs` and
   `x509.rs` are a small reader of our own, in place of the crates `der`, `x509-cert` and
   `cms` that the user had agreed to. Checking needs the bytes as they stand in the file
   (a signature is over the exact encoding), old signatures use encodings `der` refuses
   (BER with indefinite lengths), and `cms` is only a release candidate for the current
   `der`. The reader never writes, limits its depth, and returns `None` for what it can't
   read. The crates can still come with job 2, which builds these structures.
2. **`ring` 0.17** does the cryptography. It is in the app already, through the updater. RSA
   (PKCS#1 v1.5, and PSS with a salt as long as the hash) and ECDSA on P-256 and P-384.
   What it can't check is said to be unchecked, never invalid.
3. **The byte range is exact:** it starts at 0, leaves out exactly the hexadecimal string
   that is the `/Contents` MuPDF read, and ends where the file or an earlier save of it
   ends. Anything else is invalid. A file MuPDF rebuilt is not checked at all.
4. **Later changes are found by comparing documents.** The file up to the signature's end
   is opened as a document of its own (`ffi::open_pdf_revision`) and compared with the
   current one from the catalog down. Objects at the same place in the file
   (`ffi::object_place`) are the same and are not read, so the cost follows the change, not
   the document. Each difference is put down to a kind of change; what is not recognized is
   not allowed. MuPDF's own check (`pdf_validate_signature`) is not used: it knows fewer
   kinds of change, and can't say what they were or where.
5. **Trust is the system's** (`platform::TrustStore`), after the user's own list. Windows
   judges chains (`CertGetCertificateChain`) with only what it has: no revocation lookup,
   no fetching of issuers or roots. Linux and macOS take the roots from
   `rustls-native-certs` (in the tree already) and a path check of our own.
6. **An annotation after an ordinary signature is allowed,** as the standard says
   (ISO 32000-2, 12.8.2.2) and Acrobat does; pyHanko is stricter. A signature in a new field
   that shows on a page counts as an annotation, so a certification that allows only
   filling in does not allow it: such a field can cover what was signed (the "sneaky
   signature" attack). A time stamp that shows nothing is allowed after any signature.

## Consequences

- No new package in the app; `ring` (and `rustls-native-certs` outside Windows) become
  direct dependencies. The measured size is in `docs/status/performance.md`.
- The reader of certificates and containers is ours to keep right. It is tested on files
  signed by pyHanko, with every byte outside the signature flipped in turn, and pyHanko's
  verdict is compared with Lectrix's on every sample (interop suite `signatures`).
- A root that Windows would fetch when first needed shows as an unconfirmed signer.
- Not checked: signatures with P-521, Brainpool or GOST keys, SHA-512 with ECDSA, PSS with
  another salt, and files over 2 GB.

## Alternatives considered

- **`der`, `x509-cert` and `cms`:** above.
- **OpenSSL through MuPDF's `pkcs7-openssl`:** a second cryptography library of several
  megabytes, built from C, with its own advisories.
- **Windows' own CMS functions** (`CryptVerifyDetachedMessageSignature`): Windows only, and
  silent on why a signature fails.
- **Comparing revisions by object number alone:** an object rewritten without a change (as
  many apps do) would show as a change.
