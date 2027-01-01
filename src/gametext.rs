//! Tags and lists in the game's own contract texts: which contract gives a blueprint the player
//! lacks, how much reputation, from where to where. The game reads its texts from a `global.ini` in
//! `data\Localization`, the place CIG opened for translations; without one it uses those inside its
//! archive. StarMFD brings no text of the game along: it reads the originals from the player's own
//! `Data.p4k`, adds to them and writes the result only when the player asks for it (⚙).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::blueprints::{catalogue, Catalogue};
use crate::gamedata::{TEXTS, entry, hands_off, lines, texts, unpack};
use crate::i18n::tr;

/// What goes into the texts. The profile keeps the letters of those that are off, so a new one starts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// [BP 2/7] behind the title: the player has two of the seven blueprints it may give.
    pub tags: bool,
    /// [+200 Rep]
    pub rep: bool,
    /// "Area18 to Lorville" in the titles of contracts that lead from one place to another.
    pub route: bool,
    /// Their size and rank without the words around them: "[S direct] [Jr]", "[M]".
    pub short: bool,
    /// [FPS], [Ship] or [PvP] in front of a bounty, and its risk: [HRT].
    pub target: bool,
    /// The blueprints in the description, with those the player has.
    pub list: bool,
    /// Difficulty, cooldown there.
    pub details: bool,
    /// [SHLD S2 B IND] in front of a ship component's name.
    pub parts: bool,
}

impl Options {
    /// Letter, name and explanation of each, and where it is.
    #[allow(clippy::type_complexity)]
    pub const ALL: [(char, &'static str, &'static str, fn(&mut Options) -> &mut bool); 8] = [
        ('b', "Blueprints in the title", "[BP 2/7]: you have two of the seven; [~BP 2/7]: not every time", |o| &mut o.tags),
        ('r', "Reputation in the title", "[+200 Rep]", |o| &mut o.rep),
        ('w', "Route in the title", "Area18 to Lorville", |o| &mut o.route),
        ('s', "Shorter freight titles", "[S direct] [Jr]; direct: only one stop", |o| &mut o.short),
        ('t', "Target and risk in bounty titles", "[Ship] [HRT], [FPS], [PvP]", |o| &mut o.target),
        ('l', "Blueprint list in the description", "with those you have", |o| &mut o.list),
        ('d', "Contract details in the description", "difficulty, cooldown", |o| &mut o.details),
        ('c', "Tags on ship components", "[SHLD S2 B IND] Citadel", |o| &mut o.parts),
    ];

    pub fn from_text(text: &str) -> Self {
        let mut o = Self { tags: false, rep: false, route: false, short: false, target: false, list: false, details: false, parts: false };
        for (letter, _, _, at) in Self::ALL {
            *at(&mut o) = text.contains(letter);
        }
        o
    }

    pub fn without(off: &str) -> Self {
        Self::from_text(&Self::ALL.iter().map(|x| x.0).filter(|l| !off.contains(*l)).collect::<String>())
    }

    pub fn off(self) -> String {
        let on = self.to_text();
        Self::ALL.iter().map(|x| x.0).filter(|l| !on.contains(*l)).collect()
    }

    fn to_text(mut self) -> String {
        Self::ALL.iter().filter(|(_, _, _, at)| *at(&mut self)).map(|x| x.0).collect()
    }

    fn titles(&self) -> bool {
        self.tags || self.rep || self.route || self.short || self.target
    }

    fn bodies(&self) -> bool {
        self.list || self.details
    }
}

impl Default for Options {
    fn default() -> Self {
        Self::without("")
    }
}

// ---- what is known about the contracts ----

/// The contracts behind one text; many share theirs. Ranges are "14-25", empty where unknown.
#[derive(Default)]
struct Facts {
    gives: Vec<usize>,
    rep: &'static str,
    /// Title: they always give a blueprint.
    sure: bool,
    /// Title: where the contract starts and ends (`route`).
    ends: &'static str,
    /// Title: "haul" when the game lists all of its contracts under "Hauling"; "fps", "ship" or "pvp" for bounties.
    kind: &'static str,
    /// Title: rank of a haul, risk of a bounty (`gamedata::catalogue`).
    more: &'static str,
    /// Title: ... and they are the first ones a client offers.
    first: bool,
    /// In minutes.
    wait: &'static str,
    /// Four of them, 1 to 7 (`body`).
    levels: Vec<&'static str>,
}

impl Facts {
    /// Nothing where easy and hard contracts share the text: "500-16000" tells nobody anything.
    fn reputation(&self) -> Option<&'static str> {
        ends_of(self.rep).filter(|(low, high)| *high <= low * 4.0).map(|_| self.rep)
    }
}

/// The two ends of "14-25", or twice the same of "14".
fn ends_of(range: &str) -> Option<(f64, f64)> {
    let (low, high) = range.split_once('-').unwrap_or((range, range));
    Some((low.parse().ok()?, high.parse().ok()?))
}

/// Both by text key in small letters.
#[derive(Default)]
struct Table {
    titles: HashMap<&'static str, Facts>,
    bodies: HashMap<&'static str, Facts>,
    /// The tag of each component, by the key of its name.
    parts: HashMap<&'static str, String>,
}

impl Table {
    /// The lines P, T, D and I of the catalogue (`gamedata::catalogue`).
    fn read(c: &Catalogue) -> Self {
        let mut pools: Vec<Vec<usize>> = Vec::new();
        let mut t = Self::default();
        let pool = |pools: &[Vec<usize>], n: &str| n.parse::<usize>().ok().and_then(|n| pools.get(n).cloned()).unwrap_or_default();
        for line in c.text.lines() {
            match line.split('\t').collect::<Vec<&'static str>>()[..] {
                ["P", list] => pools.push(list.split(',').filter_map(|n| n.parse().ok()).filter(|n| *n < c.blueprints.len()).collect()),
                ["T", key, bp, rep, p, ends, ref kind @ ..] => {
                    // "…_intro_title": the first contract of a client
                    let first = key.split('_').any(|w| w == "intro");
                    t.titles.insert(key, Facts { gives: pool(&pools, p), rep, sure: bp == "1", ends, kind: kind.first().copied().unwrap_or_default(), more: kind.get(1).copied().unwrap_or_default(), first, ..Default::default() });
                }
                ["I", key, kind, size, grade, class] => {
                    let size = if size.is_empty() { String::new() } else { format!("S{size}") };
                    let class = CLASSES.iter().find(|c| c.0 == class).map_or("", |c| c.1);
                    // the parts without a class have no real grade either
                    let grade = if class.is_empty() { "" } else { grade };
                    let words: Vec<&str> = [kind, &size, grade, class].into_iter().filter(|w| !w.is_empty()).collect();
                    t.parts.insert(key, format!("[{}]", words.join(" ")));
                }
                ["D", key, p, rep, wait, levels] => drop(t.bodies.insert(key, Facts { gives: pool(&pools, p), rep, wait, levels: levels.split(',').filter(|w| !w.is_empty()).collect(), ..Default::default() })),
                _ => {}
            }
        }
        t
    }
}

