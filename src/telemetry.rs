//! Link to the game (via the SDK client) or to the demo simulator, behind one interface.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use sc_telemetry_client::{stream, trigger_game_action, ConnectionStatus, Passphrase, Receivers};
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::blueprints::{bare, Find};
use crate::context::Frame;
use crate::demo::{Scenario, Sim};
use crate::gamelog::{self, Log};
use crate::{keys, pages};
use crate::proto::v1::{game_event::GameEventType, TriggerGameActionStatus, TriggerableAction};
use crate::stats::{Helmet, Stats, Tracker};

/// What reading and triggering need of a session; cheap to clone, so the web server can hold one.
#[derive(Clone)]
pub struct Link {
    pub rx: Receivers,
    /// The simulator, in demo mode.
    pub sim: Option<Arc<Mutex<Sim>>>,
    /// The player is down and not dead yet (see `fallen_after`).
    pub downed: watch::Receiver<bool>,
    /// The player is dead and not back yet (see `fallen_after`).
    pub died: watch::Receiver<bool>,
    /// What the session added up so far (`stats::Tracker`).
    pub stats: watch::Receiver<Stats>,
    /// The release channel this is about; empty in demo mode.
    pub channel: String,
}

impl Link {
    /// Sends an action to the game (or the simulator) and returns the outcome as a status line.
    pub async fn trigger(&self, name: &str, hold_ms: Option<u32>) -> String {
        if let Some(sim) = &self.sim {
            let mut sim = sim.lock().unwrap();
            if name == pages::HELMET && hold_ms.is_some() { sim.hold_helmet() } else { sim.apply(name) }
            return format!("{name}: OK (Demo)");
        }
        let Some(link) = self.rx.channel.borrow().clone() else {
            return format!("{name}: {}", crate::i18n::tr("not connected"));
        };
        let mut hold_ms = hold_ms;
        let keys = keys::HELMET.lock().unwrap().clone();
        if let Some(keys) = keys.filter(|_| name == pages::HELMET) {
            // the game refuses a hold for this action
            let long = hold_ms.take().is_some();
            let tap = by_key(long, self.stats.borrow().helmet);
            if tap && tokio::task::spawn_blocking(move || keys::press(&keys)).await.unwrap_or(false) {
                return format!("{name}: OK");
            }
        }
        match trigger_game_action(&link, name, hold_ms).await {
            Ok(TriggerGameActionStatus::Ok) => format!("{name}: OK"),
            Ok(status) => format!("{name}: {}", status.as_str_name().trim_start_matches("TRIGGER_GAME_ACTION_STATUS_")),
            Err(e) => format!("{name}: {e}"),
        }
    }
}

/// Whether a press on the helmet tile goes to the game's key, which hangs the helmet on the armour and puts it on
/// from there. The action takes it into the hand (a long press), and only the action puts it on from there.
fn by_key(long: bool, helmet: Option<i32>) -> bool {
    !long && helmet != Some(Helmet::Hand as i32)
}

pub struct Session {
    link: Link,
    rt: Handle,
    task: Option<stream::GameTask>,
    demo: Option<tokio::task::JoinHandle<()>>,
    results_tx: mpsc::Sender<String>,
    results: mpsc::Receiver<String>,
    /// Blueprints the game's log names; the list only grows.
    pub finds: watch::Receiver<Vec<Find>>,
}

impl Session {
    /// `game`: folder of the release channel. `since`: up to where its logs were already searched for
    /// blueprints; not at all while `track` is off.
    pub fn live(rt: &Handle, addr: &str, passphrase: Option<Passphrase>, game: Option<PathBuf>, since: String, track: Arc<AtomicBool>) -> Self {
        let (senders, rx) = stream::channels();
        let _guard = rt.enter();
        let task = stream::spawn(
            stream::Dial {
                addr: addr.to_owned(),
                passphrase,
                after_rejection: false,
                // never wait the SDK's 30 s between tries: the game may start at any moment, and the start
                // page promises to connect by itself
                fast_until: Some(tokio::time::Instant::now() + Duration::from_secs(10 * 365 * 24 * 3600)),
            },
            senders,
        );
        let channel = game.as_deref().map(gamelog::channel).unwrap_or_default();
        let scanning = Arc::new(AtomicBool::new(false));
        let read = crate::screen::follow(Arc::clone(&scanning));
        Self::new(rt, rx, None, Some(task), None, gamelog::follow(rt, game, since, track), (scanning, read), channel)
    }

