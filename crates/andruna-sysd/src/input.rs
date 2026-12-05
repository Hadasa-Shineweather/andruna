//! The system input services in sysd: andruna_inputd (`input` and
//! `input_method`, ADR 0054) started after servicemanager, and the IME
//! channel from the task windows to it.
//!
//! sysd starts andruna_inputd as the `system` uid with a guest root of its
//! own (`<root>\inputd-root`):
//!
//! - `/data/system/input/devices.txt`: the compositor's device descriptions
//!   (`andruna_compositor::input::devices`) for the primary display size;
//! - `/data/system/input/layout.kcm`: the key character map overlay of the
//!   current Windows keyboard layout;
//! - `/system/usr/keychars/Generic.kcm`: the base map, from the system root.
//!
//! Descriptor 3 of andruna_inputd is a sequenced-packet pipe (ADR 0053)
//! whose other end sysd keeps. On it sysd sends:
//!
//! - the compositor's IME events in the window channel's wire format
//!   (`andruna_compositor::wire`, kind 3), which andruna_inputd turns into
//!   calls on the focused editor's `IRemoteInputConnection`;
//! - kind [`KIND_LAYOUT_CHANGED`] (header only): the overlay file was
//!   replaced, andruna_inputd reloads it and tells the registered
//!   `IInputDevicesChangedListener`s;
//! - the IME text of app-owned windows with the sender's uid, and
//!   andruna_inputd's reports about the editor
//!   ([`crate::ime::channel`], kinds 0x42 to 0x44).

use std::io::{self, BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use andruna_binder::transport::PIPE_ENV;
use andruna_compositor::input::{ImeEvent, InputEvent, devices};
use andruna_compositor::wire::{self, HEADER_LEN, Message, VERSION};
use andruna_seqpacket::{Send, SeqPacket};

use crate::binder::{AID_SYSTEM, Binder, READY_PROPERTY, ServiceManagerConfig};
use crate::{info, warn};

/// How long sysd waits for andruna_inputd to register its services.
pub const INPUTD_WAIT: Duration = Duration::from_secs(30);

/// The message kind on the IME channel that says the keyboard layout
/// overlay changed (sysd's own kind; the compositor's kinds are below
/// 0x40).
pub const KIND_LAYOUT_CHANGED: u16 = 0x40;
/// The message kind andruna_inputd sends back once the editor took a
/// committed text (header only; the text's id in the sequence field).
pub const KIND_COMMIT_ACK: u16 = 0x41;

/// The guest paths andruna_inputd is given.
const DEVICES: &str = "/data/system/input/devices.txt";
const OVERLAY: &str = "/data/system/input/layout.kcm";
const BASE_KCM: &str = "/system/usr/keychars/Generic.kcm";

/// Where andruna_inputd and the base key map are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputConfig {
    pub elf_runner: PathBuf,
    /// The andruna_inputd ELF file.
    pub exe: PathBuf,
    pub lib_dirs: Vec<PathBuf>,
    /// `Generic.kcm` of the system root.
    pub base_kcm: PathBuf,
}

impl InputConfig {
    /// andruna_inputd in the system root of servicemanager
    /// (`bin\andruna_inputd`, `usr\keychars\Generic.kcm`), as staged by
    /// `build_guest.py input`. `None` when it is not there.
    pub fn beside(sm: &ServiceManagerConfig) -> Option<Self> {
        let bin = sm.exe.parent()?;
        let exe = bin.join("andruna_inputd");
        let base_kcm = bin
            .parent()?
            .join("usr")
            .join("keychars")
            .join("Generic.kcm");
        (exe.is_file() && base_kcm.is_file()).then(|| Self {
            elf_runner: sm.elf_runner.clone(),
            exe,
            lib_dirs: sm.lib_dirs.clone(),
            base_kcm,
        })
    }
}

/// What andruna_inputd describes.
#[derive(Clone, Debug)]
pub struct InputSetup {
    /// The display size for the touch and pointer ranges.
    pub display: (i32, i32),
    /// The key character map overlay of the keyboard layout.
    pub overlay: String,
}

impl InputSetup {
    /// The primary display and the keyboard layout of this thread.
    pub fn current() -> Self {
        use andruna_compositor::input::kcm;
        use andruna_compositor::sys::ime;
        let layout = ime::current_layout();
        Self {
            display: crate::sys::primary_display_size(),
            overlay: kcm::generate(|scan, mods| ime::key_output(layout, scan, mods)),
        }
    }
}

/// Takes the id of a committed text the editor took.
type AckHandler = Box<dyn Fn(u32) + std::marker::Send + Sync>;

