//! Manual: the ship's papers. Technical drawings with dimension lines, numbered parts lists,
//! checklists and ruled tables, on white paper by day and on dark paper by night.

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, emath::GuiRounding as _, pos2, vec2};

use super::classic;
use super::layout::{arrange, group, hero, keys, Block, Grid, Hero};
use super::leaf;
use super::parts::{self, based, button_text, hold_fill, ship, stripes, words, words_mid, Ink};
use super::{Alarm, Face, Fonts, Page, Plan, Skin, Standby, Tab};
use crate::i18n::tr;
use crate::icons;
use crate::pages::{self, PageId, Widget};
use crate::paint::{arc, cut, display, ease, fitted, font, icon, lines, outline, remembered, star, text_in, MIN_TEXT};
use crate::model::{Now, Paint, Shown, View};
use crate::readings::{heartbeat, level_tone, split_distance, Data, Charge, Flight, Lamp};
use crate::theme::{legible, rgb, Corner, GaugeStyle, Theme, Tone};
use crate::tiles::{is_emote, Look, TileView};

pub struct Manual {
    pub night: bool,
}

const GRID: Grid = Grid { gap: 1.0, block: 9.0, min_w: 106.0, title: 32.0, pad: 0.0 };
/// Marker colours; the type on them is dark and white.
const YELLOW: Color32 = rgb(0xFFD42A);
const DARK: Color32 = rgb(0x1A1206);
const RED: Color32 = rgb(0xC4271B);

/// The ship from the side, nose right (own drawing).
const SIDE: [[f32; 2]; 14] = [
    [50.0, 3.0], [30.0, -3.0], [20.0, -9.0], [6.0, -12.0], [-12.0, -9.0], [-30.0, -8.0], [-37.0, -22.0], [-46.0, -22.0], [-44.0, -5.0],
    [-50.0, -2.0], [-50.0, 5.0], [-42.0, 8.0], [-8.0, 10.0], [28.0, 8.0],
];

/// A ship that mines or salvages from the side: containers on its back, a tool arm below the cab.
const INDUSTRIAL_SIDE: [[f32; 2]; 33] = [
    [26.0, -12.0], [38.0, -9.0], [45.0, -4.0], [47.0, 0.0], [47.0, 6.0], [43.0, 9.0], [26.0, 9.0], [26.0, 11.6], [40.0, 11.6],
    [42.0, 10.4], [51.0, 10.4], [51.0, 12.8], [48.0, 14.8], [40.0, 15.2], [38.0, 16.4], [14.0, 16.0], [10.0, 12.4],
    [-40.0, 12.4], [-50.0, 8.0], [-50.0, -4.0], [-42.0, -7.0], [-39.0, -7.0], [-39.0, -15.5], [-22.5, -15.5], [-22.5, -12.0],
    [-20.5, -12.0], [-20.5, -15.5], [-4.0, -15.5], [-4.0, -12.0], [-2.0, -12.0], [-2.0, -15.5], [14.5, -15.5], [14.5, -12.0],
];

/// The hull of the rover (`parts::vehicle`) from the side, nose right, with the ground at 0.
const ROVER_SIDE: [[f32; 2]; 12] = [
    [51.0, 18.0], [44.0, 25.0], [22.0, 31.0], [6.0, 39.0], [-9.0, 40.0], [-16.0, 35.0], [-44.0, 34.0], [-49.0, 29.0], [-49.0, 20.0],
    [-44.0, 13.0], [18.0, 11.0], [40.0, 13.0],
];

/// The hull of the hover bike from the side, the same way round.
const BIKE_SIDE: [[f32; 2]; 14] = [
    [46.0, 22.0], [38.0, 29.0], [26.0, 34.0], [17.0, 36.0], [11.0, 30.0], [-2.0, 28.0], [-14.0, 30.0], [-20.0, 36.0], [-44.0, 38.0],
    [-49.0, 34.0], [-46.0, 28.0], [-22.0, 22.0], [14.0, 19.0], [40.0, 18.0],
];

fn line(p: &Painter, pts: &[Pos2], w: f32, col: Color32) {
    p.add(Shape::line(pts.to_vec(), Stroke::new(w, col)));
}

fn hair(th: &Theme) -> Color32 {
    th.panel.lerp_to_gamma(th.text, 0.3)
}

/// Centre line: long dash, dot, long dash.
fn centre(p: &Painter, a: Pos2, b: Pos2, th: &Theme) {
    p.extend(Shape::dashed_line_with_offset(&[a, b], Stroke::new(1.0, th.text.gamma_multiply(0.6)), &[16.0, 3.0], &[4.0, 4.0], 0.0));
}

/// Arrow head with its tip at `at`, pointing along `deg`.
fn head(p: &Painter, at: Pos2, deg: f32, s: f32, col: Color32) {
    let (dir, side) = (Vec2::angled(deg.to_radians()), Vec2::angled((deg + 90.0).to_radians()));
    p.add(Shape::convex_polygon(vec![at, at - dir * s + side * s * 0.33, at - dir * s - side * s * 0.33], col, Stroke::NONE));
}

/// Dimension line with an arrow at both ends and its measure in the middle.
fn measure(p: &Painter, a: Pos2, b: Pos2, text: &str, name: &str, size: f32, th: &Theme) {
    line(p, &[a, b], 1.2, th.text);
    let deg = (b - a).angle().to_degrees();
    head(p, b, deg, 11.0, th.text);
    head(p, a, deg + 180.0, 11.0, th.text);
    let c = a + (b - a) / 2.0;
    let g = p.layout_no_wrap(text.to_owned(), display(size), th.text);
    let n = p.layout_no_wrap(name.to_owned(), font(size * 0.74), th.ink);
    let plate = Rect::from_center_size(c, vec2(g.size().x.max(n.size().x) + 8.0, g.size().y + n.size().y - 2.0));
    p.rect_filled(plate, 0.0, th.panel);
    let y = plate.top() + g.size().y - 3.0;
    p.galley(pos2(c.x - g.size().x / 2.0, plate.top()), g, th.text);
    p.galley(pos2(c.x - n.size().x / 2.0, y), n, th.ink);
}

/// A number in a circle, as on a parts drawing.
fn balloon(p: &Painter, c: Pos2, r: f32, n: usize, th: &Theme) {
    p.circle(c, r, th.panel, Stroke::new(1.6, th.text));
    p.text(c, Align2::CENTER_CENTER, n.to_string(), display(r * 1.3), th.text);
}

/// Level on a ruler: name and value above, the fill standing on the scale.
#[allow(clippy::too_many_arguments)]
fn ruler(p: &Painter, r: Rect, name: &str, value: &str, held: bool, v: f32, mark: Option<f32>, size: f32, th: &Theme) {
    let mut vw = p.layout_no_wrap(value.to_owned(), display(size), th.text).size().x;
    if held {
        let mark = size * 0.34;
        remembered(p, pos2(r.right() - vw - 5.0 - mark, r.top() + size * 0.62), mark, th.text);
        vw += 5.0 + 2.6 * mark;
    }
    text_in(p, r.left_top(), Align2::LEFT_TOP, name, size, r.width() - vw - 8.0, font, th.ink);
    p.text(r.right_top(), Align2::RIGHT_TOP, value, display(size), th.text);
    let base = r.bottom() - (r.height() * 0.24).clamp(7.0, 12.0);
    let top = r.top() + size * 1.3;
    let low = level_tone(v) != Tone::Normal && mark.is_none();
    let full = Rect::from_min_max(pos2(r.left(), top), pos2(r.left() + r.width() * v.clamp(0.0, 1.0), base));
    p.rect_filled(full, 0.0, if low { YELLOW } else { th.primary });
    if let Some(m) = mark {
        let x = r.left() + r.width() * m.clamp(0.0, 1.0);
        line(p, &[pos2(x, top + 1.0), pos2(x, r.bottom())], 2.0, th.text);
    }
    line(p, &[pos2(r.left(), base), pos2(r.right(), base)], 1.2, th.text);
    let n = if r.width() < 90.0 { 10 } else { 20 };
    for k in 0..=n {
        let x = r.left() + r.width() * k as f32 / n as f32;
        let long = k % (n / 4) == 0;
        line(p, &[pos2(x, base), pos2(x, if long { r.bottom() } else { base + (r.bottom() - base) * 0.6 })], 1.0, th.text);
    }
}

/// A sheet with a drawn edge.
fn sheet(p: &Painter, r: Rect, th: &Theme) {
    p.rect(r, 0.0, th.panel, Stroke::new(1.5, th.text), StrokeKind::Inside);
}

