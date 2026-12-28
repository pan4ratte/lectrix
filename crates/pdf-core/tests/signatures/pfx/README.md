# Certificate files

What `tests/signing.rs` reads (section 6.17, ADR 0052): the same few certificates, in the
protections that programs write. The keys were made for these files alone and sign nothing
else. The password is `secret`; that of `empty.p12` and `empty-legacy.p12` is empty.

Made with OpenSSL 3, from keys of `openssl req -x509` (`rsa` with a certificate authority of
its own, `ca`), as `openssl pkcs12 -export -inkey KEY -in CERT -certfile ca.crt` with:

| File | Options |
| --- | --- |
| `new.p12`, `ec.p12`, `ec384.p12`, `empty.p12` | none: AES-256, PBKDF2 with SHA-256 |
| `aes128-sha1.p12` | `-keypbe AES-128-CBC -certpbe AES-128-CBC -macalg sha1` |
| `3des.p12` | `-legacy -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES` |
| `legacy-rc2-3des.p12`, `empty-legacy.p12` | `-legacy`: RC2 with 40 bits, triple DES |
| `nomac.p12` | `-nomac` |

`windows.p12` is `3des.p12` read and written again by Windows (.NET's
`X509Certificate2.Export`).

`time-server.p12` is the certificate of a time server, for the tests that run one
(ADR 0054), made by `../make_revocation.py`.
