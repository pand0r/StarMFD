//! The window: status bar, 1..3 MFD panels side by side, tile grid, settings.

use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;

use eframe::egui::{
    self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, UiBuilder,
    emath::GuiRounding as _, pos2, vec2,
};
#[cfg(not(target_arch = "wasm32"))]
use sc_telemetry_client::{ConnectionStatus, Passphrase, PASSPHRASE_HINT};
use crate::proto::v1::{ActorLocomotionState, GameState};

use crate::context::{self, Context, Frame};
use crate::debug::{Level, Monitor};
use crate::i18n::{self, tr};
use crate::icons;
use crate::demo::Scenario;
#[cfg(not(target_arch = "wasm32"))]
use crate::demo::Sim;
use crate::pages::{self, Kind, PageId, Switch, Tile};
use crate::stats;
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
/// Below this cell height the warnings tile is two cells high (see `grid`).
const WARNINGS_TALL_BELOW: f32 = 90.0;
/// Below this cell height the power panel is two cells high.
const POWER_TALL_BELOW: f32 = 110.0;
const BAR_H: f32 = 44.0;
/// Context-switch animation per panel, and the delay between panels (s).
const REBOOT_TIME: f32 = 0.9;
const REBOOT_STAGGER: f32 = 0.12;
/// Seconds without a new frame before the data counts as stale.
const STALE_AFTER: f64 = 5.0;
/// Seconds a change of the law stays over the panels.
const TOAST_TIME: f64 = 4.0;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Options {
    pub app_name: String,
    pub demo: bool,
    pub fullscreen: bool,
    pub headless: bool,
}

