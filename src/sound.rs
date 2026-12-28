//! The alarm of the helmet warning, on the PC and in the browser (web/index.html plays it there).

use std::f64::consts::TAU;
use std::sync::OnceLock;

/// Who sounds it (`Prefs::alarm`), as bits.
pub const PC: u32 = 1;
pub const PAD: u32 = 2;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const BOTH: u32 = PC | PAD;
/// This device.
pub const HERE: u32 = if cfg!(target_arch = "wasm32") { PAD } else { PC };

const RATE: u32 = 44_100;
/// Loudness at full Windows volume, 0..1.
// shortcut: a guess, not tried beside the game; add a volume setting if players ask for one
const LEVEL: f64 = 0.3;

/// Three times two tones, 1.2 s, as a WAV file (16 bit, mono): made here, so no recording needs a licence.
fn wav() -> Vec<u8> {
    let secs = |s: f64| (s * RATE as f64) as usize;
    let (pair, step, tone) = (secs(0.42), secs(0.18), secs(0.16));
    let mut pcm = vec![0i16; 2 * pair + step + tone];
    for k in 0..6 {
        let pitch = [740.0, 587.0][k % 2];
        for i in 0..tone {
            let t = i as f64 / RATE as f64;
            // soft edges: no click
            let edge = (i.min(tone - i) as f64 / RATE as f64 * 200.0).min(1.0);
            pcm[k / 2 * pair + k % 2 * step + i] = ((3.0 * (TAU * pitch * t).sin()).tanh() * edge * LEVEL * i16::MAX as f64) as i16;
        }
    }
    let bytes = pcm.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // PCM, one channel
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Sounds the alarm once and returns at once.
pub fn alarm() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    play(WAV.get_or_init(wav));
}

#[cfg(windows)]
fn play(wav: &'static [u8]) {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: *const std::ffi::c_void, flags: u32) -> i32;
    }
    const ASYNC: u32 = 0x1;
    const NO_DEFAULT: u32 = 0x2;
    const MEMORY: u32 = 0x4;
    // SAFETY: with MEMORY the pointer is a whole WAV file, which must last while it plays: it is never freed
    unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null(), ASYNC | NO_DEFAULT | MEMORY) };
}

/// Whether this device lets the app sound anything: a browser only after a touch.
pub fn ready() -> bool {
    #[cfg(target_arch = "wasm32")]
    return page::sound_ready();
    #[cfg(not(target_arch = "wasm32"))]
    true
}

/// The functions of web/index.html.
#[cfg(target_arch = "wasm32")]
mod page {
    use eframe::wasm_bindgen::{self, prelude::wasm_bindgen};
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = playSound)]
        pub fn play_sound(wav: &[u8]);
        #[wasm_bindgen(js_name = soundReady)]
        pub fn sound_ready() -> bool;
    }
}

#[cfg(target_arch = "wasm32")]
fn play(wav: &'static [u8]) {
    page::play_sound(wav);
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
fn play(_: &'static [u8]) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alarm_is_a_whole_wav_file() {
        let w = wav();
        let int = |at: usize| u32::from_le_bytes(w[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&w[..4], &w[8..16], &w[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!((int(4) + 8, int(40) + 44), (w.len(), w.len()));
        assert_eq!((int(24), int(28)), (RATE as usize, RATE as usize * 2));
        let pcm: Vec<i16> = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap() as f64 / i16::MAX as f64;
        assert!((LEVEL * 0.9..=LEVEL).contains(&peak), "{peak}");
        assert!(pcm[0].abs() < 50 && pcm.last().unwrap().abs() < 200, "it begins and ends softly");
    }

    /// Plays it on this PC: `cargo test hear_the_alarm -- --ignored`.
    #[test]
    #[ignore]
    fn hear_the_alarm() {
        alarm();
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}
