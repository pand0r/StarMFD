//! Switch panel: painted sheet metal with real-looking controls. Everything that can be pressed
//! is a thing: a key cap, a toggle switch, a rocker, a lever, a guarded button.

use eframe::egui::{lerp, Align2, Color32, Context, Id, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, emath::GuiRounding as _, pos2, vec2};

use super::classic;
use super::layout::{arrange, group, hero, keys, Block, Grid, Hero};
use super::parts::{self, based, button_text, faces, gradient, hold_fill, stacked, stripes, tapered, words, words_mid, Ink};
use super::{Alarm, Face, Fonts, Page, Plan, Skin, Standby, Tab};
use crate::i18n::tr;
use crate::icons;
use crate::pages::{self, PageId, Widget};
use crate::paint::{self, arc, cut, display, ease, fitted, font, heading_name, icon, matrix, outline, remembered, star, text_in, MIN_TEXT};
use crate::model::Paint;
use crate::readings::{heartbeat, level_tone, split_distance, Data, Lamp};
use crate::theme::{legible, luminance, rgb, Corner, GaugeStyle, Theme, Tone};
use crate::tiles::{Look, TileView};

pub struct Console;

const GRID: Grid = Grid { gap: 12.0, block: 14.0, min_w: 84.0, title: 26.0, pad: 14.0 };

/// Faceplate and light of every maker: the paint of its ships' interiors rather than its HUD colours.
const PAINT: &[(&str, u32, u32)] = &[
    ("Aegis", 0x4B585E, 0x63F6FF),
    ("Anvil", 0x465240, 0x6CFFD9),
    ("Drake", 0xC67A2B, 0xFFC46B),
    ("RSI", 0xC6CACD, 0xFFA84D),
    ("Origin", 0xDADEE4, 0xA9CBFF),
    ("MISC", 0xA8965F, 0x3DEBDD),
    ("Crusader", 0x1F3D63, 0x4DEAFB),
    ("Consolidated Outland", 0x3A4061, 0xDBF73D),
    ("Argo", 0xD56A24, 0xD3F2D5),
    ("Vanduul", 0x3D1D55, 0xFF8595),
    ("Esperia", 0x2B2D34, 0xFF7F8E),
    ("Aopoa", 0x2C5347, 0xBBE24A),
    ("Banu", 0x5C2217, 0xEEF73D),
    ("Gatac", 0x3D3166, 0x8AE6FA),
    ("Kruger", 0x55625A, 0x62F0BC),
    ("Tumbril", 0x5B573A, 0x67D3F5),
    ("Greycat", 0xCBB03C, 0xFCF19E),
    ("Mirai", 0x25417B, 0x4DF1FA),
];
const PAINT_NEUTRAL: (u32, u32) = (0x3B474C, 0x86E6F4);

const YELLOW: Color32 = rgb(0xFEE752);
/// Lettering on key caps, and dark parts of the hardware.
const LETTER: Color32 = rgb(0xD0DADD);
const FAINT: Color32 = rgb(0x9FADB2);
const RIM: Color32 = rgb(0x15191B);
const DARK: Color32 = rgb(0x0B0E0F);
const AMBER: Color32 = rgb(0xFFC22E);

