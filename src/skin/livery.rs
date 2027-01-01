//! Livery: the maker's colours laid on flat and large, like paint on a hull. No outlines, no
//! light effects; what is on is painted, what matters most is biggest.

use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

use super::classic;
use super::layout::{arrange, hero, keys, Block, Grid, Hero};
use super::parts::{self, based, button_text, hold_fill, ship_rect, stacked, stripes, words, Ink};
use super::{Alarm, Face, Fonts, Page, Plan, Skin, Standby, Tab};
use crate::i18n::tr;
use crate::icons;
use crate::pages::{PageId, Widget};
use crate::paint::{cut, display, ease, fitted, font, heading_name, icon_turned, lines, outline, remembered, star, text_in, MIN_TEXT};
use crate::model::{Paint, View};
use crate::readings::{heartbeat, level_tone, split_distance, Charge, Data, Lamp};
use crate::theme::{legible, rgb, Corner, GaugeStyle, Theme, Tone};
use crate::tiles::{Look, TileView};

pub struct Livery;

const GRID: Grid = Grid { gap: 4.0, block: 4.0, min_w: 104.0, title: 34.0, pad: 0.0 };
const RED: Color32 = rgb(0xC4231A);
const YELLOW: Color32 = rgb(0xFFD42A);

/// The unpainted hull: what is off, or not to be pressed.
fn bare(th: &Theme) -> Color32 {
    th.panel.lerp_to_gamma(th.primary, 0.2)
}

/// Type on the maker's colour.
fn over(th: &Theme) -> Color32 {
    Theme::over(th.primary)
}

/// Two slanted bands across `r`, the paint scheme's signature.
fn bands(p: &Painter, r: Rect, col: Color32) {
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    let lean = r.height() * 0.35;
    for (a, b) in [(0.56, 0.74), (0.775, 0.82)] {
        let (a, b) = (r.left() + r.width() * a, r.left() + r.width() * b);
        p.add(Shape::convex_polygon(vec![pos2(a, r.top()), pos2(b, r.top()), pos2(b - lean, r.bottom()), pos2(a - lean, r.bottom())], col, Stroke::NONE));
    }
}

fn shade(th: &Theme) -> Color32 {
    th.panel.lerp_to_gamma(th.primary, 0.8)
}

