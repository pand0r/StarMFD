//! The start page: what stands in the place of the MFDs while there is no character in the game, and
//! what has to be done once before the game answers. The skins paint it (`Skin::standby`).

use eframe::egui::Vec2;

use super::*;
use crate::skin::Standby;

/// Height of its buttons.
const BUTTON_H: f32 = 46.0;
/// What the start page keeps for itself beside the server info.
const START_H: f32 = 290.0;
#[cfg(not(target_arch = "wasm32"))]
const CFG: &str = "server.game.telemetry.enabled = 1\nserver.game.telemetry.trigger.actions.enabled = 1";

/// What the player pressed.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq)]
enum Pressed {
    Setup,
    Close,
    Enter,
    Demo,
}

/// Title, hint, and whether the game is still being looked for.
fn words(status: &ConnectionStatus, frame: Option<&Frame>) -> (&'static str, &'static str, bool) {
    const SOON: &str = "The MFDs come up once you are in the game.";
    match status {
        ConnectionStatus::Unauthenticated => ("Passphrase rejected", PASSPHRASE_HINT, false),
        ConnectionStatus::Connected => match frame.and_then(|f| f.game.as_ref()).map(|g| g.state()) {
            Some(GameState::Loading) => ("Game is loading …", SOON, false),
            Some(GameState::InGame) => ("In game – waiting for your character", SOON, false),
            _ => ("In main menu", SOON, false),
        },
        _ => ("Waiting for Star\u{a0}Citizen", "StarMFD connects by itself once the game is running.", true),
    }
}

impl App {
    /// The start page, with the server info below it while that is switched on: no second MFD before there is
    /// a character (requested by the user). True when the player pressed "start demo".
    pub(super) fn status_page(&mut self, ui: &mut Ui, th: &Theme, status: ConnectionStatus, frame: Option<&Frame>, dim: bool, now: f64) -> bool {
        // a game that does not run has nothing to tell, and the hint at its setting is only for a setup that
        // is not done (the rule of `wants_setup`; requested by the user on 2027-01-01). The tablet has no setup.
        #[cfg(not(target_arch = "wasm32"))]
        let set_up = !self.host.passphrase.is_empty() && self.host.met;
        #[cfg(target_arch = "wasm32")]
        let set_up = true;
        let away = !matches!(status, ConnectionStatus::Connected | ConnectionStatus::Unauthenticated);
        if !self.show_debug || away && set_up {
            return self.standby_page(ui, th, status, frame, now);
        }
        let r = ui.max_rect();
        // as high as it was in the frame before; where it takes too much from the start page it scrolls
        let id = ui.scope_id().with("info_h");
        let share = r.height() * 0.36;
        let h = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(share).min(r.height() * 0.45).min(r.height() - START_H).max(0.0);
        let info = Rect::from_min_max(pos2(r.left(), r.bottom() - h), r.max);
        ui.scope_builder(UiBuilder::new().max_rect(info), |ui| {
            let out = egui::ScrollArea::vertical().id_salt("info").auto_shrink(false).show(ui, |ui| self.page(ui, PageId::Debug, th, frame, dim, now, share));
            ui.data_mut(|d| d.insert_temp(id, out.content_size.y));
            scroll_hint(ui.painter(), info, th, &out);
        });
        let rest = Rect::from_min_max(r.min, pos2(r.right(), info.top() - th.gap));
        ui.scope_builder(UiBuilder::new().max_rect(rest), |ui| self.standby_page(ui, th, status, frame, now)).inner
    }