/// One MFD panel: the page chosen by hand, per situation (context and front page). So a choice is
/// back after a walk on foot, and an operator mode (mining …) still pulls its own page to the front.
#[derive(Default)]
struct PanelState {
    chosen: std::collections::HashMap<(Context, PageId), PageId>,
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
    /// Detail text of a status-bar warning, opened by a tap: (text, left edge, when).
    notice: Option<(String, f32, f64)>,
    /// A change of the law around the player, shown over the panels: (text, a caution, when).
    toast: Option<(String, bool, f64)>,
    /// Log revision already looked at for `toast`; `None` while no frames arrive (see `news`).
    seen_log: Option<u32>,
    /// When a flick last turned a page; the release that ends it must not press a tile.
    flick_at: f64,
    /// Newest frame sequence number and when it changed, for STALE.
    seq: (Option<u64>, f64),
    show_debug: bool,
    monitor: Monitor,
    /// Current context, front page and when they began, for the panels' reboot animation.
    switch: (Context, PageId, f64),
    /// Favourite emotes (action names) in the order they were starred; they lead the SOCIAL page.
    favs: std::cell::RefCell<Vec<String>>,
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
        update::sweep();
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
        long_presses(&cc.egui_ctx);
        i18n::set_german(get("lang").as_deref() == Some("de"));
        #[cfg(not(target_arch = "wasm32"))]
        let (host, session) = Host::new(&get, &opts, &cc.egui_ctx);
        #[cfg(target_arch = "wasm32")]
        let session = Session::connect(&cc.egui_ctx);
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            host,
            session,
            one_panel: get("one_panel").as_deref() == Some("1") || crate::demo::shot("ONE").is_some(),
            #[cfg(not(target_arch = "wasm32"))]
            fullscreen: opts.fullscreen,
            show_settings: false,
            panels: Vec::new(),
            fader: Fader::new(),
            applied: None,
            message: None,
            notice: None,
            toast: None,
            seen_log: None,
            flick_at: f64::NEG_INFINITY,
            seq: (None, 0.0),
            show_debug: get("debug").as_deref() == Some("1") || crate::demo::shot("DEBUG").is_some(),
            monitor: {
                let mut m = Monitor::default();
                m.smooth = get("smooth").as_deref() == Some("1");
                m
            },
            switch: (Context::Offline, PageId::Status, f64::NEG_INFINITY),
            favs: get("fav_emotes").map(|s| s.split(',').filter(|a| !a.is_empty()).map(String::from).collect::<Vec<_>>()).unwrap_or_default().into(),
        }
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
        ui.data_mut(|d| d.insert_temp(ack_id(name), (now, Some(status.to_string()))));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reconnect(&mut self) {
        self.session = self.host.connect();
        if let Some(w) = &self.host.web {
            w.set_link(self.session.link());
        }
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
        // by the seat, not by `context`: a passenger has no crew role and counts as on foot there
        let seated = frame
            .and_then(|f| pages::actor(f)?.state.as_ref())
            .is_some_and(|s| s.locomotion() == ActorLocomotionState::Seated);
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
        storage.set_string("fav_emotes", self.favs.borrow().join(","));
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
    /// The web client reads its socket here, so a hidden page takes messages in too.
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        {
            self.session.poll();
            // a dead socket wakes nobody: keep checking, also hidden, so it is redialled
            _ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(on) = self.host.web.as_ref().and_then(|w| w.take_demo_request()) {
            if on != self.host.demo {
                self.set_demo(on);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let mut frame = self.session.frame();
        let stats = self.session.stats();
        if let Some(f) = &mut frame {
            stats.fill(f);
        }
        // new log entries about the law become a toast; what was logged before this window joined is old news
        let fresh = news(&mut self.seen_log, frame.is_some(), &stats);
        if !fresh.is_empty() {
            let caution = fresh.iter().any(|e| matches!(e.what.as_str(), "LEFT ARMISTICE" | "CRIMESTAT"));
            self.toast = Some((fresh.iter().map(|e| e.text()).collect::<Vec<_>>().join(" · "), caution, now));
        }
        stats::set(stats);
        let seq = frame.as_ref().and_then(|f| f.header.as_ref()).map(|h| h.sequence);
        if seq != self.seq.0 {
            self.seq = (seq, now);
        }
        let stale = frame.is_some() && now - self.seq.1 > STALE_AFTER;
        let game = frame.as_ref().and_then(|f| f.game.as_ref());
        let in_game = game.is_some_and(|g| g.state() == GameState::InGame);
        self.monitor.update(game.and_then(|g| g.debug.as_ref()), in_game, now);
        for r in self.session.take_results() {
            // shortcut: parses the "action: STATUS" result line; switch to a typed result if that format changes.
            if let Some((name, status)) = r.split_once(": ") {
                ctx.data_mut(|d| d.insert_temp(ack_id(name), (now, Some(status.to_string()))));
                // Only a refusal is news: a switch with a state shows no answer on its tile.
                let (text, ok) = ack_label(status);
                if !ok {
                    let what = pages::label_of(name).map_or(name, tr);
                    let why = if text == "ERROR" { status } else { tr(text) };
                    self.message = Some((format!("{what}: {why}"), now));
                }
            }
        }

        let (th, _) = self.fader.update(Self::theme_for(frame.as_ref()), now);
        let current = context::context(frame.as_ref());
        // the front page changes on an operator mode switch too (flight ↔ scan)
        let front = context::pages(frame.as_ref())[0];
        if (current, front) != (self.switch.0, self.switch.1) {
            self.switch = (current, front, now);
        }
        self.apply_visuals(&ctx, &th);
        #[cfg(not(target_arch = "wasm32"))]
        let headless = self.host.headless;
        #[cfg(target_arch = "wasm32")]
        let headless = false;
        // shortcut: timer instead of a wake-up per frame: 20 Hz (the telemetry rate) while frames
        // arrive, 4 Hz without, so an idle window costs little. Animations ask for their own repaints.
        // The server window only shows status: 2 Hz leaves the GPU to the game.
        let flowing = now - self.seq.1 < 1.0;
        ctx.request_repaint_after(std::time::Duration::from_millis(if headless { 500 } else if flowing { 50 } else { 250 }));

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
        self.show_notice(&ctx, &th, now);

        #[cfg(not(target_arch = "wasm32"))]
        if headless {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(th.bg).inner_margin(16))
                .show(ui, |ui| self.server_view(ui, &th, frame.as_ref()));
            self.settings(&ctx, &th);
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
                    let k = ((now - self.switch.2) as f32 - i as f32 * REBOOT_STAGGER) / REBOOT_TIME;
                    if k < 1.0 {
                        let label = match self.switch.1 {
                            PageId::Mining | PageId::Salvage | PageId::Scanning => self.switch.1.label(),
                            _ => self.switch.0.label(),
                        };
                        reboot(ui.painter(), rect, &th, tr(label), k.max(0.0));
                        ctx.request_repaint();
                    }
                }
                ui.allocate_rect(area, Sense::hover());

                if let Some((text, caution, at)) = self.toast.as_ref().filter(|t| now - t.2 < TOAST_TIME) {
                    let age = (now - at) as f32;
                    let a = (age / 0.2).min(1.0) * ((TOAST_TIME as f32 - age) / 0.5).clamp(0.0, 1.0);
                    let col = if *caution { th.warn } else { th.accent };
                    // long names shrink to the window
                    let size = (area.width() / 30.0).clamp(14.0, 26.0);
                    let wide = ui.painter().layout_no_wrap(text.clone(), display(size), col).size().x;
                    let size = size * (area.width() * 0.8 / wide).min(1.0);
                    plate(ui.painter(), pos2(area.center().x, area.top() + 40.0 + size * 1.5), text, size, col, col, th.bg, a);
                    ctx.request_repaint();
                }

                let dead = self.session.died() || self.session.downed();
                if dead && frame.is_some() {
                    if self.session.downed() && !self.session.died() {
                        // DOWNED can still end, so it pulses; DEAD stands still
                        let pulse = ((now * std::f64::consts::TAU * 0.8).sin() * 0.5 + 0.5) as f32;
                        casualty(ui.painter(), area, &th, tr("DOWNED"), pulse);
                        ctx.request_repaint();
                    } else {
                        casualty(ui.painter(), area, &th, tr("DEAD"), 1.0);
                    }
                }
            });

        self.settings(&ctx, &th);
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
                        let reasons = h.reasons.iter().map(|r| tr(r)).collect::<Vec<_>>().join("\n");
                        let resp = ui.add(egui::Label::new(egui::RichText::new(tr(text)).strong().color(col)).sense(Sense::click()));
                        if resp.clicked() {
                            self.notice = Some((reasons, resp.rect.left(), now));
                        }
                    }
                    if self.actions_off(frame) {
                        ui.separator();
                        let resp = ui.add(egui::Label::new(egui::RichText::new(tr("ACTIONS OFF")).strong().color(th.warn)).sense(Sense::click()));
                        if resp.clicked() {
                            self.notice = Some((format!("{}\n{ACTIONS_CFG}", tr(ACTIONS_HINT)), resp.rect.left(), now));
                        }
                    }
                    // dangers show on every page; a stale frame warns of nothing
                    let alerts = frame.filter(|_| !stale).map(pages::alerts).unwrap_or_default();
                    if !alerts.is_empty() {
                        ui.separator();
                        let blink = ((now * 4.0).sin() * 0.5 + 0.5) as f32;
                        let text = alerts.iter().map(|a| tr(a)).collect::<Vec<_>>().join(" · ");
                        ui.label(egui::RichText::new(text).strong().color(th.alert.gamma_multiply(0.55 + 0.45 * blink)));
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
                            ui.label(egui::RichText::new(msg).color(th.warn));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bar_button(ui, th, "⚙", FontId::proportional(18.0), false).clicked() {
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
        let fs = tr(if self.fullscreen { "WINDOW" } else { "FULLSCREEN" });
        if !self.host.headless && bar_button(ui, th, fs, display(12.0), false).clicked() {
            self.fullscreen = !self.fullscreen;
        }
        let updater = &self.host.updater;
        let label = match updater.state() {
            update::State::Available(v, _) => Some((format!("UPDATE v{v}"), String::new())),
            update::State::Installing => Some((tr("UPDATE …").to_string(), String::new())),
            update::State::Ready => Some((tr("RESTART").to_string(), String::new())),
            update::State::Failed(e) => Some((tr("UPDATE FAILED").to_string(), e)),
            update::State::Idle => None,
        };
        if let Some((text, err)) = label {
            let resp = bar_button(ui, th, &text, display(12.0), true);
            if resp.clicked() {
                // the reason for a failed update: a tap shows it, the next one tries again
                if !err.is_empty() && self.notice.is_none() {
                    self.notice = Some((err, resp.rect.left(), now));
                    return;
                }
                match updater.state() {
                    update::State::Available(..) | update::State::Failed(_) => updater.install(),
                    update::State::Ready => match update::restart() {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.message = Some((e.to_string(), now)),
                    },
                    _ => {}
                }
            }
        }
    }

    /// In the game with a character, but the game offers none of the MFD's actions: every button
    /// tile is hidden then, which looks like a broken page without a word about it.
    fn actions_off(&self, frame: Option<&Frame>) -> bool {
        !self.session.is_demo()
            && matches!(self.session.status(), ConnectionStatus::Connected)
            && !matches!(context::context(frame), Context::Offline | Context::Menu)
            && !pages::all_actions().iter().any(|a| self.session.action(a).is_some())
    }

    /// Detail text of a status-bar warning in a box above the bar. Opened by a tap, because hover
    /// tooltips never show on touch; the next tap anywhere closes it.
    fn show_notice(&mut self, ctx: &egui::Context, th: &Theme, now: f64) {
        let Some((text, x, at)) = &self.notice else { return };
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("notice")));
        let g = p.layout(text.clone(), FontId::proportional(15.0), th.text, (screen.width() - 40.0).min(420.0));
        let size = g.size() + vec2(24.0, 20.0);
        let left = x.min(screen.right() - size.x - 8.0).max(screen.left() + 8.0);
        let r = Rect::from_min_size(pos2(left, screen.bottom() - BAR_H - size.y - 8.0), size);
        p.add(Shape::convex_polygon(outline(r, th.corner), th.panel, Stroke::new(1.0, th.warn)));
        p.galley(r.min + vec2(12.0, 10.0), g, th.text);
        if now > *at && ctx.input(|i| i.pointer.any_click()) || now - at > 12.0 {
            self.notice = None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn panel(&mut self, ui: &mut Ui, i: usize, pages: &[PageId], th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) {
        let key = (self.switch.0, self.switch.1);
        let chosen = self.panels[i].chosen.get(&key).copied().filter(|p| pages.contains(p));
        // screenshots: the third panel shows the debug page (`demo::shot`)
        let front = if i == 2 && crate::demo::shot("DEBUG").is_some() { PageId::Debug } else { pages[i.min(pages.len() - 1)] };
        let mut page = chosen.unwrap_or(front);

        // tab row
        let tab_h = 40.0;
        let full = ui.max_rect();
        let body = Rect::from_min_max(pos2(full.left(), full.top() + tab_h + th.gap), full.max);
        // a quick sideways flick over the page turns to its neighbour
        if let Some(step) = flick(ui, body, now).filter(|_| !self.show_settings) {
            let at = pages.iter().position(|p| *p == page).unwrap_or(0) as isize;
            page = pages[(at + step).clamp(0, pages.len() as isize - 1) as usize];
            self.panels[i].chosen.insert(key, page);
            self.flick_at = now;
        }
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
            // five tabs in a narrow panel (debug page on): the names shrink instead of touching the frame
            widgets::text_in(ui.painter(), r.center(), Align2::CENTER_CENTER, tr(p.label()), 14.0, tab_w - 16.0, display, th.text.lerp_to_gamma(th.accent, a));
            if resp.clicked() {
                self.panels[i].chosen.insert(key, *p);
            }
        }
        // underline glides to the active tab
        let active = pages.iter().position(|p| *p == page).unwrap_or(0) as f32;
        let x = ctx.animate_value_with_time(ui.scope_id().with("tab_line"), active, 0.25);
        let left = tabs.left() + x * (tab_w + th.gap) + tab_w * 0.2;
        let bar = Rect::from_min_max(pos2(left, tabs.bottom() - 3.0), pos2(left + tab_w * 0.6, tabs.bottom() - 1.0));
        ui.painter().rect_filled(bar.expand(2.0), 2.0, th.accent.gamma_multiply(0.25));
        ui.painter().rect_filled(bar, 1.0, th.accent);

        // the pause menu is open: the game takes no actions, so the page steps back like a stale one
        let paused = frame.and_then(|f| f.game.as_ref()).is_some_and(|g| g.menu_open);
        let dim = stale || paused || frame.is_none();
        let mut start_demo = false;
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            if page == PageId::Status {
                start_demo = self.status_page(ui, th, frame);
            } else {
                let out = egui::ScrollArea::vertical().id_salt(("scroll", i)).show(ui, |ui| {
                    self.grid(ui, page, th, frame, dim, now, body.height());
                });
                let below = out.content_size.y - out.inner_rect.height() - out.state.clamped_offset().y;
                scroll_hint(ui.painter(), body, th, out.state.clamped_offset().y > 1.0, below > 1.0);
            }
        });
        if start_demo {
            self.set_demo(true);
        }
    }

    /// Connection state and setup help. True when the player pressed "start demo".
    fn status_page(&self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) -> bool {
        const CFG: &str = "server.game.telemetry.enabled = 1\nserver.game.telemetry.trigger.actions.enabled = 1";
        let connected = matches!(self.session.status(), ConnectionStatus::Connected);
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
            // retries flip between both states every few seconds: one steady layout with a spinner,
            // the last error kept through the retry so the height never jumps
            status => {
                let id = egui::Id::unique("last_conn_error");
                if let ConnectionStatus::Disconnected { last_error } = status {
                    ui.data_mut(|d| d.insert_temp(id, last_error.unwrap_or_default()));
                }
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    let a = (ui.input(|i| i.time) * 300.0 % 360.0) as f32;
                    widgets::glow_arc(ui.painter(), r.center(), 9.0, a, a + 270.0, 2.5, th.primary);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    ui.label(h(tr("No connection to the game")));
                });
                let e = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                ui.label(t(if e.is_empty() { " " } else { &e }));
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = &self.host.pass_error {
            ui.label(egui::RichText::new(format!("Passphrase: {e}")).color(th.alert));
        }
        ui.add_space(16.0);
        // the setup is done once the game answers
        if !connected {
            ui.label(t(tr("Setup in the game folder, file user.cfg:")));
            ui.label(egui::RichText::new(CFG).monospace().size(15.0).color(th.accent));
            // no clipboard in the web client: without HTTPS the browser refuses, and user.cfg is on the PC anyway
            #[cfg(not(target_arch = "wasm32"))]
            {
                let (id, now) = (egui::Id::unique("cfg_copied"), ui.input(|i| i.time));
                let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 2.0);
                if bar_button(ui, th, tr(if copied { "COPIED" } else { "COPY" }), display(12.0), false).clicked() {
                    ui.ctx().copy_text(CFG.into());
                    ui.data_mut(|d| d.insert_temp(id, now));
                }
            }
            ui.add_space(8.0);
            // the web client has no passphrase field: it never travels over the network
            ui.label(t(tr(if cfg!(target_arch = "wasm32") {
                "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it in StarMFD on the PC under ⚙."
            } else {
                "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it under ⚙."
            })));
            ui.add_space(16.0);
        }
        ui.label(t(tr("Try it without the game:")));
        bar_button(ui, th, tr("START DEMO"), display(12.0), true).clicked()
    }

    #[allow(clippy::too_many_arguments)]
    fn grid(&self, ui: &mut Ui, page: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, avail_h: f32) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let mut tiles: Vec<Tile> = pages::tiles(page)
            .into_iter()
            .filter(|t| pages::fits(t, f))
            .filter(|t| has_value(t, f) || !t.needs_value && t.current(f).1.is_some_and(|a| self.session.action(a).is_some()))
            .collect();
        if page == PageId::Social {
            favs_first(&mut tiles, &self.favs.borrow());
        }
        if tiles.is_empty() {
            if page == PageId::Debug {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr("No debug info from the game")).size(20.0).color(th.primary));
                ui.label(egui::RichText::new(tr("Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:")).color(th.text));
                ui.label(egui::RichText::new("server.game.telemetry.debug.displayinfo = 1").monospace().color(th.accent));
            } else if self.actions_off(frame) {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr(ACTIONS_HINT)).color(th.text));
                ui.label(egui::RichText::new(ACTIONS_CFG).monospace().color(th.accent));
            } else {
                ui.label(egui::RichText::new(tr("No data")).color(th.text));
            }
            return;
        }

        let w = ui.available_width();
        let cols = ((w + th.gap) / (TILE_MIN_W + th.gap)).floor().max(1.0) as usize;
        let layout = |tiles: &[Tile]| {
            let cells = pack(tiles, cols);
            let rows = cells.iter().zip(tiles).map(|((_, r), t)| r + t.h as usize).max().unwrap_or(1);
            let cell_h = ((avail_h - th.gap * (rows - 1) as f32) / rows as f32).clamp(TILE_MIN_H, TILE_MAX_H);
            (cells, rows, cell_h)
        };
        let (mut cells, mut rows, mut cell_h) = layout(&tiles);
        // Two rows of warning lamps in one low cell leave no room for readable names: on a cramped
        // page the warnings tile takes a second row (the page scrolls there anyway).
        // The power panel's buttons need about a finger's height: it grows the same way, a little earlier.
        let grows = |t: &Tile| match t.kind {
            Kind::Widget(widgets::Widget::Warnings) => cell_h < WARNINGS_TALL_BELOW,
            Kind::Widget(widgets::Widget::Power) => cell_h < POWER_TALL_BELOW,
            _ => false,
        };
        if tiles.iter().any(grows) {
            let tall: Vec<bool> = tiles.iter().map(grows).collect();
            for (t, _) in tiles.iter_mut().zip(tall).filter(|(_, tall)| *tall) {
                t.h = 2;
            }
            (cells, rows, cell_h) = layout(&tiles);
        }
        let cell_w = (w - th.gap * (cols - 1) as f32) / cols as f32;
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

    /// Press handling of one zone (a tile, or a button inside one): press → release, so holdable
    /// actions send how long it was held. True when the action was sent in this frame.
    fn press_zone(&self, ui: &Ui, id: egui::Id, resp: &egui::Response, name: &'static str, holdable: bool, now: f64) -> bool {
        let pressed = resp.is_pointer_button_down_on();
        let key = id.with("pressed_at");
        let started: Option<f64> = ui.data(|d| d.get_temp(key));
        if pressed && started.is_none() {
            ui.data_mut(|d| d.insert_temp(key, now));
            if let Some(pos) = resp.interact_pointer_pos() {
                ui.data_mut(|d| d.insert_temp(id.with("ripple"), (pos, now)));
            }
        } else if let Some(started) = started.filter(|_| !pressed) {
            ui.data_mut(|d| d.remove::<f64>(key));
            // Only a release now counts. A press left over from when the tile vanished mid-press
            // (page switch, iPad offline) would otherwise fire on its own when the tile returns.
            // ... and not the one that ends a flick to the next page.
            // ... and not a right click: that opens the favourites menu of an emote.
            let right = ui.input(|i| i.pointer.button_released(egui::PointerButton::Secondary));
            if ui.input(|i| i.pointer.any_released()) && self.flick_at != now && !right {
                let held_ms = ((now - started) * 1000.0) as u32;
                if stars(name, held_ms, resp.clicked()) {
                    self.toggle_fav(ui, name, now);
                    return false;
                }
                let confirm = pages::HOLD_TO_SEND.contains(&name);
                match press(holdable, confirm, held_ms, resp.clicked()) {
                    Some(hold) => {
                        self.session.trigger(name, hold);
                        ui.data_mut(|d| d.insert_temp(ack_id(name), (now, None::<String>)));
                        return true;
                    }
                    // a tap on a hold-to-send tile says how to use it
                    None if confirm && resp.clicked() => {
                        ui.data_mut(|d| d.insert_temp(ack_id(name), (now, Some("HOLD".to_string()))));
                    }
                    None => {}
                }
            }
        }
        false
    }

    /// The power panel's buttons: each one the game offers is its own press zone inside the tile.
    fn power_keys(&self, ui: &Ui, id: egui::Id, body: Rect, unit: f32, now: f64) -> widgets::PowerKeys {
        let lay = widgets::power_layout(body, unit);
        let mut keys = widgets::PowerKeys::default();
        for (k, (_, name, _)) in widgets::POWER_BUTTONS.iter().enumerate() {
            let Some(a) = self.session.action(name) else { continue };
            let zone = id.with(("key", k));
            let resp = ui.interact(lay.keys[k], zone, Sense::click());
            self.press_zone(ui, zone, &resp, name, a.holdable, now);
            keys.pressable[k] = true;
            keys.pressed[k] = resp.is_pointer_button_down_on();
            keys.pending[k] = matches!(ui.data(|d| d.get_temp::<(f64, Option<String>)>(ack_id(name))), Some((at, None)) if now - at < 5.0);
        }
        keys
    }

    #[allow(clippy::too_many_arguments)]
    fn tile(&self, ui: &mut Ui, t: &Tile, rect: Rect, unit: f32, th: &Theme, f: &Frame, dim: bool, now: f64) {
        let (cur_label, cur_action) = t.current(f);
        let action = cur_action.and_then(|a| self.session.action(a));
        let id = ui.scope_id().with(t.label).with(t.action);
        let resp = ui.interact(rect, id, if action.is_some() { Sense::click() } else { Sense::hover() });
        let pressed = resp.is_pointer_button_down_on();

        if let (Some(a), Some(name), Kind::Ignition(read)) = (&action, cur_action, t.kind)
            && self.press_zone(ui, id, &resp, name, a.holdable, now)
        {
            // start or shutdown sequence, played until the game reports the new state
            ui.data_mut(|d| d.insert_temp(id.with("ignite"), (now, read(f) != Some(true))));
        } else if let (Some(a), Some(name)) = (&action, cur_action)
            && !matches!(t.kind, Kind::Ignition(_))
        {
            self.press_zone(ui, id, &resp, name, a.holdable, now);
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

        // aUEC is the game's spelling of the currency, never uppercased
        let label = if th.uppercase && cur_label != "aUEC" { tr(cur_label).to_uppercase() } else { tr(cur_label).to_string() };
        let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
        let ctx = ui.ctx().clone();

        // switch state (with in-between), "game still switching" flag, value text
        let (state, busy, value): (Option<Switch>, bool, Option<String>) = match t.kind {
            Kind::Text(read) => (None, false, Some(read(f).map_or_else(|| "—".into(), |v| tr(&v).to_string()))),
            Kind::Flag(read) => {
                let s = read(f).map(Switch::from);
                (s, false, Some(switch_text(s, t.words)))
            }
            Kind::Switch(read) => {
                let s = read(f);
                (s, matches!(s, Some(Switch::Moving { .. })), Some(switch_text(s, t.words)))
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
        // a switch the game reports no state for (VTOL on some ships) works like a plain button
        let stateless = matches!(t.kind, Kind::Flag(_) | Kind::Switch(_)) && state.is_none() && action.is_some();
        // plain buttons have no state in the game: show at least whether it took the key press
        let ack: Option<(f64, Option<String>)> = cur_action
            .filter(|_| matches!(t.kind, Kind::Button) || stateless)
            .and_then(|a| ctx.data(|d| d.get_temp(ack_id(a))));
        let pending = matches!(&ack, Some((at, None)) if now - at < 5.0);
        let ack_text = match &ack {
            Some((at, Some(st))) if now - at < 2.0 => Some(ack_label(st)),
            _ => None,
        };
        // hold-to-send: how far the hold has come, 0..1
        // ... or the long press that stars an emote; that one shows late, so a tap does not flicker
        let holding: Option<f32> = cur_action
            .filter(|a| pressed && (pages::HOLD_TO_SEND.contains(a) || emote.is_some()))
            .and_then(|_| ui.data(|d| d.get_temp::<f64>(id.with("pressed_at"))))
            .map(|at| ((now - at) as f32 * 1000.0 / CONFIRM_MS as f32).min(1.0))
            .filter(|k| emote.is_none() || *k > 0.3);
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

        // hold-to-send fills the whole tile, so it shows around the finger; full means "let go"
        if let Some(k) = holding {
            let col = if k < 1.0 { th.warn } else { th.accent };
            let part = left_of(&outline(rect.shrink(th.stroke), th.corner), rect.left() + rect.width() * k);
            if part.len() > 2 {
                p.add(Shape::convex_polygon(part, col.gamma_multiply(0.35), Stroke::NONE));
            }
            animating = true;
        }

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
        if fav {
            let r = small.size * 0.5;
            star(&p, pos2(inner.right() - r, inner.top() + r), r, fade(th.accent));
        }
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
                if w == widgets::Widget::ServerFps
                    && ui.interact(body, id.with("hitch_window"), Sense::click()).clicked()
                    && self.flick_at != now
                {
                    let key = widgets::hitch_window_id();
                    ui.data_mut(|d| {
                        let k = d.get_temp::<usize>(key).unwrap_or(0);
                        d.insert_temp(key, (k + 1) % widgets::HITCH_WINDOWS.len());
                    });
                }
                let keys = if w == widgets::Widget::Power { self.power_keys(ui, id, body, unit, now) } else { Default::default() };
                widgets::draw(w, &p, body, f, &faded(th, dim), unit, now, &self.monitor, &keys);
            }
            _ if stateless || matches!(t.kind, Kind::Button | Kind::Ignition(_)) => {
                let size = (h * 0.2).clamp(12.0, 24.0);
                let (label, text_col) = match (ignition, holding, ack_text) {
                    (Some((_, to_on)), ..) => (tr(if to_on { "STARTING …" } else { "SHUTTING DOWN …" }).to_string(), th.text),
                    (None, Some(k), _) if k < 1.0 => (tr(if emote.is_some() { "FAVOURITE …" } else { "HOLD …" }).to_string(), th.warn),
                    (None, Some(_), _) => (tr("RELEASE").to_string(), th.accent),
                    (None, None, Some((text, ok))) => (tr(text).to_string(), if ok { th.accent } else { th.warn }),
                    (None, None, None) => (label, th.text),
                };
                match icon {
                    Some(src) if inner.height() > 56.0 => {
                        let side = (inner.height() * 0.5).min(inner.width() * 0.4);
                        let text_rect = Rect::from_min_max(pos2(inner.left(), inner.bottom() - size * 1.3), inner.max);
                        let icon_rect = Rect::from_center_size(
                            pos2(inner.center().x, (inner.top() + text_rect.top()) / 2.0),
                            vec2(side, side),
                        );
                        if matches!(t.kind, Kind::Ignition(_)) {
                            self.ignition_ring(&p, icon_rect, th, ignition, powered, since, now);
                        }
                        let icon_rect = if matches!(t.kind, Kind::Ignition(_)) { icon_rect.shrink(side * 0.2) } else { icon_rect };
                        // sinks a little while pressed; one texture size for all steps
                        let icon_rect = icon_rect.round_to_pixels(ctx.pixels_per_point());
                        let at = Rect::from_center_size(icon_rect.center(), icon_rect.size() * (1.0 - 0.08 * t_press));
                        widgets::icon(&p, src, icon_rect.size(), at, icon_col.lerp_to_gamma(th.accent, t_press));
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
                // long makers ("Musashi Industrial & Starflight Concern") shrink instead of being cut off
                widgets::text_in(&p, inner.left_top(), Align2::LEFT_TOP, &label, small.size, inner.width(), FontId::proportional, fade(th.primary));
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
                        // landing gear: only the arrow turns, up as soon as the gear retracts
                        _ if cur_action == Some("v_toggle_landing_system") && state.is_some() => {
                            let up = matches!(state, Some(Switch::Off | Switch::Moving { to_on: false }));
                            let k = ctx.animate_bool_with_time(id.with("gear"), up, 0.45);
                            let (wheel, arrow) = icons::landing_gear();
                            egui::Image::new(wheel).tint(tint).paint_at(ui, icon_rect);
                            // the arrow's centre in the 64 × 64 icon grid
                            let pivot = icon_rect.min + icon_rect.size() * vec2(53.1 / 64.0, 38.55 / 64.0);
                            widgets::icon_turned(&p, arrow, icon_rect, tint, std::f32::consts::PI * ease(k), pivot);
                        }
                        Some((off_icon, on_icon)) => {
                            let k = ctx.animate_bool_with_time(id.with("flip"), on, 0.45);
                            flip(&p, off_icon, on_icon, icon_rect, k, tint, th.accent);
                        }
                        None => egui::Image::new(src).tint(tint).paint_at(ui, icon_rect),
                    }
                    value_rect.max.x -= side + 6.0;
                }
                let text_col = fade(if matches!(state, Some(Switch::Moving { .. })) { th.warn } else { th.text });
                // second eyebrow right above the value (the vehicle's maker)
                let sub = t.eyebrow(f).map(|s| if th.uppercase { s.to_uppercase() } else { s });
                let sub_h = if sub.is_some() { small.size + 2.0 } else { 0.0 };
                let draw = |text: String, alpha: f32, dy: f32| {
                    let lines = text.lines().count().max(1) as f32;
                    let size = ((h * 0.3) / lines.sqrt()).clamp(12.0, 36.0);
                    let area = Rect::from_min_max(pos2(value_rect.left(), value_rect.top() + sub_h), value_rect.max);
                    let g = fit(&p, text, size, area, text_col.gamma_multiply(alpha), lines <= 1.0);
                    let top = (value_rect.center().y - (g.size().y + sub_h) / 2.0 + sub_h).max(area.top()) + dy;
                    if let Some(s) = &sub {
                        let col = fade(th.primary).gamma_multiply(0.75 * alpha);
                        widgets::text_in(&p, pos2(area.left(), top - sub_h), Align2::LEFT_TOP, s, small.size, area.width(), FontId::proportional, col);
                    }
                    p.galley(pos2(area.left(), top), g, text_col);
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

    /// Settings as a side sheet that slides in from the right over a dimmed backdrop.
    fn settings(&mut self, ctx: &egui::Context, th: &Theme) {
        let k = ease(ctx.animate_bool_with_time(egui::Id::unique("settings_open"), self.show_settings, 0.25));
        if k <= 0.001 {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_settings = false;
        }
        let screen = ctx.content_rect();
        let room = Rect::from_min_max(screen.min, pos2(screen.right(), screen.bottom() - BAR_H));
        let w = (room.width() * 0.42).clamp(420.0, 600.0).min(room.width());
        let sheet = Rect::from_min_size(pos2(room.right() - w * k, room.top()), vec2(w, room.height()));

        egui::Area::new(egui::Id::unique("settings_dim"))
            .order(egui::Order::Middle)
            .fixed_pos(room.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.painter().rect_filled(room, 0.0, Color32::BLACK.gamma_multiply(0.55 * k));
                if ui.allocate_rect(room, Sense::click()).clicked() {
                    self.show_settings = false;
                }
            });

        #[cfg(not(target_arch = "wasm32"))]
        let mut reconnect = false;
        let mut demo_to = None;
        egui::Area::new(egui::Id::unique("settings_sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(sheet.min)
            .constrain(false)
            .show(ctx, |ui| {
                // swallows clicks on empty parts of the sheet, so they don't reach the backdrop
                ui.interact(sheet, egui::Id::unique("settings_body"), Sense::click());
                sheet_bg(ui.painter(), sheet, th);
                let inner = sheet.shrink2(vec2(28.0, 0.0));
                ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                    sheet_style(ui, th);
                    if sheet_header(ui, th) {
                        self.show_settings = false;
                    }
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        section(ui, th, tr("Display"));
                        caption(ui, th, tr("Language"));
                        let mut de = i18n::is_german();
                        if segmented(ui, th, &mut de, &[(false, "English"), (true, "Deutsch")]) {
                            i18n::set_german(de);
                        }
                        caption(ui, th, tr("MFDs per window"));
                        segmented(ui, th, &mut self.one_panel, &[(false, "Auto (1–3)"), (true, "1")]);
                        ui.add_space(4.0);
                        toggle(ui, th, &mut self.show_debug, tr("Debug info"), Some(tr("show (FPS, server, network)")));
                        toggle(ui, th, &mut self.monitor.smooth, tr("Smooth Motion on (FPS × 2)"), None);

                        section(ui, th, tr("Game"));
                        #[cfg(not(target_arch = "wasm32"))]
                        self.connection_rows(ui, th, &mut reconnect);
                        let mut demo = self.session.is_demo();
                        if toggle(ui, th, &mut demo, tr("Demo mode"), Some(tr("without the game"))) {
                            demo_to = Some(demo);
                        }
                        if let Some((mut scenario, mut maker)) = self.session.demo_params() {
                            let before = (scenario, maker.clone());
                            caption(ui, th, tr("Situation"));
                            choices(ui, th, &mut scenario, &Scenario::ALL.map(|s| (s, tr(s.label()))), 3);
                            caption(ui, th, tr("Manufacturer"));
                            let names: Vec<&str> = theme::THEMES.iter().map(|(_, t)| t.name).chain(["Unknown"]).collect();
                            let mut pick = names.iter().position(|n| *n == maker).unwrap_or(names.len() - 1);
                            let options: Vec<(usize, &str)> = names.iter().map(|n| tr(n)).enumerate().collect();
                            if choices(ui, th, &mut pick, &options, 3) {
                                maker = names[pick].to_string();
                            }
                            if (scenario, &maker) != (before.0, &before.1) {
                                self.session.set_demo_params(scenario, maker);
                            }
                        }

                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            section(ui, th, "iPad / Browser");
                            self.web_server(ui, th);
                            let h = &mut self.host;
                            if toggle(ui, th, &mut h.headless, tr("Server mode"), Some(tr("no MFDs here, only serve the iPad")))
                                && h.headless
                                && !h.web_on
                            {
                                h.web_on = true;
                                h.start_web(&self.session);
                            }

                            section(ui, th, "Updates");
                            if toggle(ui, th, &mut h.check_updates, tr("check at startup"), None) && h.check_updates {
                                h.updater.check();
                            }
                            // the waiting update's notes, otherwise those of the running version
                            let (version, news) = match h.updater.state() {
                                update::State::Available(v, notes) => (v, update::bullets(&notes, crate::i18n::is_german())),
                                _ => (String::new(), Vec::new()),
                            };
                            let (version, news) = if news.is_empty() {
                                (env!("CARGO_PKG_VERSION").to_string(), update::bullets(update::whats_new(), crate::i18n::is_german()))
                            } else {
                                (version, news)
                            };
                            ui.add_space(8.0);
                            caption(ui, th, &format!("{} v{version}", tr("New in")));
                            for line in &news {
                                caption(ui, th, &format!("›  {line}"));
                            }
                            ui.add_space(12.0);
                            caption(ui, th, tr("Several windows: start StarMFD again with --profile <name>."));
                        }
                        // Developer Terms §3: community releases must say they are independent
                        ui.add_space(12.0);
                        caption(ui, th, tr("Unofficial and independent. Neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games. Star Citizen is a trademark of Cloud Imperium Games."));
                        ui.add_space(20.0);
                    });
                });
            });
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
    fn connection_rows(&mut self, ui: &mut Ui, th: &Theme, reconnect: &mut bool) {
        caption(ui, th, tr("Address"));
        ui.add(egui::TextEdit::singleline(&mut self.host.addr).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        caption(ui, th, "Passphrase");
        ui.add(
            egui::TextEdit::singleline(&mut self.host.passphrase)
                .password(true)
                .desired_width(f32::INFINITY)
                .margin(vec2(10.0, 8.0)),
        );
        ui.add_space(4.0);
        let connect = egui::Button::new(egui::RichText::new(tr("Connect").to_uppercase()).font(display(15.0)).color(th.text))
            .fill(th.primary.gamma_multiply(0.3))
            .stroke(Stroke::new(1.0, th.primary))
            .min_size(vec2(ui.available_width(), 42.0));
        if ui.add(connect).clicked() {
            *reconnect = true;
        }
        ui.add_space(4.0);
    }

    /// Web server for the iPad: switch, URL and a QR code to scan.
    #[cfg(not(target_arch = "wasm32"))]
    fn web_server(&mut self, ui: &mut Ui, th: &Theme) {
        if toggle(ui, th, &mut self.host.web_on, tr("serve on the local network"), None) {
            self.host.start_web(&self.session);
        }
        let mut new_address = false;
        if let Some(w) = &self.host.web {
            match &w.url {
                Some(url) => {
                    ui.label(egui::RichText::new(url).monospace().color(th.accent));
                    qr_code(ui, url);
                    ui.label(egui::RichText::new(tr("Scan with the iPad camera, then Share › Add to Home Screen.")).small());
                }
                None => {
                    ui.label(egui::RichText::new(tr("No local network found. Connect this PC to the iPad's network, then switch the server off and on.")).color(th.warn));
                }
            }
            ui.label(format!("{}: {}", tr("Devices connected"), w.clients()));
            let b = egui::Button::new(egui::RichText::new(tr("New address")).color(th.text))
                .fill(th.primary.gamma_multiply(0.15))
                .stroke(Stroke::new(1.0, th.primary.gamma_multiply(0.6)));
            new_address = ui.add(b).on_hover_text(tr("Every device with the old address loses access, home-screen icons included.")).clicked();
        }
        if new_address {
            self.host.web_token = new_token();
            self.host.start_web(&self.session);
        }
        if let Some(e) = &self.host.web_error {
            ui.label(egui::RichText::new(e).color(th.alert));
        }
    }

    /// Server mode: instead of the MFDs only what it takes to connect the iPad, and the game setup while offline.
    #[cfg(not(target_arch = "wasm32"))]
    fn server_view(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) {
        let mut start_demo = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(tr("SERVER MODE")).font(display(22.0)).color(th.primary));
                ui.label(tr("The MFDs are shown on the iPad."));
                ui.add_space(12.0);
                self.web_server(ui, th);
                ui.add_space(8.0);
                if bar_button(ui, th, &tr("Show MFDs here").to_uppercase(), display(12.0), false).clicked() {
                    self.host.headless = false;
                }
                if !self.session.is_demo() && !matches!(self.session.status(), ConnectionStatus::Connected) {
                    start_demo = self.status_page(ui, th, frame);
                }
            });
        });
        if start_demo {
            self.set_demo(true);
        }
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
    // measured with the widest digits, so a changing number keeps its size (`widgets::steady`)
    let wide = p.layout_no_wrap(widgets::steady(&text), font(size), color).size().x;
    let shrink = (area.width() * 0.95 / wide).min(1.0);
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