impl Skin for Manual {
    fn id(&self) -> &'static str {
        if self.night { "manual-night" } else { "manual" }
    }

    fn name(&self) -> &'static str {
        if self.night { "Manual (night)" } else { "Manual (day)" }
    }

    fn fonts(&self) -> Fonts {
        Fonts {
            body: Face { name: "barlow", bytes: include_bytes!("../../assets/fonts/BarlowSemiCondensed-SemiBold.ttf"), weight: None },
            display: Face { name: "barlow-bold", bytes: include_bytes!("../../assets/fonts/BarlowSemiCondensed-Bold.ttf"), weight: None },
            matrix: None,
        }
    }

    fn type_size(&self) -> f32 {
        15.5
    }

    fn dress(&self, maker: Theme) -> Theme {
        let p = maker.primary;
        let (bg, panel, text) = if self.night {
            let panel = rgb(0x101010).lerp_to_gamma(p, 0.08);
            (rgb(0x0B0B0B).lerp_to_gamma(p, 0.05), panel, legible(maker.text, Color32::WHITE, &[panel], 11.0))
        } else {
            (rgb(0xE1E4E6).lerp_to_gamma(p, 0.06), rgb(0xFBFCFC), rgb(0x0E1417).lerp_to_gamma(p, 0.1))
        };
        let away = if self.night { Color32::WHITE } else { Color32::BLACK };
        let ink = legible(p, away, &[bg, panel], 4.8);
        Theme {
            bg,
            panel,
            // the fill has to stand out from the paper
            primary: legible(p, away, &[panel], if self.night { 2.4 } else { 1.7 }),
            accent: ink,
            warn: legible(if self.night { YELLOW } else { rgb(0xA86F00) }, away, &[bg, panel], 4.6),
            alert: legible(RED, away, &[bg, panel], 4.8),
            text,
            ink,
            corner: Corner::Round(0.0),
            stroke: 1.0,
            gap: 6.0,
            gauge: GaugeStyle::Bar,
            uppercase: false,
            caps: false,
            ..maker
        }
    }

    fn margin(&self) -> f32 {
        2.0
    }

    fn layout(&self, mut page: Page, _th: &Theme) -> Plan {
        // room for the last block's edge
        page.room.y -= 2.0;
        let w = page.room.x;
        let low = w < 480.0;
        let lamps = || keys(1, if low { 54.0 } else { 28.0 }, if low { 58.0 } else { 32.0 }, parts::LAMP_ROW);
        let blocks = match page.id {
            PageId::Pilot => vec![
                hero(&["Shields", "Flight", "Heading", "Fuel", "G"], if low { 470.0 } else { (w * 0.58).clamp(330.0, 480.0) }),
                lamps(),
                parts::pilot(low, 58.0, 84.0),
            ],
            PageId::Drive => vec![
                hero(&["Drive", "Hull", "Heading", "Fuel"], if low { 470.0 } else { (w * 0.72).clamp(340.0, 520.0) }),
                keys(3, 64.0, 100.0, &[("Power", 1), ("Lights", 1), ("Doors", 1)]),
            ],
            PageId::Ship => {
                let on = if low { vec![] } else { LIST.to_vec() };
                vec![
                    Block::Hero(Hero { shows: &["Vehicle"], h: if low { 300.0 } else { (w * 0.72).clamp(390.0, 560.0) }, grow: 1.0, on }),
                    keys(1, 46.0, 56.0, &[("Power plant", 1), ("Weapons", 1), ("Shields", 1), ("Engines", 1)]),
                    keys(4, 58.0, 84.0, &[
                        ("Doors", 1), ("Door lock", 1), ("Toggle ports", 1), ("Lights", 1), ("Night vision", 1),
                        ("Scan mode", 1), ("Mining mode", 1), ("Salvage mode", 1),
                    ]),
                ]
            }
            PageId::Weapons => vec![
                hero(&["Weapons"], (w * 0.5).clamp(290.0, 440.0)),
                keys(2, 46.0, 66.0, &[
                    ("Guns mode", 1), ("Gimbals", 1), ("Staggered", 1), ("Mode", 1), ("Precision lines", 1), ("PIP", 1), ("Fade PIP", 1), ("Large UI", 1),
                ]),
            ],
            PageId::Ifcs => {
                let mut left = parts::ifcs(1, 46.0, 92.0);
                let right = left.split_off(1);
                vec![Block::Side { min_w: 480.0, parts: vec![(1.0, left), (1.0, right)] }]
            }
            PageId::SelfPage => vec![
                hero(&["Vitals", "Pulse"], (w * 0.5).clamp(290.0, 440.0)),
                keys(5, 50.0, 62.0, &[
                    ("Body", 1), ("Outside", 1), ("Breathable", 1), ("Pressure", 1), ("Gravity", 1), ("Radiation", 1), ("CrimeStat", 1), ("aUEC", 1),
                    ("Intoxication", 1), ("Location", 2),
                ]),
                keys(1, 70.0, 88.0, &[("Contract", 1)]),
                keys(5, 58.0, 84.0, &[("mobiGlas", 1), ("Starmap", 1), ("Flashlight", 1), ("Helmet", 1), ("Wipe visor", 1)]),
            ],
            PageId::Social => {
                let favs: Vec<_> = page.tiles[..page.favs].iter().map(|t| (t.label, 1)).collect();
                vec![keys(3, 116.0, 160.0, &favs)]
            }
            PageId::Mining => vec![
                keys(2, 100.0, 220.0, &[("Laser type", 1), ("Mode", 1)]),
                group("Modules", 4, 84.0, 170.0, &[("Module 1", 1), ("Module 2", 1), ("Module 3", 1), ("Perm. module", 1)]),
                group("Cargo", 1, 72.0, 100.0, &[("Jettison volatile cargo", 1)]),
            ],
            PageId::Salvage => parts::salvage(3, 60.0, 100.0),
            PageId::Log => vec![
                keys(4, 60.0, 76.0, &[("In game", 1), ("In vehicle", 1), ("Deaths", 1), ("Earned", 1)]),
                hero(&["Log"], 260.0),
            ],
            PageId::Mission => vec![hero(&["Contract", "Objective", "Client", "Time left", "Objectives"], 330.0)],
            PageId::Debug | PageId::Status | PageId::Blueprints | PageId::Scanning => vec![],
        };
        let rest = match page.id {
            PageId::Social => (if low { 4 } else { 6 }, 88.0, 130.0),
            _ => (4, 96.0, 210.0),
        };
        let grid = if page.id == PageId::Social { Grid { min_w: 78.0, ..GRID } } else { GRID };
        let mut plan = arrange(page, blocks, rest, &grid);
        plan.height += 2.0;
        plan
    }

    fn tabs(&self, p: &Painter, tabs: &[Tab], x: f32, th: &Theme) {
        let (Some(first), Some(last)) = (tabs.first().map(|t| t.rect), tabs.last().map(|t| t.rect)) else { return };
        line(p, &[first.left_bottom() - vec2(0.0, 1.0), last.right_bottom() - vec2(0.0, 1.0)], 1.5, th.text);
        p.rect_filled(first.translate(vec2(x * (first.width() + th.gap), 0.0)), 0.0, th.text);
        for t in tabs {
            let face = if t.on > 0.5 { display } else { font };
            text_in(p, t.rect.center(), Align2::CENTER_CENTER, &t.text, 18.0, t.rect.width() - 8.0, face, th.text.lerp_to_gamma(th.panel, t.on));
        }
    }

    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme) {
        let k = if hovered { 0.15 } else { 0.0 } + 0.4 * press;
        let fill = if strong { th.accent } else { th.panel.lerp_to_gamma(th.primary, k) };
        p.rect(r, 0.0, fill, Stroke::new(1.0, if strong { th.accent } else { hair(th) }), StrokeKind::Inside);
    }

    fn group(&self, p: &Painter, title: &str, r: Rect, th: &Theme) {
        p.text(pos2(r.left() + 1.0, r.top() + 17.0), Align2::LEFT_CENTER, title, display(18.0), th.text);
    }

    fn block(&self, p: &Painter, r: Rect, th: &Theme) {
        p.rect_filled(r.expand(1.5), 0.0, th.text);
    }

    fn hero(&self, p: &Painter, page: PageId, r: Rect, d: &Data, th: &Theme) {
        match page {
            PageId::Ship => parts_drawing(p, r, d, th),
            PageId::Weapons => guns(p, r, d, th),
            PageId::SelfPage => figure(p, r, d, th),
            PageId::Log => logbook(p, r, d, th),
            PageId::Mission => order(p, r, d, th),
            _ => views(p, r, d, th),
        }
    }

    /// The ship as a drawing, laid up; a scan line runs over it.
    fn search(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) {
        p.rect_filled(r, 0.0, th.panel);
        let k = (r.width() / 58.0).min(r.height() / 64.0);
        let c = r.center() - vec2(0.0, 2.0 * k);
        let hull = ship(c, k, false);
        if s.found {
            icon(p, icons::ship(false), Vec2::splat(512.0), parts::ship_rect(c, k), tinted(th));
        }
        let (half, up, down) = (20.7 * k, 23.0 * k, 23.0 * k);
        centre(p, c - vec2(0.0, up + 3.0 * k), c + vec2(0.0, down + 2.0 * k), th);
        centre(p, c - vec2(half + 4.0 * k, 0.0), c + vec2(half + 4.0 * k, 0.0), th);
        p.add(Shape::closed_line(hull, Stroke::new(2.2, th.text)));
        p.add(Shape::closed_line(vec![c - vec2(0.0, 15.0 * k), c + vec2(1.8 * k, -7.0 * k), c + vec2(-1.8 * k, -7.0 * k)], Stroke::new(1.3, th.text)));
        p.circle_stroke(c + vec2(0.0, 3.0 * k), 2.6 * k, Stroke::new(1.5, th.text));
        let y = c.y + down + 4.0 * k;
        for x in [-half, half] {
            line(p, &[pos2(c.x + x, c.y + 11.0 * k), pos2(c.x + x, y + 6.0)], 1.0, th.text);
        }
        measure(p, pos2(c.x - half, y), pos2(c.x + half, y), tr(if s.found { "Ship, ready" } else { "Ship, laid up" }), "", (2.6 * k).clamp(12.0, 18.0), th);
        if s.searching {
            // down and up again, slower towards the ends
            let y = c.y - up + (up + down) * (0.5 - 0.5 * (s.now * 0.63).cos() as f32);
            let x = half + 2.0 * k;
            p.rect_filled(Rect::from_min_max(pos2(c.x - x, y - 3.0 * k), pos2(c.x + x, y)), 0.0, th.primary.gamma_multiply(0.35));
            line(p, &[pos2(c.x - x, y), pos2(c.x + x, y)], 2.0, th.ink);
        }
    }

    /// A sheet: the drawing, and beside or below it the words over a title block.
    fn standby(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) -> Rect {
        sheet(p, r, th);
        let wide = r.width() >= 760.0;
        let (w, m) = if wide { ((r.width() * 0.34).clamp(330.0, 440.0), 26.0) } else { (r.width(), 16.0) };
        let size = if wide { 44.0 } else { 30.0 };
        let title = words(p, s.title, size, vec2(w - 2.0 * m, size * 3.6), display, th.text);
        let hint = words(p, s.hint, 19.0, vec2(w - 2.0 * m, 120.0), font, th.ink);
        let foot = if s.buttons.y > 0.0 { s.buttons.y + 18.0 } else { 0.0 };
        let h = m + title.size().y + 14.0 + hint.size().y + 18.0 + foot;
        let rows: Vec<(&str, &str)> = [("State", s.state), ("Channel", s.channel), ("Sheet", tr("1, before the start"))].into_iter().filter(|r| !r.1.is_empty()).collect();
        let row = 36.0;
        // the title block goes first where it gets tight
        let block = rows.len() as f32 * row;
        let block = if r.height() - h - block < if wide { 0.0 } else { 160.0 } { 0.0 } else { block };
        let text = if wide { Rect::from_min_max(pos2(r.right() - w, r.top()), r.max) } else { Rect::from_min_max(pos2(r.left(), r.bottom() - h - block), r.max) };
        let draw = if wide { Rect::from_min_max(r.min, pos2(text.left(), r.bottom())) } else { Rect::from_min_max(r.min, pos2(r.right(), text.top())) };
        let draw = draw.shrink(if wide { 26.0 } else { 10.0 });
        if draw.width().min(draw.height()) > 90.0 {
            self.search(p, draw, s, th);
        }
        line(p, &[text.min, if wide { text.left_bottom() } else { text.right_top() }], 1.5, th.text);
        let at = text.min + Vec2::splat(m);
        let next = at.y + title.size().y + 14.0;
        let below = next + hint.size().y + 18.0;
        p.galley(at, title, th.text);
        p.galley(pos2(at.x, next), hint, th.ink);
        if block > 0.0 {
            for (k, (name, value)) in rows.iter().enumerate() {
                let y = text.bottom() - block + k as f32 * row;
                line(p, &[pos2(text.left(), y), pos2(text.right(), y)], 1.0, th.text);
                text_in(p, pos2(at.x, y + row / 2.0), Align2::LEFT_CENTER, tr(name), 17.0, text.width() * 0.3, font, th.ink);
                text_in(p, pos2(text.right() - m, y + row / 2.0), Align2::RIGHT_CENTER, value, 17.0, text.width() * 0.5, font, th.text);
            }
        }
        Rect::from_min_size(pos2(at.x, below), s.buttons)
    }

    fn missile(&self, p: &Painter, _window: Rect, band: Rect, a: &Alarm, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).0;
        let ink = if col == RED { Color32::WHITE } else { DARK };
        p.rect_filled(band, 0.0, th.panel);
        stripes(p, band, 13.0, col, 0.0);
        p.line_segment([band.left_top(), band.right_top()], Stroke::new(2.0, th.text));
        let r = band.shrink((band.height() * 0.12).clamp(4.0, 14.0));
        p.rect(r, 0.0, col, Stroke::new(2.0, th.text), StrokeKind::Outside);
        let (main, side) = parts::alarm_parts(r, a, 30.0);
        parts::call(p, main, a, r.height() * 0.95, ink);
        if let Some(side) = side {
            p.rect_filled(side, 0.0, th.panel);
            p.line_segment([side.left_top(), side.left_bottom()], Stroke::new(2.0, th.text));
            // dotted leaders, as in the check lists
            for gap in parts::rounds(p, side.shrink2(vec2(14.0, 3.0)), a, 23.0, th.text, th.text, th, display) {
                let mut x = gap.left() + 7.0;
                while x < gap.right() - 6.0 {
                    p.circle_filled(pos2(x, gap.bottom() - 4.0), 0.9, th.text);
                    x += 5.0;
                }
            }
        }
    }

    fn hit_edge(&self, p: &Painter, window: Rect, th: &Theme) {
        for r in parts::rim(window, 15.0) {
            p.rect_filled(r, 0.0, rgb(0x17212B));
            stripes(p, r, 10.0, parts::danger(th, RED, YELLOW).1, 0.0);
        }
    }

    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).1;
        p.rect_filled(r.expand(3.0), 0.0, col);
        p.rect(r, 0.0, col, Stroke::new(3.0, DARK), StrokeKind::Inside);
        text_in(p, r.center(), Align2::CENTER_CENTER, word, r.height() * 0.78, r.width() * 0.86, display, DARK);
    }

    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme) {
        let r = t.rect;
        match t.look {
            Look::Instrument(Widget::Warnings) => lamps(p, r, d, th),
            Look::Instrument(Widget::Mission) => mission_card(p, t, d, th),
            Look::Instrument(Widget::Quantum) => quantum(p, t, d, th),
            Look::Instrument(w) => {
                p.rect_filled(r, 0.0, th.panel);
                let r = r.shrink(12.0);
                p.text(r.left_top(), Align2::LEFT_TOP, &t.label, font(15.0), th.ink);
                classic::instrument(w, p, Rect::from_min_max(r.min + vec2(0.0, 20.0), r.max), d, &Theme { primary: th.ink, ..*th }, t.unit, &t.keys);
            }
            _ => {
                let ink = paint(p, t, th);
                let k = parts::key_scale(t);
                if t.action.is_some_and(is_emote) {
                    sign(p, t, &ink, th);
                } else if t.switchy && t.look != Look::Button && (t.action.is_some() || r.width() > 240.0) && r.width() > r.height() * 3.2 && check_row(p, t, &ink, th) {
                    // drawn as a line of a checklist
                } else {
                    parts::key(p, t, r.shrink2(vec2(12.0, 4.0)), &ink, 15.0 * k, 20.5 * k, th);
                }
                parts::level(p, t, th.primary);
                if t.fav {
                    star(p, r.right_top() + vec2(-14.0, 14.0), 7.0, ink.value);
                }
            }
        }
    }

    fn turn_time(&self) -> f64 {
        0.55
    }

    /// Two leaves turn, one right after the other: the old page (`turn_time`), then the title page
    /// of the new chapter that lay below it.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        let size = (r.width() / 11.0).clamp(26.0, 54.0);
        let g = p.layout_no_wrap(label.to_owned(), display(size), th.text);
        let title = [
            Shape::rect_filled(r, 0.0, th.panel),
            Shape::rect_stroke(r.shrink(14.0), 0.0, Stroke::new(1.5, th.text), StrokeKind::Inside),
            Shape::galley(r.center() - g.size() / 2.0, g, th.text),
        ];
        // three shapes: made anew for every picture, they cost nothing
        let mut title = title.map(|s| ClippedShape::new(r, s)).to_vec().into();
        leaf::turn(p, r, &mut title, ((k - 0.45) / 0.55).max(0.0), th.panel, th.text);
    }
}

