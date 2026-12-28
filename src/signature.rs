//! What a number on the ship's scanner may be. The scanner adds up what lies together: three rocks of
//! 4100 read 12300. The game does not tell a program what it scans, so the player types the number.
//! Also here: how near the places of a material are to the player.

use crate::blueprints::{Catalogue, Groups, Place};
use crate::context::Frame;
use crate::pages;

/// More digits than any signature has.
pub const DIGITS: usize = 6;
/// More pins than fit side by side.
pub const PINS: usize = 3;

/// Everything with the same signature that is got the same way: the scanner cannot tell it apart.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub names: Vec<&'static str>,
    /// "By ship"; empty for what is no material.
    pub method: &'static str,
    /// What one of them reads.
    pub one: u32,
    pub groups: Groups,
}

pub fn signals(c: &Catalogue) -> Vec<Signal> {
    let mut all: Vec<Signal> = Vec::new();
    for m in &c.materials {
        let Some(one) = m.signature else { continue };
        match all.iter_mut().find(|s| (s.one, s.method) == (one, m.method)) {
            Some(s) => {
                s.names.push(m.name);
                // never more than one: the game's data do not tell
                let (a, b) = (s.groups, m.groups);
                s.groups = match (a.most, b.most) {
                    (_, 1) => a,
                    (1, _) => b,
                    _ => Groups { usual: (a.usual.0.min(b.usual.0), a.usual.1.max(b.usual.1)), most: a.most.max(b.most) },
                };
            }
            None => all.push(Signal { names: vec![m.name], method: m.method, one, groups: m.groups }),
        }
    }
    all.extend(c.others.iter().map(|o| Signal { names: vec![o.name], method: "", one: o.signature, groups: o.groups }));
    all
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Index into the signals.
    pub signal: usize,
    /// So many together.
    pub n: u32,
    pub sum: u32,
    /// As many as usually lie together.
    pub usual: bool,
    pub pinned: bool,
}

fn all(signals: &[Signal], pins: &[String]) -> Vec<Hit> {
    let of = |(k, s): (usize, &Signal)| {
        let pinned = s.names.iter().any(|n| pins.iter().any(|p| p == n));
        let (one, (from, to)) = (s.one, s.groups.usual);
        // fewer than usual: the others are mined already
        (1..=s.groups.most).map(move |n| Hit { signal: k, n, sum: one * n, usual: (from..=to).contains(&n), pinned })
    };
    signals.iter().enumerate().flat_map(of).collect()
}

/// What the typed digits may be or become. Those that fit exactly are alone once there are any; what
/// the player looks for comes first, then what usually lies together.
pub fn hits(signals: &[Signal], typed: &str, pins: &[String]) -> Vec<Hit> {
    if typed.is_empty() {
        return Vec::new();
    }
    let mut hits = all(signals, pins);
    hits.retain(|h| h.sum.to_string().starts_with(typed));
    if hits.iter().any(|h| h.sum.to_string() == typed) {
        hits.retain(|h| h.sum.to_string() == typed);
    }
    hits.sort_by_key(|h| (!h.pinned, !h.usual, h.n, h.sum));
    hits
}

/// The two known ones closest to a number that is none.
pub fn nearest(signals: &[Signal], typed: &str) -> Vec<Hit> {
    let Ok(at) = typed.parse::<u32>() else { return Vec::new() };
    let mut hits = all(signals, &[]);
    hits.sort_by_key(|h| (h.sum.abs_diff(at), !h.usual, h.n));
    hits.dedup_by_key(|h| h.sum);
    hits.truncate(2);
    hits
}

/// Where the player is, as far as the game tells: it names system, planet and moon, but no distance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Here {
    pub system: &'static str,
    /// "2c", "2", or empty in between.
    body: String,
}

/// Number and letter a body bears behind its system's name: "2c" of "2c_Something".
fn body(rest: &str) -> Option<String> {
    let mut chars = rest.chars();
    let planet = chars.next().filter(char::is_ascii_digit)?;
    let moon = chars.next().filter(|m| m.is_ascii_lowercase() && chars.next().is_none_or(|c| !c.is_alphanumeric()));
    Some([Some(planet), moon].into_iter().flatten().collect())
}

pub fn here(f: &Frame, c: &Catalogue) -> Option<Here> {
    let places = || c.materials.iter().flat_map(|m| &m.places);
    let mut here = None;
    // the nearest comes last
    for l in &pages::actor(f)?.state.as_ref()?.location.as_ref()?.hierarchy {
        let id = l.id.rsplit('.').next().unwrap_or_default().to_lowercase();
        // shortcut: how the game writes these ids is not checked; the name on display is the way out
        let by_id = places().find_map(|p| Some((p.system, body(id.strip_prefix(&p.system.to_lowercase())?).unwrap_or_default())));
        let by_name = || places().find(|p| p.name == l.display_name && !p.at.contains(',')).map(|p| (p.system, p.at.to_string()));
        let system = || places().find(|p| l.display_name.starts_with(p.system)).map(|p| (p.system, String::new()));
        if let Some((system, body)) = by_id.or_else(by_name).or_else(system) {
            let now: &mut Here = here.get_or_insert_default();
            now.system = system;
            if !body.is_empty() {
                now.body = body;
            }
        }
    }
    here
}