impl Skin for Console {
    fn id(&self) -> &'static str {
        "console"
    }

    fn name(&self) -> &'static str {
        "Switch panel"
    }

    fn fonts(&self) -> Fonts {
        let park = include_bytes!("../../assets/fonts/NationalPark.ttf");
        Fonts {
            body: Face { name: "park", bytes: park, weight: Some(600.0) },
            display: Face { name: "park-bold", bytes: park, weight: Some(800.0) },
            matrix: Some(Face { name: "doto", bytes: include_bytes!("../../assets/fonts/Doto.ttf"), weight: Some(900.0) }),
        }
    }

    fn type_size(&self) -> f32 {
        14.0
    }

    fn dress(&self, maker: Theme) -> Theme {
        let (face, light) = PAINT.iter().find(|p| p.0 == maker.name).map_or(PAINT_NEUTRAL, |p| (p.1, p.2));
        let face = rgb(face);
        let (hi, lo) = shades(face);
        let away = if luminance(face) > 0.18 { rgb(0x0E0A05) } else { Color32::WHITE };
        // engraved lettering, dark on light paint and light on dark
        let text = if luminance(face) > 0.18 { rgb(0x0D0904) } else { rgb(0xEEF5F7) };
        let grounds = [face, hi, lo];
        Theme {
            bg: face,
            panel: face.lerp_to_gamma(lo, 0.5),
            primary: face.lerp_to_gamma(text, 0.6),
            accent: rgb(light),
            text,
            ink: legible(text.lerp_to_gamma(face, 0.2), away, &grounds, 4.6),
            warn: legible(YELLOW, away, &grounds, 4.6),
            alert: legible(rgb(0xFF6A5A), away, &grounds, 4.6),
            corner: Corner::Round(7.0),
            stroke: 1.0,
            gap: 7.0,
            gauge: GaugeStyle::Bar,
            uppercase: false,
            caps: false,
            ..maker
        }
    }

    fn margin(&self) -> f32 {
        13.0
    }

    fn layout(&self, mut page: Page, _th: &Theme) -> Plan {
        // the lowest row's shadows
        page.room.y -= 4.0;
        let w = page.room.x;
        let low = w < 470.0;
        let lamps = || keys(1, if low { 60.0 } else { 32.0 }, if low { 64.0 } else { 36.0 }, parts::LAMP_ROW);
        let blocks = match page.id {
            PageId::Pilot => {
                // a short panel has no line to spare for the quantum display: it joins the keys
                let short = !low && page.room.y < 720.0;
                let small = if short {
                    keys(5, 60.0, 76.0, &[
                        ("Quantum", 2), ("Starmap", 1), ("mobiGlas", 1), ("ATC", 1), ("Docking", 1), ("Ping", 1), ("Hail", 1), ("Transformation", 1),
                        ("Flight Ready", 2),
                    ])
                } else {
                    keys(if low { 2 } else { 4 }, 62.0, 88.0, &[
                        ("Ping", 1), ("Hail", 1), ("ATC", 1), ("Docking", 1), ("Starmap", 1), ("mobiGlas", 1), ("Transformation", 1), ("Flight Ready", 2),
                    ])
                };
                let dials = if short { (w * 0.5).min(page.room.y * 0.46).max(250.0) } else { (w * 0.54).clamp(210.0, 440.0) };
                let mut v = vec![hero(&["Shields", "Flight", "Heading", "Fuel", "G"], if low { (w * 0.77 + 50.0).clamp(330.0, 395.0) } else { dials }), lamps()];
                if !short {
                    v.push(keys(1, 62.0, 78.0, &[("Quantum", 1)]));
                }
                if low {
                    v.push(keys(2, 92.0, 110.0, &[("Landing gear", 1), ("Master", 1), ("Lights", 1), ("VTOL", 1)]));
                    v.push(small);
                } else {
                    v.push(Block::Side {
                        min_w: 0.0,
                        parts: vec![
                            (1.0, vec![keys(1, 180.0, 300.0, &[("Landing gear", 1)])]),
                            (4.4, vec![keys(4, 88.0, 108.0, &[("Master", 2), ("Lights", 1), ("VTOL", 1)]), small]),
                        ],
                    });
                }
                v
            }
            PageId::Drive => vec![
                hero(&["Drive", "Hull", "Heading", "Fuel"], (w * 0.62).clamp(260.0, 480.0)),
                keys(3, 100.0, 170.0, &[("Power", 1), ("Lights", 1), ("Doors", 1)]),
            ],
            PageId::Ship => vec![
                Block::Hero(Hero { shows: &["Vehicle"], h: 122.0, grow: 0.0, on: vec![] }),
                group("Power", 4, if low { 122.0 } else { 146.0 }, 210.0, &[("Power plant", 1), ("Engines", 1), ("Weapons", 1), ("Shields", 1)]),
                keys(4, 92.0, 118.0, &[("Doors", 1), ("Door lock", 1), ("Lights", 1), ("Night vision", 1)]),
                keys(3, 62.0, 90.0, &[("Toggle ports", 1), ("Scan mode", 1), ("Mining mode", 1), ("Salvage mode", 1)]),
            ],
            PageId::Weapons => vec![
                hero(&["Weapons"], (w * 0.5).clamp(230.0, 400.0)),
                keys(4, 92.0, 118.0, &[("Gimbals", 1), ("Staggered", 1), ("Precision lines", 1), ("Fade PIP", 1), ("Large UI", 1), ("PIP", 1)]),
                keys(2, 62.0, 88.0, &[("Guns mode", 1), ("Mode", 1)]),
            ],
            PageId::Ifcs => {
                let mut top = parts::ifcs(6, 92.0, 124.0);
                let rest = top.split_off(2);
                let mut rest = rest.into_iter();
                let sides = vec![(1.0, rest.next().into_iter().collect()), (1.0, rest.next().into_iter().collect())];
                top.push(Block::Side { min_w: 470.0, parts: sides });
                top
            }
            PageId::SelfPage => vec![
                hero(&["Vitals", "Pulse"], (w * 0.36).clamp(200.0, 340.0)),
                keys(5, 50.0, 62.0, &[
                    ("Body", 1), ("Outside", 1), ("Breathable", 1), ("Pressure", 1), ("Gravity", 1), ("Radiation", 1), ("CrimeStat", 1), ("aUEC", 1),
                    ("Intoxication", 1), ("Location", 2),
                ]),
                keys(1, 66.0, 82.0, &[("Contract", 1)]),
                keys(5, 62.0, 86.0, &[("mobiGlas", 1), ("Starmap", 1), ("Flashlight", 1), ("Helmet", 1), ("Wipe visor", 1)]),
            ],
            PageId::Social => {
                let favs: Vec<_> = page.tiles[..page.favs].iter().map(|t| (t.label, 1)).collect();
                vec![keys(3, 88.0, 130.0, &favs)]
            }
            PageId::Mining => vec![
                keys(2, 120.0, 260.0, &[("Laser type", 1), ("Mode", 1)]),
                group("Modules", 4, 80.0, 130.0, &[("Module 1", 1), ("Module 2", 1), ("Module 3", 1), ("Perm. module", 1)]),
                keys(1, 84.0, 104.0, &[("Jettison volatile cargo", 1)]),
            ],
            PageId::Salvage => parts::salvage(3, 58.0, 92.0),
            PageId::Log => vec![
                keys(4, 60.0, 76.0, &[("In game", 1), ("In vehicle", 1), ("Deaths", 1), ("Earned", 1)]),
                hero(&["Log"], 240.0),
            ],
            PageId::Mission => vec![hero(&["Contract", "Objective", "Client", "Time left", "Objectives"], 340.0)],
            PageId::Debug | PageId::Status | PageId::Blueprints | PageId::Scanning => vec![],
        };
        let rest = match page.id {
            PageId::Social => (if low { 4 } else { 6 }, 72.0, 110.0),
            _ => (4, 96.0, 210.0),
        };
        let grid = if page.id == PageId::Social { Grid { min_w: 72.0, gap: 10.0, ..GRID } } else { GRID };
        let mut plan = arrange(page, blocks, rest, &grid);
        plan.height += 4.0;
        plan
    }

    /// A plate of painted metal, screwed down at its corners.
    fn panel(&self, p: &Painter, r: Rect, _first: bool, th: &Theme) {
        let (hi, lo) = shades(th.bg);
        p.rect_filled(r.expand(2.0).translate(vec2(0.0, 1.5)), 15.0, Color32::BLACK.gamma_multiply(0.45));
        gradient(p, r, 14.0, &[(0.0, hi), (0.25, th.bg), (0.7, th.bg), (1.0, lo)]);
        p.line_segment([r.left_top() + vec2(14.0, 0.75), r.right_top() + vec2(-14.0, 0.75)], Stroke::new(1.5, Color32::WHITE.gamma_multiply(0.35)));
        let r = r.shrink(9.0);
        for (c, a) in [(r.left_top(), 0.5f32), (r.right_top(), 1.9), (r.left_bottom(), 2.7), (r.right_bottom(), 1.1)] {
            p.circle_filled(c + vec2(0.0, 1.0), 5.5, Color32::BLACK.gamma_multiply(0.45));
            p.circle_filled(c, 5.0, rgb(0xA9B4B8));
            let d = Vec2::angled(a) * 4.0;
            p.line_segment([c - d, c + d], Stroke::new(1.4, DARK));
        }
    }

    fn tabs(&self, p: &Painter, tabs: &[Tab], _x: f32, th: &Theme) {
        for t in tabs {
            let top = cap(p, t.rect.shrink2(vec2(1.0, 1.0)), t.on, false);
            text_in(p, top.center(), Align2::CENTER_CENTER, &t.text, 16.0, top.width() - 5.0, font, LETTER.lerp_to_gamma(th.accent, t.on));
        }
    }

    fn button(&self, p: &Painter, r: Rect, strong: bool, hovered: bool, press: f32, th: &Theme) {
        let (hi, lo) = shades(th.bg);
        let r = r.shrink(1.0);
        p.rect_filled(r.expand(1.5), 8.0, Color32::BLACK.gamma_multiply(0.4));
        let (a, b) = if strong { (th.accent.lerp_to_gamma(Color32::WHITE, 0.4), th.accent) } else { (hi, lo.lerp_to_gamma(hi, if hovered { 0.5 } else { 0.0 })) };
        // pushed in, the light falls the other way
        gradient(p, r, 7.0, &[(0.0, a.lerp_to_gamma(b, press)), (1.0, b.lerp_to_gamma(a, press))]);
    }

    fn search(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) {
        let rad = r.width().min(r.height()) / 2.0 - 2.0;
        let ring = dial(p, r.center(), rad);
        parts::scope(p, r.center(), ring, s, th.accent, DARK);
        glare(p, r.center(), rad);
    }

    /// A round scope, and beside or below it a display, three lamps and the buttons.
    fn standby(&self, p: &Painter, r: Rect, s: &Standby, th: &Theme) -> Rect {
        let r = r.shrink2(vec2(10.0, 12.0));
        let wide = r.width() >= 760.0;
        let w = if wide { (r.width() * 0.47).min(560.0) } else { r.width().min(560.0) };
        let hint = words(p, s.hint, 17.0, vec2(w, 70.0), font, th.text);
        let (lcd, row) = (if wide { 150.0 } else { 112.0 }, 32.0);
        let foot = if s.buttons.y > 0.0 { 22.0 + s.buttons.y } else { 0.0 };
        let h = lcd + 24.0 + row + 20.0 + hint.size().y + foot;
        let at = if wide {
            let d = (r.height() - 20.0).min(r.right() - w - 60.0 - r.left()).min(460.0);
            let left = r.center().x - (d + 60.0 + w) / 2.0;
            self.search(p, Rect::from_center_size(pos2(left + d / 2.0, r.center().y), Vec2::splat(d)), s, th);
            pos2(left + d + 60.0, r.center().y - h / 2.0)
        } else {
            let d = (r.height() - h - 24.0).min(r.width() * 0.9).min(400.0);
            let d = if d < 90.0 { 0.0 } else { d + 24.0 };
            let top = (r.center().y - (h + d) / 2.0).max(r.top());
            if d > 0.0 {
                self.search(p, Rect::from_center_size(pos2(r.center().x, top + d / 2.0 - 12.0), Vec2::splat(d - 24.0)), s, th);
            }
            pos2(r.center().x - w / 2.0, top + d)
        };
        let window = glass(p, Rect::from_min_size(at, vec2(w, lcd)).shrink(4.0), 10.0).shrink2(vec2(18.0, 12.0));
        let title = words(p, s.title, if wide { 40.0 } else { 30.0 }, vec2(window.width(), window.height() - 28.0), matrix, th.accent);
        // twice, like `dots`
        for dx in [0.0, 0.6] {
            p.galley(window.min + vec2(dx, 0.0), title.clone(), th.accent);
        }
        let line = [s.channel, s.state].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        dots(p, window.left_bottom(), Align2::LEFT_BOTTOM, &line, 19.0, window.width(), th.accent);
        let y = at.y + lcd + 24.0;
        let each = (w + 8.0) / s.lamps.len() as f32;
        for (k, (name, lit)) in s.lamps.iter().enumerate() {
            let c = Rect::from_min_size(pos2(at.x + k as f32 * each, y), vec2(each - 8.0, row));
            p.rect_filled(c.expand(1.5), 6.0, RIM);
            let (fill, ink) = match lit {
                Some(true) => (th.accent, Theme::over(th.accent)),
                Some(false) => (AMBER, rgb(0x1B1503)),
                None => (rgb(0x1F2527), FAINT),
            };
            gradient(p, c, 5.0, &[(0.0, fill.lerp_to_gamma(Color32::WHITE, 0.15)), (1.0, fill)]);
            text_in(p, c.center(), Align2::CENTER_CENTER, name, 14.0, c.width() - 10.0, display, ink);
        }
        let y = y + row + 20.0;
        let below = y + hint.size().y + 22.0;
        p.galley(pos2(at.x, y), hint, th.text);
        Rect::from_min_size(pos2(at.x, below), s.buttons)
    }

    /// An engraved frame with its title in the upper line.
    fn group(&self, p: &Painter, title: &str, r: Rect, th: &Theme) {
        let g = p.layout_no_wrap(title.to_owned(), display(15.5), th.text);
        let r = Rect::from_min_max(r.min + vec2(1.0, 9.0), r.max - vec2(1.0, 0.0));
        let (a, b) = (r.left() + 16.0, r.left() + 32.0 + g.size().x);
        let far = r.expand(4.0);
        let cuts = [
            Rect::from_min_max(far.min, pos2(a, far.bottom())),
            Rect::from_min_max(pos2(b, far.top()), far.max),
            Rect::from_min_max(pos2(a, r.top() + 6.0), pos2(b, far.bottom())),
        ];
        for cut in cuts {
            p.with_clip_rect(cut.intersect(p.clip_rect())).rect_stroke(r, 11.0, Stroke::new(2.0, th.text.gamma_multiply(0.5)), StrokeKind::Inside);
        }
        p.galley(pos2(a + 8.0, r.top() - g.size().y / 2.0 + 1.0), g, th.text);
    }

    fn hero(&self, p: &Painter, page: PageId, r: Rect, d: &Data, th: &Theme) {
        match page {
            PageId::Ship => nameplate_and_lamps(p, r, d, th),
            PageId::Weapons => armament(p, r, d, th),
            PageId::SelfPage => scope(p, r, d, th),
            PageId::Log => log(p, r, d, th),
            PageId::Mission => contract(p, r, d, th),
            _ => dials(p, r, d, th),
        }
    }

    fn missile(&self, p: &Painter, _window: Rect, band: Rect, a: &Alarm, th: &Theme) {
        p.rect_filled(band, 0.0, th.bg);
        let r = band.shrink(4.0);
        p.rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), 6.0, Color32::BLACK.gamma_multiply(0.4));
        p.rect_filled(r, 5.0, rgb(0x17191A));
        hazard(p, r.shrink(1.5), 16.0);
        let well = r.shrink((r.height() * 0.12).clamp(4.0, 13.0));
        p.rect_filled(well.expand(2.0), 8.0, rgb(0x17191A));
        let (main, side) = parts::alarm_parts(well.shrink(4.0), a, 44.0);
        lens(p, main, [rgb(0xE8452F), rgb(0xD0301D), rgb(0x9E1C10)], parts::beat(a.now));
        parts::call(p, main, a, main.height() * 0.78, Color32::WHITE);
        if let Some(side) = side {
            let w = glass(p, Rect::from_min_max(side.min + vec2(12.0, 4.0), side.max - vec2(4.0, 4.0)), 5.0);
            parts::rounds(p, w.shrink2(vec2(14.0, 2.0)), a, 25.0, AMBER, AMBER, th, matrix);
        }
    }

    fn hit_edge(&self, p: &Painter, window: Rect, _th: &Theme) {
        for r in parts::rim(window, 15.0) {
            p.rect_filled(r, 0.0, rgb(0x17191A));
            hazard(p, r, 13.0);
        }
    }

    fn hit_plate(&self, p: &Painter, r: Rect, word: &str, _th: &Theme) {
        p.rect_filled(r.expand(8.0).translate(vec2(0.0, 1.5)), 13.0, Color32::WHITE.gamma_multiply(0.22));
        p.rect_filled(r.expand(8.0), 13.0, RIM);
        lens(p, r, [rgb(0xFFE08A), rgb(0xFFC22E), rgb(0xE09A10)], 1.0);
        text_in(p, r.center(), Align2::CENTER_CENTER, word, r.height() * 0.64, r.width() * 0.86, display, DARK);
    }

    fn tile(&self, p: &Painter, t: &TileView, d: &Data, th: &Theme) {
        let r = t.rect;
        match t.look {
            Look::Instrument(Widget::Warnings) => lamps(p, r, d),
            Look::Instrument(Widget::Mission) => mission_card(p, t, d, th),
            Look::Instrument(Widget::Quantum) => quantum(p, t, d, th),
            Look::Instrument(w) => {
                // its charts are made for a dark screen in the maker's light
                let on_glass = Theme { bg: DARK, panel: rgb(0x0D1214), text: LETTER, primary: th.accent, ink: th.accent, warn: YELLOW, alert: rgb(0xFF5A48), ..*th };
                let inner = glass(p, r.shrink(4.0), 9.0).shrink2(vec2(6.0, 9.0));
                p.text(inner.left_top(), Align2::LEFT_TOP, &t.label, font(13.5), FAINT);
                classic::instrument(w, p, Rect::from_min_max(inner.min + vec2(0.0, 19.0), inner.max), d, &on_glass, t.unit, &t.keys);
            }
            _ if t.action.is_none() && t.ring.is_none() => window(p, t, th),
            _ if t.powered || t.danger => guarded(p, t, th),
            Look::Value if t.switchy => {
                let power = ["Power plant", "Engines", "Weapons", "Shields", "Power"].contains(&t.key);
                if power && r.height() >= 100.0 && r.width() >= 60.0 {
                    rocker(p, t, th);
                } else if t.key == "Landing gear" && r.height() >= 160.0 {
                    lever(p, t, th);
                } else {
                    toggle(p, t, th);
                }
            }
            Look::Value if t.key == "Master" && r.width() >= 150.0 && r.height() >= 80.0 => knob(p, t, th),
            _ if t.look == Look::Button && r.height() >= 180.0 => push_button(p, t, th),
            _ if t.card && t.on > 0.0 => {
                // lit through from behind
                let top = cap(p, r, 0.25, t.hovered);
                p.rect_filled(top, 8.0, th.accent.lerp_to_gamma(Color32::WHITE, 0.3 * t.press));
                let on = Theme::over(th.accent);
                let k = parts::key_scale(t);
                parts::key(p, t, top.shrink2(vec2(11.0, 4.0)), &Ink { label: on, value: on, icon: on, glow: on }, 13.0 * k, 17.0 * k, th);
            }
            _ => {
                let top = cap(p, r, t.press.max(if t.fav { 0.25 } else { 0.0 }), t.hovered);
                // a starting ship lights the whole key, from left to right
                if let Some((k, _)) = t.ignition {
                    let lit = Rect::from_min_size(top.min, vec2(top.width() * k, top.height()));
                    p.rect_filled(lit, 8.0, th.accent.gamma_multiply(0.2 + 0.15 * t.blink));
                }
                hold_fill(p, &outline(top, Corner::Round(8.0)), t, th);
                let value = if t.look == Look::Button || t.card && t.level.is_none() { LETTER } else { th.accent };
                let ink = Ink { label: LETTER, value: t.busy.map_or(value, |_| YELLOW), icon: th.accent, glow: Color32::WHITE };
                let k = parts::key_scale(t);
                parts::key(p, t, top.shrink2(vec2(11.0, 4.0)), &ink, 13.0 * k, 17.0 * k, &Theme { warn: YELLOW, alert: rgb(0xFF7565), ..*th });
                parts::level(p, t, th.accent);
                if t.fav {
                    star(p, top.right_top() + vec2(-12.0, 12.0), 6.0, th.accent);
                }
            }
        }
    }

    /// Two steel doors stand closed over the new page, then slide apart.
    fn switch_over(&self, p: &Painter, r: Rect, label: &str, k: f32, th: &Theme) {
        let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
        let go = ease(((k - 0.4) / 0.6).clamp(0.0, 1.0));
        let half = r.width() / 2.0;
        let (hi, lo) = shades(th.bg);
        for side in [-1.0f32, 1.0] {
            let c = pos2(r.center().x + side * (half / 2.0 + half * go), r.center().y);
            let door = Rect::from_center_size(c, vec2(half, r.height()));
            gradient(p, door, 0.0, &[(0.0, hi), (0.4, th.bg), (1.0, lo)]);
            let edge = Rect::from_center_size(pos2(c.x - side * (half / 2.0 - 11.0), c.y), vec2(22.0, r.height()));
            p.rect_filled(edge, 0.0, rgb(0x17191A));
            hazard(p, edge, 14.0);
            for y in [0.08, 0.92] {
                rivet(p, pos2(c.x + side * (half / 2.0 - 20.0), lerp(r.top()..=r.bottom(), y)));
                rivet(p, pos2(c.x - side * (half / 2.0 - 40.0), lerp(r.top()..=r.bottom(), y)));
            }
        }
        if go < 0.5 {
            let a = 1.0 - go * 2.0;
            let size = (r.width() / 13.0).clamp(20.0, 40.0);
            let g = p.layout_no_wrap(label.to_owned(), display(size), rgb(0x15191B).gamma_multiply(a));
            let plate = Rect::from_center_size(r.center(), g.size() + vec2(70.0, 26.0));
            if go <= 0.0 {
                metal(p, plate);
            } else {
                p.rect_filled(plate, 5.0, rgb(0xD8DDDF).gamma_multiply(a));
            }
            p.galley(plate.center() - g.size() / 2.0, g, rgb(0x15191B));
        }
    }
}