/// The parts list beside the ship, as fractions of the drawing.
const LIST: &[(&str, [f32; 4])] = &[
    ("Power plant", [0.63, 0.235, 0.346, 0.117]),
    ("Weapons", [0.63, 0.3545, 0.346, 0.117]),
    ("Shields", [0.63, 0.474, 0.346, 0.117]),
    ("Engines", [0.63, 0.5935, 0.346, 0.117]),
];

/// The tile's paper; returns the colours that read on it.
fn paint(p: &Painter, t: &TileView, th: &Theme) -> Ink {
    let r = t.rect;
    if t.busy.is_some() || t.ignition.is_some() {
        p.rect_filled(r, 0.0, YELLOW);
        // by the clock: `since` is endless for a plain key and for a value that never changed, which gave no stripes
        stripes(p, r, 7.0, Color32::WHITE.gamma_multiply(0.35), (p.ctx().input(|i| i.time) * 0.9).fract() as f32);
        if let Some((k, _)) = t.ignition {
            p.rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 6.0), pos2(r.left() + r.width() * k, r.bottom())), 0.0, DARK);
        }
        return Ink { label: DARK, value: DARK, icon: DARK, glow: DARK };
    }
    if t.powered || t.danger {
        p.rect_filled(r, 0.0, RED.lerp_to_gamma(Color32::BLACK, 0.3 * t.press));
        // hatched, so it stays apart from a red maker's "on"
        stripes(p, r, 5.0, Color32::BLACK.gamma_multiply(0.13), 0.0);
        hold_fill(p, &outline(r, Corner::Round(0.0)), t, th);
        return Ink { label: Color32::WHITE, value: Color32::WHITE, icon: Color32::WHITE, glow: Color32::WHITE };
    }
    if t.action.is_none() {
        p.rect_filled(r, 0.0, th.panel);
        return Ink { label: th.ink, value: th.text, icon: if t.ring.is_some() { th.primary } else { Color32::TRANSPARENT }, glow: Color32::TRANSPARENT };
    }
    let lit = t.on.max(t.press);
    let fill = th.panel.lerp_to_gamma(th.primary, lit.max(if t.hovered && t.enabled { 0.18 } else { 0.0 }));
    p.rect_filled(r, 0.0, fill);
    hold_fill(p, &outline(r, Corner::Round(0.0)), t, th);
    let on = Theme::over(th.primary);
    if lit > 0.5 { Ink { label: on, value: on, icon: on, glow: on } } else { Ink { label: th.ink, value: th.text, icon: th.text, glow: th.primary } }
}

/// A line of a checklist: box, name, dots, state. Says no if its words do not fit on one.
fn check_row(p: &Painter, t: &TileView, ink: &Ink, th: &Theme) -> bool {
    let r = t.rect.shrink2(vec2(13.0, 0.0));
    let size = (r.height() * 0.32).clamp(15.0, 21.0);
    let side = size * 1.05;
    let mut x = r.left();
    let first = t.value.split('\n').next().unwrap_or_default();
    let value = p.layout_no_wrap(if t.word { th.word(first) } else { first.to_owned() }, display(size * 1.1), ink.value);
    let vx = r.right() - value.size().x;
    let name = p.layout_no_wrap(th.label(&t.label), font(size), ink.value);
    let start = x + if t.action.is_some() { side + size * 0.7 } else { 0.0 };
    if (name.size().x) * 0.88 > vx - start - 10.0 {
        return false;
    }
    if t.action.is_some() {
        let b = Rect::from_min_size(pos2(x, r.center().y - side / 2.0), Vec2::splat(side));
        p.rect_stroke(b, 0.0, Stroke::new(1.6, ink.value), StrokeKind::Inside);
        if t.on > 0.02 {
            let k = ease(t.on);
            let (a, m, e) = (b.min + b.size() * vec2(0.18, 0.52), b.min + b.size() * vec2(0.42, 0.78), b.min + b.size() * vec2(1.0, 0.02));
            line(p, &[a, m, m + (e - m) * k], 2.6, ink.value);
        }
        x = start;
    }
    let room = vx - x - 10.0;
    if name.size().x > room {
        text_in(p, pos2(x, r.center().y), Align2::LEFT_CENTER, &th.label(&t.label), size, room, font, ink.value);
    } else {
        let (from, base) = (x + name.size().x + 7.0, r.center().y + size * 0.3);
        p.galley(pos2(x, r.center().y - name.size().y / 2.0), name, ink.value);
        let mut dot = (from / 6.0).ceil() * 6.0;
        while dot < vx - 7.0 {
            p.circle_filled(pos2(dot, base), 0.9, ink.label);
            dot += 6.0;
        }
    }
    p.galley(pos2(vx, r.center().y - value.size().y / 2.0), value, ink.value);
    true
}

/// An emote as a figure of a sign chart, with its number in the book.
fn sign(p: &Painter, t: &TileView, ink: &Ink, th: &Theme) {
    let r = t.rect.shrink2(vec2(8.0, 6.0));
    let n = pages::tiles(PageId::Social).iter().position(|x| x.label == t.key).map_or(0, |n| n + 1);
    p.text(r.left_top(), Align2::LEFT_TOP, format!("{} {n}", tr("Fig.")), font(12.5), ink.label);
    let (label, col) = button_text(t, ink, th);
    let size = (r.height() * 0.2).clamp(15.0, 24.0);
    // a name in two lines must not squeeze the figure out
    let g = words_mid(p, &label, size, vec2(r.width(), (size * 2.6).min(r.height() * 0.36)), display, col);
    let top = r.top() + 15.0;
    let bottom = r.bottom() - g.size().y;
    let side = (bottom - top - 4.0).min(r.width() * 0.8);
    if side > 12.0 {
        let c = pos2(r.center().x, (top + bottom) / 2.0);
        t.paint_icon(p, Rect::from_center_size(c, Vec2::splat(side)), 0.06, ink.icon, ink.glow);
    }
    p.galley(pos2(r.center().x, bottom), g, col);
}

fn lamps(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(lamps) = d.lamps() else { return };
    p.rect_filled(r, 0.0, hair(th));
    for (name, lamp, c) in parts::lamp_cells(lamps, r, 1.0, 480.0) {
        let (fill, col, face): (_, _, fn(f32) -> _) = match lamp {
            Lamp::Major => (RED, Color32::WHITE, display),
            Lamp::Minor => (YELLOW, DARK, display),
            Lamp::Nominal => (th.panel, th.ink, font),
            Lamp::Dark => (th.bg, th.ink, font),
        };
        p.rect_filled(c, 0.0, fill);
        text_in(p, c.center(), Align2::CENTER_CENTER, name, 15.0, c.width() - 6.0, face, col);
        if lamp == Lamp::Dark {
            // struck out: this ship has none, or it says nothing
            line(p, &[c.left_bottom() + vec2(5.0, -5.0), c.left_bottom() + vec2(11.0, -11.0)], 1.0, th.ink);
        }
    }
}

fn quantum(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let Some(q) = d.quantum() else { return };
    let warn = q.tone == Tone::Warn;
    let on = q.tone == Tone::Accent;
    p.rect_filled(t.rect, 0.0, if warn { YELLOW } else { th.panel.lerp_to_gamma(th.primary, if on { 1.0 } else { t.press.max(if t.hovered { 0.18 } else { 0.0 }) }) });
    if warn {
        stripes(p, t.rect, 7.0, Color32::WHITE.gamma_multiply(0.35), (d.now * 0.9).fract() as f32);
    }
    let (name_col, col) = if warn { (DARK, DARK) } else if on { (Theme::over(th.primary), Theme::over(th.primary)) } else { (th.ink, th.text) };
    let r = t.rect.shrink2(vec2(12.0, 5.0));
    let k = (t.rect.height() / 73.0).clamp(0.85, 1.3);
    let right: Vec<String> = [q.distance_m.map(pages::distance), q.eta_s.map(pages::span)].into_iter().flatten().collect();
    let right_w = if right.is_empty() { 0.0 } else { (r.width() * 0.34).min(92.0 * k) };
    // a long destination stands alone: with "Quantum ›" before it the line would be too small to read
    let name = q.destination.as_ref().map_or(tr("Quantum").to_owned(), |to| {
        let long = format!("{} › {to}", tr("Quantum"));
        if fitted(p, &long, 15.0 * k, r.width() - right_w - 8.0, font) < MIN_TEXT { to.clone() } else { long }
    });
    let y = r.center().y - 4.0;
    based(p, r.left(), y - 5.0 * k, -1, &name, 15.0 * k, r.width() - right_w - 8.0, font, name_col);
    based(p, r.left(), y + 16.0 * k, -1, tr(q.word), 20.5 * k, r.width() - right_w - 8.0, display, col);
    for (i, text) in right.iter().enumerate() {
        let y = if right.len() == 1 { y + 7.0 * k } else { y - 4.0 * k + i as f32 * 20.0 * k };
        based(p, r.right(), y, 1, text, 18.0 * k, right_w, display, col);
    }
    // spool-up and calibration on one scale, half each
    let base = t.rect.bottom() - 5.0;
    let half = r.width() / 2.0;
    for (i, v) in [q.spool, q.calibration].into_iter().enumerate() {
        let x = r.left() + i as f32 * half;
        p.rect_filled(Rect::from_min_max(pos2(x, base - 5.0), pos2(x + (half - 2.0) * v.clamp(0.0, 1.0), base)), 0.0, if warn || on { col } else { th.primary });
    }
    line(p, &[pos2(r.left(), base), pos2(r.right(), base)], 1.0, col);
}

