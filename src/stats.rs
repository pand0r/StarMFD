//! What a session adds up over time and no single frame says: time in game, earnings, how long
//! the fuel lasts, a log of what happened. Counted on the desktop from every frame (`Tracker`)
//! and sent to the iPad in `wire::Update`; tiles and widgets read the newest through `with`.

use std::cell::RefCell;

use crate::context::Frame;
use crate::i18n::{is_german, tr};
use crate::proto::v1::ContractDetails;

/// One line of the log.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Entry {
    /// `Stats::in_game_s` when it happened.
    #[prost(uint32, tag = "1")]
    pub at_s: u32,
    /// What happened, as an English key for `tr`.
    #[prost(string, tag = "2")]
    pub what: String,
    /// A name from the game that goes with it (place, ship, jurisdiction); may be empty.
    #[prost(string, tag = "3")]
    pub name: String,
    /// The law around the player changed, or a blueprint came: shown over the panels for a moment.
    #[prost(bool, tag = "4")]
    pub notice: bool,
}

impl Entry {
    pub fn text(&self) -> String {
        let name = match (self.what.as_str(), self.name.parse()) {
            ("RECEIVED" | "SPENT", Ok(n)) => format!("{} aUEC", grouped(n, is_german())),
            _ => self.name.clone(),
        };
        format!("{} {name}", tr(&self.what)).trim_end().to_string()
    }

    /// Index into `KINDS`.
    pub fn kind(&self) -> usize {
        match self.what.as_str() {
            "CONTRACT COMPLETE" | "COMPLETED" => 0,
            "RECEIVED" => 1,
            "SPENT" => 2,
            "BLUEPRINT" => 3,
            "DIED" | "DOWNED" | "RESPAWNED" => 4,
            "BOARDED" | "LEFT" => 5,
            "ARRIVED" => 6,
            // the law: armistice, jurisdiction, CrimeStat
            _ => 7,
        }
    }
}

/// What the log can show, each with a switch in the settings. `wire::Prefs::log_off` counts by these
/// places: add new ones at the end.
#[cfg(not(target_arch = "wasm32"))]
pub const KINDS: [&str; 8] =
    ["Contracts completed", "aUEC received", "aUEC spent", "Blueprints received", "Deaths and respawns", "Boarding and leaving", "Places", "Law and CrimeStat"];

/// A whole number with its thousands apart: "12,500", in German "12.500".
fn grouped(n: u64, german: bool) -> String {
    let digits = n.to_string();
    let mut s = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            s.push(if german { '.' } else { ',' });
        }
        s.push(c);
    }
    s
}

/// Where the player's helmet is. The game's log tells it, not the telemetry (`gamelog.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum Helmet {
    /// Neither on the head nor at hand.
    Off = 0,
    On = 1,
    Hand = 2,
    Hip = 3,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Stats {
    /// Details of the tracked contract. The game sends them once per change, the SDK keeps them.
    #[prost(message, optional, tag = "1")]
    pub contract: Option<ContractDetails>,
    /// aUEC gained since the first balance of this session.
    #[prost(int64, tag = "2")]
    pub earned: i64,
    /// Seconds with a character in the game.
    #[prost(uint32, tag = "3")]
    pub in_game_s: u32,
    /// Seconds of those seated in a vehicle.
    #[prost(uint32, tag = "4")]
    pub seated_s: u32,
    #[prost(uint32, tag = "5")]
    pub deaths: u32,
    /// Seconds until the hydrogen runs out at the rate of the last minute.
    #[prost(float, optional, tag = "6")]
    pub h2_left_s: Option<f32>,
    /// The same for quantum fuel; it only burns while travelling.
    #[prost(float, optional, tag = "7")]
    pub qt_left_s: Option<f32>,
    /// Oldest first, at most `LOG_MAX`.
    #[prost(message, repeated, tag = "8")]
    pub log: Vec<Entry>,
    /// Counts every entry ever added.
    #[prost(uint32, tag = "9")]
    pub log_rev: u32,
    /// On the wire: `log` is the current one; without it the last one stays (like the action list).
    #[prost(bool, tag = "10")]
    pub has_log: bool,
    /// The last fuel levels above zero since the player sat down: a ship switched off reports 0.
    #[prost(float, optional, tag = "11")]
    pub h2_held: Option<f32>,
    #[prost(float, optional, tag = "12")]
    pub qt_held: Option<f32>,
    /// Unset while the log has not told.
    #[prost(enumeration = "Helmet", optional, tag = "13")]
    pub helmet: Option<i32>,
    /// The number on the ship's scanner, while StarMFD reads one off the game's picture (`screen.rs`).
    #[prost(uint32, optional, tag = "14")]
    pub signature: Option<u32>,
    /// The last numbers read there, the newest first, at most `tracker::SCANS`.
    #[prost(uint32, repeated, tag = "15")]
    pub scans: Vec<u32>,
    /// StarMFD reads that number itself (⚙ › Game & channel): the SCAN page keeps its keys for typing away.
    #[prost(bool, tag = "16")]
    pub reads: bool,
    /// It sees a number there now, whether it can tell it yet or not.
    #[prost(bool, tag = "17")]
    pub sees: bool,
}

