//! Where the helmet is, which blueprints the player received and which contracts they completed. The telemetry says none of it, but
//! the game writes a line into its `Game.log` whenever an item changes its place on the character,
//! and one for every notification. Read only, never sent anywhere but to the player's own iPad.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::blueprints::Find;
use crate::stats::Helmet;

const POLL: Duration = Duration::from_millis(250);
/// Time between two looks at the launcher's log: the player may start another channel (PTU).
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// The release channels by the names of their folders. Others may turn up, they work the same.
pub const CHANNELS: [&str; 5] = ["LIVE", "HOTFIX", "PTU", "EPTU", "TECH-PREVIEW"];

/// The first of the channels that share the player's progress with this one: LIVE and HOTFIX are
/// one, every test server is a world of its own.
pub fn group(channel: &str) -> &str {
    if channel == "HOTFIX" { "LIVE" } else { channel }
}

/// Name of the channel in this folder.
pub fn channel(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default()
}

/// The game on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    /// Folder of the channel in use.
    pub dir: Option<PathBuf>,
    /// Every channel that is installed.
    pub installed: Vec<String>,
}

impl Game {
    /// `pick`: the channel the player chose; empty for the one the launcher started last, which is
    /// also the way out when the chosen one is no longer there.
    pub fn find(pick: &str) -> Self {
        Self::beside(Launcher::new().started(), pick)
    }

    fn beside(started: Option<PathBuf>, pick: &str) -> Self {
        let there = |d: &Path| d.join("Data.p4k").exists();
        let all = started.as_ref().and_then(|d| std::fs::read_dir(d.parent()?).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|d| there(d));
        let all: Vec<PathBuf> = all.collect();
        let mut installed: Vec<String> = all.iter().map(|d| channel(d)).collect();
        installed.sort_by_key(|c| (CHANNELS.iter().position(|x| x == c).unwrap_or(CHANNELS.len()), c.clone()));
        Self { dir: all.into_iter().find(|d| channel(d) == pick).or(started), installed }
    }
}

/// Looks for the game again and again, and at once when the choice changes. Ends with `pick`.
pub fn watch(rt: &Handle, first: Game, mut pick: watch::Receiver<String>, changed: impl Fn() + Send + 'static) -> watch::Receiver<Game> {
    let (tx, rx) = watch::channel(first);
    rt.spawn(async move {
        let mut launcher = Launcher::new();
        loop {
            tokio::select! {
                _ = tokio::time::sleep(LOOK_AGAIN) => {}
                done = pick.changed() => if done.is_err() { return },
            }
            let chosen = pick.borrow_and_update().clone();
            let now = Game::beside(launcher.started(), &chosen);
            if tx.send_if_modified(|g| std::mem::replace(g, now.clone()) != now) {
                changed();
            }
        }
    });
    rx
}

pub struct Log {
    /// `None` until a line tells.
    pub helmet: watch::Receiver<Option<Helmet>>,
    /// Every blueprint received after the time asked for; the list only grows.
    pub finds: watch::Receiver<Vec<Find>>,
    /// Titles of the contracts completed while StarMFD watched, in their order; the list only grows.
    pub contracts: watch::Receiver<Vec<String>>,
}

