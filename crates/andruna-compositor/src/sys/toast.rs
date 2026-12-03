//! The toast bubble's window (ADR 0096): a top-most, layered, click-through
//! window that never takes the focus or appears in the taskbar, drawn with
//! Direct2D and DirectWrite into a bitmap with per-pixel alpha and faded
//! with `UpdateLayeredWindow`. [`ToastPresenter`] runs it on a thread of
//! its own, fed by [`crate::toast::ToastQueue`].
//!
//! The same kind of window shows the window chrome's tooltips
//! ([`Tooltip`], ADR 0145), on the compositor thread.

use std::ffi::c_void;
use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget,
    ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_LINE_METRICS, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

use super::win;
use crate::geom::{Rect, Size};
use crate::toast::{Anchor, FADE, Metrics, TipMetrics, Toast, ToastQueue, is_rtl_text, place};

fn to_io(e: windows::core::Error) -> io::Error {
    io::Error::other(e)
}

/// Windows' "Animation effects" (Settings > Accessibility > Visual effects).
pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    // SAFETY: `on` is a valid BOOL out pointer, as the action requires.
    let r = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    r.is_err() || on.as_bool()
}

/// The work area and DPI of the primary monitor.
pub fn primary_anchor() -> Anchor {
    // SAFETY: no pointers but valid out structures.
    unsafe {
        monitor_anchor(MonitorFromPoint(
            POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        ))
    }
}

/// The work area and DPI of the monitor `hwnd` is on.
pub fn monitor_anchor_of(hwnd: isize) -> Anchor {
    // SAFETY: MonitorFromWindow tolerates any handle value.
    unsafe {
        monitor_anchor(MonitorFromWindow(
            HWND(hwnd as *mut c_void),
            MONITOR_DEFAULTTONEAREST,
        ))
    }
}

unsafe fn monitor_anchor(m: windows::Win32::Graphics::Gdi::HMONITOR) -> Anchor {
    let mut i = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dx, mut dy) = (96u32, 96u32);
    // SAFETY: valid out pointers; `m` is a monitor handle or null (then
    // both calls fail and the defaults stay).
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    let r = i.rcWork;
    Anchor {
        area: Rect::new(r.left, r.top, r.right, r.bottom),
        dpi: dx,
    }
}

/// The visible rectangle (without DWM's invisible resize borders) of a
/// visible, not minimized window, with its DPI.
pub fn window_anchor(hwnd: isize) -> Option<Anchor> {
    let h = HWND(hwnd as *mut c_void);
    // SAFETY: these calls tolerate any handle value.
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
    }
    let r = win::visible_rect(win::Hwnd(hwnd));
    if r.is_empty() {
        return None;
    }
    Some(Anchor {
        area: r,
        dpi: win::dpi(win::Hwnd(hwnd)),
    })
}

/// Where a toast of a package goes.
pub type AnchorFn = Box<dyn Fn(&str) -> Anchor + Send>;

enum Cmd {
    Show(Toast),
    RemovePackage(String),
    Stop,
}

/// What the window shows, for tests and logs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub visible: bool,
    pub rect: Rect,
    pub text: String,
    pub package: String,
    /// Toasts drawn so far.
    pub count: u64,
    /// How the last bubble was drawn.
    pub drawn: Drawn,
}

/// How a bubble's text was laid out and drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// The bubble's size.
    pub size: Size,
    /// Where the text's ink box is in the bubble.
    pub text: Rect,
    /// The padding the text keeps from the bubble's edges.
    pub padding: (i32, i32),
    /// Lines shown.
    pub lines: u32,
    /// The text did not fit in the lines a toast has: its end is an
    /// ellipsis.
    pub trimmed: bool,
    /// The text reads right to left (right-aligned).
    pub rtl: bool,
    /// The bubble's pixels, premultiplied BGRA, rows of `size.width`.
    pub pixels: Vec<u32>,
}

/// The toast thread.
pub struct ToastPresenter {
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
    shown: Arc<Mutex<Shown>>,
}

