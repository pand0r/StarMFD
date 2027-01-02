//! What a tile knows, apart from how it looks: presses and holds, the game's answers, favourites,
//! the ignition sequence and value changes. All of it ends up in a `TileView`, so no skin can
//! forget a state, and none of them talks to the game.

use std::cell::RefCell;

use eframe::egui::{self, Color32, Context, Id, ImageSource, Painter, Pos2, Rect, Sense, Stroke, Ui, emath::GuiRounding as _, vec2};

use crate::context::Frame;
use crate::i18n::tr;
use crate::icons;
use crate::pages::{self, Kind, PageId, Switch, Tile, Widget, POWER_BUTTONS};
use crate::paint::{arc, ease, icon, icon_turned, shine};
use crate::readings::{hitch_window_id, HITCH_WINDOWS};
#[cfg(target_arch = "wasm32")]
use crate::remote::Session;
#[cfg(not(target_arch = "wasm32"))]
use crate::telemetry::Session;
use crate::theme::{luminance, Tone};

/// What kind of picture a tile needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// A plain key: icon and name.
    Button,
    /// Name and value, with a state lamp where it switches something.
    Value,
    Instrument(Widget),
}

/// The buttons inside the power panel (same order as `POWER_BUTTONS`): whether the game offers the
/// action, whether it is held down, and whether a press still waits for the game's answer.
#[derive(Default, Clone, Copy)]
pub struct PowerKeys {
    pub pressable: [bool; 4],
    pub pressed: [bool; 4],
    pub pending: [bool; 4],
}

/// One tile at this moment, ready to draw. All texts are translated and in natural case.
pub struct TileView {
    pub rect: Rect,
    /// Keeps a skin's own animations apart.
    pub id: Id,
    pub look: Look,
    /// Stable name to tell tiles apart (English).
    pub key: &'static str,
    pub label: String,
    /// Takes the label's place for a moment: "Starting …", "Hold …", "Sent".
    pub note: Option<(String, Tone)>,
    /// Small line above the value (the vehicle's maker).
    pub sub: Option<String>,
    /// Empty for buttons and instruments.
    pub value: String,
    /// The value is one of our words (a state, a mode), not a reading or a name.
    pub word: bool,
    /// The value before the last change, and the seconds since then. Only discrete values count:
    /// measured ones change every frame.
    pub old: Option<String>,
    pub since: f32,
    pub state: Option<Switch>,
    /// It has a lamp that shows on or off.
    pub switchy: bool,
    /// Eased 0..1: switched on, pressed.
    pub on: f32,
    pub press: f32,
    pub hovered: bool,
    /// A press does something.
    pub enabled: bool,
    /// In between: moving, waiting for the game, starting. The tone says which way.
    pub busy: Option<Tone>,
    /// Breathes 0..1 while something is in between.
    pub blink: f32,
    /// The start button: progress 0..1 of a running sequence and whether it starts the ship.
    pub starter: bool,
    pub ignition: Option<(f32, bool)>,
    /// The start button of a running ship: it now switches everything off.
    pub powered: bool,
    /// How far a long press has come, 0..1; full means "let go".
    pub hold: Option<f32>,
    /// Sent only by a long press (`pages::HOLD_TO_SEND`).
    pub danger: bool,
    pub fav: bool,
    /// Where the tile was touched and how far the ripple has come, 0..1.
    pub ripple: Option<(Pos2, f32)>,
    pub action: Option<&'static str>,
    pub icon: Option<ImageSource<'static>>,
    /// An icon that shows the state by moving, and how far it is, 0..1.
    motion: Option<(Motion, f32)>,
    pub keys: PowerKeys,
    /// Height of one grid cell; type sizes follow it, so wide and tall tiles match their neighbours.
    pub unit: f32,
    /// A card of a list (`ui/browse.rs`): its value is a name that may take several lines, and it is lit
    /// as a whole while `on`.
    pub card: bool,
    /// A share 0..1, as a bar along the lower edge (`parts::level`).
    pub level: Option<f32>,
    /// The same as a ring where the icon would be.
    pub ring: Option<f32>,
}