// ---- the texts ----

/// The new `global.ini`: the game's originals with our contract texts in them. Whatever another program
/// put into the file that was there is gone.
fn compose(stock: &[u8], c: &Catalogue, o: Options, marks: &[bool]) -> Vec<u8> {
    let originals = texts(stock);
    let table = Table::read(c);
    let mut new: HashMap<&str, String> = HashMap::new();
    if o.titles() {
        for (key, facts) in &table.titles {
            if let Some(text) = originals.get(*key) {
                new.insert(key, title(text, facts, o, marks));
            }
        }
    }
    if o.short {
        for (key, text) in originals.iter().filter(|(k, _)| k.starts_with("haulcargo_cargograde_") || k.starts_with("haulcargo_cargoscale_")) {
            if let Some(short) = size(text.trim()) {
                new.insert(key, short.into());
            }
        }
    }
    if o.parts {
        for (key, tag) in &table.parts {
            if let Some(name) = originals.get(*key) {
                new.insert(key, format!("{tag} {}", name.trim()));
            }
        }
    }
    // what the game fills in for the rank and the risk
    for (on, keys, words) in [(o.short, "repstanding_transportguild_rank", &RANKS[..]), (o.target, "hurston_danger_", &RISKS[..])] {
        for (key, text) in originals.iter().filter(|(k, _)| on && k.starts_with(keys)) {
            if let Some((_, short)) = words.iter().find(|w| w.0 == text.trim()) {
                new.insert(key, short.to_string());
            }
        }
    }
    if o.bodies() {
        for (key, facts) in &table.bodies {
            // a text that some contract uses as its title stays one
            if let Some(text) = originals.get(*key).filter(|_| !table.titles.contains_key(key)) {
                new.insert(key, body(text, facts, c, o, marks));
            }
        }
    }

    let mut out = Vec::with_capacity(stock.len() + stock.len() / 8);
    out.extend_from_slice(b"\xef\xbb\xbf");
    for line in lines(stock).map(|l| l.strip_prefix(b"\xef\xbb\xbf").unwrap_or(l)) {
        match entry(line).and_then(|(key, _)| new.get(key.as_str())) {
            Some(text) => {
                out.extend_from_slice(&line[..=line.iter().position(|b| *b == b'=').unwrap_or(0)]);
                out.extend_from_slice(text.as_bytes());
            }
            None => out.extend_from_slice(line),
        }
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// "1200" as "1,200", "14-25" with a longer dash.
fn number(range: &str) -> String {
    let one = |n: &str| match n.len() {
        4.. => format!("{},{}", &n[..n.len() - 3], &n[n.len() - 3..]),
        _ => n.to_string(),
    };
    range.split('-').map(one).collect::<Vec<_>>().join("–")
}

/// The letters for the size a text begins with.
fn size(text: &str) -> Option<&'static str> {
    // the longer ones first
    let sizes = [("Extra Small", "XS"), ("Extra Large", "XL"), ("Small", "S"), ("Medium", "M"), ("Large", "L")];
    sizes.iter().find(|(word, _)| text.strip_prefix(word).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))).map(|x| x.1)
}

/// The classes of components and their short forms.
const CLASSES: [(&str, &str); 5] = [("Military", "MIL"), ("Civilian", "CIV"), ("Industrial", "IND"), ("Stealth", "STH"), ("Competition", "CMP")];
const RANK: &str = "~mission(ReputationRank)";
const DANGER: &str = "~mission(Danger)";
/// The ranks of a hauler in the game's words, from the lowest.
const RANKS: [(&str, &str); 7] = [("Trainee", "Trn"), ("Rookie", "Rook"), ("Junior", "Jr"), ("Member", "Mem"), ("Experienced", "Exp"), ("Senior", "Sr"), ("Master", "Mas")];
const RISKS: [(&str, &str); 6] = [
    ("Very Low-Risk Target", "VLRT"),
    ("Low-Risk Target", "LRT"),
    ("Moderate-Risk Target", "MRT"),
    ("Very High-Risk Target", "VHRT"),
    ("High-Risk Target", "HRT"),
    ("Extreme-Risk Target", "ERT"),
];
/// The same at the end of some titles of the Bounty Hunters Guild.
const GUILD: [(&str, &str); 3] = [("Very-High Risk", "VHRT"), ("High Risk", "HRT"), ("Extreme Risk", "ERT")];
const SIZE: &str = "~mission(CargoGradeToken)";

