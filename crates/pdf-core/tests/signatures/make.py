"""Makes the signed files `tests/signatures.rs` checks (section 6.17).

    python -m venv target/sign-venv
    target/sign-venv/Scripts/python -m pip install pyhanko==0.38.2
    target/sign-venv/Scripts/python crates/pdf-core/tests/signatures/make.py

They are signed by pyHanko (MIT), so Lectrix is checked against another implementation than
its own. The certificates are made here, for these files alone, and their keys are not
kept: making the files again makes new ones, which `ca.der` and `self.der` go with.
"""

import io
from datetime import datetime, timedelta, timezone
from pathlib import Path

from asn1crypto import algos
from asn1crypto import keys as akeys
from asn1crypto import x509 as ax509
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa
from cryptography.x509.oid import ExtendedKeyUsageOID as EKU
from cryptography.x509.oid import NameOID
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.generic import pdf_name as N
from pyhanko.sign import fields, signers, timestamps
from pyhanko.sign.fields import MDPPerm, SigFieldSpec, SigSeedSubFilter
from pyhanko_certvalidator.registry import SimpleCertificateStore

OUT = Path(__file__).parent
START = datetime(2026, 1, 1, tzinfo=timezone.utc)
SIGNED = datetime(2026, 6, 1, 12, 0, tzinfo=timezone.utc)


# ----- certificates -----


def name(cn, org=None):
    parts = [x509.NameAttribute(NameOID.COMMON_NAME, cn)]
    if org:
        parts.append(x509.NameAttribute(NameOID.ORGANIZATION_NAME, org))
    return x509.Name(parts)


def certificate(cn, key, issuer=None, issuer_key=None, ca=False, uses=None, days=730, org=None):
    subject = name(cn, org)
    b = (
        x509.CertificateBuilder()
        .subject_name(subject)
        .issuer_name(issuer.subject if issuer else subject)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(START)
        .not_valid_after(START + timedelta(days=days))
        .add_extension(x509.BasicConstraints(ca=ca, path_length=None), critical=True)
        .add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()), critical=False)
        .add_extension(
            x509.KeyUsage(not ca, not ca, False, False, False, ca, ca, False, False), critical=True
        )
    )
    if uses:
        b = b.add_extension(x509.ExtendedKeyUsage(uses), critical=False)
    return b.sign(issuer_key or key, hashes.SHA256())


def new_rsa():
    return rsa.generate_private_key(65537, 2048)


def asn(cert):
    return ax509.Certificate.load(cert.public_bytes(serialization.Encoding.DER))


def asn_key(key):
    return akeys.PrivateKeyInfo.load(
        key.private_bytes(
            serialization.Encoding.DER, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()
        )
    )


CA_KEY = new_rsa()
CA = certificate("Lectrix Test Root", CA_KEY, ca=True, org="Lectrix tests")
MID_KEY = new_rsa()
MID = certificate("Lectrix Test Issuer", MID_KEY, CA, CA_KEY, ca=True)
TSA_KEY = new_rsa()
TSA = certificate("Lectrix Test Clock", TSA_KEY, CA, CA_KEY, uses=[EKU.TIME_STAMPING])


def signer(cn="Ada Example", key=None, uses=None, salt=None, alone=False, days=730):
    key = key or new_rsa()
    if alone:
        cert, chain = certificate(cn, key, days=days), []
    else:
        cert, chain = certificate(cn, key, MID, MID_KEY, uses=uses, days=days, org="Example"), [MID, CA]
    store = SimpleCertificateStore()
    store.register_multiple([asn(c) for c in chain])
    pss = None
    if salt:
        sha = {"algorithm": "sha384"}
        pss = algos.SignedDigestAlgorithm({"algorithm": "rsassa_pss", "parameters": {
            "hash_algorithm": sha, "salt_length": salt,
            "mask_gen_algorithm": {"algorithm": "mgf1", "parameters": sha}}})
    return signers.SimpleSigner(
        signing_cert=asn(cert), signing_key=asn_key(key), cert_registry=store, signature_mechanism=pss
    )


ADA = signer()
BEN = signer("Ben Example")
STAMPER = timestamps.DummyTimeStamper(asn(TSA), asn_key(TSA_KEY), fixed_dt=SIGNED)


# ----- the document -----


def base(font=b"F"):
    """Two pages, a text field on the first, and a second text field."""
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R 8 0 R] "
        b"/DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 6 0 R >> >> >> >>",
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 200] >>",
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [7 0 R 8 0 R] "
        b"/Resources << /Font << /%s 6 0 R >> >> >>" % font,
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /%s 6 0 R >> >> >>" % font,
        None,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [20 100 120 120] /F 4 /P 3 0 R >>",
        b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (City) /Rect [20 70 120 90] /F 4 /P 3 0 R >>",
    ]
    text = b"BT /%s 14 Tf 20 150 Td (The price is 100 euros.) Tj ET" % font
    objects[4] = b"<< /Length %d >>\nstream\n%s\nendstream" % (len(text), text)
    out, places = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"), []
    for i, body in enumerate(objects):
        places.append(len(out))
        out += b"%d 0 obj\n%s\nendobj\n" % (i + 1, body)
    at = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for p in places:
        out += b"%010d 00000 n \n" % p
    out += b"trailer\n<< /Size %d /Root 1 0 R /ID [<%s> <%s>] >>\nstartxref\n%d\n%%%%EOF\n" % (
        len(objects) + 1, b"11" * 16, b"22" * 16, at,
    )
    return bytes(out)


