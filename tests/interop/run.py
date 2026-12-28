"""Cross-renderer interop harness (AGENTS.md section 9).

    python tests/interop/run.py phase0      # labels, outline, merge and highlight written by pdf-cli
    python tests/interop/run.py phase2      # bookmarks edited as the app edits them
    python tests/interop/run.py phase3      # page labels edited as the app edits them
    python tests/interop/run.py phase4      # files combined and pages inserted as the app does it
    python tests/interop/run.py pages       # pages moved, deleted and extracted as the app does it
    python tests/interop/run.py phase4-local  # three real files from the local corpus, combined
    python tests/interop/run.py phase5      # every annotation type on every page geometry; edits; repair
    python tests/interop/run.py phase5-local  # repair on the local corpus files that need it
    python tests/interop/run.py compress    # images, fonts and structure compressed as the app does it
    python tests/interop/run.py forms       # every field type filled in and cleared as the app does it, a form's scripts, and fields Lectrix makes
    python tests/interop/run.py create      # PDFs made of pictures and e-books as the app makes them
    python tests/interop/run.py signatures  # signatures checked by Lectrix and by pyHanko; signed files edited

    python tests/interop/run.py check FILE  # render/visibility checks for one existing file

For every annotation in a checked file, each annotated page is rendered by three
independent engines -- MuPDF (pdf-cli, the same MuPDF build the app uses), PDFium
(pypdfium2) and pdf.js (pdfjs-dist) -- with and without annotations. Inside the
annotation's /Rect the two renders must differ in every engine, otherwise the annotation is
invisible there. Engines are then compared with each other, and diff images are saved for
any failure under target/test-output/interop/.

Structural checks: `qpdf --check` (any warning fails), and for labels/outlines the values
read back by pdf.js and PDFium must equal the expected values.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
OUT = ROOT / "target" / "test-output" / "interop"
SCALE = 2.0

# Visibility: a pixel counts as changed when any channel differs by more than this.
CHANGE_THRESHOLD = 32
# An annotation is visible when at least this share of its /Rect pixels changed (and at
# least MIN_CHANGED_PIXELS).
MIN_CHANGED_SHARE = 0.02
MIN_CHANGED_PIXELS = 20
# Cross-engine tolerance: changed-pixel share may differ by at most this factor, and the
# mean colour of the changed pixels by at most this distance (0-441).
COVERAGE_RATIO_LIMIT = 2.0
COLOR_DISTANCE_LIMIT = 60.0


def exe(name: str) -> str:
    found = shutil.which(name)
    if found:
        return found
    for candidate in [
        Path(os.environ.get("ProgramFiles", "C:/Program Files")).glob("qpdf*/bin/qpdf.exe"),
    ]:
        for path in candidate:
            if name == "qpdf":
                return str(path)
    raise SystemExit(f"{name} not found on PATH")


def pdf_cli() -> str:
    """PDF_CLI, else the debug build (`cargo build -p pdf-cli`), else the release one (CI
    hands this job the release pdf-cli its build job made)."""
    if os.environ.get("PDF_CLI"):
        return os.environ["PDF_CLI"]
    name = "pdf-cli.exe" if os.name == "nt" else "pdf-cli"
    for profile in ("debug", "release"):
        path = ROOT / "target" / profile / name
        if path.exists():
            return str(path)
    raise SystemExit("build pdf-cli first: cargo build -p pdf-cli")


def run(args: list[str], **kw) -> subprocess.CompletedProcess:
    return subprocess.run(args, check=True, capture_output=True, encoding="utf-8", **kw)


# --- engines -----------------------------------------------------------------------------


def render_mupdf(pdf: Path, page: int, annots: bool, out: Path) -> Path:
    args = [pdf_cli(), "render", str(pdf), str(out), "--page", str(page), "--scale", str(SCALE)]
    if not annots:
        args.append("--no-annotations")
    run(args)
    return out


def render_pdfium(pdf: Path, page: int, annots: bool, out: Path) -> Path:
    run([sys.executable, str(HERE / "pdfium_tool.py"), "render", str(pdf), str(page), str(SCALE), "on" if annots else "off", str(out)])
    return out


def render_pdfjs(pdf: Path, page: int, annots: bool, out: Path) -> Path:
    run(["node", str(HERE / "pdfjs_tool.mjs"), "render", str(pdf), str(page), str(SCALE), "on" if annots else "off", str(out)], cwd=HERE)
    return out


ENGINES = {"mupdf": render_mupdf, "pdfium": render_pdfium, "pdfjs": render_pdfjs}


def info_pdfium(pdf: Path) -> dict:
    return json.loads(run([sys.executable, str(HERE / "pdfium_tool.py"), "info", str(pdf)], env={**os.environ, "PYTHONIOENCODING": "utf-8"}).stdout)


def info_pdfjs(pdf: Path) -> dict:
    return json.loads(run(["node", str(HERE / "pdfjs_tool.mjs"), "info", str(pdf)], cwd=HERE).stdout)


# --- geometry (mirrors crates/pdf-core/src/geometry.rs) ---------------------------------


def page_transform(pdf: Path, page_index: int):
    import pypdfium2 as pdfium

    doc = pdfium.PdfDocument(str(pdf))
    page = doc[page_index]
    media = page.get_mediabox()
    crop = page.get_cropbox()
    rotate = page.get_rotation()
    doc.close()
    x0, y0 = max(crop[0], media[0]), max(crop[1], media[1])
    x1, y1 = min(crop[2], media[2]), min(crop[3], media[3])
    w, h = x1 - x0, y1 - y0

    def to_view(x: float, y: float) -> tuple[float, float]:
        # Unrotated view: origin top-left of the visible box, y down.
        u, v = x - x0, y1 - y
        if rotate == 90:
            return h - v, u
        if rotate == 180:
            return w - u, h - v
        if rotate == 270:
            return v, w - u
        return u, v

    view_width = h if rotate in (90, 270) else w
    return to_view, view_width


def rect_to_pixels(pdf: Path, page_index: int, rect: list[float], shape) -> tuple[int, int, int, int]:
    to_view, view_width = page_transform(pdf, page_index)
    # Engines disagree on /UserUnit (MuPDF and pdf.js scale the page by it, PDFium ignores
    # it), so take each render's effective scale from its width.
    scale = shape[1] / view_width
    pts = [to_view(rect[0], rect[1]), to_view(rect[2], rect[1]), to_view(rect[0], rect[3]), to_view(rect[2], rect[3])]
    xs = [p[0] * scale for p in pts]
    ys = [p[1] * scale for p in pts]
    hgt, wid = shape[0], shape[1]
    return (
        max(0, int(min(xs))),
        max(0, int(min(ys))),
        min(wid, int(np.ceil(max(xs)))),
        min(hgt, int(np.ceil(max(ys)))),
    )


# --- checks ------------------------------------------------------------------------------


@dataclass
class Report:
    failures: list[str] = field(default_factory=list)
    passes: list[str] = field(default_factory=list)

    def check(self, ok: bool, message: str) -> bool:
        (self.passes if ok else self.failures).append(message)
        print(("  PASS " if ok else "  FAIL ") + message)
        return ok


def qpdf_check(pdf: Path, report: Report, password: str | None = None) -> None:
    opened = [f"--password={password}"] if password else []
    proc = subprocess.run([exe("qpdf"), "--check", *opened, str(pdf)], capture_output=True, encoding="utf-8")
    # Exit 0: clean. 3: warnings. 2: errors. Any warning fails (section 9).
    detail = (proc.stdout + proc.stderr).strip().splitlines()
    report.check(proc.returncode == 0, f"{pdf.name}: qpdf --check exit {proc.returncode}" + ("" if proc.returncode == 0 else f" ({detail[-1]})"))


def load(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16)


def annotation_checks(pdf: Path, report: Report, work: Path, pages: set[int] | None = None) -> None:
    """`pages` (1-based) limits the checks to annotations on those pages."""
    pdfium_info = info_pdfium(pdf)
    pdfjs_info = info_pdfjs(pdf)
    wanted = lambda a: a["subtype"] not in ("Popup", "Link", "Widget") and (pages is None or a["page"] in pages)
    annots = [a for a in pdfium_info["annotations"] if wanted(a)]
    jsannots = [a for a in pdfjs_info["annotations"] if wanted(a)]
    report.check(len(annots) == len(jsannots), f"{pdf.name}: PDFium sees {len(annots)} annotations, pdf.js {len(jsannots)}")
    for a in jsannots:
        report.check(bool(a.get("hasAppearance")), f"{pdf.name}: pdf.js finds an appearance stream for {a['subtype']} on page {a['page']}")

    renders: dict[tuple[str, int, bool], np.ndarray] = {}
    for page in sorted({a["page"] for a in annots}):
        for name, fn in ENGINES.items():
            for on in (True, False):
                out = work / f"p{page}-{name}-{'on' if on else 'off'}.png"
                renders[(name, page, on)] = load(fn(pdf, page, on, out))

    # Replies (/IRT) are drawn by no engine (ADR 0012): `reply_checks` checks that.
    # PDFium and pdf.js list a page's annotations in the same order.
    replies = {n for n, a in enumerate(jsannots) if a.get("inReplyTo")}
    for n, a in enumerate(annots):
        page = a["page"]
        label = f"{pdf.name}: {a['subtype']} #{n + 1} on page {page}"
        if n in replies:
            print(f"  {label}: a reply, not drawn on the page (see reply_checks)")
            continue
        stats = {}
        region = display_area(pdf, page - 1, a)
        for name in ENGINES:
            on, off = renders[(name, page, True)], renders[(name, page, False)]
            if on.shape != off.shape:
                report.check(False, f"{label}: {name} renders differ in size")
                continue
            x0, y0, x1, y1 = rect_to_pixels(pdf, page - 1, region, on.shape)
            region_on, region_off = on[y0:y1, x0:x1], off[y0:y1, x0:x1]
            changed = np.abs(region_on - region_off).max(axis=2) > CHANGE_THRESHOLD
            area = max(1, changed.size)
            share = changed.sum() / area
            mean_color = region_on[changed].mean(axis=0) if changed.any() else np.array([0, 0, 0])
            stats[name] = (share, mean_color, (x0, y0, x1, y1))
            visible = changed.sum() >= MIN_CHANGED_PIXELS and share >= MIN_CHANGED_SHARE
            ok = report.check(visible, f"{label}: visible in {name} ({share:.0%} of /Rect pixels changed)")
            if not ok:
                save_diff(work / f"invisible-{n + 1}-{name}.png", region_on, region_off)

        names = [k for k in ENGINES if k in stats]
        for i in range(len(names)):
            for j in range(i + 1, len(names)):
                (sa, ca, ra), (sb, cb, rb) = stats[names[i]], stats[names[j]]
                ratio = max(sa, sb) / max(min(sa, sb), 1e-9)
                dist = float(np.linalg.norm(ca - cb))
                ok = report.check(
                    min(sa, sb) > 0 and ratio <= COVERAGE_RATIO_LIMIT and dist <= COLOR_DISTANCE_LIMIT,
                    f"{label}: {names[i]} vs {names[j]} agree (coverage ratio {ratio:.2f}, colour distance {dist:.0f})",
                )
                if not ok:
                    a_img = renders[(names[i], page, True)]
                    b_img = renders[(names[j], page, True)]
                    x0, y0, x1, y1 = ra
                    save_diff(work / f"engines-{n + 1}-{names[i]}-{names[j]}.png", a_img[y0:y1, x0:x1], b_img[y0:y1, x0:x1])


def reply_checks(without: Path, with_replies: Path, parents: dict[int, int], report: Report, work: Path) -> None:
    """Replies to the annotations `parents` names (page, 1-based, to object number) are in
    `with_replies`, which is `without` plus those replies (ADR 0012). Every engine draws
    those pages exactly as before; pdf.js links each reply to its parent, and its /Rect has
    no area, so pdf.js's annotation layer gives it no element of its own (one over the
    parent would take the parent's pop-up in Firefox)."""
    js = [a for a in info_pdfjs(with_replies)["annotations"] if a.get("inReplyTo")]
    for page, parent in parents.items():
        found = [a for a in js if a["page"] == page]
        report.check(
            len(found) == 1 and found[0]["inReplyTo"] == f"{parent}R",
            f"{with_replies.name}: pdf.js finds the reply on page {page}, linked to object {parent} (got {[a['inReplyTo'] for a in found]})",
        )
        for a in found:
            x0, y0, x1, y1 = a["rect"]
            report.check(x0 == x1 and y0 == y1, f"{with_replies.name}: the reply on page {page} has a /Rect of no area (got {a['rect']})")
            report.check(bool(a.get("hasAppearance")), f"{with_replies.name}: pdf.js finds the reply's (empty) appearance on page {page}")
        for name, fn in ENGINES.items():
            before = load(fn(without, page, True, work / f"p{page}-{name}-before.png"))
            after = load(fn(with_replies, page, True, work / f"p{page}-{name}-after.png"))
            same_size = before.shape == after.shape
            changed = int((np.abs(after - before).max(axis=2) > CHANGE_THRESHOLD).sum()) if same_size else -1
            ok = report.check(same_size and changed == 0, f"{with_replies.name}: {name} draws page {page} as before the reply ({changed} pixels changed)")
            if not ok and same_size:
                save_diff(work / f"reply-p{page}-{name}.png", after, before)


