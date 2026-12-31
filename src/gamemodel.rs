//! Makes the small 3D model of a ship (`model::Ship`) out of the game on this PC: its hull, what it
//! carries when it is delivered, and its landing gear with the way it goes out. Like the catalogue
//! nothing of it is shipped; everything is only read, and what does not look as expected ends in an
//! error or is left out, never in a panic.
//!
//! The game's database names the files. A model is a pair: `.cga` tells the pieces, their names and
//! places, `.cgam` (or `…_lod3.cgam`, with fewer points) the points. A leg is mostly a `.cdf` that
//! names a skeleton (`.chr`) and a skin around it (`.skin`, `.skinm`). A `.dba` holds movements.

use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::gamedata::{broken, num, Archive, At, Db, DATABASE};
use crate::i18n::tr;
use crate::model::{chain, put, Part, Place, Point, Ship, STAY};

/// Raise it when the models come out differently, so kept ones are made again.
const FORMAT: u32 = 2;

/// Steps of the gear's way that are kept.
const STEPS: usize = 32;
/// The finest model with at most this many faces is taken: for the hull, one leg, one thing it carries.
const HULL: usize = 45_000;
const LEG: usize = 5_000;
const ITEM: usize = 1_500;
/// Points closer together than this part of the ship's length become one: no instrument shows it larger.
const GRAIN: f32 = 1.0 / 420.0;

/// Things a ship carries that show on the outside; what is not in here (seats, screens, coolers) is inside.
const OUTSIDE: [&str; 18] = [
    "MainThruster", "ManneuverThruster", "WeaponGun", "WeaponMount", "Turret", "TurretBase", "UtilityTurret", "MissileLauncher", "Missile",
    "BombLauncher", "Bomb", "ToolArm", "WeaponMining", "SalvageHead", "SalvageModifier", "TractorBeam", "ExternalFuelTank", "Module",
];

// ---- numbers, trees ----

fn float(b: &[u8], at: usize) -> f32 {
    let v = f32::from_bits(num(b, at, 4) as u32);
    if v.is_finite() { v } else { 0.0 }
}

fn count(b: &[u8], at: usize) -> usize {
    num(b, at, 4) as usize
}

fn floats<const N: usize>(b: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|i| float(b, at + i * 4))
}

/// Text up to its end.
fn word(b: &[u8], at: usize) -> String {
    let rest = b.get(at..).unwrap_or_default();
    String::from_utf8_lossy(rest.split(|c| *c == 0).next().unwrap_or_default()).into_owned()
}

/// Sum the game knows a piece by in its movements.
fn crc(name: &str) -> u32 {
    !name.bytes().fold(!0u32, |c, b| (0..8).fold(c ^ b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

/// One element of the game's packed XML.
#[derive(Debug, Default)]
struct Node {
    name: String,
    with: Vec<(String, String)>,
    inside: Vec<Node>,
}

impl Node {
    fn read(b: &[u8]) -> Option<Self> {
        b.starts_with(b"CryXmlB\0").then_some(())?;
        let head: Vec<usize> = (0..9).map(|i| count(b, 8 + i * 4)).collect();
        // an element may be named more than once in a broken file: no more in all than there are
        let mut left = head[2].min(b.len() / 28);
        Self::at(b, &head, 0, &mut left)
    }

    fn at(b: &[u8], head: &[usize], i: usize, left: &mut usize) -> Option<Self> {
        *left = left.checked_sub(1)?;
        let (nodes, attrs, inside, words) = (head[1], head[3], head[5], head[7]);
        let at = nodes.checked_add(i.checked_mul(28)?).filter(|at| at + 28 <= b.len())?;
        let text = |n: usize| word(b, words.saturating_add(n));
        let (first, below) = (count(b, at + 16), count(b, at + 20));
        Some(Self {
            name: text(count(b, at)),
            with: (0..num(b, at + 8, 2) as usize)
                .map(|k| attrs.saturating_add(first.saturating_add(k).saturating_mul(8)))
                .take_while(|p| p.saturating_add(8) <= b.len())
                .map(|p| (text(count(b, p)), text(count(b, p + 4))))
                .collect(),
            inside: (0..num(b, at + 10, 2) as usize)
                .map(|k| inside.saturating_add(below.saturating_add(k).saturating_mul(4)))
                .map_while(|p| Self::at(b, head, count(b, p), left))
                .collect(),
        })
    }

    fn get(&self, key: &str) -> &str {
        self.with.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map_or("", |(_, v)| v)
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.inside.iter().filter(move |n| n.name.eq_ignore_ascii_case(name))
    }

    /// The first one of this name anywhere below.
    fn find(&self, name: &str) -> Option<&Node> {
        self.inside.iter().find(|n| n.name.eq_ignore_ascii_case(name)).or_else(|| self.inside.iter().find_map(|n| n.find(name)))
    }
}

/// Where a piece of a model file begins; `ids`: what it may be called.
fn block(b: &[u8], ids: &[u32]) -> Option<usize> {
    b.starts_with(b"#ivo").then_some(())?;
    let table = count(b, 12);
    (0..count(b, 8).min(64)).map(|i| table.saturating_add(i * 16)).find(|p| ids.contains(&(num(b, *p, 4) as u32))).map(|p| num(b, p + 8, 8) as usize).filter(|p| *p < b.len())
}

// ---- places ----

/// Turned by a quaternion (x, y, z, w), then moved.
fn place(q: [f32; 4], p: Point) -> Place {
    let n = q.iter().map(|v| v * v).sum::<f32>();
    let [x, y, z, w] = if n > 1e-6 { q.map(|v| v / n.sqrt()) } else { [0.0, 0.0, 0.0, 1.0] };
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), p[0]],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), p[1]],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y), p[2]],
    ]
}

/// The way back; a place that squeezes everything flat has none and stays as it is.
fn back(m: &Place) -> Place {
    let c = |r: usize, k: usize| {
        let (a, b, x, y) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        m[a][x] * m[b][y] - m[a][y] * m[b][x]
    };
    let det: f32 = (0..3).map(|k| m[0][k] * c(0, k)).sum();
    if det.abs() < 1e-9 {
        return STAY;
    }
    let turn: Place = std::array::from_fn(|r| std::array::from_fn(|k| if k < 3 { c(k, r) / det } else { 0.0 }));
    let p = put(&turn, m.map(|r| r[3]));
    std::array::from_fn(|r| std::array::from_fn(|k| if k < 3 { turn[r][k] } else { -p[r] }))
}

// ---- movements ----

/// How one piece moves: the frame of every key, and where it is then, seen from the piece it hangs on.
#[derive(Clone, Default)]
struct Track {
    turns: Vec<(f32, [f32; 4])>,
    ways: Vec<(f32, Point)>,
}

/// A movement: its length in frames, and the pieces that take part.
#[derive(Clone, Default)]
struct Clip {
    end: f32,
    tracks: HashMap<u32, Track>,
}

const FRAMES: f32 = 30.0;

