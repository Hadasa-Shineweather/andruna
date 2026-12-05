# report-worker

The Cloudflare Worker that turns a report sent from the Andruna app into
an issue on the public repository `abaye123/andruna`, so that users need
no GitHub account ([ADR 0161](../../docs/decisions/0161-reports-sent-from-the-app.md)).
Plain JavaScript (an ES module), no framework, no dependencies.

| Path | Contents |
| --- | --- |
| `src/worker.js` | The request handler: key check, body size cap, rate limits, GitHub calls |
| `src/report.js` | Pure functions: validation, sanitizing, the deduplication marker, the issue text |
| `src/installer.js` | Pure functions of the installer report (ADR 0173): validation, marker, counters, issue text |
| `test/report.test.js` | Unit tests of `src/report.js` |
| `test/installer.test.js` | Unit tests of `src/installer.js`, and of the `/installer` handler against a fake GitHub, cache and KV |
| `wrangler.toml` | Example configuration, without secrets |

## Endpoints

`POST /report` (a crash or a problem) and `POST /feedback` (a suggestion),
with the header `X-Report-Key` and a JSON body:

| Field | Values |
| --- | --- |
| `kind` | `crash` or `problem` on `/report`; `suggestion` on `/feedback` |
| `reason` | crash: `exception`, `native_crash`, `exit_code`; problem and suggestion: `app` (then `package` is required) or `andruna` |
| `package` | An Android package name, required for crashes |
| `andruna_version`, `windows_version`, `architecture`, `language` | The environment (`architecture`: `X64`, `Arm64`, `X86`, `Arm`; `language`: `en`, `he`) |
| `description` | Up to 2,000 characters; at least 10 for problems and suggestions |
| `crash` | The crash (exit code, exception); required for crashes, at most 4,000 characters kept |
| `log` | The redacted log; the newest 50,000 characters are kept. Ignored for suggestions |

The answer is always JSON: `{ "ok", "issue", "url", "duplicate", "error" }`.