/// The running andruna_inputd and its IME channel.
pub struct InputServices {
    child: Mutex<Child>,
    ime: std::sync::Arc<SeqPacket>,
    /// andruna_inputd acknowledges committed text once the editor took it
    /// (`INPUTD_READY ... acks=1`, message kind 0x41).
    acks: bool,
    /// Where acknowledged committed texts go (the compositor).
    on_ack: std::sync::Arc<Mutex<Option<AckHandler>>>,
    /// The IME text of app-owned windows, on the same channel.
    brokered: std::sync::Arc<crate::ime::Channel>,
    overlay: PathBuf,
    /// The overlay andruna_inputd has now.
    current: Mutex<String>,
}

impl std::fmt::Debug for InputServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputServices")
            .field("pid", &self.pid())
            .finish()
    }
}

fn header(kind: u16) -> Vec<u8> {
    let mut v = Vec::with_capacity(HEADER_LEN);
    v.extend_from_slice(&(HEADER_LEN as u32).to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(&VERSION.to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v
}

/// Writes `data` to `path` through a temporary file and a rename, so a
/// reader sees the old or the new contents.
fn write_replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

impl InputServices {
    /// Starts andruna_inputd with guest root `root` and waits (up to
    /// [`INPUTD_WAIT`]) until it registered `input` and `input_method`.
    /// servicemanager must be running in `binder`.
    pub fn start(
        binder: &Binder,
        cfg: &InputConfig,
        root: &Path,
        setup: &InputSetup,
    ) -> io::Result<Self> {
        let t = Instant::now();
        let data = root.join("data").join("system").join("input");
        let keychars = root.join("system").join("usr").join("keychars");
        std::fs::create_dir_all(&data)?;
        std::fs::create_dir_all(&keychars)?;
        std::fs::copy(&cfg.base_kcm, keychars.join("Generic.kcm"))?;
        let (w, h) = setup.display;
        write_replace(
            &data.join("devices.txt"),
            devices::to_config(&devices::all(w, h)).as_bytes(),
        )?;
        let overlay = data.join("layout.kcm");
        write_replace(&overlay, setup.overlay.as_bytes())?;

        let (ime, theirs) = SeqPacket::pair()?;
        let inherit = theirs.inheritable_handle()?;
        drop(theirs);
        let mut cmd = Command::new(&cfg.elf_runner);
        crate::sys::no_console_window(&mut cmd);
        cmd.arg("run");
        for d in &cfg.lib_dirs {
            cmd.arg("-L").arg(d);
        }
        if binder.servicemanager_ready() {
            cmd.arg("--prop").arg(format!("{READY_PROPERTY}=true"));
        }
        cmd.arg("--root")
            .arg(root)
            .arg("--host-fd")
            .arg(format!("3={}", inherit.as_raw_handle() as usize))
            .arg(&cfg.exe)
            .args([
                "--devices",
                DEVICES,
                "--kcm",
                OVERLAY,
                "--base-kcm",
                BASE_KCM,
                "--ime-fd",
                "3",
            ])
            .env(PIPE_ENV, binder.pipe_name())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn()?;
        binder.contain(&mut child)?;
        binder.allow(child.id(), AID_SYSTEM);
        drop(inherit);

        let (tx, rx) = mpsc::channel();
        if let Some(out) = child.stdout.take() {
            std::thread::Builder::new()
                .name("inputd-out".into())
                .spawn(move || {
                    for l in BufReader::new(out).lines().map_while(Result::ok) {
                        if l.starts_with("INPUTD_READY") {
                            let _ = tx.send(l);
                        } else {
                            info!("inputd", line = l);
                        }
                    }
                })?;
        }
        if let Some(err) = child.stderr.take() {
            std::thread::Builder::new()
                .name("inputd-err".into())
                .spawn(move || {
                    for l in BufReader::new(err).lines().map_while(Result::ok) {
                        info!("inputd", line = l);
                    }
                })?;
        }
        let ready = loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(l) => break l,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let st = child.wait()?;
                    return Err(io::Error::other(format!(
                        "andruna_inputd exited before it was ready: {st}"
                    )));
                }
            }
            if let Some(st) = child.try_wait()? {
                return Err(io::Error::other(format!(
                    "andruna_inputd exited before it was ready: {st}"
                )));
            }
            if t.elapsed() > INPUTD_WAIT {
                let _ = child.kill();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "andruna_inputd did not register its services",
                ));
            }
        };
        info!(
            "inputd_started",
            pid = child.id(),
            ready = ready,
            ms = format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0)
        );
        let acks = ready.split(' ').any(|w| w == "acks=1");
        // andruna_inputd gives text that names a uid only to an editor of
        // that uid, and reports the editor's uid.
        let uid_checks = ready.split(' ').any(|w| w == "uid=1");
        let ime = std::sync::Arc::new(ime);
        let on_ack: std::sync::Arc<Mutex<Option<AckHandler>>> = Default::default();
        let brokered = std::sync::Arc::new(crate::ime::Channel::new(ime.clone(), uid_checks));
        if acks || uid_checks {
            // Acknowledgements of committed text (header only, kind 0x41,
            // the commit's id in the header's sequence field) for the
            // compositor, and the messages of `crate::ime::channel`.
            let rx = ime.clone();
            let handler = on_ack.clone();
            let brokered = brokered.clone();
            std::thread::Builder::new()
                .name("inputd-acks".into())
                .spawn(move || {
                    let own_ack = |id: u32| {
                        let h = handler.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(h) = h.as_ref() {
                            h(id);
                        }
                    };
                    crate::ime::read_loop(&rx, &brokered, own_ack);
                })?;
        }
        Ok(Self {
            child: Mutex::new(child),
            ime,
            acks,
            on_ack,
            brokered,
            overlay,
            current: Mutex::new(setup.overlay.clone()),
        })
    }

    /// Starts andruna_inputd beside servicemanager
    /// ([`ServiceManagerConfig::locate`] next to this executable) with
    /// guest root `<root>\inputd-root` and the current display and
    /// keyboard layout. `None` when there is no andruna_inputd.
    pub fn start_from_env(binder: &Binder, root: &Path) -> Option<io::Result<Self>> {
        let exe = std::env::current_exe().ok()?;
        let sm = ServiceManagerConfig::locate(exe.parent()?)?;
        let cfg = InputConfig::beside(&sm)?;
        Some(Self::start(
            binder,
            &cfg,
            &root.join("inputd-root"),
            &InputSetup::current(),
        ))
    }

    pub fn pid(&self) -> u32 {
        self.child.lock().unwrap_or_else(|e| e.into_inner()).id()
    }

    fn send(&self, msg: &[u8]) -> io::Result<()> {
        self.ime
            .send(msg, Send::NonBlock)
            .map_err(|e| io::Error::other(e.to_string()))
    }

    /// Committed text `id` for the focused editor; `on_taken` runs once
    /// the editor took it (at once when andruna_inputd does not
    /// acknowledge).
    pub fn send_commit(&self, id: u32, text: String) -> io::Result<()> {
        let r = self.send(&wire::encode(&Message::Event {
            seq: if self.acks { id } else { 0 },
            event: InputEvent::Ime(ImeEvent::Commit { text }),
        }));
        if (!self.acks || r.is_err())
            && let Some(h) = self
                .on_ack
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
        {
            h(id);
        }
        r
    }

    /// Where the acknowledgements of committed text go.
    pub fn set_commit_handler(&self, h: Box<dyn Fn(u32) + std::marker::Send + Sync>) {
        *self.on_ack.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
    }

    /// The channel for IME text of app-owned windows, which andruna_inputd
    /// gives only to an editor of the sender's uid.
    pub fn ime_channel(&self) -> &std::sync::Arc<crate::ime::Channel> {
        &self.brokered
    }

    /// IME text for the focused editor.
    pub fn send_ime(&self, e: ImeEvent) -> io::Result<()> {
        self.send(&wire::encode(&Message::Event {
            seq: 0,
            event: InputEvent::Ime(e),
        }))
    }

    /// The keyboard layout is `overlay`: when it differs from the one
    /// andruna_inputd has, it replaces the file and andruna_inputd reloads
    /// it (true).
    pub fn set_layout(&self, overlay: &str) -> io::Result<bool> {
        let mut cur = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if *cur == overlay {
            return Ok(false);
        }
        write_replace(&self.overlay, overlay.as_bytes())?;
        self.send(&header(KIND_LAYOUT_CHANGED))?;
        *cur = overlay.to_string();
        Ok(true)
    }

    /// Ends andruna_inputd.
    pub fn stop(&self) {
        let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = c.kill() {
            warn!("inputd_stop_failed", error = e);
        }
        let _ = c.wait();
    }
}

impl Drop for InputServices {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_message_is_a_bare_header() {
        let h = header(KIND_LAYOUT_CHANGED);
        assert_eq!(h.len(), HEADER_LEN);
        assert_eq!(u32::from_le_bytes(h[..4].try_into().unwrap()), 12);
        assert_eq!(u16::from_le_bytes(h[4..6].try_into().unwrap()), 0x40);
        // Not a kind the compositor's decoder accepts.
        assert!(wire::decode(&h).is_err());
    }

    #[test]
    fn replaced_file_has_the_new_contents() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("inputd-unit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("layout.kcm");
        write_replace(&f, b"one").unwrap();
        write_replace(&f, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        assert!(!f.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
