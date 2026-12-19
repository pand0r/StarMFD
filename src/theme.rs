//! Look of the MFD: follows the manufacturer of the vehicle you sit in, neutral HUD otherwise.
//!
//! The colours and shapes are approximations of each maker's in-game MFDs, not taken from game
//! assets. Tune them in `THEMES`.

use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    Round(f32),
    Chamfer(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GaugeStyle {
    Bar,
    Segments,
    Ring,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Color32,
    pub panel: Color32,
    pub primary: Color32,
    pub accent: Color32,
    pub warn: Color32,
    pub alert: Color32,
    pub text: Color32,
    pub corner: Corner,
    pub stroke: f32,
    pub gap: f32,
    pub gauge: GaugeStyle,
    pub uppercase: bool,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const WARN: Color32 = rgb(0xFFB020);
const ALERT: Color32 = rgb(0xFF3B30);

pub const NEUTRAL: Theme = Theme {
    name: "Neutral (HUD)",
    bg: rgb(0x05090C),
    panel: rgb(0x0A1418),
    primary: rgb(0x5FD4E6),
    accent: rgb(0xC8F4FA),
    warn: WARN,
    alert: ALERT,
    text: rgb(0xD8F6FA),
    corner: Corner::Chamfer(8.0),
    stroke: 1.0,
    gap: 6.0,
    gauge: GaugeStyle::Bar,
    uppercase: true,
};

/// Builds a maker theme from the neutral one; only what differs is spelled out.
const fn maker(
    name: &'static str,
    bg: u32,
    panel: u32,
    primary: u32,
    accent: u32,
    text: u32,
    corner: Corner,
    stroke: f32,
    gauge: GaugeStyle,
    uppercase: bool,
) -> Theme {
    Theme {
        name,
        bg: rgb(bg),
        panel: rgb(panel),
        primary: rgb(primary),
        accent: rgb(accent),
        warn: WARN,
        alert: ALERT,
        text: rgb(text),
        corner,
        stroke,
        gap: 6.0,
        gauge,
        uppercase,
    }
}

use Corner::{Chamfer, Round};
use GaugeStyle::{Bar, Ring, Segments};

/// (match keys, theme). Keys are matched case-insensitively against the manufacturer name and
/// the start of the vehicle class name (e.g. `AEGS_Gladius`), since the game may send either.
pub const THEMES: &[(&[&str], Theme)] = &[
    (&["aegis", "aegs"], maker("Aegis", 0x050A14, 0x0B1626, 0x5AA9FF, 0xE6F1FF, 0xDCEBFF, Chamfer(12.0), 1.5, Segments, true)),
    (&["anvil", "anvl"], maker("Anvil", 0x070A06, 0x10160D, 0x9CD45C, 0xE4F5C8, 0xDCEFC4, Chamfer(6.0), 2.0, Bar, true)),
    (&["drake", "drak"], maker("Drake", 0x0C0702, 0x1A1006, 0xFF9A2E, 0xFFD9A8, 0xFFE2BF, Round(0.0), 3.0, Segments, true)),
    (&["roberts space", "rsi"], maker("RSI", 0x040A10, 0x0A1824, 0x4FC3FF, 0xFFFFFF, 0xE0F4FF, Round(4.0), 1.5, Ring, true)),
    (&["origin", "orig"], maker("Origin", 0x0B0A08, 0x17150F, 0xE8D3A0, 0xFFFFFF, 0xF4EDE0, Round(14.0), 1.0, Ring, false)),
    (&["musashi", "misc"], maker("MISC", 0x03100D, 0x08201A, 0x3FE0B0, 0xD2FFF1, 0xD6FBEF, Round(8.0), 1.5, Bar, true)),
    (&["crusader", "crus"], maker("Crusader", 0x060914, 0x0E1528, 0x7FA8FF, 0xFFFFFF, 0xE4ECFF, Round(10.0), 1.0, Ring, false)),
    (&["consolidated outland", "cnou"], maker("Consolidated Outland", 0x0B0B03, 0x181806, 0xE6E23A, 0xFFFFC8, 0xF6F5CF, Round(6.0), 2.0, Bar, true)),
    (&["argo"], maker("Argo", 0x0D0900, 0x1C1402, 0xFFC233, 0xFFF0C2, 0xFFF0CC, Round(0.0), 3.0, Segments, true)),
    (&["esperia", "espr"], maker("Esperia", 0x100604, 0x220E09, 0xFF6A4D, 0xFFD0C4, 0xFFE0D8, Chamfer(10.0), 1.5, Bar, true)),
    (&["aopoa", "xian", "xnaa"], maker("Aopoa", 0x0A0612, 0x160E26, 0xB98CFF, 0x8CFFE0, 0xEDE2FF, Round(18.0), 1.0, Ring, false)),
    (&["banu"], maker("Banu", 0x0E0904, 0x1E140A, 0xE0B04A, 0xFF7A3D, 0xF6E6C6, Round(16.0), 1.5, Ring, false)),
    (&["gatac", "gama"], maker("Gatac", 0x04100C, 0x0A2019, 0x7FE3C6, 0xC6B8FF, 0xDDF8F0, Round(18.0), 1.0, Ring, false)),
    (&["kruger", "krig"], maker("Kruger", 0x100405, 0x220A0C, 0xFF5C5C, 0xFFD6D6, 0xFFE2E2, Chamfer(8.0), 2.0, Segments, true)),
    (&["tumbril", "tmbl"], maker("Tumbril", 0x060A03, 0x111A08, 0x7CC24A, 0xE0F5C8, 0xE2F2D2, Round(0.0), 3.0, Segments, true)),
    (&["greycat", "grin"], maker("Greycat", 0x0D0B02, 0x1C1704, 0xF2C230, 0xFFF3C4, 0xFBF0CF, Round(2.0), 2.5, Bar, true)),
    (&["mirai", "mrai"], maker("Mirai", 0x10040B, 0x220A18, 0xFF5FA2, 0xFFFFFF, 0xFFE2EF, Round(12.0), 1.0, Ring, false)),
];

pub fn for_vehicle(manufacturer: &str, class_name: &str) -> Theme {
    let maker = manufacturer.to_lowercase();
    let class = class_name.to_lowercase();
    THEMES
        .iter()
        .find(|(keys, _)| {
            keys.iter().any(|k| {
                maker.contains(k)
                    || class.starts_with(&format!("{k}_"))
            })
        })
        .map_or(NEUTRAL, |(_, t)| *t)
}

/// Fades from one theme to the next over `FADE` seconds.
pub struct Fader {
    from: Theme,
    to: Theme,
    started: f64,
}

const FADE: f64 = 0.3;

impl Fader {
    pub fn new() -> Self {
        Self { from: NEUTRAL, to: NEUTRAL, started: 0.0 }
    }

    /// `now` is egui's time in seconds. Returns the theme to draw and whether a fade still runs.
    pub fn update(&mut self, target: Theme, now: f64) -> (Theme, bool) {
        if target != self.to {
            self.from = self.current(now);
            self.to = target;
            self.started = now;
        }
        let t = ((now - self.started) / FADE).clamp(0.0, 1.0) as f32;
        (self.mix(t), t < 1.0)
    }

    fn current(&self, now: f64) -> Theme {
        self.mix(((now - self.started) / FADE).clamp(0.0, 1.0) as f32)
    }

    fn mix(&self, t: f32) -> Theme {
        if t >= 1.0 {
            return self.to;
        }
        let (a, b) = (&self.from, &self.to);
        let c = |x: Color32, y: Color32| x.lerp_to_gamma(y, t);
        let shape = if t < 0.5 { a } else { b };
        Theme {
            bg: c(a.bg, b.bg),
            panel: c(a.panel, b.panel),
            primary: c(a.primary, b.primary),
            accent: c(a.accent, b.accent),
            text: c(a.text, b.text),
            stroke: a.stroke + (b.stroke - a.stroke) * t,
            ..*shape
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manufacturer_or_class_picks_the_maker_theme() {
        assert_eq!(for_vehicle("Aegis Dynamics", "").name, "Aegis");
        assert_eq!(for_vehicle("", "DRAK_Cutlass_Black").name, "Drake");
        assert_eq!(for_vehicle("Roberts Space Industries", "").name, "RSI");
        assert_eq!(for_vehicle("Musashi Industrial & Starflight Concern", "").name, "MISC");
        assert_eq!(for_vehicle("CNOU", "").name, "Consolidated Outland");
    }

    #[test]
    fn unknown_or_empty_is_neutral() {
        assert_eq!(for_vehicle("", "").name, NEUTRAL.name);
        assert_eq!(for_vehicle("Vanduul", "VNCL_Glaive").name, NEUTRAL.name);
        // "rsi" must not match inside another word's class prefix
        assert_eq!(for_vehicle("", "ORSIX_Thing").name, NEUTRAL.name);
    }

    #[test]
    fn fader_ends_on_target() {
        let mut f = Fader::new();
        let aegis = for_vehicle("Aegis", "");
        let (_, running) = f.update(aegis, 10.0);
        assert!(running);
        let (t, running) = f.update(aegis, 10.5);
        assert!(!running);
        assert_eq!(t, aegis);
    }
}