/// Lighter and darker tone of the paint; light paint darkens less, its lettering is dark.
fn shades(face: Color32) -> (Color32, Color32) {
    (face.lerp_to_gamma(Color32::WHITE, 0.14), face.lerp_to_gamma(Color32::BLACK, if luminance(face) > 0.18 { 0.1 } else { 0.2 }))
}

// ---- hardware ----

/// A key cap; `down` 0..1 pushes it in. Returns its upper face.
fn cap(p: &Painter, r: Rect, down: f32, hovered: bool) -> Rect {
    let r = Rect::from_min_max(r.min, r.max - vec2(0.0, 1.0));
    p.rect_filled(r.expand(2.5), 10.0, Color32::BLACK.gamma_multiply(0.32));
    p.rect_filled(Rect::from_min_max(r.min + vec2(0.0, 5.0), r.max), 8.0, rgb(0x0C0F10));
    let top = Rect::from_min_max(r.min + vec2(0.0, 4.0 * down), r.max - vec2(0.0, 5.0 - 4.0 * down));
    let light = if hovered { 0.07 } else { 0.0 };
    let tone = |c: u32| rgb(c).lerp_to_gamma(Color32::WHITE, light);
    gradient(p, top, 8.0, &[(0.0, tone(0x3D4448)), (0.3, tone(0x23282A)), (1.0, tone(0x1A1E20))]);
    p.line_segment([top.left_top() + vec2(8.0, 0.75), top.right_top() + vec2(-8.0, 0.75)], Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.24 - 0.12 * down)));
    top
}

/// A dark window in a black rim.
fn glass(p: &Painter, r: Rect, rad: f32) -> Rect {
    p.rect_filled(r.expand(4.0).translate(vec2(0.0, 1.0)), rad + 4.0, Color32::WHITE.gamma_multiply(0.22));
    p.rect_filled(r.expand(4.0), rad + 4.0, RIM);
    gradient(p, r, rad, &[(0.0, rgb(0x05080A)), (0.12, rgb(0x141B1D)), (0.5, rgb(0x0A0E0F)), (1.0, rgb(0x0A0E0F))]);
    r
}

/// Dot matrix type; laid down twice so the dots are bright enough.
#[allow(clippy::too_many_arguments)]
fn dots(p: &Painter, at: Pos2, align: Align2, text: &str, size: f32, width: f32, col: Color32) {
    text_in(p, at, align, text, size, width, matrix, col);
    text_in(p, at + vec2(0.6, 0.0), align, text, size, width, matrix, col);
}

fn led(p: &Painter, c: Pos2, rad: f32, col: Option<Color32>) {
    p.circle_filled(c, rad + 2.5, Color32::BLACK.gamma_multiply(0.45));
    match col {
        Some(col) => {
            p.circle_filled(c, rad * 2.1, col.gamma_multiply(0.22));
            p.circle_filled(c, rad, col);
            p.circle_filled(c - Vec2::splat(rad * 0.2), rad * 0.5, col.lerp_to_gamma(Color32::WHITE, 0.8));
        }
        None => {
            p.circle_filled(c, rad, rgb(0x1C2224));
            p.circle_filled(c - Vec2::splat(rad * 0.3), rad * 0.3, rgb(0x4A5458));
        }
    }
}

fn rivet(p: &Painter, c: Pos2) {
    p.circle_filled(c + vec2(0.0, 1.0), 4.8, Color32::BLACK.gamma_multiply(0.45));
    p.circle_filled(c, 4.3, rgb(0x8E989C));
    p.circle_filled(c - Vec2::splat(1.2), 1.9, rgb(0xF2F5F6));
}

fn hazard(p: &Painter, r: Rect, w: f32) {
    stripes(p, r, w, rgb(0xF3C21B), 0.0);
}

/// A large lamp behind coloured glass; `glow` 0..1 is its light.
fn lens(p: &Painter, r: Rect, tones: [Color32; 3], glow: f32) {
    gradient(p, r, 7.0, &[(0.0, tones[0]), (0.5, tones[1]), (1.0, tones[2])]);
    for k in 1..=4 {
        let size = r.size() * vec2(0.36, 0.3) * (k as f32 / 4.0);
        p.add(Shape::ellipse_filled(r.center(), size, tones[0].gamma_multiply(0.22 * glow)));
    }
    p.line_segment([r.left_top() + vec2(7.0, 1.0), r.right_top() + vec2(-7.0, 1.0)], Stroke::new(1.5, Color32::WHITE.gamma_multiply(0.45)));
}

/// Brushed aluminium for name plates.
fn metal(p: &Painter, r: Rect) {
    p.rect_filled(r.expand(1.0).translate(vec2(0.0, 2.0)), 6.0, Color32::BLACK.gamma_multiply(0.45));
    let stops = [(0.0, rgb(0xBFC7CA)), (0.32, rgb(0xEEF1F2)), (0.62, rgb(0xB9C1C4)), (1.0, rgb(0xDFE4E6))];
    p.rect_filled(r, 5.0, stops[0].1);
    let inner = r.shrink2(vec2(5.0, 0.0));
    for pair in stops.windows(2) {
        let x = |k: f32| inner.left() + inner.width() * k;
        let part = Rect::from_min_max(pos2(x(pair[0].0), r.top()), pos2(x(pair[1].0), r.bottom()));
        p.add(Shape::gradient_rect(part, eframe::egui::Direction::LeftToRight, [pair[0].1, pair[1].1]));
    }
    p.rect_filled(Rect::from_min_max(pos2(inner.right(), r.top()), r.max), 5.0, stops[3].1);
    p.line_segment([r.left_top() + vec2(4.0, 0.5), r.right_top() + vec2(-4.0, 0.5)], Stroke::new(1.0, Color32::WHITE));
}

/// Digits on turning drums, like an odometer. Fits into `r`, centred.
fn drums(p: &Painter, r: Rect, text: &str) {
    let n = text.chars().count().max(1) as f32;
    let w = (r.width() / n).min(r.height() * 0.72);
    let body = Rect::from_center_size(r.center(), vec2(w * n, r.height()));
    p.rect_filled(body.expand(4.0).translate(vec2(0.0, 1.0)), 7.0, Color32::WHITE.gamma_multiply(0.22));
    p.rect_filled(body.expand(4.0), 7.0, RIM);
    for (k, c) in text.chars().enumerate() {
        let cell = Rect::from_min_size(pos2(body.left() + k as f32 * w, body.top()), vec2(w, body.height())).shrink2(vec2(0.75, 0.0));
        gradient(p, cell, 0.0, &[(0.0, rgb(0x2A2B28)), (0.28, rgb(0xE4E2D5)), (0.5, rgb(0xFAF8EE)), (0.72, rgb(0xDAD8CB)), (1.0, rgb(0x1E1F1D))]);
        p.text(cell.center(), Align2::CENTER_CENTER, c, display((body.height() * 0.62).min(w * 1.35)), rgb(0x14181A));
    }
}

/// A glass tube filled to `v`.
fn tube(p: &Painter, r: Rect, v: f32, light: Color32) {
    let rad = r.width() / 2.0;
    p.rect_filled(r.expand(3.5).translate(vec2(0.0, 1.0)), rad + 3.5, Color32::WHITE.gamma_multiply(0.22));
    p.rect_filled(r.expand(3.5), rad + 3.5, RIM);
    p.rect_filled(r, rad, rgb(0x0E1314));
    p.rect_filled(Rect::from_center_size(r.center(), vec2(r.width() * 0.4, r.height() - rad)), rad * 0.4, rgb(0x1D2426));
    let col = match level_tone(v) {
        Tone::Normal => light,
        Tone::Warn => YELLOW,
        _ => rgb(0xFF5A48),
    };
    let inner = r.shrink2(vec2(r.width() * 0.17, r.width() * 0.2));
    let fill = Rect::from_min_max(pos2(inner.left(), inner.bottom() - inner.height() * v.clamp(0.02, 1.0)), inner.max);
    p.rect_filled(fill, inner.width() / 2.0, col.lerp_to_gamma(Color32::BLACK, 0.35));
    p.rect_filled(fill.shrink2(vec2(fill.width() * 0.16, 1.0)), fill.width() * 0.34, col);
    p.rect_filled(Rect::from_min_max(pos2(fill.left() + fill.width() * 0.38, fill.top() + 3.0), pos2(fill.left() + fill.width() * 0.52, fill.bottom() - 3.0)), 1.0, Color32::WHITE.gamma_multiply(0.8));
}

/// The round face of a dial; returns the radius of its scale.
fn dial(p: &Painter, c: Pos2, rad: f32) -> f32 {
    p.circle_filled(c + vec2(0.0, 2.0), rad + 1.0, Color32::BLACK.gamma_multiply(0.4));
    p.circle_filled(c, rad, rgb(0x2B3235));
    // the rim catches light from above left
    arc(p, c, rad * 0.94, 170.0, 280.0, Stroke::new(rad * 0.1, rgb(0x485256)));
    arc(p, c, rad * 0.94, -10.0, 100.0, Stroke::new(rad * 0.1, rgb(0x14181A)));
    p.circle_filled(c, rad * 0.885, rgb(0x0B1011));
    p.circle_filled(c - vec2(0.0, rad * 0.12), rad * 0.62, rgb(0x101618));
    rad * 0.83
}

fn glare(p: &Painter, c: Pos2, rad: f32) {
    p.add(Shape::ellipse_filled(c - vec2(0.0, rad * 0.5), vec2(rad * 0.66, rad * 0.3), Color32::WHITE.gamma_multiply(0.045)));
}

// ---- controls ----

/// Light of a switch: on, waiting for the game (blinks), or dark.
fn lamp_of(t: &TileView, th: &Theme) -> Option<Color32> {
    if t.busy.is_some() {
        return (t.blink > 0.5).then_some(YELLOW);
    }
    (t.on > 0.5).then_some(th.accent)
}

fn state_text(t: &TileView, th: &Theme) -> String {
    let first = t.value.split('\n').next().unwrap_or_default();
    if t.word { th.word(first) } else { first.to_owned() }
}

/// Angle of a switch at rest, in degrees from the line to the viewer.
const SWING: f32 = 62.0;

