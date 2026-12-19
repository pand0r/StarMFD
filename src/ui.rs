//! The window: status bar, 1..3 MFD panels side by side, tile grid, settings.

use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, UiBuilder,
    pos2, vec2,
};
#[cfg(not(target_arch = "wasm32"))]
use sc_telemetry_client::{ConnectionStatus, Passphrase, PASSPHRASE_HINT};
use crate::proto::v1::{game_event::GameEventType, GameState};

use crate::context::{self, Context, Frame};
use crate::debug::{Level, Monitor};
use crate::i18n::{self, tr};
use crate::icons;
use crate::demo::Scenario;
#[cfg(not(target_arch = "wasm32"))]
use crate::demo::Sim;
use crate::pages::{self, Kind, PageId, Switch, Tile};
// The desktop app talks to the game; the web client (iPad) to the desktop app.
#[cfg(not(target_arch = "wasm32"))]
use crate::telemetry::Session;
#[cfg(target_arch = "wasm32")]
use crate::remote::{ConnectionStatus, Session, PASSPHRASE_HINT};
#[cfg(not(target_arch = "wasm32"))]
use crate::update::{self, Updater};
#[cfg(not(target_arch = "wasm32"))]
use crate::web;
use crate::theme::{self, Corner, Fader, Theme};
use crate::widgets::{self, display};

/// Minimum panel width before another MFD panel is added side by side.
const PANEL_MIN_W: f32 = 480.0;
const TILE_MIN_W: f32 = 140.0;
const TILE_MIN_H: f32 = 72.0;
const TILE_MAX_H: f32 = 170.0;
const BAR_H: f32 = 44.0;
/// Context-switch animation per panel, and the delay between panels (s).
const REBOOT_TIME: f32 = 0.9;
const REBOOT_STAGGER: f32 = 0.12;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Options {
    pub app_name: String,
    pub demo: bool,
    pub fullscreen: bool,
    pub headless: bool,
}

#[derive(Default)]
struct PanelState {
    pages: Vec<PageId>,
    selected: Option<PageId>,
}

pub struct App {
    #[cfg(not(target_arch = "wasm32"))]
    host: Host,
    session: Session,
    one_panel: bool,
    #[cfg(not(target_arch = "wasm32"))]
    fullscreen: bool,
    show_settings: bool,
    panels: Vec<PanelState>,
    fader: Fader,
    applied: Option<Theme>,
    message: Option<(String, f64)>,
    downed: bool,
    show_debug: bool,
    monitor: Monitor,
    /// Current context and when it began, for the panels' reboot animation.
    switch: (Context, f64),
}

/// Desktop only: game connection, demo simulator, self-update and the web server for the iPad.
#[cfg(not(target_arch = "wasm32"))]
struct Host {
    rt: tokio::runtime::Runtime,
    ctx: egui::Context,
    sim: Arc<Mutex<Sim>>,
    addr: String,
    passphrase: String,
    pass_error: Option<String>,
    demo: bool,
    /// Server mode: no MFDs on the PC, it only connects the iPad with the game.
    headless: bool,
    check_updates: bool,
    updater: Updater,
    web_on: bool,
    /// Secret path segment of the iPad URL; anyone with it can trigger actions.
    web_token: String,
    web: Option<web::Server>,
    web_error: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_ADDR: &str = "127.0.0.1:2942";

#[cfg(not(target_arch = "wasm32"))]
impl Host {
    fn new(get: &dyn Fn(&str) -> Option<String>, opts: &Options, ctx: &egui::Context) -> (Self, Session) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let check_updates = get("updates").as_deref() != Some("0");
        let updater = Updater::new();
        if check_updates {
            updater.check();
        }
        let headless = opts.headless || get("headless").as_deref() == Some("1");
        let mut host = Self {
            rt,
            ctx: ctx.clone(),
            sim: Arc::new(Mutex::new(Sim::new())),
            addr: get("addr").unwrap_or_else(|| DEFAULT_ADDR.into()),
            passphrase: get("passphrase").unwrap_or_default(),
            pass_error: None,
            demo: opts.demo || get("demo").as_deref() == Some("1"),
            headless,
            check_updates,
            updater,
            // server mode is pointless without the server
            web_on: headless || get("web").as_deref() == Some("1"),
            web_token: get("web_token").unwrap_or_else(new_token),
            web: None,
            web_error: None,
        };
        let session = host.connect();
        host.start_web(&session);
        (host, session)
    }

    /// A new session for the current settings.
    fn connect(&mut self) -> Session {
        self.pass_error = None;
        if self.demo {
            return Session::demo(self.rt.handle(), Arc::clone(&self.sim));
        }
        let pass = Passphrase::parse(&self.passphrase).unwrap_or_else(|e| {
            self.pass_error = Some(e.to_string());
            None
        });
        Session::live(self.rt.handle(), self.addr.trim(), pass)
    }

    /// (Re)starts or stops the web server to match `web_on`.
    fn start_web(&mut self, session: &Session) {
        self.web = None; // frees the port first
        self.web_error = None;
        if self.web_on {
            match web::Server::start(self.rt.handle(), self.web_token.clone(), session.link(), self.ctx.clone()) {
                Ok(s) => self.web = Some(s),
                Err(e) => self.web_error = Some(format!("Port {}: {e}", web::PORT)),
            }
        }
    }
}

/// 64 random bits as hex; `RandomState` is seeded from the OS random generator.
#[cfg(not(target_arch = "wasm32"))]
fn new_token() -> String {
    use std::hash::BuildHasher;
    format!("{:016x}", std::collections::hash_map::RandomState::new().hash_one(0u8))
}

