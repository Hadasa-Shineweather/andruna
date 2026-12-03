#!/usr/bin/env python3
"""Render docs/release/RELEASE_NOTES-*.md into the site's changelog pages.

Usage (from anywhere in the repository):

    python site/tools/build_changelog.py

For every version there are two files: RELEASE_NOTES-<version>.md (English)
and RELEASE_NOTES-<version>.he.md (Hebrew). Each language's notes are
rendered, newest version first, between the markers

    <!-- changelog:start --> and <!-- changelog:end -->

of site/en/changelog/index.html and site/changelog/index.html. The rest of
those pages is written by hand and kept as it is.

Each version is laid out like a release entry: its tag and date beside a
box headed "Andruna <version>", with a pre-release label when the version
has a pre-release part. The date comes from the English notes' line
"Released on YYYY-MM-DD"; without it the entry says it is not released yet.

What the renderer does with the notes:

- drops the notes' own title, HTML comments (source notes) and the
  <div dir="rtl"> wrapper;
- drops a leading draft notice (a paragraph that starts with **Draft.** or
  **טיוטה.**) and prints a warning, because the site shows a version once
  its notes are final;
- drops the "Download" section, which the download page shows with the
  real file name, size and SHA-256;
- rewrites relative links into links to the file on GitHub.

Only the Markdown the release notes use is supported: headings, paragraphs,
bullet lists with continuation lines, tables, bold, code spans and links.
Standard library only.
"""

from __future__ import annotations

import argparse
import html
import posixpath
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NOTES_DIR = ROOT / "docs" / "release"
PAGES = {
    "en": ROOT / "site" / "en" / "changelog" / "index.html",
    "he": ROOT / "site" / "changelog" / "index.html",
}
START = "<!-- changelog:start -->"
END = "<!-- changelog:end -->"
DEFAULT_REPO = "abaye123/andruna"
DRAFT_MARKERS = ("**Draft.**", "**טיוטה.**")
SKIPPED_SECTIONS = {"download", "הורדה"}
NOTES_NAME = re.compile(r"^RELEASE_NOTES-(?P<version>[0-9][0-9A-Za-z.+-]*?)(?P<he>\.he)?\.md$")


