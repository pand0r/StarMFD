//! The original look: a head-up display in the maker's colours, a grid of framed tiles.

use eframe::egui::{Align2, Color32, FontId, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, emath::GuiRounding as _, pos2, vec2};

use super::{parts, Alarm, Face, Fonts, Page, Plan, Skin, Tab};
use crate::i18n::{num, tr};
use crate::pages::{air, bearing, climb, distance, span, Kind, Switch, Tile, Widget, POWER_BUTTONS};
use crate::paint::{
    arc, bar, cut, display, ease, fit, fitted, font, glow_arc, icon, left_of, level_col, lines, outline, plate, remembered, sparkline, star, steady, swell, text_in, track, MIN_TEXT,
};
use crate::model::Paint;
use crate::readings::{heartbeat, Data, Hitches, Lamp, Stat};
use crate::theme::{legible, Corner, Theme, Tone};
use crate::tiles::{is_emote, Look, PowerKeys, TileView};

pub struct Classic;

const TILE_MIN_W: f32 = 140.0;
const TILE_MIN_H: f32 = 72.0;
const TILE_MAX_H: f32 = 170.0;
/// Below this cell height the warnings tile is two cells high (see `layout`).
const WARNINGS_TALL_BELOW: f32 = 90.0;
/// Below this cell height the power panel is two cells high.
const POWER_TALL_BELOW: f32 = 110.0;

impl Skin for Classic {
    fn id(&self) -> &'static str {
        "classic"
    }

    fn name(&self) -> &'static str {
        "HUD"
    }

    /// Body font Saira Condensed, display font Orbitron (both OFL, see assets/fonts/OFL.txt).
    fn fonts(&self) -> Fonts {
        Fonts {
            body: Face { name: "saira", bytes: include_bytes!("../../assets/fonts/SairaCondensed-SemiBold.ttf"), weight: None },
            display: Face { name: "orbitron", bytes: include_bytes!("../../assets/fonts/Orbitron-Medium.ttf"), weight: None },
            matrix: None,
        }
    }

    fn dress(&self, maker: Theme) -> Theme {
        maker
    }

    /// A grid of equal cells that fills the page.
    fn layout(&self, page: Page, th: &Theme) -> Plan {
        let Page { mut tiles, room, .. } = page;
        let cols = ((room.x + th.gap) / (TILE_MIN_W + th.gap)).floor().max(1.0) as usize;
        let place = |tiles: &[Tile]| {
            let cells = pack(tiles, cols);
            let rows = cells.iter().zip(tiles).map(|((_, r), t)| r + t.h as usize).max().unwrap_or(1);
            let cell_h = ((room.y - th.gap * (rows - 1) as f32) / rows as f32).clamp(TILE_MIN_H, TILE_MAX_H);
            (cells, rows, cell_h)
        };
        let (mut cells, mut rows, mut cell_h) = place(&tiles);
        // Two rows of warning lamps in one low cell leave no room for readable names: on a cramped
        // page the warnings tile takes a second row (the page scrolls there anyway).
        // The power panel's buttons need about a finger's height: it grows the same way, a little earlier.
        let grows = |t: &Tile| match t.kind {
            Kind::Widget(Widget::Warnings) => cell_h < WARNINGS_TALL_BELOW,
            Kind::Widget(Widget::Power) => cell_h < POWER_TALL_BELOW,
            _ => false,
        };
        if tiles.iter().any(grows) {
            let tall: Vec<bool> = tiles.iter().map(grows).collect();
            for (t, _) in tiles.iter_mut().zip(tall).filter(|(_, tall)| *tall) {
                t.h = 2;
            }
            (cells, rows, cell_h) = place(&tiles);
        }
        let cell_w = (room.x - th.gap * (cols - 1) as f32) / cols as f32;
        let tiles = tiles
            .into_iter()
            .zip(cells)
            .map(|(t, (c, r))| {
                let (sw, sh) = ((t.w as usize).min(cols), t.h as usize);
                let at = pos2(c as f32 * (cell_w + th.gap), r as f32 * (cell_h + th.gap));
                let size = vec2(cell_w * sw as f32 + th.gap * (sw - 1) as f32, cell_h * sh as f32 + th.gap * (sh - 1) as f32);
                (t, Rect::from_min_size(at, size))
            })
            .collect();
        Plan { height: rows as f32 * cell_h + (rows - 1) as f32 * th.gap, tiles, unit: Some(cell_h), ..Default::default() }
    }

    fn pattern(&self, p: &Painter, r: Rect, th: &Theme) {
        hud_grid(p, r, th.primary);
    }

    fn panel(&self, p: &Painter, r: Rect, first: bool, th: &Theme) {
        if !first {
            let x = r.left() - th.gap * 2.0;
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, th.primary.gamma_multiply(0.3)));
        }
    }

    fn tabs(&self, p: &Painter, tabs: &[Tab], x: f32, th: &Theme) {
        // one size for all names: the longest sets it
        let fits = |most: f32, face| tabs.iter().fold(most, |size, t| fitted(p, &th.word(&t.text), size, t.rect.width() - 16.0, face));
        // five tabs on a phone: the narrow body font stays readable where the wide one would not
        let (size, face): (f32, fn(f32) -> FontId) = match fits(14.0, display) {
            size if size >= MIN_TEXT => (size, display),
            _ => (fits(15.0, font), font),
        };
        for t in tabs {
            let fill = th.panel.lerp_to_gamma(th.primary, 0.3 * t.on);
            frame_shape(p, t.rect, th, fill, th.primary.gamma_multiply(0.4 + 0.6 * t.on), t.on);
            // five tabs in a narrow panel (debug page on): the names shrink instead of touching the frame
            let col = th.text.lerp_to_gamma(th.accent, t.on);
            text_in(p, t.rect.center(), Align2::CENTER_CENTER, &th.word(&t.text), size, t.rect.width() - 16.0, face, col);
        }
        // underline glides to the active tab
        let Some(first) = tabs.first().map(|t| t.rect) else { return };
        let left = first.left() + x * (first.width() + th.gap) + first.width() * 0.2;
        let bar = Rect::from_min_max(pos2(left, first.bottom() - 3.0), pos2(left + first.width() * 0.6, first.bottom() - 1.0));
        p.rect_filled(bar.expand(2.0), 2.0, th.accent.gamma_multiply(0.25));
        p.rect_filled(bar, 1.0, th.accent);
    }

    /// In the tiles' frame style.
    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme) {
        let lift = if hovered { 0.2 } else { 0.08 } + 0.4 * press;
        let (fill, edge) = if strong {
            (th.accent.lerp_to_gamma(th.text, lift), th.accent)
        } else {
            (th.panel.lerp_to_gamma(th.primary, lift), th.primary.gamma_multiply(0.8))
        };
        frame_shape(p, r, th, fill, edge, press);
    }

    fn strong_ink(&self, th: &Theme) -> Color32 {
        th.bg
    }

    fn power_panel(&self) -> bool {
        true
    }

    fn power_zones(&self, t: &Tile, r: Rect, unit: f32) -> Option<[Rect; 4]> {
        matches!(t.kind, Kind::Widget(Widget::Power)).then(|| power_layout(body_of(r, unit).2, unit).keys)
    }

    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme) {
        tile(p, t, d, th);
    }

    // the tiles dim their own colours
    fn missile(&self, p: &Painter, window: Rect, band: Rect, a: &Alarm, th: &Theme) {
        let col = parts::danger(th, th.alert, th.warn).0;
        let beat = parts::beat(a.now);
        parts::edge_glow(p, window, 46.0, col.gamma_multiply(0.5 * beat));
        p.rect_stroke(window, 0.0, Stroke::new(3.0, col.gamma_multiply(beat)), StrokeKind::Inside);
        p.rect_filled(band, 0.0, th.bg);
        let r = band.shrink(5.0);
        let ink = screen_plate(p, r, 18.0, col, 0.55 * beat, th);
        let (main, side) = parts::alarm_parts(r, a, 30.0);
        let middle = parts::alarm_middle(r, main);
        let ink = if a.hint.is_empty() {
            sweep(p, middle.shrink(3.0), a.now, col);
            ink
        } else {
            // over the whole window beams would run through the word: the plate itself lights up
            let lit = |k: f32| th.bg.lerp_to_gamma(col, 0.3 + 0.5 * k);
            p.add(Shape::convex_polygon(outline(r.shrink(5.0), Corner::Chamfer(15.0)), lit(beat), Stroke::NONE));
            Theme::over(lit(0.78))
        };
        parts::call(p, middle, a, r.height() * 0.68, ink);
        if let Some(side) = side {
            parts::rounds(p, side.shrink2(vec2(14.0, 4.0)), a, 24.0, ink, Color32::WHITE, th, font);
        }
    }

    fn hit_edge(&self, p: &Painter, window: Rect, th: &Theme) {
        let col = parts::danger(th, th.alert, th.warn).1;
        parts::edge_glow(p, window, 70.0, col.gamma_multiply(0.6));
        p.rect_stroke(window, 0.0, Stroke::new(4.0, col), StrokeKind::Inside);
    }

    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, th: &Theme) {
        let ink = screen_plate(p, r, 16.0, parts::danger(th, th.alert, th.warn).1, 0.25, th);
        text_in(p, r.center(), Align2::CENTER_CENTER, word, r.height() * 0.62, r.width() * 0.86, display, ink);
    }

    fn veil(&self, _p: &Painter, _r: Rect, _th: &Theme) {}

    /// MFD reboot: the panel flashes and goes dark, a scan line sweeps down and reveals the new
    /// page, the context name glows in the middle.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        reboot(p, r, th, &th.word(label), k);
    }
}

/// Inside of a tile: the padded rect, the label's size, and what is left below the label.
fn body_of(rect: Rect, h: f32) -> (Rect, f32, Rect) {
    let inner = rect.shrink((h * 0.1).clamp(6.0, 12.0));
    let small = (h * 0.15).clamp(11.0, 18.0);
    (inner, small, Rect::from_min_max(pos2(inner.left(), inner.top() + small + 4.0), inner.max))
}

