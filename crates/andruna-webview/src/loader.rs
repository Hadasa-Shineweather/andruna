//! Microsoft's WebView2 loader, the two functions this crate calls.
//!
//! With the MSVC targets the loader is linked statically
//! (`WebView2LoaderStatic.lib`). The GNU targets (llvm-mingw, which the
//! product ships) can only import `WebView2Loader.dll`; an import would
//! make every andruna-app process, also those that never show a WebView,
//! fail to start where the DLL is not beside the executable. There the
//! loader is opened at the first use instead, from the executable's
//! directory, and a missing loader is the WebView's error, not the
//! process's.

use windows::core::{PCWSTR, PWSTR};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, ICoreWebView2EnvironmentOptions,
};

/// `CreateCoreWebView2EnvironmentWithOptions`.
///
/// # Safety
/// As the WebView2 function: the strings live across the call.
pub unsafe fn create_environment(
    browser_folder: PCWSTR,
    user_data: PCWSTR,
    options: &ICoreWebView2EnvironmentOptions,
    handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
) -> windows::core::Result<()> {
    imp::create_environment(browser_folder, user_data, options, handler)
}

/// `GetAvailableCoreWebView2BrowserVersionString`.
///
/// # Safety
/// As the WebView2 function: `out` is a valid out pointer.
pub unsafe fn browser_version_string(
    browser_folder: PCWSTR,
    out: *mut PWSTR,
) -> windows::core::Result<()> {
    imp::browser_version_string(browser_folder, out)
}

#[cfg(target_env = "msvc")]
mod imp {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32 as wv;

    pub(super) fn create_environment(
        browser_folder: PCWSTR,
        user_data: PCWSTR,
        options: &ICoreWebView2EnvironmentOptions,
        handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    ) -> windows::core::Result<()> {
        // SAFETY: forwarded from the caller (statically linked loader).
        unsafe {
            wv::CreateCoreWebView2EnvironmentWithOptions(
                browser_folder,
                user_data,
                options,
                handler,
            )
        }
    }

    pub(super) fn browser_version_string(
        browser_folder: PCWSTR,
        out: *mut PWSTR,
    ) -> windows::core::Result<()> {
        // SAFETY: forwarded from the caller (statically linked loader).
        unsafe { wv::GetAvailableCoreWebView2BrowserVersionString(browser_folder, out) }
    }
}

#[cfg(not(target_env = "msvc"))]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    };
    use windows::core::{HRESULT, Interface, s, w};

    use super::*;

    type CreateFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
    type VersionFn = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;

    struct Loader {
        create: CreateFn,
        version: VersionFn,
    }

    /// `HRESULT_FROM_WIN32(ERROR_MOD_NOT_FOUND)`.
    const MOD_NOT_FOUND: HRESULT = HRESULT(0x8007_007E_u32 as i32);

    fn loader() -> windows::core::Result<&'static Loader> {
        static L: OnceLock<Option<Loader>> = OnceLock::new();
        L.get_or_init(|| {
            // SAFETY: loads a DLL from the executable's directory (or
            // System32); the module stays loaded for the process.
            let m: HMODULE = unsafe {
                LoadLibraryExW(
                    w!("WebView2Loader.dll"),
                    None,
                    LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            }
            .ok()?;
            // SAFETY: the loader's exports with their documented prototypes.
            unsafe {
                let create = GetProcAddress(m, s!("CreateCoreWebView2EnvironmentWithOptions"))?;
                let version =
                    GetProcAddress(m, s!("GetAvailableCoreWebView2BrowserVersionString"))?;
                Some(Loader {
                    create: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateFn>(
                        create,
                    ),
                    version: std::mem::transmute::<unsafe extern "system" fn() -> isize, VersionFn>(
                        version,
                    ),
                })
            }
        })
        .as_ref()
        .ok_or_else(|| {
            windows::core::Error::new(
                MOD_NOT_FOUND,
                "WebView2Loader.dll is not beside the executable",
            )
        })
    }

    pub(super) fn create_environment(
        browser_folder: PCWSTR,
        user_data: PCWSTR,
        options: &ICoreWebView2EnvironmentOptions,
        handler: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
    ) -> windows::core::Result<()> {
        let l = loader()?;
        // SAFETY: the loader's function with the caller's arguments; the
        // interfaces are borrowed for the call (the loader adds references
        // it keeps).
        unsafe {
            (l.create)(
                browser_folder,
                user_data,
                options.as_raw(),
                handler.as_raw(),
            )
        }
        .ok()
    }

    pub(super) fn browser_version_string(
        browser_folder: PCWSTR,
        out: *mut PWSTR,
    ) -> windows::core::Result<()> {
        let l = loader()?;
        // SAFETY: the loader's function with the caller's arguments.
        unsafe { (l.version)(browser_folder, out) }.ok()
    }
}