impl Skin for Livery {
    fn id(&self) -> &'static str {
        "livery"
    }

    fn name(&self) -> &'static str {
        "Livery"
    }

    fn fonts(&self) -> Fonts {
        Fonts {
            body: Face { name: "saira", bytes: include_bytes!("../../assets/fonts/SairaCondensed-SemiBold.ttf"), weight: None },
            display: Face { name: "saira-extra", bytes: include_bytes!("../../assets/fonts/SairaExtraCondensed-ExtraBold.ttf"), weight: None },
            matrix: None,
        }
    }

    fn type_size(&self) -> f32 {
        17.0
    }

    fn dress(&self, maker: Theme) -> Theme {
        let bg = rgb(0x050708);
        let panel = rgb(0x070A0C).lerp_to_gamma(maker.primary, 0.09);
        let off = panel.lerp_to_gamma(maker.primary, 0.2);
        Theme {
            bg,
            panel,
            text: legible(maker.text, Color32::WHITE, &[off], 9.0),
            ink: legible(maker.primary, Color32::WHITE, &[bg, panel, off], 4.6),
            corner: Corner::Round(0.0),
            stroke: 1.0,
            gap: 4.0,
            gauge: GaugeStyle::Bar,
            uppercase: true,
            caps: true,
            ..maker
        }
    }

    fn layout(&self, page: Page, _th: &Theme) -> Plan {
        let w = page.room.x;
        let low = w < 480.0;
        let lamps = || keys(1, if low { 60.0 } else { 34.0 }, if low { 64.0 } else { 38.0 }, parts::LAMP_ROW);
        let blocks = match page.id {
            PageId::Pilot => vec![
                hero(&["Shields", "Flight", "Heading", "Fuel", "G"], (w * 0.62).clamp(290.0, 440.0)),
                lamps(),
                parts::pilot(low, 62.0, 88.0),
            ],
            PageId::Drive => vec![
                hero(&["Drive", "Hull", "Heading", "Fuel"], (w * 0.66).clamp(290.0, 460.0)),
                keys(3, 84.0, 150.0, &[("Power", 1), ("Lights", 1), ("Doors", 1)]),
            ],
            PageId::Ship => vec![
                hero(&["Vehicle"], (w * 0.5).clamp(210.0, 380.0)),
                keys(4, if low { 72.0 } else { 116.0 }, 170.0, &[("Power plant", 1), ("Engines", 1), ("Weapons", 1), ("Shields", 1)]),
                keys(4, 62.0, 92.0, &[
                    ("Doors", 1), ("Door lock", 1), ("Toggle ports", 1), ("Lights", 1), ("Night vision", 1),
                    ("Scan mode", 1), ("Mining mode", 1), ("Salvage mode", 1),
                ]),
            ],
            PageId::Weapons => vec![
                hero(&["Weapons"], (w * 0.55).clamp(270.0, 420.0)),
                keys(4, 64.0, 104.0, &[
                    ("Guns mode", 1), ("Gimbals", 1), ("Staggered", 1), ("Mode", 1), ("Precision lines", 1), ("PIP", 1), ("Fade PIP", 1), ("Large UI", 1),
                ]),
            ],
            PageId::Ifcs => parts::ifcs(4, 72.0, 150.0),
            PageId::SelfPage => vec![
                hero(&["Vitals", "Pulse"], (w * 0.5).clamp(260.0, 420.0)),
                keys(5, 50.0, 64.0, &[
                    ("Body", 1), ("Outside", 1), ("Breathable", 1), ("Pressure", 1), ("Gravity", 1), ("Radiation", 1), ("CrimeStat", 1), ("aUEC", 1),
                    ("Intoxication", 1), ("Location", 2),
                ]),
                keys(1, 76.0, 100.0, &[("Contract", 1)]),
                keys(5, 62.0, 92.0, &[("mobiGlas", 1), ("Starmap", 1), ("Flashlight", 1), ("Helmet", 1), ("Wipe visor", 1)]),
            ],
            PageId::Social => {
                let favs: Vec<_> = page.tiles[..page.favs].iter().map(|t| (t.label, 1)).collect();
                vec![keys(3, 104.0, 150.0, &favs)]
            }
            PageId::Mining => vec![
                keys(1, 130.0, 260.0, &[("Laser type", 1)]),
                keys(4, 100.0, 180.0, &[("Module 1", 1), ("Module 2", 1), ("Module 3", 1), ("Perm. module", 1)]),
                keys(1, 64.0, 100.0, &[("Mode", 1)]),
                // well apart from everything else
                Block::Hero(Hero { shows: &[], h: 12.0, grow: 0.0, on: vec![] }),
                keys(1, 84.0, 110.0, &[("Jettison volatile cargo", 1)]),
            ],
            PageId::Salvage => {
                let mut b = vec![keys(3, 104.0, 170.0, &[("Fracture", 1), ("Disintegrate", 1), ("Modifier", 1)])];
                b.extend(parts::salvage(3, 62.0, 104.0).into_iter().skip(1));
                b
            }
            PageId::Log => vec![
                keys(4, 88.0, 110.0, &[("In game", 1), ("In vehicle", 1), ("Deaths", 1), ("Earned", 1)]),
                hero(&["Log"], 260.0),
            ],
            PageId::Mission => vec![hero(&["Contract", "Objective", "Client", "Time left", "Objectives"], 330.0)],
            PageId::Debug | PageId::Status | PageId::Blueprints | PageId::Scanning => vec![],
        };
        let rest = match page.id {
            PageId::Social => (if low { 4 } else { 6 }, 74.0, 130.0),
            _ => (4, 96.0, 210.0),
        };
        let grid = if page.id == PageId::Social { Grid { min_w: 78.0, ..GRID } } else { GRID };
        arrange(page, blocks, rest, &grid)
    }

    fn tabs(&self, p: &Painter, tabs: &[Tab], x: f32, th: &Theme) {
        let Some(first) = tabs.first().map(|t| t.rect) else { return };
        for t in tabs {
            p.rect_filled(t.rect, 0.0, th.panel);
        }
        p.rect_filled(first.translate(vec2(x * (first.width() + th.gap), 0.0)), 0.0, th.text);
        for t in tabs {
            text_in(p, t.rect.center(), Align2::CENTER_CENTER, &t.text.to_uppercase(), 24.0, t.rect.width() - 10.0, display, th.text.lerp_to_gamma(th.panel, t.on));
        }
    }

    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme) {
        let fill = if strong { th.accent } else { bare(th).lerp_to_gamma(th.primary, if hovered { 0.12 } else { 0.0 } + 0.4 * press) };
        p.rect_filled(r, 0.0, fill);
    }

    fn group(&self, p: &Painter, title: &str, r: Rect, th: &Theme) {
        let bar = Rect::from_min_size(r.min, vec2(r.width(), GRID.title - GRID.gap));
        p.rect_filled(bar, 0.0, th.panel);
        p.text(pos2(bar.left() + 12.0, bar.center().y), Align2::LEFT_CENTER, title.to_uppercase(), display(21.0), th.ink);
    }

    fn hero(&self, p: &Painter, page: PageId, r: Rect, d: &Data, th: &Theme) {
        let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
        match page {
            PageId::Ship => ship(p, r, d, th),
            PageId::Weapons => guns(p, r, d, th),
            PageId::SelfPage => body(p, r, d, th),
            PageId::Log => log(p, r, d, th),
            PageId::Mission => contract(p, r, d, th),
            PageId::Mining => {}
            _ => flight(p, r, d, th),
        }
    }

    fn search(&self, p: &Painter, r: Rect, _s: &Standby, th: &Theme) {
        p.rect_filled(r, 0.0, th.primary);
        bands(p, r, shade(th));
        let ship = ship_rect(r.center(), r.width().min(r.height()) / 64.0);
        icon_turned(p, icons::ship(false), ship.size(), ship, over(th), 0.0, r.center());
    }

    /// A painted hull with the words as large as they go; what to do stands below.
    fn standby(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) -> Rect {
        let wide = r.width() >= 760.0;
        let m = if wide { 26.0 } else { 16.0 };
        // below: the hint, and the buttons beside or under it
        let beside = wide && s.buttons.x > 0.0;
        let text_w = r.width() - 2.0 * m - if beside { s.buttons.x + 2.0 * m + 4.0 } else { 0.0 };
        let hint = words(p, s.hint, if wide { 23.0 } else { 19.0 }, vec2(text_w, 90.0), font, th.text);
        let under = if beside || s.buttons.y == 0.0 { 0.0 } else { s.buttons.y + 14.0 };
        let foot = (hint.size().y + under + 2.0 * m).max(if beside { s.buttons.y + 2.0 * m } else { 0.0 });
        let top = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - foot - 4.0));
        let low = Rect::from_min_max(pos2(r.left(), top.bottom() + 4.0), r.max);
        p.rect_filled(top, 0.0, th.primary);
        bands(p, top, shade(th));
        let col = over(th);

        // a slanted bar per step, a few of them lit and on the move
        let gauge = Rect::from_min_max(pos2(top.left() + m, top.bottom() - m - 26.0), pos2(top.left() + if wide { top.width() * 0.44 } else { top.width() - m }, top.bottom() - m));
        let n = (gauge.width() / 23.0).max(6.0) as usize;
        let step = gauge.width() / n as f32;
        let first = (s.now * 9.0) as usize % n;
        for k in 0..n {
            let x = gauge.left() + k as f32 * step;
            let lean = step * 0.45;
            let on = s.found || s.searching && (k + n - first) % n < 5;
            let pts = vec![pos2(x + lean, gauge.top()), pos2(x + lean + step * 0.6, gauge.top()), pos2(x + step * 0.6, gauge.bottom()), pos2(x, gauge.bottom())];
            p.add(Shape::convex_polygon(pts, if on { col } else { col.gamma_multiply(0.2) }, Stroke::NONE));
        }

        let room = Rect::from_min_max(top.min + Vec2::splat(m), pos2(top.right() - m, gauge.top() - 16.0));
        let area = if wide { vec2(room.width() * 0.52, room.height()) } else { vec2(room.width(), room.height() * 0.5) };
        let (rows, size) = stacked(p, s.title, 170.0, area, 0.88);
        for (k, row) in rows.iter().enumerate() {
            based(p, room.left(), room.top() + size * (0.74 + 0.88 * k as f32), -1, row, size, area.x, display, col);
        }
        let text_h = size * 0.88 * rows.len() as f32;
        let place = if wide { Rect::from_min_max(pos2(room.left() + area.x + m, top.top() + m), top.max - Vec2::splat(m)) } else { Rect::from_min_max(room.min + vec2(0.0, text_h + 10.0), room.max) };
        let side = place.width().min(place.height()) * if wide { 1.15 } else { 1.0 };
        if side > 60.0 {
            icon_turned(p, icons::ship(false), Vec2::splat(side), Rect::from_center_size(place.center(), Vec2::splat(side)), col, 0.0, place.center());
        }

        p.rect_filled(low, 0.0, th.panel);
        let y = if beside { low.center().y - hint.size().y / 2.0 } else { low.top() + m };
        let below = y + hint.size().y + 14.0;
        p.galley(pos2(low.left() + m, y), hint, th.text);
        if beside {
            let x = low.right() - m - s.buttons.x;
            p.rect_filled(Rect::from_min_size(pos2(x - m - 4.0, low.top()), vec2(4.0, low.height())), 0.0, th.bg);
            return Rect::from_min_size(pos2(x, low.center().y - s.buttons.y / 2.0), s.buttons);
        }
        Rect::from_min_size(pos2(low.left() + m, below), s.buttons)
    }

    fn missile(&self, p: &Painter, _window: Rect, band: Rect, a: &Alarm, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).0;
        let ink = Theme::over(col);
        p.rect_filled(band, 0.0, Color32::WHITE);
        let r = Rect::from_min_max(band.min + vec2(0.0, 5.0), band.max);
        p.rect_filled(r, 0.0, col);
        stripes(p, r, 54.0, Color32::BLACK.gamma_multiply(0.15), (a.now * 0.3).fract() as f32);
        let (main, side) = parts::alarm_parts(r, a, 30.0);
        parts::call(p, main, a, r.height() * 1.05, ink);
        if let Some(side) = side {
            p.rect_filled(side, 0.0, th.bg);
            parts::rounds(p, side.shrink2(vec2(16.0, 3.0)), a, 32.0, th.text, Color32::WHITE, th, display);
        }
    }

    fn hit_edge(&self, p: &Painter, window: Rect, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).1;
        p.rect_stroke(window, 0.0, Stroke::new(11.0, col), StrokeKind::Inside);
        let cut = (window.width().min(window.height()) * 0.12).min(90.0);
        for (c, x, y) in [(window.left_top(), 1.0, 1.0), (window.right_top(), -1.0, 1.0), (window.right_bottom(), -1.0, -1.0), (window.left_bottom(), 1.0, -1.0)] {
            p.add(Shape::convex_polygon(vec![c, c + vec2(x * cut, 0.0), c + vec2(0.0, y * cut)], col, Stroke::NONE));
        }
    }

    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).1;
        let lean = r.height() * 0.22;
        let pts = vec![r.left_top() + vec2(lean, 0.0), r.right_top(), r.right_bottom() - vec2(lean, 0.0), r.left_bottom()];
        p.add(Shape::convex_polygon(pts, col, Stroke::new(4.0, th.bg)));
        text_in(p, r.center(), Align2::CENTER_CENTER, word, r.height() * 1.05, r.width() * 0.8, display, Theme::over(col));
    }

    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme) {
        match t.look {
            Look::Instrument(Widget::Warnings) => lamps(p, t.rect, d, th),
            Look::Instrument(Widget::Mission) => mission_card(p, t, d, th),
            Look::Instrument(Widget::Quantum) => quantum(p, t, d, th),
            Look::Instrument(w) => {
                p.rect_filled(t.rect, 0.0, th.panel);
                let r = t.rect.shrink(12.0);
                p.text(r.left_top(), Align2::LEFT_TOP, th.label(&t.label), font(15.0), th.ink);
                classic::instrument(w, p, Rect::from_min_max(r.min + vec2(0.0, 20.0), r.max), d, th, t.unit, &t.keys);
            }
            _ => {
                let ink = paint(p, t, th);
                let k = (t.rect.height() / 74.0).clamp(0.8, 1.35);
                if t.rect.height() >= 100.0 && t.action.is_some() && !t.card && !t.value.contains('\n') {
                    poster(p, t, &ink, th);
                } else {
                    parts::key(p, t, t.rect.shrink2(vec2(12.0, 5.0)), &ink, 15.0 * k, 28.0 * k, th);
                }
                parts::level(p, t, th.primary);
                if t.fav {
                    star(p, t.rect.right_top() + vec2(-14.0, 14.0), 7.0, ink.value);
                }
            }
        }
    }

    /// A slab in the maker's colour sweeps off the new page.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
        let lean = r.height() * 0.35;
        // it stands for a moment, then goes
        let go = ease(((k - 0.35) / 0.65).clamp(0.0, 1.0));
        let x = r.left() - lean + (r.width() + 2.0 * lean) * go;
        let slab = |x: f32, col| {
            let right = r.right() + lean * 2.0;
            p.add(Shape::convex_polygon(vec![pos2(x + lean, r.top()), pos2(right, r.top()), pos2(right, r.bottom()), pos2(x, r.bottom())], col, Stroke::NONE));
        };
        slab(x - r.width() * 0.09, th.panel);
        slab(x, th.primary);
        let a = 1.0 - (go * 2.2).min(1.0);
        if a > 0.0 {
            let size = (r.width() / 5.0).clamp(40.0, 130.0);
            based(p, r.left() + 24.0, r.center().y + size * 0.35, -1, label, size, r.width() - 48.0, display, over(th).gamma_multiply(a));
        }
    }
}

