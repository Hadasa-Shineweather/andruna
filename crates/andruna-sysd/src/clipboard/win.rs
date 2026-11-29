//! The Windows clipboard and image conversion (WIC). All `unsafe` code of
//! `clipboard` is here.
//!
//! - [`Monitor`]: a message-only window on a thread of its own. It is the
//!   owner of what sysd puts on the clipboard (`SetClipboardData` needs
//!   one) and receives `WM_CLIPBOARDUPDATE` (`AddClipboardFormatListener`).
//! - [`read`] and [`write`]: the formats Android's clipboard has: Unicode
//!   text, `HTML Format`, `PNG` and `CF_DIB` images.
//! - [`to_png`] and [`to_dib`]: images through the Windows Imaging
//!   Component.

use std::ffi::c_void;
use std::io;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapFrameEncode, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag2;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IStream,
    STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SetWindowLongPtrW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY,
    WNDCLASSW,
};
use windows::core::{PCWSTR, w};

/// What is on the clipboard in the formats sysd reads and writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub text: Option<String>,
    /// CF_HTML bytes.
    pub html: Option<Vec<u8>>,
    /// The `PNG` format.
    pub png: Option<Vec<u8>>,
    /// `CF_DIB`: a `BITMAPINFOHEADER` (or later) and the pixels.
    pub dib: Option<Vec<u8>>,
    /// Kept out of clipboard history and cloud clipboard (and, when
    /// read, marked so by the program that wrote it).
    pub sensitive: bool,
}

fn fmt(name: PCWSTR) -> u32 {
    // SAFETY: a NUL-terminated constant name.
    unsafe { RegisterClipboardFormatW(name) }
}

fn html_format() -> u32 {
    fmt(w!("HTML Format"))
}

fn png_format() -> u32 {
    fmt(w!("PNG"))
}

/// The Windows clipboard's sequence number: it changes with every write.
pub fn sequence() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetClipboardSequenceNumber() }
}

/// The clipboard, open; closed on drop.
struct Open;

impl Open {
    /// Opens the clipboard for `owner` (or no window), retrying while
    /// another program holds it.
    fn new(owner: Option<isize>) -> io::Result<Self> {
        let mut last = None;
        for _ in 0..20 {
            // SAFETY: the window, when given, is the monitor's (alive
            // while the monitor is).
            match unsafe { OpenClipboard(owner.map(|h| HWND(h as *mut c_void))) } {
                Ok(()) => return Ok(Self),
                Err(e) => last = Some(e),
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(io::Error::other(format!(
            "the clipboard is in use by another program: {}",
            last.map(|e| e.message()).unwrap_or_default()
        )))
    }

    fn has(&self, format: u32) -> bool {
        // SAFETY: the clipboard is open.
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    }

    /// The bytes of a format (the global memory object's whole size).
    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        if !self.has(format) {
            return None;
        }
        // SAFETY: the clipboard is open; the handle stays owned by the
        // clipboard and is only read while locked, within its size.
        unsafe {
            let h = GetClipboardData(format).ok()?;
            let g = HGLOBAL(h.0);
            let n = GlobalSize(g);
            let p = GlobalLock(g) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, n).to_vec();
            let _ = GlobalUnlock(g);
            Some(v)
        }
    }