/// How far a switch has swung: sine (-down, +up) and cosine (towards the viewer) of its angle.
/// It leans under the finger, then snaps over the middle.
fn swing(t: &TileView) -> (f32, f32) {
    let k = t.on * t.on * (3.0 - 2.0 * t.on);
    let k = k + 0.13 * t.press * (1.0 - 2.0 * k);
    lerp(-SWING..=SWING, k).to_radians().sin_cos()
}

/// Outline of a round rod from `root` to its thicker `end`; `flat` squeezes the rounds as the rod turns to the viewer.
fn rod(end: Pos2, r1: f32, flat: f32, root: Pos2, r0: f32) -> Vec<Pos2> {
    let out = if end.y <= root.y { -1.0 } else { 1.0 };
    let half = |c: Pos2, x: f32, y: f32| (0..=14).map(move |i| c + Vec2::angled(i as f32 * std::f32::consts::PI / 14.0) * vec2(x, y));
    half(end, -r1, out * r1 * flat).chain(half(root, r0, -out * r0 * flat)).collect()
}

/// A steel rod as in `rod`, lit from above: pointing up one sees its shaded lower side.
fn steel(p: &Painter, end: Pos2, r1: f32, (sin, cos): (f32, f32), root: Pos2, r0: f32) {
    // the end is a dome: seen from the side it still bulges
    let flat = cos.hypot(0.5 * sin);
    // the more it points at the viewer, the lower its shadow falls
    for (grow, a) in [(1.25, 0.16), (1.0, 0.26)] {
        let end = end + vec2(0.0, (0.45 + 1.1 * cos) * r1);
        p.add(Shape::convex_polygon(rod(end, r1 * grow, flat, root, r0 * grow), Color32::BLACK.gamma_multiply(a), Stroke::NONE));
    }
    let tone = |dim: u32, lit: u32| rgb(dim).lerp_to_gamma(rgb(lit), 0.5 - 0.5 * sin);
    p.add(Shape::ellipse_filled(end, vec2(r1, r1 * flat), tone(0x4A5458, 0x778286)));
    for (x, k, col) in [(0.0, 1.0, tone(0x4A5458, 0x778286)), (-0.08, 0.8, tone(0x8D979B, 0xC3CBCE)), (-0.26, 0.36, tone(0xC9D1D3, 0xFFFFFF))] {
        p.add(Shape::convex_polygon(rod(end + vec2(x * r1, 0.0), r1 * k, flat, root + vec2(x * r0, 0.0), r0 * k), col, Stroke::NONE));
    }
}

/// The bat of a toggle switch in its nut around `c`, a rod that turns about its root.
fn bat(p: &Painter, c: Pos2, s: f32, (sin, cos): (f32, f32)) {
    let hex = |rad: f32| (0..6).map(|i| c + Vec2::angled(i as f32 * std::f32::consts::TAU / 6.0) * rad * s).collect::<Vec<_>>();
    p.add(Shape::convex_polygon(hex(20.0).into_iter().map(|q| q + vec2(0.0, 2.5 * s)).collect(), Color32::BLACK.gamma_multiply(0.45), Stroke::NONE));
    p.add(Shape::convex_polygon(hex(19.5), rgb(0x8B959A), Stroke::new(1.0, rgb(0x4C565A))));
    p.circle_filled(c, 15.0 * s, rgb(0xAEB7BB));
    arc(p, c, 13.2 * s, 180.0, 330.0, Stroke::new(3.0 * s, rgb(0xEEF2F3)));
    arc(p, c, 13.2 * s, 20.0, 150.0, Stroke::new(3.0 * s, rgb(0x6F797D)));
    p.circle_filled(c, 10.0 * s, rgb(0x0D1112));

    // what points at the viewer looks larger
    let near = 1.0 + 0.28 * cos;
    let end = c - vec2(0.0, 22.5 * sin * near) * s;
    let (r1, r0) = (6.6 * near * s, 4.6 * s);
    steel(p, end, r1, (sin, cos), c, r0);
    // its end turns from the light above through the middle into the shade
    let top = end - vec2(0.0, 0.42 * sin * r1);
    let lit = 0.6 * sin + 0.8 * cos;
    let round = |k: f32| vec2(r1, r1 * (cos + 0.12).min(1.0)) * k;
    let tone = |dim: u32, bright: u32| rgb(dim).lerp_to_gamma(rgb(bright), lit.clamp(0.0, 1.0));
    p.add(Shape::ellipse_filled(top, round(0.88), tone(0x808A8E, 0xDDE3E5)));
    p.add(Shape::ellipse_filled(top - round(0.12), round(0.58), tone(0x99A3A7, 0xFFFFFF)));
}

/// Toggle switch: lamp and name above, state below; side by side where the tile is low.
fn toggle(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    if t.hovered || t.press > 0.0 {
        p.rect_filled(r, 9.0, Color32::BLACK.gamma_multiply(0.06 + 0.1 * t.press));
    }
    hold_fill(p, &outline(r, Corner::Round(9.0)), t, th);
    let lamp = lamp_of(t, th);
    let state = state_text(t, th);
    let name = th.label(&t.label);
    if r.height() < 80.0 && r.width() > 120.0 {
        let s = (r.height() / 66.0).min(1.0);
        let c = pos2(r.left() + 26.0, r.center().y);
        bat(p, c, s * 0.9, swing(t));
        let x = c.x + 34.0;
        led(p, pos2(x + 5.0, r.center().y - 10.0), 4.0, lamp);
        text_in(p, pos2(x + 16.0, r.center().y - 10.0), Align2::LEFT_CENTER, &name, 14.0, r.right() - x - 18.0, font, th.text);
        text_in(p, pos2(x, r.center().y + 10.0), Align2::LEFT_CENTER, &state, 15.0, r.right() - x, display, th.text);
        return;
    }
    let k = (r.height() / 100.0).clamp(0.85, 1.2);
    let size = 14.0 * k;
    let g = p.layout_no_wrap(name.clone(), font(size), th.text);
    let w = g.size().x.min(r.width() - 18.0);
    let x = r.center().x - (w + 15.0) / 2.0;
    let y = r.top() + 10.0 * k;
    led(p, pos2(x + 4.5, y), 4.5, lamp);
    text_in(p, pos2(x + 15.0, y), Align2::LEFT_CENTER, &name, size, r.width() - 18.0, font, th.text);
    let (a, b) = (y + 8.0 * k, r.bottom() - 18.0 * k);
    bat(p, pos2(r.center().x, (a + b) / 2.0 + 1.0), ((b - a) / 62.0).min(1.25), swing(t));
    text_in(p, pos2(r.center().x, r.bottom() - 9.0 * k), Align2::CENTER_CENTER, &state, size, r.width() - 4.0, display, th.text);
}

/// Rocker with a lit window, for the power groups.
fn rocker(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    let foot = 26.0;
    let well = Rect::from_center_size(pos2(r.center().x, r.top() + (r.height() - foot) / 2.0), vec2(r.width().min((r.height() - foot) * 0.86), r.height() - foot)).shrink(1.0);
    p.rect_filled(well.translate(vec2(0.0, 1.5)), 11.0, Color32::WHITE.gamma_multiply(0.3));
    p.rect_filled(well, 11.0, DARK);
    // it tips about its middle: the half pushed in goes away from the viewer, the other one comes up
    let k = 0.5 + 0.5 * swing(t).0 / SWING.to_radians().sin();
    let deep = (well.height() * 0.05).min(9.0);
    let rock = Rect::from_min_max(well.min + vec2(5.0, 5.0 + deep * k), well.max - vec2(5.0, 5.0 + deep * (1.0 - k)));
    let taper = (deep * 0.8 * k, deep * 0.8 * (1.0 - k));
    let mix = |off: u32, on: u32| rgb(off).lerp_to_gamma(rgb(on), k);
    tapered(p, rock, 7.0, taper, &[(0.0, mix(0x15191B, 0x4C565A)), (0.47, mix(0x23292B, 0x363E41)), (0.53, mix(0x414A4E, 0x1E2325)), (1.0, mix(0x2C3336, 0x111516))]);
    for (y, inset, a) in [(rock.top() + 1.0, taper.0, 0.4 * k), (rock.bottom() - 1.0, taper.1, 0.25 * (1.0 - k))] {
        p.line_segment([pos2(rock.left() + inset + 7.0, y), pos2(rock.right() - inset - 7.0, y)], Stroke::new(1.5, Color32::WHITE.gamma_multiply(a)));
    }

    // the window: lit from behind
    let win = Rect::from_min_max(rock.min + vec2(rock.width() * 0.13, rock.height() * 0.1), pos2(rock.right() - rock.width() * 0.13, rock.top() + rock.height() * 0.42));
    let light = if t.busy.is_some() { Some(YELLOW.gamma_multiply(0.55 + 0.45 * t.blink)) } else { (t.on > 0.02).then_some(th.accent) };
    p.rect_filled(win, 5.0, rgb(0x12181A));
    if let Some(col) = light {
        let a = if t.busy.is_some() { 1.0 } else { t.on };
        p.rect_filled(win.expand(3.0), 8.0, col.gamma_multiply(0.16 * a));
        p.rect_filled(win, 5.0, col.gamma_multiply(a));
        for i in 1..5 {
            let k = i as f32 / 5.0;
            p.add(Shape::ellipse_filled(win.center(), win.size() * 0.5 * (1.0 - k * 0.8), Color32::WHITE.gamma_multiply(0.17 * a)));
        }
    }
    let ink = if t.on > 0.5 || t.busy.is_some() { rgb(0x0B1214) } else { rgb(0x8E9BA0) };
    text_in(p, win.center(), Align2::CENTER_CENTER, &state_text(t, th).to_uppercase(), (win.height() * 0.56).min(26.0), win.width() - 8.0, display, ink);
    // the grip
    let grip = Rect::from_center_size(pos2(rock.center().x, rock.top() + rock.height() * 0.76), vec2(rock.width() * 0.44, rock.height() * 0.24));
    let mut y = grip.top();
    while y < grip.bottom() {
        p.rect_filled(Rect::from_min_size(pos2(grip.left(), y), vec2(grip.width(), 3.0)), 1.0, Color32::BLACK.gamma_multiply(0.5));
        p.rect_filled(Rect::from_min_size(pos2(grip.left(), y + 3.0), vec2(grip.width(), 1.2)), 0.0, Color32::WHITE.gamma_multiply(0.13));
        y += 8.0;
    }
    text_in(p, pos2(r.center().x, r.bottom() - foot / 2.0 + 2.0), Align2::CENTER_CENTER, &th.label(&t.label), 16.5, r.width(), display, th.text);
}

/// The landing gear lever, swinging in its slot: down is down.
fn lever(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    p.rect_filled(r, 10.0, Color32::BLACK.gamma_multiply(0.03 + 0.06 * t.press));
    p.rect_stroke(r, 10.0, Stroke::new(2.0, Color32::BLACK.gamma_multiply(0.28)), StrokeKind::Inside);
    hold_fill(p, &outline(r, Corner::Round(10.0)), t, th);
    let name = words_mid(p, &th.label(&t.label), 14.5, vec2(r.width() - 12.0, 36.0), font, th.text);
    let top = r.top() + 8.0 + name.size().y;
    p.galley(pos2(r.center().x, r.top() + 7.0), name, th.text);
    let bottom = r.bottom() - 32.0;
    let slot = Rect::from_min_max(pos2(r.center().x - 9.0, top + 14.0), pos2(r.center().x + 9.0, bottom - 4.0));
    p.rect_filled(slot.translate(vec2(0.0, 1.0)), 9.0, Color32::WHITE.gamma_multiply(0.25));
    p.rect_filled(slot, 9.0, DARK);
    // the wheel on the lever, big enough to read as the gear
    let rad = (r.width() * 0.33).min((slot.height()) * 0.24);
    let (sin, cos) = swing(t);
    let far = SWING.to_radians().sin_cos();
    let c = slot.center() + vec2(0.0, (slot.height() / 2.0 - rad * 0.8) * sin / far.0);
    // it comes towards the viewer on its way
    let near = (cos - far.1) / (1.0 - far.1);
    let rad = rad * (1.0 + 0.2 * near);
    steel(p, c, 7.0 + 2.0 * near, (-sin, cos), slot.center(), 5.5);
    p.circle_filled(c + vec2(0.0, 7.0 + 9.0 * near), rad, Color32::BLACK.gamma_multiply(0.4 - 0.1 * near));
    p.circle_filled(c, rad, rgb(0x181C1E));
    arc(p, c, rad * 0.84, 190.0, 300.0, Stroke::new(rad * 0.2, rgb(0x3A4347)));
    for k in 0..12 {
        let a = Vec2::angled(k as f32 * std::f32::consts::TAU / 12.0);
        p.line_segment([c + a * rad * 0.8, c + a * rad * 0.97], Stroke::new(2.0, rgb(0x0A0D0E)));
    }
    p.circle_filled(c, rad * 0.48, rgb(0x2B3235));
    let hub = match lamp_of(t, th) {
        Some(col) => col,
        None => rgb(0xB8C1C4),
    };
    p.circle_filled(c, rad * 0.34, hub);
    p.circle_filled(c - Vec2::splat(rad * 0.1), rad * 0.13, Color32::WHITE);
    text_in(p, pos2(r.center().x, r.bottom() - 17.0), Align2::CENTER_CENTER, &state_text(t, th), 17.0, r.width() - 10.0, display, th.text);
}