fn switch_text(s: Option<Switch>, [off, on]: [&str; 2]) -> String {
    tr(match s {
        Some(Switch::On) => on,
        Some(Switch::Off) => off,
        Some(Switch::Moving { to_on: true }) => "DEPLOYING",
        Some(Switch::Moving { to_on: false }) => "RETRACTING",
        None => "—",
    })
    .into()
}

/// Why button tiles are missing, and the line that brings them back.
const ACTIONS_HINT: &str = "The game offers no actions, so the buttons are hidden. Allow them in user.cfg:";
const ACTIONS_CFG: &str = "server.game.telemetry.trigger.actions.enabled = 1";

/// A flick turns the page when it is this fast (s) and this long (points), and mostly sideways.
const FLICK_S: f64 = 0.5;
const FLICK_MIN: f32 = 60.0;

/// A quick sideways flick that began inside `area` and just ended: 1 for the next page (flick to
/// the left), -1 for the previous one.
fn flick(ui: &Ui, area: Rect, now: f64) -> Option<isize> {
    let key = ui.scope_id().with("flick");
    let held = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()));
    let seen: Option<(egui::Pos2, egui::Pos2, f64)> = ui.data(|d| d.get_temp(key));
    if let Some((from, to)) = held {
        // remember the path while the finger is down; egui forgets the origin with the release
        ui.data_mut(|d| d.insert_temp(key, (from, to, seen.map_or(now, |s| s.2))));
        return None;
    }
    let (from, to, since) = seen?;
    ui.data_mut(|d| d.remove::<(egui::Pos2, egui::Pos2, f64)>(key));
    flick_step(area.contains(from), to - from, now - since)
}