impl ToastPresenter {
    pub fn start(anchor: AnchorFn) -> io::Result<Self> {
        let (tx, rx) = channel();
        let shown = Arc::new(Mutex::new(Shown::default()));
        let s = shown.clone();
        let thread = std::thread::Builder::new()
            .name("andruna-toasts".into())
            .spawn(move || run(rx, anchor, s))?;
        Ok(Self {
            tx,
            thread: Some(thread),
            shown,
        })
    }

    /// Queues a toast (dropped when its package has too many queued).
    pub fn show(&self, toast: Toast) {
        let _ = self.tx.send(Cmd::Show(toast));
    }

    /// Drops a package's toasts.
    pub fn remove_package(&self, package: &str) {
        let _ = self.tx.send(Cmd::RemovePackage(package.to_string()));
    }

    pub fn shown(&self) -> Shown {
        self.shown.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for ToastPresenter {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(rx: Receiver<Cmd>, anchor: AnchorFn, shown: Arc<Mutex<Shown>>) {
    win::init_thread();
    let fade = || {
        if animations_enabled() {
            FADE
        } else {
            Duration::ZERO
        }
    };
    let mut q = ToastQueue::new(fade());
    let mut window: Option<Bubble> = None;
    let mut drawn = 0u64;
    loop {
        let now = Instant::now();
        let cmd = match q.next_change(now) {
            Some(d) => rx.recv_timeout(d),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match cmd {
            Ok(Cmd::Show(t)) => {
                if q.is_idle() {
                    q.set_fade(fade());
                }
                // Beyond MAX_PACKAGE_TOASTS the toast is dropped, as on Android.
                let _ = q.push(t);
            }
            Ok(Cmd::RemovePackage(p)) => q.remove_package(&p),
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        pump();
        let frame = q
            .frame(Instant::now())
            .map(|f| (f.toast.clone(), f.generation, f.alpha));
        match frame {
            Some((toast, generation, alpha)) => {
                if window.is_none() {
                    window = Bubble::new(TOAST_CLASS).ok();
                }
                let Some(b) = window.as_mut() else { continue };
                if generation != drawn {
                    drawn = generation;
                    let a = anchor(&toast.package);
                    match b.draw_toast(&toast.text, &a) {
                        Ok((rect, d)) => {
                            let mut s = shown.lock().unwrap_or_else(|e| e.into_inner());
                            s.rect = rect;
                            s.text = toast.text.clone();
                            s.package = toast.package.clone();
                            s.count += 1;
                            s.drawn = d;
                        }
                        Err(_) => continue,
                    }
                }
                b.set_alpha((alpha * 255.0).round() as u8);
                shown.lock().unwrap_or_else(|e| e.into_inner()).visible = true;
            }
            None => {
                if let Some(b) = window.as_mut()
                    && b.visible
                {
                    b.hide();
                    shown.lock().unwrap_or_else(|e| e.into_inner()).visible = false;
                }
            }
        }
    }
}

/// Handles the thread's window messages (a layered window needs none of
/// its own, but the queue must not fill).
fn pump() {
    let mut m = MSG::default();
    // SAFETY: `m` is a valid out structure; messages of this thread only.
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Never activated, never hit: the bubble is click-through.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: the default procedure with the message's own arguments.
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

const TOAST_CLASS: PCWSTR = w!("AndrunaToast");
const TOOLTIP_CLASS: PCWSTR = w!("AndrunaTooltip");

/// How a bubble looks.
struct Style {
    padding: (i32, i32),
    font_px: f32,
    max_text_width: i32,
    max_lines: u32,
    radius: f32,
}

/// A bubble window and what it is drawn with.
struct Bubble {
    hwnd: HWND,
    screen: HDC,
    mem: HDC,
    bitmap: Option<(HBITMAP, HGDIOBJ, *mut u32)>,
    size: (i32, i32),
    pos: (i32, i32),
    d2d: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    dwrite: IDWriteFactory,
    visible: bool,
}

impl Bubble {
    fn new(class: PCWSTR) -> io::Result<Self> {
        // SAFETY: Win32 and COM calls with valid arguments; every handle is
        // released in Drop.
        unsafe {
            let inst = GetModuleHandleW(None).map_err(to_io)?;
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: inst.into(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                class,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(inst.into()),
                None,
            )
            .map_err(to_io)?;
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(to_io)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                // Physical pixels: the text is measured and drawn at the
                // same font size in pixels.
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let target = d2d.CreateDCRenderTarget(&props).map_err(to_io)?;
            // The bitmap has an alpha channel: ClearType needs an opaque one.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dwrite: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(to_io)?;
            Ok(Self {
                hwnd,
                screen,
                mem,
                bitmap: None,
                size: (0, 0),
                pos: (0, 0),
                d2d,
                target,
                dwrite,
                visible: false,
            })
        }
    }

    fn format(&self, s: &Style, rtl: bool) -> windows::core::Result<IDWriteTextFormat> {
        // SAFETY: COM calls with valid arguments.
        unsafe {
            let f = self.dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                s.font_px,
                w!(""),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            f.SetReadingDirection(if rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            })?;
            // Lines start where the text's reading direction starts (right
            // aligned for Hebrew), as Android's toast text view aligns them.
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            let sign = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            f.SetTrimming(&trimming, &sign)?;
            Ok(f)
        }
    }

    /// Lays out `text`: wrapped at the style's widest, at most its lines
    /// (the rest trimmed with an ellipsis), then the layout box shrunk to
    /// the widest line, so the text is drawn where it was measured. The
    /// layout, its box's size, the lines shown and whether text was cut.
    fn layout(
        &self,
        text: &[u16],
        f: &IDWriteTextFormat,
        s: &Style,
    ) -> windows::core::Result<(IDWriteTextLayout, f32, f32, u32, bool)> {
        let max = s.max_text_width.max(1) as f32;
        // SAFETY: COM calls with valid arguments and out buffers.
        unsafe {
            let l = self.dwrite.CreateTextLayout(text, f, max, f32::MAX / 4.0)?;
            let mut n = 0u32;
            let _ = l.GetLineMetrics(None, &mut n);
            let mut lines = vec![DWRITE_LINE_METRICS::default(); n as usize];
            l.GetLineMetrics(Some(&mut lines), &mut n)?;
            let shown = (n as usize).min(s.max_lines as usize).max(1);
            let height: f32 = lines.iter().take(shown).map(|l| l.height).sum();
            let trimmed = lines.len() > shown;
            // Lines past the limit are trimmed with an ellipsis; a little
            // slack so rounding never hides the last line.
            l.SetMaxHeight(height.max(1.0) + 0.5)?;
            let mut tm = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut tm)?;
            // The widest line decides the bubble's width; the box shrinks
            // to it, so alignment within the box is alignment within the
            // bubble (the lines wrap where they did: each is narrower).
            let mut width = tm.width.min(max).ceil().max(1.0);
            l.SetMaxWidth(width)?;
            // In the narrower box a line may lay out a little wider than
            // measured (right-to-left lines with their trailing space at
            // the left): widen the box until the ink is inside it, never
            // past the widest, so nothing is drawn into the padding.
            for _ in 0..2 {
                l.GetMetrics(&mut tm)?;
                let over = (-tm.left).max(0.0) + (tm.left + tm.width - width).max(0.0);
                if over <= 0.0 || width >= max {
                    break;
                }
                width = (width + over).ceil().min(max);
                l.SetMaxWidth(width)?;
            }
            Ok((l, width, height.ceil(), shown as u32, trimmed))
        }
    }

    /// Draws `text` in a bubble of `style` with the theme's colors; the
    /// bubble's size and how it was drawn.
    fn render(&mut self, text: &str, s: &Style, rtl: bool) -> io::Result<Drawn> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let f = self.format(s, rtl).map_err(to_io)?;
        let (layout, tw, th, lines, trimmed) = self.layout(&wide, &f, s).map_err(to_io)?;
        let (px, py) = s.padding;
        let w = tw as i32 + 2 * px;
        let h = th as i32 + 2 * py;
        self.resize(w, h)?;
        let dark = win::apps_use_dark_theme();
        let (bg, fg, edge) = if dark {
            (
                rgba(0x2c2c2c, 1.0),
                rgba(0xf2f2f2, 1.0),
                rgba(0xffffff, 0.08),
            )
        } else {
            (
                rgba(0xf3f3f3, 1.0),
                rgba(0x1a1a1a, 1.0),
                rgba(0x000000, 0.08),
            )
        };
        let radius = s.radius.min(h as f32 / 2.0);
        let mut tm = DWRITE_TEXT_METRICS::default();
        // SAFETY: COM calls on the render target bound to our DC; `layout`
        // outlives the draw.
        unsafe {
            layout.GetMetrics(&mut tm).map_err(to_io)?;
            let bounds = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            self.target.BindDC(self.mem, &bounds).map_err(to_io)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&rgba(0, 0.0)));
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.5,
                    top: 0.5,
                    right: w as f32 - 0.5,
                    bottom: h as f32 - 0.5,
                },
                radiusX: radius,
                radiusY: radius,
            };
            let b = self
                .target
                .CreateSolidColorBrush(&bg, None)
                .map_err(to_io)?;
            self.target.FillRoundedRectangle(&rr, &b);
            let e = self
                .target
                .CreateSolidColorBrush(&edge, None)
                .map_err(to_io)?;
            self.target.DrawRoundedRectangle(&rr, &e, 1.0, None);
            let t = self
                .target
                .CreateSolidColorBrush(&fg, None)
                .map_err(to_io)?;
            self.target.DrawTextLayout(
                windows_numerics::Vector2 {
                    X: px as f32,
                    Y: py as f32,
                },
                &layout,
                &t,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            self.target.EndDraw(None, None).map_err(to_io)?;
            let _ = GdiFlush();
        }
        let text_box = Rect::new(
            px + tm.left.floor() as i32,
            py + tm.top.floor() as i32,
            px + (tm.left + tm.width).ceil() as i32,
            py + (tm.top + tm.height).ceil() as i32,
        );
        Ok(Drawn {
            size: Size::new(w, h),
            text: text_box,
            padding: (px, py),
            lines,
            trimmed,
            rtl,
            pixels: self.pixels(),
        })
    }

