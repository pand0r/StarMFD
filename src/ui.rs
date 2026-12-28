//! The window: status bar, 1..3 MFD panels side by side, page tabs, settings. What a tile knows is
//! in `tiles.rs`, how everything looks in `skin/`.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{self, Color32, FontId, ImageSource, Rect, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2};
#[cfg(not(target_arch = "wasm32"))]
use sc_telemetry_client::{ConnectionStatus, Passphrase, PASSPHRASE_HINT};
use crate::proto::v1::{ActorLocomotionState, GameState};

use crate::blueprints::{catalogue, Collection};
#[cfg(not(target_arch = "wasm32"))]
use crate::blueprints::{set_catalogue, Catalogue};
use crate::context::{self, Context, Frame};
#[cfg(not(target_arch = "wasm32"))]
use crate::gametext::{self, Job, Texts};
use crate::controls::{caption, choices, section, segmented, sheet_bg, sheet_header, sheet_style, toggle};
use crate::debug::{Level, Monitor};
use crate::i18n::{self, tr};
use crate::demo::Scenario;
#[cfg(not(target_arch = "wasm32"))]
use crate::demo::Sim;
use crate::pages::{self, PageId};
use crate::paint::{display, ease, glow_arc, outline, plate, text_in};
use crate::readings::Data;
use crate::skin::{self, Alarm, Page, Skin, Tab};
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
use crate::theme::{self, Fader, Theme};
use crate::wire::Prefs;
use crate::tiles::{ack_label, answered, long_presses, Deck};

mod browse;
use browse::{Browse, Change};

/// Minimum panel width before another MFD panel is added side by side.
const PANEL_MIN_W: f32 = 480.0;
const BAR_H: f32 = 44.0;
/// Context-switch animation per panel, and the delay between panels (s).
const REBOOT_TIME: f32 = 0.9;
const REBOOT_STAGGER: f32 = 0.12;
/// Seconds without a new frame before the data counts as stale.
const STALE_AFTER: f64 = 5.0;
/// Seconds a change of the law stays over the panels.
const TOAST_TIME: f64 = 4.0;
/// Seconds the missile band outlasts its lamp, so a lamp that flickers does not make it jump.
const MISSILE_HOLD: f64 = 1.0;
/// Seconds without helmet and air before the warning: the way through an airlock may flicker.
const EXPOSED_AFTER: f64 = 0.5;
/// Seconds a hit lights up.
const HIT_TIME: f64 = 1.4;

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
    /// Where the BLUEPRINTS and the CONTRACT page stand.
    browse: [Browse; 2],
    /// Only for a skin that turns its pages (`Skin::turn_time`).
    shown: Option<Shown>,
    turn: Option<Turn>,
}

#[derive(Default)]
struct OnScreen {
    /// Lower end of the lowest instrument.
    instruments: f32,
    /// Upper ends of all tiles.
    rows: Vec<f32>,
}

impl OnScreen {
    /// Place of the missile band: at the bottom, below every instrument, at least as high as the status bar.
    fn band(self, window: Rect) -> Rect {
        let top = window.bottom() - (window.height() * 0.18).clamp(96.0, 140.0);
        // rather the whole row of keys than a sliver of it
        let top = self.rows.into_iter().filter(|y| (top - 18.0..top).contains(y)).fold(top, f32::min) - 2.0;
        let top = top.max(self.instruments + 4.0).min(window.bottom() - BAR_H);
        Rect::from_min_max(pos2(window.left(), top), window.max)
    }
}

/// Missile and hit: when their lamps came on, and what the player did about it.
#[derive(Default)]
struct Threat {
    /// When the missile lamp was last on.
    missile: Option<f64>,
    /// The player tapped the band away; the next missile brings it back.
    seen: bool,
    hit_lamp: bool,
    /// When the last hit began.
    hit: Option<f64>,
}

impl Threat {
    fn update(&mut self, missile: bool, hit: bool, now: f64) {
        if missile {
            self.seen &= self.incoming(now);
            self.missile = Some(now);
        }
        // a lamp that stays on is one hit
        if hit && !self.hit_lamp {
            self.hit = Some(now);
            // it was the missile: the hit takes the band's place at once
            if !missile {
                self.missile = None;
            }
        }
        self.hit_lamp = hit;
    }

    fn incoming(&self, now: f64) -> bool {
        self.missile.is_some_and(|at| now - at < MISSILE_HOLD)
    }

    /// How far the flash of a hit has come, 0..1.
    fn flash(&self, now: f64) -> Option<f32> {
        self.hit.map(|at| ((now - at) / HIT_TIME) as f32).filter(|k| *k < 1.0)
    }
}

/// No helmet where there is no air.
#[derive(Default)]
struct Exposure {
    since: Option<f64>,
    /// The player tapped the warning away; it is back the next time.
    seen: bool,
}

impl Exposure {
    /// Whether the warning is up.
    fn update(&mut self, exposed: bool, now: f64) -> bool {
        if !exposed {
            *self = Self::default();
            return false;
        }
        now - *self.since.get_or_insert(now) >= EXPOSED_AFTER && !self.seen
    }
}

/// What a panel painted in the last frame: the tabs, then from `body` on the page.
struct Shown {
    page: PageId,
    shapes: Vec<ClippedShape>,
    body: usize,
}

/// A page on its way to the next one.
struct Turn {
    at: f64,
    rect: Rect,
    leaf: Vec<ClippedShape>,
    /// Turning back: the old page, which the leaf comes down on.
    under: Option<Vec<ClippedShape>>,
}