fn flick_step(inside: bool, d: egui::Vec2, secs: f64) -> Option<isize> {
    (inside && secs < FLICK_S && d.x.abs() >= FLICK_MIN && d.x.abs() > 2.0 * d.y.abs()).then_some(if d.x < 0.0 { 1 } else { -1 })
}

/// The part of a convex outline left of `x`.
fn left_of(pts: &[egui::Pos2], x: f32) -> Vec<egui::Pos2> {
    let mut out = Vec::new();
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        if a.x <= x {
            out.push(*a);
        }
        if (a.x <= x) != (b.x <= x) {
            out.push(*a + (b - *a) * ((x - a.x) / (b.x - a.x)));
        }
    }
    out
}

/// Hint that a page scrolls: the cut-off edge fades into the background under a chevron.
fn scroll_hint(p: &egui::Painter, r: Rect, th: &Theme, up: bool, down: bool) {
    for (on, edge, dir) in [(up, r.top(), 1.0), (down, r.bottom(), -1.0)] {
        if !on {
            continue;
        }
        let mut mesh = egui::Mesh::default();
        for (y, col) in [(edge, th.bg), (edge + dir * 32.0, Color32::TRANSPARENT)] {
            mesh.colored_vertex(pos2(r.left(), y), col);
            mesh.colored_vertex(pos2(r.right(), y), col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        // points to where the rest is
        let c = pos2(r.center().x, edge + dir * 10.0);
        let arrow = vec![c + vec2(-10.0, dir * 4.0), c - vec2(0.0, dir * 4.0), c + vec2(10.0, dir * 4.0)];
        p.add(Shape::line(arrow, Stroke::new(2.0, th.accent)));
    }
}

/// Status-bar button in the tiles' frame style; `strong` fills it with the accent colour.
fn bar_button(ui: &mut Ui, th: &Theme, text: &str, font: FontId, strong: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), font, if strong { th.bg } else { th.text });
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 24.0).max(44.0), 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.12);
    let lift = if resp.hovered() { 0.2 } else { 0.08 } + 0.4 * press;
    let (fill, edge) = if strong {
        (th.accent.lerp_to_gamma(th.text, lift), th.accent)
    } else {
        (th.panel.lerp_to_gamma(th.primary, lift), th.primary.gamma_multiply(0.8))
    };
    frame_shape(ui, r, th, fill, edge, press);
    ui.painter().galley(r.center() - g.size() / 2.0, g, th.text);
    resp
}