/// What the icon of a switch does when its state changes.
#[derive(Clone, Copy)]
enum Motion {
    /// The gear's arrow turns: 0 down, 1 up.
    Gear,
    /// The leaves slide apart: 1 open.
    Doors,
    /// The lamp's light fades in: 1 lit.
    Lamp,
    /// The shackle sinks into the padlock: 1 locked.
    Lock,
    /// The weapons come off the ship: 1 off. The game reports no state for them, so they only do for a press.
    Ports,
    /// The hand goes over the visor and back, once for each press: 1 at the far side.
    Wipe,
}

impl Motion {
    fn of(action: &str) -> Option<Self> {
        Some(match action {
            "v_toggle_landing_system" => Self::Gear,
            "v_toggle_all_doors" => Self::Doors,
            "v_lights" => Self::Lamp,
            "v_toggle_all_doorlocks" => Self::Lock,
            "v_toggle_all_portlocks" => Self::Ports,
            pages::VISOR => Self::Wipe,
            _ => return None,
        })
    }
}

impl TileView {
    /// A card that stands for no tile of the game.
    pub fn card(rect: Rect, id: Id, label: String, value: String, on: bool, enabled: bool) -> Self {
        Self {
            rect,
            id,
            look: Look::Value,
            key: "",
            label,
            note: None,
            sub: None,
            value,
            word: false,
            old: None,
            since: f32::INFINITY,
            state: None,
            switchy: false,
            on: if on { 1.0 } else { 0.0 },
            press: 0.0,
            hovered: false,
            enabled,
            busy: None,
            blink: 0.0,
            starter: false,
            ignition: None,
            powered: false,
            hold: None,
            danger: false,
            fav: false,
            ripple: None,
            // the skins tell a key from a reading by it; it is no action of the game
            action: enabled.then_some("browse"),
            icon: None,
            motion: None,
            keys: PowerKeys::default(),
            unit: rect.height(),
            card: true,
            level: None,
            ring: None,
        }
    }

    /// Drawn like the skin's switches instead.
    pub fn as_switch(&mut self) {
        (self.card, self.switchy, self.word) = (false, true, true);
        self.state = Some(Switch::from(self.on > 0.5));
    }

    /// Shows its level as a ring in the icon's place.
    pub fn as_ring(&mut self) {
        self.ring = self.level.take();
        // keeps the place free
        self.icon = Some(icons::helmet());
    }

    /// The icon in its current state (`Motion`), smaller by `sink` of its size while the tile is pressed. It is
    /// rasterised for `r` whatever the press: every size is a picture of its own that egui renders from the
    /// SVG, and a tap in the newer skins went through a handful of them, down and up again.
    pub fn paint_icon(&self, p: &Painter, r: Rect, sink: f32, tint: Color32, glow: Color32) {
        // whole pixels keep a resting icon sharp
        let rest = r.round_to_pixels(p.ctx().pixels_per_point());
        let (size, whole, k) = (rest.size(), r.size(), 1.0 - sink * self.press);
        let sunk = |r: Rect| if k == 1.0 { r } else { Rect::from_center_size(r.center(), r.size() * k) };
        let (r, sharp) = (sunk(r), sunk(rest));
        if let Some(v) = self.ring {
            let width = r.width() * 0.13;
            let rad = (r.width().min(r.height()) - width) / 2.0;
            arc(p, r.center(), rad, -90.0, 270.0, Stroke::new(width, tint.gamma_multiply(0.22)));
            arc(p, r.center(), rad, -90.0, -90.0 + 360.0 * v, Stroke::new(width, tint));
            return;
        }
        match self.motion {
            Some((Motion::Gear, up)) => {
                let (wheel, arrow) = icons::landing_gear();
                icon(p, wheel, size, sharp, tint);
                // the arrow's centre in the 64 × 64 icon grid
                let pivot = r.min + r.size() * vec2(53.1 / 64.0, 38.55 / 64.0);
                icon_turned(p, arrow, whole, r, tint, std::f32::consts::PI * ease(up), pivot);
            }
            Some((Motion::Doors, open)) => {
                let [frame, left, right] = icons::doors();
                icon(p, frame, size, sharp, tint);
                let slide = vec2(sharp.width() * 3.0 / 32.0 * ease(open), 0.0);
                icon(p, left, size, sharp.translate(-slide), tint);
                icon(p, right, size, sharp.translate(slide), tint);
            }
            Some((Motion::Lamp, lit)) => {
                let (glass, light) = icons::lamp();
                // at the bulb's centre in the icon; dark ink on paper would only throw a shadow
                if luminance(glow) > 0.2 {
                    shine(p, r.min + r.size() * vec2(0.5, 0.38), r.width() * 0.75, glow.gamma_multiply(0.4 * lit));
                }
                icon(p, glass, size, sharp, tint);
                icon(p, light, size, sharp, tint.gamma_multiply(lit));
            }
            Some((Motion::Ports, off)) => {
                let [ship, left, right] = icons::ports();
                let by = sharp.size() * vec2(6.0, 7.0) / 64.0 * ease(off);
                icon(p, ship, size, sharp, tint);
                icon(p, left, size, sharp.translate(vec2(-by.x, by.y)), tint);
                icon(p, right, size, sharp.translate(by), tint);
            }
            Some((Motion::Wipe, way)) => {
                let step = (way * (icons::WIPES - 1) as f32).round() as usize;
                icon(p, icons::wipe(step), size, sharp, tint);
            }
            Some((Motion::Lock, shut)) => {
                let (body, shackle) = icons::lock();
                icon(p, body, size, sharp, tint);
                icon(p, shackle, size, sharp.translate(vec2(0.0, sharp.height() * 5.0 / 64.0 * ease(shut))), tint);
            }
            None => {
                if let Some(src) = &self.icon {
                    icon(p, src.clone(), size, sharp, tint);
                }
            }
        }
    }