fn tile(ui: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let (rect, h, now) = (t.rect, t.unit, d.now);
    let fade = |c: Color32| if d.dim { c.gamma_multiply(0.45) } else { c };
    let busy_col = t.busy.map(|tone| th.tone(tone));

    let mut fill = th.panel.lerp_to_gamma(th.primary, 0.28 * t.on);
    let mut edge = th.primary.gamma_multiply(if t.enabled { 0.8 } else { 0.35 }).lerp_to_gamma(th.primary, t.on);
    let mut glow = t.on.max(t.press);
    if let Some(col) = busy_col {
        fill = fill.lerp_to_gamma(col, 0.1);
        edge = col;
        glow = 0.3 + 0.7 * t.blink;
    } else if t.powered {
        edge = th.alert.gamma_multiply(0.7);
    }
    if t.hovered && t.enabled {
        fill = fill.lerp_to_gamma(th.primary, 0.12);
    }
    fill = fill.lerp_to_gamma(th.primary, 0.45 * t.press);
    frame_shape(ui, rect, th, fade(fill), fade(edge), glow);

    let p = &ui.with_clip_rect(rect.intersect(ui.clip_rect()));

    // hold-to-send fills the whole tile, so it shows around the finger; full means "let go"
    if let Some(k) = t.hold {
        let col = if k < 1.0 { th.warn } else { th.accent };
        let part = left_of(&outline(rect.shrink(th.stroke), th.corner), rect.left() + rect.width() * k);
        if part.len() > 2 {
            p.add(Shape::convex_polygon(part, col.gamma_multiply(0.35), Stroke::NONE));
        }
    }
    if t.since < 0.6 {
        // light pulse expanding out of the frame
        let k = t.since / 0.6;
        let ring = outline(rect.expand(8.0 * ease(k)), th.corner);
        ui.add(Shape::closed_line(ring, Stroke::new(2.0 * (1.0 - k), edge.gamma_multiply(1.0 - k))));
    }
    if let Some((pos, k)) = t.ripple {
        p.circle_filled(pos, rect.size().length() * ease(k), th.accent.gamma_multiply(0.3 * (1.0 - k)));
    }
    // in-between state: a light band sweeping across the tile
    if let Some(col) = busy_col {
        let band = rect.width() * 0.35;
        let x = rect.left() - band + ((now * 0.7).fract() as f32) * (rect.width() + 2.0 * band);
        let col = col.gamma_multiply(0.22);
        let mut mesh = Mesh::default();
        for (k, (bx, c)) in [(x - band, Color32::TRANSPARENT), (x, col), (x + band, Color32::TRANSPARENT)].iter().enumerate() {
            mesh.colored_vertex(pos2(*bx, rect.top()), *c);
            mesh.colored_vertex(pos2(*bx, rect.bottom()), *c);
            if k > 0 {
                let i = 2 * k as u32;
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i, i + 1);
            }
        }
        p.add(Shape::mesh(mesh));
    }

    let (inner, small, body) = body_of(rect, h);
    let label = th.label(&t.label);
    if t.fav {
        let r = small * 0.5;
        star(p, pos2(inner.right() - r, inner.top() + r), r, fade(th.accent));
    }
    let icon_col = fade(busy_col.unwrap_or(if t.powered { th.alert } else { th.primary.lerp_to_gamma(th.accent, t.on) }));
    match t.look {
        Look::Instrument(w) => {
            // the tile of the shields has no name while they are down (NAV): only the ship is in it then
            // and that of the quantum drive while it spools up there
            let (named, drive) = if matches!(w, Widget::Shields) { let a = parts::around(p, d.shields().as_ref()); (a.levels, a.charge) } else { (1.0, 0.0) };
            for (name, k) in [(&label, named), (&th.label(tr("Quantum drive")), drive)].into_iter().filter(|n| n.1 > 0.0) {
                p.text(inner.left_top(), Align2::LEFT_TOP, name, font(small), fade(th.primary).gamma_multiply(k));
            }
            instrument(w, p, body, d, &faded(th, d.dim), h, &t.keys);
        }
        Look::Button => {
            let size = (h * 0.2).clamp(12.0, 24.0);
            let (label, text_col) = t.note.as_ref().map_or((label, th.text), |(text, tone)| (th.word(text), th.tone(*tone)));
            match &t.icon {
                Some(src) if inner.height() > 56.0 => {
                    // the figure of an emote needs more room than a plain sign
                    let share = if t.action.is_some_and(is_emote) || t.figure() { 0.64 } else { 0.5 };
                    let side = (inner.height() * share).min(inner.width() * 0.4);
                    let text_rect = Rect::from_min_max(pos2(inner.left(), inner.bottom() - size * 1.3), inner.max);
                    let mut icon_rect = Rect::from_center_size(pos2(inner.center().x, (inner.top() + text_rect.top()) / 2.0), vec2(side, side));
                    if t.starter {
                        ignition_ring(p, icon_rect, th, t, now);
                        icon_rect = icon_rect.shrink(side * 0.2);
                    }
                    // sinks a little while pressed; one texture size for all steps
                    let icon_rect = icon_rect.round_to_pixels(p.ctx().pixels_per_point());
                    let at = Rect::from_center_size(icon_rect.center(), icon_rect.size() * (1.0 - 0.08 * t.press));
                    let col = icon_col.lerp_to_gamma(th.accent, t.press);
                    if t.moves() { t.paint_icon(p, icon_rect, 0.0, col, th.accent) } else { icon(p, src.clone(), icon_rect.size(), at, col) }
                    let g = fit(p, label, size, text_rect, fade(text_col), false);
                    p.galley(pos2(inner.center().x - g.size().x / 2.0, text_rect.top()), g, th.text);
                }
                _ => {
                    let g = fit(p, label, (h * 0.24).clamp(13.0, 30.0), inner, fade(text_col), false);
                    p.galley(rect.center() - g.size() / 2.0, g, th.text);
                }
            }
        }
        Look::Value => {
            // long makers ("Musashi Industrial & Starflight Concern") shrink instead of being cut off
            let lamp = if t.card && t.on > 0.0 { 16.0 } else { 0.0 };
            text_in(p, inner.left_top(), Align2::LEFT_TOP, &label, small, inner.width() - lamp, font, fade(if lamp > 0.0 { th.text } else { th.primary }));
            if t.switchy || t.busy.is_some() || t.card && t.on > 0.0 {
                // status LED: grows a halo when switching on, blinks amber while in between
                let led = pos2(inner.right() - 5.0, inner.top() + small / 2.0);
                if t.busy.is_some() {
                    p.circle_filled(led, 9.0, th.warn.gamma_multiply(0.25 * t.blink));
                    p.circle_filled(led, 4.5, fade(th.warn.gamma_multiply(0.4 + 0.6 * t.blink)));
                } else {
                    p.circle_filled(led, 4.0 + 5.0 * t.on, th.accent.gamma_multiply(0.2 * t.on));
                    p.circle_stroke(led, 4.5, Stroke::new(1.0, fade(th.text.gamma_multiply(0.4 * (1.0 - t.on)))));
                    p.circle_filled(led, 4.5 * t.on, fade(th.accent));
                }
            }
            let mut value_rect = Rect::from_min_max(pos2(inner.left(), inner.top() + small + 2.0), inner.max);
            if t.icon.is_some() {
                let (high, wide, most) = if t.figure() { (0.8, 0.4, 64.0) } else { (0.62, 0.3, 44.0) };
                let mut side = (value_rect.height() * high).min(value_rect.width() * wide).min(most);
                let mut mid = value_rect.center().y;
                if t.ring.is_some() {
                    side = (inner.height() * 0.9).min(inner.width() * 0.4);
                    mid = inner.center().y;
                }
                let r = Rect::from_center_size(pos2(value_rect.right() - side / 2.0, mid), vec2(side, side));
                t.paint_icon(ui, r, 0.0, icon_col.gamma_multiply(0.8), th.accent);
                value_rect.max.x -= side + 6.0;
            }
            let text_col = fade(if matches!(t.state, Some(Switch::Moving { .. })) { th.warn } else { th.text });
            // second eyebrow right above the value (the vehicle's maker)
            let sub = t.sub.as_ref().map(|s| th.label(s));
            let sub_h = if sub.is_some() { small + 2.0 } else { 0.0 };
            let draw = |text: &str, alpha: f32, dy: f32| {
                let text = if t.word { th.word(text) } else { text.to_owned() };
                let lines = text.lines().count().max(1) as f32;
                let size = ((h * 0.3) / lines.sqrt()).clamp(12.0, 36.0);
                let area = Rect::from_min_max(pos2(value_rect.left(), value_rect.top() + sub_h), value_rect.max);
                let g = if t.card {
                    // names wrap instead of shrinking to one line; only figures stand in the display font
                    let face = if text.contains(char::is_alphabetic) { font } else { display };
                    parts::words(p, &text, size.min(26.0), area.size(), face, text_col.gamma_multiply(alpha))
                } else {
                    fit(p, text, size, area, text_col.gamma_multiply(alpha), lines <= 1.0)
                };
                let top = (value_rect.center().y - (g.size().y + sub_h) / 2.0 + sub_h).max(area.top()) + dy;
                if let Some(s) = &sub {
                    let col = fade(th.primary).gamma_multiply(0.75 * alpha);
                    text_in(p, pos2(area.left(), top - sub_h), Align2::LEFT_TOP, s, small, area.width(), font, col);
                }
                p.galley(pos2(area.left(), top), g, text_col);
            };
            // cross-fade: the old value slides up and out, the new one in from below
            const FADE: f32 = 0.25;
            match &t.old {
                Some(old) if t.since < FADE => {
                    let a = ease(t.since / FADE);
                    draw(old, 1.0 - a, -10.0 * a);
                    draw(&t.value, a, 10.0 * (1.0 - a));
                }
                _ => draw(&t.value, 1.0, 0.0),
            }
            parts::level(p, t, fade(th.primary));
        }
    }
}

