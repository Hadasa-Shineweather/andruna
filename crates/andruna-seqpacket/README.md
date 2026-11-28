# andruna-seqpacket

Sequenced-packet channels between processes on duplex, message-mode named
pipes: one Windows handle per end, message boundaries, a closed peer seen
as `Closed`, a 32 KiB buffer per direction, blocking and non-blocking
sends, receives with a timeout. It carries a window's `InputChannel`
between andruna-compositor (in sysd) and the app process, where
andruna-lx shows the end as an `AF_UNIX`, `SOCK_SEQPACKET` socket
(`andruna_lx::hostsock`). Decision: [ADR 0053](../../docs/decisions/0053-inputchannel-on-message-pipes.md).

`cargo test -p andruna-seqpacket -- --nocapture` prints the round trip
between two threads.
