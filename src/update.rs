//! Self-update from the GitHub releases of pand0r/StarMFD. Checks at start and every hour (`Host::check_again`),
//! installs on click.

use std::path::Path;
use std::sync::{Arc, Mutex};

use self_update::backends::github::Update;

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Idle,
    /// Version and its release notes (see `bullets`).
    Available(String, String),
    Installing,
    Ready,
    Failed(String),
}

#[derive(Clone)]
pub struct Updater(Arc<Mutex<State>>);

const CHANGELOG: &str = include_str!("../CHANGELOG.md");

/// The `- ` lines of a changelog entry or of release notes, without the dash: the German ones
/// under `### Deutsch` if asked for and present, otherwise the English ones above it.
pub fn bullets(text: &str, german: bool) -> Vec<String> {
    let list = |t: &str| t.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(str::to_string).collect::<Vec<_>>();
    let (en, de) = text.split_once("### Deutsch").unwrap_or((text, ""));
    let de = list(de);
    if german && !de.is_empty() { de } else { list(en) }
}

/// The entries of a changelog, newest first: the version, and what stands below it (see `bullets`).
fn entries(log: &str) -> impl Iterator<Item = (&str, &str)> {
    log.split("\n## ").skip(1).filter_map(|e| e.split_once('\n')).map(|(version, text)| (version.trim(), text))
}

/// Those of the app's own changelog; the running version comes first.
pub fn changes() -> impl Iterator<Item = (&'static str, &'static str)> {
    entries(CHANGELOG)
}

/// `dest`: where an update puts the new exe (not needed for a check).
fn updater(dest: Option<&Path>) -> self_update::errors::Result<Update> {
    let mut b = Update::configure();
    if let Some(dest) = dest {
        b.bin_install_path(dest);
    }
    b.repo_owner("pand0r")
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

    pub(crate) fn set(&self, s: State) {
        *self.0.lock().unwrap() = s;
    }

    /// Never in the place of an earlier find: until the restart the old version runs, so a check would
    /// offer an update that is being installed or waits for the restart once more.
    fn found(&self, version: String, notes: String) {
        let mut s = self.0.lock().unwrap();
        if *s == State::Idle {
            *s = State::Available(version, notes);
        }
    }

    /// Background check, while none was found; a failed check (offline, rate limit) stays silent.
    /// An even newer release needs no check: `install` takes the latest.
    pub fn check(&self) {
        // Debug builds never replace themselves: `cargo run` would overwrite target/debug.
        if cfg!(debug_assertions) || self.state() != State::Idle {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let Ok(rels) = updater(None).and_then(|u| u.get_latest_release()) else { return };
            if let (Ok(true), Some(r)) = (rels.is_update_available(), rels.latest()) {
                me.found(r.version().to_string(), r.body().unwrap_or_default().to_string());
            }
        });
    }

    pub fn install(&self) {
        self.set(State::Installing);
        let me = self.clone();
        std::thread::spawn(move || {
            me.set(match download_and_swap() {
                Ok(()) => State::Ready,
                Err(e) => State::Failed(e),
            });
        });
    }
}

/// The new exe is downloaded next to the running one and the two are swapped by renaming.
/// `self_update` would do this through `self-replace`, whose helper (a copy of the exe under a
/// random name that deletes itself) looks like malware to behaviour monitors: Bitdefender
/// quarantined the whole app for it (`Atc4.Detection`, seen with 0.3.0).
fn download_and_swap() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (new, old) = (exe.with_extension("new.exe"), exe.with_extension("old.exe"));
    updater(Some(&new)).and_then(|u| u.update()).map_err(|e| e.to_string())?;
    swap(&exe, &new, &old).map_err(|e| e.to_string())
}

/// Parks `exe` as `old` and puts `new` in its place: Windows lets a running exe be renamed but
/// not overwritten or deleted. `sweep` removes `old` at a later start.
fn swap(exe: &Path, new: &Path, old: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(old);
    std::fs::rename(exe, old)?;
    std::fs::rename(new, exe).inspect_err(|_| {
        let _ = std::fs::rename(old, exe);
    })
}

