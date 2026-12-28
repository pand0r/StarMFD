//! The SCAN page: the game's keys in one row, and below them a calculator that tells what a signature
//! on the ship's scanner may be (`signature.rs`). The player types the number, here or on the PC's
//! keyboard: the game tells no program what it scans.

use eframe::egui::Align2;

use super::browse::{percent_of, PLACES_MAX};
use super::*;
use crate::blueprints::{Groups, Material};
use crate::signature::{hits, here, nearest, signals, Here, Hit, Signal, DIGITS, PINS};
use crate::tiles::TileView;

/// The number typed so far, the material looked at, and what the player looks for. One for all panels.
#[derive(Default)]
pub struct Scan {
    /// What is in front; else the page has the game's keys large, and a button for each tool.
    tool: Option<Tool>,
    /// Digits of a signature, or in the finder letters of a name (only from a keyboard).
    typed: String,
    /// The finder shows only what is got this way.
    method: Option<&'static str>,
    open: Option<Open>,
    /// Names in the catalogue; shared by all devices.
    pub pins: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    /// What a number on the scanner may be.
    Signature,
    /// Where a material is found.
    Finder,
}

/// Names, no indices: another catalogue may take the place of this one.
#[derive(Clone, Debug, PartialEq)]
enum Open {
    One(&'static str),
    /// All that read the same: signature and method.
    Same(u32, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Show(Option<Tool>),
    Digit(char),
    Letter(char),
    Method(Option<&'static str>),
    Back,
    Clear,
    Open(Open),
    Close,
    Pin(&'static str),
    Near(bool),
    ThisSystem(bool),
}

/// One line of the list.
struct Row {
    title: String,
    sub: String,
    number: String,
    /// Digits of `number` that are typed already.
    typed: usize,
    strong: bool,
    /// What it pins, and whether that is pinned.
    pin: Option<(&'static str, bool)>,
    open: Open,
}

const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "C", "0", "⌫"];
const MINED: [&str; 3] = ["By ship", "By vehicle", "By hand"];
const LETTERS: usize = 20;
const ROW_H: f32 = 56.0;
const LINE_H: f32 = 26.0;

impl Scan {
    pub fn pinned(pins: Vec<String>) -> Self {
        Self { pins, ..Default::default() }
    }

    pub fn signals(&self) -> Vec<Signal> {
        signals(catalogue())
    }

    fn apply(&mut self, act: &Act) {
        if matches!(act, Act::Digit(_)) && self.tool != Some(Tool::Signature) {
            self.apply(&Act::Show(Some(Tool::Signature)));
        }
        match act {
            // the next scan is another number
            Act::Show(tool) => *self = Self { tool: *tool, pins: std::mem::take(&mut self.pins), ..Default::default() },
            // no signature begins with 0
            Act::Digit(d) if self.typed.len() < DIGITS && (*d != '0' || !self.typed.is_empty()) => self.typed.push(*d),
            Act::Letter(c) if self.typed.chars().count() < LETTERS => self.typed.push(*c),
            Act::Method(m) => self.method = *m,
            Act::Back => drop(self.typed.pop()),
            Act::Clear => self.typed.clear(),
            Act::Open(o) => self.open = Some(o.clone()),
            Act::Close => self.open = None,
            Act::Pin(name) => match self.pins.iter().position(|p| p == name) {
                Some(i) => drop(self.pins.remove(i)),
                None => {
                    self.pins.push(name.to_string());
                    // the oldest makes room
                    let over = self.pins.len().saturating_sub(PINS);
                    self.pins.drain(..over);
                }
            },
            Act::Digit(_) | Act::Letter(_) | Act::Near(_) | Act::ThisSystem(_) => {}
        }
        if matches!(act, Act::Digit(_) | Act::Letter(_) | Act::Back | Act::Clear) {
            self.open = None;
        }
        // a pin was tapped
        if self.open.is_some() {
            self.tool.get_or_insert(Tool::Finder);
        }
    }

    /// What the PC's keyboard typed; letters only for the finder. It is taken out, so a second panel does not count it again.
    fn typed_keys(&self, ctx: &egui::Context) -> Vec<Act> {
        let letters = self.tool == Some(Tool::Finder);
        let mut acts = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Text(t) if t.chars().all(|c| c.is_ascii_digit()) => {
                    acts.extend(t.chars().map(Act::Digit));
                    false
                }
                egui::Event::Text(t) if letters && t.chars().all(|c| c.is_alphabetic() || c == ' ') => {
                    acts.extend(t.chars().map(Act::Letter));
                    false
                }
                egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => {
                    acts.push(Act::Back);
                    false
                }
                egui::Event::Key { key: egui::Key::Delete, pressed: true, .. } => {
                    acts.push(Act::Clear);
                    false
                }
                _ => true,
            })
        });
        acts
    }
}