/// Ring around the ignition icon: charges up while starting, drains while shutting down,
/// stays lit red while the ship runs, and flashes when the game reports the new state.
fn ignition_ring(p: &Painter, r: Rect, th: &Theme, t: &TileView, now: f64) {
    let c = r.center();
    let rad = r.width() * 0.55;
    let width = (r.width() * 0.07).clamp(2.0, 5.0);
    arc(p, c, rad, -90.0, 270.0, Stroke::new(width, th.primary.gamma_multiply(0.15)));
    match t.ignition {
        Some((k, true)) => {
            glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * ease(k), width, th.accent);
            // spinning spark while the reactor spools up
            let a = (now * 540.0 % 360.0) as f32;
            glow_arc(p, c, rad + width * 1.6, a, a + 40.0, width * 0.6, th.accent.gamma_multiply(0.9));
        }
        Some((k, false)) => glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * (1.0 - ease(k)), width, th.alert),
        None if t.powered => arc(p, c, rad, -90.0, 270.0, Stroke::new(width, th.alert.gamma_multiply(0.6))),
        None => {}
    }
    if t.since < 0.6 {
        let k = t.since / 0.6;
        let col = if t.powered { th.accent } else { th.alert };
        p.circle_filled(c, rad * (0.8 + 2.5 * ease(k)), col.gamma_multiply(0.35 * (1.0 - k)));
    }
}

/// Theme with every colour dimmed, for stale or missing data.
fn faded(th: &Theme, dim: bool) -> Theme {
    if !dim {
        return *th;
    }
    let f = |c: Color32| c.gamma_multiply(0.45);
    Theme { primary: f(th.primary), accent: f(th.accent), warn: f(th.warn), alert: f(th.alert), text: f(th.text), ..*th }
}

/// MFD reboot after a context switch, `k` running 0 → 1: the panel flashes and goes dark, a scan
/// line sweeps down and reveals the new page, the context name glows in the middle.
fn reboot(p: &Painter, r: Rect, th: &Theme, label: &str, k: f32) {
    let p = p.with_clip_rect(r.expand(2.0));
    let reveal = ease(((k - 0.15) / 0.7).clamp(0.0, 1.0));
    let y = r.top() + reveal * r.height();
    // dark below the scan line, with a flash right after the switch
    let dark = Rect::from_min_max(pos2(r.left(), y), r.max);
    p.rect_filled(dark.expand2(vec2(2.0, 0.0)), 0.0, th.bg);
    if k < 0.15 {
        p.rect_filled(r, 0.0, th.accent.gamma_multiply(0.2 * (1.0 - k / 0.15)));
    }
    if reveal > 0.0 && reveal < 1.0 {
        // CRT lines fading on the freshly drawn part
        let mut ly = r.top();
        while ly < y {
            p.line_segment([pos2(r.left(), ly), pos2(r.right(), ly)], Stroke::new(1.0, th.bg.gamma_multiply(0.35 * (1.0 - reveal))));
            ly += 3.0;
        }
        // glow trailing the beam, then the beam
        let band = (r.height() * 0.12).clamp(16.0, 60.0);
        let mut mesh = Mesh::default();
        for (bx, c) in [(y - band, Color32::TRANSPARENT), (y, th.accent.gamma_multiply(0.45))] {
            mesh.colored_vertex(pos2(r.left(), bx), c);
            mesh.colored_vertex(pos2(r.right(), bx), c);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(6.0, th.accent.gamma_multiply(0.35)));
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(2.0, th.accent));
    }
    // context name: fades in while dark, out as the page settles
    let a = (k / 0.15).min(1.0) * ((1.0 - k) / 0.3).clamp(0.0, 1.0);
    if a > 0.0 {
        // never animate a font size: each one stays in egui's font atlas, which grew past 100 MB that way
        let size = (r.width() / 9.0).clamp(22.0, 52.0);
        plate(&p, r.center(), label, size, th.accent, th.primary, th.bg, a);
    }
}

/// Tile background: soft vertical gradient, outline, and a glow around active tiles.
/// `glow` 0..1 fades in a halo around the outline (active, pressed or switching tiles).
fn frame_shape(painter: &Painter, r: Rect, th: &Theme, fill: Color32, edge: Color32, glow: f32) {
    let pts = outline(r.shrink(th.stroke / 2.0 + 1.5 * glow), th.corner);
    let top = fill.lerp_to_gamma(th.primary, 0.08);
    let bottom = fill.lerp_to_gamma(Color32::BLACK, 0.3);
    let col = |y: f32| top.lerp_to_gamma(bottom, ((y - r.top()) / r.height()).clamp(0.0, 1.0));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(r.center(), col(r.center().y));
    for p in &pts {
        mesh.colored_vertex(*p, col(p.y));
    }
    let n = pts.len() as u32;
    for k in 0..n {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
    if glow > 0.01 {
        painter.add(Shape::closed_line(pts.clone(), Stroke::new(th.stroke + 4.0, edge.gamma_multiply(0.25 * glow))));
    }
    painter.add(Shape::closed_line(pts, Stroke::new(th.stroke, edge)));
}

/// Two beams that run from the ends of `r` towards its middle and fade out before the word there.
fn sweep(p: &Painter, r: Rect, now: f64, col: Color32) {
    let k = (now / 1.5).fract() as f32;
    let (len, way) = (r.width() * 0.16, r.width() * 0.3);
    let col = col.gamma_multiply(0.6 * swell(k));
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    for (end, dir) in [(r.left(), 1.0), (r.right(), -1.0)] {
        let head = end + dir * way * ease(k);
        let mut mesh = Mesh::default();
        for (x, c) in [(head - dir * len, Color32::TRANSPARENT), (head, col)] {
            mesh.colored_vertex(pos2(x, r.top()), c);
            mesh.colored_vertex(pos2(x, r.bottom()), c);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        p.line_segment([pos2(head, r.top()), pos2(head, r.bottom())], Stroke::new(2.0, col));
    }
}

/// A plate glowing in `col` (`glow` 0..1), dark inside with the lines of a screen. Returns the colour for type on it.
fn screen_plate(p: &Painter, r: Rect, cut: f32, col: Color32, glow: f32, th: &Theme) -> Color32 {
    let ground = th.bg.lerp_to_gamma(col, 0.1);
    let pts = outline(r, Corner::Chamfer(cut));
    p.add(Shape::closed_line(pts.clone(), Stroke::new(8.0, col.gamma_multiply(glow))));
    p.add(Shape::convex_polygon(pts, ground, Stroke::new(2.5, col)));
    let mut y = r.top() + 6.0;
    while y < r.bottom() - 3.0 {
        p.line_segment([pos2(r.left() + 4.0, y), pos2(r.right() - 4.0, y)], Stroke::new(1.0, col.gamma_multiply(0.1)));
        y += 4.0;
    }
    legible(col, Color32::WHITE, &[ground], 4.6)
}

/// Faint HUD grid behind the panels.
fn hud_grid(p: &Painter, r: Rect, col: Color32) {
    let stroke = Stroke::new(1.0, col.gamma_multiply(0.04));
    let step = 32.0;
    let mut x = r.left();
    while x < r.right() {
        p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], stroke);
        x += step;
    }
    let mut y = r.top();
    while y < r.bottom() {
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], stroke);
        y += step;
    }
}

/// Places tiles row by row into the first free spot of their size; returns (col, row) per tile.
fn pack(tiles: &[Tile], cols: usize) -> Vec<(usize, usize)> {
    let mut used: Vec<Vec<bool>> = Vec::new();
    let mut out = Vec::with_capacity(tiles.len());
    let mut start = 0; // first row that may still have room, keeps the order roughly reading-order
    for t in tiles {
        let (w, h) = ((t.w as usize).clamp(1, cols), t.h.max(1) as usize);
        let mut r = start;
        'search: loop {
            while used.len() < r + h {
                used.push(vec![false; cols]);
            }
            for c in 0..=cols - w {
                if (r..r + h).all(|y| (c..c + w).all(|x| !used[y][x])) {
                    for row in used.iter_mut().skip(r).take(h) {
                        row[c..c + w].iter_mut().for_each(|x| *x = true);
                    }
                    out.push((c, r));
                    break 'search;
                }
            }
            r += 1;
        }
        while start < used.len() && used[start].iter().all(|x| *x) {
            start += 1;
        }
    }
    out
}

/// Draws instrument `w` into `body` (the tile minus padding and label). `unit` is one cell's height,
/// so text sizes match the plain tiles.
pub fn instrument(w: Widget, p: &Painter, body: Rect, d: &Data, th: &Theme, unit: f32, keys: &PowerKeys) {
    let s = Sizes {
        big: (unit * 0.26).clamp(13.0, 34.0),
        small: (unit * 0.13).clamp(10.0, 16.0),
    };
    match w {
        Widget::Shields => shields(p, body, d, th, &s),
        Widget::Flight => flight(p, body, d, th, &s),
        Widget::Heading => heading(p, body, d, th, &s),
        Widget::Fuel => fuel(p, body, d, th, &s),
        Widget::Warnings => warnings(p, boxed(body, unit), d, th),
        Widget::Quantum => quantum(p, body, d, th, &s),
        Widget::Weapons => weapons(p, body, d, th, &s),
        Widget::Vitals => vitals(p, body, d, th, &s),
        Widget::Pulse => pulse(p, body, d, th, &s),
        Widget::Power => power(p, body, d, th, &s, unit, keys),
        Widget::Mission => mission(p, body, d, th, &s),
        Widget::Log => log(p, body, d, th, &s),
        Widget::Fps => {
            if let Some(x) = d.fps() {
                stat(p, body, th, &s, &x);
            }
        }
        Widget::Network => {
            if let Some(x) = d.network() {
                stat(p, body, th, &s, &x);
            }
        }
        Widget::ServerFps => {
            if let Some((x, hitches)) = d.server_fps() {
                let slots = stat(p, body, th, &s, &x);
                hitch_window(p, slots.get(1).copied(), th, &hitches);
            }
        }
        Widget::FrameTimes => frame_times(p, body, d, th, &s),
        Widget::ServerHealth => server_health(p, body, d, th, &s),
    }
}

struct Sizes {
    big: f32,
    small: f32,
}

