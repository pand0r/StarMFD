//! The window: status bar, 1..3 MFD panels side by side, page tabs, settings. What a tile knows is
//! in `tiles.rs`, how everything looks in `skin/`.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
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
use crate::gamelog::{self, Game};
#[cfg(not(target_arch = "wasm32"))]
use crate::gametext::{self, Job, Texts};
use crate::debug::{Level, Monitor};
use crate::i18n::{self, tr};
#[cfg(not(target_arch = "wasm32"))]
use crate::keys;
use crate::model;
#[cfg(not(target_arch = "wasm32"))]
use crate::model::Craft;
#[cfg(not(target_arch = "wasm32"))]
use crate::demo::{Scenario, Sim};
use crate::pages::{self, PageId};
use crate::paint::{display, fitted, outline, plate, text_in};
use crate::readings::Data;
use crate::sound;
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
mod scan;
mod settings;
mod standby;
use browse::{Browse, Change};
use scan::Scan;
#[cfg(not(target_arch = "wasm32"))]
use settings::{Area, Settings};

/// Minimum panel width before another MFD panel is added side by side.
const PANEL_MIN_W: f32 = 480.0;
/// A tab narrower than this cannot name the BLUEPRINTS page readably (measured in every skin at the width of a phone); in a seat the page is left out then.
const TAB_MIN: f32 = 60.0;
const BAR_H: f32 = 44.0;
/// Context-switch animation per panel, and the delay between panels (s).
const REBOOT_TIME: f32 = 0.9;
const REBOOT_STAGGER: f32 = 0.12;
/// Seconds without a new frame before the data counts as stale.
const STALE_AFTER: f64 = 5.0;
/// Between two looks for an update.
#[cfg(not(target_arch = "wasm32"))]
const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);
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
    leaf: skin::leaf::Leaf,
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
    #[cfg(not(target_arch = "wasm32"))]
    settings: Settings,
    /// Whether the start page shows how to set StarMFD up; unset: while there is no passphrase.
    #[cfg(not(target_arch = "wasm32"))]
    setup: Option<bool>,
    /// Why the last try to reach the game failed. The retries come and go, this stays.
    #[cfg(not(target_arch = "wasm32"))]
    unreached: bool,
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
    /// Which devices sound an alarm then (`Prefs::alarm`).
    alarm: u32,
    /// When it is due, apart from `exposure`: also without a window, and a tap changes nothing.
    siren: Exposure,
    /// What the pages show in this frame, for the missile band (`warn`).
    shown: std::cell::RefCell<OnScreen>,
    /// Newest frame sequence number and when it changed, for STALE.
    seq: (Option<u64>, f64),
    show_debug: bool,
    monitor: Monitor,
    /// Sequence number of the frame the monitor got last (`watch`).
    watched: Option<u64>,
    /// egui's time, also while the window is minimized: `ctx.input` keeps that of the last `ui()` then.
    clock: f64,
    /// Current context, front page and when they began, for the panels' reboot animation.
    switch: (Context, PageId, f64),
    deck: Deck,
    /// Without the BLUEPRINTS page; the log is not read for new ones.
    no_tracker: bool,
    /// The BLUEPRINTS page only on foot, not in a seat.
    foot_only: bool,
    /// What the log leaves out (`Prefs::log_off`).
    log_off: u32,
    /// The search field of the BLUEPRINTS page was open in this picture, and in the one before: it has the keyboard.
    typing: std::cell::Cell<bool>,
    searching: bool,
    /// The tablet's keyboard is wanted: from a touch on the search field to one elsewhere, or Enter.
    keyboard: std::cell::Cell<bool>,
    scan: Scan,
    order: Order,
}

/// How the places of a material are listed.
#[derive(Clone, Copy, Default)]
struct Order {
    /// The nearest first, else the likeliest.
    near: bool,
    /// Only those in the system the player is in.
    this_system: bool,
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
    /// The game answered once, so its side is set up; kept in the profile (`App::wants_setup`).
    met: bool,
    /// The game on this PC, and the channel the player chose (empty: the one started last).
    game: tokio::sync::watch::Receiver<Game>,
    pick: tokio::sync::watch::Sender<String>,
    /// Blueprints and passphrase of the channels not in use, by `gamelog::group`. Those in use are in
    /// `blueprints` (or `kept`) and `passphrase`.
    shelf: BTreeMap<String, Slot>,
    /// The group in use.
    group: String,
    /// The game's log is read for blueprints.
    track: Arc<AtomicBool>,
    /// The game's key for the helmet, as the player has it there.
    helmet_keys: Vec<u16>,
    /// How the scanner's number is read off the game's picture (`screen::MODE`); off until the player says so.
    scan_read: u8,
    demo: bool,
    /// Server mode: no MFDs on the PC, it only connects the iPad with the game.
    headless: bool,
    check_updates: bool,
    updater: Updater,
    /// When it was last looked for an update.
    checked: std::time::Instant,
    /// An update found at the start is still to be offered. One found later shows in the status bar only.
    offer: bool,
    /// The player has not been asked to the community Discord yet: once for each profile, whatever the answer.
    invite: bool,
    /// It waits for this, so that it does not stand over the setup: the game has let StarMFD in, now or before
    /// this start. Unlike `met`, a refused passphrase does not count.
    ready: bool,
    /// The question on screen.
    open: Option<Question>,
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
    /// Brings it from the thread that looks for it or makes it.
    making: Option<std::sync::mpsc::Receiver<Made>>,
    /// The game's data are to be read, which takes the player's word.
    ask: Option<Ask>,
    /// The question the player said yes to, until the data are read.
    reading: Option<Ask>,
    /// The player wants a 3D model of every ship, made from the game; else the skins draw their plain one.
    ships: bool,
    /// And the digits of the game's typefaces, for the reader of the scanner's number (`screen::set_patterns`).
    fonts: bool,
    /// They were looked for since the player wanted them: not again and again.
    fonts_tried: bool,
    /// They are being made.
    export: Option<Export>,
    /// `gamemodel::stamp` of the game nothing is left to do for: all are made, or it came to nothing.
    exported: Option<String>,
    /// Why there are none.
    export_error: Option<String>,
    /// Tells whether Star Citizen runs: its files are read only while it does not.
    playing: fn() -> bool,
    /// What it told at the last look, when that was and there was something to read.
    waits: bool,
    glance: Option<std::time::Instant>,
    /// `Ask::stamp` of the question the player said no to; not asked again for that one.
    refused: String,
    /// The game was connected at the last look.
    linked: bool,
    /// The model of the ship the player sits in, for the window and every iPad.
    craft: tokio::sync::watch::Sender<Craft>,
    /// What the window has shown of it.
    craft_seen: tokio::sync::watch::Receiver<Craft>,
    /// Which ship was looked for last, whether models are wanted, and which game they are all there for.
    craft_of: Option<(String, bool, Option<String>)>,
    /// The contract texts in the game itself, and what goes into them.
    texts: Texts,
    /// The player wants them at all.
    texts_on: bool,
    /// They are written again by themselves after new blueprints.
    texts_auto: bool,
    /// Release channels for whose texts blueprints came since the last time.
    texts_due: Vec<String>,
    /// No `--profile`. Only this one writes the texts by itself: all profiles share the game, and each has
    /// switches of its own for what goes into it.
    main_profile: bool,
    text_options: gametext::Options,
}

/// What StarMFD asks over the MFDs, one at a time.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Question {
    Update,
    Read,
    Discord,
}

/// The player's word on reading the game's data.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    Yes(Uses),
    No,
}

/// What the player wants besides the catalogue, each on its own.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Uses {
    ships: bool,
    fonts: bool,
    texts: bool,
}

/// The models of all ships while they are being made. Dropped, it ends after the ship it is at.
#[cfg(not(target_arch = "wasm32"))]
struct Export {
    done: std::sync::mpsc::Receiver<Result<bool, String>>,
    progress: Arc<crate::gamemodel::Progress>,
    stop: Arc<AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Export {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// How often StarMFD looks whether the game is closed by now, while there is something to read.
#[cfg(not(target_arch = "wasm32"))]
const GLANCE: std::time::Duration = std::time::Duration::from_secs(2);

/// What came of a look at the game's data.
#[cfg(not(target_arch = "wasm32"))]
enum Made {
    /// Kept from before, or just made.
    Catalogue(String),
    /// They are to be read first. With the catalogue from before a patch, if there is one.
    Ask(Ask, Option<String>),
    Failed(String),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq)]
struct Ask {
    /// What a "not now" counts for: `gamedata::stamp`, and as long as there are no data at all also this
    /// version of StarMFD, so the next one asks again.
    stamp: String,
    game: std::path::PathBuf,
    /// They were read before, for the game before a patch or by an older StarMFD.
    again: bool,
    /// Why the last try came to nothing.
    failed: Option<String>,
    /// How the switches of the question stand; they count once the player says yes.
    uses: Option<Uses>,
}

/// Where the catalogue made from this game is kept in our `folder`.
#[cfg(not(target_arch = "wasm32"))]
fn catalogue_file(folder: &std::path::Path, game: &std::path::Path) -> std::path::PathBuf {
    folder.join(format!("catalogue-{}.tsv", gamelog::channel(game)))
}

#[cfg(not(target_arch = "wasm32"))]
impl Ask {
    /// `usable`: there are data from before to go on with.
    fn new(stamp: String, game: std::path::PathBuf, again: bool, usable: bool) -> Self {
        Self { stamp: if usable { stamp } else { format!("{stamp} v{}", env!("CARGO_PKG_VERSION")) }, game, again, failed: None, uses: None }
    }
}

/// What a look or a read came to: the question that is open now, and what takes the catalogue's place, if
/// anything. `reading`: the question the player said yes to. `have`: the text of the catalogue in use.
#[cfg(not(target_arch = "wasm32"))]
fn settle(made: Made, reading: Option<Ask>, have: Option<&str>) -> (Option<Ask>, Option<Result<String, String>>) {
    let (ask, new) = match made {
        Made::Catalogue(text) => (None, Ok(text)),
        // the question comes back with the reason, or the old data would count as up to date
        Made::Failed(e) => (reading.map(|a| Ask { failed: Some(e.clone()), ..a }), Err(e)),
        Made::Ask(ask, old) => (Some(ask), old.ok_or_else(|| Catalogue::UNREAD.into())),
    };
    let same = match (&new, have) {
        (Ok(text), Some(have)) => text == have,
        // the one for the game before the patch is better than none
        (Err(_), have) => have.is_some(),
        (Ok(_), None) => false,
    };
    (ask, (!same).then_some(new))
}

/// What belongs to one group of release channels.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Slot {
    blueprints: Collection,
    passphrase: String,
}