pub struct App {
    #[cfg(not(target_arch = "wasm32"))]
    host: Host,
    session: Session,
    /// The shared settings as last exchanged with the other devices (see `sync`).
    synced: Prefs,
    /// The look the player chose (⚙ › Display › Theme).
    skin: &'static dyn Skin,
    one_panel: bool,
    #[cfg(not(target_arch = "wasm32"))]
    fullscreen: bool,
    show_settings: bool,
    panels: Vec<PanelState>,
    fader: Fader,
    applied: Option<Theme>,
    message: Option<(String, f64)>,
    /// Width of the status bar's buttons in the last frame.
    bar_buttons: f32,
    /// Detail text of a status-bar warning, opened by a tap: (text, left edge, when).
    notice: Option<(String, f32, f64)>,
    /// A change of the law around the player, shown over the panels: (text, a caution, when).
    toast: Option<(String, bool, f64)>,
    /// Log revision already looked at for `toast`; `None` while no frames arrive (see `news`).
    seen_log: Option<u32>,
    threat: Threat,
    exposure: Exposure,
    /// What the pages show in this frame, for the missile band (`warn`).
    shown: std::cell::RefCell<OnScreen>,
    /// Newest frame sequence number and when it changed, for STALE.
    seq: (Option<u64>, f64),
    show_debug: bool,
    monitor: Monitor,
    /// egui's time, also while the window is minimized: `ctx.input` keeps that of the last `ui()` then.
    clock: f64,
    /// Current context, front page and when they began, for the panels' reboot animation.
    switch: (Context, PageId, f64),
    deck: Deck,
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
    /// The settings all devices share, for the web server.
    prefs: tokio::sync::watch::Sender<Prefs>,
    /// The player's blueprints; a sample in demo mode.
    blueprints: tokio::sync::watch::Sender<Collection>,
    /// The real ones while the demo shows its sample.
    kept: Option<Collection>,
    /// The catalogue made from the game on this PC, or why there is none yet.
    catalogue: Result<&'static Catalogue, String>,
    /// Brings it from the thread that makes it; closed once that is done.
    making: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// The game was connected at the last look.
    linked: bool,
    /// The contract texts in the game itself, and what goes into them.
    texts: Texts,
    text_options: gametext::Options,
    /// The settings were open in the last frame: how the texts stand is looked up when they open.
    sheet_open: bool,
}

#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_ADDR: &str = "127.0.0.1:2942";

