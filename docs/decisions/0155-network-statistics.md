# 0155 - Network statistics from Windows' adapter counters

**Status:** proposed, 2026-12-03

## Context
`netstats` (INetworkStatsService) was not registered. `TrafficStats.init`
then finds no NetworkStatsManager and leaves TrafficStats uninitialized,
and the first TrafficStats call that needs the service
(`getUidRxBytes`, `getTotalRxBytes`, and the rate limit cache that newer
framework code reads first) throws `IllegalStateException: TrafficStats
not initialized`. Waze ended there before its first frame.

On Android the service answers from the kernel's per-uid and
per-interface counters. Windows counts traffic per network adapter
(`GetIfTable2`), not per process; per-process counts need an ETW trace
session, which is not a reasonable cost for an answer apps poll.

## Decision
The system server publishes `netstats`:

- `getTotalStats` (TrafficStats' `getTotalRxBytes`, `getTotalTxBytes`
  and the packet counts) answers the PC's counters: sysd sums received
  and sent bytes and packets over the hardware adapters of `GetIfTable2`
  (no loopback, no tunnel, no filter layer that repeats an adapter). The
  system server asks with `netstats-total <token>` on its control
  channel; sysd answers `netstats-answer <token> <rx bytes> <rx packets>
  <tx bytes> <tx packets>`, or `-` (then UNSUPPORTED).
- `getUidStats` and `getIfaceStats` answer `TrafficStats.UNSUPPORTED`
  (-1), Android's answer on a device that cannot count. No Android
  interface name stands for a Windows adapter.
- `getMobileIfaces` is empty: the PC has no mobile interface, so the
  mobile counters are 0.
- The rate limit cache of TrafficStats is off.
- NetworkStatsManager's sessions answer empty statistics and histories:
  no usage history is recorded. Usage callbacks are accepted and never
  called.
- `incrementOperationCount` and `forceUpdate` keep Android's permission
  checks. The network stack's methods (`notifyNetworkStatus`, providers,
  foreground notes) take the unsupported path.

## Consequences
- TrafficStats is initialized in every app; Waze passes the call.
- Apps that show the PC's data use get real totals; apps that show their
  own use get UNSUPPORTED, which the API documents.
- Per-app counters and a usage history would need an ETW session in
  sysd and a store for its counts; recorded in quality debt.