    fn set(&self, format: u32, data: &[u8]) -> io::Result<()> {
        // SAFETY: the memory is allocated, filled within its size and
        // handed to the clipboard, which owns it after a successful
        // SetClipboardData; on failure it is freed here.
        unsafe {
            let g = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).map_err(win_err)?;
            let p = GlobalLock(g) as *mut u8;
            if p.is_null() {
                let _ = GlobalFree(Some(g));
                return Err(io::Error::last_os_error());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(g);
            if let Err(e) = SetClipboardData(format, Some(HANDLE(g.0))) {
                let _ = GlobalFree(Some(g));
                return Err(win_err(e));
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `Open::new`.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn win_err(e: windows::core::Error) -> io::Error {
    io::Error::other(e.message())
}

fn dword(b: &[u8]) -> Option<u32> {
    b.get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Reads the clipboard. Returns its sequence number with what it holds.
pub fn read() -> io::Result<(u32, Content)> {
    let c = Open::new(None)?;
    let seq = sequence();
    let text = c.bytes(u32::from(CF_UNICODETEXT.0)).map(|b| {
        let u: Vec<u16> = b
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .take_while(|c| *c != 0)
            .collect();
        String::from_utf16_lossy(&u)
    });
    let html = c.bytes(html_format());
    let png = c.bytes(png_format());
    let dib = if png.is_none() {
        c.bytes(u32::from(CF_DIB.0))
    } else {
        None
    };
    let history = c
        .bytes(fmt(w!("CanIncludeInClipboardHistory")))
        .and_then(|b| dword(&b));
    let sensitive =
        history == Some(0) || c.has(fmt(w!("ExcludeClipboardContentFromMonitorProcessing")));
    Ok((
        seq,
        Content {
            text,
            html,
            png,
            dib,
            sensitive,
        },
    ))
}

/// Replaces the clipboard's content, owned by `owner`. Returns the new
/// sequence number.
pub fn write(owner: isize, content: &Content) -> io::Result<u32> {
    let c = Open::new(Some(owner))?;
    // SAFETY: the clipboard is open with an owner window.
    unsafe { EmptyClipboard() }.map_err(win_err)?;
    if let Some(t) = &content.text {
        let mut b: Vec<u8> = t.encode_utf16().flat_map(u16::to_le_bytes).collect();
        b.extend_from_slice(&[0, 0]);
        c.set(u32::from(CF_UNICODETEXT.0), &b)?;
    }
    if let Some(h) = &content.html {
        let mut b = h.clone();
        b.push(0);
        c.set(html_format(), &b)?;
    }
    if let Some(p) = &content.png {
        c.set(png_format(), p)?;
    }
    if let Some(d) = &content.dib {
        c.set(u32::from(CF_DIB.0), d)?;
    }
    if content.sensitive {
        // Windows clipboard history and cloud clipboard skip the entry.
        c.set(fmt(w!("CanIncludeInClipboardHistory")), &0u32.to_le_bytes())?;
        c.set(fmt(w!("CanUploadToCloudClipboard")), &0u32.to_le_bytes())?;
    }
    drop(c);
    Ok(sequence())
}

/// Empties the clipboard.
pub fn clear(owner: isize) -> io::Result<u32> {
    let c = Open::new(Some(owner))?;
    // SAFETY: the clipboard is open with an owner window.
    unsafe { EmptyClipboard() }.map_err(win_err)?;
    drop(c);
    Ok(sequence())
}

type OnChange = Arc<dyn Fn(u32) + Send + Sync>;

/// The monitor's message-only window and its thread.
pub struct Monitor {
    hwnd: isize,
    thread: Option<thread::JoinHandle<()>>,
}

extern "system" fn monitor_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: the user data is the `OnChange` box this module set at
    // creation and frees at WM_DESTROY; messages arrive on the window's
    // own thread only.
    unsafe {
        match msg {
            WM_CLIPBOARDUPDATE => {
                let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const OnChange;
                if let Some(f) = p.as_ref() {
                    let f = f.clone();
                    // A panic must not cross into user32.
                    let _ =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(sequence())));
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = RemoveClipboardFormatListener(hwnd);
                let p = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut OnChange;
                if !p.is_null() {
                    drop(Box::from_raw(p));
                }
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl Monitor {
    /// Starts the monitor; `on_change` runs on its thread with the new
    /// sequence number after every clipboard change (also sysd's own).
    pub fn start(on_change: OnChange) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<io::Result<isize>>();
        let thread = thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                // SAFETY: a window class and a message-only window of this
                // thread, with a message loop until WM_DESTROY.
                unsafe {
                    let module = match GetModuleHandleW(None) {
                        Ok(m) => m,
                        Err(e) => {
                            let _ = tx.send(Err(win_err(e)));
                            return;
                        }
                    };
                    let class = w!("Andruna.sysd.Clipboard");
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(monitor_proc),
                        hInstance: module.into(),
                        lpszClassName: class,
                        ..Default::default()
                    };
                    // A second monitor in the process finds it registered.
                    let _ = RegisterClassW(&wc);
                    let hwnd = match CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        class,
                        w!("Andruna clipboard"),
                        WINDOW_STYLE(0),
                        0,
                        0,
                        0,
                        0,
                        Some(HWND_MESSAGE),
                        None,
                        Some(module.into()),
                        None,
                    ) {
                        Ok(h) => h,
                        Err(e) => {
                            let _ = tx.send(Err(win_err(e)));
                            return;
                        }
                    };
                    let boxed = Box::into_raw(Box::new(on_change));
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, boxed as isize);
                    if let Err(e) = AddClipboardFormatListener(hwnd) {
                        let _ = DestroyWindow(hwnd);
                        let _ = tx.send(Err(win_err(e)));
                        return;
                    }
                    let _ = tx.send(Ok(hwnd.0 as isize));
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
            })?;
        let hwnd = rx
            .recv()
            .map_err(|_| io::Error::other("the clipboard thread ended"))??;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }

    /// The owner window for [`write`] and [`clear`].
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: the window is this monitor's; WM_CLOSE destroys it on its
        // thread, which then leaves its loop.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.hwnd as *mut c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn factory() -> io::Result<IWICImagingFactory> {
    // SAFETY: COM is initialized for this thread (an existing apartment of
    // another kind is fine for the free-threaded WIC factory).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(win_err)
    }
}

/// Decodes an image (PNG, JPEG, GIF, BMP, and the formats installed
/// codecs read, such as WebP) to 32-bit BGRA rows, top-down.
pub fn decode(bytes: &[u8]) -> io::Result<(u32, u32, Vec<u8>)> {
    let f = factory()?;
    // SAFETY: COM calls on interfaces this function holds; the pixel buffer
    // has the size the stride and height give.
    unsafe {
        let stream =
            SHCreateMemStream(Some(bytes)).ok_or_else(|| io::Error::other("no memory stream"))?;
        let dec = f
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(win_err)?;
        let frame = dec.GetFrame(0).map_err(win_err)?;
        let conv = f.CreateFormatConverter().map_err(win_err)?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .map_err(win_err)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h).map_err(win_err)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 1 << 28 {
            return Err(io::Error::other("unsupported image size"));
        }
        let stride = w * 4;
        let mut px = vec![0u8; (stride * h) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut px)
            .map_err(win_err)?;
        Ok((w, h, px))
    }
}

