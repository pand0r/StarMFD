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
use crate::model::{chain, mix, put, Part, Place, Point, Ship, STAY};

/// Raise it when the models come out differently, so kept ones are made again.
const FORMAT: u32 = 5;

/// Steps of the gear's way that are kept, and of VTOL's.
const STEPS: usize = 32;
/// The finest model with at most this many faces is taken: for the hull, one leg, one thing it carries.
const HULL: usize = 45_000;
/// ... and up to this many where all of the ship still fits then: the game's coarse forms of many hulls have
/// lost their shape (L-21 Wolf: 15 000 faces, or 54 000; Intrepid: 44 000 crumpled ones, or 127 000) or whole
/// decks (Liberator: 41 000, or 170 000).
const FINE_HULL: usize = 180_000;
const LEG: usize = 5_000;
const ITEM: usize = 1_500;
/// Points closer together than this part of the ship's length become one: no instrument shows it larger.
const GRAIN: f32 = 1.0 / 420.0;

/// Things a ship carries that show on the outside; what is not in here (seats, screens, coolers) is inside.
const OUTSIDE: [&str; 19] = [
    "MainThruster", "ManneuverThruster", "WeaponGun", "WeaponMount", "Turret", "TurretBase", "UtilityTurret", "MissileLauncher", "Missile",
    "BombLauncher", "Bomb", "ToolArm", "WeaponMining", "SalvageHead", "SalvageModifier", "TractorBeam", "ExternalFuelTank", "Module",
    // ramps and the doors of a hold close the hull: without them one looks through the Liberator
    "Door",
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

    /// As a list of movements plays it: so many times as fast, backwards below zero.
    fn at_speed(mut self, speed: f32) -> Self {
        let by = speed.abs().max(0.01);
        if by != 1.0 {
            self.end /= by;
            self.tracks.values_mut().for_each(|t| {
                t.turns.iter_mut().for_each(|k| k.0 /= by);
                t.ways.iter_mut().for_each(|k| k.0 /= by);
            });
        }
        if speed < 0.0 { self.backwards() } else { self }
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
    /// Where every joint is at every step of the way (`poses`); `end_of_gear` in frames.
    fn way(&self, clip: Option<&Clip>, end_of_gear: f32, hover: Option<&Clip>) -> Vec<Vec<Place>> {
        let poses = poses();
        let mut out = vec![vec![STAY; poses.len()]; self.joints.len()];
        for i in &self.order {
            let j = &self.joints[*i];
            let rest = j.on.map_or(j.rest, |on| chain(&back(&self.joints[on].rest), &j.rest));
            let track = clip.and_then(|c| c.tracks.get(&j.sum));
            let turn = hover.and_then(|c| Some((c.end, c.tracks.get(&j.sum)?)));
            for (k, [gear, hover]) in poses.iter().enumerate() {
                let mut own = match track {
                    Some(t) => moved(&rest, t, gear * end_of_gear),
                    None => rest,
                };
                if let Some((end, t)) = turn {
                    let turned = moved(&rest, t, hover * end);
                    // off is where VTOL's movement begins: the files of some ships (MPUV, Terrapin, Reclaimer) show
                    // them turned at rest. Only a joint the gear really moves begins where the gear has it, and goes
                    // over to VTOL's way within the first steps
                    let geared = track.is_some_and(|t| !near(&moved(&rest, t, 0.0), &moved(&rest, t, end_of_gear)));
                    own = if geared { mix(&own, &turned, (hover * 8.0).min(1.0)) } else { turned };
                }
                out[*i][k] = j.on.map_or(own, |on| chain(&out[on][k], &own));
            }
        }
        out
    }

    fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name.eq_ignore_ascii_case(name))
    }
}

/// How far the gear is out and VTOL is on at every step that is worked out: the gear's way, then VTOL's with the
/// gear up, then VTOL's with the gear down; last both half way.
fn poses() -> Vec<[f32; 2]> {
    let steps = || (0..=STEPS).map(|k| k as f32 / STEPS as f32);
    steps().map(|k| [k, 0.0]).chain(steps().map(|k| [0.0, k])).chain(steps().map(|k| [1.0, k])).chain([[0.5; 2]]).collect()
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

/// The sides a name tells ("rearTopLeft", "back_left_upper"), and whether it tells nothing else.
fn sides(name: &str) -> (Vec<&'static str>, bool) {
    const SIDES: [(&str, &str); 14] = [
        ("left", "left"), ("right", "right"), ("front", "front"), ("rear", "rear"), ("back", "rear"), ("top", "top"), ("upper", "top"),
        ("bottom", "bottom"), ("lower", "bottom"), ("side", "side"), ("center", "middle"), ("centre", "middle"), ("middle", "middle"), ("mid", "middle"),
    ];
    let (mut all, mut only) = (Vec::new(), true);
    for word in name.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()) {
        let (mut left, mut told) = (word, Vec::new());
        while let Some((side, rest)) = SIDES.iter().find_map(|(w, side)| Some((*side, left.strip_prefix(w)?))) {
            told.push(side);
            left = rest;
        }
        if left.is_empty() { all.append(&mut told) } else { only = false }
    }
    all.sort();
    all.dedup();
    (all, only)
}