def display_area(pdf: Path, page_index: int, annot: dict) -> list[float]:
    """Where an annotation may be drawn, in user space: its /Rect, and for a sticky note
    (/Text) on a rotated page also that Rect turned about its upper-left corner. PDF
    32000-1 12.5.6.4 has text annotations behave as if NoRotate were set, which Acrobat and
    MuPDF do (the icon stays upright at that corner); PDFium and pdf.js draw it in /Rect,
    turned with the page. Either is a visible note."""
    x0, y0, x1, y1 = annot["rect"]
    if annot["subtype"] != "Text":
        return [x0, y0, x1, y1]
    import pypdfium2 as pdfium

    doc = pdfium.PdfDocument(str(pdf))
    rotate = doc[page_index].get_rotation()
    doc.close()
    if rotate == 0:
        return [x0, y0, x1, y1]
    import math

    t = math.radians(rotate)
    cos, sin = round(math.cos(t)), round(math.sin(t))
    # Counter-clockwise in user space (y up), about (x0, y1), as MuPDF's fz_rotate.
    pts = [(x - x0, y - y1) for x, y in ((x0, y0), (x1, y0), (x0, y1), (x1, y1))]
    turned = [(x0 + px * cos - py * sin, y1 + px * sin + py * cos) for px, py in pts]
    xs = [p[0] for p in turned] + [x0, x1]
    ys = [p[1] for p in turned] + [y0, y1]
    return [min(xs), min(ys), max(xs), max(ys)]


def save_diff(path: Path, a: np.ndarray, b: np.ndarray) -> None:
    h = max(a.shape[0], b.shape[0])
    pad = lambda img: np.pad(img, ((0, h - img.shape[0]), (0, 0), (0, 0)), constant_values=255)
    a, b = pad(a), pad(b)
    w = min(a.shape[1], b.shape[1])
    diff = 255 - np.clip(np.abs(a[:, :w] - b[:, :w]) * 4, 0, 255)
    strip = np.concatenate([a, b, diff], axis=1).astype(np.uint8)
    Image.fromarray(strip).save(path)
    print(f"       diff image: {path}")


def strip_outline(items, page_key="page"):
    return [(i["title"], i[page_key], strip_outline(i["children"])) for i in items]


def outline_and_label_checks(pdf: Path, report: Report, labels=None, outline=None, pages=None) -> None:
    for engine, data in (("PDFium", info_pdfium(pdf)), ("pdf.js", info_pdfjs(pdf))):
        if pages is not None:
            report.check(data["pages"] == pages, f"{pdf.name}: {engine} counts {data['pages']} pages (expected {pages})")
        if labels is not None:
            got = data["labels"] or []
            report.check(got == labels, f"{pdf.name}: {engine} page labels match" + ("" if got == labels else f" (got {got[:12]}...)"))
        if outline is not None:
            got = strip_outline(data["outline"])
            report.check(got == outline, f"{pdf.name}: {engine} outline matches" + ("" if got == outline else f"\n       got {got}\n       expected {outline}"))


# --- suites ------------------------------------------------------------------------------


def phase0(report: Report) -> None:
    work = OUT / "phase0"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()
    p = lambda name: str(work / name)

    run([cli, "gen", p("base.pdf"), "--pages", "20", "--title", "Base sample"])
    run([cli, "gen", p("second.pdf"), "--pages", "5", "--title", "Second sample"])

    # 1. Page labels.
    run([cli, "labels", "set", p("base.pdf"), p("labels.pdf"), "--rule", "1:roman-lower", "--rule", "5:decimal", "--rule", "18:decimal:A-:1"])
    roman = ["i", "ii", "iii", "iv"]
    expected_labels = roman + [str(n) for n in range(1, 14)] + ["A-1", "A-2", "A-3"]
    print("labels.pdf")
    qpdf_check(work / "labels.pdf", report)
    outline_and_label_checks(work / "labels.pdf", report, labels=expected_labels, pages=20)

    # 2. Outline (3 levels, Unicode titles, open and closed items).
    items = ["0+:1:Front matter", "1:2:Préface — ünïcödé 日本", "0+:5:Chapter 1", "1:6:Section 1.1", "2:7:Deep item", "0:18:Appendix"]
    run([cli, "outline", "set", p("base.pdf"), p("outline.pdf")] + [a for i in items for a in ("--item", i)])
    expected_outline = [
        ("Front matter", 0, [("Préface — ünïcödé 日本", 1, [])]),
        ("Chapter 1", 4, [("Section 1.1", 5, [("Deep item", 6, [])])]),
        ("Appendix", 17, []),
    ]
    print("outline.pdf")
    qpdf_check(work / "outline.pdf", report)
    outline_and_label_checks(work / "outline.pdf", report, outline=expected_outline)

    # 3. Merge (labels file + outline file + plain file).
    run([cli, "merge", p("merged.pdf"), p("labels.pdf"), p("outline.pdf"), p("second.pdf")])
    merged_labels = expected_labels + [str(n) for n in range(1, 21)] + [str(n) for n in range(1, 6)]
    shift = lambda tree, k: [(t, pg + k, shift(c, k)) for t, pg, c in tree]
    merged_outline = [
        ("Base sample", 0, []),
        ("Base sample", 20, shift(expected_outline, 20)),
        ("Second sample", 40, []),
    ]
    print("merged.pdf")
    qpdf_check(work / "merged.pdf", report)
    outline_and_label_checks(work / "merged.pdf", report, labels=merged_labels, outline=merged_outline, pages=45)

    # 4. Highlight with appearance stream, on normal, rotated, cropped and UserUnit pages.
    variants = {
        "normal": [],
        "rot90": ["--rotate", "90"],
        "rot180": ["--rotate", "180"],
        "rot270": ["--rotate", "270"],
        "crop": ["--crop", "100,150,500,700"],
        "crop-rot90": ["--crop", "100,150,500,700", "--rotate", "90"],
        "userunit": ["--user-unit", "2"],
    }
    for name, extra in variants.items():
        src, dst = p(f"gen-{name}.pdf"), work / f"highlight-{name}.pdf"
        run([cli, "gen", src, "--pages", "2"] + extra)
        run([cli, "annot", "markup", src, str(dst), "--page", "1", "--text", "quick brown fox", "--opacity", "0.6", "--author", "Lectrix Harness", "--note", "Harness note"])
        print(dst.name)
        qpdf_check(dst, report)
        case = work / name
        case.mkdir(exist_ok=True)
        annotation_checks(dst, report, case)


def assemble_pdf(objects: list[str]) -> bytes:
    """A PDF written by hand (objects 1..n, classic xref), not by MuPDF."""
    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out += f"{i} 0 obj\n{body}\nendobj\n".encode("latin-1")
    xref = len(out)
    out += f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode()
    for o in offsets:
        out += f"{o:010} 00000 n \n".encode()
    out += f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return bytes(out)


def outline_fixture() -> bytes:
    """Six pages and a three-level outline written by another "app": explicit, named (via a
    name tree) and action targets, a UTF-16 title. Same fixture as
    crates/pdf-core/tests/outline.rs; outline items are objects 11 to 21."""
    page = "<< /Type /Page /Parent 2 0 R /Resources << >> >>"
    return assemble_pdf([
        "<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R /Names << /Dests 4 0 R >> >>",
        "<< /Type /Pages /Kids [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R] /Count 6 /MediaBox [0 0 612.000 792] >>",
        "<< /Type /Outlines /First 11 0 R /Last 21 0 R /Count 7 >>",
        "<< /Names [(chap2) [6 0 R /FitH 700.50] (intro) << /D [5 0 R /XYZ 72.000 720 0] >>] >>",
        page, page, page, page, page, page,
        "<< /Title (Part I) /Parent 3 0 R /First 12 0 R /Last 16 0 R /Next 17 0 R /Count 3 /Dest [5 0 R /XYZ 72.000 720.0 null] >>",
        "<< /Title (Chapter 1) /Parent 11 0 R /First 13 0 R /Last 14 0 R /Next 15 0 R /Count -2 /Dest (intro) >>",
        "<< /Title (Section 1.1) /Parent 12 0 R /Next 14 0 R /A << /S /GoTo /D (chap2) >> >>",
        "<< /Title (Section 1.2) /Parent 12 0 R /Prev 13 0 R /A << /S /URI /URI (https://example.org/a%20b) >> >>",
        "<< /Title (Chapter 2) /Parent 11 0 R /Prev 12 0 R /Next 16 0 R /Dest [6 0 R /Fit] /C [0.000 0 1] /F 3 /Foo /Bar >>",
        "<< /Title (Chapter 3) /Parent 11 0 R /Prev 15 0 R /A << /S /GoToR /F (other.pdf) /D [0 /Fit] >> >>",
        "<< /Title (Part II) /Parent 3 0 R /Prev 11 0 R /Next 20 0 R /First 18 0 R /Last 19 0 R /Count -2 /Dest [7 0 R /XYZ null 500.25 null] >>",
        "<< /Title (Chapter 4) /Parent 17 0 R /Next 19 0 R /A << /S /JavaScript /JS (app.alert\\(1\\)) >> >>",
        "<< /Title (Chapter 5) /Parent 17 0 R /Prev 18 0 R /Dest [8 0 R /FitR 10 20 300.5 400] >>",
        "<< /Title <FEFF041F04400438043B043E04360435043D04380435> /Parent 3 0 R /Prev 17 0 R /Next 21 0 R /Dest [9 0 R /XYZ 0 792 0] >>",
        "<< /Title (Index) /Parent 3 0 R /Prev 20 0 R /Dest [10 0 R /XYZ 0 792 null] >>",
    ])


ANY = object()  # an expected value every engine may read its own way


def matches(got, expected) -> bool:
    if expected is ANY:
        return True
    if isinstance(expected, (list, tuple)):
        return isinstance(got, (list, tuple)) and len(got) == len(expected) and all(matches(g, e) for g, e in zip(got, expected))
    return got == expected


def find_item(items, title):
    for item in items:
        if item["title"] == title:
            return item
        found = find_item(item["children"], title)
        if found:
            return found
    return None


def phase2(report: Report) -> None:
    """Bookmarks edited the way the app edits them (pdf-cli outline edit goes through the
    same session and journal), read back by PDFium (Edge, Chrome) and pdf.js (Firefox)."""
    work = OUT / "phase2"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()
    source, edited = work / "outline-source.pdf", work / "outline-edited.pdf"
    source.write_bytes(outline_fixture())
    ops = [
        "rename:15:Chapter Two",
        "move:19:11:3",
        "delete:21",
        "add:-:1:4:0:100:Nouveau — 新しい",
        "retarget:14:2:36:50",
        "add:12:2:2:0:0:Section 1.3",
        "open:17",
        "open:12",
    ]
    run([cli, "outline", "edit", str(source), str(edited)] + [a for op in ops for a in ("--op", op)])
    print(edited.name)
    qpdf_check(edited, report)
    expected = [
        ("Part I", 0, [
            ("Chapter 1", 0, [("Section 1.1", 1, []), ("Section 1.2", 1, []), ("Section 1.3", 1, [])]),
            ("Chapter Two", 1, []),
            # A GoToR action: PDFium reports the remote file's page index, pdf.js none.
            ("Chapter 3", ANY, []),
            ("Chapter 5", 3, []),
        ]),
        ("Nouveau — 新しい", 3, []),
        ("Part II", 2, [("Chapter 4", None, [])]),
        ("Приложение", 4, []),
    ]
    for engine, data in (("PDFium", info_pdfium(edited)), ("pdf.js", info_pdfjs(edited))):
        items = data["outline"]
        got = strip_outline(items)
        report.check(matches(got, expected), f"{edited.name}: {engine} tree, titles and target pages match" + ("" if matches(got, expected) else f"\n       got {got}\n       expected {expected}"))
        for title, want in (("Part I", True), ("Chapter 1", True), ("Part II", True)):
            item = find_item(items, title)
            report.check(item is not None and item["open"] == want, f"{edited.name}: {engine} shows '{title}' {'expanded' if want else 'collapsed'}")
        # New and retargeted bookmarks: /XYZ left top in user space, null zoom.
        for title, left, top in (("Nouveau — 新しい", 0, 692), ("Section 1.2", 36, 742), ("Section 1.3", 0, 792)):
            item = find_item(items, title)
            view = (item or {}).get("view") or []
            ok = len(view) >= 2 and abs(view[0] - left) < 0.01 and abs(view[1] - top) < 0.01
            report.check(ok, f"{edited.name}: {engine} puts '{title}' at {left},{top} (got {view[:2]})")


def labels_fixture() -> bytes:
    """Twelve pages with labels written by another "app": a number tree with /Kids and
    /Limits, a /Type key and a UTF-16BE prefix ("Äh-"). Same fixture as
    crates/pdf-core/tests/labels.rs."""
    page = "<< /Type /Page /Parent 2 0 R /Resources << >> >>"
    kids = " ".join(f"{6 + i} 0 R" for i in range(12))
    return assemble_pdf([
        "<< /Type /Catalog /Pages 2 0 R /PageLabels 3 0 R >>",
        f"<< /Type /Pages /Kids [{kids}] /Count 12 /MediaBox [0 0 612.000 792] >>",
        "<< /Kids [4 0 R 5 0 R] >>",
        "<< /Limits [0 4] /Nums [0 << /Type /PageLabel /P (Cover) >> 1 << /S /r >>  4 << /S /D /St 1 >>] >>",
        "<< /Limits [9 11] /Nums [9 << /S /A /P <FEFF00C40068002D> /St 3 >> 11 << /S /D /P (Index ) /St 120 >>] >>",
    ] + [page] * 12)


def label_checks(pdf: Path, report: Report, expected: list[str] | None) -> None:
    """Both engines read `expected` (None: the file has no labels)."""
    for engine, data in (("PDFium", info_pdfium(pdf)), ("pdf.js", info_pdfjs(pdf))):
        got = data["labels"]
        if expected is None:
            # pdf.js reports no labels as null, PDFium as an empty label per page.
            ok = got is None or all(label == "" for label in got)
            report.check(ok, f"{pdf.name}: {engine} finds no page labels" + ("" if ok else f" (got {got[:12]})"))
        else:
            detail = "" if got == expected else f"\n       got      {got}\n       expected {expected}"
            report.check(got == expected, f"{pdf.name}: {engine} page labels match{detail}")


