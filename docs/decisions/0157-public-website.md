# 0157 - The public website: static, bilingual, without trackers

**Status:** proposed, 2026-12-03

## Context
The first public alpha needs a place where people can read what Andruna
is, download the installer, check its SHA-256 and see what changed. The
release notes and the user guide already exist in the repository, in
English and Hebrew. Andruna promises no telemetry and no connections of
its own ([privacy](../user/en/privacy.md)); a website that loads fonts,
scripts or analytics from other hosts would contradict that promise
before the visitor has installed anything.

## Decision
- The site lives in `site/` as plain static HTML, one CSS file and a
  little vanilla JavaScript (theme toggle, copy buttons). No framework,
  no build step, no package manager.
- No external requests: no analytics, trackers, cookies, embeds, CDNs or
  web fonts. Text uses the system font stacks, the favicon is an inline
  SVG, and every page carries a Content-Security-Policy that allows only
  the site's own files and the hashed inline theme script. Links to
  GitHub (the source, the release asset, the user guide) are ordinary
  links that the visitor follows.
- Hebrew is the default language at the site root (`dir="rtl"`), English
  is under `site/en/`. Every page exists in both languages and links to
  its counterpart. The Hebrew text is written for Hebrew readers, not
  translated word for word.
- Light and dark follow `prefers-color-scheme`; a toggle stores the
  visitor's choice in `localStorage`, applied by a tiny inline script in
  the head so the page does not flash.
- Pages: home, download (version, file, size, SHA-256, how to check it
  with `Get-FileHash`, the signing note, requirements, known issues) and
  changelog. The download button points at the GitHub release asset
  `https://github.com/<owner>/<repo>/releases/download/v<version>/<file>`.
- The changelog is generated from `docs/release/RELEASE_NOTES-*.md` by
  `site/tools/build_changelog.py` (Python standard library) and the output
  is committed, so the deployed site needs no build. The release notes
  stay the single source.
- `.github/workflows/pages.yml` deploys `site/` with
  `actions/upload-pages-artifact` and `actions/deploy-pages` on pushes to
  main that touch the site or the release notes, and on manual dispatch.
  It fails if the committed changelog is out of date.

## Consequences
- Enabling the site is one repository setting for the maintainer:
  Settings, Pages, Build and deployment, Source "GitHub Actions". Until
  then the workflow fails at the deploy step and nothing is published.
- A new release means: add its release notes, rerun
  `build_changelog.py`, and update the version, file name, size and
  SHA-256 on the two download pages by hand.
- The page chrome (header, footer) is repeated in the six HTML files.
  With three pages per language that is cheaper than a template engine;
  if the site grows, a generator can replace it.
- The download link answers 404 until the release with that tag and asset
  is published on GitHub.
