//! Glass cockpit: a primary flight display and system synoptics on flat dark glass.

use eframe::egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, emath::GuiRounding as _, pos2, vec2};

use super::classic;
use super::layout::{arrange, group, hero, keys, Block, Grid, Hero};
use super::parts::{self, faces, gradient, hold_fill, ship, ship_rect, words, Ink};
use super::{Alarm, Face, Fonts, Page, Plan, Skin, Standby, Tab};
use crate::i18n::tr;
use crate::icons;
use crate::pages::{PageId, Widget};
use crate::paint::{self, arc, cut, display, fitted, font, heading_name, icon, lines, outline, remembered, star, text_in, MIN_TEXT};
use crate::model::Paint;
use crate::readings::{heartbeat, level_tone, split_distance, Data, Lamp};
use crate::theme::{legible, luminance, rgb, Corner, GaugeStyle, Theme, Tone};
use crate::tiles::{Look, TileView};

pub struct Glass;

const GRID: Grid = Grid { gap: 8.0, block: 8.0, min_w: 112.0, title: 28.0, pad: 0.0 };
/// Light type on the flight display.
const SCALE: Color32 = rgb(0xE6E6E6);
/// Missile and hit.
const RED: Color32 = rgb(0xD5281C);
const YELLOW: Color32 = rgb(0xFFC22E);

/// The maker's colour at a set luminance, loud ones greyed: every maker's sky is as calm and carries white type as well.
fn shade(th: &Theme, lum: f32) -> Color32 {
    let [r, g, b, _] = th.primary.to_array();
    let loud = 1.0 - r.min(g).min(b) as f32 / r.max(g).max(b).max(1) as f32;
    let c = th.primary.lerp_to_gamma(Color32::GRAY, (loud - 0.45).clamp(0.0, 0.45));
    Color32::BLACK.lerp_to_gamma(c, (lum / luminance(c)).powf(1.0 / 2.4).min(1.0))
}

/// Dark plate behind scales and readings.
fn plate(th: &Theme) -> Color32 {
    shade(th, 0.005)
}

/// Dark glass over the sky.
fn smoke(th: &Theme, a: f32) -> Color32 {
    plate(th).gamma_multiply(a)
}