def phase3(report: Report) -> None:
    """Page labels set the way the app sets them (pdf-cli labels edit goes through the same
    session and journal), read back by PDFium (Edge, Chrome) and pdf.js (Firefox). The
    expected labels are written out here, not computed with Lectrix's code."""
    work = OUT / "phase3"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()

    # 1. A document without labels: roman front matter, arabic body, an appendix lettered
    # from Y past Z, and an index labeled with a non-ASCII prefix only.
    base, made = work / "base.pdf", work / "app-labels.pdf"
    run([cli, "gen", str(base), "--pages", "30"])
    rules = ["1:roman-lower", "5:decimal", "20:letters-upper:Anhang :25", "28:none:Índice"]
    run([cli, "labels", "edit", str(base), str(made)] + [a for r in rules for a in ("--rule", r)])
    expected = (
        ["i", "ii", "iii", "iv"]
        + [str(n) for n in range(1, 16)]
        + ["Anhang " + x for x in ("Y", "Z", "AA", "BB", "CC", "DD", "EE", "FF")]
        + ["Índice"] * 3
    )
    print(made.name)
    qpdf_check(made, report)
    label_checks(made, report, expected)

    # 2. Labels another app wrote, as they are, and after the app moves one range.
    source, edited = work / "other-app-labels.pdf", work / "other-app-labels-edited.pdf"
    source.write_bytes(labels_fixture())
    print(source.name)
    label_checks(source, report, ["Cover", "i", "ii", "iii", "1", "2", "3", "4", "5", "Äh-C", "Äh-D", "Index 120"])
    # The panel sends every rule; the decimal range now starts at page 6.
    rules = ["1:none:Cover", "2:roman-lower", "6:decimal", "10:letters-upper:Äh-:3", "12:decimal:Index :120"]
    run([cli, "labels", "edit", str(source), str(edited)] + [a for r in rules for a in ("--rule", r)])
    print(edited.name)
    qpdf_check(edited, report)
    label_checks(edited, report, ["Cover", "i", "ii", "iii", "iv", "1", "2", "3", "4", "Äh-C", "Äh-D", "Index 120"])

    # 3. "Remove all labels."
    removed = work / "labels-removed.pdf"
    run([cli, "labels", "edit", str(source), str(removed)])
    print(removed.name)
    qpdf_check(removed, report)
    label_checks(removed, report, None)


def links_fixture() -> bytes:
    """Three text pages written by another "app", with links on page 1: an explicit
    destination to page 3, a GoTo action to the named destination "chap2" (page 2, in a
    name tree), and a web link."""
    def content(n: int) -> str:
        text = f"BT /F1 24 Tf 72 720 Td (Linked page {n}) Tj ET BT /F1 12 Tf 72 690 Td (The quick brown fox jumps over the lazy dog on page {n}.) Tj ET"
        return f"<< /Length {len(text)} >>\nstream\n{text}\nendstream"

    def link(y: int, target: str) -> str:
        return f"<< /Type /Annot /Subtype /Link /Rect [72 {y} 300 {y + 20}] /Border [0 0 0] {target} >>"

    page = "<< /Type /Page /Parent 2 0 R /Contents {} 0 R {}>>"
    return assemble_pdf([
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests 3 0 R >> >>",
        "<< /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 /MediaBox [0 0 612 792] /Resources << /Font << /F1 10 0 R >> >> >>",
        "<< /Names [(chap2) [5 0 R /XYZ 0 792 null]] >>",
        page.format(7, "/Annots [11 0 R 12 0 R 13 0 R] "),
        page.format(8, ""),
        page.format(9, ""),
        content(1),
        content(2),
        content(3),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        link(600, "/Dest [6 0 R /XYZ 0 792 null]"),
        link(570, "/A << /S /GoTo /D (chap2) >>"),
        link(540, "/A << /S /URI /URI (https://example.org/) >>"),
    ])


def link_checks(pdf: Path, report: Report, expected: list) -> None:
    """Both engines find the links of `pdf` as (page, target) pairs: `page` 1-based, the
    target a 0-based page index or the web address."""
    for engine, data in (("PDFium", info_pdfium(pdf)), ("pdf.js", info_pdfjs(pdf))):
        got = sorted(((l["page"], l["uri"] if l["uri"] else l["target"]) for l in data["links"]), key=str)
        want = sorted(expected, key=str)
        report.check(got == want, f"{pdf.name}: {engine} links lead to the right pages" + ("" if got == want else f"\n       got      {got}\n       expected {want}"))


def phase4(report: Report) -> None:
    """Combining files and inserting pages the way the app does it (pdf-cli merge and
    insert run the same engine; insert goes through the session and journal). Three
    sources: one with an outline, one with labels, one with a highlight and links."""
    work = OUT / "phase4"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()
    p = lambda name: str(work / name)

    run([cli, "gen", p("outline-base.pdf"), "--pages", "6", "--title", "Outline sample"])
    items = ["0+:1:Front", "1:2:Preface", "0:3:Chapter", "1:5:Section"]
    run([cli, "outline", "set", p("outline-base.pdf"), p("outline.pdf")] + [a for i in items for a in ("--item", i)])
    run([cli, "gen", p("labels-base.pdf"), "--pages", "5", "--title", "Labels sample"])
    run([cli, "labels", "set", p("labels-base.pdf"), p("labels.pdf"), "--rule", "1:roman-lower", "--rule", "3:decimal"])
    (work / "links.pdf").write_bytes(links_fixture())
    run([cli, "annot", "markup", p("links.pdf"), p("annotated.pdf"), "--page", "1", "--text", "quick brown fox", "--opacity", "0.6", "--author", "Lectrix Harness", "--note", "Harness note"])
    sources = [p("outline.pdf"), p("labels.pdf"), p("annotated.pdf")]

    # 1. Everything, in order, with the default options.
    merged = work / "merged.pdf"
    run([cli, "merge", str(merged)] + sources)
    print(merged.name)
    qpdf_check(merged, report)
    outline_and_label_checks(
        merged,
        report,
        pages=14,
        labels=[str(n) for n in range(1, 7)] + ["i", "ii", "1", "2", "3"] + ["1", "2", "3"],
        outline=[
            ("Outline sample", 0, [("Front", 0, [("Preface", 1, [])]), ("Chapter", 2, [("Section", 4, [])])]),
            ("Labels sample", 6, []),
            ("annotated", 11, []),
        ],
    )
    link_checks(merged, report, [(12, 13), (12, 12), (12, "https://example.org/")])
    case = work / "merged"
    case.mkdir(exist_ok=True)
    annotation_checks(merged, report, case)

    # 2. Picked pages: the annotated page turned and first, a page its link leads to, two
    # outline pages and one labeled page. The link to the page left out goes; a bookmark
    # whose page is gone stays as a heading when it has children.
    picked = work / "picked.pdf"
    run([cli, "merge", str(picked)] + sources + ["--pages", "3:1@90,3:3,1:2-3,2:4"])
    print(picked.name)
    qpdf_check(picked, report)
    outline_and_label_checks(
        picked,
        report,
        pages=5,
        labels=["1", "3", "2", "3", "2"],
        outline=[
            ("annotated", 0, []),
            ("Outline sample", 2, [("Front", None, [("Preface", 2, [])]), ("Chapter", 3, [])]),
            ("Labels sample", 4, []),
        ],
    )
    link_checks(picked, report, [(1, 1), (1, "https://example.org/")])
    case = work / "picked"
    case.mkdir(exist_ok=True)
    annotation_checks(picked, report, case)

    # 3. Inserting the annotated file before page 3 of the labeled one: the inserted pages
    # (no labels of their own) continue the roman numbering, and links still work.
    inserted = work / "inserted.pdf"
    run([cli, "insert", p("labels.pdf"), str(inserted), "--from", p("annotated.pdf"), "--at", "3"])
    print(inserted.name)
    qpdf_check(inserted, report)
    outline_and_label_checks(
        inserted,
        report,
        pages=8,
        labels=["i", "ii", "iii", "iv", "v", "1", "2", "3"],
        outline=[("annotated", 2, [])],
    )
    link_checks(inserted, report, [(3, 4), (3, 3), (3, "https://example.org/")])
    case = work / "inserted"
    case.mkdir(exist_ok=True)
    annotation_checks(inserted, report, case)


def pages(report: Report) -> None:
    """Pages moved, deleted and extracted the way the app does it (pdf-cli pages move,
    delete and extract go through the same session), in a file with an outline, labels,
    links and a highlight. PDFium and pdf.js must find the pages, labels, bookmarks and links where
    they are written out here, and the highlight must still show on its page."""
    work = OUT / "pages"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()
    p = lambda name: str(work / name)

    # The file phase4 combines: six pages with an outline, five with labels (i, ii, 1, 2,
    # 3), and three whose first page has a highlight and links to the other two.
    run([cli, "gen", p("outline-base.pdf"), "--pages", "6", "--title", "Outline sample"])
    items = ["0+:1:Front", "1:2:Preface", "0:3:Chapter", "1:5:Section"]
    run([cli, "outline", "set", p("outline-base.pdf"), p("outline.pdf")] + [a for i in items for a in ("--item", i)])
    run([cli, "gen", p("labels-base.pdf"), "--pages", "5", "--title", "Labels sample"])
    run([cli, "labels", "set", p("labels-base.pdf"), p("labels.pdf"), "--rule", "1:roman-lower", "--rule", "3:decimal"])
    (work / "links.pdf").write_bytes(links_fixture())
    run([cli, "annot", "markup", p("links.pdf"), p("annotated.pdf"), "--page", "1", "--text", "quick brown fox", "--opacity", "0.6", "--author", "Lectrix Harness", "--note", "Harness note"])
    book = work / "book.pdf"
    run([cli, "merge", str(book), p("outline.pdf"), p("labels.pdf"), p("annotated.pdf")])
    labels = [str(n) for n in range(1, 7)] + ["i", "ii", "1", "2", "3"] + ["1", "2", "3"]

    # 1. The last three pages to the front. Labels belong to the positions, so they read
    # as before; bookmarks and links lead to the same pages, which are elsewhere now.
    moved = work / "moved.pdf"
    run([cli, "pages", "move", str(book), str(moved), "--pages", "12-14", "--before", "1"])
    print(moved.name)
    qpdf_check(moved, report)
    outline_and_label_checks(
        moved,
        report,
        pages=14,
        labels=labels,
        outline=[
            ("Outline sample", 3, [("Front", 3, [("Preface", 4, [])]), ("Chapter", 5, [("Section", 7, [])])]),
            ("Labels sample", 9, []),
            ("annotated", 0, []),
        ],
    )
    link_checks(moved, report, [(1, 2), (1, 1), (1, "https://example.org/")])
    case = work / "moved"
    case.mkdir(exist_ok=True)
    annotation_checks(moved, report, case)

    # 2. Three pages deleted from that: the page the link by name leads to, the page of
    # "Preface", and the first labeled page, which "Labels sample" leads to. The link and
    # the two bookmarks go, the numbering closes up, and the rest follows its pages.
    deleted = work / "deleted.pdf"
    run([cli, "pages", "delete", str(moved), str(deleted), "--pages", "2,5,10"])
    print(deleted.name)
    qpdf_check(deleted, report)
    outline_and_label_checks(
        deleted,
        report,
        pages=11,
        labels=["1", "2", "3", "4", "i", "ii", "1", "2", "1", "2", "3"],
        outline=[
            ("Outline sample", 2, [("Front", 2, []), ("Chapter", 3, [("Section", 5, [])])]),
            ("annotated", 0, []),
        ],
    )
    link_checks(deleted, report, [(1, 1), (1, "https://example.org/")])
    case = work / "deleted"
    case.mkdir(exist_ok=True)
    annotation_checks(deleted, report, case)

    # 3. Five pages of the moved file extracted into a new one: the page with the highlight,
    # the page its explicit link leads to, and three in a row from the middle (the last
    # page of the first file, and the first two labeled ones). Each keeps the label it had
    # where it was. The link by name goes (its page stayed behind), and so do the bookmarks
    # of the first file, none of whose pages they lead to came along.
    extracted = work / "extracted.pdf"
    run([cli, "pages", "extract", str(moved), str(extracted), "--pages", "1,3,9-11"])
    print(extracted.name)
    qpdf_check(extracted, report)
    outline_and_label_checks(
        extracted,
        report,
        pages=5,
        labels=["1", "3", "1", "2", "3"],
        outline=[("Labels sample", 3, []), ("annotated", 0, [])],
    )
    link_checks(extracted, report, [(1, 1), (1, "https://example.org/")])
    case = work / "extracted"
    case.mkdir(exist_ok=True)
    annotation_checks(extracted, report, case)


LOCAL_CORPUS = ROOT / "tests" / "local-corpus" / "files"


def qpdf_status(pdf: Path) -> int:
    """qpdf --check exit code: 0 clean, 3 warnings, 2 errors."""
    return subprocess.run([exe("qpdf"), "--check", str(pdf)], capture_output=True).returncode