    /// The icon is made of parts, so only `paint_icon` can paint it.
    pub fn moves(&self) -> bool {
        self.motion.is_some()
    }

    /// Its icon is the marine (where his helmet is, how he wipes his visor): he needs more room than a plain sign.
    pub fn figure(&self) -> bool {
        match self.action {
            Some(pages::HELMET) => self.look == Look::Value,
            Some(action) => action == pages::VISOR,
            None => false,
        }
    }

    /// How much the ground of an instrument that can be pressed goes towards the theme's colour under the pointer.
    pub fn felt(&self) -> f32 {
        0.3 * self.press + if self.hovered { 0.08 } else { 0.0 }
    }

    /// 1 right after a discrete change, fading to 0 over `secs`.
    pub fn flash(&self, secs: f32) -> f32 {
        1.0 - (self.since / secs).clamp(0.0, 1.0)
    }
}

/// How long a tap holds a holdable action, like a quick key press.
// shortcut: not calibrated against the game; raise it if a tap on Limit +/- still does nothing.
const TAP_MS: u32 = 100;

/// How long the hand takes over the visor, and back.
const WIPE: (f32, f32) = (0.5, 0.8);

/// Where the hand is on that way, so many seconds after the press.
fn wiped(secs: f32) -> f32 {
    if secs < WIPE.0 { ease(secs / WIPE.0) } else { 1.0 - ease(((secs - WIPE.0) / WIPE.1).min(1.0)) }
}

/// How long a hold-to-send tile (`pages::HOLD_TO_SEND`) must be held.
const CONFIRM_MS: u32 = 1_000;

/// What a press released on its tile sends: `None` nothing, else the trigger with its hold. A tap on a
/// holdable action is a short hold, not a zero-length press: the game steps e.g. the speed limiter only
/// while the action is held, so a bare tap did nothing on touch. `confirm` actions need `CONFIRM_MS`.
fn press(holdable: bool, confirm: bool, held_ms: u32) -> Option<Option<u32>> {
    let hold = holdable.then_some(held_ms.clamp(TAP_MS, 10_000));
    (!confirm || held_ms >= CONFIRM_MS).then_some(hold)
}

pub fn is_emote(action: &str) -> bool {
    action.starts_with("emote_")
}

/// A long press on an emote stars it instead of sending it.
fn stars(action: &str, held_ms: u32) -> bool {
    is_emote(action) && held_ms >= CONFIRM_MS
}

/// A long press on the helmet takes it into the hand, a tap hangs it on the armour. Told apart by the hold.
fn in_hand(action: &str, held_ms: u32) -> bool {
    action == pages::HELMET && held_ms >= CONFIRM_MS
}

/// Favourites first, in the order they were starred; the rest keeps its order.
fn favs_first(tiles: &mut [Tile], favs: &[String]) {
    tiles.sort_by_key(|t| t.action.and_then(|a| favs.iter().position(|f| f == a)).unwrap_or(usize::MAX));
}

/// Where a button keeps its last trigger: (when, game's answer once it arrived).
pub fn ack_id(action: &str) -> Id {
    Id::unique(("ack", action))
}