/// "3 × Copper"
fn title(s: &Signal, n: u32) -> String {
    format!("{n} × {}", name(s))
}

fn name(s: &Signal) -> &'static str {
    tr(match (s.names.as_slice(), s.method) {
        ([one], _) => one,
        (_, "By hand") => "Hand mining",
        (_, "By vehicle") => "Vehicle mining",
        (_, "Harvested") => "Plants",
        _ => "Several materials",
    })
}

fn how(s: &Signal) -> String {
    match s.names.as_slice() {
        [_] => tr(if s.method.is_empty() { "Salvage" } else { s.method }).into(),
        // more would be too small to read; a tap lists them
        [a, b, _, _, _, ..] => format!("{a}, {b} + {}", s.names.len() - 2),
        all => all.join(", "),
    }
}

/// How a material is got.
fn source(material: &str) -> String {
    let method = catalogue().materials.iter().find(|m| m.name == material).map_or("", |m| m.method);
    tr(if method.is_empty() { "Other" } else { method }).into()
}

fn open(s: &Signal) -> Open {
    if let [one] = s.names[..] { Open::One(one) } else { Open::Same(s.one, s.method) }
}

/// "3 to 5", "1"
fn usual(g: Groups) -> String {
    let (a, b) = g.usual;
    if a == b { a.to_string() } else { format!("{a} {} {b}", tr("to")) }
}

/// The groups of one material, not of all that read the same. None where the game does not tell them.
fn groups(s: &Signal, material: &str) -> Option<Groups> {
    let own = catalogue().materials.iter().find(|m| m.name == material).map_or(s.groups, |m| m.groups);
    (own.most > 1).then_some(own)
}

/// The numbers to look out for: the usual groups, at most `n` of them.
fn ladder(s: &Signal, material: &str, n: u32) -> Vec<u32> {
    let (a, b) = groups(s, material).map_or((1, n), |g| g.usual);
    (a..=b).take(n as usize).map(|k| k * s.one).collect()
}

impl App {
    /// A pressable plate in the skin's style. Returns the press and the colour for what stands on it.
    fn scan_plate(&self, ui: &Ui, th: &Theme, r: Rect, id: egui::Id, strong: bool, label: &str) -> (bool, Color32) {
        let resp = ui.interact(r, id, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let press = ui.ctx().animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.12);
        self.skin.button(ui.painter(), r, strong, resp.hovered(), press, th);
        // the release that ends a page flick is no press
        (resp.clicked() && !self.deck.flicked(ui.input(|i| i.time)), if strong { self.skin.strong_ink(th) } else { th.text })
    }