fn title(original: &str, f: &Facts, o: Options, marks: &[bool]) -> String {
    let tag = |text: &str| format!("<EM4>[{text}]</EM4>");
    let mut s = original.trim_end().to_string();
    let route = route(f.ends).filter(|_| o.route);
    // one start and one end
    let direct = if f.ends.is_empty() { s.contains("Direct") } else { !f.ends.contains([',', '+']) };
    let way = if s.contains("Circuit") { " round trip" } else if direct { " direct" } else { "" };
    let rank = f.more.parse().ok().and_then(|n: usize| RANKS.get(n)).map_or("", |r| r.1);
    let short = if !o.short {
        None
    } else if s.contains(RANK) && s.contains(SIZE) {
        Some((format!("{SIZE}{way}"), RANK))
    } else if f.kind != "haul" {
        None
    } else if let Some(size) = size(&s) {
        // "Medium Supply Delivery to Planet"
        Some((format!("{size}{way}"), rank))
    } else {
        // no size: the title tells what is special about it
        f.first.then(|| (format!("First contract{}", if direct { ", direct" } else { "" }), rank))
    };
    if let Some((size, rank)) = short {
        let rank = if rank.is_empty() { String::new() } else { format!(" {}", tag(rank)) };
        // the game lists them under "Hauling"; the word is only there so that a title is left without a route
        s = format!("{}{rank} {}", tag(&size), route.as_deref().unwrap_or("Haul"));
    } else if let Some(route) = route.filter(|_| !s.contains("~mission(Location") && !s.contains("~mission(Destination")) {
        // a title that names a place itself needs none
        let _ = write!(s, " - {route}");
    }
    if let Some(target) = [("fps", "FPS"), ("ship", "Ship"), ("pvp", "PvP")].iter().find(|x| o.target && x.0 == f.kind) {
        let mut risk = if f.more == "~" { DANGER } else { f.more };
        if !risk.is_empty() {
            s = s.replace(&format!(" | {DANGER}"), "");
        }
        // where the title tells it itself, "(HRT)" or "| High Risk", it moves to the front
        for (words, short) in RISKS.iter().map(|r| (format!(" ({})", r.1), r.1)).chain(GUILD.iter().map(|g| (format!(" | {}", g.0), g.1))) {
            if let Some(rest) = s.strip_suffix(&words) {
                (s, risk) = (rest.to_string(), short);
                break;
            }
        }
        let risk = if risk.is_empty() { String::new() } else { format!(" {}", tag(risk)) };
        s = format!("{}{risk} {s}", tag(target.1));
    }
    if o.tags && !f.gives.is_empty() {
        // "~": not every contract with this title gives one. The game reads "~word(" as a token, so no bracket may follow
        let _ = write!(s, " <EM4>[{}BP {}/{}]</EM4>", if f.sure { "" } else { "~" }, have(f, marks), f.gives.len());
    }
    if let Some(rep) = f.reputation().filter(|_| o.rep) {
        let _ = write!(s, " <EM4>[+{} Rep]</EM4>", number(rep));
    }
    s
}

fn have(f: &Facts, marks: &[bool]) -> usize {
    f.gives.iter().filter(|i| marks[**i]).count()
}

fn body(original: &str, f: &Facts, c: &Catalogue, o: Options, marks: &[bool]) -> String {
    // the file writes a line break as these two characters
    const BR: &str = "\\n";
    let mut s = original.trim_end().to_string();
    if o.list && !f.gives.is_empty() {
        let _ = write!(s, "{BR}{BR}<EM3>ONE OF THESE BLUEPRINTS, YOU HAVE {} OF {}</EM3>", have(f, marks), f.gives.len());
        // what is still missing leads
        for has in [false, true] {
            for i in f.gives.iter().filter(|i| marks[**i] == has) {
                let _ = write!(s, "{BR}- {}{}", c.blueprints[*i].name, if has { " <EM4>(yours)</EM4>" } else { "" });
            }
        }
    }
    if o.details {
        let mut rows: Vec<(&str, String)> = Vec::new();
        // our words for CIG's mechanicalSkill, mentalLoad (6: hardly alone, 7: not alone), riskOfLoss, gameKnowledge
        let levels = ["Combat", "Workload", "Danger", "Experience"].iter().zip(&f.levels).filter(|(_, l)| ends_of(l).is_some_and(|(low, high)| high - low < 2.0));
        let levels: Vec<String> = levels.map(|(name, l)| format!("{name} {}", number(l))).collect();
        if !levels.is_empty() {
            rows.push(("Difficulty (1-7)", levels.join(", ")));
        }
        match f.wait.split_once('-') {
            // some of the contracts with this text have none
            Some(("0", most)) => rows.push(("Cooldown", format!("up to {}", duration(most)))),
            Some((least, most)) => rows.push(("Cooldown", format!("{} to {}", duration(least), duration(most)))),
            None if !f.wait.is_empty() => rows.push(("Cooldown", duration(f.wait))),
            None => {}
        }
        if let Some(rep) = f.reputation() {
            rows.push(("Reputation", number(rep)));
        }
        if !rows.is_empty() {
            let _ = write!(s, "{BR}{BR}<EM3>CONTRACT DETAILS</EM3>");
            for (name, value) in rows {
                let _ = write!(s, "{BR}<EM4>{name}:</EM4> {value}");
            }
        }
    }
    s
}

fn duration(minutes: &str) -> String {
    let n: u32 = minutes.parse().unwrap_or(0);
    [(n / 1_440, "d"), (n / 60 % 24, "h"), (n % 60, "min")].into_iter().filter(|x| x.0 > 0).map(|(n, unit)| format!("{n} {unit}")).collect::<Vec<_>>().join(" ")
}

/// "Area18 to Lorville", "Area18 to Lorville +2", from the names under which the contract registers its
/// places: `Location>Destination,Destination1,Destination2`. The game fills them in; "|Name" is the
/// short form its own texts use.
fn route(ends: &str) -> Option<String> {
    let side = |names: &str| {
        let (names, open) = names.strip_suffix('+').map_or((names, false), |n| (n, true));
        let (first, others) = (names.split(',').next()?, names.split(',').count() - 1);
        let more = if open { " and more".to_string() } else if others > 0 { format!(" +{others}") } else { String::new() };
        (!first.is_empty()).then(|| format!("~mission({first}|Name){more}"))
    };
    let (from, to) = ends.split_once('>')?;
    Some(format!("{} to {}", side(from)?, side(to)?))
}

// ---- the game's files ----

/// The game's folder, and ours, where the player's own file is kept: one of each for every channel.
#[derive(Clone)]
pub struct Place {
    /// The channel, e.g. `…\StarCitizen\LIVE`.
    pub game: PathBuf,
    pub keep: PathBuf,
}

/// What we remember about the file we wrote.
#[derive(Default, Clone, PartialEq)]
struct Note {
    /// Fingerprints of our file; two while a new one takes the place of the old one.
    ours: Vec<u64>,
    /// Size of the archive it was made from; every patch changes it.
    archive: String,
    /// Options and blueprints it was made with.
    made_with: u64,
}

/// How the game's texts stand.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// The file there, if any, is not ours.
    Untouched,
    /// Ours is in place. `made_with` as `fingerprint` tells it; `patched`: the game is newer.
    Written { made_with: u64, patched: bool },
}

/// FNV-1a: stays the same from one version of StarMFD to the next, unlike the standard hasher.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Raise it when `title` or `body` write something else, so the player is asked to write again.
const RULES: u8 = 6;