def sign(data, by=None, field="Signature1", box=(150, 20, 280, 60), stamper=None, spec=None,
         password=None, **meta):
    w = IncrementalPdfFileWriter(io.BytesIO(data))
    if password:
        w.encrypt(password)
    meta.setdefault("subfilter", SigSeedSubFilter.PADES)
    meta.setdefault("md_algorithm", "sha256")
    out = signers.PdfSigner(
        signers.PdfSignatureMetadata(field_name=field, **meta),
        signer=by or ADA,
        timestamper=stamper,
        new_field_spec=spec or SigFieldSpec(field, box=box, on_page=0),
    ).sign_pdf(w)
    return out.getvalue()


def change(data, edit):
    """An incremental save after `edit(writer)`."""
    w = IncrementalPdfFileWriter(io.BytesIO(data))
    edit(w)
    out = io.BytesIO()
    w.write(out)
    return out.getvalue()


def page(w, i=0):
    return w.root["/Pages"]["/Kids"][i]


def update(w, obj):
    w.update_container(obj)


def fill(which, value):
    def edit(w):
        field = w.root["/AcroForm"]["/Fields"][which]
        field[N("/V")] = generic.pdf_string(value)
        look = generic.StreamObject(
            {N("/Type"): N("/XObject"), N("/Subtype"): N("/Form"),
             N("/BBox"): generic.ArrayObject(map(generic.NumberObject, (0, 0, 100, 20)))},
            stream_data=b"BT /Helv 10 Tf 2 5 Td (" + value.encode() + b") Tj ET",
        )
        field[N("/AP")] = generic.DictionaryObject({N("/N"): w.add_object(look)})
        update(w, field)
    return edit


def annotate(w):
    note = generic.DictionaryObject({
        N("/Type"): N("/Annot"), N("/Subtype"): N("/Text"), N("/Contents"): generic.pdf_string("Hm"),
        N("/Rect"): generic.ArrayObject(map(generic.NumberObject, (200, 150, 220, 170))),
    })
    page(w)["/Annots"].append(w.add_object(note))
    update(w, page(w))


def rewrite_text(w):
    page(w, 1)[N("/Contents")] = w.add_object(
        generic.StreamObject(stream_data=b"BT /F 14 Tf 20 150 Td (The price is 900 euros.) Tj ET"))
    update(w, page(w, 1))


def replace_shared_stream(w):
    # The content's own object, which nothing else in the file shows as changed.
    stream = page(w)["/Contents"]
    stream._data = b"BT /F 14 Tf 20 150 Td (The price is 900 euros.) Tj ET"
    stream._encoded_data = None
    update(w, stream)


def time_stamped(data):
    out = io.BytesIO()
    signers.PdfTimeStamper(STAMPER).timestamp_pdf(
        IncrementalPdfFileWriter(io.BytesIO(data)), "sha256", output=out)
    return out.getvalue()


def replace_font(w):
    fonts = page(w)["/Resources"]["/Font"]
    (key,) = fonts.keys()
    font = fonts[key]
    font[N("/BaseFont")] = N("/Symbol")
    update(w, font)


def touch(w):
    update(w, page(w))
    update(w, w.root)


def add_bookmark(w):
    item = w.add_object(generic.DictionaryObject({N("/Title"): generic.pdf_string("Start")}))
    lines = generic.DictionaryObject({N("/Type"): N("/Outlines"), N("/First"): item, N("/Last"): item,
                                      N("/Count"): generic.NumberObject(1)})
    w.root[N("/Outlines")] = w.add_object(lines)
    w.update_root()


def drop_signature(w):
    field = w.root["/AcroForm"]["/Fields"][2]
    del field["/V"]
    update(w, field)


def move_field(w):
    field = w.root["/AcroForm"]["/Fields"][0]
    field[N("/Rect")] = generic.ArrayObject(map(generic.NumberObject, (20, 140, 120, 160)))
    update(w, field)


def add_script(w):
    w.root[N("/OpenAction")] = generic.DictionaryObject(
        {N("/S"): N("/JavaScript"), N("/JS"): generic.pdf_string("app.alert(1)")})
    w.update_root()


def ranges(data):
    at = data.index(b"/ByteRange")
    start, end = data.index(b"[", at), data.index(b"]", at)
    return start, end, [int(n) for n in data[start + 1:end].split()]


def with_range(data, numbers):
    """The signature's range written anew, in the room it has."""
    start, end, _ = ranges(data)
    text = b"[" + b" ".join(b"%d" % n for n in numbers) + b"]"
    assert len(text) <= end + 1 - start
    return data[:start] + text.ljust(end + 1 - start) + data[end + 1:]