impl Skin for Glass {
    fn id(&self) -> &'static str {
        "glass"
    }

    fn name(&self) -> &'static str {
        "Glass cockpit"
    }

    fn fonts(&self) -> Fonts {
        Fonts {
            body: Face { name: "b612", bytes: include_bytes!("../../assets/fonts/B612-Regular.ttf"), weight: None },
            display: Face { name: "b612-bold", bytes: include_bytes!("../../assets/fonts/B612-Bold.ttf"), weight: None },
            matrix: None,
        }
    }

    fn dress(&self, maker: Theme) -> Theme {
        let bg = rgb(0x0C1012).lerp_to_gamma(maker.primary, 0.07);
        let panel = bg.lerp_to_gamma(maker.primary, 0.11);
        Theme {
            bg,
            panel,
            ink: legible(maker.primary.lerp_to_gamma(maker.text, 0.45), Color32::WHITE, &[panel.lerp_to_gamma(maker.primary, 0.1)], 4.6),
            text: legible(maker.text, Color32::WHITE, &[bg], 9.0),
            alert: legible(maker.alert, Color32::WHITE, &[panel], 4.8),
            corner: Corner::Round(8.0),
            stroke: 1.0,
            gap: 8.0,
            gauge: GaugeStyle::Bar,
            uppercase: false,
            caps: false,
            ..maker
        }
    }

    fn layout(&self, page: Page, _th: &Theme) -> Plan {
        let w = page.room.x;
        let low = w < 480.0;
        let lamps = || keys(1, if low { 56.0 } else { 28.0 }, if low { 60.0 } else { 34.0 }, parts::LAMP_ROW);
        let blocks = match page.id {
            PageId::Pilot => vec![
                hero(&["Shields", "Flight", "Heading", "Fuel", "G"], (w * 0.58).clamp(260.0, 400.0)),
                lamps(),
                parts::pilot(low, 62.0, 92.0),
            ],
            PageId::Drive => vec![
                hero(&["Drive", "Hull", "Heading", "Fuel"], (w * 0.6).clamp(260.0, 420.0)),
                keys(3, 64.0, 100.0, &[("Power", 1), ("Lights", 1), ("Doors", 1)]),
            ],
            PageId::Ship => {
                // on a narrow page the nodes are too small to press: they become keys below the picture
                let on = if low { vec![] } else { nodes(w).to_vec() };
                vec![
                    Block::Hero(Hero { shows: &["Vehicle"], h: (w * 0.62).clamp(230.0, 440.0), grow: 1.0, on }),
                    keys(4, 60.0, 92.0, &[("Power plant", 1), ("Engines", 1), ("Weapons", 1), ("Shields", 1)]),
                    keys(4, 62.0, 92.0, &[
                        ("Doors", 1), ("Door lock", 1), ("Toggle ports", 1), ("Lights", 1), ("Night vision", 1),
                        ("Scan mode", 1), ("Mining mode", 1), ("Salvage mode", 1),
                    ]),
                ]
            }
            PageId::Weapons => vec![
                hero(&["Weapons"], (w * 0.5).clamp(250.0, 400.0)),
                keys(4, 64.0, 96.0, &[
                    ("Guns mode", 1), ("Gimbals", 1), ("Staggered", 1), ("Mode", 1), ("Precision lines", 1), ("PIP", 1), ("Fade PIP", 1), ("Large UI", 1),
                ]),
            ],
            PageId::Ifcs => parts::ifcs(4, 66.0, 104.0),
            PageId::SelfPage => vec![
                hero(&["Vitals", "Pulse"], (w * 0.42).clamp(230.0, 380.0)),
                keys(4, 48.0, 66.0, &[
                    ("Body", 1), ("Outside", 1), ("Breathable", 1), ("Pressure", 1), ("Gravity", 1), ("Radiation", 1), ("CrimeStat", 1), ("aUEC", 1),
                    ("Intoxication", 1), ("Location", 3),
                ]),
                keys(1, 74.0, 96.0, &[("Contract", 1)]),
                keys(5, 60.0, 88.0, &[("mobiGlas", 1), ("Starmap", 1), ("Flashlight", 1), ("Helmet", 1), ("Wipe visor", 1)]),
            ],
            PageId::Social => {
                let favs: Vec<_> = page.tiles[..page.favs].iter().map(|t| (t.label, 1)).collect();
                vec![keys(3, 88.0, 120.0, &favs)]
            }
            PageId::Mining => vec![
                keys(2, 92.0, 240.0, &[("Laser type", 1), ("Mode", 1)]),
                group("Modules", 4, 84.0, 200.0, &[("Module 1", 1), ("Module 2", 1), ("Module 3", 1), ("Perm. module", 1)]),
                group("Cargo", 1, 72.0, 94.0, &[("Jettison volatile cargo", 1)]),
            ],
            PageId::Salvage => parts::salvage(3, 66.0, 104.0),
            PageId::Log => vec![
                keys(4, 56.0, 72.0, &[("In game", 1), ("In vehicle", 1), ("Deaths", 1), ("Earned", 1)]),
                hero(&["Log"], 260.0),
            ],
            PageId::Mission => vec![hero(&["Contract", "Objective", "Client", "Time left", "Objectives"], 300.0)],
            PageId::Debug | PageId::Status | PageId::Blueprints | PageId::Scanning => vec![],
        };
        let rest = match page.id {
            PageId::Social => (if low { 4 } else { 6 }, 68.0, 130.0),
            _ => (4, 96.0, 210.0),
        };
        let grid = if page.id == PageId::Social { Grid { min_w: 78.0, ..GRID } } else { GRID };
        arrange(page, blocks, rest, &grid)
    }

    fn tabs(&self, p: &Painter, tabs: &[Tab], x: f32, th: &Theme) {
        let Some(first) = tabs.first().map(|t| t.rect) else { return };
        let step = first.width() + th.gap;
        p.rect_filled(first.translate(vec2(x * step, 0.0)), 6.0, th.primary);
        for t in tabs {
            let col = th.ink.lerp_to_gamma(Theme::over(th.primary), t.on);
            let face = if t.on > 0.5 { display } else { font };
            text_in(p, t.rect.center(), Align2::CENTER_CENTER, &t.text, 15.0, t.rect.width() - 8.0, face, col);
        }
    }

    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme) {
        let fill = if strong { th.accent } else { th.panel.lerp_to_gamma(th.primary, if hovered { 0.1 } else { 0.0 } + 0.25 * press) };
        p.rect_filled(r, 6.0, fill);
    }

    fn group(&self, p: &Painter, title: &str, r: Rect, th: &Theme) {
        p.text(pos2(r.left() + 2.0, r.top() + 14.0), Align2::LEFT_CENTER, title, font(14.0), th.ink);
    }

    fn hero(&self, p: &Painter, page: PageId, r: Rect, d: &Data, th: &Theme) {
        match page {
            PageId::Ship => synoptic(p, r, d, th),
            PageId::Weapons => armament(p, r, d, th),
            PageId::SelfPage => body(p, r, d, th),
            PageId::Log => timeline(p, r, d, th),
            PageId::Mission => contract(p, r, d, th),
            _ => flight_display(p, r, d, th),
        }
    }

    /// A compass card around the ship.
    fn search(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) {
        let (c, rad) = (r.center(), r.width().min(r.height()) / 2.0 - 2.0);
        p.circle_filled(c, rad, plate(th));
        for deg in (0..360).step_by(if rad < 90.0 { 10 } else { 5 }) {
            let dir = Vec2::angled((deg as f32 - 90.0).to_radians());
            let len = if deg % 30 == 0 { 0.085 } else { 0.045 };
            p.line_segment([c + dir * rad * 0.97, c + dir * rad * (0.97 - len)], Stroke::new(1.5, SCALE));
            if deg % 90 == 0 {
                p.text(c + dir * rad * 0.79, Align2::CENTER_CENTER, heading_name(deg), display((rad * 0.092).max(11.0)), Color32::WHITE);
            } else if deg % 30 == 0 && rad > 105.0 {
                p.text(c + dir * rad * 0.79, Align2::CENTER_CENTER, format!("{:02}", deg / 10), font((rad * 0.075).max(10.0)), SCALE);
            }
        }
        p.circle_stroke(c, rad * 0.55, Stroke::new(rad * 0.04, th.primary.gamma_multiply(if s.found { 0.9 } else { 0.25 })));
        parts::search_beam(p, c, rad * 0.97, s, th.primary);
        let at = ship_rect(c, rad * 0.0115).round_ui();
        icon(p, icons::ship(false), at.size(), at, if s.found { th.primary } else { Color32::WHITE });
    }

    fn missile(&self, p: &Painter, window: Rect, band: Rect, a: &Alarm, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).0;
        p.rect_stroke(window, 8.0, Stroke::new(5.0, col.gamma_multiply(parts::beat(a.now))), StrokeKind::Inside);
        p.rect_filled(band, 0.0, th.bg);
        let r = band.shrink(7.0);
        p.rect_filled(r, 8.0, col);
        let ink = Theme::over(col);
        let (main, side) = parts::alarm_parts(r, a, 40.0);
        parts::call(p, parts::alarm_middle(r, main), a, r.height() * 0.7, ink);
        if let Some(side) = side {
            // a readout window like that of the tapes
            let w = side.shrink2(vec2(10.0, (r.height() * 0.12).min(12.0)));
            p.rect(w, 5.0, self::plate(th), Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
            parts::rounds(p, w.shrink2(vec2(14.0, 3.0)), a, 19.0, SCALE, Color32::WHITE, th, display);
        }
    }

    fn hit_edge(&self, p: &Painter, window: Rect, th: &Theme) {
        p.rect_stroke(window, 12.0, Stroke::new(12.0, parts::danger(th, RED, YELLOW).1), StrokeKind::Inside);
    }

    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, th: &Theme) {
        let col = parts::danger(th, RED, YELLOW).1;
        p.rect_filled(r.expand(5.0), 12.0, self::plate(th));
        p.rect_filled(r, 8.0, col);
        text_in(p, r.center(), Align2::CENTER_CENTER, word, r.height() * 0.62, r.width() * 0.86, display, Theme::over(col));
    }

    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme) {
        match t.look {
            Look::Instrument(Widget::Warnings) => lamps(p, t.rect, d, th),
            Look::Instrument(Widget::Mission) => mission_card(p, t, d, th),
            Look::Instrument(Widget::Quantum) => {
                frame(p, t, th);
                quantum(p, t, d, th);
            }
            Look::Instrument(w) => {
                p.rect_filled(t.rect, 8.0, th.panel);
                let r = t.rect.shrink(12.0);
                p.text(r.left_top(), Align2::LEFT_TOP, &t.label, font(13.0), th.ink);
                classic::instrument(w, p, Rect::from_min_max(r.min + vec2(0.0, 18.0), r.max), d, th, t.unit, &t.keys);
            }
            _ => {
                let k = (t.rect.height() / 76.0).clamp(0.85, 1.4);
                let ink = Ink { label: th.ink, value: th.text, icon: th.primary, glow: th.accent };
                if t.action.is_none() {
                    // a reading: nothing to press, so no key around it
                    let ink = Ink { icon: if t.ring.is_some() { th.accent } else { Color32::TRANSPARENT }, ..ink };
                    parts::key(p, t, t.rect.shrink2(vec2(4.0, 2.0)), &ink, 12.5 * k, 18.0 * k, th);
                    return;
                }
                frame(p, t, th);
                let busy = t.busy.map(|tone| th.tone(tone));
                let ink = Ink {
                    value: busy.unwrap_or(ink.value),
                    icon: busy.unwrap_or(if t.powered || t.danger { th.alert.lerp_to_gamma(Color32::WHITE, 0.4) } else { th.primary.lerp_to_gamma(th.accent, t.on) }),
                    ..ink
                };
                let has_bar = t.switchy && t.look == Look::Value || t.busy.is_some() || t.card && t.on > 0.0;
                let r = Rect::from_min_max(t.rect.min + vec2(12.0, 6.0), t.rect.max - vec2(12.0, if has_bar || t.level.is_some() { 14.0 } else { 6.0 }));
                parts::key(p, t, r, &ink, 12.5 * k, 18.0 * k, th);
                if t.fav {
                    star(p, t.rect.right_top() + vec2(-13.0, 13.0), 6.0, th.accent);
                }
                if has_bar {
                    light_bar(p, t, th);
                }
                parts::level(p, t, th.accent);
            }
        }
    }

    /// The glass goes dark and comes back with the new page.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        p.rect_filled(r, 10.0, th.bg.gamma_multiply(((1.0 - k) / 0.5).min(1.0)));
        let a = (k / 0.1).min(1.0) * ((1.0 - k) / 0.4).clamp(0.0, 1.0);
        let g = p.layout_no_wrap(label.to_owned(), display((r.width() / 12.0).clamp(20.0, 40.0)), th.text.gamma_multiply(a));
        let plate = Rect::from_center_size(r.center(), g.size() + vec2(56.0, 32.0));
        p.rect_filled(plate, 10.0, th.panel.gamma_multiply(a));
        p.rect_filled(Rect::from_min_size(plate.left_bottom() - vec2(-28.0, 12.0), vec2((plate.width() - 56.0) * k, 3.0)), 1.5, th.accent.gamma_multiply(a));
        p.galley(plate.center() - g.size() / 2.0 - vec2(0.0, 3.0), g, th.text);
    }
}