/// Tells whether the texts would come out the same.
pub fn fingerprint(c: &Catalogue, o: Options, marks: &[bool]) -> u64 {
    let mut b = o.to_text().into_bytes();
    b.push(RULES);
    b.extend(marks.iter().map(|m| *m as u8));
    b.extend(c.version.bytes());
    hash(&b)
}

impl Place {
    /// `keep`: our folder for all channels.
    fn new(game: PathBuf, keep: &std::path::Path) -> Self {
        Self { keep: keep.join(crate::gamelog::channel(&game)), game }
    }

    fn target(&self) -> PathBuf {
        self.game.join("data").join("Localization").join("english").join("global.ini")
    }

    fn archive(&self) -> PathBuf {
        self.game.join("Data.p4k")
    }

    /// The file as it was without StarMFD.
    fn before(&self) -> PathBuf {
        self.keep.join("global.before.ini")
    }

    fn stamp(&self) -> String {
        // not its time: the launcher may touch the file without a patch
        fs::metadata(self.archive()).map_or_else(|_| String::new(), |m| m.len().to_string())
    }

    fn note(&self) -> Note {
        let text = fs::read_to_string(self.keep.join("written.txt")).unwrap_or_default();
        let mut l = text.lines();
        let mut next = || l.next().unwrap_or_default();
        // the game's folder at that time. It may have moved since, so only the fingerprints count
        next();
        Note { ours: next().split(' ').filter_map(|h| h.parse().ok()).collect(), archive: next().into(), made_with: next().parse().unwrap_or(0) }
    }

    fn set_note(&self, n: &Note) -> std::io::Result<()> {
        let ours = n.ours.iter().map(u64::to_string).collect::<Vec<_>>().join(" ");
        fs::write(self.keep.join("written.txt"), format!("{}\n{ours}\n{}\n{}\n", self.game.to_string_lossy(), n.archive, n.made_with))
    }

    /// Whether we wrote this file. The player may have made one channel's folder into another's (LIVE renamed
    /// to PTU, or copied): then the note of the other one knows it, and is taken over with the player's file.
    fn is_ours(&self, file: &[u8]) -> bool {
        let hash = hash(file);
        let knows = |p: &Self| p.note().ours.contains(&hash);
        let others = || self.keep.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten();
        knows(self) || others().map(|e| Self { keep: e.path(), ..self.clone() }).find(knows).is_some_and(|other| self.take_over(&other).is_ok())
    }

    fn take_over(&self, other: &Self) -> std::io::Result<()> {
        fs::create_dir_all(&self.keep)?;
        if other.before().exists() {
            fs::copy(other.before(), self.before())?;
        } else if self.before().exists() {
            fs::remove_file(self.before())?;
        }
        // last: from here on the file counts as ours
        self.set_note(&other.note())
    }

    pub fn status(&self) -> Status {
        match fs::read(self.target()) {
            Ok(now) if self.is_ours(&now) => {
                let note = self.note();
                Status::Written { made_with: note.made_with, patched: note.archive != self.stamp() }
            }
            _ => Status::Untouched,
        }
    }

    /// Writes the texts. The player's own file is put aside first; ours takes its place in one step.
    pub fn write(&self, c: &Catalogue, o: Options, marks: &[bool]) -> Result<(), String> {
        hands_off()?;
        let (_, language) = self.language()?;
        if let Some(other) = language.as_deref().filter(|l| !l.eq_ignore_ascii_case("english")) {
            return Err(format!("{} (g_language = {other})", tr("Only the English texts of the game can be changed")));
        }
        let stock = unpack(&self.archive(), TEXTS)?;
        let target = self.target();
        let io = |e: std::io::Error| format!("{}: {e}", tr("The game's folder cannot be written"));
        let keep = |e: std::io::Error| format!("{}: {e}", self.keep.display());
        let now = match fs::read(&target) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io(e)),
        };
        fs::create_dir_all(&self.keep).map_err(keep)?;
        let ours = now.as_ref().is_some_and(|b| self.is_ours(b));
        let mut note = self.note();
        let before = self.before();
        if !ours {
            // the file is somebody else's, or there is none: that is what "restore" brings back
            match &now {
                Some(b) => fs::write(&before, b).map_err(keep)?,
                None if before.exists() => fs::remove_file(&before).map_err(keep)?,
                None => {}
            }
            note.ours.clear();
        }
        let new = compose(&stock, c, o, marks);
        fs::create_dir_all(target.parent().unwrap_or(&self.game)).map_err(io)?;
        let fresh = target.with_extension("ini.starmfd");
        fs::write(&fresh, &new).map_err(io)?;
        // the note goes first and knows both: whatever happens now, our file is not taken for the player's
        note.ours.push(hash(&new));
        note.ours = note.ours.split_off(note.ours.len().saturating_sub(2));
        (note.archive, note.made_with) = (self.stamp(), fingerprint(c, o, marks));
        self.set_note(&note).map_err(keep)?;
        if let Err(e) = fs::rename(&fresh, &target) {
            let _ = fs::remove_file(&fresh);
            return Err(io(e));
        }
        // without this line the game does not look for the file. Looked at anew, and only added to: the
        // player may have changed theirs meanwhile
        if let (cfg, None) = self.language()? {
            let gap = if cfg.is_empty() || cfg.ends_with('\n') { "" } else { "\r\n" };
            let file = fs::OpenOptions::new().append(true).create(true).open(self.game.join("user.cfg"));
            file.and_then(|mut f| f.write_all(format!("{gap}g_language = english\r\n").as_bytes())).map_err(io)?;
        }
        Ok(())
    }

    /// The game's `user.cfg` and the language it sets.
    fn language(&self) -> Result<(String, Option<String>), String> {
        let cfg = match fs::read(self.game.join("user.cfg")) {
            Ok(b) => String::from_utf8(b).map_err(|_| "user.cfg: not UTF-8".to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("user.cfg: {e}")),
        };
        // some editors put a mark in front, and the first line may be the one that counts
        let set = cfg.trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim().eq_ignore_ascii_case("g_language")).last();
        let language = set.map(|(_, v)| v.trim().trim_matches('"').to_string());
        Ok((cfg, language))
    }

    /// Brings back what was there before StarMFD: the player's file, or none.
    pub fn restore(&self) -> Result<(), String> {
        hands_off()?;
        let io = |e: std::io::Error| format!("{}: {e}", tr("The game's folder cannot be written"));
        if self.status() == Status::Untouched {
            return Err(tr("Another program has changed the file since, so it stays as it is").into());
        }
        let (target, before) = (self.target(), self.before());
        if before.exists() {
            let fresh = target.with_extension("ini.starmfd");
            fs::copy(&before, &fresh).and_then(|_| fs::rename(&fresh, &target)).map_err(io)?;
        } else {
            fs::remove_file(&target).map_err(io)?;
        }
        // the copy stays: it does no harm, and it is the player's
        let _ = fs::remove_file(self.keep.join("written.txt"));
        Ok(())
    }
}