/// Rotary switch for the master mode, with the mode in a window beside it.
fn knob(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    let rad = (r.height() * 0.34).min(r.width() * 0.2);
    let c = pos2(r.left() + rad + 12.0, r.center().y + 4.0);
    let word = state_text(t, th);
    // each press turns it on; the two modes every ship has sit left and right
    let to = match word.as_str() {
        "NAV" => 38.0,
        "SCM" => -38.0,
        _ => 0.0,
    };
    let a = p.ctx().animate_value_with_time(t.id.with("knob"), to + 26.0 * t.press, 0.18) - 90.0;
    for tick in [-38.0f32, 0.0, 38.0] {
        let d = Vec2::angled((tick - 90.0).to_radians());
        p.line_segment([c + d * (rad + 5.0), c + d * (rad + 12.0)], Stroke::new(2.4, th.text));
    }
    p.circle_filled(c + vec2(0.0, 5.0), rad, Color32::BLACK.gamma_multiply(0.42));
    p.circle_filled(c, rad, rgb(0x22282A));
    arc(p, c, rad * 0.9, 190.0, 300.0, Stroke::new(rad * 0.16, rgb(0x4C565A)));
    let (d, n) = (Vec2::angled(a.to_radians()), Vec2::angled((a + 90.0).to_radians()));
    let half = rad * 0.25;
    let bar = [c + d * rad * 1.02 + n * half, c + d * rad * 1.02 - n * half, c - d * rad * 1.02 - n * half, c - d * rad * 1.02 + n * half];
    p.add(Shape::convex_polygon(bar.to_vec(), rgb(0x323A3D), Stroke::new(1.0, DARK)));
    p.line_segment([c + d * rad * 0.42, c + d * rad * 0.92], Stroke::new(3.5, if t.busy.is_some() { YELLOW } else { th.accent }));
    let x = c.x + rad + 20.0;
    let h = (r.height() * 0.42).min(44.0);
    text_in(p, pos2(x, r.center().y - h * 0.5 - 6.0), Align2::LEFT_CENTER, &th.label(&t.label), 14.5, r.right() - x, font, th.text);
    let w = glass(p, Rect::from_min_size(pos2(x, r.center().y - h * 0.5 + 10.0), vec2(r.right() - x - 5.0, h)), 5.0);
    dots(p, w.center(), Align2::CENTER_CENTER, &word, h * 0.7, w.width() - 10.0, if t.busy.is_some() { YELLOW } else { th.accent });
}

/// A large round button in a steel ring.
fn push_button(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    let foot = 44.0;
    let rad = ((r.height() - foot) / 2.0 - 6.0).min(r.width() * 0.4);
    let c = pos2(r.center().x, r.top() + 4.0 + (r.height() - foot) / 2.0);
    p.circle_filled(c + vec2(0.0, 4.0), rad + 2.0, Color32::BLACK.gamma_multiply(0.4));
    p.circle_filled(c, rad, rgb(0x9DA7AB));
    arc(p, c, rad * 0.95, 180.0, 300.0, Stroke::new(rad * 0.09, rgb(0xEDF1F2)));
    arc(p, c, rad * 0.95, 10.0, 120.0, Stroke::new(rad * 0.09, rgb(0x727D81)));
    p.circle_filled(c, rad * 0.87, DARK);
    // a ring of light around the cap
    p.circle_stroke(c, rad * 0.82, Stroke::new(rad * 0.05, th.accent.gamma_multiply(0.35 + 0.65 * t.press.max(t.flash(0.6)))));
    let face = rad * (0.76 - 0.02 * t.press);
    p.circle_filled(c, face, rgb(if t.hovered { 0x2A3033 } else { 0x23292B }));
    arc(p, c, face * 0.97, 190.0, 350.0, Stroke::new(2.0, Color32::WHITE.gamma_multiply(0.2 * (1.0 - t.press))));
    // of the cap at rest: the icon sinks with it by itself
    t.paint_icon(p, Rect::from_center_size(c, Vec2::splat((rad * 0.76 * 0.95).round())), 0.02 / 0.76, th.accent, Color32::WHITE);
    let ink = Ink { label: th.text, value: th.text, icon: th.accent, glow: th.accent };
    let (label, col) = button_text(t, &ink, th);
    text_in(p, pos2(r.center().x, r.bottom() - 18.0), Align2::CENTER_CENTER, &label, 24.0, r.width() - 12.0, display, col);
}

/// Behind a striped guard: what switches everything off or throws cargo away.
fn guarded(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    p.rect_filled(r.translate(vec2(0.0, 2.0)).expand(1.0), 6.0, Color32::BLACK.gamma_multiply(0.45));
    p.rect_filled(r, 5.0, rgb(0x17191A));
    hazard(p, r.shrink(1.5), 13.0);
    let k = (r.height() / 74.0).clamp(0.85, 1.4);
    let inner = r.shrink(9.0);
    let dark = 0.25 * t.press;
    p.rect_filled(inner.expand(2.0), 7.0, rgb(0x17191A));
    let tone = |c: Color32| c.lerp_to_gamma(Color32::BLACK, dark);
    gradient(p, inner, 6.0, &[(0.0, tone(rgb(0xDB3B29))), (0.5, tone(rgb(0xC42C1B))), (1.0, tone(rgb(0x9E1C10)))]);
    p.line_segment([inner.left_top() + vec2(6.0, 1.0), inner.right_top() + vec2(-6.0, 1.0)], Stroke::new(1.5, Color32::WHITE.gamma_multiply(0.45 * (1.0 - t.press))));
    hold_fill(p, &outline(inner, Corner::Round(6.0)), t, &Theme { warn: Color32::BLACK, accent: Color32::BLACK, ..*th });
    let ink = Ink { label: Color32::WHITE, value: Color32::WHITE, icon: Color32::WHITE, glow: Color32::WHITE };
    parts::key(p, t, inner.shrink2(vec2(10.0, 2.0)), &ink, 13.0 * k, 17.0 * k, &Theme { warn: Color32::WHITE, alert: Color32::WHITE, accent: Color32::WHITE, ..*th });
}

/// A reading behind glass, its name engraved above.
fn window(p: &Painter, t: &TileView, th: &Theme) {
    let r = t.rect;
    let size = 13.0;
    let mut rows = t.value.split('\n');
    let value = rows.next().unwrap_or_default().to_owned();
    let more = rows.collect::<Vec<_>>().join(" ");
    let y = r.top() + size * 0.62;
    // a tall window has room for the second line itself
    let tall = r.height() > 90.0;
    let half = if more.is_empty() || tall { r.width() } else { r.width() * 0.48 };
    text_in(p, pos2(r.left() + 2.0, y), Align2::LEFT_CENTER, &th.label(&t.label), size, half - 4.0, font, th.text);
    if !more.is_empty() && !tall {
        text_in(p, pos2(r.right() - 2.0, y), Align2::RIGHT_CENTER, &more, size, half, font, th.text);
    }
    let w = glass(p, Rect::from_min_max(pos2(r.left() + 4.0, r.top() + size + 9.0), r.max - vec2(4.0, 4.0)), 5.0);
    let col = if t.switchy && t.on < 0.5 && t.key == "Breathable" { YELLOW } else { th.accent };
    let down = if more.is_empty() || !tall { 0.0 } else { 14.0 };
    dots(p, w.center() - vec2(0.0, down), Align2::CENTER_CENTER, &value, (w.height() * 0.78).min(if tall { 34.0 } else { 26.0 }), w.width() - 10.0, col);
    if down > 0.0 {
        text_in(p, w.center() + vec2(0.0, 18.0), Align2::CENTER_CENTER, &more, 15.0, w.width() - 14.0, font, LETTER);
    }
}

// ---- instruments ----

fn lamps(p: &Painter, r: Rect, d: &Data) {
    let Some(lamps) = d.lamps() else { return };
    for (name, lamp, c) in parts::lamp_cells(lamps, r, 5.0, 470.0) {
        p.rect_filled(c.expand(1.0).translate(vec2(0.0, 1.0)), 5.0, Color32::BLACK.gamma_multiply(0.45));
        let (stops, col, face): (_, _, fn(f32) -> _) = match lamp {
            Lamp::Major => ([rgb(0xE8452F), rgb(0xBE2413)], Color32::WHITE, display),
            Lamp::Minor => ([rgb(0xFFF6BE), rgb(0xF2CB2A)], rgb(0x1B1503), display),
            Lamp::Nominal => ([rgb(0x353D40), rgb(0x1F2527)], rgb(0xB9C6CA), font),
            Lamp::Dark => ([rgb(0x15191B), rgb(0x101415)], rgb(0x849297), font),
        };
        gradient(p, c, 4.0, &[(0.0, stops[0]), (1.0, stops[1])]);
        text_in(p, c.center(), Align2::CENTER_CENTER, name, 13.5, c.width() - 6.0, face, col);
    }
}

/// Dot matrix of the quantum drive, with its engage key beside it.
fn quantum(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let Some(q) = d.quantum() else { return };
    let r = t.rect;
    let side = (r.height().min(92.0) * 1.2).min(r.width() * 0.3);
    let top = cap(p, Rect::from_min_max(pos2(r.right() - side, r.top()), r.max), t.press, t.hovered);
    let at = Rect::from_center_size(top.center() - vec2(0.0, 7.0), Vec2::splat((top.height() * 0.46).round()));
    if t.icon.is_some() {
        t.paint_icon(p, at, 0.0, th.accent, Color32::WHITE);
    }
    text_in(p, pos2(top.center().x, top.bottom() - 10.0), Align2::CENTER_CENTER, tr("Quantum"), 13.0, top.width() - 8.0, font, LETTER);

    let w = glass(p, Rect::from_min_max(r.min + vec2(4.0, 4.0), pos2(r.right() - side - 14.0, r.bottom() - 4.0)), 8.0);
    let inner = w.shrink2(vec2(if w.width() < 130.0 { 8.0 } else { 12.0 }, 5.0));
    let col = match q.tone {
        Tone::Warn => YELLOW,
        Tone::Muted => th.accent.lerp_to_gamma(DARK, 0.35),
        _ => th.accent,
    };
    let size = (inner.height() * 0.42).min(25.0);
    let right_w = inner.width() * 0.32;
    let far = q.distance_m.filter(|_| inner.width() > 190.0);
    let (y1, y2) = (inner.top() + inner.height() * 0.22, inner.top() + inner.height() * 0.64);
    dots(p, pos2(inner.left(), y1), Align2::LEFT_CENTER, q.destination.as_deref().unwrap_or("— —"), size, inner.width() - far.map_or(0.0, |_| right_w + 8.0), th.accent);
    // the time takes only what it needs: a narrow window has little for the word
    let eta = q.eta_s.map(pages::span);
    // minutes are never smaller than readable type: the word beside them gives way
    let eta_size = eta.as_deref().map_or(size, |t| fitted(p, t, size, right_w, matrix).max(MIN_TEXT));
    let eta_w = eta.as_deref().map_or(0.0, |t| p.layout_no_wrap(paint::steady(t), matrix(eta_size), col).size().x + 6.0);
    dots(p, pos2(inner.left(), y2), Align2::LEFT_CENTER, tr(q.word), size, inner.width() - eta_w, col);
    if let Some(m) = far {
        dots(p, pos2(inner.right(), y1), Align2::RIGHT_CENTER, &pages::distance(m), size, right_w, th.accent);
    }
    if let Some(t) = eta {
        dots(p, pos2(inner.right(), y2), Align2::RIGHT_CENTER, &t, eta_size, eta_w, th.accent);
    }
    // spool-up and calibration as a row of dots
    let mid = inner.center().x;
    dot_row(p, inner.left(), mid - 3.0, inner.bottom() - 1.0, q.spool, col);
    dot_row(p, mid + 3.0, inner.right(), inner.bottom() - 1.0, q.calibration, col);
}

