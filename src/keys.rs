//! Presses the game's own helmet key, because its telemetry action only takes the helmet into the hand.
//! On by default (the user's decision on 2026-12-30), the switch is in ⚙ › Game & channel. Native only.
//!
//! A key is its scan code, the place on the keyboard, as games read it; 0xE000 marks the second one of a kind
//! (right Ctrl, the arrows). A binding is the keys in the order they go down, the modifiers first.

use std::sync::Mutex;

/// The keys to press, for the task that sends actions (`Link::trigger`); `None` while the player has it switched
/// off. `App::logic` sets it.
pub static HELMET: Mutex<Option<Vec<u16>>> = Mutex::new(None);

const ALT: u16 = 0x38;
const RIGHT_ALT: u16 = 0xE038;
const CTRL: u16 = 0x1D;
/// Left and right Shift, Ctrl and Alt.
const MODIFIERS: [u16; 6] = [0x2A, 0x36, CTRL, 0xE01D, ALT, RIGHT_ALT];

/// The game's default: left Alt + H.
pub fn default() -> Vec<u16> {
    vec![ALT, 0x23]
}

/// A binding as the profile keeps it, and back; the default for anything else.
pub fn to_text(keys: &[u16]) -> String {
    keys.iter().map(u16::to_string).collect::<Vec<_>>().join(",")
}

pub fn from_text(text: &str) -> Vec<u16> {
    match text.split(',').map(str::parse).collect() {
        Ok(keys) => keys,
        Err(_) => default(),
    }
}

/// Keys that are down together, as a binding: modifiers first.
fn chord(mut down: Vec<u16>) -> Vec<u16> {
    // where the right Alt is AltGr, Windows adds a left Ctrl nobody pressed
    if down.contains(&RIGHT_ALT) {
        down.retain(|k| *k != CTRL);
    }
    down.sort_by_key(|k| (!MODIFIERS.contains(k), *k));
    down.dedup();
    down
}

/// A step of asking for a binding: `seen` is the most that was down at once. The binding once all is released.
pub fn listen(seen: &mut Vec<u16>, down: Vec<u16>) -> Option<Vec<u16>> {
    let down = chord(down);
    if down.is_empty() && !seen.is_empty() {
        return Some(std::mem::take(seen));
    }
    if down.len() >= seen.len() {
        *seen = down;
    }
    None
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> isize;
    fn SetForegroundWindow(window: isize) -> i32;
    fn GetWindow(window: isize, which: u32) -> isize;
    fn IsWindowVisible(window: isize) -> i32;
    fn GetWindowThreadProcessId(window: isize, id: *mut u32) -> u32;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn MapVirtualKeyW(code: u32, how: u32) -> u32;
    fn GetKeyNameTextW(key: i32, text: *mut u16, size: i32) -> i32;
}

/// `INPUT` with its `KEYBDINPUT`, as large as the largest of its kinds.
#[cfg(windows)]
#[repr(C)]
struct Input {
    kind: u32,
    key: Key,
    rest: u64,
}

#[cfg(windows)]
#[repr(C)]
struct Key {
    code: u16,
    scan: u16,
    flags: u32,
    time: u32,
    extra: usize,
}

/// The keys that are down now. Asked only while the player sets the binding.
#[cfg(windows)]
pub fn down() -> Vec<u16> {
    const TO_SCAN: u32 = 4;
    // without the mouse buttons, and without Shift, Ctrl and Alt of no side
    let keys = (0x08..0xFF).filter(|k| !(0x10..=0x12).contains(k));
    // SAFETY: plain questions about single keys
    let down = keys.filter(|k| unsafe { GetAsyncKeyState(*k) } < 0);
    down.map(|k| unsafe { MapVirtualKeyW(k as u32, TO_SCAN) } as u16).filter(|k| *k != 0).collect()
}

