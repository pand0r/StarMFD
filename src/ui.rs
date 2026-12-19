//! The window: status bar, 1..3 MFD panels side by side, tile grid, settings.

use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    pos2, vec2,
};
use sc_telemetry_client::{ConnectionStatus, Passphrase, PASSPHRASE_HINT};
use sc_telemetry_proto::v1::{game_event::GameEventType, GameState};

use crate::context::{self, Context, Frame};
use crate::demo::{Scenario, Sim};
use crate::pages::{self, Kind, PageId, Tile};
use crate::telemetry::Session;
use crate::theme::{self, Corner, Fader, Theme};
use crate::widgets;

/// Minimum panel width before another MFD panel is added side by side.
const PANEL_MIN_W: f32 = 480.0;
const TILE_MIN_W: f32 = 140.0;
const TILE_MIN_H: f32 = 72.0;
const TILE_MAX_H: f32 = 170.0;
const BAR_H: f32 = 44.0;

pub struct Options {
    pub app_name: String,
    pub demo: bool,
    pub fullscreen: bool,
}

#[derive(Default)]
struct PanelState {
    pages: Vec<PageId>,
    selected: Option<PageId>,
}

pub struct App {
    rt: tokio::runtime::Runtime,
    session: Session,
    sim: Arc<Mutex<Sim>>,
    addr: String,
    passphrase: String,
    pass_error: Option<String>,
    one_panel: bool,
    demo: bool,
    fullscreen: bool,
    show_settings: bool,
    panels: Vec<PanelState>,
    fader: Fader,
    applied: Option<Theme>,
    message: Option<(String, f64)>,
    downed: bool,
}

