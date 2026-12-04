//! Task windows: sysd's compositor thread and one Windows window per
//! running app ([ADR 0055](../../../../docs/decisions/0055-compositor-in-sysd.md)).
//!
//! [`WindowManager`] owns one andruna-compositor [`Compositor`], started
//! with the first task window and kept for the life of sysd. A task:
//!
//! 1. [`WindowManager::open_task`] opens the window (title, icon,
//!    AppUserModelID `Andruna.App.<package>`, the icon as splash) and its
//!    window channel. The app's end ([`OpenedTask::app_channel`]) goes into
//!    the app process's launch handle list; its values there go into the
//!    host's `Attach`.
//! 2. When the app process runs, [`WindowManager::attach_app`] adds the
//!    task's main surface over the content and hands it to the process
//!    (the composition surface handle is duplicated into it); the app's
//!    producer binds a swap chain to it through the surface handshake. Its
//!    first present ends the splash ([`WindowManager::first_frame`]).
//! 3. Configuration changes resize the main surface (the compositor sends
//!    the configuration to the app itself).
//! 4. A close request from the user calls the close handler (the
//!    supervisor stops the app) and closes the window; when the app ends,
//!    the supervisor closes its window ([`WindowManager::close_package`]).
//!
//! 5. IME text the Windows input method composes in a task window, and
//!    keyboard layout changes, go to the input services
//!    ([`WindowManager::set_input_services`], andruna_inputd, ADR 0054),
//!    which deliver them to the focused editor and the apps' input device
//!    listeners.
//!
//! 6. The size a window opens at comes from the window size settings
//!    ([`settings`], ADR 0109): the app's preset or the global default,
//!    or where the user left the app's window last time; when the user
//!    moves or resizes a task window, the placement is saved for the app.
//!
//! 7. Every task window has the bottom bar with a back button below the
//!    app's window (ADR 0145), its chrome named in the UI language, and a
//!    location indicator while the app uses the location
//!    ([`WindowManager::location_used`]); clicking it calls the location
//!    choice handler ([`WindowManager::set_location_choice_handler`]),
//!    which opens the manual location choice (ADR 0136).
//!
//! 8. The title bar takes the app's color (ADR 0166): the cached theme
//!    color of the package's install when the window opens, then the
//!    color the window service reports for the resumed activity
//!    ([`WindowManager::set_app_color`]). The manager's setting
//!    (`titlebar=windows` in the window settings) turns it off; a change
//!    of the setting applies to open windows within a second.
//!
//! The window service (the system server's `window`, ADR 0085) builds on
//! the same calls: the supervisor tells it each task window's main surface
//! and frame ([`WindowNotice`], from [`WindowManager::set_listener`]), and
//! the window's `InputChannel` comes from [`WindowManager::input_channel`].

use std::collections::HashMap;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use andruna_compositor::channel::{DEFAULT_CAPACITY, InputChannel, InputPublisher};
use andruna_compositor::chrome::{ChromeText, LocationUse};
use andruna_compositor::compositor::{
    Compositor, Event, Splash, SplashColors, StartingWindow, SurfaceId, WindowId, WindowSpec,
};
use andruna_compositor::config::WindowLayout;
use andruna_compositor::geom::Rect;
use andruna_compositor::sys::gfx::Image;
use andruna_compositor::sys::toast::{
    ToastPresenter, monitor_anchor_of, primary_anchor, window_anchor,
};
use andruna_compositor::toast::{Anchor, Toast};

use crate::{info, warn};

pub mod settings;

pub use settings::{WindowOpening, WindowSettings, WindowSizeChoices};

/// What a task window shows.
#[derive(Clone, Debug, Default)]
pub struct TaskSpec {
    pub package: String,
    /// The activity (`None`: the launcher activity).
    pub activity: Option<String>,
    /// The window title (the app's label).
    pub title: String,
    /// The app's `.ico` file.
    pub icon: Option<PathBuf>,
    /// The splash's icon (the app's icon, or its theme's
    /// `windowSplashScreenAnimatedIcon`) and colors in light and dark
    /// mode, from the package's `starting-window.txt` (ADR 0165).
    pub splash_icon: Option<PathBuf>,
    pub splash_light: SplashColors,
    pub splash_dark: SplashColors,
    /// The title bar's color in the app's theme, light and dark mode, from
    /// the same file (ADR 0166): the window starts with it until the
    /// window service reports the running activity's.
    pub caption_light: Option<u32>,
    pub caption_dark: Option<u32>,
    /// Client size in pixels instead of the default (tests).
    pub client_size: Option<andruna_compositor::geom::Size>,
}

/// A task window opened for an app process that is about to start.
pub struct OpenedTask {
    pub window: WindowId,
    app_end: InputChannel,
}

impl OpenedTask {
    /// The app's end of the window channel: its handles go into the
    /// launch handle list ([`InputChannel::handles`]); dropped once the
    /// process has its copies.
    pub fn app_channel(&self) -> &InputChannel {
        &self.app_end
    }

