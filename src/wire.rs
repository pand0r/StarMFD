//! What the desktop app and the web client (iPad) send each other over the WebSocket.

use crate::blueprints::Collection;
use crate::proto::v1::{TelemetryStreamResponse, TriggerableAction};

/// Both sides are built from the same source, so a different version means an old page in the browser.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Connection status of the desktop app to the game, as `Update::status`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web client treats every unknown code as disconnected
pub const DISCONNECTED: u32 = 0;
pub const CONNECTING: u32 = 1;
pub const CONNECTED: u32 = 2;
pub const STALE: u32 = 3;
pub const UNAUTHENTICATED: u32 = 4;

/// The settings every device shares: ⚙ › Display, the favourite emotes and the like. The desktop app holds them
/// (`Host::prefs`); its address, passphrase and the like are not among them and stay on the PC.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Prefs {
    /// `Skin::id`.
    #[prost(string, tag = "1")]
    pub theme: String,
    #[prost(bool, tag = "2")]
    pub german: bool,
    // 3 was the number of MFDs per window, up to 0.6: never use it for anything else
    #[prost(bool, tag = "4")]
    pub debug: bool,
    #[prost(bool, tag = "5")]
    pub smooth: bool,
    /// Action names in the order they were starred.
    #[prost(string, repeated, tag = "6")]
    pub favs: Vec<String>,
    /// Without the BLUEPRINTS page, and the game's log is not read for new ones. Off by default.
    #[prost(bool, tag = "7")]
    pub no_tracker: bool,
    /// Materials the player looks for, on the SCAN page: names in the catalogue.
    #[prost(string, repeated, tag = "8")]
    pub pins: Vec<String>,
    /// Places of a material: the nearest first, and only those in the player's system.
    #[prost(bool, tag = "9")]
    pub near: bool,
    #[prost(bool, tag = "10")]
    pub this_system: bool,
    /// Which devices sound the alarm: `sound::PC`, `sound::PAD`, `sound::BOTH` or 0.
    #[prost(uint32, tag = "11")]
    pub alarm: u32,
    /// A tap on the helmet tile presses the game's key, a long press sends the action (`keys.rs`). On by default.
    #[prost(bool, tag = "12")]
    pub helmet_key: bool,
    /// The BLUEPRINTS page only on foot; without it, it is a tab in every seat too. Off by default.
    #[prost(bool, tag = "13")]
    pub foot_only: bool,
    /// What the log leaves out: a bit for each of `stats::KINDS`. None by default, so a new kind starts on.
    #[prost(uint32, tag = "14")]
    pub log_off: u32,
}

/// Desktop → web client: everything the MFD shows, sent with every new frame.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Update {
    #[prost(message, optional, tag = "1")]
    pub frame: Option<TelemetryStreamResponse>,
    /// The game's action list (~2 KB). Sent only when `has_actions`: first and after every change.
    #[prost(message, repeated, tag = "2")]
    pub actions: Vec<TriggerableAction>,
    #[prost(uint32, tag = "3")]
    pub status: u32,
    /// Last connection error, for `DISCONNECTED`.
    #[prost(string, tag = "4")]
    pub error: String,
    #[prost(bool, tag = "5")]
    pub died: bool,
    /// 7 and 8 were the demo's situation and maker, up to 0.4: never use these numbers for anything else.
    #[prost(bool, tag = "6")]
    pub demo: bool,
    /// Outcome of an action this client triggered.
    #[prost(string, optional, tag = "9")]
    pub result: Option<String>,
    /// The player is down and not dead yet; counted on the desktop from every frame.
    #[prost(bool, tag = "10")]
    pub downed: bool,
    /// `actions` is the current list (which may be empty); without it the last one stays.
    #[prost(bool, tag = "11")]
    pub has_actions: bool,
    /// What the session added up, counted on the desktop. Its log comes only with `Stats::has_log`.
    #[prost(message, optional, tag = "12")]
    pub stats: Option<crate::stats::Stats>,
    /// `VERSION` of the desktop app; the web client reloads its page when it differs from its own.
    #[prost(string, tag = "13")]
    pub version: String,
    /// Sent first and after every change on any device; without them the last ones stay.
    #[prost(message, optional, tag = "14")]
    pub prefs: Option<Prefs>,
    /// The player's blueprints; like the settings, only first and after a change.
    #[prost(message, optional, tag = "15")]
    pub blueprints: Option<Collection>,
    /// `Catalogue::shared`, first and when another one took its place.
    #[prost(string, optional, tag = "16")]
    pub catalogue: Option<String>,
    /// Release channel of the game ("LIVE"); empty in demo mode.
    #[prost(string, tag = "17")]
    pub channel: String,
    /// The player tries the alarm out: sound it now.
    #[prost(bool, tag = "18")]
    pub ring: bool,
    /// The model of the ship the player sits in: first, and when it is another or news of it.
    #[prost(message, optional, tag = "19")]
    pub craft: Option<crate::model::Craft>,
    /// The next update brings another model, up to two megabytes: that may take a while.
    #[prost(bool, tag = "20")]
    pub craft_ahead: bool,
}

