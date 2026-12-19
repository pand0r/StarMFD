//! Link to the game (via the SDK client) or to the demo simulator, behind one interface.

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use sc_telemetry_client::{stream, trigger_game_action, ConnectionStatus, Passphrase, Receivers};
use sc_telemetry_proto::v1::{TriggerGameActionStatus, TriggerableAction};
use tokio::runtime::Handle;

use crate::context::Frame;
use crate::demo::Sim;

pub struct Session {
    pub rx: Receivers,
    task: Option<stream::GameTask>,
    demo: Option<(Arc<Mutex<Sim>>, tokio::task::JoinHandle<()>)>,
    results_tx: mpsc::Sender<String>,
    results: mpsc::Receiver<String>,
    last_seq: Option<u64>,
    last_change: Instant,
}

/// Seconds without a new frame before the data counts as stale.
const STALE_AFTER: Duration = Duration::from_secs(5);

impl Session {
    pub fn live(rt: &Handle, addr: &str, passphrase: Option<Passphrase>) -> Self {
        let (senders, rx) = stream::channels();
        let _guard = rt.enter();
        let task = stream::spawn(
            stream::Dial {
                addr: addr.to_owned(),
                passphrase,
                after_rejection: false,
                fast_until: None,
            },
            senders,
        );
        Self::new(rx, Some(task), None)
    }

    pub fn demo(rt: &Handle, sim: Arc<Mutex<Sim>>) -> Self {
        let (senders, rx) = stream::channels();
        let actions: Arc<[TriggerableAction]> = crate::pages::all_actions()
            .into_iter()
            .map(|name| TriggerableAction {
                action_name: name.into(),
                category: String::new(),
                holdable: matches!(name, "v_invoke_ping" | "v_scanning_trigger_scan"),
            })
            .collect();
        senders.actions.send_replace(Some(actions));
        senders.status.send_replace(ConnectionStatus::Connected);
        let sim2 = Arc::clone(&sim);
        let handle = rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(50));
            loop {
                tick.tick().await;
                let frame = sim2.lock().unwrap().frame();
                senders.life.send_if_modified(|l| l.absorb(&frame));
                senders.frames.send_replace(Some(frame));
            }
        });
        Self::new(rx, None, Some((sim, handle)))
    }

    fn new(
        rx: Receivers,
        task: Option<stream::GameTask>,
        demo: Option<(Arc<Mutex<Sim>>, tokio::task::JoinHandle<()>)>,
    ) -> Self {
        let (results_tx, results) = mpsc::channel();
        Self { rx, task, demo, results_tx, results, last_seq: None, last_change: Instant::now() }
    }

    pub fn frame(&self) -> Option<Frame> {
        self.rx.frames.borrow().clone()
    }

    pub fn status(&self) -> ConnectionStatus {
        self.rx.status.borrow().clone()
    }

    /// True when connected but no new frame came for `STALE_AFTER`. Call once per UI frame.
    pub fn stale(&mut self, frame: Option<&Frame>) -> bool {
        let seq = frame.and_then(|f| f.header.as_ref()).map(|h| h.sequence);
        if seq != self.last_seq {
            self.last_seq = seq;
            self.last_change = Instant::now();
        }
        frame.is_some() && self.last_change.elapsed() > STALE_AFTER
    }

    pub fn action(&self, name: &str) -> Option<TriggerableAction> {
        let actions = self.rx.actions.borrow();
        actions.as_ref()?.iter().find(|a| a.action_name == name).cloned()
    }

    pub fn died(&self) -> bool {
        self.rx.life.borrow().last == Some(sc_telemetry_client::LifeEvent::Died)
    }

    /// Sends an action the player pressed; the outcome arrives through `take_result`.
    pub fn trigger(&self, rt: &Handle, name: &'static str, hold_ms: Option<u32>) {
        let tx = self.results_tx.clone();
        if let Some((sim, _)) = &self.demo {
            sim.lock().unwrap().apply(name);
            let _ = tx.send(format!("{name}: OK (Demo)"));
            return;
        }
        let Some(link) = self.rx.channel.borrow().clone() else {
            let _ = tx.send(format!("{name}: {}", crate::i18n::tr("nicht verbunden")));
            return;
        };
        rt.spawn(async move {
            let msg = match trigger_game_action(&link, name, hold_ms).await {
                Ok(TriggerGameActionStatus::Ok) => format!("{name}: OK"),
                Ok(status) => format!("{name}: {}", status.as_str_name().trim_start_matches("TRIGGER_GAME_ACTION_STATUS_")),
                Err(e) => format!("{name}: {e}"),
            };
            let _ = tx.send(msg);
        });
    }

    pub fn take_result(&self) -> Option<String> {
        self.results.try_iter().last()
    }

    pub fn is_demo(&self) -> bool {
        self.demo.is_some()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
        if let Some((_, handle)) = &self.demo {
            handle.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{context, tests::frame, Context};
    use sc_telemetry_mock::MockServer;
    use sc_telemetry_proto::v1::{ActorCrewRole, ActorLocomotionState};

    #[tokio::test(flavor = "multi_thread")]
    async fn streams_frames_and_triggers_against_the_mock() {
        let mock = MockServer::builder()
            .frames([frame(ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, None)])
            .actions([("v_lights", "lights_controller")])
            .passphrase("test-pass")
            .start()
            .await;
        let rt = Handle::current();
        let mut session = Session::live(&rt, &mock.addr().to_string(), Passphrase::parse("test-pass").unwrap());

        let deadline = Instant::now() + Duration::from_secs(5);
        while session.frame().is_none() || session.action("v_lights").is_none() {
            assert!(Instant::now() < deadline, "no frame from mock: {:?}", session.status());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(context(session.frame().as_ref()), Context::OnFoot);
        assert!(!session.stale(session.frame().as_ref()));

        session.trigger(&rt, "v_lights", None);
        let calls = mock.wait_for_trigger_calls(1, Duration::from_secs(5)).await;
        assert_eq!(calls, vec!["v_lights".to_string()]);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(r) = session.take_result() {
                assert_eq!(r, "v_lights: OK");
                break;
            }
            assert!(Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(session);
        mock.shutdown().await;
    }
}