/// The tile's surface; returns the colours that read on it.
fn paint(p: &Painter, t: &TileView, th: &Theme) -> Ink {
    let r = t.rect;
    if t.action.is_none() {
        p.rect_filled(r, 0.0, th.panel);
        return Ink { label: th.ink, value: th.text, icon: if t.ring.is_some() { th.primary } else { Color32::TRANSPARENT }, glow: Color32::TRANSPARENT };
    }
    let (fill, col) = if t.busy.is_some() || t.ignition.is_some() {
        (th.warn, over_warn(th))
    } else if t.powered || t.danger {
        (RED, Color32::WHITE)
    } else {
        let on = if t.fav { 1.0 } else { t.on };
        (bare(th).lerp_to_gamma(th.primary, on), if on > 0.5 { over(th) } else { th.text })
    };
    // a press lights the whole key
    let fill = fill.lerp_to_gamma(th.text, if t.hovered { 0.1 } else { 0.0 } * (1.0 - t.press) + t.press);
    let col = if t.press > 0.5 { th.panel } else { col };
    p.rect_filled(r, 0.0, fill);
    if t.busy.is_some() || t.ignition.is_some() {
        // by the clock: `since` is endless for a plain key and for a value that never changed, which gave no stripes
        stripes(p, r, 22.0, Color32::BLACK.gamma_multiply(0.1), (p.ctx().input(|i| i.time) * 0.8).fract() as f32);
        if let Some((k, _)) = t.ignition {
            p.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 8.0), pos2(r.left() + r.width() * k, r.bottom())), 0.0, col);
        }
    } else if (t.powered || t.danger) && t.press < 0.5 {
        stripes(p, r, 22.0, Color32::BLACK.gamma_multiply(0.16), 0.0);
    }
    hold_fill(p, &outline(r, Corner::Round(0.0)), t, th);
    let quiet = if t.on > 0.5 || t.press > 0.5 || col != th.text { col } else { th.ink };
    Ink { label: col, value: col, icon: quiet, glow: th.text }
}