impl Update {
    /// Carries the action list, the settings and the log over from the update before, when this one came without.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // the desktop app only sends
    pub fn keep_actions(&mut self, prev: Option<Update>) {
        let Some(prev) = prev else { return };
        if !self.has_actions {
            self.actions = prev.actions;
        }
        self.prefs = self.prefs.take().or(prev.prefs);
        self.blueprints = self.blueprints.take().or(prev.blueprints);
        if let (Some(s), Some(p)) = (self.stats.as_mut().filter(|s| !s.has_log), prev.stats) {
            s.log = p.log;
        }
    }
}

/// Web client → desktop.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Command {
    #[prost(string, optional, tag = "1")]
    pub action: Option<String>,
    #[prost(uint32, optional, tag = "2")]
    pub hold_ms: Option<u32>,
    /// 3 to 5 switched the demo, up to 0.4: never use these numbers for anything else.
    ///
    /// All of them, after a change on this client.
    #[prost(message, optional, tag = "6")]
    pub prefs: Option<Prefs>,
    /// A blueprint the player marks as owned (`marked`) or takes off.
    #[prost(string, optional, tag = "7")]
    pub blueprint: Option<String>,
    #[prost(bool, tag = "8")]
    pub marked: bool,
    /// ... or puts this many of on the crafting plan.
    #[prost(uint32, optional, tag = "9")]
    pub planned: Option<u32>,
}

impl Command {
    /// As hex text, because the web client must not send binary: `ewebsock` 0.8 then switches its
    /// receiving side to blobs, and every message after that leaks a `FileReader`.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // the desktop app only receives
    pub fn to_text(&self) -> String {
        prost::Message::encode_to_vec(self).iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// The bytes of `Command::to_text`; `None` when it is not hex.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web client only sends
pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    rest.is_empty().then(|| pairs.iter().map(|[a, b]| Some(digit(*a)? << 4 | digit(*b)?)).collect())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_survives_the_way_as_text() {
        use prost::Message;
        let cmd = Command { action: Some("v_lights".into()), hold_ms: Some(10_000), ..Default::default() };
        assert_eq!(Command::decode(from_text(&cmd.to_text()).unwrap().as_slice()).unwrap(), cmd);
        for bad in ["0", "zz", "+1", "0ä", "ä"] {
            assert_eq!(from_text(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_action_list_stays_until_a_new_one_comes() {
        let list = |name: &str| vec![TriggerableAction { action_name: name.into(), ..Default::default() }];
        let first = Update { actions: list("v_lights"), has_actions: true, ..Default::default() };
        let mut next = Update::default();
        next.keep_actions(Some(first.clone()));
        assert_eq!(next.actions, first.actions);
        // a new list replaces it, also an empty one (actions switched off in the game)
        let mut cleared = Update { has_actions: true, ..Default::default() };
        cleared.keep_actions(Some(next));
        assert!(cleared.actions.is_empty());
        // the same for the settings
        let german = Some(Prefs { german: true, ..Default::default() });
        let mut next = Update::default();
        next.keep_actions(Some(Update { prefs: german.clone(), ..Default::default() }));
        assert_eq!(next.prefs, german);
        let mut changed = Update { prefs: Some(Prefs::default()), ..Default::default() };
        changed.keep_actions(Some(next));
        assert_eq!(changed.prefs, Some(Prefs::default()));
        // ... and for the log
        use crate::stats::{Entry, Stats};
        let first = Update { stats: Some(Stats { log: vec![Entry::default()], has_log: true, ..Default::default() }), ..Default::default() };
        let mut next = Update { stats: Some(Stats { in_game_s: 5, ..Default::default() }), ..Default::default() };
        next.keep_actions(Some(first));
        let s = next.stats.unwrap();
        assert_eq!((s.log.len(), s.in_game_s), (1, 5));
    }
}
