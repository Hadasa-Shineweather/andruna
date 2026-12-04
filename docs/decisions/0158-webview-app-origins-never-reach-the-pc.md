# 0158 - WebView app origins never reach the PC

**Status:** proposed, 2026-12-03

## Context
Hybrid apps load their bundled pages from an https origin they serve
themselves through `WebViewClient.shouldInterceptRequest`, mostly
`https://localhost/` (or `http://localhost/`) and androidx's
`https://appassets.androidplatform.net/`. Andruna offers every request of
such a WebView to the app through WebView2's WebResourceRequested
(ADR 0116). Measured on WebView2 158: as a navigation starts, before the
request is raised, the browser opens two speculative TLS connections to
the navigation's origin. For `https://localhost/` that is the PC's own
port 443, where another program may listen; for the asset host it is a
DNS lookup and a connection to the internet. No `--disable-features`
switch of the runtime stopped it; Android's WebView has no such
predictor.

## Decision
The WebView2 environment of every app process starts with host resolver
rules under which `localhost` on ports 80 and 443 and
`appassets.androidplatform.net` do not resolve. Requests the app answers
never need the resolver, so they are unaffected; the speculative
connections fail before any socket opens. On Android no app can listen
on a port below 1024 (without root), so a page could never reach an app's
own server there: a request to these origins that the app passes fails as
on a device, reported as `ERROR_HOST_LOOKUP` instead of `ERROR_CONNECT`.
`localhost` on other ports (servers an app runs itself) resolves as
before. The host's own origins under `andruna.invalid` (files and the
script bridge) do not resolve either.

## Consequences
- Nothing on the PC's ports 80 and 443 is contacted by an app's WebView,
  verified by `crates/andruna-webview/tests/intercept.rs` with listeners
  on both loopback addresses.
- An app that passes `https://localhost/` to the network sees a host
  lookup error rather than a refused connection.
- Other origins an app serves itself still get the speculative
  connection (to the real host); listed in docs/plan/quality-debt.md.
