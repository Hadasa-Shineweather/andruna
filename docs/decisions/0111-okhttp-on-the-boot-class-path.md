# 0111 - OkHttp on the boot class path

**Status:** proposed, 2026-12-02

## Context
libcore's `java.net.URL` handles `http` and `https` URLs with OkHttp's
handlers, `com.android.okhttp.HttpHandler` and `HttpsHandler`. It looks
them up by name, and on Android they come from `okhttp.jar`, a jar of the
ART module's boot class path (external/okhttp, repackaged). Andruna's boot
class path (ADR 0021) did not have it, so every `HttpURLConnection` and
`URL.openConnection` call ended in `ClassNotFoundException`. The app sweep's
Currency app hit this when it fetched its exchange rates.

## Decision
- `okhttp.jar` is built as the java stage builds the other jars
  (`spikes/s1/java/build_security.py`):
  - sources: the `okhttp_impl_files` filegroup of external/okhttp at the
    pinned tag (repackaged android, okhttp, okhttp-urlconnection,
    okhttp-android-support and okio);
  - compiled against the core libraries and Conscrypt, then dexed;
  - license: Apache-2.0.
- It is added to the boot class path after `conscrypt.jar`, and to the
  boot image. The new order is `core-oj`, `core-libart`, `core-icu4j`,
  `bouncycastle`, `conscrypt`, `okhttp`.
- The framework build compiles against its classes as it does against the
  security providers, so framework code that uses OkHttp's internal API
  (`android.net.Network.openConnection`) is built.

## Consequences
- `HttpURLConnection` works for apps and for framework code. TLS goes
  through Conscrypt, so apps get the same HTTP stack and behavior as on
  Android.
- The boot image grows by one jar (about 360 KiB of dex).
- The installer ships the jar in `art\javalib`.
