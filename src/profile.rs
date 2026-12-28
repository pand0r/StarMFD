//! The profile's folder, before the app opens it: only one StarMFD at a time, or the last one to save
//! would undo what the other changed, and a copy of the settings to fall back on. They hold the
//! blueprints marked by hand, which nothing else knows.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::i18n::{self, tr};

/// Set for the StarMFD that takes over after an update: the old one may need a while to end.
pub const RESTART: &str = "STARMFD_RESTART";

/// Holds the profile until the process ends. Empty where the folder cannot be written: then nothing is saved either.
pub struct Claim(#[allow(dead_code)] Option<File>);

/// Claims the profile and mends its settings. `None` when another StarMFD has it; the player was told.
pub fn open(app_name: &str) -> Option<Claim> {
    let Some(dir) = eframe::storage_dir(app_name) else { return Some(Claim(None)) };
    let wait = if std::env::var_os(RESTART).is_some() { 30 } else { 2 };
    let claim = claim(&dir, Duration::from_secs(wait));
    let settings = dir.join("app.ron");
    if claim.is_some() {
        mend(&settings);
    } else {
        i18n::set_german(fs::read_to_string(settings).is_ok_and(|t| t.contains(r#""lang": "de""#)));
        say(app_name, tr("StarMFD is already running with this profile. For another window start it with --profile <name>."));
    }
    claim
}

fn claim(dir: &Path, wait: Duration) -> Option<Claim> {
    let _ = fs::create_dir_all(dir);
    let Ok(file) = OpenOptions::new().write(true).create(true).truncate(false).open(dir.join("lock")) else { return Some(Claim(None)) };
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Some(Claim(Some(file))),
            Err(TryLockError::Error(_)) => return Some(Claim(None)),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// eframe empties the file before it writes it. When the PC dies in between, half a file is left, and
/// eframe would begin with nothing. A whole one is copied, half a one replaced by the copy.
fn mend(settings: &Path) {
    // none at all: a new profile, or the player deleted it on purpose
    let Ok(text) = fs::read(settings) else { return };
    let copy = settings.with_extension("ron.bak");
    let text = text.trim_ascii();
    if text.starts_with(b"{") && text.ends_with(b"}") {
        // in one step, or the copy could end up as half a file too
        let fresh = settings.with_extension("ron.tmp");
        let _ = fs::copy(settings, &fresh).and_then(|_| fs::rename(&fresh, &copy));
    } else if copy.exists() {
        let _ = fs::copy(&copy, settings);
    }
}

/// There is no window yet to say it in.
#[cfg(windows)]
fn say(title: &str, text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: *const std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    const INFORMATION: u32 = 0x40;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    // SAFETY: both texts end with a zero and outlive the call; no window is allowed as the owner
    unsafe { MessageBoxW(std::ptr::null(), text.as_ptr(), title.as_ptr(), INFORMATION) };
}

#[cfg(not(windows))]
fn say(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("starmfd-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_profile_has_one_owner_at_a_time() {
        let dir = folder("claim");
        let first = claim(&dir, Duration::ZERO).unwrap();
        assert!(first.0.is_some());
        assert!(claim(&dir, Duration::from_millis(60)).is_none());
        // after an update the new one waits for the old one to end
        let old = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(first);
        });
        assert!(claim(&dir, Duration::from_secs(10)).is_some());
        old.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn half_a_file_of_settings_is_replaced_by_the_copy() {
        let dir = folder("mend");
        let file = dir.join("app.ron");
        let after = |text: &[u8]| {
            fs::write(&file, text).unwrap();
            mend(&file);
            fs::read_to_string(&file).unwrap()
        };
        assert_eq!(after(b"{\"a\": \"1"), "{\"a\": \"1", "no copy yet");
        let whole = "{\r\n    \"a\": \"1\",\r\n}";
        assert_eq!(after(whole.as_bytes()), whole);
        for half in [&b"{\r\n    \"a\": \"2"[..], b"", &[0; 40]] {
            assert_eq!(after(half), whole);
        }
        // deleted on purpose: it stays away
        fs::remove_file(&file).unwrap();
        mend(&file);
        assert!(!file.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