/// How many sides the tag of a form tells, if the port is on all of them.
fn fits(tag: &str, port: &str) -> Option<usize> {
    let ((tag, only), (port, _)) = (sides(tag), sides(port));
    (only && !tag.is_empty() && tag.iter().all(|s| port.contains(s))).then_some(tag.len())
}

/// Whether the form in `path` is one of this part: `name` is the part's, `own` its plain form. Some forms are those
/// of the ship the part was copied from (Carrack: 600i, Nox: Scythe): only one from the folder of the part's own
/// counts, or one with the name of the part's ship, and never one of another maker.
fn belongs(path: &str, name: &str, own: &str) -> bool {
    let (path, name) = (full(path), name.to_ascii_lowercase());
    // its coarse forms lie turned in the game's files, the left one fits better
    if path.ends_with("aegs_redeemer_missilerack_right.cga") {
        return false;
    }
    let words: Vec<&str> = name.split('_').collect();
    let ship = words.iter().take(2).copied().collect::<Vec<_>>().join("_");
    let (folder, file) = path.rsplit_once('\\').unwrap_or_default();
    let maker = name.is_empty() || file.split('_').next().is_some_and(|m| words.contains(&m));
    maker && (own.is_empty() || full(own).rsplit_once('\\').is_some_and(|(f, _)| f == folder) || (words.len() > 1 && path.contains(&ship)))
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
        // so many entries of 48 bytes, four bytes more, then the names. Begun too early, the end of the last
        // entry stood before the first name and could swallow it: every movement then bore the name of the
        // next one, and a leg went in for "out" (up to 0.5.2)
        let list = b.get(names.checked_add(8)?.checked_add(count(b, names).checked_mul(48)?)?..)?;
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

    /// The same for the hull, as the ship's list of movements tells it: all its entries for the gear in one,
    /// because a hull may have one for each side or leg (Prowler, Hyun, Syulen). The list is for the hull and
    /// the legs alike. An entry tagged for the legs that names one of their movements is theirs, also where
    /// the hull has one of the same name: the Vanguard's hull plays its own backwards, with the wings.
    fn out_by_list(&self, clips: &Clips, legs: &[&Clips], list: &str, fragment: &str, tag: &str) -> Option<Clip> {
        let list = Node::read(&self.file(&format!("Animations/Mannequin/ADB/{list}"))?)?;
        let kinds = list.find("FragmentList")?.all(fragment).flat_map(|f| f.all("Fragment")).filter(|f| f.get("FragTags").eq_ignore_ascii_case(tag)).collect::<Vec<_>>();
        let named = |f: &Node, c: &Clips| f.all("AnimLayer").flat_map(|l| l.all("Animation")).any(|a| c.0.iter().any(|c| c.0.eq_ignore_ascii_case(a.get("name"))));
        let own: Vec<&Node> = kinds.iter().filter(|f| !(f.get("Tags").eq_ignore_ascii_case("Landing_Gear") && legs.iter().any(|l| named(f, l)))).copied().collect();
        let all = |of: &[&Node]| {
            let mut out: Option<Clip> = None;
            for f in of {
                for (n, a) in f.all("AnimLayer").flat_map(|l| l.all("Animation")).enumerate() {
                    let Some(clip) = self.clip(clips, a.get("name")) else { continue };
                    let clip = clip.at_speed(a.get("speed").parse().unwrap_or(1.0));
                    let Some(out) = &mut out else {
                        out = Some(clip);
                        continue;
                    };
                    // only an entry's first movement tells how long it takes: the Hornet holds its wings with
                    // one at a twentieth of its speed meanwhile
                    if n == 0 {
                        out.end = out.end.max(clip.end);
                    }
                    clip.tracks.into_iter().for_each(|(k, t)| _ = out.tracks.entry(k).or_insert(t));
                }
            }
            out
        };
        all(&own).or_else(|| all(&kinds))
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

    /// ... and of what hangs on `port`: many parts have a form for each side, told by tags such as "left". Which
    /// port has which tag is in a file the game encrypts, so the port's name tells (`fits`, `belongs`).
    fn shape_on(&self, item: At, name: &str, port: &str) -> Option<String> {
        let d = &self.db;
        let own = self.shape(item)?;
        let forms = d.objects(d.object(self.component(item, "SGeometryResourceParams")?, "Geometry")?, "SubGeometry");
        let best = forms.into_iter().rev().filter_map(|f| {
            let path = d.text(d.object(d.object(f, "Geometry")?, "Geometry")?, "path");
            Some((fits(&d.text(f, "Tags"), port)?, path)).filter(|(_, p)| !p.is_empty() && belongs(p, name, &own) && self.files.has(&full(p)))
        });
        best.max_by_key(|(n, _)| *n).map(|(_, p)| p).or(Some(own))
    }

    /// The model of a ship by the name the telemetry gives it, and what had to be left out.
    pub fn ship(&self, class: &str) -> Result<(Ship, Vec<String>), String> {
        let mut most = FINE_HULL;
        loop {
            match self.built(class, most)? {
                Ok(made) => return Ok(made),
                // the next coarser hull
                Err(faces) => most = faces - 1,
            }
        }
    }

    /// ... with a hull of at most `most` faces. A model counts its points with 16 bits: where a hull beyond
    /// `HULL` leaves no room for its legs or for what it carries, its number of faces comes back instead.
    fn built(&self, class: &str, most: usize) -> Result<Result<(Ship, Vec<String>), usize>, String> {
        let d = &self.db;
        let mut notes = Vec::new();
        let ship = *self.entities.get(&class.to_ascii_lowercase()).ok_or_else(|| tr("The game's data do not know this ship").to_string())?;
        let hull = self.shape(ship).and_then(|p| self.model(&p, most)).ok_or_else(broken)?;
        // not the coarsest there is, which is taken whatever it has
        let finer = (HULL + 1..=most).contains(&hull.form.faces.len()).then_some(hull.form.faces.len());
        let gear = self.component(ship, "VehicleComponentParams").and_then(|v| d.follow(v, "landingSystem"));
        let list = self.component(ship, "SAnimationControllerParams").map(|c| d.text(c, "AnimationDatabase")).unwrap_or_default();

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
        let theirs: Vec<&Clips> = legs.iter().map(|l| &l.2.clips).collect();
        let doors = gear
            .and_then(|g| self.out_by_list(&hull.clips, &theirs, &list, &d.text(g, "fragment"), &d.text(g, "fragmentDeploy")))
            .or_else(|| self.out_by_name(&hull.clips, true));
        let hover = self.out_by_list(&hull.clips, &[], &list, "VTOL", "");
        let end = legs.iter().filter_map(|l| l.3.as_ref()).chain(&doors).map(|c| c.end).fold(0.0, f32::max);

        // the database lacks the controller of one ship only, the MPUV with cargo: its sisters turn them to land
        let (secs, hover_lands) = self.hover(ship).unwrap_or((0.0, true));
        let mut build = Build { ship: Ship { secs: end / FRAMES, hover_secs: hover.as_ref().map_or(0.0, |h| if secs > 0.0 { secs } else { h.end / FRAMES }), hover_lands, parts: vec![Part { way: vec![STAY], ..Default::default() }], ..Default::default() }, ..Default::default() };
        let ways = hull.way(doors.as_ref(), end, hover.as_ref());
        let long = hull.form.points.iter().map(|(p, on)| put(&ways[*on][0], *p)[1]).fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
        build.grain = ((long.1 - long.0) * GRAIN).max(0.002);
        if !build.add(&hull.form, &ways, false) {
            return finer.map(|f| Ok(Err(f))).unwrap_or_else(|| Err(broken()));
        }
        for (on, stays, model, clip) in &legs {
            let own: Vec<Vec<Place>> = model.way(clip.as_ref(), end, None).iter().map(|w| w.iter().zip(&ways[*on]).map(|(own, on)| chain(on, own)).collect()).collect();
            if !build.add(&model.form, &own, !stays && clip.is_some()) {
                notes.push("too many points for a leg".into());
            }
        }
        if let Some(l) = self.component(ship, "SEntityComponentDefaultLoadoutParams").and_then(|c| d.object(c, "loadout")) {
            let mut known = HashMap::new();
            self.carried(l, &hull, &ways, 0, &mut known, &mut build);
        }
        if let Some(faces) = finer.filter(|_| build.full) {
            return Ok(Err(faces));
        }
        build.ship.soften();
        Ok(Ok((build.ship, notes)))
    }

    /// Seconds the thrusters take to turn for VTOL, and whether they do so for landing too: the ship's flight
    /// controller tells.
    fn hover(&self, ship: At) -> Option<(f32, bool)> {
        let d = &self.db;
        let loadout = d.object(self.component(ship, "SEntityComponentDefaultLoadoutParams")?, "loadout")?;
        let c = d.objects(loadout, "entries").into_iter().find_map(|e| self.component(self.item(e)?, "SCItemFlightControllerParams"))?;
        Some((d.num(c, "hoverAnimPlaybackDuration") as f32, d.num(c, "hoverAnimPlayInLandingMode") != 0.0))
    }

    /// What an entry of a loadout puts on its port.
    fn item(&self, entry: At) -> Option<At> {
        let named = self.entities.get(&self.db.text(entry, "entityClassName").to_ascii_lowercase()).copied();
        named.or_else(|| self.db.follow(entry, "entityClassReference"))
    }

    /// Adds what hangs on a model as the maker delivers it, and what hangs on that.
    fn carried(&self, loadout: At, on: &Model, ways: &[Vec<Place>], depth: usize, known: &mut HashMap<String, Option<std::rc::Rc<Model>>>, build: &mut Build) {
        let d = &self.db;
        for e in d.objects(loadout, "entries") {
            let Some(item) = self.item(e) else { continue };
            let kind = self.component(item, "SAttachableComponentParams").and_then(|c| d.object(c, "AttachDef")).map(|a| d.text(a, "Type")).unwrap_or_default();
            // shortcut: a port is taken for the joint of the same name; the few that name another one are left out
            let (true, Some(at)) = (OUTSIDE.contains(&kind.as_str()), on.joint(&d.text(e, "itemPortName"))) else { continue };
            // not the doors inside: nobody sees them, and a large ship has dozens
            let inside = |p: &str| kind == "Door" && p.to_ascii_lowercase().contains("interior");
            let Some(path) = self.shape_on(item, &d.text(e, "entityClassName"), &d.text(e, "itemPortName")).filter(|p| !p.is_empty() && !inside(p)) else { continue };
            let Some(model) = known.entry(path.clone()).or_insert_with(|| self.model(&path, ITEM).map(Into::into)).clone() else { continue };
            if depth == 0 {
                let spot = ways[at][0].map(|r| r[3]);
                match kind.as_str() {
                    "MainThruster" => build.ship.engines.push(spot),
                    "WeaponGun" | "WeaponMount" | "Turret" | "TurretBase" => build.ship.guns.push(spot),
                    _ => {}
                }
            }
            let own: Vec<Vec<Place>> = model.way(None, 0.0, None).iter().map(|w| w.iter().zip(&ways[at]).map(|(own, on)| chain(on, own)).collect()).collect();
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
    /// Something did not fit.
    full: bool,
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
                    (leg || !still(way)).then(|| {
                        self.ship.parts.push(part(way, leg));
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
                self.full = true;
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

fn apart(a: &Place, b: &Place) -> f32 {
    a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// Whether two places are the same, as far as one could see.
fn near(a: &Place, b: &Place) -> bool {
    apart(a, b) < 1e-3
}

fn still(way: &[Place]) -> bool {
    way.iter().all(|w| near(w, &way[0]))
}

/// A piece that moves the way of its joint (`poses`). How VTOL moves it on may be seen from the ship, which is the
/// same with the gear up and down for a leg on a wing that turns, or from the piece, for a flap in a nacelle that
/// the gear moves: the one that is nearer to where it really is with both half way.
fn part(way: &[Place], leg: bool) -> Part {
    let (gear, turned) = way.split_at(STEPS + 1);
    let plain = Part { way: if still(gear) { vec![gear[0]] } else { gear.to_vec() }, leg, ..Default::default() };
    let (up, down) = (&turned[..=STEPS], &turned[STEPS + 1..2 * (STEPS + 1)]);
    if still(up) && still(down) {
        return plain;
    }
    let seen = |inner: bool| {
        let [up, down] = [up, down].map(|way| {
            let back = back(&way[0]);
            way.iter().map(|w| if inner { chain(&back, w) } else { chain(w, &back) }).collect::<Vec<_>>()
        });
        let same = up.iter().zip(&down).all(|(a, b)| near(a, b));
        Part { hover: [up, if same { Vec::new() } else { down }], inner, ..plain.clone() }
    };
    let off = |p: &Part| apart(&p.at([0.5; 2]), &way[way.len() - 1]);
    let (ship, own) = (seen(false), seen(true));
    if off(&own) < off(&ship) { own } else { ship }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{picture, Framed, Paint, View, FINE};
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

    /// The end of the last entry was taken for the beginning of the names: where it did not end in a zero, the
    /// first name was lost, every movement bore the name of the next one, and the legs of a dozen ships went
    /// in for "out" (2026-12-31).
    #[test]
    fn every_movement_of_a_base_bears_its_own_name() {
        let mut b = b"#ivo".to_vec();
        put32(&mut b, &[0x900, 2, 16, 0x194F_BC50, 0x900, 48, 0, 0xF735_1608, 0x900, 132, 0]);
        b.extend([0; 4]);
        (0..2).for_each(|_| b.extend(&movement()[..40]));
        put32(&mut b, &[2]);
        // entries that end in anything but zeros
        b.extend([0x3F; 2 * 48 + 4]);
        b.extend(b"Animations/Leg/in.caf\0animations/leg/out.caf\0");
        assert_eq!(Game::movements(&b).unwrap(), [("data\\animations\\leg\\in.caf".to_string(), 52), ("data\\animations\\leg\\out.caf".to_string(), 92)]);
    }

    #[test]
    fn a_part_has_the_form_of_its_side() {
        assert_eq!(fits("right", "hardpoint_thruster_main_rear_right"), Some(1));
        assert_eq!(fits("left", "hardpoint_thruster_main_rear_right"), None);
        assert_eq!(fits("fronttopleft", "hardpoint_thruster_mav_front_upper_left"), Some(3));
        assert_eq!(fits("rear_top_left", "hardpoint_thruster_back_left_top"), Some(3));
        assert_eq!(fits("center", "hardpoint_engine_mid"), Some(1));
        // not a side, or more than one
        for tag in ["", "Destroyed", "Mustang_FrontL", "Paint_Left", "red right ext", "frontback"] {
            assert_eq!(fits(tag, "door_front_right"), None, "{tag}");
        }
    }

    #[test]
    fn a_part_takes_no_form_of_the_ship_it_was_copied_from() {
        let own = "objects/ships/demo/hauler/engine/demo_hauler_engine.cga";
        let is = |path: &str| belongs(path, "DEMO_Hauler_Engine_Main", own);
        assert!(is("Objects/Ships/DEMO/Hauler/Engine/demo_engine_left.cga"), "beside its own, however it is written");
        assert!(is("objects/ships/demo/demo_hauler_mk2/demo_hauler_left.cga"), "elsewhere, with the name of its ship");
        assert!(!is("objects/ships/demo/miner/demo_miner_engine_left.cga"), "another ship of its maker");
        assert!(!is("objects/ships/demo/hauler/engine/othr_engine_left.cga"), "another maker, though beside its own");
        // a part without a form of its own takes its maker's, one without a name what lies beside its own
        assert!(belongs("objects/ships/demo/miner/demo_miner_engine_left.cga", "DEMO_Hauler_Engine_Main", ""));
        assert!(belongs("objects/ships/demo/hauler/engine/any_left.cga", "", own) && !belongs("objects/ships/demo/miner/any_left.cga", "", own));
        assert!(!belongs("a/aegs_redeemer_missilerack_right.cga", "AEGS_Redeemer_MissileRack", "a/aegs_redeemer_missilerack.cga"));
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
        let way = model.way(Some(&clip), 10.0, None);
        let near = |a: Point, b: Point| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
        // from the body, which stays at 1: 0.5 further, 7 ahead, then 2 more to the right
        assert!(near(put(&way[1][0], [0.0; 3]), [1.5, 7.0, 0.0]) && near(put(&way[1][STEPS], [0.0; 3]), [3.5, 7.0, 0.0]), "{:?}", way[1]);
        // the key at frame 4: half the way out, 1 m down
        let [x, z] = [0, 2].map(|k| way[1][13][k][3]);
        assert!((x - 2.5).abs() < 0.1 && (z + 1.0).abs() < 0.1, "{x} {z}");
        // turned to the left by then
        assert!(near(put(&way[1][STEPS], [1.0, 0.0, 0.0]), [3.5, 8.0, 0.0]));
        assert!(near(put(&way[0][STEPS], [0.0; 3]), [1.0, 0.0, 0.0]));
        // as a list of movements may play it: backwards at half the speed takes twice as long and begins at the end
        let slow = clip.clone().at_speed(-0.5);
        assert_eq!(slow.end, 20.0);
        assert!(near(put(&model.way(Some(&slow), 20.0, None)[1][0], [0.0; 3]), [3.5, 7.0, 0.0]) && near(put(&model.way(Some(&slow), 20.0, None)[1][STEPS], [0.0; 3]), [1.5, 7.0, 0.0]));
        let back = model.way(Some(&clip.clone().backwards()), 10.0, None);
        assert!(near(put(&back[1][0], [0.0; 3]), [3.5, 7.0, 0.0]) && near(put(&back[1][STEPS], [0.0; 3]), [1.5, 7.0, 0.0]));
        // without a movement every piece is where the file says
        assert!(near(put(&model.way(None, 0.0, None)[1][3], [0.0; 3]), [1.5, 0.0, 0.0]));

        let mut build = Build { ship: Ship { parts: vec![Part { way: vec![STAY], ..Default::default() }], ..Default::default() }, grain: 0.01, ..Default::default() };
        assert!(build.add(&model.form, &way, false));
        assert_eq!((build.ship.parts.len(), build.ship.faces.len(), build.ship.points.len()), (2, 2, 6), "what stays and the door");
    }

    /// A door that VTOL moves, on a body that the gear moves, and the other way round.
    #[test]
    fn gear_and_vtol_move_what_hangs_on_each_other() {
        let track = |turn: f32, x: f32| Track { turns: vec![(0.0, [0.0, 0.0, 0.0, 1.0]), (10.0, [0.0, 0.0, (turn / 2.0).sin(), (turn / 2.0).cos()])], ways: vec![(0.0, [x, 0.0, 0.0])] };
        let clip = |name: &str, track| Clip { end: 10.0, tracks: [(crc(name), track)].into() };
        let quarter = std::f32::consts::FRAC_PI_2;
        for (gear, vtol, inner) in [("Body", "Door", true), ("Door", "Body", false)] {
            let joints = joints(&pieces()).unwrap();
            let model = Model { order: order(&joints), joints, form: form(&points(), None).unwrap(), clips: Clips::default() };
            let x = |name| if name == "Body" { 1.0 } else { 0.5 };
            let ways = model.way(Some(&clip(gear, track(quarter, x(gear)))), 10.0, Some(&clip(vtol, track(quarter, x(vtol)))));
            let mut build = Build { ship: Ship { parts: vec![Part { way: vec![STAY], ..Default::default() }], ..Default::default() }, grain: 0.01, ..Default::default() };
            assert!(build.add(&model.form, &ways, false));
            let door = &build.ship.parts[2];
            assert_eq!((door.inner, door.hover[0].len(), door.hover[1].len()), (inner, STEPS + 1, 0), "{gear}: the same for both");
            // both turned: half round, the door half a metre beyond the body, which is at 1
            let at = |out| {
                let points: Vec<Point> = Framed::new(&build.ship, out, View { turn: 0.0, pitch: quarter }, 1, [99, 99]).seen_as.iter().map(|m| put(&m.unwrap(), [1.0, 0.0, 0.0])).collect();
                points[2]
            };
            let is = |a: Point, b: Point| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(is(at([0.0, 0.0]), [2.5, 0.0, 0.0]) && is(at([1.0, 1.0]), [0.0, 0.5, 0.0]), "{gear}: {:?} {:?}", at([0.0, 0.0]), at([1.0, 1.0]));
        }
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

    /// Something made for every ship of this PC's game whose name has one of the words of `SHIPS` (none: all),
    /// one for each hull, by name; also how long it took.
    fn real<T: Send>(game: &Game, make: impl Fn(&Game, &str) -> T + Sync) -> Vec<(String, T, std::time::Duration)> {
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
                        assert!(!crate::gamedata::playing(), "the game was started");
                        let at = std::time::Instant::now();
                        let got = make(game, name);
                        made.lock().unwrap().push((name.clone(), got, at.elapsed()));
                    }
                });
            }
        });
        let mut made = made.into_inner().unwrap();
        made.sort_by(|a, b| a.0.cmp(&b.0));
        made
    }

    /// The gear's way as the app shows it: with what VTOL does for landing.
    fn landing(mut ship: Ship) -> Ship {
        if ship.hover_lands {
            for p in &mut ship.parts {
                let way: Vec<Place> = (0..=STEPS).map(|k| p.at([k as f32 / STEPS as f32; 2])).collect();
                p.way = if still(&way) { vec![way[0]] } else { way };
                p.hover = Default::default();
            }
        }
        ship
    }

    /// What looks odd about the way a ship's gear goes out; nothing for one that moves as expected.
    fn odd(ship: &Ship) -> Vec<String> {
        let mut out = Vec::new();
        let moving: Vec<usize> = (0..ship.parts.len()).filter(|i| ship.parts[*i].way.len() > 1).collect();
        let Some(steps) = moving.first().map(|i| ship.parts[*i].way.len()) else { return out };
        let mut sums = vec![([0.0f32; 3], 0usize); ship.parts.len()];
        for (p, part) in &ship.points {
            let s = &mut sums[*part as usize];
            (0..3).for_each(|k| s.0[k] += p[k]);
            s.1 += 1;
        }
        let mid = |i: usize| sums[i].0.map(|v| v / sums[i].1.max(1) as f32);
        // what stays; where every piece of the hull moves, all of it as it lies with the gear up
        let stays = ship.points.iter().any(|p| p.1 == 0);
        let hull = || ship.points.iter().filter(move |p| !stays || p.1 == 0).map(|p| put(&ship.parts[p.1 as usize].way[0], p.0));
        let low: Point = std::array::from_fn(|k| hull().map(|p| p[k]).fold(f32::MAX, f32::min));
        let high: Point = std::array::from_fn(|k| hull().map(|p| p[k]).fold(f32::MIN, f32::max));
        let size = (0..3).map(|k| high[k] - low[k]).fold(0.0, f32::max);
        let far = |a: Point, b: Point| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
        // how far a part's form is from where it was a step before: a piston that turns about itself, as the
        // game's files have it, looks the same and does not count
        let mut own: Vec<Vec<Point>> = vec![Vec::new(); ship.parts.len()];
        ship.points.iter().for_each(|(p, part)| own[*part as usize].push(*p));
        let some = |i: usize, n: usize| own[i].iter().step_by((own[i].len() / n).max(1));
        let step = |i: usize, k: usize| {
            let (a, b) = (&ship.parts[i].way[k], &ship.parts[i].way[k + 1]);
            let was: Vec<Point> = some(i, 300).map(|p| put(a, *p)).collect();
            some(i, 30).map(|p| put(b, *p)).map(|p| was.iter().map(|w| far(*w, p)).fold(f32::MAX, f32::min)).fold(0.0, f32::max)
        };

        // the legs: lower with the gear out than with it up
        let lowest: Vec<f32> = (0..steps).map(|k| ship.points.iter().filter(|p| ship.parts[p.1 as usize].leg).map(|p| put(&ship.parts[p.1 as usize].way[k.min(ship.parts[p.1 as usize].way.len() - 1)], p.0)[2]).fold(f32::MAX, f32::min)).collect();
        if lowest[0] < f32::MAX {
            let (up, down, least) = (lowest[0], lowest[steps - 1], lowest.iter().copied().fold(f32::MAX, f32::min));
            if down > up - 0.02 * size {
                out.push(format!("legs do not go down ({up:.2} to {down:.2})"));
            }
            if up < low[2] - 0.04 * size {
                out.push(format!("legs hang {:.2} below the hull when up", low[2] - up));
            }
            if down - least > 0.03 * size {
                out.push(format!("legs come up again by {:.2}", down - least));
            }
        }
        let (mut jumps, mut worst, mut lone, mut away) = (0, 0.0f32, 0, 0.0f32);
        let (mut apart, mut gone) = ((0.0f32, String::new()), String::new());
        let (mut first, mut last) = (steps, 0);
        for i in &moving {
            let d: Vec<f32> = (0..steps - 1).map(|k| step(*i, k)).collect();
            let all: f32 = d.iter().sum();
            if all < 0.01 * size || sums[*i].1 < 3 {
                continue;
            }
            for (k, v) in d.iter().enumerate().filter(|(_, v)| **v > 1e-4) {
                (first, last) = (first.min(k), last.max(k + 1));
                let beside = d[k.saturating_sub(1)].max(d[(k + 1).min(d.len() - 1)]);
                let beside = if k == 0 { d[1] } else if k == d.len() - 1 { d[k - 1] } else { beside };
                if *v > 0.03 * size && *v > 4.0 * beside {
                    jumps += 1;
                    worst = worst.max(*v);
                }
            }
            // its mirror image on the other side goes the same way
            let at = |i: usize, k: usize| put(&ship.parts[i].way[k], mid(i));
            let other = |j: usize, k: usize| far(at(j, k), [-at(*i, k)[0], at(*i, k)[1], at(*i, k)[2]]);
            if at(*i, 0)[0].abs() > 0.01 * size {
                // of those that begin as its mirror image, the one that stays closest: legs lie folded up there
                let most = |j: usize| (0..steps).map(|k| (other(j, k), k)).fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
                let twin = moving.iter().filter(|j| *j != i && other(**j, 0) < 0.01 * size).min_by(|a, b| most(**a).0.total_cmp(&most(**b).0));
                if let Some(twin) = twin {
                    let (by, k) = most(*twin);
                    if by > 0.03 * size {
                        lone += 1;
                        if by > apart.0 {
                            apart = (by, format!("by {by:.2} at step {k}: {:.2?} of {} points{} against {:.2?}, at the end {:.2?} against {:.2?}", at(*i, k), sums[*i].1, if ship.parts[*i].leg { ", leg" } else { "" }, at(*twin, k), at(*i, steps - 1), at(*twin, steps - 1)));
                        }
                    }
                }
            }
            for k in 0..steps {
                let p = at(*i, k);
                let by = (0..3).map(|a| (low[a] - p[a]).max(p[a] - high[a]).max(0.0)).fold(0.0, f32::max);
                if by > away {
                    (away, gone) = (by, format!("{:.2?} of {} points at step {k}, from {:.2?}; hull {low:.1?} to {high:.1?}", p, sums[*i].1, at(*i, 0)));
                }
            }
        }
        if jumps > 0 {
            out.push(format!("{jumps} jumps, up to {worst:.2}"));
        }
        if lone > 0 {
            out.push(format!("{lone} parts go another way than their twin, {}", apart.1));
        }
        if away > 0.15 * size {
            out.push(format!("a part gets {away:.2} away from the hull: {gone}"));
        }
        if first < steps && (first > steps / 4 || last < steps * 2 / 3) {
            out.push(format!("moves only from step {first} to {last} of {}", steps - 1));
        }
        out
    }

    /// The movements a ship's files offer for its gear by name, with frames and tracks of each that reads.
    fn told(game: &Game, class: &str) -> Vec<String> {
        let d = &game.db;
        let ship = game.entities[class];
        let Some(gear) = game.component(ship, "VehicleComponentParams").and_then(|v| d.follow(v, "landingSystem")) else { return vec!["no landing system".into()] };
        let words = ["extend", "deploy", "open", "retract", "close", "gear", "landing"];
        let names = |clips: &Clips| {
            let named = clips.0.iter().filter(|c| words.iter().any(|w| c.0.to_ascii_lowercase().contains(w)));
            named.map(|c| format!("{}={}", c.0, game.clip(clips, &c.0).map_or("unread".into(), |c| format!("{:.0}f/{}t", c.end, c.tracks.len())))).collect::<Vec<_>>().join(", ")
        };
        let list = game.component(ship, "SAnimationControllerParams").map(|c| d.text(c, "AnimationDatabase")).unwrap_or_default();
        let mut out = Vec::new();
        let legs: Vec<(String, String, Option<Model>)> = d.objects(gear, "gears").into_iter().filter_map(|g| Some((d.text(d.object(g, "geometry")?, "path"), d.text(g, "bone")))).map(|(path, on)| (game.model(&path, 1), path, on)).map(|(m, path, on)| (path, on, m)).collect();
        if let Some(hull) = game.shape(ship).and_then(|p| game.model(&p, 1)) {
            let (fragment, tag) = (d.text(gear, "fragment"), d.text(gear, "fragmentDeploy"));
            let theirs: Vec<&Clips> = legs.iter().filter_map(|l| l.2.as_ref()).map(|m| &m.clips).collect();
            let by_list = game.out_by_list(&hull.clips, &theirs, &list, &fragment, &tag).map(|c| (c.end, c.tracks.len()));
            out.push(format!("hull: {list} {fragment}/{tag} gives {by_list:?}; by name: {}", names(&hull.clips)));
        }
        out.extend(legs.iter().map(|(path, on, leg)| format!("leg {path} on {on}: {}", leg.as_ref().map_or("no model".into(), |m| names(&m.clips)))));
        out
    }

    /// `SHIPS=aegs_gladius,krig cargo test --release real_gear -- --ignored --nocapture`: the ships whose gear
    /// moves oddly, by what `odd` measures, and the movements their files name. Do it after a patch.
    #[test]
    #[ignore]
    fn real_gear() {
        let game = Game::open(&crate::gamedata::tests::real_game()).unwrap();
        let all = std::env::var("GEAR_ALL").is_ok();
        for (name, got, _) in real(&game, |game, name| game.ship(name).map(|(ship, notes)| (ship.secs, odd(&landing(ship)), notes)).map(|(secs, odd, notes)| (odd, secs, notes))) {
            match got {
                Err(e) => println!("{name}: {e}"),
                Ok((odd, _, notes)) if odd.is_empty() && notes.is_empty() && !all => {}
                Ok((odd, secs, notes)) => {
                    println!("{name}: {secs:.1} s; {}; {}", odd.join("; "), notes.join("; "));
                    told(&game, &name).iter().for_each(|l| println!("    {l}"));
                }
            }
        }
    }

    /// `SHIPS=aegs_gladius,krig SHIP_OUT=sheet.png cargo test real_ships -- --ignored --nocapture`: the ships
    /// of this PC's game whose name has one of the words (none: all), from above and from below, gear up and down.
    /// `SHIP_VTOL=1`: only the ships that turn something for VTOL, on its way.
    #[test]
    #[ignore]
    fn real_ships() {
        let game = Game::open(&crate::gamedata::tests::real_game()).unwrap();
        let words = std::env::var("SHIPS").unwrap_or_default().to_lowercase();
        let mut made = real(&game, |game, name| game.ship(name));
        if std::env::var("SHIP_VTOL").is_ok() {
            made.retain(|m| m.1.as_ref().is_ok_and(|s| s.0.hover_secs > 0.0));
        }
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
                    println!("{name}: {} faces, {} parts, {legs} of legs, {:.1} s, {} for VTOL in {:.1} s{}, {} KB, {took:.0?} {}", ship.faces.len(), ship.parts.len(), ship.secs, ship.parts.iter().filter(|p| !p.hover[0].is_empty()).count(), ship.hover_secs, if ship.hover_lands { ", also to land" } else { "" }, bytes.len() / 1024, notes.join("; "));
                    // for `SNAP_SHIP`
                    if let Ok(folder) = std::env::var("SHIP_BIN") {
                        std::fs::write(Path::new(&folder).join(format!("{name}.bin")), &bytes).unwrap();
                    }
                    if words != "" {
                        let at = std::time::Instant::now();
                        (0..20).for_each(|k| _ = picture(ship, [k as f32 / 20.0, 0.0], View { turn: 0.0, pitch: 0.4 }, paint, 1 + k % 2, [300, 300]));
                        println!("  300 x 300 points take {:.1?}", at.elapsed() / 20);
                    }
                    if std::env::var("SHIP_OUT").is_ok() {
                        let above = View { turn: 0.0, pitch: std::env::var("SHIP_PITCH").map_or(0.95, |s| s.parse().unwrap()) };
                        let behind = View { pitch: 0.0, ..above };
                        // `SHIP_UP`: from above with the gear up
                        rows.push(if std::env::var("SHIP_VTOL").is_ok() {
                            // VTOL from above, off, half way and on, and from behind on
                            [([0.0, 0.0], above), ([0.0, 0.5], above), ([0.0, 1.0], above), ([1.0, 1.0], behind)]
                        } else {
                            [([std::env::var("SHIP_UP").map_or(1.0, |_| 0.0), 0.0], above), ([1.0, 0.0], behind), ([0.5, 0.0], behind), ([0.0; 2], behind)]
                        }.map(|([gear, hover], view)| picture(ship, [gear, if ship.hover_lands { f32::max(hover, gear) } else { hover }], view, paint, FINE, [w, h]).0));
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
