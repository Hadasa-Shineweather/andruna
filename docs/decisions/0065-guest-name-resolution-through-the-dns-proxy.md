# 0065 - Guest name resolution through netd's DNS proxy protocol

**Status:** accepted, 2026-11-29

## Context
Android apps resolve names with bionic's `getaddrinfo`, `gethostbyname`
and `gethostbyaddr` (and Java's `InetAddress`, which calls them). On a
device, bionic does not resolve itself: when `libnetd_client.so` is
present it installs `dnsOpenProxy`, and bionic sends each query as text to
netd's DNS proxy at `/dev/socket/dnsproxyd` and reads a binary answer
(checked against the pinned `bionic/libc/dns/net/getaddrinfo.c` and
`gethnamaddr.c`). Without the library, `dnsOpenProxy` returns -1 and
bionic falls back to its own stub resolver, whose name servers come from
netd's per-network configuration; in an Andruna process nobody sets that,
so names would not resolve. Andruna has no netd, and Windows already has a
resolver that knows the machine's DNS servers, VPNs, hosts file and
policies.

## Decision
- andruna-lx serves the proxy protocol in-process at `/dev/socket/dnsproxyd`
  (`andruna_lx::inet::dns`), answered from Windows (`GetAddrInfoW` for
  `getaddrinfo` and `gethostbyname`, `GetNameInfoW` for `gethostbyaddr`).
  The host enables it with `andruna_lx::inet::dns::register()` at start-up.
  It is reached through a new lx hook, `socket::register_service`: a
  stream connection to a registered path with no socket bound there gets a
  new connection whose server end runs the service on its own thread.
- The answer format is the one bionic parses: `222\0`, then per address
  the big-endian 32-bit values 1, flags, family, socket type, protocol, the
  Linux `sockaddr` length and bytes, the canonical name's length (with its
  NUL, 0 for none) and bytes, and a final 0; `hostent` answers serialize
  name, aliases, address type and length, and addresses the same way. A
  failure is `401\0`, length 4 and the `EAI_*` / `h_errno` value. bionic
  reports `EAI_NODATA` (or `HOST_NOT_FOUND`) for any failure, which is
  what a device with netd gives too.
- The guest still needs a `libnetd_client.so` whose
  `netdClientInitDnsOpenProxy` installs a function that connects an
  `AF_UNIX` stream socket to `/dev/socket/dnsproxyd`. Andruna ships a small
  library of its own that provides only that hook (no fwmark handling, no
  per-network selection); it is guest build work outside lx.

## Consequences
- Until the guest library exists, bionic uses its own resolver: andruna-app
  writes Android's `/system/etc/hosts` (`localhost`, `ip6-localhost`) into
  the guest tree, so `localhost` resolves from the file; other names fail
  (no name server is configured), honestly.
- Names resolve as Windows resolves them; Android's private DNS, DNS64 and
  per-network resolver settings do not apply. `netid` is ignored.
- Other proxy commands (`resnsend` for `android_res_nsend`, `getdnsnetid`)
  answer `500` and fail; apps using `DnsResolver` raw queries need more
  work.
- Inside the AppContainer, Windows' resolver needs network access: without
  `internetClient` (ADR 0007, 0036) lookups of non-local names fail and the
  guest sees `EAI_NODATA`. Not yet verified inside a container.
  (Amended by ADR 0100, 2026-12-01: verified in a container; a process
  without `internetClient` cannot connect to the proxy at all, `EACCES`
  as netd's socket gives an app without `INTERNET`.)
- Unverified: the exact error values netd writes after `401` (bionic does
  not read them), and whether newer bionic versions send other commands.
  The command and answer layouts above were checked against the pinned
  bionic sources; netd's sources were not available locally.
