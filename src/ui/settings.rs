//! The settings: a page over the whole window. On the PC its areas stand beside the open one, or above
//! it where there is little room. The iPad has only what is its own; the rest is set on the PC.

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use crate::controls::choices_of;
use crate::controls::{caption, section, segmented, sheet_bg, sheet_style};
#[cfg(not(target_arch = "wasm32"))]
use crate::controls::{choices, fold, progress_bar, toggle};
#[cfg(not(target_arch = "wasm32"))]
use crate::tiles::TileView;

/// From this width on the areas stand beside the open one.
#[cfg(not(target_arch = "wasm32"))]
const WIDE: f32 = 900.0;
const HEAD_H: f32 = 48.0;
/// How many versions the changelog goes back, the newest included (the user's wish).
#[cfg(not(target_arch = "wasm32"))]
const CHANGES: usize = 5;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Area {
    #[default]
    Display,
    Game,
    Blueprints,
    Texts,
    Web,
    Demo,
    Community,
    About,
}

#[cfg(not(target_arch = "wasm32"))]
impl Area {
    pub const ALL: [Self; 8] = [Self::Display, Self::Game, Self::Blueprints, Self::Texts, Self::Web, Self::Demo, Self::Community, Self::About];

    pub fn title(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Game => "Game & channel",
            Self::Blueprints => "Blueprints",
            Self::Texts => "Texts in the game",
            Self::Web => "Tablet / Browser",
            Self::Demo => "Demo",
            Self::Community => "Community",
            Self::About => "Updates & info",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct Settings {
    /// The open area.
    pub area: Area,
    /// How far the player is on the way to wipe the blueprints (two questions).
    pub wipe: u8,
    /// The question before every tablet loses its address is open.
    pub renew: bool,
    /// The passphrase's field takes the keyboard as soon as it is there, and scrolls into sight.
    pub enter: bool,
    /// Which of the older changelog entries are folded out, as bits.
    pub unfolded: u8,
    /// The keys seen so far while the player sets the helmet key.
    pub listening: Option<Vec<u16>>,
}

/// A button of a settings page, `w` wide or as wide as its text; `danger` for what cannot be undone.
fn action(ui: &mut Ui, th: &Theme, text: &str, w: f32, strong: bool, danger: bool) -> egui::Response {
    let fill = if danger { th.alert } else { th.bg.lerp_to_gamma(th.primary, if strong { 0.3 } else { 0.12 }) };
    let ink = if danger { Theme::over(fill) } else { theme::legible(th.text, Theme::over(fill), &[fill], 4.5) };
    let text = th.word(text);
    let wide = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(17.0), ink).size().x + 32.0;
    let w = if w > 0.0 { w } else { wide.min(ui.available_width()) };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 44.0), if ui.is_enabled() { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &text));
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.12);
    let lift = if resp.hovered() { 0.1 } else { 0.0 } + 0.2 * press;
    let edge = Stroke::new(1.0, if danger { fill } else { th.primary.gamma_multiply(if ui.is_enabled() { 1.0 } else { 0.3 }) });
    ui.painter().add(Shape::convex_polygon(outline(r, th.corner), fill.lerp_to_gamma(th.primary, lift), edge));
    text_in(ui.painter(), r.center(), egui::Align2::CENTER_CENTER, &text, 17.0, w - 20.0, crate::paint::font, ink);
    resp
}

/// What is made from the game's data: name and explanation, for the question and the settings alike.
#[cfg(not(target_arch = "wasm32"))]
const SHIPS: (&str, &str) = ("All ships in 3D", "made from the game's data, some 120 MB on this PC; without them the instruments show a plain drawing");
#[cfg(not(target_arch = "wasm32"))]
const FONTS: (&str, &str) =
    ("Typefaces for the signature scanner", "the digits as the game draws them, to read the scanner's number off the picture once you switch that on under ⚙ › Game & channel");
#[cfg(not(target_arch = "wasm32"))]
const TEXTS: (&str, &str) =
    ("Texts in the game", "more in contract titles and names of ship components, once you press the button under ⚙ › Texts in the game; switched off, the original comes back");

/// Two buttons beside each other, `true` for the one that cannot be undone. Which one was pressed.
#[cfg(not(target_arch = "wasm32"))]
fn two(ui: &mut Ui, th: &Theme, left: (&str, bool), right: (&str, bool)) -> (bool, bool) {
    let w = (ui.available_width() - 10.0) / 2.0;
    ui.horizontal(|ui| (action(ui, th, tr(left.0), w, false, left.1).clicked(), action(ui, th, tr(right.0), w, false, right.1).clicked())).inner
}

/// The button for a new address and the question behind it (`asking`). True once the player means it.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn renew(ui: &mut Ui, th: &Theme, asking: &mut bool) -> bool {
    let mut sure = false;
    if *asking {
        ui.label(egui::RichText::new(tr("Really make a new address?")).color(th.text));
        // "Cancel" stands where the button was, so a double tap locks nobody out
        let (no, yes) = ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(420.0));
            two(ui, th, ("Cancel", false), ("New address", true))
        }).inner;
        (*asking, sure) = (!(no || yes), yes);
    } else {
        *asking = action(ui, th, tr("New address"), 0.0, false, false).clicked();
    }
    caption(ui, th, tr("Every device with the old address loses access, home-screen icons included."));
    sure
}

