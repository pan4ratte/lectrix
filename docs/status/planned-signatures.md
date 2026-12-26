# Planned: digital signatures

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-26. Checking the digital signatures of a document, and signing one with a
certificate, in four jobs; the first two are built.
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
2. **Signing with a PFX file or a certificate made in Lectrix** (2026-12-27): section 6.17,
   ADR 0052.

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

## What job 2 left to build on

- **pdf-core `signature/`:** `identity.rs` (`SigningIdentity`: `read`, `create`,
  `container`, which builds the CMS and has it signed; job 3 needs a second kind of key
  behind it, one that Windows signs with), `pkcs12.rs`, `der.rs` (the writer), `write.rs`
  (`Request`, `Place`, `sign_file`, `preview`, `keeps_claim`; the room in `/Contents` is
  measured by signing an empty hash, which a key with a PIN must not be asked for twice, and
  which has no place for job 4's time stamp yet), `save_atomic_finished` in `save.rs` (what
  runs between writing the file and putting it in place), `Session::sign`.
- **App:** `src-tauri/src/signing.rs` (the list of certificate files, `SigningFiles`; the
  words for each `Problem`), the commands `list_`, `pick_`, `open_`, `create_` and
  `forget_signing_certificate`, `preview_signature` and `sign_document`;
  `src/lib/features/signatures/`: `sign.ts` (the flow), `signing.ts` (texts and checks),
  `SignBar`, `SignLayer`, `SignDialog`; `limitBeforeSigning` asks before a signature a
  certification forbids, which job 3 does for every change.
- **Tests:** `crates/pdf-core/tests/signing.rs`, certificate files of other programs in
  `tests/signatures/pfx/`, `signing` in the interop suite `signatures`,
  `tests/e2e/specs/signing.test.mjs`, and `pdf-cli sign` and `gen-certificate`.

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
- **New crates agreed to:** `der`, `x509-cert` and a PKCS#12 reader, their size measured (none
  of them came: ADR 0051 and 0052).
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

- **`crates/pdf-core/src/signature/`**, without Tauri, has the checking and the signing.
- **System services behind traits in `pdf-core`'s `platform` module,** as fonts and printing
  are: `TrustStore` (is this chain trusted, is it revoked) and `KeyStore` (list the
  certificates, sign a hash). On Windows both are Windows' own (`Win32_Security_Cryptography`
  of the `windows` crate, already in the tree), so a private key never enters Lectrix and
  Windows asks for the PIN.
- **Cryptography:** `ring`, already in `lectrix.exe` through the updater: RSA (PKCS#1 v1.5
  and PSS) and ECDSA P-256 and P-384. No OpenSSL, and not MuPDF's `pkcs7-openssl` helper.
  Keys are read by a PKCS#12 reader of Lectrix's own (ADR 0052).
- **Signing happens inside the atomic save** (ADR 0052): a PIN cancelled, a wrong password
  or a dead timestamp server deletes the temporary file and leaves the original and the open
  document as they were.
- **What is written:** `/Filter /Adobe.PPKLite`, `/SubFilter /ETSI.CAdES.detached` with
  SHA-256, or SHA-384 with a P-384 key (PAdES baseline B-B; B-T with a timestamp).
- **Private keys:** passwords are never stored or logged, and keys are wiped from memory
  after use (`zeroize`, already in the tree).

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

None for job 3. A later job's go here as they come up.
