//! The player's ship in 3D: a small model the desktop app makes out of the game (`gamemodel.rs`),
//! how far its gear is out and its thrusters are turned for VTOL, and its picture.
//!
//! The graphics card draws the picture (`gpu.rs`). `picture` does the same without one, for the tests.

use std::cell::RefCell;
use std::sync::Arc;

use eframe::egui::{Color32, ColorImage};

pub type Point = [f32; 3];
/// Turns and moves a point: three rows, the last column is the way.
pub type Place = [[f32; 4]; 3];

pub const STAY: Place = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// `b` first, then `a`.
pub fn chain(a: &Place, b: &Place) -> Place {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum::<f32>() + if c == 3 { a[r][3] } else { 0.0 }))
}

pub fn put(m: &Place, p: Point) -> Point {
    m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A piece of the ship that keeps its form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Where it is while the gear goes out, in even steps; a single one for a part that stays.
    pub way: Vec<Place>,
    /// Gone while the gear is up: a leg lies behind its doors then.
    pub leg: bool,
    /// How VTOL moves it on from there, in even steps: with the gear up, and with it down where that differs.
    /// Empty for a part VTOL leaves alone.
    pub hover: [Vec<Place>; 2],
    /// `hover` is seen from the part itself, not from the ship: for one that hangs on what the gear moves.
    pub inner: bool,
}

impl Part {
    /// With the gear and VTOL so far `out`, each from 0 to 1.
    pub fn at(&self, [gear, hover]: [f32; 2]) -> Place {
        let at = along(&self.way, gear);
        let [up, down] = &self.hover;
        if up.is_empty() || hover <= 0.0 {
            return at;
        }
        // shortcut: exact with the gear up or down; halfway a part that both move takes the mean of the two
        let on = if down.is_empty() { along(up, hover) } else { mix(&along(up, hover), &along(down, hover), gear.clamp(0.0, 1.0)) };
        if self.inner { chain(&at, &on) } else { chain(&on, &at) }
    }
}

/// Between two places that are near each other: a straight line is close enough.
pub fn mix(a: &Place, b: &Place, k: f32) -> Place {
    std::array::from_fn(|r| std::array::from_fn(|c| a[r][c] + (b[r][c] - a[r][c]) * k))
}

/// So far (0 to 1) along a way of even steps.
fn along(way: &[Place], k: f32) -> Place {
    let x = k.clamp(0.0, 1.0) * (way.len() - 1) as f32;
    mix(&way[x as usize], &way[(x as usize + 1).min(way.len() - 1)], x.fract())
}

/// x is right, y ahead, z up, in metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ship {
    pub parts: Vec<Part>,
    /// Points, each in its part's own space.
    pub points: Vec<(Point, u16)>,
    pub faces: Vec<[u16; 3]>,
    /// Which way the surface looks at every corner of a face, in the part's own space (`soften`).
    pub soft: Vec<[Point; 3]>,
    /// Where its main engines and its guns sit, for a drawing that points at them.
    pub engines: Vec<Point>,
    pub guns: Vec<Point>,
    /// Time the gear takes; 0 for a ship without one that moves.
    pub secs: f32,
    /// Time its thrusters take to turn for VTOL; 0 for a ship where nothing turns.
    pub hover_secs: f32,
    /// They turn for landing too, with the gear.
    pub hover_lands: bool,
}

/// Raise it when the bytes mean something else.
const MARK: &[u8; 8] = b"SMFDsh02";
/// Up to 0.6.0, without VTOL: still read, such a model serves until the new ones are made.
const MARK_1: &[u8; 8] = b"SMFDsh01";

impl Ship {
    pub fn write(&self) -> Vec<u8> {
        let far = self.points.iter().flat_map(|p| p.0).fold(0.001f32, |m, v| m.max(v.abs()));
        let mut b = MARK.to_vec();
        for v in [self.secs, far, self.hover_secs] {
            b.extend(v.to_le_bytes());
        }
        b.push(self.hover_lands as u8);
        for n in [self.parts.len(), self.points.len(), self.faces.len()] {
            b.extend((n as u32).to_le_bytes());
        }
        for part in &self.parts {
            let [up, down] = &part.hover;
            b.extend([part.leg as u8 | (part.inner as u8) << 1, part.way.len() as u8, up.len() as u8, down.len() as u8]);
            part.way.iter().chain(up).chain(down).flatten().flatten().for_each(|v| b.extend(v.to_le_bytes()));
        }
        for (p, part) in &self.points {
            p.iter().for_each(|v| b.extend(((v / far * 32767.0).round() as i16).to_le_bytes()));
            b.extend(part.to_le_bytes());
        }
        self.faces.iter().flatten().for_each(|i| b.extend(i.to_le_bytes()));
        for list in [&self.engines, &self.guns] {
            let list = &list[..list.len().min(255)];
            b.push(list.len() as u8);
            list.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
        }
        b
    }