fn over_warn(th: &Theme) -> Color32 {
    Theme::over(th.warn)
}

/// A large key: name on top, the state or the name as big as it fits at the bottom.
fn poster(p: &Painter, t: &TileView, ink: &Ink, th: &Theme) {
    let r = t.rect.shrink2(vec2(12.0, 10.0));
    let small = (r.height() * 0.2).clamp(17.0, 30.0);
    let side = (r.height() * 0.42).min(r.width() * 0.36);
    let word_h = r.height() - small * 1.35;
    if t.icon.is_some() && (t.look == Look::Button || t.figure()) {
        // the star of a favourite sits in the corner
        let right = r.right() - if t.fav { 14.0 } else { 0.0 };
        t.paint_icon(p, Rect::from_min_size(pos2(right - side, r.top()), vec2(side, side)), 0.0, ink.icon, ink.glow);
    }
    if t.look == Look::Button {
        let (label, col) = button_text(t, ink, th);
        let size = (r.height() * 0.42).min(r.width() * 0.32).min(72.0);
        let (rows, size) = stacked(p, &label, size, vec2(r.width(), r.height() - side * 0.9), 0.9);
        for (k, row) in rows.iter().rev().enumerate() {
            based(p, r.left(), r.bottom() - k as f32 * size * 0.9, -1, row, size, r.width(), display, col);
        }
        return;
    }
    text_in(p, r.left_top() - vec2(0.0, 4.0), Align2::LEFT_TOP, &th.label(&t.label), small, r.width(), display, ink.label);
    let first = t.value.split('\n').next().unwrap_or_default();
    let first = if t.word { th.word(first) } else { first.to_owned() };
    based(p, r.left(), r.bottom(), -1, &first, (word_h * 1.18).min(r.width() * 0.8), r.width(), display, ink.value.gamma_multiply(0.2 + 0.8 * ease(t.since / 0.3)));
}

fn lamps(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(lamps) = d.lamps() else { return };
    for (name, lamp, c) in parts::lamp_cells(lamps, r, 4.0, 480.0) {
        let (fill, col) = match lamp {
            Lamp::Major => (RED, Color32::WHITE),
            Lamp::Minor => (th.warn, over_warn(th)),
            Lamp::Nominal => (th.panel, th.ink),
            Lamp::Dark => (th.bg, legible(th.panel.lerp_to_gamma(th.ink, 0.6), th.text, &[th.bg], 4.6)),
        };
        p.rect_filled(c, 0.0, fill);
        text_in(p, c.center(), Align2::CENTER_CENTER, name, 19.0, c.width() - 8.0, display, col);
    }
}

fn quantum(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let Some(q) = d.quantum() else { return };
    let off = q.tone == Tone::Muted;
    let warn = q.tone == Tone::Warn;
    let fill = if off { bare(th) } else if warn { th.warn } else { th.text };
    let col = if off { th.text } else if warn { over_warn(th) } else { th.panel };
    let fill = fill.lerp_to_gamma(th.primary, 0.5 * t.press + if t.hovered { 0.1 } else { 0.0 });
    p.rect_filled(t.rect, 0.0, fill);
    if warn {
        stripes(p, t.rect, 22.0, Color32::BLACK.gamma_multiply(0.1), (d.now * 0.8).fract() as f32);
    }
    let r = t.rect.shrink2(vec2(12.0, 5.0));
    let k = (t.rect.height() / 74.0).clamp(0.8, 1.35);
    let right: Vec<String> = [q.distance_m.map(crate::pages::distance), q.eta_s.map(crate::pages::span)].into_iter().flatten().collect();
    let right_w = if right.is_empty() { 0.0 } else { (r.width() * 0.34).min(110.0 * k) };
    let w = r.width() - right_w - 8.0;
    let word = th.word(tr(q.word));
    let (small, big) = match &q.destination {
        Some(to) => (format!("{} · {word}", th.label(tr("Quantum"))), to.to_uppercase()),
        None => (th.label(tr("Quantum")), word),
    };
    let y = r.center().y - 4.0;
    based(p, r.left(), y - 8.0 * k, -1, &small, 15.0 * k, w, font, col);
    based(p, r.left(), y + 19.0 * k, -1, &big, 28.0 * k, w, display, col);
    for (i, text) in right.iter().enumerate() {
        let y = if right.len() == 1 { y + 10.0 * k } else { y - 5.0 * k + i as f32 * 24.0 * k };
        based(p, r.right(), y, 1, text, 24.0 * k, right_w, display, col);
    }
    // spool-up and calibration fill the lower edge, one after the other
    let half = t.rect.width() / 2.0;
    for (i, v) in [q.spool, q.calibration].into_iter().enumerate() {
        let x = t.rect.left() + i as f32 * half;
        let bar = Rect::from_min_size(pos2(x, t.rect.bottom() - 7.0), vec2(half * v.clamp(0.0, 1.0), 7.0));
        p.rect_filled(bar, 0.0, if off || warn { col } else { shade(th).lerp_to_gamma(th.panel, 0.3 * i as f32) });
    }
}

/// A level as a block that is filled from below; the number turns dark where the paint covers it.
/// Low levels stand in warning yellow, critical ones have their whole header in it.
#[allow(clippy::too_many_arguments)]
fn level(p: &Painter, r: Rect, name: &str, note: Option<&str>, held: bool, v: f32, th: &Theme) {
    let tone = level_tone(v);
    let low = tone != Tone::Normal;
    let head = Rect::from_min_size(r.min, vec2(r.width(), (r.height() * 0.21).clamp(19.0, 32.0)));
    let crit = tone == Tone::Alert;
    p.rect_filled(head, 0.0, if crit { th.warn } else { th.panel });
    let size = head.height() * 0.78;
    let col = if crit { over_warn(th) } else if low { th.warn } else { th.text };
    let room = head.width() - 12.0;
    let mark = size * 0.32;
    // a time left too small to read is left out
    let note = note.filter(|n| fitted(p, n, size * 0.8, room * 0.52 - 4.0, font) >= MIN_TEXT);
    let note_w = if held { 2.0 * mark + 5.0 } else { note.map_or(0.0, |_| room * 0.52) };
    if held {
        remembered(p, pos2(head.right() - 6.0 - mark, head.center().y), mark, col);
    }
    text_in(p, pos2(head.left() + 6.0, head.center().y), Align2::LEFT_CENTER, &th.label(name), size, room - note_w, display, col);
    if let Some(note) = note {
        text_in(p, pos2(head.right() - 6.0, head.center().y), Align2::RIGHT_CENTER, note, size * 0.8, note_w - 4.0, font, col);
    }
    let body = Rect::from_min_max(pos2(r.left(), head.bottom()), r.max);
    p.rect_filled(body, 0.0, bare(th));
    let paint = if low { th.warn } else { th.primary };
    let full = Rect::from_min_max(pos2(r.left(), body.bottom() - body.height() * v.clamp(0.0, 1.0)), r.max);
    p.rect_filled(full, 0.0, paint);
    let text = format!("{:.0}", v * 100.0);
    let size = (body.height() * 0.76).min(r.width() * 0.86);
    for (clip, col) in [(Rect::from_min_max(body.min, full.right_top()), if low { th.warn } else { th.text }), (full, Theme::over(paint))] {
        let p = p.with_clip_rect(clip.intersect(p.clip_rect()));
        based(&p, r.left() + 7.0, r.bottom() - body.height() * 0.12, -1, &text, size, r.width() - 14.0, display, col);
    }
}

