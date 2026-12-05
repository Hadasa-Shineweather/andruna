//! IME text and keyboard layouts of app-owned windows (ADR 0172).
//!
//! With `window_owner = "app"` the app process owns its top-level window,
//! so the input method's messages and the keyboard layout are seen in a
//! process sysd does not trust. The app reports them on its window
//! channel (`andruna_ipc::window`), and sysd decides here what reaches
//! andruna_inputd (ADR 0054):
//!
//! 1. **IME text** (`FromApp::ImeEvent`, `FromApp::ImeCommit`) is
//!    forwarded only when both hold:
//!    - the sender's window has the focus: the window it registered is the
//!      foreground window as sysd reads it from Windows, that window
//!      belongs to the app's process, and sysd's window manager considers
//!      it the focused task window ([`policy::check_focus`]);
//!    - the editor that has the input connection belongs to the sender's
//!      uid ([`policy::check_editor`], from andruna_inputd's reports), and
//!      andruna_inputd checks the same again when it delivers
//!      ([`channel`]), so a change of editor in between loses the text
//!      instead of handing it to another app.
//!
//!    Everything else is dropped and logged with the package and the
//!    reason, never the text. A dropped `ImeCommit` is still answered with
//!    `ToApp::ImeCommitted`.
//! 2. **The keyboard layout** (`FromApp::KeyboardLayout`) is used only
//!    when it is one of the layouts Windows has loaded for the user
//!    ([`policy::check_layout`]); sysd then builds the key character map
//!    from it with the compositor's generator, as it does for its own
//!    task windows. The map is one for all apps, so it follows the window
//!    that has the focus.
//!
//! A window's messages are bounded: a budget per window
//! ([`policy::Budget`]), the protocol's limit of waiting commits, a wait
//! of [`broker::COMMIT_WAIT`] for andruna_inputd's answer, and sends that
//! never wait for room on the IME channel.
//!
//! [`policy`] holds the decisions as pure functions, [`channel`] the
//! messages to and from andruna_inputd, [`broker`] the state of every
//! window and the entry points for the window channel's owner.

pub mod broker;
pub mod channel;
pub mod policy;

pub use broker::{
    Backend, COMMIT_WAIT, Desktop, ImeBroker, Outcome, Registration, Reply, SetLayout,
    SystemDesktop, WindowId,
};
pub use channel::{Channel, CommitOutcome, SendError, read_loop};
pub use policy::{Foreground, Refusal};