/// The reactor in the middle of the ship and the groups it feeds around it, as fractions of a synoptic `w` wide.
fn nodes(w: f32) -> [(&'static str, [f32; 4]); 4] {
    // the reactor stays inside the shield ring, which does not grow with the width alone
    let core = (130.0 / w).min(0.17);
    [
        ("Power plant", [0.5 - core / 2.0, 0.39, core, 0.16]),
        ("Weapons", [0.026, 0.2, 0.24, 0.16]),
        ("Shields", [0.734, 0.2, 0.24, 0.16]),
        ("Engines", [0.38, 0.755, 0.24, 0.16]),
    ]
}

fn frame(p: &Painter, t: &TileView, th: &Theme) {
    let mut fill = th.panel.lerp_to_gamma(th.primary, if t.card { 0.22 } else { 0.04 } * t.on);
    if t.powered || t.danger {
        fill = th.bg.lerp_to_gamma(th.alert, 0.22);
    }
    if t.hovered {
        fill = fill.lerp_to_gamma(th.primary, 0.08);
    }
    fill = fill.lerp_to_gamma(th.primary, 0.26 * t.press).lerp_to_gamma(th.accent, 0.12 * t.flash(0.5));
    if t.ignition.is_some_and(|i| i.1) {
        fill = fill.lerp_to_gamma(th.accent, 0.1 + 0.1 * t.blink);
    }
    p.rect_filled(t.rect, 8.0, fill);
    if t.danger {
        // set apart from every other key: a warning edge
        parts::stripes(p, Rect::from_min_size(t.rect.min + vec2(8.0, 0.0), vec2(t.rect.width() - 16.0, 5.0)), 8.0, th.warn, 0.0);
    }
    hold_fill(p, &outline(t.rect, Corner::Round(8.0)), t, th);
}

/// The light at a key's lower edge: lit when on, running while something is in between.
fn light_bar(p: &Painter, t: &TileView, th: &Theme) {
    let r = Rect::from_min_max(pos2(t.rect.left() + 12.0, t.rect.bottom() - 11.0), pos2(t.rect.right() - 12.0, t.rect.bottom() - 7.0));
    p.rect_filled(r, 2.0, th.panel.lerp_to_gamma(th.primary, 0.2));
    if let Some(tone) = t.busy {
        let (from, to) = match t.ignition {
            Some((k, _)) => (0.0, k),
            // no progress known: the light runs back and forth
            None => (0.55 * t.blink, 0.45 + 0.55 * t.blink),
        };
        let x = |k: f32| r.left() + r.width() * k;
        p.rect_filled(Rect::from_min_max(pos2(x(from), r.top()), pos2(x(to), r.bottom())), 2.0, th.tone(tone));
    } else if t.on > 0.0 {
        let w = r.width() * t.on;
        p.rect_filled(Rect::from_center_size(r.center(), vec2(w, r.height())), 2.0, th.accent);
    }
}

fn lamps(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(lamps) = d.lamps() else { return };
    for (name, lamp, c) in parts::lamp_cells(lamps, r, 4.0, 480.0) {
        let (fill, col, face): (_, _, fn(f32) -> _) = match lamp {
            Lamp::Major => (th.alert, Theme::over(th.alert), display),
            Lamp::Minor => (th.warn, Theme::over(th.warn), display),
            Lamp::Nominal => (th.panel, th.ink, font),
            Lamp::Dark => (th.bg.lerp_to_gamma(th.panel, 0.5), th.ink.lerp_to_gamma(th.bg, 0.12), font),
        };
        p.rect_filled(c, 5.0, fill);
        text_in(p, c.center(), Align2::CENTER_CENTER, name, 13.0, c.width() - 8.0, face, col);
    }
}

fn quantum(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let Some(q) = d.quantum() else { return };
    let r = t.rect.shrink2(vec2(12.0, 8.0));
    let k = (t.rect.height() / 76.0).clamp(0.85, 1.3);
    let name = match &q.destination {
        // a narrow key has no room for the destination
        Some(to) if r.width() > 170.0 => format!("{} › {to}", tr("Quantum")),
        _ => tr("Quantum").to_owned(),
    };
    let right: Vec<String> = [q.distance_m.map(crate::pages::distance), q.eta_s.map(crate::pages::span)].into_iter().flatten().collect();
    let right_w = if right.is_empty() { 0.0 } else { 74.0 * k };
    let bar_y = r.bottom() - 3.0;
    let mid = (r.top() + bar_y - 4.0) / 2.0;
    text_in(p, pos2(r.left(), mid - 2.0), Align2::LEFT_BOTTOM, &name, 12.5 * k, r.width() - right_w - 6.0, font, th.ink);
    let col = if q.tone == Tone::Muted { th.ink } else if q.tone == Tone::Normal { th.text } else { th.tone(q.tone) };
    text_in(p, pos2(r.left(), mid - 3.0), Align2::LEFT_TOP, tr(q.word), 18.0 * k, r.width() - right_w - 6.0, display, col);
    for (i, text) in right.iter().enumerate() {
        let y = mid + if right.len() == 1 { 0.0 } else { (i as f32 - 0.5) * 18.0 * k };
        text_in(p, pos2(r.right(), y), Align2::RIGHT_CENTER, text, 14.0 * k, right_w, font, th.text);
    }
    // spool-up and calibration, half the width each
    let half = (r.width() - 4.0) / 2.0;
    for (i, v) in [q.spool, q.calibration].into_iter().enumerate() {
        let bar = Rect::from_min_size(pos2(r.left() + i as f32 * (half + 4.0), bar_y - 2.0), vec2(half, 4.0));
        p.rect_filled(bar, 2.0, th.panel.lerp_to_gamma(th.primary, 0.2));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(half * v.clamp(0.0, 1.0), 4.0)), 2.0, th.accent);
    }
}

fn percent(v: f32) -> String {
    format!("{:.0} %", v * 100.0)
}

/// The colour of a shield face or tank on the dark display.
fn lit(v: f32, th: &Theme) -> Color32 {
    match level_tone(v) {
        Tone::Normal => th.accent,
        tone => th.tone(tone),
    }
}