fn shields(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(v) = d.shields() else { return };
    // the name of the tile stands in a corner, beside the ring
    let body = body.with_min_y(body.top() - s.small);
    let (c, size) = (body.center(), s.small * 1.25);
    let rad = body.width().min(body.height()) / 2.0 - size * 0.5;
    let width = (rad * 0.11).clamp(4.0, 16.0);
    let tight = body.width() / 2.0 < rad + size * 2.6;
    // a low side shows in its number: a wing may cover the little light that is left in the middle
    let ink = |v: f32| if v < 0.5 { level_col(th, v) } else { th.text };
    // in NAV they run out and join to one ring for the quantum drive, then the ship grows into the room
    let parts::Around { ring, join, levels: fade, charge } = parts::around(p, Some(&v));
    let grown = 1.0 - ring;
    let large = size * 1.25;
    let foot = (parts::charge_room(p, &th.word(tr("Ready")), large) / rad).to_degrees().min(42.0);
    if ring > 0.0 {
        parts::Ring { c, rad, width, size, tight, glow: true, back: track(th).gamma_multiply(ring), join, foot }
            .paint(p, &v.ring(), |v| level_col(th, v).gamma_multiply((0.35 + 0.65 * v) * fade), |v| ink(v).gamma_multiply(fade));
    }
    if charge > 0.0 {
        parts::charge_ring(p, c, rad, width, foot, th.accent.gamma_multiply(charge), &v.charge, true);
        p.text(c + vec2(0.0, rad), Align2::CENTER_CENTER, th.word(&v.charge.text()), display(large), th.text.gamma_multiply(charge));
    }

    // the ship, our rover or, without a model, the official icon, coloured by hull health
    let inner = rad - width / 2.0;
    let tint = v.hull.map_or(th.primary.gamma_multiply(0.6), |h| level_col(th, h).gamma_multiply(0.45 + 0.55 * h));
    p.circle_filled(c, inner * 0.75, tint.gamma_multiply(0.08 * fade));
    if d.ground() {
        let fill = th.panel.lerp_to_gamma(tint.to_opaque(), tint.a() as f32 / 255.0);
        parts::vehicle(d)(p, c, inner * 1.3, Vec2::UP, fill, th.panel, Stroke::new(1.0, th.panel));
    } else {
        // the wings may reach over the ring (picked by the user), up to the numbers
        let room = Rect::from_center_size(c, vec2(if tight { 1.7 * inner } else { 2.0 * (inner + width) }, 1.74 * inner));
        // without shields (NAV) it has the tile, and the streaks of a jump all of it
        let room = room.lerp_towards(&body.shrink2(vec2(2.0, size)), grown);
        let reach = if v.free() { parts::Reach::Rect(body) } else { parts::Reach::Ring(inner) };
        let at = Rect::from_center_size(c, Vec2::splat(inner * 1.4));
        let solid = th.panel.lerp_to_gamma(tint.to_opaque(), 0.4 + 0.6 * tint.a() as f32 / 255.0);
        let paint = Paint { dark: th.bg.lerp_to_gamma(solid, 0.25), light: solid.lerp_to_gamma(Color32::WHITE, 0.3), line: th.bg };
        parts::craft(p, room, d, paint, parts::TILTED, Some((th.primary, reach)), || icon(p, crate::icons::ship(d.industrial()), at.size(), at, tint));
    }
    // overall level in the corner beside the ring: the ship fills the middle
    if let Some(l) = v.level.filter(|_| fade > 0.0) {
        p.text(body.right_bottom(), Align2::RIGHT_BOTTOM, format!("{:.0} %", l * 100.0), display((rad * 0.2).clamp(s.small, s.big * 0.8)), th.text.gamma_multiply(fade));
    }
    if let Some(h) = v.hull {
        let at = pos2(body.left(), body.bottom());
        p.text(at, Align2::LEFT_BOTTOM, format!("{} {:.0} %", th.word(tr("Hull")), h * 100.0), font(s.small), level_col(th, h));
    }
}

fn flight(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(i) = d.flight() else { return };
    // the dial takes at most 55% of the width, the rest goes to the readouts and the V/S bar
    let side = body.height().min(body.width() * 0.55);
    let dial = Rect::from_center_size(pos2(body.left() + side / 2.0, body.center().y), vec2(side, side));
    // in space ALT, RADAR and V/S mean nothing (no ALT, RADAR f32::MAX, V/S 0; seen in 5.0.4):
    // the readouts are pushed out and the dial glides to the middle. Neither do they in a rover
    let h = ease(p.ctx().animate_bool_with_time(Id::unique("flight_space"), i.space || i.ground, 0.8));
    let c = pos2(dial.center().x + (body.center().x - dial.center().x) * h, dial.center().y);
    let rad = side / 2.0 - 2.0;
    let width = (rad * 0.11).clamp(3.0, 12.0);
    let r = rad - width / 2.0;
    // in quantum travel the game's speed freezes: show the derived one, dial full in the accent colour
    let qt = i.quantum;
    // k: 0 normal, 1 quantum. `swing` peaks halfway through the change, in both directions
    let ctx = p.ctx();
    let k = ctx.animate_bool_with_time(Id::unique("flight_qt"), qt.is_some(), 0.9);
    let (e, swing) = (ease(k), swell(k));
    // keep the last quantum speed, so leaving quantum still has a number to fade out
    let last = Id::unique("flight_qt_last");
    let qv = qt.or_else(|| ctx.data(|d| d.get_temp::<f64>(last))).unwrap_or(0.0);
    if let Some(v) = qt {
        ctx.data_mut(|d| d.insert_temp(last, v));
    }
    let ratio = (i.speed / i.max).clamp(0.0, 1.0) * (1.0 - e) + e;
    let col = th.primary.lerp_to_gamma(th.accent, e);
    arc(p, c, r, 135.0, 405.0, Stroke::new(width, track(th)));
    if ratio > 0.0 {
        glow_arc(p, c, r, 135.0, 135.0 + 270.0 * ratio, width, col);
    }
    if swing > 0.01 {
        // warp: streaks rush outward from the hub and a shock ring sweeps over the dial
        for n in 0..18 {
            let a = (n as f32 * 20.0 + 7.0 * (n % 3) as f32).to_radians();
            let r0 = rad * (0.15 + 0.7 * e);
            let r1 = r0 + rad * (0.1 + 0.25 * swing) * (1.0 + 0.4 * (n % 2) as f32);
            p.line_segment([c + Vec2::angled(a) * r0, c + Vec2::angled(a) * r1.min(rad)], Stroke::new(1.5, th.accent.gamma_multiply(swing * 0.8)));
        }
        p.circle_stroke(c, rad * (0.2 + 0.8 * e), Stroke::new(width * 0.6, th.accent.gamma_multiply(swing * 0.35)));
        p.circle_filled(c, rad * 0.7, th.accent.gamma_multiply(swing * 0.06));
    }
    for k in 0..=10 {
        // the ticks turn once through the change
        let a = (135.0 + 27.0 * k as f32 + 360.0 * e).to_radians();
        let (r0, r1) = (r - width * 1.7, r - width * if k % 5 == 0 { 0.6 } else { 1.1 });
        p.line_segment([c + Vec2::angled(a) * r0, c + Vec2::angled(a) * r1], Stroke::new(1.0, th.primary.gamma_multiply(0.6)));
    }
    if let Some(b) = &i.boost {
        // critical: the boost cut out and stays locked until it has recharged
        let col = if b.critical { th.alert } else if b.engaged { th.warn } else { th.accent };
        let rb = r - width * 2.4;
        arc(p, c, rb, 135.0, 405.0, Stroke::new(width * 0.45, track(th)));
        if b.reserves > 0.0 {
            arc(p, c, rb, 135.0, 135.0 + 270.0 * b.reserves.clamp(0.0, 1.0), Stroke::new(width * 0.45, col));
        }
    }
    // fixed size for both readings, fitted to their widest form: a size that follows the digits wobbles
    let speed_size = ["8888", "888.8"].iter().fold((s.big * 1.2).min(rad * 0.5), |size, t| fitted(p, t, size, rad * 1.1, display));
    let unit_font = font((s.small).min(rad * 0.22));
    // "24.8 Mm" -> "24.8" over "Mm/s"
    let text = distance(qv);
    let (n, u) = text.split_once(' ').unwrap_or((&text, "m"));
    // the old reading drops away while the new one slides in from above (fixed sizes: no new glyph atlases)
    let slide = speed_size * 0.7;
    for (value, unit, alpha, dy) in [
        (format!("{:.0}", i.speed), "m/s".to_owned(), 1.0 - e, e * slide),
        (n.to_owned(), format!("{u}/s"), e, (e - 1.0) * slide),
    ] {
        if alpha > 0.01 {
            let at = c + vec2(0.0, dy);
            p.text(at, Align2::CENTER_CENTER, &value, display(speed_size), th.text.gamma_multiply(alpha));
            p.text(at + vec2(0.0, speed_size * 0.8), Align2::CENTER_CENTER, unit, unit_font.clone(), th.primary.gamma_multiply(alpha));
        }
    }
    // one word above the speed: STALL while the stick shaker runs, LANDED on the ground
    let blink = ((d.now * 4.0).sin() * 0.5 + 0.5) as f32;
    let word = if i.stall { Some(("STALL", th.alert.gamma_multiply(0.55 + 0.45 * blink))) } else { i.landed.then_some(("Landed", th.primary)) };
    if let Some((word, col)) = word.filter(|_| e < 0.01) {
        let size = s.small.min(rad * 0.2).max(MIN_TEXT);
        text_in(p, c - vec2(0.0, speed_size * 0.6 + size * 0.7), Align2::CENTER_CENTER, &th.word(tr(word)), size, rad * 1.1, font, col);
    }
    if e > 0.01 {
        let size = Vec2::splat((rad * 0.3).round());
        let at = Rect::from_center_size(c - vec2(0.0, speed_size * 0.6 + size.y * 0.6 + (1.0 - e) * size.y), size);
        icon(p, crate::icons::quantum(), size, at, th.accent.gamma_multiply(e));
    }

    // V/S bar in its own strip at the right edge
    let vsi_w = (body.width() * 0.03).clamp(5.0, 10.0);
    if body.right() - dial.right() < vsi_w + 6.0 {
        return;
    }
    let vsi = Rect::from_min_max(pos2(body.right() - vsi_w, body.top()), body.right_bottom());
    if h < 0.999 {
        // the bar folds into its zero line, then the line fades
        let fold = ease((h / 0.7).min(1.0));
        let bar = vsi.shrink2(vec2(0.0, vsi.height() / 2.0 * fold));
        let alpha = 1.0 - ((h - 0.5) / 0.5).clamp(0.0, 1.0);
        p.rect_filled(bar, 1.0, track(th).gamma_multiply(alpha));
        let mid = bar.center().y;
        let v = (i.climb / 50.0).clamp(-1.0, 1.0) * (1.0 - fold);
        let fill = Rect::from_x_y_ranges(bar.x_range(), if v >= 0.0 { mid - v * vsi.height() / 2.0..=mid } else { mid..=mid - v * vsi.height() / 2.0 });
        p.rect_filled(fill, 1.0, th.primary.gamma_multiply(alpha));
        let wide = 3.0 + 6.0 * swell(h);
        p.line_segment([pos2(vsi.left() - wide, mid), pos2(vsi.right() + wide, mid)], Stroke::new(1.0, th.text.gamma_multiply(alpha)));
    }

    // readouts between dial and bar, sized to the room they get
    let col = Rect::from_min_max(pos2(dial.right() + 8.0, body.top()), pos2(vsi.left() - 6.0, body.bottom()));
    if col.width() < 36.0 {
        return;
    }
    let rows = [
        ("ALT", i.altitude.map(|a| distance(a as f64))),
        ("RADAR", i.radar.map(|a| distance(a as f64))),
        ("V/S", Some(climb(i.climb))),
        ("ATMO", i.air.map(air)),
    ];
    let row_h = col.height() / rows.len() as f32;
    let label = (row_h * 0.26).clamp(MIN_TEXT, s.small);
    let value = (row_h * 0.5).min(s.big * 0.75);
    for (k, (name, text)) in rows.iter().enumerate() {
        // staggered top to bottom: each row slides off to the right and fades, a scan bar wipes it
        let out = ease((h * 1.6 - k as f32 * 0.6 / (rows.len() - 1) as f32).clamp(0.0, 1.0));
        if out > 0.999 {
            continue;
        }
        let y = col.top() + k as f32 * row_h + (row_h - label - value - 2.0).max(0.0) / 2.0;
        let x = col.left() + out * col.width() * 0.4;
        // no reading: greyed out like an inactive instrument
        let dim = if text.is_some() { 1.0 } else { 0.35 } * (1.0 - out);
        p.text(pos2(x, y), Align2::LEFT_TOP, *name, font(label), th.primary.gamma_multiply(dim));
        let text = text.as_deref().unwrap_or("—");
        text_in(p, pos2(x, y + label + 2.0), Align2::LEFT_TOP, text, value, col.width(), display, th.text.gamma_multiply(dim));
        if out > 0.0 {
            let sx = col.left() + col.width() * out;
            p.line_segment([pos2(sx, y), pos2(sx, y + label + 2.0 + value)], Stroke::new(2.0, th.accent.gamma_multiply(swell(out) * 0.9)));
        }
    }
}