/// "ALT + H", in the words of Windows for this keyboard.
#[cfg(windows)]
pub fn name(keys: &[u16]) -> String {
    let one = |k: &u16| {
        let mut text = [0u16; 40];
        let second = (*k >= 0xE000) as i32;
        // SAFETY: the buffer and its size
        let n = unsafe { GetKeyNameTextW((*k as i32 & 0xFF) << 16 | second << 24, text.as_mut_ptr(), text.len() as i32) };
        if n > 0 { String::from_utf16_lossy(&text[..n as usize]) } else { format!("#{k}") }
    };
    keys.iter().map(one).collect::<Vec<_>>().join(" + ")
}

/// Presses the keys once in Star Citizen. False when nothing was pressed: another program is in front, and they
/// would go there. StarMFD itself may be, after a click in its window; it steps back first. Takes a moment, so
/// not for the thread that draws.
#[cfg(windows)]
pub fn press(keys: &[u16]) -> bool {
    const NEXT: u32 = 2;
    let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
    // SAFETY: a window that is gone has no process, which is no match
    let owner = |window| unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        id
    };
    let send = |key: u16, up: bool| {
        const KEYBOARD: u32 = 1;
        const SECOND: u32 = 1;
        const UP: u32 = 2;
        const SCAN: u32 = 8;
        let flags = SCAN | if up { UP } else { 0 } | if key >= 0xE000 { SECOND } else { 0 };
        let input = Input { kind: KEYBOARD, key: Key { code: 0, scan: key & 0xFF, flags, time: 0, extra: 0 }, rest: 0 };
        // SAFETY: one input, laid out as Windows has it, and its size
        unsafe { SendInput(1, &input, size_of::<Input>() as i32) == 1 }
    };

    // a second tap while the first is still at it adds nothing
    static ONE: Mutex<()> = Mutex::new(());
    let Ok(_one) = ONE.try_lock() else { return true };
    let Some(game) = crate::gamedata::game() else { return false };
    // SAFETY: plain questions about windows, none is kept
    unsafe {
        let mut window = GetForegroundWindow();
        if owner(window) == std::process::id() {
            // from ours down to the game's
            while window != 0 && !(owner(window) == game && IsWindowVisible(window) != 0) {
                window = GetWindow(window, NEXT);
            }
            if window == 0 || SetForegroundWindow(window) == 0 {
                return false;
            }
            wait(250);
        }
        if owner(GetForegroundWindow()) != game {
            return false;
        }
    }
    let mut done = !keys.is_empty();
    for k in keys {
        done &= send(*k, false);
        wait(40);
    }
    wait(50);
    // whatever happened: no key stays down
    for k in keys.iter().rev() {
        send(*k, true);
        wait(30);
    }
    done
}

#[cfg(not(windows))]
pub fn down() -> Vec<u16> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn name(keys: &[u16]) -> String {
    to_text(keys)
}

#[cfg(not(windows))]
pub fn press(_: &[u16]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_is_what_was_down_at_once() {
        let mut seen = Vec::new();
        // the click on the button is over, then Ctrl, then Shift + K with it, released one by one
        for down in [vec![], vec![CTRL], vec![0x25, CTRL], vec![0x25, 0x36, CTRL], vec![0x25], vec![0x25]] {
            assert_eq!(listen(&mut seen, down), None);
        }
        assert_eq!(listen(&mut seen, vec![]), Some(vec![CTRL, 0x36, 0x25]));
        assert!(seen.is_empty(), "ready for the next time");
        assert_eq!(chord(vec![0x23, CTRL, RIGHT_ALT]), [RIGHT_ALT, 0x23], "AltGr is one key");
    }

    #[test]
    fn a_binding_survives_the_profile() {
        assert_eq!(from_text(&to_text(&[RIGHT_ALT, 0x25])), [RIGHT_ALT, 0x25]);
        for broken in ["", "H", "56,,35", "70000"] {
            assert_eq!(from_text(broken), default(), "{broken:?}");
        }
    }

    /// Nothing is pressed here: only what Windows says about keys, and the size it checks.
    #[cfg(windows)]
    #[test]
    fn windows_knows_the_keys() {
        assert_eq!(size_of::<Input>(), 40);
        assert!(name(&default()).ends_with(" + H"), "{}", name(&default()));
        assert_ne!(name(&[ALT]), name(&[RIGHT_ALT]));
    }
}