/// Notes the game's answer to an action, for the tile that sent it.
pub fn answered(ctx: &Context, action: &str, status: &str, now: f64) {
    ctx.data_mut(|d| d.insert_temp(ack_id(action), (now, Some(status.to_string()))));
}

/// Tile text for the game's answer to a trigger, and whether it was accepted.
pub fn ack_label(status: &str) -> (&'static str, bool) {
    match status {
        s if s.starts_with("OK") => ("Sent", true),
        "FILTERED" => ("Blocked", false),
        "RATE_LIMITED" => ("Too fast", false),
        "MAP_INACTIVE" => ("Not active", false),
        "HOLD" => ("Hold 1 s", false),
        "FAV" => ("Favourite", true),
        "UNFAV" => ("Removed", false),
        _ => ("Error", false),
    }
}

fn switch_text(s: Option<Switch>, [off, on]: [&str; 2]) -> String {
    tr(match s {
        Some(Switch::On) => on,
        Some(Switch::Off) => off,
        Some(Switch::Moving { to_on: true }) => "Deploying",
        Some(Switch::Moving { to_on: false }) => "Retracting",
        None => "—",
    })
    .into()
}

/// egui forgets a press after 0.8 s ("too long for a click"); tiles are held up to 10 s
/// (hold-to-send, holdable actions), so the press must stay alive that long. It also drops one that
/// moves more than 6 points, which a resting finger does.
// shortcut: 12 points is a guess, not tried on an iPad; raise it if holds still break off, lower it if scrolling presses tiles.
pub fn long_presses(ctx: &Context) {
    ctx.options_mut(|o| {
        o.input_options.max_click_duration = 11.0;
        o.input_options.max_click_dist = 12.0;
    });
}

/// The power panel as four switches; any other tile stays as it is.
pub fn split_power(t: Tile) -> Vec<Tile> {
    if matches!(t.kind, Kind::Widget(Widget::Power)) { pages::power_switches().to_vec() } else { vec![t] }
}

/// The state all tiles of a window share.
pub struct Deck {
    /// Favourite emotes (action names) in the order they were starred; they lead the SOCIAL page.
    pub favs: RefCell<Vec<String>>,
    /// When a flick last turned a page; the release that ends it must not press a tile.
    pub flick_at: f64,
    /// The helmet tile has a second action behind a long press (`Prefs::helmet_key`).
    pub helmet_key: bool,
}

impl Deck {
    /// The page's tiles that have something to show or to do right now.
    /// `power_panel`: the skin draws the power panel as one tile instead of four switches.
    pub fn tiles(&self, session: &Session, page: PageId, f: &Frame, power_panel: bool) -> Vec<Tile> {
        let all = pages::tiles(page).into_iter();
        let all: Vec<Tile> = if power_panel { all.collect() } else { all.flat_map(split_power).collect() };
        let mut tiles: Vec<Tile> = all.into_iter().filter(|t| self.shown(session, t, f)).collect();
        if page == PageId::Social {
            favs_first(&mut tiles, &self.favs.borrow());
        }
        tiles
    }

    /// Whether the game reports a value for the tile or offers its action, and it fits the ship.
    pub fn shown(&self, session: &Session, t: &Tile, f: &Frame) -> bool {
        pages::fits(t, f) && (t.has_value(f) || !t.needs_value && t.current(f).1.is_some_and(|a| session.action(a).is_some()))
    }

    /// Whether the release in this frame ended a flick, so it is no press.
    pub fn flicked(&self, now: f64) -> bool {
        self.flick_at == now
    }

    /// How many of the tiles are favourites (they lead the page).
    pub fn starred(&self, tiles: &[Tile]) -> usize {
        let favs = self.favs.borrow();
        tiles.iter().filter(|t| t.action.is_some_and(|a| favs.iter().any(|f| f == a))).count()
    }

    /// Stars or unstars an emote and says so on its tile.
    fn toggle_fav(&self, ui: &Ui, name: &str, now: f64) {
        let mut favs = self.favs.borrow_mut();
        let status = match favs.iter().position(|a| a == name) {
            Some(i) => {
                favs.remove(i);
                "UNFAV"
            }
            None => {
                favs.push(name.into());
                "FAV"
            }
        };
        answered(ui.ctx(), name, status, now);
    }