    /// `None` for anything `write` did not make.
    pub fn read(b: &[u8]) -> Option<Self> {
        let old = b.starts_with(MARK_1);
        let mut rest = b.strip_prefix(if old { MARK_1 } else { MARK })?;
        let mut take = |n: usize| {
            let (a, r) = rest.split_at_checked(n)?;
            rest = r;
            Some(a)
        };
        let float = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let short = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
        let (secs, far) = (float(take(4)?), float(take(4)?));
        let hover_secs = if old { 0.0 } else { float(take(4)?) };
        let hover_lands = !old && take(1)?[0] != 0;
        let head = take(12)?;
        let count = |i: usize| u32::from_le_bytes([head[i * 4], head[1 + i * 4], head[2 + i * 4], head[3 + i * 4]]) as usize;
        let mut ship = Self { secs, hover_secs, hover_lands, ..Default::default() };
        for _ in 0..count(0) {
            let [kind, n] = *take(2)? else { return None };
            let [up, down] = if old { [0, 0] } else { take(2)?.try_into().ok()? };
            let mut ways = |n: u8| -> Option<Vec<Place>> {
                let way: Vec<Place> = take(n as usize * 48)?.chunks_exact(48).map(|m| std::array::from_fn(|r| std::array::from_fn(|c| float(&m[(r * 4 + c) * 4..])))).collect();
                way.iter().flatten().flatten().all(|v| v.is_finite()).then_some(way)
            };
            let (way, hover) = (ways(n)?, [ways(up)?, ways(down)?]);
            if way.is_empty() {
                return None;
            }
            ship.parts.push(Part { way, leg: kind & 1 != 0, hover, inner: kind & 2 != 0 });
        }
        for p in take(count(1).checked_mul(8)?)?.chunks_exact(8) {
            ship.points.push((std::array::from_fn(|k| short(&p[k * 2..]) as i16 as f32 / 32767.0 * far), short(&p[6..])));
        }
        for f in take(count(2).checked_mul(6)?)?.chunks_exact(6) {
            ship.faces.push(std::array::from_fn(|k| short(&f[k * 2..])));
        }
        for list in [&mut ship.engines, &mut ship.guns] {
            let n = take(1)?[0] as usize;
            list.extend(take(n * 12)?.chunks_exact(12).map(|p| std::array::from_fn::<f32, 3, _>(|k| float(&p[k * 4..]))));
        }
        let whole = rest.is_empty() && secs.is_finite() && hover_secs.is_finite() && far.is_finite() && !ship.faces.is_empty();
        let known = ship.points.iter().all(|p| (p.1 as usize) < ship.parts.len()) && ship.faces.iter().flatten().all(|i| (*i as usize) < ship.points.len());
        (whole && known).then(|| {
            ship.soften();
            ship
        })
    }

    /// Finds out where faces go on into each other: there the light runs smoothly, at a sharp fold it breaks.
    pub fn soften(&mut self) {
        let flat: Vec<Point> = self.faces.iter().map(|f| f.map(|i| self.points[i as usize].0)).map(|[a, b, c]| cross(sub(b, a), sub(c, a))).collect();
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); self.points.len()];
        self.faces.iter().enumerate().for_each(|(k, f)| f.iter().for_each(|i| around[*i as usize].push(k as u32)));
        let unit = |v: Point| {
            let n = dot(v, v).sqrt().max(1e-12);
            v.map(|x| x / n)
        };
        let units: Vec<Point> = flat.iter().map(|n| unit(*n)).collect();
        self.soft = (0..self.faces.len())
            .map(|k| {
                self.faces[k].map(|i| {
                    // larger faces count for more. The game's surfaces are not all wound the same way round
                    let sum = around[i as usize].iter().fold([0.0f32; 3], |s, o| {
                        let same = dot(units[*o as usize], units[k]);
                        if same.abs() < 0.75 { s } else { std::array::from_fn(|a| s[a] + flat[*o as usize][a] * same.signum()) }
                    });
                    unit(sum)
                })
            })
            .collect();
    }

    /// Which way a face looks, in its part's own space; either of the two.
    pub fn flat(&self, f: &[u16; 3]) -> Point {
        let [a, b, c] = f.map(|i| self.points[i as usize].0);
        let n = cross(sub(b, a), sub(c, a));
        let len = dot(n, n).sqrt().max(1e-12);
        n.map(|v| v / len)
    }

    /// Where every part is with the gear and VTOL so far `out` (0 up, 1 down); `None` for a leg that is away.
    fn posed(&self, out: [f32; 2]) -> Vec<Option<Place>> {
        self.parts.iter().map(|p| (!p.leg || out[0] > 0.0).then(|| p.at(out))).collect()
    }

    /// A made-up ship for the demo, the tests and the screenshots.
    pub fn sample() -> Arc<Self> {
        static SAMPLE: std::sync::LazyLock<Arc<Ship>> = std::sync::LazyLock::new(|| Arc::new(sample()));
        Arc::clone(&SAMPLE)
    }
}

/// From where the ship is seen, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Its nose: 0 up in the picture, a quarter turn to the right.
    pub turn: f32,
    /// How steep it is seen: a quarter turn from right above, 0 from behind.
    pub pitch: f32,
}

impl View {
    /// Rows: right in the picture, up in it, towards the eye.
    fn axes(self) -> [Point; 3] {
        let ((st, ct), (sp, cp)) = (self.turn.sin_cos(), self.pitch.sin_cos());
        let see = |p: Point| {
            let p = [p[0] * ct + p[1] * st, p[1] * ct - p[0] * st, p[2]];
            [p[0], p[1] * sp + p[2] * cp, p[2] * sp - p[1] * cp]
        };
        let (x, y, z) = (see([1.0, 0.0, 0.0]), see([0.0, 1.0, 0.0]), see([0.0, 0.0, 1.0]));
        std::array::from_fn(|k| [x[k], y[k], z[k]])
    }
}

/// Colours of the picture: surfaces in the shade and in the light, and the lines along its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub dark: Color32,
    pub light: Color32,
    pub line: Color32,
}

/// Points that are drawn for one of the picture, along each side. Two make smooth edges; one is enough
/// for a ship that moves where the processor has to draw it.
pub const FINE: usize = 2;
pub const LIGHT: Point = [-0.41, 0.55, 0.73];

/// How a picture shows the ship's space, to point at something in it.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    axes: [Point; 3],
    middle: Point,
    /// Points of the picture per metre, for one that is 1 wide.
    scale: f32,
    /// Height of the picture over its width.
    high: f32,
}

impl Shown {
    /// Where a point of the ship is, as parts of the picture's width and height.
    pub fn at(&self, p: Point) -> [f32; 2] {
        let [x, y] = [0, 1].map(|k| (dot(self.axes[k], p) - self.middle[k]) * self.scale);
        [0.5 + x, 0.5 - y / self.high]
    }

