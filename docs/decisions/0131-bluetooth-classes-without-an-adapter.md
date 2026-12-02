# 0131 - Bluetooth's classes without a Bluetooth adapter

**Status:** proposed, 2026-12-02; the adapter on a PC with a Bluetooth
radio: [ADR 0135](0135-bluetooth-on-the-pcs-radio.md)

## Context
framework-bluetooth (android.bluetooth) is its own jar on Android's boot
class path. Andruna compiled it only as compile-only stubs, so an app that
names `BluetoothAdapter` ended with `ClassNotFoundException` (Sipdroid in
the native app sweep, after ADR 0124's Wi-Fi). Apps that use Bluetooth for
headsets or devices check for an adapter and continue without one; apps
that only name the classes need them to link. Using the PC's Bluetooth
radio (classic and LE) is a later phase.

## Decision
- **Classes.** The Bluetooth module's framework sources are compiled into
  framework.jar when referenced (aosp/framework/sources.toml), with the
  AIDL and flags Soong's framework-bluetooth builds them with. Of its
  initializer's registrations only `BLUETOOTH_SERVICE`'s is kept.
- **An absent device.** No `bluetooth_manager` service runs, so the
  framework's own code answers as on a device without Bluetooth:
  `BluetoothAdapter.getDefaultAdapter()` is null and
  `getSystemService(BluetoothManager.class).getAdapter()` is null.
  `android.hardware.bluetooth` and `android.hardware.bluetooth_le` are not
  declared.

## Consequences
- Apps that name Bluetooth classes load and take their no-Bluetooth path.
  Nothing reports Bluetooth as present; a Bluetooth headset paired with the
  PC is used through Windows' audio output, not as a Bluetooth device.
- Not done: the PC's Bluetooth radio (classic and LE) for apps.
- Tests: `tests/native-app` checks both adapters are null and the features
  are not declared (native_app.rs); the native app sweep (Sipdroid).
