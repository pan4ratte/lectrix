"""Makes the files of `revocation/`, which `tests/revocation.rs` checks (section 6.17, ADR
0054): documents signed with certificates that name where to ask about them, and what is
answered there.

    target/sign-venv/Scripts/python crates/pdf-core/tests/signatures/make_revocation.py

As in `make.py`, another implementation than Lectrix's makes them, and the keys are not kept,
but for the time server's in `pfx/time-server.p12`, which tests run as one.
"""

from datetime import datetime, timedelta, timezone

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.serialization import pkcs12
from cryptography.x509 import ocsp
from cryptography.x509.oid import AuthorityInformationAccessOID as AIA
from cryptography.x509.oid import ExtendedKeyUsageOID as EKU
from pyhanko.sign import signers, timestamps
from pyhanko_certvalidator.registry import SimpleCertificateStore

import make

OUT = make.OUT / "revocation"
# The time the tests are at, and when the time server's stamps say it was.
NOW = datetime(2026, 12, 1, tzinfo=timezone.utc)
STAMPED = make.SIGNED
BEFORE, AFTER = datetime(2026, 5, 1, tzinfo=timezone.utc), datetime(2026, 7, 1, tzinfo=timezone.utc)

OCSP = "http://ocsp.example.test/"
STAMP_OCSP = "http://clock.example.test/"
CRL = "http://crl.example.test/issuer.crl"
ROOT_CRL = "http://crl.example.test/root.crl"
TIME_SERVER = x509.ObjectIdentifier("1.2.840.113583.1.1.9.1")


def certificate(cn, issuer=None, ca=False, uses=(), days=1500, ocsp_at=None, crl_at=None, more=(), start=make.START):
    """A certificate with its key, issued by another such pair or by itself."""
    key = make.new_rsa()
    b = (
        x509.CertificateBuilder()
        .subject_name(make.name(cn))
        .issuer_name(issuer[0].subject if issuer else make.name(cn))
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(start)
        .not_valid_after(start + timedelta(days=days))
        .add_extension(x509.BasicConstraints(ca=ca, path_length=None), critical=True)
        .add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()), critical=False)
        .add_extension(x509.KeyUsage(not ca, not ca, False, False, False, ca, ca, False, False), critical=True)
    )
    if uses:
        b = b.add_extension(x509.ExtendedKeyUsage(uses), critical=True)
    if ocsp_at:
        b = b.add_extension(
            x509.AuthorityInformationAccess([
                x509.AccessDescription(AIA.CA_ISSUERS, x509.UniformResourceIdentifier("http://ca.example.test/ca.crt")),
                x509.AccessDescription(AIA.OCSP, x509.UniformResourceIdentifier(ocsp_at)),
            ]), critical=False)
    if crl_at:
        # (An address of another kind first, as company certificates have it.)
        names = [x509.UniformResourceIdentifier(u) for u in ("ldap:///CN=Issuer", crl_at)]
        b = b.add_extension(x509.CRLDistributionPoints([x509.DistributionPoint(names, None, None, None)]), critical=False)
    for extension in more:
        b = b.add_extension(extension, critical=False)
    return b.sign(issuer[1] if issuer else key, hashes.SHA256()), key


def signer(pair, *chain):
    store = SimpleCertificateStore()
    store.register_multiple([make.asn(c) for c, _ in chain])
    return signers.SimpleSigner(signing_cert=make.asn(pair[0]), signing_key=make.asn_key(pair[1]), cert_registry=store)


def answer(about, issuer, by=None, status=ocsp.OCSPCertStatus.GOOD, withdrawn=None, now=NOW, hold=timedelta(days=1), sha=hashes.SHA1()):
    """What the server of `issuer` says of the certificate `about`, signed by `by`."""
    by = by or issuer
    b = (
        ocsp.OCSPResponseBuilder()
        .add_response(
            cert=about[0], issuer=issuer[0], algorithm=sha, cert_status=status,
            this_update=now - timedelta(hours=1), next_update=now + hold,
            revocation_time=withdrawn, revocation_reason=None,
        )
        .responder_id(ocsp.OCSPResponderEncoding.HASH, by[0])
    )
    if by is not issuer:
        b = b.certificates([by[0]])
    return b.sign(by[1], hashes.SHA256()).public_bytes(serialization.Encoding.DER)


def crl(issuer, withdrawn=(), at=BEFORE, now=NOW, by=None, more=()):
    b = (
        x509.CertificateRevocationListBuilder()
        .issuer_name(issuer[0].subject)
        .last_update(now - timedelta(hours=1))
        .next_update(now + timedelta(days=1))
        .add_extension(x509.CRLNumber(7), critical=False)
    )
    # Others are on it too, as on any.
    for serial in [5, *[c.serial_number for c, _ in withdrawn], 6]:
        b = b.add_revoked_certificate(
            x509.RevokedCertificateBuilder().serial_number(serial).revocation_date(at).build())
    for extension, critical in more:
        b = b.add_extension(extension, critical=critical)
    return b.sign((by or issuer)[1], hashes.SHA256()).public_bytes(serialization.Encoding.DER)