    /// The middle of those on the left and of those on the right; one in the middle counts for both.
    pub fn sides(&self, of: &[Point]) -> Option<[[f32; 2]; 2]> {
        let mean = |list: Vec<&Point>| {
            let n = list.len() as f32;
            (n > 0.0).then(|| self.at(std::array::from_fn(|k| list.iter().map(|p| p[k]).sum::<f32>() / n)))
        };
        let side = |s: f32| mean(of.iter().filter(|p| p[0] * s > 0.3).collect());
        let all = mean(of.iter().collect())?;
        Some([side(-1.0).unwrap_or(all), side(1.0).unwrap_or(all)])
    }
}

/// Where the ship and its parts are in a picture of `size` points, as large as they fit.
pub struct Framed {
    axes: [Point; 3],
    /// How the eye sees every part; `None` for a leg that is away.
    pub seen_as: Vec<Option<Place>>,
    points: Vec<Option<Point>>,
    low: Point,
    high: Point,
    pub middle: Point,
    /// Points of the picture per metre.
    pub scale: f32,
    size: [usize; 2],
}

impl Framed {
    pub fn new(ship: &Ship, out: [f32; 2], view: View, fine: usize, size: [usize; 2]) -> Self {
        let axes = view.axes();
        let eye: Place = axes.map(|a| [a[0], a[1], a[2], 0.0]);
        let seen_as: Vec<Option<Place>> = ship.posed(out).iter().map(|w| w.as_ref().map(|w| chain(&eye, w))).collect();
        let points: Vec<Option<Point>> = ship.points.iter().map(|(p, part)| seen_as[*part as usize].as_ref().map(|m| put(m, *p))).collect();
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in points.iter().flatten() {
            for k in 0..3 {
                (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
            }
        }
        // its hull in the middle, also where one wing is longer: the game builds ships around this line
        if view.turn == 0.0 {
            high[0] = high[0].max(-low[0]);
            low[0] = -high[0];
        }
        let middle = std::array::from_fn(|k| (low[k] + high[k]) / 2.0);
        let mut f = Self { axes, seen_as, points, low, high, middle, scale: 0.0, size };
        // room for the line around it, the same however fine it is drawn: else a ship that begins to move would shrink
        let room = 3.0 * fine as f32;
        f.scale = ((size[0] as f32 - room) / f.span(0)).min((size[1] as f32 - room) / f.span(1)).max(0.0);
        f
    }

    /// Metres from one end to the other: across, up, towards the eye.
    pub fn span(&self, k: usize) -> f32 {
        (self.high[k] - self.low[k]).max(0.001)
    }

    /// Metres between two parts from which on a line separates them.
    pub fn far(&self) -> f32 {
        self.span(1).max(self.span(0)) * 0.035
    }

    pub fn shown(&self) -> Shown {
        let [w, h] = self.size.map(|s| s as f32);
        Shown { axes: self.axes, middle: self.middle, scale: self.scale / w, high: h / w }
    }
}

/// The ship as large as fits into `w` × `h`, drawn by the processor. The app has the graphics card do it
/// (`gpu.rs`), by the same rules.
pub fn picture(ship: &Ship, out: [f32; 2], view: View, paint: Paint, fine: usize, [w, h]: [usize; 2]) -> (ColorImage, Shown) {
    let (fw, fh) = (w * fine, h * fine);
    let mut f = Framed::new(ship, out, view, fine, [fw, fh]);
    let (middle, scale, far, shown) = (f.middle, f.scale, f.far() * f.scale, f.shown());
    let seen_as = f.seen_as;
    let points: Vec<Option<Point>> = std::mem::take(&mut f.points)
        .into_iter()
        .map(|p| p.map(|p| [fw as f32 / 2.0 + (p[0] - middle[0]) * scale, fh as f32 / 2.0 - (p[1] - middle[1]) * scale, (p[2] - middle[2]) * scale]))
        .collect();

    const NONE: u32 = u32::MAX;
    let mut depth = vec![f32::MIN; fw * fh];
    let mut seen = vec![NONE; fw * fh];
    let mut shade = vec![0.0f32; fw * fh];
    let mut normals = vec![[0.0f32; 3]; ship.faces.len()];
    for (i, f) in ship.faces.iter().enumerate() {
        let [Some(a), Some(b), Some(c)] = f.map(|k| points[k as usize]) else { continue };
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area.abs() < 1e-4 {
            continue;
        }
        let from = |k: usize, most: usize| ((a[k].min(b[k]).min(c[k]) - 0.5).ceil().max(0.0) as usize, ((a[k].max(b[k]).max(c[k]) - 0.5).floor() + 1.0).clamp(0.0, most as f32) as usize);
        let ((x0, x1), (y0, y1)) = (from(0, fw), from(1, fh));
        // most faces are smaller than a point and between them
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let n = cross(sub(b, a), sub(c, a));
        // towards the eye, whichever way round the points are; y points down in the picture
        let len = dot(n, n).sqrt() * n[2].signum();
        normals[i] = [n[0] / len, -n[1] / len, n[2] / len];
        // the light at the three corners
        let lit = ship.soft[i].map(|n| {
            let way = seen_as[ship.points[f[0] as usize].1 as usize].unwrap_or(STAY);
            let n = way.map(|r| r[0] * n[0] + r[1] * n[1] + r[2] * n[2]);
            let side = dot(n, normals[i]).signum() / dot(n, n).sqrt().max(1e-6);
            0.12 + 0.88 * (dot(n, LIGHT) * side).max(0.0)
        });
        // weights of b and c, and what one step to the right adds
        let (db, dc) = ((c[1] - a[1]) / area, (a[1] - b[1]) / area);
        for y in y0..y1 {
            let (px, py) = (x0 as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
            let wb = (px * (c[1] - a[1]) - (c[0] - a[0]) * py) / area;
            let wc = ((b[0] - a[0]) * py - px * (b[1] - a[1])) / area;
            // the steps to the right at which each of the three weights is not below zero
            let (mut first, mut last) = (0.0f32, (x1 - x0 - 1) as f32);
            for (w, d) in [(wb, db), (wc, dc), (1.0 - wb - wc, -db - dc)] {
                if d > 0.0 {
                    first = first.max(-w / d);
                } else if d < 0.0 {
                    last = last.min(-w / d);
                } else if w < 0.0 {
                    last = -1.0;
                }
            }
            if first > last {
                continue;
            }
            let (first, last) = (first.ceil() as usize, last.floor() as usize);
            for k in first..=last {
                let (at, k) = (y * fw + x0 + k, k as f32);
                let z = a[2] + (wb + db * k) * (b[2] - a[2]) + (wc + dc * k) * (c[2] - a[2]);
                if z > depth[at] {
                    (depth[at], seen[at]) = (z, i as u32);
                    shade[at] = lit[0] + (wb + db * k) * (lit[1] - lit[0]) + (wc + dc * k) * (lit[2] - lit[0]);
                }
            }
        }
    }

    // an edge: the ship ends here, another part lies far behind, or the surface has a sharp fold
    let edge = |a: usize, b: usize| {
        let (fa, fb) = (seen[a], seen[b]);
        if fa == fb {
            return 0.0;
        }
        if fa == NONE || fb == NONE || (depth[a] - depth[b]).abs() > far {
            return 1.0;
        }
        ((0.72 - dot(normals[fa as usize], normals[fb as usize])) * 2.5).clamp(0.0, 0.7)
    };
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 4];
            for k in 0..fine * fine {
                let (fx, fy) = (x * fine + k % fine, y * fine + k / fine);
                let at = fy * fw + fx;
                let right = if fx + 1 < fw { edge(at, at + 1) } else { 0.0 };
                let below = if fy + 1 < fh { edge(at, at + fw) } else { 0.0 };
                // as wide as it would be with two
                let line = right.max(below) * fine as f32 / 2.0;
                let mut c = [0.0f32; 4];
                if seen[at] != NONE {
                    let l = shade[at];
                    let (a, b) = (paint.dark.to_array(), paint.light.to_array());
                    c = std::array::from_fn(|i| a[i] as f32 + (b[i] as f32 - a[i] as f32) * l);
                }
                // colours come multiplied with their alpha already
                let (ink, over) = (paint.line.to_array(), line * paint.line.a() as f32 / 255.0);
                for i in 0..4 {
                    sum[i] += c[i] * (1.0 - over) + ink[i] as f32 * line;
                }
            }
            let [r, g, b, a] = sum.map(|v| (v / (fine * fine) as f32).round() as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    (ColorImage::new([w, h], pixels), shown)
}

/// How far the gear and VTOL are, and with the gear the view: the game tells only that they move, not how far they got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    /// 0 up, 1 down.
    pub out: f32,
    /// VTOL: 0 off, 1 its thrusters are turned.
    pub hover: f32,
    /// 0: seen as in flight, 1: the eye has come down to the ship's own height, where its gear shows.
    pub tilt: f32,
    /// 0: as in flight, 1: in quantum travel, where the eye is behind the ship and streaks rush past it.
    pub jump: f32,
    /// The time of the last step.
    at: f64,
}

/// Seconds the eye takes to come down, and to go up again.
const TILT: f32 = 0.7;

impl Gear {
    /// As the ship is found: nothing moves yet.
    pub fn new(down: bool, hover: bool, now: f64) -> Self {
        let [out, hover] = [down, hover].map(|on| if on { 1.0 } else { 0.0 });
        Self { out, hover, tilt: out, jump: 0.0, at: now }
    }

