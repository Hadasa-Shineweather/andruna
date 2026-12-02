# 0124 - The Wi-Fi module's classes and a wifi service on Windows' adapter

**Status:** proposed, 2026-12-02

## Context
framework-wifi (android.net.wifi) is its own jar on Android's boot class
path. Andruna compiled it only as compile-only stubs, so an app that names
`WifiManager` ended with `ClassNotFoundException` (Sipdroid in the native
app sweep). Apps use WifiManager for the connection's state and address
and for Wi-Fi locks (VoIP, streaming).

## Decision
- **Classes.** The Wifi module's framework sources are compiled into
  framework.jar when referenced (aosp/framework/sources.toml), as
  framework-connectivity is. Of its initializer's registrations only
  `WIFI_SERVICE`'s is kept; scanner, P2P, Aware, RTT and the others are
  not registered (`getSystemService` answers null, a device without them).
  framework-tethering's referenced classes (TetheringManager and what it
  names) are compiled in the same way, with no service registered:
  IWifiManager names `TetheringManager.TetheringRequest`, and ART resolves
  every type of an interface method that the system server's wifi service
  (another class loader) implements.
- **wifi service** (andruna-services, WifiService), from sysd's `wifi`
  control line (the Wi-Fi adapter Windows reports: absent, disconnected or
  connected, and its IPv4 address; read when the system server starts):
  - `android.hardware.wifi` is declared when the PC has a Wi-Fi adapter
    and not without one (the framework's initializer gives a null
    WifiManager without the feature, as on a device without Wi-Fi);
  - state: enabled when connected; unknown when an adapter is present but
    not connected (the radio state is not read); disabled without one;
  - connection info: the IPv4 address; SSID and BSSID redacted and the
    signal invalid, as Android answers an app without location access (not
    read from Windows yet); DHCP info: the address only;
  - no scans and no configured networks; setWifiEnabled false (Windows owns
    the radio, as apps targeting Q and later get false on Android);
  - permissions as Android's: ACCESS_WIFI_STATE to read, WAKE_LOCK for
    Wi-Fi locks (SecurityException otherwise);
  - Wi-Fi locks accepted and tracked until released or the holder dies;
    the adapter's power stays Windows';
  - band and standard support, features and every other method: Android's
    unsupported path (Andruna does not read the adapter's capabilities).

## Consequences
- Apps that name Wi-Fi classes load; apps that read the Wi-Fi state see the
  PC's adapter. Not done: following changes after start, the SSID and
  signal with location permission, scans, capabilities.
- Tests: `crates/andruna-sysd/src/wifi.rs` unit test (the control line, a
  read of the PC's adapters); `tests/native-app` reads the Wi-Fi state and
  address (checked against sysd's reading in native_app.rs) and holds a
  Wi-Fi lock; the native app sweep (Sipdroid).