impl Stats {
    /// Puts the kept contract details into a frame that carries only the contract's revision.
    pub fn fill(&self, f: &mut Frame) {
        let contract = f.actor.as_mut().and_then(|a| a.state.as_mut()?.tracked_contract.as_mut());
        if let Some(c) = contract.filter(|c| c.details.is_none()) {
            c.details = self.contract.clone();
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Stats> = RefCell::default();
}

/// The UI sets the newest stats once per frame, before it draws.
pub fn set(s: Stats) {
    CURRENT.with(|c| *c.borrow_mut() = s);
}

pub fn with<R>(read: impl FnOnce(&Stats) -> R) -> R {
    CURRENT.with(|c| read(&c.borrow()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_with_their_thousands_apart() {
        let of = |n, german| grouped(n, german);
        assert_eq!([of(0, false), of(999, false), of(1_000, false), of(1_284_310, false), of(12_500, true)], ["0", "999", "1,000", "1,284,310", "12.500"]);
        let e = Entry { what: "SPENT".into(), name: "12500".into(), ..Default::default() };
        assert_eq!(e.text(), "SPENT 12,500 aUEC");
    }

    #[test]
    fn every_kind_and_line_has_its_german() {
        for what in KINDS.iter().chain(&["CONTRACT COMPLETE", "COMPLETED", "RECEIVED", "SPENT"]) {
            assert!(crate::i18n::knows(what), "{what}");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use tracker::Tracker;

#[cfg(not(target_arch = "wasm32"))]
mod tracker {
    use std::collections::VecDeque;

    use super::{Entry, Stats};
    use crate::context::{context, Context, Frame};
    use crate::pages;
    use crate::proto::v1::{game_event::GameEventType, ActorLocomotionState};

    // more than a page shows: kinds the player switched off must not push out the others
    const LOG_MAX: usize = 100;
    // shortcut: a guess, not tuned in the game; longer if one purchase makes several lines.
    /// The balance must stand still this long before its change is logged: refuelling takes it in steps.
    const SETTLE_S: f64 = 2.0;
    /// So many of the last scans are kept.
    const SCANS: usize = 5;

    // shortcut: window and minimum are guesses, not tuned in the game; widen them if the time left jumps.
    /// A fuel sample every `SAMPLE_S`, kept for `WINDOW_S`; no estimate before `MIN_S` of them.
    const SAMPLE_S: f64 = 5.0;
    const WINDOW_S: f64 = 60.0;
    const MIN_S: f64 = 20.0;

    /// A fuel level over the last minute, to tell how long it lasts at that rate.
    #[derive(Default)]
    struct Burn(VecDeque<(f64, f32)>);

    impl Burn {
        /// What the level loses in quantum travel is no use of the engines: the samples move along with it.
        fn skip(&mut self, lost: f32) {
            self.0.iter_mut().for_each(|(_, level)| *level -= lost);
        }

        fn left(&mut self, level: Option<f32>, t: f64) -> Option<f32> {
            let Some(level) = level else {
                self.0.clear();
                return None;
            };
            // refuelled: start over
            if self.0.back().is_some_and(|(_, last)| level > last + 0.002) {
                self.0.clear();
            }
            if self.0.back().is_none_or(|(at, _)| t - at >= SAMPLE_S) {
                self.0.push_back((t, level));
            }
            while self.0.len() > 1 && t - self.0[1].0 >= WINDOW_S {
                self.0.pop_front();
            }
            let (at, from) = *self.0.front()?;
            let rate = (from - level) as f64 / (t - at);
            // idling for days is no reading
            (t - at >= MIN_S && rate > 0.0).then(|| (level as f64 / rate) as f32).filter(|s| *s < 100.0 * 3600.0)
        }
    }

    #[derive(PartialEq)]
    struct Zone {
        place: String,
        law: String,
        armistice: bool,
        crime: u32,
    }

    /// The balance as the log has it, and the newest with the time it came.
    struct Purse {
        logged: i64,
        now: i64,
        since: f64,
    }

    /// Adds up `Stats` from every frame of one session.
    #[derive(Default)]
    pub struct Tracker {
        stats: Stats,
        last_t: Option<f64>,
        in_game: f64,
        seated: f64,
        // shortcut: one baseline per session; a second character or game mode with its own balance
        // shows the difference as earnings. Reset it on `player_name` if that turns out to happen.
        balance0: Option<i64>,
        purse: Option<Purse>,
        burn: [Burn; 2],
        /// Seconds spent in quantum travel: the clock of the hydrogen rate stands still there.
        jumped: f64,
        /// Hydrogen in the last frame.
        h2_last: Option<f32>,
        vehicle: Option<String>,
        zone: Option<Zone>,
    }

    impl Tracker {
        fn log(&mut self, what: &str, name: &str, notice: bool) {
            let s = &mut self.stats;
            s.log.push(Entry { at_s: s.in_game_s, what: what.into(), name: name.into(), notice });
            if s.log.len() > LOG_MAX {
                s.log.remove(0);
            }
            s.log_rev += 1;
        }

        /// A blueprint the game's log named just now.
        pub fn received(&mut self, blueprint: &str) {
            self.log("BLUEPRINT", blueprint, true);
        }

        /// A contract the game's log says is completed; the title may be unknown.
        pub fn completed(&mut self, title: &str) {
            // the titles are long: one short word before them
            self.log(if title.is_empty() { "CONTRACT COMPLETE" } else { "COMPLETED" }, title, false);
        }

        /// Logs what came in or went out, once the balance stands still.
        fn paid(&mut self, balance: i64, t: f64) {
            let p = self.purse.get_or_insert(Purse { logged: balance, now: balance, since: t });
            if p.now != balance {
                (p.now, p.since) = (balance, t);
            } else if p.logged != balance && t - p.since >= SETTLE_S {
                let change = balance - std::mem::replace(&mut p.logged, balance);
                self.log(if change > 0 { "RECEIVED" } else { "SPENT" }, &change.unsigned_abs().to_string(), false);
            }
        }

        /// What is on the ship's scanner now. A number seen before moves to the front.
        pub fn scanned(&mut self, read: Option<u32>) {
            let s = &mut self.stats;
            s.signature = read;
            if let Some(n) = read.filter(|n| s.scans.first() != Some(n)) {
                s.scans.retain(|old| *old != n);
                s.scans.insert(0, n);
                s.scans.truncate(SCANS);
            }
        }

        /// Takes in one frame; `t` is the time it arrived, in seconds.
        pub fn absorb(&mut self, f: &Frame, t: f64) -> &Stats {
            for e in f.events.iter().flat_map(|e| &e.events) {
                match e.r#type() {
                    GameEventType::ActorDead => {
                        self.stats.deaths += 1;
                        self.log("DIED", "", false);
                    }
                    GameEventType::ActorDowned => self.log("DOWNED", "", false),
                    GameEventType::ActorRespawn => self.log("RESPAWNED", "", false),
                    _ => {}
                }
            }
            let in_game = !matches!(context(Some(f)), Context::Offline | Context::Menu);
            let Some(state) = pages::actor(f).and_then(|a| a.state.as_ref()).filter(|_| in_game) else {
                self.last_t = None;
                return &self.stats;
            };
            // a gap (menu, lost connection) is not time in the game
            let dt = self.last_t.map_or(0.0, |last| (t - last).clamp(0.0, 1.0));
            self.last_t = Some(t);
            self.in_game += dt;
            let seated = state.locomotion() == ActorLocomotionState::Seated;
            let vehicle = pages::veh(f).filter(|_| seated).map(|v| v.name.clone());
            if vehicle.is_some() {
                self.seated += dt;
            }
            self.stats.in_game_s = self.in_game as u32;
            self.stats.seated_s = self.seated as u32;
            if vehicle != self.vehicle {
                let left = self.vehicle.take().unwrap_or_default();
                match &vehicle {
                    Some(name) => self.log("BOARDED", name, false),
                    None => self.log("LEFT", &left, false),
                }
                self.vehicle = vehicle;
                self.burn = Default::default();
                // the game has no id for a single ship, so the next one may be another of the same model
                (self.stats.h2_held, self.stats.qt_held) = (None, None);
                (self.stats.h2_left_s, self.h2_last) = (None, None);
            }

            // 0 until the server sends the balance
            if state.uec_balance != 0 {
                self.stats.earned = state.uec_balance - *self.balance0.get_or_insert(state.uec_balance);
                self.paid(state.uec_balance, t);
            }

            let instr = pages::instr(f).filter(|_| self.vehicle.is_some());
            let (h2, qt) = (instr.map(|i| i.hydrogen_fuel), instr.and_then(|i| i.quantum_fuel));
            self.stats.h2_held = h2.filter(|l| *l > 0.0).or(self.stats.h2_held);
            self.stats.qt_held = qt.filter(|l| *l > 0.0).or(self.stats.qt_held);
            // the 0 of a ship switched off is no burn
            let level = h2.and(self.stats.h2_held);
            if pages::travelling(f) {
                self.jumped += dt;
                // the estimate from before the jump stays and goes on after it
                if let (Some(was), Some(is)) = (self.h2_last, level) {
                    self.burn[0].skip(was - is);
                }
            } else {
                self.stats.h2_left_s = self.burn[0].left(level, t - self.jumped);
            }
            self.h2_last = level;
            self.stats.qt_left_s = self.burn[1].left(qt.and(self.stats.qt_held), t);

            // an unknown location is no change of place
            if let Some(loc) = state.location.as_ref().filter(|l| !l.hierarchy.is_empty()) {
                let now = Zone {
                    place: loc.hierarchy.last().map(|l| l.display_name.clone()).unwrap_or_default(),
                    law: loc.jurisdiction.as_ref().map(|j| j.display_name.clone()).unwrap_or_default(),
                    armistice: loc.armistice_zone,
                    crime: state.crime_stat,
                };
                if let Some(was) = self.zone.as_ref().filter(|was| **was != now) {
                    let (place, law, armistice, crime) =
                        (was.place != now.place, was.law != now.law, was.armistice != now.armistice, was.crime != now.crime);
                    if place {
                        self.log("ARRIVED", &now.place, false);
                    }
                    if armistice {
                        self.log(if now.armistice { "ARMISTICE" } else { "LEFT ARMISTICE" }, "", true);
                    }
                    if law {
                        self.log(if now.law.is_empty() { "NO JURISDICTION" } else { "JURISDICTION" }, &now.law, true);
                    }
                    if crime {
                        self.log("CRIMESTAT", &now.crime.to_string(), true);
                    }
                }
                self.zone = Some(now);
            }
            &self.stats
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::context::tests::frame;
        use crate::proto::v1::{
            ActorCrewRole, ActorLocation, EventsFrame, GameEvent, LocationName, QuantumTravelState, VehicleFlight, VehicleFlightInstruments, VehicleQuantumTravel, VehicleType,
        };

        fn on_foot() -> Frame {
            frame(ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, None)
        }

        fn state(f: &mut Frame) -> &mut crate::proto::v1::ActorState {
            f.actor.as_mut().unwrap().state.as_mut().unwrap()
        }

        #[test]
        fn counts_time_in_game_earnings_and_deaths() {
            let mut tr = Tracker::default();
            let mut f = on_foot();
            state(&mut f).uec_balance = 1_000;
            tr.absorb(&f, 0.0);
            state(&mut f).uec_balance = 1_500;
            tr.absorb(&f, 0.5);
            // a gap counts as one second at most
            f.events = Some(EventsFrame { events: vec![GameEvent { r#type: GameEventType::ActorDead as i32 }] });
            let s = tr.absorb(&f, 60.0);
            assert_eq!((s.earned, s.in_game_s, s.seated_s, s.deaths), (500, 1, 0, 1));
            // the money is logged only once it stood still
            assert_eq!(s.log.iter().map(|e| e.what.as_str()).collect::<Vec<_>>(), ["DIED", "RECEIVED"]);
            // the main menu is not time in the game
            let s = tr.absorb(&Frame::default(), 61.0).clone();
            assert_eq!(tr.absorb(&f, 62.0).in_game_s, s.in_game_s);
        }

        #[test]
        fn money_is_logged_once_it_stands_still() {
            let mut tr = Tracker::default();
            let mut f = on_foot();
            let mut at = |t: f64, balance: i64| {
                state(&mut f).uec_balance = balance;
                tr.absorb(&f, t).log.iter().map(|e| (e.what.clone(), e.name.clone())).collect::<Vec<_>>()
            };
            let (got, spent) = (("RECEIVED".to_string(), "12500".to_string()), ("SPENT".to_string(), "300".to_string()));
            assert_eq!([at(0.0, 0), at(1.0, 1_000), at(9.0, 1_000)], [vec![], vec![], vec![]], "the first balance is no income");
            assert_eq!(at(10.0, 13_500), []);
            assert_eq!(at(12.0, 13_500), [got.clone()]);
            // refuelling, step by step, is one line; no balance in between says nothing
            assert_eq!([at(13.0, 13_400), at(14.0, 13_300), at(15.0, 13_200), at(16.0, 0)], [(); 4].map(|_| vec![got.clone()]));
            assert_eq!(at(17.5, 13_200), [got.clone(), spent.clone()]);
            assert_eq!(at(30.0, 13_200), [got, spent], "told once");
        }

        #[test]
        fn a_completed_contract_is_logged() {
            let mut tr = Tracker::default();
            tr.completed("Demo Haul");
            tr.completed("");
            let log = &tr.absorb(&on_foot(), 0.0).log;
            assert_eq!(log.iter().map(Entry::text).collect::<Vec<_>>(), ["COMPLETED Demo Haul", "CONTRACT COMPLETE"]);
        }

        #[test]
        fn the_last_scans_are_kept_the_newest_first() {
            let mut tr = Tracker::default();
            let mut after = |read| {
                tr.scanned(read);
                (tr.stats.signature, tr.stats.scans.clone())
            };
            assert_eq!(after(None), (None, vec![]));
            assert_eq!(after(Some(4100)), (Some(4100), vec![4100]));
            assert_eq!(after(Some(4100)), (Some(4100), vec![4100]), "still in sight");
            assert_eq!(after(None), (None, vec![4100]), "it stays");
            assert_eq!(after(Some(2000)).1, [2000, 4100]);
            assert_eq!(after(Some(4100)).1, [4100, 2000], "seen again: to the front, not twice");
            (1..=6).for_each(|n| drop(after(Some(n))));
            assert_eq!(after(None).1, [6, 5, 4, 3, 2]);
        }

        #[test]
        fn fuel_lasts_as_long_as_the_last_minute_says() {
            let mut tr = Tracker::default();
            let mut f = frame(ActorLocomotionState::Seated, ActorCrewRole::Pilot, Some(VehicleType::Spaceship));
            let mut at = |t: f64, h2: f32| {
                f.vehicle.as_mut().unwrap().state.as_mut().unwrap().flight =
                    Some(VehicleFlight { instruments: Some(VehicleFlightInstruments { hydrogen_fuel: h2, ..Default::default() }), ..Default::default() });
                tr.absorb(&f, t).h2_left_s
            };
            // 0.1 % per second
            assert_eq!(at(0.0, 0.8), None);
            assert_eq!(at(10.0, 0.79), None, "too early to tell");
            let left = at(30.0, 0.77).unwrap();
            assert!((left - 770.0).abs() < 1.0, "{left}");
            // refuelled: the old rate is gone
            assert_eq!(at(31.0, 1.0), None);
            assert_eq!(at(60.0, 1.0), None, "a level that holds never runs out");
        }

        #[test]
        fn quantum_travel_leaves_the_hydrogen_time_alone() {
            let mut tr = Tracker::default();
            let mut at = |t: usize, h2: f32, state: QuantumTravelState| {
                let mut f = frame(ActorLocomotionState::Seated, ActorCrewRole::Pilot, Some(VehicleType::Spaceship));
                let v = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
                v.flight = Some(VehicleFlight { instruments: Some(VehicleFlightInstruments { hydrogen_fuel: h2, ..Default::default() }), ..Default::default() });
                v.quantum_travel = Some(VehicleQuantumTravel { state: state as i32, ..Default::default() });
                tr.absorb(&f, t as f64).h2_left_s
            };
            use QuantumTravelState::{Idle, Traveling};
            // 0.1 % per second in normal flight
            let before = (0..=30).map(|t| at(t, 0.8 - t as f32 * 0.001, Idle)).last().unwrap().unwrap();
            assert!((before - 770.0).abs() < 2.0, "{before}");
            // two minutes in quantum, one that holds the level and one that burns five times as much
            assert!((31..90).all(|t| at(t, 0.77, Traveling) == Some(before)));
            assert!((90..150).all(|t| at(t, 0.77 - (t - 90) as f32 * 0.005, Traveling) == Some(before)));
            let level = 0.77 - 59.0 * 0.005;
            let after = (150..160).map(|t| at(t, level - (t - 149) as f32 * 0.001, Idle)).last().unwrap().unwrap();
            assert!((after - (level - 0.01) * 1000.0).abs() < 10.0, "{after}");
        }

        #[test]
        fn a_ship_switched_off_keeps_its_fuel_until_the_player_gets_up() {
            let mut tr = Tracker::default();
            let seated = |h2: f32, qt: f32| {
                let mut f = frame(ActorLocomotionState::Seated, ActorCrewRole::Pilot, Some(VehicleType::Spaceship));
                f.vehicle.as_mut().unwrap().state.as_mut().unwrap().flight = Some(VehicleFlight {
                    instruments: Some(VehicleFlightInstruments { hydrogen_fuel: h2, quantum_fuel: Some(qt), ..Default::default() }),
                    ..Default::default()
                });
                f
            };
            let mut kept = |f: Frame, t: f64| {
                let s = tr.absorb(&f, t);
                (s.h2_held, s.qt_held)
            };
            assert_eq!(kept(seated(0.8, 0.6), 0.0), (Some(0.8), Some(0.6)));
            assert_eq!(kept(seated(0.0, 0.0), 1.0), (Some(0.8), Some(0.6)), "switched off");
            assert_eq!(kept(seated(0.9, 0.7), 2.0), (Some(0.9), Some(0.7)), "on again, refuelled");
            kept(on_foot(), 3.0);
            assert_eq!(kept(seated(0.0, 0.0), 4.0), (None, None), "may be another ship");
        }

        #[test]
        fn a_change_of_law_is_a_notice() {
            let mut tr = Tracker::default();
            let name = |n: &str| LocationName { id: n.into(), display_name: n.into() };
            let mut f = on_foot();
            let mut at = |place: &str, law: Option<&str>, armistice: bool, crime: u32| {
                let s = state(&mut f);
                s.location = Some(ActorLocation { hierarchy: vec![name("Stanton"), name(place)], jurisdiction: law.map(name), armistice_zone: armistice });
                s.crime_stat = crime;
                tr.absorb(&f, 0.0).log.iter().map(|e| (format!("{} {}", e.what, e.name), e.notice)).collect::<Vec<_>>()
            };
            // where the session starts is no news
            assert_eq!(at("Lorville", Some("Hurston"), true, 0), []);
            assert_eq!(at("Lorville", Some("Hurston"), false, 0), [("LEFT ARMISTICE ".to_string(), true)]);
            let log = at("Space", None, false, 2);
            assert_eq!(log[1..], [("ARRIVED Space".to_string(), false), ("NO JURISDICTION ".to_string(), true), ("CRIMESTAT 2".to_string(), true)]);
        }

        #[test]
        fn a_blueprint_received_is_a_notice() {
            let mut tr = Tracker::default();
            tr.received("Citadel");
            let e = tr.absorb(&on_foot(), 0.0).log[0].clone();
            assert_eq!((e.text().as_str(), e.notice), ("BLUEPRINT Citadel", true));
        }

        #[test]
        fn the_log_keeps_only_the_newest() {
            let mut tr = Tracker::default();
            for _ in 0..LOG_MAX + 5 {
                tr.log("DOWNED", "", false);
            }
            assert_eq!((tr.stats.log.len(), tr.stats.log_rev as usize), (LOG_MAX, LOG_MAX + 5));
        }
    }
}
