//! Leaves the keyboard with the game: in fullscreen a press on the MFDs, by finger or mouse, does not make
//! StarMFD the active window. Without this a tap on a second screen takes the focus from the game. Native only.

use eframe::egui_wgpu::wgpu::rwh::{HasWindowHandle, RawWindowHandle};

/// Whether the focus stays where it is. Asked with every picture, because winit writes its own styles over this one.
#[cfg(windows)]
pub fn leave(window: &impl HasWindowHandle, on: bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(window: isize, what: i32) -> isize;
        fn SetWindowLongPtrW(window: isize, what: i32, value: isize) -> isize;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else { return };
    let window = handle.hwnd.get();
    // SAFETY: the window is alive and belongs to this thread; only the one bit changes
    unsafe {
        let now = GetWindowLongPtrW(window, GWL_EXSTYLE);
        if (now & WS_EX_NOACTIVATE != 0) != on {
            SetWindowLongPtrW(window, GWL_EXSTYLE, now ^ WS_EX_NOACTIVATE);
        }
    }
}

#[cfg(not(windows))]
pub fn leave(_: &impl HasWindowHandle, _: bool) {}