/// How long a tap holds a holdable action, like a quick key press.
// shortcut: not calibrated against the game; raise it if a tap on Limit +/- still does nothing.
const TAP_MS: u32 = 100;

/// How long a hold-to-send tile (`pages::HOLD_TO_SEND`) must be held.
const CONFIRM_MS: u32 = 1_000;

/// egui forgets a press after 0.8 s ("too long for a click"); tiles are held up to 10 s
/// (hold-to-send, holdable actions), so the press must stay alive that long. It also drops one that
/// moves more than 6 points, which a resting finger does.
// shortcut: 12 points is a guess, not tried on an iPad; raise it if holds still break off, lower it if scrolling presses tiles.
fn long_presses(ctx: &egui::Context) {
    ctx.options_mut(|o| {
        o.input_options.max_click_duration = 11.0;
        o.input_options.max_click_dist = 12.0;
    });
}

/// What a released press sends: `None` nothing, else the trigger with its hold. A tap on a holdable
/// action is a short hold, not a zero-length press: the game steps e.g. the speed limiter only while
/// the action is held, so a bare tap did nothing on touch. `confirm` actions need `CONFIRM_MS`.
fn press(holdable: bool, confirm: bool, held_ms: u32, clicked: bool) -> Option<Option<u32>> {
    let hold = holdable.then_some(held_ms.clamp(TAP_MS, 10_000));
    if confirm {
        return (held_ms >= CONFIRM_MS).then_some(hold);
    }
    (clicked || hold.is_some_and(|ms| ms >= 250)).then_some(hold)
}

