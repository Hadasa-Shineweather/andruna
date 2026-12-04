import { test } from "node:test";
import assert from "node:assert/strict";
import {
  MAX_DESCRIPTION,
  MAX_ISSUE_BODY,
  MAX_LOG,
  body,
  codeText,
  hasMarker,
  keepNewest,
  marker,
  proseText,
  rateLimits,
  signature,
  signatureSource,
  stripControl,
  title,
  validate,
} from "../src/report.js";

const ZWSP = "​";

function crash(extra = {}) {
  return {
    kind: "crash",
    reason: "exception",
    package: "com.example.notes",
    andruna_version: "0.1.0-alpha.2",
    windows_version: "10.0.26100.0",
    architecture: "X64",
    language: "he",
    description: "",
    crash: "Exit code: 0x00000001\njava.lang.IllegalStateException: no cache\n  at com.example.Notes.open(Notes.java:12)\n  at com.example.Main.run(Main.java:40)",
    log: "ts=1 level=info event=starting",
    ...extra,
  };
}

test("validate accepts a crash and cleans it", () => {
  const r = validate("/report", crash({ crash: "java.lang.IllegalStateException\u0007: x\r\nline" }));
  assert.equal(r.ok, true);
  assert.equal(r.report.crash, "java.lang.IllegalStateException: x\nline");
  assert.equal(r.report.package, "com.example.notes");
});

test("validate refuses unknown kinds, reasons and endpoints", () => {
  assert.deepEqual(validate("/report", crash({ kind: "suggestion" })), { ok: false, error: "invalid_kind" });
  assert.deepEqual(validate("/feedback", crash()), { ok: false, error: "invalid_kind" });
  assert.deepEqual(validate("/report", crash({ reason: "spam" })), { ok: false, error: "invalid_reason" });
  assert.deepEqual(validate("/other", crash()), { ok: false, error: "not_found" });
  assert.deepEqual(validate("/report", "text"), { ok: false, error: "bad_json" });
  assert.deepEqual(validate("/report", crash({ log: 5 })), { ok: false, error: "invalid_log" });
});

test("validate checks the package name", () => {
  for (const bad of ["notes", "com..x", "1com.x", "com.x/../y", "com.x y", "a.".repeat(200) + "b"]) {
    assert.deepEqual(validate("/report", crash({ package: bad })), { ok: false, error: "invalid_package" }, bad);
  }
  assert.deepEqual(validate("/report", crash({ package: "" })), { ok: false, error: "invalid_package" });
  assert.equal(validate("/report", crash({ package: "org.example_x.App2" })).ok, true);
});

test("validate checks versions, processor and language", () => {
  assert.equal(validate("/report", crash({ andruna_version: "1.0 | x" })).error, "invalid_andruna_version");
  assert.equal(validate("/report", crash({ windows_version: "10.0.x" })).error, "invalid_windows_version");
  assert.equal(validate("/report", crash({ architecture: "MIPS" })).error, "invalid_architecture");
  assert.equal(validate("/report", crash({ language: "fr" })).error, "invalid_language");
});

test("descriptions: required for problems and suggestions, capped everywhere", () => {
  const problem = crash({ kind: "problem", reason: "andruna", package: "", crash: "" });
  assert.equal(validate("/report", { ...problem, description: "short" }).error, "description_too_short");
  assert.equal(validate("/report", { ...problem, description: "The library is empty after a restart" }).ok, true);
  assert.equal(validate("/report", { ...problem, description: "x".repeat(MAX_DESCRIPTION + 1) }).error, "description_too_long");
  const suggestion = { ...problem, kind: "suggestion", reason: "andruna", description: "Please add a dark map" };
  assert.equal(validate("/feedback", suggestion).ok, true);
  assert.equal(validate("/feedback", suggestion).report.log, "", "a suggestion carries no log");
  assert.equal(validate("/report", { ...problem, reason: "app" }).error, "invalid_package");
});

test("the log keeps its newest end", () => {
  const lines = Array.from({ length: 5000 }, (_, i) => `line ${i} ${"x".repeat(20)}`);
  const r = validate("/report", crash({ log: lines.join("\n") }));
  assert.ok(r.report.log.length <= MAX_LOG);
  assert.ok(r.report.log.endsWith("line 4999 " + "x".repeat(20)));
  assert.ok(r.report.log.startsWith("line "), "cut at a line start");
  assert.equal(keepNewest("abc", 10), "abc");
});