def phase4_local(report: Report) -> None:
    """Combines three real files from the git-ignored local corpus (tests/local-corpus):
    one with an outline and links, one with page labels, bookmarks, many links and rotated
    pages, one with highlights made by another app. What each engine reads in the result
    must equal what it reads in the sources, moved to the pages' new places."""
    names = ["08-calibre-made.pdf", "24-rotated-some.pdf", "03-annot-highlight.pdf"]
    sources = [LOCAL_CORPUS / n for n in names]
    if not all(f.exists() for f in sources):
        print(f"local corpus not found in {LOCAL_CORPUS}; skipping")
        return
    work = OUT / "phase4-local"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    out = work / "combined.pdf"
    run([pdf_cli(), "merge", str(out)] + [str(f) for f in sources])
    print(out.name)
    # Not worse than the worst source (some real files already have qpdf warnings).
    worst = max(qpdf_status(f) for f in sources)
    got = qpdf_status(out)
    order = {0: 0, 3: 1, 2: 2}
    report.check(order.get(got, 2) <= order.get(worst, 2), f"{out.name}: qpdf --check exit {got} (worst source: {worst})")

    def shift_tree(items, offset):
        return [(i["title"], None if i["page"] is None else i["page"] + offset, shift_tree(i["children"], offset)) for i in items]

    for engine, read in (("PDFium", info_pdfium), ("pdf.js", info_pdfjs)):
        infos = [read(f) for f in sources]
        result = read(out)
        offsets = []
        total = 0
        for info in infos:
            offsets.append(total)
            total += info["pages"]
        report.check(result["pages"] == total, f"{out.name}: {engine} counts {result['pages']} pages (expected {total})")

        labels = []
        for info in infos:
            own = info["labels"] or []
            # A file without labels is numbered 1, 2, 3... from its first page.
            labels += own if any(own) else [str(n) for n in range(1, info["pages"] + 1)]
        got_labels = result["labels"] or []
        report.check(got_labels == labels, f"{out.name}: {engine} keeps every page's label" + ("" if got_labels == labels else f" (first difference at page {next((i for i, (a, b) in enumerate(zip(got_labels, labels)) if a != b), '?')})"))

        expected_links = sorted(
            ((l["page"] + offsets[k], l["uri"] if l["uri"] else (None if l["target"] is None else l["target"] + offsets[k])) for k, info in enumerate(infos) for l in info["links"]),
            key=str,
        )
        got_links = sorted(((l["page"], l["uri"] if l["uri"] else l["target"]) for l in result["links"]), key=str)
        internal = sum(1 for _, t in expected_links if isinstance(t, int))
        report.check(got_links == expected_links, f"{out.name}: {engine} finds all {len(expected_links)} links ({internal} internal) leading to the same pages as before" + ("" if got_links == expected_links else f" (got {len(got_links)}; first difference {next((a, b) for a, b in zip(got_links + [None] * len(expected_links), expected_links) if a != b)})"))

        # Each source's bookmarks, under a top-level bookmark for the file.
        tops = result["outline"]
        ok = len(tops) == len(infos)
        for k, (top, info) in enumerate(zip(tops, infos)):
            ok = ok and top["page"] == offsets[k] and strip_outline(top["children"]) == shift_tree(info["outline"], offsets[k])
        report.check(ok, f"{out.name}: {engine} nests each file's bookmarks, with their targets moved along")

    case = work / "annotations"
    case.mkdir(exist_ok=True)
    annotation_checks(out, report, case)


# --- Annotations -----------------------------------------------------------------------

MANUAL = ROOT / "target" / "test-output" / "manual" / "phase5"

# Page geometries every annotation type is checked on (AGENTS.md sections 5.1 and 9).
GEOMETRIES = {
    "normal": [],
    "rot90": ["--rotate", "90"],
    "rot180": ["--rotate", "180"],
    "rot270": ["--rotate", "270"],
    "crop": ["--crop", "100,150,500,700"],
    "crop-rot90": ["--crop", "100,150,500,700", "--rotate", "90"],
    "userunit": ["--user-unit", "2"],
}


def list_annotations(pdf: Path) -> list[dict]:
    """`pdf-cli annot list`, parsed: page (1-based), id, subtype, author, text, problems."""
    out = []
    for line in run([pdf_cli(), "annot", "list", str(pdf)]).stdout.splitlines():
        words = line.split()
        if len(words) < 4 or words[1] != "object":
            continue
        author = line.split(' author "', 1)[1].split('"', 1)[0] if ' author "' in line else ""
        text = line.split(' text "', 1)[1].rsplit('"', 1)[0] if ' text "' in line else ""
        problems = line.split(" needs-repair ", 1)[1] if " needs-repair " in line else ""
        # After the text, which may hold the word itself.
        turned = re.search(r'" turned (\d+)(?: |$)', line.rsplit(' text "', 1)[-1])
        turn = int(turned.group(1)) if turned else 0
        out.append({"page": int(words[0][1:]), "id": int(words[2]), "subtype": words[3], "author": author, "text": text, "problems": problems, "turn": turn})
    return out


def annotate_every_type(cli: str, src: Path, work: Path, name: str) -> Path:
    """One annotation of each type on its own page (so no two share a /Rect area), the way
    the app writes them: highlight, underline, strikeout, squiggly over the marker text,
    a sticky note, a drawing, a text box, and an area highlight (Alt-drag)."""
    steps = [
        ["annot", "markup", "--page", "1", "--kind", "highlight", "--text", "quick brown fox", "--opacity", "0.6", "--note", "Highlight note — ünïcödé"],
        ["annot", "markup", "--page", "2", "--kind", "underline", "--text", "quick brown fox", "--color", "0B8043"],
        ["annot", "markup", "--page", "3", "--kind", "strikeout", "--text", "quick brown fox", "--color", "D50000"],
        ["annot", "markup", "--page", "4", "--kind", "squiggly", "--text", "quick brown fox", "--color", "1A73E8"],
        ["annot", "note", "--page", "5", "--at", "120,90", "--text", "Sticky note text"],
        ["annot", "ink", "--page", "6", "--width", "2.5", "--color", "1A73E8", "--opacity", "0.8",
         "--stroke", ";".join(f"{100 + x},{220 + round(25 * __import__('math').sin(x / 12), 2)}" for x in range(0, 200, 2)),
         "--stroke", "120,300;160,340;200,300"],
        ["annot", "text", "--page", "7", "--rect", "72,200,300,210", "--text", "Text box written by Lectrix\nSecond line", "--size", "14", "--color", "C62828"],
        ["annot", "markup", "--page", "8", "--kind", "highlight", "--rect", "60,60,260,160", "--opacity", "0.5"],
    ]
    current = src
    for k, step in enumerate(steps):
        nxt = work / f"{name}-step{k + 1}.pdf"
        # Every command takes INPUT OUTPUT right after the subcommand.
        run([cli, step[0], step[1], str(current), str(nxt)] + step[2:] + ["--author", "Lectrix Harness"])
        current = nxt
    final = work / f"{name}.pdf"
    shutil.copyfile(current, final)
    return final


def phase5(report: Report) -> None:
    """Every annotation type on normal, rotated, cropped and UserUnit pages; edits; and the
    repair command on annotations "another app" wrote with each problem section 5.3 lists.

    Rendered at 4x: strikeouts, underlines and squiggles are lines under 1 pt thick, and at
    2x their anti-aliased edges (which rasterizers spread differently) outweigh the line
    itself in the colour comparison."""
    global SCALE
    SCALE = 4.0
    work = OUT / "phase5"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    shutil.rmtree(MANUAL, ignore_errors=True)
    MANUAL.mkdir(parents=True, exist_ok=True)
    cli = pdf_cli()

    # 1. Every type on every page geometry.
    for name, extra in GEOMETRIES.items():
        src = work / f"gen-{name}.pdf"
        run([cli, "gen", str(src), "--pages", "8"] + extra)
        out = annotate_every_type(cli, src, work, f"types-{name}")
        print(out.name)
        qpdf_check(out, report)
        listed = list_annotations(out)
        report.check(len(listed) == 8 and not any(a["problems"] for a in listed), f"{out.name}: 8 annotations, none needs repair")
        case = work / name
        case.mkdir(exist_ok=True)
        annotation_checks(out, report, case)
        if name in ("normal", "rot90", "crop", "userunit"):
            shutil.copyfile(out, MANUAL / f"types-{name}.pdf")

    # 1b. A text box typed on a page that is turned on screen only (the view rotation, a
    # page's own turn): it carries the page's /Rotate plus the turn, and every engine draws
    # it. One page for each turn, on a page as it is and on one the document rotates.
    for name in ("normal", "rot90"):
        current = work / f"gen-{name}.pdf"
        for k, turn in enumerate((90, 180, 270)):
            nxt = work / f"turned-{name}-step{k + 1}.pdf"
            run([cli, "annot", "text", str(current), str(nxt), "--page", str(k + 1), "--rect", "72,200,300,430", "--turn", str(turn),
                 "--text", f"Typed on a page shown at {turn} degrees\nSecond line", "--size", "14", "--color", "C62828", "--author", "Lectrix Harness"])
            current = nxt
        out = work / f"turned-{name}.pdf"
        shutil.copyfile(current, out)
        print(out.name)
        qpdf_check(out, report)
        listed = list_annotations(out)
        turns = {a["page"]: a["turn"] for a in listed}
        report.check(turns == {1: 90, 2: 180, 3: 270} and not any(a["problems"] for a in listed), f"{out.name}: three text boxes, turned 90, 180 and 270, none needs repair (got {turns})")
        case = work / f"turned-{name}"
        case.mkdir(exist_ok=True)
        annotation_checks(out, report, case)
        shutil.copyfile(out, MANUAL / f"turned-{name}.pdf")

    # 2. Edits on the normal file: recolour and re-note the highlight, turn the underline
    # into a highlight and the squiggly into an underline, move the note, resize the
    # drawing, retype the text box, delete the strikeout.
    src = work / "types-normal.pdf"
    ids = {a["subtype"]: a for a in list_annotations(src) if a["page"] != 8}
    edits = [
        ["--page", "1", "--id", str(ids["Highlight"]["id"]), "--color", "FF80AB", "--contents", "Edited note"],
        ["--page", "2", "--id", str(ids["Underline"]["id"]), "--type", "highlight"],
        ["--page", "4", "--id", str(ids["Squiggly"]["id"]), "--type", "underline"],
        ["--page", "5", "--id", str(ids["Text"]["id"]), "--bounds", "300,400,320,420"],
        ["--page", "6", "--id", str(ids["Ink"]["id"]), "--bounds", "80,400,400,560", "--width", "4"],
        ["--page", "7", "--id", str(ids["FreeText"]["id"]), "--contents", "Retyped, and longer: it wraps onto more lines than before in this box", "--size", "16"],
    ]
    current = src
    for k, e in enumerate(edits):
        nxt = work / f"edited-step{k + 1}.pdf"
        run([cli, "annot", "edit", str(current), str(nxt)] + e)
        current = nxt
    edited = work / "edited.pdf"
    run([cli, "annot", "delete", str(current), str(edited), "--page", "3", "--id", str(ids["StrikeOut"]["id"])])
    print(edited.name)
    qpdf_check(edited, report)
    after = list_annotations(edited)
    report.check(len(after) == 7 and not any(a["subtype"] == "StrikeOut" for a in after), f"{edited.name}: the strikeout is gone, 7 annotations left")
    report.check(any(a["text"] == "Edited note" for a in after), f"{edited.name}: the highlight's note was edited")
    retyped = {a["page"]: a["subtype"] for a in after if a["page"] in (2, 4)}
    report.check(retyped == {2: "Highlight", 4: "Underline"}, f"{edited.name}: the underline became a highlight and the squiggly an underline (got {retyped})")
    case = work / "edited"
    case.mkdir(exist_ok=True)
    annotation_checks(edited, report, case)
    shutil.copyfile(edited, MANUAL / "edited.pdf")

    # 2b. Replies to the highlight and the sticky note, as the app writes them: nothing on
    # the page changes, and both parents are still drawn.
    parents = {1: ids["Highlight"]["id"], 5: ids["Text"]["id"]}
    current = src
    for k, (page, parent) in enumerate(parents.items()):
        nxt = work / f"replies-step{k + 1}.pdf"
        run([cli, "annot", "reply", str(current), str(nxt), "--page", str(page), "--to", str(parent), "--text", f"Reply on page {page} — ünïcödé", "--author", "Lectrix Harness"])
        current = nxt
    replied = work / "replies.pdf"
    shutil.copyfile(current, replied)
    print(replied.name)
    qpdf_check(replied, report)
    listed = list_annotations(replied)
    report.check(len(listed) == 10 and not any(a["problems"] for a in listed), f"{replied.name}: 10 annotations (2 of them replies), none needs repair")
    case = work / "replies"
    case.mkdir(exist_ok=True)
    reply_checks(src, replied, parents, report, case)
    annotation_checks(replied, report, case)
    shutil.copyfile(replied, MANUAL / "replies.pdf")

    # 3. Repair: annotations another app wrote with every problem repair fixes.
    broken = work / "problems.pdf"
    broken.write_bytes(problems_fixture())
    before = list_annotations(broken)
    print(broken.name)
    report.check(sum(1 for a in before if a["problems"]) == 8, f"{broken.name}: 8 annotations need repair (got {sum(1 for a in before if a['problems'])})")
    scratch = Report()
    scratch_dir = work / "problems-before"
    scratch_dir.mkdir(exist_ok=True)
    print("  (before repair, for information:)")
    annotation_checks(broken, scratch, scratch_dir)
    print(f"  before repair: {len(scratch.failures)} of {len(scratch.passes) + len(scratch.failures)} checks fail")
    repaired = work / "repaired.pdf"
    log = run([cli, "annot", "repair", str(broken), str(repaired)]).stdout
    print(repaired.name)
    qpdf_check(repaired, report)
    fixed = list_annotations(repaired)
    report.check(not any(a["problems"] for a in fixed), f"{repaired.name}: nothing needs repair any more")
    key = lambda a: (a["page"], a["id"], a["subtype"], a["author"], a["text"])
    report.check(sorted(map(key, fixed)) == sorted(map(key, before)), f"{repaired.name}: same annotations, authors and texts as before")
    report.check(log.count("annotation object") >= 8, f"{repaired.name}: every change is reported with its object number")
    case = work / "repaired"
    case.mkdir(exist_ok=True)
    annotation_checks(repaired, report, case)
    shutil.copyfile(broken, MANUAL / "problems-before-repair.pdf")
    shutil.copyfile(repaired, MANUAL / "problems-repaired.pdf")