    /// On to `now`; `secs`: what the whole way takes, for the gear and for VTOL; `jump`: the ship travels
    /// through quantum.
    pub fn step(&mut self, down: bool, hover: bool, jump: bool, secs: [f32; 2], now: f64) {
        // a window that was hidden for long goes on from where it was, not at once to the end
        let dt = (now - self.at).clamp(0.0, 0.25) as f32;
        self.at = now;
        let go = |v: f32, on: bool, secs: f32| {
            let to = if on { 1.0 } else { 0.0 };
            if secs > 0.0 { toward(v, to, dt / secs) } else { to }
        };
        (self.out, self.hover) = (go(self.out, down, secs[0]), go(self.hover, hover, secs[1]));
        self.tilt = toward(self.tilt, self.down_here(), dt / TILT);
        self.jump = toward(self.jump, if jump { 1.0 } else { 0.0 }, dt / TILT);
    }

    pub fn moves(&self) -> bool {
        self.out.fract() != 0.0 || self.hover.fract() != 0.0 || self.tilt != self.down_here() || self.jump.fract() != 0.0
    }

    /// Where the eye goes to: it stays behind the ship until the gear is all the way up.
    fn down_here(&self) -> f32 {
        if self.out > 0.0 { 1.0 } else { 0.0 }
    }
}

fn toward(v: f32, to: f32, by: f32) -> f32 {
    v + (to - v).clamp(-by, by)
}

/// The model of the ship the player sits in, as the desktop app hands it to its window and to every iPad.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Craft {
    /// The telemetry's name for the ship; empty for the made-up one.
    #[prost(string, tag = "1")]
    pub class: String,
    /// `Ship::write`; empty while there is none.
    #[prost(bytes = "vec", tag = "2")]
    pub ship: Vec<u8>,
}

impl Craft {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the demo runs on the PC
    pub fn sample() -> Self {
        Self { class: String::new(), ship: Ship::sample().write() }
    }
}

