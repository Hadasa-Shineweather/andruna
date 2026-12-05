// Pure functions of the installer report (ADR 0173): validation, the
// marker, the counters kept in the issue and the issue text. No I/O here,
// so that `node --test` covers them without a network or a Workers runtime.

import { PACKAGE, VERSION } from "./report.js";

/** The fields of a request, exactly; any other field is refused. */
export const FIELDS = ["package", "version_code", "cert_sha256", "andruna_version", "trigger", "signals", "helped"];
export const TRIGGERS = ["dialog", "setting"];
export const SIGNALS = ["store_intent", "text", "exit"];
export const HELPED = ["yes", "no", "unknown"];
export const LABELS = ["installer-source", "from-app"];

/** At most this many Andruna versions are listed in one issue (the newest kept). */
export const MAX_VERSIONS = 20;
/** At most this many certificates are counted in one issue. */
export const MAX_CERTS = 20;

const CERT = /^[0-9a-f]{64}$/;
const CERT_PREFIX = /^[0-9a-f]{12}$/;
const COUNTS_PREFIX = "<!-- andruna-installer-counts:";
const COUNTS_SUFFIX = " -->";

/**
 * Checks a request. Returns `{ ok: true, report }` or `{ ok: false, error }`.
 * Every field is required; `signals` is a list, empty unless the trigger is
 * `dialog`.
 */
export function validateInstaller(input) {
  if (input === null || typeof input !== "object" || Array.isArray(input)) {
    return { ok: false, error: "bad_json" };
  }
  for (const name of Object.keys(input)) {
    if (!FIELDS.includes(name)) {
      return { ok: false, error: "unknown_field" };
    }
  }

  const pkg = input.package;
  if (typeof pkg !== "string" || pkg.length > 255 || !PACKAGE.test(pkg)) {
    return { ok: false, error: "invalid_package" };
  }
  const versionCode = input.version_code;
  if (typeof versionCode !== "number" || !Number.isSafeInteger(versionCode) || versionCode <= 0) {
    return { ok: false, error: "invalid_version_code" };
  }
  if (typeof input.cert_sha256 !== "string" || !CERT.test(input.cert_sha256)) {
    return { ok: false, error: "invalid_cert_sha256" };
  }
  if (typeof input.andruna_version !== "string" || !VERSION.test(input.andruna_version)) {
    return { ok: false, error: "invalid_andruna_version" };
  }
  if (!TRIGGERS.includes(input.trigger)) {
    return { ok: false, error: "invalid_trigger" };
  }
  const signals = input.signals;
  if (
    !Array.isArray(signals) ||
    signals.some((s) => !SIGNALS.includes(s)) ||
    new Set(signals).size !== signals.length ||
    (input.trigger !== "dialog" && signals.length > 0)
  ) {
    return { ok: false, error: "invalid_signals" };
  }
  if (!HELPED.includes(input.helped)) {
    return { ok: false, error: "invalid_helped" };
  }

  return {
    ok: true,
    report: {
      package: pkg,
      versionCode,
      cert: input.cert_sha256,
      andrunaVersion: input.andruna_version,
      trigger: input.trigger,
      signals: SIGNALS.filter((s) => signals.includes(s)),
      helped: input.helped,
    },
  };
}

/** The hidden first line of the issue for one package and version code. */
export function installerMarker(pkg, versionCode) {
  return `<!-- andruna-installer:${pkg}:${versionCode} -->`;
}

/** Counters of an issue that has had no report yet. */
export function emptyCounts() {
  return {
    yes: 0,
    no: 0,
    unknown: 0,
    dialog: 0,
    setting: 0,
    store_intent: 0,
    text: 0,
    exit: 0,
    cert: "",
    certs: {},
    versions: [],
  };
}

/**
 * Reads the counters from an issue body (the hidden line
 * `<!-- andruna-installer-counts:{...} -->`). Anything that is not a
 * well-formed counter is dropped, so a hand-edited body cannot inject
 * text into the rebuilt one. Null when the body has no such line.
 */
