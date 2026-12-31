//! Crafting blueprints: the catalogue of all that contracts give, and of the materials they take, and
//! the player's collection and plan. The telemetry knows neither: the desktop app makes the catalogue
//! out of the game on this PC (`gamedata.rs`), and what the player receives comes from the game's log
//! (`gamelog.rs`) or is marked by hand.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

/// Groups of the catalogue, in the order the page lists them.
pub const GROUPS: [&str; 6] = ["Armor", "FPS weapons", "Ship weapons", "Components", "Industry", "Other"];

pub struct Blueprint {
    pub name: &'static str,
    pub group: &'static str,
    pub kind: &'static str,
    pub size: Option<u8>,
    /// Weight of armor, maker's class of a component; may be empty, like the grade.
    pub class: &'static str,
    pub grade: &'static str,
    pub secs: u32,
    pub needs: Vec<Need>,
    /// Every player has it from the start; the game never logs it.
    pub starter: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Need {
    /// Index into `Catalogue::materials`.
    pub material: usize,
    pub n: f32,
    /// In SCU, not in pieces.
    pub scu: bool,
}

impl Need {
    /// "3.1 SCU", or a plain number of pieces.
    pub fn text(&self) -> String {
        // sums of thousandths
        let n = (self.n * 1000.0).round() / 1000.0;
        crate::i18n::num(if self.scu { format!("{n} SCU") } else { n.to_string() })
    }
}

pub struct Material {
    pub name: &'static str,
    /// How it is got ("By ship"); may be empty.
    pub method: &'static str,
    /// What one rock of it reads on the scanner.
    pub signature: Option<u32>,
    pub groups: Groups,
    /// The likeliest first. Only where there are rocks of it, not where it is a trace in others.
    pub places: Vec<Place>,
}

/// How many lie together: usually from and to, and the most there are anywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Groups {
    pub usual: (u32, u32),
    pub most: u32,
}

impl Groups {
    fn read(usual: &str, most: &str) -> Self {
        let usual = usual.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((1, 1));
        Self { usual, most: most.parse().unwrap_or(1).max(usual.1) }
    }
}

pub struct Place {
    pub name: &'static str,
    pub system: &'static str,
    /// Of all deposits there that are got the same way, so many percent are of this material, if the game
    /// tells it.
    pub share: Option<f32>,
    /// The body in its system ("2c"), or the planets a field belongs to ("1,4"); may be empty.
    pub at: &'static str,
}

impl Place {
    /// "Yela@Stanton@12.5@2c"
    fn read(text: &'static str) -> Option<Self> {
        let [name, system, share, at] = text.split('@').collect::<Vec<_>>()[..] else { return None };
        Some(Self { name, system, share: share.parse().ok(), at })
    }

    /// "Stanton · 12 %" for `before` "Stanton"; without a share only that.
    pub fn with_share(&self, before: &str) -> String {
        match self.share {
            Some(s) if s < 1.0 => format!("{before} · {} %", crate::i18n::num(s.to_string())),
            Some(s) => format!("{before} · {s:.0} %"),
            None => before.into(),
        }
    }
}

/// Something else the scanner reads; `name` is an English key.
pub struct Other {
    pub name: &'static str,
    pub signature: u32,
    pub groups: Groups,
}

pub struct Contract {
    /// "…" stands for what the game fills in: a name, a place.
    pub title: &'static str,
    pub rep: u32,
    /// That it gives one of `gives`, in percent.
    pub chance: u32,
    /// The game offers it at present.
    pub offered: bool,
    /// Indices into `Catalogue::blueprints`; the player gets one of them.
    pub gives: Vec<usize>,
    /// The game's definition ids, as `ContractDetails::contract_id`.
    ids: Vec<&'static str>,
}