/// Follows the log of the game in this folder. The logs the game has put aside are read once, for the
/// blueprints received after `since` (a time stamp of the log, empty for all). While `track` is off
/// only the helmet counts; once it is on again, what came in between is made up for from the logs.
/// Ends by itself once nobody listens any more.
pub fn follow(rt: &Handle, dir: Option<PathBuf>, since: String, track: Arc<AtomicBool>) -> Log {
    let (tx, helmet) = watch::channel(None);
    let (finds_tx, finds) = watch::channel(Vec::new());
    let (contracts_tx, contracts) = watch::channel(Vec::new());
    rt.spawn(async move {
        let log = dir.as_ref().map(|d| d.join("Game.log"));
        let mut tail = Tail { path: log.clone(), ..Default::default() };
        let mut old = None;
        let (mut started, mut done) = (false, false);
        let mut found = Vec::new();
        let mut tick = tokio::time::interval(POLL);
        while !tx.is_closed() {
            tick.tick().await;
            let on = track.load(Ordering::Relaxed);
            if on && !started {
                // from the start of the running log: it may hold finds from while nobody counted
                tail = Tail { path: log.clone(), ..Default::default() };
                if let Some(dir) = dir.clone() {
                    let since = since.clone();
                    old = Some(tokio::task::spawn_blocking(move || old_finds(&dir, &since)));
                }
            }
            started = on;
            tail.read();
            if !tail.completed.is_empty() {
                contracts_tx.send_modify(|c| c.append(&mut tail.completed));
            }
            if !on {
                (old, done) = (None, false);
                found.clear();
                tail.finds.clear();
            }
            found.extend(tail.finds.drain(..).filter(|f| f.at > since));
            // the old ones go out first: whoever takes them in notes how far they reach
            if let Some(task) = old.take_if(|t| t.is_finished()) {
                found.splice(0..0, task.await.unwrap_or_default());
                done = true;
            }
            if done && !found.is_empty() {
                finds_tx.send_modify(|f| f.append(&mut found));
            }
            tx.send_if_modified(|h| std::mem::replace(h, tail.worn.helmet()) != tail.worn.helmet());
        }
    });
    Log { helmet, finds, contracts }
}

/// Time stamp and name of the blueprint this line says the player received.
// shortcut: only the English text; a game in another language logs its own (loc key
// `crafting_hud_notification_received_blueprint`) and its own names. Those are marked by hand.
fn received(line: &str) -> Option<(&str, &str)> {
    let what = line.split_once("<SHUDEvent_OnNotification> Added notification \"Received Blueprint: ")?.1;
    let at = line.strip_prefix('<')?.split_once('>')?.0;
    Some((at, what.split_once(": \" [")?.0))
}

/// Id and title of the contract this line says the player accepted.
// shortcut: only the English text, like `received`; in another language a completed contract has no title.
fn accepted(line: &str) -> Option<(&str, String)> {
    let what = line.split_once("<SHUDEvent_OnNotification> Added notification \"Contract Accepted:")?.1;
    let (title, rest) = what.split_once(": \" [")?;
    Some((between(rest, "MissionId: [", "]")?, crate::blueprints::bare(&plain(title)).into()))
}

/// Id of the contract this line says is completed. The notification "Contract Complete" came for only 45 of
/// 122 in the logs of one PC (5.0.4), this line for each; one given up ends with another type.
fn completed(line: &str) -> Option<&str> {
    between(line, "MissionId[", "]").filter(|_| line.contains("<EndMission>") && line.contains("CompletionType[Complete]"))
}

/// A text without the game's markup: "Haul <EM4>[BP]</EM4>".
fn plain(text: &str) -> String {
    let mut parts = text.split('<');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |s, part| s + part.split_once('>').map_or(part, |p| p.1))
}

/// Blueprints in the logs of earlier starts, on every channel that shares its progress with this one.
fn old_finds(dir: &Path, since: &str) -> Vec<Find> {
    let mut logs: Vec<PathBuf> = Vec::new();
    let mine = channel(dir);
    let shared = CHANNELS.iter().filter(|c| **c != mine && group(c) == group(&mine)).filter_map(|c| Some(dir.parent()?.join(c)));
    for channel in shared.chain([dir.to_path_buf()]) {
        logs.extend(std::fs::read_dir(channel.join("logbackups")).into_iter().flatten().flatten().map(|e| e.path()));
        // the log of `dir` itself is followed anyway
        logs.extend(Some(channel.join("Game.log")).filter(|_| channel != dir));
    }
    // a log last written before `since` holds nothing newer
    logs.retain(|p| p.extension().is_some_and(|e| e == "log") && std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| stamp(t).as_str() >= since));
    let mut finds = Vec::new();
    for log in logs {
        let Ok(bytes) = std::fs::read(log) else { continue };
        for (at, name) in String::from_utf8_lossy(&bytes).lines().filter_map(received).filter(|(at, _)| *at > since) {
            finds.push(Find { at: at.into(), name: name.into(), live: false });
        }
    }
    finds
}

