# 0168 - PDF rendering with PDFium in the app process

**Status:** proposed, 2026-12-04

## Context
`android.graphics.pdf.PdfRenderer` (MediaProvider's framework-pdf and
framework-pdf-v, compiled into framework.jar) failed honestly: its
natives, `libpdfclient.so` on PDFium, were not built, so
`PdfProcessor.create` threw `IOException("PDF rendering is not available
yet")` through a `rewrite` in `aosp/framework/sources.toml`. The Java side
was complete; only the native library was missing. Apps that show
invoices, tickets, manuals or statements in their own viewer depend on
it.

Two routes were possible: build AOSP's own `external/pdfium` (BSD-3-Clause)
and MediaProvider's `pdf/framework/libs/pdfClient` (Apache-2.0) as guest
code, or answer PdfDocumentProxy's natives from the host with
Windows.Data.Pdf.

## Decision
- **PDFium, as Android builds it.** `external/pdfium` joins `aosp.lock` at
  the pinned tag. `aosp/modules/pdfium.cmake` builds `libpdfium_static`
  from the `libpdfium-*` modules of its `Android.bp` files through
  blueprint.py (the same sources and flags, `-fexceptions` and hidden
  visibility included), with FreeType, libpng and libjpeg-turbo built
  again from their own `Android.bp` under separate names (`*_pdf`), so the
  framework stage does not depend on the hwui stage's static libraries.
  On x64 libjpeg-turbo uses its portable C routines, as the hwui stage
  does (no NASM in the guest toolchain).
- **libpdfclient as Android builds it.** The guest stage framework builds
  `libpdfclient.so` from MediaProvider's pdfClient sources (fetched by
  `aosp/framework/build.py` at the commit framework.jar's classes come
  from), linked against libpdfium_static, libjnigraphics (the stage's
  own), liblog, libbase, the NDK's ICU (the ART root's libicu.so, as on
  Android) and libz, with its `jni.lds`
  version script. framework-pdf's Java is no longer rewritten:
  `PdfDocumentProxy.loadLibPdf()` loads the library as on Android.
- **No host code.** Rendering, parsing, passwords, text, links, forms and
  annotations are PDFium's, in the app process; nothing crosses to the
  host and no Windows API sees the app's document.
- **Test data stays out.** pdfium's `testing/` directory (a corpus of
  deliberately malformed PDFs, flagged by antivirus software) is excluded
  from the checkout (`exclude` in `aosp.lock`), and pdfClient's
  `testdata/` is never written (`skip` in `sources.toml`). The guest test
  `tests/pdf-app` renders a two-page PDF its build script writes from a
  handful of fill operators.

## Why not Windows.Data.Pdf
It would render pages, but PdfRenderer's API is wider than rendering: at
the pinned tag PdfDocumentProxy also answers text, selection, search,
links, form widgets, annotations, page objects and saving, which
Windows.Data.Pdf does not offer. Its renderer also differs from Android's
in anti-aliasing, color management and font substitution, so the pixels
an app gets would differ from a device's. A host route would need a
WinRT bridge, a document handle protocol and per-call marshaling, more
code than the build glue for PDFium, and still be incomplete.

## Consequences
- PdfRenderer works for apps: open (with or without a password), page
  count and sizes, rendering with clip and matrix in both modes, close,
  and the API 35 additions (text, links, forms, annotations).
- The framework stage compiles about 470 more PDFium sources, plus
  FreeType, libpng and libjpeg-turbo, which lengthens a cold farm
  build of the stage; incremental guest-dev builds are unaffected unless
  those sources change.
- `libpdfclient.so` adds to the ART root (`lib64`); it is loaded only by
  apps that use PdfRenderer.
- THIRD_PARTY_NOTICES lists PDFium and the parts of its `third_party/`
  that are built (AGG 2.3, Little CMS, OpenJPEG, Chromium's `base`
  subset), and MediaProvider's pdfClient.