fn heading(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(i) = d.flight() else { return };
    // in space the heading freezes: the tape sinks away and the location rises in its place
    let h = ease(p.ctx().animate_bool_with_time(Id::unique("heading_space"), i.space, 0.8));
    // one after the other, never both at once: the tape leaves in the first half, the location arrives in the second
    let (out, inn) = ((h / 0.5).min(1.0), ((h - 0.4) / 0.6).clamp(0.0, 1.0));
    if inn > 0.0 {
        location(p, body, d, th, s, inn);
    }
    if out >= 1.0 {
        return;
    }
    let fade = 1.0 - out;
    let th = &Theme { primary: th.primary.gamma_multiply(fade), text: th.text.gamma_multiply(fade), accent: th.accent.gamma_multiply(fade), ..*th };
    let body = body.translate(vec2(0.0, out * body.height() * 0.5));
    let hdg = i.heading;
    let span = 120.0;
    let px = body.width() / span;
    let base = body.bottom() - 2.0;
    // tick, label and the number share the height, so short tiles never overlap
    let tick = (body.height() * 0.2).clamp(4.0, 20.0);
    let label = s.small.min(body.height() * 0.2).max(MIN_TEXT);
    let number = s.big.min(body.height() - tick - label - 6.0).max(MIN_TEXT);
    p.line_segment([pos2(body.left(), base), pos2(body.right(), base)], Stroke::new(1.0, th.primary.gamma_multiply(0.5)));
    let from = (hdg - span / 2.0).floor() as i32;
    let to = (hdg + span / 2.0).ceil() as i32;
    for d in from..=to {
        if d % 5 != 0 {
            continue;
        }
        let x = body.center().x + (d as f32 - hdg) * px;
        let len = if d % 30 == 0 { tick } else if d % 10 == 0 { tick * 0.6 } else { tick * 0.3 };
        p.line_segment([pos2(x, base), pos2(x, base - len)], Stroke::new(1.0, th.primary));
        if d % 30 == 0 {
            let name = match d.rem_euclid(360) {
                0 => "N".to_string(),
                90 => "E".to_string(),
                180 => "S".to_string(),
                270 => "W".to_string(),
                n => format!("{:02}", n / 10),
            };
            p.text(pos2(x, base - tick - 2.0), Align2::CENTER_BOTTOM, tr(&name), font(label), th.text);
        }
    }
    let c = body.center().x;
    let m = tick * 0.5;
    p.add(Shape::convex_polygon(vec![pos2(c, base - m), pos2(c + m * 0.7, base), pos2(c - m * 0.7, base)], th.accent, Stroke::NONE));
    p.text(pos2(c, body.top()), Align2::CENTER_TOP, bearing(hdg), display(number), th.accent);
}

/// Where the player is (the last two levels of the hierarchy), who has jurisdiction, armistice.
/// `k` 0..1 brings it in: lines rise from below one after the other, a scan line opens over them.
fn location(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes, k: f32) {
    let Some(place) = d.place() else { return };
    let big = s.big.min(body.height() * 0.42);
    let small = s.small.min(body.height() * 0.25).max(MIN_TEXT);
    let gap = (body.height() - big - small).max(0.0) / 3.0;
    for (n, (text, size, of, col)) in
        [(place.names.join(" › "), big, display as fn(f32) -> FontId, th.accent), (place.law, small, font as fn(f32) -> FontId, th.text)]
            .into_iter()
            .enumerate()
    {
        let t = ((k * 1.4 - n as f32 * 0.25) / 1.0).clamp(0.0, 1.0);
        let y = body.top() + gap + n as f32 * (big + gap) + (1.0 - ease(t)) * body.height() * 0.4;
        text_in(p, pos2(body.left(), y), Align2::LEFT_TOP, &text, size, body.width(), of, col.gamma_multiply(t));
    }
    // scan line: opens from the middle, glows while the change runs
    let w = body.width() * k;
    let y = body.bottom() - 1.0;
    p.line_segment([pos2(body.center().x - w / 2.0, y), pos2(body.center().x + w / 2.0, y)], Stroke::new(1.0 + 1.5 * swell(k), th.accent.gamma_multiply(0.4 + 0.6 * swell(k))));
}

fn fuel(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let rows = d.fuel();
    let row_h = body.height() / rows.len().max(1) as f32;
    let label_w = s.small * 4.0;
    // one column for all readings, as wide as the longest needs
    let wide = |t: &str| p.layout_no_wrap(steady(t), display(s.small), Color32::WHITE).size().x;
    let mark = s.small * 0.36;
    let pct_w = rows.iter().map(|r| wide(&r.text()) + 6.0 + if r.held { 3.0 * mark + 4.0 } else { 0.0 }).fold(s.small * 3.2, f32::max);
    for (k, tank) in rows.iter().enumerate() {
        let y = body.top() + k as f32 * row_h + row_h / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, th.word(tank.name), font(s.small), th.primary);
        let text = p.text(pos2(body.right(), y), Align2::RIGHT_CENTER, tank.text(), display(s.small), th.text);
        if tank.held {
            remembered(p, pos2(text.left() - 4.0 - mark, y), mark, th.text);
        }
        let h = (row_h * 0.38).clamp(5.0, 14.0);
        let r = Rect::from_min_max(pos2(body.left() + label_w, y - h / 2.0), pos2(body.right() - pct_w, y + h / 2.0));
        bar(p, r, tank.level, th.tone(tank.tone), th);
    }
}

fn warnings(p: &Painter, body: Rect, d: &Data, th: &Theme) {
    let Some(lamps) = d.lamps() else { return };
    let cols = 5;
    let gap = 4.0;
    let w = (body.width() - gap * (cols - 1) as f32) / cols as f32;
    let h = (body.height() - gap) / 2.0;
    // As large as the lamp allows, and one size for all ten: the widest name sets it.
    let size = lamps.iter().fold((h * 0.74).clamp(MIN_TEXT, 20.0), |size, (label, _)| fitted(p, label, size, w - 6.0, font));
    for (k, (label, state)) in lamps.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(body.left() + (k % cols) as f32 * (w + gap), body.top() + (k / cols) as f32 * (h + gap)),
            vec2(w, h),
        );
        let (fill, text) = match state {
            Lamp::Major => (th.alert, Color32::BLACK),
            Lamp::Minor => (th.warn, Color32::BLACK),
            Lamp::Dark => (Color32::TRANSPARENT, th.text.gamma_multiply(0.3)),
            Lamp::Nominal => (th.primary.gamma_multiply(0.12), th.primary),
        };
        p.rect(r, 2.0, fill, Stroke::new(1.0, th.primary.gamma_multiply(0.4)), StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, *label, font(size), text);
    }
}