#[cfg(not(target_arch = "wasm32"))]
impl Host {
    fn new(get: &dyn Fn(&str) -> Option<String>, opts: &Options, prefs: Prefs, ctx: &egui::Context) -> (Self, Session) {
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
            prefs: tokio::sync::watch::Sender::new(prefs),
            blueprints: tokio::sync::watch::Sender::new(Collection::from_text(&get("blueprints").unwrap_or_default())),
            kept: None,
            catalogue: if cfg!(test) { Ok(catalogue()) } else { Err(catalogue().note.into()) },
            making: None,
            linked: false,
            // one folder for all profiles: they share the game
            texts: Texts::new(eframe::storage_dir("StarMFD").map(|d| d.join("texts"))),
            text_options: gametext::Options::without(&get("texts_off").unwrap_or_default()),
            sheet_open: false,
        };
        // after a patch the game's texts have to be written again; tests leave the game alone
        if !cfg!(test) {
            host.text_job(Job::Look);
            host.make_catalogue();
        }
        let session = host.connect();
        host.start_web(&session);
        (host, session)
    }

    /// Looks whether the game is another than the catalogue is for, and makes a new one then: some
    /// seconds of work in the background, else nothing.
    fn make_catalogue(&mut self) {
        let Some(kept) = eframe::storage_dir("StarMFD").map(|d| d.join("catalogue.tsv")).filter(|_| self.making.is_none()) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        self.making = Some(rx);
        std::thread::spawn(move || {
            let game = crate::gamelog::game_dir().ok_or_else(|| tr("No game found").to_string());
            let _ = tx.send(game.and_then(|g| crate::gamedata::load(&g, &kept)));
            ctx.request_repaint();
        });
    }

    /// Takes over a catalogue that is ready. Call it from `App::logic`.
    fn take_catalogue(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let made = match self.making.as_ref().map(|rx| rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(made)) => made,
            Some(Err(TryRecvError::Disconnected)) => Err(tr("Data.p4k is not laid out as expected").into()),
        };
        self.making = None;
        match (made, &self.catalogue) {
            (Ok(text), Ok(old)) if text == old.text => return,
            // the one for the game before the patch is better than none
            (Err(_), Ok(_)) => return,
            (Ok(text), _) => self.catalogue = Ok(Catalogue::read(text)),
            (Err(e), _) => self.catalogue = Err(e),
        }
        self.show_catalogue();
    }

    /// The game's, also in the demo; without a game the demo has made-up things to show.
    fn show_catalogue(&mut self) {
        set_catalogue(match &self.catalogue {
            Ok(c) => c,
            Err(_) if self.demo => Catalogue::sample(),
            Err(e) => Catalogue::none(e),
        });
        if self.kept.is_some() {
            self.blueprints.send_replace(Collection::demo());
        }
    }

    /// The player's own blueprints, also in demo mode.
    fn real_marks(&self) -> Vec<bool> {
        self.kept.as_ref().map_or_else(|| self.blueprints.borrow().marks(), Collection::marks)
    }

    fn text_job(&self, job: Job) {
        let ctx = self.ctx.clone();
        self.texts.start(job, self.real_marks(), move || ctx.request_repaint());
    }

    /// A new session for the current settings.
    fn connect(&mut self) -> Session {
        self.pass_error = None;
        self.show_catalogue();
        if self.demo {
            if self.kept.is_none() {
                self.kept = Some(self.blueprints.send_replace(Collection::demo()));
            }
            return Session::demo(self.rt.handle(), Arc::clone(&self.sim));
        }
        let pass = Passphrase::parse(&self.passphrase).unwrap_or_else(|e| {
            self.pass_error = Some(e.to_string());
            None
        });
        if let Some(real) = self.kept.take() {
            self.blueprints.send_replace(real);
        }
        let since = self.blueprints.borrow().since.clone();
        Session::live(self.rt.handle(), self.addr.trim(), pass, since)
    }

    /// (Re)starts or stops the web server to match `web_on`.
    fn start_web(&mut self, session: &Session) {
        self.web = None; // frees the port first
        self.web_error = None;
        if self.web_on {
            match web::Server::start(self.rt.handle(), self.web_token.clone(), session.link(), self.prefs.clone(), self.blueprints.clone(), self.ctx.clone()) {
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
        let on = |k: &str| get(k).as_deref() == Some("1");
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let skin = skin::by_id(&crate::demo::shot("THEME").or_else(|| get("theme")).unwrap_or_default());
        skin::install_fonts(&cc.egui_ctx, skin.fonts());
        long_presses(&cc.egui_ctx);
        let prefs = Prefs {
            theme: skin.id().into(),
            german: get("lang").as_deref() == Some("de"),
            one_panel: on("one_panel") || crate::demo::shot("ONE").is_some(),
            debug: on("debug") || crate::demo::shot("DEBUG").is_some(),
            smooth: on("smooth"),
            favs: get("fav_emotes").map(|s| s.split(',').filter(|a| !a.is_empty()).map(String::from).collect()).unwrap_or_default(),
        };
        i18n::set_german(prefs.german);
        #[cfg(not(target_arch = "wasm32"))]
        let (host, session) = Host::new(&get, &opts, prefs.clone(), &cc.egui_ctx);
        #[cfg(target_arch = "wasm32")]
        let session = Session::connect(&cc.egui_ctx);
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            host,
            session,
            skin,
            one_panel: prefs.one_panel,
            #[cfg(not(target_arch = "wasm32"))]
            fullscreen: opts.fullscreen,
            show_settings: false,
            panels: Vec::new(),
            fader: Fader::new(skin.dress(theme::NEUTRAL)),
            applied: None,
            message: None,
            bar_buttons: 0.0,
            notice: None,
            toast: None,
            seen_log: None,
            threat: Threat::default(),
            exposure: Exposure::default(),
            shown: Default::default(),
            seq: (None, 0.0),
            show_debug: prefs.debug,
            monitor: {
                let mut m = Monitor::default();
                m.smooth = prefs.smooth;
                m
            },
            clock: 0.0,
            switch: (Context::Offline, PageId::Status, f64::NEG_INFINITY),
            deck: Deck { favs: prefs.favs.clone().into(), flick_at: f64::NEG_INFINITY },
            synced: prefs,
        }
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

    fn blueprints(&self) -> Collection {
        #[cfg(not(target_arch = "wasm32"))]
        return self.host.blueprints.borrow().clone();
        #[cfg(target_arch = "wasm32")]
        self.session.blueprints()
    }

    fn mark_blueprint(&self, i: usize, on: bool) {
        let name = catalogue().blueprints[i].name;
        #[cfg(not(target_arch = "wasm32"))]
        self.host.blueprints.send_modify(|b| b.mark(name, on));
        #[cfg(target_arch = "wasm32")]
        self.session.mark_blueprint(name, on);
    }

    fn plan_blueprint(&self, i: usize, count: u32) {
        let name = catalogue().blueprints[i].name;
        #[cfg(not(target_arch = "wasm32"))]
        self.host.blueprints.send_modify(|b| b.set_planned(name, count));
        #[cfg(target_arch = "wasm32")]
        self.session.plan_blueprint(name, count);
    }

    /// The shared settings as they are here.
    fn prefs(&self) -> Prefs {
        Prefs {
            theme: self.skin.id().into(),
            german: i18n::is_german(),
            one_panel: self.one_panel,
            debug: self.show_debug,
            smooth: self.monitor.smooth,
            favs: self.deck.favs.borrow().clone(),
        }
    }

    fn set_prefs(&mut self, ctx: &egui::Context, p: &Prefs) {
        if p.theme != self.skin.id() {
            self.skin = skin::by_id(&p.theme);
            skin::install_fonts(ctx, self.skin.fonts());
        }
        i18n::set_german(p.german);
        self.one_panel = p.one_panel;
        self.show_debug = p.debug;
        self.monitor.smooth = p.smooth;
        self.deck.favs = p.favs.clone().into();
    }

    /// Keeps the settings the same on the PC and every iPad: passes on what was changed here, takes
    /// over what was changed elsewhere. An iPad that just connected changed nothing, so it takes the PC's.
    fn sync(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        let shared = Some(self.host.prefs.borrow().clone());
        #[cfg(target_arch = "wasm32")]
        let shared = self.session.prefs();
        // PC not reachable: what is changed meanwhile goes out once it is back
        let Some(theirs) = shared else { return };
        let mine = self.prefs();
        if mine != self.synced {
            #[cfg(not(target_arch = "wasm32"))]
            self.host.prefs.send_replace(mine.clone());
            #[cfg(target_arch = "wasm32")]
            self.session.set_prefs(mine.clone());
            self.synced = mine;
        } else if theirs != self.synced {
            self.set_prefs(ctx, &theirs);
            self.synced = theirs;
        }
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
        let mut v = if theme::luminance(th.bg) > 0.3 { egui::Visuals::light() } else { egui::Visuals::dark() };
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
        let body = FontId::proportional(self.skin.type_size());
        ctx.all_styles_mut(|s| drop(s.text_styles.insert(egui::TextStyle::Body, body.clone())));
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let flag = |on: bool| if on { "1" } else { "0" }.to_string();
        storage.set_string("theme", self.skin.id().into());
        storage.set_string("one_panel", flag(self.one_panel));
        storage.set_string("lang", if i18n::is_german() { "de" } else { "en" }.into());
        storage.set_string("debug", flag(self.show_debug));
        storage.set_string("smooth", flag(self.monitor.smooth));
        storage.set_string("fav_emotes", self.deck.favs.borrow().join(","));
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
            storage.set_string("texts_off", h.text_options.off());
            storage.set_string("blueprints", h.kept.as_ref().map_or_else(|| h.blueprints.borrow().to_text(), |c| c.to_text()));
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        self.clock = input.time.unwrap_or(self.clock);
    }

    /// Runs before every `ui()` and also while the window is minimized (then without `ui()`),
    /// so the iPad can switch demo mode and settings while the server window sits in the taskbar,
    /// and the monitor misses no report of the server.
    /// The web client reads its socket here, so a hidden page takes messages in too.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        {
            self.session.poll();
            // a dead socket wakes nobody: keep checking, also hidden, so it is redialled
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(on) = self.host.web.as_ref().and_then(|w| w.take_demo_request()) {
                if on != self.host.demo {
                    self.set_demo(on);
                }
            }
            self.host.take_catalogue();
            let linked = !self.host.demo && matches!(self.session.status(), ConnectionStatus::Connected);
            if linked && !std::mem::replace(&mut self.host.linked, linked) {
                // StarMFD may have been running since before a patch
                self.host.make_catalogue();
            }
            self.host.linked = linked;
            // what the game's log says the player received
            let finds = self.session.finds.borrow().clone();
            self.host.blueprints.send_if_modified(|b| b.absorb(&finds));
            // minimized, no `ui()` asks for the next run: twice per report of the server (one a second)
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        self.watch(self.session.frame().as_ref(), self.clock);
        self.sync(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let (frame, stats) = (self.session.frame(), self.session.stats());
        self.show(ui, frame, stats);
    }
}

impl App {
    /// Feeds the crash monitor and its curves.
    fn watch(&mut self, frame: Option<&Frame>, now: f64) {
        let game = frame.and_then(|f| f.game.as_ref());
        let in_game = game.is_some_and(|g| g.state() == GameState::InGame);
        self.monitor.update(game.and_then(|g| g.debug.as_ref()), in_game, now);
    }

    /// The whole window for one frame of the game. Apart from `ui`, so tests can draw any frame.
    fn show(&mut self, ui: &mut Ui, mut frame: Option<Frame>, stats: stats::Stats) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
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
        let (th, _) = self.fader.update(self.skin.dress(Self::theme_for(frame.as_ref())), now);
        for r in self.session.take_results() {
            // shortcut: parses the "action: STATUS" result line; switch to a typed result if that format changes.
            if let Some((name, status)) = r.split_once(": ") {
                answered(&ctx, name, status, now);
                // Only a refusal is news: a switch with a state shows no answer on its tile.
                let (text, ok) = ack_label(status);
                if !ok {
                    let what = pages::label_of(name).map_or(name, tr);
                    let why = if text == "Error" { status.to_owned() } else { th.word(tr(text)) };
                    self.message = Some((format!("{what}: {why}"), now));
                }
            }
        }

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

        self.shown.take();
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
                self.skin.pattern(ui.painter(), ui.max_rect(), &th);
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
                    self.skin.panel(ui.painter(), rect, i == 0, &th);
                    let inner = rect.shrink(self.skin.margin());
                    let from = painted(ui);
                    let shown = ui.scope_builder(UiBuilder::new().max_rect(inner).id_salt(("panel", i)), |ui| {
                        self.panel(ui, i, &pages, &th, frame.as_ref(), stale, now)
                    });
                    self.notice_turn(ui, i, &pages, rect, from, shown.inner, now);
                    // panels reboot one after another
                    let k = ((now - self.switch.2) as f32 - i as f32 * REBOOT_STAGGER) / REBOOT_TIME;
                    if k < 1.0 {
                        let label = match self.switch.1 {
                            PageId::Mining | PageId::Salvage | PageId::Scanning => self.switch.1.label(),
                            _ => self.switch.0.label(),
                        };
                        self.skin.switch_over(ui.painter(), rect, tr(label), k.max(0.0), &th);
                        ctx.request_repaint();
                    }
                    self.turn_page(ui, i, &th, now);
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

        self.warn(&ctx, &th, frame.as_ref().filter(|_| !stale), now);
        self.settings(&ctx, &th);
    }

    /// A missile on its way: a band over the status bar and the keys above it, never over an
    /// instrument. A hit: a short flash. No helmet where there is no air: the whole window, or what
    /// a missile leaves of it. A tap puts a warning away, the status bar goes on blinking.
    fn warn(&mut self, ctx: &egui::Context, th: &Theme, frame: Option<&Frame>, now: f64) {
        self.threat.update(frame.is_some_and(pages::missile), frame.is_some_and(pages::hit), now);
        let window = ctx.content_rect();
        let band = self.shown.take().band(window);
        let incoming = self.threat.incoming(now) && !self.threat.seen;
        // DEAD and DOWNED have the window to themselves
        let up = !self.session.died() && !self.session.downed();
        if self.exposure.update(up && frame.is_some_and(pages::exposed), now) {
            let id = egui::Id::unique("helmet");
            let r = if incoming { window.with_max_y(band.top()) } else { window };
            let tap = egui::Area::new(id).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| ui.allocate_rect(r, Sense::click()));
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, id));
            self.skin.missile(&p, r, r, &Alarm { word: tr("NO HELMET"), hint: tr("No breathable air"), counters: &[], now }, th);
            self.exposure.seen = tap.inner.clicked();
            ctx.request_repaint();
        }
        if incoming {
            let id = egui::Id::unique("missile");
            let tap = egui::Area::new(id).order(egui::Order::Middle).fixed_pos(band.min).constrain(false).show(ctx, |ui| ui.allocate_rect(band, Sense::click()));
            let counters = frame.map(|f| Data::new(f, ctx, &self.monitor, now, false).counters()).unwrap_or_default();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, id));
            self.skin.missile(&p, window, band, &Alarm { word: tr("MISSILE"), hint: "", counters: &counters, now }, th);
            self.threat.seen = tap.inner.clicked();
            ctx.request_repaint();
        }
        if let Some(k) = self.threat.flash(now) {
            let mut p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("hit")));
            p.set_opacity(1.0 - k);
            self.skin.hit_edge(&p, window, th);
            // the band has the same place, and a missile matters more
            if !incoming {
                p.set_opacity(((1.0 - k) / 0.3).min(1.0));
                let size = vec2((window.width() * 0.6).min(480.0), (band.height() - 16.0).min(92.0));
                self.skin.hit_plate(&p, Rect::from_center_size(band.center(), size), tr("HIT"), th);
            }
            ctx.request_repaint();
        }
    }

    fn status_bar(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) {
        egui::Panel::bottom("status")
            .exact_size(BAR_H)
            .frame(egui::Frame::NONE.fill(th.panel).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let status = self.session.status();
                    let (dot, text) = match &status {
                        _ if self.session.is_demo() => (th.accent, "Demo"),
                        ConnectionStatus::Connected if stale => (th.warn, "Stale"),
                        ConnectionStatus::Connected => (th.primary, "Connected"),
                        ConnectionStatus::Connecting => (th.warn, "Connecting …"),
                        ConnectionStatus::Unauthenticated => (th.alert, "Wrong passphrase"),
                        ConnectionStatus::Stale => (th.warn, "Stale"),
                        ConnectionStatus::Disconnected { .. } => (th.alert, "Disconnected"),
                    };
                    let text = th.word(tr(text));
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 9.0, dot.gamma_multiply(0.25));
                    ui.painter().circle_filled(r.center(), 5.0, dot);
                    ui.label(egui::RichText::new(text).strong().color(th.text));
                    ui.separator();
                    ui.label(egui::RichText::new(th.word(tr(context::context(frame).label()))).color(th.ink));
                    // what is only good to know shows as long as it does not run into the buttons
                    let taken = self.bar_buttons;
                    let fits = |ui: &Ui, text: &str| {
                        let w = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Body.resolve(ui.style()), th.text).size().x;
                        w + 16.0 < ui.available_width() - taken
                    };
                    // dangers show on every page; a stale frame warns of nothing
                    let alerts = frame.filter(|_| !stale).map(pages::alerts).unwrap_or_default();
                    let alerts = alerts.iter().map(|a| tr(a)).collect::<Vec<_>>().join(" · ");
                    // server trouble is shown even with the debug page off; it needs the game's debug info
                    let health = self.monitor.health(now).filter(|h| h.level == Level::Critical || self.show_debug && h.level == Level::Strained);
                    let trouble = health.as_ref().map(|h| if h.level == Level::Critical { "Server: crash suspected" } else { "Server: strained" });
                    // warnings come first: the name makes room for them
                    let warnings = format!("{alerts}{}", trouble.map(tr).unwrap_or_default());
                    let vehicle = frame.and_then(|f| f.vehicle.as_ref()).and_then(|v| v.state.as_ref());
                    if let Some(v) = vehicle.filter(|v| fits(ui, &format!("{}{warnings}", v.name))) {
                        ui.separator();
                        ui.label(egui::RichText::new(&v.name).color(th.text));
                    }
                    if let (Some(h), Some(text)) = (health, trouble) {
                        ui.separator();
                        let col = if h.level == Level::Critical {
                            let blink = ((now * 4.0).sin() * 0.5 + 0.5) as f32;
                            th.alert.gamma_multiply(0.55 + 0.45 * blink)
                        } else {
                            th.warn
                        };
                        let reasons = h.reasons.iter().map(|r| tr(r)).collect::<Vec<_>>().join("\n");
                        let resp = ui.add(egui::Label::new(egui::RichText::new(th.word(tr(text))).strong().color(col)).sense(Sense::click()));
                        if resp.clicked() {
                            self.notice = Some((reasons, resp.rect.left(), now));
                        }
                    }
                    if self.actions_off(frame) {
                        ui.separator();
                        let resp = ui.add(egui::Label::new(egui::RichText::new(th.word(tr("Actions off"))).strong().color(th.warn)).sense(Sense::click()));
                        if resp.clicked() {
                            self.notice = Some((format!("{}\n{ACTIONS_CFG}", tr(ACTIONS_HINT)), resp.rect.left(), now));
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if matches!(self.host.texts.now().status, Some(gametext::Status::Written { patched: true, .. })) {
                        ui.separator();
                        let text = egui::RichText::new(th.word(tr("Game texts out of date"))).strong().color(th.warn);
                        if ui.add(egui::Label::new(text).sense(Sense::click())).clicked() {
                            self.show_settings = true;
                        }
                    }
                    if !alerts.is_empty() {
                        ui.separator();
                        let blink = ((now * 4.0).sin() * 0.5 + 0.5) as f32;
                        ui.label(egui::RichText::new(alerts).strong().color(th.alert.gamma_multiply(0.55 + 0.45 * blink)));
                    }
                    if let Some(d) = self.monitor.latest().filter(|_| self.show_debug) {
                        let mut line = format!("FPS {:.0}", d.fps * self.monitor.fps_factor());
                        if let Some(sv) = &d.server {
                            line += &format!(" · SRV {:.0}", sv.fps);
                        }
                        if let Some(n) = &d.network {
                            line += &format!(" · {:.0} ms", n.ping_ms);
                        }
                        if fits(ui, &line) {
                            ui.separator();
                            ui.label(egui::RichText::new(line).color(th.text));
                        }
                    }
                    if let Some((msg, at)) = &self.message {
                        if now - at < 4.0 {
                            ui.separator();
                            ui.label(egui::RichText::new(msg).color(th.warn));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bar_button(ui, self.skin, th, "⚙", FontId::proportional(18.0), false).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        self.desktop_buttons(ui, th, now);
                        self.bar_buttons = ui.min_rect().width();
                    });
                });
            });
    }

    /// What StarMFD adds to the contract texts in the game, and the buttons that write and undo it.
    #[cfg(not(target_arch = "wasm32"))]
    fn game_texts(&mut self, ui: &mut Ui, th: &Theme) {
        use gametext::{Options, Status};
        let h = &mut self.host;
        caption(ui, th, tr("Adds to the texts in the game itself, to contracts and ship components. For that, StarMFD puts a global.ini into the game's folder, only when you press the button. It is always built from the game's own texts: what other programs changed in that file is replaced."));
        for (_, name, hint, at) in Options::ALL {
            toggle(ui, th, at(&mut h.text_options), tr(name), Some(tr(hint)));
        }
        let now = h.texts.now();
        let Some(status) = now.status else {
            caption(ui, th, tr(if now.busy { "Looking for the game …" } else { "No game found" }));
            return;
        };
        // what goes into the texts is not known yet
        if let Err(e) = &h.catalogue {
            caption(ui, th, tr(e));
            return;
        }
        ui.add_space(4.0);
        let up_to_date = Status::Written { made_with: gametext::fingerprint(catalogue(), h.text_options, &h.real_marks()), patched: false };
        let state = match &status {
            _ if now.busy => "One moment …",
            Status::Untouched => "Not written yet",
            Status::Written { patched: true, .. } => "The game has been updated: write the texts again",
            s if *s == up_to_date => "Written and up to date",
            Status::Written { .. } => "Your blueprints or these settings have changed: write the texts again",
        };
        caption(ui, th, tr(state));
        if let Some(game) = &now.game {
            caption(ui, th, &game.display().to_string());
        }
        ui.horizontal_wrapped(|ui| {
            let size = display(self.skin.type_size() - 1.0);
            if h.text_options != Options::from_text("") && bar_button(ui, self.skin, th, &th.word(tr("Write into the game")), size.clone(), !now.busy && status != up_to_date).clicked() {
                h.text_job(Job::Write(h.text_options));
            }
            if status != Status::Untouched && bar_button(ui, self.skin, th, &th.word(tr("Restore the original")), size, false).clicked() {
                h.text_job(Job::Restore);
            }
        });
        match &now.result {
            Some(Ok(done)) => caption(ui, th, tr(done)),
            Some(Err(e)) => drop(ui.label(egui::RichText::new(e).color(th.alert))),
            None => {}
        }
    }

    /// Fullscreen and self-update; the web client has neither.
    #[cfg(not(target_arch = "wasm32"))]
    fn desktop_buttons(&mut self, ui: &mut Ui, th: &Theme, now: f64) {
        let fs = &th.word(tr(if self.fullscreen { "Window" } else { "Fullscreen" }));
        if !self.host.headless && bar_button(ui, self.skin, th, fs, display(self.skin.type_size() - 1.0), false).clicked() {
            self.fullscreen = !self.fullscreen;
        }
        let updater = &self.host.updater;
        let label = match updater.state() {
            update::State::Available(v, _) => Some((format!("{} v{v}", th.word("Update")), String::new())),
            update::State::Installing => Some((th.word(tr("Update …")), String::new())),
            update::State::Ready => Some((th.word(tr("Restart")), String::new())),
            update::State::Failed(e) => Some((th.word(tr("Update failed")), e)),
            update::State::Idle => None,
        };
        if let Some((text, err)) = label {
            let resp = bar_button(ui, self.skin, th, &text, display(self.skin.type_size() - 1.0), true);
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

    /// Keeps what panel `i` painted since `from`, for a skin that turns its pages, and starts a turn
    /// when it is another page than before. `shown`: the page, its area and where its shapes begin.
    #[allow(clippy::too_many_arguments)]
    fn notice_turn(&mut self, ui: &Ui, i: usize, pages: &[PageId], rect: Rect, from: usize, shown: (PageId, Rect, usize), now: f64) {
        let state = &mut self.panels[i];
        if self.skin.turn_time() <= 0.0 {
            (state.shown, state.turn) = (None, None);
            return;
        }
        let (page, area, body) = shown;
        // with the margin: a page's outermost lines reach into it
        let area = Rect::from_min_max(pos2(rect.left(), area.top()), rect.max);
        let shapes = ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or_else(Vec::new, |l| l.all_entries().skip(from).cloned().collect()));
        let new = Shown { page, shapes, body: body - from };
        // another situation: the whole panel turns with its tabs, one panel after another
        let switched = self.switch.2 == now;
        if let Some(mut old) = state.shown.take().filter(|o| switched || o.page != page) {
            let nr = |p: PageId| pages.iter().position(|x| *x == p);
            state.turn = Some(if switched {
                Turn { at: now + (i as f32 * REBOOT_STAGGER) as f64, rect, leaf: old.shapes, under: None }
            } else if nr(page) < nr(old.page) {
                Turn { at: now, rect: area, leaf: new.shapes[new.body..].to_vec(), under: Some(old.shapes.split_off(old.body)) }
            } else {
                Turn { at: now, rect: area, leaf: old.shapes.split_off(old.body), under: None }
            });
        }
        state.shown = Some(new);
    }

    /// The leaf over panel `i` while its page turns. The new page below already takes presses.
    fn turn_page(&mut self, ui: &Ui, i: usize, th: &Theme, now: f64) {
        let Some(t) = &self.panels[i].turn else { return };
        let k = ((now - t.at) / self.skin.turn_time()) as f32;
        if k >= 1.0 {
            self.panels[i].turn = None;
            return;
        }
        let mut k = k.max(0.0);
        if let Some(old) = &t.under {
            skin::leaf::lay(ui.painter(), t.rect, old, th.bg);
            k = 1.0 - k;
        }
        skin::leaf::turn(ui.painter(), t.rect, &t.leaf, k, th.bg, th.text);
        ui.ctx().request_repaint();
    }

    /// One MFD: tabs and page. Returns the page, its area and where its shapes begin (`painted`).
    #[allow(clippy::too_many_arguments)]
    fn panel(&mut self, ui: &mut Ui, i: usize, pages: &[PageId], th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) -> (PageId, Rect, usize) {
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
            self.deck.flick_at = now;
        }
        let tabs = Rect::from_min_size(full.min, vec2(full.width(), tab_h));
        let tab_w = (full.width() - th.gap * (pages.len() - 1) as f32) / pages.len() as f32;
        let ctx = ui.ctx().clone();
        let mut row = Vec::with_capacity(pages.len());
        for (k, p) in pages.iter().enumerate() {
            let r = Rect::from_min_size(pos2(tabs.left() + k as f32 * (tab_w + th.gap), tabs.top()), vec2(tab_w, tab_h));
            let tab_id = ui.scope_id().with(("tab", k));
            let resp = ui.interact(r, tab_id, Sense::click());
            row.push(Tab { rect: r, text: tr(p.title(frame)).to_string(), on: ctx.animate_bool_with_time(tab_id.with("on"), *p == page, 0.25) });
            if resp.clicked() {
                self.panels[i].chosen.insert(key, *p);
                // the tab of the open page leads back to its start
                if *p == page {
                    self.panels[i].browse = Default::default();
                }
            }
        }
        let active = pages.iter().position(|p| *p == page).unwrap_or(0) as f32;
        let x = ctx.animate_value_with_time(ui.scope_id().with("tab_line"), active, 0.25);
        self.skin.tabs(ui.painter(), &row, x, th);
        let below_tabs = painted(ui);

        // the pause menu is open: the game takes no actions, so the page steps back like a stale one
        let paused = frame.and_then(|f| f.game.as_ref()).is_some_and(|g| g.menu_open);
        let dim = stale || paused || frame.is_none();
        let mut start_demo = false;
        let mut change = None;
        let lookup = [PageId::Blueprints, PageId::Mission].iter().position(|p| *p == page);
        let mut nav = lookup.map(|k| std::mem::take(&mut self.panels[i].browse[k])).unwrap_or_default();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            if page == PageId::Status {
                start_demo = self.status_page(ui, th, frame);
            } else {
                let out = egui::ScrollArea::vertical().id_salt(("scroll", i, lookup, nav.key())).show(ui, |ui| {
                    if lookup.is_none() {
                        self.page(ui, page, th, frame, dim, now, body.height());
                        return;
                    }
                    if page == PageId::Mission && nav.at_start() && frame.is_some_and(|f| pages::contract(f).is_some()) {
                        self.page(ui, page, th, frame, dim, now, body.height() * 0.36);
                    }
                    change = self.browse(ui, &mut nav, page, th, frame, dim, now, body.height());
                });
                if dim {
                    self.skin.veil(ui.painter(), body, th);
                }
                let below = out.content_size.y - out.inner_rect.height() - out.state.clamped_offset().y;
                scroll_hint(ui.painter(), body, th, out.state.clamped_offset().y > 1.0, below > 1.0);
            }
        });
        if let Some(k) = lookup {
            self.panels[i].browse[k] = nav;
        }
        match change {
            Some(Change::Own(blueprint, on)) => self.mark_blueprint(blueprint, on),
            Some(Change::Plan(blueprint, count)) => self.plan_blueprint(blueprint, count),
            None => {}
        }
        if start_demo {
            self.set_demo(true);
        }
        (page, body, below_tabs)
    }

    /// Connection state and setup help. True when the player pressed "start demo".
    fn status_page(&self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) -> bool {
        const CFG: &str = "server.game.telemetry.enabled = 1\nserver.game.telemetry.trigger.actions.enabled = 1";
        let connected = matches!(self.session.status(), ConnectionStatus::Connected);
        ui.add_space(12.0);
        let h = |s: &str| egui::RichText::new(s).size(22.0).color(th.ink).strong();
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
                    glow_arc(ui.painter(), r.center(), 9.0, a, a + 270.0, 2.5, th.primary);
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
                if bar_button(ui, self.skin, th, &th.word(tr(if copied { "Copied" } else { "Copy" })), display(12.0), false).clicked() {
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
        bar_button(ui, self.skin, th, &th.word(tr("Start demo")), display(12.0), true).clicked()
    }

    /// The page's tiles: `Deck` takes the input and says what each one shows, the skin arranges and paints.
    #[allow(clippy::too_many_arguments)]
    fn page(&self, ui: &mut Ui, id: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, avail_h: f32) {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let tiles = self.deck.tiles(&self.session, id, f, self.skin.power_panel());
        if tiles.is_empty() {
            if id == PageId::Debug {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr("No debug info from the game")).size(20.0).color(th.ink));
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
        let favs = self.deck.starred(&tiles);
        let plan = self.skin.layout(Page { id, tiles, favs, room: vec2(ui.available_width(), avail_h) }, th);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), plan.height), Sense::hover());
        let at = area.min.to_vec2();
        let ctx = ui.ctx().clone();
        let data = Data::new(f, &ctx, &self.monitor, now, dim);
        let instruments = plan.tiles.iter().filter(|(t, _)| matches!(t.kind, pages::Kind::Widget(_))).map(|(_, r)| r).chain(&plan.heroes);
        {
            let mut shown = self.shown.borrow_mut();
            // a page that scrolls ends where its panel does
            shown.instruments = instruments.map(|r| (r.bottom() + at.y).min(ui.clip_rect().bottom())).fold(shown.instruments, f32::max);
            shown.rows.extend(plan.tiles.iter().map(|(_, r)| r.top() + at.y));
        }
        for (title, r) in &plan.groups {
            self.skin.group(ui.painter(), &th.word(tr(title)), r.translate(at), th);
        }
        for r in &plan.blocks {
            self.skin.block(ui.painter(), r.translate(at), th);
        }
        for r in &plan.heroes {
            self.skin.hero(ui.painter(), id, r.translate(at), &data, th);
        }
        for (t, r) in &plan.tiles {
            let r = r.translate(at);
            let unit = plan.unit.unwrap_or(r.height());
            let view = self.deck.view(&self.session, ui, t, r, unit, self.skin.power_zones(t, r, unit), f, now);
            self.skin.tile(ui.painter(), &view, &data, th);
        }
    }

    /// Settings as a side sheet that slides in from the right over a dimmed backdrop.
    fn settings(&mut self, ctx: &egui::Context, th: &Theme) {
        #[cfg(not(target_arch = "wasm32"))]
        if std::mem::replace(&mut self.host.sheet_open, self.show_settings) != self.show_settings && self.show_settings && !cfg!(test) {
            self.host.text_job(Job::Look);
        }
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
                sheet_bg(ui.painter(), sheet, self.skin, th);
                let inner = sheet.shrink2(vec2(28.0, 0.0));
                ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                    sheet_style(ui, th);
                    if sheet_header(ui, th) {
                        self.show_settings = false;
                    }
                    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        section(ui, th, tr("Display"));
                        caption(ui, th, tr("Theme"));
                        let mut pick = skin::SKINS.iter().position(|s| s.id() == self.skin.id()).unwrap_or(0);
                        let options: Vec<(usize, &str)> = skin::SKINS.iter().map(|s| tr(s.name())).enumerate().collect();
                        if choices(ui, th, &mut pick, &options, 3) {
                            self.skin = skin::SKINS[pick];
                            skin::install_fonts(ui.ctx(), self.skin.fonts());
                        }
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
                            section(ui, th, tr("Texts in the game"));
                            self.game_texts(ui, th);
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
        let connect = egui::Button::new(egui::RichText::new(th.word(tr("Connect"))).font(display(15.0)).color(th.text))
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
                ui.label(egui::RichText::new(th.word(tr("Server mode"))).font(display(22.0)).color(th.ink));
                ui.label(tr("The MFDs are shown on the iPad."));
                ui.add_space(12.0);
                self.web_server(ui, th);
                ui.add_space(8.0);
                if bar_button(ui, self.skin, th, &th.word(tr("Show MFDs here")), display(12.0), false).clicked() {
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

/// How many shapes the layer holds so far.
fn painted(ui: &Ui) -> usize {
    ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.next_idx().0))
}