    fn standby_page(&mut self, ui: &mut Ui, th: &Theme, status: ConnectionStatus, frame: Option<&Frame>, now: f64) -> bool {
        let r = ui.max_rect();
        let (title, hint, searching) = words(&status, frame);
        #[cfg(target_arch = "wasm32")]
        let (title, hint) = if self.session.reachable() { (title, hint) } else { ("Waiting for StarMFD", "StarMFD on the PC is not reachable") };
        let found = matches!(status, ConnectionStatus::Connected);
        let refused = matches!(status, ConnectionStatus::Unauthenticated);
        let (title, hint) = (th.word(tr(title)), tr(hint));
        // the setup is done on the PC
        #[cfg(target_arch = "wasm32")]
        let (passphrase, labels) = (refused.then_some(false), Vec::<&str>::new());
        #[cfg(not(target_arch = "wasm32"))]
        let (passphrase, buttons) = (Some(found || !refused && !self.host.passphrase.is_empty()), [("Setup", Pressed::Setup), ("Start demo", Pressed::Demo)]);
        // nothing is left to set up once the game answers
        #[cfg(not(target_arch = "wasm32"))]
        let buttons = &buttons[found as usize..];
        #[cfg(not(target_arch = "wasm32"))]
        let labels: Vec<&str> = buttons.iter().map(|b| b.0).collect();
        let channel = self.session.channel();
        let state = tr(if refused {
            "Wrong passphrase"
        } else if found {
            "Connected"
        } else {
            "Connecting …"
        });
        let labels: Vec<String> = labels.into_iter().map(|l| th.word(tr(l))).collect();
        let face = display(self.skin.type_size() + 1.0);
        let wide: f32 = labels.iter().map(|l| ui.painter().layout_no_wrap(l.clone(), face.clone(), th.text).size().x + 24.0 + 12.0).sum();
        let s = Standby {
            title: &title,
            hint,
            channel: &channel,
            state,
            lamps: [(tr("Game"), Some(found || refused)), (tr("Channel"), (!channel.is_empty()).then_some(true)), ("Passphrase", passphrase)],
            searching,
            found,
            buttons: if labels.is_empty() { Vec2::ZERO } else { vec2(wide - 12.0, BUTTON_H) },
            now,
        };
        if searching {
            // shortcut: 30 Hz like the spinner before it; only while the page is open
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.skin.standby(ui.painter(), r, &s, th);
            false
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            // kept while the next try runs, or the line would flicker
            self.unreached = !found && (self.unreached || matches!(status, ConnectionStatus::Disconnected { last_error: Some(_) }));
            let pressed = if !found && self.wants_setup() {
                self.setup_page(ui, th, &s, r)
            } else {
                let at = self.skin.standby(ui.painter(), r, &s, th);
                let mut pressed = None;
                ui.scope_builder(UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (label, (_, what)) in labels.iter().zip(buttons) {
                        if skin_button(ui, self.skin, th, label, face.clone(), false, BUTTON_H).clicked() {
                            pressed = Some(*what);
                        }
                    }
                });
                pressed
            };
            self.pressed(pressed)
        }
    }

    /// Whether the steps show. By themselves only before the first time: without a passphrase the game lets
    /// nobody in, and a game that never answered may lack the two lines (requested by the user on 2026-12-31).
    #[cfg(not(target_arch = "wasm32"))]
    fn wants_setup(&self) -> bool {
        self.setup.unwrap_or(self.host.passphrase.is_empty() || !self.host.met)
    }

    /// True for "start demo", which needs the session.
    #[cfg(not(target_arch = "wasm32"))]
    fn pressed(&mut self, what: Option<Pressed>) -> bool {
        match what {
            Some(Pressed::Setup) => self.setup = Some(true),
            Some(Pressed::Close) => self.setup = Some(false),
            Some(Pressed::Enter) => {
                // back from the settings it is up to the passphrase again
                self.setup = None;
                self.show_settings = true;
                (self.settings.area, self.settings.enter) = (Area::Game, true);
            }
            Some(Pressed::Demo) | None => {}
        }
        what == Some(Pressed::Demo)
    }

    /// The steps, beside the picture where there is room.
    #[cfg(not(target_arch = "wasm32"))]
    fn setup_page(&self, ui: &mut Ui, th: &Theme, s: &Standby, r: Rect) -> Option<Pressed> {
        let mut steps = r.shrink2(vec2(if r.width() > 700.0 { 28.0 } else { 12.0 }, 12.0));
        if r.width() >= 900.0 && r.height() >= 360.0 {
            let d = (steps.width() * 0.34).min(steps.height() - 24.0).min(400.0);
            self.skin.search(ui.painter(), Rect::from_center_size(pos2(steps.left() + d / 2.0, r.center().y), Vec2::splat(d)), s, th);
            steps.min.x += d + 44.0;
        }
        let mut pressed = None;
        ui.scope_builder(UiBuilder::new().max_rect(steps), |ui| {
            let out = egui::ScrollArea::vertical().id_salt("setup").auto_shrink(false).show(ui, |ui| {
                // in the middle while it fits; its height is that of the frame before
                let id = ui.scope_id().with("setup_h");
                let h = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(steps.height());
                ui.add_space(((steps.height() - h) / 2.0).max(0.0));
                let top = ui.cursor().top();
                let title = th.word(tr("Set it up once"));
                let size = fitted(ui.painter(), &title, 32.0, ui.available_width(), display);
                ui.label(egui::RichText::new(title).font(display(size)).color(th.text));
                ui.add_space(10.0);
                pressed = self.setup_steps(ui, th, true);
                let h = ui.cursor().top() - top;
                ui.data_mut(|d| d.insert_temp(id, h));
            });
            scroll_hint(ui.painter(), steps, th, &out);
        });
        pressed
    }

    /// What has to be done once in the game and here. `close`: with a way back to the start page.
    #[cfg(not(target_arch = "wasm32"))]
    fn setup_steps(&self, ui: &mut Ui, th: &Theme, close: bool) -> Option<Pressed> {
        let size = self.skin.type_size() + 3.0;
        let small = |s: &str| egui::RichText::new(s).size(size - 1.5).color(th.ink);
        ui.spacing_mut().item_spacing.y = 8.0;
        let (id, now) = (egui::Id::unique("cfg_copied"), ui.input(|i| i.time));
        let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 2.0);
        let copy = self.step(ui, th, 1, tr("Add these two lines to the file user.cfg in the game folder"), Some(if copied { "Copied" } else { "Copy" }), |ui| {
            let mono = |s: f32| FontId::monospace(s);
            let longest = CFG.lines().max_by_key(|l| l.len()).unwrap_or_default();
            let size = fitted(ui.painter(), longest, 15.0, ui.available_width() - 2.0, mono).max(crate::paint::MIN_TEXT);
            ui.label(egui::RichText::new(CFG).font(mono(size)).color(th.text));
        });
        if copy {
            ui.ctx().copy_text(CFG.into());
            ui.data_mut(|d| d.insert_temp(id, now));
        }
        self.step(ui, th, 2, tr("Copy the passphrase in the game"), None, |ui| {
            ui.label(small("Options › Comms, FOIP, VR & Head Tracking"));
        });
        let mut pressed = None;
        if self.step(ui, th, 3, tr("Enter the passphrase in StarMFD"), Some("Enter"), |ui| {
            if let Some(e) = &self.host.pass_error {
                ui.label(egui::RichText::new(format!("Passphrase: {e}")).size(size - 1.5).color(th.alert));
            }
        }) {
            pressed = Some(Pressed::Enter);
        }
        ui.separator();
        ui.label(small(tr("Or have a look without the game first:")));
        ui.horizontal(|ui| {
            let last = [("Start demo", Pressed::Demo), ("Close", Pressed::Close)];
            for (label, what) in last.into_iter().take(1 + close as usize) {
                if skin_button(ui, self.skin, th, &th.word(tr(label)), display(self.skin.type_size() + 1.0), false, BUTTON_H).clicked() {
                    pressed = Some(what);
                }
            }
        });
        if self.unreached {
            ui.label(small(tr("No connection to Star Citizen yet. Is the game running? It reads the two lines from step 1 only when it starts.")));
        }
        if self.host.passphrase.is_empty() {
            ui.label(small(tr("The passphrase is still missing: steps 2 and 3.")).color(theme::legible(th.warn, th.text, &[th.bg], 4.5)));
        }
        pressed
    }

    /// One step: its number, what to do, and a button beside it or, where it is narrow, below.
    #[cfg(not(target_arch = "wasm32"))]
    fn step(&self, ui: &mut Ui, th: &Theme, n: usize, what: &str, button: Option<&str>, more: impl FnOnce(&mut Ui)) -> bool {
        let press = |ui: &mut Ui, label: &str| skin_button(ui, self.skin, th, &th.word(tr(label)), display(self.skin.type_size() + 1.0), n == 3, BUTTON_H).clicked();
        let mut pressed = false;
        let beside = ui.available_width() > 540.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = if beside { 14.0 } else { 9.0 };
            let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            ui.painter().add(Shape::closed_line(outline(r.shrink(1.0), th.corner), Stroke::new(1.5, th.primary)));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n.to_string(), display(16.0), th.text);
            let w = ui.available_width() - if beside { 170.0 } else { 0.0 };
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.add_space(4.0);
                ui.label(egui::RichText::new(what).size(self.skin.type_size() + 4.0).strong().color(th.text));
                more(ui);
                if let Some(label) = button.filter(|_| !beside) {
                    pressed = press(ui, label);
                }
            });
            if let Some(label) = button.filter(|_| beside) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| pressed = press(ui, label));
            }
        });
        ui.add_space(6.0);
        pressed
    }

    /// The same for the server mode, whose window has other things to show as well: the steps only while
    /// they are wanted, else a button that brings them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn server_standby(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) -> bool {
        let (title, hint, _) = words(&self.session.status(), frame);
        ui.add_space(12.0);
        ui.label(egui::RichText::new(tr(title)).size(22.0).strong().color(th.ink));
        ui.label(tr(hint));
        ui.add_space(12.0);
        let mut pressed = None;
        if self.wants_setup() {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width().min(640.0));
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| pressed = self.setup_steps(ui, th, true));
            });
        } else if bar_button(ui, self.skin, th, &th.word(tr("Setup")), display(12.0), false).clicked() {
            pressed = Some(Pressed::Setup);
        }
        self.pressed(pressed)
    }
}