    pub fn demo(rt: &Handle, sim: Arc<Mutex<Sim>>) -> Self {
        sim.lock().unwrap().restart();
        let (senders, rx) = stream::channels();
        let actions: Arc<[TriggerableAction]> = crate::pages::all_actions()
            .iter()
            .copied()
            .map(|name| TriggerableAction {
                action_name: name.into(),
                category: String::new(),
                holdable: matches!(name, "v_invoke_ping" | "v_scanning_trigger_scan"),
            })
            .collect();
        senders.actions.send_replace(Some(actions));
        senders.status.send_replace(ConnectionStatus::Connected);
        let sim2 = Arc::clone(&sim);
        let (helmet_tx, helmet) = watch::channel(None);
        let handle = rt.spawn(async move {
            // moves all of them in, not only the ones used below: a dropped sender closes its channel,
            // and the iPad would never get the action list
            let senders = senders;
            let mut tick = tokio::time::interval(Duration::from_millis(50));
            loop {
                tick.tick().await;
                let (frame, worn) = {
                    let mut sim = sim2.lock().unwrap();
                    (sim.frame(), sim.helmet())
                };
                helmet_tx.send_replace(Some(worn));
                senders.contract.send_if_modified(|c| c.absorb(&frame));
                senders.frames.send_replace(Some(frame));
            }
        });
        // the demo has no picture of the game to read
        let read = (Arc::default(), watch::channel(None).1);
        Self::new(rt, rx, Some(sim), None, Some(handle), Log { helmet, finds: watch::channel(Vec::new()).1, contracts: watch::channel(Vec::new()).1 }, read, String::new())
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        rt: &Handle,
        rx: Receivers,
        sim: Option<Arc<Mutex<Sim>>>,
        task: Option<stream::GameTask>,
        demo: Option<tokio::task::JoinHandle<()>>,
        log: Log,
        // whether the ship is in scan mode, and the number read off its scanner meanwhile (`screen.rs`)
        (scanning, read): (Arc<AtomicBool>, watch::Receiver<Option<u32>>),
        channel: String,
    ) -> Self {
        let (results_tx, results) = mpsc::channel();
        // DOWNED, DEAD and the session's stats are counted here from every frame: the UI paints slower
        // than frames arrive and would miss an event. The task ends by itself when the session's
        // frame sender drops.
        let (downed_tx, downed) = watch::channel(false);
        let (died_tx, died) = watch::channel(false);
        let (stats_tx, stats) = watch::channel(Stats::default());
        let (mut frames, contract) = (rx.frames.clone(), rx.contract.clone());
        let (helmet, new, contracts) = (log.helmet, log.finds.clone(), log.contracts);
        // the demo has no reader: its SCAN page keeps the keys
        let live = sim.is_none();
        rt.spawn(async move {
            let (mut low, mut dead) = (None, None);
            let (mut tracker, start) = (Tracker::default(), std::time::Instant::now());
            let (mut told, mut done) = (0, 0);
            while frames.changed().await.is_ok() {
                if let Some(f) = &*frames.borrow_and_update() {
                    low = fallen_after(low, f, GameEventType::ActorDowned);
                    dead = fallen_after(dead, f, GameEventType::ActorDead);
                    for find in new.borrow().iter().skip(told) {
                        told += 1;
                        if find.live {
                            tracker.received(bare(&find.name));
                        }
                    }
                    for title in contracts.borrow().iter().skip(done) {
                        done += 1;
                        tracker.completed(title);
                    }
                    // the same mode that brings the SCAN page to the front
                    scanning.store(crate::context::pages(Some(f)).first() == Some(&pages::PageId::Scanning), Ordering::Relaxed);
                    tracker.scanned(*read.borrow());
                    let mut s = tracker.absorb(f, start.elapsed().as_secs_f64()).clone();
                    s.contract = contract.borrow().current().and_then(|c| c.details.as_deref().cloned());
                    s.helmet = helmet.borrow().map(|h| h as i32);
                    s.reads = live && crate::screen::MODE.load(Ordering::Relaxed) != crate::screen::OFF;
                    s.sees = live && crate::screen::SEES.load(Ordering::Relaxed);
                    stats_tx.send_replace(s);
                } else {
                    // the game is gone: nothing to look at
                    scanning.store(false, Ordering::Relaxed);
                }
                downed_tx.send_replace(low.is_some());
                died_tx.send_replace(dead.is_some());
            }
        });
        Self { link: Link { rx, sim, downed, died, stats, channel }, rt: rt.clone(), task, demo, results_tx, results, finds: log.finds }
    }

