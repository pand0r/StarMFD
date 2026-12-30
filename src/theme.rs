//! Look of the MFD: follows the manufacturer of the vehicle you sit in, neutral HUD otherwise.
//!
//! The colours are the values of each maker's in-game HUD/MFD style (game data as of 4.x, read
//! from a community dump); the shapes are our own approximations. Tune them in `THEMES`.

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
    /// Ground behind a system that should run but is off: red, yellow where the maker's own colour is red.
    pub off: Color32,
    pub text: Color32,
    /// `primary` as a type colour: headings and quiet names. It reads on `bg` and `panel`, where
    /// `primary` itself may only be good for fills.
    pub ink: Color32,
    pub corner: Corner,
    pub stroke: f32,
    pub gap: f32,
    pub gauge: GaugeStyle,
    /// Tile labels in capitals.
    pub uppercase: bool,
    /// States, modes and headings in capitals ("ON", "SCM").
    pub caps: bool,
}

/// How urgent or how prominent something is. The readings say this, the theme gives it a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Accent,
    Warn,
    Alert,
    Text,
    Muted,
}

impl Theme {
    pub fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Normal => self.primary,
            Tone::Accent => self.accent,
            Tone::Warn => self.warn,
            Tone::Alert => self.alert,
            Tone::Text => self.text,
            Tone::Muted => self.text.gamma_multiply(0.5),
        }
    }

    /// A tile's name as this theme writes it. aUEC is the game's spelling of the currency, never uppercased.
    pub fn label(&self, text: &str) -> String {
        if self.uppercase && text != "aUEC" { text.to_uppercase() } else { text.to_owned() }
    }

    /// A state, a mode or a heading as this theme writes it.
    pub fn word(&self, text: &str) -> String {
        if self.caps { text.to_uppercase() } else { text.to_owned() }
    }

    /// Black or white, whichever reads better on `fill`.
    pub fn over(fill: Color32) -> Color32 {
        let (dark, light) = (rgb(0x0B0E10), Color32::WHITE);
        if contrast(dark, fill) >= contrast(light, fill) { dark } else { light }
    }
}