// ---- for the settings ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Look,
    Write(Options),
    /// Writes again, only where ours are in the game: another program may have put its own there meanwhile.
    Renew(Options),
    Restore,
}

#[derive(Clone, Default)]
pub struct Now {
    pub busy: bool,
    /// `None` until the first look, or without a game.
    pub status: Option<Status>,
    /// The game's folder.
    pub game: Option<PathBuf>,
    /// How the last job went: what it did, or why it failed.
    pub result: Option<Result<&'static str, String>>,
    /// The folder all of this is about, whether the game is there or not.
    pub about: Option<PathBuf>,
}

/// Does the work in the background and holds how things stand.
#[derive(Clone)]
pub struct Texts {
    now: Arc<Mutex<Now>>,
    keep: Option<PathBuf>,
}

impl Texts {
    /// `keep`: a folder of our own.
    pub fn new(keep: Option<PathBuf>) -> Self {
        Self { now: Default::default(), keep }
    }

    pub fn now(&self) -> Now {
        self.now.lock().unwrap().clone()
    }

    /// The folder of the last job.
    pub fn about(&self) -> Option<PathBuf> {
        self.now.lock().unwrap().about.clone()
    }

    /// Puts something there to look at.
    #[cfg(test)]
    pub fn show(&self, now: Now) {
        *self.now.lock().unwrap() = now;
    }