impl App {
    // the web client has no command line
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Options) -> Self {
        let get = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);
        i18n::set_german(get("lang").as_deref() == Some("de"));
        #[cfg(not(target_arch = "wasm32"))]
        let (host, session) = Host::new(&get, &opts, &cc.egui_ctx);
        #[cfg(target_arch = "wasm32")]
        let session = Session::connect(&cc.egui_ctx);
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            host,
            session,
            one_panel: get("one_panel").as_deref() == Some("1"),
            #[cfg(not(target_arch = "wasm32"))]
            fullscreen: opts.fullscreen,
            show_settings: false,
            panels: Vec::new(),
            fader: Fader::new(),
            applied: None,
            message: None,
            downed: false,
            show_debug: get("debug").as_deref() == Some("1"),
            monitor: {
                let mut m = Monitor::default();
                m.smooth = get("smooth").as_deref() == Some("1");
                m
            },
            switch: (Context::Offline, f64::NEG_INFINITY),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reconnect(&mut self) {
        self.session = self.host.connect();
        if let Some(w) = &self.host.web {
            w.set_link(self.session.link());
        }
        self.downed = false;
    }

    /// Demo mode on/off: the desktop app builds a new session, the web client asks the desktop app.
    fn set_demo(&mut self, on: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.host.demo = on;
            self.reconnect();
        }
        #[cfg(target_arch = "wasm32")]
        self.session.set_demo(on);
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
        let flag = |on: bool| if on { "1" } else { "0" }.to_string();
        storage.set_string("one_panel", flag(self.one_panel));
        storage.set_string("lang", if i18n::is_german() { "de" } else { "en" }.into());
        storage.set_string("debug", flag(self.show_debug));
        storage.set_string("smooth", flag(self.monitor.smooth));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let h = &self.host;
            storage.set_string("addr", h.addr.clone());
            // Stored in plain text in the profile folder, like the game keeps it in its own profile.
            storage.set_string("passphrase", h.passphrase.clone());
            storage.set_string("demo", flag(h.demo));
            storage.set_string("headless", flag(h.headless));
            storage.set_string("updates", flag(h.check_updates));
            storage.set_string("web", flag(h.web_on));
            storage.set_string("web_token", h.web_token.clone());
        }
    }

    /// Runs before every `ui()` and also while the window is minimized (then without `ui()`),
    /// so the iPad can switch demo mode while the server window sits in the taskbar.
    #[cfg(not(target_arch = "wasm32"))]
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(on) = self.host.web.as_ref().and_then(|w| w.take_demo_request()) {
            if on != self.host.demo {
                self.set_demo(on);
            }
        }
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
        let game = frame.as_ref().and_then(|f| f.game.as_ref());
        let in_game = game.is_some_and(|g| g.state() == GameState::InGame);
        self.monitor.update(game.and_then(|g| g.debug.as_ref()), in_game, now);
        if let Some(r) = self.session.take_result() {
            // shortcut: parses the "action: STATUS" result line; switch to a typed result if that format changes.
            if let Some((name, status)) = r.split_once(": ") {
                ctx.data_mut(|d| d.insert_temp(ack_id(name), (now, Some(status.to_string()))));
            }
            self.message = Some((r, now));
        }

        let (th, _) = self.fader.update(Self::theme_for(frame.as_ref()), now);
        let current = context::context(frame.as_ref());
        if current != self.switch.0 {
            self.switch = (current, now);
        }
        self.apply_visuals(&ctx, &th);
        #[cfg(not(target_arch = "wasm32"))]
        let headless = self.host.headless;
        #[cfg(target_arch = "wasm32")]
        let headless = false;
        // shortcut: fixed 20 Hz repaint matches the telemetry rate; event-driven repaint would save idle CPU.
        // The server window only shows status: 2 Hz leaves the GPU to the game.
        ctx.request_repaint_after(std::time::Duration::from_millis(if headless { 500 } else { 50 }));

        #[cfg(not(target_arch = "wasm32"))]
        {
            if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
                self.fullscreen = !self.fullscreen;
            }
            if ctx.input(|i| i.viewport().fullscreen) != Some(self.fullscreen) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
        }

        self.status_bar(ui, &th, frame.as_ref(), stale, now);

        #[cfg(not(target_arch = "wasm32"))]
        if headless {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(th.bg).inner_margin(16))
                .show(ui, |ui| self.server_view(ui, &th, frame.as_ref()));
            self.settings(&ctx);
            return;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap))
            .show(ui, |ui| {
                let mut pages = context::pages(frame.as_ref());
                if self.show_debug {
                    pages.push(PageId::Debug);
                }
                let area = ui.available_rect_before_wrap();
                hud_grid(ui.painter(), ui.max_rect(), th.primary);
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
                    // panels reboot one after another
                    let k = ((now - self.switch.1) as f32 - i as f32 * REBOOT_STAGGER) / REBOOT_TIME;
                    if k < 1.0 {
                        reboot(ui.painter(), rect, &th, tr(self.switch.0.label()), k.max(0.0));
                        ctx.request_repaint();
                    }
                }
                ui.allocate_rect(area, Sense::hover());

                let dead = self.session.died() || self.downed;
                if dead && frame.is_some() {
                    let p = ui.painter();
                    p.rect_filled(area, 0.0, th.alert.gamma_multiply(0.25));
                    let text = if self.downed && !self.session.died() { "DOWNED" } else { "DEAD" };
                    p.text(area.center(), Align2::CENTER_CENTER, tr(text), display(64.0), th.alert);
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
                        _ if self.session.is_demo() => (th.accent, "DEMO"),
                        ConnectionStatus::Connected if stale => (th.warn, "STALE"),
                        ConnectionStatus::Connected => (th.primary, "CONNECTED"),
                        ConnectionStatus::Connecting => (th.warn, "CONNECTING …"),
                        ConnectionStatus::Unauthenticated => (th.alert, "WRONG PASSPHRASE"),
                        ConnectionStatus::Stale => (th.warn, "STALE"),
                        ConnectionStatus::Disconnected { .. } => (th.alert, "DISCONNECTED"),
                    };
                    let text = tr(text);
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 9.0, dot.gamma_multiply(0.25));
                    ui.painter().circle_filled(r.center(), 5.0, dot);
                    ui.label(egui::RichText::new(text).strong().color(th.text));
                    ui.separator();
                    ui.label(egui::RichText::new(tr(context::context(frame).label())).color(th.primary));
                    if let Some(v) = frame.and_then(|f| f.vehicle.as_ref()).and_then(|v| v.state.as_ref()) {
                        ui.separator();
                        ui.label(egui::RichText::new(&v.name).color(th.text));
                    }
                    // server trouble is shown even with the debug page off; it needs the game's debug info
                    if let Some(h) = self.monitor.health(now).filter(|h| h.level == Level::Critical || self.show_debug && h.level == Level::Strained) {
                        ui.separator();
                        let (text, col) = if h.level == Level::Critical {
                            let blink = ((now * 4.0).sin() * 0.5 + 0.5) as f32;
                            ("SERVER: CRASH SUSPECTED", th.alert.gamma_multiply(0.55 + 0.45 * blink))
                        } else {
                            ("SERVER: STRAINED", th.warn)
                        };
                        ui.label(egui::RichText::new(tr(text)).strong().color(col))
                            .on_hover_text(h.reasons.iter().map(|r| tr(r)).collect::<Vec<_>>().join("\n"));
                    }
                    if let Some(d) = self.monitor.latest().filter(|_| self.show_debug) {
                        ui.separator();
                        let mut line = format!("FPS {:.0}", d.fps * self.monitor.fps_factor());
                        if let Some(sv) = &d.server {
                            line += &format!(" · SRV {:.0}", sv.fps);
                        }
                        if let Some(n) = &d.network {
                            line += &format!(" · {:.0} ms", n.ping_ms);
                        }
                        ui.label(egui::RichText::new(line).color(th.text));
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
                        #[cfg(not(target_arch = "wasm32"))]
                        self.desktop_buttons(ui, th, now);
                    });
                });
            });
    }

    /// Fullscreen and self-update; the web client has neither.
    #[cfg(not(target_arch = "wasm32"))]
    fn desktop_buttons(&mut self, ui: &mut Ui, th: &Theme, now: f64) {
        let big = |s: &str| egui::RichText::new(s).size(18.0);
        let fs = tr(if self.fullscreen { "WINDOW" } else { "FULLSCREEN" });
        if !self.host.headless && ui.add(egui::Button::new(big(fs)).min_size(vec2(44.0, 34.0))).clicked() {
            self.fullscreen = !self.fullscreen;
        }
        let updater = &self.host.updater;
        let label = match updater.state() {
            update::State::Available(v) => Some((format!("UPDATE v{v}"), String::new())),
            update::State::Installing => Some((tr("UPDATE …").to_string(), String::new())),
            update::State::Ready => Some((tr("RESTART").to_string(), String::new())),
            update::State::Failed(e) => Some((tr("UPDATE FAILED").to_string(), e)),
            update::State::Idle => None,
        };
        if let Some((text, err)) = label {
            let b = egui::Button::new(egui::RichText::new(text).strong().color(th.bg)).fill(th.accent).min_size(vec2(44.0, 34.0));
            let resp = ui.add(b);
            let resp = if err.is_empty() { resp } else { resp.on_hover_text(err) };
            if resp.clicked() {
                match updater.state() {
                    update::State::Available(_) | update::State::Failed(_) => updater.install(),
                    update::State::Ready => match update::restart() {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.message = Some((e.to_string(), now)),
                    },
                    _ => {}
                }
            }
        }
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
        let ctx = ui.ctx().clone();
        for (k, p) in pages.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tabs.left() + k as f32 * (tab_w + th.gap), tabs.top()), vec2(tab_w, tab_h));
            let tab_id = ui.scope_id().with(("tab", k));
            let resp = ui.interact(r, tab_id, Sense::click());
            let a = ctx.animate_bool_with_time(tab_id.with("on"), *p == page, 0.25);
            let fill = th.panel.lerp_to_gamma(th.primary, 0.3 * a);
            frame_shape(ui, r, th, fill, th.primary.gamma_multiply(0.4 + 0.6 * a), a);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, tr(p.label()), display(14.0), th.text.lerp_to_gamma(th.accent, a));
            if resp.clicked() {
                self.panels[i].selected = Some(*p);
            }
        }
        // underline glides to the active tab
        let active = pages.iter().position(|p| *p == page).unwrap_or(0) as f32;
        let x = ctx.animate_value_with_time(ui.scope_id().with("tab_line"), active, 0.25);
        let left = tabs.left() + x * (tab_w + th.gap) + tab_w * 0.2;
        let bar = Rect::from_min_max(pos2(left, tabs.bottom() - 3.0), pos2(left + tab_w * 0.6, tabs.bottom() - 1.0));
        ui.painter().rect_filled(bar.expand(2.0), 2.0, th.accent.gamma_multiply(0.25));
        ui.painter().rect_filled(bar, 1.0, th.accent);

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
                ui.label(h(tr("Passphrase rejected")));
                ui.label(t(PASSPHRASE_HINT));
            }
            ConnectionStatus::Connected => {
                let state = frame.and_then(|f| f.game.as_ref()).map(|g| g.state());
                ui.label(h(tr(match state {
                    Some(GameState::Loading) => "Game is loading …",
                    Some(GameState::InGame) => "In game – waiting for your character",
                    _ => "In main menu",
                })));
            }
            ConnectionStatus::Disconnected { last_error } => {
                ui.label(h(tr("No connection to the game")));
                if let Some(e) = last_error {
                    ui.label(t(&e));
                }
            }
            _ => {
                ui.label(h(tr("Connecting …")));
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = &self.host.pass_error {
            ui.label(egui::RichText::new(format!("Passphrase: {e}")).color(th.alert));
        }
        ui.add_space(16.0);
        ui.label(t(tr("Setup in the game folder, file user.cfg:")));
        ui.label(egui::RichText::new(
            "server.game.telemetry.enabled = 1\nserver.game.telemetry.trigger.actions.enabled = 1",
        ).monospace().size(15.0).color(th.accent));
        // the web client has no passphrase field: it never travels over the network
        ui.label(t(tr(if cfg!(target_arch = "wasm32") {
            "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it in StarMFD on the PC under ⚙."
        } else {
            "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it under ⚙."
        })));
        ui.label(t(tr("Try it without the game: ⚙ > Demo mode.")));
    }

    #[allow(clippy::too_many_arguments)]
    fn grid(&self, ui: &mut Ui, page: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, avail_h: f32) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let tiles: Vec<Tile> = pages::tiles(page)
            .into_iter()
            .filter(|t| has_value(t, f) || t.current(f).1.is_some_and(|a| self.session.action(a).is_some()))
            .collect();
        if tiles.is_empty() {
            if page == PageId::Debug {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr("No debug info from the game")).size(20.0).color(th.primary));
                ui.label(egui::RichText::new(tr("Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:")).color(th.text));
                ui.label(egui::RichText::new("server.game.telemetry.debug.displayinfo = 1").monospace().color(th.accent));
            } else {
                ui.label(egui::RichText::new(tr("No data")).color(th.text));
            }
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
        let (cur_label, cur_action) = t.current(f);
        let action = cur_action.and_then(|a| self.session.action(a));
        let id = ui.scope_id().with(t.label).with(t.action);
        let resp = ui.interact(rect, id, if action.is_some() { Sense::click() } else { Sense::hover() });
        let pressed = resp.is_pointer_button_down_on();

        // press → release, so holdable actions send how long the tile was held
        if let (Some(a), Some(name)) = (&action, cur_action) {
            let key = id.with("pressed_at");
            let started: Option<f64> = ui.data(|d| d.get_temp(key));
            if pressed && started.is_none() {
                ui.data_mut(|d| d.insert_temp(key, now));
                if let Some(pos) = resp.interact_pointer_pos() {
                    ui.data_mut(|d| d.insert_temp(id.with("ripple"), (pos, now)));
                }
            } else if !pressed && started.is_some() {
                ui.data_mut(|d| d.remove::<f64>(key));
                let held_ms = ((now - started.unwrap()) * 1000.0) as u32;
                let hold = (a.holdable && held_ms >= 250).then_some(held_ms.min(10_000));
                if hold.is_some() || resp.clicked() {
                    self.session.trigger(name, hold);
                    ui.data_mut(|d| d.insert_temp(ack_id(name), (now, None::<String>)));
                    if let Kind::Ignition(read) = t.kind {
                        // start or shutdown sequence, played until the game reports the new state
                        ui.data_mut(|d| d.insert_temp(id.with("ignite"), (now, read(f) != Some(true))));
                    }
                }
            }
        }

        let label = if th.uppercase { tr(cur_label).to_uppercase() } else { tr(cur_label).to_string() };
        let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
        let ctx = ui.ctx().clone();

        // switch state (with in-between), "game still switching" flag, value text
        let (state, busy, value): (Option<Switch>, bool, Option<String>) = match t.kind {
            Kind::Text(read) => (None, false, Some(read(f).map_or_else(|| "—".into(), |v| tr(&v).to_string()))),
            Kind::Flag(read) => {
                let s = read(f).map(Switch::from);
                (s, false, Some(switch_text(s)))
            }
            Kind::Switch(read) => {
                let s = read(f);
                (s, matches!(s, Some(Switch::Moving { .. })), Some(switch_text(s)))
            }
            Kind::Mode(read) => match read(f) {
                Some((mode, b)) => (None, b, Some(tr(&mode).to_string())),
                None => (None, false, Some("—".into())),
            },
            // the value only marks the power state, so its change plays the flash
            Kind::Ignition(read) => (None, false, Some(if read(f) == Some(true) { "1" } else { "0" }.into())),
            Kind::Button | Kind::Widget(_) => (None, false, None),
        };
        // ignition / shutdown sequence: (progress 0..1, starting)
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
        let powered = matches!(t.kind, Kind::Ignition(read) if read(f) == Some(true));
        // plain buttons have no state in the game: show at least whether it took the key press
        let ack: Option<(f64, Option<String>)> =
            cur_action.filter(|_| matches!(t.kind, Kind::Button)).and_then(|a| ctx.data(|d| d.get_temp(ack_id(a))));
        let pending = matches!(&ack, Some((at, None)) if now - at < 5.0);
        let ack_text = match &ack {
            Some((at, Some(st))) if now - at < 2.0 => Some(ack_label(st)),
            _ => None,
        };
        let busy = busy || ignition.is_some() || pending;
        let busy_col = if matches!(ignition, Some((_, true))) { th.accent } else { th.warn };
        let switchy = matches!(t.kind, Kind::Flag(_) | Kind::Switch(_));
        let on = state == Some(Switch::On);

        // eased amounts, so colours and glow fade instead of snapping
        let t_on = ctx.animate_bool_with_time(id.with("on"), on, 0.3);
        let t_press = ctx.animate_bool_with_time(id.with("press"), pressed, 0.12);
        let blink = ((now * std::f64::consts::TAU * 1.2).sin() * 0.5 + 0.5) as f32;

        let mut fill = th.panel.lerp_to_gamma(th.primary, 0.28 * t_on);
        let mut edge = th.primary.gamma_multiply(if action.is_some() { 0.8 } else { 0.35 }).lerp_to_gamma(th.primary, t_on);
        let mut glow = t_on.max(t_press);
        if busy {
            fill = fill.lerp_to_gamma(busy_col, 0.1);
            edge = busy_col;
            glow = 0.3 + 0.7 * blink;
        } else if powered {
            edge = th.alert.gamma_multiply(0.7);
        }
        if resp.hovered() && action.is_some() {
            fill = fill.lerp_to_gamma(th.primary, 0.12);
        }
        fill = fill.lerp_to_gamma(th.primary, 0.45 * t_press);
        frame_shape(ui, rect, th, fade(fill), fade(edge), glow);

        let p = ui.painter_at(rect);
        let mut animating = busy;

        // value change: remember the old text for the cross-fade and the outline pulse
        let shown = value.clone().unwrap_or_default();
        let key = id.with("value");
        let (old, changed) = ctx.data_mut(|d| {
            let (prev, cur, at) = d.get_temp::<(String, String, f64)>(key).unwrap_or((String::new(), shown.clone(), f64::NEG_INFINITY));
            if cur != shown {
                d.insert_temp(key, (cur.clone(), shown.clone(), now));
                (cur, now)
            } else {
                d.insert_temp(key, (prev.clone(), cur, at));
                (prev, at)
            }
        });
        let since = (now - changed) as f32;
        // only discrete changes animate; measured values (speed, G) change every frame
        let discrete = switchy || matches!(t.kind, Kind::Mode(_) | Kind::Ignition(_));
        if since < 0.6 && discrete {
            // light pulse expanding out of the frame
            let k = since / 0.6;
            let ring = outline(rect.expand(8.0 * ease(k)), th.corner);
            ui.painter().add(Shape::closed_line(ring, Stroke::new(2.0 * (1.0 - k), edge.gamma_multiply(1.0 - k))));
            animating = true;
        }

        // touch ripple from where the tile was pressed
        if let Some((pos, at)) = ui.data(|d| d.get_temp::<(egui::Pos2, f64)>(id.with("ripple"))) {
            let k = ((now - at) / 0.5) as f32;
            if k < 1.0 {
                let radius = rect.size().length() * ease(k);
                p.circle_filled(pos, radius, th.accent.gamma_multiply(0.3 * (1.0 - k)));
                animating = true;
            }
        }

        // in-between state: a light band sweeping across the tile
        if busy {
            let band = rect.width() * 0.35;
            let x = rect.left() - band + ((now * 0.7).fract() as f32) * (rect.width() + 2.0 * band);
            let col = busy_col.gamma_multiply(0.22);
            let mut mesh = egui::Mesh::default();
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
        if animating {
            ctx.request_repaint();
        }

        let h = unit;
        let pad = (h * 0.1).clamp(6.0, 12.0);
        let inner = rect.shrink(pad);
        let small = FontId::proportional((h * 0.15).clamp(11.0, 18.0));
        let icon = icons::for_tile(t, cur_action, f);
        let icon_col = fade(if busy {
            busy_col
        } else if powered {
            th.alert
        } else {
            th.primary.lerp_to_gamma(th.accent, t_on)
        });

        match t.kind {
            Kind::Widget(w) => {
                p.text(inner.left_top(), Align2::LEFT_TOP, &label, small.clone(), fade(th.primary));
                let body = Rect::from_min_max(pos2(inner.left(), inner.top() + small.size + 4.0), inner.max);
                widgets::draw(w, &p, body, f, &faded(th, dim), unit, now, &self.monitor);
            }
            Kind::Button | Kind::Ignition(_) => {
                let size = (h * 0.2).clamp(12.0, 24.0);
                let (label, text_col) = match (ignition, ack_text) {
                    (Some((_, to_on)), _) => (tr(if to_on { "STARTING …" } else { "SHUTTING DOWN …" }).to_string(), th.text),
                    (None, Some((text, ok))) => (tr(text).to_string(), if ok { th.accent } else { th.warn }),
                    (None, None) => (label, th.text),
                };
                match icon {
                    Some(src) if inner.height() > 56.0 => {
                        let side = (inner.height() * 0.5).min(inner.width() * 0.4) * (1.0 - 0.08 * t_press);
                        let text_rect = Rect::from_min_max(pos2(inner.left(), inner.bottom() - size * 1.3), inner.max);
                        let icon_rect = Rect::from_center_size(
                            pos2(inner.center().x, (inner.top() + text_rect.top()) / 2.0),
                            vec2(side, side),
                        );
                        if matches!(t.kind, Kind::Ignition(_)) {
                            self.ignition_ring(&p, icon_rect, th, ignition, powered, since, now);
                        }
                        let icon_rect = if matches!(t.kind, Kind::Ignition(_)) { icon_rect.shrink(side * 0.2) } else { icon_rect };
                        egui::Image::new(src).tint(icon_col.lerp_to_gamma(th.accent, t_press)).paint_at(ui, icon_rect);
                        let g = fit(&p, label, size, text_rect, fade(text_col), false);
                        p.galley(pos2(inner.center().x - g.size().x / 2.0, text_rect.top()), g, th.text);
                    }
                    _ => {
                        let g = fit(&p, label, (h * 0.24).clamp(13.0, 30.0), inner, fade(text_col), false);
                        p.galley(rect.center() - g.size() / 2.0, g, th.text);
                    }
                }
            }
            _ => {
                p.text(inner.left_top(), Align2::LEFT_TOP, &label, small.clone(), fade(th.primary));
                if switchy || busy {
                    // status LED: grows a halo when switching on, blinks amber while in between
                    let led = pos2(inner.right() - 5.0, inner.top() + small.size / 2.0);
                    if busy {
                        p.circle_filled(led, 9.0, th.warn.gamma_multiply(0.25 * blink));
                        p.circle_filled(led, 4.5, fade(th.warn.gamma_multiply(0.4 + 0.6 * blink)));
                    } else {
                        p.circle_filled(led, 4.0 + 5.0 * t_on, th.accent.gamma_multiply(0.2 * t_on));
                        p.circle_stroke(led, 4.5, Stroke::new(1.0, fade(th.text.gamma_multiply(0.4 * (1.0 - t_on)))));
                        p.circle_filled(led, 4.5 * t_on, fade(th.accent));
                    }
                }
                let mut value_rect = Rect::from_min_max(pos2(inner.left(), inner.top() + small.size + 2.0), inner.max);
                if let Some(src) = icon {
                    let side = (value_rect.height() * 0.62).min(value_rect.width() * 0.3).min(44.0);
                    let icon_rect = Rect::from_center_size(pos2(value_rect.right() - side / 2.0, value_rect.center().y), vec2(side, side));
                    let tint = icon_col.gamma_multiply(0.8);
                    match icons::pair(cur_action).filter(|_| state.is_some()) {
                        Some((off_icon, on_icon)) => {
                            let k = ctx.animate_bool_with_time(id.with("flip"), on, 0.45);
                            flip(&p, off_icon, on_icon, icon_rect, k, tint, th.accent);
                        }
                        None => egui::Image::new(src).tint(tint).paint_at(ui, icon_rect),
                    }
                    value_rect.max.x -= side + 6.0;
                }
                let text_col = fade(if matches!(state, Some(Switch::Moving { .. })) { th.warn } else { th.text });
                let draw = |text: String, alpha: f32, dy: f32| {
                    let lines = text.lines().count().max(1) as f32;
                    let size = ((h * 0.3) / lines.sqrt()).clamp(12.0, 36.0);
                    let g = fit(&p, text, size, value_rect, text_col.gamma_multiply(alpha), lines <= 1.0);
                    p.galley(pos2(value_rect.left(), value_rect.center().y - g.size().y / 2.0 + dy), g, text_col);
                };
                // cross-fade: the old value slides up and out, the new one in from below
                const FADE: f32 = 0.25;
                if since < FADE && discrete && !old.is_empty() {
                    let a = ease(since / FADE);
                    draw(old, 1.0 - a, -10.0 * a);
                    draw(shown, a, 10.0 * (1.0 - a));
                    ctx.request_repaint();
                } else {
                    draw(shown, 1.0, 0.0);
                }
            }
        }
    }

    /// Ring around the ignition icon: charges up while starting, drains while shutting down,
    /// stays lit red while the ship runs, and flashes when the game reports the new state.
    #[allow(clippy::too_many_arguments)]
    fn ignition_ring(&self, p: &egui::Painter, r: Rect, th: &Theme, seq: Option<(f32, bool)>, powered: bool, since: f32, now: f64) {
        let c = r.center();
        let rad = r.width() * 0.55;
        let width = (r.width() * 0.07).clamp(2.0, 5.0);
        widgets::arc(p, c, rad, -90.0, 270.0, Stroke::new(width, th.primary.gamma_multiply(0.15)));
        match seq {
            Some((k, true)) => {
                widgets::glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * ease(k), width, th.accent);
                // spinning spark while the reactor spools up
                let a = (now * 540.0 % 360.0) as f32;
                widgets::glow_arc(p, c, rad + width * 1.6, a, a + 40.0, width * 0.6, th.accent.gamma_multiply(0.9));
            }
            Some((k, false)) => widgets::glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * (1.0 - ease(k)), width, th.alert),
            None if powered => widgets::arc(p, c, rad, -90.0, 270.0, Stroke::new(width, th.alert.gamma_multiply(0.6))),
            None => {}
        }
        if since < 0.6 {
            let k = since / 0.6;
            let col = if powered { th.accent } else { th.alert };
            p.circle_filled(c, rad * (0.8 + 2.5 * ease(k)), col.gamma_multiply(0.35 * (1.0 - k)));
        }
    }

    fn settings(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        #[cfg(not(target_arch = "wasm32"))]
        let mut reconnect = false;
        let mut demo_to = None;
        egui::Window::new(tr("Settings"))
            .id(egui::Id::unique("settings_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -(BAR_H + 12.0)))
            .show(ctx, |ui| {
                // the QR code makes it taller than small windows; title bar and status bar stay free
                egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - BAR_H - 80.0).show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 32.0;
                    egui::Grid::new("settings").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                        ui.label(tr("Language"));
                        let mut de = i18n::is_german();
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut de, false, "English");
                            ui.radio_value(&mut de, true, "Deutsch");
                        });
                        i18n::set_german(de);
                        ui.end_row();
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            self.connection_rows(ui, &mut reconnect);
                            ui.label(tr("Server mode"));
                            let h = &mut self.host;
                            if ui.checkbox(&mut h.headless, tr("no MFDs here, only serve the iPad")).changed() && h.headless && !h.web_on {
                                h.web_on = true;
                                h.start_web(&self.session);
                            }
                            ui.end_row();
                        }
                        ui.label(tr("MFDs per window"));
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.one_panel, false, "Auto (1–3)");
                            ui.radio_value(&mut self.one_panel, true, "1");
                        });
                        ui.end_row();
                        ui.label(tr("Debug info"));
                        ui.vertical(|ui| {
                            ui.checkbox(&mut self.show_debug, tr("show (FPS, server, network)"));
                            ui.checkbox(&mut self.monitor.smooth, tr("Smooth Motion on (FPS × 2)"));
                        });
                        ui.end_row();
                        ui.label(tr("Demo mode"));
                        let mut demo = self.session.is_demo();
                        if ui.checkbox(&mut demo, tr("without the game")).changed() {
                            demo_to = Some(demo);
                        }
                        ui.end_row();
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            ui.label("Updates");
                            ui.horizontal(|ui| {
                                let h = &mut self.host;
                                if ui.checkbox(&mut h.check_updates, tr("check at startup")).changed() && h.check_updates {
                                    h.updater.check();
                                }
                                ui.label(egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION"))).weak());
                            });
                            ui.end_row();
                        }
                        if let Some((mut scenario, mut maker)) = self.session.demo_params() {
                            let before = (scenario, maker.clone());
                            ui.label(tr("Situation"));
                            egui::ComboBox::from_id_salt("scenario")
                                .selected_text(tr(scenario.label()))
                                .show_ui(ui, |ui| {
                                    for s in Scenario::ALL {
                                        ui.selectable_value(&mut scenario, s, tr(s.label()));
                                    }
                                });
                            ui.end_row();
                            ui.label(tr("Manufacturer"));
                            let current = tr(&maker).to_string();
                            egui::ComboBox::from_id_salt("maker").selected_text(current).show_ui(ui, |ui| {
                                for (_, t) in theme::THEMES {
                                    ui.selectable_value(&mut maker, t.name.to_string(), t.name);
                                }
                                ui.selectable_value(&mut maker, "Unknown".to_string(), tr("Unknown"));
                            });
                            ui.end_row();
                            if (scenario, &maker) != (before.0, &before.1) {
                                self.session.set_demo_params(scenario, maker);
                            }
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        self.web_rows(ui);
                    });
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(tr("Several windows: start StarMFD again with --profile <name>.")).small());
                    }
                });
            });
        self.show_settings = open;
        if let Some(on) = demo_to {
            self.set_demo(on);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if reconnect {
            self.reconnect();
        }
    }

    /// Game address and passphrase; the passphrase never leaves the PC.
    #[cfg(not(target_arch = "wasm32"))]
    fn connection_rows(&mut self, ui: &mut Ui, reconnect: &mut bool) {
        ui.label(tr("Address"));
        ui.text_edit_singleline(&mut self.host.addr);
        ui.end_row();
        ui.label("Passphrase");
        ui.add(egui::TextEdit::singleline(&mut self.host.passphrase).password(true));
        ui.end_row();
        ui.label("");
        if ui.button(tr("Connect")).clicked() {
            *reconnect = true;
        }
        ui.end_row();
    }

    /// Web server for the iPad: switch, URL and a QR code to scan.
    #[cfg(not(target_arch = "wasm32"))]
    fn web_rows(&mut self, ui: &mut Ui) {
        ui.label("iPad / Browser");
        ui.vertical(|ui| self.web_server(ui));
        ui.end_row();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn web_server(&mut self, ui: &mut Ui) {
        if ui.checkbox(&mut self.host.web_on, tr("serve on the local network")).changed() {
            self.host.start_web(&self.session);
        }
        if let Some(w) = &self.host.web {
            ui.label(egui::RichText::new(&w.url).monospace());
            qr_code(ui, &w.url);
            ui.label(egui::RichText::new(tr("Scan with the iPad camera, then Share › Add to Home Screen.")).small());
            ui.label(format!("{}: {}", tr("iPads connected"), w.clients()));
        }
        if let Some(e) = &self.host.web_error {
            ui.label(egui::RichText::new(e).color(Color32::from_rgb(255, 90, 90)));
        }
    }

    /// Server mode: instead of the MFDs only what it takes to connect the iPad, and the game setup while offline.
    #[cfg(not(target_arch = "wasm32"))]
    fn server_view(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(tr("SERVER MODE")).font(display(22.0)).color(th.primary));
                ui.label(tr("The MFDs are shown on the iPad."));
                ui.add_space(12.0);
                self.web_server(ui);
                ui.add_space(8.0);
                if ui.button(tr("Show MFDs here")).clicked() {
                    self.host.headless = false;
                }
                if !self.session.is_demo() && !matches!(self.session.status(), ConnectionStatus::Connected) {
                    self.status_page(ui, th, frame);
                }
            });
        });
    }
}