/// Top of the speed dial: a scale that suits the speed, changed with some play so it never flickers.
fn scale_for(ctx: &Context, speed: f32, ground: bool) -> f32 {
    let steps: &[f32] = if ground { &[80.0, 200.0] } else { &[400.0, 1200.0] };
    let key = Id::unique(("dial_scale", ground));
    let last = ctx.data(|d| d.get_temp::<f32>(key)).unwrap_or(steps[0]);
    let want = steps.iter().copied().find(|s| speed <= *s * if *s < last { 0.85 } else { 1.0 }).unwrap_or(steps[steps.len() - 1]);
    ctx.data_mut(|d| d.insert_temp(key, want));
    want
}

/// A lamp of the shields that is off.
const SOCKET: Color32 = Color32::from_rgb(0x22, 0x2B, 0x2E);

/// A large dial with the ship and its shields, and beside it the tanks, the speed, a heading drum and a small
/// display; on a narrow panel these stand below it.
fn dials(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(f) = d.flight() else { return };
    let shields = d.shields().filter(|s| !s.faces.is_empty());
    let low = r.width() < 470.0;
    let low_h = if low { 62.0 } else { (r.height() * 0.24).clamp(62.0, 92.0) };
    let mut up = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - low_h - 16.0));
    let tanks: Vec<(&str, f32, Option<String>, bool)> = d
        .shields()
        .and_then(|s| s.hull)
        .map(|h| ("Hull", h, None, false))
        .into_iter()
        .chain(d.fuel().into_iter().map(|t| (t.name, t.level, t.left, t.held)))
        .collect();
    let mut tubes = !low || shields.is_none();
    if !tubes {
        // no room for tubes between the dials
        let w = Rect::from_min_max(pos2(r.left() + 4.0, up.bottom() - 40.0), pos2(r.right() - 4.0, up.bottom() + 2.0));
        up.max.y -= 54.0;
        let w = glass(p, w, 7.0).shrink2(vec2(10.0, 4.0));
        levels(p, w, tanks.len(), &tanks, th);
    }
    let pair = shields.is_some();
    // the ship's dial takes the whole height, everything else stands beside it
    let big = if low { up.width() * 0.295 } else { (r.width() * 0.25).min(r.height() / 2.0) } - 2.0;
    if pair && !low {
        up.min.x += 2.0 * big + 20.0;
        up.max.y = r.bottom() - 62.0 - 42.0 - 32.0;
    }
    let rad = match (pair, low) {
        (false, _) => up.width() * 0.3,
        (true, true) => up.width() * 0.185,
        (true, false) => up.width() * 0.29,
    }
    .min(up.height() / 2.0)
        - 1.0;
    let cy = up.center().y;

    if let Some(sh) = &shields {
        let rad = if low { big.min(up.height() / 2.0) } else { big };
        let c = pos2(r.left() + rad + 2.0, if low { cy } else { r.center().y });
        let ring = dial(p, c, rad);
        let s = rad / 114.0;
        // in NAV they run out, the lamps move together to one ring and the quantum drive lights them, from the
        // engines up both sides; amber until it is ready
        let parts::Around { ring: shown, join, levels: fade, charge } = parts::around(p, Some(sh));
        let load = &sh.charge;
        let amber = if load.ready { th.accent } else { YELLOW };
        let vals = sh.ring();
        let lamps = if shown > 0.0 { &vals[..] } else { &[][..] };
        // middle and width of every lamp, and its colour for the shields
        let mut all = Vec::new();
        for (v, (a0, a1)) in lamps.iter().zip(faces(lamps.len())) {
            // an odd number, so a face has a middle one
            let n = ((a1 - a0) / 11.4) as i32 | 1;
            let step = (a1 - a0) / n as f32;
            let lit = (v * n as f32).round().max(if *v > 0.0 { 1.0 } else { 0.0 }) as i32;
            let col = if level_tone(*v) == Tone::Normal { th.accent } else { YELLOW };
            for k in 0..n {
                let on = (2 * k + 1 - n).abs() < lit;
                // counted from the foot of the dial, once round
                all.push(((a0 + (k as f32 + 0.5) * step - 89.0).rem_euclid(360.0) + 89.0, step, if on { col } else { SOCKET }));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let even = 360.0 / all.len().max(1) as f32;
        // one stands at the foot, or the foot is between two
        let first = if all.first().is_some_and(|l| l.0 < 92.0) { 90.0 } else { 90.0 + even / 2.0 };
        for (i, (at, step, col)) in all.into_iter().enumerate() {
            let (to, mix) = (first + i as f32 * even, |a: f32, b: f32| a + (b - a) * join);
            // the display covers those at the foot
            let far = ((180.0 - (to - 270.0).abs() - 21.0) / (159.0 - even)).max(0.0);
            let on = far <= load.level && load.level > 0.0 && (load.flash * 4.0).fract() <= 0.55;
            let col = col.lerp_to_gamma(SOCKET, join).lerp_to_gamma(if on { amber } else { SOCKET }, charge);
            let (at, half) = (mix(at, to), mix(step, even) / 2.0 - 1.3);
            arc(p, c, ring * 0.9, at - half, at + half, Stroke::new(18.0 * s, col.gamma_multiply(shown)));
        }
        if f.ground {
            parts::vehicle(d)(p, c, rad * 0.95, Vec2::UP, rgb(0xEEF5F7), DARK, Stroke::new(1.0, DARK));
        } else {
            // an enamelled model behind the glass; its wings may reach over the lamps (picked by the user)
            let at = Rect::from_center_size(c, Vec2::splat(rad)).round_ui();
            let paint = Paint { dark: rgb(0x2C373B), light: rgb(0xF4FAFB), line: DARK };
            parts::craft(p, Rect::from_center_size(c, vec2(1.68, 1.42) * rad), d, paint, parts::TILTED, Some((th.accent, parts::Reach::Ring(if sh.free() { ring } else { ring * 0.9 - 11.0 * s }))), || icon(p, icons::ship(d.industrial()), at.size(), at, rgb(0xEEF5F7)));
        }
        if charge > 0.0 {
            let w = Rect::from_center_size(c + vec2(0.0, rad * 0.84), vec2(0.66, 0.22) * rad);
            p.rect(w, 5.0, rgb(0x05080A).gamma_multiply(charge), Stroke::new(1.5, rgb(0x50595D).gamma_multiply(charge)), StrokeKind::Outside);
            dots(p, w.center(), Align2::CENTER_CENTER, &format!("QD {}", load.text()), (21.0 * s).max(MIN_TEXT), w.width() - 6.0, amber.gamma_multiply(charge));
        }
        // the numbers between lamps and rim, where nothing covers them
        for (v, (a0, a1)) in lamps.iter().zip(faces(lamps.len())).filter(|_| fade > 0.0) {
            let at = c + Vec2::angled(((a0 + a1) / 2.0).to_radians()) * rad * 0.913;
            let size = (12.0 * s).max(10.5) * if *v >= 0.995 { 0.86 } else { 1.0 };
            p.text(at, Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), display(size), if level_tone(*v) == Tone::Normal { rgb(0xEEF5F7) } else { YELLOW }.gamma_multiply(fade));
        }
        glare(p, c, rad);
    }

    // speed
    let c = if pair { pos2(up.right() - rad - 1.0, cy) } else { pos2(up.left() + rad + 1.0, cy) };
    let ring = dial(p, c, rad);
    let s = rad / 114.0;
    let to = scale_for(p.ctx(), f.speed, f.ground);
    let max = p.ctx().animate_value_with_time(Id::unique("dial_max"), to, 0.5);
    let angle = |v: f32| 135.0 + 270.0 * (v / max).clamp(0.0, 1.06);
    for k in 0..=40 {
        let v = to * k as f32 / 40.0;
        if v > max * 1.01 {
            break;
        }
        let dir = Vec2::angled(angle(v).to_radians());
        let long = k % 5 == 0;
        p.line_segment([c + dir * ring, c + dir * ring * if long { 0.84 } else { 0.92 }], Stroke::new(if long { 2.8 * s } else { 1.3 }, rgb(0xEEF5F7)));
        if k % 10 == 0 {
            // the outer numbers sit a little inwards, so the resting needle does not cover them
            let dir = Vec2::angled((angle(v) + [12.0, 0.0, -12.0][(k == 40) as usize * 2 + (k % 40 != 0) as usize]).to_radians());
            p.text(c + dir * ring * 0.66, Align2::CENTER_CENTER, format!("{v:.0}"), font((17.0 * s).max(10.0)), rgb(0xEEF5F7));
        }
    }
    let (n, unit) = match f.quantum {
        Some(v) => {
            let (n, u) = split_distance(v);
            (n, format!("{u}/s"))
        }
        None => (format!("{:.0}", f.speed), "m/s".into()),
    };
    p.text(c + vec2(0.0, rad * 0.4), Align2::CENTER_CENTER, unit, font((14.0 * s).max(10.0)), FAINT);
    text_in(p, c + vec2(0.0, rad * 0.65), Align2::CENTER_CENTER, &n, 27.0 * s.max(0.6), rad * 0.62, display, th.accent);
    let a = angle(if f.quantum.is_some() { max * 1.05 } else { f.speed }).to_radians();
    let (dir, side) = (Vec2::angled(a), Vec2::angled(a + std::f32::consts::FRAC_PI_2));
    let needle = |o: Vec2, col| {
        let pts = vec![c + o - dir * rad * 0.21 + side * 4.6 * s, c + o - dir * rad * 0.21 - side * 4.6 * s, c + o + dir * rad * 0.74 - side * 1.1, c + o + dir * rad * 0.74 + side * 1.1];
        p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    };
    needle(vec2(2.0, 5.0) * s, Color32::BLACK.gamma_multiply(0.5));
    needle(Vec2::ZERO, rgb(0xFF6A3D));
    p.circle(c, 13.0 * s, rgb(0x2A3033), Stroke::new(2.0, rgb(0x50595D)));
    glare(p, c, rad);

    // tanks between the dials, or beside the only one
    let (x0, x1) = if pair { (up.left(), up.right() - 2.0 * rad - 10.0) } else { (up.left() + 2.0 * rad + 24.0, up.right()) };
    if tubes && up.height() < 115.0 {
        // too low for tubes
        tubes = false;
        let w = glass(p, Rect::from_x_y_ranges(x0 + 4.0..=x1 - 6.0, up.y_range()).shrink2(vec2(0.0, 4.0)), 7.0).shrink2(vec2(10.0, 4.0));
        levels(p, w, if w.width() < 170.0 { 1 } else { 2 }, &tanks, th);
    }
    let step = (x1 - x0) / tanks.len().max(1) as f32;
    let tube_w = (step * 0.62).clamp(10.0, 26.0);
    let tall = (up.height()).min(rad * 2.2);
    let size = (step * 0.42).clamp(10.0, 14.0);
    for (k, (name, v, left, held)) in tanks.iter().enumerate().filter(|_| tubes) {
        let x = x0 + (k as f32 + 0.5) * step;
        let body = Rect::from_center_size(pos2(x, cy), vec2(tube_w, tall - 2.0 * size - 22.0));
        tube(p, body, *v, th.accent);
        // level and time left take turns; a time too small to read stays away
        let value = left.as_ref().filter(|t| (d.now * 0.25).fract() > 0.5 && fitted(p, t, size, step - 2.0, display) >= MIN_TEXT).cloned().unwrap_or_else(|| format!("{:.0}", v * 100.0));
        // number and sign stand in the middle together
        let mark = if *held { size * 0.34 } else { 0.0 };
        let (y, room) = (body.top() - 6.0 - size * 0.6, if *held { 2.0 * mark + 3.0 } else { 0.0 });
        let vw = p.layout_no_wrap(value.clone(), display(size), th.text).size().x.min(step - 2.0 - room);
        if *held {
            remembered(p, pos2(x - (vw + room) / 2.0 + mark, y), mark, th.text);
        }
        text_in(p, pos2(x + room / 2.0, y), Align2::CENTER_CENTER, &value, size, step - 2.0 - room, display, th.text);
        text_in(p, pos2(x, body.bottom() + 6.0 + size * 0.6), Align2::CENTER_CENTER, tr(name), size, step - 2.0, font, th.text);
    }

    let low = Rect::from_min_max(pos2(r.left(), r.bottom() - low_h), r.max).shrink(4.0);
    let half = low.width() / 2.0 - 9.0;
    let (left, right) = if pair && r.width() >= 470.0 {
        // beside the ship's dial, one below the other
        let info = Rect::from_min_max(pos2(up.left(), r.bottom() - 62.0), r.max).shrink(4.0);
        (Rect::from_min_max(pos2(info.left(), info.top() - 56.0), pos2(info.right(), info.top() - 14.0)), info)
    } else {
        (Rect::from_min_size(low.min, vec2(half, low.height())), Rect::from_min_max(pos2(low.right() - half, low.top()), low.max))
    };
    if f.space {
        let w = glass(p, left, 8.0);
        let place = d.place();
        let names = place.as_ref().map(|p| p.names.clone()).unwrap_or_default();
        for (k, n) in names.iter().rev().take(2).rev().enumerate() {
            let y = w.top() + w.height() * (0.3 + 0.4 * k as f32);
            dots(p, pos2(w.left() + 12.0, y), Align2::LEFT_CENTER, n, (w.height() * 0.32).min(22.0), w.width() - 24.0, th.accent);
        }
    } else {
        heading_drum(p, left, f.heading);
    }

    // what the flight computer knows, in two columns
    let w = glass(p, right, 8.0).shrink2(vec2(10.0, 4.0));
    let mut cells: Vec<(String, Color32)> = Vec::new();
    if !f.space && !f.ground {
        cells.extend(f.altitude.map(|a| (format!("ALT {}", pages::distance(a as f64)), th.accent)));
        cells.push((pages::climb(f.climb), th.accent));
        cells.extend(f.radar.map(|a| (format!("RAD {}", pages::distance(a as f64)), th.accent)));
    }
    if let Some((g, max)) = f.g {
        cells.push((format!("{} G", pages::g_load(g)), th.accent));
        cells.push((format!("MAX {} G", pages::g_load(max)), th.accent));
    }
    if f.stall {
        cells.push((tr("STALL").into(), YELLOW));
    } else if f.landed {
        cells.push((tr("Landed").into(), th.accent));
    } else if let Some(air) = f.air {
        cells.push((pages::air(air), th.accent));
    }
    let rows = cells.len().div_ceil(2).max(2);
    let step = w.height() / rows as f32;
    let size = (step * 0.86).min(20.0);
    for (k, (text, col)) in cells.iter().take(rows * 2).enumerate() {
        let y = w.top() + ((k / 2) as f32 + 0.5) * step;
        let (at, align, width) = if k % 2 == 0 { (pos2(w.left(), y), Align2::LEFT_CENTER, w.width() * 0.57) } else { (pos2(w.right(), y), Align2::RIGHT_CENTER, w.width() * 0.4) };
        // too tight for readable type: the limit goes without its unit, the load beside it has one
        let text = text.strip_suffix(" G").filter(|_| text.starts_with("MAX") && fitted(p, text, size, width, matrix) < MIN_TEXT).unwrap_or(text);
        dots(p, at, align, text, size, width, *col);
    }
}