/// A file `self-replace` left next to the exe (updates up to 0.3.0): its helper copy of the old
/// exe lost a race against its own deletion now and then, and nothing removed it later.
fn leftover(name: &str) -> bool {
    name.starts_with('.') && (name.ends_with(".__selfdelete__.exe") || name.ends_with(".__relocated__.exe"))
}

/// Removes the leftovers of earlier updates. One that is still running (the old exe right after
/// a restart) refuses to go and is caught at the next start.
pub fn sweep() {
    let Ok(exe) = std::env::current_exe() else { return };
    let _ = std::fs::remove_file(exe.with_extension("old.exe"));
    let _ = std::fs::remove_file(exe.with_extension("new.exe")); // an update that failed half way
    let Some(Ok(dir)) = exe.parent().map(std::fs::read_dir) else { return };
    for f in dir.flatten() {
        if f.file_name().to_str().is_some_and(leftover) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_check_never_undoes_an_update_under_way() {
        use super::State::*;
        let u = super::Updater::new();
        u.found("1.0.0".into(), "a".into());
        assert_eq!(u.state(), Available("1.0.0".into(), "a".into()));
        for s in [Installing, Ready, Failed("offline".into())] {
            u.set(s.clone());
            u.found("1.0.0".into(), "a".into());
            assert_eq!(u.state(), s);
        }
    }

    #[test]
    fn only_update_leftovers_are_swept() {
        assert!(super::leftover(".starmfd.flwhgecmrmkhfkrwdeiqwzalcsxnvkrc.__selfdelete__.exe"));
        assert!(super::leftover(".starmfd.abc.__relocated__.exe"));
        assert!(!super::leftover("starmfd.exe"));
        assert!(!super::leftover(".starmfd.abc.__temp__.exe")); // an update in progress
    }

    #[test]
    fn swap_parks_the_old_exe_and_rolls_back() {
        let dir = std::env::temp_dir().join(format!("starmfd-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, new, old) = (dir.join("a.exe"), dir.join("a.new.exe"), dir.join("a.old.exe"));
        assert_eq!(exe.with_extension("new.exe"), new);
        std::fs::write(&exe, "1").unwrap();
        // nothing downloaded: the exe stays where it was
        assert!(super::swap(&exe, &new, &old).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "1");
        // a stale parked exe from the update before does not block the next one
        std::fs::write(&old, "0").unwrap();
        std::fs::write(&new, "2").unwrap();
        super::swap(&exe, &new, &old).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "2");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "1");
        assert!(!new.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn changelog_entries_by_language() {
        let log = "# Changelog\nintro - not a bullet\n\n## 1.10.0\n- a\n- b\n\n### Deutsch\n- x\n- y\n\n## 1.1.0\n- c\n";
        let [new, old] = super::entries(log).collect::<Vec<_>>().try_into().unwrap();
        assert_eq!((new.0, old.0), ("1.10.0", "1.1.0"));
        assert_eq!(super::bullets(new.1, false), ["a", "b"]);
        assert_eq!(super::bullets(new.1, true), ["x", "y"]);
        // no German part: English
        assert_eq!(super::bullets(old.1, true), ["c"]);
        // release notes as the workflow publishes them: the entry plus GitHub's generated tail
        let notes = "- a\r\n\r\n### Deutsch\r\n- x\r\n\r\n**Full Changelog**: https://x/compare/v1...v2";
        assert_eq!(super::bullets(notes, false), ["a"]);
        assert_eq!(super::bullets(notes, true), ["x"]);
    }

    /// A release without its changelog entry fails here (the workflow runs the tests first).
    #[test]
    fn this_version_has_a_changelog_entry_in_both_languages() {
        let (version, text) = super::changes().next().unwrap();
        assert_eq!(version, self_update::cargo_crate_version!(), "the running version comes first in CHANGELOG.md");
        let (en, de) = (super::bullets(text, false), super::bullets(text, true));
        assert!((1..=7).contains(&en.len()), "CHANGELOG.md needs 1 to 7 lines under this version's heading");
        assert!(en.len() == de.len() && en != de, "CHANGELOG.md needs the same lines under ### Deutsch");
    }
}

/// Starts the replaced exe with the same arguments; the caller then closes this window.
pub fn restart() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).args(std::env::args_os().skip(1)).env(crate::profile::RESTART, "1").spawn().map(|_| ())
}