/// Height of the faded edge of a page that scrolls.
const FADE: f32 = 32.0;

/// Hint that a page scrolls: the cut-off edge fades into the background under a chevron.
fn scroll_hint(p: &egui::Painter, r: Rect, th: &Theme, up: bool, down: bool) {
    for (on, edge, dir) in [(up, r.top(), 1.0), (down, r.bottom(), -1.0)] {
        if !on {
            continue;
        }
        let mut mesh = egui::Mesh::default();
        for (y, col) in [(edge, th.bg), (edge + dir * FADE, Color32::TRANSPARENT)] {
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

/// Status-bar button in the skin's style; `strong` makes it stand out.
fn bar_button(ui: &mut Ui, skin: &dyn Skin, th: &Theme, text: &str, font: FontId, strong: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), font, if strong { skin.strong_ink(th) } else { th.text });
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 24.0).max(44.0), 34.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.12);
    skin.button(ui.painter(), r, strong, resp.hovered(), press, th);
    ui.painter().galley(r.center() - g.size() / 2.0, g, th.text);
    resp
}

/// Notices logged since the last call. Nothing is news while no frames arrive or right after they
/// start: the iPad gets the whole log again on every connect.
fn news<'a>(seen: &mut Option<u32>, live: bool, stats: &'a stats::Stats) -> Vec<&'a stats::Entry> {
    let new = seen.map_or(0, |seen| stats.log_rev.saturating_sub(seen)) as usize;
    *seen = live.then_some(stats.log_rev);
    stats.log.iter().rev().take(new).rev().filter(|e| e.notice).collect()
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