    /// The game's keys in two columns, the pins, and a button for each tool.
    #[allow(clippy::too_many_arguments)]
    fn scan_closed(&self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, room: Rect, acts: &mut Vec<Act>) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let ctx = ui.ctx().clone();
        let data = Data::new(f, &ctx, &self.monitor, now, dim);
        let gap = th.gap.max(5.0);
        ui.spacing_mut().item_spacing = vec2(0.0, gap);
        let signals = self.scan.signals();
        let tiles = self.deck.tiles(&self.session, PageId::Scanning, f, self.skin.power_panel());
        if tiles.is_empty() {
            // says why there are none
            self.page(ui, PageId::Scanning, th, frame, dim, now, room.height());
        }
        let w = (room.width() - gap) / 2.0;
        let h = ((room.height() - 2.0 * (ROW_H + gap)) / tiles.len().div_ceil(2).max(1) as f32 - gap).clamp(72.0, 170.0);
        for pair in tiles.chunks(2) {
            let (row, _) = ui.allocate_exact_size(vec2(room.width(), h), Sense::hover());
            for (k, t) in pair.iter().enumerate() {
                let r = Rect::from_min_size(row.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, h));
                let view = self.deck.view(&self.session, ui, t, r, h, None, f, now);
                self.skin.tile(ui.painter(), &view, &data, th);
            }
            self.shown.borrow_mut().rows.push(row.top());
        }
        // not before the game's data are read
        if signals.is_empty() {
            self.scan_note(ui, th, tr(catalogue().note));
            return;
        }
        if !self.pinned(&signals).is_empty() {
            let (row, _) = ui.allocate_exact_size(vec2(room.width(), ROW_H), Sense::hover());
            self.scan_pins(ui, th, &signals, &[], row, acts);
        }
        let (row, _) = ui.allocate_exact_size(vec2(room.width(), ROW_H), Sense::hover());
        for (k, (tool, label)) in [(Tool::Signature, "Signature scanner"), (Tool::Finder, "Find materials")].into_iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, ROW_H));
            let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with(label), false, tr(label));
            text_in(ui.painter(), r.center(), Align2::CENTER_CENTER, &th.word(tr(label)), self.skin.type_size() + 4.0, w - 20.0, FontId::proportional, ink);
            if tapped {
                acts.push(Act::Show(Some(tool)));
            }
        }
    }

    /// The pins this catalogue knows, and what the scanner shows of each. Not everything reads there.
    fn pinned<'a>(&self, signals: &'a [Signal]) -> Vec<(&'static str, Option<&'a Signal>)> {
        let of = |p: &String| {
            let read = signals.iter().find_map(|s| Some((*s.names.iter().find(|n| **n == p)?, Some(s))));
            read.or_else(|| catalogue().materials.iter().find(|m| m.name == p).map(|m| (m.name, None)))
        };
        self.scan.pins.iter().filter_map(of).collect()
    }

    /// What the player looks for, with the numbers to look out for. False without a pin.
    fn scan_pins(&self, ui: &mut Ui, th: &Theme, signals: &[Signal], found: &[Hit], row: Rect, acts: &mut Vec<Act>) -> bool {
        let pinned = self.pinned(signals);
        let gap = th.gap.max(5.0);
        let size = self.skin.type_size() + 2.0;
        let typed = self.scan.typed.as_str();
        let w = (row.width() + gap) / pinned.len() as f32 - gap;
        for (k, (what, s)) in pinned.iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, ROW_H));
            let hit = found.iter().any(|h| h.sum.to_string() == typed && Some(&signals[h.signal]) == *s);
            let id = ui.scope_id().with(("pin", k));
            let (body, off_r) = r.split_left_right_at_x(r.right() - 40.0);
            let (tapped, ink) = self.scan_plate(ui, th, r, id, hit, tr(what));
            let off = ui.interact(off_r, id.with("off"), Sense::click());
            off.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {}", tr("Unpin"), tr(what))));
            cross(ui.painter(), off_r.center(), 5.5, ink);
            let left = body.left() + 10.0;
            text_in(ui.painter(), pos2(left, r.top() + ROW_H * 0.32), Align2::LEFT_CENTER, tr(what), size, body.width() - 12.0, FontId::proportional, ink);
            let numbers = match s {
                Some(s) => ladder(s, what, if w < 170.0 { 2 } else { 3 }).iter().map(u32::to_string).collect::<Vec<_>>().join(" · "),
                None => source(what),
            };
            text_in(ui.painter(), pos2(left, r.top() + ROW_H * 0.7), Align2::LEFT_CENTER, &numbers, size, body.width() - 12.0, FontId::proportional, ink);
            if off.clicked() {
                acts.push(Act::Pin(what));
            } else if tapped {
                acts.push(Act::Open(Open::One(what)));
            }
        }
        !pinned.is_empty()
    }

    /// The whole page; it fits its room and scrolls only inside the list.
    pub(super) fn scanner(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, room: Rect) {
        const LEAST: f32 = 470.0;
        let mut acts = if self.scan.signals().is_empty() { Vec::new() } else { self.scan.typed_keys(ui.ctx()) };
        if self.scan.tool.is_none() {
            egui::ScrollArea::vertical().id_salt("scan_closed").show(ui, |ui| self.scan_closed(ui, th, frame, dim, now, room, &mut acts));
        } else if room.height() < LEAST {
            egui::ScrollArea::vertical().id_salt("scan").show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(room.width(), LEAST), Sense::hover());
                self.scan_page(ui, th, frame, dim, now, r, &mut acts);
            });
        } else {
            self.scan_page(ui, th, frame, dim, now, room, &mut acts);
        }
        for act in &acts {
            self.scan.apply(act);
            match act {
                Act::Near(on) => self.order.near = *on,
                Act::ThisSystem(on) => self.order.this_system = *on,
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_page(&self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, room: Rect, acts: &mut Vec<Act>) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let ctx = ui.ctx().clone();
        let data = Data::new(f, &ctx, &self.monitor, now, dim);
        let gap = th.gap.max(5.0);
        let narrow = room.width() < 440.0;
        let signals = self.scan.signals();
        let typed = self.scan.typed.as_str();
        let found = hits(&signals, typed, &self.scan.pins);
        let mut y = room.top();

        // the game's own keys in one row
        let tiles = self.deck.tiles(&self.session, PageId::Scanning, f, self.skin.power_panel());
        if !tiles.is_empty() {
            let (w, h) = ((room.width() + gap) / tiles.len() as f32 - gap, 54.0);
            for (k, t) in tiles.iter().enumerate() {
                let r = Rect::from_min_size(pos2(room.left() + k as f32 * (w + gap), y), vec2(w, h));
                let view = self.deck.view(&self.session, ui, t, r, h, None, f, now);
                self.skin.tile(ui.painter(), &view, &data, th);
            }
            y += h + gap;
        }

        if self.scan_pins(ui, th, &signals, &found, Rect::from_min_size(pos2(room.left(), y), vec2(room.width(), ROW_H)), acts) {
            y += ROW_H + gap;
        }

        if self.scan.tool == Some(Tool::Finder) {
            self.scan_finder(ui, th, &data, f, &signals, room.with_min_y(y), acts);
            return;
        }

        // beside each other, or on a narrow panel the list between number and keys
        let rest = room.with_min_y(y);
        let (show, keys, list) = if narrow {
            let keys_h = (rest.height() * 0.42).clamp(150.0, 230.0);
            let show = rest.with_max_y(y + 58.0);
            let keys = rest.with_min_y(rest.bottom() - keys_h);
            (show, keys, Rect::from_min_max(pos2(rest.left(), show.bottom() + gap), pos2(rest.right(), keys.top() - gap)))
        } else {
            let w = (rest.width() * 0.43).min(330.0);
            let show = Rect::from_min_size(rest.min, vec2(w, 84.0));
            (show, Rect::from_min_max(pos2(rest.left(), show.bottom() + gap), pos2(show.right(), rest.bottom())), rest.with_min_x(show.right() + gap))
        };
        let (show, close) = show.split_left_right_at_x(show.right() - 52.0);
        let show = show.with_max_x(show.right() - gap);
        self.scan_close(ui, th, close, acts);
        let mut card = TileView::card(show, ui.scope_id().with("typed"), tr("Signature").into(), if typed.is_empty() { "–".into() } else { typed.into() }, false, false);
        // a figure like those of the instruments, not a name
        card.card = false;
        self.skin.tile(ui.painter(), &card, &data, th);
        let key = (keys.size() + vec2(gap, gap)) / vec2(3.0, 4.0) - vec2(gap, gap);
        // never taller than wide
        let key = vec2(key.x, key.y.min(key.x));
        for (k, text) in KEYS.into_iter().enumerate() {
            let r = Rect::from_min_size(keys.min + vec2((k % 3) as f32, (k / 3) as f32) * (key + vec2(gap, gap)), key);
            let (label, act) = match text {
                "C" => (tr("Clear"), Act::Clear),
                "⌫" => (tr("Delete the last digit"), Act::Back),
                d => (d, Act::Digit(d.chars().next().unwrap_or('0'))),
            };
            let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with(("key", k)), false, label);
            if text == "⌫" {
                erase(ui.painter(), r.center(), (key.min_elem() * 0.42).min(30.0), ink);
            } else {
                ui.painter().text(r.center(), Align2::CENTER_CENTER, text, display((key.y * 0.42).clamp(16.0, 30.0)), ink);
            }
            if tapped {
                acts.push(act);
            }
            self.shown.borrow_mut().rows.push(r.top());
        }

        self.scan_scroll(ui, th, list, |ui| match &self.scan.open {
            Some(o) => self.scan_open(ui, th, &data, f, &signals, o, acts),
            None => self.scan_list(ui, th, &data, f, &signals, &found, acts),
        });
    }

    fn scan_close(&self, ui: &Ui, th: &Theme, r: Rect, acts: &mut Vec<Act>) {
        let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with("close"), false, tr("Close"));
        cross(ui.painter(), r.center(), 8.0, ink);
        if tapped {
            acts.push(Act::Show(None));
        }
    }

    /// A list in its own room; another number or material begins at its top.
    fn scan_scroll(&self, ui: &mut Ui, th: &Theme, room: Rect, add: impl FnOnce(&mut Ui)) {
        ui.scope_builder(UiBuilder::new().max_rect(room).id_salt("list"), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(room));
            ui.spacing_mut().item_spacing = vec2(0.0, th.gap.max(5.0));
            let salt = (self.scan.tool == Some(Tool::Finder), &self.scan.typed, self.scan.method, format!("{:?}", self.scan.open));
            let out = egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, add);
            let below = out.content_size.y - out.inner_rect.height() - out.state.clamped_offset().y;
            scroll_hint(ui.painter(), room, th, out.state.clamped_offset().y > 1.0, below > 1.0);
        });
    }

    /// Every material: how it is got narrows the list, on the PC also letters of the name.
    #[allow(clippy::too_many_arguments)]
    fn scan_finder(&self, ui: &mut Ui, th: &Theme, data: &Data, f: &Frame, signals: &[Signal], room: Rect, acts: &mut Vec<Act>) {
        let gap = th.gap.max(5.0);
        let size = self.skin.type_size() + 1.0;
        let c = catalogue();
        let (top, list) = room.split_top_bottom_at_y(room.top() + 48.0);
        let (chips, close) = top.split_left_right_at_x(top.right() - 52.0);
        self.scan_close(ui, th, close, acts);
        // what grows, is loot or goods is too little for a key each
        let is = |m: &Material, method: &str| if method == "Other" { !MINED.contains(&m.method) } else { m.method == method };
        let methods: Vec<&'static str> = MINED.into_iter().chain(["Other"]).filter(|m| c.materials.iter().any(|x| is(x, m))).collect();
        let w = chips.width() / methods.len().max(1) as f32 - gap;
        for (k, m) in methods.into_iter().enumerate() {
            let r = Rect::from_min_size(chips.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, chips.height()));
            let on = self.scan.method == Some(m);
            let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with(m), on, tr(m));
            // four of them have no room for "By vehicle"
            let short = tr(match m {
                "By ship" => "Ship",
                "By vehicle" => "Vehicle",
                "By hand" => "Hand",
                m => m,
            });
            text_in(ui.painter(), r.center(), Align2::CENTER_CENTER, short, size, w - 12.0, FontId::proportional, ink);
            if tapped {
                acts.push(Act::Method((!on).then_some(m)));
            }
        }
        self.scan_scroll(ui, th, list.with_min_y(list.top() + gap), |ui| {
            if let Some(o) = &self.scan.open {
                return self.scan_open(ui, th, data, f, signals, o, acts);
            }
            let here = here(f, c);
            self.scan_ways(ui, th, here.as_ref(), acts);
            let typed = self.scan.typed.to_lowercase();
            let mut found: Vec<&Material> = c.materials.iter().filter(|m| self.scan.method.is_none_or(|x| is(m, x)) && tr(m.name).to_lowercase().contains(&typed)).collect();
            found.sort_by_key(|m| tr(m.name));
            if !typed.is_empty() {
                self.scan_line(ui, th, &format!("“{typed}”"), &found.len().to_string());
            }
            let cols = if ui.available_width() > 500.0 { 2 } else { 1 };
            let w = (ui.available_width() + gap) / cols as f32 - gap;
            for pair in found.chunks(cols) {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                for (k, m) in pair.iter().enumerate() {
                    let place = Here::sort(here.as_ref(), &m.places, self.order.near, self.order.this_system).first().map(|p| p.with_share(tr(p.name)));
                    let row = Row {
                        title: tr(m.name).into(),
                        sub: place.unwrap_or_else(|| if m.places.is_empty() { source(m.name) } else { tr("Not found in this system").into() }),
                        number: m.signature.map(|n| n.to_string()).unwrap_or_default(),
                        typed: 0,
                        strong: false,
                        pin: Some((m.name, self.scan.pins.iter().any(|p| p == m.name))),
                        open: Open::One(m.name),
                    };
                    self.scan_row_in(ui, th, Rect::from_min_size(r.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, ROW_H)), &row, acts);
                }
            }
        });
    }

    /// What the number may be; without one every material, to pin it.
    #[allow(clippy::too_many_arguments)]
    fn scan_list(&self, ui: &mut Ui, th: &Theme, data: &Data, f: &Frame, signals: &[Signal], found: &[Hit], acts: &mut Vec<Act>) {
        let typed = self.scan.typed.as_str();
        let pinned = |n: &str| self.scan.pins.iter().any(|p| p == n);
        let row = |h: &Hit| {
            let s = &signals[h.signal];
            let number = h.sum.to_string();
            // several names fill the line, and wherever they are any number is as good as another
            let odd = if h.usual || s.names.len() > 1 { String::new() } else { format!(" · {}", tr("unusual number")) };
            let strong = number == typed;
            Row { title: title(s, h.n), sub: how(s) + &odd, typed: if strong || !number.starts_with(typed) { 0 } else { typed.len() }, strong, number, pin: if let [one] = s.names[..] { Some((one, h.pinned)) } else { None }, open: open(s) }
        };
        if typed.is_empty() {
            self.scan_line(ui, th, tr("Type a number or pin a material"), "");
            let mut all: Vec<(&'static str, &Signal)> = signals.iter().flat_map(|s| s.names.iter().map(move |n| (*n, s))).collect();
            all.sort_by_key(|x| tr(x.0));
            for (n, s) in all {
                let sub = tr(if s.method.is_empty() { "Salvage" } else { s.method }).into();
                self.scan_row(ui, th, &Row { title: tr(n).into(), sub, number: s.one.to_string(), typed: 0, strong: false, pin: Some((n, pinned(n))), open: Open::One(n) }, acts);
            }
            return;
        }
        if found.is_empty() {
            self.scan_line(ui, th, tr("No known signature"), "");
            self.scan_note(ui, th, tr("Ships and some other things have none of their own. The closest are:"));
            nearest(signals, typed).iter().for_each(|h| self.scan_row(ui, th, &row(h), acts));
            return;
        }
        let exact = found[0].sum.to_string() == typed;
        match (exact, found.len()) {
            (true, 1) => self.scan_line(ui, th, tr("Fits exactly"), ""),
            (true, _) => self.scan_line(ui, th, tr("Several fit exactly"), ""),
            (false, n) => self.scan_line(ui, th, tr("May become"), &format!("{n} {}", tr("possible"))),
        }
        found.iter().for_each(|h| self.scan_row(ui, th, &row(h), acts));
        if let ([h], true) = (found, exact) {
            if let [one] = signals[h.signal].names[..] {
                self.scan_places(ui, th, data, f, one, acts);
            }
        }
    }

    /// One material, or those that read the same.
    #[allow(clippy::too_many_arguments)]
    fn scan_open(&self, ui: &mut Ui, th: &Theme, data: &Data, f: &Frame, signals: &[Signal], o: &Open, acts: &mut Vec<Act>) {
        let size = self.skin.type_size() + 2.0;
        let (mut r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        if let Open::One(n) = o {
            let spot = r.with_min_x(r.right() - 52.0);
            r.max.x = spot.left() - ui.spacing().item_spacing.y;
            let on = self.scan.pins.iter().any(|p| p == n);
            let (tapped, ink) = self.scan_plate(ui, th, spot, ui.scope_id().with("pin"), on, &format!("{}: {}", tr(if on { "Unpin" } else { "Pin" }), tr(n)));
            pin(ui.painter(), spot.center(), on, ink);
            if tapped {
                acts.push(Act::Pin(n));
            }
        }
        let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with("back"), false, tr("Back to the list"));
        text_in(ui.painter(), r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, &format!("‹ {}", tr("Back to the list")), size, r.width() - 24.0, FontId::proportional, ink);
        if tapped {
            acts.push(Act::Close);
        }
        let find = |s: &&Signal| match o {
            Open::One(n) => s.names.contains(n),
            Open::Same(one, method) => (s.one, s.method) == (*one, *method),
        };
        let Some(s) = signals.iter().find(find) else {
            // nothing the scanner shows; or gone with another catalogue
            if let Open::One(n) = o {
                self.scan_line(ui, th, tr(n), "");
                self.scan_note(ui, th, &source(n));
                self.scan_places(ui, th, data, f, n, acts);
            }
            return;
        };
        let what = if let Open::One(n) = o { tr(n) } else { name(s) };
        self.scan_line(ui, th, what, &s.one.to_string());
        let groups = if let Open::One(n) = o { groups(s, n) } else { Some(s.groups) };
        if let Some(g) = groups {
            self.scan_note(ui, th, &format!("{} {} {}", tr("Usually"), usual(g), tr("together")));
        }
        let groups = groups.unwrap_or(Groups { usual: (1, 3), most: 3 });
        // the first numbers, and those of the usual groups
        let (from, to) = groups.usual;
        let mut ns: Vec<u32> = if groups.most <= 6 { (1..=groups.most).collect() } else { vec![1, 2, 3, from, (from + to) / 2, to] };
        ns.sort_unstable();
        ns.dedup();
        let cols = if ui.available_width() < 260.0 { 2 } else { 3 };
        let w = ui.available_width() / cols as f32;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ns.len().div_ceil(cols) as f32 * 24.0), Sense::hover());
        for (k, n) in ns.iter().enumerate() {
            let at = r.min + vec2((k % cols) as f32 * w + 4.0, (k / cols) as f32 * 24.0 + 12.0);
            let sum = (n * s.one).to_string();
            text_in(ui.painter(), at, Align2::LEFT_CENTER, &format!("{n}× {sum}"), size, w - 10.0, FontId::proportional, th.ink);
            if sum == self.scan.typed {
                ui.painter().hline(at.x..=at.x + w * 0.6, at.y + 11.0, Stroke::new(2.0, th.ink));
            }
        }
        match o {
            Open::One(n) => self.scan_places(ui, th, data, f, n, acts),
            Open::Same(..) => {
                self.scan_line(ui, th, tr("They read the same"), "");
                for n in &s.names {
                    let pinned = self.scan.pins.iter().any(|p| p == n);
                    self.scan_row(ui, th, &Row { title: tr(n).into(), sub: tr(s.method).into(), number: s.one.to_string(), typed: 0, strong: false, pin: Some((n, pinned)), open: Open::One(n) }, acts);
                }
            }
        }
    }

    /// The order of the places and the own system only; without a word while the game does not tell where the player is.
    fn scan_ways(&self, ui: &mut Ui, th: &Theme, here: Option<&Here>, acts: &mut Vec<Act>) {
        let Some(h) = here else { return };
        let gap = ui.spacing().item_spacing.y;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let w = (r.width() - gap) / 2.0;
        let chips = [("near", tr("Nearest first").to_string(), self.order.near, Act::Near(!self.order.near)), ("only", format!("{} {}", tr("Only"), h.system), self.order.this_system, Act::ThisSystem(!self.order.this_system))];
        for (k, (id, label, on, act)) in chips.into_iter().enumerate() {
            let r = Rect::from_min_size(r.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, r.height()));
            let (tapped, ink) = self.scan_plate(ui, th, r, ui.scope_id().with(id), on, &label);
            text_in(ui.painter(), r.center(), Align2::CENTER_CENTER, &label, self.skin.type_size() + 1.0, w - 16.0, FontId::proportional, ink);
            if tapped {
                acts.push(act);
            }
        }
    }

    /// Where a material is found, in the order the player chose.
    fn scan_places(&self, ui: &mut Ui, th: &Theme, data: &Data, f: &Frame, material: &str, acts: &mut Vec<Act>) {
        let c = catalogue();
        let Some(m) = c.materials.iter().find(|m| m.name == material) else { return };
        if m.places.is_empty() {
            self.scan_line(ui, th, tr("No places known"), "");
            return;
        }
        self.scan_line(ui, th, tr("Where to find it"), "");
        if m.places.iter().any(|p| p.share.is_some()) {
            self.scan_note(ui, th, tr("share of the deposits there"));
        }
        let here = here(f, c);
        let gap = ui.spacing().item_spacing.y;
        self.scan_ways(ui, th, here.as_ref(), acts);
        let places = Here::sort(here.as_ref(), &m.places, self.order.near, self.order.this_system);
        if places.is_empty() {
            self.scan_note(ui, th, tr("Not found in this system"));
        }
        let cols = if ui.available_width() > 420.0 { 2 } else { 1 };
        let w = (ui.available_width() + gap) / cols as f32 - gap;
        for (row, pair) in places.iter().take(PLACES_MAX).collect::<Vec<_>>().chunks(cols).enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
            if !ui.is_rect_visible(r) {
                continue;
            }
            for (k, p) in pair.iter().enumerate() {
                let r = Rect::from_min_size(r.min + vec2(k as f32 * (w + gap), 0.0), vec2(w, ROW_H));
                let t = TileView::card(r, ui.scope_id().with(("place", row, k)), percent_of(p), tr(p.name).into(), false, false);
                self.skin.tile(ui.painter(), &t, data, th);
            }
        }
    }

    /// A heading, with something small at its right end.
    fn scan_line(&self, ui: &mut Ui, th: &Theme, text: &str, right: &str) {
        let size = self.skin.type_size() + 2.0;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE_H), Sense::hover());
        let mut w = 0.0;
        if !right.is_empty() {
            let g = ui.painter().layout_no_wrap(right.to_string(), FontId::proportional(size - 1.0), th.ink);
            w = g.size().x + 12.0;
            ui.painter().galley(pos2(r.right() - g.size().x - 4.0, r.center().y - g.size().y / 2.0), g, th.ink);
        }
        text_in(ui.painter(), pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, &th.word(text), size, r.width() - w - 8.0, FontId::proportional, th.ink);
    }

    fn scan_note(&self, ui: &mut Ui, th: &Theme, text: &str) {
        let g = ui.painter().layout(text.to_string(), FontId::proportional(self.skin.type_size()), th.ink, ui.available_width() - 8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
        ui.painter().galley(r.min + vec2(4.0, 0.0), g, th.ink);
    }

    fn scan_row(&self, ui: &mut Ui, th: &Theme, row: &Row, acts: &mut Vec<Act>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        if ui.is_rect_visible(r) {
            self.scan_row_in(ui, th, r, row, acts);
        }
    }

    fn scan_row_in(&self, ui: &Ui, th: &Theme, r: Rect, row: &Row, acts: &mut Vec<Act>) {
        let size = self.skin.type_size() + 2.0;
        let id = ui.scope_id().with(("row", &row.title, &row.number));
        let (tapped, ink) = self.scan_plate(ui, th, r, id, row.strong, &format!("{} {}", row.title, row.number));
        let p = ui.painter();
        let right = r.right() - if row.pin.is_some() { 42.0 } else { 12.0 };
        // digits all as wide as the widest, so the numbers stand below each other
        let number_w = (r.width() * 0.26).clamp(48.0, 90.0);
        let number_size = fitted(p, &row.number, size + 4.0, number_w, display);
        let g = p.layout_no_wrap(row.number.clone(), display(number_size), ink);
        let at = pos2(right - g.size().x, r.center().y - g.size().y / 2.0);
        if row.typed > 0 {
            let done = p.layout_no_wrap(row.number[..row.typed].to_string(), display(number_size), ink).size().x;
            p.hline(at.x..=at.x + done, at.y + g.size().y + 1.0, Stroke::new(2.0, ink));
        }
        p.galley(at, g, ink);
        let left = r.left() + 10.0;
        let w = right - number_w - 8.0 - left;
        text_in(p, pos2(left, r.top() + ROW_H * 0.33), Align2::LEFT_CENTER, &row.title, size, w, FontId::proportional, ink);
        text_in(p, pos2(left, r.top() + ROW_H * 0.7), Align2::LEFT_CENTER, &row.sub, size - 2.0, w, FontId::proportional, ink);
        let mut pinned = false;
        if let Some((name, on)) = row.pin {
            let spot = r.with_min_x(r.right() - 42.0);
            let resp = ui.interact(spot, id.with("pin"), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, format!("{}: {}", tr("Pin"), tr(name))));
            pin(p, spot.center(), on, ink);
            if resp.clicked() {
                pinned = true;
                acts.push(Act::Pin(name));
            }
        }
        if tapped && !pinned {
            acts.push(Act::Open(row.open.clone()));
        }
    }
}