    /// Press handling of one zone (a tile, or a button inside one): press → release, so holdable
    /// actions send how long it was held. True when the action was sent in this frame.
    fn press_zone(&self, session: &Session, ui: &Ui, id: Id, resp: &egui::Response, name: &'static str, holdable: bool, now: f64) -> bool {
        let pressed = resp.is_pointer_button_down_on();
        let key = id.with("pressed_at");
        let mut started: Option<f64> = ui.data(|d| d.get_temp(key));
        // a quick tap can be over within one frame: egui then tells the click, but never that it was down
        if started.is_none() && (pressed || resp.clicked_by(egui::PointerButton::Primary)) {
            started = Some(now);
            ui.data_mut(|d| d.insert_temp(key, now));
            if let Some(pos) = resp.interact_pointer_pos() {
                ui.data_mut(|d| d.insert_temp(id.with("ripple"), (pos, now)));
            }
        }
        if let Some(started) = started.filter(|_| !pressed) {
            ui.data_mut(|d| d.remove::<f64>(key));
            // Only the release of this very press counts, which egui tells as a click of the tile: it stayed in
            // place, and it is no right click (that opens the favourites menu of an emote). That some button
            // went up is not enough: a press left over from when the tile vanished mid-press (page switch, iPad
            // offline) fired when the tile came back in a frame with any release in it, like the tap that
            // closes the settings (found on 2026-12-30).
            // ... and not the one that ends a flick to the next page.
            if resp.clicked() && self.flick_at != now {
                let held_ms = ((now - started) * 1000.0) as u32;
                if stars(name, held_ms) {
                    self.toggle_fav(ui, name, now);
                    return false;
                }
                let confirm = pages::HOLD_TO_SEND.contains(&name);
                let holdable = holdable || self.helmet_key && in_hand(name, held_ms);
                match press(holdable, confirm, held_ms) {
                    Some(hold) => {
                        session.trigger(name, hold);
                        ui.data_mut(|d| d.insert_temp(ack_id(name), (now, None::<String>)));
                        return true;
                    }
                    // a tap on a hold-to-send tile says how to use it
                    None => answered(ui.ctx(), name, "HOLD", now),
                }
            }
        }
        false
    }

    /// The power panel's buttons: each one the game offers is its own press zone inside the tile.
    fn power_keys(&self, session: &Session, ui: &Ui, id: Id, zones: &[Rect; 4], now: f64) -> PowerKeys {
        let mut keys = PowerKeys::default();
        for (k, (_, name, _)) in POWER_BUTTONS.iter().enumerate() {
            let Some(a) = session.action(name) else { continue };
            let zone = id.with(("key", k));
            let resp = ui.interact(zones[k], zone, Sense::click());
            self.press_zone(session, ui, zone, &resp, name, a.holdable, now);
            keys.pressable[k] = true;
            keys.pressed[k] = resp.is_pointer_button_down_on();
            keys.pending[k] = matches!(ui.data(|d| d.get_temp::<(f64, Option<String>)>(ack_id(name))), Some((at, None)) if now - at < 5.0);
        }
        keys
    }