/// Plan and side view of the vehicle with its measures, scales below.
fn views(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(f) = d.flight() else { return };
    let low = r.width() < 480.0;
    let mut scales: Vec<(String, String, bool, f32, Option<f32>)> = Vec::new();
    if let Some(h) = d.shields().and_then(|s| s.hull) {
        scales.push((tr("Hull").into(), format!("{:.0} %", h * 100.0), false, h, None));
    }
    for t in d.fuel() {
        let name = tr(match t.name {
            "H2" => "Hydrogen",
            "QT" => "Quantum",
            n => n,
        });
        scales.push((name.into(), t.text(), t.held, t.level, None));
    }
    if let Some((g, max)) = f.g {
        scales.push((format!("G, max {}", pages::g_load(max)), pages::g_load(g), false, g / 8.0, Some(max / 8.0)));
    }
    let cols = if low { 3 } else { scales.len().max(1) };
    let rows = scales.len().div_ceil(cols);
    let row_h = 46.0;
    let foot = rows as f32 * (row_h + 6.0) + 4.0;
    let page = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - foot));
    sheet(p, page, th);
    let cw = (r.width() + 14.0) / cols as f32;
    // level and time left together; where a ruler is too narrow for it, the time alone on all of them
    let narrow = scales.iter().any(|s| s.1.contains(" · ") && p.layout_no_wrap(s.1.clone(), display(15.5), th.text).size().x > (cw - 14.0) * 0.5);
    for (k, (name, value, held, v, mark)) in scales.iter().enumerate() {
        let value = value.split_once(" · ").filter(|_| narrow).map_or(value.as_str(), |x| x.1);
        let at = pos2(r.left() + (k % cols) as f32 * cw, page.bottom() + 8.0 + (k / cols) as f32 * (row_h + 6.0));
        ruler(p, Rect::from_min_size(at, vec2(cw - 14.0, row_h - 4.0)), name, value, *held, *v, *mark, 15.5, th);
    }
    let split = if low { page.top() + page.height() * 0.62 } else { page.left() + page.width() * 0.57 };
    if low {
        plan(p, Rect::from_min_max(page.min, pos2(page.right(), split)), d, &f, th);
        line(p, &[pos2(page.left(), split), pos2(page.right(), split)], 1.0, hair(th));
        table(p, Rect::from_min_max(pos2(page.left(), split), page.max), d, &f, th);
    } else {
        plan(p, Rect::from_min_max(page.min, pos2(split, page.bottom())), d, &f, th);
        line(p, &[pos2(split, page.top() + 14.0), pos2(split, page.bottom() - 14.0)], 1.0, hair(th));
        side(p, Rect::from_min_max(pos2(split, page.top()), page.max), d, &f, th);
    }
}

/// From above: shields as gauges on the four sides, the heading as an angle to north.
fn plan(p: &Painter, r: Rect, d: &Data, f: &Flight, th: &Theme) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    let s = (r.width() / 356.0).min(r.height() / 356.0);
    let c = r.center() + vec2(0.0, 4.0 * s);
    centre(p, c - vec2(0.0, 170.0 * s), c + vec2(0.0, 170.0 * s), th);
    centre(p, c - vec2(170.0 * s, 0.0), c + vec2(170.0 * s, 0.0), th);
    let type_size = (23.0 * s).max(15.0);
    if !f.space {
        let rh = 148.0 * s;
        let north = -90.0 - f.heading;
        let dir = Vec2::angled(north.to_radians());
        // it would show through between the rover's wheels
        let from = if f.ground { rh * 0.7 } else { 0.0 };
        line(p, &[c + dir * from, c + dir * (rh + 12.0 * s)], 1.2, th.text);
        if f.heading > 6.0 {
            arc(p, c, rh, north, -90.0, Stroke::new(1.3, th.text));
        }
        head(p, c - vec2(0.0, rh), 2.0, 11.0, th.text);
        // the measure sits on the arc, clear of both of its ends
        let at = if f.heading < 32.0 { -66.0 } else { -90.0 - f.heading / 2.0 };
        let at = c + Vec2::angled(at.to_radians()) * rh;
        let text = p.layout_no_wrap(pages::bearing(f.heading), display(type_size * 1.25), th.text);
        let plate = Rect::from_center_size(at, vec2(text.size().x + 6.0, type_size * 1.3));
        let shift = vec2((r.left() + 4.0 - plate.left()).max(0.0) - (plate.right() + 4.0 - r.right()).max(0.0), 0.0);
        let plate = plate.translate(shift);
        p.rect_filled(plate, 0.0, th.panel);
        p.galley(plate.center() - text.size() / 2.0, text, th.text);
        let n = c + dir * (rh + 22.0 * s);
        if !plate.expand(8.0).contains(n) {
            p.circle_filled(n, 10.0 * s.max(0.8), th.panel);
            p.text(n, Align2::CENTER_CENTER, tr("N"), display(type_size * 0.95), th.text);
        }
    }
    let k = 3.35 * s;
    if f.ground {
        // most have no shields around them: more room
        let long = if d.shields().is_some_and(|s| !s.faces.is_empty()) { 165.0 } else { 230.0 };
        parts::vehicle(d)(p, c, long * s, Vec2::UP, th.panel, tinted(th), Stroke::new(1.8, th.text));
    } else {
        // without shields (NAV) it is larger, and the streaks of a jump have the sheet; else up to their gauges
        let shields = d.shields();
        let around = parts::around(p, shields.as_ref());
        if let Some(sh) = shields.as_ref().filter(|_| around.join >= 1.0 && around.ring > 0.0) {
            spool(p, r, c, s, around.ring, around.charge, &sh.charge, th);
        }
        let (size, reach) = ((50.0 + 22.0 * (1.0 - around.ring)) * k, if shields.as_ref().is_some_and(|s| s.free()) { parts::Reach::Rect(r) } else { parts::Reach::Ring(25.0 * k) });
        drawing(p, Rect::from_center_size(c, Vec2::splat(size)), d, parts::PLAN, Some(reach), th, || {
            p.add(Shape::closed_line(ship(c, k, d.industrial()), Stroke::new(2.0, th.text)));
            p.add(Shape::closed_line(cockpit(c, k, d), Stroke::new(1.3, th.text)));
        });
    }
    // in NAV they run out and bend to one circle for the quantum drive, and back
    let parts::Around { ring, join, levels, .. } = parts::around(p, d.shields().as_ref());
    let fade = (1.0 - join) * ring;
    let Some(sh) = d.shields().filter(|_| fade > 0.0) else { return };
    let off = 104.0 * s;
    let one = sh.faces.len() == 1;
    let mut faces = if one { vec![sh.faces[0]; 4] } else { sh.ring() };
    // the circle needs all four
    faces.resize(if join > 0.0 { 4 } else { faces.len() }, 0.0);
    for (i, v) in faces.into_iter().enumerate() {
        let (len, thick) = (112.0 * s, 15.0 * s);
        let (at, across) = [(vec2(0.0, -off), true), (vec2(0.0, off), true), (vec2(-off, 0.0), false), (vec2(off, 0.0), false)][i.min(3)];
        let size = |l: f32| if across { vec2(l, thick) } else { vec2(thick, l) };
        let box_ = Rect::from_center_size(c + at, size(len));
        if join > 0.0 {
            // a strip along the face that bends until its middle is the ship's
            let (turn, grow) = ([-90.0f32, 90.0, 180.0, 0.0][i.min(3)].to_radians(), |a: f32, b: f32| (a + (b - a) * join) * s);
            let (bow, half, wide) = (off / join, grow(56.0, 104.0 * std::f32::consts::FRAC_PI_4), grow(15.0, 13.0));
            let o = c + Vec2::angled(turn) * (off - bow);
            let edge = |side: f32| (0..=24).map(move |k| o + Vec2::angled(turn + (k as f32 / 12.0 - 1.0) * half / bow) * (bow + side * wide / 2.0)).collect::<Vec<_>>();
            let (outer, inner) = (edge(1.0), edge(-1.0));
            p.add(Shape::line(edge(0.0), Stroke::new(wide, th.panel.gamma_multiply(ring))));
            for e in [&outer, &inner] {
                p.add(Shape::line(e.clone(), Stroke::new(1.8, th.text.gamma_multiply(ring))));
            }
            for k in [0, 24] {
                line(p, &[outer[k], inner[k]], 1.8, th.text.gamma_multiply(fade));
            }
        } else {
            p.rect_filled(box_, 0.0, th.panel.gamma_multiply(fade));
            p.rect_filled(Rect::from_center_size(c + at, size(len * v.clamp(0.0, 1.0))), 0.0, if level_tone(v) == Tone::Normal { th.primary } else { YELLOW }.gamma_multiply(fade));
            p.rect_stroke(box_, 0.0, Stroke::new(1.8, th.text.gamma_multiply(fade)), StrokeKind::Middle);
        }
        if one && i > 0 {
            continue;
        }
        let text = format!("{:.0}", v * 100.0);
        let (at, align) = if across { (box_.right_center() + vec2(9.0 * s, 0.0), Align2::LEFT_CENTER) } else { (box_.center_bottom() + vec2(0.0, 2.0), Align2::CENTER_TOP) };
        let g = p.layout_no_wrap(text, display(type_size), th.text.gamma_multiply(levels));
        let plate = align.anchor_size(at, g.size());
        p.rect_filled(plate.shrink2(vec2(-2.0, 5.0 * s)), 0.0, th.panel.gamma_multiply(levels));
        p.galley(plate.min, g, th.text);
    }
    p.text(r.left_bottom() + vec2(12.0, -8.0), Align2::LEFT_BOTTOM, format!("{} %", tr("Shields")), font((16.0 * s).max(13.0)), th.ink.gamma_multiply(levels));
}