    /// The `--compositor` form of the channel for the child, from the
    /// values its three handles got there (in [`InputChannel::handles`]
    /// order).
    pub fn child_arg(&self, values: &[usize]) -> Option<String> {
        let [section, to_app, to_compositor] = values else {
            return None;
        };
        Some(
            andruna_compositor::channel::ChannelHandles {
                section: *section,
                capacity: self.app_end.capacity(),
                to_app: *to_app,
                to_compositor: *to_compositor,
            }
            .to_arg(),
        )
    }
}

/// Called when the user closes a task window: (package, app process id).
pub type CloseHandler = Box<dyn Fn(&str, Option<u32>) + Send + Sync>;

/// Called when the user clicks a task window's location indicator:
/// (package, the window's title).
pub type LocationChoiceHandler = Box<dyn Fn(&str, &str) + Send + Sync>;

/// What happened to a task window whose app process has its surface.
#[derive(Clone, Debug)]
pub enum WindowNotice {
    /// The window's layout changed (configuration, size); the main
    /// surface was resized to it.
    Layout {
        package: String,
        pid: u32,
        surface: SurfaceId,
        layout: WindowLayout,
    },
    /// The window is gone.
    Closed { package: String, pid: u32 },
}

/// Receives [`WindowNotice`]s, on the compositor's event thread.
pub type WindowListener = Box<dyn Fn(WindowNotice) + Send + Sync>;

/// What changed about a package's task window, for the framework's
/// services (ADR 0088).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaskChange {
    /// The window's configuration: the first one (`changes` 0) or a change
    /// (`ActivityInfo.CONFIG_*` bits).
    Configuration { layout: WindowLayout, changes: u32 },
    /// The window is on another monitor (or its first one).
    Display(TaskDisplay),
}

/// The monitor a task window is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaskDisplay {
    pub width: u32,
    pub height: u32,
    /// Effective DPI (96 at 100%).
    pub dpi: u32,
    /// Refresh rate in Hz.
    pub refresh_hz: f32,
}

/// A task window as the background driver lists it (ADR 0164).
#[derive(Clone, Debug)]
pub struct TaskInfo {
    pub window: WindowId,
    pub package: String,
    pub title: String,
    pub pid: Option<u32>,
    /// The app window's size in pixels, once laid out.
    pub size: Option<(i32, i32)>,
    /// The app showed its first frame.
    pub drawn: bool,
    /// Windows' window handle.
    pub native: Option<isize>,
}

/// Called with each [`TaskChange`] of a package's task window.
pub type TaskHandler = Box<dyn Fn(&str, TaskChange) + Send + Sync>;

#[derive(Debug)]
struct Task {
    package: String,
    /// The window's title (the app's label).
    title: String,
    pid: Option<u32>,
    surface: Option<SurfaceId>,
    layout: Option<WindowLayout>,
    display: Option<TaskDisplay>,
    opened: Instant,
    first_frame: Option<Instant>,
    /// Surfaces of the app's other windows (dialogs, popups; ADR 0108).
    children: Vec<SurfaceId>,
    /// Shown: false while the window waits hidden to replace a
    /// launcher's starting window (ADR 0165).
    shown: bool,
    /// The app's title bar color (ADR 0166), shown while the manager's
    /// setting is on.
    app_color: Option<u32>,
}

#[derive(Default)]
struct State {
    tasks: HashMap<WindowId, Task>,
    /// The window started but did not open (the compositor failed); not
    /// retried until sysd restarts.
    failed: Option<String>,
}

/// sysd's task windows (see the module documentation).
pub struct WindowManager {
    compositor: Mutex<Option<Arc<Compositor>>>,
    state: Mutex<State>,
    changed: Condvar,
    on_close: Mutex<Option<Arc<CloseHandler>>>,
    on_task: Mutex<Option<Arc<TaskHandler>>>,
    input: Mutex<Option<Arc<crate::input::InputServices>>>,
    listener: Mutex<Option<Arc<WindowListener>>>,
    /// The toast bubble's thread, started with the first toast.
    toasts: Mutex<Option<ToastPresenter>>,
    /// The monitor each package's window was last on (toasts of an app
    /// without a visible window go there).
    toast_monitors: Mutex<HashMap<String, Anchor>>,
    /// Window size settings (`None`: the compositor's defaults, nothing
    /// remembered).
    window_settings: Mutex<Option<WindowSettings>>,
    on_location_choice: Mutex<Option<Arc<LocationChoiceHandler>>>,
    /// Starting windows offered by launchers for the next task window of
    /// a package (ADR 0165).
    starting: Mutex<HashMap<String, StartingWindow>>,
    /// Whether title bars take the app's color (ADR 0166), and the
    /// settings file's time when that was read.
    title_bar: Mutex<TitleBarSetting>,
}

/// The manager's title bar setting as last read (ADR 0166).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TitleBarSetting {
    app_color: bool,
    file_time: Option<std::time::SystemTime>,
}

/// How often open windows look for a change of the title bar setting.
const SETTINGS_POLL: Duration = Duration::from_millis(500);

fn content_rect(l: &WindowLayout) -> Rect {
    let b = l.config.window.app_bounds;
    Rect::new(0, 0, b.width().max(1), b.height().max(1))
}

