# Planned: digital signatures

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-26. Checking the digital signatures of a document, and signing one with a
certificate, in four jobs; the first is built. Signature fields can be made (Prepare form)
but not signed.
Fill & Sign's signature is a drawing in the page, not a digital signature, and stays so.

**How to run a job.** Each job is committed before the next starts, after the user has
tried it in the app. A session that starts one reads this file,
[document-model.md](../document-model.md), the interop profile's "Saving" and "Forms", then
the job's section below; its open questions go to the user before building (AGENTS.md
section 10: stop and ask), and its spike comes first. Each job changes the spec
(`docs/spec/signatures.md`, section 6.17), the interop profile, the changelog, the manual
checklist and the known gaps in its own commit, and moves its line here to "Built".

## Built

1. **Checking signatures, offline** (2026-12-27): section 6.17, ADR 0051.

## What job 1 left to build on

- **pdf-core `signature/`:** `mod.rs` (`check_file`, `Signature`, `write_revision`),
  `asn1.rs` (reads BER and DER; writes nothing), `cms.rs`, `x509.rs`, `crypto.rs` (over
  `ring`), `trust.rs` (`TrustStore`, the user's list first), `changes.rs` (`between`,
  `Limits`, `limits_of`: what job 3 has to respect).
- **`platform::trust_store()`:** Windows' chains (`windows_trust.rs`), offline by its flags,
  which job 4 changes; `NativeRoots` elsewhere.
- **`Session::source`** (the file and password to check) and **`Session::open_version`**.
- **App:** `src-tauri/src/signatures.rs` (the payloads, `TrustedCertificates`), the event
  `trust-changed`; `src/lib/features/signatures/` (texts in `signatures.ts`, checking in
  `check.svelte.ts`), `app.shownPanels` (panels a document has nothing for stay hidden).
- **Tests:** samples from `make.py` (pyHanko), the interop suite `signatures`, whose
  `hanko()` can judge what job 2 signs, and `pdf-cli signatures list` and `version`.

## Decided by the user (2026-12-26)

- **Checking first, then signing.**
- **Network: automatic.** Whether a certificate was revoked is looked up when a signed file
  opens, without asking. This amends AGENTS.md section 2 (ADR in job 4).
- **Timestamps** come from the server the certificate names, else one set in Settings; with
  neither, Lectrix signs without a timestamp and says so. No built-in server.
- **Certificates to sign with:** the Windows certificate store (smart cards and tokens that
  register there included), PFX/P12 files, and a self-signed certificate made in Lectrix.
- **Trust:** what the operating system trusts, plus the user's own list.
- **A tool of its own, "Sign with certificate"**: a Document menu command and a start-screen
  card, apart from Fill & Sign.
- **A banner and a Signatures panel** show the state of a signed document.
- **Extras:** certifying a document with limits on later changes, and invisible signatures.
- **Before OCR** in the order of the planned tools.
- **New crates agreed to:** `der`, `x509-cert` and a PKCS#12 reader, their size measured.
- **A signed file goes beside the original:** the Save dialog opens in its folder, offering
  "contract-signed.pdf", so the unsigned file stays.
- **Edit anyway** is offered on certified documents too.
- **PDF/A** (2026-12-27): an invisible signature keeps the claim, provided it doesn't break
  the PDF/A rules Lectrix follows; a visible one takes it away, as other annotations do.

## Not included

Long-term validation data written into the file (PAdES B-LT and B-LTA), GOST signatures,
PKCS#11 tokens (so on Linux and macOS only PFX files and self-signed certificates sign),
the EU Trusted Lists and Adobe's list, remote signing services, and signing many files at
once. What follows from it:

- A signature made without a timestamp may no longer show as valid once its certificate
  expires, in Lectrix or elsewhere.
- Some signers Acrobat trusts through its own lists show in Lectrix as "identity not
  verified". The words must say that the signer is unknown, not that the signature is bad.
- A GOST signature shows as one Lectrix can't check, never as invalid.

## Two answers, kept apart

A signature raises two questions, and mixing them is how readers mislead people:

1. **Is the document what was signed?** *Unchanged*; *changed since, as the signature
   allows*; *changed since, against its limits*; *invalid* (the signed bytes do not match);
   *can't be checked* (an unknown algorithm or format).
2. **Who signed?** *Trusted*; *not verified* (no path to a trusted certificate); *expired*;
   *revoked*; and from job 4, *revocation not checked* (offline, or no answer).

The banner shows the worst of all signatures. Green needs a good answer to both.

## Architecture

- **`crates/pdf-core/src/signature/`**, without Tauri, has the checking. To come:
  `identity.rs` (keys), building the signature container, `write.rs` (field, placeholder,
  signing), `appearance.rs`.
- **System services behind traits in `pdf-core`'s `platform` module,** as fonts and printing
  are: `TrustStore` (is this chain trusted, is it revoked) and `KeyStore` (list the
  certificates, sign a hash). On Windows both are Windows' own (`Win32_Security_Cryptography`
  of the `windows` crate, already in the tree), so a private key never enters Lectrix and
  Windows asks for the PIN.