/// The quantum drive spooling up: a block that fills from the left, with the slant of the bands.
fn drive(p: &Painter, r: Rect, s: &Charge, fade: f32, th: &Theme) {
    p.rect_filled(r, 0.0, bare(th));
    if fade <= 0.0 {
        return;
    }
    let paint = th.text.lerp_to_gamma(th.accent, s.flash);
    let (h, lean) = (r.height(), r.height() * 0.35);
    let edge = r.left() + (r.width() + lean) * s.level;
    p.add(Shape::convex_polygon(vec![r.left_top(), pos2(edge, r.top()), pos2(edge - lean, r.bottom()), pos2(r.left() - lean, r.bottom())], paint.gamma_multiply(fade), Stroke::NONE));
    let text = |p: &Painter, col: Color32| {
        let col = col.gamma_multiply(fade);
        text_in(p, r.left_top() + vec2(10.0, 7.0), Align2::LEFT_TOP, &th.label(tr("Quantum drive")), h * 0.2, r.width() - 20.0, display, col);
        based(p, r.left() + 10.0, r.bottom() - h * 0.12, -1, &th.word(&s.text()), h * 0.62, r.width() - 20.0, display, col);
    };
    if s.ready {
        return text(p, Theme::over(paint));
    }
    // dark where the paint covers it: in strips, because what cuts off a text is never slanted
    let n = (h / 3.0).ceil();
    for i in 0..n as usize {
        let (y0, y1) = (r.top() + h * i as f32 / n, r.top() + h * (i + 1) as f32 / n);
        let x = (edge - lean * (i as f32 + 0.5) / n).max(r.left());
        for (clip, col) in [(Rect::from_min_max(pos2(r.left(), y0), pos2(x, y1)), Theme::over(paint)), (Rect::from_min_max(pos2(x, y0), pos2(r.right(), y1)), th.text)] {
            let clip = clip.intersect(p.clip_rect());
            if clip.is_positive() {
                text(&p.with_clip_rect(clip), col);
            }
        }
    }
}

/// Speed as large as it gets; shields, hull and tanks as filled blocks below.
fn flight(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(f) = d.flight() else { return };
    let low = (r.height() * 0.3).clamp(88.0, 150.0);
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - low - 4.0));
    let (w, h) = (top.width(), top.height());
    let col = over(th);
    p.rect_filled(top, 0.0, th.primary);
    bands(p, top, shade(th));
    let m = 14.0;

    // the gauge at the foot: a slanted bar per step, or the word that matters more
    let foot = h * 0.13;
    let gauge = Rect::from_min_max(pos2(top.left() + m, top.bottom() - foot - m), pos2(top.right() - m, top.bottom() - m));
    let word = if f.stall { Some("STALL") } else { f.landed.then_some("Landed") };
    if let Some(word) = word {
        let fill = if f.stall { th.warn } else { col };
        p.rect_filled(gauge, 0.0, fill);
        text_in(p, gauge.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &th.word(tr(word)), foot * 0.9, gauge.width() - 20.0, display, if f.stall { over_warn(th) } else { th.primary });
    } else {
        let n = (gauge.width() / 24.0) as usize;
        let step = gauge.width() / n as f32;
        let lean = step * 0.45;
        let lit = (f.speed / f.max * n as f32).round() as usize;
        for k in 0..n {
            let x = gauge.left() + k as f32 * step;
            let pts = vec![pos2(x + lean, gauge.top()), pos2(x + lean + step * 0.6, gauge.top()), pos2(x + step * 0.6, gauge.bottom()), pos2(x, gauge.bottom())];
            let on = k < lit || f.quantum.is_some();
            p.add(Shape::convex_polygon(pts, if on { col } else { col.gamma_multiply(0.2) }, Stroke::NONE));
        }
    }

    let (n, unit) = match f.quantum {
        Some(v) => {
            let (n, u) = split_distance(v);
            (n, format!("{u}/s"))
        }
        None => (format!("{:.0}", f.speed), "m/s".to_owned()),
    };
    let base = gauge.top() - h * 0.07;
    let speed = based(p, top.left() + m - 4.0, base, -1, &n, (base - top.top()) * 1.32, w * 0.5, display, col);
    let unit = based(p, speed.right() + 8.0, base, -1, &unit, h * 0.13, w * 0.14, display, col);

    // right: heading, then what the flight computer knows
    let x = top.right() - m;
    let room = x - unit.right().max(top.left() + w * 0.52) - 6.0;
    let mut y;
    if f.space {
        let place = d.place().map(|p| p.names.join(" › ")).unwrap_or_default();
        let (rows, size) = stacked(p, &place.to_uppercase(), h * 0.2, vec2(w * 0.42, h * 0.42), 0.9);
        y = top.top() + m;
        for row in &rows {
            y += size * 0.9;
            based(p, x, y, 1, row, size, w * 0.42, display, col);
        }
        y += h * 0.06;
    } else {
        y = top.top() + m + h * 0.255;
        let deg = based(p, x, y, 1, &crate::pages::bearing(f.heading), h * 0.355, w * 0.4, display, col);
        let main = ((f.heading / 90.0).round() as i32 * 90, (f.heading / 90.0).fract().min(1.0 - (f.heading / 90.0).fract()) < 0.25);
        if main.1 && deg.left() - unit.right() > h * 0.16 {
            based(p, deg.left() - 10.0, y, 1, heading_name(main.0), h * 0.16, h * 0.16, display, col);
        }
    }
    let mut rows: Vec<(String, bool)> = Vec::new();
    if let Some(alt) = f.altitude.filter(|_| !f.space && !f.ground) {
        rows.push((crate::pages::distance(alt as f64), true));
        if let Some(radar) = f.radar {
            rows.push((format!("{} {}", th.label(tr("Radar")), crate::pages::distance(radar as f64)), false));
        }
        rows.push((format!("{} {}", th.label(tr("Climb")), crate::pages::climb(f.climb)), false));
    }
    if let Some((g, max)) = f.g {
        rows.push((format!("{} G, max {}", crate::pages::g_load(g), crate::pages::g_load(max)), false));
    }
    if let Some(air) = f.air.filter(|_| !f.ground) {
        rows.push((format!("{} {}", th.label(tr("Air")), crate::pages::air(air)), false));
    }
    if let Some((mode, moving)) = &f.mode {
        rows.push((format!("{}{}", tr(mode), if *moving { " …" } else { "" }), false));
    }
    let units: f32 = rows.iter().map(|r| if r.1 { 1.8 } else { 1.0 }).sum();
    let line = ((base - y - 2.0) / units.max(1.0)).min(h * 0.105);
    for (text, big) in rows {
        y += line * if big { 1.8 } else { 1.0 };
        based(p, x, y, 1, &text, line * if big { 1.75 } else { 0.98 }, room, if big { display } else { font }, col);
    }

    // the levels, with a wider joint between hull and tanks
    let mut hull: Vec<(&str, Option<String>, bool, f32)> = Vec::new();
    let mut faces = 0;
    if let Some(s) = d.shields() {
        let names: &[&str] = match s.faces.len() {
            1 => &["Shield"],
            2 => &["Front", "Back"],
            _ => &["Front", "Back", "Left", "Right"],
        };
        hull.extend(names.iter().zip(&s.faces).map(|(n, v)| (*n, None, false, *v)));
        faces = hull.len();
        hull.extend(s.hull.map(|h| ("Hull", None, false, h)));
    }
    // in NAV the bars of the shields run out and join to one for the quantum drive; then it slides shut and the
    // others take its room, and back
    let shields = d.shields();
    let parts::Around { ring: open, join, charge, .. } = parts::around(p, shields.as_ref());
    let tanks: Vec<_> = d.fuel().into_iter().map(|t| (t.name, t.left, t.held, t.level)).collect();
    let n = hull.len() + tanks.len();
    if n == 0 {
        return;
    }
    let joint = if hull.is_empty() || tanks.is_empty() { 0.0 } else { 8.0 };
    // a bar of the shields counts for as much as it is open
    let wide = faces as f32 + (faces.max(3) - faces) as f32 * join;
    let units = (n - faces) as f32 + wide * open;
    let bw = (r.width() - joint - 4.0 * (units - 1.0)) / units;
    let split = hull.len();
    let mut x = r.left();
    if open > 0.0 && wide > 0.0 {
        let all = Rect::from_min_size(pos2(x, r.bottom() - low), vec2((bw + 4.0) * wide - 4.0, low));
        // what is written on it is cut off, not squeezed
        let p = p.with_clip_rect(all.with_max_x(x + all.width() * open).intersect(p.clip_rect()));
        if join < 1.0 {
            let part = (all.width() + 4.0) / faces as f32;
            for (i, (name, note, held, v)) in hull.iter().take(faces).enumerate() {
                level(&p, Rect::from_min_size(all.min + vec2(i as f32 * part, 0.0), vec2(part - 4.0, low)), tr(name), note.as_deref(), *held, *v, th);
            }
        }
        // their ground rises over joints and names
        if let Some(sh) = shields.filter(|_| join > 0.0) {
            drive(&p.with_clip_rect(all.with_min_y(all.bottom() - low * join).intersect(p.clip_rect())), all, &sh.charge, charge, th);
        }
        x += (bw + 4.0) * wide * open;
    }
    for (k, (name, note, held, v)) in hull.into_iter().chain(tanks).enumerate().skip(faces) {
        x += if k == split { joint } else { 0.0 };
        let at = Rect::from_min_size(pos2(x, r.bottom() - low), vec2(bw, low));
        level(p, at, tr(name), note.as_deref(), held, v, th);
        x += bw + 4.0;
    }
}