fn quantum(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(q) = d.quantum() else { return };

    // bottom band: spool and calibration bars
    let label = (s.small * 0.85).max(MIN_TEXT);
    let bar_h = (body.height() * 0.07).clamp(3.0, 7.0);
    let row = label.max(bar_h) + 3.0;
    // a short tile puts both bars into one row, so the state and the destination keep readable type
    let per_row = if body.height() < 5.0 * row { 2 } else { 1 };
    let gap = 10.0;
    let bw = (body.width() - gap * (per_row - 1) as f32) / per_row as f32;
    let bars_top = body.bottom() - (2 / per_row) as f32 * row;
    for (k, (name, v)) in [("Spool", q.spool), ("Cal", q.calibration)].iter().enumerate() {
        let left = body.left() + (k % per_row) as f32 * (bw + gap);
        let y = bars_top + (k / per_row) as f32 * row + row / 2.0;
        p.text(pos2(left, y), Align2::LEFT_CENTER, th.word(tr(name)), font(label), th.primary);
        let r = Rect::from_min_max(pos2(left + label * 4.0, y - bar_h / 2.0), pos2(left + bw, y + bar_h / 2.0));
        bar(p, r, *v, th.accent, th);
    }

    // top area: state on the left, destination / distance / ETA on the right
    let top = Rect::from_min_max(body.min, pos2(body.right(), bars_top - 3.0));
    if top.height() < 8.0 {
        return;
    }
    // most important first: a short tile shows only as many lines as fit in readable type
    let mut right = Vec::new();
    let named = q.destination.is_some();
    if let Some(d) = &q.destination {
        right.push(d.clone());
    }
    if let Some(e) = q.eta_s {
        right.push(format!("ETA {}", span(e)));
    }
    if let Some(m) = q.distance_m {
        right.push(distance(m));
    }
    if let Some(v) = q.speed {
        right.push(format!("{}/s", distance(v)));
    }
    right.truncate(((top.height() * 0.85 / MIN_TEXT.max(s.small * 0.75)) as usize).max(1));
    let line_h = top.height() / right.len().max(1) as f32;
    // one size for all lines, fitted to the widest each number can get: changing digits must not resize the text
    let width = top.width() * 0.44;
    // the name shrinks on its own, so a long destination does not make the numbers small
    let max = (line_h * 0.85).min(s.small * 1.5);
    let line = right.iter().skip(named as usize).fold(max, |size, text| fitted(p, &widest(text), size, width, font));
    for (k, text) in right.iter().enumerate() {
        let size = if named && k == 0 { fitted(p, text, line, width, font) } else { line };
        p.text(pos2(top.right(), top.top() + k as f32 * line_h), Align2::RIGHT_TOP, text, font(size), th.text);
    }
    let size = (s.big * 0.8).min(top.height() * 0.8);
    text_in(p, top.left_top(), Align2::LEFT_TOP, &th.word(tr(q.word)), size, top.width() * 0.52, display, th.tone(q.tone));
}

/// `text` with every digit as the widest one and the longest unit, to fit text whose numbers change.
fn widest(text: &str) -> String {
    // the time to go counts as minutes, its longest form: the lines must not change size as it drops below one
    if text.starts_with("ETA ") {
        return "ETA 88 min".into();
    }
    steady(text).replace(" m/s", " Gm/s").replace(" m", " Gm").replace("km", "Gm").replace("Mm", "Gm")
}

fn weapons(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(w) = d.weapons() else { return };
    // The game may send no preset name; a bare number says nothing, so it is named as the group.
    let mut head = format!("{} {}", th.word(tr("Group")), w.group);
    if !w.preset.is_empty() {
        head = format!("{head} · {}", w.preset);
    }
    text_in(p, body.left_top(), Align2::LEFT_TOP, &head, s.small * 1.2, body.width(), font, th.accent);
    let cm_h = if w.counters.is_empty() { 0.0 } else { s.small * 2.2 };
    let list = Rect::from_min_max(pos2(body.left(), body.top() + s.small * 1.8), pos2(body.right(), body.bottom() - cm_h));
    let row_h = (list.height() / w.guns.len().max(1) as f32).min(s.big * 1.2);
    for (k, x) in w.guns.iter().enumerate() {
        let y = list.top() + k as f32 * row_h + row_h / 2.0;
        if y + row_h / 2.0 > list.bottom() + 1.0 {
            break;
        }
        let dot = pos2(list.left() + 7.0, y);
        if !x.powered {
            p.circle_stroke(dot, 5.0, Stroke::new(1.0, th.text.gamma_multiply(0.4)));
        } else if x.ready {
            p.circle_filled(dot, 5.0, th.primary);
        } else {
            p.circle_filled(dot, 5.0, th.warn);
        }
        let col = if x.selected { th.text } else { th.text.gamma_multiply(0.5) };
        p.text(pos2(list.left() + 20.0, y), Align2::LEFT_CENTER, &x.name, font(s.small * 1.1), col);
    }
    let n = w.counters.len().max(1);
    let gap = 6.0;
    let cw = (body.width() - gap * (n - 1) as f32) / n as f32;
    for (k, (name, left)) in w.counters.iter().enumerate() {
        let r = Rect::from_min_size(pos2(body.left() + k as f32 * (cw + gap), body.bottom() - cm_h + 4.0), vec2(cw, cm_h - 4.0));
        let col = if *left == 0 { th.alert } else { th.primary };
        p.rect_stroke(r, 2.0, Stroke::new(1.0, col), StrokeKind::Inside);
        p.text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, th.word(name), font(s.small * 0.9), col);
        p.text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, left.to_string(), font(s.small * 1.2), th.text);
    }
}

fn vitals(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    // Fixed colour per value so ring and legend line pair up; none is amber or red, which mean "low".
    let rings: Vec<(&str, Color32, f32)> = d
        .vitals()
        .into_iter()
        .map(|v| {
            let col = match v.name {
                "Health" => Color32::from_rgb(0x4C, 0xD9, 0x64),
                "O2" => Color32::from_rgb(0x50, 0xE3, 0xE3),
                "Hunger" => Color32::from_rgb(0xB4, 0x8C, 0xFF),
                _ => Color32::from_rgb(0x3C, 0x8C, 0xFF),
            };
            (v.name, col, v.level)
        })
        .collect();
    let d = body.height().min(body.width() * 0.5);
    let c = pos2(body.left() + d / 2.0, body.center().y);
    let width = (d * 0.075).clamp(3.0, 12.0);
    for (k, (_, col, val)) in rings.iter().enumerate() {
        let r = d / 2.0 - width / 2.0 - k as f32 * (width + 3.0);
        if r <= width {
            break;
        }
        arc(p, c, r, -90.0, 270.0, Stroke::new(width, col.gamma_multiply(0.15)));
        if *val > 0.0 {
            glow_arc(p, c, r, -90.0, -90.0 + 360.0 * val, width, *col);
        }
    }
    let legend = Rect::from_min_max(pos2(body.left() + d + 12.0, body.top()), body.right_bottom());
    let row_h = legend.height() / rings.len().max(1) as f32;
    for (k, (label, col, val)) in rings.iter().enumerate() {
        let y = legend.top() + k as f32 * row_h + row_h / 2.0;
        p.circle_filled(pos2(legend.left() + 4.0, y), 4.0, *col);
        text_in(p, pos2(legend.left() + 14.0, y), Align2::LEFT_CENTER, &th.word(tr(label)), s.small, legend.width() * 0.55 - 14.0, font, *col);
        // the number still warns when a value runs low
        let num = if *val < 0.5 { level_col(th, *val) } else { th.text };
        p.text(pos2(legend.right(), y), Align2::RIGHT_CENTER, format!("{:.0} %", val * 100.0), display(s.small * 1.2), num);
    }
}

/// The tracked contract: title and current objective on the left, time left and objectives done on
/// the right, a progress bar along the bottom.
fn mission(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(c) = d.contract() else { return };
    let done = (c.total > 0).then(|| format!("{}/{}", c.done, c.total));
    let left = c.time_left();

    let bar_h = if done.is_some() { (body.height() * 0.08).clamp(3.0, 6.0) } else { 0.0 };
    let area = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - bar_h - 3.0));
    let time = (s.big * 0.8).min(area.height() * 0.55);
    let wide = |t: &str, f: FontId| p.layout_no_wrap(steady(t), f, Color32::WHITE).size().x;
    let right_w = (left.as_ref().map_or(0.0, |l| wide(&l.0, display(time))))
        .max(done.as_ref().map_or(0.0, |d| wide(d, font(s.small * 1.1))))
        .min(area.width() * 0.4);
    let mut y = area.top();
    if let Some((l, tone)) = left {
        text_in(p, pos2(area.right(), y), Align2::RIGHT_TOP, &l, time, right_w, display, th.tone(tone));
        y += time * 1.15;
    }
    if let Some(done) = done.as_ref().filter(|_| y + s.small <= area.bottom() + 1.0) {
        p.text(pos2(area.right(), y), Align2::RIGHT_TOP, done, font(s.small * 1.1), th.text);
    }

    // most important first; what does not fit in readable type is left out
    let text_w = area.width() - if right_w > 0.0 { right_w + 10.0 } else { 0.0 };
    let title = (s.small * 1.35).min(area.height() * 0.45).max(MIN_TEXT);
    let small = s.small.max(MIN_TEXT);
    let mut y = area.top();
    for (text, size, col) in [(c.title.as_str(), title, th.text), (c.objective.as_str(), small, th.primary), (c.giver.as_str(), small, th.text.gamma_multiply(0.6))] {
        let rows = ((area.bottom() + 1.0 - y) / (size * 1.25)) as usize;
        if text.is_empty() || rows == 0 {
            continue;
        }
        // a title may take a second line only where the objective still fits under it
        let g = lines(p, text, size, col, text_w, if size > small { rows.saturating_sub(1).clamp(1, 2) } else { rows.min(2) });
        y += g.size().y + 2.0;
        p.galley(pos2(area.left(), y - g.size().y - 2.0), g, col);
    }
    if c.total > 0 {
        let r = Rect::from_min_max(pos2(body.left(), body.bottom() - bar_h), body.max);
        bar(p, r, c.done as f32 / c.total as f32, th.accent, th);
    }
}

/// The session's log, newest first: how long ago, and what happened. Changes of the law in accent.
fn log(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let size = (s.small * 1.1).max(MIN_TEXT);
    let row = size * 1.6;
    let log = d.log((body.height() / row) as usize);
    if log.is_empty() {
        p.text(body.left_top(), Align2::LEFT_TOP, "—", font(size), th.text.gamma_multiply(0.5));
    }
    let ago_w = p.layout_no_wrap("888 min".into(), font(size), Color32::WHITE).size().x + 10.0;
    for (k, e) in log.iter().enumerate() {
        let y = body.top() + k as f32 * row + row / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, &e.ago, font(size), th.primary);
        let col = if e.notice { th.accent } else { th.text };
        let w = body.width() - ago_w;
        text_in(p, pos2(body.left() + ago_w, y), Align2::LEFT_CENTER, &cut(p, &e.text, size, w, font), size, w, font, col);
    }
}