- **Cryptography:** `ring`, already in `lectrix.exe` through the updater: RSA (PKCS#1 v1.5
  and PSS) and ECDSA P-256 and P-384. No OpenSSL, and not MuPDF's `pkcs7-openssl` helper.
  Job 1 needed no new crate. Job 2 may add `der` and `x509-cert`, to build containers and
  certificates, and a PKCS#12 reader (`p12-keystore` is the candidate), all MIT or
  Apache-2.0 and agreed to, with their measured size.
- **Signing happens inside the atomic save.** MuPDF writes the temporary file with a
  placeholder (`/ByteRange` and a zero-filled `/Contents`). Then, before the file replaces
  the original, Rust works out the byte range, hashes it, has it signed, fills the
  placeholder and flushes again. `save_atomic_encrypted` already stops at that point
  (`before_replace`); it has to hand over the temporary file. A PIN cancelled, a wrong
  password or a dead timestamp server deletes the temporary file and leaves the original
  and the open document as they were. MuPDF's own route (`pdf_pkcs7_signer`) signs from a
  callback in the middle of writing, where a PIN prompt or a server would be waited for
  inside MuPDF.
- **What is written:** `/Filter /Adobe.PPKLite`, `/SubFilter /ETSI.CAdES.detached` with
  SHA-256 (PAdES baseline B-B; B-T with a timestamp), `/M`, `/Name`, `/Reason`, `/Location`,
  and `/AcroForm /SigFlags 3`. The file is saved incrementally if it can be. An ADR records it.
- **Private keys:** passwords are never stored or logged, and keys are wiped from memory
  after use (`zeroize`, already in the tree).

## Job 2: signing with a PFX file or a self-signed certificate

- **The tool:** click an empty signature field, or drag a box on a page, or choose
  **Invisible**; with the Select tool a click on an empty signature field starts it too. The
  dialog has the certificate, its password, reason, location, the look with a live preview,
  and **Sign and save**.
- **The look:** name and details as text, with an optional picture (the signature kept by
  Fill & Sign can be used), drawn by Lectrix, never MuPDF (ADR 0038), upright on turned pages.
- **Changes not saved yet** are saved with the signature. A document without a file asks
  where to go first. Signing can't be undone, since saving restarts the undo history
  (ADR 0003); the dialog says so. A second signature never invalidates the first.
- **Create a certificate:** name, organization, email, validity; saved as a PFX file with a
  password where the user picks. Lectrix remembers the file, not the password. The dialog
  says that others will see the signer as unverified until they trust the certificate.
- **PDF/A:** an invisible signature keeps the claim only if what is written complies with the
  level claimed (the widget's flags and appearance, the signature's form, the incremental
  save), checked against the standard for parts 1 to 3; at a level where it doesn't, or that
  could not be checked, the claim goes as after any other change (`breaks_pdfa` in
  `session.rs`). Changes saved along with the signature count as they do now. A test for each.
- **CLI and tests:** `pdf-cli sign`; every output checked by Lectrix, pyHanko and
  `qpdf --check`; every failure point leaves the original byte for byte; an encrypted file;
  a second signature. By hand: Acrobat and Foxit.
- **Spike:** `ring` can't make RSA keys. Preferred: a P-256 certificate, if Acrobat accepts
  its signatures. Otherwise the `rsa` crate, to make keys only: it has an open advisory about
  timing (RUSTSEC-2023-0071). Also whether MuPDF writes the placeholder as a hex string of
  fixed length, and whether the PKCS#12 reader opens old files (RC2, 3DES).

## Job 3: the Windows store, certifying, and limits respected

- **Windows certificates** in the dialog's list, without expired ones or ones not meant for
  signing; signing through Windows, with its own PIN prompt, off the UI thread.
- **Certify,** for a document without signatures: afterwards allow *nothing*, *filling in
  forms and signing*, or *these and comments* (`/DocMDP` 1 to 3, `/Perms`).
- **Limits respected, in any file:** a certified document, and fields a signature locks
  (`/FieldMDP`, `/Lock`), refuse edits that would break the signature, in the session and not
  only in the interface. Under *nothing*, the document opens for reading only with a reason,
  as PDF/A files do. **Edit anyway** warns that the signature will show as broken.
- **Tests:** every `Operation` against every limit; a certificate made for the test in the
  user store and removed after it. By hand: a smart card or token, if one can be had.

## Job 4: online: revocation and timestamps

- **ADR** amending AGENTS.md section 2 and ADR 0011. The same commit changes the README,
  which says that Lectrix "goes online only to check for a new version".
- **Revocation** (OCSP, else CRL) when a signed file opens: Windows does it for its chains;
  elsewhere Rust asks, through `reqwest` (in the tree). Answers are cached, and the panel
  updates when they come.
- **A file must not choose whom Lectrix contacts.** The addresses are in the certificates,
  and anyone can put a certificate in a PDF: opened, it would report the reader to its maker
  or probe the local network. So only certificates that already lead to a trusted one offline
  are looked up, missing issuers are not fetched, and there are limits on size, time and
  redirects, with no local addresses.
- **Setting:** "Check certificates online", on to start, saying that the certificate's issuer
  can see that a document it signed was opened.
- **Timestamps:** from the certificate's server or the one in Settings; only a hash is sent.
  If the server fails: **Try again**, **Sign without a timestamp** or **Cancel**. A checked
  timestamp becomes the time a certificate is judged at.
- **Tests:** a local OCSP and timestamp server in the harness; CI never contacts a real one.

## Open questions

None for job 2. A later job's go here as they come up.