/// Tanks as names and numbers over rows of dots, so many side by side.
fn levels(p: &Painter, r: Rect, cols: usize, tanks: &[(&str, f32, Option<String>, bool)], th: &Theme) {
    let cell = vec2((r.width() + 14.0) / cols.max(1) as f32, r.height() / tanks.len().div_ceil(cols.max(1)).max(1) as f32);
    for (k, (name, v, _, held)) in tanks.iter().enumerate() {
        let x0 = r.left() + (k % cols) as f32 * cell.x;
        let (x1, top) = (x0 + cell.x - 14.0, r.top() + (k / cols) as f32 * cell.y);
        let col = if level_tone(*v) == Tone::Normal { th.accent } else { YELLOW };
        let y = top + cell.y * 0.36;
        dots(p, pos2(x0, y), Align2::LEFT_CENTER, tr(name), 15.0, (x1 - x0) * 0.54, th.accent.lerp_to_gamma(DARK, 0.28));
        dots(p, pos2(x1, y), Align2::RIGHT_CENTER, &format!("{:.0}", v * 100.0), 16.0, (x1 - x0) * 0.38, col);
        if *held {
            remembered(p, pos2(x0 + (x1 - x0) * 0.6, y), 4.5, col);
        }
        dot_row(p, x0, x1, top + cell.y - 3.0, *v, col);
    }
}

/// A level as a row of dots.
fn dot_row(p: &Painter, x0: f32, x1: f32, y: f32, v: f32, col: Color32) {
    let n = ((x1 - x0) / 6.5).max(1.0) as usize;
    for k in 0..n {
        let x = x0 + (k as f32 + 0.5) * (x1 - x0) / n as f32;
        p.circle_filled(pos2(x, y), 1.9, if v * n as f32 > k as f32 { col } else { rgb(0x263033) });
    }
}

/// The heading on a turning drum, darker towards both ends.
fn heading_drum(p: &Painter, r: Rect, heading: f32) {
    p.rect_filled(r.expand(4.0).translate(vec2(0.0, 1.0)), 12.0, Color32::WHITE.gamma_multiply(0.22));
    p.rect_filled(r.expand(4.0), 12.0, RIM);
    let stops = [(0.0, rgb(0x1B1C1A)), (0.28, rgb(0xD6D4C6)), (0.5, rgb(0xF6F4E8)), (0.72, rgb(0xD6D4C6)), (1.0, rgb(0x1B1C1A))];
    for pair in stops.windows(2) {
        let x = |k: f32| r.left() + r.width() * k;
        let part = Rect::from_min_max(pos2(x(pair[0].0), r.top()), pos2(x(pair[1].0), r.bottom()));
        p.add(Shape::gradient_rect(part, eframe::egui::Direction::LeftToRight, [pair[0].1, pair[1].1]));
    }
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    let px = r.width() / 90.0;
    let ink = rgb(0x14181A);
    let first = ((heading - 48.0) / 5.0).floor() as i32;
    for k in 0..21 {
        let deg = (first + k) * 5;
        let x = r.center().x + (deg as f32 - heading) * px;
        let long = deg % 30 == 0;
        let h = r.height() * if long { 0.26 } else if deg % 10 == 0 { 0.18 } else { 0.11 };
        p.line_segment([pos2(x, r.bottom() - h), pos2(x, r.bottom())], Stroke::new(if long { 2.4 } else { 1.3 }, ink));
        // no digits where the drum is too dark to read them
        if long && (x - r.center().x).abs() < r.width() * 0.36 {
            let name = if deg % 90 == 0 { heading_name(deg).to_owned() } else { format!("{:02}", deg.rem_euclid(360) / 10) };
            p.text(pos2(x, r.top() + r.height() * 0.38), Align2::CENTER_CENTER, name, display((r.height() * 0.4).min(27.0)), ink);
        }
    }
    p.line_segment([r.center_top(), r.center_bottom()], Stroke::new(3.0, rgb(0xE2371F)));
}

/// Riveted name plate, and jewel lamps for the systems without a switch.
fn nameplate_and_lamps(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let plate = Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(r.width() - 4.0, 76.0));
    metal(p, plate);
    rivet(p, plate.left_center() + vec2(14.0, 0.0));
    rivet(p, plate.right_center() - vec2(14.0, 0.0));
    let ink = rgb(0x15191B);
    let inner = plate.shrink2(vec2(30.0, 10.0));
    let hull = d.shields().and_then(|s| s.hull);
    if let Some((name, maker)) = d.vehicle() {
        let w = inner.width() - if hull.is_some() { 104.0 } else { 0.0 };
        text_in(p, inner.left_top() + vec2(0.0, 18.0), Align2::LEFT_CENTER, &name, 28.0, w, display, ink);
        text_in(p, inner.left_bottom() - vec2(0.0, 9.0), Align2::LEFT_CENTER, &maker, 15.5, w, font, ink);
    }
    if let Some(h) = hull {
        p.text(inner.right_top() + vec2(0.0, 18.0), Align2::RIGHT_CENTER, format!("{:.0} %", h * 100.0), display(28.0), if level_tone(h) == Tone::Normal { ink } else { rgb(0xA81C10) });
        p.text(inner.right_bottom() - vec2(0.0, 9.0), Align2::RIGHT_CENTER, tr("Hull"), font(15.5), ink);
    }
    if let Some(pw) = d.power() {
        let cell = r.width() / pw.lamps.len().max(1) as f32;
        let y = r.bottom() - 16.0;
        for (k, (name, on)) in pw.lamps.iter().enumerate() {
            let name = &parts::system_in(p, name, 15.5, cell - 34.0, font, str::to_owned);
            let g = p.layout_no_wrap(name.clone(), font(15.5), th.text);
            let w = g.size().x.min(cell - 34.0);
            let x = r.left() + (k as f32 + 0.5) * cell - (w + 26.0) / 2.0;
            if !on {
                p.rect_filled(Rect::from_min_max(pos2(x - 5.0, y - 13.0), pos2(x + w + 32.0, y + 13.0)), 5.0, th.off);
            }
            led(p, pos2(x + 8.0, y), 7.0, on.then_some(th.accent));
            text_in(p, pos2(x + 26.0, y), Align2::LEFT_CENTER, name, 15.5, cell - 34.0, font, if *on { th.text } else { Theme::over(th.off) });
        }
    }
}