def repo_slug() -> str:
    """owner/repo from `git remote get-url origin`, or the default."""
    try:
        url = subprocess.run(
            ["git", "-C", str(ROOT), "remote", "get-url", "origin"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return DEFAULT_REPO
    match = re.search(r"github\.com[:/]([^/]+)/([^/]+?)(?:\.git)?/?$", url)
    return f"{match.group(1)}/{match.group(2)}" if match else DEFAULT_REPO


def version_key(version: str):
    """Sort key for semantic versions: a pre-release sorts before its release."""
    core, _, pre = version.partition("-")
    numbers = tuple(int(p) if p.isdigit() else 0 for p in core.split("."))
    if not pre:
        return (numbers, 1, ())
    parts = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split("."))
    return (numbers, 0, parts)


def slug(text: str) -> str:
    return re.sub(r"[^0-9a-z]+", "-", text.lower()).strip("-")


class Inline:
    """Inline Markdown: code spans, bold and links, on escaped text."""

    LINK = re.compile(r"\[([^\]]+)\]\(([^)\s]+)\)")
    CODE = re.compile(r"`([^`]+)`")
    BOLD = re.compile(r"\*\*(.+?)\*\*")

    def __init__(self, repo: str, notes_path: str):
        self.repo = repo
        self.base = posixpath.dirname(notes_path)

    def url(self, target: str) -> str:
        if re.match(r"^[a-z][a-z0-9+.-]*:", target) or target.startswith("#"):
            return target
        path, _, fragment = target.partition("#")
        resolved = posixpath.normpath(posixpath.join(self.base, path))
        kind = "tree" if path.endswith("/") else "blob"
        url = f"https://github.com/{self.repo}/{kind}/main/{resolved}"
        return f"{url}#{fragment}" if fragment else url

    def render(self, text: str) -> str:
        codes: list[str] = []

        def keep_code(match: re.Match) -> str:
            codes.append(f"<code>{html.escape(match.group(1), quote=False)}</code>")
            return f"\x00{len(codes) - 1}\x00"

        text = self.CODE.sub(keep_code, text)
        text = html.escape(text, quote=False)
        text = self.BOLD.sub(r"<strong>\1</strong>", text)
        text = self.LINK.sub(
            lambda m: f'<a href="{html.escape(self.url(m.group(2)))}">{m.group(1)}</a>', text
        )
        return re.sub(r"\x00(\d+)\x00", lambda m: codes[int(m.group(1))], text)


def clean_source(text: str) -> str:
    text = re.sub(r"<!--.*?-->", "", text, flags=re.S)
    text = re.sub(r"</?div[^>]*>", "", text)
    return text


def blocks(text: str):
    """Split Markdown into (kind, lines) blocks: heading, list, table, para."""
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        if line.startswith("#"):
            yield "heading", [line]
            i += 1
        elif line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(lines[i])
                i += 1
            yield "table", rows
        elif line.startswith("- "):
            items: list[str] = []
            while i < len(lines) and (
                lines[i].startswith("- ") or (lines[i].startswith("  ") and lines[i].strip())
            ):
                if lines[i].startswith("- "):
                    items.append(lines[i][2:].strip())
                else:
                    items[-1] += " " + lines[i].strip()
                i += 1
            yield "list", items
        else:
            para = []
            while (
                i < len(lines)
                and lines[i].strip()
                and not lines[i].startswith(("#", "|", "- "))
            ):
                para.append(lines[i].strip())
                i += 1
            yield "para", [" ".join(para)]


def table_cells(row: str) -> list[str]:
    return [cell.strip() for cell in row.strip().strip("|").split("|")]


def render_notes(path: Path, version: str, repo: str) -> str:
    rel = path.relative_to(ROOT).as_posix()
    inline = Inline(repo, rel)
    out: list[str] = []
    skipping = False
    seen_paragraph = False
    for kind, lines in blocks(clean_source(path.read_text(encoding="utf-8"))):
        if kind == "heading":
            level = len(lines[0]) - len(lines[0].lstrip("#"))
            title = lines[0].lstrip("#").strip()
            if level == 1:
                # The entry's header shows "Andruna <version>"; the notes' own
                # title is not repeated.
                continue
            skipping = title.strip().lower() in SKIPPED_SECTIONS
            if not skipping:
                tag = "h3" if level == 2 else "h4"
                out.append(f"<{tag}>{inline.render(title)}</{tag}>")
            continue
        if skipping:
            continue
        if kind == "para":
            text = lines[0]
            if not seen_paragraph and text.startswith(DRAFT_MARKERS):
                print(f"warning: {rel} is marked as a draft; the notice is left out", file=sys.stderr)
                seen_paragraph = True
                continue
            seen_paragraph = True
            out.append(f"<p>{inline.render(text)}</p>")
        elif kind == "list":
            items = "\n".join(f"  <li>{inline.render(item)}</li>" for item in lines)
            out.append(f"<ul>\n{items}\n</ul>")
        elif kind == "table":
            rows = [r for r in lines if not re.fullmatch(r"\|[\s:|-]+\|?", r.strip())]
            head, body = rows[0], rows[1:]
            th = "".join(f"<th>{inline.render(c)}</th>" for c in table_cells(head))
            trs = "\n".join(
                "    <tr>" + "".join(f"<td>{inline.render(c)}</td>" for c in table_cells(r)) + "</tr>"
                for r in body
            )
            out.append(
                f'<div class="table-wrap"><table>\n  <thead><tr>{th}</tr></thead>\n'
                f"  <tbody>\n{trs}\n  </tbody>\n</table></div>"
            )
    return "\n".join(out)


HEBREW_MONTHS = (
    "בינואר", "בפברואר", "במרץ", "באפריל", "במאי", "ביוני",
    "ביולי", "באוגוסט", "בספטמבר", "באוקטובר", "בנובמבר", "בדצמבר",
)
WORDS = {
    "en": {"pre": "Pre-release", "draft": "Not released yet"},
    "he": {"pre": "טרום הפצה", "draft": "עוד לא פורסמה"},
}
# Small inline icons drawn for this site (16x16, stroked).
ICON_TAG = '<path d="M1.5 2.5v5l7 7 6-6-7-7h-5z"/><circle cx="5" cy="5.5" r="1"/>'
ICON_CLOCK = '<circle cx="8" cy="8" r="6.5"/><path d="M8 4.5V8l2.5 1.5"/>'


def icon(paths: str) -> str:
    return f'<svg class="icon" viewBox="0 0 16 16" aria-hidden="true" focusable="false">{paths}</svg>'


def release_date(english_notes: Path) -> str | None:
    """The date in the English notes' "Released on YYYY-MM-DD" line, if any."""
    match = re.search(r"Released on (\d{4}-\d{2}-\d{2})", english_notes.read_text(encoding="utf-8"))
    return match.group(1) if match else None


def format_date(lang: str, date: str) -> str:
    year, month, day = (int(p) for p in date.split("-"))
    if lang == "he":
        return f"{day} {HEBREW_MONTHS[month - 1]} {year}"
    return date


def release_entry(lang: str, version: str, date: str | None, body: str, repo: str) -> str:
    """One changelog entry, laid out like a release: tag and date, then a box."""
    words = WORDS[lang]
    anchor = "v" + slug(version)
    tag = f"v{version}"
    when = (
        f'<time datetime="{date}">{format_date(lang, date)}</time>' if date else words["draft"]
    )
    label = f'\n    <span class="label label-attention">{words["pre"]}</span>' if "-" in version else ""
    tag_url = f"https://github.com/{repo}/releases/tag/{tag}"
    return f"""<article class="release" id="{anchor}" aria-labelledby="{anchor}-title">
  <div class="release-meta">
    <p class="tag">{icon(ICON_TAG)}<a class="ltr" href="{tag_url}">{tag}</a></p>
    <p>{icon(ICON_CLOCK)}{when}</p>
  </div>
  <div class="box">
  <div class="box-header release-title">
    <h2 id="{anchor}-title"><a href="#{anchor}">Andruna <span class="ltr">{version}</span></a></h2>{label}
  </div>
  <div class="box-body release-body">
{body}
  </div>
  </div>
</article>"""


def find_notes() -> dict[str, dict[str, Path]]:
    found: dict[str, dict[str, Path]] = {}
    for path in NOTES_DIR.glob("RELEASE_NOTES-*.md"):
        match = NOTES_NAME.match(path.name)
        if match:
            lang = "he" if match.group("he") else "en"
            found.setdefault(match.group("version"), {})[lang] = path
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", help="owner/repo on GitHub (default: from git remote origin)")
    parser.add_argument(
        "--check", action="store_true", help="fail if the pages are not up to date, change nothing"
    )
    args = parser.parse_args()
    repo = args.repo or repo_slug()

    notes = find_notes()
    if not notes:
        print(f"error: no RELEASE_NOTES-*.md in {NOTES_DIR}", file=sys.stderr)
        return 1
    versions = sorted(notes, key=version_key, reverse=True)

    stale = False
    for lang, page in PAGES.items():
        sections = []
        for version in versions:
            path = notes[version].get(lang)
            if path is None or "en" not in notes[version]:
                print(f"error: no {lang} or en release notes for {version}", file=sys.stderr)
                return 1
            body = render_notes(path, version, repo)
            date = release_date(notes[version]["en"])
            sections.append(release_entry(lang, version, date, body, repo))
        generated = "\n".join(sections)
        text = page.read_text(encoding="utf-8")
        if START not in text or END not in text:
            print(f"error: {page} has no changelog markers", file=sys.stderr)
            return 1
        before, rest = text.split(START, 1)
        _, after = rest.split(END, 1)
        updated = f"{before}{START}\n{generated}\n{END}{after}"
        if updated != text:
            stale = True
            if not args.check:
                page.write_text(updated, encoding="utf-8", newline="\n")
                print(f"wrote {page.relative_to(ROOT).as_posix()}")
    if args.check and stale:
        print("error: the changelog pages are out of date; run site/tools/build_changelog.py", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