/// The primary flight display: speed and altitude tapes beside the ship in the ring of its shields.
fn flight_display(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    let Some(f) = d.flight() else { return };
    let s = (r.width() / 624.0).min(r.height() / 400.0).max(0.5);
    let px = |v: f32| (v * s.max(0.84)).min(v * 1.5);
    let space = p.ctx().animate_bool_with_time(eframe::egui::Id::unique("glass_space"), f.space, 0.8);
    let sky = |air: f32, void: f32| shade(th, air).lerp_to_gamma(shade(th, void), space);
    gradient(p, r, 10.0, &[(0.0, sky(0.01, 0.002)), (0.55, sky(0.055, 0.006)), (1.0, sky(0.115, 0.016))]);

    let m = 16.0 * s;
    let (top, bottom) = (r.top() + px(80.0), r.bottom() - px(48.0));
    let cy = (top + bottom) / 2.0;
    let tape_w = (84.0 * s).max(62.0);

    // speed, or during quantum travel the derived one
    let left = Rect::from_min_max(pos2(r.left() + m, top), pos2(r.left() + m + tape_w, bottom));
    let mut unit = "m/s".to_owned();
    if let Some(v) = f.quantum {
        let (n, u) = split_distance(v);
        unit = format!("{u}/s");
        tape(p, left, None, &n, 1.0, 1.0, true, s, th);
    } else {
        let step = if f.ground { 2.0 } else { 10.0 };
        tape(p, left, Some(f.speed), &format!("{:.0}", f.speed), step, step * 5.0, true, s, th);
    }

    // top left: mode and G
    let col = if f.mode.as_ref().is_some_and(|m| m.1) { th.warn } else { Color32::WHITE };
    let mode = f.mode.as_ref().map(|m| tr(&m.0).to_owned()).unwrap_or_default();
    let mode_end = p.text(pos2(r.left() + m, r.top() + px(8.0)), Align2::LEFT_TOP, mode, display(px(21.0)), col).right() + px(12.0);
    if let Some((g, max)) = f.g {
        p.text(pos2(r.left() + m, r.top() + px(37.0)), Align2::LEFT_TOP, format!("{} G, max {}", crate::pages::g_load(g), crate::pages::g_load(max)), font(px(13.0)), SCALE);
    }
    p.text(pos2(r.left() + m, top - 3.0), Align2::LEFT_BOTTOM, unit, font(px(13.0)), SCALE);
    let mut inner_l = left.right() + 10.0 * s;
    if let Some(b) = f.boost {
        let bar = Rect::from_min_max(pos2(inner_l, top), pos2(inner_l + 6.0 * s, bottom));
        p.rect_filled(bar, 3.0, smoke(th, 0.55));
        let h = bar.height() * b.reserves.clamp(0.0, 1.0);
        let col = if b.critical { th.alert } else if b.engaged { Color32::WHITE } else { lit(b.reserves, th) };
        p.rect_filled(Rect::from_min_max(pos2(bar.left(), bar.bottom() - h), bar.max), 3.0, col);
        p.text(pos2(bar.right(), top - 3.0), Align2::RIGHT_BOTTOM, tr("Boost"), font(px(13.0)), SCALE);
        inner_l = bar.right();
    }

    // right side: altitude, on the ground the hull, in space where the ship is
    let right = Rect::from_min_max(pos2(r.right() - m - tape_w, top), pos2(r.right() - m, bottom));
    let mut inner_r = right.left() - 24.0 * s;
    let hull = d.shields().and_then(|s| s.hull);
    if f.ground {
        if let Some(h) = hull {
            let bar = Rect::from_min_max(pos2(right.right() - 18.0 * s, top), pos2(right.right(), bottom));
            p.rect_filled(bar, 4.0, smoke(th, 0.55));
            p.rect_filled(Rect::from_min_max(pos2(bar.left(), bar.bottom() - bar.height() * h), bar.max), 4.0, lit(h, th));
            p.text(pos2(right.right(), r.top() + px(8.0)), Align2::RIGHT_TOP, percent(h), display(px(21.0)), Color32::WHITE);
            p.text(pos2(right.right(), r.top() + px(37.0)), Align2::RIGHT_TOP, tr("Hull"), font(px(13.0)), SCALE);
            inner_r = bar.left() - 12.0 * s;
        }
    } else if let Some(alt) = f.altitude.filter(|_| !f.space) {
        tape(p, right, Some(alt), &format!("{alt:.0}"), 20.0, 100.0, false, s, th);
        // vertical speed beside the pointer
        let x = right.left() - 15.0 * s;
        let up = (f.climb / 50.0).clamp(-1.0, 1.0) * (bottom - top) * 0.36;
        p.line_segment([pos2(x, cy), pos2(x, cy - up)], Stroke::new(6.0 * s, th.accent));
        p.line_segment([pos2(x - 6.0 * s, cy), pos2(x + 6.0 * s, cy)], Stroke::new(2.0, Color32::WHITE));
        let below = if f.climb < 0.0 { -1.0 } else { 1.0 };
        p.text(pos2(x + 3.0 * s, cy + below * px(16.0)), Align2::CENTER_CENTER, format!("{:+.0}", f.climb), font(px(12.5)), Color32::WHITE);
        let mut y = r.top() + px(10.0);
        if let Some(radar) = f.radar {
            p.text(pos2(right.right(), y), Align2::RIGHT_TOP, format!("{} {}", tr("Radar"), crate::pages::distance(radar as f64)), display(px(14.0)), Color32::WHITE);
        }
        y += px(24.0);
        if let Some(air) = f.air {
            p.text(pos2(right.right(), y), Align2::RIGHT_TOP, format!("{} {}", tr("Air"), crate::pages::air(air)), font(px(12.5)), SCALE);
        }
        p.text(pos2(right.right(), top - 3.0), Align2::RIGHT_BOTTOM, format!("{} m", tr("Altitude")), font(px(13.0)), SCALE);
    } else {
        inner_r = r.right() - m;
    }

    // the heading on a strip, in space the place instead
    let mid = (inner_l + inner_r) / 2.0;
    let mut free = mid - px(46.0);
    if f.space {
        if let Some(place) = d.place() {
            let w = r.width() * 0.52;
            free = r.right() - m - w - 8.0;
            text_in(p, pos2(r.right() - m, r.top() + px(8.0)), Align2::RIGHT_TOP, &place.names.join(" › "), px(19.0), w, display, Color32::WHITE);
            text_in(p, pos2(r.right() - m, r.top() + px(34.0)), Align2::RIGHT_TOP, &place.law, px(13.0), w, font, SCALE);
        }
    } else {
        heading(p, Rect::from_x_y_ranges(inner_l + 20.0..=inner_r - 14.0, r.top() + px(8.0)..=r.top() + px(72.0)), f.heading, px(1.0), th);
    }
    if let Some(h) = hull.filter(|_| !f.ground) {
        text_in(p, pos2(mode_end, r.top() + px(14.0)), Align2::LEFT_TOP, &format!("{} {}", tr("Hull"), percent(h)), px(13.0), free - mode_end, font, SCALE);
    }

    // the shields as a ring with the ship in it, as large as the space between the tapes
    let (top, bottom, half) = (r.top() + px(80.0), r.bottom() - px(8.0), (inner_r - inner_l) / 2.0 - 4.0);
    let c = pos2(mid, (top + bottom) / 2.0);
    let rad = ((bottom - top) / 2.0).min(half);
    let (width, size) = ((rad * 0.085).max(5.0), px(17.0).min(rad * 0.16).max(MIN_TEXT));
    let beside = size * 2.6;
    let tight = half < rad * 0.92 + beside;
    let ring = if tight { rad - size * 0.6 } else { (rad - size * 0.6).min(half - beside) };
    let inner = ring - width / 2.0;
    // in NAV the shields run out and join to one ring for the quantum drive, then the ship grows into the room
    let shields = d.shields();
    let parts::Around { ring: shown, join, levels: fade, charge } = parts::around(p, shields.as_ref());
    let grown = 1.0 - shown;
    let free = shields.as_ref().is_some_and(|s| s.free());
    let tank_w = (r.width() * 0.26).min(170.0 * s.max(1.0));
    p.circle_filled(c, ring, smoke(th, 0.42).gamma_multiply(shown));
    if let Some(sh) = shields.as_ref().filter(|_| shown > 0.0) {
        let ink = |v: f32| if level_tone(v) == Tone::Normal { Color32::WHITE } else { th.tone(level_tone(v)).lerp_to_gamma(Color32::WHITE, 0.25) };
        // the name of the drive stands beside its number where the tanks leave room for both
        let (large, name, small) = (size * 1.25, tr("Quantum drive"), px(14.0));
        let half = parts::charge_room(p, tr("Ready"), large);
        let name_w = paint::width(p, name, small, font) + 7.0;
        let side = (c.x - r.left()).min(r.right() - c.x) - m - tank_w - 8.0;
        let named = half + name_w / 2.0 <= side.min(ring * 0.7);
        let room = half + if named { name_w / 2.0 } else { 0.0 };
        let foot = (room / ring).to_degrees().min(42.0);
        let back = smoke(th, 0.55).lerp_to_gamma(th.primary.gamma_multiply(0.2), join).gamma_multiply(shown);
        parts::Ring { c, rad: ring, width, size, tight, glow: false, back, join, foot }.paint(p, &sh.ring(), |v| lit(v, th).gamma_multiply(fade), |v| ink(v).gamma_multiply(fade));
        if charge > 0.0 {
            // whiter than the shields, so nobody takes it for them
            parts::charge_ring(p, c, ring, width, foot, th.accent.lerp_to_gamma(Color32::WHITE, 0.7).gamma_multiply(charge), &sh.charge, false);
            let y = c.y + ring;
            if named {
                p.text(pos2(c.x - room + 5.0, y), Align2::LEFT_CENTER, name, font(small), SCALE.gamma_multiply(charge));
            }
            p.text(pos2(c.x + room - half, y), Align2::CENTER_CENTER, sh.charge.text(), display(large), Color32::WHITE.gamma_multiply(charge));
        }
    }
    if f.ground {
        parts::vehicle(d)(p, c, inner * 1.3, Vec2::UP, th.text, plate(th), Stroke::new(1.0, plate(th)));
    } else {
        let at = Rect::from_center_size(c, Vec2::splat(inner * 1.4));
        let paint = Paint { dark: plate(th).to_opaque().lerp_to_gamma(th.text, 0.15), light: Color32::WHITE, line: plate(th).to_opaque() };
        // the wings may reach over the ring (picked by the user), up to the numbers
        let room = Rect::from_center_size(c, vec2(if tight { 1.7 * inner } else { 2.0 * (inner + width) }, 1.72 * inner));
        // without shields (NAV) it has all the space between the tapes, and so have the streaks of a jump
        let all = Rect::from_x_y_ranges(inner_l..=inner_r, top..=bottom);
        let room = room.lerp_towards(&all.shrink2(vec2(4.0, px(12.0))), grown);
        let reach = if free { parts::Reach::Rect(all) } else { parts::Reach::Ring(inner) };
        parts::craft(p, room, d, paint, parts::TILTED, Some((th.primary, reach)), || icon(p, icons::ship(d.industrial()), at.size(), at, th.text));
    }
    // words that matter more than any number
    if let Some((word, col)) = if f.stall { Some((tr("STALL"), th.alert)) } else { f.landed.then(|| (tr("Landed"), th.accent)) } {
        let g = p.layout_no_wrap(word.to_owned(), display(px(16.0)), Theme::over(col));
        let plate = Rect::from_center_size(c + vec2(0.0, inner * 0.62), g.size() + vec2(24.0, 8.0));
        p.rect_filled(plate, 5.0, col);
        p.galley(plate.center() - g.size() / 2.0, g, col);
    }

    // tanks along the lower edge
    let w = tank_w;
    let mut at = r.left() + m;
    let tanks: Vec<_> = d.fuel().into_iter().filter(|t| t.name != "Boost").collect();
    // level and time left together; without the room for both in every tank, the time alone
    let wide = |t: &str| p.layout_no_wrap(t.to_owned(), display(px(13.5)), SCALE).size().x;
    let both = tanks.iter().all(|t| wide(&t.text()) <= w * 0.6);
    for tank in &tanks {
        let name = tr(if tank.name == "H2" { "Hydrogen" } else { "Quantum" });
        let y = r.bottom() - px(14.0);
        let value = Some(tank.text()).filter(|_| both).or(tank.left.clone()).unwrap_or_else(|| percent(tank.level));
        let mut vw = wide(&value);
        if tank.held {
            let mark = px(4.8);
            remembered(p, pos2(at + w - vw - 5.0 - mark, y - 4.0 - px(8.0)), mark, Color32::WHITE);
            vw += 5.0 + 2.6 * mark;
        }
        // no room for the word beside the sign: the short name keeps readable type
        let name = if fitted(p, name, px(13.0), w - vw - 6.0, font) < MIN_TEXT { tank.name } else { name };
        text_in(p, pos2(at, y - 4.0), Align2::LEFT_BOTTOM, name, px(13.0), w - vw - 6.0, font, SCALE);
        p.text(pos2(at + w, y - 4.0), Align2::RIGHT_BOTTOM, value, display(px(13.5)), Color32::WHITE);
        let bar = Rect::from_min_size(pos2(at, y), vec2(w, 5.0));
        p.rect_filled(bar, 2.5, smoke(th, 0.6));
        p.rect_filled(Rect::from_min_size(bar.min, vec2(w * tank.level.clamp(0.0, 1.0), 5.0)), 2.5, lit(tank.level, th));
        at = r.right() - m - w;
    }
}