#[cfg(test)]
mod looks;

#[cfg(test)]
mod tests {
    use super::*;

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
    fn settings_are_the_same_here_and_on_the_ipad() {
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        let (app, ctx) = (&mut rig.app, rig.ctx.clone());
        app.sync(&ctx);
        assert_eq!(app.skin.id(), skin::SKINS[0].id());
        // changed on the iPad
        let theirs = Prefs { theme: "glass".into(), german: true, one_panel: true, debug: true, smooth: true, favs: vec!["emote_sit".into()] };
        app.host.prefs.send_replace(theirs.clone());
        app.sync(&ctx);
        assert_eq!(app.prefs(), theirs);
        // changed here: goes out, and the iPad's older choice does not come back
        app.show_debug = false;
        app.sync(&ctx);
        app.sync(&ctx);
        let want = Prefs { debug: false, ..theirs };
        assert_eq!((app.prefs(), app.host.prefs.borrow().clone()), (want.clone(), want));
        i18n::set_german(false);
    }

    #[test]
    fn a_minimized_window_keeps_watching_the_server() {
        use eframe::App as _;
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        rig.step(vec![]);
        // the demo session sends its first frame from its own task
        let sent = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            rig.app.session.frame().is_some()
        });
        assert!(sent);
        let (tx, wakes) = std::sync::mpsc::channel();
        rig.ctx.set_request_repaint_callback(move |i| {
            let _ = tx.send(i.delay);
        });
        // what eframe does with a minimized window: no `ui()`, and egui's own time stands still
        let mut input = egui::RawInput { time: Some(100.0), ..Default::default() };
        rig.app.raw_input_hook(&rig.ctx, &mut input);
        let _ = rig.ctx.run_logic(&input, |ctx| rig.app.logic(ctx, &mut eframe::Frame::_new_kittest()));
        assert!(rig.app.monitor.health(100.0).is_some(), "the monitor saw nothing");
        assert!(wakes.try_iter().any(|d| d.as_secs_f32() <= 0.5), "nothing runs `logic` again");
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
    fn the_missile_band_leaves_the_instruments_free() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0));
        let top = |instruments, rows: &[f32]| OnScreen { instruments, rows: rows.to_vec() }.band(window).top();
        assert_eq!(top(300.0, &[]), 572.0);
        assert_eq!(top(300.0, &[100.0, 560.0, 640.0]), 558.0, "takes the whole row");
        assert_eq!(top(600.0, &[560.0]), 604.0, "below the instrument");
        // one that reaches down to the status bar: the band has that bar to itself
        assert_eq!(top(656.0, &[]), 700.0 - BAR_H);
    }

    #[test]
    fn a_missile_put_away_stays_away_until_the_next_one() {
        let mut t = Threat::default();
        let shown = |t: &Threat, now| t.incoming(now) && !t.seen;
        t.update(true, false, 10.0);
        assert!(shown(&t, 10.0));
        t.seen = true;
        // the lamp flickers: still the same missile
        t.update(false, false, 10.5);
        t.update(true, false, 10.9);
        assert!(!shown(&t, 10.9));
        t.update(true, false, 20.0);
        assert!(shown(&t, 20.0));
        // it hits: the hit takes over at once, and a lamp that stays on is one hit
        t.update(false, true, 20.1);
        assert!(!shown(&t, 20.1) && t.flash(20.1) == Some(0.0));
        t.update(false, true, 20.1 + HIT_TIME);
        assert_eq!(t.flash(20.1 + HIT_TIME), None);
    }

    #[test]
    fn the_helmet_warning_waits_a_moment_and_comes_back_after_a_tap_only_anew() {
        let mut e = Exposure::default();
        assert!(!e.update(true, 10.0));
        assert!(!e.update(false, 10.2), "a flicker is no danger");
        assert!(!e.update(true, 10.3) && !e.update(true, 10.7) && e.update(true, 10.9));
        e.seen = true;
        assert!(!e.update(true, 60.0));
        e.update(false, 61.0);
        assert!(!e.update(true, 62.0) && e.update(true, 63.0));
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
}