/// Group number and countermeasures on drums, a jewel lamp for every gun.
fn armament(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(w) = d.weapons() else { return };
    let left = Rect::from_min_size(r.min, vec2(r.width() * 0.3, r.height()));
    let foot = (r.height() * 0.26).clamp(64.0, 96.0);
    p.text(left.left_top() + vec2(3.0, 10.0), Align2::LEFT_CENTER, tr("Group"), font(15.0), th.text);
    drums(p, Rect::from_min_max(left.min + vec2(4.0, 26.0), pos2(left.right() - 6.0, r.bottom() - foot - 14.0)), &format!("{:02}", w.group));
    let plate = Rect::from_min_max(pos2(left.left() + 1.0, r.bottom() - foot + 4.0), left.max - vec2(2.0, 6.0));
    metal(p, plate);
    let g = words_mid(p, &w.preset, 19.0, plate.size() - vec2(16.0, 10.0), display, rgb(0x15191B));
    p.galley(pos2(plate.center().x, plate.center().y - g.size().y / 2.0), g, rgb(0x15191B));

    let right = Rect::from_min_max(pos2(left.right() + 16.0, r.top()), r.max);
    let list = Rect::from_min_max(right.min, pos2(right.right(), right.bottom() - foot - 10.0));
    let shown = w.guns.len().min((list.height() / 28.0) as usize).max(1);
    let row = (list.height() / shown as f32).min(58.0);
    for (k, gun) in w.guns.iter().take(shown).enumerate() {
        let y = list.top() + (k as f32 + 0.5) * row;
        let loading = gun.powered && !gun.ready;
        let lamp = if loading { Some(YELLOW) } else { (gun.powered && gun.selected).then_some(th.accent) };
        led(p, pos2(list.left() + 12.0, y), 7.5, lamp);
        let word = tr(if !gun.powered { "Off" } else if loading { "Loading" } else { "Ready" });
        if list.width() < 300.0 {
            let w = list.width() - 32.0;
            text_in(p, pos2(list.left() + 32.0, y - 9.0), Align2::LEFT_CENTER, &gun.name, 15.0, w, if gun.selected { display } else { font }, th.text);
            text_in(p, pos2(list.left() + 32.0, y + 9.0), Align2::LEFT_CENTER, word, 14.0, w, font, th.text);
            continue;
        }
        let win = glass(p, Rect::from_center_size(pos2(list.right() - 50.0, y), vec2(92.0, (row - 14.0).min(30.0))), 4.0);
        dots(p, win.center(), Align2::CENTER_CENTER, word, win.height() * 0.66, win.width() - 8.0, if loading { YELLOW } else if gun.powered { th.accent } else { FAINT });
        text_in(p, pos2(list.left() + 32.0, y), Align2::LEFT_CENTER, &gun.name, 16.5, list.width() - 146.0, if gun.selected { display } else { font }, th.text);
        if k > 0 {
            let y = list.top() + k as f32 * row;
            p.line_segment([pos2(list.left(), y), pos2(list.right(), y)], Stroke::new(1.0, th.text.gamma_multiply(0.22)));
        }
    }
    let cell = right.width() / w.counters.len().max(1) as f32;
    for (k, (name, left)) in w.counters.iter().enumerate() {
        let c = Rect::from_min_size(pos2(right.left() + k as f32 * cell, right.bottom() - foot), vec2(cell, foot));
        let few = *left < 5;
        led(p, pos2(c.left() + 9.0, c.top() + 9.0), 4.5, few.then_some(YELLOW));
        text_in(p, pos2(c.left() + 22.0, c.top() + 9.0), Align2::LEFT_CENTER, tr(name), 15.0, c.width() - 30.0, font, th.text);
        let box_ = Rect::from_min_max(pos2(c.left() + 4.0, c.top() + 25.0), pos2(c.right() - 12.0, c.bottom() - 5.0));
        let text = format!("{left:03}");
        let w = (box_.height() * 0.72 * 3.0).min(box_.width());
        drums(p, Rect::from_min_size(box_.min, vec2(w, box_.height())), &text);
    }
}

/// Oscilloscope for the pulse, a glass tube for each of the body's reserves.
fn scope(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let vitals = d.vitals();
    let low = r.width() < 470.0;
    let split = if vitals.is_empty() { r.right() } else { r.left() + r.width() * if low { 0.5 } else { 0.58 } };
    let screen = Rect::from_min_max(r.min + vec2(5.0, 5.0), pos2(split - 5.0, r.bottom() - 5.0));
    let w = glass(p, screen, 16.0);
    let grid = th.accent.gamma_multiply(0.13);
    let step = w.width() / 10.0;
    for k in 1..10 {
        let x = w.left() + k as f32 * step;
        p.line_segment([pos2(x, w.top() + 4.0), pos2(x, w.bottom() - 4.0)], Stroke::new(1.0, grid));
    }
    let n = (w.height() / step) as usize;
    for k in 0..=n {
        let y = w.center().y + (k as f32 - n as f32 / 2.0) * step;
        p.line_segment([pos2(w.left() + 4.0, y), pos2(w.right() - 4.0, y)], Stroke::new(1.0, grid));
    }
    if let Some(pulse) = d.pulse() {
        let col = if pulse.high { rgb(0xFF6A5A) } else { th.accent };
        let size = (w.height() * 0.24).clamp(26.0, 52.0);
        let area = Rect::from_min_max(w.min + vec2(10.0, w.height() * 0.3), w.max - vec2(12.0, 14.0));
        let secs = area.width() as f64 / 95.0;
        let n = (area.width() / 3.0).max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let back = (n - i) as f64 / n as f64 * secs * pulse.rate;
                let v = heartbeat((pulse.phase - back).rem_euclid(1.0) as f32);
                pos2(area.left() + i as f32 / n as f32 * area.width(), area.bottom() - area.height() * (0.2 + 0.85 * v))
            })
            .collect();
        let last = pts[n];
        parts::trace(p, pts.clone(), 7.0, col.gamma_multiply(0.16));
        parts::trace(p, pts, 2.4, col);
        p.circle_filled(last, 7.0, col.gamma_multiply(0.3));
        p.circle_filled(last, 3.2, Color32::WHITE);
        dots(p, w.min + vec2(14.0, 6.0 + size * 0.5), Align2::LEFT_CENTER, &format!("{:.0}", pulse.bpm), size, w.width() * 0.4, col);
        p.text(pos2(w.right() - 14.0, w.top() + 16.0), Align2::RIGHT_CENTER, tr("Pulse, bpm"), font(13.5), LETTER);
        crate::paint::scrolling(p);
    }
    if low && !vitals.is_empty() {
        let w = glass(p, Rect::from_min_max(pos2(split + 8.0, r.top() + 5.0), r.max - vec2(5.0, 5.0)), 10.0).shrink2(vec2(11.0, 6.0));
        let step = w.height() / vitals.len() as f32;
        for (k, v) in vitals.iter().enumerate() {
            let y = w.top() + (k as f32 + 0.4) * step;
            let col = if level_tone(v.level) == Tone::Normal { th.accent } else { YELLOW };
            dots(p, pos2(w.left(), y), Align2::LEFT_CENTER, tr(v.name), 16.0, w.width() - 40.0, col);
            dots(p, pos2(w.right(), y), Align2::RIGHT_CENTER, &format!("{:.0}", v.level * 100.0), 18.0, 38.0, col);
            dot_row(p, w.left(), w.right(), w.top() + (k as f32 + 0.8) * step, v.level, col);
        }
        return;
    }
    let cell = (r.right() - split - 6.0) / vitals.len().max(1) as f32;
    for (k, v) in vitals.iter().enumerate() {
        let x = split + 6.0 + (k as f32 + 0.5) * cell;
        let size = 14.0;
        let body = Rect::from_center_size(pos2(x, r.center().y), vec2((cell * 0.46).clamp(12.0, 32.0), r.height() - 58.0));
        tube(p, body, v.level, th.accent);
        text_in(p, pos2(x, r.top() + 11.0), Align2::CENTER_CENTER, &format!("{:.0}", v.level * 100.0), size, cell, display, th.text);
        text_in(p, pos2(x, r.bottom() - 11.0), Align2::CENTER_CENTER, tr(v.name), size, cell - 4.0, font, th.text);
    }
}

fn log(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let w = glass(p, r.shrink(5.0), 9.0).shrink2(vec2(14.0, 10.0));
    let step = 31.0;
    let log = d.log((w.height() / step) as usize);
    if log.is_empty() {
        dots(p, w.left_top() + vec2(0.0, step / 2.0), Align2::LEFT_CENTER, tr("Nothing happened yet"), 20.0, w.width(), th.accent);
    }
    for (k, e) in log.iter().enumerate() {
        let y = w.top() + (k as f32 + 0.5) * step;
        let col = if e.notice { YELLOW } else { th.accent };
        dots(p, pos2(w.left() + 66.0, y), Align2::RIGHT_CENTER, &e.ago, 18.0, 66.0, th.accent.lerp_to_gamma(DARK, 0.28));
        let room = w.width() - 84.0;
        dots(p, pos2(w.left() + 84.0, y), Align2::LEFT_CENTER, &cut(p, &e.text, 20.0, room, matrix), 20.0, room, col);
    }
}

/// An engraved plate with the job, the countdown in large dots, a lamp per objective.
fn contract(p: &Painter, r: Rect, d: &Data, th: &Theme) {
    let Some(c) = d.contract() else { return };
    let ink = rgb(0x15191B);
    let plate = Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(r.width() - 4.0, r.height() * 0.28));
    metal(p, plate);
    for x in [plate.left() + 13.0, plate.right() - 13.0] {
        for y in [plate.top() + 13.0, plate.bottom() - 13.0] {
            rivet(p, pos2(x, y));
        }
    }
    let inner = plate.shrink2(vec2(30.0, 12.0));
    let (rows, size) = stacked(p, &c.title, (r.width() * 0.062).clamp(20.0, 38.0), vec2(inner.width(), inner.height() - 24.0), 1.08);
    let top = inner.top() + (inner.height() - 24.0 - rows.len() as f32 * size * 1.08).max(0.0) * 0.3;
    for (k, row) in rows.iter().enumerate() {
        based(p, inner.left(), top + (k as f32 + 0.86) * size * 1.08, -1, row, size, inner.width(), display, ink);
    }
    text_in(p, inner.left_bottom() - vec2(0.0, 8.0), Align2::LEFT_CENTER, &c.giver, 16.0, inner.width(), font, ink);

    let foot = if c.total > 0 { 64.0 } else { 0.0 };
    let name = |y: f32, text: &str| p.text(pos2(r.left() + 4.0, y), Align2::LEFT_CENTER, tr(text), font(15.0), th.text);
    let (mut y, end) = (plate.bottom() + 24.0, r.bottom() - foot);
    let todo = if c.objective.is_empty() { 0.0 } else { ((end - y) * 0.36).clamp(58.0, 120.0) };
    if let Some((left, tone)) = c.time_left() {
        name(y, "Time left");
        let w = glass(p, Rect::from_min_max(pos2(r.left() + 5.0, y + 16.0), pos2(r.right() - 5.0, end - todo - 14.0)), 9.0);
        let col = if tone == Tone::Accent { th.accent } else if tone == Tone::Alert { rgb(0xFF6A5A) } else { YELLOW };
        dots(p, w.center(), Align2::CENTER_CENTER, &left, w.height() * 0.86, w.width() - 24.0, col);
        y = w.bottom() + 22.0;
    }
    if todo > 0.0 {
        name(y, "Objective");
        let w = glass(p, Rect::from_min_max(pos2(r.left() + 5.0, y + 16.0), pos2(r.right() - 5.0, end - 10.0)), 9.0).shrink2(vec2(14.0, 4.0));
        let g = words(p, &c.objective, 24.0, w.size(), matrix, th.accent);
        p.galley(pos2(w.left(), w.center().y - g.size().y / 2.0), g.clone(), th.accent);
        p.galley(pos2(w.left() + 0.6, w.center().y - g.size().y / 2.0), g, th.accent);
    }
    if foot > 0.0 {
        let n = c.total.min(16);
        name(r.bottom() - foot + 14.0, "Objectives");
        p.text(pos2(r.right() - 4.0, r.bottom() - foot + 14.0), Align2::RIGHT_CENTER, format!("{}/{}", c.done, c.total), display(16.0), th.text);
        let step = ((r.width() - 20.0) / n as f32).min(44.0);
        for k in 0..n {
            let done = k * c.total < c.done * n;
            led(p, pos2(r.left() + 16.0 + k as f32 * step, r.bottom() - 18.0), 9.0, done.then_some(th.accent));
        }
    }
}

fn mission_card(p: &Painter, t: &TileView, d: &Data, th: &Theme) {
    let r = t.rect;
    let Some(c) = d.contract() else { return };
    let w = glass(p, r.shrink(4.0), 8.0);
    p.rect_filled(w, 6.0, th.accent.gamma_multiply(t.felt()));
    let w = w.shrink2(vec2(12.0, 5.0));
    let right = (w.width() * 0.28).min(140.0);
    let (y1, y2) = (w.top() + w.height() * 0.27, w.top() + w.height() * 0.75);
    let size = (w.height() * 0.42).min(23.0);
    if let Some((left, tone)) = c.time_left() {
        let col = if tone == Tone::Accent { th.accent } else if tone == Tone::Alert { rgb(0xFF6A5A) } else { YELLOW };
        dots(p, pos2(w.right(), y1), Align2::RIGHT_CENTER, &left, size * 1.15, right, col);
    }
    if c.total > 0 {
        dots(p, pos2(w.right(), y2), Align2::RIGHT_CENTER, &format!("{}/{}", c.done, c.total), size, right, th.accent);
    }
    dots(p, pos2(w.left(), y1), Align2::LEFT_CENTER, &c.title, size, w.width() - right - 12.0, th.accent);
    dots(p, pos2(w.left(), y2), Align2::LEFT_CENTER, &c.objective, size * 0.92, w.width() - right - 12.0, th.accent.lerp_to_gamma(DARK, 0.28));
}