/// Between the two keys around `at`.
fn between<const N: usize>(keys: &[(f32, [f32; N])], at: f32) -> Option<[f32; N]> {
    let i = keys.partition_point(|k| k.0 <= at);
    let (a, b) = (keys.get(i.max(1) - 1)?, keys.get(i).or(keys.last())?);
    let k = if b.0 > a.0 { ((at - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    // a turn and its negative are the same; take the short way
    let same = if N == 4 && a.1.iter().zip(&b.1).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    Some(std::array::from_fn(|n| a.1[n] + (b.1[n] * same - a.1[n]) * k))
}

/// Frames of `n` keys. As bytes, or the first and the last frame and a bit for each in between.
fn times(b: &[u8], at: usize, kind: u16, n: usize) -> Option<Vec<f32>> {
    let out: Vec<f32> = match kind & 0xF {
        0 => b.get(at..at.checked_add(n)?)?.iter().map(|t| *t as f32).collect(),
        1 => (0..n).map(|i| num(b, at + i * 2, 2) as f32).collect(),
        2 => {
            let (from, to) = (num(b, at, 2) as usize, num(b, at + 2, 2) as usize);
            (0..=to.checked_sub(from)?).filter(|i| b.get(at + 4 + i / 8).is_some_and(|v| v >> (i % 8) & 1 == 1)).map(|i| (from + i) as f32).collect()
        }
        _ => return None,
    };
    (out.len() == n).then_some(out)
}

/// A turn in 48 bits: the largest of its four numbers is left out, the others take 15 bits each.
fn small_turn(b: &[u8], at: usize) -> [f32; 4] {
    let v = num(b, at, 6);
    let largest = (v >> 46) as usize & 3;
    let mut q = [0.0f32; 4];
    for (k, i) in (0..4).filter(|i| *i != largest).enumerate() {
        q[i] = (v >> (15 * k) & 0x7FFF) as f32 / 23170.0 - std::f32::consts::FRAC_1_SQRT_2;
    }
    q[largest] = (1.0 - q.iter().map(|v| v * v).sum::<f32>()).max(0.0).sqrt();
    q
}

impl Clip {
    /// A movement at `at`, which begins with "#dba" or "#caf"; also where the next one begins.
    fn read(b: &[u8], at: usize) -> Option<(Self, usize)> {
        matches!(b.get(at..at + 4)?, b"#dba" | b"#caf").then_some(())?;
        let n = num(b, at + 4, 2) as usize;
        let table = at + 12 + n * 4;
        let mut clip = Self::default();
        for i in 0..n {
            let c = table + i * 24;
            let mut track = Track::default();
            let keys = |at: usize| Some((num(b, at, 2) as usize, num(b, at + 2, 2) as u16, c.checked_add(count(b, at + 4))?, c.checked_add(count(b, at + 8))?));
            let (n, kind, time, data) = keys(c)?;
            if n > 0 {
                let turn = |k: usize| match kind >> 8 {
                    0x80 => Some(floats(b, data + k * 16)),
                    0x82 => Some(small_turn(b, data + k * 6)),
                    _ => None,
                };
                track.turns = times(b, time, kind, n)?.into_iter().enumerate().map(|(k, t)| Some((t, turn(k)?))).collect::<Option<_>>()?;
            }
            let (n, kind, time, data) = keys(c + 12)?;
            if n > 0 {
                // per axis a scale and where it starts; a scale beyond all measure: the axis stands still
                let (scale, from): (Point, Point) = (floats(b, data), floats(b, data + 12));
                let still = scale.map(|s| s.abs() >= 1e30);
                let step = |i: usize, nth: usize| from[i] + scale[i] * num(b, data + 24 + nth * 2, 2) as f32;
                let way = |k: usize| match kind >> 8 {
                    0xC0 => Some(floats(b, data + k * 12)),
                    // key by key, all three axes
                    0xC1 => Some(std::array::from_fn(|i| step(i, k * 3 + i))),
                    // axis by axis: all keys of the first one that moves, then all of the next
                    0xC2 => Some(std::array::from_fn(|i| if still[i] { from[i] } else { step(i, still[..i].iter().filter(|s| !**s).count() * n + k) })),
                    _ => None,
                };
                track.ways = times(b, time, kind, n)?.into_iter().enumerate().map(|(k, t)| Some((t, way(k)?))).collect::<Option<_>>()?;
            }
            let last = track.turns.last().map_or(0.0, |k| k.0).max(track.ways.last().map_or(0.0, |k| k.0));
            clip.end = clip.end.max(last);
            clip.tracks.insert(num(b, at + 12 + i * 4, 4) as u32, track);
        }
        Some((clip, table + n * 24))
    }

    /// The same movement the other way round.
    fn backwards(mut self) -> Self {
        let end = self.end;
        for t in self.tracks.values_mut() {
            t.turns.iter_mut().for_each(|k| k.0 = end - k.0);
            t.turns.reverse();
            t.ways.iter_mut().for_each(|k| k.0 = end - k.0);
            t.ways.reverse();
        }
        self
    }
}

// ---- models ----

/// A named piece, and the one it hangs on, which always stands before it in `Model::order`.
struct Joint {
    name: String,
    sum: u32,
    on: Option<usize>,
    rest: Place,
}

/// Points of one form: each belongs to a joint and is seen from it.
#[derive(Default)]
struct Form {
    points: Vec<(Point, usize)>,
    faces: Vec<[usize; 3]>,
}

struct Model {
    joints: Vec<Joint>,
    /// Parents before their children.
    order: Vec<usize>,
    form: Form,
    clips: Clips,
}

/// Every movement a model knows by name.
#[derive(Default)]
struct Clips(Vec<(String, String)>, Vec<String>);

/// Parents first; a ring in a broken file leaves its joints out.
fn order(joints: &[Joint]) -> Vec<usize> {
    let mut below: Vec<Vec<usize>> = vec![Vec::new(); joints.len()];
    let mut out = Vec::new();
    for (i, j) in joints.iter().enumerate() {
        match j.on {
            Some(on) => below[on].push(i),
            None => out.push(i),
        }
    }
    let mut at = 0;
    while at < out.len() {
        out.extend(below[out[at]].iter());
        at += 1;
    }
    out
}

impl Model {
    /// Where every joint is at every step of the way; `end` in frames.
    fn way(&self, clip: Option<&Clip>, end: f32) -> Vec<Vec<Place>> {
        let mut out = vec![vec![STAY; STEPS + 1]; self.joints.len()];
        for i in &self.order {
            let j = &self.joints[*i];
            let rest = j.on.map_or(j.rest, |on| chain(&back(&self.joints[on].rest), &j.rest));
            let track = clip.and_then(|c| c.tracks.get(&j.sum));
            for k in 0..=STEPS {
                let own = match track {
                    Some(t) => moved(&rest, t, k as f32 / STEPS as f32 * end),
                    None => rest,
                };
                out[*i][k] = j.on.map_or(own, |on| chain(&out[on][k], &own));
            }
        }
        out
    }

    fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name.eq_ignore_ascii_case(name))
    }
}

/// `rest` with what the track tells at a frame; what it does not tell stays, also its size.
fn moved(rest: &Place, t: &Track, at: f32) -> Place {
    let mut out = *rest;
    if let Some(q) = between(&t.turns, at) {
        let turn = place(q, [0.0; 3]);
        for k in 0..3 {
            let size = (0..3).map(|r| rest[r][k] * rest[r][k]).sum::<f32>().sqrt();
            (0..3).for_each(|r| out[r][k] = turn[r][k] * size);
        }
    }
    if let Some(p) = between(&t.ways, at) {
        (0..3).for_each(|r| out[r][3] = p[r]);
    }
    out
}

/// The pieces of a `.cga`.
fn joints(b: &[u8]) -> Option<Vec<Joint>> {
    let at = block(b, &[0x7069_7FDA])?;
    let n = count(b, at + 4);
    let first = at + 64;
    let names = first.checked_add(n.checked_mul(208)?)?.checked_add(count(b, at + 12).checked_mul(2)?)?.checked_add(count(b, at + 16).checked_mul(2)?)?;
    let mut names = b.get(names..)?.split(|c| *c == 0).map(|w| String::from_utf8_lossy(w).into_owned());
    let out: Vec<Joint> = (0..n)
        .map(|i| first + i * 208)
        .map(|p| {
            let name = names.next().unwrap_or_default();
            let on = num(b, p + 116, 2) as usize;
            // where it is in the model; the same as seen from its parent follows
            let m: [f32; 12] = floats(b, p);
            Joint { sum: crc(&name), name, on: (on < n).then_some(on), rest: std::array::from_fn(|r| std::array::from_fn(|c| m[r * 4 + c])) }
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// The bones of a `.chr` or `.skin`.
fn bones(b: &[u8]) -> Option<Vec<Joint>> {
    let at = block(b, &[0xC201_1111])?;
    let n = count(b, at);
    let names = at.checked_add(4)?.checked_add(n.checked_mul(68)?)?;
    let mut names = b.get(names..)?.split(|c| *c == 0).map(|w| String::from_utf8_lossy(w).into_owned());
    let out: Vec<Joint> = (0..n)
        .map(|i| at + 4 + i * 68)
        .map(|p| {
            let on = count(b, p + 8);
            Joint { sum: num(b, p, 4) as u32, name: names.next().unwrap_or_default(), on: (on < n).then_some(on), rest: place(floats(b, p + 40), floats(b, p + 56)) }
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// The points of a `.cgam`, or of a `.skinm` with its bones.
fn form(b: &[u8], bones: Option<&[Joint]>) -> Option<Form> {
    let at = block(b, &[0xB875_7777])?;
    let (points, corners, pieces) = (count(b, at + 8), count(b, at + 12), count(b, at + 16));
    if points.max(corners).max(pieces) > b.len() {
        return None;
    }
    let (low, high): (Point, Point) = (floats(b, at + 48), floats(b, at + 60));
    let first = at + 168;
    let mut next = first + pieces * 48;
    let mut streams: HashMap<u32, (usize, usize)> = HashMap::new();
    while next + 8 <= b.len() {
        let (id, size) = (num(b, next, 4) as u32, count(b, next + 4));
        let n = if id == 0xEECD_C168 { corners } else { points };
        if !(1..=64).contains(&size) || next + 8 + n * size > b.len() {
            break;
        }
        streams.insert(id, (next + 8, size));
        next = (next + 8 + n * size).next_multiple_of(8);
    }
    let (spots, wide) = *[0xB3A7_0D5E, 0x9132_9AE9].iter().find_map(|id| streams.get(id))?;
    let (index, step) = *streams.get(&0xEECD_C168)?;
    let spot = |i: usize| -> Point {
        if wide == 20 {
            return floats(b, spots + i * wide);
        }
        std::array::from_fn(|k| {
            let v = num(b, spots + i * wide + k * 2, 2) as i16 as f32 / 32767.0;
            (low[k] + high[k]) / 2.0 + v * (high[k] - low[k]) / 2.0
        })
    };
    let mut out = Form { points: (0..points).map(|i| (spot(i), 0)).collect(), faces: Vec::new() };
    let mut on = vec![0; points];
    for p in (0..pieces).map(|i| first + i * 48) {
        // the numbers of a piece count from here: they have 16 bits, and there may be more points
        let base = count(b, p + 16);
        let from = count(b, p + 4);
        for k in (from..from.saturating_add(count(b, p + 8)).min(corners.saturating_sub(2))).step_by(3) {
            let f: [usize; 3] = std::array::from_fn(|c| base + num(b, index + (k + c) * step, step) as usize);
            if f.iter().all(|i| *i < points) {
                out.faces.push(f);
            }
        }
        // a piece names the joint its points belong to
        let from = count(b, p + 12).min(points);
        on[from..from.saturating_add(count(b, p + 20)).min(points)].fill(num(b, p + 2, 2) as usize);
    }
    match bones {
        None => out.points.iter_mut().zip(on).for_each(|(p, on)| p.1 = on),
        Some(bones) => {
            // the parts of a leg are stiff: every point goes with the bone that pulls most
            // shortcut: a hose between two bones breaks there instead of bending
            let (list, each) = *[0x677C_7B23, 0x6ECA_3708, 0x9D51_C5EE].iter().find_map(|id| streams.get(id))?;
            let ways: Vec<Place> = bones.iter().map(|j| back(&j.rest)).collect();
            for (i, p) in out.points.iter_mut().enumerate() {
                let at = list + i * each;
                // so many bones, then how much each pulls
                let (n, size) = match each {
                    8 => (4, 1),
                    12 => (4, 2),
                    24 => (8, 2),
                    _ => (1, 2),
                };
                let most = (0..n).max_by_key(|k| (num(b, at + n * size + k, 1), std::cmp::Reverse(*k))).unwrap_or(0);
                p.1 = num(b, at + if n > 1 { most * size } else { 0 }, size) as usize;
                p.0 = put(ways.get(p.1)?, p.0);
            }
        }
    }
    Some(out)
}

// ---- files ----

/// Whether a ship may need the file.
fn wanted(name: &[u8]) -> bool {
    let ends = [&b".cga"[..], b".cgam", b".cgf", b".cgfm", b".chr", b".skin", b".skinm", b".cdf", b".chrparams", b".dba", b".caf", b".adb"];
    name.eq_ignore_ascii_case(DATABASE.as_bytes()) || ends.iter().any(|e| name.len() > e.len() && name[name.len() - e.len()..].eq_ignore_ascii_case(e))
}

/// As the archive writes it: "Data\…" with backslashes, in small letters.
fn full(path: &str) -> String {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let path = path.trim_start_matches('\\');
    if path.starts_with("data\\") { path.into() } else { format!("data\\{path}") }
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or((path, ""))
}

/// Tells which game a model was made from, and by which version of this file.
pub fn stamp(game: &Path) -> Option<String> {
    Some(format!("{FORMAT} {}", crate::gamedata::stamp(game)?))
}

/// Where the model of a ship is kept. `None` for a name that is none: it becomes a file's.
pub fn file(folder: &Path, channel: &str, class: &str) -> Option<PathBuf> {
    // the class comes from the telemetry: plain, or it is none
    let plain = |s: &str| (1..=80).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    // the channel is the name of a folder that is there. It may have a dot or a space ("4.0_PREVIEW", a copy of
    // LIVE), which up to 0.5.2 left such a channel without any model; it only must lead nowhere else
    let one = |s: &str| !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':']);
    (one(channel) && plain(class)).then(|| folder.join("ships").join(channel).join(format!("{}.bin", class.to_ascii_lowercase())))
}

/// The model kept from an earlier read, and whether it was made from the game of this stamp.
pub fn kept(file: &Path, stamp: &str) -> Option<(Vec<u8>, bool)> {
    let mut b = std::fs::read(file).ok()?;
    let end = b.iter().position(|c| *c == b'\n')?;
    let fresh = &b[..end] == stamp.as_bytes();
    b.drain(..=end);
    Ship::read(&b)?;
    Some((b, fresh))
}

/// The model kept for a ship. The computer's pilots have ships of their own, which a player may still board
/// (`DRAK_Cutlass_Black_PU_AI_CRIM`): they show the one their name begins with.
pub fn find(folder: &Path, channel: &str, class: &str) -> Option<Vec<u8>> {
    let mut name = class;
    loop {
        if let Some((ship, _)) = file(folder, channel, name).and_then(|f| kept(&f, "")) {
            return Some(ship);
        }
        name = name.rsplit_once('_')?.0;
    }
}

/// Tells which game all models were made from.
fn note(folder: &Path, channel: &str) -> PathBuf {
    folder.join("ships").join(channel).join("all.txt")
}

/// Whether there is a model of every ship of this game.
pub fn complete(folder: &Path, game: &Path) -> bool {
    stamp(game).is_some_and(|s| std::fs::read_to_string(note(folder, &crate::gamelog::channel(game))).is_ok_and(|n| n == s))
}

/// How far `make` is.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub all: AtomicUsize,
}

/// Reads the game's archive and makes the models of all ships out of it, into our `folder`. Only with the
/// player's word, like the catalogue. False when it ended early because `go` said no; what is made by then
/// stays, and the next call makes the rest.
pub fn make(game: &Path, folder: &Path, go: &(dyn Fn() -> bool + Sync), progress: &Progress) -> Result<bool, String> {
    let stamp = stamp(game).ok_or_else(|| tr("No game found").to_string())?;
    let channel = crate::gamelog::channel(game);
    let data = Game::open(game)?;
    let names = data.ships();
    progress.all.store(names.len(), Relaxed);
    // the ships that have a model of this game by now: kept from an earlier run, or made in this one
    let (next, fresh) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // paints and special issues mostly look the same: they share one file on the disk
    let known: Mutex<HashMap<u64, PathBuf>> = Mutex::default();
    let work = || -> Result<bool, String> {
        while let Some(name) = names.get(next.fetch_add(1, Relaxed)) {
            if !go() {
                return Ok(false);
            }
            if let Some(file) = file(folder, &channel, name) {
                if kept(&file, &stamp).is_some_and(|k| k.1) {
                    fresh.fetch_add(1, Relaxed);
                } else if let Ok((ship, _)) = data.ship(name) {
                    let bytes = [stamp.as_bytes(), b"\n", &ship.write()].concat();
                    let mut known = known.lock().unwrap();
                    let written = match known.entry(BuildHasherDefault::<DefaultHasher>::default().hash_one(&bytes)) {
                        Entry::Occupied(same) => {
                            let _ = std::fs::remove_file(&file);
                            std::fs::hard_link(same.get(), &file).or_else(|_| crate::gamedata::keep(&file, &bytes))
                        }
                        Entry::Vacant(new) => crate::gamedata::keep(&file, &bytes).map(|()| {
                            new.insert(file.clone());
                        }),
                    };
                    written.map_err(|e| format!("{}: {e}", file.display()))?;
                    fresh.fetch_add(1, Relaxed);
                }
            }
            progress.done.fetch_add(1, Relaxed);
        }
        Ok(true)
    };
    // a quarter of the processor, so the PC stays free for other things (the user's choice)
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 4).clamp(1, 4);
    let runs = std::thread::scope(|s| {
        let runs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        // one that died is no "the game was started": that began the same work again at once, without an end
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err(broken()))).collect()
    });
    let whole = ended(runs, fresh.load(Relaxed))?;
    if whole {
        let note = note(folder, &channel);
        crate::gamedata::keep(&note, stamp.as_bytes()).map_err(|e| format!("{}: {e}", note.display()))?;
    }
    Ok(whole)
}

/// What the workers of `make` came to: the error of any of them, else whether all went through their list.
/// `fresh`: the ships that have a model of this game by now. A file that cannot be written is an error and
/// no silence (up to 0.5.2 the export then began anew without an end, or never said that models are missing).
fn ended(runs: Vec<Result<bool, String>>, fresh: usize) -> Result<bool, String> {
    let mut whole = true;
    for run in runs {
        whole &= run?;
    }
    // not one: the files are not what they were. Models from before a patch are no sign that this game reads
    if whole && fresh == 0 { Err(broken()) } else { Ok(whole) }
}

/// The game's files and its database, ready for any number of ships.
pub struct Game {
    files: Archive,
    db: Db,
    entities: HashMap<String, At>,
}

impl Game {
    pub fn open(game: &Path) -> Result<Self, String> {
        let files = Archive::open(&game.join("Data.p4k"), wanted)?;
        let db = Db::read(files.get(DATABASE)?)?;
        let entities = db.all("EntityClassDefinition").map(|(r, a)| (r.name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase(), a)).collect();
        Ok(Self { files, db, entities })
    }

    /// Every ship a player can fly, also special issues; not those of the computer's pilots, wrecks and the like.
    fn ships(&self) -> Vec<String> {
        let flown = |n: &str| {
            !n.split('_').any(|w| ["pu", "ai", "ea"].contains(&w)) && !["template", "unmanned", "derelict", "debris", "destruct", "tutorial"].iter().any(|w| n.contains(w))
        };
        let ship = |a: At| self.component(a, "VehicleComponentParams").is_some_and(|v| self.db.text(v, "movementClass") == "Spaceship");
        let mut names: Vec<String> = self.entities.iter().filter(|(n, a)| flown(n) && ship(**a)).map(|(n, _)| n.clone()).collect();
        names.sort();
        names
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(&full(path)).ok()
    }

    /// The finest form of a file with at most `most` faces, or the coarsest there is.
    fn form(&self, path: &str, bones: Option<&[Joint]>, most: usize) -> Option<Form> {
        let (stem, end) = split(path);
        let mut names = (0..=6).rev().map(|n| if n == 0 { format!("{stem}.{end}m") } else { format!("{stem}_lod{n}.{end}m") }).filter(|n| self.files.has(&full(n)));
        let mut best = form(&self.file(&names.next()?)?, bones)?;
        for name in names {
            match self.file(&name).and_then(|b| form(&b, bones)) {
                Some(f) if f.faces.len() <= most => best = f,
                _ => break,
            }
        }
        Some(best)
    }

    fn model(&self, path: &str, most: usize) -> Option<Model> {
        let (stem, end) = split(path);
        if !end.eq_ignore_ascii_case("cdf") {
            let b = self.file(path)?;
            let joints = joints(&b)?;
            let mut form = self.form(path, None, most)?;
            form.points.iter_mut().for_each(|p| p.1 = p.1.min(joints.len() - 1));
            return Some(Model { order: order(&joints), joints, form, clips: self.clips(&format!("{stem}.chrparams"), 0) });
        }
        let list = Node::read(&self.file(path)?)?;
        let skeleton = list.find("Model")?.get("File").to_string();
        let joints = bones(&self.file(&skeleton)?)?;
        let mut all = Form::default();
        let skins: Vec<&Node> = list.find("AttachmentList")?.all("Attachment").filter(|a| a.get("Type") == "CA_SKIN").collect();
        for skin in &skins {
            let Some(own) = self.file(skin.get("Binding")).and_then(|b| bones(&b)) else { continue };
            let Some(form) = self.form(skin.get("Binding"), Some(&own), most / skins.len()) else { continue };
            let first = all.points.len();
            // the skin has a list of bones of its own
            let known: Vec<usize> = own.iter().map(|o| joints.iter().position(|j| j.sum == o.sum).unwrap_or(0)).collect();
            all.points.extend(form.points.into_iter().map(|(p, on)| (p, known[on])));
            all.faces.extend(form.faces.into_iter().map(|f| f.map(|i| i + first)));
        }
        Some(Model { order: order(&joints), joints, form: all, clips: self.clips(&format!("{}.chrparams", split(&skeleton).0), 0) })
    }

    fn clips(&self, path: &str, depth: usize) -> Clips {
        let mut out = Clips::default();
        let Some(list) = self.file(path).and_then(|b| Node::read(&b)) else { return out };
        let mut folder = String::new();
        for a in list.find("AnimationList").iter().flat_map(|l| l.all("Animation")) {
            let path = a.get("path");
            match a.get("name") {
                "#filepath" => folder = path.trim_end_matches(['/', '\\']).into(),
                "$TracksDatabase" => out.1.push(path.into()),
                "$Include" if depth < 4 => {
                    let more = self.clips(path, depth + 1);
                    out.0.extend(more.0);
                    out.1.extend(more.1);
                }
                name if name.starts_with(['$', '#']) => {}
                // all there are, in the folder and in the bases named so far
                "*" => {
                    let folder = full(&format!("{folder}/"));
                    let bases = out.1.iter().filter_map(|b| Self::movements(&self.file(b)?).map(|m| m.into_iter().map(|m| m.0).collect::<Vec<_>>())).flatten();
                    let all: Vec<String> = self.files.names().filter(|n| n.starts_with(&folder) && n.ends_with(".caf")).cloned().chain(bases).collect();
                    out.0.extend(all.into_iter().map(|p| (split(&p).0.rsplit('\\').next().unwrap_or_default().to_string(), p)));
                }
                name => out.0.push((name.into(), full(&format!("{folder}/{path}")))),
            }
        }
        out
    }

    /// The movements of a base: what each is called and where it begins.
    fn movements(b: &[u8]) -> Option<Vec<(String, usize)>> {
        let (mut at, names) = (block(b, &[0x194F_BC50])? + 4, block(b, &[0xF735_1608])?);
        // so many entries of 44 bytes and more, some zeros, then the names
        let list = b.get(names.checked_add(4)?.checked_add(count(b, names).checked_mul(44)?)?..)?;
        let mut out = Vec::new();
        for name in list.split(|c| *c == 0).filter(|w| w.len() > 11 && w[..11].eq_ignore_ascii_case(b"animations/")) {
            if b.get(at..at + 4)? != b"#dba" {
                break;
            }
            out.push((full(&String::from_utf8_lossy(name)), at));
            at += 12 + num(b, at + 4, 2) as usize * 28;
        }
        Some(out)
    }

    /// The movement a model calls `name`.
    fn clip(&self, clips: &Clips, name: &str) -> Option<Clip> {
        let path = &clips.0.iter().find(|c| c.0.eq_ignore_ascii_case(name))?.1;
        if let Some(b) = self.file(path) {
            let at = block(&b, &[0xA949_6CB5])?;
            return [at, at + 4].iter().find_map(|at| Clip::read(&b, *at)).map(|c| c.0);
        }
        // some models do not name the base their movements are in: then it bears the name of a folder above
        let above = path.match_indices('\\').skip(4).map(|(at, _)| format!("{}.dba", &path[..at])).collect::<Vec<_>>();
        clips.1.iter().chain(above.iter().rev()).find_map(|base| {
            let b = self.file(base)?;
            let at = Self::movements(&b)?.into_iter().find(|m| m.0 == *path)?.1;
            Clip::read(&b, at).map(|c| c.0)
        })
    }

    /// The gear going out, as a model's own list tells it by name.
    fn out_by_name(&self, clips: &Clips, gear: bool) -> Option<Clip> {
        let has = |name: &str, words: &[&str]| words.iter().any(|w| name.to_ascii_lowercase().contains(w));
        let of = |words: &[&str]| clips.0.iter().filter(|c| (!gear || has(&c.0, &["gear", "landing"])) && has(&c.0, words)).find_map(|c| self.clip(clips, &c.0));
        of(&["extend", "deploy"]).or_else(|| of(&["open"])).or_else(|| of(&["retract", "close"]).map(Clip::backwards))
    }

    /// The same for the hull, as the ship's list of movements tells it.
    fn out_by_list(&self, clips: &Clips, list: &str, fragment: &str, tag: &str) -> Option<Clip> {
        let list = Node::read(&self.file(&format!("Animations/Mannequin/ADB/{list}"))?)?;
        let kinds = list.find("FragmentList")?.all(fragment).flat_map(|f| f.all("Fragment")).filter(|f| f.get("FragTags").eq_ignore_ascii_case(tag)).collect::<Vec<_>>();
        kinds.iter().flat_map(|f| f.all("AnimLayer")).flat_map(|l| l.all("Animation")).find_map(|a| {
            let clip = self.clip(clips, a.get("name"))?;
            Some(if a.get("speed").starts_with('-') { clip.backwards() } else { clip })
        })
    }

    fn component(&self, entity: At, kind: &str) -> Option<At> {
        self.db.objects(entity, "Components").into_iter().find(|c| self.db.kind(*c) == kind)
    }

    /// Path of an entity's model; may be empty.
    fn shape(&self, entity: At) -> Option<String> {
        let g = self.component(entity, "SGeometryResourceParams")?;
        let at = ["Geometry", "Geometry", "Geometry"].iter().try_fold(g, |a, n| self.db.object(a, n))?;
        Some(self.db.text(at, "path"))
    }

    /// The model of a ship by the name the telemetry gives it, and what had to be left out.
    pub fn ship(&self, class: &str) -> Result<(Ship, Vec<String>), String> {
        let d = &self.db;
        let mut notes = Vec::new();
        let ship = *self.entities.get(&class.to_ascii_lowercase()).ok_or_else(|| tr("The game's data do not know this ship").to_string())?;
        let hull = self.shape(ship).and_then(|p| self.model(&p, HULL)).ok_or_else(broken)?;
        let gear = self.component(ship, "VehicleComponentParams").and_then(|v| d.follow(v, "landingSystem"));
        let list = self.component(ship, "SAnimationControllerParams").map(|c| d.text(c, "AnimationDatabase")).unwrap_or_default();

        let doors = gear
            .and_then(|g| self.out_by_list(&hull.clips, &list, &d.text(g, "fragment"), &d.text(g, "fragmentDeploy")))
            .or_else(|| self.out_by_name(&hull.clips, true));
        let legs: Vec<(usize, bool, Model, Option<Clip>)> = gear
            .iter()
            .flat_map(|g| d.objects(*g, "gears"))
            .filter_map(|g| {
                let (path, on) = (d.text(d.object(g, "geometry")?, "path"), d.text(g, "bone"));
                let (Some(on), Some(model)) = (hull.joint(&on), self.model(&path, LEG)) else {
                    notes.push(format!("leg {path} on {on}"));
                    return None;
                };
                let clip = self.out_by_name(&model.clips, false);
                if clip.is_none() {
                    notes.push(format!("no movement for {path}"));
                }
                Some((on, d.num(g, "alwaysVisible") != 0.0, model, clip))
            })
            .collect();
        let end = legs.iter().filter_map(|l| l.3.as_ref()).chain(&doors).map(|c| c.end).fold(0.0, f32::max);

        let mut build = Build { ship: Ship { secs: end / FRAMES, parts: vec![Part { way: vec![STAY], leg: false }], ..Default::default() }, ..Default::default() };
        let ways = hull.way(doors.as_ref(), end);
        let long = hull.form.points.iter().map(|(p, on)| put(&ways[*on][0], *p)[1]).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
        build.grain = ((long.1 - long.0) * GRAIN).max(0.002);
        if !build.add(&hull.form, &ways, false) {
            return Err(broken());
        }
        for (on, stays, model, clip) in &legs {
            let own: Vec<Vec<Place>> = model.way(clip.as_ref(), end).iter().map(|w| w.iter().zip(&ways[*on]).map(|(own, on)| chain(on, own)).collect()).collect();
            if !build.add(&model.form, &own, !stays && clip.is_some()) {
                notes.push("too many points for a leg".into());
            }
        }
        if let Some(l) = self.component(ship, "SEntityComponentDefaultLoadoutParams").and_then(|c| d.object(c, "loadout")) {
            let mut known = HashMap::new();
            self.carried(l, &hull, &ways, 0, &mut known, &mut build);
        }
        build.ship.soften();
        Ok((build.ship, notes))
    }

    /// Adds what hangs on a model as the maker delivers it, and what hangs on that.
    fn carried(&self, loadout: At, on: &Model, ways: &[Vec<Place>], depth: usize, known: &mut HashMap<String, Option<std::rc::Rc<Model>>>, build: &mut Build) {
        let d = &self.db;
        for e in d.objects(loadout, "entries") {
            let named = self.entities.get(&d.text(e, "entityClassName").to_ascii_lowercase()).copied();
            let Some(item) = named.or_else(|| d.follow(e, "entityClassReference")) else { continue };
            let kind = self.component(item, "SAttachableComponentParams").and_then(|c| d.object(c, "AttachDef")).map(|a| d.text(a, "Type")).unwrap_or_default();
            // shortcut: a port is taken for the joint of the same name; the few that name another one are left out
            let (true, Some(at)) = (OUTSIDE.contains(&kind.as_str()), on.joint(&d.text(e, "itemPortName"))) else { continue };
            let Some(path) = self.shape(item).filter(|p| !p.is_empty()) else { continue };
            let Some(model) = known.entry(path.clone()).or_insert_with(|| self.model(&path, ITEM).map(Into::into)).clone() else { continue };
            if depth == 0 {
                let spot = ways[at][0].map(|r| r[3]);
                match kind.as_str() {
                    "MainThruster" => build.ship.engines.push(spot),
                    "WeaponGun" | "WeaponMount" | "Turret" | "TurretBase" => build.ship.guns.push(spot),
                    _ => {}
                }
            }
            let own: Vec<Vec<Place>> = model.way(None, 0.0).iter().map(|w| w.iter().zip(&ways[at]).map(|(own, on)| chain(on, own)).collect()).collect();
            // full: the rest would not fit either
            if !build.add(&model.form, &own, false) {
                return;
            }
            if let Some(l) = d.object(e, "loadout").filter(|_| depth < 3) {
                self.carried(l, &model, &own, depth + 1, known, build);
            }
        }
    }
}

/// Puts the pieces together: what stays goes into one part, points in the same place become one.
#[derive(Default)]
struct Build {
    ship: Ship,
    known: HashMap<(u16, [i32; 3]), usize>,
    grain: f32,
}

impl Build {
    /// `false` and nothing added when there would be more points than the model can count.
    fn add(&mut self, form: &Form, ways: &[Vec<Place>], leg: bool) -> bool {
        let mut part_of: HashMap<usize, Option<u16>> = HashMap::new();
        let mut twice = HashSet::new();
        let (parts, points, faces) = (self.ship.parts.len(), self.ship.points.len(), self.ship.faces.len());
        for f in &form.faces {
            let corners = f.map(|i| {
                let (p, on) = form.points[i];
                let way = &ways[on];
                let part = *part_of.entry(on).or_insert_with(|| {
                    let still = way.iter().all(|w| w.iter().flatten().zip(way[0].iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-3));
                    (leg || !still).then(|| {
                        self.ship.parts.push(Part { way: if still { vec![way[0]] } else { way.clone() }, leg });
                        self.ship.parts.len() as u16 - 1
                    })
                });
                let (part, p) = part.map_or_else(|| (0, put(&way[0], p)), |n| (n, p));
                let key = (part, p.map(|v| (v / self.grain).round() as i32));
                *self.known.entry(key).or_insert_with(|| {
                    self.ship.points.push((p, part));
                    self.ship.points.len() - 1
                })
            });
            if self.ship.points.len() > u16::MAX as usize || self.ship.parts.len() > u16::MAX as usize {
                self.ship.parts.truncate(parts);
                self.ship.points.truncate(points);
                self.ship.faces.truncate(faces);
                self.known.retain(|_, i| *i < points);
                return false;
            }
            let mut same = corners;
            same.sort_unstable();
            if corners[0] != corners[1] && corners[1] != corners[2] && corners[0] != corners[2] && twice.insert(same) {
                self.ship.faces.push(corners.map(|i| i as u16));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{picture, Paint, View, FINE};
    use eframe::egui::Color32;

    fn put32(b: &mut Vec<u8>, v: &[u32]) {
        v.iter().for_each(|v| b.extend(v.to_le_bytes()));
    }

    fn putf(b: &mut Vec<u8>, v: &[f32]) {
        v.iter().for_each(|v| b.extend(v.to_le_bytes()));
    }

    /// A model file of one block.
    fn ivo(id: u32, body: &[u8]) -> Vec<u8> {
        let mut b = b"#ivo".to_vec();
        put32(&mut b, &[0x900, 1, 16, id, 0x900, 32, 0]);
        b.extend(body);
        b
    }

    /// A body, and a door that hangs on it half a metre to the right.
    fn pieces() -> Vec<u8> {
        let mut b = Vec::new();
        put32(&mut b, &[0, 2, 2, 0, 0, 10, 0, 0]);
        b.resize(64, 0);
        for (x, on) in [(1.0f32, 0xFFFFu16), (1.5, 0)] {
            let from = b.len();
            putf(&mut b, &[1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
            b.resize(from + 116, 0);
            b.extend(on.to_le_bytes());
            b.resize(from + 208, 0);
        }
        b.extend(b"Body\0Door\0");
        ivo(0x7069_7FDA, &b)
    }

    /// Two triangles, one on each piece; the numbers of the second count from its own first point.
    fn points() -> Vec<u8> {
        let mut b = Vec::new();
        put32(&mut b, &[0, 5, 6, 6, 2, 0]);
        putf(&mut b, &[0.0; 6]);
        putf(&mut b, &[-1.0, -1.0, -1.0, 1.0, 1.0, 1.0]);
        b.resize(168, 0);
        for (node, first) in [(0u32, 0u32), (1, 3)] {
            put32(&mut b, &[node << 16, first, 3, first, first, 3, 0, 0, 0, 0, 0, 0]);
        }
        put32(&mut b, &[0xEECD_C168, 2]);
        [0u16, 1, 2, 0, 1, 2].iter().for_each(|i| b.extend(i.to_le_bytes()));
        b.resize(b.len().next_multiple_of(8), 0);
        put32(&mut b, &[0xB3A7_0D5E, 16]);
        for p in [[0i16, 0, 0], [32767, 0, 0], [0, 32767, 0], [0, 0, 0], [32767, 0, 0], [0, 0, 32767]] {
            p.iter().for_each(|v| b.extend(v.to_le_bytes()));
            b.extend([0; 10]);
        }
        ivo(0xB875_7777, &b)
    }

    /// The door goes out by 2 m within 10 frames, with keys at 0, 4 and 10, sinks by 1 m meanwhile and comes up
    /// again, and turns by a quarter.
    fn movement() -> Vec<u8> {
        // first all of x, then all of z
        movement_as(0xC242, &[0, 1000, 2000, 0, 1000, 0])
    }

    /// ... with its three ways in the form `kind` tells, as these numbers behind their scale and start.
    fn movement_as(kind: u16, numbers: &[u16]) -> Vec<u8> {
        let mut b = b"#dba".to_vec();
        b.extend([1, 0, 0x55, 0xAA, 0, 0, 0, 0]);
        put32(&mut b, &[crc("Door")]);
        // two turns, frames as bytes, right behind the table; then three ways with bits
        [2u16, 0x8040].iter().for_each(|v| b.extend(v.to_le_bytes()));
        put32(&mut b, &[24, 28]);
        [3u16, kind].iter().for_each(|v| b.extend(v.to_le_bytes()));
        put32(&mut b, &[60, 68]);
        b.extend([0, 10, 0, 0]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        putf(&mut b, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half, half]);
        b.extend([0, 0, 10, 0, 0b0001_0001, 0b0000_0100, 0, 0]);
        putf(&mut b, &[0.001, f32::MAX, -0.001, 0.5, 7.0, 0.0]);
        numbers.iter().for_each(|v| b.extend(v.to_le_bytes()));
        b
    }

    /// The same door three times: its positions axis by axis (0xC2), key by key (0xC1) and as plain numbers
    /// (0xC0). Read key by key where they stood axis by axis, legs jumped and moved twice on 85 ships
    /// (2026-12-29), and only the first form had a test.
    #[test]
    fn positions_are_read_in_each_of_their_forms() {
        let ways = |b: &[u8]| Clip::read(b, 0).unwrap().0.tracks[&crc("Door")].ways.clone();
        let by_axis = ways(&movement());
        let near = |a: &[(f32, Point)]| a.len() == 3 && a.iter().zip(&by_axis).all(|(a, b)| a.0 == b.0 && (0..3).all(|k| (a.1[k] - b.1[k]).abs() < 1e-4));
        assert_eq!(by_axis.iter().map(|k| k.0).collect::<Vec<_>>(), [0.0, 4.0, 10.0]);
        assert!(near(&[(0.0, [0.5, 7.0, 0.0]), (4.0, [1.5, 7.0, -1.0]), (10.0, [2.5, 7.0, 0.0])]), "{by_axis:?}");
        // x, y and z of each key in turn; the axis that stands still has a number all the same
        let by_key = ways(&movement_as(0xC142, &[0, 0, 0, 1000, 0, 1000, 2000, 0, 0]));
        assert!(near(&by_key), "{by_key:?}");
        // no scale and no start: three numbers for each key, right where those would stand
        let mut plain = movement_as(0xC042, &[]);
        plain.truncate(plain.len() - 24);
        putf(&mut plain, &[0.5, 7.0, 0.0, 1.5, 7.0, -1.0, 2.5, 7.0, 0.0]);
        assert!(near(&ways(&plain)), "{:?}", ways(&plain));
    }

    #[test]
    fn a_model_is_put_together_from_its_files() {
        let (joints, form) = (joints(&pieces()).unwrap(), form(&points(), None).unwrap());
        assert_eq!(joints.iter().map(|j| (j.name.as_str(), j.on)).collect::<Vec<_>>(), [("Body", None), ("Door", Some(0))]);
        assert_eq!(form.faces, [[0, 1, 2], [3, 4, 5]]);
        assert_eq!((form.points[1], form.points[5]), (([1.0, 0.0, 0.0], 0), ([0.0, 0.0, 1.0], 1)));
        let model = Model { order: order(&joints), joints, form, clips: Clips::default() };
        let (clip, end) = Clip::read(&movement(), 0).unwrap();
        assert_eq!((clip.end, end, clip.tracks.len()), (10.0, 40, 1));
        let way = model.way(Some(&clip), 10.0);
        let near = |a: Point, b: Point| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
        // from the body, which stays at 1: 0.5 further, 7 ahead, then 2 more to the right
        assert!(near(put(&way[1][0], [0.0; 3]), [1.5, 7.0, 0.0]) && near(put(&way[1][STEPS], [0.0; 3]), [3.5, 7.0, 0.0]), "{:?}", way[1]);
        // the key at frame 4: half the way out, 1 m down
        let [x, z] = [0, 2].map(|k| way[1][13][k][3]);
        assert!((x - 2.5).abs() < 0.1 && (z + 1.0).abs() < 0.1, "{x} {z}");
        // turned to the left by then
        assert!(near(put(&way[1][STEPS], [1.0, 0.0, 0.0]), [3.5, 8.0, 0.0]));
        assert!(near(put(&way[0][STEPS], [0.0; 3]), [1.0, 0.0, 0.0]));
        let back = model.way(Some(&clip.backwards()), 10.0);
        assert!(near(put(&back[1][0], [0.0; 3]), [3.5, 7.0, 0.0]) && near(put(&back[1][STEPS], [0.0; 3]), [1.5, 7.0, 0.0]));
        // without a movement every piece is where the file says
        assert!(near(put(&model.way(None, 0.0)[1][3], [0.0; 3]), [1.5, 0.0, 0.0]));

        let mut build = Build { ship: Ship { parts: vec![Part { way: vec![STAY], leg: false }], ..Default::default() }, grain: 0.01, ..Default::default() };
        assert!(build.add(&model.form, &way, false));
        assert_eq!((build.ship.parts.len(), build.ship.faces.len(), build.ship.points.len()), (2, 2, 6), "what stays and the door");
    }

    #[test]
    fn broken_files_are_no_models() {
        for (n, good) in [pieces(), points(), movement()].iter().enumerate() {
            let read = |b: &[u8]| match n {
                0 => joints(b).is_some(),
                1 => form(b, None).is_some(),
                _ => Clip::read(b, 0).is_some(),
            };
            assert!(read(good));
            (0..good.len()).for_each(|i| _ = read(&good[..i]));
            for i in 0..good.len() {
                for with in [0u8, 0x7f, 0xff] {
                    let mut bad = good.clone();
                    bad[i] = with;
                    // something else or nothing, but no panic and no endless loop
                    read(&bad);
                    bones(&bad);
                    Node::read(&bad);
                    Game::movements(&bad);
                }
            }
        }
    }

    #[test]
    fn small_turns_and_places_go_both_ways() {
        // the largest number is the last one: 3 in the two highest bits, the others in the middle
        let mid = (std::f32::consts::FRAC_1_SQRT_2 * 23170.0).round() as u64;
        let v = 3u64 << 46 | mid << 30 | mid << 15 | mid;
        let q = small_turn(&v.to_le_bytes(), 0);
        assert!(q[..3].iter().all(|v| v.abs() < 1e-4) && (q[3] - 1.0).abs() < 1e-4, "{q:?}");
        let p = place([0.5, 0.5, 0.5, 0.5], [1.0, 2.0, 3.0]);
        let there = put(&back(&p), put(&p, [4.0, 5.0, 6.0]));
        assert!(there.iter().zip([4.0, 5.0, 6.0]).all(|(a, b)| (a - b).abs() < 1e-4), "{there:?}");
        assert_eq!(crc("123456789"), 0xCBF4_3926);
    }

    #[test]
    fn packed_xml_is_read() {
        // <Params><Animation name="a"/></Params>
        let words = b"Params\0Animation\0name\0a\0";
        let mut b = b"CryXmlB\0".to_vec();
        let (nodes, attrs, inside, text) = (44u32, 100, 108, 112);
        put32(&mut b, &[text + words.len() as u32, nodes, 2, attrs, 1, inside, 1, text, words.len() as u32]);
        for (name, with, below, on) in [(0u32, 0u16, 1u16, u32::MAX), (7, 1, 0, 0)] {
            put32(&mut b, &[name, 0]);
            [with, below].iter().for_each(|v| b.extend(v.to_le_bytes()));
            put32(&mut b, &[on, 0, 0, 0]);
        }
        put32(&mut b, &[17, 22, 1]);
        b.extend(words);
        let n = Node::read(&b).unwrap();
        assert_eq!((n.name.as_str(), n.find("animation").unwrap().get("NAME"), n.get("x")), ("Params", "a", ""));
        for i in 0..b.len() {
            let mut bad = b.clone();
            bad[i] = 0;
            Node::read(&bad);
            Node::read(&b[..i]);
        }
        // an element inside itself
        b[108..112].fill(0);
        assert!(Node::read(&b).is_some());
    }

    #[test]
    fn a_kept_model_is_good_for_its_game_only() {
        let folder = std::env::temp_dir().join(format!("starmfd-ships-{}", std::process::id()));
        let at = file(&folder, "LIVE", "DEMO_Ship").unwrap();
        assert!(at.ends_with("ships/LIVE/demo_ship.bin"));
        assert!(["", "..", "a/b", "a\\b", "c:x", "a.b"].iter().all(|bad| file(&folder, "LIVE", bad).is_none()));
        assert!(["", ".", "..", "a/b", "a\\b", "c:x"].iter().all(|bad| file(&folder, bad, "A").is_none()));
        // a channel is a folder of the game: its name may have a dot or a space
        assert!(file(&folder, "4.0_PREVIEW", "A").is_some_and(|f| f.ends_with("ships/4.0_PREVIEW/a.bin")) && file(&folder, "LIVE - COPY", "A").is_some());
        assert!(kept(&at, "1 LIVE 100").is_none());
        assert!(find(&folder, "LIVE", "DEMO_Ship").is_none());
        let ship = Ship::sample().write();
        crate::gamedata::keep(&at, &[b"1 LIVE 100\n", &ship[..]].concat()).unwrap();
        assert_eq!(kept(&at, "1 LIVE 100"), Some((ship.clone(), true)));
        assert_eq!(kept(&at, "1 LIVE 200"), Some((ship.clone(), false)));
        assert_eq!(find(&folder, "LIVE", "DEMO_Ship_PU_AI_CRIM"), Some(ship));
        assert!(find(&folder, "LIVE", "DEMO_Shipyard").is_none() && find(&folder, "LIVE", "../DEMO_Ship").is_none());
        std::fs::write(&at, b"1 LIVE 100\nnonsense").unwrap();
        assert!(kept(&at, "1 LIVE 100").is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_export_that_failed_says_so() {
        assert_eq!(ended(vec![Ok(true), Ok(true)], 3), Ok(true));
        assert_eq!(ended(vec![Ok(true), Ok(false)], 3), Ok(false), "stopped for the game: the rest comes later");
        assert_eq!(ended(vec![Ok(false)], 0), Ok(false));
        // a full disk, or a worker that died: said once, not tried again and again
        assert_eq!(ended(vec![Ok(true), Err("disk full".into())], 3), Err("disk full".into()));
        assert_eq!(ended(vec![Ok(false), Err("disk full".into())], 0), Err("disk full".into()));
        // not one ship read, whatever is there from before a patch
        assert_eq!(ended(vec![Ok(true), Ok(true)], 0), Err(broken()));
        // a file that cannot be written tells why
        let blocked = std::env::temp_dir().join(format!("starmfd-keep-{}", std::process::id()));
        std::fs::write(&blocked, "a file where a folder should be").unwrap();
        assert!(crate::gamedata::keep(&blocked.join("all.txt"), b"x").is_err());
        std::fs::remove_file(blocked).unwrap();
    }

    /// `cargo test --release real_export -- --ignored --nocapture`: all of them, as the app makes them, into a
    /// folder of its own that is removed again; stopped once on the way.
    #[test]
    #[ignore]
    fn real_export() {
        let game = crate::gamedata::tests::real_game();
        let folder = std::env::temp_dir().join(format!("starmfd-export-{}", std::process::id()));
        let at = std::time::Instant::now();
        let first = Progress::default();
        assert_eq!(make(&game, &folder, &|| first.done.load(Relaxed) < 20, &first), Ok(false));
        assert!(!complete(&folder, &game));
        println!("stopped after {} in {:.1?}", first.done.load(Relaxed), at.elapsed());
        let (at, all) = (std::time::Instant::now(), Progress::default());
        assert_eq!(make(&game, &folder, &|| true, &all), Ok(true));
        assert!(complete(&folder, &game));
        println!("the rest of {} in {:.1?}", all.all.load(Relaxed), at.elapsed());
        let channel = crate::gamelog::channel(&game);
        assert!(find(&folder, &channel, "DRAK_Cutlass_Black_PU_AI_CRIM").is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// `SHIPS=aegs_gladius,krig SHIP_OUT=sheet.png cargo test real_ships -- --ignored --nocapture`: the ships
    /// of this PC's game whose name has one of the words (none: all), from above and from below, gear up and down.
    #[test]
    #[ignore]
    fn real_ships() {
        let game = Game::open(&crate::gamedata::tests::real_game()).unwrap();
        let words = std::env::var("SHIPS").unwrap_or_default().to_lowercase();
        let mut names = game.ships();
        names.retain(|n| words.split(',').any(|w| n.contains(w)));
        // paints and special issues share the hull
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(game.shape(game.entities[n])));
        let next = std::sync::atomic::AtomicUsize::new(0);
        let made = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let at = std::time::Instant::now();
                        let got = game.ship(name);
                        made.lock().unwrap().push((name.clone(), got, at.elapsed()));
                    }
                });
            }
        });
        let mut made = made.into_inner().unwrap();
        made.sort_by(|a, b| a.0.cmp(&b.0));
        let paint = Paint { dark: Color32::from_rgb(20, 45, 60), light: Color32::from_rgb(170, 230, 255), line: Color32::from_rgb(5, 15, 22) };
        let w: usize = std::env::var("SHIP_SIZE").map_or(230, |s| s.parse().unwrap());
        let h = w;
        let mut rows = Vec::new();
        for (name, got, took) in &made {
            match got {
                Err(e) => println!("{name}: {e}"),
                Ok((ship, notes)) => {
                    let bytes = ship.write();
                    assert_eq!(Ship::read(&bytes).map(|s| s.faces), Some(ship.faces.clone()), "{name}");
                    let legs = ship.parts.iter().filter(|p| p.leg).count();
                    println!("{name}: {} faces, {} parts, {legs} of legs, {:.1} s, {} KB, {took:.0?} {}", ship.faces.len(), ship.parts.len(), ship.secs, bytes.len() / 1024, notes.join("; "));
                    // for `SNAP_SHIP`
                    if let Ok(folder) = std::env::var("SHIP_BIN") {
                        std::fs::write(Path::new(&folder).join(format!("{name}.bin")), &bytes).unwrap();
                    }
                    if words != "" {
                        let at = std::time::Instant::now();
                        (0..20).for_each(|k| _ = picture(ship, k as f32 / 20.0, View { turn: 0.0, pitch: 0.4 }, paint, 1 + k % 2, [300, 300]));
                        println!("  300 x 300 points take {:.1?}", at.elapsed() / 20);
                    }
                    if std::env::var("SHIP_OUT").is_ok() {
                        let above = View { turn: 0.0, pitch: std::env::var("SHIP_PITCH").map_or(0.95, |s| s.parse().unwrap()) };
                        let behind = View { pitch: 0.0, ..above };
                        rows.push([(1.0, above), (1.0, behind), (0.5, behind), (0.0, behind)].map(|(out, view)| picture(ship, out, view, paint, FINE, [w, h]).0));
                    }
                }
            }
        }
        let Ok(out) = std::env::var("SHIP_OUT") else { return };
        for (n, rows) in rows.chunks(12).enumerate() {
            // two ships side by side
            let (wide, high) = (w * 8, h * rows.len().div_ceil(2));
            let mut rgba = vec![90u8; wide * high * 4];
            for (r, row) in rows.iter().enumerate() {
                for (c, img) in row.iter().enumerate() {
                    for (i, p) in img.pixels().iter().enumerate() {
                        let at = ((r / 2 * h + i / w) * wide + (r % 2 * 4 + c) * w + i % w) * 4;
                        let under = if (r / 2 + r % 2) % 2 == 0 { 58 } else { 74 };
                        (0..3).for_each(|k| rgba[at + k] = (p.to_array()[k] as u32 + under * (255 - p.a() as u32) / 255).min(255) as u8);
                        rgba[at + 3] = 255;
                    }
                }
            }
            use eframe::icon_data::IconDataExt as _;
            let png = eframe::egui::IconData { rgba, width: wide as u32, height: high as u32 }.to_png_bytes().unwrap();
            std::fs::write(out.replace(".png", &format!("-{n}.png")), png).unwrap();
        }
    }
}
