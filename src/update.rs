//! Self-update from the GitHub releases of pand0r/StarMFD. Checks once at start, installs on click.

use std::sync::{Arc, Mutex};

use self_update::backends::github::Update;

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Idle,
    Available(String),
    Installing,
    Ready,
    Failed(String),
}

#[derive(Clone)]
pub struct Updater(Arc<Mutex<State>>);

fn updater() -> self_update::errors::Result<Update> {
    Update::configure()
        .repo_owner("pand0r")
        .repo_name("StarMFD")
        .bin_name("starmfd")
        .current_version(self_update::cargo_crate_version!())
        .no_confirm(true)
        .show_output(false)
        .show_download_progress(false)
        .build()
}

impl Updater {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(State::Idle)))
    }

    pub fn state(&self) -> State {
        self.0.lock().unwrap().clone()
    }

    fn set(&self, s: State) {
        *self.0.lock().unwrap() = s;
    }

    /// Background check; a failed check (offline, rate limit) stays silent.
    pub fn check(&self) {
        // Debug builds never replace themselves: `cargo run` would overwrite target/debug.
        if cfg!(debug_assertions) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let Ok(rels) = updater().and_then(|u| u.get_latest_release()) else { return };
            if let (Ok(true), Some(r)) = (rels.is_update_available(), rels.latest()) {
                me.set(State::Available(r.version().to_string()));
            }
        });
    }

    pub fn install(&self) {
        self.set(State::Installing);
        let me = self.clone();
        std::thread::spawn(move || {
            me.set(match updater().and_then(|u| u.update()) {
                Ok(_) => State::Ready,
                Err(e) => State::Failed(e.to_string()),
            });
        });
    }
}

/// Starts the replaced exe with the same arguments; the caller then closes this window.
pub fn restart() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).args(std::env::args_os().skip(1)).spawn().map(|_| ())
}
