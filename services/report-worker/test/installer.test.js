import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import {
  addReport,
  emptyCounts,
  installerBody,
  installerMarker,
  installerRateLimits,
  installerTitle,
  majorityCert,
  parseCounts,
  validateInstaller,
} from "../src/installer.js";
import { hasMarker } from "../src/report.js";
import worker from "../src/worker.js";

const CERT = "ab".repeat(32);
const OTHER = "cd".repeat(32);

function request(extra = {}) {
  return {
    package: "com.example.bank",
    version_code: 4012,
    cert_sha256: CERT,
    andruna_version: "0.1.0-alpha.2",
    trigger: "dialog",
    signals: ["exit", "store_intent"],
    helped: "yes",
    ...extra,
  };
}

test("validate accepts the exact fields and orders the signals", () => {
  const r = validateInstaller(request());
  assert.equal(r.ok, true);
  assert.deepEqual(r.report, {
    package: "com.example.bank",
    versionCode: 4012,
    cert: CERT,
    andrunaVersion: "0.1.0-alpha.2",
    trigger: "dialog",
    signals: ["store_intent", "exit"],
    helped: "yes",
  });
});

test("validate refuses any other field", () => {
  assert.deepEqual(validateInstaller(request({ device: "x" })), { ok: false, error: "unknown_field" });
  assert.deepEqual(validateInstaller(request({ ip: "203.0.113.9" })), { ok: false, error: "unknown_field" });
  assert.deepEqual(validateInstaller("x"), { ok: false, error: "bad_json" });
  assert.deepEqual(validateInstaller([request()]), { ok: false, error: "bad_json" });
});

test("validate requires every field with its exact type", () => {
  for (const name of ["package", "version_code", "cert_sha256", "andruna_version", "trigger", "signals", "helped"]) {
    const input = request();
    delete input[name];
    assert.equal(validateInstaller(input).ok, false, name);
  }
});

test("validate checks each field", () => {
  const bad = (extra) => validateInstaller(request(extra)).error;
  assert.equal(bad({ package: "bank" }), "invalid_package");
  assert.equal(bad({ package: "com..x" }), "invalid_package");
  assert.equal(bad({ version_code: 0 }), "invalid_version_code");
  assert.equal(bad({ version_code: -3 }), "invalid_version_code");
  assert.equal(bad({ version_code: 1.5 }), "invalid_version_code");
  assert.equal(bad({ version_code: "12" }), "invalid_version_code");
  assert.equal(bad({ version_code: 2 ** 60 }), "invalid_version_code");
  assert.equal(bad({ cert_sha256: CERT.toUpperCase() }), "invalid_cert_sha256");
  assert.equal(bad({ cert_sha256: CERT.slice(1) }), "invalid_cert_sha256");
  assert.equal(bad({ andruna_version: "1.0 | x" }), "invalid_andruna_version");
  assert.equal(bad({ trigger: "auto" }), "invalid_trigger");
  assert.equal(bad({ signals: ["store_intent", "store_intent"] }), "invalid_signals");
  assert.equal(bad({ signals: ["integrity"] }), "invalid_signals");
  assert.equal(bad({ signals: "exit" }), "invalid_signals");
  assert.equal(bad({ trigger: "setting", signals: ["exit"] }), "invalid_signals", "signals are for the dialog only");
  assert.equal(bad({ helped: "maybe" }), "invalid_helped");
  assert.equal(validateInstaller(request({ trigger: "setting", signals: [] })).ok, true);
  assert.equal(validateInstaller(request({ signals: [] })).ok, true);
});

test("the marker is the first line and the title carries 12 hex digits", () => {
  const report = validateInstaller(request()).report;
  const mark = installerMarker(report.package, report.versionCode);
  assert.equal(mark, "<!-- andruna-installer:com.example.bank:4012 -->");
  const text = installerBody(report.package, report.versionCode, addReport(emptyCounts(), report));
  assert.ok(hasMarker(text, mark));
  assert.equal(installerTitle(report), `Installed from Google Play: com.example.bank 4012 (cert ${CERT.slice(0, 12)})`);
  assert.ok(text.includes("```\n" + CERT + "\n```"), "the full digest is in a code block");
});