fn pulse(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some(pulse) = d.pulse() else { return };
    let col = if pulse.high { th.alert } else { th.primary };
    let text_w = s.big * 3.0;
    let trace = Rect::from_min_max(body.min, pos2(body.right() - text_w - 6.0, body.bottom()));
    // slow, fixed paper speed: wider tiles show more waves, never denser ones
    let secs = (trace.width() / 40.0).max(2.0) as f64;
    let mid = trace.center().y + trace.height() * 0.15;
    let amp = trace.height() * 0.55;
    let waves = secs * pulse.rate;
    let pts: Vec<Pos2> = (0..=(trace.width() as usize / 2))
        .map(|k| {
            let x = trace.left() + k as f32 * 2.0;
            let back = ((trace.right() - x) / trace.width()) as f64 * waves;
            pos2(x, mid - heartbeat((pulse.phase - back).rem_euclid(1.0) as f32) * amp)
        })
        .collect();
    p.add(Shape::line(pts.clone(), Stroke::new(5.0, col.gamma_multiply(0.15))));
    p.add(Shape::line(pts, Stroke::new(2.0, col)));
    crate::paint::scrolling(p);
    let num = if pulse.high { th.alert } else { th.text };
    p.text(pos2(body.right(), body.center().y), Align2::RIGHT_CENTER, format!("{:.0}", pulse.bpm), display(s.big * 1.2), num);
    p.text(pos2(body.right(), body.center().y + s.big * 0.8), Align2::RIGHT_TOP, "bpm", font(s.small), th.primary);
}

/// Where the power panel's parts sit. Drawing and hit-testing both use it, so they cannot drift apart.
struct PowerLayout {
    /// Reactor first, then engines, weapons, shields.
    keys: [Rect; 4],
    /// Indicator lamps for the groups the game cannot switch: a column beside the buttons
    /// (`stacked`) or a row below them, whichever leaves the buttons larger.
    lamps: Rect,
    stacked: bool,
}

fn power_layout(body: Rect, unit: f32) -> PowerLayout {
    let body = boxed(body, unit);
    let (gap, apart) = (8.0, 10.0);     // between buttons; extra between the reactor and the groups it feeds
    let keys_w = |side: f32| 4.0 * side + 3.0 * gap + apart;
    // lamps beside the buttons or below them: take what leaves the square buttons larger
    let col_w = (body.width() * 0.22).clamp(76.0, 150.0);
    let row_h = (body.height() * 0.22).clamp(16.0, 34.0);
    let beside = ((body.width() - col_w - 2.0 * gap - 3.0 * gap - apart) / 4.0).min(body.height());
    let below = ((body.width() - 3.0 * gap - apart) / 4.0).min(body.height() - row_h - gap);
    let stacked = beside >= below;
    let side = beside.max(below);
    // the block sits in the middle, so spare room is shared around it instead of gathering in one place
    let (w, h) = if stacked { (keys_w(side) + 2.0 * gap + col_w, side) } else { (keys_w(side), side + gap + row_h) };
    let origin = pos2(body.center().x - w / 2.0, body.center().y - h / 2.0);
    let key = |k: usize| {
        let x = origin.x + k as f32 * (side + gap) + if k > 0 { apart } else { 0.0 };
        Rect::from_min_size(pos2(x, origin.y), vec2(side, side))
    };
    let lamps = if stacked {
        Rect::from_min_size(pos2(origin.x + w - col_w, origin.y), vec2(col_w, side))
    } else {
        Rect::from_min_size(pos2(origin.x, origin.y + side + gap), vec2(w, row_h))
    };
    PowerLayout { keys: [key(0), key(1), key(2), key(3)], lamps, stacked }
}

/// Body of a widget made of boxes (lamps, buttons): they fill it right up to its top, so without
/// more room they sit on the tile's label.
fn boxed(body: Rect, unit: f32) -> Rect {
    Rect::from_min_max(pos2(body.left(), body.top() + (unit * 0.05).clamp(3.0, 7.0)), body.max)
}

/// Lit pushbutton as on an overhead panel: bezel, cap that sinks when pressed, legend above a lit
/// field. `on` and `press` are eased 0..1.
#[allow(clippy::too_many_arguments)]
fn pushbutton(p: &Painter, r: Rect, th: &Theme, legend: &str, legend_size: f32, on: f32, press: f32, pending: bool, now: f64, core: bool) {
    let shape = |r: Rect| outline(r, th.corner);
    // bezel: a dark frame with a light upper edge, the cap sits inside
    p.add(Shape::convex_polygon(shape(r), th.bg.lerp_to_gamma(Color32::BLACK, 0.35), Stroke::new(1.0, th.text.gamma_multiply(0.22))));
    let cap = r.shrink(3.0).translate(vec2(0.0, 1.5 * press));
    let face = th.panel.lerp_to_gamma(th.primary, 0.14 + 0.06 * on).lerp_to_gamma(Color32::BLACK, 0.25 * press);
    p.add(Shape::convex_polygon(shape(cap), face, Stroke::new(1.0, th.primary.gamma_multiply(0.45 + 0.45 * on))));
    // a light line along the cap's upper edge, gone while it is pressed in
    let edge = cap.shrink2(vec2(cap.width() * 0.16, 0.0));
    p.line_segment([pos2(edge.left(), cap.top() + 2.0), pos2(edge.right(), cap.top() + 2.0)], Stroke::new(1.0, th.text.gamma_multiply(0.18 * (1.0 - press))));

    let inner = cap.shrink((cap.height() * 0.1).clamp(3.0, 8.0));
    let field_h = (inner.height() * 0.4).clamp(12.0, 34.0);
    let field = Rect::from_min_max(pos2(inner.left(), inner.bottom() - field_h), inner.max);
    let top = Rect::from_min_max(inner.min, pos2(inner.right(), field.top() - 2.0));
    let blink = ((now * std::f64::consts::TAU * 1.2).sin() * 0.5 + 0.5) as f32;
    let lit = if pending { th.warn.gamma_multiply(0.35 + 0.65 * blink) } else { th.accent };
    let glow = if pending { 1.0 } else { on };
    if core && top.height() > legend_size * 2.6 {
        // the reactor's core between legend and field: charges up, then a segment circles while it runs
        let c = pos2(top.center().x, top.top() + legend_size * 1.3 + (top.height() - legend_size * 1.3) / 2.0);
        let rad = ((top.height() - legend_size * 1.3) * 0.36).min(top.width() * 0.3).max(4.0);
        let w = (rad * 0.28).clamp(2.0, 5.0);
        arc(p, c, rad, 0.0, 360.0, Stroke::new(w, track(th)));
        if on > 0.0 {
            glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * on, w, th.primary);
            let a = (now * 90.0 % 360.0) as f32;
            arc(p, c, rad * 0.55, a, a + 120.0, Stroke::new(w * 0.7, th.accent.gamma_multiply(on)));
            p.circle_filled(c, rad * 0.22, th.accent.gamma_multiply(on));
            p.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        text_in(p, pos2(top.center().x, top.top()), Align2::CENTER_TOP, legend, legend_size, top.width(), font, th.text);
    } else {
        text_in(p, top.center(), Align2::CENTER_CENTER, legend, legend_size, top.width(), font, th.text);
    }
    // lit field: dark glass when off, glowing when on, amber while the game has not answered
    if glow > 0.01 {
        p.rect_filled(field.expand(2.5), 3.0, lit.gamma_multiply(0.22 * glow));
    }
    p.rect(field, 2.0, th.bg.lerp_to_gamma(lit, 0.85 * glow), Stroke::new(1.0, th.text.gamma_multiply(0.2).lerp_to_gamma(lit, glow)), StrokeKind::Inside);
    let word = &th.word(tr(if on > 0.5 { "On" } else { "Off" }));
    let size = fitted(p, word, (field.height() * 0.62).max(MIN_TEXT), field.width() - 6.0, display);
    p.text(field.center(), Align2::CENTER_CENTER, word, display(size), th.text.gamma_multiply(0.4).lerp_to_gamma(th.bg, glow));
    if pending {
        p.ctx().request_repaint();
    }
}

/// Power as an overhead panel: the reactor and one lit pushbutton per group the game can switch,
/// a row of indicator lamps for the groups it only reports. The game knows on/off only, no power
/// distribution.
fn power(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes, unit: f32, keys: &PowerKeys) {
    let Some(pw) = d.power() else { return };
    let lay = power_layout(body, unit);
    let ease = |id: &str, on: bool, secs: f32| p.ctx().animate_bool_with_time(Id::unique(("power", id)), on, secs);
    let live = ease("live", pw.groups[0], 0.35);
    let mut lamps = pw.lamps;
    // a button the game offers no action for only reports: it joins the lamps
    for (k, (legend, ..)) in POWER_BUTTONS.iter().enumerate().skip(1) {
        if !keys.pressable[k] {
            lamps.insert(k - 1, (legend, pw.groups[k]));
        }
    }

    // bus from the reactor behind the buttons, energised while the reactor runs
    let wire = th.text.gamma_multiply(0.2).lerp_to_gamma(th.primary, live);
    let bus_y = lay.keys[1].center().y;
    let bus = [pos2(lay.keys[0].right(), bus_y), pos2(lay.keys[3].center().x, bus_y)];
    p.line_segment(bus, Stroke::new(5.0, th.primary.gamma_multiply(0.15 * live)));
    p.line_segment(bus, Stroke::new(2.0, wire));

    // one legend size for all buttons: the longest word sets it
    let legend_w = lay.keys[1].width() - 16.0;
    let legend = POWER_BUTTONS.iter().fold(s.small * 1.15, |size, (l, ..)| fitted(p, &th.word(tr(l)), size, legend_w.min(lay.keys[0].width() - 16.0), font));
    for (k, (name, ..)) in POWER_BUTTONS.iter().enumerate() {
        if k > 0 && !keys.pressable[k] {
            continue;
        }
        let on = ease(name, pw.groups[k], 0.25);
        let press = ease(&format!("{name}_press"), keys.pressed[k], 0.08);
        pushbutton(p, lay.keys[k], th, &th.word(tr(name)), legend, on, press, keys.pending[k], d.now, k == 0);
    }

    // indicator lamps: flat fields without a bezel, plainly not buttons
    let (gap, n) = (if lay.stacked { 4.0 } else { 6.0 }, lamps.len() as f32);
    let (lw, lh) = if lay.stacked {
        (lay.lamps.width(), (lay.lamps.height() - gap * (n - 1.0)) / n)
    } else {
        ((lay.lamps.width() - gap * (n - 1.0)) / n, lay.lamps.height())
    };
    let size = lamps.iter().fold((lh * 0.6).clamp(MIN_TEXT, s.small * 1.1), |size, (l, _)| fitted(p, &th.word(tr(l)), size, lw - 22.0, font));
    for (k, (label, on)) in lamps.iter().enumerate() {
        let at = if lay.stacked { vec2(0.0, k as f32 * (lh + gap)) } else { vec2(k as f32 * (lw + gap), 0.0) };
        let r = Rect::from_min_size(lay.lamps.min + at, vec2(lw, lh));
        let t = ease(label, *on, 0.35) * (0.35 + 0.65 * live);
        // a group with a button may be off on purpose, the others always should run
        let off = if POWER_BUTTONS.iter().any(|b| b.0 == *label) { 0.0 } else { 1.0 - ease(label, *on, 0.35) };
        let fill = th.panel.lerp_to_gamma(th.primary, 0.22 * t).lerp_to_gamma(th.off, off);
        p.rect(r, 2.0, fill, Stroke::new(1.0, th.text.gamma_multiply(0.2).lerp_to_gamma(th.primary, t).lerp_to_gamma(th.off, off)), StrokeKind::Inside);
        let led = pos2(r.left() + 9.0, r.center().y);
        p.circle_filled(led, 5.5, th.accent.gamma_multiply(0.22 * t));
        p.circle_stroke(led, 3.0, Stroke::new(1.0, th.text.gamma_multiply(0.4 * (1.0 - t)).lerp_to_gamma(Theme::over(th.off), off)));
        p.circle_filled(led, 3.0 * t, th.accent);
        p.text(pos2((r.left() + 16.0 + r.right()) / 2.0, r.center().y), Align2::CENTER_CENTER, th.word(tr(label)), font(size), th.text.gamma_multiply(0.45 + 0.55 * t).lerp_to_gamma(Theme::over(th.off), off));
    }
}