/// Why StarMFD wants to read the game's data, and what for, each with a switch. The answer once there is one.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn ask(ui: &mut Ui, th: &Theme, ask: &mut Ask, now: Uses, room: f32) -> Option<Word> {
    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
    ui.label(egui::RichText::new(tr("May StarMFD read the game's data?")).size(20.0).strong().color(th.text));
    let why = if ask.again {
        "The game or StarMFD has been updated. For blueprints, materials, places and scan signatures to be right again, StarMFD has to read the game's file Data.p4k once more."
    } else {
        "Blueprints, materials, places and scan signatures come from the game on this PC. For them StarMFD has to read the game's file Data.p4k once."
    };
    let how = "StarMFD reads only while Star Citizen is closed, and never changes that file. What it finds stays on this PC and goes to your own tablet only.";
    // the first time the ships are proposed, later it is what the player has
    let uses = ask.uses.get_or_insert(Uses { ships: now.ships || !ask.again, ..now });
    // the buttons stay on screen however small the window is
    let out = egui::ScrollArea::vertical().max_height((room - 220.0).max(80.0)).show(ui, |ui| {
        if let Some(e) = &ask.failed {
            ui.label(egui::RichText::new(format!("{} {}", tr("The last try failed:"), tr(e))).color(theme::legible(th.alert, th.text, &[th.panel], 4.5)));
        }
        ui.label(egui::RichText::new(tr(why)).color(th.text));
        ui.label(egui::RichText::new(tr("What else do you want to use?")).strong().color(th.text));
        for (on, (name, hint)) in [(&mut uses.ships, SHIPS), (&mut uses.fonts, FONTS), (&mut uses.texts, TEXTS)] {
            toggle(ui, th, on, tr(name), Some(tr(hint)));
        }
        ui.label(egui::RichText::new(tr(how)).color(th.text));
        caption(ui, th, &ask.game.join("Data.p4k").display().to_string());
    });
    scroll_hint(ui.painter(), out.inner_rect, th, &out);
    let w = (ui.available_width() - 10.0) / 2.0;
    let (yes, no) = ui.horizontal(|ui| (action(ui, th, tr("Yes, read them"), w, true, false).clicked(), action(ui, th, tr("Not now"), w, false, false).clicked())).inner;
    caption(ui, th, tr("You find all of this again under ⚙."));
    if yes { Some(Word::Yes(*uses)) } else { no.then_some(Word::No) }
}

/// The invitation to the community Discord, shown once. True to join, false for no.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn invite(ui: &mut Ui, th: &Theme) -> Option<bool> {
    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
    ui.label(egui::RichText::new(tr("Come and join us on Discord!")).size(20.0).strong().color(th.text));
    ui.label(egui::RichText::new(tr("StarMFD has a community now. Get help, share your ideas and your cockpit, and hear first what is new, in English and German. We would be happy to see you there.")).color(th.text));
    let w = (ui.available_width() - 10.0) / 2.0;
    let (yes, no) = ui.horizontal(|ui| (action(ui, th, tr("Join"), w, true, false).clicked(), action(ui, th, tr("No, thanks"), w, false, false).clicked())).inner;
    caption(ui, th, tr("StarMFD asks only this once. You find the Discord again under ⚙ › Community."));
    if yes { Some(true) } else { no.then_some(false) }
}

/// An update found at the start, and how far it is. True for the next step, false to put the question away.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn offer(ui: &mut Ui, th: &Theme, state: &update::State, room: f32) -> Option<bool> {
    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
    let title = |ui: &mut Ui, text: &str| ui.label(egui::RichText::new(text).size(20.0).strong().color(th.text));
    let (go, away) = match state {
        update::State::Idle => return None,
        update::State::Available(version, notes) => {
            title(ui, &format!("{} v{version}", tr("New version:")));
            // the buttons stay on screen however long the notes are
            egui::ScrollArea::vertical().max_height((room - 220.0).max(80.0)).show(ui, |ui| {
                for line in update::bullets(notes, i18n::is_german()) {
                    ui.label(egui::RichText::new(format!("›  {line}")).color(th.text));
                }
            });
            caption(ui, th, tr("“Later” leaves the button in the status bar."));
            (Some("Update now"), "Later")
        }
        update::State::Installing => {
            title(ui, tr("Update …"));
            ui.label(egui::RichText::new(tr("StarMFD goes on working meanwhile.")).color(th.text));
            (None, "Close")
        }
        update::State::Ready => {
            title(ui, tr("The update is installed"));
            ui.label(egui::RichText::new(tr("It takes effect after a restart of StarMFD.")).color(th.text));
            (Some("Restart"), "Later")
        }
        update::State::Failed(e) => {
            title(ui, tr("Update failed"));
            ui.label(egui::RichText::new(e).color(theme::legible(th.alert, th.text, &[th.panel], 4.5)));
            (Some("Try again"), "Later")
        }
    };
    let w = (ui.available_width() - 10.0) / 2.0;
    ui.horizontal(|ui| {
        let yes = match go {
            Some(text) => action(ui, th, tr(text), w, true, false).clicked(),
            // the other button keeps its place
            None => {
                ui.add_space(w + 10.0);
                false
            }
        };
        let no = action(ui, th, tr(away), w, false, false).clicked();
        if yes { Some(true) } else { no.then_some(false) }
    })
    .inner
}

