//! Leaves keyboard and mouse with the game: in fullscreen a press on the MFDs, by finger or mouse, does not make
//! StarMFD the active window, and a tap neither brings up the mouse pointer nor frees the mouse. Native only.

use eframe::egui_wgpu::wgpu::rwh::{HasWindowHandle, RawWindowHandle};

/// Whether focus and mouse stay where they are. Asked with every picture, because winit writes its own styles
/// over this one. `mouse`: the mouse is on this window.
///
/// The style alone is not enough: a tap still made the window active for this thread, and winit then lifted the
/// lock that keeps the mouse in the game (`refresh_os_cursor`), so the next clicks went to other windows.
#[cfg(windows)]
pub fn leave(window: &impl HasWindowHandle, on: bool, mouse: bool) {
    type Proc = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(window: isize, proc: Proc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(window: isize, msg: u32, w: usize, l: isize) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(window: isize, what: i32) -> isize;
        fn SetWindowLongPtrW(window: isize, what: i32, value: isize) -> isize;
        fn SetCursor(cursor: isize) -> isize;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;

    /// Says no when Windows asks whether a press may activate the window.
    unsafe extern "system" fn proc(window: isize, msg: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
        const WM_MOUSEACTIVATE: u32 = 0x21;
        const WM_POINTERACTIVATE: u32 = 0x24B;
        // the same number for the mouse and for a finger
        const NO_ACTIVATE: isize = 3;
        // SAFETY: reads a style of the window Windows calls for, and passes on what it handed over
        unsafe {
            if matches!(msg, WM_MOUSEACTIVATE | WM_POINTERACTIVATE) && GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_NOACTIVATE != 0 {
                return NO_ACTIVATE;
            }
            DefSubclassProc(window, msg, w, l)
        }
    }

    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else { return };
    let window = handle.hwnd.get();
    // SAFETY: the window is alive and belongs to this thread; `proc` lasts as long as the program, and setting it
    // again changes nothing. No pointer (0) is a valid one
    unsafe {
        let now = GetWindowLongPtrW(window, GWL_EXSTYLE);
        if (now & WS_EX_NOACTIVATE != 0) != on {
            SetWindowSubclass(window, proc, 1, 0);
            SetWindowLongPtrW(window, GWL_EXSTYLE, now ^ WS_EX_NOACTIVATE);
        }
        // on a tap Windows shows the pointer of the tapped window wherever the mouse is: over the game, which
        // hides its own. So StarMFD has none while the mouse is elsewhere
        if on && !mouse {
            SetCursor(0);
        }
    }
}

#[cfg(not(windows))]
pub fn leave(_: &impl HasWindowHandle, _: bool, _: bool) {}