export function parseCounts(text) {
  if (typeof text !== "string") {
    return null;
  }
  const line = text
    .split("\n")
    .map((l) => l.trim())
    .find((l) => l.startsWith(COUNTS_PREFIX) && l.endsWith("-->"));
  if (!line) {
    return null;
  }
  let raw;
  try {
    raw = JSON.parse(line.slice(COUNTS_PREFIX.length, -3));
  } catch {
    return null;
  }
  if (raw === null || typeof raw !== "object") {
    return null;
  }
  const counts = emptyCounts();
  const count = (v) => (Number.isSafeInteger(v) && v >= 0 ? v : 0);
  for (const k of [...HELPED, ...TRIGGERS, ...SIGNALS]) {
    counts[k] = count(raw[k]);
  }
  counts.cert = typeof raw.cert === "string" && CERT.test(raw.cert) ? raw.cert : "";
  if (raw.certs && typeof raw.certs === "object") {
    for (const [prefix, n] of Object.entries(raw.certs).slice(0, MAX_CERTS)) {
      if (CERT_PREFIX.test(prefix)) {
        counts.certs[prefix] = count(n);
      }
    }
  }
  if (Array.isArray(raw.versions)) {
    counts.versions = raw.versions.filter((v) => typeof v === "string" && VERSION.test(v)).slice(-MAX_VERSIONS);
  }
  return counts;
}

/** The counters after one more report. Does not change `counts`. */
export function addReport(counts, report) {
  const next = structuredClone(counts);
  next[report.helped] += 1;
  next[report.trigger] += 1;
  for (const s of report.signals) {
    next[s] += 1;
  }
  if (!next.cert) {
    next.cert = report.cert;
  }
  const prefix = report.cert.slice(0, 12);
  if (prefix in next.certs || Object.keys(next.certs).length < MAX_CERTS) {
    next.certs[prefix] = (next.certs[prefix] ?? 0) + 1;
  }
  if (!next.versions.includes(report.andrunaVersion)) {
    next.versions = [...next.versions, report.andrunaVersion].slice(-MAX_VERSIONS);
  }
  return next;
}

/** The certificate prefix most reports came with (the first one on a tie). */
export function majorityCert(counts) {
  let best = "";
  let max = -1;
  for (const [prefix, n] of Object.entries(counts.certs)) {
    if (n > max) {
      best = prefix;
      max = n;
    }
  }
  return best;
}

export function installerTitle(report) {
  return `Installed from Google Play: ${report.package} ${report.versionCode} (cert ${report.cert.slice(0, 12)})`;
}

/**
 * The whole issue body for a package and version code: the marker, the
 * hidden counters and the visible tables built from them. No user, device
 * or IP identifier: none is in the counters.
 */
export function installerBody(pkg, versionCode, counts) {
  const majority = majorityCert(counts);
  const certRows = Object.entries(counts.certs).map(
    ([prefix, n]) => `| \`${prefix}\` | ${n} | ${prefix === majority ? "" : "differs from the majority"} |`,
  );
  return [
    installerMarker(pkg, versionCode),
    COUNTS_PREFIX + JSON.stringify(counts) + COUNTS_SUFFIX,
    "_Reports from the Andruna app about the setting \"Set as installed from Google Play\" (ADR 0173). Each report says how the setting was changed and whether the app then got past its install-source check. Reports carry no user, device or IP identifier._",
    "",
    "| | |",
    "| --- | --- |",
    `| App | \`${pkg}\` |`,
    `| Version code | ${versionCode} |`,
    `| Andruna versions | ${counts.versions.join(", ")} |`,
    "",
    "Signing certificate (SHA-256) of the first report:",
    "",
    "```",
    counts.cert,
    "```",
    "",
    "### Did the app get past its check?",
    "",
    "| Helped | Reports |",
    "| --- | --- |",
    `| yes | ${counts.yes} |`,
    `| no | ${counts.no} |`,
    `| unknown | ${counts.unknown} |`,
    "",
    "### How the setting was changed",
    "",
    "| Trigger | Reports |",
    "| --- | --- |",
    `| suggestion dialog | ${counts.dialog} |`,
    `| by hand | ${counts.setting} |`,
    "",
    "| Signal seen before the suggestion | Reports |",
    "| --- | --- |",
    `| opened its Google Play page | ${counts.store_intent} |`,
    `| showed install-source text | ${counts.text} |`,
    `| exited | ${counts.exit} |`,
    "",
    "### Signing certificates",
    "",
    "| Certificate (first 12 hex digits) | Reports | |",
    "| --- | --- | --- |",
    ...certRows,
    "",
  ].join("\n");
}

/**
 * The daily rate limits an installer report counts against: one report per
 * IP, package, version code and `helped`, and 20 installer reports per IP.
 * The IP is part of the key only; it is never stored with the report.
 */
export function installerRateLimits(ip, report) {
  return [
    { key: `installer/${ip}`, limit: 20 },
    { key: `installer/${ip}/${report.package}/${report.versionCode}/${report.helped}`, limit: 1 },
  ];
}