def problems_fixture() -> bytes:
    """Annotations "another app" wrote, by hand, each with problems section 5.3 lists.
    Page 1 is upright, page 2 is turned 90 degrees."""
    content = "BT /F1 12 Tf 72 700 Td (Annotations written by another app, with problems.) Tj ET"
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 12 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R] >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        f"<< /Length {len(content)} >>\nstream\n{content}\nendstream",
        # Highlight: quads in the spec's counter-clockwise order, no appearance, no metadata,
        # /Rect smaller than the quads.
        "<< /Type /Annot /Subtype /Highlight /Rect [72 640 120 650] /C [1 0.9 0] /T (Other App) /Contents (Old highlight) /QuadPoints [72 630 300 630 300 660 72 660] >>",
        # Underline: clockwise quads, no appearance.
        "<< /Type /Annot /Subtype /Underline /Rect [72 580 300 610] /C [0 0.6 0] /T (Other App) /F 4 /NM (u-1) /M (D:20200101000000Z) /P 3 0 R /QuadPoints [72 610 300 610 300 580 72 580] >>",
        # Ink: no appearance, /Rect smaller than the strokes.
        "<< /Type /Annot /Subtype /Ink /Rect [100 400 150 450] /C [0 0 1] /T (Other App) /BS << /W 3 >> /InkList [[100 400 180 520 260 400 340 520]] >>",
        # Sticky note: no appearance, no /NM, /M or /P.
        "<< /Type /Annot /Subtype /Text /Rect [400 650 420 670] /C [1 0.8 0] /F 4 /T (Other App) /Contents (A note from another app) >>",
        # Text box: no appearance.
        "<< /Type /Annot /Subtype /FreeText /Rect [72 300 300 340] /F 4 /NM (ft-1) /M (D:20200101000000Z) /P 3 0 R /T (Other App) /DA (/Helv 14 Tf 0.8 0 0 rg) /Contents (Typed by another app) >>",
        # Square: no appearance, no /F.
        "<< /Type /Annot /Subtype /Square /Rect [350 200 500 280] /C [0.6 0 0.6] /NM (sq-1) /M (D:20200101000000Z) /P 3 0 R /T (Other App) /BS << /W 2 >> >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate 90 /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /Annots [13 0 R 14 0 R] >>",
        # Page 2, turned: a highlight in counter-clockwise order with no appearance, and a
        # note without one.
        "<< /Type /Annot /Subtype /Highlight /Rect [72 690 300 715] /C [1 0.9 0] /T (Other App) /F 4 /NM (h-2) /M (D:20200101000000Z) /P 12 0 R /QuadPoints [72 690 300 690 300 715 72 715] >>",
        "<< /Type /Annot /Subtype /Text /Rect [400 500 420 520] /C [0.2 0.6 1] /F 4 /NM (n-2) /M (D:20200101000000Z) /T (Other App) /Contents (Note on a turned page) >>",
    ]
    return assemble_pdf(objects)


def phase5_local(report: Report) -> None:
    """Repair on the real files in the git-ignored local corpus that need it: an Acrobat
    highlight whose /Rect misses its quads, and a stamp without /NM and /P."""
    names = {"01-annot-caret.pdf", "04-annot-stamp.pdf"}
    sources = [LOCAL_CORPUS / n for n in sorted(names)]
    if not all(f.exists() for f in sources):
        print(f"local corpus not found in {LOCAL_CORPUS}; skipping")
        return
    work = OUT / "phase5-local"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True, exist_ok=True)
    for src in sources:
        before = list_annotations(src)
        needing = {a["id"] for a in before if a["problems"]}
        out = work / src.name
        run([pdf_cli(), "annot", "repair", str(src), str(out)])
        print(out.name)
        got, worst = qpdf_status(out), qpdf_status(src)
        order = {0: 0, 3: 1, 2: 2}
        report.check(order.get(got, 2) <= order.get(worst, 2), f"{out.name}: qpdf --check exit {got} (source: {worst})")
        after = list_annotations(out)
        report.check(not any(a["problems"] for a in after), f"{out.name}: nothing needs repair any more ({len(needing)} annotations were repaired)")
        key = lambda a: (a["page"], a["id"], a["subtype"], a["author"], a["text"])
        report.check(sorted(map(key, after)) == sorted(map(key, before)), f"{out.name}: same annotations, authors and texts as before")
        pages = {a["page"] for a in before if a["id"] in needing}
        case = work / src.stem
        case.mkdir(exist_ok=True)
        annotation_checks(out, report, case, pages=pages)


# Compress (section 6.11, ADR 0027): how close each engine's render of a compressed page
# must stay to its own render of the original, in dB of PSNR over the whole page. Lossless
# allows nothing but rounding in an engine's own image scaling.
COMPRESS_CASES = [
    ("lossless", ["--preset", "lossless"], 60.0),
    ("high", ["--preset", "high"], 35.0),
    ("balanced", ["--preset", "balanced"], 32.0),
    ("smallest", ["--preset", "smallest"], 27.0),
    ("jpeg2000", ["--preset", "balanced", "--compression", "jpeg2000"], 30.0),
    # Images only turn grey: the page's colour text and drawings stay, so the floor is low.
    ("grey", ["--preset", "high", "--color-mode", "gray"], 18.0),
    ("bw", ["--preset", "high", "--color-mode", "bw"], 10.0),
]


# The sample form filled in as the app fills it: field, value as pdf-cli takes it, the
# value each engine must read back (a list for choice fields).
FORM_VALUES = [
    ("name", "Ada Lovelace", "Ada Lovelace"),
    ("notes", "Łódź, Иванов Пётр, Αθήνα.\\nA second line that is long enough to wrap.", "Łódź, Иванов Пётр, Αθήνα.\nA second line that is long enough to wrap."),
    ("code", "AB12CD", "AB12CD"),
    ("agree", "on", True),
    ("plain", "on", True),
    ("colour", "3", "Blue"),
    ("country", "de", ["de"]),
    ("langs", "French|Polish", ["French", "Polish"]),
    ("turned", "Turned text", "Turned text"),
    ("address", "10 Downing Street", "10 Downing Street"),
    ("city", "London", "London"),
    ("pin", "1234", "1234"),
]


def field_value_matches(engine: str, got: dict, expected) -> bool:
    if isinstance(expected, bool):
        return got["checked"] == expected
    value = got["value"]
    if isinstance(value, str):
        value = value.replace("\r\n", "\n").replace("\r", "\n")
    if isinstance(expected, list):
        # PDFium reads one value of a field with several (the first).
        if engine == "pdfium":
            return value in expected
        return value == expected
    if isinstance(value, list):
        return value == [expected]
    return value == expected


# Fields Lectrix makes (Prepare form, ADR 0040): every kind on a blank page, as pdf-cli
# forms add takes them (view space, points from the top left), then the values filled in.
MADE_FIELDS = [
    "text:1:72,120,272,142:name",
    "date:1:72,160,172,182:when",
    "checkbox:1:72,200,86,214:agree",
    "radio:1:72,230,86,244:size",
    "radio:1:100,230,114,244:size",
    "combo:1:72,260,222,282:colour:Red|Green|Blue",
    "list:1:72,300,222,360:langs:English|French|Polish",
    "button:1:72,380,144,402:go:Press",
    "signature:1:72,420,252,456:sign",
]
MADE_VALUES = [
    ("name", "Grace Hopper", "Grace Hopper"),
    ("when", "12/09/2026", "12/09/2026"),
    ("agree", "on", True),
    ("colour", "Blue", "Blue"),
    ("langs", "French", ["French"]),
]


def made_fields(report: Report, work: Path) -> None:
    """Every kind of field made as Prepare form makes it, then filled in: qpdf finds nothing
    wrong, PDFium and pdf.js find every field and read the values back (the second radio
    button on), every engine draws each filled value, and draws the button and the
    signature field before anything is filled in."""
    cli = pdf_cli()
    blank = work / "blank.pdf"
    run([cli, "gen-text", str(blank), "--page", "A form made by Lectrix"])
    made = work / "made.pdf"
    run([cli, "forms", "add", str(blank), str(made), *[f"--field={f}" for f in MADE_FIELDS]])
    qpdf_check(made, report)
    filled = work / "made-filled.pdf"
    values = [f"--field={n}={v}" for n, v, _ in MADE_VALUES] + ["--field=size=2"]
    run([cli, "forms", "set", str(made), str(filled), *values])
    qpdf_check(filled, report)

    names = {f.split(":")[3] for f in MADE_FIELDS}
    for engine, info in (("pdfium", info_pdfium(filled)), ("pdfjs", info_pdfjs(filled))):
        found = {f["name"] for f in info["fields"]}
        report.check(names <= found, f"{filled.name}: {engine} finds every field made (missing {sorted(names - found)})")
        for name, _, expected in MADE_VALUES:
            widgets = [f for f in info["fields"] if f["name"] == name]
            got = widgets[0] if widgets else {"value": None, "checked": None}
            report.check(bool(widgets) and field_value_matches(engine, got, expected), f"{filled.name}: {engine} reads {name} as {expected!r} (got {got['value']!r})")
        size = [f for f in info["fields"] if f["name"] == "size"]
        on = [i for i, f in enumerate(size) if f["checked"]]
        report.check(len(size) == 2 and on == [1], f"{filled.name}: {engine} finds the radio group size with its second button on (on: {on})")

    widgets = info_pdfium(filled)["fields"]
    renders = {}
    for engine, fn in ENGINES.items():
        for which, pdf in (("before", made), ("after", filled)):
            renders[(engine, which)] = load(fn(pdf, 1, True, work / f"made-{engine}-{which}.png"))
    for w in widgets:
        if w["name"] in {"go", "sign"}:
            # Drawn before anything is filled in: the button's bevelled grey, the signature
            # field's place (an empty box draws nothing, so only the button must show ink).
            if w["name"] == "go":
                for engine in ENGINES:
                    page = renders[(engine, "before")]
                    x0, y0, x1, y1 = rect_to_pixels(made, 0, w["rect"], page.shape)
                    drawn = (np.abs(page[y0:y1, x0:x1] - 255).max(axis=2) > CHANGE_THRESHOLD).sum()
                    report.check(drawn >= MIN_CHANGED_PIXELS, f"{made.name}: button go drawn in {engine}")
            continue
        if w["name"] == "size" and not w["checked"]:
            continue
        for engine in ENGINES:
            before, after = renders[(engine, "before")], renders[(engine, "after")]
            x0, y0, x1, y1 = rect_to_pixels(filled, 0, w["rect"], after.shape)
            changed = np.abs(after[y0:y1, x0:x1] - before[y0:y1, x0:x1]).max(axis=2) > CHANGE_THRESHOLD
            ok = report.check(changed.sum() >= MIN_CHANGED_PIXELS, f"{filled.name}: {w['name']} filled in and drawn in {engine}")
            if not ok:
                save_diff(work / f"made-invisible-{w['name']}-{engine}.png", after[y0:y1, x0:x1], before[y0:y1, x0:x1])


# Formats, a check and calculations made as Prepare form makes them (ADR 0041), then the
# form filled in with its scripts on: what Lectrix calculated must read back everywhere.
CALC_FIELDS = [
    "text:1:72,120,272,142:Price",
    "text:1:72,160,272,182:Qty",
    "text:1:72,200,272,222:Total",
    "text:1:72,240,272,262:Sum",
    "text:1:72,280,272,302:Code",
]
CALC_VALUES = [("Price", "1234.5"), ("Qty", "3"), ("Code", "123abc")]
CALC_EXPECTED = [("Price", "1234.5"), ("Qty", "3"), ("Total", "3703.5"), ("Sum", "1237.5"), ("Code", "123-abc")]


def made_calculations(report: Report, work: Path) -> None:
    """Formats (a number with the separator style 1'234.56 and a currency, a mask), a range
    and calculations (simplified field notation, a sum) made as Prepare form makes them,
    then filled in with the form's scripts on: qpdf finds nothing wrong, PDFium and pdf.js
    read the values Lectrix calculated and put in back, and every engine draws the
    formatted and calculated fields."""
    cli = pdf_cli()
    blank = work / "calc-blank.pdf"
    run([cli, "gen-text", str(blank), "--page", "Formats and calculations made by Lectrix"])
    steps = [
        ("add", [f"--field={f}" for f in CALC_FIELDS]),
        ("format", ["--field=Price=number:2:4:0:€:after-space", "--field=Total=number:2:0:3:$:before", "--field=Code=mask:999-AAA"]),
        ("validate", ["--field=Qty=1..100"]),
        ("calculate", ["--field=Total=notation:Price * Qty", "--field=Sum=sum:Price,Qty"]),
    ]
    current = blank
    for i, (command, args) in enumerate(steps):
        nxt = work / f"calc-{i}-{command}.pdf"
        run([cli, "forms", command, str(current), str(nxt), *args])
        current = nxt
    made = current
    qpdf_check(made, report)
    filled = work / "calc-filled.pdf"
    run([cli, "forms", "set", str(made), str(filled), "--scripts", *[f"--field={n}={v}" for n, v in CALC_VALUES]])
    qpdf_check(filled, report)

    for engine, info in (("pdfium", info_pdfium(filled)), ("pdfjs", info_pdfjs(filled))):
        for name, expected in CALC_EXPECTED:
            widgets = [f for f in info["fields"] if f["name"] == name]
            got = widgets[0]["value"] if widgets else None
            report.check(got == expected, f"{filled.name}: {engine} reads {name} as {expected!r} (got {got!r})")

    widgets = info_pdfium(filled)["fields"]
    for engine, fn in ENGINES.items():
        before = load(fn(made, 1, True, work / f"calc-{engine}-before.png"))
        after = load(fn(filled, 1, True, work / f"calc-{engine}-after.png"))
        for w in widgets:
            x0, y0, x1, y1 = rect_to_pixels(filled, 0, w["rect"], after.shape)
            changed = np.abs(after[y0:y1, x0:x1] - before[y0:y1, x0:x1]).max(axis=2) > CHANGE_THRESHOLD
            ok = report.check(changed.sum() >= MIN_CHANGED_PIXELS, f"{filled.name}: {w['name']} drawn in {engine}")
            if not ok:
                save_diff(work / f"calc-invisible-{w['name']}-{engine}.png", after[y0:y1, x0:x1], before[y0:y1, x0:x1])


# The most of a page's pixels a flattened copy may draw otherwise than the form did, in
# one engine: anti-aliasing at the edges of what was drawn in, nothing more.
FLATTENED_DIFFERENT_SHARE = 0.002