/// What the instruments show of it in this frame.
#[derive(Clone)]
pub struct Now {
    pub ship: Arc<Ship>,
    /// The gear: 0 up, 1 down; and VTOL: 0 off, 1 on.
    pub out: [f32; 2],
    /// How far the eye has come down.
    pub tilt: f32,
    /// ... and to which pitch (`View`): 0 is right behind the ship.
    pub down: f32,
    /// How far it is into quantum travel, or out of it again.
    pub jump: f32,
    /// ... and how far the eye has gone behind it for that: not for a ship that stands upright (`landed`).
    pub behind: f32,
}

#[derive(Default)]
struct Held {
    class: String,
    ship: Option<Arc<Ship>>,
    gear: Option<Gear>,
    /// What the game said last about VTOL.
    vtol: bool,
}

// like the stats: the window sets it once per frame, the instruments read it
thread_local! {
    static HELD: RefCell<Held> = RefCell::default();
}

/// Another ship.
pub fn set(craft: &Craft) {
    HELD.set(Held { class: craft.class.clone(), ship: Ship::read(&craft.ship).map(Arc::new), ..Default::default() });
}

/// Moves the gear and VTOL on to `now`; `down`, `hover`: where they are or go to, unset when the game does not
/// say; `jump`: the ship travels through quantum. True while something moves.
pub fn step(down: Option<bool>, hover: Option<bool>, jump: bool, now: f64) -> bool {
    HELD.with_borrow_mut(|h| {
        let Some(ship) = &h.ship else { return false };
        let down = down.unwrap_or(h.gear.is_some_and(|g| g.out >= 0.5));
        h.vtol = hover.unwrap_or(h.vtol);
        let hover = h.vtol || ship.hover_lands && down;
        let gear = h.gear.get_or_insert(Gear::new(down, hover, now));
        gear.step(down, hover, jump, [ship.secs, ship.hover_secs], now);
        gear.moves()
    })
}

/// The ship with this name; `None` when there is no model of it.
pub fn now(class: &str) -> Option<Now> {
    HELD.with_borrow(|h| {
        let (ship, g) = (h.ship.as_ref().filter(|_| h.class == class)?, h.gear?);
        let down = landed(class);
        let lies = |v: f32| if down.is_some() { v } else { 0.0 };
        Some(Now { ship: Arc::clone(ship), out: [g.out, g.hover], tilt: lies(g.tilt), down: down.unwrap_or(0.0), jump: g.jump, behind: lies(g.jump) })
    })
}

/// The pitch from which a ship is seen while its gear is out: from right behind, where the gear shows. `None`
/// for one that is seen as in flight then: Gatac builds upright, and from behind such a ship shows nothing one
/// would know it by (the user's wish). Not their Railen and Tyilui, which lie like other ships. Their Hyun
/// stands up on its gear: it is seen a little more from above then, as it stands in a hangar (the user, with
/// a picture of it, 2026-12-31; the pitch is our choice from four).
pub fn landed(class: &str) -> Option<f32> {
    let class = class.to_ascii_lowercase();
    let is = |name: &str| class.starts_with(name);
    match () {
        _ if is("gama_hyun") => Some(1.3),
        _ if is("gama_") && !is("gama_railen") && !is("gama_tyilui") => None,
        _ => Some(0.0),
    }
}

/// The made-up ship, or a real one kept from the game: `SHIP=file.bin`.
#[cfg(test)]
pub fn sample_or_file() -> Arc<Ship> {
    std::env::var("SHIP").map_or_else(|_| Ship::sample(), |f| Arc::new(Ship::read(&std::fs::read(f).unwrap()).unwrap()))
}