/// What one part of a page says about itself, above its controls.
fn head(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add_space(6.0);
    caption(ui, th, text);
}

impl App {
    /// Name of the page and the button that closes it. Returns the room below.
    fn settings_head(&mut self, ui: &mut Ui, th: &Theme, full: Rect) -> Rect {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
        let close = ui.scope_builder(UiBuilder::new().max_rect(bar.shrink2(vec2(4.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            bar_button(ui, self.skin, th, &th.word(tr("Close")), display(self.skin.type_size() - 1.0), false)
        });
        let left = bar.left() + 8.0;
        text_in(ui.painter(), pos2(left, bar.center().y), egui::Align2::LEFT_CENTER, &th.word(tr("Settings")), 22.0, close.inner.rect.left() - left - 12.0, display, th.ink);
        // Esc belongs to the button that waits for keys then
        #[cfg(not(target_arch = "wasm32"))]
        let listening = self.settings.listening.is_some();
        #[cfg(target_arch = "wasm32")]
        let listening = false;
        if close.inner.clicked() || !listening && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_settings = false;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.settings.listening = None;
            }
        }
        Rect::from_min_max(pos2(full.left(), bar.bottom() + th.gap), full.max)
    }

    /// The ground of an open area, which scrolls when there is not enough room.
    fn settings_sheet(&mut self, ui: &mut Ui, th: &Theme, r: Rect, id: &str, add: impl FnOnce(&mut Self, &mut Ui)) {
        sheet_bg(ui.painter(), r, self.skin, th);
        ui.scope_builder(UiBuilder::new().max_rect(r.shrink2(vec2(20.0, 1.0))), |ui| {
            sheet_style(ui, th);
            let out = egui::ScrollArea::vertical().id_salt(("settings", id)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(self, ui);
                ui.add_space(16.0);
            });
            scroll_hint(ui.painter(), r, th, &out);
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl App {
    /// The page in the place of the MFDs.
    pub(super) fn settings(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, now: f64) {
        let full = ui.max_rect();
        let body = self.settings_head(ui, th, full);
        let wide = body.width() >= WIDE;
        let cols = if wide { 1 } else { ((body.width() + th.gap) / (134.0 + th.gap)).floor().clamp(2.0, 4.0) as usize };
        let rows = Area::ALL.len().div_ceil(cols);
        let h = if wide { ((body.height() + th.gap) / rows as f32 - th.gap).clamp(40.0, 60.0) } else { 52.0 };
        let nav_w = if wide { 236.0 } else { body.width() };
        let w = (nav_w + th.gap) / cols as f32 - th.gap;

        let empty = Frame::default();
        let ctx = ui.ctx().clone();
        let data = Data::new(frame.unwrap_or(&empty), &ctx, &self.monitor, now, false);
        let mut to = None;
        for (k, area) in Area::ALL.into_iter().enumerate() {
            let min = body.min + vec2((k % cols) as f32 * (w + th.gap), (k / cols) as f32 * (h + th.gap));
            let r = Rect::from_min_size(min, vec2(w, h));
            let id = ui.scope_id().with(("area", k));
            let resp = ui.interact(r, id, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, area == self.settings.area, tr(area.title())));
            if resp.clicked() {
                to = Some(area);
            }
            let mut t = TileView::card(r, id, self.area_state(area), tr(area.title()).into(), area == self.settings.area, true);
            t.press = ctx.animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.12);
            t.hovered = resp.hovered();
            self.skin.tile(ui.painter(), &t, &data, th);
        }
        if let Some(area) = to {
            self.settings = Settings { area, ..Default::default() };
        }
        let sheet = if wide { body.with_min_x(body.left() + nav_w + th.gap) } else { body.with_min_y(body.top() + rows as f32 * (h + th.gap)) };
        let area = self.settings.area;
        self.settings_sheet(ui, th, sheet, area.title(), |app, ui| {
            section(ui, th, tr(area.title()));
            match area {
                Area::Display => app.display_area(ui, th),
                Area::Game => app.game_area(ui, th),
                Area::Blueprints => app.blueprints_area(ui, th),
                Area::Texts => app.texts_area(ui, th),
                Area::Web => app.web_area(ui, th),
                Area::Demo => app.demo_area(ui, th),
                Area::Community => community_area(ui, th),
                Area::About => app.about_area(ui, th),
            }
        });
    }

    /// How an area stands, in a word or two.
    fn area_state(&self, area: Area) -> String {
        let h = &self.host;
        let on = |on: bool| tr(if on { "On" } else { "Off" }).to_string();
        match area {
            Area::Display => tr(self.skin.name()).into(),
            Area::Game => h.game_dir().map_or_else(|| tr("No game found").into(), |d| gamelog::channel(&d)),
            Area::Blueprints if self.no_tracker => on(false),
            Area::Blueprints => {
                let marks = h.real_marks();
                format!("{} / {}", marks.iter().filter(|m| **m).count(), marks.len())
            }
            Area::Texts if !h.texts_on => tr(if h.texts_written() { "Still in the game" } else { "Off" }).into(),
            Area::Texts => tr(match h.texts.now().status {
                None => "No game found",
                Some(gametext::Status::Untouched) => "Not written yet",
                Some(s) if s == self.up_to_date() => "Up to date",
                Some(_) => "Write again",
            })
            .into(),
            Area::Web => match &h.web {
                Some(w) => format!("{} {}", w.clients(), tr(if w.clients() == 1 { "device" } else { "devices" })),
                None => on(false),
            },
            Area::Demo => on(h.demo),
            Area::Community => "Discord".into(),
            Area::About => concat!("v", env!("CARGO_PKG_VERSION")).into(),
        }
    }

    /// The area's parts side by side where there is room: `ui.columns` hands out one or two.
    fn halves(ui: &mut Ui, add: impl FnOnce(&mut [Ui])) {
        let n = if ui.available_width() >= 640.0 { 2 } else { 1 };
        ui.spacing_mut().item_spacing.x = 28.0;
        ui.columns(n, |c| {
            c.iter_mut().for_each(|ui| ui.spacing_mut().item_spacing.x = 10.0);
            add(c);
        });
    }

    fn display_area(&mut self, ui: &mut Ui, th: &Theme) {
        Self::halves(ui, |c| {
            let ui = &mut c[0];
            head(ui, th, tr("Theme"));
            let mut pick = skin::SKINS.iter().position(|s| s.id() == self.skin.id()).unwrap_or(0);
            let options: Vec<(usize, &str)> = skin::SKINS.iter().map(|s| tr(s.name())).enumerate().collect();
            if choices(ui, th, &mut pick, &options, 2) {
                self.skin = skin::SKINS[pick];
                skin::install_fonts(ui.ctx(), self.skin.fonts());
            }
            head(ui, th, tr("Language"));
            let mut de = i18n::is_german();
            if segmented(ui, th, &mut de, &[(false, "English"), (true, "Deutsch")]) {
                i18n::set_german(de);
            }
            let ui = c.last_mut().expect("at least one");
            head(ui, th, tr("MFDs per window"));
            segmented(ui, th, &mut self.one_panel, &[(false, "Auto (1–3)"), (true, "1")]);
            ui.add_space(4.0);
            toggle(ui, th, &mut self.show_debug, tr("Server info"), Some(tr("show (FPS, server, network)")));
            if self.show_debug {
                toggle(ui, th, &mut self.monitor.smooth, tr("Smooth Motion on (FPS × 2)"), None);
            }
            head(ui, th, tr("Alarm sound"));
            let who = [(0, tr("Off")), (sound::PC, tr("This PC")), (sound::PAD, tr("Tablet / Browser")), (sound::BOTH, tr("Both"))];
            choices(ui, th, &mut self.alarm, &who, 2);
            if self.alarm != 0 && action(ui, th, tr("Test the alarm"), ui.available_width(), false, false).clicked() {
                if self.alarm & sound::HERE != 0 {
                    sound::alarm();
                }
                if let Some(w) = self.host.web.as_ref().filter(|_| self.alarm & sound::PAD != 0) {
                    w.ring();
                }
            }
            if self.alarm & sound::PAD != 0 && self.host.web.as_ref().is_none_or(|w| w.clients() == 0) {
                caption(ui, th, tr("No tablet or browser is connected at the moment."));
            }
            caption(ui, th, tr("Sounds when you have no helmet on where there is no air. A tablet or browser stays silent until you have tapped the page once."));
        });
        head(ui, th, tr("The LOG page shows"));
        Self::halves(ui, |c| {
            for (i, kind) in stats::KINDS.iter().enumerate() {
                let ui = if i < stats::KINDS.len() / 2 { &mut c[0] } else { c.last_mut().expect("at least one") };
                let mut on = self.log_off & 1 << i == 0;
                if toggle(ui, th, &mut on, tr(kind), None) {
                    self.log_off ^= 1 << i;
                }
            }
        });
    }

    fn game_area(&mut self, ui: &mut Ui, th: &Theme) {
        let game = self.host.game.borrow().clone();
        let mut pick = self.host.pick.borrow().clone();
        let mut connect = false;
        Self::halves(ui, |c| {
            let ui = &mut c[0];
            head(ui, th, tr("Release channel"));
            let more = game.installed.iter().map(String::as_str).filter(|c| !gamelog::CHANNELS.contains(c));
            let names = gamelog::CHANNELS.into_iter().chain(more);
            let options: Vec<(String, String, bool)> = names
                .map(|c| {
                    let there = game.installed.iter().any(|i| i == c);
                    (c.to_string(), if there { c.into() } else { format!("{c} · {}", tr("not installed")) }, there)
                })
                .collect();
            let automatic = [(String::new(), tr("Automatic").to_string(), true)];
            if choices_of(ui, th, &mut pick, &[&automatic[..], &options].concat(), 2) {
                self.host.pick.send_replace(pick.clone());
            }
            let now = game.dir.as_deref().map(gamelog::channel);
            match &now {
                Some(name) if pick.is_empty() => caption(ui, th, &format!("{} {name}", tr("Follows the channel you started last in the launcher. Now:"))),
                Some(name) if gamelog::group(name) == LIVE => caption(ui, th, tr("LIVE and HOTFIX share your blueprints and the passphrase.")),
                Some(_) => caption(ui, th, tr("A test server has blueprints, texts in the game and a passphrase of its own. Those of LIVE stay as they are.")),
                None => caption(ui, th, tr("No game found")),
            }
            if let Some(dir) = &game.dir {
                caption(ui, th, &dir.display().to_string());
                head(ui, th, tr("The game's data"));
                let h = &mut self.host;
                if let Some(ask) = &h.ask {
                    if let Some(e) = &ask.failed {
                        ui.label(egui::RichText::new(format!("{} {}", tr("The last try failed:"), tr(e))).color(th.alert));
                    }
                    caption(ui, th, tr(if h.catalogue.is_ok() { "They are from before the last update." } else { "Not read yet: blueprints, materials and scan signatures are missing." }));
                    caption(ui, th, tr("StarMFD reads Data.p4k only when you allow it, and changes nothing in it."));
                    if action(ui, th, tr("Read the game's data"), ui.available_width(), true, false).clicked() {
                        h.allow(Word::Yes(h.uses()));
                    }
                } else if h.reading.is_some() {
                    caption(ui, th, tr(if h.waits { Catalogue::WAITS } else { Catalogue::READING }));
                } else {
                    caption(ui, th, tr(h.catalogue.as_ref().map_or_else(String::as_str, |_| "Read and up to date.")));
                }
                ui.add_space(4.0);
                let mut ships = h.ships;
                if toggle(ui, th, &mut ships, tr(SHIPS.0), Some(tr(SHIPS.1))) {
                    h.want_ships(ships);
                }
                let mut fonts = h.fonts;
                if toggle(ui, th, &mut fonts, tr(FONTS.0), Some(tr(FONTS.1))) {
                    h.want_fonts(fonts);
                }
                if let Some((what, done)) = h.progress() {
                    ui.add_space(4.0);
                    caption(ui, th, &format!("{} {:.0} %", tr(what), done * 100.0));
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                    progress_bar(ui.painter(), r, done, th);
                } else if h.ships && h.waits && h.reading.is_none() {
                    caption(ui, th, tr(Catalogue::WAITS));
                } else if let Some(e) = &h.export_error {
                    ui.label(egui::RichText::new(format!("{} {}", tr("The 3D models could not be made:"), tr(e))).color(th.alert));
                }
            }

            let ui = c.last_mut().expect("at least one");
            head(ui, th, tr("Address"));
            let addr = ui.add(egui::TextEdit::singleline(&mut self.host.addr).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
            head(ui, th, &format!("Passphrase · {}", group_name(&self.host.group)));
            // it never leaves the PC
            let pass = ui.add(egui::TextEdit::singleline(&mut self.host.passphrase).password(true).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
            if std::mem::take(&mut self.settings.enter) {
                pass.request_focus();
                pass.scroll_to_me(Some(egui::Align::Center));
            }
            ui.add_space(4.0);
            connect = action(ui, th, tr("Connect"), ui.available_width(), true, false).clicked();
            connect |= (addr.lost_focus() || pass.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));

            head(ui, th, tr("Helmet"));
            let hint = tr("hangs the helmet on the armour; hold the tile to take it in the hand. Without it the helmet always goes into the hand. Cloud Imperium has not said whether programs may press keys.");
            toggle(ui, th, &mut self.deck.helmet_key, tr("Helmet tile presses the game's key"), Some(hint));
            if self.deck.helmet_key {
                self.helmet_keys(ui, th);
            }

            head(ui, th, tr("Scanner"));
            use crate::screen::{BLACK, FULL, LIGHT, NO_MONITOR, NO_OCR, OFF};
            segmented(ui, th, &mut self.host.scan_read, &[(OFF, tr("Off")), (LIGHT, tr("Light")), (FULL, tr("Full screen"))]);
            caption(ui, th, tr("Reads the signature off the game's picture while the ship is in scan mode, three times a second, with Windows' text recognition, and shows on the SCAN page what it is once several looks agree. Only signatures the catalogue knows are read. Light costs next to nothing, but a game in full screen may give it only black. Full screen reads that too and may cost a few frames while scanning. Cloud Imperium has not said whether programs may read the picture."));
            if self.host.scan_read == LIGHT && BLACK.load(Ordering::Relaxed) {
                ui.label(egui::RichText::new(tr("Gets no picture of the game: choose Full screen")).color(th.alert));
            }
            if self.host.scan_read == FULL && NO_MONITOR.load(Ordering::Relaxed) {
                ui.label(egui::RichText::new(tr("Gets no picture of this monitor. Move the game's window all onto one monitor, or choose Light.")).color(th.alert));
            }
            if self.host.scan_read != OFF && NO_OCR.load(Ordering::Relaxed) {
                ui.label(egui::RichText::new(tr("Windows has no text recognition for your languages. Add one in its language settings.")).color(th.alert));
            }
        });
        if connect {
            self.reconnect();
        }
    }

    /// The button that shows the helmet key and asks for another.
    fn helmet_keys(&mut self, ui: &mut Ui, th: &Theme) {
        const ESC: [u16; 1] = [1];
        if let Some(seen) = &mut self.settings.listening {
            let down = if cfg!(test) { Vec::new() } else { keys::down() };
            if let Some(chosen) = keys::listen(seen, down) {
                self.settings.listening = None;
                if chosen != ESC {
                    self.host.helmet_keys = chosen;
                }
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
        let text = match &self.settings.listening {
            None => keys::name(&self.host.helmet_keys),
            Some(seen) if seen.is_empty() => tr("Press the keys …").into(),
            Some(seen) => keys::name(seen),
        };
        let waits = self.settings.listening.is_some();
        // Space and Enter press a button too: not while they may be the answer
        if action(ui, th, &text, ui.available_width(), waits, false).clicked() && !waits {
            self.settings.listening = Some(Vec::new());
        }
        caption(ui, th, tr("The key as you have it in the game. Press the button to change it, Esc keeps the old one."));
    }

    fn blueprints_area(&mut self, ui: &mut Ui, th: &Theme) {
        let group = group_name(&self.host.group).to_string();
        let marks = self.host.real_marks();
        let have = marks.iter().filter(|m| **m).count();
        // everybody has some from the start: they are not on the list
        let listed = self.host.real(|b| b.owned.len());
        Self::halves(ui, |c| {
            let ui = &mut c[0];
            let mut on = !self.no_tracker;
            if toggle(ui, th, &mut on, tr("Blueprint tracker"), Some(tr("shows the BLUEPRINTS page and reads new ones from the game's log"))) {
                self.no_tracker = !on;
            }
            let mut seats = !self.foot_only;
            if !self.no_tracker && toggle(ui, th, &mut seats, tr("Also in a ship"), Some(tr("keeps the BLUEPRINTS tab while you sit in a ship or vehicle"))) {
                self.foot_only = !seats;
            }
            if self.no_tracker {
                caption(ui, th, tr("The log is not read. Your list stays as it is; once you switch the tracker on again, StarMFD makes up for what came in between."));
            }
            head(ui, th, &format!("{} · {group}", tr("Collection")));
            ui.label(egui::RichText::new(format!("{have} / {}", marks.len())).font(display(26.0)).color(th.text));

            let ui = c.last_mut().expect("at least one");
            let w = ui.available_width();
            if let Some(live) = self.host.shelf.get(LIVE).filter(|_| self.host.group != LIVE) {
                head(ui, th, tr("Test server"));
                caption(ui, th, tr("It has a list of its own, because accounts there are reset or copied from LIVE now and then."));
                let live = live.blueprints.clone();
                if action(ui, th, tr("Take over the list of LIVE"), w, false, false).clicked() {
                    self.host.change_real(|b| b.take_over(&live));
                }
            }
            head(ui, th, tr("Delete the list"));
            // the two buttons change places, so a double tap deletes nothing
            match self.settings.wipe {
                1 => {
                    ui.label(egui::RichText::new(format!("{} {group}?", tr("Delete the list of"))).color(th.text));
                    caption(ui, th, &format!("{listed} {}", tr("blueprints vanish from StarMFD. Nothing changes in the game.")));
                    match two(ui, th, ("Cancel", false), ("Continue", true)) {
                        (true, _) => self.settings.wipe = 0,
                        (_, true) => self.settings.wipe = 2,
                        _ => {}
                    }
                }
                2 => {
                    ui.label(egui::RichText::new(tr("Really delete all of it?")).color(th.text));
                    caption(ui, th, tr("This cannot be undone. Old logs do not fill the list again."));
                    match two(ui, th, ("Delete for good", true), ("Cancel", false)) {
                        (true, _) => {
                            self.host.change_real(|b| b.wipe(gamelog::now()));
                            self.settings.wipe = 3;
                        }
                        (_, true) => self.settings.wipe = 0,
                        _ => {}
                    }
                }
                _ if listed == 0 => caption(ui, th, tr(if self.settings.wipe == 3 { "The list is deleted." } else { "The list is empty." })),
                _ => {
                    caption(ui, th, tr("Takes every blueprint off the list. The crafting plan stays."));
                    if action(ui, th, tr("Delete the list …"), w, false, false).clicked() {
                        self.settings.wipe = 1;
                    }
                }
            }
        });
    }

    /// The state of texts written with the settings and blueprints as they are now.
    fn up_to_date(&self) -> gametext::Status {
        gametext::Status::Written { made_with: gametext::fingerprint(catalogue(), self.host.text_options, &self.host.real_marks()), patched: false }
    }

    /// What StarMFD adds to the texts in the game, and the buttons that write and undo it.
    fn texts_area(&mut self, ui: &mut Ui, th: &Theme) {
        use gametext::{Options, Status};
        caption(ui, th, tr("Adds to the texts in the game itself, to contracts and ship components. For that, StarMFD puts a global.ini into the game's folder when you press the button. It is always built from the game's own texts: what other programs changed in that file is replaced. The button also lets StarMFD read those texts in Data.p4k."));
        let up_to_date = self.up_to_date();
        let h = &mut self.host;
        let mut on = h.texts_on;
        if toggle(ui, th, &mut on, tr("Use StarMFD's texts"), Some(tr("switched off, the original comes back into the game"))) {
            h.want_texts(on);
        }
        if on && h.main_profile {
            toggle(ui, th, &mut h.texts_auto, tr("Write again by itself"), Some(tr("after the game is closed, when you received new blueprints; the first time takes the button")));
        }
        let now = h.texts.now();
        // the contracts of the game before a patch must not go into the texts of the new one
        let unread = h.ask.is_some() || h.reading.is_some();
        if unread && on {
            caption(ui, th, tr("First let StarMFD read the game's data: ⚙ › Game & channel."));
        }
        let mut job = None;
        match (&now.status, &h.catalogue) {
            (None, _) => caption(ui, th, tr(if now.busy { "Looking for the game …" } else { "No game found" })),
            // what goes into the texts is not known yet
            (_, Err(e)) if on => caption(ui, th, tr(e)),
            (Some(status), _) => {
                let state = match status {
                    _ if now.busy => "One moment …",
                    Status::Untouched if !on => "Nothing of StarMFD is in the game",
                    Status::Written { .. } if !on => "StarMFD's texts are still in the game",
                    Status::Untouched => "Not written yet",
                    Status::Written { patched: true, .. } => "The game has been updated: write the texts again",
                    s if *s == up_to_date => "Written and up to date",
                    Status::Written { .. } => "Your blueprints or these settings have changed: write the texts again",
                };
                ui.add_space(6.0);
                ui.label(egui::RichText::new(tr(state)).color(th.text));
                if let Some(game) = &now.game {
                    caption(ui, th, &game.display().to_string());
                }
                ui.horizontal_wrapped(|ui| {
                    if on && !unread && h.text_options != Options::from_text("") && action(ui, th, tr("Write into the game"), 0.0, !now.busy && *status != up_to_date, false).clicked() {
                        job = Some(Job::Write(h.text_options));
                    }
                    if *status != Status::Untouched && action(ui, th, tr("Restore the original"), 0.0, false, false).clicked() {
                        job = Some(Job::Restore);
                    }
                });
                match &now.result {
                    Some(Ok(done)) => caption(ui, th, tr(done)),
                    Some(Err(e)) => drop(ui.label(egui::RichText::new(e).color(th.alert))),
                    None => {}
                }
            }
        }
        if let Some(job) = job {
            h.text_job(job);
        }
        if !on {
            return;
        }
        ui.add_space(6.0);
        Self::halves(ui, |c| {
            let half = Options::ALL.len().div_ceil(c.len());
            for (k, (_, name, hint, at)) in Options::ALL.into_iter().enumerate() {
                toggle(&mut c[k / half], th, at(&mut h.text_options), tr(name), Some(tr(hint)));
            }
        });
    }

    fn web_area(&mut self, ui: &mut Ui, th: &Theme) {
        self.web_server(ui, th);
        let h = &mut self.host;
        if toggle(ui, th, &mut h.headless, tr("Server mode"), Some(tr("no MFDs here, only serve the tablet"))) && h.headless && !h.web_on {
            h.web_on = true;
            h.start_web(&self.session);
        }
    }

    fn demo_area(&mut self, ui: &mut Ui, th: &Theme) {
        let mut demo = self.session.is_demo();
        if toggle(ui, th, &mut demo, tr("Demo mode"), Some(tr("without the game"))) {
            self.set_demo(demo);
        }
        let Some((mut scenario, mut maker)) = self.session.demo_params() else { return };
        let before = (scenario, maker.clone());
        Self::halves(ui, |c| {
            let ui = &mut c[0];
            head(ui, th, tr("Situation"));
            choices(ui, th, &mut scenario, &Scenario::ALL.map(|s| (s, tr(s.label()))), 2);
            let ui = c.last_mut().expect("at least one");
            head(ui, th, tr("Manufacturer"));
            let names: Vec<&str> = theme::THEMES.iter().map(|(_, t)| t.name).chain(["Unknown"]).collect();
            let mut pick = names.iter().position(|n| *n == maker).unwrap_or(names.len() - 1);
            let options: Vec<(usize, &str)> = names.iter().map(|n| tr(n)).enumerate().collect();
            if choices(ui, th, &mut pick, &options, 3) {
                maker = names[pick].to_string();
            }
        });
        if (scenario, &maker) != (before.0, &before.1) {
            self.session.set_demo_params(scenario, maker);
        }
    }

    fn about_area(&mut self, ui: &mut Ui, th: &Theme) {
        let h = &mut self.host;
        Self::halves(ui, |c| {
            let ui = &mut c[0];
            if toggle(ui, th, &mut h.check_updates, tr("check for updates at startup and every hour"), None) && h.check_updates {
                h.check_again();
            }
            // the waiting update's notes lead, otherwise those of the running version
            let (state, german) = (h.updater.state(), i18n::is_german());
            let waiting = if let update::State::Available(v, notes) = &state { Some((v.as_str(), update::bullets(notes, german))) } else { None };
            let own = update::changes().map(|(v, text)| (v, update::bullets(text, german)));
            for (i, (version, lines)) in waiting.into_iter().chain(own).filter(|n| !n.1.is_empty()).take(CHANGES).enumerate() {
                let title = format!("{} v{version}", tr("New in"));
                if i == 0 {
                    head(ui, th, &title);
                } else {
                    let open = self.settings.unfolded & 1 << i != 0;
                    if fold(ui, th, open, &title) {
                        self.settings.unfolded ^= 1 << i;
                    }
                    if !open {
                        continue;
                    }
                }
                for line in &lines {
                    caption(ui, th, &format!("›  {line}"));
                }
                ui.add_space(8.0);
            }
            let ui = c.last_mut().expect("at least one");
            head(ui, th, tr("Note"));
            caption(ui, th, tr("Several windows: start StarMFD again with --profile <name>."));
            // Developer Terms §3: community releases must say they are independent
            caption(ui, th, tr(INDEPENDENT));
        });
    }

    /// Web server for the iPad: switch, URL and a QR code to scan.
    pub(super) fn web_server(&mut self, ui: &mut Ui, th: &Theme) {
        if toggle(ui, th, &mut self.host.web_on, tr("serve on the local network"), None) {
            self.host.start_web(&self.session);
        }
        let mut new_address = false;
        if let Some(w) = &self.host.web {
            match &w.url() {
                Some(url) => {
                    ui.label(egui::RichText::new(url).monospace().color(theme::legible(th.accent, th.text, &[th.bg.lerp_to_gamma(th.panel, 0.5), th.bg], 4.5)));
                    qr_code(ui, url);
                    ui.label(egui::RichText::new(tr("Scan with the tablet's camera. On an iPad then Share › Add to Home Screen.")).small());
                }
                None => {
                    ui.label(egui::RichText::new(tr("No local network found. Connect this PC to the tablet's network.")).color(th.warn));
                }
            }
            ui.label(format!("{}: {}", tr("Devices connected"), w.clients()));
            new_address = renew(ui, th, &mut self.settings.renew);
        }
        if new_address {
            self.host.web_token = new_token();
            self.host.start_web(&self.session);
        }
        if let Some(e) = &self.host.web_error {
            ui.label(egui::RichText::new(e).color(th.alert));
        }
    }
}

/// The way to the community Discord (requested by the user on 2027-01-01). The address stands there too, for
/// whoever wants it on another device.
#[cfg(not(target_arch = "wasm32"))]
fn community_area(ui: &mut Ui, th: &Theme) {
    ui.label(egui::RichText::new(tr("Help, ideas, bugs and news about StarMFD, in English and German.")).color(th.text));
    if action(ui, th, tr("Open Discord"), 0.0, true, false).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(DISCORD));
    }
    caption(ui, th, DISCORD);
}

/// LIVE and HOTFIX share everything, so both are named.
#[cfg(not(target_arch = "wasm32"))]
fn group_name(group: &str) -> &str {
    if group == LIVE { "LIVE + HOTFIX" } else { group }
}

/// An invite that never expires. README.md and docs/index.html have it too.
#[cfg(not(target_arch = "wasm32"))]
pub(super) const DISCORD: &str = "https://discord.gg/fNS6yaMdSc";

pub(super) const INDEPENDENT: &str = "Unofficial and independent. Neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games. Star Citizen is a trademark of Cloud Imperium Games.";

/// The iPad's own page. The PC's tests draw it too.
#[cfg(any(target_arch = "wasm32", test))]
impl App {
    /// `reach`: the PC answers; without it a reload would end at an empty page. True when the player wants it.
    pub(super) fn pad_settings(&mut self, ui: &mut Ui, th: &Theme, reach: bool, channel: &str) -> bool {
        let full = ui.max_rect();
        let body = self.settings_head(ui, th, full);
        let mut reload = false;
        self.settings_sheet(ui, th, body, "pad", |app, ui| {
            let w = ui.available_width().min(560.0);
            let side = (ui.available_width() - w) / 2.0;
            ui.horizontal_top(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    section(ui, th, tr("Connection"));
                    ui.label(egui::RichText::new(tr(if reach { "Connected to the PC" } else { "StarMFD on the PC is not reachable" })).color(th.text));
                    let channel = if channel.is_empty() { String::new() } else { format!(" · {channel}") };
                    caption(ui, th, &if reach { format!("StarMFD v{}{channel}", env!("CARGO_PKG_VERSION")) } else { tr("Is StarMFD running on the PC, and is this device in the same network?").into() });
                    section(ui, th, tr("Display"));
                    head(ui, th, tr("MFDs per window"));
                    segmented(ui, th, &mut app.one_panel, &[(false, "Auto (1–3)"), (true, "1")]);
                    head(ui, th, tr("Alarm sound"));
                    if action(ui, th, tr("Test the alarm"), w, false, false).clicked() {
                        sound::alarm();
                    }
                    caption(ui, th, tr(if sound::ready() { "This device can play it. If you hear nothing, turn up its volume." } else { "This device does not allow sound yet: tap the page once." }));
                    ui.add_space(10.0);
                    ui.add_enabled_ui(reach, |ui| reload = action(ui, th, tr("Load the page again"), w, false, false).clicked());
                    caption(ui, th, tr(if reach { "Gets the page anew from the PC, if something looks out of date. Your settings stay." } else { "Only once the PC is reachable again: the page would stay empty." }));
                    ui.add_space(16.0);
                    caption(ui, th, tr("Theme, language, demo and everything else is set in StarMFD on the PC."));
                    caption(ui, th, tr(INDEPENDENT));
                });
            });
        });
        reload
    }
}

#[cfg(target_arch = "wasm32")]
impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui, th: &Theme, _frame: Option<&Frame>, _now: f64) {
        let channel = self.session.channel();
        if self.pad_settings(ui, th, self.session.reachable(), &channel) {
            crate::remote::reload();
        }
    }
}