const DEFAULT_ADDR: &str = "127.0.0.1:2942";

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Options) -> Self {
        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let sim = Arc::new(Mutex::new(Sim::new()));
        let addr = get("addr").unwrap_or_else(|| DEFAULT_ADDR.into());
        let passphrase = get("passphrase").unwrap_or_default();
        let demo = opts.demo || get("demo").as_deref() == Some("1");
        let session = Self::connect(&rt, &sim, demo, &addr, &passphrase).0;
        Self {
            rt,
            session,
            sim,
            addr,
            passphrase,
            pass_error: None,
            one_panel: get("one_panel").as_deref() == Some("1"),
            demo,
            fullscreen: opts.fullscreen,
            show_settings: false,
            panels: Vec::new(),
            fader: Fader::new(),
            applied: None,
            message: None,
            downed: false,
        }
    }

    fn connect(
        rt: &tokio::runtime::Runtime,
        sim: &Arc<Mutex<Sim>>,
        demo: bool,
        addr: &str,
        passphrase: &str,
    ) -> (Session, Option<String>) {
        if demo {
            return (Session::demo(rt.handle(), Arc::clone(sim)), None);
        }
        match Passphrase::parse(passphrase) {
            Ok(p) => (Session::live(rt.handle(), addr.trim(), p), None),
            Err(e) => (Session::live(rt.handle(), addr.trim(), None), Some(e.to_string())),
        }
    }

    fn reconnect(&mut self) {
        let (session, err) = Self::connect(&self.rt, &self.sim, self.demo, &self.addr, &self.passphrase);
        self.session = session;
        self.pass_error = err;
        self.downed = false;
    }

    fn theme_for(frame: Option<&Frame>) -> Theme {
        let seated = matches!(
            context::context(frame),
            Context::Pilot | Context::Driver | Context::Gunner | Context::Crew
        );
        match frame.and_then(|f| f.vehicle.as_ref()).and_then(|v| v.state.as_ref()) {
            Some(v) if seated => theme::for_vehicle(&v.manufacturer, &v.class_name),
            _ => theme::NEUTRAL,
        }
    }

    fn apply_visuals(&mut self, ctx: &egui::Context, th: &Theme) {
        if self.applied.as_ref() == Some(th) {
            return;
        }
        self.applied = Some(*th);
        let mut v = egui::Visuals::dark();
        v.panel_fill = th.bg;
        v.window_fill = th.panel;
        v.extreme_bg_color = th.bg;
        v.override_text_color = Some(th.text);
        v.selection.bg_fill = th.primary.gamma_multiply(0.5);
        v.widgets.inactive.bg_fill = th.panel;
        v.widgets.inactive.weak_bg_fill = th.panel;
        v.widgets.hovered.weak_bg_fill = th.primary.gamma_multiply(0.3);
        v.widgets.active.weak_bg_fill = th.primary.gamma_multiply(0.5);
        v.window_stroke = Stroke::new(1.0, th.primary);
        ctx.set_visuals(v);
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("addr", self.addr.clone());
        // Stored in plain text in the profile folder, like the game keeps it in its own profile.
        storage.set_string("passphrase", self.passphrase.clone());
        storage.set_string("one_panel", if self.one_panel { "1" } else { "0" }.into());
        storage.set_string("demo", if self.demo { "1" } else { "0" }.into());
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let frame = self.session.frame();
        let stale = self.session.stale(frame.as_ref());
        if let Some(f) = &frame {
            for e in f.events.iter().flat_map(|e| &e.events) {
                match e.r#type() {
                    GameEventType::ActorDowned => self.downed = true,
                    GameEventType::ActorSpawn | GameEventType::ActorRespawn | GameEventType::ActorDead => {
                        self.downed = false
                    }
                    _ => {}
                }
            }
        }
        if let Some(r) = self.session.take_result() {
            self.message = Some((r, now));
        }

        let (th, _) = self.fader.update(Self::theme_for(frame.as_ref()), now);
        self.apply_visuals(&ctx, &th);
        // shortcut: fixed 20 Hz repaint matches the telemetry rate; event-driven repaint would save idle CPU.
        ctx.request_repaint_after(std::time::Duration::from_millis(50));

        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.fullscreen = !self.fullscreen;
        }
        if ctx.input(|i| i.viewport().fullscreen) != Some(self.fullscreen) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }

        self.status_bar(ui, &th, frame.as_ref(), stale, now);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap))
            .show(ui, |ui| {
                let pages = context::pages(frame.as_ref());
                let area = ui.available_rect_before_wrap();
                let n = if self.one_panel {
                    1
                } else {
                    ((area.width() / PANEL_MIN_W).floor() as usize).clamp(1, 3).min(pages.len())
                };
                self.panels.resize_with(n, PanelState::default);
                let sep = th.gap * 4.0;
                let w = (area.width() - sep * (n - 1) as f32) / n as f32;
                for i in 0..n {
                    let rect = Rect::from_min_size(
                        pos2(area.left() + i as f32 * (w + sep), area.top()),
                        vec2(w, area.height()),
                    );
                    if i > 0 {
                        let x = rect.left() - sep / 2.0;
                        ui.painter().line_segment(
                            [pos2(x, area.top()), pos2(x, area.bottom())],
                            Stroke::new(1.0, th.primary.gamma_multiply(0.3)),
                        );
                    }
                    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(("panel", i)), |ui| {
                        self.panel(ui, i, &pages, &th, frame.as_ref(), stale, now);
                    });
                }
                ui.allocate_rect(area, Sense::hover());

                let dead = self.session.died() || self.downed;
                if dead && frame.is_some() {
                    let p = ui.painter();
                    p.rect_filled(area, 0.0, th.alert.gamma_multiply(0.25));
                    let text = if self.downed && !self.session.died() { "BEWUSSTLOS" } else { "TOT" };
                    p.text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(64.0), th.alert);
                }
            });

        self.settings(&ctx);
    }
}

