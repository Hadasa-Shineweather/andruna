# 0144 - The WebView provider package

**Status:** proposed, 2026-12-03

## Context
Apps check the WebView before they create one. Hybrid app frameworks read
`WebView.getCurrentWebViewPackage()` (API 26+) or
`PackageManager.getPackageInfo` of a WebView package, take the first number
of `versionName` as the Chromium major version and refuse to start below a
minimum; some compare the package name with the names of known providers.
ADR 0116 loads Andruna's provider from `/system/framework/andruna-webkit.jar`
without a provider package, so `getCurrentWebViewPackage()` was null (no
`webviewupdate` service ran either) and such apps crashed at start with a
`NullPointerException` on `versionName`. ADR 0117's user agent already
reports the installed WebView2's Chromium version.

Two names were considered for the package:

- `com.android.webview`, the name of the provider built from AOSP's
  Chromium sources. Apps would treat it as a known provider, but it names
  a package Andruna does not ship: an app that opens that package's code or
  resources, or offers to update it from a store, acts on something that is
  not there.
- A name of Andruna's. The policy asks that an adaptation apps can see is
  named as Andruna's. The checks apps make are of the version; a provider
  name they do not know takes their generic path (the same minimum as
  Google's WebView), which is the right one for a current Chromium.

## Decision
- **The provider package is `org.andruna.webkit`** (the provider's Java
  package), labeled "Andruna WebView": a system package of the platform,
  uid 1000, installed and enabled, signed like the platform (ADR 0128), its
  code `andruna-webkit.jar` and its native library directory the
  provider's (`/system/lib64/andruna`).
- **Its version is WebView2's.** `versionName` is the Chromium version of
  the installed WebView2 runtime (`131.0.2903.112`, a preview runtime's
  channel dropped), the version of the default user agent: both come from
  `org.andruna.webkit.RuntimeInfo`, which asks the host
  (`GetAvailableCoreWebView2BrowserVersionString`). The system server loads
  that class from the jar and calls it through the host of its own process
  (andruna-app links andruna-webview), and reuses an answer for 5 seconds.
  The version code follows the scheme of Chromium's Android packages,
  `BUILD * 100000 + PATCH * 100`.
- **One answer everywhere.** The package manager answers
  `getPackageInfo` and `getApplicationInfo` for it (and lists it in
  `getPackagesForUid(1000)`); the `webviewupdate` service answers
  `waitForAndGetProvider`, `getCurrentWebViewPackage`,
  `getCurrentWebViewPackageName`, `getValidWebViewPackages`,
  `getAllWebViewPackages` and `getDefaultWebViewPackage` with it.
  WebViewFactory (patch 0008) asks the service first, as it does for a
  provider package, and the answer becomes `getLoadedPackageInfo()`.
- **No WebView2 runtime, no provider.** Then the package does not exist,
  `getCurrentWebViewPackage()` is null, `waitForAndGetProvider` answers
  `LIBLOAD_FAILED_LISTING_WEBVIEW_PACKAGES` and creating a WebView throws
  `AndroidRuntimeException` ("Failed to load WebView provider: No WebView
  installed"), as on a device without a WebView package.
  `android.software.webview` stays declared: the runtime can be installed
  while Andruna runs.

## Consequences
- Apps that check the WebView's version start, and see the version the
  pages see in the user agent.
- Apps that special-case Google's, Chrome's or Huawei's provider by name
  take their generic path.
- When WebView2 updates while an app runs, the package reports the new
  version within seconds, while the app's loaded WebView keeps the runtime
  it started with; Android kills apps that loaded a provider when it
  changes, Andruna does not (quality debt).
- The package is not in `getInstalledPackages`, as the platform package is
  not (quality debt).