/// Relative luminance after WCAG 2.
pub fn luminance(c: Color32) -> f32 {
    let ch = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

/// Contrast of two opaque colours after WCAG 2, 1..21. Text needs 4.5.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `c` pulled towards `to` in small steps until it reads on every one of `grounds` (contrast `min`).
pub fn legible(c: Color32, to: Color32, grounds: &[Color32], min: f32) -> Color32 {
    (0..=20).map(|k| c.lerp_to_gamma(to, k as f32 * 0.05)).find(|c| grounds.iter().all(|g| contrast(*c, *g) >= min)).unwrap_or(to)
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// The game's "Moderate" yellow. ALERT stays brighter than its "Critical" (CE2127) for legibility.
const WARN: Color32 = rgb(0xFEE752);
const ALERT: Color32 = rgb(0xFF3B30);
const OFF: Color32 = rgb(0xD5281C);

pub const NEUTRAL: Theme = Theme {
    name: "Neutral (HUD)",
    bg: rgb(0x05090C),
    panel: rgb(0x0A1418),
    primary: rgb(0x5FD4E6),
    accent: rgb(0xC8F4FA),
    warn: WARN,
    alert: ALERT,
    off: OFF,
    text: rgb(0xD8F6FA),
    ink: rgb(0x5FD4E6),
    corner: Corner::Chamfer(8.0),
    stroke: 1.0,
    gap: 6.0,
    gauge: GaugeStyle::Bar,
    uppercase: true,
    caps: true,
};

/// Builds a maker theme from the neutral one; only what differs is spelled out.
/// The panel is the background pulled slightly towards the primary colour.
const fn maker(
    name: &'static str,
    bg: u32,
    primary: u32,
    accent: u32,
    text: u32,
    corner: Corner,
    stroke: f32,
    gauge: GaugeStyle,
    uppercase: bool,
) -> Theme {
    const fn ch(bg: u32, primary: u32, shift: u32) -> u32 {
        let (b, p) = ((bg >> shift) & 0xFF, (primary >> shift) & 0xFF);
        (if p > b { b + (p - b) / 12 } else { b }) << shift
    }
    let (r, g, b) = (primary >> 16, (primary >> 8) & 0xFF, primary & 0xFF);
    Theme {
        name,
        bg: rgb(bg),
        panel: rgb(ch(bg, primary, 16) | ch(bg, primary, 8) | ch(bg, primary, 0)),
        primary: rgb(primary),
        accent: rgb(accent),
        warn: WARN,
        alert: ALERT,
        off: if g * 2 < r && b * 2 < r { WARN } else { OFF },
        text: rgb(text),
        ink: rgb(primary),
        corner,
        stroke,
        gap: 6.0,
        gauge,
        uppercase,
        caps: true,
    }
}

use Corner::{Chamfer, Round};
use GaugeStyle::{Bar, Segments};

/// (match keys, theme). Keys are matched case-insensitively against the manufacturer name and
/// the start of the vehicle class name (e.g. `AEGS_Gladius`), since the game may send either.
///
/// Columns: bg, primary, accent, text = the game style's Background, Base, Accent1, Bright.
/// Where Accent1 is dark, alarm red or equal to Base (Argo, Drake, Origin) the accent is Bright,
/// because we use it for "on" highlights.
pub const THEMES: &[(&[&str], Theme)] = &[
    (&["aegis", "aegs"], maker("Aegis", 0x1A1A1A, 0x6CB8C7, 0x63F6FF, 0xDDF0F4, Chamfer(12.0), 1.5, Segments, true)),
    (&["anvil", "anvl"], maker("Anvil", 0x08111C, 0x36FFD0, 0x5CA9DE, 0x86E3FC, Chamfer(6.0), 2.0, Bar, true)),
    (&["drake", "drak"], maker("Drake", 0x261B0A, 0xFF9E39, 0xFFFFE0, 0xFFFFE0, Round(0.0), 3.0, Segments, true)),
    (&["roberts space", "rsi"], maker("RSI", 0x0E1213, 0x918DD1, 0xF19220, 0xFFFEFD, Round(4.0), 1.5, Bar, true)),
    (&["origin", "orig"], maker("Origin", 0x172232, 0x77A9F4, 0xFFFEFD, 0xFFFEFD, Round(14.0), 1.0, Bar, false)),
    (&["musashi", "misc"], maker("MISC", 0x1B1A17, 0xC2A957, 0x00D7C8, 0xFFFEFD, Round(8.0), 1.5, Bar, true)),
    (&["crusader", "crus"], maker("Crusader", 0x000657, 0x0084DD, 0x0BE3F9, 0xD3DEEA, Round(10.0), 1.0, Bar, false)),
    (&["consolidated outland", "cnou"], maker("Consolidated Outland", 0x080919, 0xEBFAFB, 0xDBF73D, 0xEFEFEF, Round(6.0), 2.0, Bar, true)),
    (&["argo"], maker("Argo", 0x181B1B, 0xF16604, 0xC0DEC2, 0xC0DEC2, Round(0.0), 3.0, Segments, true)),
    // our own colours, the dump has none: the red of the Scythe's HUD, and the violet of its MFDs for what is lit
    // (the other way round, all that is on would look like an alarm). Before Esperia, whose replicas of these
    // ships keep the class name
    (&["vanduul", "vncl"], maker("Vanduul", 0x150A20, 0xFF2B45, 0xC07CFF, 0xF4E6FF, Chamfer(14.0), 2.0, Segments, true)),
    (&["esperia", "espr"], maker("Esperia", 0x0F1014, 0xF70C2D, 0x788CA7, 0xFFFEFD, Chamfer(10.0), 1.5, Bar, true)),
    (&["aopoa", "xian", "xnaa"], maker("Aopoa", 0x111F19, 0x2B92CC, 0xA0D223, 0xF9FAF7, Round(18.0), 1.0, Bar, false)),
    (&["banu"], maker("Banu", 0x11090F, 0xFF4300, 0xEEF73D, 0xFFFFC9, Round(16.0), 1.5, Bar, false)),
    (&["gatac", "gama"], maker("Gatac", 0x110D24, 0xA56DFD, 0x71DEF7, 0xFFFEFD, Round(18.0), 1.0, Bar, false)),
    (&["kruger", "krig"], maker("Kruger", 0x161F19, 0xDDDBB7, 0x48E4AC, 0x48E4AC, Chamfer(8.0), 2.0, Segments, true)),
    (&["tumbril", "tmbl"], maker("Tumbril", 0x0E0909, 0xEE4925, 0x13B4E3, 0xFFFEFD, Round(0.0), 3.0, Segments, true)),
    (&["greycat", "grin"], maker("Greycat", 0x120D1B, 0x93CAA0, 0xFCF19E, 0xFFFEFD, Round(2.0), 2.5, Bar, true)),
    (&["mirai", "mrai"], maker("Mirai", 0x0E0E2E, 0x4488EA, 0x20EDF8, 0xFFFEFD, Round(12.0), 1.0, Bar, false)),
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
    pub fn new(th: Theme) -> Self {
        Self { from: th, to: th, started: 0.0 }
    }

    /// `now` is egui's time in seconds. Returns the theme to draw.
    pub fn update(&mut self, target: Theme, now: f64) -> Theme {
        if target != self.to {
            self.from = self.current(now);
            self.to = target;
            self.started = now;
        }
        self.current(now)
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
            ink: c(a.ink, b.ink),
            warn: c(a.warn, b.warn),
            alert: c(a.alert, b.alert),
            off: c(a.off, b.off),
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
        for (maker, class) in [("Vanduul", ""), ("", "VNCL_Glaive"), ("Esperia", "VNCL_Blade")] {
            assert_eq!(for_vehicle(maker, class).name, "Vanduul");
        }
        assert_eq!(for_vehicle("Esperia", "ESPR_Talon").name, "Esperia");
    }

    #[test]
    fn a_red_maker_marks_what_is_off_in_yellow() {
        let yellow: Vec<_> = THEMES.iter().filter(|(_, t)| t.off == WARN).map(|(_, t)| t.name).collect();
        assert_eq!(yellow, ["Argo", "Vanduul", "Esperia", "Banu", "Tumbril"]);
    }

    #[test]
    fn unknown_or_empty_is_neutral() {
        assert_eq!(for_vehicle("", "").name, NEUTRAL.name);
        assert_eq!(for_vehicle("Somebody new", "NEW_Ship").name, NEUTRAL.name);
        // "rsi" must not match inside another word's class prefix
        assert_eq!(for_vehicle("", "ORSIX_Thing").name, NEUTRAL.name);
    }

    #[test]
    fn fader_ends_on_target() {
        let mut f = Fader::new(NEUTRAL);
        let aegis = for_vehicle("Aegis", "");
        assert_eq!(f.update(aegis, 10.0).bg, NEUTRAL.bg, "it begins where it was");
        assert_eq!(f.update(aegis, 10.5), aegis);
    }
}