/// The quantum drive spooling up in NAV, as an angle around the ship on a scale of its own.
#[allow(clippy::too_many_arguments)]
fn spool(p: &Painter, r: Rect, c: Pos2, s: f32, ring: f32, fade: f32, q: &Charge, th: &Theme) {
    let (rad, wide, ink) = (104.0 * s, 13.0 * s, th.text.gamma_multiply(fade));
    let to = -90.0 + 360.0 * q.level;
    p.circle_stroke(c, rad, Stroke::new(wide, th.panel.gamma_multiply(ring)));
    arc(p, c, rad, -90.0, to, Stroke::new(wide, th.primary.gamma_multiply(fade)));
    for side in [-0.5, 0.5] {
        p.circle_stroke(c, rad + side * wide, Stroke::new(1.6, th.text.gamma_multiply(ring)));
    }
    for i in 0..40 {
        let dir = Vec2::angled((i as f32 * 9.0 - 90.0).to_radians());
        line(p, &[c + dir * (rad + 0.5 * wide), c + dir * (rad + if i % 10 == 0 { 16.0 } else { 11.0 } * s)], 1.1, ink);
    }
    if !q.ready {
        let dir = Vec2::angled(to.to_radians());
        line(p, &[c + dir * (rad - 14.0 * s), c + dir * (rad + 22.0 * s)], 2.2, ink);
    }
    if q.flash > 0.0 {
        p.circle_stroke(c, rad + 26.0 * s * (1.0 - q.flash), Stroke::new(3.0, th.primary.gamma_multiply(fade * q.flash)));
    }
    let (at, small) = (r.left_bottom() + vec2(12.0, -8.0), (16.0 * s).max(13.0));
    p.text(at, Align2::LEFT_BOTTOM, tr("Quantum drive"), font(small), th.ink.gamma_multiply(fade));
    p.text(at - vec2(0.0, small * 1.2), Align2::LEFT_BOTTOM, q.text(), display((32.0 * s).max(18.0)), ink);
}

fn speed_text(f: &Flight) -> (String, String) {
    match f.quantum {
        Some(v) => {
            let (n, u) = split_distance(v);
            (n, format!("{u}/s"))
        }
        None => (format!("{:.0}", f.speed), "m/s".into()),
    }
}

/// From the side: speed as an arrow, heights as measures over ground and datum.
fn side(p: &Painter, r: Rect, d: &Data, f: &Flight, th: &Theme) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    let (w, h) = (r.width(), r.height());
    let s = (w / 268.0).min(h / 356.0);
    let m = 14.0 * s;
    let (n, unit) = speed_text(f);
    let top = based(p, r.right() - m, r.top() + 70.0 * s, 1, &n, 72.0 * s, w * 0.62, display, th.text);
    p.text(pos2(r.right() - m, top.bottom() + 3.0 * s), Align2::RIGHT_TOP, unit, font(20.0 * s), th.text);
    if let Some((mode, moving)) = &f.mode {
        let text = format!("{}{}", tr(mode), if *moving { " …" } else { "" });
        p.text(pos2(r.left() + m, r.top() + 12.0 * s), Align2::LEFT_TOP, text, display(25.0 * s), if *moving { th.warn } else { th.text });
    }
    if f.stall || f.landed {
        let (word, fill, col) = if f.stall { ("STALL", RED, Color32::WHITE) } else { ("Landed", th.primary, Theme::over(th.primary)) };
        let g = p.layout_no_wrap(tr(word).to_owned(), display(17.0 * s.max(0.9)), col);
        let tag = Rect::from_min_size(pos2(r.left() + m, r.top() + 46.0 * s), g.size() + vec2(14.0, 4.0));
        p.rect_filled(tag, 0.0, fill);
        p.galley(tag.min + vec2(7.0, 2.0), g, col);
    }
    let datum = r.bottom() - 18.0 * s;
    // the ship nears the ground with its height, on a scale that never lets them touch
    let c = pos2(r.left() + w * 0.38, r.top() + h * 0.42);
    let nose;
    if f.ground {
        let at = pos2(r.left() + w * 0.4, datum);
        let draw = if d.hovers() { bike_side } else { rover_side };
        draw(p, at, 1.75 * s, th);
        nose = at + vec2(56.0, -18.0) * 1.75 * s;
    } else {
        let from_side = View { turn: std::f32::consts::FRAC_PI_2, pitch: 0.0 };
        drawing(p, Rect::from_center_size(c, vec2(112.0, 76.0) * s), d, from_side, None, th, || {
            let side = if d.industrial() { &INDUSTRIAL_SIDE[..] } else { &SIDE };
            p.add(Shape::closed_line(side.iter().map(|[x, y]| c + vec2(*x, *y) * 1.05 * s).collect(), Stroke::new(2.0, th.text)));
        });
        nose = c + vec2(58.0, 2.0) * s;
    }
    // as long as the ship is fast
    let len = (r.right() - m - nose.x) * (0.3 + 0.7 * if f.quantum.is_some() { 1.0 } else { (f.speed / f.max * 2.0).clamp(0.0, 1.0).sqrt() });
    if f.speed >= 1.0 || f.quantum.is_some() {
        line(p, &[nose, nose + vec2(len - 12.0, 0.0)], 2.4, th.text);
        head(p, nose + vec2(len, 0.0), 0.0, 19.0 * s, th.text);
    }
    if f.space {
        if let Some(place) = d.place() {
            let g = words(p, &place.names.join(" › "), 24.0 * s, vec2(w - 2.0 * m, h * 0.3), display, th.text);
            let y = r.top() + h * 0.62;
            let below = y + g.size().y;
            p.galley(pos2(r.left() + m, y), g, th.text);
            text_in(p, pos2(r.left() + m, below + 2.0), Align2::LEFT_TOP, &place.law, 16.0 * s, w - 2.0 * m, font, th.ink);
        }
        return;
    }
    // ground line with its hatching
    line(p, &[pos2(r.left() + m, datum), pos2(r.right() - m * 0.7, datum)], 1.8, th.text);
    let mut x = r.left() + m + 10.0;
    while x < r.right() - m * 0.7 {
        line(p, &[pos2(x, datum), pos2(x - 8.0 * s, datum + 10.0 * s)], 1.0, th.text);
        x += 12.0 * s;
    }
    if f.ground {
        return;
    }
    let climb = c + vec2(-74.0, -26.0) * s;
    let dir = if f.climb < 0.0 { 1.0 } else { -1.0 };
    let text = pages::climb(f.climb);
    text_in(p, pos2(r.left() + m, climb.y - 26.0 * s), Align2::LEFT_CENTER, &text, 19.0 * s.max(0.8), 90.0 * s, display, th.text);
    if f.climb.abs() >= 0.5 {
        let a = pos2(r.left() + m + 10.0 * s, climb.y);
        line(p, &[a - vec2(0.0, 12.0 * s) * dir, a + vec2(0.0, 8.0 * s) * dir], 1.8, th.text);
        head(p, a + vec2(0.0, 14.0 * s) * dir, 90.0 * dir, 11.0 * s, th.text);
    }
    // terrain, as high as altitude and radar height differ
    let (xr, xa) = (r.left() + w * 0.26, r.right() - w * 0.17);
    let hill = f.altitude.zip(f.radar).map_or(0.0, |(a, r)| ((a - r) / a.max(1.0)).clamp(0.0, 1.0));
    let peak = 22.0 * s + 58.0 * s * hill;
    let ridge = [(0.03, 0.0), (0.03, 0.66), (0.13, 0.85), (0.26, 0.76), (0.42, 1.0), (0.53, 0.6), (0.64, 0.5), (0.74, 0.0)];
    let at = |(x, k): (f32, f32)| pos2(r.left() + m + (w - 2.0 * m) * x, datum - peak * k);
    // filled as strips: the outline is not convex
    for pair in ridge.windows(2) {
        let (a, b) = (at(pair[0]), at(pair[1]));
        if b.x > a.x {
            p.add(Shape::convex_polygon(vec![a, b, pos2(b.x, datum), pos2(a.x, datum)], th.primary.gamma_multiply(0.38), Stroke::NONE));
        }
    }
    line(p, &ridge.map(at), 1.6, th.text);
    let size = 21.0 * s.max(0.75);
    if let Some(radar) = f.radar {
        let y = c.y + 20.0 * s;
        line(p, &[pos2(xr - 22.0 * s, y), pos2(xr + 30.0 * s, y)], 1.2, th.text);
        measure(p, pos2(xr, y), pos2(xr, datum - peak * 0.77), &pages::distance(radar as f64), tr("Radar"), size, th);
    }
    if let Some(alt) = f.altitude {
        let y = c.y + 14.0 * s;
        line(p, &[pos2(c.x + 34.0 * s, y), pos2(xa + 14.0 * s, y)], 1.2, th.text);
        measure(p, pos2(xa, y), pos2(xa, datum), &pages::distance(alt as f64), tr("Altitude"), size, th);
    }
}

/// Windows, and what makes a hover bike float.
/// The player's ship as a line drawing: from right above (`parts::PLAN`) or from its side. `rush`: from behind
/// in quantum travel, with streaks in ink.
fn drawing(p: &Painter, r: Rect, d: &Data, view: View, rush: Option<parts::Reach>, th: &Theme, outline: impl FnOnce()) -> Option<(Rect, Shown)> {
    let paint = Paint { dark: th.panel.lerp_to_gamma(th.text, 0.34), light: th.panel, line: th.text };
    parts::craft(p, r, d, paint, view, rush.map(|reach| (th.text, reach)), outline)
}

fn tinted(th: &Theme) -> Color32 {
    th.panel.lerp_to_gamma(th.primary, 0.38)
}

/// Length of a ground vehicle in the ship's grid units. Shorter than a ship: the lines of the numbers pass its wheels.
const ROVER: f32 = 42.0;

/// Where the parts sit on a ground vehicle, in the units of its drawing from above.
struct Spots {
    core: Vec2,
    /// On the right side, like the next two.
    engine: Vec2,
    gun: Vec2,
    nozzle: Vec2,
    /// How flat the line to the reactor's number runs, to pass the wheels.
    slope: f32,
}

fn spots(d: &Data) -> Spots {
    if d.hovers() {
        Spots { core: vec2(0.0, 30.0), engine: vec2(19.0, 30.0), gun: vec2(11.0, -1.0), nozzle: vec2(8.0, 48.5), slope: 0.6 }
    } else {
        Spots { core: vec2(0.0, 4.0), engine: vec2(9.75, 27.5), gun: vec2(21.5, -10.5), nozzle: vec2(12.0, 48.5), slope: 0.33 }
    }
}

/// The canopy of the ship from above, or the window of an industrial ship's cab; `s` as for `ship`.
fn cockpit(c: Pos2, s: f32, d: &Data) -> Vec<Pos2> {
    let glass: &[[f32; 2]] = if d.industrial() { &[[29.2, 13.1], [34.8, 13.1], [36.1, 17.3], [27.9, 17.3]] } else { &[[32.0, 15.1], [33.6, 22.0], [30.4, 22.0]] };
    glass.iter().map(|[x, y]| c + vec2(x - 32.0, y - 31.3) * s).collect()
}

/// The engines of the ship as it is drawn; `None` for an outline.
fn engines_at(d: &Data, real: Option<(Rect, Shown)>) -> Option<[Pos2; 2]> {
    let Some(Now { ship, .. }) = d.craft() else { return None };
    parts::sides(real?, &ship.engines)
}

/// The guns beside the ship or the ground vehicle, for a drawing around `c` with `z` points per grid unit.
/// `real`: the model of the ship that was drawn there.
fn guns_at(c: Pos2, z: f32, d: &Data, real: Option<(Rect, Shown)>) -> [Rect; 2] {
    if let (Some(real), Some(Now { ship, .. })) = (real, d.craft()) {
        if let Some(at) = parts::sides(real, &ship.guns) {
            return at.map(|at| Rect::from_center_size(at, vec2(1.7, 5.4) * z));
        }
    }
    let (at, size) = if d.ground() { (spots(d).gun * ROVER / 100.0, vec2(1.6, 5.8)) } else { (vec2(15.8, 2.7), vec2(1.7, 7.2)) };
    [-1.0, 1.0].map(|side| Rect::from_center_size(c + vec2(at.x * side, at.y) * z, size * z))
}