/// Encodes top-down BGRA rows as PNG.
pub fn encode_png(w: u32, h: u32, px: &[u8]) -> io::Result<Vec<u8>> {
    let f = factory()?;
    // SAFETY: COM calls on interfaces this function holds; the stream's
    // bytes are read within the size it reports.
    unsafe {
        let bmp = f
            .CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, px)
            .map_err(win_err)?;
        let stream: IStream =
            SHCreateMemStream(None).ok_or_else(|| io::Error::other("no memory stream"))?;
        let enc = f
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(win_err)?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(win_err)?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        let mut props: Option<IPropertyBag2> = None;
        enc.CreateNewFrame(&mut frame, &mut props)
            .map_err(win_err)?;
        let frame = frame.ok_or_else(|| io::Error::other("no frame"))?;
        frame.Initialize(props.as_ref()).map_err(win_err)?;
        frame.SetSize(w, h).map_err(win_err)?;
        let mut pf = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut pf).map_err(win_err)?;
        frame.WriteSource(&bmp, std::ptr::null()).map_err(win_err)?;
        frame.Commit().map_err(win_err)?;
        enc.Commit().map_err(win_err)?;
        let mut size = 0u64;
        stream
            .Seek(0, STREAM_SEEK_END, Some(&mut size))
            .map_err(win_err)?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(win_err)?;
        let mut out = vec![0u8; size as usize];
        let mut read = 0u32;
        stream
            .Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut read))
            .ok()
            .map_err(win_err)?;
        out.truncate(read as usize);
        Ok(out)
    }
}

/// A `CF_DIB` (32 bits per pixel, bottom-up) of top-down BGRA rows.
pub fn dib_of(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(40 + px.len());
    v.extend_from_slice(&40u32.to_le_bytes()); // biSize
    v.extend_from_slice(&(w as i32).to_le_bytes());
    v.extend_from_slice(&(h as i32).to_le_bytes()); // positive: bottom-up
    v.extend_from_slice(&1u16.to_le_bytes()); // planes
    v.extend_from_slice(&32u16.to_le_bytes()); // bits
    v.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    v.extend_from_slice(&(px.len() as u32).to_le_bytes());
    v.extend_from_slice(&[0u8; 16]); // resolution, colors
    let stride = (w * 4) as usize;
    for row in px.chunks_exact(stride).rev() {
        v.extend_from_slice(row);
    }
    v
}

/// A `CF_DIB` as a BMP file, which WIC decodes.
pub fn bmp_of_dib(dib: &[u8]) -> io::Result<Vec<u8>> {
    let bad = || io::Error::other("not a device-independent bitmap");
    let size = dword(dib).ok_or_else(bad)? as usize;
    if size < 40 || dib.len() < size {
        return Err(bad());
    }
    let bits = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = dword(&dib[16..]).ok_or_else(bad)?;
    let used = dword(&dib[32..]).ok_or_else(bad)? as usize;
    let colors = if bits <= 8 {
        if used == 0 { 1usize << bits } else { used }
    } else {
        used
    };
    // BI_BITFIELDS with the plain header keeps its three masks after it.
    let masks = if compression == 3 && size == 40 {
        12
    } else {
        0
    };
    let offset = 14 + size + masks + colors * 4;
    let total = 14 + dib.len();
    let mut v = Vec::with_capacity(total);
    v.extend_from_slice(b"BM");
    v.extend_from_slice(&(total as u32).to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(&(offset as u32).to_le_bytes());
    v.extend_from_slice(dib);
    Ok(v)
}

/// The PNG of a clipboard image: the `PNG` format as is, else the DIB
/// converted.
pub fn to_png(c: &Content) -> Option<Vec<u8>> {
    if let Some(p) = &c.png {
        return Some(p.clone());
    }
    let bmp = bmp_of_dib(c.dib.as_ref()?).ok()?;
    let (w, h, px) = decode(&bmp).ok()?;
    encode_png(w, h, &px).ok()
}

/// The `PNG` and `CF_DIB` formats of an image an app put on its clip.
pub fn to_formats(bytes: &[u8], is_png: bool) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let (w, h, px) = decode(bytes)?;
    let png = if is_png {
        bytes.to_vec()
    } else {
        encode_png(w, h, &px)?
    };
    Ok((png, dib_of(w, h, &px)))
}
