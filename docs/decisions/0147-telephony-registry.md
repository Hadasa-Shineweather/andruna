# 0147 - Telephony state listeners on a PC

**Status:** proposed, 2026-12-03

## Context
ADR 0139 made `phone` answer as a device without telephony (phone type
NONE, SIM absent). The registry of telephony state listeners,
`telephony.registry` (ITelephonyRegistry), was not registered, so
`TelephonyManager.registerTelephonyCallback` and `listen`,
`SubscriptionManager.addOnSubscriptionsChangedListener` and
`CarrierConfigManager.registerCarrierConfigChangeListener` threw a
NullPointerException in the app. A media library's network type
observer does this in `Application.onCreate`; Waze ended there.

On Android the registry runs on every device. It sends the initial state
of a new registration (`notifyNow`) only for a valid phone id, a phone id
below `TelephonyManager.getActiveModemCount()`, which is 0 on a device
that is neither voice, SMS nor data capable. Such a device has no phone
process to notify a change.

## Decision
The system server registers `telephony.registry`:
- Listener registrations of every kind are accepted, with the
  permission checks of Android that throw: precise phone state
  (READ_PRECISE_PHONE_STATE; the carrier privilege fallback never
  applies), emergency sessions, privileged phone state and basic phone
  state; the caller must run as the package it names.
- Nothing is delivered, neither an initial state nor a later change, as
  on an Android device without telephony.
- The `notify*` methods (the phone process's) take the unsupported path.

`isub`, `carrier_config` and `telephony_ims` stay unregistered, as on a
device without a phone process: SubscriptionManager's app-facing calls
tolerate the missing service (no subscriptions), and the framework
builds no CarrierConfigManager or ImsManager without
`android.hardware.telephony.subscription` and `.ims` (`getSystemService`
answers null, as on Android), checked by the services test.

## Consequences
- Apps that observe the network type or call state start, and their
  observers keep their defaults (unknown network type, no service).
- Verified on the production path by
  `crates/andruna-sysd/tests/system_services.rs` (`tests/services-app`).