test("control characters are removed, line feeds and tabs kept", () => {
  assert.equal(stripControl("a\u0000b\u001Bc\td\r\ne‮f"), "abc\td\nef");
});

test("code text cannot close its block or mention anyone", () => {
  const t = codeText("x\n```\n# escaped\n~~~~\n@maintainer");
  assert.ok(!t.includes("```"));
  assert.ok(!t.includes("~~~"));
  assert.ok(t.includes("@" + ZWSP + "maintainer"));
});

test("prose cannot mention, reference, link or inject HTML", () => {
  const t = proseText("Hi @someone, see #12 and https://evil.example and www.x.com <img src=x> [a](b)");
  assert.ok(!/@[a-z]/.test(t));
  assert.ok(!/#\d/.test(t));
  assert.ok(!/https?:/.test(t));
  assert.ok(!/www\./.test(t));
  assert.ok(!t.includes("<img"));
  assert.ok(t.includes("\\[a\\]\\(b\\)"));
  assert.ok(t.startsWith("> "));
});

test("the signature follows the exception and the top frames, not line numbers", async () => {
  const a = validate("/report", crash()).report;
  const b = validate("/report", crash({ crash: crash().crash.replace("Notes.java:12", "Notes.java:99") })).report;
  assert.equal(signatureSource(a), "java.lang.IllegalStateException|at com.example.Notes.open|at com.example.Main.run");
  assert.equal(await signature(signatureSource(a)), await signature(signatureSource(b)));
  assert.match(await signature("x"), /^[0-9a-f]{12}$/);

  const native = validate("/report", crash({ reason: "native_crash", crash: "Exit code: 0xc0000005 (access violation)" })).report;
  assert.equal(signatureSource(native), "0xC0000005");
  const problem = validate("/report", crash({ kind: "problem", reason: "app", description: "It does not start at all" })).report;
  assert.equal(signatureSource(problem), "");
});

test("the marker is the first line of the issue and only that counts", async () => {
  const report = validate("/report", crash()).report;
  const mark = marker(report.package, await signature(signatureSource(report)));
  assert.match(mark, /^<!-- andruna-report:com\.example\.notes:[0-9a-f]{12} -->$/);
  const text = body(report, mark);
  assert.ok(hasMarker(text, mark));
  assert.ok(!hasMarker("text\n" + mark, mark), "a marker inside a log is not one");
  assert.ok(!hasMarker(null, mark));
});

test("the issue has the environment table, the crash and the log collapsed", () => {
  const report = validate("/report", crash()).report;
  const text = body(report, "<!-- m -->");
  assert.ok(text.includes("| Andruna | 0.1.0-alpha.2 |"));
  assert.ok(text.includes("| App | `com.example.notes` |"));
  assert.ok(text.includes("### Crash\n\n```\nExit code: 0x00000001"));
  assert.ok(text.includes("<details>\n<summary>Log (the newest 1 lines)</summary>"));
  assert.equal(title(report), "Crash: com.example.notes (IllegalStateException)");
});

test("the issue body stays under GitHub's limit", () => {
  const huge = Array.from({ length: 3000 }, () => "@".repeat(16)).join("\n");
  const report = validate("/report", crash({ log: huge, description: "d".repeat(MAX_DESCRIPTION) })).report;
  const text = body(report, "<!-- m -->");
  assert.ok(text.length <= MAX_ISSUE_BODY, String(text.length));
  assert.ok(text.includes("</details>"));
});

test("titles carry no mentions", () => {
  const r = validate("/feedback", { ...crash(), kind: "suggestion", reason: "andruna", package: "", crash: "", description: "\n  @all please add #1 thing\nmore" }).report;
  assert.equal(title(r), `Suggestion: @${ZWSP}all please add #${ZWSP}1 thing`);
});

test("rate limits: per address, and per address, app and reason", () => {
  const report = validate("/report", crash()).report;
  assert.deepEqual(rateLimits("203.0.113.9", report), [
    { key: "ip/203.0.113.9", limit: 5 },
    { key: "ip/203.0.113.9/crash/com.example.notes/exception", limit: 1 },
  ]);
});