/// This moment as the log writes it.
pub fn now() -> String {
    stamp(SystemTime::now())
}

/// A file's time as the log writes it, without the fraction: "2026-12-27T12:13:35".
fn stamp(t: SystemTime) -> String {
    let s = t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // days since 0000-03-01, in eras of 400 years (Howard Hinnant's civil_from_days)
    let z = s / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", s / 3_600 % 24, s / 60 % 60, s % 60)
}

/// What the launcher's logs tell, some MB: read again only when they changed.
struct Launcher {
    logs: PathBuf,
    /// Size and time of each when it was read.
    seen: Option<[Option<(u64, SystemTime)>; 2]>,
    dir: Option<PathBuf>,
}

impl Launcher {
    /// The log in use, and the full one it took the place of: a new one knows no start yet.
    const LOGS: [&str; 2] = ["log.log", "log.old.log"];

    fn new() -> Self {
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        Self { logs: roaming.join("rsilauncher").join("logs"), seen: None, dir: None }
    }

    /// The folder of the last start, e.g. `D:\StarCitizen\StarCitizen\LIVE`. The default one while no log knows any.
    fn started(&mut self) -> Option<PathBuf> {
        let logs = Self::LOGS.map(|f| self.logs.join(f));
        let now = logs.each_ref().map(|p| std::fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?))).ok());
        if self.seen.replace(now) != Some(now) {
            self.dir = logs.iter().find_map(|p| last_start(&String::from_utf8_lossy(&std::fs::read(p).ok()?)));
        }
        Some(self.dir.clone().unwrap_or_else(|| r"C:\Program Files\Roberts Space Industries\StarCitizen\LIVE".into()))
    }
}

