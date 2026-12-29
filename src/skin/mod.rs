//! The looks the player can choose in ⚙ ("Theme" there; `Theme` in the code is the maker's colours).
//!
//! A skin arranges and paints, nothing more: it gets a `TileView` and `Data`, never the game's
//! types or the session, so it cannot send an action or misread a value. To add one: a file with
//! `impl Skin`, a line in `SKINS`, and the German name in `i18n.rs`.

use std::sync::Arc;

use eframe::egui::{self, Color32, Painter, Rect, Vec2};

use crate::pages::{PageId, Tile};
use crate::paint::{plate, DISPLAY, MATRIX};
use crate::readings::Data;
use crate::theme::Theme;
use crate::tiles::TileView;

mod classic;
mod console;
mod glass;
mod layout;
pub mod leaf;
mod livery;
mod manual;
mod parts;

/// Every look, in the order the settings list them. The first one is the default.
pub static SKINS: &[&dyn Skin] = &[&classic::Classic, &glass::Glass, &console::Console, &livery::Livery, &manual::Manual { night: false }, &manual::Manual { night: true }];

pub fn by_id(id: &str) -> &'static dyn Skin {
    SKINS.iter().copied().find(|s| s.id() == id).unwrap_or(SKINS[0])
}

/// The fonts a skin draws with. Every skin fills the same families, so switching never leaves a
/// family without a font (egui panics on an unknown one).
pub struct Fonts {
    pub body: Face,
    pub display: Face,
    /// For `paint::matrix`; the display font where a skin has none.
    pub matrix: Option<Face>,
}

/// A font file and the weight to take from it, for variable fonts.
pub struct Face {
    pub name: &'static str,
    pub bytes: &'static [u8],
    pub weight: Option<f32>,
}

/// A page to arrange: its tiles in their usual order, and the room there is. A page may become
/// higher than the room, then it scrolls.
pub struct Page {
    pub id: PageId,
    pub tiles: Vec<Tile>,
    /// How many tiles at the front are the player's favourites.
    pub favs: usize,
    pub room: Vec2,
}

/// Where everything goes, relative to the page's top left corner. Painted in this order:
/// groups, blocks, heroes, tiles; so tiles may lie on a hero.
#[derive(Default)]
pub struct Plan {
    pub height: f32,
    /// Frames around several tiles, with their title.
    pub groups: Vec<(&'static str, Rect)>,
    /// The area of every block of tiles, for a skin that rules them like a table.
    pub blocks: Vec<Rect>,
    /// The page's main picture, several instruments in one.
    pub heroes: Vec<Rect>,
    pub tiles: Vec<(Tile, Rect)>,
    /// Height of one grid cell (`TileView::unit`), for a grid of equal cells.
    pub unit: Option<f32>,
}

/// A page's tab. `on` is eased 0..1.
pub struct Tab {
    pub rect: Rect,
    pub text: String,
    pub on: f32,
}

/// A missile on its way, as the band over the bottom of the window shows it, or no helmet where
/// there is no air: that one fills the window.
pub struct Alarm<'a> {
    pub word: &'a str,
    /// Second line; with one the word also gets a helmet above it (`parts::call`).
    pub hint: &'a str,
    /// Countermeasures: name and how many are left. Empty when the game reports none.
    pub counters: &'a [(&'static str, u32)],
    pub now: f64,
}