test("counters round-trip through the issue body", () => {
  const a = validateInstaller(request()).report;
  const b = validateInstaller(request({ trigger: "setting", signals: [], helped: "no", andruna_version: "0.1.0" })).report;
  const counts = addReport(addReport(emptyCounts(), a), b);
  const text = installerBody(a.package, a.versionCode, counts);
  const parsed = parseCounts(text);
  assert.deepEqual(parsed, counts);
  assert.equal(parsed.yes, 1);
  assert.equal(parsed.no, 1);
  assert.equal(parsed.dialog, 1);
  assert.equal(parsed.setting, 1);
  assert.equal(parsed.store_intent, 1);
  assert.deepEqual(parsed.versions, ["0.1.0-alpha.2", "0.1.0"]);
  assert.ok(text.includes("| yes | 1 |"));
  assert.ok(text.includes("| Andruna versions | 0.1.0-alpha.2, 0.1.0 |"));
});

test("a certificate that differs from the majority is flagged", () => {
  const a = validateInstaller(request()).report;
  const b = validateInstaller(request({ cert_sha256: OTHER })).report;
  const counts = addReport(addReport(addReport(emptyCounts(), a), a), b);
  assert.equal(majorityCert(counts), CERT.slice(0, 12));
  const text = installerBody(a.package, a.versionCode, counts);
  assert.ok(text.includes(`| \`${CERT.slice(0, 12)}\` | 2 |  |`));
  assert.ok(text.includes(`| \`${OTHER.slice(0, 12)}\` | 1 | differs from the majority |`));
});

test("parsing drops anything that is not a counter", () => {
  const evil = '<!-- andruna-installer-counts:{"yes":"<img>","no":-1,"certs":{"<b>x":5,"abcdefabcdef":2},"versions":["@all","0.2"],"cert":"zz"} -->';
  const parsed = parseCounts("x\n" + evil);
  assert.equal(parsed.yes, 0);
  assert.equal(parsed.no, 0);
  assert.deepEqual(parsed.certs, { abcdefabcdef: 2 });
  assert.deepEqual(parsed.versions, ["0.2"]);
  assert.equal(parsed.cert, "");
  assert.equal(parseCounts("no counters"), null);
  assert.equal(parseCounts("<!-- andruna-installer-counts:{bad -->"), null);
});

test("the issue has no user, device or IP identifier", () => {
  const report = validateInstaller(request()).report;
  const text = installerBody(report.package, report.versionCode, addReport(emptyCounts(), report));
  assert.ok(!text.includes("203.0.113"));
  assert.deepEqual(Object.keys(addReport(emptyCounts(), report)).sort(), Object.keys(emptyCounts()).sort());
});

test("rate limits: per IP a day, and per IP, package, version code and helped", () => {
  const report = validateInstaller(request()).report;
  assert.deepEqual(installerRateLimits("203.0.113.9", report), [
    { key: "installer/203.0.113.9", limit: 20 },
    { key: "installer/203.0.113.9/com.example.bank/4012/yes", limit: 1 },
  ]);
});

// The request handler, with GitHub, the Cache API and KV replaced by fakes.

let issues;
let calls;
let cache;
let kv;

beforeEach(() => {
  issues = [];
  calls = [];
  cache = new Map();
  kv = new Map();
  globalThis.caches = {
    default: {
      async match(req) {
        const v = cache.get(req.url);
        return v === undefined ? undefined : new Response(v);
      },
      async put(req, res) {
        cache.set(req.url, await res.text());
      },
    },
  };
  globalThis.fetch = async (url, init = {}) => {
    const u = new URL(url);
    const path = u.pathname.replace("/repos/abaye123/andruna", "");
    const method = init.method || "GET";
    calls.push(`${method} ${path}`);
    const json = (status, v) => new Response(JSON.stringify(v), { status });
    if (path.startsWith("/labels")) {
      return json(200, {});
    }
    if (method === "GET" && path === "/issues") {
      const page = Number(u.searchParams.get("page"));
      return json(200, page === 1 ? issues : []);
    }
    const one = path.match(/^\/issues\/(\d+)$/);
    if (one) {
      const issue = issues.find((i) => i.number === Number(one[1]));
      if (!issue) {
        return json(404, {});
      }
      if (method === "PATCH") {
        issue.body = JSON.parse(init.body).body;
      }
      return json(200, issue);
    }
    if (method === "POST" && path === "/issues") {
      const b = JSON.parse(init.body);
      const issue = { number: 100 + issues.length, html_url: "u", title: b.title, body: b.body, labels: b.labels };
      issues.push(issue);
      return json(201, issue);
    }
    return json(500, {});
  };
});