    pub fn link(&self) -> Link {
        self.link.clone()
    }

    pub fn frame(&self) -> Option<Frame> {
        self.link.rx.frames.borrow().clone()
    }

    pub fn status(&self) -> ConnectionStatus {
        self.link.rx.status.borrow().clone()
    }

    pub fn action(&self, name: &str) -> Option<TriggerableAction> {
        let actions = self.link.rx.actions.borrow();
        actions.as_ref()?.iter().find(|a| a.action_name == name).cloned()
    }

    pub fn died(&self) -> bool {
        *self.link.died.borrow()
    }

    pub fn downed(&self) -> bool {
        *self.link.downed.borrow()
    }

    /// Name of the release channel; empty in demo mode.
    pub fn channel(&self) -> String {
        self.link.channel.clone()
    }

    pub fn stats(&self) -> Stats {
        self.link.stats.borrow().clone()
    }

    /// Sends an action the player pressed; the outcome arrives through `take_results`.
    pub fn trigger(&self, name: &'static str, hold_ms: Option<u32>) {
        let (link, tx) = (self.link.clone(), self.results_tx.clone());
        self.rt.spawn(async move {
            let _ = tx.send(link.trigger(name, hold_ms).await);
        });
    }

    /// Every outcome that arrived since the last call, oldest first.
    pub fn take_results(&self) -> Vec<String> {
        self.results.try_iter().collect()
    }

    pub fn is_demo(&self) -> bool {
        self.demo.is_some()
    }

    /// Scenario and manufacturer of the simulator, in demo mode.
    pub fn demo_params(&self) -> Option<(Scenario, String)> {
        let sim = self.link.sim.as_ref()?.lock().unwrap();
        Some((sim.scenario, sim.manufacturer.clone()))
    }

    pub fn set_demo_params(&self, scenario: Scenario, manufacturer: String) {
        if let Some(sim) = &self.link.sim {
            let mut sim = sim.lock().unwrap();
            sim.scenario = scenario;
            sim.manufacturer = manufacturer;
        }
    }
}

/// Health rise that ends DOWNED and DEAD.
// shortcut: 5 % is a guess, not checked in the game; tune it if DOWNED clears while bleeding out or stays after a med pen.
const REVIVED_BY: f32 = 0.05;