/// Dark modules on white with the 4-module quiet zone scanners expect.
#[cfg(not(target_arch = "wasm32"))]
fn qr_code(ui: &mut Ui, text: &str) {
    let Ok(code) = qrcode::QrCode::new(text) else { return };
    let (n, quiet, module) = (code.width(), 4, 4.0);
    let side = (n + 2 * quiet) as f32 * module;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::WHITE);
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            let at = vec2((i % n + quiet) as f32, (i / n + quiet) as f32) * module;
            p.rect_filled(Rect::from_min_size(rect.min + at, vec2(module, module)), 0.0, Color32::BLACK);
        }
    }
}

/// Lays out text at `size` or smaller, so no word is split and it fits inside `area`.
/// `big` selects the display font (values), otherwise the body font (labels).
fn fit(p: &egui::Painter, text: String, size: f32, area: Rect, color: Color32, big: bool) -> std::sync::Arc<egui::Galley> {
    let font = |s: f32| if big { display(s) } else { FontId::proportional(s) };
    // Keep each line whole if that costs at most 60% of the size: wrapped values ("36." / "8 °C") read badly.
    let one_line = p.layout_no_wrap(text.clone(), font(size), color);
    let shrink = (area.width() * 0.95 / one_line.size().x).min(1.0);
    if shrink >= 0.4 && one_line.size().y * shrink <= area.height() {
        return if shrink < 1.0 { p.layout_no_wrap(text, font(size * shrink), color) } else { one_line };
    }
    let mut size = size;
    let widest = text
        .split_whitespace()
        .map(|w| p.layout_no_wrap(w.to_string(), font(size), color).size().x)
        .fold(0.0, f32::max);
    // 0.95: room for rounding, otherwise egui breaks a word that measures exactly the width
    if widest > area.width() * 0.95 {
        size *= area.width() * 0.95 / widest;
    }
    for _ in 0..6 {
        let g = p.layout(text.clone(), font(size), color, area.width());
        if g.size().y <= area.height() || size <= 9.0 {
            return g;
        }
        size = (size * (area.height() / g.size().y).sqrt().min(0.9)).max(9.0);
    }
    p.layout(text, font(size), color, area.width())
}