    /// Takes the tile's input and says what it shows. `zones`: the buttons inside the power panel,
    /// for a skin that draws one.
    #[allow(clippy::too_many_arguments)]
    pub fn view(&self, session: &Session, ui: &mut Ui, t: &Tile, rect: Rect, unit: f32, zones: Option<[Rect; 4]>, f: &Frame, now: f64) -> TileView {
        let (label, cur_action) = t.current(f);
        let action = cur_action.and_then(|a| session.action(a));
        let id = ui.scope_id().with(t.label).with(t.action);
        // the contract leads to its page (`App::page`)
        let pressable = action.is_some() || matches!(t.kind, Kind::Widget(Widget::Mission));
        let resp = ui.interact(rect, id, if pressable { Sense::click() } else { Sense::hover() });
        let pressed = resp.is_pointer_button_down_on();

        if let (Some(a), Some(name)) = (&action, cur_action) {
            let sent = self.press_zone(session, ui, id, &resp, name, a.holdable, now);
            if sent && name == pages::VISOR {
                ui.data_mut(|d| d.insert_temp(id.with("wiped"), now));
            }
            if let (true, Kind::Ignition(read)) = (sent, t.kind) {
                // start or shutdown sequence, played until the game reports the new state
                ui.data_mut(|d| d.insert_temp(id.with("ignite"), (now, read(f) != Some(true))));
            }
        }
        let emote = cur_action.filter(|a| action.is_some() && is_emote(a));
        let fav = emote.is_some_and(|name| self.favs.borrow().iter().any(|a| a == name));
        if let Some(name) = emote {
            resp.context_menu(|ui| {
                if ui.button(tr(if fav { "Remove from favourites" } else { "Add to favourites" })).clicked() {
                    self.toggle_fav(ui, name, now);
                    ui.close();
                }
            });
        }
        // a tap on the server tile steps through the windows of its hitch counter
        if matches!(t.kind, Kind::Widget(Widget::ServerFps))
            && ui.interact(rect, id.with("hitch_window"), Sense::click()).clicked()
            && self.flick_at != now
        {
            let key = hitch_window_id();
            ui.data_mut(|d| {
                let k = d.get_temp::<usize>(key).unwrap_or(0);
                d.insert_temp(key, (k + 1) % HITCH_WINDOWS.len());
            });
        }

        let ctx = ui.ctx().clone();
        // switch state (with in-between), "game still switching" flag, value text
        let (state, moving, value): (Option<Switch>, bool, String) = match t.kind {
            // as it comes: readings, and names from the game, which are no words of ours ("Pulse" is a ship too)
            Kind::Text(read) => (None, false, read(f).unwrap_or_else(|| "—".into())),
            Kind::Flag(read) => {
                let s = read(f).map(Switch::from);
                (s, false, switch_text(s, t.words))
            }
            Kind::Switch(read) => {
                let s = read(f);
                (s, matches!(s, Some(Switch::Moving { .. })), switch_text(s, t.words))
            }
            Kind::Mode(read) => match read(f) {
                Some((mode, b)) => (None, b, tr(&mode).to_string()),
                None => (None, false, "—".into()),
            },
            // the value only marks the power state, so its change plays the flash
            Kind::Ignition(read) => (None, false, if read(f) == Some(true) { "1" } else { "0" }.into()),
            Kind::Button | Kind::Widget(_) => (None, false, String::new()),
        };
        let ignition: Option<(f32, bool)> = match t.kind {
            Kind::Ignition(read) => {
                let key = id.with("ignite");
                ui.data(|d| d.get_temp::<(f64, bool)>(key)).and_then(|(at, to_on)| {
                    let elapsed = (now - at) as f32;
                    if (read(f) == Some(true)) == to_on || elapsed > 10.0 {
                        ui.data_mut(|d| d.remove::<(f64, bool)>(key));
                        None
                    } else {
                        Some(((elapsed / if to_on { 2.5 } else { 1.2 }).min(1.0), to_on))
                    }
                })
            }
            _ => None,
        };
        // a switch the game reports no state for (VTOL on some ships) works like a plain button
        let switchy = matches!(t.kind, Kind::Flag(_) | Kind::Switch(_));
        let stateless = action.is_some() && (switchy && state.is_none() || matches!(t.kind, Kind::Mode(read) if read(f).is_none()));
        let danger = cur_action.is_some_and(|a| pages::HOLD_TO_SEND.contains(&a));
        // plain buttons have no state in the game: show at least whether it took the key press; and a tap on a
        // hold-to-send tile says how to use it
        let ack: Option<(f64, Option<String>)> =
            cur_action.filter(|_| matches!(t.kind, Kind::Button) || stateless || danger).and_then(|a| ctx.data(|d| d.get_temp(ack_id(a))));
        let pending = matches!(&ack, Some((at, None)) if now - at < 5.0);
        let answer = match &ack {
            Some((at, Some(st))) if now - at < 2.0 => Some(ack_label(st)),
            _ => None,
        };
        // hold-to-send (`danger`): how far the hold has come, 0..1
        // ... or the long press that does something else, with an emote or the helmet; that one shows late, so a tap does not flicker
        let second = if emote.is_some() { Some("Favourite …") } else { (self.helmet_key && cur_action == Some(pages::HELMET)).then_some("In hand …") };
        let hold: Option<f32> = (pressed && (danger || second.is_some()))
            .then(|| ui.data(|d| d.get_temp::<f64>(id.with("pressed_at"))))
            .flatten()
            .map(|at| ((now - at) as f32 * 1000.0 / CONFIRM_MS as f32).min(1.0))
            .filter(|k| second.is_none() || *k > 0.3);
        let note = match (ignition, hold, answer) {
            (Some((_, to_on)), ..) => Some((if to_on { "Starting …" } else { "Shutting down …" }, Tone::Text)),
            (None, Some(k), _) if k < 1.0 => Some((second.unwrap_or("Hold …"), Tone::Warn)),
            (None, Some(_), _) => Some(("Release", Tone::Accent)),
            (None, None, Some((text, ok))) => Some((text, if ok { Tone::Accent } else { Tone::Warn })),
            (None, None, None) => None,
        };
        let busy = (moving || ignition.is_some() || pending)
            .then_some(if matches!(ignition, Some((_, true))) { Tone::Accent } else { Tone::Warn });

        // value change: remember the old text for the cross-fade and the light pulse
        let discrete = switchy || matches!(t.kind, Kind::Mode(_) | Kind::Ignition(_));
        let key = id.with("value");
        // ... of discrete values only: a reading is another one in every frame and has neither
        let (old, changed) = if discrete {
            ctx.data_mut(|d| match d.get_temp::<(String, String, f64)>(key) {
                Some((prev, cur, at)) if cur == value => (prev, at),
                Some((_, cur, _)) => {
                    d.insert_temp(key, (cur.clone(), value.clone(), now));
                    (cur, now)
                }
                // seen for the first time: nothing has changed yet
                None => {
                    d.insert_temp(key, (String::new(), value.clone(), f64::NEG_INFINITY));
                    (String::new(), f64::NEG_INFINITY)
                }
            })
        } else {
            (String::new(), f64::NEG_INFINITY)
        };
        let since = if discrete { (now - changed) as f32 } else { f32::INFINITY };
        // touch ripple from where the tile was pressed
        let ripple = ui
            .data(|d| d.get_temp::<(Pos2, f64)>(id.with("ripple")))
            .map(|(pos, at)| (pos, ((now - at) / 0.5) as f32))
            .filter(|(_, k)| *k < 1.0);
        let wiping = ui.data(|d| d.get_temp::<f64>(id.with("wiped"))).map(|at| (now - at) as f32).filter(|s| *s < WIPE.0 + WIPE.1);
        if busy.is_some() || hold.is_some() || since < 0.6 || ripple.is_some() || wiping.is_some() {
            ctx.request_repaint();
        }

        let on = state == Some(Switch::On);
        let look = match t.kind {
            Kind::Widget(w) => Look::Instrument(w),
            Kind::Button | Kind::Ignition(_) => Look::Button,
            _ if stateless => Look::Button,
            _ => Look::Value,
        };
        let live = look == Look::Value && state.is_some();
        let note = note.map(|(text, tone)| (tr(text).to_string(), tone));
        // a tile that shows a value has no place for the note: while it is held, it says there what will happen
        let value = match &note {
            Some((text, _)) if look == Look::Value && hold.is_some() => text.clone(),
            _ => value,
        };
        TileView {
            rect,
            id,
            look,
            key: t.label,
            label: tr(label).to_string(),
            note,
            sub: t.eyebrow(f),
            value,
            word: discrete,
            old: Some(old).filter(|o| discrete && !o.is_empty()),
            since,
            state,
            switchy,
            // eased amounts, so colours and glow fade instead of snapping
            on: ctx.animate_bool_with_time(id.with("on"), on, 0.3),
            press: ctx.animate_bool_with_time(id.with("press"), pressed, 0.12),
            hovered: resp.hovered(),
            enabled: pressable,
            busy,
            blink: ((now * std::f64::consts::TAU * 1.2).sin() * 0.5 + 0.5) as f32,
            starter: matches!(t.kind, Kind::Ignition(_)),
            ignition,
            powered: matches!(t.kind, Kind::Ignition(read) if read(f) == Some(true)),
            hold,
            danger,
            fav,
            ripple,
            action: cur_action,
            icon: icons::for_tile(t, cur_action, f),
            motion: cur_action.and_then(Motion::of).filter(|m| live || matches!(m, Motion::Lock | Motion::Ports | Motion::Wipe)).map(|m| {
                let to = match m {
                    Motion::Wipe => return (m, wiping.map_or(0.0, wiped)),
                    // no state to show: it answers the press, long enough to be seen after a tap
                    Motion::Lock | Motion::Ports if !live => pressed || pending || matches!(ack, Some((at, _)) if now - at < 0.6),
                    // up as soon as the gear retracts
                    Motion::Gear => matches!(state, Some(Switch::Off | Switch::Moving { to_on: false })),
                    _ => on,
                };
                (m, ctx.animate_bool_with_time(id.with("motion"), to, 0.45))
            }),
            keys: zones.map(|z| self.power_keys(session, ui, id, &z, now)).unwrap_or_default(),
            unit,
            card: false,
            level: None,
            ring: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn ack_label_maps_trigger_status() {
        assert_eq!(ack_label("OK"), ("Sent", true));
        assert_eq!(ack_label("OK (Demo)"), ("Sent", true));
        assert_eq!(ack_label("FILTERED"), ("Blocked", false));
        assert_eq!(ack_label("RATE_LIMITED"), ("Too fast", false));
        assert_eq!(ack_label("not connected"), ("Error", false));
    }

    #[test]
    fn tap_on_holdable_action_is_a_short_hold() {
        assert_eq!(press(true, false, 30), Some(Some(TAP_MS)));
        assert_eq!(press(true, false, 600), Some(Some(600)));
        assert_eq!(press(true, false, 60_000), Some(Some(10_000)));
        assert_eq!(press(false, false, 30), Some(None));
    }

    #[test]
    fn a_held_tile_stays_pressed_past_eguis_click_limit() {
        let ctx = egui::Context::default();
        long_presses(&ctx);
        let pos = pos2(50.0, 50.0);
        let mut down = false;
        // pressed at 0.05 s, the finger rolls by 10 points, still held at 1.45 s
        for i in 0..30 {
            let mut input = egui::RawInput { time: Some(i as f64 * 0.05), ..Default::default() };
            if i == 1 {
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
            }
            if i == 10 {
                input.events.push(egui::Event::PointerMoved(pos + vec2(10.0, 0.0)));
            }
            let mut out = ctx.run_ui(input, |ui| {
                let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 100.0));
                down = ui.interact(r, egui::Id::unique("tile"), Sense::click()).is_pointer_button_down_on();
            });
            out.textures_delta.clear();
        }
        assert!(down, "a hold of {CONFIRM_MS} ms would be dropped");
    }