/// The start page while there is no character in the game to show anything about (`ui/standby.rs`).
pub struct Standby<'a> {
    pub title: &'a str,
    pub hint: &'a str,
    /// Release channel, empty while it is unknown, and the state of the connection.
    pub channel: &'a str,
    pub state: &'a str,
    /// Game, channel and passphrase, for a skin with lamps: fine, not yet, or not known.
    pub lamps: [(&'a str, Option<bool>); 3],
    /// Still looking for the game: the picture moves.
    pub searching: bool,
    /// The game answers.
    pub found: bool,
    /// Room the buttons take; none on the iPad.
    pub buttons: Vec2,
    pub now: f64,
}

pub trait Skin: Sync {
    /// Stored in the profile, so it never changes.
    fn id(&self) -> &'static str;
    /// Name in the settings.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the theme is chosen on the PC
    fn name(&self) -> &'static str;
    fn fonts(&self) -> Fonts;
    /// Size of running text in the status bar and the settings: the fonts look differently large.
    fn type_size(&self) -> f32 {
        13.0
    }
    /// The maker's colours as this skin uses them.
    fn dress(&self, maker: Theme) -> Theme;
    fn layout(&self, page: Page, th: &Theme) -> Plan;

    /// Paints over the window's background, behind the panels and the settings.
    fn pattern(&self, _p: &Painter, _r: Rect, _th: &Theme) {}
    /// Background of one MFD; `first` is the one on the left.
    fn panel(&self, _p: &Painter, _r: Rect, _first: bool, _th: &Theme) {}
    /// Room between an MFD's edge and its contents.
    fn margin(&self) -> f32 {
        0.0
    }
    /// The row of page tabs; `x` glides to the active one's index.
    fn tabs(&self, p: &Painter, tabs: &[Tab], x: f32, th: &Theme);
    /// Frame of a button in the status bar; `strong` stands out.
    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme);
    /// Text colour on a `strong` button.
    fn strong_ink(&self, th: &Theme) -> Color32 {
        Theme::over(th.accent)
    }

    fn group(&self, _p: &Painter, _title: &str, _r: Rect, _th: &Theme) {}
    /// Behind a block of tiles.
    fn block(&self, _p: &Painter, _r: Rect, _th: &Theme) {}
    fn hero(&self, _p: &Painter, _page: PageId, _r: Rect, _d: &Data, _th: &Theme) {}
    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme);
    /// Whether it draws the four power groups as one panel; otherwise they are switches like any other.
    fn power_panel(&self) -> bool {
        false
    }
    /// Press zones of the buttons inside the power panel, for a skin that draws one.
    fn power_zones(&self, _t: &Tile, _r: Rect, _unit: f32) -> Option<[Rect; 4]> {
        None
    }

    /// The picture of the start page: the player's ship, looked around while the game is not there.
    fn search(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) {
        parts::scope(p, r.center(), r.width().min(r.height()) / 2.0 - 2.0, s, th.primary, th.bg);
    }
    /// The whole start page. Returns where the buttons go, `Standby::buttons` in size.
    fn standby(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) -> Rect {
        parts::standby(p, r, s, th, |r| self.search(p, r, s, th))
    }

    /// Missile or helmet warning: fills `band`; what it paints elsewhere in the window stays at the very edge.
    fn missile(&self, p: &Painter, window: Rect, band: Rect, a: &Alarm, th: &Theme);
    /// The ship was hit: the edge of the window lights up …
    fn hit_edge(&self, p: &Painter, window: Rect, th: &Theme);
    /// … and the word stands on a plate. The caller fades both.
    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, th: &Theme);

    /// Seconds a page takes to turn like the leaf of a book (`leaf`); 0: the next one is simply there.
    fn turn_time(&self) -> f64 {
        0.0
    }
    /// Stale data or the pause menu: a veil over the page. A skin that dims its own colours overrides it.
    fn veil(&self, p: &Painter, r: Rect, th: &Theme) {
        p.rect_filled(r, 0.0, th.bg.gamma_multiply(0.6));
    }
    /// The situation changed (on foot → pilot); `k` runs 0 → 1 over the new page.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        let p = p.with_clip_rect(r);
        p.rect_filled(r, 0.0, th.bg.gamma_multiply(((1.0 - k) / 0.6).min(1.0)));
        let a = (k / 0.12).min(1.0) * ((1.0 - k) / 0.35).clamp(0.0, 1.0);
        if a > 0.0 {
            // never animate a font size: each one stays in egui's font atlas, which grew past 100 MB that way
            let size = (r.width() / 9.0).clamp(22.0, 52.0);
            plate(&p, r.center(), label, size, th.accent, th.primary, th.bg, a);
        }
    }
}

/// Loads a skin's fonts. They replace the old ones from the next frame on.
pub fn install_fonts(ctx: &egui::Context, fonts: Fonts) {
    let mut defs = egui::FontDefinitions::default();
    let mut add = |face: Face| {
        let mut data = egui::FontData::from_static(face.bytes);
        if let Some(w) = face.weight {
            data = data.tweak(egui::FontTweak { coords: egui::epaint::text::VariationCoords::new([(b"wght", w)]), ..Default::default() });
        }
        defs.font_data.insert(face.name.into(), Arc::new(data));
        face.name.to_string()
    };
    // behind every body font stands the one of the old look: it has arrows and signs others lack
    let (body, big, matrix, signs) = (add(fonts.body), add(fonts.display), fonts.matrix.map(&mut add), add(classic::Classic.fonts().body));
    let prop = defs.families.entry(egui::FontFamily::Proportional).or_default();
    if signs != body {
        prop.insert(0, signs);
    }
    prop.insert(0, body);
    // the display font first, then the body chain, so characters it lacks (°, ›, —) still render
    let mut disp = vec![big];
    disp.extend(prop.iter().cloned());
    let mut dots = disp.clone();
    if let Some(m) = matrix {
        dots.insert(0, m);
    }
    defs.families.insert(egui::FontFamily::Name(DISPLAY.into()), disp);
    defs.families.insert(egui::FontFamily::Name(MATRIX.into()), dots);
    ctx.set_fonts(defs);
}