impl Here {
    /// 0 right here, 1 at the same planet or one of its moons, 2 in the same system, 3 beyond.
    fn far(&self, p: &Place) -> u8 {
        let planet = |at: &str| at.chars().next();
        match () {
            _ if p.system != self.system => 3,
            _ if self.body.is_empty() => 2,
            _ if p.at == self.body => 0,
            _ if p.at.split(',').any(|at| planet(at) == planet(&self.body)) => 1,
            _ => 2,
        }
    }

    /// The places in the order the player wants, the likeliest first among those equally far.
    pub fn sort<'a>(here: Option<&Self>, places: &'a [Place], near: bool, only: bool) -> Vec<&'a Place> {
        let mut out: Vec<&Place> = places.iter().collect();
        if let Some(h) = here {
            out.retain(|p| !only || p.system == h.system);
            if near {
                out.sort_by_key(|p| h.far(p));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::tests::frame;
    use crate::proto::v1::{ActorCrewRole, ActorLocation, ActorLocomotionState, LocationName};

    fn some() -> Vec<Signal> {
        let one = |names: &[&'static str], one, usual, most| Signal { names: names.to_vec(), method: "By ship", one, groups: Groups { usual, most } };
        vec![one(&["Copper"], 4100, (4, 6), 6), one(&["Titanium"], 3700, (3, 5), 5), one(&["Amber", "Beryl"], 3000, (1, 4), 12), one(&["Coral"], 4000, (1, 3), 12)]
    }

    #[test]
    fn digits_narrow_it_down_to_what_it_is() {
        let s = some();
        let of = |typed: &str, pins: &[&str]| hits(&s, typed, &pins.iter().map(|p| p.to_string()).collect::<Vec<_>>()).iter().map(|h| (h.n, s[h.signal].names[0])).collect::<Vec<_>>();
        assert_eq!(of("", &[]), []);
        assert_eq!(of("12300", &[]), [(3, "Copper")]);
        assert_eq!(of("123", &[]), [(3, "Copper")]);
        assert_eq!(of("12000", &[]), [(3, "Coral"), (4, "Amber")], "it may be either");
        // 3000 is one of them, so 30000 is no longer meant
        assert_eq!(of("3000", &[]), [(1, "Amber")]);
        // what is looked for leads, then the usual ones
        assert_eq!(of("1", &["Copper"])[..2], [(4, "Copper"), (3, "Copper")]);
        assert_eq!(of("1", &[])[0], (3, "Titanium"));
        assert_eq!(of("12345", &[]), []);
        assert_eq!(nearest(&s, "12345").iter().map(|h| h.sum).collect::<Vec<_>>(), [12300, 12000]);
        assert!(nearest(&s, "").is_empty() && hits(&s, "999999", &[]).is_empty());
    }

    #[test]
    fn what_reads_the_same_is_one() {
        let c = Catalogue::sample();
        let all = signals(c);
        assert!(all.iter().any(|s| s.names.len() > 1), "the sample has two of a kind");
        assert_eq!(all.iter().map(|s| s.names.len()).sum::<usize>(), c.materials.iter().filter(|m| m.signature.is_some()).count() + c.others.len());
        assert!(!c.others.is_empty());
        assert!(all.iter().all(|s| s.one > 0 && s.groups.usual.0 >= 1 && s.groups.usual.1 <= s.groups.most && s.one * s.groups.most < 10u32.pow(DIGITS as u32)));
    }

    #[test]
    fn the_nearest_places_come_first() {
        let c = Catalogue::sample();
        let at = |path: &[(&str, &str)]| {
            let mut f = frame(ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, None);
            let hierarchy = path.iter().map(|(id, name)| LocationName { id: id.to_string(), display_name: name.to_string() }).collect();
            f.actor.as_mut().unwrap().state.as_mut().unwrap().location = Some(ActorLocation { hierarchy, ..Default::default() });
            here(&f, c)
        };
        let (a, moon) = ("System A", Here { system: "System A", body: "2c".into() });
        assert_eq!(at(&[("StarMapObject.System ASolarSystem", "?"), ("System A2", "?"), ("System A2c", "?"), ("System A2c_Outpost_004", "?")]), Some(moon.clone()));
        assert_eq!(at(&[("x", "System A"), ("y", "Moon 3")]), Some(Here { system: a, body: "1c".into() }), "told by the names");
        assert_eq!(at(&[("x", "System A"), ("y", "Nowhere")]), Some(Here { system: a, body: String::new() }));
        assert_eq!((at(&[]), at(&[("q", "Elsewhere")])), (None, None));
        assert_eq!([body("2c"), body("2c_x"), body("2_x"), body("2"), body("2cx"), body("solar")], [Some("2c".into()), Some("2c".into()), Some("2".into()), Some("2".into()), Some("2".into()), None]);

        let p = |name, system, share, at| Place { name, system, share: Some(share), at };
        let all = [p("far", "System B", 50.0, "2c"), p("belt", a, 40.0, ""), p("points", a, 30.0, "4,2"), p("here", a, 5.0, "2c"), p("planet", a, 1.0, "2")];
        let names = |here: Option<&Here>, near, only| Here::sort(here, &all, near, only).iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(Some(&moon), true, false), ["here", "points", "planet", "belt", "far"]);
        assert_eq!(names(Some(&moon), false, true), ["belt", "points", "here", "planet"]);
        assert_eq!(names(None, true, true), ["far", "belt", "points", "here", "planet"], "where the player is, is not known");
    }
}