def files():
    b = base()
    plain = sign(b, reason="I agree", location="Lodz")
    yield "plain", plain
    yield "pkcs7", sign(b, subfilter=SigSeedSubFilter.ADOBE_PKCS7_DETACHED)
    yield "invisible", sign(b, box=None, spec=SigFieldSpec("Signature1"))
    yield "pss-sha384", sign(b, signer(salt=48), md_algorithm="sha384")
    yield "pss-long-salt", sign(b, signer(salt=206), md_algorithm="sha384")
    yield "p256", sign(b, signer(key=ec.generate_private_key(ec.SECP256R1())))
    yield "p521", sign(b, signer(key=ec.generate_private_key(ec.SECP521R1())), md_algorithm="sha512")
    yield "sha1", sign(b, subfilter=SigSeedSubFilter.ADOBE_PKCS7_DETACHED, md_algorithm="sha1")
    yield "website", sign(b, signer("www.example.com", uses=[EKU.SERVER_AUTH, EKU.CLIENT_AUTH]))
    # (Checked by the clock too, in the app's tests: it must not expire on them.)
    alone = signer("Solo Example", alone=True, days=8000)
    (OUT / "self.der").write_bytes(alone.signing_cert.dump())
    yield "self-signed", sign(b, alone)
    short = signer("Short Example", days=200)
    yield "short", sign(b, short)
    yield "short-stamped", sign(b, short, stamper=STAMPER)
    yield "document-stamp", time_stamped(plain)
    yield "encrypted", sign(encrypted(b), password="open")
    yield "twice", sign(plain, BEN, field="Signature2", box=(150, 80, 280, 120))

    # Changed after, in ways any signature allows.
    yield "filled", change(plain, fill(0, "Ada"))
    yield "annotated", change(plain, annotate)
    yield "touched", change(plain, touch)
    # And in ways none does.
    yield "page-replaced", change(plain, rewrite_text)
    yield "stream-replaced", change(plain, replace_shared_stream)
    yield "font-replaced", change(plain, replace_font)
    # A font under a name that elsewhere leads back to a page or a field.
    yield "font-p-replaced", change(sign(base(b"P")), replace_font)
    yield "font-parent-replaced", change(sign(base(b"Parent")), replace_font)
    yield "bookmarked", change(plain, add_bookmark)
    yield "unsigned-again", change(sign(plain, BEN, field="Signature2", box=(150, 80, 280, 120)), drop_signature)
    yield "field-moved", change(plain, move_field)
    yield "script-added", change(plain, add_script)

    # Certified, with each limit.
    for level, perm in [(1, MDPPerm.NO_CHANGES), (2, MDPPerm.FILL_FORMS), (3, MDPPerm.ANNOTATE)]:
        certified = sign(b, certify=True, docmdp_permissions=perm)
        yield f"certified-{level}", certified
        yield f"certified-{level}-filled", change(certified, fill(0, "Ada"))
        yield f"certified-{level}-annotated", change(certified, annotate)
        # (pyHanko refuses to sign where nothing is allowed.)
        if level > 1:
            yield f"certified-{level}-signed", sign(certified, BEN, field="Signature2", box=(150, 80, 280, 120))
        yield f"certified-{level}-stamped", time_stamped(certified)
    lock = SigFieldSpec("Signature1", box=(150, 20, 280, 60), on_page=0,
                        field_mdp_spec=fields.FieldMDPSpec(fields.FieldMDPAction.INCLUDE, ["Name"]))
    locked = sign(b, spec=lock)
    yield "locked-filled", change(locked, fill(0, "Ada"))
    yield "locked-other-filled", change(locked, fill(1, "Lodz"))

    # Damaged and forged.
    yield "altered", plain.replace(b"100 euros", b"900 euros")
    start, end, r = ranges(plain)
    # The range stops early, so what follows could be anything.
    yield "short-range", with_range(plain, [r[0], r[1], r[2], r[3] - 40])
    # A wrapped signature: the second part moved on, and something else put in the gap.
    extra = b" /Evil (more, and nothing signed) "
    moved = plain[:r[2]] + extra + plain[r[2]:]
    yield "wrapped", with_range(moved, [r[0], r[1], r[2] + len(extra), r[3]])
    # The signed revision whole, with a value that isn't in it swapped in after.
    yield "no-range", plain[:start] + b"[]".ljust(end + 1 - start) + plain[end + 1:]


def encrypted(data):
    from pyhanko.pdf_utils.reader import PdfFileReader
    from pyhanko.pdf_utils.writer import copy_into_new_writer

    w = copy_into_new_writer(PdfFileReader(io.BytesIO(data)))
    w.encrypt(owner_pass="owner", user_pass="open")
    out = io.BytesIO()
    w.write(out)
    return out.getvalue()


if __name__ == "__main__":
    (OUT / "ca.der").write_bytes(asn(CA).dump())
    for stem, data in files():
        (OUT / f"{stem}.pdf").write_bytes(data)
        print(stem, len(data))