/// The hover bike from the side; `at` is on the ground below its middle, `k` points per unit.
fn bike_side(p: &Painter, at: Pos2, k: f32, th: &Theme) {
    let pt = |[x, y]: [f32; 2]| at + vec2(x, -y) * k;
    let (thick, thin) = (Stroke::new(2.0, th.text), Stroke::new((0.75 * k).clamp(0.9, 1.4), th.text));
    let plate = |pts: &[[f32; 2]], fill: Color32, line: Stroke| {
        p.add(Shape::convex_polygon(pts.iter().map(|a| pt(*a)).collect(), fill, line));
    };
    let draw = |pts: &[[f32; 2]], line_: Stroke| line(p, &pts.iter().map(|a| pt(*a)).collect::<Vec<_>>(), line_.width, line_.color);
    // behind the hull: nozzle, fin, windscreen, handlebar
    draw(&[[-47.7, 35.0], [-54.0, 37.0], [-54.0, 29.5], [-47.0, 30.0]], thick);
    plate(&[[-31.0, 37.0], [-40.0, 48.0], [-43.5, 48.0], [-41.0, 37.8]], th.panel, thin);
    plate(&[[27.0, 33.5], [13.0, 46.0], [10.5, 45.5], [17.0, 35.5]], tinted(th), thin);
    draw(&[[17.0, 36.0], [9.0, 40.0]], thick);
    draw(&[[10.0, 39.6], [4.5, 38.6]], Stroke::new(1.8 * k, th.text));
    p.add(Shape::closed_line(BIKE_SIDE.map(pt).to_vec(), thick));
    // saddle, panel lines, cooling slots, foot rest
    draw(&[[11.0, 30.0], [8.0, 32.5], [-2.0, 31.0], [-13.0, 33.0], [-20.0, 36.0]], thin);
    draw(&[[44.0, 23.8], [20.0, 29.0], [11.0, 30.0]], thin);
    draw(&[[20.0, 29.0], [14.0, 19.0]], thin);
    draw(&[[-46.0, 32.0], [-22.0, 30.0], [-14.0, 30.0]], thin);
    for n in 0..4 {
        let x = -38.0 + 4.0 * n as f32;
        draw(&[[x, 33.0], [x + 2.0, 35.6]], thin);
    }
    draw(&[[3.0, 20.0], [-1.0, 14.5], [6.0, 14.5]], thick);
    // blade and pod that carry it, and the field below them
    plate(&[[51.0, 15.0], [47.0, 20.0], [20.0, 23.0], [13.0, 18.0], [17.0, 12.0], [45.0, 12.0]], th.panel, thick);
    plate(&[[-13.0, 16.0], [-18.0, 24.0], [-42.0, 25.0], [-48.0, 19.0], [-43.0, 12.0], [-17.0, 12.0]], th.panel, thick);
    draw(&[[18.0, 17.5], [44.0, 16.0]], thin);
    draw(&[[-18.0, 18.0], [-43.0, 18.5]], thin);
    for (x0, x1) in [(19.0, 43.0), (-41.0, -19.0)] {
        plate(&[[x0, 12.0], [x1, 12.0], [x1 - 2.0, 9.5], [x0 + 2.0, 9.5]], th.primary, thin);
        for n in 1..3 {
            let (y, cut) = (9.5 - 3.0 * n as f32, 2.0 + 3.5 * n as f32);
            draw(&[[x0 + cut, y], [x1 - cut, y]], Stroke::new(thin.width, th.primary));
        }
    }
    // the headlight
    draw(&[[50.0, 16.0], [47.2, 19.2]], Stroke::new(2.2 * k, th.primary));
}

/// The rover from the side, like `bike_side`.
fn rover_side(p: &Painter, at: Pos2, k: f32, th: &Theme) {
    let pt = |[x, y]: [f32; 2]| at + vec2(x, -y) * k;
    let (thick, thin) = (Stroke::new(2.0, th.text), Stroke::new((0.75 * k).clamp(0.9, 1.4), th.text));
    let glass = tinted(th);
    let plate = |pts: &[[f32; 2]], fill: Color32, line: Stroke| {
        p.add(Shape::convex_polygon(pts.iter().map(|a| pt(*a)).collect(), fill, line));
    };
    let draw = |pts: &[[f32; 2]]| line(p, &pts.iter().map(|a| pt(*a)).collect::<Vec<_>>(), thin.width, thin.color);
    // behind the hull: a fin, the engine with its nozzle, sensors on the roof
    plate(&[[-27.0, 39.0], [-34.0, 52.0], [-37.0, 52.0], [-35.0, 39.0]], th.panel, thin);
    plate(&[[-46.0, 37.0], [-53.0, 38.5], [-53.0, 32.0], [-46.0, 32.0]], th.panel, thick);
    plate(&[[-7.0, 39.0], [-5.0, 43.5], [2.0, 43.0], [5.0, 39.0]], th.panel, thin);
    p.add(Shape::closed_line(ROVER_SIDE.map(pt).to_vec(), thick));
    plate(&[[-17.0, 34.0], [-21.0, 40.0], [-43.0, 39.0], [-47.0, 35.0], [-43.0, 31.0], [-21.0, 31.0]], th.panel, thick);
    for n in 0..5 {
        let x = -40.0 + 4.0 * n as f32;
        draw(&[[x, 33.0], [x + 2.0, 37.4]]);
    }
    // one long visor
    plate(&[[21.0, 30.0], [6.0, 37.2], [-7.0, 38.0], [-10.0, 34.8], [15.0, 29.8]], glass, thin);
    draw(&[[44.0, 25.0], [34.0, 20.0], [40.0, 13.0]]);
    draw(&[[4.0, 36.8], [2.0, 32.0]]);
    for x in parts::AXLES {
        let c = pt([-x, parts::WHEEL]);
        let turn = |n: f32| Vec2::angled(n * std::f32::consts::TAU) * k;
        p.circle(c, parts::WHEEL * k, th.panel, thick);
        p.circle_stroke(c, 8.0 * k, thin);
        // slanted tread, a plain disc, a bolted hub
        for n in 0..16 {
            let n = n as f32 / 16.0;
            line(p, &[c + turn(n) * 8.0, c + turn(n + 0.03) * parts::WHEEL], thin.width, thin.color);
        }
        p.add(Shape::convex_polygon((0..6).map(|n| c + turn(n as f32 / 6.0) * 4.6).collect(), glass, thin));
        p.circle(c, 1.5 * k, th.panel, thin);
    }
    // armour over the wheels
    plate(&[[13.0, 18.0], [21.0, 28.0], [38.0, 28.0], [47.0, 18.0]], th.panel, thick);
    plate(&[[-52.0, 18.0], [-44.0, 28.0], [1.0, 28.0], [9.0, 18.0]], th.panel, thick);
    draw(&[[19.0, 20.5], [23.0, 25.5], [36.5, 25.5], [41.0, 20.5]]);
    draw(&[[-46.0, 20.5], [-42.0, 25.5], [-23.5, 25.5], [-19.5, 20.5], [-15.5, 25.5], [-1.0, 25.5], [3.0, 20.5]]);
    // the headlight
    line(p, &[pt([50.0, 19.0]), pt([45.6, 23.4])], 2.2 * k, th.primary);
}

/// The side view's facts as a table, where there is no room to draw them.
fn table(p: &Painter, r: Rect, d: &Data, f: &Flight, th: &Theme) {
    let r = r.shrink2(vec2(14.0, 8.0));
    let (n, unit) = speed_text(f);
    let left = r.width() * 0.44;
    let unit_w = p.layout_no_wrap(unit.clone(), font(16.0), th.text).size().x;
    let num = based(p, r.left(), r.top() + r.height() * 0.52, -1, &n, r.height() * 0.66, left - unit_w - 6.0, display, th.text);
    p.text(pos2(num.right() + 6.0, num.bottom()), Align2::LEFT_BOTTOM, unit, font(16.0), th.text);
    let word = if f.stall { Some(("STALL", th.alert)) } else { f.landed.then_some(("Landed", th.ink)) };
    let mode = f.mode.as_ref().map(|m| (m.0.as_str(), if m.1 { th.warn } else { th.text }));
    let mut x = r.left();
    for (word, col) in [mode, word].into_iter().flatten() {
        x = p.text(pos2(x, r.bottom() - 2.0), Align2::LEFT_BOTTOM, tr(word), display(19.0), col).right() + 12.0;
    }
    let mut rows: Vec<(&str, String)> = Vec::new();
    if f.space {
        if let Some(place) = d.place() {
            rows.push((place.label, place.names.join(" › ")));
            if !place.law.is_empty() {
                rows.push(("", place.law));
            }
        }
    } else if !f.ground {
        rows.extend(f.altitude.map(|a| ("Altitude", pages::distance(a as f64))));
        rows.extend(f.radar.map(|a| ("Radar", pages::distance(a as f64))));
        rows.push(("Climb", pages::climb(f.climb)));
        rows.extend(f.air.map(|a| ("Air", pages::air(a))));
    }
    let x = r.left() + left + 10.0;
    let step = (r.height() / rows.len().max(1) as f32).min(34.0);
    for (k, (name, value)) in rows.iter().enumerate() {
        let y = r.top() + (k as f32 + 0.5) * step;
        let vw = (p.layout_no_wrap(value.clone(), display(18.0), th.text).size().x).min(r.right() - x - 66.0);
        text_in(p, pos2(r.right(), y), Align2::RIGHT_CENTER, value, 18.0, vw, display, th.text);
        text_in(p, pos2(x, y), Align2::LEFT_CENTER, tr(name), 15.0, r.right() - x - vw - 8.0, font, th.ink);
        line(p, &[pos2(x, y + step / 2.0), pos2(r.right(), y + step / 2.0)], 1.0, hair(th));
    }
}

