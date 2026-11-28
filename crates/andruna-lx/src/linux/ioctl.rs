//! `ioctl` request numbers (`asm-generic/ioctls.h`, `linux/sockios.h`;
//! the same on x86_64 and aarch64).

/// `TCGETS`: the terminal attributes (`tcgetattr`).
pub const TCGETS: u32 = 0x5401;
/// `TCSETS`: sets the terminal attributes (`tcsetattr`).
pub const TCSETS: u32 = 0x5402;
/// `TIOCGWINSZ`: the terminal window size.
pub const TIOCGWINSZ: u32 = 0x5413;
/// `TIOCOUTQ` (`SIOCOUTQ` on sockets): bytes not yet sent.
pub const TIOCOUTQ: u32 = 0x5411;
/// `FIONREAD` (`TIOCINQ`, `SIOCINQ` on sockets): bytes ready to read.
pub const FIONREAD: u32 = 0x541b;
/// `FIONBIO`: sets or clears `O_NONBLOCK` (`int` argument).
pub const FIONBIO: u32 = 0x5421;
/// `FIONCLEX`: clears `FD_CLOEXEC`.
pub const FIONCLEX: u32 = 0x5450;
/// `FIOCLEX`: sets `FD_CLOEXEC`.
pub const FIOCLEX: u32 = 0x5451;