const env = () => ({
  GITHUB_TOKEN: "t",
  REPORT_KEY: "k",
  INSTALLER_ISSUES: {
    async get(k) {
      return kv.has(k) ? kv.get(k) : null;
    },
    async put(k, v) {
      kv.set(k, v);
    },
  },
});

async function send(body, ip = "203.0.113.9", e = env()) {
  const r = await worker.fetch(
    new Request("https://worker.invalid/installer", {
      method: "POST",
      headers: { "X-Report-Key": "k", "CF-Connecting-IP": ip, "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),
    e,
    {},
  );
  return { status: r.status, json: await r.json() };
}

test("the first report opens an issue, a repeat updates its counters", async () => {
  const first = await send(request());
  assert.equal(first.status, 201);
  assert.equal(issues.length, 1);
  assert.deepEqual(issues[0].labels, ["installer-source", "from-app"]);
  assert.equal(kv.get(installerMarker("com.example.bank", 4012)), "100");

  const second = await send(request({ helped: "no", trigger: "setting", signals: [] }), "198.51.100.7");
  assert.equal(second.status, 200);
  assert.equal(second.json.duplicate, true);
  assert.equal(issues.length, 1, "no second issue");
  assert.ok(calls.includes("PATCH /issues/100"));
  assert.ok(!calls.some((c) => c.includes("/comments")), "no comment per report");
  const counts = parseCounts(issues[0].body);
  assert.equal(counts.yes, 1);
  assert.equal(counts.no, 1);
  assert.equal(counts.setting, 1);
  assert.ok(!issues[0].body.includes("198.51.100.7"), "the IP is not stored");
  assert.ok(!issues[0].body.includes("203.0.113.9"), "the IP is not stored");
});

test("without KV the issue is found by scanning, and another version gets its own", async () => {
  const e = env();
  delete e.INSTALLER_ISSUES;
  assert.equal((await send(request(), "192.0.2.1", e)).status, 201);
  assert.equal((await send(request({ helped: "no" }), "192.0.2.1", e)).status, 200);
  assert.equal(issues.length, 1);
  assert.ok(calls.some((c) => c === "GET /issues"));
  assert.equal((await send(request({ version_code: 4013 }), "192.0.2.1", e)).status, 201);
  assert.equal(issues.length, 2);
});

test("a stale KV entry falls back to the scan", async () => {
  kv.set(installerMarker("com.example.bank", 4012), "999");
  assert.equal((await send(request())).status, 201);
  kv.set(installerMarker("com.example.bank", 4012), "999");
  assert.equal((await send(request({ helped: "no" }))).status, 200);
  assert.equal(kv.get(installerMarker("com.example.bank", 4012)), "100", "rewritten on the scan hit");
});

test("rate limits: one per package, version code and helped a day; 20 a day per IP", async () => {
  assert.equal((await send(request())).status, 201);
  assert.equal((await send(request())).status, 429);
  assert.equal((await send(request(), "198.51.100.7")).status, 200, "another network is not limited");
  for (let i = 0; i < 19; i++) {
    assert.equal((await send(request({ version_code: 5000 + i }), "192.0.2.50")).status, 201);
  }
  assert.equal((await send(request({ version_code: 6000 }), "192.0.2.50")).status, 201);
  assert.equal((await send(request({ version_code: 6001 }), "192.0.2.50")).status, 429);
});

test("an extra field is refused with 400 before anything is filed", async () => {
  const r = await send(request({ device_id: "x" }));
  assert.equal(r.status, 400);
  assert.equal(r.json.error, "unknown_field");
  assert.equal(issues.length, 0);
});