    #[test]
    fn a_long_press_stars_an_emote_and_favourites_lead() {
        assert!(stars("emote_wave", CONFIRM_MS));
        assert!(!stars("emote_wave", CONFIRM_MS - 1));
        assert!(!stars("mobiglas", 3_000));
        assert_eq!(ack_label("FAV"), ("Favourite", true));
        // the helmet has a second action there too
        assert!(in_hand(pages::HELMET, CONFIRM_MS) && !in_hand(pages::HELMET, CONFIRM_MS - 1));
        assert!(!in_hand("mobiglas", 3_000));

        let mut tiles = pages::tiles(PageId::Social);
        let first = tiles[0].action;
        favs_first(&mut tiles, &["emote_sit".into(), "emote_gone".into(), "emote_clap".into()]);
        let got: Vec<_> = tiles.iter().take(3).map(|t| t.action).collect();
        assert_eq!(got, [Some("emote_sit"), Some("emote_clap"), first]);
    }

    #[test]
    fn the_hand_goes_over_the_visor_once_and_back() {
        assert_eq!([0.0, WIPE.0, WIPE.0 + WIPE.1, 9.0].map(wiped), [0.0, 1.0, 0.0, 0.0]);
        let way: Vec<f32> = (0..=140).map(|i| wiped(i as f32 / 100.0)).collect();
        let far = way.iter().position(|w| *w == 1.0).unwrap();
        assert!(way[..=far].is_sorted() && way[far..].iter().rev().is_sorted(), "{way:?}");
        // every step has a picture of its own
        let uri = |i| icons::wipe(i).uri().unwrap().to_owned();
        assert_eq!((0..icons::WIPES).map(uri).collect::<std::collections::HashSet<_>>().len(), icons::WIPES);
    }

    #[test]
    fn hold_to_send_ignores_taps() {
        assert_eq!(press(false, true, 300), None);
        assert_eq!(press(false, true, CONFIRM_MS - 1), None);
        assert_eq!(press(false, true, CONFIRM_MS), Some(None));
        assert_eq!(press(true, true, 1_500), Some(Some(1_500)));
        assert_eq!(ack_label("HOLD"), ("Hold 1 s", false));
    }
}
