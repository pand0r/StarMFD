//! The web client's side of the link: MFD data from the desktop app over a WebSocket, actions
//! back. Same interface as `telemetry::Session`, so the UI code does not care which it has.

use std::cell::RefCell;

use eframe::egui;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use prost::Message;
use web_time::{Duration, Instant};

use crate::blueprints::{catalogue, set_catalogue, Catalogue, Collection};
use crate::context::Frame;
use crate::i18n::tr;
use crate::proto::v1::TriggerableAction;
use crate::wire::{self, Command, Prefs, Update};

/// The SDK's text; the desktop app shows the same.
pub const PASSPHRASE_HINT: &str =
    "Wrong or missing passphrase. Copy it from Options > Comms, FOIP, VR & Head Tracking in the game.";

/// The desktop app's connection to the game, as the SDK names it.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionStatus {
    Disconnected { last_error: Option<String> },
    Connecting,
    Connected,
    Stale,
    Unauthenticated,
}

const RETRY_AFTER: Duration = Duration::from_secs(1);
/// The desktop app sends at least every 250 ms; silence means the socket died unnoticed
/// (an iPad waking from standby keeps a dead socket open). Counts from the dial too, so one that never opens is retried.
const SILENT_AFTER: Duration = Duration::from_secs(3);
/// ... but the first update after the socket opened brings the catalogue and the ship's model, up to two megabytes.
/// A weak Wi-Fi needs longer for it, and nothing tells that it is on its way: the socket was given up and dialled
/// anew, without an end (up to 0.5.2; the desktop app gives it the same time, `web::PER_BYTE`). The model of
/// another ship takes as long, so the update before it says that it comes (`Update::craft_ahead`).
const FIRST_AFTER: Duration = Duration::from_secs(30);

struct State {
    ws: Option<(WsSender, WsReceiver)>,
    /// The socket is open; until then silence means that it never will be.
    open: bool,
    last_msg: Instant,
    /// When the socket went down, for the retry.
    down_since: Option<Instant>,
    update: Option<Update>,
    /// Outcomes of this client's actions not yet shown, oldest first.
    results: Vec<String>,
    /// The ship's model as it came.
    craft: Option<crate::model::Craft>,
}

pub struct Session {
    ctx: egui::Context,
    state: RefCell<State>,
}

/// The socket next to the page, so the token in the path comes along:
/// http://pc:8942/<token>/ → ws://pc:8942/<token>/ws
fn ws_url() -> String {
    let href = eframe::web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
    let page = href.split(['?', '#']).next().unwrap_or_default();
    let dir = &page[..page.rfind('/').map_or(page.len(), |i| i + 1)];
    format!("{}ws", dir.replacen("http", "ws", 1))
}

/// Loads the page again after the desktop app was updated: it serves the matching client. Only once
/// per version, so a desktop app that embeds an old client causes no endless reloading.
fn reload_for(version: &str) {
    const KEY: &str = "reloaded_for";
    let Some(window) = eframe::web_sys::window() else { return };
    let Ok(Some(storage)) = window.session_storage() else { return };
    if storage.get_item(KEY).ok().flatten().as_deref() != Some(version) && storage.set_item(KEY, version).is_ok() {
        let _ = window.location().reload();
    }
}

/// Loads the page anew on the player's wish. Under another address, so that no copy the browser kept
/// takes its place; `ws_url` cuts that part off again.
pub fn reload() {
    let Some(window) = eframe::web_sys::window() else { return };
    if let Ok(Some(storage)) = window.session_storage() {
        let _ = storage.remove_item("reloaded_for");
    }
    let location = window.location();
    let href = location.href().unwrap_or_default();
    let page = href.split(['?', '#']).next().unwrap_or_default();
    let at = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let _ = location.replace(&format!("{page}?r={at}"));
}

impl Session {
    pub fn connect(ctx: &egui::Context) -> Self {
        let s = Self {
            ctx: ctx.clone(),
            state: RefCell::new(State {
                ws: None,
                open: false,
                last_msg: Instant::now(),
                down_since: None,
                update: None,
                craft: None,
                results: Vec::new(),
            }),
        };
        s.dial();
        s
    }

    fn dial(&self) {
        let ctx = self.ctx.clone();
        let mut st = self.state.borrow_mut();
        (st.open, st.last_msg) = (false, Instant::now());
        st.ws = ewebsock::connect_with_wakeup(ws_url(), ewebsock::Options::default(), move || ctx.request_repaint()).ok();
        st.down_since = st.ws.is_none().then(Instant::now);
    }