/// A drawing pin, filled while it holds something.
fn pin(p: &egui::Painter, c: egui::Pos2, on: bool, col: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y);
    let head = vec![at(-4.0, -9.0), at(4.0, -9.0), at(3.0, -2.0), at(6.5, 2.0), at(-6.5, 2.0), at(-3.0, -2.0)];
    if on {
        // two parts, because the shape is not convex
        p.add(Shape::convex_polygon(vec![head[0], head[1], head[2], head[5]], col, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![head[5], head[2], head[3], head[4]], col, Stroke::NONE));
    }
    p.add(Shape::closed_line(head, Stroke::new(1.6, col)));
    p.line_segment([at(0.0, 2.0), at(0.0, 9.5)], Stroke::new(1.6, col));
}

fn cross(p: &egui::Painter, c: egui::Pos2, d: f32, col: Color32) {
    for up in [-d, d] {
        p.line_segment([c + vec2(-d, -up), c + vec2(d, up)], Stroke::new(2.0, col));
    }
}

/// The sign for "delete the last one": an arrowed box with a cross.
fn erase(p: &egui::Painter, c: egui::Pos2, h: f32, col: Color32) {
    let (w, h) = (h * 0.75, h * 0.4);
    let line = Stroke::new(2.0, col);
    p.add(Shape::closed_line(vec![c + vec2(-w, 0.0), c + vec2(-w * 0.4, -h), c + vec2(w, -h), c + vec2(w, h), c + vec2(-w * 0.4, h)], line));
    let (m, d) = (c + vec2(w * 0.3, 0.0), h * 0.42);
    p.line_segment([m + vec2(-d, -d), m + vec2(d, d)], line);
    p.line_segment([m + vec2(d, -d), m + vec2(-d, d)], line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_come_from_keys_and_keyboard() {
        let mut s = Scan::default();
        "0012345678".chars().for_each(|d| s.apply(&Act::Digit(d)));
        assert_eq!(s.typed, "123456", "no zero in front, no more than fits");
        s.apply(&Act::Back);
        assert_eq!(s.typed, "12345");
        s.apply(&Act::Open(Open::One("Copper")));
        assert!(s.open.is_some());
        s.apply(&Act::Digit('0'));
        assert!(s.open.is_none(), "a new digit asks anew");
        s.apply(&Act::Clear);
        assert!(s.typed.is_empty());

        let ctx = egui::Context::default();
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let events = vec![egui::Event::Text("4".into()), egui::Event::Text("x".into()), key(egui::Key::Backspace), key(egui::Key::Delete), key(egui::Key::Escape)];
        let mut seen = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            seen.push(s.typed_keys(ui.ctx()));
            seen.push(s.typed_keys(ui.ctx()));
        });
        out.textures_delta.clear();
        assert_eq!(seen[0], [Act::Digit('4'), Act::Back, Act::Clear]);
        assert!(seen[1].is_empty(), "a second panel counts nothing twice");
    }

    #[test]
    fn a_tool_opens_by_button_digit_or_pin_and_closes_empty() {
        let copper = Open::One("Copper");
        for (act, tool) in [(Act::Show(Some(Tool::Signature)), Tool::Signature), (Act::Digit('4'), Tool::Signature), (Act::Open(copper.clone()), Tool::Finder)] {
            let mut s = Scan::pinned(vec!["Copper".into()]);
            s.apply(&Act::Back);
            assert_eq!(s.tool, None);
            s.apply(&act);
            assert_eq!(s.tool, Some(tool), "{act:?}");
            s.apply(&Act::Open(copper.clone()));
            assert_eq!(s.tool, Some(tool), "a pin stays in the open tool");
            s.apply(&Act::Show(None));
            assert!(s.tool.is_none() && s.typed.is_empty() && s.open.is_none());
            assert_eq!(s.pins, ["Copper"], "the pins stay");
        }
        // letters belong to the finder, a digit leaves it
        let mut s = Scan { tool: Some(Tool::Finder), ..Default::default() };
        s.apply(&Act::Letter('c'));
        s.apply(&Act::Digit('4'));
        assert_eq!((s.tool, s.typed.as_str()), (Some(Tool::Signature), "4"));
    }

    #[test]
    fn a_fourth_pin_takes_the_place_of_the_first() {
        let mut s = Scan::default();
        ["Copper", "Gold", "Iron", "Quartz"].iter().for_each(|n| s.apply(&Act::Pin(n)));
        assert_eq!(s.pins, ["Gold", "Iron", "Quartz"]);
        s.apply(&Act::Pin("Iron"));
        assert_eq!(s.pins, ["Gold", "Quartz"]);
    }
}