/// Big value on the left, detail lines under it, sparkline filling the right part. Returns each
/// detail line's slot, so a caller can draw into a line it left empty.
fn stat(p: &Painter, body: Rect, th: &Theme, s: &Sizes, x: &Stat) -> Vec<Rect> {
    let col = th.tone(x.tone);
    let text_w = (body.width() * 0.45).min(body.width() - 30.0);
    let big = (s.big * 1.1).min(body.height() * 0.45);
    text_in(p, body.left_top(), Align2::LEFT_TOP, &x.value, big, text_w - 6.0, display, col);
    let small = s.small.min((body.height() - big * 1.15) / x.details.len().max(1) as f32 - 2.0).max(MIN_TEXT);
    let mut slots = Vec::new();
    for (k, line) in x.details.iter().enumerate() {
        let y = body.top() + big * 1.15 + k as f32 * (small + 2.0);
        if y + small > body.bottom() + 2.0 {
            break;
        }
        slots.push(Rect::from_min_size(pos2(body.left(), y), vec2(text_w - 6.0, small)));
        text_in(p, pos2(body.left(), y), Align2::LEFT_TOP, line, small, text_w - 6.0, font, th.text.gamma_multiply(0.8));
    }
    let chart = Rect::from_min_max(pos2(body.left() + text_w, body.top() + 2.0), body.right_bottom());
    p.rect_stroke(chart, 2.0, Stroke::new(1.0, track(th)), StrokeKind::Inside);
    sparkline(p, chart.shrink(3.0), &x.history, x.max, col);
    slots
}

/// "3 hitches" (the newest report) in `line`, followed by a chip with the sum of the window (Σ, count,
/// window), amber at the rate the health heuristic calls "many".
fn hitch_window(p: &Painter, line: Option<Rect>, th: &Theme, h: &Hitches) {
    let Some(line) = line else { return };
    let (edge, val) = if h.many { (th.warn, th.warn) } else { (th.primary.gamma_multiply(0.5), th.text) };
    let label = format!("{} {}", h.latest, tr("hitches"));
    let chip_text = format!("{} / {} s", h.sum, h.window_s);
    // label, gap, chip (padding, Σ, its gap, text) shrink together to fit the line; measured with the
    // widest chip, so the size stays the same whichever window is chosen and however many there were
    let natural = |size: f32| {
        let w = |t: &str, size: f32| p.layout_no_wrap(steady(t), font(size), Color32::WHITE).size().x;
        w(&label, size) + size * 0.5 + size * 0.4 * 2.0 + size * 0.6 + size * 0.3 + w("888 / 120 S", size * 0.78)
    };
    let size = line.height() * (line.width() / natural(line.height())).min(1.0);
    let text_col = th.text.gamma_multiply(0.8);
    let lr = p.text(line.left_center(), Align2::LEFT_CENTER, label, font(size), text_col);
    // the chip stays within the line's height, so it never touches the line above
    let g = p.layout_no_wrap(chip_text, font((size * 0.78).max(MIN_TEXT)), val);
    let pad = size * 0.4;
    let sigma = size * 0.5;
    let chip = Rect::from_min_size(
        pos2(lr.right() + size * 0.5, line.center().y - size / 2.0),
        vec2(pad + sigma + size * 0.3 + g.size().x + pad, size),
    );
    p.rect(chip, 2.0, th.panel.gamma_multiply(0.9), Stroke::new(1.0, edge), StrokeKind::Inside);
    // Σ drawn as lines: the display font has no Greek
    let (l, t, h) = (chip.left() + pad, chip.center().y - sigma * 0.55, sigma * 1.1);
    let pts = [pos2(l + sigma, t), pos2(l, t), pos2(l + sigma * 0.55, t + h / 2.0), pos2(l, t + h), pos2(l + sigma, t + h)];
    p.add(Shape::line(pts.to_vec(), Stroke::new((size * 0.11).max(1.2), val)));
    p.galley(pos2(l + sigma + size * 0.3, chip.center().y - g.size().y / 2.0), g, val);
}

fn frame_times(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some((rows, max)) = d.frame_times() else { return };
    let row_h = body.height() / rows.len().max(1) as f32;
    let label_w = s.small * 4.2;
    let val_w = s.small * 4.0;
    // the slowest of the three sets the frame time, so it gets the accent colour
    let slowest = rows.iter().map(|r| r.1).fold(0.0, f32::max);
    for (k, (label, v)) in rows.iter().enumerate() {
        let y = body.top() + k as f32 * row_h + row_h / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, *label, font(s.small), th.ink);
        p.text(pos2(body.right(), y), Align2::RIGHT_CENTER, num(format!("{v:.1} ms")), display(s.small), th.text);
        let h = (row_h * 0.38).clamp(5.0, 14.0);
        let r = Rect::from_min_max(pos2(body.left() + label_w, y - h / 2.0), pos2(body.right() - val_w, y + h / 2.0));
        bar(p, r, v / max, if *v == slowest { th.accent } else { th.primary }, th);
    }
}

fn server_health(p: &Painter, body: Rect, d: &Data, th: &Theme, s: &Sizes) {
    let Some((word, tone, reasons)) = d.server_health() else {
        p.text(body.left_top(), Align2::LEFT_TOP, "—", display(s.big), th.text);
        return;
    };
    let mut col = th.tone(tone);
    if tone == Tone::Alert {
        col = col.gamma_multiply(0.55 + 0.45 * ((d.now * 4.0).sin() * 0.5 + 0.5) as f32);
    }
    let text = th.word(tr(word));
    let dot = pos2(body.left() + s.big * 0.35, body.top() + s.big * 0.55);
    p.circle_filled(dot, s.big * 0.5, col.gamma_multiply(0.2));
    p.circle_filled(dot, s.big * 0.25, col);
    // shrink long states ("CRASH SUSPECTED") to the tile width
    let room = body.width() - s.big * 0.9;
    let wide = p.layout_no_wrap(text.clone(), display(s.big * 0.9), col).size().x;
    let size = s.big * 0.9 * (room / wide).min(1.0);
    p.text(pos2(body.left() + s.big * 0.9, body.top() + (s.big * 0.9 - size) / 2.0), Align2::LEFT_TOP, text, display(size), col);
    for (k, reason) in reasons.iter().enumerate() {
        let y = body.top() + s.big * 1.3 + k as f32 * (s.small + 3.0);
        if y + s.small > body.bottom() + 2.0 {
            break;
        }
        p.text(pos2(body.left(), y), Align2::LEFT_TOP, format!("· {}", tr(reason)), font(s.small), th.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_panel_parts_stay_inside_and_apart() {
        for (w, h) in [(280.0, 110.0), (900.0, 330.0)] {
            let body = Rect::from_min_size(pos2(10.0, 20.0), vec2(w, h));
            let lay = power_layout(body, h / 2.0);
            let parts: Vec<Rect> = lay.keys.iter().copied().chain([lay.lamps]).collect();
            for (i, a) in parts.iter().enumerate() {
                assert!(body.expand(0.01).contains_rect(*a), "{a:?} leaves {body:?}");
                // the reactor spans the full height; every other pair keeps apart
                for b in &parts[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn widest_covers_every_unit() {
        assert_eq!(widest("24.6 Mm/s"), "88.8 Gm/s");
        assert_eq!(widest("950 m"), "888 Gm");
        assert_eq!(widest("12.5 km"), "88.8 Gm");
        assert_eq!((widest("ETA 46 s"), widest("ETA 18 min")), ("ETA 88 min".into(), "ETA 88 min".into()));
    }

    fn tile(w: u8, h: u8) -> Tile {
        Tile { label: "", kind: Kind::Button, action: None, w, h, needs_value: false, words: ["Off", "On"] }
    }

    #[test]
    fn pack_fills_gaps_next_to_tall_tiles() {
        // 2x2 widget, then four 1x1 tiles in a 3-column grid: two go beside it, two below
        let tiles = [tile(2, 2), tile(1, 1), tile(1, 1), tile(1, 1), tile(1, 1)];
        assert_eq!(pack(&tiles, 3), vec![(0, 0), (2, 0), (2, 1), (0, 2), (1, 2)]);
    }

    #[test]
    fn the_two_limiter_keys_share_a_row() {
        let tiles = crate::pages::tiles(crate::pages::PageId::Ifcs);
        let at = |label: &str| tiles.iter().position(|t| t.label == label).unwrap();
        for cols in 2..=8 {
            let cells = pack(&tiles, cols);
            let (less, more) = (cells[at("Limit -")], cells[at("Limit +")]);
            assert_eq!(more, (less.0 + 1, less.1), "{cols} columns");
        }
    }

    #[test]
    fn pack_clamps_wide_tiles_to_the_grid() {
        assert_eq!(pack(&[tile(3, 1), tile(1, 1)], 2), vec![(0, 0), (0, 1)]);
    }
}
