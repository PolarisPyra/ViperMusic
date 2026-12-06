//! Shows the chosen logo as the app's icon in the dock, taskbar, or application launcher.
//!
//! On macOS the Dock icon changes at once. On Windows each window carries its own icon, so newly
//! opened windows need [`show_on_windows`]. Linux desktops read the icon from the installed
//! launcher, which [`crate::shared::logo::install_launcher_icon`] rewrites.

use crate::shared::logo::{install_launcher_icon, LogoColorway};
use std::io;

// Rust guideline compliant 2026-10-09

/// Show `colorway` as the app's icon.
///
/// Returns whether open windows show it only once reopened, which only a Linux launcher needs.
///
/// # Errors
///
/// Returns an I/O error if the Linux launcher or its icons cannot be updated.
pub(crate) fn show(colorway: LogoColorway) -> io::Result<bool> {
    native::show(colorway);
    install_launcher_icon(colorway)
}

/// Give the app's open windows the icon of `colorway`, such as a window just opened.
pub(crate) fn show_on_windows(colorway: LogoColorway) {
    native::show(colorway);
}

#[cfg(target_os = "macos")]
mod native {
    use crate::shared::logo::LogoColorway;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    /// Show `colorway` in the Dock. Does nothing off the main thread, where AppKit cannot be used.
    pub(super) fn show(colorway: LogoColorway) {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let data = NSData::with_bytes(colorway.png());
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            return;
        };
        let app = NSApplication::sharedApplication(main_thread);
        // SAFETY: on the main thread, as the marker proves, with a valid image.
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(windows)]
mod native {
    use crate::shared::logo::LogoColorway;
    use std::{ptr, sync::Mutex};
    use windows_sys::{
        core::BOOL,
        Win32::{
            Foundation::{HWND, LPARAM},
            System::Threading::GetCurrentThreadId,
            UI::WindowsAndMessaging::{
                CreateIcon, DestroyIcon, EnumThreadWindows, SendMessageW, HICON, ICON_BIG,
                ICON_SMALL, WM_SETICON,
            },
        },
    };

    /// Side of the large icon, shown in the taskbar and Alt+Tab, in pixels.
    const BIG: u32 = 64;
    /// Side of the small icon, shown in the title bar, in pixels.
    const SMALL: u32 = 32;

    /// The icons the windows show now, as addresses, freed once replaced.
    static SHOWN: Mutex<Option<(usize, usize)>> = Mutex::new(None);

    /// Show `colorway` on every window of this thread, which is where GPUI creates them.
    pub(super) fn show(colorway: LogoColorway) {
        let logo = colorway.decode();
        let (Some(big), Some(small)) = (icon(&logo, BIG), icon(&logo, SMALL)) else {
            return;
        };
        let icons = [big, small];
        // SAFETY: the callback only sends WM_SETICON with icons that live until replaced below,
        // and `icons` outlives the enumeration it points to.
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(set_icons),
                ptr::from_ref(&icons) as LPARAM,
            );
        }
        let previous = SHOWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace((big as usize, small as usize));
        if let Some((big, small)) = previous {
            // SAFETY: these icons came from `CreateIcon` and no window shows them any more.
            unsafe {
                DestroyIcon(big as HICON);
                DestroyIcon(small as HICON);
            }
        }
    }

    /// Give `window` the icons `icons` points to.
    ///
    /// # Safety
    ///
    /// `icons` must point to a live `[HICON; 2]` of the large and small icons.
    unsafe extern "system" fn set_icons(window: HWND, icons: LPARAM) -> BOOL {
        // SAFETY: `show` passes a pointer to its live icon array.
        let [big, small] = unsafe { *(icons as *const [HICON; 2]) };
        // SAFETY: `window` is a live window handed over by the enumeration.
        unsafe {
            SendMessageW(window, WM_SETICON, ICON_BIG as usize, big as LPARAM);
            SendMessageW(window, WM_SETICON, ICON_SMALL as usize, small as LPARAM);
        }
        1
    }

    /// Make a `side`-pixel icon of `logo`, or `None` if Windows refuses it.
    fn icon(logo: &image::DynamicImage, side: u32) -> Option<HICON> {
        let mut pixels = logo
            .resize_exact(side, side, image::imageops::FilterType::Lanczos3)
            .into_rgba8()
            .into_raw();
        // Windows takes BGRA pixels; the alpha channel alone decides transparency, so the mask is
        // left clear.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let mask = vec![0_u8; pixels.len() / 4];
        let side = i32::try_from(side).ok()?;
        // SAFETY: both buffers hold `side` × `side` pixels in the layouts CreateIcon expects for
        // one 32-bit plane, and outlive the call, which copies them.
        let icon = unsafe {
            CreateIcon(
                ptr::null_mut(),
                side,
                side,
                1,
                32,
                mask.as_ptr(),
                pixels.as_ptr(),
            )
        };
        (!icon.is_null()).then_some(icon)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use crate::shared::logo::LogoColorway;

    /// Nothing to do: Linux desktops read the icon from the launcher.
    pub(super) fn show(_colorway: LogoColorway) {}
}