pub struct Catalogue {
    /// All of it as text (format: `gamedata::catalogue`).
    pub text: &'static str,
    /// Tells what it was made from.
    pub version: &'static str,
    /// Why it is empty, for the player; an English key of `i18n.rs` or a text of its own.
    pub note: &'static str,
    pub blueprints: Vec<Blueprint>,
    pub contracts: Vec<Contract>,
    /// In order of their names.
    pub materials: Vec<Material>,
    pub others: Vec<Other>,
    by_name: HashMap<String, usize>,
}

/// The one in use. Tests have the sample, or the one in the file `CATALOGUE` names (`real_catalogue` writes it).
static NOW: LazyLock<RwLock<&'static Catalogue>> = LazyLock::new(|| {
    #[cfg(test)]
    return RwLock::new(std::env::var("CATALOGUE").map_or_else(|_| Catalogue::sample(), |f| Catalogue::read(std::fs::read_to_string(f).unwrap())));
    #[cfg(not(test))]
    RwLock::new(Catalogue::none(Catalogue::READING))
});

/// Another one may take its place at any time: indices into it are good only for the one they came from.
pub fn catalogue() -> &'static Catalogue {
    *NOW.read().unwrap()
}

pub fn set_catalogue(c: &'static Catalogue) {
    if !cfg!(test) {
        *NOW.write().unwrap() = c;
    }
}

impl Catalogue {
    pub const READING: &str = "Reading the game's data …";
    #[cfg(not(target_arch = "wasm32"))]
    pub const WAITS: &str = "Waiting until Star Citizen is closed";
    /// The player has not allowed it.
    #[cfg(not(target_arch = "wasm32"))]
    pub const UNREAD: &str = "Game data not read yet: ⚙ › Game & channel on the PC";