fn is_emote(action: &str) -> bool {
    action.starts_with("emote_")
}

/// A long press on an emote stars it instead of sending it. Only a press that stayed in place
/// counts (`clicked`): a drag that scrolls the page must not star the tile it began on.
fn stars(action: &str, held_ms: u32, clicked: bool) -> bool {
    is_emote(action) && clicked && held_ms >= CONFIRM_MS
}

/// Favourites first, in the order they were starred; the rest keeps its order.
fn favs_first(tiles: &mut [Tile], favs: &[String]) {
    tiles.sort_by_key(|t| t.action.and_then(|a| favs.iter().position(|f| f == a)).unwrap_or(usize::MAX));
}

/// A five-pointed star as a fan around its centre (egui fills only convex polygons).
fn star(p: &egui::Painter, c: egui::Pos2, r: f32, col: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, col);
    for k in 0..10u32 {
        let a = std::f32::consts::TAU * k as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
        mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * if k % 2 == 0 { r } else { r * 0.42 }, col);
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
    }
    p.add(Shape::mesh(mesh));
}

/// Notices logged since the last call. Nothing is news while no frames arrive or right after they
/// start: the iPad gets the whole log again on every connect.
fn news<'a>(seen: &mut Option<u32>, live: bool, stats: &'a stats::Stats) -> Vec<&'a stats::Entry> {
    let new = seen.map_or(0, |seen| stats.log_rev.saturating_sub(seen)) as usize;
    *seen = live.then_some(stats.log_rev);
    stats.log.iter().rev().take(new).rev().filter(|e| e.notice).collect()
}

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
        "HOLD" => ("HOLD 1 S", false),
        "FAV" => ("FAVOURITE", true),
        "UNFAV" => ("REMOVED", false),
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
        // never animate a font size: each one stays in egui's font atlas, which grew past 100 MB that way
        let size = (r.width() / 9.0).clamp(22.0, 52.0);
        plate(&p, r.center(), label, size, th.accent, th.primary, th.bg, a);
    }
}