    /// `game`: folder of the channel. `marks`: one for each blueprint of the present catalogue.
    pub fn start(&self, job: Job, game: Option<PathBuf>, marks: Vec<bool>, done: impl FnOnce() + Send + 'static) {
        let Some(keep) = self.keep.clone() else { return };
        // the marks fit only this one
        let c = catalogue();
        {
            let mut now = self.now.lock().unwrap();
            if now.about != game {
                // another channel: a job for the old one ends without a word
                *now = Now { about: game.clone(), ..Default::default() };
            } else if now.busy {
                return;
            }
            now.busy = true;
        }
        let now = Arc::clone(&self.now);
        std::thread::spawn(move || {
            let place = game.clone().filter(|d| d.join("Data.p4k").exists()).map(|game| Place::new(game, &keep));
            let result = match (job, &place) {
                (Job::Look, _) => None,
                (_, None) => Some(Err(tr("No game found").to_string())),
                (Job::Renew(_), Some(p)) if p.status() == Status::Untouched => None,
                // all refuse by themselves while the game runs (`hands_off`)
                (Job::Write(o) | Job::Renew(o), Some(p)) => Some(p.write(c, o, &marks).map(|()| "Written. The game shows it after its next start.")),
                (Job::Restore, Some(p)) => Some(p.restore().map(|()| "Restored. The game shows it after its next start.")),
            };
            let status = place.as_ref().map(Place::status);
            let mut now = now.lock().unwrap();
            if now.about != game {
                return;
            }
            now.busy = false;
            now.status = status;
            now.game = place.map(|p| p.game);
            if result.is_some() {
                now.result = result;
            }
            drop(now);
            done();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = "brwstldc";

    /// The sample with what the game would tell about the texts of `stock`.
    fn sample() -> &'static Catalogue {
        let c = Catalogue::sample();
        let line = |names: &[&str]| names.iter().map(|n| c.find(n).unwrap().to_string()).collect::<Vec<_>>().join(",");
        Catalogue::read(format!(
            "{}\nP\t{}\nP\t{}\n\
             T\tfreight_title\t?\t500-1200\t0\tLocation>Destination\n\
             T\tsalvage_title\t?\t75\t1\t\n\
             D\tsalvage_desc\t1\t75\t0-45\t2,1,3,1-2\n\
             I\titem_shield\tSHLD\t2\tB\tIndustrial\n\
             I\titem_radar\tRADR\t\tB\tIndustrial\n\
             I\titem_emp\tEMP\t4\tA\t",
            c.shared(),
            line(&["Larkspur Bulwark", "Tern Lantern"]),
            line(&DRILLS),
        ))
    }

    const DRILLS: [&str; 5] = ["Bramble Drill", "Bramble Focus Module", "Cinder Salvage Head", "Cinder Scraper Module", "Fathom Rock Gadget"];

    fn marks(names: &[&str]) -> Vec<bool> {
        let c = Catalogue::sample();
        let mut m = vec![false; c.blueprints.len()];
        names.iter().for_each(|n| m[c.find(n).unwrap()] = true);
        m
    }

    /// A few of the game's lines, in its format.
    fn stock() -> Vec<u8> {
        "\u{feff}Freight_title=~mission(ReputationRank) Rank - Direct ~mission(CargoGradeToken) Cargo Haul\r\n\
         HaulCargo_CargoGrade_ExtraSmall=Extra Small\r\n\
         Freight_desc=Bring it from ~mission(Location|Address) to ~mission(Destination|Address).\r\n\
         Salvage_Title=Salvager Needed (Small Supply)\r\n\
         Salvage_Desc,P=Hello\\nthere. \r\n\
         ui_hello=Hello\r\n"
            .as_bytes()
            .to_vec()
    }

    fn get(file: &[u8], key: &str) -> String {
        lines(file).filter_map(entry).find(|(k, _)| k == key).map(|(_, v)| String::from_utf8_lossy(v).into_owned()).unwrap()
    }

    #[test]
    fn titles_and_descriptions_get_what_is_switched_on() {
        let c = sample();
        let out = compose(&stock(), c, Options::from_text(ALL), &marks(&DRILLS[..4]));
        assert!(out.starts_with(b"\xef\xbb\xbfFreight"));
        let haul = "<EM4>[~mission(CargoGradeToken) direct]</EM4> <EM4>[~mission(ReputationRank)]</EM4> ~mission(Location|Name) to ~mission(Destination|Name) <EM4>[~BP 0/2]</EM4> <EM4>[+500–1,200 Rep]</EM4>";
        assert_eq!(get(&out, "freight_title"), haul);
        assert_eq!(get(&out, "haulcargo_cargograde_extrasmall"), "XS");
        let title = "salvage_title";
        assert_eq!(get(&out, title), "Salvager Needed (Small Supply) <EM4>[~BP 4/5]</EM4> <EM4>[+75 Rep]</EM4>");
        let body = get(&out, "salvage_desc");
        assert!(body.starts_with("Hello\\nthere.\\n\\n<EM3>ONE OF THESE BLUEPRINTS, YOU HAVE 4 OF 5</EM3>\\n- Fathom Rock Gadget\\n- Bramble Drill <EM4>(yours)</EM4>"), "{body}");
        let details = "\\n\\n<EM3>CONTRACT DETAILS</EM3>\\n<EM4>Difficulty (1-7):</EM4> Combat 2, Workload 1, Danger 3, Experience 1–2\\n<EM4>Cooldown:</EM4> up to 45 min\\n<EM4>Reputation:</EM4> 75";
        assert!(body.ends_with(details), "{body}");
        assert!(!body.contains('\n') && String::from_utf8_lossy(&out).contains("Salvage_Desc,P="), "the key keeps its mark");
        assert_eq!(get(&out, "ui_hello"), "Hello");
        // all five
        let out = compose(&stock(), c, Options::from_text("b"), &marks(&DRILLS));
        assert_eq!(get(&out, title), "Salvager Needed (Small Supply) <EM4>[~BP 5/5]</EM4>");
        assert_eq!(get(&out, "salvage_desc"), "Hello\\nthere. ");
        // nothing on: nothing changes
        assert_eq!(compose(&stock(), c, Options::from_text(""), &marks(&[])), stock());
    }

    #[test]
    fn hauls_that_tell_their_size_in_words_get_short_too() {
        let of = |text: &str, ends: &'static str, kind, more, first| title(text, &Facts { ends, kind, more, first, ..Default::default() }, Options::from_text("ws"), &[]).replace("<EM4>", "").replace("</EM4>", "");
        let to = "~mission(Location|Name) to ~mission(Destination|Name)";
        assert_eq!(of("Medium Mining Supplies Delivery Off-World", "Location>Destination", "haul", "0", false), format!("[M direct] [Trn] {to}"));
        assert_eq!(of("Large Multi-Delivery Supply Run ", "Location>Destination,Destination1,Destination2", "haul", "", false), format!("[L] {to} +2"));
        assert_eq!(of("Opportunity for Independent Cargo Hauler", "Location>Destination", "haul", "0", true), format!("[First contract, direct] [Trn] {to}"));
        assert_eq!((of("Medium Supply Delivery", "", "haul", "9", false), of("Trial Run", "", "haul", "3", true)), ("[M] Haul".into(), "[First contract] [Mem] Haul".into()), "without a route");
        // what is special about it stays, and so do contracts that are no hauls
        assert_eq!(of("Cargo Transfer from Shuttered Facility", "Location>Destination", "haul", "1", false), format!("Cargo Transfer from Shuttered Facility - {to}"));
        assert_eq!(of("Small Box Delivery", "Location>Destination", "", "", false), format!("Small Box Delivery - {to}"));
        assert_eq!((size("Extra Small"), size("Smaller things"), size("Large")), (Some("XS"), None, Some("L")));
    }

    #[test]
    fn spans_that_tell_nothing_are_left_out() {
        let c = sample();
        let text = |rep, levels: &[&'static str]| {
            let f = Facts { rep, levels: levels.to_vec(), ..Default::default() };
            (title("T", &f, Options::from_text("r"), &[]), body("B", &f, c, Options::from_text("d"), &[]))
        };
        assert_eq!(text("500-16000", &["2-7", "2-7", "2-7", "2-7"]), ("T".into(), "B".into()));
        let (t, b) = text("100-400", &["3", "2-5", "4-5", "3"]);
        assert_eq!(t, "T <EM4>[+100–400 Rep]</EM4>");
        assert!(b.contains("</EM4> Combat 3, Danger 4–5, Experience 3\\n") && b.ends_with("100–400"), "{b}");
        assert_eq!(text("", &[]).0, "T");
    }

    #[test]
    fn a_bounty_tells_its_target_and_risk() {
        let of = |text: &str, kind, more, on: &str| title(text, &Facts { kind, more, rep: "50", ..Default::default() }, Options::from_text(on), &[]).replace("<EM4>", "").replace("</EM4>", "");
        assert_eq!(of("Wanted: X (HRT)", "ship", "", "tr"), "[Ship] [HRT] Wanted: X [+50 Rep]");
        assert_eq!(of("Wanted: X (VHRT)", "ship", "LRT", "t"), "[Ship] [VHRT] Wanted: X", "the title knows best");
        assert_eq!(of("Reclusive Bounty: X | Very-High Risk", "ship", "", "t"), "[Ship] [VHRT] Reclusive Bounty: X");
        assert_eq!(of("Reclusive Bounty: X | High Risk", "ship", "", "t"), "[Ship] [HRT] Reclusive Bounty: X");
        assert_eq!(of("Verified Bounty: X | ~mission(Danger)", "ship", "~", "t"), "[Ship] [~mission(Danger)] Verified Bounty: X");
        assert_eq!(of("Verified Bounty: X | ~mission(Danger)", "ship", "ERT", "t"), "[Ship] [ERT] Verified Bounty: X");
        assert_eq!(of("Deadbeat", "fps", "LRT", "t"), "[FPS] [LRT] Deadbeat");
        assert_eq!((of("Apprehend", "pvp", "", "t"), of("Apprehend (HRT)", "ship", "HRT", ""), of("Trial", "haul", "", "t")), ("[PvP] Apprehend".into(), "Apprehend (HRT)".into(), "Trial".into()));
        let stock = b"hurston_danger_007=High-Risk Target\r\nRepStanding_TransportGuild_Rank2=Junior\r\n";
        let out = |on: &str| { let f = compose(stock, sample(), Options::from_text(on), &marks(&[])); (get(&f, "hurston_danger_007"), get(&f, "repstanding_transportguild_rank2")) };
        assert_eq!([out("t"), out("s")], [("HRT".into(), "Junior".into()), ("High-Risk Target".into(), "Jr".into())]);
    }

    #[test]
    fn components_get_a_tag_that_the_log_reader_takes_off() {
        let stock = b"Item_Shield=Sample Wall\r\nitem_radar,P=Sample Eye\r\nitem_emp=Sample Burst\r\nitem_other=Sample Chair\r\n";
        let name = |on: &str, key: &str| get(&compose(stock, sample(), Options::from_text(on), &marks(&[])), key);
        assert_eq!(["item_shield", "item_radar", "item_emp", "item_other"].map(|k| name("c", k)), ["[SHLD S2 B IND] Sample Wall", "[RADR B IND] Sample Eye", "[EMP S4] Sample Burst", "Sample Chair"]);
        assert_eq!(name("brwstld", "item_shield"), "Sample Wall");
        assert_eq!(crate::blueprints::bare(&name("c", "item_shield")), "Sample Wall");
        // what is switched off stays off, a switch the profile does not know is on
        assert_eq!((Options::without("rc").off().as_str(), Options::without("").off().as_str()), ("rc", ""));
    }

    #[test]
    fn a_route_has_two_ends() {
        let r = |ends: &str| route(ends).unwrap_or_default().replace("~mission(", "").replace("|Name)", "");
        assert_eq!(route("Location>Destination").unwrap(), "~mission(Location|Name) to ~mission(Destination|Name)");
        assert_eq!(r("Location>Destination,Destination1,Destination2"), "Location to Destination +2");
        assert_eq!(r("Location1,Location2>Destination"), "Location1 +1 to Destination");
        assert_eq!(r("Location>Destination1+"), "Location to Destination1 and more");
        assert_eq!([r(""), r("Location>"), r(">Destination")], ["", "", ""]);
        let f = Facts { ends: "Location>Destination", ..Default::default() };
        let t = |text: &str, on: &str| title(text, &f, Options::from_text(on), &[]);
        assert_eq!(t("Ore Shipment ", "w"), "Ore Shipment - ~mission(Location|Name) to ~mission(Destination|Name)");
        assert_eq!(t("Delivery for ~mission(Destination) Ready", "w"), "Delivery for ~mission(Destination) Ready");
        assert_eq!(t("~mission(ReputationRank) Rank - ~mission(CargoGradeToken) Cargo Haul Circuit", "s"), "<EM4>[~mission(CargoGradeToken) round trip]</EM4> <EM4>[~mission(ReputationRank)]</EM4> Haul");
    }

    fn archive(text: &[u8]) -> Vec<u8> {
        crate::gamedata::tests::archive(&[("Data\\other", b"x"), (TEXTS, text)])
    }

    fn place(name: &str) -> Place {
        let root = std::env::temp_dir().join(format!("starmfd-texts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let p = Place { game: root.join("LIVE"), keep: root.join("keep") };
        fs::create_dir_all(&p.game).unwrap();
        fs::write(p.archive(), archive(&stock())).unwrap();
        p
    }

    /// While the game runs its archive is not read, and its texts are neither written nor put back: its
    /// anti-cheat is to have nothing to take for tampering. Asked where the files are touched, whoever calls.
    #[test]
    fn the_games_files_are_left_alone_while_it_runs() {
        use crate::gamedata::tests::GAME_RUNS;
        let p = place("runs");
        let write = || p.write(sample(), Options::default(), &marks(&[]));
        write().unwrap();
        let (ours, cfg) = (fs::read(p.target()).unwrap(), fs::read(p.game.join("user.cfg")).unwrap());
        GAME_RUNS.set(true);
        assert!(write().is_err() && p.restore().is_err() && unpack(&p.archive(), TEXTS).is_err());
        assert!(crate::gamedata::Archive::open(&p.archive(), |_| true).is_err());
        assert_eq!((fs::read(p.target()).unwrap(), fs::read(p.game.join("user.cfg")).unwrap()), (ours, cfg), "nothing was touched");
        GAME_RUNS.set(false);
        p.restore().unwrap();
        assert!(!p.target().exists());
        fs::remove_dir_all(p.game.parent().unwrap()).unwrap();
    }

    #[test]
    fn writing_can_be_undone_whatever_was_there() {
        let (c, o) = (sample(), Options::default());
        let p = place("none");
        // no file and no user.cfg before
        assert_eq!(p.status(), Status::Untouched);
        p.write(c, o, &marks(&[])).unwrap();
        assert_eq!(p.status(), Status::Written { made_with: fingerprint(c, o, &marks(&[])), patched: false });
        assert_eq!(fs::read_to_string(p.game.join("user.cfg")).unwrap(), "g_language = english\r\n");
        // again with another collection: what we wrote is not taken for the player's
        p.write(c, o, &marks(&["Larkspur Bulwark"])).unwrap();
        assert_ne!(fingerprint(c, o, &marks(&["Larkspur Bulwark"])), fingerprint(c, o, &marks(&[])));
        p.restore().unwrap();
        assert!(!p.target().exists());

        // a file of another program
        let theirs = b"\xef\xbb\xbfui_hello=[X] Hello\r\n";
        fs::write(p.target(), theirs).unwrap();
        for m in [&[][..], &["Larkspur Bulwark"]] {
            p.write(c, o, &marks(m)).unwrap();
            assert_eq!(fs::read(p.target()).map(|f| get(&f, "ui_hello")).unwrap(), "Hello", "all of it is new");
        }
        // it writes its own again: that is the new state to go back to
        let newer = b"\xef\xbb\xbfui_hello=[Y] Hello\r\n";
        fs::write(p.target(), newer).unwrap();
        assert_eq!(p.status(), Status::Untouched);
        assert!(p.restore().is_err() && fs::read(p.target()).unwrap() == newer, "not ours, so it stays");
        p.write(c, o, &marks(&[])).unwrap();
        // the game gets a patch
        fs::write(p.archive(), archive(&[stock(), b"brand_new=1\r\n".to_vec()].concat())).unwrap();
        assert!(matches!(p.status(), Status::Written { patched: true, .. }));
        p.write(c, o, &marks(&[])).unwrap();
        assert!(matches!(p.status(), Status::Written { patched: false, .. }));
        assert_eq!(get(&fs::read(p.target()).unwrap(), "brand_new"), "1");
        p.restore().unwrap();
        assert_eq!(fs::read(p.target()).unwrap(), newer);
        fs::remove_dir_all(p.game.parent().unwrap()).unwrap();
    }

    #[test]
    fn every_channel_keeps_its_own_file() {
        let (c, o) = (sample(), Options::default());
        let p = place("channels");
        let (root, keep) = (p.game.parent().unwrap().to_path_buf(), p.keep);
        let live = Place::new(p.game, &keep);
        let theirs = |channel: &str| format!("\u{feff}ui_hello={channel}\r\n").into_bytes();
        fs::create_dir_all(live.target().parent().unwrap()).unwrap();
        fs::write(live.target(), theirs("LIVE")).unwrap();
        live.write(c, o, &marks(&[])).unwrap();

        let ptu = root.join("PTU");
        fs::create_dir_all(&ptu).unwrap();
        fs::write(ptu.join("Data.p4k"), archive(&stock())).unwrap();
        let ptu = Place::new(ptu, &keep);
        fs::create_dir_all(ptu.target().parent().unwrap()).unwrap();
        fs::write(ptu.target(), theirs("PTU")).unwrap();
        ptu.write(c, o, &marks(&[])).unwrap();

        assert!(matches!(live.status(), Status::Written { patched: false, .. }), "it still knows its own file");
        for (p, name) in [(&ptu, "PTU"), (&live, "LIVE")] {
            p.restore().unwrap();
            assert_eq!(fs::read(p.target()).unwrap(), theirs(name));
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// Players move the game to another drive, and rename or copy LIVE to PTU to save a download.
    #[test]
    fn a_moved_or_renamed_game_keeps_the_players_file() {
        let (c, o) = (sample(), Options::default());
        let p = place("moved");
        let root = p.game.parent().unwrap().to_path_buf();
        let at = |game: &str| Place::new(root.join(game), &p.keep);
        let theirs = b"\xef\xbb\xbfui_hello=[X] Hello\r\n";
        fs::create_dir_all(at("LIVE").target().parent().unwrap()).unwrap();
        fs::write(at("LIVE").target(), theirs).unwrap();
        at("LIVE").write(c, o, &marks(&[])).unwrap();

        fs::create_dir_all(root.join("new")).unwrap();
        fs::rename(root.join("LIVE"), root.join("new/LIVE")).unwrap();
        assert!(matches!(at("new/LIVE").status(), Status::Written { patched: false, .. }));
        at("new/LIVE").write(c, o, &marks(&["Larkspur Bulwark"])).unwrap();

        // PTU has a file from another time in our folder: the one that came along takes its place
        fs::create_dir_all(&at("PTU").keep).unwrap();
        fs::write(at("PTU").before(), "old").unwrap();
        fs::rename(root.join("new/LIVE"), root.join("new/PTU")).unwrap();
        at("new/PTU").write(c, o, &marks(&[])).unwrap();
        at("new/PTU").restore().unwrap();
        assert_eq!(fs::read(at("new/PTU").target()).unwrap(), theirs);
        assert_eq!(fs::read(at("LIVE").before()).unwrap(), theirs, "a copy: LIVE may still be there");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_is_written_when_something_is_wrong() {
        let p = place("wrong");
        let write = || p.write(sample(), Options::default(), &marks(&[]));
        fs::write(p.game.join("user.cfg"), "Con_Restricted = 0\ng_language = german_(germany)").unwrap();
        assert!(write().unwrap_err().contains("german_(germany)"));
        fs::write(p.game.join("user.cfg"), "\u{feff}g_language = german_(germany)\r\nCon_Restricted = 0").unwrap();
        assert!(write().unwrap_err().contains("german_(germany)"), "also behind the mark of an editor");
        fs::write(p.game.join("user.cfg"), "Con_Restricted = 0").unwrap();
        for bad in [&b"no archive"[..], &archive(&stock())[60..], b""] {
            fs::write(p.archive(), bad).unwrap();
            assert!(write().is_err());
        }
        assert!(!p.game.join("data").exists() && !p.keep.exists());
        fs::write(p.archive(), archive(&stock())).unwrap();
        write().unwrap();
        assert_eq!(fs::read_to_string(p.game.join("user.cfg")).unwrap(), "Con_Restricted = 0\r\ng_language = english\r\n");
        fs::remove_dir_all(p.game.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_table_fits_the_catalogue() {
        let t = Table::read(sample());
        assert_eq!((t.titles.len(), t.bodies.len()), (2, 1));
        // a number beyond the blueprints is left out
        let bad = Table::read(Catalogue::read(format!("{}\nP\t1,99999\nT\tx\t1\t\t0\t\nT\ty\t1\t\t7\t", Catalogue::sample().shared())));
        assert!(bad.titles["x"].gives == [1] && bad.titles["y"].gives.is_empty());
        assert_eq!((number("500-1200"), duration("105"), duration("10080")), ("500–1,200".into(), "1 h 45 min".into(), "7 d".into()));
        assert_eq!(Options::from_text(&Options::default().to_text()), Options::default());
    }

    /// `TEXTS_OUT=folder cargo test real_texts -- --ignored --nocapture`: the texts for this PC's game,
    /// written to a folder of its own. The game's folder is only read.
    #[test]
    #[ignore]
    fn real_texts() {
        let out = PathBuf::from(std::env::var("TEXTS_OUT").unwrap());
        let game = crate::gamedata::tests::real_game();
        let at = std::time::Instant::now();
        let stock = unpack(&game.join("Data.p4k"), TEXTS).unwrap();
        let c = Catalogue::read(crate::gamedata::make(&game, &out.join("catalogue.tsv"), false).unwrap());
        println!("read {} bytes in {:?}", stock.len(), at.elapsed());
        let p = Place { game, keep: out.clone() };
        let theirs = fs::read(p.target()).ok();
        // with the blueprints the other file calls owned, to compare the two
        let owned: std::collections::HashSet<String> = theirs.iter().flat_map(|t| lines(t)).filter_map(entry).flat_map(|(_, v)| {
            let v = String::from_utf8_lossy(v).into_owned();
            v.split("\\n- ").filter(|l| l.contains("[Owned]")).map(|l| crate::blueprints::bare(l.split("<EM4>").next().unwrap()).to_lowercase()).collect::<Vec<_>>()
        }).collect();
        let marks: Vec<bool> = c.blueprints.iter().map(|b| b.starter || owned.contains(&b.name.to_lowercase())).collect();
        println!("{} owned", marks.iter().filter(|m| **m).count());
        let at = std::time::Instant::now();
        let new = compose(&stock, c, Options::default(), &marks);
        println!("composed {} bytes in {:?}", new.len(), at.elapsed());
        fs::write(out.join("global.ini"), new).unwrap();
    }
}