/// The ship or the rover in parts: numbers lead from the drawing to the list of switches beside it.
fn parts_drawing(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    sheet(p, r, th);
    let low = r.width() < 480.0;
    let s = (r.width() / 624.0).min(r.height() / 540.0).max(0.62);
    let m = 16.0;
    let hull = d.shields().and_then(|s| s.hull);
    let mut top = r.top() + 12.0;
    if let Some((name, maker)) = d.vehicle() {
        let base = r.top() + 50.0 * s.max(0.8);
        based(p, r.left() + m, base, -1, &name, 44.0 * s, r.width() * if hull.is_some() { 0.66 } else { 0.94 }, display, th.text);
        based(p, r.left() + m, base + 23.0 * s.max(0.8), -1, &maker, 18.0 * s.max(0.85), r.width() * 0.6, font, th.ink);
        if let Some(h) = hull {
            based(p, r.right() - m, base, 1, &format!("{:.0} %", h * 100.0), 44.0 * s, r.width() * 0.28, display, if level_tone(h) == Tone::Normal { th.text } else { th.alert });
            based(p, r.right() - m, base + 23.0 * s.max(0.8), 1, tr("Hull"), 18.0 * s.max(0.85), r.width() * 0.2, font, th.ink);
        }
        top = base + 34.0 * s.max(0.8);
    }
    let field = Rect::from_min_max(pos2(r.left() + m, top), pos2(if low { r.right() - m } else { r.left() + r.width() * 0.575 }, r.bottom() - if low { 30.0 } else { 12.0 }));
    let z = (field.width() / 51.0).min(field.height() / 55.0);
    let c = field.center();
    let at = |x: f32, y: f32| c + vec2(x - 32.0, y - 31.3) * z;
    centre(p, pos2(c.x, field.top()), pos2(c.x, field.bottom()), th);
    centre(p, pos2(c.x - 25.0 * z, c.y), pos2(c.x + 25.0 * z, c.y), th);
    let ground = d.ground();
    let spots = spots(d);
    let on = |at: Vec2| c + at * ROVER / 100.0 * z;
    let mut real = None;
    if ground {
        parts::vehicle(d)(p, c, ROVER * z, Vec2::UP, th.panel, tinted(th), Stroke::new(1.8, th.text));
    } else {
        real = drawing(p, Rect::from_center_size(c, Vec2::splat(46.0 * z)), d, parts::PLAN, None, th, || {
            p.add(Shape::closed_line(ship(c, z, d.industrial()), Stroke::new(2.4, th.text)));
            p.add(Shape::closed_line(cockpit(c, z, d), Stroke::new(1.5, th.text)));
            line(p, &[at(26.2, 25.4), at(27.1, 44.5)], 1.2, th.text);
            line(p, &[at(37.8, 25.4), at(36.9, 44.5)], 1.2, th.text);
        });
    }

    let pw = d.power();
    let fill = |k: usize| if pw.as_ref().is_some_and(|w| w.groups[k]) { th.primary } else { th.panel };
    let edge = Stroke::new(1.8, th.text);
    let part = |a: Rect, k: usize| p.rect(a, 0.0, fill(k), edge, StrokeKind::Middle);
    // order of the groups: reactor, engines, weapons, shields
    let core = if ground { on(spots.core) } else { at(32.0, 34.0) };
    p.circle(core, 3.0 * z, fill(0), edge);
    p.circle_stroke(core, 1.3 * z, edge);
    let guns = guns_at(c, z, d, real);
    // the industrial ship's engines stand further apart
    let engine_x = if d.industrial() { 8.7 } else { 7.8 };
    let engines = engines_at(d, real).unwrap_or([-1.0, 1.0].map(|side| if ground { on(vec2(spots.engine.x * side, spots.engine.y)) } else { at(32.0 + engine_x * side, 49.4) }));
    for (engine, gun) in engines.into_iter().zip(guns) {
        part(Rect::from_center_size(engine, vec2(2.0, 6.0) * z), 1);
        part(gun, 2);
    }
    // none in NAV, as on the pilot's page: they fade away
    let fade = 1.0 - parts::around(p, d.shields().as_ref()).join;
    let faces = d.shields().filter(|_| fade > 0.0).map(|s| s.faces).unwrap_or_default();
    for (k, (x, y, across)) in [(32.0, 4.5, true), (32.0, 58.2, true), (7.6, 31.3, false), (56.4, 31.3, false)].into_iter().enumerate() {
        let size = if across { vec2(18.0, 1.6) } else { vec2(1.6, 18.0) } * z;
        let a = Rect::from_center_size(at(x, y), size);
        let v = match faces.len() {
            0 => continue,
            1 => faces[0],
            n if k < n => faces[k],
            _ => continue,
        };
        p.rect_filled(a, 0.0, th.panel.gamma_multiply(fade));
        if pw.as_ref().is_none_or(|w| w.groups[3]) {
            let size = if across { vec2(size.x * v, size.y) } else { vec2(size.x, size.y * v) };
            p.rect_filled(Rect::from_center_size(a.center(), size), 0.0, if level_tone(v) == Tone::Normal { th.primary } else { YELLOW }.gamma_multiply(fade));
        }
        p.rect_stroke(a, 0.0, Stroke::new(edge.width, edge.color.gamma_multiply(fade)), StrokeKind::Middle);
    }

    let mut lamps_at = Rect::from_min_max(pos2(r.left() + r.width() * 0.63, r.top() + r.height() * 0.73), r.max - vec2(m, 10.0));
    if low {
        // the list stands below as switches; only the systems without one stay here
        lamps_at = Rect::from_min_max(pos2(r.left() + m, r.bottom() - 24.0), pos2(r.right() - m, r.bottom() - 4.0));
    } else {
        let list = |k: usize| {
            let [x, y, _, h] = LIST[k].1;
            pos2(r.left() + r.width() * x, r.top() + r.height() * (y + h / 2.0))
        };
        let b = 13.0 * s.max(0.85);
        // reactor, weapons, shields, engines, in the list's order
        let starts = if ground {
            [on(spots.core + vec2(4.0, -7.0)), guns[1].right_center(), at(57.2, 33.0), on(spots.nozzle)]
        } else {
            let (gun, engine) = if real.is_some() { (guns[1].right_center(), engines[1] + vec2(1.0, 1.6) * z) } else { (at(48.7, 32.4), at(33.0 + engine_x, 51.0)) };
            [at(34.4, 32.0), gun, at(57.2, 33.0), engine]
        };
        let slope = if ground { spots.slope } else { 0.5 };
        for (k, from) in starts.into_iter().enumerate() {
            if k == 2 && faces.is_empty() {
                // nothing to point at
                continue;
            }
            let to = list(k) - vec2(b + 4.0, 0.0);
            let path = match k {
                3 => vec![from, pos2(to.x, from.y), to],
                2 => vec![from, to],
                _ => vec![from, pos2((from.x + (from.y - to.y).abs() * slope).min(to.x - b - 6.0), to.y), to],
            };
            line(p, &path, 1.3, th.text);
        }
        for k in 0..4 {
            balloon(p, list(k) - vec2(b + 4.0, 0.0), b, k + 1, th);
        }
        let list = Rect::from_min_max(
            r.min + r.size() * vec2(LIST[0].1[0], LIST[0].1[1]),
            r.min + r.size() * vec2(LIST[3].1[0] + LIST[3].1[2], LIST[3].1[1] + LIST[3].1[3]),
        );
        p.rect_filled(list.expand(1.5), 0.0, th.text);
    }
    if let Some(w) = &pw {
        let n = w.lamps.len().max(1) as f32;
        for (k, (name, on)) in w.lamps.iter().enumerate() {
            let state = tr(if *on { "On" } else { "Off" });
            let col = if *on { th.text } else { Theme::over(th.off) };
            if low {
                let cell = lamps_at.width() / n;
                let c = pos2(lamps_at.left() + (k as f32 + 0.5) * cell, lamps_at.center().y);
                if !on {
                    p.rect_filled(Rect::from_center_size(c, vec2(cell - 2.0, lamps_at.height())), 0.0, th.off);
                }
                text_in(p, c, Align2::CENTER_CENTER, &parts::system_in(p, name, 14.0, cell - 6.0, font, |s| format!("{s}: {state}")), 14.0, cell - 6.0, font, col);
                continue;
            }
            let step = (lamps_at.height() / n).min(36.0);
            let y = lamps_at.top() + (k as f32 + 0.5) * step;
            if !on {
                p.rect_filled(Rect::from_x_y_ranges(lamps_at.x_range(), y - step / 2.0 + 1.0..=y + step / 2.0), 0.0, th.off);
            }
            text_in(p, pos2(lamps_at.left() + 12.0, y), Align2::LEFT_CENTER, tr(parts::system(name)), 17.0, lamps_at.width() - 70.0, font, col);
            p.text(pos2(lamps_at.right() - 12.0, y), Align2::RIGHT_CENTER, state, display(17.0), col);
            line(p, &[pos2(lamps_at.left(), y + step / 2.0), pos2(lamps_at.right(), y + step / 2.0)], 1.0, hair(th));
        }
    }
}

/// The armament as a numbered parts list.
fn guns(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(w) = d.weapons() else { return };
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    sheet(p, r, th);
    let split = r.left() + r.width() * 0.34;
    let left = Rect::from_min_max(r.min, pos2(split, r.bottom()));
    let s = (r.width() / 624.0).clamp(0.62, 1.4);
    let z = ((left.width() - 24.0) / 44.0).min((left.height() - 90.0 * s) / 50.0);
    let c = pos2(left.center().x, left.top() + 16.0 + 23.5 * z);
    centre(p, c - vec2(0.0, 24.0 * z), c + vec2(0.0, 25.0 * z), th);
    let mut real = None;
    if d.ground() {
        parts::vehicle(d)(p, c, ROVER * z, Vec2::UP, th.panel, tinted(th), Stroke::new(1.5, th.text));
    } else {
        real = drawing(p, Rect::from_center_size(c, Vec2::splat(44.0 * z)), d, parts::PLAN, None, th, || {
            p.add(Shape::closed_line(ship(c, z, d.industrial()), Stroke::new(1.8, th.text)));
        });
    }
    for gun in guns_at(c, z, d, real) {
        p.rect(gun, 0.0, th.primary, Stroke::new(1.5, th.text), StrokeKind::Middle);
    }
    let foot = left.bottom() - 14.0 * s;
    based(p, left.center().x, foot - 34.0 * s, 0, &format!("{} {}", tr("Group"), w.group), 26.0 * s.max(0.8), left.width() - 20.0, display, th.text);
    based(p, left.center().x, foot - 8.0 * s, 0, &w.preset, 17.0 * s.max(0.85), left.width() - 20.0, font, th.ink);
    line(p, &[pos2(split, r.top()), pos2(split, r.bottom())], 1.5, th.text);

    let right = Rect::from_min_max(pos2(split, r.top()), r.max).shrink2(vec2(12.0, 0.0));
    let head_h = 30.0;
    let n = w.guns.len() + w.counters.len();
    let step = ((right.height() - head_h) / n.max(1) as f32).min(52.0);
    let size = (step * 0.42).clamp(12.0, 19.0);
    text_in(p, pos2(right.left(), r.top() + head_h / 2.0 + 1.0), Align2::LEFT_CENTER, tr("Designation"), 14.5, right.width() * 0.6, font, th.ink);
    text_in(p, pos2(right.right(), r.top() + head_h / 2.0 + 1.0), Align2::RIGHT_CENTER, tr("State"), 14.5, right.width() * 0.3, font, th.ink);
    line(p, &[pos2(split, r.top() + head_h), pos2(r.right(), r.top() + head_h)], 1.5, th.text);
    let row = |k: usize| Rect::from_min_size(pos2(split + 1.0, r.top() + head_h + k as f32 * step), vec2(r.right() - split - 2.5, step));
    for (k, gun) in w.guns.iter().enumerate() {
        let c = row(k);
        let loading = gun.powered && !gun.ready;
        let (fill, col) = if loading { (YELLOW, DARK) } else if gun.powered && gun.selected { (th.primary, Theme::over(th.primary)) } else { (th.panel, th.text) };
        p.rect_filled(c.shrink2(vec2(0.0, 0.75)), 0.0, fill);
        let word = tr(if !gun.powered { "Off" } else if loading { "Loading" } else { "Ready" });
        let ww = p.layout_no_wrap(word.into(), display(size), col).size().x;
        balloon(p, pos2(c.left() + 12.0 + size * 0.7, c.center().y), size * 0.78, k + 1, th);
        text_in(p, pos2(c.left() + 22.0 + size * 1.5, c.center().y), Align2::LEFT_CENTER, &gun.name, size, c.width() - ww - 46.0 - size * 1.5, font, col);
        p.text(pos2(c.right() - 11.0, c.center().y), Align2::RIGHT_CENTER, word, display(size), col);
        line(p, &[c.left_bottom(), c.right_bottom()], 1.0, hair(th));
    }
    for (k, (name, left)) in w.counters.iter().enumerate() {
        let c = row(w.guns.len() + k);
        let few = *left < 5;
        if few {
            p.rect_filled(c.shrink2(vec2(0.0, 0.75)), 0.0, YELLOW);
        }
        let col = if few { DARK } else { th.text };
        text_in(p, pos2(c.left() + 22.0 + size * 1.5, c.center().y), Align2::LEFT_CENTER, tr(name), size, c.width() * 0.5, font, col);
        p.text(pos2(c.right() - 11.0, c.center().y), Align2::RIGHT_CENTER, format!("{left} ×"), display(size), col);
        line(p, &[c.left_bottom(), c.right_bottom()], 1.0, hair(th));
    }
}