def about_list(url=None, **only):
    parts = dict(full_name=[x509.UniformResourceIdentifier(url)] if url else None, relative_name=None,
                 only_contains_user_certs=False, only_contains_ca_certs=False, only_some_reasons=None,
                 indirect_crl=False, only_contains_attribute_certs=False)
    return x509.IssuingDistributionPoint(**{**parts, **only}), True


def files():
    root = certificate("Lectrix Asked Root", ca=True, days=8000)
    issuer = certificate("Lectrix Asked Issuer", root, ca=True, days=4000, crl_at=ROOT_CRL)
    ada = certificate("Ada Example", issuer, ocsp_at=OCSP, crl_at=CRL)
    short = certificate("Short Example", issuer, days=200, ocsp_at=OCSP, crl_at=CRL)
    clock = certificate("Lectrix Asked Clock", root, uses=[EKU.TIME_STAMPING], ocsp_at=STAMP_OCSP)
    helper = certificate("Lectrix Asked Helper", issuer, uses=[EKU.OCSP_SIGNING])
    stranger = certificate("Lectrix Asked Stranger", issuer)
    stamper = timestamps.DummyTimeStamper(make.asn(clock[0]), make.asn_key(clock[1]), fixed_dt=STAMPED)
    yield "root.der", make.asn(root[0]).dump()

    b = make.base()
    yield "signed.pdf", make.sign(b, signer(ada, issuer, root))
    yield "stamped.pdf", make.sign(b, signer(ada, issuer, root), stamper=stamper)
    yield "short-stamped.pdf", make.sign(b, signer(short, issuer, root), stamper=stamper)

    withdrawn = ocsp.OCSPCertStatus.REVOKED
    yield "good.ocsp", answer(ada, issuer)
    yield "good-sha256.ocsp", answer(ada, issuer, sha=hashes.SHA256())
    yield "helper.ocsp", answer(ada, issuer, by=helper)
    yield "withdrawn-before.ocsp", answer(ada, issuer, status=withdrawn, withdrawn=BEFORE)
    yield "withdrawn-after.ocsp", answer(ada, issuer, status=withdrawn, withdrawn=AFTER)
    # That don't count.
    yield "stranger.ocsp", answer(ada, issuer, by=stranger)
    yield "other.ocsp", answer(stranger, issuer)
    yield "unknown.ocsp", answer(ada, issuer, status=ocsp.OCSPCertStatus.UNKNOWN)
    yield "old.ocsp", answer(ada, issuer, now=NOW - timedelta(days=5))
    yield "busy.ocsp", ocsp.OCSPResponseBuilder.build_unsuccessful(
        ocsp.OCSPResponseStatus.TRY_LATER).public_bytes(serialization.Encoding.DER)
    yield "short.ocsp", answer(short, issuer)
    yield "clock-good.ocsp", answer(clock, root)
    yield "clock-withdrawn.ocsp", answer(clock, root, status=withdrawn, withdrawn=BEFORE)

    yield "root.crl", crl(root)
    yield "root-withdrawn.crl", crl(root, [issuer])
    yield "good.crl", crl(issuer)
    yield "withdrawn.crl", crl(issuer, [ada])
    yield "part.crl", crl(issuer, more=[about_list(CRL)])
    yield "users.crl", crl(issuer, more=[about_list(only_contains_user_certs=True)])
    # That don't count: another part of the list, one of authorities only, one of another's
    # certificates, one signed by another, one out of date, and only the changes to one.
    yield "other-part.crl", crl(issuer, more=[about_list("http://crl.example.test/2.crl")])
    yield "authorities.crl", crl(issuer, more=[about_list(only_contains_ca_certs=True)])
    yield "indirect.crl", crl(issuer, more=[about_list(indirect_crl=True)])
    yield "stranger.crl", crl(issuer, by=stranger)
    yield "old.crl", crl(issuer, now=NOW - timedelta(days=5))
    yield "changes.crl", crl(issuer, more=[(x509.DeltaCRLIndicator(3), True)])
    # It has expired certificates too, from those that expired after 1 January 2026.
    since = x509.UnrecognizedExtension(x509.ObjectIdentifier("2.5.29.60"), b"\x18\x0f20260101000000Z")
    yield "short-covered.crl", crl(issuer, more=[(since, False)])

    # Names a time server: for anyone, and only for those who log in.
    address = b"http://time.example.test/"
    for name, login in ("time-server", b""), ("time-server-login", b"\x01\x01\xff"):
        body = b"\x02\x01\x01\x86" + bytes([len(address)]) + address + login
        extension = x509.UnrecognizedExtension(TIME_SERVER, b"\x30" + bytes([len(body)]) + body)
        yield f"{name}.der", make.asn(certificate("Ada Example", more=[extension])[0]).dump()


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    for name, data in files():
        (OUT / name).write_bytes(data)
        print(name, len(data))
    cert, key = certificate("Lectrix Test Time Server", uses=[EKU.TIME_STAMPING], days=9000)
    (make.OUT / "pfx/time-server.p12").write_bytes(pkcs12.serialize_key_and_certificates(
        b"time server", key, cert, None, serialization.BestAvailableEncryption(b"secret")))