def form_data_and_flattened(report: Report, work: Path, filled: Path, cleared: Path, renders: dict) -> None:
    """Form data and the flattened copy (ADR 0044). The filled form's values exported as
    FDF and as XFDF and imported into the cleared form: PDFium and pdf.js read every value
    back. Then a flattened copy of the filled form: neither finds a field in it, and each
    engine draws its pages as it drew the filled form's."""
    cli = pdf_cli()
    for kind in ("fdf", "xfdf"):
        data = work / f"filled.{kind}"
        run([cli, "forms", "export", str(filled), str(data)])
        imported = work / f"imported-{kind}.pdf"
        run([cli, "forms", "import", str(cleared), str(data), str(imported)])
        qpdf_check(imported, report)
        for engine, info in (("pdfium", info_pdfium(imported)), ("pdfjs", info_pdfjs(imported))):
            for name, _, expected in FORM_VALUES:
                widgets = [f for f in info["fields"] if f["name"] == name]
                if name == "colour":
                    on = [w for w in widgets if w["checked"]]
                    report.check(len(on) == 1 and on[0]["value"] == expected, f"{imported.name}: {engine} shows colour on {expected}")
                    continue
                got = widgets[0] if widgets else {"value": None, "checked": None}
                report.check(bool(widgets) and field_value_matches(engine, got, expected), f"{imported.name}: {engine} reads {name} as {expected!r} (got {got['value']!r})")

    flat = work / "flattened.pdf"
    run([cli, "forms", "flatten", str(filled), str(flat)])
    qpdf_check(flat, report)
    for engine, info in (("pdfium", info_pdfium(flat)), ("pdfjs", info_pdfjs(flat))):
        report.check(not info["fields"], f"{flat.name}: {engine} finds no field ({len(info['fields'])})")
    # PDFium draws a form's fields through its form layer (FPDF_FFLDraw, as Chrome and Edge
    # do), which smooths their text otherwise than the same drawing as page content: there,
    # what is outside the fields must match, and each field's ink agree, as between engines.
    widgets = info_pdfium(filled)["fields"]
    for (engine, page, which), before in list(renders.items()):
        if which != "after":
            continue
        after = load(ENGINES[engine](flat, page, True, work / f"flat-p{page}-{engine}.png"))
        if after.shape != before.shape:
            report.check(False, f"{flat.name}: page {page} the same size in {engine}")
            continue
        different = np.abs(after - before).max(axis=2) > CHANGE_THRESHOLD
        where = ""
        if engine == "pdfium":
            where = " outside the fields"
            for w in (w for w in widgets if w["page"] == page):
                x0, y0, x1, y1 = rect_to_pixels(filled, page - 1, w["rect"], after.shape)
                different[y0:y1, x0:x1] = False
                ink = [(img[y0:y1, x0:x1].sum(axis=2) < 450).mean() for img in (after, before)]
                ratio = max(ink) / max(min(ink), 1e-9) if max(ink) > 0 else 1.0
                report.check(ratio <= COVERAGE_RATIO_LIMIT, f"{flat.name}: {w['name']} on page {page} drawn as in the filled form in pdfium (ink ratio {ratio:.2f})")
        share = different.sum() / different.size
        ok = report.check(share <= FLATTENED_DIFFERENT_SHARE, f"{flat.name}: page {page}{where} drawn as the filled form in {engine} ({share:.3%} of pixels differ)")
        if not ok:
            save_diff(work / f"flat-diff-p{page}-{engine}.png", after, before)


# Fill & Sign (ADR 0045): an item of each kind placed as the app places it, in view space
# (the page as shown), on a plain page and on one turned 90 degrees with an offset CropBox.
FILL_SIGN_ITEMS = [
    "text:1:72,72,72,72:14:Jane Doe\\nMain Street 12",
    "check:1:72,140,86,154:14",
    "x:1:110,140,124,154:14",
    "dot:1:150,140,164,154:14",
    "line:1:72,180,272,190:2",
    "roundrect:1:300,170,400,200:2",
]


def signature_png(path: Path) -> None:
    """A dark wave on white paper, as a photographed signature: Lectrix makes the paper
    transparent."""
    import struct
    import zlib

    w, h = 240, 80
    img = np.full((h, w, 3), 250, dtype=np.uint8)
    for x in range(30, 210):
        y = int(h / 2 + np.sin(x / 12) * h / 4)
        img[max(0, y - 2):y + 2, x] = 30
    raw = b"".join(b"\x00" + img[y].tobytes() for y in range(h))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw))
        + chunk(b"IEND", b"")
    )


def fill_sign(report: Report, work: Path) -> None:
    """Fill & Sign items of every kind, a signature from a picture among them, placed
    through `pdf-cli fill-sign add` on a plain page and on a turned one, and without the
    signature, so that they stay in `/fields`, in Acrobat's optional content group (with it
    they move to `/excludedFields`, as Acrobat moves them): qpdf finds nothing wrong,
    Lectrix reads every item back where it was placed, every engine draws each, and the
    engines agree on what each shows. Neither PDFium nor pdf.js finds a field or an
    annotation in them: they are the page's content."""
    cli = pdf_cli()
    picture = work / "signature.png"
    signature_png(picture)
    signed = FILL_SIGN_ITEMS + [f"signature:1:300,230,300,260:30:{picture}"]
    for name, options, items in (
        ("plain", [], signed),
        ("turned", ["--rotate", "90", "--crop", "20,30,590,760"], signed),
        ("unsigned", [], FILL_SIGN_ITEMS),
    ):
        base = work / f"fill-sign-{name}.pdf"
        run([cli, "gen", str(base), "--pages", "1", *options])
        placed = work / f"fill-sign-{name}-placed.pdf"
        run([cli, "fill-sign", "add", str(base), str(placed), *[f"--item={i}" for i in items]])
        qpdf_check(placed, report)
        listed = [json.loads(line) for line in run([cli, "fill-sign", "list", str(placed)]).stdout.splitlines() if line.strip()]
        kinds = sorted(i["kind"] for i in listed)
        report.check(kinds == sorted(i.split(":")[0] for i in items), f"{placed.name}: every item read back ({kinds})")
        for engine, info in (("pdfium", info_pdfium(placed)), ("pdfjs", info_pdfjs(placed))):
            annots = info.get("annots", info.get("annotations", []))
            report.check(not info["fields"] and not annots, f"{placed.name}: {engine} finds no field or annotation")
        _, view_width = page_transform(placed, 0)
        renders = {}
        for engine, fn in ENGINES.items():
            for which, pdf in (("before", base), ("after", placed)):
                renders[(engine, which)] = load(fn(pdf, 1, True, work / f"fill-sign-{name}-{engine}-{which}.png"))
        for item in listed:
            label = f"{placed.name}: {item['kind']}"
            dark = {}
            for engine in ENGINES:
                before, after = renders[(engine, "before")], renders[(engine, "after")]
                k = after.shape[1] / view_width
                x0, y0, x1, y1 = (int(item["rect"][0] * k), int(item["rect"][1] * k), int(np.ceil(item["rect"][2] * k)), int(np.ceil(item["rect"][3] * k)))
                changed = np.abs(after[y0:y1, x0:x1] - before[y0:y1, x0:x1]).max(axis=2) > CHANGE_THRESHOLD
                ok = report.check(changed.sum() >= MIN_CHANGED_PIXELS, f"{label} drawn in {engine}")
                if not ok:
                    save_diff(work / f"fill-sign-{name}-{item['kind']}-{engine}.png", after[y0:y1, x0:x1], before[y0:y1, x0:x1])
                dark[engine] = changed.sum() / max(1, changed.size)
            names = list(dark)
            for i in range(len(names)):
                for j in range(i + 1, len(names)):
                    da, db = dark[names[i]], dark[names[j]]
                    ratio = max(da, db) / max(min(da, db), 1e-9)
                    report.check(min(da, db) > 0 and ratio <= COVERAGE_RATIO_LIMIT, f"{label}: {names[i]} vs {names[j]} agree (ink ratio {ratio:.2f})")


def forms(report: Report) -> None:
    """The sample form (pdf-cli gen-form: every field type, a turned field, a page turned
    90 degrees with an offset CropBox, a field with a widget on each page) filled in as the
    app fills it in. PDFium and pdf.js read every value back; every engine draws every
    filled widget visibly, and the engines agree on what each shows. Then the form is
    cleared, and the engines read the defaults back. Last, the form with scripts is filled
    in with them on, and its calculated values read back and drawn alike. And every kind
    of field made as Prepare form makes it (made_fields), formats and calculations made
    as Prepare form makes them (made_calculations), form data and the flattened copy
    (form_data_and_flattened), and Fill & Sign's items (fill_sign)."""
    work = OUT / "forms"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    made_fields(report, work)
    made_calculations(report, work)
    fill_sign(report, work)
    cli = pdf_cli()
    original = work / "form.pdf"
    run([cli, "gen-form", str(original)])
    filled = work / "filled.pdf"
    run([cli, "forms", "set", str(original), str(filled), *[f"--field={n}={v}" for n, v, _ in FORM_VALUES]])
    qpdf_check(filled, report)

    infos = {"pdfium": info_pdfium(filled), "pdfjs": info_pdfjs(filled)}
    for engine, info in infos.items():
        for name, _, expected in FORM_VALUES:
            widgets = [f for f in info["fields"] if f["name"] == name]
            if not widgets:
                report.check(False, f"{filled.name}: {engine} finds field {name}")
                continue
            got = next((w for w in widgets if w["checked"]), widgets[0]) if isinstance(expected, str) and name == "colour" else widgets[0]
            ok = got["checked"] if name == "colour" else field_value_matches(engine, got, expected)
            if name == "colour":
                ok = ok and got["value"] == expected
            report.check(ok, f"{filled.name}: {engine} reads {name} as {expected!r} (got {got['value']!r})")

    # Visible: each filled widget's pixels change between the form and the filled form.
    filled_names = {n for n, _, _ in FORM_VALUES}
    widgets = [w for w in infos["pdfium"]["fields"] if w["name"] in filled_names]
    renders: dict[tuple[str, int, str], np.ndarray] = {}
    for page in sorted({w["page"] for w in widgets}):
        for engine, fn in ENGINES.items():
            for which, pdf in (("before", original), ("after", filled)):
                renders[(engine, page, which)] = load(fn(pdf, page, True, work / f"p{page}-{engine}-{which}.png"))
    for n, w in enumerate(widgets):
        page = w["page"]
        if w["name"] == "colour" and not w["checked"]:
            continue
        label = f"{filled.name}: {w['name']} on page {page}"
        stats = {}
        for engine in ENGINES:
            before, after = renders[(engine, page, "before")], renders[(engine, page, "after")]
            x0, y0, x1, y1 = rect_to_pixels(filled, page - 1, w["rect"], after.shape)
            a, b = after[y0:y1, x0:x1], before[y0:y1, x0:x1]
            changed = np.abs(a - b).max(axis=2) > CHANGE_THRESHOLD
            share = changed.sum() / max(1, changed.size)
            stats[engine] = (share, (x0, y0, x1, y1))
            ok = report.check(changed.sum() >= MIN_CHANGED_PIXELS, f"{label}: filled value visible in {engine} ({share:.0%} of its pixels changed)")
            if not ok:
                save_diff(work / f"invisible-{n + 1}-{engine}.png", a, b)
        # What the engines draw in the widget agrees: the share of dark pixels (the text or
        # mark) inside the border (2 pt in) is close.
        dark = {}
        inset = int(2 * SCALE)
        for engine, (_, (x0, y0, x1, y1)) in stats.items():
            region = renders[(engine, page, "after")][y0 + inset:y1 - inset, x0 + inset:x1 - inset]
            dark[engine] = (region.sum(axis=2) < 450).sum() / max(1, region.shape[0] * region.shape[1])
        names = list(dark)
        for i in range(len(names)):
            for j in range(i + 1, len(names)):
                da, db = dark[names[i]], dark[names[j]]
                ratio = max(da, db) / max(min(da, db), 1e-9)
                ok = report.check(min(da, db) > 0 and ratio <= COVERAGE_RATIO_LIMIT, f"{label}: {names[i]} vs {names[j]} agree (ink ratio {ratio:.2f})")
                if not ok:
                    (_, ra), (_, rb) = stats[names[i]], stats[names[j]]
                    save_diff(
                        work / f"engines-{n + 1}-{names[i]}-{names[j]}.png",
                        renders[(names[i], page, "after")][ra[1]:ra[3], ra[0]:ra[2]],
                        renders[(names[j], page, "after")][rb[1]:rb[3], rb[0]:rb[2]],
                    )

    cleared = work / "cleared.pdf"
    run([cli, "forms", "clear", str(filled), str(cleared)])
    qpdf_check(cleared, report)
    defaults = {"name": "", "agree": False, "colour": "Green", "country": ["fr"], "city": "", "locked": "Fixed value"}
    for engine, info in (("pdfium", info_pdfium(cleared)), ("pdfjs", info_pdfjs(cleared))):
        for name, expected in defaults.items():
            widgets = [f for f in info["fields"] if f["name"] == name]
            if name == "colour":
                on = [w for w in widgets if w["checked"]]
                ok = len(on) == 1 and on[0]["value"] == expected
                report.check(ok, f"{cleared.name}: {engine} shows colour back on Green")
                continue
            got = widgets[0] if widgets else {"value": None, "checked": None}
            report.check(bool(widgets) and field_value_matches(engine, got, expected), f"{cleared.name}: {engine} reads {name} as {expected!r} (got {got['value']!r})")

    form_data_and_flattened(report, work, filled, cleared, renders)

    # Scripts (ADR 0039): the form with scripts (pdf-cli gen-form --scripts) filled in with
    # them on, as the app does. The values as typed and the calculated ones are read back by
    # PDFium and pdf.js, and every engine draws the formatted and calculated fields, alike.
    scripted = work / "scripts.pdf"
    run([cli, "gen-form", "--scripts", str(scripted)])
    calculated = work / "calculated.pdf"
    run([cli, "forms", "set", str(scripted), str(calculated), "--scripts", "--field=a=1234.5", "--field=b=10"])
    qpdf_check(calculated, report)
    expected_values = {"a": "1234.5", "b": "10", "total": "1244.5", "twice": "2469"}
    infos = {"pdfium": info_pdfium(calculated), "pdfjs": info_pdfjs(calculated)}
    for engine, info in infos.items():
        for name, expected in expected_values.items():
            widgets = [f for f in info["fields"] if f["name"] == name]
            got = widgets[0] if widgets else {"value": None, "checked": None}
            report.check(bool(widgets) and field_value_matches(engine, got, expected), f"{calculated.name}: {engine} reads {name} as {expected!r} (got {got['value']!r})")
    widgets = [w for w in infos["pdfium"]["fields"] if w["name"] in expected_values]
    for page in sorted({w["page"] for w in widgets}):
        for engine, fn in ENGINES.items():
            for which, pdf in (("before", scripted), ("after", calculated)):
                renders[(engine, page, f"scripts-{which}")] = load(fn(pdf, page, True, work / f"scripts-p{page}-{engine}-{which}.png"))
    for w in widgets:
        page = w["page"]
        label = f"{calculated.name}: {w['name']} on page {page}"
        dark = {}
        for engine in ENGINES:
            before, after = renders[(engine, page, "scripts-before")], renders[(engine, page, "scripts-after")]
            x0, y0, x1, y1 = rect_to_pixels(calculated, page - 1, w["rect"], after.shape)
            changed = np.abs(after[y0:y1, x0:x1] - before[y0:y1, x0:x1]).max(axis=2) > CHANGE_THRESHOLD
            report.check(changed.sum() >= MIN_CHANGED_PIXELS, f"{label}: value drawn in {engine}")
            inset = int(2 * SCALE)
            region = after[y0 + inset:y1 - inset, x0 + inset:x1 - inset]
            dark[engine] = (region.sum(axis=2) < 450).sum() / max(1, region.shape[0] * region.shape[1])
        names = list(dark)
        for i in range(len(names)):
            for j in range(i + 1, len(names)):
                da, db = dark[names[i]], dark[names[j]]
                ratio = max(da, db) / max(min(da, db), 1e-9)
                report.check(min(da, db) > 0 and ratio <= COVERAGE_RATIO_LIMIT, f"{label}: {names[i]} vs {names[j]} agree (ink ratio {ratio:.2f})")