| Status | `error` | When |
| --- | --- | --- |
| 201 | | A new issue was opened |
| 200 | | An open issue had the same crash; a comment was added (`duplicate: true`) |
| 400 | `bad_json`, `invalid_<field>`, `description_too_short`, `description_too_long` | The request is malformed |
| 401 | `unauthorized` | Wrong or missing `X-Report-Key` |
| 404, 405 | `not_found`, `method_not_allowed` | Another path or method |
| 413 | `too_large` | The body is over 256 KiB |
| 429 | `too_many` | A rate limit was reached |
| 502 | `github_error` | GitHub refused the request (see the worker's logs) |
| 503 | `not_configured` | A secret is missing |

## `POST /installer`

The automatic report sent when the user changes the per-app "Set as
installed from Google Play" setting
([ADR 0173](../../docs/decisions/0173-installer-of-record-set-by-the-user.md)),
with the same `X-Report-Key`. The JSON body has exactly these fields, all
required; any other field is refused with 400 `unknown_field`:

| Field | Values |
| --- | --- |
| `package` | An Android package name (as above) |
| `version_code` | A positive integer |
| `cert_sha256` | 64 lowercase hex digits |
| `andruna_version` | As above |
| `trigger` | `dialog` or `setting` |
| `signals` | A list, a subset of `store_intent`, `text`, `exit`; empty unless `trigger` is `dialog` |
| `helped` | `yes`, `no` or `unknown` |

- One issue per package and version code, whose first line is
  `<!-- andruna-installer:<package>:<version_code> -->`, labeled
  `installer-source` and `from-app`, titled with the first 12 hex digits
  of the certificate. The first report opens it (201); a repeat rewrites
  its body (200, `duplicate: true`), never adds a comment.
- The counters live in the hidden second line
  `<!-- andruna-installer-counts:{...} -->` (helped yes, no, unknown;
  trigger dialog, setting; each signal; the first full certificate digest;
  reports per 12-digit certificate prefix; the Andruna versions seen). The
  visible tables are rebuilt from it, and a certificate that differs from
  the majority is flagged. Anything in that line that is not a counter is
  dropped when it is read.
- The issue is found through the KV namespace `INSTALLER_ISSUES` (marker
  to issue number) when it is bound, else, or when the entry is stale, by
  scanning the issues labeled `installer-source`, open or closed.
- The issue holds the package, version code, certificate digest, Andruna
  versions and the counters; no user, device or IP identifier.

## What the worker does to the text

- Control characters are removed (line feeds and tabs stay).
- The description is shown as a quote with Markdown and HTML escaped;
  `@` and `#` get a zero-width space after them and `http:`, `https:` and
  `www.` are broken the same way, so user text cannot mention anyone,
  reference issues, link anywhere or change the page.
- The crash and the log are in code blocks; runs of three or more
  backticks or tildes inside them are broken, so they cannot close their
  block. The log is collapsed in a `<details>` block and loses its oldest
  lines until the issue stays under GitHub's limit of 65,536 characters.
- A crash gets a hidden first line `<!-- andruna-report:<package>:<signature> -->`,
  where the signature is the first 12 hex digits of the SHA-256 of the
  exception type and the top three stack frames (without line numbers),
  or of the exit code. When an open issue labeled `from-app` starts with
  the same line, the report becomes a comment on it.
- Labels: `bug` and `from-app` for crashes and problems, `enhancement`
  and `from-app` for suggestions. The worker creates missing labels the
  first time it runs.

## Rate limits

Counted per hour in the Cache API of the Cloudflare data center that
serves the request, so they are best effort (another data center counts
on its own, and the cache may drop an entry early):

- 5 reports per IP address;
- 1 crash per IP address, app and reason; 2 problems or suggestions per IP
  address, app (or none) and reason.

Installer reports are counted per day instead, the same way: at most 20
per IP address, and 1 per IP address, package, version code and
`helped`. The IP address is a part of the cache key only; it is never
written to an issue.

## `REPORT_KEY` is not a secret from users

The app sends the same key from every installation, and anyone can read
it from the app's files. It only keeps random scanners out. The real
limits are the validation, the rate limits and the token's narrow
permission (issues of one repository). If the key is abused, set a new
one and ship it in the next app version.

## Tests

```sh
cd services/report-worker
node --test
```

Node.js 20 or newer; no packages to install.

## Deployment (the maintainer)

1. **Token.** On GitHub: Settings, Developer settings, Personal access
   tokens, Fine-grained tokens, Generate new token. Resource owner: the
   account that owns `abaye123/andruna`; Repository access: only
   `abaye123/andruna`; Permissions, Repository: **Issues: Read and write**
   (Metadata: read-only is added by itself). Pick an expiry and note it.
2. **Worker.** Install Node.js, then `npm install -g wrangler` and
   `wrangler login` (a free Cloudflare account is enough). In this folder:
   `wrangler deploy`. Wrangler prints the address, for example
   `https://andruna-report.<account>.workers.dev`.
3. **Secrets.** `wrangler secret put GITHUB_TOKEN` (paste the token) and
   `wrangler secret put REPORT_KEY` (paste a long random value, for
   example from `node -e "console.log(crypto.randomUUID()+crypto.randomUUID())"`).
4. **Check.** Without a key the worker answers 401:
   `curl -i -X POST https://andruna-report.<account>.workers.dev/report`.
5. **Labels.** The worker creates `bug`, `enhancement`, `from-app` and
   `installer-source` if they are missing; nothing to do unless the token
   lacks the right.
6. **KV (optional, for installer reports).**
   `wrangler kv namespace create INSTALLER_ISSUES`, put the printed id in
   the commented `[[kv_namespaces]]` block of `wrangler.toml`, and
   `wrangler deploy` again. Without it the worker scans the issues.
7. **The app.** Put the address and the key in
   `ui/src/Andruna.Manager.Core/Diagnostics/ReportSender.cs`
   (`ReportEndpoint.Url` and `ReportEndpoint.Key`) and build. Until then
   the Send report buttons stay hidden. A Debug build can point at another
   worker with `ANDRUNA_REPORT_ENDPOINT` and `ANDRUNA_REPORT_KEY`.

Logs: `wrangler tail` shows the worker's errors, including GitHub's
answer when it refuses a request.