/// The group whose blueprints and passphrase have the plain keys in the profile.
#[cfg(not(target_arch = "wasm32"))]
const LIVE: &str = "LIVE";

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
        let slot = |key: &str| Slot { blueprints: Collection::from_text(&get(&format!("blueprints{key}")).unwrap_or_default()), passphrase: get(&format!("passphrase{key}")).unwrap_or_default() };
        let mut shelf: BTreeMap<String, Slot> = get("groups").unwrap_or_default().split(',').filter(|g| !g.is_empty()).map(|g| (g.to_string(), slot(&format!("@{g}")))).collect();
        shelf.insert(LIVE.into(), slot(""));
        let pick = tokio::sync::watch::Sender::new(get("channel").unwrap_or_default());
        // tests leave the game alone
        let found = if cfg!(test) { Game::default() } else { Game::find(&pick.borrow()) };
        let group = Self::group_of(&found);
        let slot = shelf.remove(&group).unwrap_or_default();
        let game = {
            let ctx = ctx.clone();
            if cfg!(test) { tokio::sync::watch::Sender::new(found).subscribe() } else { gamelog::watch(rt.handle(), found, pick.subscribe(), move || ctx.request_repaint()) }
        };
        let craft = tokio::sync::watch::Sender::new(Craft::default());
        let mut craft_seen = craft.subscribe();
        craft_seen.mark_changed();
        // a profile from before 0.5.4 does not tell: with a passphrase it showed no steps, and so it stays
        let met = get("met").map_or(!slot.passphrase.is_empty(), |m| m == "1");
        let mut host = Self {
            rt,
            ctx: ctx.clone(),
            sim: Arc::new(Mutex::new(Sim::new())),
            addr: get("addr").unwrap_or_else(|| DEFAULT_ADDR.into()),
            met,
            passphrase: slot.passphrase,
            pass_error: None,
            game,
            pick,
            shelf,
            group,
            track: Arc::new(AtomicBool::new(!prefs.no_tracker)),
            helmet_keys: keys::from_text(&get("helmet_keys").unwrap_or_default()),
            scan_read: get("scan_read").and_then(|m| m.parse().ok()).filter(|m| *m <= crate::screen::FULL).unwrap_or(crate::screen::OFF),
            demo: opts.demo || get("demo").as_deref() == Some("1"),
            headless,
            check_updates,
            updater,
            checked: std::time::Instant::now(),
            offer: check_updates,
            invite: get("invited").as_deref() != Some("1"),
            ready: met,
            open: None,
            // server mode is pointless without the server
            web_on: headless || get("web").as_deref() == Some("1"),
            web_token: get("web_token").unwrap_or_else(new_token),
            web: None,
            web_error: None,
            prefs: tokio::sync::watch::Sender::new(prefs),
            blueprints: tokio::sync::watch::Sender::new(slot.blueprints),
            kept: None,
            catalogue: if cfg!(test) { Ok(catalogue()) } else { Err(catalogue().note.into()) },
            making: None,
            ask: None,
            reading: None,
            ships: get("ships").as_deref() == Some("1"),
            fonts: get("fonts").as_deref() != Some("0"),
            fonts_tried: false,
            export: None,
            exported: None,
            export_error: None,
            playing: if cfg!(test) { || false } else { crate::gamedata::playing },
            waits: false,
            glance: None,
            refused: get("refused").unwrap_or_default(),
            linked: false,
            craft,
            craft_seen,
            craft_of: None,
            // for all profiles: they share the game
            texts: Texts::new(eframe::storage_dir("StarMFD").map(|d| d.join("texts"))),
            texts_on: get("texts").as_deref() != Some("0"),
            texts_auto: get("texts_auto").as_deref() != Some("0"),
            texts_due: get("texts_due").unwrap_or_default().split(',').filter(|c| !c.is_empty()).map(Into::into).collect(),
            main_profile: opts.app_name == "StarMFD",
            text_options: gametext::Options::without(&get("texts_off").unwrap_or_default()),
        };
        // after a patch the game's texts have to be written again
        if !cfg!(test) {
            host.text_job(Job::Look);
            host.look_for_catalogue(false);
        }
        let session = host.connect();
        host.start_web(&session);
        (host, session)
    }

    fn group_of(game: &Game) -> String {
        game.dir.as_deref().map_or_else(|| LIVE.into(), |d| gamelog::group(&gamelog::channel(d)).to_string())
    }

    /// Folder of the release channel in use.
    fn game_dir(&self) -> Option<std::path::PathBuf> {
        self.game.borrow().dir.clone()
    }

    /// The game's channel changed: its own blueprints, passphrase, catalogue and texts take the place of
    /// those of the other. True when there is another game to connect to.
    fn take_game(&mut self) -> bool {
        if !self.game.has_changed().unwrap_or(false) {
            return false;
        }
        let before = self.texts.about();
        let game = self.game.borrow_and_update().clone();
        if game.dir == before {
            // only the list of what is installed
            return false;
        }
        self.swap_group(Self::group_of(&game));
        // the one of the other channel must not serve for this one's texts
        self.catalogue = Err(Catalogue::READING.into());
        self.show_catalogue();
        self.making = None;
        (self.ask, self.reading) = (None, None);
        self.want_ships(self.ships);
        self.want_fonts(self.fonts);
        self.look_for_catalogue(false);
        self.text_job(Job::Look);
        if !self.demo {
            self.no_craft();
        }
        true
    }

    fn swap_group(&mut self, group: String) {
        if group == self.group {
            return;
        }
        let new = self.shelf.remove(&group);
        // a channel seen for the first time: the passphrase may well be the same
        let new = new.unwrap_or_else(|| Slot { passphrase: self.passphrase.clone(), ..Default::default() });
        let old = Slot { blueprints: self.change_real(|b| std::mem::replace(b, new.blueprints)), passphrase: std::mem::replace(&mut self.passphrase, new.passphrase) };
        self.shelf.insert(std::mem::replace(&mut self.group, group), old);
    }

    /// Reads the player's own blueprints, also while the demo shows its sample.
    fn real<T>(&self, read: impl FnOnce(&Collection) -> T) -> T {
        match &self.kept {
            Some(kept) => read(kept),
            None => read(&self.blueprints.borrow()),
        }
    }

    /// Changes them. Every iPad gets the whole list after it, so only to change something.
    fn change_real<T>(&mut self, change: impl FnOnce(&mut Collection) -> T) -> T {
        if let Some(kept) = &mut self.kept {
            return change(kept);
        }
        let mut out = None;
        self.blueprints.send_modify(|b| out = Some(change(b)));
        out.expect("`send_modify` runs it")
    }

    /// Looks for the catalogue kept for this game. Without one it only asks: the game's archive is read
    /// when the player allowed it, some seconds of work in the background.
    fn look_for_catalogue(&mut self, allowed: bool) {
        let Some(folder) = eframe::storage_dir("StarMFD").filter(|_| self.making.is_none()) else { return };
        let game = self.game_dir();
        let (tx, rx) = std::sync::mpsc::channel();
        let (ctx, fonts) = (self.ctx.clone(), self.fonts);
        self.making = Some(rx);
        std::thread::spawn(move || {
            let made = match game.and_then(|g| Some((crate::gamedata::stamp(&g)?, g))) {
                None => Made::Failed(tr("No game found").into()),
                Some((stamp, game)) => {
                    let file = catalogue_file(&folder, &game);
                    let digits = crate::gamedata::digits_beside(&file);
                    let made = match crate::gamedata::kept(&file, &stamp) {
                        // the player may want the typefaces only now
                        Some((text, true)) if !allowed || !fonts || digits.exists() => Made::Catalogue(text),
                        _ if allowed => crate::gamedata::make(&game, &file, fonts).map_or_else(Made::Failed, Made::Catalogue),
                        old => Made::Ask(Ask::new(stamp, game, file.exists(), old.is_some()), old.map(|o| o.0)),
                    };
                    // the digits made with it, for the reader of the scanner's number
                    crate::screen::set_patterns(&if fonts { std::fs::read(digits).unwrap_or_default() } else { Vec::new() });
                    made
                }
            };
            let _ = tx.send(made);
            ctx.request_repaint();
        });
    }

    /// Looks for an update once more. What it finds is no longer offered by itself.
    fn check_again(&mut self) {
        self.checked = std::time::Instant::now();
        self.offer = false;
        self.updater.check();
    }

    /// The question to show. The one on screen stays until it is answered: no button may change its
    /// meaning under the finger.
    fn question(&mut self) -> Option<Question> {
        let due = |q| match q {
            Question::Update => self.offer && self.updater.state() != update::State::Idle,
            Question::Read => !self.demo && self.ask.as_ref().is_some_and(|a| a.stamp != self.refused),
            Question::Discord => !self.demo && self.invite && self.ready,
        };
        self.open = self.open.into_iter().chain([Question::Update, Question::Read, Question::Discord]).find(|q| due(*q));
        self.open
    }

    /// Takes the player's word; `read_on` does what it allows.
    fn allow(&mut self, word: Word) {
        let Some(ask) = self.ask.as_ref() else { return };
        let Word::Yes(uses) = word else {
            self.refused = ask.stamp.clone();
            return;
        };
        self.reading = self.ask.take();
        self.making = None;
        self.want_ships(uses.ships);
        self.want_fonts(uses.fonts);
        self.want_texts(uses.texts);
    }

    fn uses(&self) -> Uses {
        Uses { ships: self.ships, fonts: self.fonts, texts: self.texts_on }
    }

    /// Whether the player wants the game's typefaces. Those read before serve at once, else `read_on` gets them.
    fn want_fonts(&mut self, on: bool) {
        (self.fonts, self.fonts_tried, self.glance) = (on, false, None);
        let kept = self.digits().filter(|_| on).and_then(|f| std::fs::read(f).ok());
        crate::screen::set_patterns(&kept.unwrap_or_default());
    }

    /// Where the typefaces of this channel's game are kept. The file is missing as long as they were not read.
    fn digits(&self) -> Option<std::path::PathBuf> {
        let (folder, game) = eframe::storage_dir("StarMFD").zip(self.game_dir())?;
        Some(crate::gamedata::digits_beside(&catalogue_file(&folder, &game)))
    }

    /// Whether the player wants our texts in the game. Without them the original comes back at once; writing
    /// takes a press of its own the first time, then see `renew_texts`.
    fn want_texts(&mut self, on: bool) {
        self.texts_on = on;
        if !on && self.texts_written() {
            self.text_job(Job::Restore);
        }
    }

    /// The player received blueprints: the texts of every channel that shares them are behind now.
    fn blueprints_came(&mut self) {
        let own = self.game_dir().map(|d| gamelog::channel(&d));
        let all = gamelog::CHANNELS.iter().filter(|c| gamelog::group(c) == self.group).map(|c| c.to_string()).chain(own);
        for channel in all {
            if !self.texts_due.contains(&channel) {
                self.texts_due.push(channel);
            }
        }
    }

    /// Writes our texts again once the game is closed, after the player received blueprints. Only where they are
    /// in the game already, and only from data of this very game. Tried once: an error stands in the settings.
    fn renew_texts(&mut self, game: &std::path::Path) {
        let channel = gamelog::channel(game);
        let wanted = self.main_profile && self.texts_due.contains(&channel) && self.texts_auto && self.texts_on && self.text_options != gametext::Options::from_text("");
        if !wanted || self.demo || self.making.is_some() || !self.may_read(game) {
            return;
        }
        let now = self.texts.now();
        let Some(status) = now.status.filter(|_| !now.busy) else { return };
        let new = gametext::fingerprint(catalogue(), self.text_options, &self.real_marks());
        let behind = matches!(status, gametext::Status::Written { made_with, .. } if made_with != new);
        if behind && (self.playing)() {
            return;
        }
        self.texts_due.retain(|c| *c != channel);
        if behind {
            self.text_job(Job::Renew(self.text_options));
        }
    }

    /// Texts of ours are in the game.
    fn texts_written(&self) -> bool {
        matches!(self.texts.now().status, Some(gametext::Status::Written { .. }))
    }

    /// Whether the player wants the models. Begins anew with them, also after an error; without them the
    /// ones that are there stay in our folder.
    fn want_ships(&mut self, on: bool) {
        self.ships = on;
        (self.export, self.exported, self.export_error, self.glance) = (None, None, None, None);
    }

    /// Reads what the player allowed as soon as the game is closed: nobody is to be at its files while its
    /// anti-cheat looks. Call it from `App::logic`.
    fn read_on(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let game = self.game_dir();
        if let Some(export) = &self.export {
            let failed = match export.done.try_recv() {
                Err(TryRecvError::Empty) => return,
                // done, or the game was started meanwhile: the next look tells
                Ok(Ok(_)) => None,
                Ok(Err(e)) => Some(e),
                Err(TryRecvError::Disconnected) => Some("Data.p4k is not laid out as expected".into()),
            };
            self.export = None;
            self.glance = None;
            if failed.is_some() {
                // not again and again: the next start tries once more
                self.exported = game.as_deref().and_then(crate::gamemodel::stamp);
                self.export_error = failed;
            }
        }
        if self.glance.is_some_and(|g| g.elapsed() < GLANCE) {
            return;
        }
        self.glance = Some(std::time::Instant::now());
        if let Some(game) = &game {
            self.renew_texts(game);
        }
        // the typefaces are wanted since the catalogue was made: it is made once more, with them
        if let Some(game) = game.as_ref().filter(|g| self.fonts && !self.fonts_tried && self.reading.is_none() && self.making.is_none() && self.may_read(g)) {
            self.fonts_tried = true;
            if self.digits().is_some_and(|f| !f.exists()) {
                self.reading = crate::gamedata::stamp(game).map(|s| Ask::new(s, game.clone(), true, true));
            }
        }
        let catalogue = self.reading.is_some() && self.making.is_none();
        let ships = game.filter(|g| self.ships_due(g)).zip(eframe::storage_dir("StarMFD"));
        self.waits = (catalogue || ships.is_some()) && (self.playing)();
        // only when it says something else: every empty catalogue stays in memory for good and goes to every tablet
        let note = if self.waits { Catalogue::WAITS } else { Catalogue::READING };
        if catalogue && self.catalogue.as_ref().is_err_and(|e| e.as_str() != note) {
            self.catalogue = Err(note.into());
            self.show_catalogue();
        }
        if self.waits {
            return;
        }
        if catalogue {
            self.look_for_catalogue(true);
        } else if let Some((game, folder)) = ships {
            self.make_ships(game, folder);
        }
    }

    /// What is being read right now, and how much of it is done.
    fn progress(&self) -> Option<(&'static str, f32)> {
        if let Some(e) = &self.export {
            let [done, all] = [&e.progress.done, &e.progress.all].map(|n| n.load(Ordering::Relaxed) as f32);
            return Some(("Making the 3D models …", done / all.max(1.0)));
        }
        (self.reading.is_some() && self.making.is_some()).then_some((Catalogue::READING, 0.0))
    }

    /// Whether models of this game's ships are to be made, which the player allowed.
    fn ships_due(&mut self, game: &std::path::Path) -> bool {
        if !self.ships || !self.may_read(game) {
            return false;
        }
        let stamp = crate::gamemodel::stamp(game);
        if self.exported != stamp && eframe::storage_dir("StarMFD").is_some_and(|f| crate::gamemodel::complete(&f, game)) {
            self.exported = stamp.clone();
        }
        self.exported != stamp
    }

    /// Half a minute of work in the background. It ends early when the game is started.
    fn make_ships(&mut self, game: std::path::PathBuf, folder: std::path::PathBuf) {
        let (tx, done) = std::sync::mpsc::channel();
        let export = Export { done, progress: Default::default(), stop: Default::default() };
        let (progress, stop) = (Arc::clone(&export.progress), Arc::clone(&export.stop));
        let (ctx, playing) = (self.ctx.clone(), self.playing);
        self.export = Some(export);
        std::thread::spawn(move || {
            let go = || !stop.load(Ordering::Relaxed) && !playing();
            let _ = tx.send(crate::gamemodel::make(&game, &folder, &go, &progress));
            ctx.request_repaint();
        });
    }

    /// Takes over a catalogue that is ready. Call it from `App::logic`.
    fn take_catalogue(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let made = match self.making.as_ref().map(|rx| rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(made)) => made,
            Some(Err(TryRecvError::Disconnected)) => Made::Failed(tr("Data.p4k is not laid out as expected").into()),
        };
        self.making = None;
        let (ask, new) = settle(made, self.reading.take(), self.catalogue.as_ref().ok().map(|c| c.text));
        self.ask = ask;
        if let Some(new) = new {
            self.catalogue = new.map(Catalogue::read);
            self.show_catalogue();
        }
    }

    /// Made up, unless the demo of a debug build names a ship of this PC's models: for the pictures of the
    /// website (`SHOT_SHIP`), and to see how a tablet takes each model (`web::ships`).
    fn demo_craft(class: &str) -> Craft {
        if class.is_empty() {
            return Craft::sample();
        }
        let ship = eframe::storage_dir("StarMFD").and_then(|f| crate::gamemodel::find(&f, LIVE, class)).unwrap_or_default();
        Craft { class: class.into(), ship }
    }

    /// No ship, or no model of it.
    fn no_craft(&mut self) {
        self.craft.send_replace(if self.demo { Self::demo_craft(&crate::demo::shot("SHIP").unwrap_or_default()) } else { Craft::default() });
        self.craft_of = None;
    }

    /// Whether the player allowed to read the game as it is now: then the catalogue is made from it.
    fn may_read(&self, game: &std::path::Path) -> bool {
        self.catalogue.as_ref().is_ok_and(|c| crate::gamedata::stamp(game).is_some_and(|s| s == c.version))
    }

    /// The player sits in this ship: takes its model from our folder. Call it from `App::logic`.
    fn follow(&mut self, class: &str) {
        let of = (class.to_string(), self.ships, self.exported.clone());
        if class.is_empty() || self.craft_of.as_ref() == Some(&of) {
            return;
        }
        self.craft_of = Some(of);
        if self.demo {
            // its frames name a ship only in a debug build; the same one need not go to every tablet again
            if self.craft.borrow().class != class {
                self.craft.send_replace(Self::demo_craft(class));
            }
            return;
        }
        // after a patch the one from before is better than none, until the player allows a new read
        let ship = self.game_dir().zip(eframe::storage_dir("StarMFD")).filter(|_| self.ships).and_then(|(game, folder)| crate::gamemodel::find(&folder, &gamelog::channel(&game), class));
        self.craft.send_replace(Craft { class: class.into(), ship: ship.unwrap_or_default() });
    }

    /// The game's, also in the demo; without a game the demo has made-up things to show.
    fn show_catalogue(&mut self) {
        set_catalogue(match &self.catalogue {
            // screenshots show made-up things: nothing of the game gets into the repo
            _ if crate::demo::shot("SCENARIO").is_some() => Catalogue::sample(),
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
        self.real(Collection::marks)
    }

    fn text_job(&self, job: Job) {
        let ctx = self.ctx.clone();
        self.texts.start(job, self.game_dir(), self.real_marks(), move || ctx.request_repaint());
    }

    /// A new session for the current settings.
    fn connect(&mut self) -> Session {
        self.pass_error = None;
        self.show_catalogue();
        self.no_craft();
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
        Session::live(self.rt.handle(), self.addr.trim(), pass, self.game_dir(), since, Arc::clone(&self.track))
    }

    /// (Re)starts or stops the web server to match `web_on`.
    fn start_web(&mut self, session: &Session) {
        self.web = None; // frees the port first
        self.web_error = None;
        if self.web_on {
            match web::Server::start(self.rt.handle(), self.web_token.clone(), session.link(), self.prefs.clone(), self.blueprints.clone(), self.craft.subscribe(), self.ctx.clone()) {
                Ok(s) => self.web = Some(s),
                Err(e) => self.web_error = Some(format!("Port {}: {e}", web::port())),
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
        let list = |k: &str| get(k).map(|s| s.split(',').filter(|a| !a.is_empty()).map(String::from).collect()).unwrap_or_default();
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let skin = skin::by_id(&crate::demo::shot("THEME").or_else(|| get("theme")).unwrap_or_default());
        skin::install_fonts(&cc.egui_ctx, skin.fonts());
        long_presses(&cc.egui_ctx);
        if let Some(state) = &cc.wgpu_render_state {
            crate::gpu::start(state);
        }
        let prefs = Prefs {
            theme: skin.id().into(),
            german: get("lang").as_deref() == Some("de"),
            one_panel: on("one_panel") || crate::demo::shot("ONE").is_some(),
            debug: on("debug") || crate::demo::shot("DEBUG").is_some(),
            smooth: on("smooth"),
            favs: list("fav_emotes"),
            no_tracker: on("no_tracker"),
            foot_only: on("foot_only"),
            log_off: get("log_off").and_then(|b| b.parse().ok()).unwrap_or(0),
            pins: list("pins"),
            near: on("near"),
            this_system: on("this_system"),
            alarm: get("alarm").and_then(|a| a.parse().ok()).unwrap_or(sound::PC),
            helmet_key: get("helmet_key").as_deref() != Some("0"),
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
            #[cfg(not(target_arch = "wasm32"))]
            settings: Settings::default(),
            #[cfg(not(target_arch = "wasm32"))]
            setup: None,
            #[cfg(not(target_arch = "wasm32"))]
            unreached: false,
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
            alarm: prefs.alarm,
            siren: Exposure::default(),
            shown: Default::default(),
            seq: (None, 0.0),
            show_debug: prefs.debug,
            monitor: {
                let mut m = Monitor::default();
                m.smooth = prefs.smooth;
                m
            },
            watched: None,
            clock: 0.0,
            switch: (Context::Offline, PageId::Status, f64::NEG_INFINITY),
            deck: Deck { favs: prefs.favs.clone().into(), flick_at: f64::NEG_INFINITY, helmet_key: prefs.helmet_key },
            no_tracker: prefs.no_tracker,
            foot_only: prefs.foot_only,
            log_off: prefs.log_off,
            typing: Default::default(),
            searching: false,
            keyboard: Default::default(),
            scan: Scan::pinned(prefs.pins.clone()),
            order: Order { near: prefs.near, this_system: prefs.this_system },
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

    #[cfg(not(target_arch = "wasm32"))]
    fn set_demo(&mut self, on: bool) {
        self.host.demo = on;
        self.reconnect();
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
            no_tracker: self.no_tracker,
            foot_only: self.foot_only,
            log_off: self.log_off,
            pins: self.scan.pins.clone(),
            near: self.order.near,
            this_system: self.order.this_system,
            alarm: self.alarm,
            helmet_key: self.deck.helmet_key,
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
        self.no_tracker = p.no_tracker;
        self.foot_only = p.foot_only;
        self.log_off = p.log_off;
        self.scan.pins = p.pins.clone();
        self.order = Order { near: p.near, this_system: p.this_system };
        self.alarm = p.alarm;
        self.deck.helmet_key = p.helmet_key;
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
        ctx.all_styles_mut(|s| {
            s.text_styles.insert(egui::TextStyle::Body, body.clone());
            // the bar lies over the right edge of what scrolls: it shows only with the pointer on it.
            // That there is more tells the chevron (`scroll_hint`)
            let bar = &mut s.spacing.scroll;
            (bar.dormant_background_opacity, bar.active_background_opacity) = (0.0, 0.0);
            (bar.dormant_handle_opacity, bar.active_handle_opacity) = (0.0, 0.0);
        });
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
        storage.set_string("no_tracker", flag(self.no_tracker));
        storage.set_string("foot_only", flag(self.foot_only));
        storage.set_string("log_off", self.log_off.to_string());
        storage.set_string("pins", self.scan.pins.join(","));
        storage.set_string("near", flag(self.order.near));
        storage.set_string("this_system", flag(self.order.this_system));
        storage.set_string("alarm", self.alarm.to_string());
        storage.set_string("helmet_key", flag(self.deck.helmet_key));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let h = &self.host;
            storage.set_string("addr", h.addr.clone());
            // Stored in plain text in the profile folder, like the game keeps it in its own profile.
            storage.set_string("demo", flag(h.demo));
            storage.set_string("headless", flag(h.headless));
            storage.set_string("met", flag(h.met));
            storage.set_string("invited", flag(!h.invite));
            storage.set_string("updates", flag(h.check_updates));
            storage.set_string("web", flag(h.web_on));
            storage.set_string("web_token", h.web_token.clone());
            storage.set_string("texts_off", h.text_options.off());
            storage.set_string("channel", h.pick.borrow().clone());
            storage.set_string("refused", h.refused.clone());
            storage.set_string("ships", flag(h.ships));
            storage.set_string("fonts", flag(h.fonts));
            storage.set_string("texts", flag(h.texts_on));
            storage.set_string("texts_auto", flag(h.texts_auto));
            storage.set_string("texts_due", h.texts_due.join(","));
            storage.set_string("helmet_keys", keys::to_text(&h.helmet_keys));
            storage.set_string("scan_read", h.scan_read.to_string());
            let real = h.real(Collection::to_text);
            let shelf = h.shelf.iter().map(|(g, s)| (g, s.blueprints.to_text(), &s.passphrase));
            let all: Vec<_> = shelf.chain([(&h.group, real, &h.passphrase)]).collect();
            for (group, blueprints, passphrase) in &all {
                let key = if *group == LIVE { String::new() } else { format!("@{group}") };
                storage.set_string(&format!("blueprints{key}"), blueprints.clone());
                storage.set_string(&format!("passphrase{key}"), passphrase.to_string());
            }
            storage.set_string("groups", all.iter().map(|a| a.0.as_str()).filter(|g| *g != LIVE).collect::<Vec<_>>().join(","));
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        self.clock = input.time.unwrap_or(self.clock);
    }

    /// Runs before every `ui()` and also while the window is minimized (then without `ui()`),
    /// so the iPad can change settings while the server window sits in the taskbar,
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
            if self.host.take_game() && !self.host.demo {
                self.reconnect();
            }
            self.host.take_catalogue();
            self.host.read_on();
            if self.host.check_updates && self.host.checked.elapsed() >= CHECK_EVERY {
                self.host.check_again();
            }
            let linked = !self.host.demo && matches!(self.session.status(), ConnectionStatus::Connected);
            if linked && !std::mem::replace(&mut self.host.linked, linked) {
                // StarMFD may have been running since before a patch
                if self.host.reading.is_none() {
                    self.host.look_for_catalogue(false);
                }
            }
            self.host.linked = linked;
            self.host.ready |= linked;
            // a wrong passphrase is an answer too: the start page names it, the steps are not needed for it
            self.host.met |= !self.host.demo && matches!(self.session.status(), ConnectionStatus::Connected | ConnectionStatus::Unauthenticated);
            *keys::HELMET.lock().unwrap() = self.deck.helmet_key.then(|| self.host.helmet_keys.clone());
            crate::screen::MODE.store(self.host.scan_read, Ordering::Relaxed);
            // what the game's log says the player received
            self.host.track.store(!self.no_tracker, Ordering::Relaxed);
            if !self.no_tracker {
                let finds = self.session.finds.borrow();
                if self.host.blueprints.send_if_modified(|b| b.absorb(&finds)) {
                    self.host.blueprints_came();
                }
            }
            let ship = self.session.frame().and_then(|f| pages::veh(&f).map(|v| v.class_name.clone()));
            self.host.follow(&ship.unwrap_or_default());
            // minimized, no `ui()` asks for the next run: twice per report of the server (one a second)
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        self.watch(self.session.frame().as_ref(), self.clock);
        self.sync(ctx);
        if self.alarm_due(self.session.frame().as_ref(), self.session.stats(), self.clock) {
            sound::alarm();
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn ui(&mut self, ui: &mut Ui, window: &mut eframe::Frame) {
        let (frame, stats) = (self.session.frame(), self.session.stats());
        #[cfg(not(target_arch = "wasm32"))]
        {
            // in a window StarMFD is a program like any other; the settings have text fields, the blueprints a search field
            let on = self.fullscreen && !self.show_settings && !self.typing.get();
            let (touch, pointer) = ui.input(|i| (i.any_touches(), i.pointer.has_pointer()));
            crate::focus::leave(window, on, pointer && !touch);
            if on && touch {
                // or egui sets its arrow again after this picture
                ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            }
        }
        self.show(ui, frame, stats);
    }
}

impl App {
    /// Feeds the crash monitor and its curves, with every frame once. `logic` comes with the last frame again
    /// and again: fed each time, a stream that stalled passed for fresh values that do not change, which is
    /// how a server looks that hangs.
    fn watch(&mut self, frame: Option<&Frame>, now: f64) {
        let seq = frame.and_then(|f| f.header.as_ref()).map(|h| h.sequence);
        if seq.is_some() && seq == self.watched {
            return;
        }
        self.watched = seq;
        let game = frame.and_then(|f| f.game.as_ref());
        let in_game = game.is_some_and(|g| g.state() == GameState::InGame);
        self.monitor.update(game.and_then(|g| g.debug.as_ref()), in_game, now);
    }

    /// Whether this device is to sound the alarm now: once each time the player has no helmet on where there is no air.
    /// Asked in `logic`, so it also sounds while the window is minimized and in server mode.
    fn alarm_due(&mut self, frame: Option<&Frame>, stats: stats::Stats, now: f64) -> bool {
        // `exposed` reads the helmet from there
        stats::set(stats);
        let up = !self.session.died() && !self.session.downed();
        let due = self.siren.update(up && frame.is_some_and(pages::exposed), now);
        self.siren.seen |= due;
        due && self.alarm & sound::HERE != 0
    }

    /// The whole window for one frame of the game. Apart from `ui`, so tests can draw any frame.
    fn show(&mut self, ui: &mut Ui, mut frame: Option<Frame>, mut stats: stats::Stats) {
        let ctx = ui.ctx().clone();
        self.searching = self.typing.replace(false);
        if ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Enter)) {
            self.keyboard.set(false);
        }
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
        stats.log.retain(|e| self.log_off & 1 << e.kind() == 0);
        stats::set(stats);
        #[cfg(not(target_arch = "wasm32"))]
        if self.host.craft_seen.has_changed().unwrap_or(false) {
            model::set(&self.host.craft_seen.borrow_and_update());
        }
        if model::step(frame.as_ref().and_then(pages::gear), frame.as_ref().and_then(pages::vtol), frame.as_ref().is_some_and(pages::travelling), now) {
            ctx.request_repaint();
        }
        let seq = frame.as_ref().and_then(|f| f.header.as_ref()).map(|h| h.sequence);
        if seq != self.seq.0 {
            self.seq = (seq, now);
        }
        let stale = frame.is_some() && now - self.seq.1 > STALE_AFTER;
        let th = self.fader.update(self.skin.dress(Self::theme_for(frame.as_ref())), now);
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

        let open = ctx.animate_bool_with_time(egui::Id::unique("settings_open"), self.show_settings, 0.15);
        if self.show_settings {
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap)).show(ui, |ui| {
                self.skin.pattern(ui.painter(), ui.max_rect(), &th);
                ui.multiply_opacity(open.max(0.05));
                self.settings(ui, &th, frame.as_ref(), now);
            });
            self.warn(&ctx, &th, frame.as_ref().filter(|_| !stale), now);
            return;
        }

        #[cfg(not(target_arch = "wasm32"))]
        if headless {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(th.bg).inner_margin(16))
                .show(ui, |ui| self.server_view(ui, &th, frame.as_ref()));
            self.ask(&ctx, &th, frame.as_ref(), now);
            return;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap))
            .show(ui, |ui| {
                let mut pages = context::pages(frame.as_ref());
                let seated = !matches!(context::context(frame.as_ref()), Context::OnFoot | Context::Eva);
                pages.retain(|p| *p != PageId::Blueprints || !(self.no_tracker || self.foot_only && seated));
                // the start page has it built in (`status_page`)
                if self.show_debug && pages != [PageId::Status] {
                    pages.push(PageId::Debug);
                }
                let area = ui.available_rect_before_wrap();
                self.skin.pattern(ui.painter(), ui.max_rect(), &th);
                let n = if self.one_panel {
                    1
                } else {
                    // the blueprints are a tab in a seat, never an MFD more
                    ((area.width() / PANEL_MIN_W).floor() as usize).clamp(1, 3).min(pages.iter().filter(|p| !seated || **p != PageId::Blueprints).count())
                };
                self.panels.resize_with(n, PanelState::default);
                let sep = th.gap * 4.0;
                let w = (area.width() - sep * (n - 1) as f32) / n as f32;
                // a phone in a seat: with one tab more, no name in the row could be read
                let tab_w = (w - 2.0 * self.skin.margin() + th.gap) / pages.len() as f32 - th.gap;
                if seated && tab_w < TAB_MIN {
                    pages.retain(|p| *p != PageId::Blueprints);
                }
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

        #[cfg(not(target_arch = "wasm32"))]
        self.ask(&ctx, &th, frame.as_ref(), now);
        self.warn(&ctx, &th, frame.as_ref().filter(|_| !stale), now);
    }

    /// Asks before StarMFD reads the game's own data, the first time and after every patch, and offers an
    /// update found at the start, and invites to the Discord once (all requested by the user). Alarms go first.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask(&mut self, ctx: &egui::Context, th: &Theme, frame: Option<&Frame>, now: f64) {
        if self.threat.incoming(now) || frame.is_some_and(pages::exposed) {
            return;
        }
        let Some(question) = self.host.question() else { return };
        let window = ctx.content_rect();
        let w = (window.width() - 32.0).min(480.0);
        let (mut said, mut word, mut join) = (None, None, None);
        egui::Area::new(egui::Id::unique("ask")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_CENTER).fixed_pos(window.center()).show(ctx, |ui| {
            egui::Frame::NONE.fill(th.panel).stroke(Stroke::new(2.0, th.primary)).inner_margin(20.0).show(ui, |ui| {
                ui.set_width(w - 40.0);
                match question {
                    Question::Update => said = settings::offer(ui, th, &self.host.updater.state(), window.height()),
                    Question::Read => {
                        let now = self.host.uses();
                        word = self.host.ask.as_mut().and_then(|a| settings::ask(ui, th, a, now, window.height()));
                    }
                    Question::Discord => join = settings::invite(ui, th),
                }
            });
        });
        if let Some(word) = word {
            self.host.allow(word);
        }
        if let Some(join) = join {
            self.host.invite = false;
            if join {
                ctx.open_url(egui::OpenUrl::new_tab(settings::DISCORD));
            }
        }
        match said {
            None => {}
            Some(true) => self.update_step(ctx, now),
            Some(false) => self.host.offer = false,
        }
    }

    /// The next step of an update: install it, or restart into it.
    #[cfg(not(target_arch = "wasm32"))]
    fn update_step(&mut self, ctx: &egui::Context, now: f64) {
        match self.host.updater.state() {
            update::State::Available(..) | update::State::Failed(_) => self.host.updater.install(),
            update::State::Ready => match update::restart() {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.message = Some((e.to_string(), now)),
            },
            _ => {}
        }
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
                    // a test server is easily taken for the real thing
                    let channel = self.session.channel();
                    if !matches!(channel.as_str(), "" | "LIVE" | "HOTFIX") {
                        let g = ui.painter().layout_no_wrap(channel, display(14.0), Theme::over(th.warn));
                        let (r, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 8.0), Sense::hover());
                        ui.painter().add(Shape::convex_polygon(outline(r, th.corner), th.warn, Stroke::NONE));
                        ui.painter().galley(r.center() - g.size() / 2.0, g, th.text);
                    }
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
                    // a browser is silent until the first touch, and the alarm must not find that out: any tap ends this
                    if self.alarm & sound::HERE & sound::PAD != 0 && !sound::ready() {
                        ui.separator();
                        ui.label(egui::RichText::new(th.word(tr("Tap for alarm sound"))).strong().color(th.warn));
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if matches!(self.host.texts.now().status, Some(gametext::Status::Written { patched: true, .. })) {
                        ui.separator();
                        let text = egui::RichText::new(th.word(tr("Game texts out of date"))).strong().color(th.warn);
                        if ui.add(egui::Label::new(text).sense(Sense::click())).clicked() {
                            self.show_settings = true;
                            self.settings.area = Area::Texts;
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some((_, done)) = self.host.progress() {
                        ui.separator();
                        let text = egui::RichText::new(th.word(tr("Game data"))).color(th.text);
                        let label = ui.add(egui::Label::new(text).sense(Sense::click()));
                        let (r, bar) = ui.allocate_exact_size(vec2(90.0, 8.0), Sense::click());
                        crate::controls::progress_bar(ui.painter(), r, done, th);
                        if label.clicked() || bar.clicked() {
                            self.show_settings = true;
                            self.settings.area = Area::Game;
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
                        if bar_button(ui, self.skin, th, "⚙", FontId::proportional(18.0), self.show_settings).clicked() {
                            self.show_settings = !self.show_settings;
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                self.settings.wipe = 0;
                                // how the texts stand is looked up each time
                                if self.show_settings && !cfg!(test) {
                                    self.host.text_job(Job::Look);
                                }
                            }
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        self.desktop_buttons(ui, th, now);
                        self.bar_buttons = ui.min_rect().width();
                    });
                });
            });
    }

    /// Fullscreen and self-update; the web client has neither.
    #[cfg(not(target_arch = "wasm32"))]
    fn desktop_buttons(&mut self, ui: &mut Ui, th: &Theme, now: f64) {
        let fs = &th.word(tr(if self.fullscreen { "Window" } else { "Fullscreen" }));
        if !self.host.headless && bar_button(ui, self.skin, th, fs, display(self.skin.type_size() - 1.0), false).clicked() {
            self.fullscreen = !self.fullscreen;
        }
        // debug builds started with `SCAN_OUT`: keeps the game's picture and all the game tells, for tuning the reader
        // not in the demo: no reader looks at a game there
        if crate::screen::samples() && !self.host.demo {
            let kept = crate::screen::SAMPLES.load(Ordering::Relaxed);
            if bar_button(ui, self.skin, th, &format!("{} {kept}", th.word("Sample")), display(self.skin.type_size() - 1.0), false).clicked() {
                let (frame, stats) = (self.session.frame(), self.session.stats());
                let ship = frame.as_ref().and_then(|f| pages::veh(f).map(|v| format!("{} | {} | {}", v.name, v.class_name, v.manufacturer)));
                let about = format!(
                    "StarMFD {}\nship (name | class | maker): {}\nsituation: {:?}, pages {:?}\nsignature told: {:?}, last scans {:?}\n\nthe whole frame of the telemetry:\n{frame:#?}",
                    env!("CARGO_PKG_VERSION"),
                    ship.unwrap_or_default(),
                    crate::context::context(frame.as_ref()),
                    crate::context::pages(frame.as_ref()),
                    stats.signature,
                    stats.scans,
                );
                *crate::screen::SAMPLE.lock().unwrap() = Some(about);
            }
        }
        let label = match self.host.updater.state() {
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
                self.update_step(ui.ctx(), now);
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
                Turn { at: now + (i as f32 * REBOOT_STAGGER) as f64, rect, leaf: old.shapes.into(), under: None }
            } else if nr(page) < nr(old.page) {
                Turn { at: now, rect: area, leaf: new.shapes[new.body..].to_vec().into(), under: Some(old.shapes.split_off(old.body)) }
            } else {
                Turn { at: now, rect: area, leaf: old.shapes.split_off(old.body).into(), under: None }
            });
        }
        state.shown = Some(new);
    }

    /// The leaf over panel `i` while its page turns. The new page below already takes presses.
    fn turn_page(&mut self, ui: &Ui, i: usize, th: &Theme, now: f64) {
        let time = self.skin.turn_time();
        let Some(t) = &mut self.panels[i].turn else { return };
        let k = ((now - t.at) / time) as f32;
        if k >= 1.0 {
            self.panels[i].turn = None;
            return;
        }
        let mut k = k.max(0.0);
        if let Some(old) = &t.under {
            skin::leaf::lay(ui.painter(), t.rect, old, th.bg);
            k = 1.0 - k;
        }
        skin::leaf::turn(ui.painter(), t.rect, &mut t.leaf, k, th.bg, th.text);
        ui.ctx().request_repaint();
    }

    /// One MFD: tabs and page. Returns the page, its area and where its shapes begin (`painted`).
    #[allow(clippy::too_many_arguments)]
    fn panel(&mut self, ui: &mut Ui, i: usize, pages: &[PageId], th: &Theme, frame: Option<&Frame>, stale: bool, now: f64) -> (PageId, Rect, usize) {
        let key = (self.switch.0, self.switch.1);
        let chosen = self.panels[i].chosen.get(&key).copied().filter(|p| pages.contains(p));
        // screenshots: the third panel shows the debug page, or each one the page named for it (`demo::shot`)
        let named = crate::demo::shot("PAGES").and_then(|s| pages.iter().copied().find(|p| Some(p.label()) == s.split('+').nth(i)));
        let front = if i == 2 && crate::demo::shot("DEBUG").is_some() { PageId::Debug } else { named.unwrap_or(pages[i.min(pages.len() - 1)]) };
        let mut page = chosen.unwrap_or(front);

        // tab row
        let tab_h = 40.0;
        let full = ui.max_rect();
        // the start page alone needs no tab
        let above = if pages.len() > 1 { tab_h + th.gap } else { 0.0 };
        let body = Rect::from_min_max(pos2(full.left(), full.top() + above), full.max);
        // a quick sideways flick over the page turns to its neighbour
        if let Some(step) = flick(ui, body, now) {
            let at = pages.iter().position(|p| *p == page).unwrap_or(0) as isize;
            page = pages[(at + step).clamp(0, pages.len() as isize - 1) as usize];
            self.panels[i].chosen.insert(key, page);
            self.deck.flick_at = now;
        }
        let tabs = Rect::from_min_size(full.min, vec2(full.width(), tab_h));
        let tab_w = (full.width() - th.gap * (pages.len() - 1) as f32) / pages.len() as f32;
        let ctx = ui.ctx().clone();
        let mut row = Vec::with_capacity(pages.len());
        for (k, p) in pages.iter().enumerate().filter(|_| pages.len() > 1) {
            let r = Rect::from_min_size(pos2(tabs.left() + k as f32 * (tab_w + th.gap), tabs.top()), vec2(tab_w, tab_h));
            let tab_id = ui.scope_id().with(("tab", k));
            let resp = ui.interact(r, tab_id, Sense::click());
            // six tabs on a phone: the long name would be too small to read
            let name = if *p == PageId::Debug && tab_w < 70.0 { "Server" } else { p.title(frame) };
            row.push(Tab { rect: r, text: tr(name).to_string(), on: ctx.animate_bool_with_time(tab_id.with("on"), *p == page, 0.25) });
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
        if !row.is_empty() {
            self.skin.tabs(ui.painter(), &row, x, th);
        }
        let below_tabs = painted(ui);

        // the pause menu is open: the game takes no actions, so the page steps back like a stale one
        let paused = frame.and_then(|f| f.game.as_ref()).is_some_and(|g| g.menu_open);
        let dim = stale || paused || frame.is_none();
        let mut start_demo = false;
        let (mut change, mut to) = (None, None);
        let lookup = [PageId::Blueprints, PageId::Mission].iter().position(|p| *p == page);
        let mut nav = lookup.map(|k| std::mem::take(&mut self.panels[i].browse[k])).unwrap_or_default();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            if page == PageId::Status {
                start_demo = self.status_page(ui, th, self.session.status(), frame, dim, now);
            } else if page == PageId::Scanning {
                self.scanner(ui, th, frame, dim, now, body);
                if dim {
                    self.skin.veil(ui.painter(), body, th);
                }
            } else {
                let out = egui::ScrollArea::vertical().id_salt(("scroll", i, lookup, nav.key())).show(ui, |ui| {
                    if lookup.is_none() {
                        to = self.page(ui, page, th, frame, dim, now, body.height());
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
                scroll_hint(ui.painter(), body, th, &out);
            }
        });
        if let Some(k) = lookup {
            self.panels[i].browse[k] = nav;
        }
        if let Some(to) = to.filter(|p| pages.contains(p)) {
            self.panels[i].chosen.insert(key, to);
        }
        match change {
            Some(Change::Own(blueprint, on)) => self.mark_blueprint(blueprint, on),
            Some(Change::Plan(blueprint, count)) => self.plan_blueprint(blueprint, count),
            Some(Change::Near(on)) => self.order.near = on,
            Some(Change::ThisSystem(on)) => self.order.this_system = on,
            None => {}
        }
        #[cfg(not(target_arch = "wasm32"))]
        if start_demo {
            self.set_demo(true);
        }
        (page, body, below_tabs)
    }

    /// The page's tiles: `Deck` takes the input and says what each one shows, the skin arranges and paints.
    /// Returns the page a tile led to.
    #[allow(clippy::too_many_arguments)]
    fn page(&self, ui: &mut Ui, id: PageId, th: &Theme, frame: Option<&Frame>, dim: bool, now: f64, avail_h: f32) -> Option<PageId> {
        let empty = Frame::default();
        let f = frame.unwrap_or(&empty);
        let tiles = self.deck.tiles(&self.session, id, f, self.skin.power_panel());
        if tiles.is_empty() {
            if id == PageId::Debug {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr("No server info from the game")).size(20.0).color(th.ink));
                ui.label(egui::RichText::new(tr("Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:")).color(th.text));
                ui.label(egui::RichText::new("server.game.telemetry.debug.displayinfo = 1").monospace().color(th.accent));
            } else if self.actions_off(frame) {
                ui.add_space(12.0);
                ui.label(egui::RichText::new(tr(ACTIONS_HINT)).color(th.text));
                ui.label(egui::RichText::new(ACTIONS_CFG).monospace().color(th.accent));
            } else {
                ui.label(egui::RichText::new(tr("No data")).color(th.text));
            }
            return None;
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
        let mut to = None;
        for (t, r) in &plan.tiles {
            let r = r.translate(at);
            let unit = plan.unit.unwrap_or(r.height());
            let view = self.deck.view(&self.session, ui, t, r, unit, self.skin.power_zones(t, r, unit), f, now);
            self.skin.tile(ui.painter(), &view, &data, th);
            // requested by the user on 2027-01-01
            if matches!(t.kind, pages::Kind::Widget(pages::Widget::Mission)) && ctx.read_response(view.id).is_some_and(|r| r.clicked()) && !self.deck.flicked(now) {
                to = Some(PageId::Mission);
            }
        }
        to
    }

    /// Server mode: instead of the MFDs only what it takes to connect the iPad, and the game setup while offline.
    #[cfg(not(target_arch = "wasm32"))]
    fn server_view(&mut self, ui: &mut Ui, th: &Theme, frame: Option<&Frame>) {
        let mut start_demo = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(th.word(tr("Server mode"))).font(display(22.0)).color(th.ink));
                ui.label(tr("The MFDs are shown on the tablet."));
                ui.add_space(12.0);
                self.web_server(ui, th);
                ui.add_space(8.0);
                if bar_button(ui, self.skin, th, &th.word(tr("Show MFDs here")), display(12.0), false).clicked() {
                    self.host.headless = false;
                }
                if !self.session.is_demo() && !matches!(self.session.status(), ConnectionStatus::Connected) {
                    start_demo = self.server_standby(ui, th, frame);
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

/// Hint that a page scrolls: the cut-off edge fades into the background under a chevron. It comes and goes
/// softly (the user's wish on 2027-01-01).
fn scroll_hint<T>(p: &egui::Painter, r: Rect, th: &Theme, out: &egui::scroll_area::ScrollAreaOutput<T>) {
    let above = out.state.clamped_offset().y;
    let below = out.content_size.y - out.inner_rect.height() - above;
    for (on, edge, dir) in [(above > 1.0, r.top(), 1.0), (below > 1.0, r.bottom(), -1.0)] {
        let t = p.ctx().animate_bool_with_time(out.id.with(("hint", dir > 0.0)), on, 0.2);
        if t == 0.0 {
            continue;
        }
        let mut mesh = egui::Mesh::default();
        for (y, col) in [(edge, th.bg.gamma_multiply(t)), (edge + dir * FADE, Color32::TRANSPARENT)] {
            mesh.colored_vertex(pos2(r.left(), y), col);
            mesh.colored_vertex(pos2(r.right(), y), col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        // points to where the rest is
        let c = pos2(r.center().x, edge + dir * 10.0);
        let arrow = vec![c + vec2(-10.0, dir * 4.0), c - vec2(0.0, dir * 4.0), c + vec2(10.0, dir * 4.0)];
        p.add(Shape::line(arrow, Stroke::new(2.0, th.accent.gamma_multiply(t))));
    }
}

/// Status-bar button in the skin's style; `strong` makes it stand out.
fn bar_button(ui: &mut Ui, skin: &dyn Skin, th: &Theme, text: &str, font: FontId, strong: bool) -> egui::Response {
    skin_button(ui, skin, th, text, font, strong, 34.0)
}

/// Same, `h` high.
fn skin_button(ui: &mut Ui, skin: &dyn Skin, th: &Theme, text: &str, font: FontId, strong: bool, h: f32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), font, if strong { skin.strong_ink(th) } else { th.text });
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 24.0).max(44.0), h), Sense::click());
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
        let theirs = Prefs { theme: "glass".into(), german: true, one_panel: true, debug: true, smooth: true, favs: vec!["emote_sit".into()], no_tracker: true, pins: vec!["Copper".into()], near: true, this_system: true, alarm: sound::BOTH, helmet_key: true, foot_only: true, log_off: 0b110 };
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

    /// Its text is the SDK's: a new version may word it differently.
    #[test]
    fn the_passphrase_hint_is_translated() {
        assert!(i18n::knows(PASSPHRASE_HINT));
    }

    #[test]
    fn a_read_that_fails_leaves_the_question_open() {
        let ask = || Ask::new("6 LIVE 200".into(), "C:/Games/LIVE".into(), true, true);
        let read = |made, reading: bool, have| settle(made, reading.then(ask), have);
        let (new, old) = (|| Made::Catalogue("new".into()), Some("old"));
        // read, with and without data from before
        for have in [None, old] {
            assert_eq!(read(new(), true, have), (None, Some(Ok("new".into()))));
            let failed = Some(Ask { failed: Some("broken".into()), ..ask() });
            let shown = have.is_none().then(|| Err("broken".into()));
            assert_eq!(read(Made::Failed("broken".into()), true, have), (failed, shown), "{have:?} must not count as up to date");
        }
        assert_eq!(read(new(), false, Some("new")), (None, None), "the same again changes nothing");
        // it asks: with the data from before the patch, if there are any
        assert_eq!(read(Made::Ask(ask(), Some("old".into())), false, None), (Some(ask()), Some(Ok("old".into()))));
        assert_eq!(read(Made::Ask(ask(), None), false, None), (Some(ask()), Some(Err(Catalogue::UNREAD.into()))));
        assert_eq!(read(Made::Ask(ask(), None), false, old), (Some(ask()), None));
        // no game at all: nothing to ask for
        assert_eq!(read(Made::Failed("no game".into()), false, None), (None, Some(Err("no game".into()))));
    }

    #[derive(Default)]
    struct Profile(std::collections::HashMap<String, String>);

    impl eframe::Storage for Profile {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// Every channel's blueprints and passphrase come back from the profile, whichever was in use, also
    /// from a profile that knew no channels.
    #[test]
    fn the_profile_keeps_what_belongs_to_each_channel() {
        use eframe::{App as _, Storage as _};
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        let opts = || Options { app_name: "test".into(), demo: true, fullscreen: false, headless: false };
        let load = |p: &Profile| Host::new(&|k| p.get_string(k), &opts(), Prefs::default(), &egui::Context::default()).0;
        let names = |h: &mut Host| h.real(|b| b.owned.iter().map(|o| o.name.clone()).collect::<Vec<_>>());

        let mut old = Profile::default();
        old.set_string("blueprints", "2026-12-25T00:00:00\nOne\t2026-12-20".into());
        old.set_string("passphrase", "of live".into());
        rig.app.host = load(&old);
        assert_eq!((names(&mut rig.app.host), rig.app.host.passphrase.as_str()), (vec!["One".to_string()], "of live"));
        // who updates is invited to the Discord at once, but not again after the answer; who is new sets up first
        assert!(std::mem::take(&mut rig.app.host.invite) && rig.app.host.ready);
        let new = load(&Profile::default());
        assert!(new.invite && !new.ready);

        rig.app.host.swap_group("PTU".into());
        assert_eq!((names(&mut rig.app.host), rig.app.host.passphrase.as_str()), (vec![], "of live"), "a first guess");
        rig.app.host.passphrase = "of ptu".into();
        rig.app.host.change_real(|b| b.mark("Two", true));
        // stored while PTU is in use, and while LIVE is
        for _ in 0..2 {
            let mut p = Profile::default();
            rig.app.save(&mut p);
            assert_eq!(p.get_string("blueprints").unwrap().lines().last(), Some("One\t2026-12-20"), "the plain keys stay LIVE's");
            let mut h = load(&p);
            assert!(!h.invite);
            assert_eq!((names(&mut h), h.group.as_str(), h.passphrase.as_str()), (vec!["One".to_string()], "LIVE", "of live"));
            h.swap_group("PTU".into());
            assert_eq!((names(&mut h), h.passphrase.as_str()), (vec!["Two".to_string()], "of ptu"));
            rig.app.host.swap_group("LIVE".into());
        }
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

    /// A stream that stalls leaves its last frame behind. Its values are old, not those of a server that hangs:
    /// fed to the monitor again with every run of `logic`, they passed for fresh ones that do not change.
    #[test]
    fn a_stream_that_stalls_is_no_server_crash() {
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        let mut frame = rig.sim.frame();
        let health = |app: &App, at: f64| app.monitor.health(at).map(|h| h.level);
        // `logic` comes with the last frame twice a second
        for half in 0..80 {
            rig.app.watch(Some(&frame), half as f64 * 0.5);
        }
        assert!(health(&rig.app, 0.5).is_some(), "the demo tells its server's values");
        assert_eq!(health(&rig.app, 40.0), None, "old values are nothing to judge");
        // the stream runs on and the server's values stand still: that one hangs
        for half in 80..130 {
            frame.header.as_mut().unwrap().sequence += 1;
            rig.app.watch(Some(&frame), half as f64 * 0.5);
        }
        assert_eq!(health(&rig.app, 65.0), Some(Level::Critical));
    }

    #[test]
    fn the_game_is_read_only_with_the_players_word_and_while_it_is_closed() {
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        let h = &mut rig.app.host;
        // the demo has a made-up ship, and never looks at the game for another: a debug build may name one of
        // this PC's models, and without a model of it the skin draws its plain ship
        h.follow("");
        assert_eq!(*h.craft.borrow(), Craft::sample());
        h.follow("TEST_No_Such_Ship");
        assert_eq!(*h.craft.borrow(), Craft { class: "TEST_No_Such_Ship".into(), ..Default::default() });
        assert!(h.export.is_none() && h.reading.is_none());

        // a game that is none, in a channel of its own
        let dir = std::env::temp_dir().join(format!("starmfd-follow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Data.p4k"), b"nothing in here").unwrap();
        h.game = tokio::sync::watch::Sender::new(Game { dir: Some(dir.clone()), installed: Vec::new() }).subscribe();
        h.demo = false;
        let look = |h: &mut Host| {
            h.glance = None;
            h.read_on();
        };
        let stamp = crate::gamedata::stamp(&dir).unwrap();
        let ask = || Ask::new(stamp.clone(), dir.clone(), false, false);
        h.catalogue = Err(Catalogue::UNREAD.into());
        h.fonts = false;

        // not asked yet, and after a no
        h.ships = true;
        h.ask = Some(ask());
        look(h);
        h.allow(Word::No);
        look(h);
        assert!(h.making.is_none() && h.export.is_none() && !h.waits && h.question().is_none());

        // yes, but the game runs: it waits
        h.playing = || true;
        h.allow(Word::Yes(Uses { ships: false, fonts: false, texts: true }));
        look(h);
        assert!(h.waits && h.making.is_none() && h.reading.is_some() && !h.ships);
        assert_eq!(h.catalogue.as_ref().err().map(String::as_str), Some(Catalogue::WAITS));

        // the catalogue is that of this very game: the models may be made too, once they are wanted
        h.reading = None;
        h.catalogue = Ok(Catalogue::read(format!("V\t{stamp}")));
        look(h);
        assert!(h.export.is_none() && !h.waits, "nobody wants them");
        h.want_ships(true);
        look(h);
        assert!(h.export.is_none() && h.waits);
        h.playing = || false;
        look(h);
        assert!(h.export.is_some() && !h.waits);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while h.export.is_some() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
            look(h);
        }
        // it does not try the same again and again
        look(h);
        assert!(h.export.is_none() && h.export_error.is_some());

        // the typefaces are wanted later: one more read, also only while the game is closed, and only one
        h.want_ships(false);
        h.want_fonts(true);
        h.playing = || true;
        look(h);
        assert!(h.waits && h.reading.is_some() && h.making.is_none());
        h.playing = || false;
        look(h);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while h.making.is_some() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
            h.take_catalogue();
        }
        assert!(h.ask.take().is_some_and(|a| a.failed.is_some()) && h.catalogue.is_ok(), "the one there stays in use");
        look(h);
        assert!(h.reading.is_none() && h.making.is_none());
        h.fonts = false;

        // from before a patch: not without a new yes
        h.want_ships(true);
        h.catalogue = Ok(Catalogue::read("V\t7 LIVE 100".into()));
        look(h);
        assert!(h.export.is_none() && h.export_error.is_none());

        // without a model the skin draws its plain ship; a name that is none does no harm
        for name in ["TEST_No_Such_Ship", "../../evil"] {
            h.follow(name);
            assert_eq!(*h.craft.borrow(), Craft { class: name.into(), ..Default::default() });
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// New blueprints get into the game's texts by themselves, once the game is closed and only where ours are.
    #[test]
    fn new_blueprints_renew_the_texts_in_the_game() {
        let mut rig = looks::Rig::new(vec2(400.0, 600.0));
        let h = &mut rig.app.host;
        let root = std::env::temp_dir().join(format!("starmfd-renew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("LIVE");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Data.p4k"), crate::gamedata::tests::archive(&[(crate::gamedata::TEXTS, b"ui_hello=Hello\r\n")])).unwrap();
        h.game = tokio::sync::watch::Sender::new(Game { dir: Some(dir.clone()), installed: Vec::new() }).subscribe();
        h.texts = Texts::new(Some(root.join("keep")));
        h.catalogue = Ok(Catalogue::read(format!("V\t{}", crate::gamedata::stamp(&dir).unwrap())));
        (h.demo, h.kept, h.ships, h.fonts) = (false, None, false, false);
        h.main_profile = true;
        h.blueprints.send_replace(Collection::default());
        let done = |h: &Host| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while h.texts.now().busy && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            h.texts.now().status
        };
        let look = |h: &mut Host| {
            h.glance = None;
            h.read_on();
            done(h)
        };
        let fresh = |h: &Host| Some(gametext::Status::Written { made_with: gametext::fingerprint(catalogue(), h.text_options, &h.real_marks()), patched: false });
        let mut names = catalogue().blueprints.iter().filter(|b| !b.starter).map(|b| b.name);
        let mut receive = |h: &mut Host| {
            h.change_real(|b| b.mark(names.next().unwrap(), true));
            h.blueprints_came();
        };

        // never pressed: nothing gets into the game
        h.text_job(Job::Look);
        done(h);
        receive(h);
        assert_eq!(look(h), Some(gametext::Status::Untouched));
        assert!(h.texts_due == ["HOTFIX"] && !dir.join("data").exists(), "{:?}", h.texts_due);

        h.text_job(Job::Write(h.text_options));
        assert_eq!(done(h), fresh(h));
        // it waits for the end of the game
        h.playing = || true;
        receive(h);
        assert_ne!(look(h), fresh(h));
        h.playing = || false;
        // another profile has switches of its own: it leaves the texts to the main one
        h.main_profile = false;
        assert_ne!(look(h), fresh(h));
        h.main_profile = true;
        // another channel was played first: its look does not settle it for this one
        let ptu = root.join("PTU");
        std::fs::create_dir_all(&ptu).unwrap();
        std::fs::copy(dir.join("Data.p4k"), ptu.join("Data.p4k")).unwrap();
        let play = |h: &mut Host, dir: &std::path::Path| {
            h.game = tokio::sync::watch::Sender::new(Game { dir: Some(dir.into()), installed: Vec::new() }).subscribe();
            h.catalogue = Ok(Catalogue::read(format!("V\t{}", crate::gamedata::stamp(dir).unwrap())));
            h.text_job(Job::Look);
            done(h);
        };
        play(h, &ptu);
        h.texts_due.push("PTU".into());
        assert_eq!(look(h), Some(gametext::Status::Untouched));
        assert!(h.texts_due.contains(&"LIVE".into()) && !h.texts_due.contains(&"PTU".into()), "{:?}", h.texts_due);
        play(h, &dir);
        assert_eq!(look(h), fresh(h));
        assert_eq!(h.texts_due, ["HOTFIX"]);

        // marked by hand, or switched off: that stays the button's
        h.change_real(|b| b.mark("Made up", true));
        h.text_options = gametext::Options::from_text("b");
        assert_ne!(look(h), fresh(h));
        h.texts_auto = false;
        receive(h);
        assert_ne!(look(h), fresh(h));
        h.texts_auto = true;

        // another program's file, written since the last look, stays
        let file = dir.join("data/Localization/english/global.ini");
        std::fs::write(&file, "theirs").unwrap();
        assert_eq!(look(h), Some(gametext::Status::Untouched));
        assert_eq!(std::fs::read(&file).unwrap(), b"theirs");
        std::fs::remove_dir_all(root).unwrap();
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