    /// Made-up things to look at without the game. Nothing of the game itself comes with StarMFD.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn sample() -> &'static Self {
        static ONE: LazyLock<&'static Catalogue> = LazyLock::new(|| Catalogue::read(include_str!("../assets/sample.tsv").into()));
        *ONE
    }

    /// An empty one that says why.
    pub fn none(note: &str) -> &'static Self {
        Self::read(format!("N\t{note}"))
    }

    /// What the iPad needs of it: all but what is for the texts in the game.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn shared(&self) -> String {
        self.text.lines().filter(|l| !["P\t", "T\t", "D\t", "I\t"].iter().any(|k| l.starts_with(k))).collect::<Vec<_>>().join("\n")
    }

    /// Stays in memory for good (some 0.5 MB): there is one at the start and one after a patch.
    pub fn read(text: String) -> &'static Self {
        let text: &'static str = text.leak();
        let mut c = Self { text, version: "", note: "", blueprints: Vec::new(), contracts: Vec::new(), materials: Vec::new(), others: Vec::new(), by_name: HashMap::new() };
        // the blueprints name them, so they come first
        for line in text.lines().filter(|l| l.starts_with("M\t")) {
            if let ["M", name, method, signature, usual, most, places] = line.split('\t').collect::<Vec<&'static str>>()[..] {
                c.materials.push(Material { name, method, signature: signature.parse().ok(), groups: Groups::read(usual, most), places: places.split(';').filter_map(Place::read).collect() });
            }
        }
        for line in text.lines() {
            let f: Vec<&'static str> = line.split('\t').collect();
            match f[..] {
                ["V", version] => c.version = version,
                ["N", note] => c.note = note,
                ["B", name, group, kind, size, class, grade, secs, needs, ref starter @ ..] => {
                    let needs = needs.split(';').filter_map(|need| {
                        let (what, n) = need.split_once(['=', '#'])?;
                        Some(Need { material: c.materials.iter().position(|m| m.name == what)?, n: n.parse().ok()?, scu: need.contains('=') })
                    });
                    let needs = needs.collect();
                    c.by_name.insert(name.to_lowercase(), c.blueprints.len());
                    c.blueprints.push(Blueprint {
                        name,
                        group,
                        // catalogues made up to 0.5.3 call it so; reading it this way spares the player a new read of the game
                        kind: if kind == "Reactor" { "Power plant" } else { kind },
                        size: size.parse().ok(),
                        class,
                        grade,
                        secs: secs.parse().unwrap_or(0),
                        needs,
                        starter: !starter.is_empty(),
                    });
                }
                ["S", name, signature, usual, most] => c.others.extend(signature.parse().ok().map(|signature| Other { name, signature, groups: Groups::read(usual, most) })),
                ["C", title, rep, chance, offered, gives, ids] => c.contracts.push(Contract {
                    title,
                    rep: rep.parse().unwrap_or(0),
                    chance: chance.parse().unwrap_or(0),
                    offered: offered == "1",
                    gives: gives.split(',').filter_map(|n| n.parse().ok()).collect(),
                    // none is none: an empty one would be that of every contract the game tells no id of
                    ids: ids.split(',').filter(|id| !id.is_empty()).collect(),
                }),
                _ => {}
            }
        }
        // a line that is not as expected must not lead beyond the end
        let n = c.blueprints.len();
        c.contracts.iter_mut().for_each(|x| x.gives.retain(|i| *i < n));
        Box::leak(Box::new(c))
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.by_name.get(&bare(name).to_lowercase()).copied()
    }

    /// What the tracked contract may give; empty when it gives none, or none we know of.
    // shortcut: that the SDK's `contract_id` is the id of the game files is not checked in the game; the
    // same id in its log is. The title is the way out, drop it once the id proved itself.
    pub fn gives(&self, id: &str, title: &str) -> Vec<usize> {
        if let Some(c) = self.contracts.iter().find(|c| c.ids.contains(&id)) {
            return c.gives.clone();
        }
        let title = bare(title);
        let mut all: Vec<usize> = self.contracts.iter().filter(|c| same_title(c.title, title)).flat_map(|c| c.gives.iter().copied()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// A name without the tags that text mods put around it: "[IND-S2-B-SHLD] Citadel", "… [BP] [200 Rep]".
pub fn bare(name: &str) -> &str {
    let mut s = name.trim();
    loop {
        let cut = if s.starts_with('[') { s.split_once(']').map(|x| x.1) } else if s.ends_with(']') { s.rsplit_once('[').map(|x| x.0) } else { None };
        match cut {
            Some(rest) => s = rest.trim(),
            None => return s,
        }
    }
}

/// Whether `title` is `pattern` with something in the place of every "…".
fn same_title(pattern: &str, title: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('…') else { return pattern == title };
    let Some(mut left) = title.strip_prefix(first) else { return false };
    let mut parts: Vec<&str> = rest.split('…').collect();
    let last = parts.pop().unwrap_or_default();
    // a title that is hardly more than gaps would fit everything
    if pattern.chars().filter(|c| c.is_alphabetic()).count() < 6 {
        return false;
    }
    for part in parts {
        let Some(at) = left.find(part) else { return false };
        left = &left[at + part.len()..];
    }
    left.ends_with(last)
}

/// A blueprint the game's log says the player received.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq)]
pub struct Find {
    /// The log's time stamp, "2026-12-27T12:13:35.871Z": later ones are greater as text.
    pub at: String,
    pub name: String,
    /// It came just now, not from what the log already held.
    pub live: bool,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Owned {
    #[prost(string, tag = "1")]
    pub name: String,
    /// "2026-12-27"; empty when marked by hand.
    #[prost(string, tag = "2")]
    pub day: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Planned {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(uint32, tag = "2")]
    pub count: u32,
}

/// What the player has, and what they plan to craft. The desktop app keeps it (`Host::blueprints`) and sends it to the iPad.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Collection {
    /// In the order they came.
    #[prost(message, repeated, tag = "1")]
    pub owned: Vec<Owned>,
    /// Time stamp of the newest log line taken in. What was unmarked by hand since stays unmarked.
    #[prost(string, tag = "2")]
    pub since: String,
    /// The crafting plan, in the order it was put together.
    #[prost(message, repeated, tag = "3")]
    pub plan: Vec<Planned>,
}

/// More of one blueprint than anybody plans.
const PLAN_MAX: u32 = 99;

impl Collection {
    /// One flag for each blueprint of the catalogue.
    pub fn marks(&self) -> Vec<bool> {
        let c = catalogue();
        let mut marks: Vec<bool> = c.blueprints.iter().map(|b| b.starter).collect();
        self.owned.iter().filter_map(|o| c.find(&o.name)).for_each(|i| marks[i] = true);
        marks
    }

    /// Puts `count` of a blueprint on the plan; 0 takes it off.
    pub fn set_planned(&mut self, name: &str, count: u32) {
        let count = count.min(PLAN_MAX);
        match self.plan.iter().position(|p| p.name == name) {
            Some(i) if count == 0 => drop(self.plan.remove(i)),
            Some(i) => self.plan[i].count = count,
            None if count > 0 => self.plan.push(Planned { name: name.into(), count }),
            None => {}
        }
    }

    /// The plan as blueprints of the catalogue; one that a patch took away is left out.
    pub fn planned(&self) -> Vec<(usize, u32)> {
        self.plan.iter().filter_map(|p| Some((catalogue().find(&p.name)?, p.count))).collect()
    }

    /// All the plan takes, in order of the materials' names.
    pub fn needs(&self) -> Vec<Need> {
        let mut sum: Vec<Need> = Vec::new();
        for (i, count) in self.planned() {
            for need in &catalogue().blueprints[i].needs {
                let more = need.n * count as f32;
                match sum.iter_mut().find(|s| (s.material, s.scu) == (need.material, need.scu)) {
                    Some(s) => s.n += more,
                    None => sum.push(Need { n: more, ..*need }),
                }
            }
        }
        sum.sort_by_key(|n| n.material);
        sum
    }

    /// Forgets every blueprint, also for the logs written so far. The plan stays.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wipe(&mut self, now: String) {
        self.owned.clear();
        self.since = now;
    }

    /// Adds what another list has; nothing is lost.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_over(&mut self, other: &Self) {
        other.owned.iter().for_each(|o| self.put(&o.name, &o.day, true));
    }

    pub fn mark(&mut self, name: &str, on: bool) {
        self.put(name, "", on);
    }

    fn put(&mut self, name: &str, day: &str, on: bool) {
        let name = bare(name);
        let at = self.owned.iter().position(|o| o.name.eq_ignore_ascii_case(name));
        match (at, on) {
            (None, true) => self.owned.push(Owned { name: name.into(), day: day.into() }),
            (Some(i), false) => drop(self.owned.remove(i)),
            _ => {}
        }
    }

    /// Takes in what is newer than the last time; true when there was something.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn absorb(&mut self, finds: &[Find]) -> bool {
        let mut fresh: Vec<&Find> = finds.iter().filter(|f| f.at > self.since).collect();
        fresh.sort_by(|a, b| a.at.cmp(&b.at));
        for f in &fresh {
            self.put(&f.name, f.at.get(..10).unwrap_or_default(), true);
        }
        if let Some(last) = fresh.last() {
            self.since = last.at.clone();
        }
        !fresh.is_empty()
    }

    /// For the profile: the time stamp, then a line for each blueprint and each entry of the plan.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn to_text(&self) -> String {
        let owned = self.owned.iter().map(|o| format!("{}\t{}", o.name, o.day));
        let plan = self.plan.iter().map(|p| format!("{}\tplan\t{}", p.name, p.count));
        std::iter::once(self.since.clone()).chain(owned).chain(plan).collect::<Vec<_>>().join("\n")
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_text(text: &str) -> Self {
        let mut lines = text.lines();
        let mut c = Self { since: lines.next().unwrap_or_default().into(), ..Default::default() };
        for line in lines {
            match line.split('\t').collect::<Vec<_>>()[..] {
                [name, "plan", count] => c.set_planned(name, count.parse().unwrap_or(1)),
                [name, day] => c.owned.push(Owned { name: name.into(), day: day.into() }),
                _ => {}
            }
        }
        c
    }

    /// A collection to look at without the game.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn demo() -> Self {
        let mut c = Self::default();
        let all: Vec<&str> = catalogue().blueprints.iter().filter(|b| !b.starter).map(|b| b.name).collect();
        all.iter().skip(5).step_by(5).for_each(|name| c.mark(name, true));
        for (name, day) in all.iter().zip(["2026-12-10", "2026-12-25", "2026-12-27"]) {
            c.put(name, day, true);
        }
        all.iter().step_by(4).take(2).for_each(|name| c.set_planned(name, 2));
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Holds for the sample and for the one made from the game.
    #[test]
    fn the_catalogue_is_complete() {
        let c = catalogue();
        assert!(!c.version.is_empty() && c.note.is_empty() && c.blueprints.len() > 30, "{}", c.blueprints.len());
        for b in &c.blueprints {
            assert!(GROUPS.contains(&b.group) && !b.needs.is_empty() && b.secs > 0, "{}", b.name);
            assert!(b.starter || c.contracts.iter().any(|x| x.gives.contains(&c.find(b.name).unwrap())), "nobody gives {}", b.name);
        }
        for x in &c.contracts {
            assert!(!x.gives.is_empty() && !x.title.is_empty() && !x.ids.is_empty(), "{}", x.title);
        }
        assert!(c.blueprints.iter().any(|b| b.starter) && c.blueprints.is_sorted_by_key(|b| b.name.to_lowercase()));
        assert!(c.materials.is_sorted_by_key(|m| m.name) && c.materials.iter().any(|m| m.places.len() > 20));
        assert!(GROUPS.iter().all(|g| c.blueprints.iter().any(|b| b.group == *g)));
        let shared = Catalogue::read(c.shared());
        assert_eq!((shared.version, shared.blueprints.len(), shared.contracts.len()), (c.version, c.blueprints.len(), c.contracts.len()));
        let none = Catalogue::none("a reason");
        assert!(none.note == "a reason" && none.blueprints.is_empty() && none.gives("", "x").is_empty());
    }

    #[test]
    fn a_blueprint_is_found_whatever_a_text_mod_adds() {
        let c = Catalogue::sample();
        let b = &c.blueprints[c.find("[IND-S1-A-SHLD] larkspur bulwark").unwrap()];
        assert_eq!((b.kind, b.size, b.class, b.grade), ("Shield", Some(1), "Industrial", "A"));
        let needs: Vec<_> = b.needs.iter().map(|n| (c.materials[n.material].name, n.text())).collect();
        assert_eq!(needs, [("Gold", "0.68 SCU".to_string()), ("Quartz", "0.42 SCU".into()), ("Spare part", "58".into())]);
    }

    #[test]
    fn the_plan_adds_up_its_materials() {
        let mut c = Collection::default();
        c.set_planned("Larkspur Bulwark", 3);
        c.set_planned("Northwind Rampart", 1);
        c.set_planned("Gone with a patch", 4);
        let needs = |c: &Collection| c.needs().iter().map(|n| (catalogue().materials[n.material].name, n.text())).collect::<Vec<_>>();
        // 3 × 0.42 + 0.35
        assert!(needs(&c).contains(&("Quartz", "1.61 SCU".into())) && needs(&c).contains(&("Spare part", "174".into())), "{:?}", needs(&c));
        assert_eq!(needs(&c).len(), 4);
        assert_eq!(Collection::from_text(&c.to_text()), c);
        c.set_planned("Larkspur Bulwark", 0);
        c.set_planned("Northwind Rampart", 5_000);
        assert_eq!(c.planned(), [(catalogue().find("Northwind Rampart").unwrap(), PLAN_MAX)]);
    }

    #[test]
    fn every_word_of_the_catalogue_is_translated() {
        let c = catalogue();
        let made = crate::gamedata::KINDS.iter().flat_map(|k| [k.1, k.2]).chain(crate::gamedata::METHODS.iter().map(|m| m.1).chain(crate::gamedata::OTHERWISE.iter().map(|o| o.1)));
        let mut all: Vec<&str> = c.blueprints.iter().flat_map(|b| [b.group, b.kind, b.class]).chain(c.materials.iter().map(|m| m.method)).chain(made).filter(|w| !w.is_empty()).collect();
        all.sort_unstable();
        all.dedup();
        let missing: Vec<_> = all.into_iter().filter(|w| !crate::i18n::knows(w)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn a_contract_is_known_by_its_id_or_its_title() {
        let c = Catalogue::sample();
        let x = c.contracts.iter().find(|c| c.title == "Sample bounty: … at …").unwrap();
        assert_eq!(c.gives("sample-4", "whatever"), x.gives);
        assert_eq!(c.gives("", "Sample bounty: Somebody at Some Station [BP] [150 Rep]"), x.gives);
        assert!(c.gives("", "Another contract").is_empty());
        assert!(same_title("Death and cargo", "Death and cargo") && !same_title("Death and cargo", "Death and"));
        assert!(!same_title("…", "anything") && !same_title("Track Down …", "Hunt Down Bob"));
    }

    #[test]
    fn a_wiped_list_stays_empty_and_can_take_over_another() {
        let find = |at: &str, name: &str| Find { at: at.into(), name: name.into(), live: false };
        let log = [find("2026-12-25T09:00:00.000Z", "Northwind Rampart")];
        let mut c = Collection::default();
        c.absorb(&log);
        c.set_planned("Larkspur Bulwark", 2);
        let live = c.clone();
        c.wipe("2026-12-27T00:00:00".into());
        assert!(c.owned.is_empty() && c.plan == live.plan);
        assert!(!c.absorb(&log) && c.absorb(&[find("2026-12-27T00:00:00.100Z", "Tern Lantern")]), "only what comes after it counts");
        c.take_over(&live);
        c.take_over(&live);
        assert_eq!(c.owned.iter().map(|o| (o.name.as_str(), o.day.as_str())).collect::<Vec<_>>(), [("Tern Lantern", "2026-12-27"), ("Northwind Rampart", "2026-12-25")]);
    }

    #[test]
    fn the_collection_takes_each_find_once() {
        let find = |at: &str, name: &str| Find { at: at.into(), name: name.into(), live: false };
        let log = [find("2026-12-25T09:00:00.000Z", "Northwind Rampart"), find("2026-12-10T19:00:00.000Z", "[IND-S1-A-SHLD] Larkspur Bulwark")];
        let mut c = Collection::default();
        assert!(c.absorb(&log) && !c.absorb(&log));
        assert_eq!(c.owned.iter().map(|o| (o.name.as_str(), o.day.as_str())).collect::<Vec<_>>(), [("Larkspur Bulwark", "2026-12-10"), ("Northwind Rampart", "2026-12-25")]);
        // taken off by hand, it stays off when the same log is read again
        c.mark("larkspur bulwark", false);
        assert!(!c.absorb(&log) && c.owned.len() == 1);
        c.mark("Tern Lantern", true);
        c.mark("Tern Lantern", true);
        assert_eq!(Collection::from_text(&c.to_text()), c);
        assert_eq!(Collection::from_text(""), Collection::default());
        let marks = c.marks();
        let has = |name: &str| marks[catalogue().find(name).unwrap()];
        assert!(has("Tern Lantern") && has("Northwind Rampart") && has("Osprey Rifle") && !has("Larkspur Bulwark"));
    }
}
