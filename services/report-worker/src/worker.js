// Andruna's report worker (ADR 0161): takes a problem report or a
// suggestion from the Andruna app and files it as an issue on the public
// GitHub repository, so that users need no GitHub account.
//
// Secrets (set with `wrangler secret put`, never in wrangler.toml):
//   GITHUB_TOKEN  fine-grained token, Issues read and write on the one
//                 repository only.
//   REPORT_KEY    the value the app sends in X-Report-Key.
//
// REPORT_KEY ships inside the app, so anyone can read it from the binary.
// It is not authentication: it only keeps casual scanners and drive-by
// requests out. The protection against abuse is the validation, the rate
// limits and the narrow token below.

import {
  LABELS,
  MAX_BODY_BYTES,
  body,
  hasMarker,
  marker,
  rateLimits,
  signature,
  signatureSource,
  title,
  validate,
} from "./report.js";

const DEFAULT_REPO = "abaye123/andruna";
const LABEL_COLORS = { bug: "d73a4a", enhancement: "a2eeef", "from-app": "5319e7" };
const HOUR = 3600;

let labelsChecked = false;

export default {
  async fetch(request, env, ctx) {
    try {
      return await handle(request, env, ctx);
    } catch (e) {
      console.error("report worker failed", e && e.stack ? e.stack : String(e));
      return reply(500, { error: "internal" });
    }
  },
};

async function handle(request, env, ctx) {
  const url = new URL(request.url);
  if (!(url.pathname in { "/report": 1, "/feedback": 1 })) {
    return reply(404, { error: "not_found" });
  }
  if (request.method !== "POST") {
    return reply(405, { error: "method_not_allowed" });
  }
  if (!env.GITHUB_TOKEN || !env.REPORT_KEY) {
    return reply(503, { error: "not_configured" });
  }
  if (!timingSafeEqual(request.headers.get("X-Report-Key") || "", env.REPORT_KEY)) {
    return reply(401, { error: "unauthorized" });
  }

  const declared = Number(request.headers.get("Content-Length") || "0");
  if (declared > MAX_BODY_BYTES) {
    return reply(413, { error: "too_large" });
  }
  const raw = await request.arrayBuffer();
  if (raw.byteLength > MAX_BODY_BYTES) {
    return reply(413, { error: "too_large" });
  }

  let input;
  try {
    input = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(raw));
  } catch {
    return reply(400, { error: "bad_json" });
  }

  const checked = validate(url.pathname, input);
  if (!checked.ok) {
    return reply(400, { error: checked.error });
  }
  const report = checked.report;

  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  if (!(await allow(rateLimits(ip, report), ctx))) {
    return reply(429, { error: "too_many" });
  }

  const gh = github(env);
  if (!labelsChecked) {
    await ensureLabels(gh);
    labelsChecked = true;
  }

  const source = signatureSource(report);
  const mark = source ? marker(report.package, await signature(source)) : "";
  if (mark) {
    const existing = await findOpenIssue(gh, mark);
    if (existing) {
      const r = await gh("POST", `/issues/${existing.number}/comments`, { body: body(report, "") });
      if (!r.ok) {
        return githubFailed(r);
      }
      return reply(200, { issue: existing.number, url: existing.html_url, duplicate: true });
    }
  }

  const r = await gh("POST", "/issues", {
    title: title(report),
    body: body(report, mark),
    labels: LABELS[report.kind],
  });
  if (!r.ok) {
    return githubFailed(r);
  }
  const issue = await r.json();
  return reply(201, { issue: issue.number, url: issue.html_url, duplicate: false });
}

/** The answer the app reads: `{ ok, issue, url, duplicate, error }`. */
function reply(status, fields) {
  const ok = status >= 200 && status < 300;
  const payload = {
    ok,
    issue: fields.issue ?? null,
    url: fields.url ?? null,
    duplicate: fields.duplicate ?? false,
    error: ok ? null : fields.error,
  };
  return new Response(JSON.stringify(payload), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" },
  });
}

async function githubFailed(r) {
  console.error("github", r.status, (await r.text()).slice(0, 500));
  return reply(502, { error: "github_error" });
}

function github(env) {
  const repo = env.GITHUB_REPO || DEFAULT_REPO;
  return (method, path, json) =>
    fetch(`https://api.github.com/repos/${repo}${path}`, {
      method,
      headers: {
        Authorization: `Bearer ${env.GITHUB_TOKEN}`,
        Accept: "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": "andruna-report-worker",
        ...(json ? { "Content-Type": "application/json" } : {}),
      },
      body: json ? JSON.stringify(json) : undefined,
    });
}

/** Creates the labels reports use when the repository lacks them. */
async function ensureLabels(gh) {
  for (const name of Object.keys(LABEL_COLORS)) {
    const r = await gh("GET", `/labels/${encodeURIComponent(name)}`);
    if (r.status === 404) {
      await gh("POST", "/labels", { name, color: LABEL_COLORS[name] });
    }
  }
}

/** The open issue from the app whose first line is `mark`, or null. */
async function findOpenIssue(gh, mark) {
  for (let page = 1; page <= 5; page++) {
    const r = await gh("GET", `/issues?state=open&labels=from-app&per_page=100&page=${page}`);
    if (!r.ok) {
      return null;
    }
    const issues = await r.json();
    const found = issues.find((i) => !i.pull_request && hasMarker(i.body, mark));
    if (found) {
      return found;
    }
    if (issues.length < 100) {
      return null;
    }
  }
  return null;
}

/**
 * Counts this request against each limit for an hour, in the Cache API of
 * the data center that serves it: best effort, as each data center keeps
 * its own counts and the cache may drop an entry early.
 */
async function allow(limits, ctx) {
  const cache = caches.default;
  const now = Math.floor(Date.now() / 1000);
  const entries = [];
  for (const { key, limit } of limits) {
    const req = new Request(`https://rate-limit.invalid/${encodeURIComponent(key)}`);
    const hit = await cache.match(req);
    let count = 0;
    let until = now + HOUR;
    if (hit) {
      const [c, u] = (await hit.text()).split(" ").map(Number);
      if (u > now) {
        count = c;
        until = u;
      }
    }
    if (count >= limit) {
      return false;
    }
    entries.push({ req, count: count + 1, until });
  }
  for (const { req, count, until } of entries) {
    const put = cache.put(
      req,
      new Response(`${count} ${until}`, { headers: { "Cache-Control": `max-age=${Math.max(1, until - now)}` } }),
    );
    if (ctx && ctx.waitUntil) {
      ctx.waitUntil(put);
    } else {
      await put;
    }
  }
  return true;
}

function timingSafeEqual(a, b) {
  const x = new TextEncoder().encode(a);
  const y = new TextEncoder().encode(b);
  let diff = x.length ^ y.length;
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    diff |= (x[i] ?? 0) ^ (y[i] ?? 0);
  }
  return diff === 0;
}