fn switch_text(s: Option<Switch>) -> String {
    tr(match s {
        Some(Switch::On) => "ON",
        Some(Switch::Off) => "OFF",
        Some(Switch::Moving { to_on: true }) => "DEPLOYING",
        Some(Switch::Moving { to_on: false }) => "RETRACTING",
        None => "—",
    })
    .into()
}

/// Ease-out cubic, 0..1.
/// Where a button keeps its last trigger: (when, game's answer once it arrived).
fn ack_id(action: &str) -> egui::Id {
    egui::Id::unique(("ack", action))
}

/// Tile text for the game's answer to a trigger, and whether it was accepted.
fn ack_label(status: &str) -> (&'static str, bool) {
    match status {
        s if s.starts_with("OK") => ("SENT", true),
        "FILTERED" => ("BLOCKED", false),
        "RATE_LIMITED" => ("TOO FAST", false),
        "MAP_INACTIVE" => ("NOT ACTIVE", false),
        _ => ("ERROR", false),
    }
}

/// MFD reboot after a context switch, `k` running 0 → 1: the panel flashes and goes dark, a scan
/// line sweeps down and reveals the new page, the context name glows in the middle.
fn reboot(p: &egui::Painter, r: Rect, th: &Theme, label: &str, k: f32) {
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
        let mut mesh = egui::Mesh::default();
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
        let size = (r.width() / 9.0).clamp(22.0, 52.0) * (0.92 + 0.08 * ease(k));
        let g = p.layout_no_wrap(label.to_string(), display(size), th.accent.gamma_multiply(a));
        let c = r.center();
        let plate = Rect::from_center_size(c, g.size() + vec2(size * 1.6, size * 0.6));
        p.rect_filled(plate, 2.0, th.bg.gamma_multiply(0.92 * a));
        for side in [-1.0, 1.0] {
            let x = c.x + side * plate.width() / 2.0;
            let tick = side * size * 0.3;
            let pts = vec![pos2(x - tick, plate.top()), pos2(x, plate.top()), pos2(x, plate.bottom()), pos2(x - tick, plate.bottom())];
            p.add(Shape::line(pts, Stroke::new(1.5, th.primary.gamma_multiply(a))));
        }
        p.galley(c - g.size() / 2.0, g, th.accent);
    }
}