/// Fuselage, wings, engines, and three legs behind their doors.
fn sample() -> Ship {
    let mut s = Ship { secs: 3.0, hover_secs: 2.0, ..Default::default() };
    // a tube through rings: place along the ship, half width, half height, height of its middle
    fn tube(s: &mut Ship, part: Part, x: f32, rings: &[[f32; 4]], sides: usize) {
        let n = s.parts.len() as u16;
        s.parts.push(part);
        let from = s.points.len() as u16;
        for [y, a, b, z] in rings {
            for k in 0..sides {
                let t = (k as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
                // corners of a box for four sides
                let r = if sides == 4 { std::f32::consts::SQRT_2 } else { 1.0 };
                s.points.push(([x + a * r * t.cos(), *y, z + b * r * t.sin()], n));
            }
        }
        let k = sides as u16;
        let at = |ring: usize, i: u16| from + ring as u16 * k + i % k;
        for ring in 1..rings.len() {
            for i in 0..k {
                s.faces.push([at(ring - 1, i), at(ring - 1, i + 1), at(ring, i)]);
                s.faces.push([at(ring, i), at(ring - 1, i + 1), at(ring, i + 1)]);
            }
        }
        for ring in [0, rings.len() - 1] {
            (1..k - 1).for_each(|i| s.faces.push([at(ring, 0), at(ring, i), at(ring, i + 1)]));
        }
    }
    let still = || Part { way: vec![STAY], ..Default::default() };
    tube(&mut s, still(), 0.0, &[[9.5, 0.25, 0.15, -0.1], [6.0, 0.9, 0.6, 0.0], [2.0, 1.4, 0.95, 0.1], [-4.0, 1.5, 1.0, 0.1], [-6.5, 1.0, 0.7, 0.2]], 8);
    tube(&mut s, still(), 0.0, &[[5.2, 0.1, 0.1, 0.55], [3.8, 0.5, 0.45, 0.8], [1.6, 0.5, 0.4, 1.0], [0.2, 0.15, 0.1, 1.05]], 6);
    for side in [-1.0f32, 1.0] {
        tube(&mut s, still(), 2.1 * side, &[[1.5, 0.45, 0.4, 0.1], [-1.0, 0.7, 0.65, 0.1], [-6.0, 0.7, 0.65, 0.1]], 8);
        // the nozzle turns down for VTOL
        let turn = (0..=24).map(|k| {
            let (sin, cos) = (k as f32 / 24.0 * 1.4).sin_cos();
            chain(&[[1.0, 0.0, 0.0, 0.0], [0.0, cos, -sin, -6.0], [0.0, sin, cos, 0.1]], &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 6.0], [0.0, 0.0, 1.0, -0.1]])
        });
        tube(&mut s, Part { hover: [turn.collect(), Vec::new()], ..still() }, 2.1 * side, &[[-6.0, 0.7, 0.65, 0.1], [-7.6, 0.45, 0.45, 0.1]], 8);
        // a wing and a fin: flat, swept back
        for (tip, root) in [([[7.5, -4.0, -0.4], [7.5, -5.8, -0.4]], [[2.4, 0.5, 0.1], [2.4, -5.0, 0.1]]), ([[3.6, -6.6, 2.6], [3.6, -7.8, 2.6]], [[2.3, -4.0, 0.5], [2.3, -6.8, 0.5]])] {
            let n = s.parts.len() as u16;
            s.parts.push(still());
            let from = s.points.len() as u16;
            for thick in [-1.0, 1.0] {
                for (p, t) in root.iter().map(|p| (p, 0.14)).chain(tip.iter().map(|p| (p, 0.04))) {
                    let along = if root[0][2] > 0.3 { [thick * t, 0.0] } else { [0.0, thick * t] };
                    s.points.push(([(p[0] + along[0]) * side, p[1], p[2] + along[1]], n));
                }
            }
            for f in [[0, 1, 2], [2, 1, 3], [4, 5, 6], [6, 5, 7], [0, 2, 4], [4, 2, 6], [1, 3, 5], [5, 3, 7], [2, 3, 6], [6, 3, 7]] {
                s.faces.push(f.map(|i: u16| from + i));
            }
        }
    }
    let steps = 24;
    let swing = |at: Point, turn: &dyn Fn(f32) -> Place| -> Vec<Place> {
        (0..=steps).map(|k| chain(&[[1.0, 0.0, 0.0, at[0]], [0.0, 1.0, 0.0, at[1]], [0.0, 0.0, 1.0, at[2]]], &turn(k as f32 / steps as f32))).collect()
    };
    for at in [[0.0, 5.0, -0.35], [-1.9, -2.5, -0.4], [1.9, -2.5, -0.4]] {
        // the leg folds forward, the doors open before it and stay
        let leg = swing(at, &|k| {
            let (sin, cos) = ((1.0 - ((k - 0.25) / 0.75).clamp(0.0, 1.0)) * 1.5).sin_cos();
            [[1.0, 0.0, 0.0, 0.0], [0.0, cos, -sin, 0.0], [0.0, sin, cos, 0.0]]
        });
        tube(&mut s, Part { way: leg.clone(), leg: true, ..Default::default() }, 0.0, &[[0.1, 0.1, 0.9, -0.9], [-0.1, 0.1, 0.9, -0.9]], 4);
        tube(&mut s, Part { way: leg, leg: true, ..Default::default() }, 0.0, &[[0.45, 0.22, 0.12, -1.85], [-0.45, 0.22, 0.12, -1.85]], 4);
        for side in [-1.0f32, 1.0] {
            let door = swing([at[0] + 0.4 * side, at[1] + 0.8, at[2] - 0.32], &|k| {
                let (sin, cos) = ((k / 0.3).clamp(0.0, 1.0) * 1.7 * side).sin_cos();
                [[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0]]
            });
            tube(&mut s, Part { way: door, ..Default::default() }, -0.2 * side, &[[1.1, 0.19, 0.03, 0.0], [-1.1, 0.19, 0.03, 0.0]], 4);
        }
    }
    s.engines = vec![[-2.1, -6.0, 0.1], [2.1, -6.0, 0.1]];
    s.guns = vec![[-5.0, -2.6, -0.2], [5.0, -2.6, -0.2]];
    s.soften();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Paint = Paint { dark: Color32::from_gray(40), light: Color32::WHITE, line: Color32::BLACK };
    const ABOVE: View = View { turn: 0.0, pitch: std::f32::consts::FRAC_PI_2 };

    #[test]
    fn a_ship_is_read_as_it_was_written() {
        let ship = Ship::sample();
        let bytes = ship.write();
        let back = Ship::read(&bytes).unwrap();
        assert_eq!((&back.parts, &back.faces, back.secs, back.hover_secs), (&ship.parts, &ship.faces, ship.secs, ship.hover_secs));
        assert!(back.points.iter().zip(&ship.points).all(|(a, b)| a.1 == b.1 && (0..3).all(|k| (a.0[k] - b.0[k]).abs() < 0.001)));
        // cut off, with something behind it, and with every byte of the head changed
        assert!((0..bytes.len()).step_by(97).all(|n| Ship::read(&bytes[..n]).is_none()));
        assert!(Ship::read(&[&bytes[..], b"x"].concat()).is_none());
        for i in 0..200 {
            let mut bad = bytes.clone();
            bad[i] ^= 0xff;
            if let Some(s) = Ship::read(&bad) {
                picture(&s, [0.5; 2], ABOVE, PLAIN, FINE, [8, 8]);
            }
        }
    }

    #[test]
    fn from_above_the_nose_is_up_and_the_picture_is_filled() {
        let img = picture(&Ship::sample(), [1.0, 0.0], ABOVE, PLAIN, FINE, [60, 80]).0;
        let wide = |img: &ColorImage, y: usize| (0..60).filter(|x| img.pixels()[y * 60 + x].a() > 128).count();
        let rows: Vec<usize> = (0..80).filter(|y| wide(&img, *y) > 0).collect();
        let (nose, long) = (rows[0], rows.len());
        assert!(wide(&img, nose + 3) < 8 && wide(&img, nose + long * 3 / 4) > 40, "{:?}", rows.iter().map(|y| wide(&img, *y)).collect::<Vec<_>>());
        assert!(long > 60 || (0..80).any(|y| wide(&img, y) > 54), "it fills the picture");
        // to the right for a skin that wants it lying
        let right = picture(&Ship::sample(), [1.0, 0.0], View { turn: std::f32::consts::FRAC_PI_2, ..ABOVE }, PLAIN, FINE, [80, 60]).0;
        let high = |x: usize| (0..60).filter(|y| right.pixels()[y * 80 + x].a() > 128).count();
        let cols: Vec<usize> = (0..80).filter(|x| high(*x) > 0).collect();
        assert!(high(cols[cols.len() - 4]) < 8 && high(cols[cols.len() / 4]) > 40, "{:?}", cols.iter().map(|x| high(*x)).collect::<Vec<_>>());
    }

    #[test]
    fn the_gear_takes_its_time_and_turns_back_on_the_way() {
        let mut g = Gear::new(true, false, 10.0);
        g.step(true, false, false, [3.0, 2.0], 10.05);
        assert_eq!((g.out, g.tilt, g.moves()), (1.0, 1.0, false), "found with its gear down, nothing moves");
        let mut now = 10.05;
        let mut run = |g: &mut Gear, down: bool, secs: f64| {
            let end = now + secs;
            while now < end - 1e-9 {
                now += 0.05;
                g.step(down, false, false, [3.0, 2.0], now);
            }
        };
        run(&mut g, false, 1.5);
        assert!((g.out - 0.5).abs() < 0.02 && g.tilt == 1.0, "{g:?}");
        run(&mut g, true, 0.75);
        assert!((g.out - 0.75).abs() < 0.02, "{g:?}");
        run(&mut g, true, 1.0);
        assert!(g.out == 1.0 && g.tilt == 1.0 && !g.moves(), "the eye stays behind it: {g:?}");
        run(&mut g, false, 2.9);
        assert!(g.out > 0.0 && g.tilt == 1.0, "not before it is up: {g:?}");
        run(&mut g, false, 1.0);
        assert!(g.out == 0.0 && g.tilt == 0.0 && !g.moves(), "{g:?}");
        // a ship without gear that moves
        let mut g = Gear::new(true, false, 0.0);
        (1..20).for_each(|k| g.step(false, false, false, [0.0; 2], k as f64 * 0.1));
        assert!(g.out == 0.0 && g.tilt == 0.0 && !g.moves());
    }

    #[test]
    fn vtol_turns_the_thrusters_in_its_own_time_and_lets_the_view_alone() {
        set(&Craft { class: "A".into(), ..Craft::sample() });
        let at = |t: f64, on: Option<bool>| {
            let moves = step(Some(false), on, false, t);
            (now("A").unwrap().out, moves)
        };
        // found with VTOL on: nothing moves
        assert_eq!(at(0.0, Some(true)), ([0.0, 1.0], false));
        (1..=10).for_each(|k| _ = at(k as f64 * 0.1, Some(false)));
        let (out, moves) = at(1.0, Some(false));
        assert!((out[1] - 0.5).abs() < 0.01 && moves, "{out:?}");
        (11..=25).for_each(|k| _ = at(k as f64 * 0.1, Some(false)));
        assert_eq!(at(2.5, None), ([0.0, 0.0], false), "the game says nothing: it stays");
        assert_eq!(now("A").unwrap().tilt, 0.0);
        // one that turns them for landing too: with the gear, and back with it, whatever the game says
        for (lands, out) in [(true, 1.0), (false, 0.0)] {
            set(&Craft { class: "A".into(), ship: Ship { hover_lands: lands, ..sample() }.write() });
            step(Some(true), None, false, 0.0);
            assert_eq!(now("A").unwrap().out, [1.0, out]);
            (1..=40).for_each(|k| _ = step(Some(false), None, false, k as f64 * 0.1));
            assert_eq!(now("A").unwrap().out, [0.0, 0.0]);
        }
    }

    #[test]
    fn a_part_that_gear_and_vtol_move_does_both() {
        let to = |x: f32, z: f32| -> Place { [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, z]] };
        // a quarter turn about the way ahead
        let turned: Place = [[0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0]];
        let mut part = Part { way: vec![STAY, to(4.0, 0.0)], leg: false, hover: [vec![STAY, turned], Vec::new()], inner: false };
        let at = |p: &Part, out| put(&p.at(out), [1.0, 0.0, 0.0]);
        assert_eq!([at(&part, [0.0, 0.0]), at(&part, [1.0, 0.0])], [[1.0, 0.0, 0.0], [5.0, 0.0, 0.0]]);
        assert_eq!(at(&part, [1.0, 1.0]), [0.0, 0.0, -5.0], "about the ship");
        part.inner = true;
        assert_eq!(at(&part, [1.0, 1.0]), [4.0, 0.0, -1.0], "about itself");
        part.hover[1] = vec![STAY, to(0.0, 2.0)];
        assert_eq!([at(&part, [0.0, 1.0]), at(&part, [1.0, 1.0])], [[0.0, 0.0, -1.0], [5.0, 0.0, 2.0]], "another way with the gear down");
        // it is kept, and a model from before VTOL is still read
        let ship = Ship { parts: vec![part], points: vec![([1.0, 0.0, 0.0], 0); 3], faces: vec![[0, 1, 2]], secs: 3.0, hover_secs: 2.0, ..Default::default() };
        assert_eq!(Ship::read(&ship.write()).unwrap().parts, ship.parts);
        let mut old = b"SMFDsh01".to_vec();
        [3.0f32, 1.0].iter().for_each(|v| old.extend(v.to_le_bytes()));
        [1u32, 1, 1].iter().for_each(|v| old.extend(v.to_le_bytes()));
        old.extend([1, 1]);
        STAY.iter().flatten().for_each(|v| old.extend(v.to_le_bytes()));
        old.extend([0; 8 + 6 + 2]);
        let read = Ship::read(&old).unwrap();
        assert_eq!((read.secs, read.hover_secs, &read.parts), (3.0, 0.0, &vec![Part { way: vec![STAY], leg: true, ..Default::default() }]));
    }

    #[test]
    fn quantum_travel_takes_the_eye_behind_the_ship_and_back() {
        let mut g = Gear::new(false, false, 0.0);
        g.step(false, false, true, [3.0, 2.0], 0.2);
        assert!(g.jump > 0.0 && g.jump < 1.0 && g.moves() && g.out == 0.0, "{g:?}");
        (3..30).for_each(|k| g.step(false, false, true, [3.0, 2.0], k as f64 * 0.1));
        assert!(g.jump == 1.0 && !g.moves(), "{g:?}");
        (30..60).for_each(|k| g.step(false, false, false, [3.0, 2.0], k as f64 * 0.1));
        assert!(g.jump == 0.0 && !g.moves(), "{g:?}");
        // a ship that stands upright is seen from above all the same, with the streaks around it
        for (class, behind) in [("AEGS_Gladius", 1.0), ("GAMA_Hyun", 1.0), ("GAMA_Syulen", 0.0)] {
            set(&Craft { class: class.into(), ..Craft::sample() });
            (0..30).for_each(|k| _ = step(Some(false), None, true, k as f64 * 0.1));
            assert!(now(class).is_some_and(|n| n.jump == 1.0 && n.behind == behind), "{class}");
        }
    }

    #[test]
    fn only_the_ship_of_this_name_shows() {
        set(&Craft { class: "A".into(), ..Craft::sample() });
        assert!(now("A").is_none() && !step(Some(true), None, false, 1.0), "found with its gear down");
        assert!(now("A").is_some_and(|n| n.out == [1.0, 0.0]) && now("B").is_none());
        assert!(step(Some(false), None, false, 1.1));
        set(&Craft { class: "A".into(), ..Default::default() });
        assert!(!step(None, None, false, 2.0) && now("A").is_none());
    }

    #[test]
    fn a_gatac_ship_that_stands_upright_is_always_seen_from_above() {
        for (class, tilt, down) in [("GAMA_Syulen", 0.0, 0.0), ("GAMA_Hyun", 1.0, 1.3), ("GAMA_Railen", 1.0, 0.0), ("gama_tyilui_PU_AI", 1.0, 0.0), ("AEGS_Gladius", 1.0, 0.0)] {
            set(&Craft { class: class.into(), ..Craft::sample() });
            step(Some(true), None, false, 1.0);
            assert!(now(class).is_some_and(|n| n.out == [1.0, 0.0] && n.tilt == tilt && n.down == down), "{class}");
        }
    }

    #[test]
    fn a_picture_tells_where_something_is() {
        let ship = Ship::sample();
        let (_, shown) = picture(&ship, [0.0, 0.0], ABOVE, PLAIN, FINE, [60, 80]);
        let [l, r] = shown.sides(&ship.engines).unwrap();
        assert!((l[0] + r[0] - 1.0).abs() < 0.01 && l[0] < 0.45 && l[1] > 0.6 && l[1] < 1.0, "{l:?} {r:?}");
        assert!(shown.sides(&[]).is_none());
        // straight from behind: right is right, up is up, and its length does not show
        let (_, shown) = picture(&ship, [1.0, 0.0], View { turn: 0.0, pitch: 0.0 }, PLAIN, FINE, [60, 80]);
        let ([x, y], from) = (shown.at([0.0; 3]), |p| shown.at(p));
        assert!(from([1.0, 0.0, 0.0])[0] > x && from([0.0, 0.0, 1.0])[1] < y && from([0.0, 5.0, 0.0]) == [x, y]);
        assert_eq!(shown.sides(&[[0.0, 1.0, 0.0]]).map(|[a, b]| a == b), Some(true));
        // one wing longer than the other: the hull stays in the middle
        let mut odd = sample();
        let tip = odd.points.iter_mut().max_by(|a, b| a.0[0].total_cmp(&b.0[0])).unwrap();
        tip.0[0] *= 2.0;
        let (_, shown) = picture(&odd, [1.0, 0.0], ABOVE, PLAIN, FINE, [60, 80]);
        assert_eq!(shown.at([0.0; 3])[0], 0.5);
    }

    /// While something moves it is drawn with fewer points (`FINE`), which must not show in its size.
    #[test]
    fn the_ship_keeps_its_size_when_its_gear_begins_and_ends_to_move() {
        let ship = Ship::sample();
        let wide = |out, fine, view| {
            let shown = picture(&ship, [out, 0.0], view, PLAIN, fine, [100, 100]).1;
            shown.at([1.0, 0.0, 0.0])[0] - shown.at([0.0; 3])[0]
        };
        for (still, moving, view) in [(0.0, 0.002, ABOVE), (1.0, 0.998, View { turn: 0.0, pitch: 0.0 })] {
            let (a, b) = (wide(still, FINE, view), wide(moving, 1, view));
            assert!((a / b - 1.0).abs() < 0.005, "{view:?}: {a} {b}");
        }
    }

    #[test]
    fn a_leg_is_gone_while_the_gear_is_up() {
        let ship = Ship::sample();
        let away = |out| ship.posed([out, 0.0]).iter().filter(|p| p.is_none()).count();
        assert_eq!([away(0.0), away(0.01), away(1.0)], [6, 0, 0]);
    }
}