/// DOWNED or DEAD (`by`: the event that starts it) after this frame: `Some(lowest health ratio
/// since then)`, `None` when up. Any other life event ends it. So does health rising again: the
/// game has no "revived" event for a med pen and sent no respawn event from a hospital bed (seen
/// in the game, 5.0.4), so the SDK's `LifeEvents` kept saying dead.
fn fallen_after(prev: Option<f32>, f: &Frame, by: GameEventType) -> Option<f32> {
    use GameEventType::{ActorDead, ActorDowned, ActorRespawn, ActorSpawn};
    let health = pages::actor(f).and_then(|a| a.vitals.as_ref()?.health.as_ref()).map(pages::ratio);
    let mut downed = prev;
    for e in f.events.iter().flat_map(|e| &e.events) {
        match e.r#type() {
            t if t == by => downed = Some(health.unwrap_or(0.0)),
            ActorDowned | ActorSpawn | ActorRespawn | ActorDead => downed = None,
            _ => {}
        }
    }
    match (downed, health) {
        (Some(low), Some(h)) if h > low + REVIVED_BY => None,
        (Some(low), Some(h)) => Some(low.min(h)),
        (d, _) => d,
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
        if let Some(handle) = &self.demo {
            handle.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use crate::context::{context, tests::frame, Context};
    use sc_telemetry_mock::MockServer;
    use crate::proto::v1::{ActorCrewRole, ActorLocomotionState};

    #[test]
    fn a_helmet_in_the_hand_is_put_on_by_the_action() {
        let tap = [None, Some(Helmet::On), Some(Helmet::Hip), Some(Helmet::Off), Some(Helmet::Hand)].map(|h| by_key(false, h.map(|h| h as i32)));
        assert_eq!(tap, [true, true, true, true, false]);
        assert!(!by_key(true, Some(Helmet::On as i32)), "a long press takes it into the hand");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_demo_has_no_reader() {
        let mode = crate::screen::MODE.swap(crate::screen::LIGHT, Ordering::Relaxed);
        crate::screen::SEES.store(true, Ordering::Relaxed);
        let session = Session::demo(&Handle::current(), Arc::new(Mutex::new(Sim::new())));
        let deadline = Instant::now() + Duration::from_secs(5);
        // the stats of a first frame are there
        let mut stats = session.link().stats;
        tokio::time::timeout_at(deadline.into(), stats.changed()).await.unwrap().unwrap();
        let s = stats.borrow().clone();
        crate::screen::MODE.store(mode, Ordering::Relaxed);
        crate::screen::SEES.store(false, Ordering::Relaxed);
        assert!(!s.reads && !s.sees);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn streams_frames_and_triggers_against_the_mock() {
        let mock = MockServer::builder()
            .frames([frame(ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, None)])
            .actions([("v_lights", "lights_controller")])
            .passphrase("test-pass")
            .start()
            .await;
        let rt = Handle::current();
        let session = Session::live(&rt, &mock.addr().to_string(), Passphrase::parse("test-pass").unwrap(), None, String::new(), Default::default());

        let deadline = Instant::now() + Duration::from_secs(5);
        while session.frame().is_none() || session.action("v_lights").is_none() {
            assert!(Instant::now() < deadline, "no frame from mock: {:?}", session.status());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(context(session.frame().as_ref()), Context::OnFoot);

        session.trigger("v_lights", None);
        let calls = mock.wait_for_trigger_calls(1, Duration::from_secs(5)).await;
        assert_eq!(calls, vec!["v_lights".to_string()]);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(r) = session.take_results().pop() {
                assert_eq!(r, "v_lights: OK");
                break;
            }
            assert!(Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(session);
        mock.shutdown().await;
    }

    /// The SDK's own pauses grow to 30 s (1, 2, 4, 8 …): the fifth try would come after 12 s at the earliest.
    /// Without frames the mock ends every session at once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_game_started_late_is_found_soon() {
        let mock = MockServer::builder().start().await;
        let _session = Session::live(&Handle::current(), &mock.addr().to_string(), None, None, String::new(), Default::default());
        mock.wait_for_list_actions_calls(5, Duration::from_secs(10)).await;
    }

    #[test]
    fn downed_ends_with_death_respawn_or_rising_health() {
        use crate::proto::v1::{ActorFrame, ActorVitals, EventsFrame, GameEvent, Gauge};
        let at = |health: f32, event: Option<GameEventType>| Frame {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals { health: Some(Gauge { current: health, max: 1.0, ..Default::default() }), ..Default::default() }),
                ..Default::default()
            }),
            events: event.map(|e| EventsFrame { events: vec![GameEvent { r#type: e as i32, ..Default::default() }] }),
            ..Default::default()
        };
        let downed_after = |prev, f: &Frame| fallen_after(prev, f, GameEventType::ActorDowned);
        let down = downed_after(None, &at(0.3, Some(GameEventType::ActorDowned)));
        assert_eq!(down, Some(0.3));
        // bleeding out: still down, the low mark follows
        let down = downed_after(down, &at(0.2, None));
        assert_eq!(down, Some(0.2));
        assert_eq!(downed_after(down, &at(0.22, None)), Some(0.2));
        // med pen: health rises, no event
        assert_eq!(downed_after(down, &at(0.4, None)), None);
        assert_eq!(downed_after(down, &at(0.1, Some(GameEventType::ActorDead))), None);
        assert_eq!(downed_after(None, &at(1.0, None)), None);
    }

    #[test]
    fn dead_ends_with_respawn_or_a_living_character() {
        use crate::proto::v1::{ActorFrame, ActorVitals, EventsFrame, GameEvent, Gauge};
        let at = |health: f32, event: Option<GameEventType>| Frame {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals { health: Some(Gauge { current: health, max: 1.0, ..Default::default() }), ..Default::default() }),
                ..Default::default()
            }),
            events: event.map(|e| EventsFrame { events: vec![GameEvent { r#type: e as i32, ..Default::default() }] }),
            ..Default::default()
        };
        let dead_after = |prev, f: &Frame| fallen_after(prev, f, GameEventType::ActorDead);
        let dead = dead_after(None, &at(0.0, Some(GameEventType::ActorDead)));
        assert_eq!(dead, Some(0.0));
        assert_eq!(dead_after(dead, &at(0.0, None)), Some(0.0));
        assert_eq!(dead_after(dead, &Frame::default()), Some(0.0));
        assert_eq!(dead_after(dead, &at(0.0, Some(GameEventType::ActorRespawn))), None);
        // hospital bed: full health, no event
        assert_eq!(dead_after(dead, &at(1.0, None)), None);
    }
}