def psnr(a: np.ndarray, b: np.ndarray) -> float:
    mse = float(((a.astype(np.float64) - b.astype(np.float64)) ** 2).mean())
    return float("inf") if mse == 0 else 10 * np.log10(255 * 255 / mse)


def compress(report: Report) -> None:
    """The generated sample whose images cover what Compress handles (pdf-cli gen-images:
    Flate photographs and screenshots, grey stored as RGB, black and white stored as grey,
    an image mask, a soft mask, RGB and CMYK JPEG, a palette, a form, a stamp's appearance
    and a tiling pattern), compressed with each preset and some options. Every engine must
    draw each page of the result close to how it draws the original: an engine that reads
    a new image wrongly (CMYK polarity, Group 4, PNG predictors, JPEG 2000) falls far
    below the floor."""
    work = OUT / "compress"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    cli = pdf_cli()
    original = work / "images.pdf"
    run([cli, "gen-images", str(original)])
    pages = info_pdfjs(original)["pages"]
    before = {
        (name, page): load(fn(original, page, True, work / f"original-p{page}-{name}.png"))
        for name, fn in ENGINES.items()
        for page in range(1, pages + 1)
    }
    size = original.stat().st_size
    for case, args, floor in COMPRESS_CASES:
        out = work / f"{case}.pdf"
        run([cli, "compress", str(original), str(out), *args])
        qpdf_check(out, report)
        report.check(out.stat().st_size < size, f"{out.name}: {out.stat().st_size} bytes, smaller than {size}")
        for name, fn in ENGINES.items():
            for page in range(1, pages + 1):
                after = load(fn(out, page, True, work / f"{case}-p{page}-{name}.png"))
                a = before[(name, page)]
                if a.shape != after.shape:
                    report.check(False, f"{out.name}: {name} draws page {page} at another size")
                    continue
                quality = psnr(a, after)
                ok = report.check(quality >= floor, f"{out.name}: {name} page {page} at {quality:.1f} dB (floor {floor})")
                if not ok:
                    save_diff(work / f"diff-{case}-p{page}-{name}.png", a, after)