/// The heading in a box, above a scale that moves with it.
fn heading(p: &Painter, r: Rect, heading: f32, k: f32, th: &Theme) {
    let scale = r.with_min_y(r.bottom() - 28.0 * k);
    let q = p.with_clip_rect(scale.intersect(p.clip_rect()));
    // 80 degrees of it show
    let step = scale.width() / 80.0;
    for n in -9..=9 {
        let deg = ((heading / 5.0).round() as i32 + n) * 5;
        let x = scale.center().x + (deg as f32 - heading) * step;
        q.line_segment([pos2(x, scale.top()), pos2(x, scale.top() + if deg % 10 == 0 { 9.0 } else { 5.0 } * k)], Stroke::new(1.5, SCALE));
        // no name that is cut off
        if deg % 30 == 0 && (x - scale.center().x).abs() < scale.width() / 2.0 - 10.0 * k {
            let name = if deg.rem_euclid(90) == 0 { heading_name(deg).to_owned() } else { format!("{:02}", deg.rem_euclid(360) / 10) };
            q.text(pos2(x, scale.bottom()), Align2::CENTER_BOTTOM, name, display(14.0 * k), Color32::WHITE);
        }
    }
    let plate = Rect::from_center_size(pos2(r.center().x, r.top() + 16.0 * k), vec2(80.0, 32.0) * k);
    p.rect(plate, 5.0, self::plate(th), Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
    p.text(plate.center(), Align2::CENTER_CENTER, crate::pages::bearing(heading), display(23.0 * k), Color32::WHITE);
}

/// Moving scale with the reading in a pointer box in the middle. Without a value only the box.
#[allow(clippy::too_many_arguments)]
fn tape(p: &Painter, r: Rect, v: Option<f32>, text: &str, minor: f32, major: f32, left: bool, s: f32, th: &Theme) {
    p.rect_filled(r, 6.0, smoke(th, 0.5));
    let cy = r.center().y;
    let half = 24.0 * s.max(0.75);
    // a value beyond any scale has no ticks: the game's mark for "none" is f32::MAX (seen for RADAR), and the
    // loop below would count up to it without an end
    if let Some(v) = v.filter(|v| v.abs() < 1e9) {
        // five steps are about 60 points
        let px = 12.0 * s.max(0.8) / minor;
        let mut n = ((v - r.height() / 2.0 / px) / minor).ceil() as i64;
        while (n as f32) * minor <= v + r.height() / 2.0 / px {
            let at = n as f32 * minor;
            let y = cy - (at - v) * px;
            n += 1;
            if at < 0.0 && left || y < r.top() + 8.0 || y > r.bottom() - 8.0 {
                continue;
            }
            let big = (at / major).fract().abs() < 0.01;
            let (x, dir) = if left { (r.right(), -1.0) } else { (r.left(), 1.0) };
            p.line_segment([pos2(x, y), pos2(x + dir * if big { 13.0 } else { 7.0 } * s, y)], Stroke::new(1.5, SCALE));
            if big && (y - cy).abs() > half + 9.0 {
                let (align, x) = if left { (Align2::RIGHT_CENTER, x - 18.0 * s) } else { (Align2::LEFT_CENTER, x + 18.0 * s) };
                text_in(p, pos2(x, y), align, &format!("{at:.0}"), 13.5 * s.clamp(0.8, 1.4), r.width() - 24.0 * s, font, SCALE);
            }
        }
    }
    // the box with its nose towards the ship
    let tip = 9.0 * s;
    let (x0, x1, nose) = if left { (r.left() - 4.0, r.right() - 6.0, r.right() + 5.0) } else { (r.right() + 4.0, r.left() + 6.0, r.left() - 5.0) };
    let pts = vec![
        pos2(x0, cy - half), pos2(x1, cy - half), pos2(x1, cy - tip), pos2(nose, cy), pos2(x1, cy + tip), pos2(x1, cy + half), pos2(x0, cy + half),
    ];
    p.rect_filled(Rect::from_two_pos(pos2(x0, cy - half), pos2(x1, cy + half)), 0.0, plate(th));
    p.add(Shape::convex_polygon(vec![pos2(x1, cy - tip), pos2(nose, cy), pos2(x1, cy + tip)], plate(th), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.5, Color32::WHITE)));
    text_in(p, pos2((x0 + x1) / 2.0, cy), Align2::CENTER_CENTER, text, 27.0 * s.clamp(0.72, 1.5), (x1 - x0).abs() - 10.0, display, Color32::WHITE);
}