/// A word on a dark plate between two brackets, centred on `c`; `a` 0..1 fades it.
#[allow(clippy::too_many_arguments)]
fn plate(p: &egui::Painter, c: egui::Pos2, text: &str, size: f32, col: Color32, edge: Color32, bg: Color32, a: f32) {
    let g = p.layout_no_wrap(text.to_string(), display(size), col.gamma_multiply(a));
    let plate = Rect::from_center_size(c, g.size() + vec2(size * 1.6, size * 0.6));
    p.rect_filled(plate, 2.0, bg.gamma_multiply(0.92 * a));
    for side in [-1.0, 1.0] {
        let x = c.x + side * plate.width() / 2.0;
        let tick = side * size * 0.3;
        let pts = vec![pos2(x - tick, plate.top()), pos2(x, plate.top()), pos2(x, plate.bottom()), pos2(x - tick, plate.bottom())];
        p.add(Shape::line(pts, Stroke::new(1.5, edge.gamma_multiply(a))));
    }
    p.galley(c - g.size() / 2.0, g, col);
}

/// DOWNED or DEAD over all panels: a red wash with scan lines and the word on a plate, in the
/// look of `reboot`. `pulse` 0..1 breathes the wash and the word.
fn casualty(p: &egui::Painter, r: Rect, th: &Theme, text: &str, pulse: f32) {
    p.rect_filled(r, 0.0, th.alert.gamma_multiply(0.14 + 0.1 * pulse));
    let mut y = r.top();
    while y < r.bottom() {
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, th.bg.gamma_multiply(0.3)));
        y += 4.0;
    }
    // long words ("BEWUSSTLOS") shrink to the window
    let size = (r.width() / 9.0).clamp(28.0, 72.0);
    let wide = p.layout_no_wrap(text.to_string(), display(size), th.alert).size().x;
    let size = size * (r.width() * 0.6 / wide).min(1.0);
    plate(p, r.center(), text, size, th.alert, th.alert, th.bg, 0.7 + 0.3 * pulse);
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

use crate::widgets::ease;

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
pub(crate) fn outline(r: Rect, corner: Corner) -> Vec<egui::Pos2> {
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

/// Background of the settings sheet: opaque panel, HUD grid, glowing left edge with accent ticks.
fn sheet_bg(p: &egui::Painter, r: Rect, th: &Theme) {
    p.rect_filled(r, 0.0, th.bg.lerp_to_gamma(th.panel, 0.5));
    hud_grid(p, r, th.primary);
    let glow = Rect::from_min_size(r.min, vec2(48.0, r.height()));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(glow.left_top(), th.primary.gamma_multiply(0.14));
    mesh.colored_vertex(glow.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(glow.right_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(glow.left_bottom(), th.primary.gamma_multiply(0.14));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
    p.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.5, th.primary));
    for y in [r.top(), r.bottom() - 90.0] {
        p.line_segment([pos2(r.left() + 1.5, y), pos2(r.left() + 1.5, y + 90.0)], Stroke::new(4.0, th.accent));
    }
}

/// Bigger type and theme-coloured, slightly angular controls inside the settings sheet.
fn sheet_style(ui: &mut Ui, th: &Theme) {
    let st = ui.style_mut();
    st.text_styles.insert(egui::TextStyle::Body, FontId::proportional(17.0));
    st.text_styles.insert(egui::TextStyle::Button, FontId::proportional(17.0));
    st.text_styles.insert(egui::TextStyle::Small, FontId::proportional(13.5));
    st.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(15.0));
    st.spacing.interact_size.y = 40.0;
    st.spacing.item_spacing = vec2(10.0, 8.0);
    st.spacing.button_padding = vec2(12.0, 8.0);
    let v = &mut st.visuals;
    v.extreme_bg_color = th.bg;
    v.selection.stroke = Stroke::new(1.5, th.accent);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(2);
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, th.primary.gamma_multiply(0.4));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, th.primary);
}

/// Title, version and close button; true when the close button was clicked.
fn sheet_header(ui: &mut Ui, th: &Theme) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
    let close = Rect::from_center_size(pos2(r.right() - 20.0, r.top() + 40.0), vec2(40.0, 40.0));
    let resp = ui.interact(close, egui::Id::unique("settings_close"), Sense::click());
    let p = ui.painter();
    let title = tr("Settings").to_uppercase();
    let room = close.left() - r.left() - 16.0;
    let size = (24.0 * room / p.layout_no_wrap(title.clone(), display(24.0), th.primary).size().x.max(1.0)).clamp(12.0, 24.0);
    p.text(pos2(r.left(), r.top() + 32.0), Align2::LEFT_CENTER, title, display(size), th.primary);
    p.text(
        pos2(r.left(), r.top() + 58.0),
        Align2::LEFT_CENTER,
        concat!("StarMFD v", env!("CARGO_PKG_VERSION")),
        FontId::proportional(13.5),
        th.text.gamma_multiply(0.5),
    );
    let col = if resp.hovered() { th.accent } else { th.text.gamma_multiply(0.7) };
    if resp.hovered() {
        p.add(Shape::convex_polygon(outline(close, th.corner), th.primary.gamma_multiply(0.15), Stroke::new(1.0, th.primary)));
    }
    let x = close.shrink(13.0);
    p.line_segment([x.left_top(), x.right_bottom()], Stroke::new(2.0, col));
    p.line_segment([x.right_top(), x.left_bottom()], Stroke::new(2.0, col));
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, th.primary.gamma_multiply(0.35)));
    p.line_segment([r.left_bottom(), r.left_bottom() + vec2(64.0, 0.0)], Stroke::new(2.5, th.accent));
    resp.on_hover_text(tr("Close")).clicked()
}

/// Section heading: accent marker, display font, rule to the right edge.
fn section(ui: &mut Ui, th: &Theme, title: &str) {
    ui.add_space(18.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    let y = r.center().y;
    p.rect_filled(Rect::from_min_size(pos2(r.left(), y - 7.0), vec2(4.0, 14.0)), 0.0, th.accent);
    let g = p.layout_no_wrap(title.to_uppercase(), display(14.0), th.primary);
    let end = r.left() + 14.0 + g.size().x;
    p.galley(pos2(r.left() + 14.0, y - g.size().y / 2.0), g, th.primary);
    if end + 12.0 < r.right() {
        p.line_segment([pos2(end + 12.0, y), pos2(r.right(), y)], Stroke::new(1.0, th.primary.gamma_multiply(0.3)));
    }
    ui.add_space(4.0);
}

fn caption(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).size(13.5).color(th.text.gamma_multiply(0.6)));
}

/// Settings row with a sliding switch in the theme's corner style; true when it was flipped.
fn toggle(ui: &mut Ui, th: &Theme, on: &mut bool, label: &str, hint: Option<&str>) -> bool {
    let w = ui.available_width();
    let sw = vec2(50.0, 26.0);
    let text_w = w - sw.x - 32.0;
    let title = ui.painter().layout(label.to_string(), FontId::proportional(17.0), th.text, text_w);
    let sub = hint.map(|h| ui.painter().layout(h.to_string(), FontId::proportional(13.5), th.text.gamma_multiply(0.55), text_w));
    let text_h = title.size().y + sub.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, (text_h + 20.0).max(50.0)), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, 2.0, th.primary.gamma_multiply(0.08));
    }
    let mut y = r.center().y - text_h / 2.0;
    let title_h = title.size().y;
    p.galley(pos2(r.left() + 10.0, y), title, th.text);
    y += title_h + 3.0;
    if let Some(g) = sub {
        p.galley(pos2(r.left() + 10.0, y), g, th.text);
    }
    let s = Rect::from_center_size(pos2(r.right() - 10.0 - sw.x / 2.0, r.center().y), sw);
    let edge = th.primary.gamma_multiply(0.5).lerp_to_gamma(th.accent, t);
    p.add(Shape::convex_polygon(outline(s, th.corner), th.bg.lerp_to_gamma(th.accent.gamma_multiply(0.45), t), Stroke::new(1.0, edge)));
    let knob = Rect::from_center_size(pos2(egui::lerp(s.left() + 13.0..=s.right() - 13.0, t), s.center().y), vec2(18.0, 18.0));
    if t > 0.01 {
        p.circle_filled(knob.center(), 15.0, th.accent.gamma_multiply(0.18 * t));
    }
    p.add(Shape::convex_polygon(outline(knob, th.corner), th.text.gamma_multiply(0.6).lerp_to_gamma(th.text, t), Stroke::NONE));
    resp.changed()
}