def blocks(image: np.ndarray, size: int = 16) -> np.ndarray:
    """The mean colour of each `size` x `size` square: what is on a page, without how each
    engine smooths the edges of letters."""
    h, w = image.shape[0] // size * size, image.shape[1] // size * size
    return image[:h, :w].reshape(h // size, size, w // size, size, 3).mean(axis=(1, 3))


# How far the mean colour of a square may be from another engine's, of 255. A picture turned
# or inverted is off by 200 and more; CMYK without a profile, which each engine turns into
# RGB its own way, by up to 27. Text is off by what the weight of letters differs by.
# Pictures may differ in one square of twenty: pdf.js does not smooth the seams between
# colours in an enlarged JPEG, as the others do.
PICTURE_DISTANCE = 40
TEXT_DISTANCE = 48
PICTURE_SHARE = 95


def drawn_alike(pdf: Path, report: Report, work: Path, pages: range, limit: float, share: float = 100) -> None:
    """Every engine draws `pages` (1-based) of `pdf` alike, and draws something: `share`
    percent of the squares of a page are within `limit` of each other."""
    with ThreadPoolExecutor(max_workers=4) as pool:  # (Each render is a process of its own.)
        drawn = {
            (name, page): pool.submit(fn, pdf, page, True, work / f"{pdf.stem}-p{page}-{name}.png")
            for page in pages
            for name, fn in ENGINES.items()
        }
    for page in pages:
        renders = {name: load(drawn[(name, page)].result()) for name in ENGINES}
        base = renders["mupdf"]
        report.check(int(base.min()) < 200, f"{pdf.name}: page {page} is not blank")
        for name in ("pdfium", "pdfjs"):
            other = renders[name]
            # (A page's fraction of a pixel is rounded up by one engine and down by another.)
            if max(abs(base.shape[i] - other.shape[i]) for i in (0, 1)) > 1:
                report.check(False, f"{pdf.name}: {name} draws page {page} at another size ({other.shape} and {base.shape})")
                continue
            h, w = min(base.shape[0], other.shape[0]), min(base.shape[1], other.shape[1])
            a, b = base[:h, :w], other[:h, :w]
            distance = float(np.percentile(np.abs(blocks(a) - blocks(b)).max(axis=2), share))
            if not report.check(distance <= limit, f"{pdf.name}: {name} draws page {page} as MuPDF does (off by {distance:.0f}, at most {limit})"):
                save_diff(work / f"diff-{pdf.stem}-p{page}-{name}.png", a, b)


def names_of(outline) -> list[str]:
    return [name for title, _, children in outline for name in (title, *names_of(children))]


def places_of(outline) -> list:
    return [place for _, page, children in outline for place in (page, *places_of(children))]


# The sample books (pdf-core's testgen::books): their contents, nested ones after the one
# they are under, and the page the first chapter starts on, which has the note's number.
BOOKS = {
    "epub": (["One: The Stairs", "The Wick", "Two: The Harbour", "Notes"], 2),
    "fb2": (["Часть первая", "Лестница", "Гавань", "Часть вторая", "Примечания"], 3),
    "mobi": (["One: The Stairs", "Two: The Harbour", "Notes"], 2),
}


def create(report: Report) -> None:
    """PDFs made of pictures and e-books, as Create PDF makes them (pdf-cli create): every
    kind of picture, each engine drawing it upright and in the same colours, and a book of
    each format, whose bookmarks and links PDFium and pdf.js read alike."""
    work = OUT / "create"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    cli = pdf_cli()

    pictures = sorted((ROOT / "crates/pdf-core/tests/fixtures/pictures").iterdir())
    for name, args in (("pictures", []), ("pictures-a5", ["--paper", "a5", "--margin", "20"])):
        made = work / f"{name}.pdf"
        run([cli, "create", str(made), *map(str, pictures), *args])
        print(made.name)
        qpdf_check(made, report)
        count = info_pdfjs(made)["pages"]
        report.check(count >= len(pictures), f"{made.name}: {count} pages of {len(pictures)} pictures")
        drawn_alike(made, report, work, range(1, count + 1), PICTURE_DISTANCE, PICTURE_SHARE)

    for kind, (titles, first) in BOOKS.items():
        book = work / f"book.{kind}"
        run([cli, "sample-book", kind, str(book)])
        made = work / f"{kind}.pdf"
        run([cli, "create", str(made), str(book)])
        print(made.name)
        qpdf_check(made, report)
        read = {"PDFium": info_pdfium(made), "pdf.js": info_pdfjs(made)}
        count = read["pdf.js"]["pages"]
        for engine, data in read.items():
            outline = strip_outline(data["outline"])
            report.check(names_of(outline) == titles, f"{made.name}: {engine} reads the contents" + ("" if names_of(outline) == titles else f" (got {names_of(outline)})"))
            places = places_of(outline)
            report.check(None not in places and places == sorted(places) and places[0] == first - 1, f"{made.name}: {engine} finds the chapters in order, after the cover ({places})")
        links = {e: sorted(((l["page"], l["uri"] or l["target"]) for l in d["links"]), key=str) for e, d in read.items()}
        report.check(links["PDFium"] == links["pdf.js"], f"{made.name}: PDFium and pdf.js find the same links ({links['PDFium']})")
        # The note's number leads to the notes, at the end, and in the EPUB and the MOBI
        # back from there.
        inside = [(page, to) for page, to in links["pdf.js"] if isinstance(to, int)]
        report.check((first, count - 1) in inside, f"{made.name}: the note's number leads to the note")
        if kind != "fb2":
            report.check((count, first - 1) in inside, f"{made.name}: the note leads back")
            report.check((first, "https://example.com/lamps") in links["pdf.js"], f"{made.name}: the web address is a link")
        drawn_alike(made, report, work, range(1, count + 1), TEXT_DISTANCE)


# Samples pyHanko and Lectrix judge differently, and why.
SIGNATURES_APART = {
    # pyHanko allows no annotation after any signature. The standard does, unless a
    # certification forbids them (ISO 32000-2, 12.8.2.2), and so does Acrobat.
    "annotated": "annotations",
    "certified-3-annotated": "annotations",
    # A new field that shows is no more than an annotation, which this certification allows.
    "certified-3-signed": "annotations",
    # Methods Lectrix can't check, which it says (docs/status/known-gaps.md).
    "p521": "method",
    "pss-long-salt": "method",
}


def hanko(pdf: Path, strict: bool = True) -> list[tuple[str, bool, str]]:
    """Each signature as pyHanko judges it: the field, whether the document is what was
    signed or changed only as allowed, and the kind of change."""
    import logging
    import warnings

    from asn1crypto import x509
    from pyhanko.pdf_utils.reader import PdfFileReader
    from pyhanko.sign.validation import validate_pdf_signature, validate_pdf_timestamp
    from pyhanko_certvalidator import ValidationContext

    # It says at length what is wrong with the samples made to be wrong.
    logging.disable(logging.CRITICAL)
    warnings.filterwarnings("ignore")
    root = x509.Certificate.load((SIGNED / "ca.der").read_bytes())
    found = []
    with pdf.open("rb") as file:
        # (Not strict: it wants `/Encrypt` as an object, which MuPDF writes in place.)
        reader = PdfFileReader(file, strict=strict)
        if reader.encrypted:
            reader.decrypt("open")
        for s in reader.embedded_signatures:
            context = ValidationContext(trust_roots=[root], allow_fetching=False)
            if s.sig_object.get("/Type") == "/DocTimeStamp":
                status = validate_pdf_timestamp(s, context)
                found.append((s.field_name, status.intact and status.valid, ""))
                continue
            status = validate_pdf_signature(s, context)
            level = status.modification_level.name if status.modification_level else ""
            found.append((s.field_name, status.intact and status.valid and bool(status.docmdp_ok), level))
    return found


def lectrix_signatures(cli: str, pdf: Path) -> dict[str, str]:
    """Each signature's field, and what Lectrix says of the document."""
    out = run([cli, "signatures", "list", str(pdf), "--password", "open", "--trust", str(SIGNED / "ca.der")]).stdout
    return dict(re.findall(r'^\S+ name="([^"]*)" .*? document=(\w+)', out, re.M))


SIGNED = ROOT / "crates/pdf-core/tests/signatures"
HOLDS = ("Unchanged", "ChangedAsAllowed")


def signatures(report: Report) -> None:
    """Digital signatures: Lectrix and pyHanko judge every sample alike, a signed file still
    holds after Lectrix fills in a field, the signed version is the file as signed, and what
    Lectrix signs holds for pyHanko."""
    work = OUT / "signatures"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    cli = pdf_cli()

    for pdf in sorted(SIGNED.glob("*.pdf")):
        # (Damaged on purpose, past what pyHanko opens.)
        if pdf.stem == "wrapped":
            continue
        ours = lectrix_signatures(cli, pdf)
        theirs = {name: holds for name, holds, _ in hanko(pdf)}
        apart = SIGNATURES_APART.get(pdf.stem)
        if apart == "method":
            report.check(set(ours.values()) == {"Unchecked"}, f"{pdf.name}: Lectrix says it can't check it")
        elif apart:
            report.check(ours["Signature1"] == "ChangedAsAllowed" and not theirs["Signature1"], f"{pdf.name}: allowed by the standard, not by pyHanko")
        else:
            alike = ours.keys() == theirs.keys() and all((ours[n] in HOLDS) == theirs[n] for n in ours)
            report.check(alike, f"{pdf.name}: Lectrix and pyHanko agree" + ("" if alike else f" (Lectrix {ours}, pyHanko {theirs})"))

    signed = SIGNED / "plain.pdf"
    filled = work / "filled.pdf"
    run([cli, "forms", "set", str(signed), str(filled), "--field", "Name=Ada"])
    qpdf_check(filled, report)
    report.check(filled.read_bytes().startswith(signed.read_bytes()), "filled.pdf: the signed bytes are untouched")
    report.check(hanko(filled) == [("Signature1", True, "FORM_FILLING")], f"filled.pdf: pyHanko finds it filled in, the signature holding {hanko(filled)}")
    report.check(lectrix_signatures(cli, filled) == {"Signature1": "ChangedAsAllowed"}, "filled.pdf: so does Lectrix")

    marked = work / "marked.pdf"
    run([cli, "annot", "markup", str(signed), str(marked), "--rect", "20,30,120,60"])
    qpdf_check(marked, report)
    intact = marked.read_bytes().startswith(signed.read_bytes())
    report.check(intact and lectrix_signatures(cli, marked) == {"Signature1": "ChangedAsAllowed"}, "marked.pdf: a highlight is allowed, the signed bytes untouched")

    version = work / "version.pdf"
    run([cli, "signatures", "version", str(filled), str(version)])
    report.check(version.read_bytes() == signed.read_bytes(), "version.pdf: the signed version is the file as it was signed")

    signing(cli, work, report)


def signing(cli: str, work: Path, report: Report) -> None:
    """Files Lectrix signs (ADR 0052): the bytes before stay, qpdf finds nothing wrong, and
    Lectrix and pyHanko both say the document is what was signed."""
    made = work / "ada.pfx"
    run([cli, "gen-certificate", str(made), "--name", "Ada Example", "--password", "secret"])
    plain, form, both, locked = (work / f"{n}.pdf" for n in ("to-sign", "to-sign-form", "to-sign-field", "to-sign-locked"))
    run([cli, "gen", str(plain), "--pages", "2"])
    run([cli, "gen-form", str(form)])
    run([cli, "forms", "add", str(form), str(both), "--field", "signature:1:300,700,480,740:Buyer"])
    run([exe("qpdf"), "--encrypt", "open", "owner", "256", "--", str(plain), str(locked)])
    field = next(json.loads(line)["id"] for line in run([cli, "forms", "list", str(both)]).stdout.splitlines() if '"Buyer"' in line)

    pfx = SIGNED / "pfx"
    box = ["--box", "1:300,120,520,190", "--reason", "I agree", "--location", "Łódź"]
    cases = [
        ("box", plain, made, box),
        ("invisible", plain, made, []),
        ("rsa", plain, pfx / "windows.p12", box),
        ("p384", plain, pfx / "ec384.p12", box),
        ("field", both, made, ["--field", f"1:{field}"]),
        ("locked", locked, made, [*box, "--password", "open"]),
    ]
    for name, source, certificate, more in cases:
        out = work / f"signed-{name}.pdf"
        run([cli, "sign", str(source), str(out), "--certificate", str(certificate), "--certificate-password", "secret", *more])
        password = "open" if name == "locked" else None
        qpdf_check(out, report, password)
        report.check(out.read_bytes().startswith(source.read_bytes()), f"{out.name}: the signature is appended, the bytes before it untouched")
        ours, theirs = lectrix_signatures(cli, out), hanko(out, strict=name != "locked")
        alone = set(ours.values()) == {"Unchanged"} and [(holds, level) for _, holds, level in theirs] == [(True, "NONE")]
        report.check(alone, f"{out.name}: Lectrix and pyHanko find it signed and unchanged" + ("" if alone else f" (Lectrix {ours}, pyHanko {theirs})"))

    twice = work / "signed-twice.pdf"
    run([cli, "sign", str(work / "signed-field.pdf"), str(twice), "--certificate", str(made), "--certificate-password", "secret"])
    qpdf_check(twice, report)
    theirs = hanko(twice)
    report.check(len(theirs) == 2 and all(holds for _, holds, _ in theirs), f"signed-twice.pdf: pyHanko finds both signatures holding {theirs}")
    ours = lectrix_signatures(cli, twice)
    report.check(len(ours) == 2 and all(state in HOLDS for state in ours.values()), f"signed-twice.pdf: so does Lectrix {ours}")
    certifying(cli, work, form, made, report)
    going_online(cli, work, plain, made, report)


def certifying(cli: str, work: Path, form: Path, made: Path, report: Report) -> None:
    """Certified files (ADR 0053): for pyHanko too they are certified, with what is allowed
    after it; Lectrix makes the changes that are allowed, which hold for both, and refuses
    the others."""
    from pyhanko.pdf_utils.reader import PdfFileReader

    key = ["--certificate", str(made), "--certificate-password", "secret"]

    def refused(*command: str) -> bool:
        return subprocess.run([cli, *command], capture_output=True, encoding="utf-8").returncode != 0

    for level in (1, 2, 3):
        out = work / f"certified-{level}.pdf"
        run([cli, "sign", str(form), str(out), *key, "--certify", str(level), "--box", "1:300,120,520,190"])
        qpdf_check(out, report)
        theirs = hanko(out)
        alone = set(lectrix_signatures(cli, out).values()) == {"Unchanged"} and [(h, k) for _, h, k in theirs] == [(True, "NONE")]
        with out.open("rb") as file:
            found = PdfFileReader(file).embedded_signatures[0]
            certified = found.docmdp_level is not None and found.docmdp_level.value == level
            certified = certified and found.sig_object == PdfFileReader(file).root["/Perms"]["/DocMDP"]
        report.check(alone and certified, f"{out.name}: certified for pyHanko too, allowing {level}" + ("" if alone and certified else f" ({theirs})"))

        # What is made after it: filling in, another signature, a highlight.
        name, value = next((f["name"], "Ada") for f in map(json.loads, run([cli, "forms", "list", str(out)]).stdout.splitlines()) if f.get("kind") == "text" and not f.get("readOnly"))
        field = work / f"certified-{level}-filled.pdf"
        fill = ["forms", "set", str(out), str(field), "--field", f"{name}={value}"]
        mark = work / f"certified-{level}-marked.pdf"
        # (`annot markup` writes to the file without the session, which is what refuses.)
        markup = ["annot", "markup", str(out), str(mark), "--rect", "20,30,120,60"]
        note = ["annot", "note", str(out), str(work / f"certified-{level}-noted.pdf"), "--at", "100,100", "--text", "Hello"]
        if level == 1:
            report.check(refused(*fill), f"{out.name}: filling in is refused")
        else:
            run([cli, *fill])
            qpdf_check(field, report)
            theirs = hanko(field)
            holds = set(lectrix_signatures(cli, field).values()) == {"ChangedAsAllowed"} and theirs[0][1:] == (True, "FORM_FILLING")
            report.check(holds, f"{field.name}: filled in, the certification holds for both" + ("" if holds else f" ({theirs})"))
        if level < 3:
            report.check(refused(*note), f"{out.name}: a note is refused")
            more = ["sign", str(out), str(work / f"certified-{level}-signed.pdf"), *key]
            if level == 1:
                report.check(refused(*more), f"{out.name}: another signature is refused")
        else:
            run([cli, *note])
            run([cli, *markup])
            qpdf_check(mark, report)
            ours = lectrix_signatures(cli, mark)
            report.check(set(ours.values()) == {"ChangedAsAllowed"}, f"{mark.name}: a highlight is allowed")


def going_online(cli: str, work: Path, plain: Path, made: Path, report: Report) -> None:
    """What goes online (ADR 0054), with servers made in Python on this computer, and none
    but them: an issuer's, asked whether it withdrew a certificate, and a time server for
    what Lectrix signs, whose time pyHanko judges."""
    import threading
    from datetime import datetime, timezone
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    sys.path.insert(0, str(SIGNED))
    sys.dont_write_bytecode = True
    import make
    import make_revocation as pki
    from asn1crypto import tsp
    from cryptography.x509 import ocsp
    from pyhanko.pdf_utils.reader import PdfFileReader
    from pyhanko.sign import timestamps
    from pyhanko.sign.validation import validate_pdf_signature
    from pyhanko_certvalidator import ValidationContext

    answers, asked = {}, []

    class Server(BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
            asked.append((self.path, self.headers.get("User-Agent")))
            answer = answers.get(self.path, lambda _: None)(body)
            self.send_response(200 if answer else 503)
            self.end_headers()
            self.wfile.write(answer or b"")

        do_POST = do_GET

        def log_message(self, *_: object) -> None:
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}"

    now = datetime.now(timezone.utc)
    root = pki.certificate("Lectrix Live Root", ca=True, days=8000)
    issuer = pki.certificate("Lectrix Live Issuer", root, ca=True, days=4000)
    ada = pki.certificate("Ada Example", issuer, ocsp_at=f"{url}/ocsp", crl_at=f"{url}/list.crl")
    clock = pki.certificate("Lectrix Live Clock", root, uses=[pki.EKU.TIME_STAMPING])
    trusted = work / "live-root.der"
    trusted.write_bytes(make.asn(root[0]).dump())
    signed = work / "live.pdf"
    signed.write_bytes(make.sign(make.base(), pki.signer(ada, issuer, root)))

    def ocsp_answer(body: bytes, **more: object) -> bytes | None:
        # (The server reads the question, so that a wrong one gets no answer.)
        question = ocsp.load_der_ocsp_request(body)
        return pki.answer(ada, issuer, now=now, **more) if question.serial_number == ada[0].serial_number else None

    def found(*more: str) -> str:
        return run([cli, "signatures", "list", str(signed), "--trust", str(trusted), *more]).stdout

    live = ("--online", "--local")
    withdrawn = {"status": ocsp.OCSPCertStatus.REVOKED, "withdrawn": pki.BEFORE}
    for says, served, expected in [
        ("the issuer's server says it is good", {"/ocsp": ocsp_answer}, "identity=Trusted lookup=Good"),
        ("the issuer's list says so", {"/list.crl": lambda _: pki.crl(issuer, now=now)}, "identity=Trusted lookup=Good"),
        ("the server says it was withdrawn", {"/ocsp": lambda b: ocsp_answer(b, **withdrawn)}, "identity=Revoked"),
        ("the list says it was withdrawn", {"/list.crl": lambda _: pki.crl(issuer, [ada], now=now)}, "identity=Revoked"),
        ("nobody answers", {}, "identity=Trusted lookup=NoAnswer"),
    ]:
        answers.clear()
        answers.update(served)
        out = found(*live)
        report.check(expected in out, f"live.pdf: {says}" + ("" if expected in out else f" ({out.strip()})"))
    report.check({agent for _, agent in asked} == {"Lectrix"}, "live.pdf: Lectrix says no more of itself than its name")
    asked.clear()
    found()
    out = found("--online")
    report.check("lookup=NoAnswer" in out and not asked, "live.pdf: offline, and at a local address, nobody is asked")
    run([cli, "signatures", "list", str(signed), *live])
    report.check(not asked, "live.pdf: nor of a certificate that leads to none that is trusted")

    stamper = timestamps.DummyTimeStamper(make.asn(clock[0]), make.asn_key(clock[1]))
    answers["/stamp"] = lambda body: stamper.request_tsa_response(tsp.TimeStampReq.load(body)).dump()
    out = work / "signed-stamped.pdf"
    sign = [cli, "sign", str(plain), str(out), "--certificate", str(made), "--certificate-password", "secret"]
    run([*sign, "--time-server", f"{url}/stamp"])
    qpdf_check(out, report)
    ours = run([cli, "signatures", "list", str(out), "--trust", str(trusted)]).stdout
    report.check("by=Server(Trusted)" in ours, "signed-stamped.pdf: Lectrix finds the time confirmed by a trusted server" + ("" if "by=Server(Trusted)" in ours else f" ({ours.strip()})"))
    with out.open("rb") as file:
        context = ValidationContext(trust_roots=[make.asn(root[0])], allow_fetching=False)
        s = PdfFileReader(file).embedded_signatures[0]
        status = validate_pdf_signature(s, context, context)
        stamp = status.timestamp_validity
        holds = status.intact and status.valid and stamp is not None and stamp.intact and stamp.valid and stamp.trusted
    report.check(holds, "signed-stamped.pdf: so does pyHanko")
    out.unlink()
    failed = subprocess.run([*sign, "--time-server", f"{url}/nothing"], capture_output=True).returncode != 0
    report.check(failed and not out.exists(), "signed-stamped.pdf: with a time server that fails, no file is written")
    server.shutdown()


def main(argv: list[str]) -> int:
    # Titles in the checks are Unicode; Windows consoles (CI) default to a code page.
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    report = Report()
    if argv[:1] == ["phase0"]:
        phase0(report)
    elif argv[:1] == ["phase2"]:
        phase2(report)
    elif argv[:1] == ["phase3"]:
        phase3(report)
    elif argv[:1] == ["phase4"]:
        phase4(report)
    elif argv[:1] == ["pages"]:
        pages(report)
    elif argv[:1] == ["phase4-local"]:
        phase4_local(report)
    elif argv[:1] == ["phase5"]:
        phase5(report)
    elif argv[:1] == ["phase5-local"]:
        phase5_local(report)
    elif argv[:1] == ["compress"]:
        compress(report)
    elif argv[:1] == ["forms"]:
        forms(report)
    elif argv[:1] == ["create"]:
        create(report)
    elif argv[:1] == ["signatures"]:
        signatures(report)
    elif argv[:1] == ["check"] and len(argv) == 2:
        pdf = Path(argv[1]).resolve()
        work = OUT / "check" / pdf.stem
        work.mkdir(parents=True, exist_ok=True)
        qpdf_check(pdf, report)
        annotation_checks(pdf, report, work)
    else:
        print(__doc__)
        return 2
    print(f"\n{len(report.passes)} passed, {len(report.failures)} failed")
    return 1 if report.failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