/// The ship or the rover from above, `k` points per unit of the ship's grid.
/// `quiet`: something is written over it. True for a model, not an outline.
fn craft(p: &Painter, c: Pos2, k: f32, d: &Data, fill: Color32, quiet: bool, th: &Theme) -> bool {
    let edge = Stroke::new(1.5, th.primary);
    if d.ground() {
        parts::vehicle(d)(p, c, parts::SHIP_LEN * k, Vec2::UP, fill, th.bg, edge);
        return false;
    }
    let light = if quiet { th.bg.lerp_to_gamma(th.primary, 0.55) } else { th.primary.lerp_to_gamma(Color32::WHITE, 0.45) };
    let paint = Paint { dark: th.bg.lerp_to_gamma(th.primary, 0.16), light, line: th.bg };
    let room = Rect::from_center_size(c, Vec2::splat(parts::SHIP_LEN * k));
    parts::craft(p, room, d, paint, parts::TILTED, None, || {
        let at = ship_rect(c, k).round_ui();
        icon(p, icons::ship(d.industrial()), at.size(), at, fill);
        p.add(Shape::closed_line(ship(c, k, d.industrial()), edge));
    })
    .is_some()
}

/// The vehicle with its power groups: energy runs from the reactor to whatever is switched on.
fn synoptic(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    p.rect_filled(r, 10.0, th.bg.lerp_to_gamma(th.primary, 0.05));
    let s = (r.width() / 624.0).min(r.height() / 528.0);
    let px = |v: f32| (v * s.max(0.8)).min(v * 1.4);
    let pw = d.power();
    // with the keys below instead of around it (narrow page) the ship may use the whole width
    let around = r.width() >= 480.0;
    // a narrow picture keeps the lines above and below the ship clear
    let c = if around { pos2(r.center().x, r.top() + r.height() * 0.47) } else { pos2(r.center().x, r.center().y + 8.0) };
    let k = if around { 5.0 * s } else { ((r.height() - 92.0) / 57.0).min(r.width() / 70.0) };
    let rad = 28.5 * k;
    // no shields in NAV, here as on the pilot's page; the ship keeps its size (the user's wish)
    let fade = 1.0 - parts::around(p, d.shields().as_ref()).join;
    p.circle_stroke(c, rad, Stroke::new(2.0, th.panel.lerp_to_gamma(th.primary, 0.15).gamma_multiply(fade)));
    if let Some(sh) = d.shields().filter(|_| fade > 0.0) {
        let up = pw.as_ref().is_none_or(|w| w.groups[3]);
        for (v, (a0, a1)) in sh.faces.iter().zip(faces(sh.faces.len())) {
            let col = if up { lit(*v, th) } else { th.panel.lerp_to_gamma(th.primary, 0.3) };
            let (mid, half) = ((a0 + a1) / 2.0, (a1 - a0) / 2.0 * v.clamp(0.04, 1.0));
            arc(p, c, rad, mid - half, mid + half, Stroke::new(6.0 * s.max(0.8), col.gamma_multiply(fade)));
        }
    }
    craft(p, c, k, d, th.bg.lerp_to_gamma(th.primary, 0.26), false, th);

    if let (true, Some(w)) = (around, &pw) {
        let [reactor, gun, shield, engine] =
            nodes(r.width()).map(|(_, [x, y, w, h])| Rect::from_min_size(r.min + r.size() * vec2(x, y), r.size() * vec2(w, h)));
        // every line starts under the reactor's key and runs outwards, to the sides between two shield faces
        let side = |to: Pos2| {
            let x = c.x + 100.0 * s * (to.x - c.x).signum();
            vec![c, pos2(x, c.y), pos2(x, to.y), to]
        };
        let runs = [(w.groups[2], side(gun.right_center())), (w.groups[3], side(shield.left_center())), (w.groups[1], vec![c, engine.center_top()])];
        for (on, path) in runs {
            if on && w.groups[0] {
                p.add(Shape::line(path.clone(), Stroke::new(3.0, th.accent.gamma_multiply(0.22))));
                p.extend(Shape::dashed_line_with_offset(&path, Stroke::new(3.0, th.accent), &[10.0], &[6.0], (d.now * 14.0 % 16.0) as f32 - 16.0));
            } else {
                p.add(Shape::line(path, Stroke::new(3.0, th.bg.lerp_to_gamma(th.primary, 0.3))));
            }
        }
        let col = if w.groups[0] { th.accent } else { th.bg.lerp_to_gamma(th.primary, 0.5) };
        p.rect(reactor.expand(5.0), 12.0, th.bg, Stroke::new(2.5, col), StrokeKind::Inside);
    }

    let m = 18.0 * s.max(0.7);
    let hull = d.shields().and_then(|s| s.hull);
    if let Some((name, maker)) = d.vehicle() {
        let w = r.width() * if hull.is_some() { 0.68 } else { 0.94 };
        text_in(p, r.min + vec2(m, 12.0 * s.max(0.7)), Align2::LEFT_TOP, &name, px(25.0), w - m, display, th.text);
        text_in(p, r.min + vec2(m, 12.0 * s.max(0.7) + px(33.0)), Align2::LEFT_TOP, &maker, px(14.0), w - m, font, th.ink);
    }
    if let Some(h) = hull {
        let at = r.right_top() + vec2(-m, 12.0 * s.max(0.7));
        p.text(at, Align2::RIGHT_TOP, percent(h), display(px(25.0)), if level_tone(h) == Tone::Normal { th.text } else { th.tone(level_tone(h)) });
        p.text(at + vec2(0.0, px(33.0)), Align2::RIGHT_TOP, tr("Hull"), font(px(14.0)), th.ink);
    }
    if let Some(w) = &pw {
        // what the game only reports, no switch
        let size = px(14.0);
        let names: Vec<_> = w.lamps.iter().map(|(n, on)| (p.layout_no_wrap(tr(parts::system(n)).to_owned(), font(size), if *on { th.text } else { Theme::over(th.off) }), *on)).collect();
        let total: f32 = names.iter().map(|(g, _)| g.size().x + 46.0).sum::<f32>() - 28.0;
        let mut x = r.center().x - total / 2.0;
        let y = r.bottom() - 18.0 * s.max(0.8);
        for (g, on) in names {
            let w = g.size().x;
            if !on {
                p.rect_filled(Rect::from_min_max(pos2(x - 6.0, y - size * 0.85), pos2(x + w + 26.0, y + size * 0.85)), 6.0, th.off);
            }
            p.circle(pos2(x + 6.0, y), 5.5, if on { th.accent } else { th.off }, Stroke::new(1.5, if on { th.accent } else { Theme::over(th.off) }));
            p.galley(pos2(x + 18.0, y - g.size().y / 2.0), g, th.text);
            x += w + 46.0;
        }
    }
}