/// The body as a figure with numbered notes, the pulse on squared paper.
fn figure(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    sheet(p, r, th);
    let x1 = r.left() + r.width() * 0.42;
    // 256 units high, 110 wide: as large as the space left of the notes allows
    let k = ((r.height() - 28.0) / 256.0).min((x1 - r.left() - 14.0) / 110.0);
    let c = pos2((r.left() + x1) / 2.0, r.center().y);
    let at = |x: f32, y: f32| c + vec2(x, y - 128.0) * k;
    centre(p, pos2(c.x, r.top() + 8.0), pos2(c.x, r.bottom() - 8.0), th);
    let suit = Rect::from_center_size(c, Vec2::splat((273.0 * k).round())).round_ui();
    let (lines, visor) = icons::body();
    icon(p, visor, suit.size(), suit, th.primary.gamma_multiply(0.4));
    icon(p, lines, suit.size(), suit, th.text);

    let pulse_h = r.height() * 0.34;
    let list = Rect::from_min_max(pos2(x1, r.top() + 12.0), pos2(r.right() - 14.0, r.bottom() - pulse_h - 6.0));
    // where on the body each value belongs, from top to bottom
    let mut notes: Vec<_> = d.vitals().into_iter().map(|v| {
        let spot: (f32, f32) = match v.name {
            "O2" => (11.0, 20.0),
            "Thirst" => (5.0, 46.0),
            "Health" => (12.0, 65.0),
            _ => (8.0, 99.0),
        };
        (v, spot)
    }).collect();
    notes.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
    let step = list.height() / notes.len().max(1) as f32;
    let b = (step * 0.27).clamp(9.0, 14.0);
    for (n, (v, spot)) in notes.iter().enumerate() {
        let row = Rect::from_min_size(pos2(list.left(), list.top() + n as f32 * step), vec2(list.width(), step));
        let c = pos2(row.left() + b, row.center().y);
        let from = at(spot.0, spot.1);
        p.circle_filled(from, 2.8, th.text);
        line(p, &[from, pos2(c.x - b - 16.0, c.y), c], 1.2, th.text);
        balloon(p, c, b, n + 1, th);
        let scale = Rect::from_min_max(pos2(c.x + b + 12.0, row.top() + 3.0), pos2(row.right(), row.bottom() - 5.0));
        ruler(p, scale, tr(v.name), &format!("{:.0} %", v.level * 100.0), false, v.level, None, (step * 0.32).clamp(13.0, 18.0), th);
    }

    let Some(pulse) = d.pulse() else { return };
    let paper = Rect::from_min_max(pos2(x1, r.bottom() - pulse_h), r.max - vec2(14.0, 12.0));
    let cell = 9.0;
    let grid = th.panel.lerp_to_gamma(th.ink, 0.22);
    let (mut x, mut y) = (paper.left(), paper.top());
    while x < paper.right() {
        line(p, &[pos2(x, paper.top()), pos2(x, paper.bottom())], 1.0, grid);
        x += cell;
    }
    while y < paper.bottom() {
        line(p, &[pos2(paper.left(), y), pos2(paper.right(), y)], 1.0, grid);
        y += cell;
    }
    let size = (paper.height() * 0.4).clamp(22.0, 44.0);
    let g = p.layout_no_wrap(format!("{:.0}", pulse.bpm), display(size), if pulse.high { th.alert } else { th.text });
    let unit = p.layout_no_wrap(tr("Pulse, bpm").into(), font(13.5), th.ink);
    let tag = Rect::from_min_size(paper.min, vec2(g.size().x.max(unit.size().x) + 14.0, paper.height()));
    p.rect_filled(tag, 0.0, th.panel);
    let mid = tag.center().y - (g.size().y + unit.size().y - 6.0) / 2.0;
    let below = mid + g.size().y - 6.0;
    p.galley(pos2(tag.left() + 7.0, mid), g, th.text);
    p.galley(pos2(tag.left() + 7.0, below), unit, th.ink);
    let area = Rect::from_min_max(pos2(tag.right(), paper.top()), paper.max);
    let secs = area.width() as f64 / 95.0;
    let n = (area.width() / 3.0).max(2.0) as usize;
    let pts = (0..=n)
        .map(|i| {
            let back = (n - i) as f64 / n as f64 * secs * pulse.rate;
            let v = heartbeat((pulse.phase - back).rem_euclid(1.0) as f32);
            pos2(area.left() + i as f32 / n as f32 * area.width(), area.bottom() - area.height() * (0.24 + 0.7 * v))
        })
        .collect();
    parts::trace(p, pts, 2.2, if pulse.high { th.alert } else { th.text });
    p.rect_stroke(paper, 0.0, Stroke::new(1.3, th.text), StrokeKind::Inside);
    crate::paint::scrolling(p);
}

/// The session as entries in a ruled book, the newest on top.
fn logbook(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    sheet(p, r, th);
    let step = 34.0;
    let head_h = 32.0;
    let rows = ((r.height() - head_h) / step) as usize;
    let x = r.left() + 92.0;
    p.text(pos2(x - 12.0, r.top() + 16.0), Align2::RIGHT_CENTER, tr("Ago"), font(14.5), th.ink);
    p.text(pos2(x + 12.0, r.top() + 16.0), Align2::LEFT_CENTER, tr("Entry"), font(14.5), th.ink);
    line(p, &[pos2(r.left(), r.top() + head_h), pos2(r.right(), r.top() + head_h)], 1.5, th.text);
    line(p, &[pos2(x, r.top()), pos2(x, r.bottom())], 1.0, th.alert);
    let log = d.log(rows);
    for k in 0..rows {
        let y = r.top() + head_h + (k as f32 + 0.5) * step;
        if k + 1 < rows {
            line(p, &[pos2(r.left() + 1.5, y + step / 2.0), pos2(r.right() - 1.5, y + step / 2.0)], 1.0, hair(th));
        }
        let Some(e) = log.get(k) else { continue };
        text_in(p, pos2(x - 12.0, y), Align2::RIGHT_CENTER, &e.ago, 16.0, 74.0, font, th.ink);
        let w = r.right() - x - 26.0;
        if e.notice {
            let size = 18.0;
            let g = p.layout_no_wrap(e.text.clone(), display(size), th.text);
            let mark = vec2(g.size().x.min(w) + 8.0, 23.0);
            // struck through with a marker
            p.rect_filled(Rect::from_min_size(pos2(x + 8.0, y - 11.5), mark), 0.0, th.primary.gamma_multiply(0.4));
        }
        let face = if e.notice { display } else { font };
        text_in(p, pos2(x + 12.0, y), Align2::LEFT_CENTER, &cut(p, &e.text, 18.0, w, face), 18.0, w, face, th.text);
    }
    if log.is_empty() {
        p.text(pos2(x + 12.0, r.top() + head_h + step / 2.0), Align2::LEFT_CENTER, tr("Nothing happened yet"), font(18.0), th.text);
    }
}

/// The tracked contract as a filled-in work order.
fn order(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(c) = d.contract() else { return };
    sheet(p, r, th);
    let s = (r.width() / 624.0).clamp(0.62, 1.4);
    let (x0, x1) = (r.left() + 16.0 * s, r.right() - 16.0 * s);
    let small = 15.5 * s.max(0.88);
    let heads = [0.0, 0.3, 0.56, 0.8, 1.0].map(|k| r.top() + r.height() * k);
    for y in &heads[1..4] {
        line(p, &[pos2(r.left(), *y), pos2(r.right(), *y)], 1.2, th.text);
    }
    let name = |x: f32, y: f32, text: &str| p.text(pos2(x, y + 9.0 * s), Align2::LEFT_TOP, tr(text), font(small), th.ink);
    let field = |k: usize| (heads[k] + 9.0 * s + small * 1.35, heads[k + 1] - 8.0);

    name(x0, heads[0], "Contract");
    let (y, end) = field(0);
    let g = words(p, &c.title, 38.0 * s, vec2(x1 - x0, end - y), display, th.text);
    p.galley(pos2(x0, y), g, th.text);

    let mid = r.left() + r.width() * 0.5;
    line(p, &[pos2(mid, heads[1]), pos2(mid, heads[2])], 1.2, th.text);
    name(x0, heads[1], "Client");
    let (y, end) = field(1);
    let g = words(p, &c.giver, 25.0 * s, vec2(mid - x0 - 12.0, end - y), display, th.text);
    p.galley(pos2(x0, y), g, th.text);
    name(mid + 16.0 * s, heads[1], "Time left");
    if let Some((left, tone)) = c.time_left() {
        let col = match tone {
            Tone::Alert => th.alert,
            Tone::Warn => th.warn,
            _ => th.text,
        };
        let h = (end - y).min(74.0 * s);
        based(p, mid + 16.0 * s, y + h * 0.82, -1, &left, h, x1 - mid - 16.0 * s, display, col);
    }

    name(x0, heads[2], "Objective");
    let (y, end) = field(2);
    let g = words(p, &c.objective, 25.0 * s, vec2(x1 - x0, end - y), display, th.text);
    p.galley(pos2(x0, y), g, th.text);

    name(x0, heads[3], "Objectives");
    if c.total > 0 {
        p.text(pos2(x1, heads[3] + 9.0 * s), Align2::RIGHT_TOP, format!("{}/{}", c.done, c.total), display(small), th.text);
        let (y, end) = field(3);
        let n = c.total.min(16) as f32;
        let side = (end - y - 4.0).min(46.0 * s).min((x1 - x0) / n - 8.0);
        for k in 0..n as u32 {
            let b = Rect::from_min_size(pos2(x0 + k as f32 * (side + 12.0 * s).min((x1 - x0) / n), y + 2.0), Vec2::splat(side));
            let done = k * c.total < c.done * n as u32;
            p.rect(b, 0.0, if done { th.primary } else { th.panel }, Stroke::new(1.8, th.text), StrokeKind::Inside);
            if done {
                line(p, &[b.min + b.size() * vec2(0.2, 0.54), b.min + b.size() * vec2(0.43, 0.77), b.min + b.size() * vec2(0.82, 0.24)], 3.0, Theme::over(th.primary));
            }
        }
    }
}

fn mission_card(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let r = t.rect;
    let Some(c) = d.contract() else { return };
    p.rect_filled(r, 0.0, th.panel.lerp_to_gamma(th.primary, t.felt()));
    let inner = r.shrink2(vec2(13.0, 6.0));
    let right = (inner.width() * 0.26).min(130.0);
    let k = (r.height() / 74.0).clamp(0.85, 1.25);
    if let Some((left, tone)) = c.time_left() {
        let col = if tone == Tone::Accent { th.text } else { th.tone(tone) };
        text_in(p, pos2(inner.right(), inner.top() - 2.0), Align2::RIGHT_TOP, &left, 27.0 * k, right, display, col);
    }
    if c.total > 0 {
        p.text(inner.right_bottom(), Align2::RIGHT_BOTTOM, format!("{}/{}", c.done, c.total), font(16.0 * k), th.ink);
    }
    let w = inner.width() - right - 14.0;
    text_in(p, inner.left_top(), Align2::LEFT_TOP, &c.title, 20.5 * k, w, display, th.text);
    let g = lines(p, &c.objective, 16.0 * k, th.ink, w, 1);
    p.galley(inner.left_top() + vec2(0.0, 28.0 * k), g, th.ink);
}