fn last_start(log: &str) -> Option<PathBuf> {
    let line = log.lines().rev().find(|l| l.contains("Launching Star Citizen "))?;
    // a JSON string: every backslash is doubled
    Some(between(line, " from (", ")\"")?.replace(r"\\", r"\").into())
}

/// Reads what was added to a log since the last time.
#[derive(Default)]
struct Tail {
    path: Option<PathBuf>,
    at: u64,
    /// The beginning of a line that is not finished yet.
    rest: Vec<u8>,
    worn: Worn,
    /// Blueprints since the last look; the caller takes them out.
    finds: Vec<Find>,
    /// Titles of the accepted contracts by their ids.
    titles: HashMap<String, String>,
    /// Contracts completed since the last look; the caller takes them out.
    completed: Vec<String>,
}

impl Tail {
    fn read(&mut self) {
        // opened anew each time: at its next start the game renames the file and begins another one
        let Some(mut file) = self.path.as_ref().and_then(|p| File::open(p).ok()) else { return };
        let len = file.metadata().map_or(0, |m| m.len());
        if len < self.at {
            *self = Self { path: self.path.take(), ..Default::default() };
        }
        // what the log held before the first look is no news
        let live = self.at > 0;
        if len == self.at || file.seek(SeekFrom::Start(self.at)).is_err() {
            return;
        }
        // what an error left unread comes with the next poll
        self.at += file.read_to_end(&mut self.rest).unwrap_or(0) as u64;
        let end = self.rest.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let lines: Vec<u8> = self.rest.drain(..end).collect();
        for l in String::from_utf8_lossy(&lines).lines() {
            self.worn.line(l);
            if let Some((at, name)) = received(l) {
                self.finds.push(Find { at: at.into(), name: name.into(), live });
            } else if let Some((id, title)) = accepted(l) {
                self.titles.insert(id.into(), title);
            } else if let Some(id) = completed(l) {
                let title = self.titles.remove(id).unwrap_or_default();
                if live {
                    self.completed.push(title);
                }
            }
        }
    }
}

/// The player's helmet as the lines so far tell it. The game logs only the player's own items
/// (5.0.4: one name in each of seven logs).
#[derive(Default)]
struct Worn {
    at: Option<Helmet>,
    /// Id of the helmet `at` is about; another one may be picked up meanwhile.
    id: String,
}

impl Worn {
    fn helmet(&self) -> Option<Helmet> {
        self.at
    }

    fn line(&mut self, line: &str) {
        if line.contains("<AttachmentReceived>") {
            let Some((item, port)) = between(line, " Attachment[", "]").zip(between(line, " Port[", "]")) else { return };
            // entity name, class, id
            let mut item = item.split(", ").skip(1);
            let (Some(class), Some(id)) = (item.next(), item.next()) else { return };
            match port {
                // a new body: what it wears is listed right after it
                "Body_ItemPort" => self.put(Helmet::Off, ""),
                // the game's name for an empty head
                "Armor_Helmet" if class == "Default" => {
                    if self.at == Some(Helmet::On) {
                        self.put(Helmet::Off, "");
                    }
                }
                "Armor_Helmet" => self.put(Helmet::On, id),
                // a second helmet on the hip leaves the one on the head
                "helmethook_attach" if self.at != Some(Helmet::On) || self.id == id => self.put(Helmet::Hip, id),
                "weapon_attach_hand_left" | "weapon_attach_hand_right" => {
                    let bare = matches!(self.at, None | Some(Helmet::Off)) && class.contains("helmet");
                    if self.id == id || bare {
                        self.put(Helmet::Hand, id);
                    }
                }
                _ => {}
            }
        } else if line.contains("<StoreItem>") && between(line, "' [", "]").is_some_and(|id| id == self.id) {
            self.put(Helmet::Off, "");
        }
    }

    fn put(&mut self, at: Helmet, id: &str) {
        (self.at, self.id) = (Some(at), id.into());
    }
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &text[text.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the game writes it (5.0.4).
    fn attach(class: &str, id: u32, port: &str) -> String {
        format!("<2026-12-27T09:18:40.631Z> [Notice] <AttachmentReceived> Player[Demo] Attachment[{class}_{id}, {class}, {id}] Status[persistent] Port[{port}] Elapsed[0.402315] [Team_CoreGameplayFeatures][Inventory]\n")
    }
    fn store(class: &str, id: u32) -> String {
        format!("<2026-12-26T19:25:54.854Z> [Notice] <StoreItem> Request[366] store '{class}_{id}' [{id}] by 'Demo' [77] To Inventory[INVALID] Class[{class}] Rank[amt] ItemsCount[4] [Team_CoreGameplayFeatures][Inventory]\n")
    }
    const MINE: &str = "sasu_medium_armor_helmet_01_01_19";

    #[test]
    fn the_helmet_goes_from_head_to_hand_to_hip_and_back() {
        let mut w = Worn::default();
        let mut after = |l: String| {
            w.line(&l);
            w.helmet()
        };
        assert_eq!(after("<x> [Notice] <Something else> Port[Armor_Helmet]".into()), None);
        assert_eq!(after(attach("body_01_noMagicPocket", 1, "Body_ItemPort")), Some(Helmet::Off));
        assert_eq!(after(attach(MINE, 8164, "Armor_Helmet")), Some(Helmet::On));
        assert_eq!(after(attach(MINE, 8164, "weapon_attach_hand_left")), Some(Helmet::Hand));
        assert_eq!(after(attach(MINE, 8164, "helmethook_attach")), Some(Helmet::Hip));
        // a gun in the hand is no helmet
        assert_eq!(after(attach("klwe_pistol_energy_01", 5, "weapon_attach_hand_right")), Some(Helmet::Hip));
        assert_eq!(after(attach(MINE, 8164, "Armor_Helmet")), Some(Helmet::On));
        // someone else's helmet, picked up while one's own stays on
        assert_eq!(after(attach("ksar_armor_light_helmet_01_01_11", 9, "weapon_attach_hand_left")), Some(Helmet::On));
        assert_eq!(after(attach("ksar_armor_light_helmet_01_01_11", 9, "helmethook_attach")), Some(Helmet::On));
        assert_eq!(after(store("ksar_armor_light_helmet_01_01_11", 9)), Some(Helmet::On));
        assert_eq!(after(store(MINE, 8164)), Some(Helmet::Off));
        // the empty head comes as an item of its own
        assert_eq!(after(attach("Default", 9658, "Armor_Helmet")), Some(Helmet::Off));
        assert_eq!(after(attach("ksar_armor_light_helmet_01_01_11", 9, "Armor_Helmet")), Some(Helmet::On));
        assert_eq!(after(attach("Default", 9659, "Armor_Helmet")), Some(Helmet::Off));
        // back from the dead in a hospital gown
        assert_eq!(after(attach(MINE, 8164, "Armor_Helmet")), Some(Helmet::On));
        assert_eq!(after(attach("body_01_noMagicPocket", 2, "Body_ItemPort")), Some(Helmet::Off));
    }

    #[test]
    fn the_log_is_followed_across_half_lines_and_a_new_start() {
        use std::io::Write as _;
        let path = std::env::temp_dir().join(format!("starmfd-gamelog-{}.log", std::process::id()));
        let mut tail = Tail { path: Some(path.clone()), ..Default::default() };
        tail.read();
        assert_eq!(tail.worn.helmet(), None, "no log yet");
        let line = attach(MINE, 8164, "Armor_Helmet");
        let (a, b) = line.split_at(60);
        std::fs::write(&path, a).unwrap();
        tail.read();
        assert_eq!(tail.worn.helmet(), None);
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b.as_bytes()).unwrap();
        tail.read();
        assert_eq!(tail.worn.helmet(), Some(Helmet::On));
        // the game starts again
        std::fs::write(&path, "<x> Log started\n").unwrap();
        tail.read();
        assert_eq!(tail.worn.helmet(), None);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn blueprints_come_from_old_logs_and_the_running_one() {
        use std::io::Write as _;
        let line = |at: &str, text: &str| {
            format!("<{at}> [Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [54] to queue. New queue size: 2, MissionId: [0], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]\n")
        };
        let got = line("2026-12-25T09:09:20.376Z", "Received Blueprint: [IND-S2-B-SHLD] Citadel");
        assert_eq!(received(&got), Some(("2026-12-25T09:09:20.376Z", "[IND-S2-B-SHLD] Citadel")));
        for no in [line("2026-12-25T09:09:20.376Z", "Contract Accepted:  Received"), got.replace("<SHUDEvent_OnNotification> Added", "<UpdateNotificationItem>")] {
            assert_eq!(received(&no), None);
        }

        let root = std::env::temp_dir().join(format!("starmfd-blueprints-{}", std::process::id()));
        for d in ["LIVE/logbackups", "PTU/logbackups", "HOTFIX"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("LIVE/logbackups/Game 1.log"), &got).unwrap();
        std::fs::write(root.join("HOTFIX/Game.log"), line("2026-12-26T00:00:00.000Z", "Received Blueprint: Waveshift")).unwrap();
        std::fs::write(root.join("PTU/logbackups/Game 1.log"), line("2026-12-26T00:00:00.000Z", "Received Blueprint: FR-86")).unwrap();
        let names = |channel: &str, since: &str| old_finds(&root.join(channel), since).into_iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(names("LIVE", ""), ["Waveshift", "[IND-S2-B-SHLD] Citadel"]);
        assert_eq!(names("HOTFIX", ""), ["[IND-S2-B-SHLD] Citadel"], "its own log is followed anyway");
        assert_eq!(names("PTU", ""), ["FR-86"], "a test server is a world of its own");
        assert_eq!(names("LIVE", "2026-12-25T09:09:20.376Z"), ["Waveshift"]);
        assert_eq!(names("LIVE", "9999"), [""; 0], "files older than that are not even opened");

        let path = root.join("LIVE/Game.log");
        std::fs::write(&path, line("2026-12-27T01:00:00.000Z", "Received Blueprint: Agni")).unwrap();
        let mut tail = Tail { path: Some(path.clone()), ..Default::default() };
        tail.read();
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(line("2026-12-27T02:00:00.000Z", "Received Blueprint: Bolt").as_bytes()).unwrap();
        tail.read();
        let got: Vec<_> = tail.finds.iter().map(|f| (f.name.as_str(), f.live)).collect();
        assert_eq!(got, [("Agni", false), ("Bolt", true)]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_completed_contract_is_told_with_its_title() {
        use std::io::Write as _;
        // as the game writes them (5.0.4), the title with the tags of a text mod
        let accept = |id: &str, title: &str| format!("<x> [Notice] <SHUDEvent_OnNotification> Added notification \"Contract Accepted:  {title}: \" [30] to queue. New queue size: 1, MissionId: [{id}], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]\n");
        let end = |id: &str, how: &str| format!("<x> [Notice] <EndMission> Ending mission for player. MissionId[{id}] Player[Demo] PlayerId[7] CompletionType[{how}] Reason[Mission Ended] [Team_MissionFeatures][Missions]\n");
        let path = std::env::temp_dir().join(format!("starmfd-contracts-{}.log", std::process::id()));
        let mut tail = Tail { path: Some(path.clone()), ..Default::default() };
        let old = accept("a", "Old one") + &end("a", "Complete") + &accept("b", "Verified Bounty: Demo Name | Low-Risk <EM4>[BP 0/1]</EM4> <EM4>[+100 Rep]</EM4>") + &accept("c", "Given up");
        std::fs::write(&path, old).unwrap();
        tail.read();
        assert!(tail.completed.is_empty(), "what was done before StarMFD watched is no news");
        let new = end("c", "Abandon") + &end("b", "Complete") + &end("unknown", "Complete");
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(new.as_bytes()).unwrap();
        tail.read();
        assert_eq!(tail.completed, ["Verified Bounty: Demo Name | Low-Risk", ""]);
        std::fs::remove_file(&path).unwrap();
    }

    #[tokio::test]
    async fn what_came_while_nobody_counted_is_made_up_for() {
        let root = std::env::temp_dir().join(format!("starmfd-track-{}", std::process::id()));
        let dir = root.join("PTU");
        std::fs::create_dir_all(&dir).unwrap();
        let line = |name: &str| format!("<2026-12-27T01:00:00.000Z> [Notice] <SHUDEvent_OnNotification> Added notification \"Received Blueprint: {name}: \" [54] to queue.\n");
        std::fs::write(dir.join("Game.log"), line("Agni") + &attach(MINE, 8164, "Armor_Helmet")).unwrap();
        let track = Arc::new(AtomicBool::new(false));
        let mut log = follow(&Handle::current(), Some(dir), String::new(), Arc::clone(&track));
        let long = Duration::from_secs(20);
        tokio::time::timeout(long, log.helmet.changed()).await.expect("the helmet counts all the same").unwrap();
        tokio::time::sleep(POLL * 2).await;
        assert!(log.finds.borrow().is_empty());
        track.store(true, Ordering::Relaxed);
        tokio::time::timeout(long, log.finds.changed()).await.unwrap().unwrap();
        assert_eq!(log.finds.borrow().iter().map(|f| (f.name.as_str(), f.live)).collect::<Vec<_>>(), [("Agni", false)]);
        assert_eq!(*log.helmet.borrow(), Some(Helmet::On));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_channel_is_the_last_started_or_the_chosen_one() {
        let root = std::env::temp_dir().join(format!("starmfd-channels-{}", std::process::id()));
        for d in ["Tech-Preview", "PTU", "LIVE", "HOTFIX", "Other"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        // a folder without the archive is what an old installation left behind
        for d in ["Tech-Preview", "PTU", "LIVE", "Other"] {
            std::fs::write(root.join(d).join("Data.p4k"), "").unwrap();
        }
        let find = |pick: &str| Game::beside(Some(root.join("LIVE")), pick);
        assert_eq!(find("").installed, ["LIVE", "PTU", "TECH-PREVIEW", "OTHER"]);
        let dir = |pick: &str| channel(&find(pick).dir.unwrap());
        assert_eq!([dir(""), dir("PTU"), dir("TECH-PREVIEW"), dir("HOTFIX")], ["LIVE", "PTU", "TECH-PREVIEW", "LIVE"]);
        assert_eq!(Game::beside(None, "PTU"), Game::default());
        assert_eq!([group("LIVE"), group("HOTFIX"), group("PTU"), group("EPTU")], ["LIVE", "LIVE", "PTU", "EPTU"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_files_time_reads_like_the_logs() {
        let at = |s: u64| stamp(SystemTime::UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!((at(0), at(951_782_400), at(1_798_373_615)), ("1970-01-01T00:00:00".into(), "2000-02-29T00:00:00".into(), "2026-12-27T12:13:35".into()));
    }

    #[test]
    fn the_launcher_tells_where_the_game_is() {
        let log = r#"{ "t":"25", "[main][info] ": "[Launcher::launch] Launching Star Citizen PTU from (C:\\Games\\StarCitizen\\PTU)"  },
{ "t":"27", "[main][info] ": "[Launcher::launch] Launching Star Citizen LIVE from (D:\\Star Citizen (x86)\\StarCitizen\\LIVE)"  },
{ "t":"27", "[main][info] ": "something else"  },"#;
        assert_eq!(last_start(log), Some(PathBuf::from(r"D:\Star Citizen (x86)\StarCitizen\LIVE")));
        assert_eq!(last_start("nothing"), None);
    }

    /// The launcher begins a new log once one is full. The game must not get lost over it.
    #[test]
    fn a_full_launcher_log_still_tells_where_the_game_is() {
        let logs = std::env::temp_dir().join(format!("starmfd-launcher-{}", std::process::id()));
        std::fs::create_dir_all(&logs).unwrap();
        let start = |channel: &str| format!("\"[Launcher::launch] Launching Star Citizen {channel} from (D:\\\\SC\\\\{channel})\"\n");
        let mut l = Launcher { logs: logs.clone(), seen: None, dir: None };
        let mut dir = |file: &str, text: String| {
            std::fs::write(logs.join(file), text).unwrap();
            channel(&l.started().unwrap())
        };
        assert_eq!(dir("log.log", start("PTU")), "PTU");
        assert_eq!(dir("log.old.log", start("EPTU") + &start("PTU")), "PTU");
        assert_eq!(dir("log.log", "a new log\n".into()), "PTU", "nothing started since");
        assert_eq!(dir("log.log", start("HOTFIX") + "more\n"), "HOTFIX");
        std::fs::remove_dir_all(&logs).unwrap();
    }

    /// `cargo test real_log -- --ignored --nocapture`: every step the newest log of this PC tells.
    #[test]
    #[ignore]
    fn real_log() {
        let path = Game::find("").dir.unwrap().join("Game.log");
        println!("{}", path.display());
        let (mut w, mut last) = (Worn::default(), None);
        for l in String::from_utf8_lossy(&std::fs::read(path).unwrap()).lines() {
            w.line(l);
            if w.helmet() != last {
                last = w.helmet();
                println!("{} {last:?}", &l[..26]);
            }
        }
        let start = std::time::Instant::now();
        let mut finds = old_finds(&Game::find("").dir.unwrap(), "");
        finds.sort_by(|a, b| a.at.cmp(&b.at));
        println!("{} blueprints in the old logs, {:?}", finds.len(), start.elapsed());
        for f in finds {
            println!("{} {} {}", f.at, f.name, if crate::blueprints::catalogue().find(&f.name).is_some() { "" } else { "(not in the catalogue)" });
        }
        let dir = Game::find("").dir.unwrap();
        let (mut done, mut untitled) = (0, 0);
        let logs = std::fs::read_dir(dir.join("logbackups")).into_iter().flatten().flatten().map(|e| e.path()).chain([dir.join("Game.log")]);
        for log in logs {
            let mut titles = HashMap::new();
            for l in String::from_utf8_lossy(&std::fs::read(log).unwrap()).lines() {
                if let Some((id, title)) = accepted(l) {
                    titles.insert(id.to_string(), title);
                } else if let Some(id) = completed(l) {
                    let title = titles.remove(id).unwrap_or_default();
                    (done, untitled) = (done + 1, untitled + usize::from(title.is_empty()));
                    println!("{} {title}", &l[..26]);
                }
            }
        }
        println!("{done} contracts completed, {untitled} without a title");
    }
}