/// Segmented selector; the highlight slides to the chosen option. True on change.
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, value: &mut T, options: &[(T, &str)]) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let cw = r.width() / options.len() as f32;
    let sel = options.iter().position(|(v, _)| v == value).unwrap_or(0);
    let x = ui.ctx().animate_value_with_time(resp.id, sel as f32, 0.18);
    let p = ui.painter();
    p.add(Shape::convex_polygon(outline(r, th.corner), th.bg, Stroke::new(1.0, th.primary.gamma_multiply(0.4))));
    let hi = Rect::from_min_size(pos2(r.left() + x * cw, r.top()), vec2(cw, r.height())).shrink(4.0);
    p.add(Shape::convex_polygon(outline(hi, th.corner), th.primary.gamma_multiply(0.3), Stroke::new(1.0, th.primary)));
    p.line_segment([pos2(hi.left() + 12.0, hi.bottom() - 4.0), pos2(hi.right() - 12.0, hi.bottom() - 4.0)], Stroke::new(2.0, th.accent));
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + i as f32 * cw, r.top()), vec2(cw, r.height()));
        let c = ui.interact(cell, resp.id.with(i), Sense::click());
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, v == value, *label));
        if c.clicked() && v != value {
            *value = *v;
            changed = true;
        }
        let col = if i == sel { th.text } else { th.text.gamma_multiply(if c.hovered() { 0.85 } else { 0.55 }) };
        p.text(cell.center(), Align2::CENTER_CENTER, *label, FontId::proportional(16.0), col);
    }
    changed
}

/// Grid of choices, for more options than a `segmented` row holds. True on change.
fn choices<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, value: &mut T, options: &[(T, &str)], cols: usize) -> bool {
    let (gap, h) = (6.0, 40.0);
    let rows = options.len().div_ceil(cols);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (h + gap) - gap), Sense::hover());
    let cw = (r.width() - gap * (cols - 1) as f32) / cols as f32;
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + (i % cols) as f32 * (cw + gap), r.top() + (i / cols) as f32 * (h + gap)), vec2(cw, h));
        let c = ui.interact(cell, resp.id.with(i), Sense::click());
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, v == value, *label));
        if c.clicked() && v != value {
            *value = *v;
            changed = true;
        }
        let t = ui.ctx().animate_bool_with_time(resp.id.with(("on", i)), v == value, 0.18);
        let p = ui.painter();
        let edge = th.primary.gamma_multiply(if c.hovered() { 0.8 } else { 0.4 }).lerp_to_gamma(th.primary, t);
        p.add(Shape::convex_polygon(outline(cell, th.corner), th.bg.lerp_to_gamma(th.primary, 0.3 * t), Stroke::new(1.0, edge)));
        if t > 0.01 {
            let y = cell.bottom() - 4.0;
            p.line_segment([pos2(cell.left() + 12.0, y), pos2(cell.right() - 12.0, y)], Stroke::new(2.0, th.accent.gamma_multiply(t)));
        }
        // long names (makers) shrink instead of running into the next cell
        widgets::text_in(p, cell.center(), Align2::CENTER_CENTER, label, 16.0, cw - 16.0, FontId::proportional, th.text.gamma_multiply(0.55 + 0.45 * t));
    }
    changed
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
        Tile { label: "", kind: Kind::Button, action: None, w, h, needs_value: false, words: ["OFF", "ON"] }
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
    fn every_seat_in_a_vehicle_has_the_makers_theme() {
        use crate::proto::v1::{ActorCrewRole as Role, VehicleType};
        for vehicle in [VehicleType::Ground, VehicleType::Gravlev, VehicleType::Spaceship] {
            for role in [Role::Pilot, Role::Gunner, Role::Crew, Role::Unspecified] {
                let mut f = context::tests::frame(ActorLocomotionState::Seated, role, Some(vehicle));
                f.vehicle.as_mut().unwrap().state.as_mut().unwrap().manufacturer = "Tumbril Land Systems".into();
                assert_eq!(App::theme_for(Some(&f)).name, "Tumbril", "{vehicle:?} {role:?}");
                f.actor.as_mut().unwrap().state.as_mut().unwrap().locomotion = ActorLocomotionState::OnFoot as i32;
                assert_eq!(App::theme_for(Some(&f)).name, theme::NEUTRAL.name);
            }
        }
    }

    #[test]
    fn the_log_from_before_a_connect_is_no_news() {
        let log = |n: u32| stats::Stats { log: (0..n).map(|_| stats::Entry { notice: true, ..Default::default() }).collect(), log_rev: n, ..Default::default() };
        let mut seen = None;
        // the web client's first UI frames, before the first message
        assert_eq!(news(&mut seen, false, &log(0)).len(), 0);
        assert_eq!(news(&mut seen, true, &log(9)).len(), 0);
        assert_eq!(news(&mut seen, true, &log(11)).len(), 2);
        assert_eq!(news(&mut seen, true, &log(11)).len(), 0);
        // offline and back
        assert_eq!(news(&mut seen, false, &log(0)).len(), 0);
        assert_eq!(news(&mut seen, true, &log(11)).len(), 0);
    }

    #[test]
    fn tap_on_holdable_action_is_a_short_hold() {
        assert_eq!(press(true, false, 30, true), Some(Some(TAP_MS)));
        assert_eq!(press(true, false, 600, false), Some(Some(600)));
        assert_eq!(press(true, false, 60_000, false), Some(Some(10_000)));
        assert_eq!(press(false, false, 30, true), Some(None));
        // finger slid off the tile before release
        assert_eq!(press(true, false, 30, false), None);
        assert_eq!(press(false, false, 600, false), None);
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
        assert!(stars("emote_wave", CONFIRM_MS, true));
        assert!(!stars("emote_wave", CONFIRM_MS - 1, true));
        assert!(!stars("emote_wave", 3_000, false), "a scroll drag");
        assert!(!stars("mobiglas", 3_000, true));
        assert_eq!(ack_label("FAV"), ("FAVOURITE", true));

        let mut tiles = pages::tiles(PageId::Social);
        let first = tiles[0].action;
        favs_first(&mut tiles, &["emote_sit".into(), "emote_gone".into(), "emote_clap".into()]);
        let got: Vec<_> = tiles.iter().take(3).map(|t| t.action).collect();
        assert_eq!(got, [Some("emote_sit"), Some("emote_clap"), first]);
    }

    #[test]
    fn hold_to_send_ignores_taps() {
        assert_eq!(press(false, true, 300, true), None);
        assert_eq!(press(false, true, CONFIRM_MS - 1, false), None);
        assert_eq!(press(false, true, CONFIRM_MS, false), Some(None));
        assert_eq!(press(true, true, 1_500, false), Some(Some(1_500)));
        assert_eq!(ack_label("HOLD"), ("HOLD 1 S", false));
    }

    #[test]
    fn only_a_quick_sideways_flick_turns_the_page() {
        assert_eq!(flick_step(true, vec2(-120.0, 10.0), 0.2), Some(1));
        assert_eq!(flick_step(true, vec2(120.0, -10.0), 0.2), Some(-1));
        // too slow (a hold), too short (a tap), mostly vertical (a scroll), begun outside the page
        assert_eq!(flick_step(true, vec2(-120.0, 0.0), 0.8), None);
        assert_eq!(flick_step(true, vec2(-20.0, 0.0), 0.1), None);
        assert_eq!(flick_step(true, vec2(-80.0, 70.0), 0.2), None);
        assert_eq!(flick_step(false, vec2(-120.0, 0.0), 0.2), None);
    }

    #[test]
    fn hold_progress_cuts_the_outline_at_x() {
        let square = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert_eq!(left_of(&square, 4.0), vec![pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 10.0), pos2(0.0, 10.0)]);
        assert!(left_of(&square, -1.0).is_empty());
        assert_eq!(left_of(&square, 10.0).len(), 4);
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