impl WindowManager {
    /// A window manager; the compositor thread starts with the first window.
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            compositor: Mutex::new(None),
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            on_close: Mutex::new(None),
            on_task: Mutex::new(None),
            input: Mutex::new(None),
            listener: Mutex::new(None),
            toasts: Mutex::new(None),
            toast_monitors: Mutex::new(HashMap::new()),
            window_settings: Mutex::new(None),
            on_location_choice: Mutex::new(None),
            starting: Mutex::new(HashMap::new()),
            title_bar: Mutex::new(TitleBarSetting {
                app_color: true,
                file_time: None,
            }),
        })
    }

    /// What happens when the user clicks a location indicator (the
    /// supervisor opens the manager's location choice).
    pub fn set_location_choice_handler(&self, h: LocationChoiceHandler) {
        *self
            .on_location_choice
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(h));
    }

    /// `package` used the device's location (sysd's location broker): its
    /// task window shows the location indicator while it does (ADR 0145).
    /// Nothing happens without a window.
    pub fn location_used(&self, package: &str, u: LocationUse) {
        let Some(window) = self.window_of(package) else {
            return;
        };
        if let Some(c) = self.running() {
            let _ = c.location_used(window, u);
        }
    }

    /// Where window sizes are chosen and remembered (ADR 0109); `None`:
    /// every window opens at the default preset and nothing is saved.
    pub fn set_window_settings(&self, s: Option<WindowSettings>) {
        let setting = TitleBarSetting {
            app_color: s.as_ref().is_none_or(WindowSettings::app_title_bar),
            file_time: s.as_ref().and_then(WindowSettings::modified),
        };
        *self
            .window_settings
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = s;
        *self.title_bar.lock().unwrap_or_else(|e| e.into_inner()) = setting;
    }

    /// Whether title bars take the app's color now (ADR 0166).
    fn app_title_bar(&self) -> bool {
        self.title_bar
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .app_color
    }

    /// The color `window`'s title bar shows for the app's color `c`.
    fn shown_color(&self, c: Option<u32>) -> Option<u32> {
        c.filter(|_| self.app_title_bar())
    }

    /// The app's title bar color (ADR 0166): the resumed activity's status
    /// bar color, else its theme's primary color (`None`: neither, the
    /// Windows style). The window shows it while the manager's setting is
    /// on; the app is told nothing.
    pub fn set_app_color(&self, package: &str, color: Option<u32>) {
        let window = {
            let mut g = self.state();
            let Some((w, t)) = g.tasks.iter_mut().find(|(_, t)| t.package == package) else {
                return;
            };
            if t.app_color == color {
                return;
            }
            t.app_color = color;
            *w
        };
        if let Some(c) = self.running() {
            let _ = c.set_caption_color(window, self.shown_color(color));
        }
    }

    /// Reads the title bar setting again when the manager's file changed
    /// and applies a new value to every open window.
    fn check_title_bar_setting(&self) {
        let Some(s) = self.window_settings() else {
            return;
        };
        let file_time = s.modified();
        {
            let mut g = self.title_bar.lock().unwrap_or_else(|e| e.into_inner());
            if g.file_time == file_time {
                return;
            }
            g.file_time = file_time;
            let app_color = s.app_title_bar();
            if g.app_color == app_color {
                return;
            }
            g.app_color = app_color;
            info!("title_bar_setting", app_color = app_color);
        }
        let colors: Vec<(WindowId, Option<u32>)> = self
            .state()
            .tasks
            .iter()
            .map(|(w, t)| (*w, t.app_color))
            .collect();
        if let Some(c) = self.running() {
            for (w, color) in colors {
                let _ = c.set_caption_color(w, self.shown_color(color));
            }
        }
    }

    fn window_settings(&self) -> Option<WindowSettings> {
        self.window_settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Who hears about layout changes and closed windows of tasks whose
    /// app has its surface (`None`: nobody).
    pub fn set_listener(&self, l: Option<WindowListener>) {
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = l.map(Arc::new);
    }

    fn notify(&self, n: WindowNotice) {
        let l = self
            .listener
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(l) = l {
            l(n);
        }
    }

    /// The main surface handed to the task's app and the window's current
    /// layout; `None` until [`WindowManager::attach_app`] succeeded.
    pub fn surface_of(&self, window: WindowId) -> Option<(SurfaceId, WindowLayout)> {
        let g = self.state();
        let t = g.tasks.get(&window)?;
        Some((t.surface?, t.layout?))
    }

    /// Where IME text and keyboard layout changes go (`None`: nowhere).
    pub fn set_input_services(&self, s: Option<Arc<crate::input::InputServices>>) {
        *self.input.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    fn input_services(&self) -> Option<Arc<crate::input::InputServices>> {
        self.input.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// What happens when the user closes a task window (the window closes
    /// in any case).
    pub fn set_close_handler(&self, h: CloseHandler) {
        *self.on_close.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(h));
    }

    /// Who hears about task windows' configurations and displays (the
    /// system server, ADR 0088).
    pub fn set_task_handler(&self, h: TaskHandler) {
        *self.on_task.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(h));
    }

    fn task_changed(&self, package: &str, change: TaskChange) {
        let h = self
            .on_task
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(h) = h {
            h(package, change);
        }
    }

    /// The latest configuration and display of `package`'s task window.
    pub fn task_state(&self, package: &str) -> Option<(Option<WindowLayout>, Option<TaskDisplay>)> {
        self.state()
            .tasks
            .values()
            .find(|t| t.package == package)
            .map(|t| (t.layout, t.display))
    }

    /// The activity of `package`'s task window as its manifest declares it
    /// (the system server parsed it, ADR 0088): applied to the window
    /// (size compatibility for a non-resizable activity, minimum size),
    /// then the window's configuration afterwards. `Ok(None)` when the
    /// package has no task window.
    pub fn set_activity(
        self: &Arc<Self>,
        package: &str,
        activity: andruna_compositor::config::ActivitySpec,
    ) -> io::Result<Option<WindowLayout>> {
        let Some(window) = self.window_of(package) else {
            return Ok(None);
        };
        let c = self.compositor()?;
        c.set_activity(window, activity)?;
        // Commands run in order: this layout follows the new activity.
        let layout = c.layout(window)?;
        if let (Some(l), Some(t)) = (layout, self.state().tasks.get_mut(&window)) {
            t.layout = Some(l);
        }
        Ok(layout)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The compositor, started on first use.
    pub fn compositor(self: &Arc<Self>) -> io::Result<Arc<Compositor>> {
        let mut g = self.compositor.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = g.as_ref() {
            return Ok(c.clone());
        }
        if let Some(e) = &self.state().failed {
            return Err(io::Error::other(e.clone()));
        }
        let t = Instant::now();
        let (c, events) = Compositor::start().inspect_err(|e| {
            warn!("compositor_failed", error = e);
            self.state().failed = Some(format!("the compositor did not start: {e}"));
        })?;
        info!(
            "compositor_started",
            software = c.software,
            ms = format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0)
        );
        let c = Arc::new(c);
        let me = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("compositor-events".into())
            .spawn(move || event_loop(me, events))?;
        *g = Some(c.clone());
        Ok(c)
    }

    /// The running compositor, if it was started.
    fn running(&self) -> Option<Arc<Compositor>> {
        self.compositor
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// A launcher's starting window for the next task window of
    /// `package` (`None` withdraws an offer the window did not take): that
    /// window replaces it (ADR 0165).
    pub fn offer_starting_window(&self, package: &str, w: Option<StartingWindow>) {
        let mut g = self.starting.lock().unwrap_or_else(|e| e.into_inner());
        match w {
            Some(w) => g.insert(package.to_string(), w),
            None => g.remove(package),
        };
    }

    /// Waits up to `timeout` until `package`'s task window shows: at once
    /// for a window without a starting window, at the app's first frame
    /// for one that replaces a starting window.
    pub fn wait_shown(&self, package: &str, timeout: Duration) -> andruna_ipc::TaskWindowState {
        use andruna_ipc::TaskWindowState;
        let end = Instant::now() + timeout;
        let mut g = self.state();
        loop {
            match g.tasks.values().find(|t| t.package == package) {
                None => return TaskWindowState::Gone,
                Some(t) if t.shown => return TaskWindowState::Shown,
                Some(_) => {}
            }
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                return TaskWindowState::Pending;
            };
            g = self
                .changed
                .wait_timeout(g, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Opens a task window with its splash and window channel.
    pub fn open_task(self: &Arc<Self>, spec: &TaskSpec) -> io::Result<OpenedTask> {
        let c = self.compositor()?;
        let t = Instant::now();
        let splash = Splash::load(
            spec.splash_icon.as_deref().or(spec.icon.as_deref()),
            spec.splash_light,
            spec.splash_dark,
        );
        let starting = self
            .starting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&spec.package);
        let opening = self
            .window_settings()
            .map(|s| s.opening(&spec.package))
            .unwrap_or(WindowOpening {
                preset: Default::default(),
                placement: None,
            });
        let lang = crate::l10n::Lang::current();
        // The theme's color until the app reports its own (ADR 0166).
        let app_color = if andruna_compositor::sys::win::apps_use_dark_theme() {
            spec.caption_dark
        } else {
            spec.caption_light
        };
        let label = if spec.title.is_empty() {
            spec.package.as_str()
        } else {
            spec.title.as_str()
        };
        let text = |key: &str| crate::l10n::text(lang, key, &[("app", label)]);
        let window = c.create_window(WindowSpec {
            title: spec.title.clone(),
            // Always on: the manager has no setting for the window chrome
            // (ADR 0145).
            bottom_bar: true,
            chrome_text: ChromeText {
                back: text("chrome_back"),
                back_tip: text("chrome_back_tip"),
                location: text("chrome_location"),
                location_tip: text("chrome_location_tip"),
                rtl: lang.is_rtl(),
            },
            splash: Some(splash),
            starting_window: starting,
            client_size: spec.client_size,
            size_preset: opening.preset,
            placement: opening.placement,
            app_user_model_id: Some(andruna_pkg::desktop::app_user_model_id(&spec.package)),
            icon: spec.icon.clone(),
            caption_color: self.shown_color(app_color),
            ..Default::default()
        })?;
        let (comp_end, app_end) =
            InputChannel::pair(DEFAULT_CAPACITY).map_err(|e| io::Error::other(e.to_string()))?;
        if let Err(e) = c.attach_input(window, InputPublisher::new(comp_end)) {
            let _ = c.close(window);
            return Err(e);
        }
        let layout = c.layout(window).ok().flatten();
        self.state().tasks.insert(
            window,
            Task {
                package: spec.package.clone(),
                title: label.to_string(),
                pid: None,
                surface: None,
                layout,
                display: None,
                opened: t,
                first_frame: None,
                children: Vec::new(),
                shown: starting.is_none(),
                app_color,
            },
        );
        info!(
            "task_window_opened",
            package = spec.package,
            activity = spec.activity.as_deref().unwrap_or("-"),
            window = window.0,
            size = if starting.is_some() {
                "starting_window"
            } else if opening.placement.is_some() && spec.client_size.is_none() {
                "saved"
            } else {
                opening.preset.name()
            },
            ms = format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0)
        );
        Ok(OpenedTask { window, app_end })
    }

    /// The app process `pid` (`process`: a handle with
    /// `PROCESS_DUP_HANDLE`) draws the task: its main surface is added over
    /// the content and handed to it.
    pub fn attach_app(
        self: &Arc<Self>,
        window: WindowId,
        pid: u32,
        process: BorrowedHandle<'_>,
    ) -> io::Result<SurfaceId> {
        let c = self.compositor()?;
        let layout = match self.state().tasks.get(&window) {
            None => return Err(io::Error::other("no such task window")),
            Some(t) => t.layout,
        };
        let layout = match layout {
            Some(l) => l,
            None => c
                .layout(window)?
                .ok_or_else(|| io::Error::other("the window has no layout"))?,
        };
        let sid = c.add_app_surface(
            window,
            0,
            content_rect(&layout),
            process.as_raw_handle() as usize,
            false,
        )?;
        if let Some(t) = self.state().tasks.get_mut(&window) {
            t.pid = Some(pid);
            t.surface = Some(sid);
            t.layout = Some(layout);
        }
        Ok(sid)
    }

    /// Creates the window's `InputChannel` (ADR 0053) and returns the
    /// app's end, for the window session to hand to the app (the
    /// framework's `addToDisplay` reply). From then on keys, motion and
    /// focus go there as `InputMessage`s, and IME text goes to the input
    /// services instead of the window channel.
    pub fn input_channel(
        self: &Arc<Self>,
        window: WindowId,
    ) -> io::Result<andruna_seqpacket::SeqPacket> {
        if !self.state().tasks.contains_key(&window) {
            return Err(io::Error::other("no such task window"));
        }
        self.compositor()?.create_input_channel(window)
    }

    /// An InputChannel for another window of the task window's app (ADR
    /// 0108): its id and the app's end.
    pub fn child_input(
        self: &Arc<Self>,
        window: WindowId,
    ) -> io::Result<(u64, andruna_seqpacket::SeqPacket)> {
        if !self.state().tasks.contains_key(&window) {
            return Err(io::Error::other("no such task window"));
        }
        self.compositor()?.create_child_input(window)
    }

    /// Places a channel from [`WindowManager::child_input`]: its window's
    /// frame relative to the task window, the surface it draws into (a
    /// child surface of the window, or none) and its flags.
    pub fn bind_child_input(
        self: &Arc<Self>,
        window: WindowId,
        id: u64,
        surface: SurfaceId,
        rect: andruna_compositor::geom::Rect,
        flags: andruna_compositor::child_input::ChildFlags,
    ) -> io::Result<()> {
        let surface = self.is_child(window, surface).then_some(surface);
        self.compositor()?
            .bind_child_input(window, id, surface, rect, flags)
    }

    /// Removes a channel from [`WindowManager::child_input`].
    pub fn remove_child_input(self: &Arc<Self>, window: WindowId, id: u64) -> io::Result<()> {
        self.compositor()?.remove_child_input(window, id)
    }

    /// A further window is hidden: its channel takes no input until it is
    /// placed again.
    pub fn unplace_child_input(self: &Arc<Self>, window: WindowId, id: u64) -> io::Result<()> {
        self.compositor()?.unplace_child_input(window, id)
    }

    /// Adds a surface for another window of the task window's app (a
    /// dialog, a popup; ADR 0108) at z order `z` (above the main surface's
    /// 0) and `rect` relative to the task window's frame, and hands it to
    /// the app's process on the window channel, as the main surface.
    pub fn add_child_surface(
        self: &Arc<Self>,
        window: WindowId,
        z: i32,
        rect: andruna_compositor::geom::Rect,
        translucent: bool,
        process: BorrowedHandle<'_>,
    ) -> io::Result<SurfaceId> {
        if z <= 0 {
            return Err(io::Error::other(
                "a child surface is above the main surface",
            ));
        }
        if !self.state().tasks.contains_key(&window) {
            return Err(io::Error::other("no such task window"));
        }
        let c = self.compositor()?;
        let sid = c.add_app_surface(
            window,
            z,
            rect,
            process.as_raw_handle() as usize,
            translucent,
        )?;
        match self.state().tasks.get_mut(&window) {
            Some(t) => t.children.push(sid),
            None => {
                let _ = c.remove_surface(window, sid);
                return Err(io::Error::other("the task window closed"));
            }
        }
        Ok(sid)
    }

    fn is_child(&self, window: WindowId, sid: SurfaceId) -> bool {
        self.state()
            .tasks
            .get(&window)
            .is_some_and(|t| t.children.contains(&sid))
    }

    /// Moves and resizes a surface added with
    /// [`WindowManager::add_child_surface`].
    pub fn layout_child_surface(
        self: &Arc<Self>,
        window: WindowId,
        sid: SurfaceId,
        rect: andruna_compositor::geom::Rect,
    ) -> io::Result<()> {
        if !self.is_child(window, sid) {
            return Err(io::Error::other("not a child surface of the window"));
        }
        let c = self.compositor()?;
        c.move_surface(window, sid, rect.left, rect.top)?;
        c.resize_surface(
            window,
            sid,
            rect.width().max(1) as u32,
            rect.height().max(1) as u32,
        )
    }

    /// Removes a surface added with [`WindowManager::add_child_surface`].
    pub fn remove_child_surface(
        self: &Arc<Self>,
        window: WindowId,
        sid: SurfaceId,
    ) -> io::Result<()> {
        let removed = match self.state().tasks.get_mut(&window) {
            Some(t) => {
                let before = t.children.len();
                t.children.retain(|c| *c != sid);
                t.children.len() != before
            }
            None => false,
        };
        if !removed {
            return Err(io::Error::other("not a child surface of the window"));
        }
        self.compositor()?.remove_surface(window, sid)
    }

    /// The open task windows, oldest first (the background driver's
    /// `list`).
    pub fn tasks(&self) -> Vec<TaskInfo> {
        let mut v: Vec<(Instant, TaskInfo)> = self
            .state()
            .tasks
            .iter()
            .map(|(w, t)| {
                let size = t.layout.map(|l| {
                    let b = l.config.window.bounds;
                    (b.width(), b.height())
                });
                (
                    t.opened,
                    TaskInfo {
                        window: *w,
                        package: t.package.clone(),
                        title: t.title.clone(),
                        pid: t.pid,
                        size,
                        drawn: t.first_frame.is_some(),
                        native: None,
                    },
                )
            })
            .collect();
        v.sort_by_key(|(at, _)| *at);
        v.into_iter()
            .map(|(_, mut t)| {
                t.native = self.native_window(t.window);
                t
            })
            .collect()
    }

    /// Input for the task's app straight into its window's input path,
    /// without Windows' input stack: no foreground change, no activation,
    /// no cursor move (ADR 0164, [`andruna_compositor::drive`]).
    pub fn drive(
        &self,
        window: WindowId,
        g: &andruna_compositor::drive::Gesture,
    ) -> io::Result<()> {
        let c = self
            .running()
            .ok_or_else(|| io::Error::other("no compositor"))?;
        andruna_compositor::drive::perform(&c, window, g)
    }

    /// Waits until the window's input is all handled and its picture
    /// stays the same for `quiet` (two screenshots that far apart are
    /// equal). False when `timeout` passed first.
    pub fn wait_idle(
        &self,
        window: WindowId,
        quiet: Duration,
        timeout: Duration,
    ) -> io::Result<bool> {
        let c = self
            .running()
            .ok_or_else(|| io::Error::other("no compositor"))?;
        let end = Instant::now() + timeout;
        let mut last: Option<Image> = None;
        loop {
            let idle = c.input_idle(window)?;
            let shot = c.screenshot(window)?;
            let same = last.as_ref().is_some_and(|l| {
                (l.width, l.height) == (shot.width, shot.height) && l.bgra == shot.bgra
            });
            if idle && same {
                return Ok(true);
            }
            last = Some(shot);
            if Instant::now() + quiet > end {
                return Ok(false);
            }
            std::thread::sleep(quiet);
        }
    }

    /// The task window of `package`.
    pub fn window_of(&self, package: &str) -> Option<WindowId> {
        self.state()
            .tasks
            .iter()
            .find(|(_, t)| t.package == package)
            .map(|(w, _)| *w)
    }

    /// Brings the package's window forward: `None` when it has none.
    pub fn focus_package(&self, package: &str) -> Option<bool> {
        let w = self.window_of(package)?;
        let c = self.running()?;
        Some(c.focus(w).unwrap_or(false))
    }

    /// Closes the package's window (its app ended); `pid` limits it to the
    /// window of that process.
    pub fn close_package(&self, package: &str, pid: Option<u32>) {
        let ws: Vec<WindowId> = self
            .state()
            .tasks
            .iter()
            .filter(|(_, t)| t.package == package && (pid.is_none() || t.pid == pid))
            .map(|(w, _)| *w)
            .collect();
        for w in ws {
            self.close(w);
        }
    }

    /// Closes a task window.
    pub fn close(&self, window: WindowId) {
        if let Some(c) = self.running() {
            let _ = c.close(window);
        }
    }

    /// The Windows window handle of a task window.
    /// Shows a text toast of `package` (ADR 0096): the bubble at the bottom
    /// center of its window, or of the monitor it last used when it has no
    /// visible window. One toast shows at a time; they queue.
    pub fn show_toast(self: &Arc<Self>, package: &str, text: String, duration: Duration) {
        let mut g = self.toasts.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            let me = Arc::downgrade(self);
            let anchor = Box::new(move |package: &str| {
                me.upgrade()
                    .map(|wm| wm.toast_anchor(package))
                    .unwrap_or_else(primary_anchor)
            });
            match ToastPresenter::start(anchor) {
                Ok(p) => *g = Some(p),
                Err(e) => {
                    warn!("toast_failed", package = package, error = e);
                    return;
                }
            }
        }
        if let Some(p) = g.as_ref() {
            p.show(Toast {
                package: package.to_string(),
                text,
                duration,
            });
        }
    }

    /// Where a toast of `package` goes now.
    fn toast_anchor(&self, package: &str) -> Anchor {
        let hwnd = self.window_of(package).and_then(|w| self.native_window(w));
        let mut last = self
            .toast_monitors
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(h) = hwnd {
            // Remembered for when the window is gone or minimized.
            last.insert(package.to_string(), monitor_anchor_of(h));
            if let Some(a) = window_anchor(h) {
                return a;
            }
        }
        last.get(package).copied().unwrap_or_else(primary_anchor)
    }

    pub fn native_window(&self, window: WindowId) -> Option<isize> {
        self.running()?.native_window(window).ok().flatten()
    }

    /// The package whose task window is the Windows window `hwnd`.
    pub fn package_of_native(&self, hwnd: isize) -> Option<String> {
        let tasks: Vec<(WindowId, String)> = self
            .state()
            .tasks
            .iter()
            .map(|(w, t)| (*w, t.package.clone()))
            .collect();
        tasks
            .into_iter()
            .find(|(w, _)| self.native_window(*w) == Some(hwnd))
            .map(|(_, p)| p)
    }

    /// The window as displayed.
    pub fn screenshot(&self, window: WindowId) -> io::Result<Image> {
        self.running()
            .ok_or_else(|| io::Error::other("no compositor"))?
            .screenshot(window)
    }

    /// Waits up to `timeout` for the task's first frame; returns when the
    /// compositor applied it.
    pub fn first_frame(&self, window: WindowId, timeout: Duration) -> Option<Instant> {
        let end = Instant::now() + timeout;
        let mut g = self.state();
        loop {
            match g.tasks.get(&window) {
                None => return None,
                Some(t) if t.first_frame.is_some() => return t.first_frame,
                Some(_) => {}
            }
            let left = end.checked_duration_since(Instant::now())?;
            g = self
                .changed
                .wait_timeout(g, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Waits up to `timeout` until the window is gone; true when it is.
    pub fn wait_closed(&self, window: WindowId, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        let mut g = self.state();
        loop {
            if !g.tasks.contains_key(&window) {
                return true;
            }
            let Some(left) = end.checked_duration_since(Instant::now()) else {
                return false;
            };
            g = self
                .changed
                .wait_timeout(g, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Number of open task windows.
    pub fn count(&self) -> usize {
        self.state().tasks.len()
    }

    /// Closes every window and stops the compositor thread.
    pub fn shutdown(&self) {
        let c = self
            .compositor
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(c);
    }

    fn handle(&self, e: Event) {
        match e {
            Event::Configuration {
                window,
                layout,
                changes,
            } => {
                let (surface, package, owner) = {
                    let mut g = self.state();
                    let Some(t) = g.tasks.get_mut(&window) else {
                        return;
                    };
                    t.layout = Some(layout);
                    (t.surface, t.package.clone(), t.pid)
                };
                if let (Some(sid), true, Some(c)) = (surface, changes != 0, self.running()) {
                    let r = content_rect(&layout);
                    let _ = c.resize_surface(window, sid, r.width() as u32, r.height() as u32);
                }
                // The task's configuration first: the window service's
                // IWindow.resized for the new frame carries it (ADR 0088).
                self.task_changed(&package, TaskChange::Configuration { layout, changes });
                if let (Some(sid), Some(pid)) = (surface, owner) {
                    self.notify(WindowNotice::Layout {
                        package: package.clone(),
                        pid,
                        surface: sid,
                        layout,
                    });
                }
            }
            Event::Display {
                window,
                dpi,
                size,
                refresh_period_ns,
                ..
            } => {
                let d = TaskDisplay {
                    width: size.width.max(1) as u32,
                    height: size.height.max(1) as u32,
                    dpi,
                    refresh_hz: refresh_period_ns
                        .filter(|p| *p > 0)
                        .map_or(60.0, |p| (1e9 / p as f64) as f32),
                };
                let package = {
                    let mut g = self.state();
                    let Some(t) = g.tasks.get_mut(&window) else {
                        return;
                    };
                    t.display = Some(d);
                    t.package.clone()
                };
                info!(
                    "task_display",
                    package = package,
                    width = d.width,
                    height = d.height,
                    dpi = d.dpi,
                    hz = format!("{:.2}", d.refresh_hz)
                );
                self.task_changed(&package, TaskChange::Display(d));
            }
            Event::SurfacePresented {
                window,
                width,
                height,
                ..
            } => {
                let mut g = self.state();
                if let Some(t) = g.tasks.get_mut(&window)
                    && t.first_frame.is_none()
                {
                    let now = Instant::now();
                    t.first_frame = Some(now);
                    info!(
                        "first_frame",
                        package = t.package,
                        pid = t.pid.unwrap_or(0),
                        width = width,
                        height = height,
                        ms = format!("{:.1}", (now - t.opened).as_secs_f64() * 1000.0)
                    );
                    self.changed.notify_all();
                }
            }
            Event::Placement { window, placement } => {
                let package = self.state().tasks.get(&window).map(|t| t.package.clone());
                if let (Some(package), Some(s)) = (package, self.window_settings()) {
                    match s.remember(&package, &placement) {
                        Ok(true) => info!(
                            "window_placement_saved",
                            package = package,
                            left = placement.left,
                            top = placement.top,
                            width_dip = placement.width_dip,
                            height_dip = placement.height_dip
                        ),
                        Ok(false) => {}
                        Err(e) => warn!("window_placement_failed", package = package, error = e),
                    }
                }
            }
            Event::LocationIndicator { window } => {
                let task = self
                    .state()
                    .tasks
                    .get(&window)
                    .map(|t| (t.package.clone(), t.title.clone()));
                if let Some((package, title)) = task {
                    info!("location_choice_requested", package = package);
                    let h = self
                        .on_location_choice
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    if let Some(h) = h {
                        let _ = std::thread::Builder::new()
                            .name("location-choice".into())
                            .spawn(move || h(&package, &title));
                    }
                }
            }
            Event::CloseRequested { window } => {
                let task = self
                    .state()
                    .tasks
                    .get(&window)
                    .map(|t| (t.package.clone(), t.pid));
                if let Some((package, pid)) = task {
                    info!(
                        "task_window_close_requested",
                        package = package,
                        window = window.0
                    );
                    let h = self
                        .on_close
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    if let Some(h) = h {
                        // The handler may wait for the app to end.
                        let _ = std::thread::Builder::new()
                            .name("task-close".into())
                            .spawn(move || h(&package, pid));
                    }
                }
                self.close(window);
            }
            Event::ImeCommit { window, id, text } => {
                // Committed text: the compositor holds the key events typed
                // after it until the editor took it (andruna_inputd's
                // acknowledgement), so both arrive in the typed order.
                let comp = self
                    .compositor
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let release = move |id: u32| {
                    if let Some(c) = &comp {
                        let _ = c.ime_committed(id);
                    }
                };
                let known = self.state().tasks.contains_key(&window);
                match self.input_services() {
                    Some(s) if known => {
                        s.set_commit_handler(Box::new(release));
                        if let Err(e) = s.send_commit(id, text) {
                            warn!("ime_text_lost", window = window.0, error = e);
                        }
                    }
                    _ => {
                        if known {
                            warn!(
                                "ime_text_lost",
                                window = window.0,
                                error = "no input services"
                            );
                        }
                        release(id);
                    }
                }
            }
            Event::Input {
                window,
                event: andruna_compositor::input::InputEvent::Ime(ime),
                ..
            } => {
                if !self.state().tasks.contains_key(&window) {
                    return;
                }
                match self.input_services() {
                    Some(s) => {
                        if let Err(e) = s.send_ime(ime) {
                            warn!("ime_text_lost", window = window.0, error = e);
                        }
                    }
                    None => warn!(
                        "ime_text_lost",
                        window = window.0,
                        error = "no input services"
                    ),
                }
            }
            Event::KeyboardLayout { layout, kcm } => {
                if let Some(s) = self.input_services() {
                    match s.set_layout(&kcm) {
                        Ok(true) => info!("keyboard_layout", layout = format!("{layout:#x}")),
                        Ok(false) => {}
                        Err(e) => warn!("keyboard_layout_failed", error = e),
                    }
                }
            }
            Event::Shown { window } => {
                let mut g = self.state();
                if let Some(t) = g.tasks.get_mut(&window) {
                    t.shown = true;
                    info!(
                        "task_window_shown",
                        package = t.package,
                        window = window.0,
                        ms = format!("{:.1}", t.opened.elapsed().as_secs_f64() * 1000.0)
                    );
                }
                self.changed.notify_all();
            }
            Event::Destroyed { window } => {
                let gone = self.state().tasks.remove(&window);
                if let Some(t) = gone {
                    info!("task_window_closed", package = t.package, window = window.0);
                    if let (Some(pid), Some(_)) = (t.pid, t.surface) {
                        self.notify(WindowNotice::Closed {
                            package: t.package,
                            pid,
                        });
                    }
                }
                self.changed.notify_all();
            }
            _ => {}
        }
    }
}

fn event_loop(wm: Weak<WindowManager>, events: Receiver<Event>) {
    use std::sync::mpsc::RecvTimeoutError;
    // Ends when the compositor thread ends (its sender is dropped).
    let mut checked = Instant::now();
    loop {
        let e = events.recv_timeout(SETTINGS_POLL);
        let Some(wm) = wm.upgrade() else { break };
        // The manager's title bar setting, at most every SETTINGS_POLL (a
        // file time read).
        if checked.elapsed() >= SETTINGS_POLL {
            checked = Instant::now();
            wm.check_title_bar_setting();
        }
        match e {
            Ok(e) => wm.handle(e),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(wm) = wm.upgrade() {
        // The compositor is gone: so are its windows.
        wm.state().tasks.clear();
        wm.changed.notify_all();
    }
}