/// The ship (or the rover) heads out of the picture beside its name; hull and systems below.
fn ship(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let sys_h = 34.0;
    let hull_h = (r.height() * 0.14).clamp(34.0, 50.0);
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - sys_h - hull_h - 4.0));
    p.rect_filled(top, 0.0, th.panel);
    bands(p, top, bare(th));
    let (w, h) = (top.width(), top.height());
    {
        let p = p.with_clip_rect(top.intersect(p.clip_rect()));
        // its tail ends 49 units from the right edge: the name's column stays clear of it
        let s = (h / 34.0).min((w * 0.64 - 20.0) / 49.0);
        let c = pos2(top.right() - 25.0 * s, top.center().y);
        if d.ground() {
            parts::vehicle(d)(&p, c, parts::SHIP_LEN * s, Vec2::RIGHT, th.primary, th.panel, Stroke::new(1.5, th.panel));
        } else {
            // from its side and above, on its way out of the picture
            let view = View { turn: std::f32::consts::FRAC_PI_2, pitch: 0.55 };
            let room = Rect::from_min_max(pos2(top.left() + w * 0.4, top.top() + h * 0.05), pos2(top.right() - w * 0.015, top.bottom() - h * 0.05));
            let paint = Paint { dark: th.primary.lerp_to_gamma(Color32::BLACK, 0.62), light: th.primary.lerp_to_gamma(Color32::WHITE, 0.35), line: th.primary.lerp_to_gamma(Color32::BLACK, 0.8) };
            parts::craft(&p, room, d, paint, view, Some((paint.light, parts::Reach::Rect(top.with_min_x(top.left() + w * 0.38)))), || icon_turned(&p, icons::ship(d.industrial()), ship_rect(c, s).size(), ship_rect(c, s), th.primary, std::f32::consts::FRAC_PI_2, c));
        }
    }
    if let Some((name, maker)) = d.vehicle() {
        let area = vec2(w * 0.36, h * 0.72);
        let (rows, size) = stacked(p, &name.to_uppercase(), h * 0.42, area, 0.84);
        let mut y = top.top() + 8.0;
        for row in &rows {
            y += size * 0.84;
            based(p, top.left() + 12.0, y, -1, row, size, area.x, display, th.text);
        }
        based(p, top.left() + 13.0, top.bottom() - 14.0, -1, &maker.to_uppercase(), (h * 0.12).clamp(15.0, 27.0), area.x, display, th.ink);
    }
    let bar = Rect::from_min_size(top.left_bottom(), vec2(r.width(), hull_h));
    p.rect_filled(bar, 0.0, bare(th));
    if let Some(v) = d.shields().and_then(|s| s.hull) {
        let paint = if level_tone(v) == Tone::Normal { th.text } else { th.warn };
        let full = Rect::from_min_size(bar.min, vec2(bar.width() * v.clamp(0.0, 1.0), bar.height()));
        p.rect_filled(full, 0.0, paint);
        let text = format!("{} {:.0} %", th.label(tr("Hull")), v * 100.0);
        let rest = Rect::from_min_max(full.right_top(), bar.max);
        for (clip, col) in [(full, Theme::over(paint)), (rest, paint)] {
            let p = p.with_clip_rect(clip.intersect(p.clip_rect()));
            based(&p, bar.left() + 13.0, bar.center().y + hull_h * 0.27, -1, &text, hull_h * 0.76, bar.width(), display, col);
        }
    }
    if let Some(pw) = d.power() {
        let n = pw.lamps.len().max(1) as f32;
        let cell = (r.width() - 4.0 * (n - 1.0)) / n;
        for (k, (name, on)) in pw.lamps.iter().enumerate() {
            let c = Rect::from_min_size(pos2(r.left() + k as f32 * (cell + 4.0), r.bottom() - sys_h), vec2(cell, sys_h));
            p.rect_filled(c, 0.0, if *on { th.primary } else { th.off });
            let col = if *on { over(th) } else { Theme::over(th.off) };
            let state = th.word(tr(if *on { "On" } else { "Off" }));
            let sw = p.layout_no_wrap(state.clone(), display(20.0), col).size().x;
            text_in(p, pos2(c.left() + 12.0, c.center().y), Align2::LEFT_CENTER, &parts::system_in(p, name, 20.0, cell - 34.0 - sw, display, |s| th.label(s)), 20.0, cell - 34.0 - sw, display, col);
            p.text(pos2(c.right() - 12.0, c.center().y), Align2::RIGHT_CENTER, state, display(20.0), col);
        }
    }
}