    /// Draws the bubble for a toast's `text` and places it for `anchor`.
    fn draw_toast(&mut self, text: &str, anchor: &Anchor) -> io::Result<(Rect, Drawn)> {
        let m = Metrics::for_anchor(anchor);
        let style = Style {
            padding: (m.padding_x, m.padding_y),
            font_px: m.font_px,
            max_text_width: m.max_text_width,
            max_lines: m.max_lines,
            radius: 24.0 * anchor.dpi.max(1) as f32 / 96.0,
        };
        let d = self.render(text, &style, is_rtl_text(text))?;
        let rect = place(anchor, d.size.width, d.size.height);
        self.pos = (rect.left, rect.top);
        Ok((rect, d))
    }

    /// The bitmap's pixels.
    fn pixels(&self) -> Vec<u32> {
        let Some((_, _, bits)) = self.bitmap else {
            return Vec::new();
        };
        let n = (self.size.0.max(0) * self.size.1.max(0)) as usize;
        if bits.is_null() || n == 0 {
            return Vec::new();
        }
        // SAFETY: the DIB section selected in `mem` has `size` pixels of 32
        // bits; drawing to it was flushed.
        unsafe { std::slice::from_raw_parts(bits, n) }.to_vec()
    }

    fn resize(&mut self, w: i32, h: i32) -> io::Result<()> {
        if self.size == (w, h) && self.bitmap.is_some() {
            return Ok(());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `info` describes a top-down 32-bit DIB; the old bitmap is
        // deselected before it is deleted.
        unsafe {
            let bmp = CreateDIBSection(Some(self.mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(to_io)?;
            let old = SelectObject(self.mem, bmp.into());
            if let Some((prev, first, _)) = self.bitmap.take() {
                SelectObject(self.mem, first);
                let _ = DeleteObject(prev.into());
                SelectObject(self.mem, bmp.into());
                self.bitmap = Some((bmp, first, bits as *mut u32));
            } else {
                self.bitmap = Some((bmp, old, bits as *mut u32));
            }
        }
        self.size = (w, h);
        Ok(())
    }

    fn set_alpha(&mut self, alpha: u8) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let pos = POINT {
            x: self.pos.0,
            y: self.pos.1,
        };
        let size = SIZE {
            cx: self.size.0,
            cy: self.size.1,
        };
        // SAFETY: our window and DCs; the bitmap selected in `mem` has `size`.
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                Some(self.screen),
                Some(&pos),
                Some(&size),
                Some(self.mem),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            if !self.visible {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        self.visible = true;
    }

    fn hide(&mut self) {
        // SAFETY: our window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
    }
}

impl Drop for Bubble {
    fn drop(&mut self) {
        // SAFETY: handles this struct created; the bitmap is deselected
        // before it is deleted.
        unsafe {
            if let Some((bmp, first, _)) = self.bitmap.take() {
                SelectObject(self.mem, first);
                let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(self.mem);
            ReleaseDC(None, self.screen);
            let _ = DestroyWindow(self.hwnd);
        }
        let _ = &self.d2d;
    }
}

fn rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a,
    }
}

/// A tooltip of the window chrome (ADR 0145): Windows' tooltip look (a
/// small rounded box in the app theme's colors), shown next to a button,
/// never activated and click-through. Lives on the thread that made it.
pub struct Tooltip {
    bubble: Bubble,
    text: String,
    /// The screen rectangle it is shown at, while shown.
    pub shown: Option<Rect>,
}

impl Tooltip {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            bubble: Bubble::new(TOOLTIP_CLASS)?,
            text: String::new(),
            shown: None,
        })
    }

    /// Shows `text` for a button at `button` (screen coordinates) at
    /// `dpi`; `rtl` when the UI language reads right to left.
    pub fn show(&mut self, text: &str, button: Rect, dpi: u32, rtl: bool) -> io::Result<Rect> {
        let m = TipMetrics::at(dpi);
        let style = Style {
            padding: (m.padding_x, m.padding_y),
            font_px: m.font_px,
            max_text_width: m.max_text_width,
            max_lines: 8,
            radius: m.radius,
        };
        let d = self.bubble.render(text, &style, rtl || is_rtl_text(text))?;
        let work = win::work_area_at(
            (button.left + button.right) / 2,
            (button.top + button.bottom) / 2,
        );
        let r = crate::chrome::place_tooltip(work, button, d.size, dpi);
        self.bubble.pos = (r.left, r.top);
        self.bubble.set_alpha(255);
        self.text = text.to_string();
        self.shown = Some(r);
        Ok(r)
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.bubble.hide();
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// A bubble window as Windows reports it, for tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BubbleWindow {
    pub visible: bool,
    pub rect: Rect,
    /// Layered and transparent to the mouse.
    pub click_through: bool,
    /// Never activated, top-most, not in the taskbar.
    pub no_activate: bool,
    /// It is the foreground window (it must never be).
    pub foreground: bool,
}