/// Card flip between a toggle's off and on icon, `k` easing 0 → 1: the old icon folds to its
/// edge, a light seam flashes, the new one unfolds.
fn flip(p: &egui::Painter, off: egui::ImageSource<'_>, on: egui::ImageSource<'_>, r: Rect, k: f32, tint: Color32, glow: Color32) {
    let (src, open) = if k < 0.5 { (off, 1.0 - 2.0 * k) } else { (on, 2.0 * k - 1.0) };
    let open = ease(open);
    let at = Rect::from_center_size(r.center(), vec2((r.width() * open).max(1.0), r.height() * (0.9 + 0.1 * open)));
    widgets::icon(p, src, r.size(), at, tint.gamma_multiply(0.35 + 0.65 * open));
    if k > 0.0 && k < 1.0 {
        let seam = 1.0 - open;
        p.circle_filled(r.center(), r.width() * 0.55, glow.gamma_multiply(0.18 * seam));
        p.line_segment([pos2(r.center().x, r.top()), pos2(r.center().x, r.bottom())], Stroke::new(2.0, glow.gamma_multiply(seam)));
        p.ctx().request_repaint();
    }
}

fn ease(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

fn has_value(t: &Tile, f: &Frame) -> bool {
    match t.kind {
        Kind::Text(r) => r(f).is_some(),
        Kind::Flag(r) => r(f).is_some(),
        Kind::Switch(r) => r(f).is_some(),
        Kind::Mode(r) => r(f).is_some(),
        Kind::Ignition(r) => r(f).is_some(),
        Kind::Widget(w) => widgets::has_data(w, f),
        Kind::Button => false,
    }
}

/// Outline points of a tile in the theme's corner style (always convex).
fn outline(r: Rect, corner: Corner) -> Vec<egui::Pos2> {
    match corner {
        Corner::Chamfer(c) => {
            let c = c.min(r.height() / 3.0);
            vec![
                pos2(r.left() + c, r.top()),
                r.right_top(),
                pos2(r.right(), r.bottom() - c),
                pos2(r.right() - c, r.bottom()),
                r.left_bottom(),
                pos2(r.left(), r.top() + c),
            ]
        }
        Corner::Round(rad) => {
            let rad = rad.min(r.height() / 2.0).min(r.width() / 2.0);
            if rad < 0.5 {
                return vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
            }
            let corners = [
                (pos2(r.left() + rad, r.top() + rad), 180.0f32),
                (pos2(r.right() - rad, r.top() + rad), 270.0),
                (pos2(r.right() - rad, r.bottom() - rad), 0.0),
                (pos2(r.left() + rad, r.bottom() - rad), 90.0),
            ];
            corners
                .iter()
                .flat_map(|(c, a0)| (0..=6).map(move |k| *c + egui::Vec2::angled((a0 + 15.0 * k as f32).to_radians()) * rad))
                .collect()
        }
    }
}

/// Tile background: soft vertical gradient, outline, and a glow around active tiles.
/// `glow` 0..1 fades in a halo around the outline (active, pressed or switching tiles).
fn frame_shape(ui: &Ui, r: Rect, th: &Theme, fill: Color32, edge: Color32, glow: f32) {
    let pts = outline(r.shrink(th.stroke / 2.0 + 1.5 * glow), th.corner);
    let top = fill.lerp_to_gamma(th.primary, 0.08);
    let bottom = fill.lerp_to_gamma(Color32::BLACK, 0.3);
    let col = |y: f32| top.lerp_to_gamma(bottom, ((y - r.top()) / r.height()).clamp(0.0, 1.0));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.center(), col(r.center().y));
    for p in &pts {
        mesh.colored_vertex(*p, col(p.y));
    }
    let n = pts.len() as u32;
    for k in 0..n {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    let painter = ui.painter();
    painter.add(Shape::mesh(mesh));
    if glow > 0.01 {
        painter.add(Shape::closed_line(pts.clone(), Stroke::new(th.stroke + 4.0, edge.gamma_multiply(0.25 * glow))));
    }
    painter.add(Shape::closed_line(pts, Stroke::new(th.stroke, edge)));
}

/// Faint HUD grid behind the panels.
fn hud_grid(p: &egui::Painter, r: Rect, col: Color32) {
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

/// Body font Saira Condensed, display font Orbitron (both OFL, see assets/fonts/OFL.txt).
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "saira".into(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/SairaCondensed-SemiBold.ttf"))),
    );
    fonts.font_data.insert(
        "orbitron".into(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/Orbitron-Medium.ttf"))),
    );
    let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    prop.insert(0, "saira".into());
    // Orbitron first, then the body chain so missing glyphs (°, ›, —) still render.
    let mut disp = vec!["orbitron".to_string()];
    disp.extend(prop.iter().cloned());
    fonts.families.insert(egui::FontFamily::Name(widgets::DISPLAY.into()), disp);
    ctx.set_fonts(fonts);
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
    fn ack_label_maps_trigger_status() {
        assert_eq!(ack_label("OK"), ("SENT", true));
        assert_eq!(ack_label("OK (Demo)"), ("SENT", true));
        assert_eq!(ack_label("FILTERED"), ("BLOCKED", false));
        assert_eq!(ack_label("RATE_LIMITED"), ("TOO FAST", false));
        assert_eq!(ack_label("not connected"), ("ERROR", false));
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