    /// Takes in what arrived since the last call and redials a lost connection. Call it from
    /// `App::logic`: that also runs while the page is hidden, where messages would pile up otherwise.
    pub fn poll(&self) {
        let redial = {
            let mut st = self.state.borrow_mut();
            while let Some(event) = st.ws.as_ref().and_then(|(_, rx)| rx.try_recv()) {
                match event {
                    WsEvent::Opened => (st.open, st.last_msg) = (true, Instant::now()),
                    WsEvent::Message(WsMessage::Binary(bytes)) => {
                        if let Ok(mut u) = Update::decode(bytes.as_slice()) {
                            st.last_msg = Instant::now();
                            if u.version != wire::VERSION {
                                reload_for(&u.version);
                                // this page may not know a theme or a field of them, and would send them back without
                                u.prefs = None;
                            }
                            st.results.extend(u.result.clone());
                            if u.ring {
                                crate::sound::alarm();
                            }
                            // the same one comes again with every new connection
                            if let Some(text) = u.catalogue.take().filter(|t| t != catalogue().text) {
                                set_catalogue(Catalogue::read(text));
                            }
                            // the same one comes again with every new connection
                            if let Some(craft) = u.craft.take().filter(|c| st.craft.as_ref() != Some(c)) {
                                crate::model::set(&craft);
                                st.craft = Some(craft);
                            }
                            u.keep_actions(st.update.take());
                            st.update = Some(u);
                        }
                    }
                    WsEvent::Message(_) => {}
                    WsEvent::Error(_) | WsEvent::Closed => st.ws = None,
                }
            }
            let patience = if st.open && st.update.as_ref().is_none_or(|u| u.craft_ahead) { FIRST_AFTER } else { SILENT_AFTER };
            if st.ws.is_some() && st.last_msg.elapsed() > patience {
                st.ws = None;
            }
            if st.ws.is_none() {
                // show "not reachable" instead of frozen values
                st.update = None;
                st.down_since.get_or_insert_with(Instant::now);
            }
            st.down_since.is_some_and(|t| t.elapsed() > RETRY_AFTER)
        };
        if redial {
            self.dial();
        }
    }

    fn send(&self, cmd: Command) -> bool {
        match self.state.borrow_mut().ws.as_mut() {
            Some((tx, _)) => {
                tx.send(WsMessage::Text(cmd.to_text()));
                true
            }
            None => false,
        }
    }

    /// The newest frame `poll` took in.
    pub fn frame(&self) -> Option<Frame> {
        self.state.borrow().update.as_ref().and_then(|u| u.frame.clone())
    }

    pub fn status(&self) -> ConnectionStatus {
        let st = self.state.borrow();
        match &st.update {
            Some(u) => match u.status {
                wire::CONNECTING => ConnectionStatus::Connecting,
                wire::CONNECTED => ConnectionStatus::Connected,
                wire::STALE => ConnectionStatus::Stale,
                wire::UNAUTHENTICATED => ConnectionStatus::Unauthenticated,
                _ => ConnectionStatus::Disconnected { last_error: (!u.error.is_empty()).then(|| u.error.clone()) },
            },
            None if st.ws.is_some() => ConnectionStatus::Connecting,
            None => ConnectionStatus::Disconnected { last_error: Some(tr("StarMFD on the PC is not reachable").into()) },
        }
    }

    pub fn action(&self, name: &str) -> Option<TriggerableAction> {
        let st = self.state.borrow();
        st.update.as_ref()?.actions.iter().find(|a| a.action_name == name).cloned()
    }

    pub fn downed(&self) -> bool {
        self.state.borrow().update.as_ref().is_some_and(|u| u.downed)
    }

    pub fn stats(&self) -> crate::stats::Stats {
        self.state.borrow().update.as_ref().and_then(|u| u.stats.clone()).unwrap_or_default()
    }

    pub fn died(&self) -> bool {
        self.state.borrow().update.as_ref().is_some_and(|u| u.died)
    }

    /// Sends an action the player pressed; the desktop app passes it to the game at once and
    /// the outcome arrives through `take_results`.
    pub fn trigger(&self, name: &'static str, hold_ms: Option<u32>) {
        let cmd = Command { action: Some(name.into()), hold_ms, ..Default::default() };
        if !self.send(cmd) {
            self.state.borrow_mut().results.push(format!("{name}: {}", tr("not connected")));
        }
    }

    /// Every outcome that arrived since the last call, oldest first.
    pub fn take_results(&self) -> Vec<String> {
        std::mem::take(&mut self.state.borrow_mut().results)
    }

    pub fn is_demo(&self) -> bool {
        self.state.borrow().update.as_ref().is_some_and(|u| u.demo)
    }

    /// The desktop app answers.
    pub fn reachable(&self) -> bool {
        self.state.borrow().update.is_some()
    }

    /// Release channel of the game on the PC; empty in demo mode.
    pub fn channel(&self) -> String {
        self.state.borrow().update.as_ref().map(|u| u.channel.clone()).unwrap_or_default()
    }

    /// The shared settings; `None` while the desktop app is not reachable.
    pub fn prefs(&self) -> Option<Prefs> {
        self.state.borrow().update.as_ref()?.prefs.clone()
    }

    pub fn set_prefs(&self, prefs: Prefs) {
        self.send(Command { prefs: Some(prefs.clone()), ..Default::default() });
        // not back to the old ones until the desktop app's answer
        if let Some(u) = self.state.borrow_mut().update.as_mut() {
            u.prefs = Some(prefs);
        }
    }

    pub fn blueprints(&self) -> Collection {
        self.state.borrow().update.as_ref().and_then(|u| u.blueprints.clone()).unwrap_or_default()
    }

    pub fn mark_blueprint(&self, name: &str, on: bool) {
        self.send(Command { blueprint: Some(name.into()), marked: on, ..Default::default() });
        // shows at once, like the settings
        if let Some(b) = self.state.borrow_mut().update.as_mut().and_then(|u| u.blueprints.as_mut()) {
            b.mark(name, on);
        }
    }

    pub fn plan_blueprint(&self, name: &str, count: u32) {
        self.send(Command { blueprint: Some(name.into()), planned: Some(count), ..Default::default() });
        if let Some(b) = self.state.borrow_mut().update.as_mut().and_then(|u| u.blueprints.as_mut()) {
            b.set_planned(name, count);
        }
    }
}