/// The selected group's number over everything; its guns as painted bars.
fn guns(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(w) = d.weapons() else { return };
    let left = Rect::from_min_size(r.min, vec2(r.width() * 0.36, r.height()));
    p.rect_filled(left, 0.0, th.primary);
    bands(p, left, shade(th));
    let col = over(th);
    let foot = (r.height() * 0.11).clamp(20.0, 40.0);
    based(p, left.left() + 14.0, left.top() + foot + 4.0, -1, &th.label(tr("Group")), foot, left.width() - 28.0, display, col);
    based(p, left.left() + 14.0, left.bottom() - 16.0, -1, &w.preset.to_uppercase(), foot, left.width() - 28.0, display, col);
    let num_h = left.height() - 2.0 * foot - 50.0;
    based(p, left.left() + 8.0, left.bottom() - foot - 34.0, -1, &w.group.to_string(), num_h * 1.38, left.width() - 20.0, display, col);

    let right = Rect::from_min_max(pos2(left.right() + 4.0, r.top()), r.max);
    let foot = (r.height() * 0.3).clamp(76.0, 120.0);
    let list_h = right.height() - foot - 4.0;
    let shown = w.guns.len().min((list_h / 30.0) as usize).max(1);
    let row = (list_h + 4.0) / shown as f32;
    for (k, gun) in w.guns.iter().take(shown).enumerate() {
        let c = Rect::from_min_size(right.min + vec2(0.0, k as f32 * row), vec2(right.width(), row - 4.0));
        let loading = gun.powered && !gun.ready;
        let (fill, col) = if loading { (th.warn, over_warn(th)) } else if gun.powered && gun.selected { (th.primary, over(th)) } else { (bare(th), th.text) };
        p.rect_filled(c, 0.0, fill);
        if loading {
            stripes(p, c, 18.0, Color32::BLACK.gamma_multiply(0.1), (d.now * 0.8).fract() as f32);
        }
        let size = (row * 0.5).clamp(16.0, 30.0);
        let word = th.word(tr(if !gun.powered { "Off" } else if loading { "Loading" } else { "Ready" }));
        let ww = p.layout_no_wrap(word.clone(), font(size * 0.7), col).size().x;
        text_in(p, pos2(c.left() + 12.0, c.center().y), Align2::LEFT_CENTER, &gun.name.to_uppercase(), size, c.width() - ww - 34.0, display, col);
        p.text(pos2(c.right() - 12.0, c.center().y), Align2::RIGHT_CENTER, word, font(size * 0.7), col);
    }
    let cell = (right.width() + 4.0) / w.counters.len().max(1) as f32;
    for (k, (name, n)) in w.counters.iter().enumerate() {
        let c = Rect::from_min_size(pos2(right.left() + k as f32 * cell, right.bottom() - foot), vec2(cell - 4.0, foot));
        let few = *n < 5;
        p.rect_filled(c, 0.0, if few { th.warn } else { th.panel });
        let col = if few { over_warn(th) } else { th.text };
        based(p, c.left() + 10.0, c.bottom() - 12.0, -1, &n.to_string(), foot * 0.9, c.width() * 0.5, display, col);
        text_in(p, c.right_top() + vec2(-10.0, 4.0), Align2::RIGHT_TOP, &th.label(tr(name)), foot * 0.22, c.width() * 0.5 - 24.0, display, col);
    }
}

/// The pulse huge, its wave running through it; the body's reserves as blocks.
fn body(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let vitals = d.vitals();
    let low = if vitals.is_empty() { 0.0 } else { (r.height() * 0.42).clamp(100.0, 180.0) };
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - low - 4.0));
    if let Some(pulse) = d.pulse() {
        let (fill, col) = if pulse.high { (RED, Color32::WHITE) } else { (th.primary, over(th)) };
        p.rect_filled(top, 0.0, fill);
        bands(p, top, if pulse.high { RED.lerp_to_gamma(Color32::BLACK, 0.2) } else { shade(th) });
        let base = top.bottom() - top.height() * 0.13;
        let n = based(p, top.left() + 10.0, base, -1, &format!("{:.0}", pulse.bpm), top.height() * 1.1, top.width() * 0.42, display, col);
        let unit = based(p, n.right() + 8.0, base, -1, tr("Pulse, bpm"), (top.height() * 0.15).max(15.0), top.width() * 0.16, display, col);
        let area = Rect::from_min_max(pos2(unit.right() + 16.0, top.top() + 14.0), pos2(top.right() - 14.0, base));
        let secs = area.width() as f64 / 95.0;
        let n = (area.width() / 3.0).max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let back = (n - i) as f64 / n as f64 * secs * pulse.rate;
                let v = heartbeat((pulse.phase - back).rem_euclid(1.0) as f32);
                pos2(area.left() + i as f32 / n as f32 * area.width(), area.bottom() - area.height() * (0.18 + 0.9 * v))
            })
            .collect();
        // flat paint, fading out to the left
        let mut mass = Mesh::default();
        for (i, pt) in pts.iter().enumerate() {
            let ink = col.gamma_multiply(0.05 + 0.9 * i as f32 / pts.len() as f32);
            mass.colored_vertex(*pt, ink);
            mass.colored_vertex(pos2(pt.x, area.bottom()), ink);
            if i > 0 {
                let k = 2 * i as u32;
                mass.add_triangle(k - 2, k - 1, k);
                mass.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(mass));
        parts::trace(p, pts, 2.0, col);
        crate::paint::scrolling(p);
    }
    let bw = (r.width() + 4.0) / vitals.len().max(1) as f32;
    for (k, v) in vitals.iter().enumerate() {
        level(p, Rect::from_min_size(pos2(r.left() + k as f32 * bw, r.bottom() - low), vec2(bw - 4.0, low)), tr(v.name), None, false, v.level, th);
    }
}

