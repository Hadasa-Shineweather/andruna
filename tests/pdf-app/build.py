"""Builds pdf.apk from src/ with tests/headless-activity/build.py's steps
(aapt2, javac, d8, zipalign, apksigner with a key made for the run), with
assets/pages.pdf stored uncompressed. The PDF is written by this script
(`pages_pdf`): two pages of filled rectangles, no fonts, images or
compression, so its content is Andruna's own and its pixels are known.
The APK is committed so crates/andruna-sysd/tests/pdf_app.rs needs no SDK;
rerun this script only to change the app.

usage: python tests/pdf-app/build.py
"""

import importlib.util
import os
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))


def pages_pdf():
    """Page 1: 200 x 100 points, the left half red, the top right quarter
    blue, the bottom right quarter left unpainted. Page 2: 300 x 400
    points, a green square of 100 points at (100, 150)-(200, 250) (PDF
    coordinates, origin at the bottom left)."""
    page1 = b"1 0 0 rg 0 0 100 100 re f\n0 0 1 rg 100 50 100 50 re f\n"
    page2 = b"0 1 0 rg 100 150 100 100 re f\n"
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 5 0 R >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents 6 0 R >>",
        b"<< /Length %d >>\nstream\n%sendstream" % (len(page1), page1),
        b"<< /Length %d >>\nstream\n%sendstream" % (len(page2), page2),
    ]
    out = bytearray(b"%PDF-1.4\n")
    offsets = []
    for i, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n%s\nendobj\n" % (i, body)
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for o in offsets:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (
        len(objects) + 1, xref)
    return bytes(out)


def main():
    spec = importlib.util.spec_from_file_location(
        "headless_build", os.path.join(HERE, "..", "headless-activity", "build.py"))
    b = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(b)
    scratch = os.path.join(ROOT, "out", "pdf-app")
    os.makedirs(scratch, exist_ok=True)
    work = tempfile.mkdtemp(prefix="pdf-", dir=scratch)
    pdf = os.path.join(work, "pages.pdf")
    with open(pdf, "wb") as f:
        f.write(pages_pdf())
    b.build(os.path.join(HERE, "src"), os.path.join(HERE, "pdf.apk"), "pdf-app",
            extra=[("assets/pages.pdf", pdf)])


if __name__ == "__main__":
    main()