/// The selected group with its guns, and the countermeasures left.
fn armament(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(w) = d.weapons() else { return };
    p.rect_filled(r, 10.0, th.bg.lerp_to_gamma(th.primary, 0.05));
    let s = (r.width() / 624.0).min(r.height() / 320.0).clamp(0.6, 1.6);
    let inner = r.shrink(18.0 * s.min(1.0));
    let split = inner.left() + inner.width() * 0.36;
    let left = Rect::from_min_max(inner.min, pos2(split - 14.0, inner.bottom()));
    // the ship with the group's number in it
    let k = (left.width() / 46.0).min((left.height() - 70.0 * s) / 48.0).max(0.5);
    let c = pos2(left.center().x, left.top() + 24.0 * k);
    if craft(p, c, k, d, th.panel.lerp_to_gamma(th.primary, 0.12), true, th) || d.ground() {
        // its lines would run through the number
        p.circle(c + vec2(0.0, 2.0 * k), 9.0 * k, th.panel, Stroke::new(1.5, th.primary));
    }
    p.text(c + vec2(0.0, 2.0 * k), Align2::CENTER_CENTER, w.group.to_string(), display((15.0 * k).clamp(18.0, 64.0)), th.text);
    let y = left.bottom() - 40.0 * s;
    text_in(p, pos2(left.center().x, y), Align2::CENTER_BOTTOM, &format!("{} {}", tr("Group"), w.group), 13.0 * s.max(0.9), left.width(), font, th.ink);
    text_in(p, pos2(left.center().x, y + 2.0), Align2::CENTER_TOP, &w.preset, 19.0 * s.max(0.8), left.width(), display, th.text);

    let right = Rect::from_min_max(pos2(split, inner.top()), inner.max);
    let foot = 58.0 * s.max(0.85);
    let list = Rect::from_min_max(right.min, pos2(right.right(), right.bottom() - foot - 8.0));
    let row = (list.height() / w.guns.len().max(1) as f32).min(62.0 * s.max(0.9));
    for (k, gun) in w.guns.iter().take((list.height() / row.max(20.0)).floor().max(1.0) as usize).enumerate() {
        let line = Rect::from_min_size(list.min + vec2(0.0, k as f32 * row), vec2(list.width(), row - 4.0));
        if gun.selected {
            p.rect_filled(line, 6.0, th.panel.lerp_to_gamma(th.primary, 0.06));
        }
        let (word, col) = if !gun.powered { ("Off", th.ink) } else if gun.ready { ("Ready", th.accent) } else { ("Loading", th.warn) };
        p.circle(pos2(line.left() + 15.0, line.center().y), 5.0, if gun.powered { col } else { Color32::TRANSPARENT }, Stroke::new(1.5, col));
        let size = (row * 0.4).clamp(11.0, 17.0);
        let g = p.layout_no_wrap(tr(word).to_owned(), font(size * 0.9), col);
        let room = line.width() - g.size().x - 48.0;
        p.galley(pos2(line.right() - 10.0 - g.size().x, line.center().y - g.size().y / 2.0), g, col);
        let ink = if gun.selected { th.text } else { th.ink };
        text_in(p, pos2(line.left() + 30.0, line.center().y), Align2::LEFT_CENTER, &gun.name, size, room, if gun.selected { display } else { font }, ink);
    }
    let cell = (right.width() + 8.0) / w.counters.len().max(1) as f32;
    for (k, (name, left)) in w.counters.iter().enumerate() {
        let c = Rect::from_min_size(pos2(right.left() + k as f32 * cell, right.bottom() - foot), vec2(cell - 8.0, foot));
        p.rect_filled(c, 8.0, th.panel);
        let col = if *left == 0 { th.alert } else if *left < 5 { th.warn } else { th.text };
        text_in(p, pos2(c.left() + 14.0, c.center().y), Align2::LEFT_CENTER, tr(name), 14.0 * s.max(0.9), c.width() * 0.5, font, th.ink);
        text_in(p, pos2(c.right() - 14.0, c.center().y), Align2::RIGHT_CENTER, &left.to_string(), 26.0 * s.max(0.8), c.width() * 0.4, display, col);
    }
}