/// The toast window of this process, if one was created.
pub fn bubble_window() -> Option<BubbleWindow> {
    find_bubble(TOAST_CLASS)
}

/// The chrome's tooltip window of this process, if one was created.
pub fn tooltip_window() -> Option<BubbleWindow> {
    find_bubble(TOOLTIP_CLASS)
}

fn find_bubble(class: PCWSTR) -> Option<BubbleWindow> {
    // SAFETY: lookups by class name of this process's windows; the other
    // calls tolerate any handle.
    unsafe {
        let mut h = FindWindowExW(None, None, class, None).ok()?;
        let me = std::process::id();
        loop {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == me {
                break;
            }
            h = FindWindowExW(None, Some(h), class, None).ok()?;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let has = |s: WINDOW_EX_STYLE| ex & s.0 == s.0;
        Some(BubbleWindow {
            visible: IsWindowVisible(h).as_bool(),
            rect: win::window_rect(win::Hwnd(h.0 as isize)),
            click_through: has(WS_EX_LAYERED) && has(WS_EX_TRANSPARENT),
            no_activate: has(WS_EX_NOACTIVATE) && has(WS_EX_TOPMOST) && has(WS_EX_TOOLWINDOW),
            foreground: GetForegroundWindow() == h,
        })
    }
}