fn log(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let row = 38.0;
    let max = ((r.height() + 4.0) / row) as usize;
    let log = d.log(max);
    for k in 0..max {
        let c = Rect::from_min_size(r.min + vec2(0.0, k as f32 * row), vec2(r.width(), row - 4.0));
        let Some(e) = log.get(k) else {
            p.rect_filled(c, 0.0, th.panel.lerp_to_gamma(th.bg, (k as f32 / max as f32).min(1.0)));
            continue;
        };
        p.rect_filled(c, 0.0, if e.notice { th.primary } else { bare(th) });
        let tag = Rect::from_min_size(c.min, vec2(84.0, c.height()));
        p.rect_filled(tag, 0.0, if e.notice { shade(th) } else { th.panel });
        let col = if e.notice { over(th) } else { th.text };
        text_in(p, tag.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, &e.ago, 18.0, 66.0, font, if e.notice { col } else { th.ink });
        let w = c.width() - 110.0;
        text_in(p, pos2(tag.right() + 12.0, c.center().y), Align2::LEFT_CENTER, &cut(p, &e.text.to_uppercase(), 23.0, w, display), 23.0, w, display, col);
    }
    if log.is_empty() {
        text_in(p, r.left_top() + vec2(12.0, 17.0), Align2::LEFT_CENTER, &tr("Nothing happened yet").to_uppercase(), 23.0, r.width() - 24.0, display, th.ink);
    }
}

/// The countdown over everything, the title above it, a block per objective.
fn contract(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(c) = d.contract() else { return };
    let (w, h) = (r.width(), r.height());
    let m = 16.0;
    let head = Rect::from_min_size(r.min, vec2(w, h * 0.36));
    p.rect_filled(head, 0.0, th.panel);
    bands(p, head, bare(th));
    let small = (h * 0.045).clamp(16.0, 28.0);
    let (rows, size) = stacked(p, &c.title.to_uppercase(), (h * 0.15).min(w * 0.14), vec2(w - 2.0 * m, head.height() - small * 1.2 - 34.0), 0.88);
    for (k, row) in rows.iter().enumerate() {
        based(p, head.left() + m, head.top() + 8.0 + (k + 1) as f32 * size * 0.88, -1, row, size, w - 2.0 * m, display, th.text);
    }
    based(p, head.left() + m, head.bottom() - 14.0, -1, &c.giver.to_uppercase(), small, w - 2.0 * m, display, th.ink);

    let foot = if c.total > 0 { (h * 0.16).clamp(52.0, 110.0) } else { 0.0 };
    let todo_h = if c.objective.is_empty() { 0.0 } else { (h * 0.13).clamp(46.0, 84.0) };
    let mid = Rect::from_min_max(pos2(r.left(), head.bottom() + 4.0), pos2(r.right(), r.bottom() - foot - todo_h - if foot > 0.0 { 4.0 } else { 0.0 } - if todo_h > 0.0 { 4.0 } else { 0.0 }));
    let tone = c.time_left().map_or(Tone::Accent, |t| t.1);
    let (fill, col) = match tone {
        Tone::Alert => (RED, Color32::WHITE),
        Tone::Warn => (th.warn, over_warn(th)),
        _ => (th.primary, over(th)),
    };
    p.rect_filled(mid, 0.0, fill);
    bands(p, mid, fill.lerp_to_gamma(th.panel, 0.2));
    if let Some((left, _)) = c.time_left() {
        based(p, mid.left() + m, mid.top() + small + 10.0, -1, &th.label(tr("Time left")), small, w - 2.0 * m, display, col);
        let base = mid.bottom() - mid.height() * 0.1;
        based(p, mid.left() + m - 4.0, base, -1, &left, (base - mid.top() - small - 22.0) * 1.38, w - 2.0 * m, display, col);
    }
    if todo_h > 0.0 {
        let bar = Rect::from_min_size(pos2(r.left(), mid.bottom() + 4.0), vec2(w, todo_h));
        p.rect_filled(bar, 0.0, th.text);
        let g = words(p, &c.objective, todo_h * 0.42, vec2(w - 2.0 * m, todo_h - 8.0), display, th.panel);
        p.galley(pos2(bar.left() + m, bar.center().y - g.size().y / 2.0), g, th.panel);
    }
    if foot > 0.0 {
        let n = c.total.min(12);
        let cell = (w + 4.0) / n as f32;
        for k in 0..n {
            let b = Rect::from_min_size(pos2(r.left() + k as f32 * cell, r.bottom() - foot), vec2(cell - 4.0, foot));
            let done = k * c.total < c.done * n;
            p.rect_filled(b, 0.0, if done { th.primary } else { bare(th) });
            based(p, b.left() + 10.0, b.bottom() - 12.0, -1, &(k * c.total / n + 1).to_string(), foot * 0.6, b.width() - 16.0, display, if done { over(th) } else { th.text });
        }
    }
}

fn mission_card(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let r = t.rect;
    let Some(c) = d.contract() else { return };
    p.rect_filled(r, 0.0, th.panel.lerp_to_gamma(th.primary, t.felt()));
    let mut inner = r.shrink2(vec2(12.0, 6.0));
    if let Some((left, tone)) = c.time_left() {
        let time = Rect::from_min_max(pos2(r.right() - (r.width() * 0.26).min(170.0), r.top()), r.max);
        let (fill, col) = match tone {
            Tone::Alert => (RED, Color32::WHITE),
            Tone::Warn => (th.warn, over_warn(th)),
            _ => (th.text, th.panel),
        };
        p.rect_filled(time, 0.0, fill);
        based(p, time.center().x, time.center().y + r.height() * 0.2, 0, &left, r.height() * 0.58, time.width() - 16.0, display, col);
        inner.max.x = time.left() - 12.0;
    }
    let k = (r.height() / 76.0).clamp(0.85, 1.25);
    let title = if c.total > 0 { format!("{} · {}/{}", c.title, c.done, c.total) } else { c.title.clone() };
    text_in(p, inner.left_top(), Align2::LEFT_TOP, &title.to_uppercase(), 25.0 * k, inner.width(), display, th.text);
    let g = lines(p, &c.objective, 16.0 * k, th.ink, inner.width(), 1);
    p.galley(inner.left_top() + vec2(0.0, 33.0 * k), g, th.ink);
}