/// The pulse as a running curve over four arcs for the body's reserves.
fn body(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    p.rect_filled(r, 10.0, th.bg.lerp_to_gamma(th.primary, 0.05));
    let s = (r.width() / 624.0).min(r.height() / 300.0).clamp(0.6, 1.6);
    let inner = r.shrink(16.0 * s.min(1.2));
    let split = inner.top() + inner.height() * 0.42;
    if let Some(pulse) = d.pulse() {
        let col = if pulse.high { th.alert } else { th.accent };
        let size = 40.0 * s;
        let text_w = 92.0 * s + 14.0;
        let mid = (inner.top() + split) / 2.0;
        p.text(pos2(inner.left(), mid - 6.0 * s), Align2::LEFT_CENTER, format!("{:.0}", pulse.bpm), display(size), if pulse.high { th.alert } else { th.text });
        p.text(pos2(inner.left() + 2.0, mid + size * 0.5), Align2::LEFT_CENTER, tr("Pulse, bpm"), font(13.0 * s.max(0.85)), th.ink);
        let area = Rect::from_min_max(pos2(inner.left() + text_w, inner.top()), pos2(inner.right(), split - 6.0));
        let secs = area.width() as f64 / 95.0;
        let n = (area.width() / 3.0) as usize;
        let at = |i: usize| {
            let back = (n - i) as f64 / n as f64 * secs * pulse.rate;
            let v = heartbeat((pulse.phase - back).rem_euclid(1.0) as f32);
            pos2(area.left() + i as f32 / n as f32 * area.width(), area.bottom() - area.height() * (0.22 + 0.62 * v))
        };
        let pts: Vec<Pos2> = (0..=n).map(at).collect();
        let mut glow = Mesh::default();
        for (i, pt) in pts.iter().enumerate() {
            glow.colored_vertex(*pt, col.gamma_multiply(0.3 * i as f32 / n as f32));
            glow.colored_vertex(pos2(pt.x, area.bottom()), Color32::TRANSPARENT);
            if i > 0 {
                let k = 2 * i as u32;
                glow.add_triangle(k - 2, k - 1, k);
                glow.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(glow));
        let last = pts[n];
        parts::trace(p, pts, 2.5, col);
        p.circle_filled(last, 4.0, th.text);
        crate::paint::scrolling(p);
    }
    let vitals = d.vitals();
    let cell = inner.width() / vitals.len().max(1) as f32;
    let rad = ((inner.bottom() - split) * 0.44).min(cell * 0.42);
    for (k, v) in vitals.iter().enumerate() {
        let c = pos2(inner.left() + (k as f32 + 0.5) * cell, split + (inner.bottom() - split) * 0.5);
        let w = (rad * 0.18).max(5.0);
        arc(p, c, rad - w / 2.0, 130.0, 410.0, Stroke::new(w, th.panel.lerp_to_gamma(th.primary, 0.14)));
        if v.level > 0.01 {
            arc(p, c, rad - w / 2.0, 130.0, 130.0 + 280.0 * v.level, Stroke::new(w, lit(v.level, th)));
        }
        p.text(c, Align2::CENTER_CENTER, format!("{:.0}", v.level * 100.0), display((rad * 0.62).min(34.0)), th.text);
        text_in(p, pos2(c.x, c.y + rad * 0.86), Align2::CENTER_CENTER, tr(v.name), (rad * 0.27).clamp(11.0, 15.0), rad * 1.7, font, th.ink);
    }
}

/// What happened, newest on top, along a line.
fn timeline(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    p.rect_filled(r, 10.0, th.bg.lerp_to_gamma(th.primary, 0.05));
    let inner = r.shrink2(vec2(16.0, 12.0));
    let row = 34.0;
    let log = d.log((inner.height() / row) as usize);
    if log.is_empty() {
        p.text(inner.center(), Align2::CENTER_CENTER, tr("Nothing happened yet"), font(16.0), th.ink);
        return;
    }
    let x = inner.left() + 84.0;
    let y = |k: usize| inner.top() + row * (k as f32 + 0.5);
    p.line_segment([pos2(x, y(0)), pos2(x, y(log.len() - 1))], Stroke::new(2.0, th.panel.lerp_to_gamma(th.primary, 0.2)));
    for (k, e) in log.iter().enumerate() {
        text_in(p, pos2(x - 16.0, y(k)), Align2::RIGHT_CENTER, &e.ago, 13.5, 66.0, font, th.ink);
        let col = if e.notice { th.accent } else { th.primary };
        p.circle(pos2(x, y(k)), if k == 0 { 6.0 } else { 5.0 }, if e.notice || k == 0 { col } else { th.bg }, Stroke::new(2.0, col));
        let (w, face) = (inner.right() - x - 18.0, if e.notice { display } else { font });
        text_in(p, pos2(x + 18.0, y(k)), Align2::LEFT_CENTER, &cut(p, &e.text, 15.5, w, face), 15.5, w, face, if e.notice { th.accent } else { th.text });
    }
}

/// The tracked contract: what to do, for whom, and a ring of its objectives around the time left.
fn contract(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(c) = d.contract() else { return };
    p.rect_filled(r, 10.0, th.bg.lerp_to_gamma(th.primary, 0.05));
    let s = (r.width() / 624.0).clamp(0.62, 1.4);
    let inner = r.shrink(24.0 * s);
    let wide = r.width() > r.height() * 1.25;
    let (texts, rad) = if wide {
        (inner.width() * 0.56, (inner.height() * 0.5).min(inner.width() * 0.19))
    } else {
        (inner.width(), (inner.height() * 0.27).min(inner.width() * 0.36))
    };
    let size = 14.0 * s.max(0.85);
    let title = words(p, &c.title, 28.0 * s, vec2(texts, inner.height() * 0.24), display, th.text);
    let mut y = inner.top() + title.size().y + 6.0;
    p.galley(inner.min, title, th.text);
    text_in(p, pos2(inner.left(), y), Align2::LEFT_TOP, &c.giver, size, texts, font, th.ink);
    y += size * 2.6;
    let ring = if wide { pos2(inner.right() - rad, inner.center().y) } else { pos2(inner.center().x, inner.bottom() - rad) };
    let room = if wide { inner.bottom() } else { ring.y - rad - 12.0 } - y - size * 1.6;
    if !c.objective.is_empty() {
        p.text(pos2(inner.left(), y), Align2::LEFT_TOP, tr("Objective"), font(size), th.ink);
        let g = words(p, &c.objective, 20.0 * s.max(0.85), vec2(texts, room.max(24.0)), font, th.text);
        p.galley(pos2(inner.left(), y + size * 1.6), g, th.text);
    }

    let w = rad * 0.11;
    let total = c.total.clamp(1, 24);
    let step = 360.0 / total as f32;
    let gap = if total > 1 { 5.0 } else { 0.0 };
    for k in 0..total {
        let on = c.total > 0 && k * c.total < c.done * total;
        let from = -90.0 + k as f32 * step + gap / 2.0;
        arc(p, ring, rad - w / 2.0, from, from + step - gap, Stroke::new(w, if on { th.accent } else { th.panel.lerp_to_gamma(th.primary, 0.16) }));
    }
    if let Some((left, tone)) = c.time_left() {
        let col = if tone == Tone::Accent { th.text } else { th.tone(tone) };
        p.text(ring - vec2(0.0, rad * 0.4), Align2::CENTER_CENTER, tr("Time left"), font(size), th.ink);
        text_in(p, ring, Align2::CENTER_CENTER, &left, rad * 0.46, rad * 1.4, display, col);
    }
    if c.total > 0 {
        let text = format!("{}/{}", c.done, c.total);
        let at = ring + vec2(0.0, if c.left_s.is_some() { rad * 0.42 } else { 0.0 });
        p.text(at, Align2::CENTER_CENTER, text, display((rad * 0.2).max(13.0)), th.ink);
    }
}

/// The tracked contract in short, on the page of the player on foot.
fn mission_card(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let r = t.rect;
    let Some(c) = d.contract() else { return };
    p.rect_filled(r, 8.0, th.bg.lerp_to_gamma(th.primary, 0.05 + t.felt()));
    let r = r.shrink2(vec2(14.0, 10.0));
    let right = (r.width() * 0.3).min(130.0);
    let w = r.width() - right - 12.0;
    let k = (r.height() / 56.0).clamp(0.85, 1.3);
    text_in(p, r.left_top(), Align2::LEFT_TOP, &c.title, 16.0 * k, w, display, th.text);
    let g = lines(p, &c.objective, 13.0 * k, th.ink, w, ((r.height() - 22.0 * k) / (17.0 * k)) as usize);
    p.galley(r.left_top() + vec2(0.0, 22.0 * k), g, th.text);
    if let Some((left, tone)) = c.time_left() {
        text_in(p, r.right_top(), Align2::RIGHT_TOP, &left, 24.0 * k, right, display, if tone == Tone::Accent { th.accent } else { th.tone(tone) });
    }
    if c.total > 0 {
        p.text(r.right_bottom(), Align2::RIGHT_BOTTOM, format!("{}/{}", c.done, c.total), font(14.0 * k), th.ink);
    }
}