impl App {
    fn status_bar(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) {
        egui::Panel::bottom("status")
            .exact_size(BAR_H)
            .frame(egui::Frame::NONE.fill(th.panel).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let status = self.session.status();
                    let (dot, text) = match &status {
                        _ if self.session.is_demo() => (th.accent, "DEMO".to_string()),
                        ConnectionStatus::Connected if stale => (th.warn, "STALE".into()),
                        ConnectionStatus::Connected => (th.primary, "VERBUNDEN".into()),
                        ConnectionStatus::Connecting => (th.warn, "VERBINDE …".into()),
                        ConnectionStatus::Unauthenticated => (th.alert, "PASSPHRASE FALSCH".into()),
                        ConnectionStatus::Stale => (th.warn, "STALE".into()),
                        ConnectionStatus::Disconnected { .. } => (th.alert, "GETRENNT".into()),
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 6.0, dot);
                    ui.label(egui::RichText::new(text).strong().color(th.text));
                    ui.separator();
                    ui.label(egui::RichText::new(context::context(frame).label()).color(th.primary));
                    if let Some(v) = frame.and_then(|f| f.vehicle.as_ref()).and_then(|v| v.state.as_ref()) {
                        ui.separator();
                        ui.label(egui::RichText::new(&v.name).color(th.text));
                    }
                    if let Some((msg, at)) = &self.message {
                        if now - at < 4.0 {
                            ui.separator();
                            ui.label(egui::RichText::new(msg).color(th.accent));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let big = |s: &str| egui::RichText::new(s).size(18.0);
                        if ui.add(egui::Button::new(big("⚙")).min_size(vec2(44.0, 34.0))).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        let fs = if self.fullscreen { "FENSTER" } else { "VOLLBILD" };
                        if ui.add(egui::Button::new(big(fs)).min_size(vec2(44.0, 34.0))).clicked() {
                            self.fullscreen = !self.fullscreen;
                        }
                    });
                });
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn panel(&mut self, ui: &mut Ui, i: usize, pages: &[PageId], th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) {
        let state = &mut self.panels[i];
        if state.pages != pages {
            // Context changed: drop the manual choice, every panel shows its own default page.
            state.pages = pages.to_vec();
            state.selected = None;
        }
        let page = state.selected.unwrap_or(pages[i.min(pages.len() - 1)]);

        // tab row
        let tab_h = 40.0;
        let full = ui.max_rect();
        let tabs = Rect::from_min_size(full.min, vec2(full.width(), tab_h));
        let tab_w = (full.width() - th.gap * (pages.len() - 1) as f32) / pages.len() as f32;
        for (k, p) in pages.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tabs.left() + k as f32 * (tab_w + th.gap), tabs.top()), vec2(tab_w, tab_h));
            let resp = ui.interact(r, ui.scope_id().with(("tab", k)), Sense::click());
            let on = *p == page;
            let fill = if on { th.primary.gamma_multiply(0.35) } else { th.panel };
            frame_shape(ui, r, th, fill, if on { th.primary } else { th.primary.gamma_multiply(0.4) });
            ui.painter().text(r.center(), Align2::CENTER_CENTER, p.label(), FontId::proportional(16.0), if on { th.accent } else { th.text });
            if resp.clicked() {
                self.panels[i].selected = Some(*p);
            }
        }

        let body = Rect::from_min_max(pos2(full.left(), tabs.bottom() + th.gap), full.max);
        let dim = stale || frame.is_none();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            if page == PageId::Status {
                self.status_page(ui, th, frame);
            } else {
                egui::ScrollArea::vertical().id_salt(("scroll", i)).show(ui, |ui| {
                    self.grid(ui, page, th, frame, dim, now, body.height());
                });
            }
        });
    }

    fn status_page(&self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) {
        ui.add_space(12.0);
        let h = |s: &str| egui::RichText::new(s).size(22.0).color(th.primary).strong();
        let t = |s: &str| egui::RichText::new(s).size(16.0).color(th.text);
        match self.session.status() {
            ConnectionStatus::Unauthenticated => {
                ui.label(h("Passphrase abgelehnt"));
                ui.label(t(PASSPHRASE_HINT));
            }
            ConnectionStatus::Connected => {
                let state = frame.and_then(|f| f.game.as_ref()).map(|g| g.state());
                ui.label(h(match state {
                    Some(GameState::Loading) => "Spiel lädt …",
                    Some(GameState::InGame) => "Im Spiel – warte auf Spielerfigur",
                    _ => "Im Hauptmenü",
                }));
            }
            ConnectionStatus::Disconnected { last_error } => {
                ui.label(h("Keine Verbindung zum Spiel"));
                if let Some(e) = last_error {
                    ui.label(t(&e));
                }
            }
            _ => {
                ui.label(h("Verbinde …"));
            }
        }
        if let Some(e) = &self.pass_error {
            ui.label(egui::RichText::new(format!("Passphrase: {e}")).color(th.alert));
        }
        ui.add_space(16.0);
        ui.label(t("Einrichtung im Spielordner, Datei user.cfg:"));
        ui.label(egui::RichText::new(
            "server.game.telemetry.enabled = 1\nserver.game.telemetry.trigger.actions.enabled = 1",
        ).monospace().size(15.0).color(th.accent));
        ui.label(t("Passphrase unter Options > Comms, FOIP, VR & Head Tracking kopieren und über ⚙ eintragen."));
        ui.label(t("Ohne Spiel ausprobieren: ⚙ > Demo-Modus."));
    }

    #[allow(clippy::too_many_arguments)]
    fn grid(&self, ui: &mut Ui, page: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, avail_h: f32) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let tiles: Vec<Tile> = pages::tiles(page)
            .into_iter()
            .filter(|t| has_value(t, f) || t.action.is_some_and(|a| self.session.action(a).is_some()))
            .collect();
        if tiles.is_empty() {
            ui.label(egui::RichText::new("Keine Daten").color(th.text));
            return;
        }

        let w = ui.available_width();
        let cols = ((w + th.gap) / (TILE_MIN_W + th.gap)).floor().max(1.0) as usize;
        let cells = pack(&tiles, cols);
        let rows = cells.iter().zip(&tiles).map(|((_, r), t)| r + t.h as usize).max().unwrap_or(1);
        let cell_w = (w - th.gap * (cols - 1) as f32) / cols as f32;
        let cell_h = ((avail_h - th.gap * (rows - 1) as f32) / rows as f32).clamp(TILE_MIN_H, TILE_MAX_H);
        let total = vec2(w, rows as f32 * cell_h + (rows - 1) as f32 * th.gap);
        let (area, _) = ui.allocate_exact_size(total, Sense::hover());

        for (t, (c, r)) in tiles.iter().zip(cells) {
            let (sw, sh) = ((t.w as usize).min(cols), t.h as usize);
            let rect = Rect::from_min_size(
                pos2(area.left() + c as f32 * (cell_w + th.gap), area.top() + r as f32 * (cell_h + th.gap)),
                vec2(cell_w * sw as f32 + th.gap * (sw - 1) as f32, cell_h * sh as f32 + th.gap * (sh - 1) as f32),
            );
            self.tile(ui, t, rect, cell_h, th, f, dim, now);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(&self, ui: &mut Ui, t: &Tile, rect: Rect, unit: f32, th: &Theme, f: &Frame, dim: bool, now: f64) {
        let action = t.action.and_then(|a| self.session.action(a));
        let id = ui.scope_id().with(t.label).with(t.action);
        let resp = ui.interact(rect, id, if action.is_some() { Sense::click() } else { Sense::hover() });
        let pressed = resp.is_pointer_button_down_on();

        // press → release, so holdable actions send how long the tile was held
        if let (Some(a), Some(name)) = (&action, t.action) {
            let key = id.with("pressed_at");
            let started: Option<f64> = ui.data(|d| d.get_temp(key));
            if pressed && started.is_none() {
                ui.data_mut(|d| d.insert_temp(key, now));
            } else if !pressed && started.is_some() {
                ui.data_mut(|d| d.remove::<f64>(key));
                let held_ms = ((now - started.unwrap()) * 1000.0) as u32;
                let hold = (a.holdable && held_ms >= 250).then_some(held_ms.min(10_000));
                if hold.is_some() || resp.clicked() {
                    self.session.trigger(self.rt.handle(), name, hold);
                }
            }
        }

        let label = if th.uppercase { t.label.to_uppercase() } else { t.label.to_string() };
        let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
        let mut fill = th.panel;
        let mut edge = th.primary.gamma_multiply(if action.is_some() { 0.8 } else { 0.35 });
        let text_col = th.text;

        let value: Option<String> = match t.kind {
            Kind::Text(read) => Some(read(f).unwrap_or_else(|| "—".into())),
            Kind::Flag(read) => {
                let v = read(f);
                if v == Some(true) {
                    fill = th.primary.gamma_multiply(0.28);
                    edge = th.primary;
                }
                Some(match v { Some(true) => "AN", Some(false) => "AUS", None => "—" }.into())
            }
            Kind::Button | Kind::Widget(_) => None,
        };
        if pressed {
            fill = th.primary.gamma_multiply(0.55);
        } else if resp.hovered() && action.is_some() {
            fill = fill.lerp_to_gamma(th.primary, 0.12);
        }
        frame_shape(ui, rect, th, fade(fill), fade(edge));

        let p = ui.painter_at(rect);
        let h = unit;
        let pad = (h * 0.1).clamp(6.0, 12.0);
        let inner = rect.shrink(pad);
        let small = FontId::proportional((h * 0.15).clamp(11.0, 18.0));

        match t.kind {
            Kind::Widget(w) => {
                p.text(inner.left_top(), Align2::LEFT_TOP, &label, small.clone(), fade(th.primary));
                let body = Rect::from_min_max(pos2(inner.left(), inner.top() + small.size + 4.0), inner.max);
                widgets::draw(w, &p, body, f, &faded(th, dim), unit, now);
            }
            Kind::Button => {
                let g = fit(&p, label, (h * 0.24).clamp(13.0, 30.0), inner, fade(text_col));
                p.galley(rect.center() - g.size() / 2.0, g, text_col);
            }
            _ => {
                p.text(inner.left_top(), Align2::LEFT_TOP, &label, small.clone(), fade(th.primary));
                let value = value.unwrap_or_default();
                let lines = value.lines().count().max(1) as f32;
                let size = ((h * 0.32) / lines.sqrt()).clamp(12.0, 40.0);
                let value_rect = Rect::from_min_max(pos2(inner.left(), inner.top() + small.size + 2.0), inner.max);
                let g = fit(&p, value, size, value_rect, fade(th.text));
                let pos = pos2(value_rect.left(), value_rect.center().y - g.size().y / 2.0);
                p.galley(pos, g, th.text);
            }
        }
    }

    fn settings(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let mut reconnect = false;
        egui::Window::new("Einstellungen")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -(BAR_H + 12.0)))
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 32.0;
                egui::Grid::new("settings").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                    ui.label("Adresse");
                    ui.text_edit_singleline(&mut self.addr);
                    ui.end_row();
                    ui.label("Passphrase");
                    ui.add(egui::TextEdit::singleline(&mut self.passphrase).password(true));
                    ui.end_row();
                    ui.label("");
                    if ui.button("Verbinden").clicked() {
                        reconnect = true;
                    }
                    ui.end_row();
                    ui.label("MFDs im Fenster");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.one_panel, false, "Auto (1–3)");
                        ui.radio_value(&mut self.one_panel, true, "1");
                    });
                    ui.end_row();
                    ui.label("Demo-Modus");
                    if ui.checkbox(&mut self.demo, "ohne Spiel").changed() {
                        reconnect = true;
                    }
                    ui.end_row();
                    if self.demo {
                        let mut sim = self.sim.lock().unwrap();
                        ui.label("Situation");
                        egui::ComboBox::from_id_salt("scenario")
                            .selected_text(sim.scenario.label())
                            .show_ui(ui, |ui| {
                                for s in Scenario::ALL {
                                    ui.selectable_value(&mut sim.scenario, s, s.label());
                                }
                            });
                        ui.end_row();
                        ui.label("Hersteller");
                        let current = sim.manufacturer.clone();
                        egui::ComboBox::from_id_salt("maker").selected_text(&current).show_ui(ui, |ui| {
                            for (_, t) in theme::THEMES {
                                ui.selectable_value(&mut sim.manufacturer, t.name.to_string(), t.name);
                            }
                            ui.selectable_value(&mut sim.manufacturer, "Unbekannt".to_string(), "Unbekannt");
                        });
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Mehrere Fenster: StarMFD mit --profile <name> erneut starten.").small());
            });
        self.show_settings = open;
        if reconnect {
            self.reconnect();
        }
    }
}

