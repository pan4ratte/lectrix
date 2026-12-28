# 0054: Lectrix asks issuers whether certificates were withdrawn, and time servers when a document was signed

- Status: accepted (going online was the user's decision, 2026-12-26)
- Date: 2026-12-28
- Amends: AGENTS.md section 2 ("Network"), ADR 0011 (the update check was the only network
  access), ADR 0051 (checking was offline)

## Context

The last of the four jobs on digital signatures (`docs/status/planned-signatures.md`). A
certificate can be withdrawn (revoked) before it expires, when its key was stolen, say, and
only its issuer knows. And a signature without a trusted time can't be told from one made
after the certificate expired or was withdrawn. Both need the network, which Lectrix used
for its updates alone.

The user decided that certificates are looked up automatically, with a setting to turn it
off, and that a time stamp comes from the server the certificate names, else from one set in
Settings, with none built in.

## Decision

1. **A document must not choose whom Lectrix contacts.** The addresses to ask are in the
   certificates, and anyone can put a certificate in a PDF: opened, it would report its
   reader to whoever made it, or knock on the doors of the local network. So:
   - only certificates that lead to a trusted one, offline, are looked up, and only those of
     the path that was found; missing issuers are never fetched;
   - only http and https addresses of the internet are asked. A name is looked up once,
     judged, and that very address connected to, also after a redirect (three at most). If a
     name can't be looked up, only the system's proxy, which may know it, is asked;
   - an answer has a size it can't exceed (256 KB for OCSP, 32 MB for a list), a request 10
     seconds, a document 25, and a certificate two addresses of each kind.
2. **Lectrix asks by itself, on every system,** with `reqwest`, which the updater brought.
   The plan had Windows do it for its chains. But Windows' look-up can't be held to these
   limits, keeps what it fetched on disk, and can't be tested against a server on the same
   computer. Windows still judges the path, offline.
3. **OCSP first, then the issuer's list (CRL).** An answer counts if the issuer signed it, or
   somebody it certified to answer (`OCSPSigning`), without SHA-1, and if it is not out of
   date. A list counts only if it would have the certificate on it: another part of the
   list, one of authorities only, or one with changes only, says nothing.
4. **Answers are kept in memory only,** until they are out of date and a day at most. On disk
   they would tell which documents were opened.
5. **In two steps.** What is known offline shows at once; the issuers are asked after, on the
   same thread that checks, and the panel follows. Until then a signature is neither good
   nor bad.
6. **Nobody answering is not good.** It shows yellow, and says that it couldn't be looked up.
   An issuer that offers no way to look it up, and the setting turned off, leave a signature
   green, with words that say so: there is nothing the user could still find out.
7. **What a withdrawal means depends on time.** A certificate withdrawn before a trusted time
   stamp, or before now without one, makes the signature red. Withdrawn after the time
   stamp, the signature still holds, and the date is shown.
8. **An expired certificate** is one most issuers no longer list, so that they say nothing
   against it proves nothing. It counts only if the answer says how far back it goes, or was
   given before the certificate expired.
9. **Time stamps:** RFC 3161, a SHA-256 hash of the signature, a random number, and the
   server's certificate in the answer. The answer is checked, as one in a file is, before it
   goes into the signature (PAdES baseline B-T). It is asked for inside the atomic save, so
   a server that fails leaves everything as it was; the user then chooses to try again, sign
   without, or cancel. These requests may go to the local network: the address is the user's
   own, from their certificate or typed in Settings.
10. **What is sent:** the user agent "Lectrix"; to an issuer, the certificate's serial number
    and its issuer's hash; to a time server, the hash. Nothing of the document, its name or
    the user. Whoever is asked sees the computer's internet address, as Settings says.
11. **Test and measurement runs** (`LECTRIX_EPHEMERAL`) never ask issuers. The tests' own
    servers run on the same computer.

## Consequences

- No new package in the tree: `reqwest` and `rustls`, there through the updater, are now also
  dependencies of `pdf-core`.
- A company's own authority, whose addresses are on its network or in its directory (LDAP),
  can't be asked: its signatures show yellow, or say that there is no way to look it up.
- Validation data kept in the file (`/DSS`, or in the signature) is not read yet, so a
  signature made to last is asked about like any other.
- An issuer learns that somebody opened a document signed with a certificate of its own.

## Alternatives considered

- **Windows' own look-up** (`CertGetCertificateChain` with its revocation flags): see 2.
- **Asking before going online:** a question at every signed document. The user preferred a
  setting.
- **Fetching missing issuers:** it is needed before anything is trusted, which is just when
  the document would choose the address.
- **A built-in time server:** the free ones have limits on use, and Lectrix would send every
  user to one company.
- **Yellow while asking:** a warning that goes away by itself, on nearly every signed
  document, teaches people to pay no heed to it.