/// Lays out text at `size` or smaller, so no word is split and it fits inside `area`.
fn fit(p: &egui::Painter, text: String, size: f32, area: Rect, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut size = size;
    let widest = text
        .split_whitespace()
        .map(|w| p.layout_no_wrap(w.to_string(), FontId::proportional(size), color).size().x)
        .fold(0.0, f32::max);
    if widest > area.width() {
        size *= area.width() / widest;
    }
    for _ in 0..6 {
        let g = p.layout(text.clone(), FontId::proportional(size), color, area.width());
        if g.size().y <= area.height() || size <= 9.0 {
            return g;
        }
        size = (size * (area.height() / g.size().y).sqrt().min(0.9)).max(9.0);
    }
    p.layout(text, FontId::proportional(size), color, area.width())
}

fn has_value(t: &Tile, f: &Frame) -> bool {
    match t.kind {
        Kind::Text(r) => r(f).is_some(),
        Kind::Flag(r) => r(f).is_some(),
        Kind::Widget(w) => widgets::has_data(w, f),
        Kind::Button => false,
    }
}

/// Tile outline in the theme's corner style.
fn frame_shape(ui: &Ui, r: Rect, th: &Theme, fill: Color32, edge: Color32) {
    let stroke = Stroke::new(th.stroke, edge);
    match th.corner {
        Corner::Round(rad) => {
            ui.painter().rect(r, rad, fill, stroke, StrokeKind::Inside);
        }
        Corner::Chamfer(c) => {
            let c = c.min(r.height() / 3.0);
            let r = r.shrink(th.stroke / 2.0);
            let pts = vec![
                pos2(r.left() + c, r.top()),
                r.right_top(),
                pos2(r.right(), r.bottom() - c),
                pos2(r.right() - c, r.bottom()),
                r.left_bottom(),
                pos2(r.left(), r.top() + c),
            ];
            ui.painter().add(Shape::convex_polygon(pts, fill, stroke));
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{Kind, Tile};

    fn tile(w: u8, h: u8) -> Tile {
        Tile { label: "", kind: Kind::Button, action: None, w, h }
    }

    #[test]
    fn pack_fills_gaps_next_to_tall_tiles() {
        // 2x2 widget, then four 1x1 tiles in a 3-column grid: two go beside it, two below
        let tiles = [tile(2, 2), tile(1, 1), tile(1, 1), tile(1, 1), tile(1, 1)];
        assert_eq!(pack(&tiles, 3), vec![(0, 0), (2, 0), (2, 1), (0, 2), (1, 2)]);
    }

    #[test]
    fn pack_clamps_wide_tiles_to_the_grid() {
        assert_eq!(pack(&[tile(3, 1), tile(1, 1)], 2), vec![(0, 0), (0, 1)]);
    }
}
