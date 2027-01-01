//! Reads the signature on the ship's scanner off the game's picture, because the telemetry does not tell it: a
//! small part of the screen a few times a second, and only while the player wants it (⚙ › Game & channel, off by
//! default), the ship is in scan mode and the game's window lies open there. Nothing of the game is touched: it
//! is the picture Windows shows. Native only.
//!
//! StarMFD itself finds the place: the sign the game puts before the number, and the digits behind it as spots
//! of ink (`find`). What the digits are tells Windows' own text recognition (`ocr`), and only a number the
//! catalogue knows as a signature counts (`number`): the game's type differs from ship to ship, and the
//! recognition misreads it now and then. Before Windows is asked, each digit is compared with patterns: those in
//! `digits.rs`, made from pictures of the game, then those of the game's own typefaces (`fonts.rs`).

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tokio::sync::watch;

/// How the picture is got; `App::logic` sets it.
pub static MODE: AtomicU8 = AtomicU8::new(OFF);
pub const OFF: u8 = 0;
/// A copy of the part as Windows composes it: costs next to nothing, but may be black for a game in full screen.
pub const LIGHT: u8 = 1;
/// The picture of the whole monitor from the graphics card; also for a game in full screen.
pub const FULL: u8 = 2;
/// The light way gets only black of the game; ⚙ says so.
pub static BLACK: AtomicBool = AtomicBool::new(false);
/// The full-screen way gets no picture of the monitor; ⚙ says so.
pub static NO_MONITOR: AtomicBool = AtomicBool::new(false);
/// Windows has no text recognition for any of the player's languages; ⚙ says so.
pub static NO_OCR: AtomicBool = AtomicBool::new(false);
/// A sample asked for with the button in the status bar (`samples`): what the window knew of the game then. The
/// reader keeps the picture with it at its next look and counts it.
pub static SAMPLE: Mutex<Option<String>> = Mutex::new(None);
pub static SAMPLES: AtomicUsize = AtomicUsize::new(0);
/// A number stands where the game shows signatures, whether it is read yet or not: the SCAN page shows that
/// the reader is at it.
pub static SEES: AtomicBool = AtomicBool::new(false);

/// Whether samples can be kept: in a debug build started with `SCAN_OUT=folder`, for tuning the reader on a ship
/// it misses (the user's wish on 2027-01-01). Pictures of the game never go into the repo.
pub fn samples() -> bool {
    cfg!(debug_assertions) && std::env::var_os("SCAN_OUT").is_some()
}

const LOOK_EVERY: Duration = Duration::from_millis(300);
/// Of the last `LOOKS` looks so many must agree, and more than on any other number: the text recognition
/// misreads a digit now and then, but not the same way each time. So many without a number, and it is gone.
const LOOKS: usize = 6;
const AGREE: usize = 3;
const GONE: usize = 5;

// shortcut: where the signature stands is taken from eleven screenshots of two ships (RSI Galaxy, Gatac Hyun,
// 16:9): at rest a little above the middle, and with the HUD wherever that swings while the ship turns. Widen it
// when a ship shows it elsewhere. All of it in parts of the screen's height, so a wide screen adds nothing.
const WIDE: f32 = 0.44;
const TOP: f32 = 0.20;
const HIGH: f32 = 0.36;
/// A window lower than this is none to play in.
const LEAST: i32 = 480;

/// The part of a picture of this size the signature is looked for in: left, top, width, height.
pub fn region(w: i32, h: i32) -> Option<[i32; 4]> {
    let (rw, rh) = ((h as f32 * WIDE) as i32, (h as f32 * HIGH) as i32);
    (h >= LEAST && w >= rw).then(|| [(w - rw) / 2, (h as f32 * TOP) as i32, rw, rh])
}

/// A part of the screen, the top row first; blue, green, red and one byte more for each point.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
}

// shortcut: the measures below are tuned on those screenshots, each 2000 points wide, with digits 7 points high;
// `real_scan` holds them against pictures of this PC. Not tried on a picture as the game draws it.
/// A point is ink when it is so much brighter than what is right around it, and at least `PART` of a hundred of
/// the brightest near it: what joins two digits is fainter than they are. Not more than that: beside a pale sign
/// the strokes of a coloured number are half as bright as it, and fell out at 45.
const MARGIN: u32 = 35;
const PART: u32 = 35;
/// How far "right around" and "near" reach, and how high a digit may be, in parts of the screen's height.
const AROUND: f32 = 0.0045;
const NEAR: f32 = 0.01;
const DIGIT_H: (f32, f32) = (0.0045, 0.014);
/// No digit is wider than this (width by height). From `WIDE_DIGIT` on it may be two that hang together by a
/// thread: a column with less than `THREAD` of a hundred of the ink of the fullest one.
const DIGIT_W: f32 = 1.15;
const WIDE_DIGIT: f32 = 0.75;
/// About so wide a digit is, to tell how many stick together: between the narrow type's 0.55 and the square one's 1.
const USUAL_DIGIT: f32 = 0.9;
const THREAD: u32 = 15;
/// More spots than a picture with a number in it has.
const SPOTS: usize = 3000;
/// A signature has at least so many digits.
const LEAST_DIGITS: usize = 3;
/// The sign is looked at with a digit so many points high, whatever its size on the screen; the text
/// recognition gets the digits a little larger, which it reads best.
const LARGE: f32 = 32.0;
const OCR_H: f32 = 40.0;

/// Ink that hangs together, by its corners (the last ones are not part of it).
#[derive(Clone, Copy, Debug)]
struct Spot {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Spot {
    fn w(&self) -> f32 {
        (self.x1 - self.x0) as f32
    }

    fn h(&self) -> f32 {
        (self.y1 - self.y0) as f32
    }

    fn mid(&self) -> f32 {
        (self.y0 + self.y1) as f32 / 2.0
    }

    fn join(&mut self, o: &Spot) {
        *self = Spot { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) };
    }
}

/// How much brighter each point is than what is right around it, and which of them are ink. The number is
/// white on most ships and has the HUD's colour on some, the sign before it the other way round. The box behind
/// both is their surroundings, whatever its colour.
fn ink(p: &Picture, screen: f32) -> (Vec<u8>, Vec<bool>) {
    let (w, h) = (p.w, p.h);
    // the mean of the colours, nothing cleverer: with the brightest colour weighed in, for a green number, the
    // corners of a violet HUD's box became ink and hardly a number of that ship was found (2027-01-01)
    let light: Vec<u8> = p.bgra.chunks_exact(4).map(|c| ((c[0] as u32 + c[1] as u32 + c[2] as u32) / 3) as u8).collect();
    // the sum of all points left of and above each, to tell the brightness of any box at once
    let mut sums = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w {
            row += light[y * w + x] as u32;
            sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
        }
    }
    let around = ((screen * AROUND) as usize).max(3);
    // the brightest of each cell, to tell what "bright" is near a point
    let cell = ((screen * NEAR) as usize).max(4);
    let cells = w.div_ceil(cell);
    let mut peaks = vec![0u8; cells * h.div_ceil(cell)];
    let mut over = vec![0; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(around), (y + around + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(around), (x + around + 1).min(w));
            let sum = sums[y1 * (w + 1) + x1] + sums[y0 * (w + 1) + x0] - sums[y0 * (w + 1) + x1] - sums[y1 * (w + 1) + x0];
            let o = (light[y * w + x] as u32).saturating_sub(sum / ((x1 - x0) * (y1 - y0)) as u32) as u8;
            over[y * w + x] = o;
            let peak = &mut peaks[y / cell * cells + x / cell];
            *peak = o.max(*peak);
        }
    }
    // of each cell and those beside it
    let near: Vec<u8> = (0..peaks.len())
        .map(|k| {
            let (cx, cy) = (k % cells, k / cells);
            let rows = cy.saturating_sub(1)..(cy + 2).min(peaks.len() / cells);
            rows.flat_map(|r| (cx.saturating_sub(1)..(cx + 2).min(cells)).map(move |c| r * cells + c)).map(|k| peaks[k]).max().unwrap_or(0)
        })
        .collect();
    let ink = (0..w * h).map(|k| over[k] as u32 > MARGIN && over[k] as u32 * 100 >= PART * near[k / w / cell * cells + k % w / cell] as u32).collect();
    (over, ink)
}

/// The spots of ink, also those that touch only at a corner. None for a picture full of them.
fn spots(ink: &[bool], w: usize, h: usize) -> Option<Vec<Spot>> {
    let mut seen = vec![false; ink.len()];
    let (mut all, mut todo) = (Vec::new(), Vec::new());
    for start in 0..ink.len() {
        if !ink[start] || seen[start] {
            continue;
        }
        let mut s = Spot { x0: w, y0: h, x1: 0, y1: 0 };
        seen[start] = true;
        todo.push(start);
        while let Some(at) = todo.pop() {
            let (x, y) = (at % w, at / w);
            s.join(&Spot { x0: x, y0: y, x1: x + 1, y1: y + 1 });
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let next = ny * w + nx;
                    if ink[next] && !seen[next] {
                        seen[next] = true;
                        todo.push(next);
                    }
                }
            }
        }
        all.push(s);
        if all.len() > SPOTS {
            return None;
        }
    }
    Some(all)
}

/// Digits that stick together, each by itself: cut where the least ink is, near where one digit should end,
/// as long as a part is too wide for a digit, or hangs together by a thread only.
fn apart(over: &[u8], ink: &[bool], w: usize, s: Spot, out: &mut Vec<Spot>) {
    let column = |x: usize| (s.y0..s.y1).filter(|y| ink[y * w + x]).map(|y| over[y * w + x] as u32).sum::<u32>();
    // so many digits it may be, and so far from the end of one a cut may lie
    let n = (s.w() / (USUAL_DIGIT * s.h())).round().max(2.0);
    let slack = (0.25 * s.h()).round() as usize;
    let ends = (1..n as usize).map(|k| s.x0 + (k as f32 * s.w() / n).round() as usize);
    let cuts = ends.flat_map(|end| end.saturating_sub(slack).max(s.x0 + 2)..(end + slack + 1).min(s.x1.saturating_sub(2)));
    let cut = cuts.min_by_key(|x| column(*x)).filter(|_| s.w() > WIDE_DIGIT * s.h());
    let most = (s.x0..s.x1).map(column).max().unwrap_or(0);
    match cut.filter(|x| s.w() > DIGIT_W * s.h() + 1.0 || column(*x) * 100 < THREAD * most) {
        Some(x) => {
            // each part as high and wide as its own ink
            let tight = |x0: usize, x1: usize| {
                let dots = || (s.y0..s.y1).flat_map(move |y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| ink[y * w + x]);
                let (xs, ys) = (dots().map(|d| d.0), dots().map(|d| d.1));
                Some(Spot { x0: xs.clone().min()?, y0: ys.clone().min()?, x1: xs.max()? + 1, y1: ys.max()? + 1 })
            };
            [tight(s.x0, x), tight(x + 1, s.x1)].into_iter().flatten().for_each(|part| apart(over, ink, w, part, out));
        }
        None => out.push(s),
    }
}

/// A part of the picture enlarged, as ink or none, with a rim of none around it.
struct Shape {
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Shape {
    /// The spot, `k` times as large: between the points, and ink where it is half as bright as the brightest.
    fn of(over: &[u8], w: usize, s: &Spot, k: f32) -> Self {
        let peak = (s.y0..s.y1).flat_map(|y| (s.x0..s.x1).map(move |x| y * w + x)).map(|k| over[k]).max().unwrap_or(1).max(1) as f32;
        let (sw, sh) = (((s.x1 - s.x0) as f32 * k) as usize + 2, ((s.y1 - s.y0) as f32 * k) as usize + 2);
        // beyond the spot is none: what stands beside it is another's
        let at = |x: i32, y: i32| if x < s.x0 as i32 || y < s.y0 as i32 || x >= s.x1 as i32 || y >= s.y1 as i32 { 0.0 } else { over[y as usize * w + x as usize] as f32 };
        let mut on = vec![false; sw * sh];
        for oy in 1..sh - 1 {
            for ox in 1..sw - 1 {
                let (fx, fy) = ((ox as f32 - 0.5) / k - 0.5 + s.x0 as f32, (oy as f32 - 0.5) / k - 0.5 + s.y0 as f32);
                let (ix, iy) = (fx.floor(), fy.floor());
                let (tx, ty) = (fx - ix, fy - iy);
                let (ix, iy) = (ix as i32, iy as i32);
                let v = (at(ix, iy) * (1.0 - tx) + at(ix + 1, iy) * tx) * (1.0 - ty) + (at(ix, iy + 1) * (1.0 - tx) + at(ix + 1, iy + 1) * tx) * ty;
                on[oy * sw + ox] = v >= 0.5 * peak;
            }
        }
        Self { w: sw, h: sh, on }
    }

    /// The holes: what is no ink and has no way out. Each with where its middle is and how high it is, in
    /// parts of the shape's height; the largest first.
    fn holes(&self) -> Vec<(f32, f32)> {
        let mut seen = self.on.clone();
        let fill = |from: usize, seen: &mut Vec<bool>| {
            let (mut todo, mut rows, mut n) = (vec![from], (self.h, 0), 0);
            seen[from] = true;
            while let Some(at) = todo.pop() {
                let (x, y) = (at % self.w, at / self.w);
                (rows, n) = ((rows.0.min(y), rows.1.max(y)), n + 1);
                let next = [(x > 0).then(|| at - 1), (x + 1 < self.w).then(|| at + 1), (y > 0).then(|| at - self.w), (y + 1 < self.h).then(|| at + self.w)];
                for at in next.into_iter().flatten() {
                    if !seen[at] {
                        seen[at] = true;
                        todo.push(at);
                    }
                }
            }
            (rows, n)
        };
        // the rim leads out
        fill(0, &mut seen);
        let h = (self.h - 2) as f32;
        let mut holes = Vec::new();
        for from in 0..seen.len() {
            if !seen[from] {
                let ((top, bottom), n) = fill(from, &mut seen);
                // a point or two are a flaw of the picture
                if n as f32 >= HOLE * (self.w - 2) as f32 * h {
                    holes.push(((top + bottom) as f32 / 2.0 / h, (bottom + 1 - top) as f32 / h, n));
                }
            }
        }
        holes.sort_by_key(|h| std::cmp::Reverse(h.2));
        holes.into_iter().map(|h| (h.0, h.1)).collect()
    }

    /// In the row at this part of the height: how far it is from the left to the first ink and from the last
    /// ink to the right, and how wide the ink spans, in parts of the width. Open all the way without ink.
    fn row(&self, at: f32) -> (f32, f32, f32) {
        let y = 1 + ((at * (self.h - 2) as f32) as usize).min(self.h - 3);
        let ink = |x: &usize| self.on[y * self.w + x];
        let w = (self.w - 2) as f32;
        match ((1..self.w - 1).find(ink), (1..self.w - 1).rfind(ink)) {
            (Some(first), Some(last)) => ((first - 1) as f32 / w, (self.w - 2 - last) as f32 / w, (last + 1 - first) as f32 / w),
            _ => (1.0, 1.0, 0.0),
        }
    }

}

/// A hole is at least this part of its shape.
const HOLE: f32 = 0.015;
/// The sign the game puts before a signature, as far as every ship has it: a pin, which is a ring above, on
/// a base as wide as all of it. Not its picture: it has the colour of the HUD and may change like the type.
fn is_sign(s: &Shape) -> bool {
    let ring = s.holes().iter().any(|(at, _)| *at < 0.55);
    let (head, foot) = (s.row(0.25).2, (0..4).map(|k| s.row(0.8 + 0.05 * k as f32).2).fold(0.0, f32::max));
    ring && foot >= 0.75 && head <= 0.85
}

/// A digit as the reader keeps it: `GRID` cells, each as bright as that part of it (the brightest 255), and its
/// width by its height.
pub const GRID: (usize, usize) = (8, 10);
type Cells = [u8; GRID.0 * GRID.1];

pub struct Glyph {
    cells: Cells,
    wide: f32,
}

/// The digits of the game's typefaces, as `fonts.rs` made them out of the player's own game: the typeface (a
/// number), a digit, its width by its height, its cells. None until the player let StarMFD read the game's data;
/// then Windows reads alone.
static PATTERNS: RwLock<Vec<Pattern>> = RwLock::new(Vec::new());
type Pattern = (u8, u8, f32, Cells);

/// Takes the patterns as they are kept beside the catalogue.
pub fn set_patterns(kept: &[u8]) {
    *PATTERNS.write().unwrap() = patterns(kept);
}

fn patterns(kept: &[u8]) -> Vec<Pattern> {
    let one = |p: &[u8]| Some((p[0], p[1], f32::from_le_bytes(p[2..6].try_into().ok()?), p[6..].try_into().ok()?));
    kept.chunks_exact(crate::fonts::ONE).filter_map(one).filter(|p: &Pattern| p.1 < 10).collect()
}

// Digits as the game showed them on the user's PC, the mean of those alike: four types so far. They fit a digit
// on the screen better than one drawn from the game's library (`PATTERNS`), so they are asked first. The one
// thing of the game's look in the exe, by the user's decision on 2027-01-01 (taken out that day for the drawn
// ones, and back in beside them when those read a third less). `real_patterns` makes the file.
include!("digits.rs");

/// A digit fits one of those at `SEEN_SURE` or better, and no other digit's within `AHEAD` of it; widths differ
/// by no more than `SEEN_WIDTHS` of the pattern's.
const SEEN_SURE: f32 = 0.8;
const SEEN_WIDTHS: f32 = 0.3;
/// Where two digits fit nearly alike, the cells they differ in must speak so clearly for the one (1 is all).
const TELL: f32 = 0.35;

/// The digits of a number are of one typeface: the one they fit best together, at `STRANGE` at least in the
/// mean, or it is a type we have no patterns of. In it a digit fits its pattern at `SURE` or better, and no other
/// digit's within `AHEAD` of it; widths differ by no more than `WIDTHS` of the pattern's.
const STRANGE: f32 = 0.6;
const SURE: f32 = 0.6;
const AHEAD: f32 = 0.08;
const WIDTHS: f32 = 0.35;

impl Glyph {
    fn of(over: &[u8], w: usize, s: &Spot) -> Self {
        let peak = (s.y0..s.y1).flat_map(|y| (s.x0..s.x1).map(move |x| y * w + x)).map(|k| over[k]).max().unwrap_or(1).max(1) as f32;
        let (cw, ch) = (s.w() / GRID.0 as f32, s.h() / GRID.1 as f32);
        let mut cells = [0; GRID.0 * GRID.1];
        for (k, cell) in cells.iter_mut().enumerate() {
            let (left, top) = ((k % GRID.0) as f32 * cw, (k / GRID.0) as f32 * ch);
            let (mut sum, mut area) = (0.0, 0.0);
            for y in top as usize..((top + ch).ceil() as usize).min(s.y1 - s.y0) {
                for x in left as usize..((left + cw).ceil() as usize).min(s.x1 - s.x0) {
                    // the part of this point that lies in the cell
                    let part = |at: usize, from: f32, len: f32| (((at + 1) as f32).min(from + len) - (at as f32).max(from)).max(0.0);
                    let a = part(x, left, cw) * part(y, top, ch);
                    area += a;
                    sum += a * over[(s.y0 + y) * w + s.x0 + x] as f32;
                }
            }
            *cell = if area > 0.0 { (sum / area / peak * 255.0) as u8 } else { 0 };
        }
        Self { cells, wide: s.w() / s.h() }
    }

    /// How much two go up and down together: 1 for the same shape.
    fn alike(&self, cells: &Cells) -> f32 {
        let mean = |c: &Cells| c.iter().map(|v| *v as f32).sum::<f32>() / c.len() as f32;
        let (ma, mb) = (mean(&self.cells), mean(cells));
        let (both, a, b) = self.cells.iter().zip(cells).fold((0.0, 0.0, 0.0), |(both, a, b), (x, y)| {
            let (x, y) = (*x as f32 - ma, *y as f32 - mb);
            (both + x * y, a + x * x, b + y * y)
        });
        if a > 0.0 && b > 0.0 { both / (a * b).sqrt() } else { 0.0 }
    }

}

/// Where a number stands in the picture: the sign, then digits with a comma before every three, and nothing
/// behind them.
pub struct Found {
    /// So many digits it has.
    pub digits: usize,
    /// They alone, black on white and large, for the text recognition.
    pub picture: Picture,
    /// Each of them, to compare with the patterns.
    pub glyphs: Vec<Glyph>,
}

/// The number nearest to the middle of the picture, if there is one.
// shortcut: 3 to 7 ms on a screen of 1440 rows, and it grows with its points, so some twice that in 4K; look at
// half the size there if it shows in the game (not tried: no picture of that size yet)
pub fn find(p: &Picture) -> Option<Found> {
    let (w, h) = (p.w, p.h);
    if w < 40 || h < 40 || p.bgra.len() < w * h * 4 {
        return None;
    }
    let screen = h as f32 / HIGH;
    let (over, ink) = ink(p, screen);
    let (low, high) = (screen * DIGIT_H.0, screen * DIGIT_H.1);
    let mut all = Vec::new();
    for s in spots(&ink, w, h)?.into_iter().filter(|s| s.h() <= high * 2.5 && s.w() <= high * 3.5) {
        match s.h() >= low && s.h() <= high {
            true => apart(&over, &ink, w, s, &mut all),
            false => all.push(s),
        }
    }
    all.sort_by_key(|s| s.x0);
    let digit_like = |s: &&Spot| s.h() >= low && s.h() <= high && s.w() <= DIGIT_W * s.h() + 1.0;

    // lines: spots like digits side by side; a line may rise or fall a little, the HUD tilts with the head
    let mut lines: Vec<Vec<Spot>> = Vec::new();
    for s in all.iter().filter(digit_like) {
        let fits = |l: &&mut Vec<Spot>| {
            let last = l[l.len() - 1];
            let h = last.h().min(s.h());
            (s.mid() - last.mid()).abs() < 0.35 * h && s.h().max(last.h()) < 1.5 * h && s.x0 + 1 >= last.x1 && (s.x0 as f32 - last.x1 as f32) < 1.2 * h
        };
        match lines.iter_mut().find(fits) {
            Some(l) => l.push(*s),
            None => lines.push(vec![*s]),
        }
    }

    let mut found: Vec<(f32, &[Spot], f32)> = Vec::new();
    for line in &lines {
        // the upper part of the sign may look like a digit, and so may what stands before it
        for from in 0..line.len() {
            let digits = &line[from..];
            let (first, end) = (digits[0], digits[digits.len() - 1]);
            let mut heights: Vec<f32> = digits.iter().map(Spot::h).collect();
            heights.sort_by(f32::total_cmp);
            let d = heights[heights.len() / 2];
            let even = 0.2 * d + 1.0;
            // what stands close before them is a digit more, and the number another; the pin of the sign stands
            // a digit's width away
            let more = from > 0 && (first.x0 as f32 - line[from - 1].x1 as f32) < 0.8 * d;
            if more || digits.len() < LEAST_DIGITS || digits.len() > crate::signature::DIGITS || digits.iter().any(|s| (s.h() - d).abs() > even) {
                continue;
            }
            // all the ink left of the digits that reaches above and below them
            let left = (first.x0 as f32 - 2.8 * d, first.x0 as f32 - 0.3 * d);
            let rows = (first.y0 as f32 - 0.9 * d, first.y1 as f32 + 0.7 * d);
            let mut sign: Option<Spot> = None;
            for s in all.iter().filter(|s| s.x0 as f32 >= left.0 && s.x1 as f32 <= left.1 && s.y0 as f32 >= rows.0 && s.y1 as f32 <= rows.1) {
                match &mut sign {
                    Some(all) => all.join(s),
                    None => sign = Some(*s),
                }
            }
            let Some(sign) = sign.filter(|s| s.h() >= 1.3 * d && s.w() >= d && (s.y0 as f32) < first.y0 as f32 - 0.15 * d && s.y1 > first.y1) else { continue };
            // commas, and whatever else stands low between two digits: "60.0" is no signature
            let between = |s: &Spot| (1..digits.len()).find(|k| s.x0 + 1 >= digits[k - 1].x1 && s.x1 <= digits[*k].x0 + 1 && s.mid() > digits[*k].mid() && (s.y0 as f32) < digits[*k].y1 as f32 + 0.5 * d);
            let mut marks = all.iter().filter(|s| s.h() < low).filter_map(between);
            // a unit or anything else behind it: another number
            let behind = |s: &Spot| s.x0 >= end.x1 && ((s.x0 - end.x1) as f32) < 1.2 * d && s.h() > 0.5 * d && (s.y0 as f32) < end.y1 as f32 && s.y1 as f32 > end.y0 as f32;
            if marks.any(|k| (digits.len() - k) % 3 != 0) || all.iter().any(behind) || !is_sign(&Shape::of(&over, w, &sign, LARGE / d)) {
                continue;
            }
            found.push((((sign.x0 + end.x1) as f32 / 2.0 - w as f32 / 2.0).abs(), digits, d));
            break;
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (_, digits, d) = *found.first()?;
    Some(Found { digits: digits.len(), picture: enlarged(&over, w, h, digits, d), glyphs: digits.iter().map(|s| Glyph::of(&over, w, s)).collect() })
}

/// The number in what the text recognition read, if it is one of so many digits that the catalogue knows as a
/// signature of something to mine or salvage. A comma, a point, and what it makes of a speck beside the number are no part of it. It takes the
/// game's type for letters now and then: those that look like a digit count as it, any other is doubt. A
/// number the catalogue does not list is misread, "17,080" as 17030, or a ship's ("11,642"), which the player
/// does not want here (2026-12-31).
fn number(text: &str, digits: usize, known: &[u32]) -> Option<u32> {
    let alike = |c: char| match c {
        'O' | 'o' | 'D' | 'Q' => Some('0'),
        'I' | 'l' | 'i' | '|' => Some('1'),
        'Z' | 'z' => Some('2'),
        'S' | 's' => Some('5'),
        c if c.is_ascii_digit() => Some(c),
        c if c.is_alphabetic() => Some('?'),
        _ => None,
    };
    let all: String = text.chars().filter_map(alike).collect();
    let n = all.parse().ok().filter(|_| all.len() == digits && !all.starts_with('0'))?;
    known.contains(&n).then_some(n)
}

/// What the number found is, one of the `known` signatures. None when in doubt, so the player types it as before.
fn tell(found: &Found, known: &[u32]) -> Option<u32> {
    // by the patterns of the types we know. Only where a digit is like none of them may Windows know the type;
    // between two patterns it would guess worse than we do
    match by_shape(found, &PATTERNS.read().unwrap()) {
        Ok(n) => known.contains(&n).then_some(n),
        Err(true) => number(&ocr::text(&found.picture)?, found.digits, known),
        Err(false) => None,
    }
}

/// The number by the digits seen in the game, if every one of its digits is clear by them.
fn as_seen(found: &Found) -> Option<u32> {
    let digit = |g: &Glyph| {
        // the pattern of each digit that fits best
        let mut best: [(f32, Option<&Cells>); 10] = [(0.0, None); 10];
        for (digit, _, cells) in SEEN.iter().filter(|p| (p.1 - g.wide).abs() <= SEEN_WIDTHS * p.1) {
            let fit = g.alike(cells);
            if fit > best[*digit as usize].0 {
                best[*digit as usize] = (fit, Some(cells));
            }
        }
        let top = (0..10).max_by(|a, b| best[*a].0.total_cmp(&best[*b].0))?;
        let next = (0..10).filter(|d| *d != top).max_by(|a, b| best[*a].0.total_cmp(&best[*b].0))?;
        if best[top].0 < SEEN_SURE {
            return None;
        }
        // two that fit nearly as well, a 6 and an 8 of a square type: they differ in a few cells only, so those
        // decide, each by how much it tells them apart. 1 is the one pattern, -1 the other
        let apart = || {
            let (a, b) = (best[top].1?, best[next].1?);
            let (told, all) = (0..a.len()).fold((0.0, 0.0), |(told, all), k| {
                let d = a[k] as f32 - b[k] as f32;
                (told + (g.cells[k] as f32 - (a[k] as f32 + b[k] as f32) / 2.0) * d, all + d * d)
            });
            Some(2.0 * told / all.max(1.0))
        };
        (best[top].0 - best[next].0 >= AHEAD || apart()? >= TELL).then_some(top as u32)
    };
    let digits = found.glyphs.iter().map(digit).collect::<Option<Vec<u32>>>()?;
    (digits[0] != 0).then(|| digits.iter().fold(0, |n, d| n * 10 + d))
}

/// The number by the patterns alone, if every digit is clear; `Err(true)` for a type we have no patterns of.
fn by_shape(found: &Found, patterns: &[Pattern]) -> Result<u32, bool> {
    if let Some(n) = as_seen(found) {
        return Ok(n);
    }
    let (n, typefaces) = (found.glyphs.len(), patterns.iter().map(|p| p.0 as usize + 1).max().unwrap_or(0));
    // how well each digit on the screen fits each digit of each typeface
    let mut fit = vec![[0.0f32; 10]; typefaces * n];
    for (typeface, digit, wide, cells) in patterns.iter() {
        for (k, glyph) in found.glyphs.iter().enumerate().filter(|(_, g)| (g.wide - wide).abs() <= WIDTHS * wide) {
            fit[*typeface as usize * n + k][*digit as usize] = glyph.alike(cells);
        }
    }
    let of = |t: usize| fit[t * n..(t + 1) * n].iter().map(|digits| digits.iter().copied().fold(0.0, f32::max)).sum::<f32>() / n as f32;
    let Some(best) = (0..typefaces).max_by(|a, b| of(*a).total_cmp(&of(*b))).filter(|t| of(*t) >= STRANGE) else { return Err(true) };
    let mut number = 0;
    for digits in &fit[best * n..(best + 1) * n] {
        let top = (0..10).max_by(|a, b| digits[*a].total_cmp(&digits[*b])).unwrap_or(0);
        let next = (0..10).filter(|d| *d != top).map(|d| digits[d]).fold(0.0, f32::max);
        if digits[top] < SURE || digits[top] - next < AHEAD {
            return Err(false);
        }
        number = number * 10 + top as u32;
    }
    if number.to_string().len() == n { Ok(number) } else { Err(false) }
}

/// The digits of a line as a picture of their own: black on white, and so large that a digit is `OCR_H` points
/// high.
fn enlarged(over: &[u8], w: usize, h: usize, digits: &[Spot], d: f32) -> Picture {
    let pad = (0.6 * d).ceil() as usize;
    let x0 = digits[0].x0.saturating_sub(pad);
    let x1 = (digits[digits.len() - 1].x1 + pad).min(w);
    let y0 = digits.iter().map(|s| s.y0).min().unwrap_or(0).saturating_sub(pad);
    let y1 = (digits.iter().map(|s| s.y1).max().unwrap_or(0) + pad).min(h);
    let peak = digits.iter().flat_map(|s| (s.y0..s.y1).flat_map(move |y| (s.x0..s.x1).map(move |x| y * w + x))).map(|k| over[k]).max().unwrap_or(1).max(1) as f32;
    let k = OCR_H / d;
    let (ow, oh) = (((x1 - x0) as f32 * k) as usize, ((y1 - y0) as f32 * k) as usize);
    let at = |x: usize, y: usize| over[y.clamp(y0, y1 - 1) * w + x.clamp(x0, x1 - 1)] as f32;
    let mut bgra = Vec::with_capacity(ow * oh * 4);
    for oy in 0..oh {
        for ox in 0..ow {
            // between the four points around it
            let (fx, fy) = ((ox as f32 + 0.5) / k - 0.5 + x0 as f32, (oy as f32 + 0.5) / k - 0.5 + y0 as f32);
            let (ix, iy) = (fx.floor().max(0.0) as usize, fy.floor().max(0.0) as usize);
            let (tx, ty) = ((fx - ix as f32).clamp(0.0, 1.0), (fy - iy as f32).clamp(0.0, 1.0));
            let v = (at(ix, iy) * (1.0 - tx) + at(ix + 1, iy) * tx) * (1.0 - ty) + (at(ix, iy + 1) * (1.0 - tx) + at(ix + 1, iy + 1) * tx) * ty;
            let v = 255 - (v / peak * 255.0).min(255.0) as u8;
            bgra.extend([v, v, v, 255]);
        }
    }
    Picture { w: ow, h: oh, bgra }
}

/// Windows' own text recognition, which Windows 10 and 11 have for most languages a player may have installed.
#[cfg(windows)]
mod ocr {
    use std::sync::atomic::Ordering;

    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    /// What stands in the picture, as text. Some 5 ms for a number.
    pub fn text(p: &super::Picture) -> Option<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok();
        super::NO_OCR.store(engine.is_none(), Ordering::Relaxed);
        let writer = DataWriter::new().ok()?;
        writer.WriteBytes(&p.bgra).ok()?;
        let map = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer().ok()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32).ok()?;
        Some(engine?.RecognizeAsync(&map).ok()?.join().ok()?.Text().ok()?.to_string())
    }
}

#[cfg(not(windows))]
mod ocr {
    pub fn text(_: &super::Picture) -> Option<String> {
        None
    }
}

/// What most of the last looks agree on.
#[derive(Default)]
struct Steady {
    last: std::collections::VecDeque<Option<u32>>,
    told: Option<u32>,
}

impl Steady {
    fn take(&mut self, seen: Option<u32>) -> Option<u32> {
        self.last.push_back(seen);
        if self.last.len() > LOOKS {
            self.last.pop_front();
        }
        let count = |n: Option<u32>| self.last.iter().filter(|l| **l == n).count();
        let mut numbers: Vec<(usize, u32)> = self.last.iter().flatten().map(|n| (count(Some(*n)), *n)).collect();
        numbers.sort_by(|a, b| b.cmp(a));
        numbers.dedup();
        match numbers[..] {
            [(most, n), ..] if most >= AGREE && numbers.get(1).is_none_or(|next| next.0 < most) => self.told = Some(n),
            _ if count(None) >= GONE => self.told = None,
            _ => {}
        }
        self.told
    }
}

/// The picture as a file any program opens.
fn bmp(p: &Picture) -> Vec<u8> {
    let mut out = Vec::with_capacity(54 + p.bgra.len());
    out.extend(b"BM");
    out.extend((54 + p.bgra.len() as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend((p.w as i32).to_le_bytes());
    out.extend((p.h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0; 24]);
    // the bottom row first
    p.bgra.chunks_exact(p.w * 4).rev().for_each(|row| out.extend(row));
    out
}

/// Debug builds: `SCAN_OUT=folder` keeps what the reader saw, one picture a second and `MOST` at most, named by
/// what it read: `none-0007-3ms.bmp`; and every `WHOLE` of them the whole window at half its size beside it
/// (`whole-0007.bmp`), which tells where a ship shows its number. For tuning; pictures of the game never go
/// into the repo.
struct Keep {
    dir: std::path::PathBuf,
    n: usize,
    at: Instant,
}

impl Keep {
    const MOST: usize = 600;
    const WHOLE: usize = 10;

    fn new() -> Option<Self> {
        let dir = std::env::var_os("SCAN_OUT").filter(|_| cfg!(debug_assertions))?;
        Some(Self { dir: dir.into(), n: 0, at: Instant::now() })
    }

    fn save(&mut self, p: &Picture, read: Option<u32>, took: Duration, eye: &Eye) {
        if self.n >= Self::MOST || (self.n > 0 && self.at.elapsed() < Duration::from_secs(1)) {
            return;
        }
        if let Some(whole) = eye.whole(true).filter(|_| self.n % Self::WHOLE == 0) {
            let _ = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join(format!("whole-{:04}.bmp", self.n)), bmp(&whole)));
        }
        let read = read.map_or("none".into(), |n| n.to_string());
        let file = self.dir.join(format!("{read}-{:04}-{}ms.bmp", self.n, took.as_millis()));
        if std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(file, bmp(p))).is_ok() {
            (self.n, self.at) = (self.n + 1, Instant::now());
        }
    }

    /// A sample the player asked for: the whole window, the part looked at and what the reader makes of it,
    /// with what the window knew of the game (`about`), as `sample-0003-….bmp` and `sample-0003.txt`.
    fn sample(&self, eye: &mut Eye, about: &str, known: &[u32], told: Option<u32>) {
        let start = Instant::now();
        let part = eye.look(MODE.load(Ordering::Relaxed).max(LIGHT));
        let took = start.elapsed();
        let found = part.as_ref().and_then(find);
        let text = found.as_ref().and_then(|f| ocr::text(&f.picture));
        // as the reader itself does it: by the patterns first
        let read = found.as_ref().and_then(|f| tell(f, known));
        let place = eye.place();
        let notes = format!(
            "window (left, top, width, height): {place:?}\npart looked at, in the window: {:?}\nway: {}, {took:?}\ndigits found: {:?}\nrecognised: {text:?}\na known signature: {read:?}\ntold to the page: {told:?}\n\n{about}\n",
            place.and_then(|p| region(p[2], p[3])),
            MODE.load(Ordering::Relaxed),
            found.as_ref().map(|f| f.digits),
        );
        let file = |end: &str| self.dir.join(format!("sample-{:04}{end}", SAMPLES.load(Ordering::Relaxed)));
        let _ = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(file(".txt"), notes));
        for (end, picture) in [("-whole.bmp", eye.whole(false)), ("-part.bmp", part), ("-number.bmp", found.map(|f| f.picture))] {
            if let Some(p) = picture {
                let _ = std::fs::write(file(end), bmp(&p));
            }
        }
        SAMPLES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Every number a scanner can show of what this catalogue knows: so many of a kind as lie together.
pub fn known(c: &crate::blueprints::Catalogue) -> Vec<u32> {
    crate::signature::signals(c).iter().flat_map(|s| (1..=s.groups.most).map(|n| n * s.one)).collect()
}

/// Follows the scanner's number while `scanning` is set: `None` while none is in sight. Ends by itself once
/// nobody listens any more.
pub fn follow(scanning: Arc<AtomicBool>) -> watch::Receiver<Option<u32>> {
    let (tx, rx) = watch::channel(None);
    std::thread::spawn(move || {
        let (mut eye, mut steady, mut keep) = (Eye::default(), Steady::default(), Keep::new());
        // what a scanner can show, by the catalogue in use when the ship began to scan
        let mut known: Option<Vec<u32>> = None;
        while !tx.is_closed() {
            std::thread::sleep(LOOK_EVERY);
            let mode = MODE.load(Ordering::Relaxed);
            // also outside scan mode and with the reader off: the player wants to show something
            let asked = SAMPLE.lock().unwrap().take();
            if let (Some(keep), Some(about)) = (&keep, asked) {
                keep.sample(&mut eye, &about, known.get_or_insert_with(|| self::known(crate::blueprints::catalogue())), steady.told);
            }
            let now = if mode != OFF && scanning.load(Ordering::Relaxed) {
                let start = Instant::now();
                let picture = eye.look(mode);
                let took = start.elapsed();
                let known = known.get_or_insert_with(|| self::known(crate::blueprints::catalogue()));
                let found = picture.as_ref().and_then(find);
                SEES.store(found.is_some(), Ordering::Relaxed);
                let seen = found.as_ref().and_then(|f| tell(f, known));
                if let (Some(keep), Some(p)) = (&mut keep, &picture) {
                    keep.save(p, seen, took, &eye);
                }
                steady.take(seen)
            } else {
                // the game's window is kept: a sample may be asked for outside scan mode, with StarMFD in front
                eye.rest();
                SEES.store(false, Ordering::Relaxed);
                (steady, known) = Default::default();
                None
            };
            tx.send_if_modified(|told| std::mem::replace(told, now) != now);
        }
    });
    rx
}

#[cfg(not(windows))]
#[derive(Default)]
struct Eye;

#[cfg(not(windows))]
impl Eye {
    fn look(&mut self, _: u8) -> Option<Picture> {
        None
    }

    fn whole(&self, _: bool) -> Option<Picture> {
        None
    }

    fn rest(&mut self) {}

    fn place(&mut self) -> Option<[i32; 4]> {
        None
    }
}

/// Finds the game's window and takes the picture of its part of the screen.
#[cfg(windows)]
#[derive(Default)]
struct Eye {
    /// The game's window, once it was seen in front; 0 for none.
    window: isize,
    asked: Option<Instant>,
    /// Looks in a row that were all black.
    black: u8,
    /// Where the inside of its window was at the last look.
    at: Option<[i32; 4]>,
    /// The monitor the game is on, while its whole picture is taken.
    monitor: Option<full::Monitor>,
    /// When that came to nothing.
    failed: Option<Instant>,
}

#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    /// `BITMAPINFO` for a picture without a palette.
    #[repr(C)]
    pub struct Info {
        pub size: u32,
        pub w: i32,
        pub h: i32,
        pub planes: u16,
        pub bits: u16,
        pub rest: [u32; 6],
        pub colours: [u32; 1],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindow(window: isize, which: u32) -> isize;
        pub fn IsWindowVisible(window: isize) -> i32;
        pub fn GetWindowThreadProcessId(window: isize, id: *mut u32) -> u32;
        pub fn GetClientRect(window: isize, rect: *mut [i32; 4]) -> i32;
        pub fn ClientToScreen(window: isize, point: *mut Point) -> i32;
        pub fn WindowFromPoint(point: Point) -> isize;
        pub fn GetAncestor(window: isize, which: u32) -> isize;
        pub fn GetDC(window: isize) -> isize;
        pub fn ReleaseDC(window: isize, dc: isize) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        pub fn CreateCompatibleDC(dc: isize) -> isize;
        pub fn CreateDIBSection(dc: isize, info: *const Info, usage: u32, bits: *mut *mut u8, section: isize, offset: u32) -> isize;
        pub fn SelectObject(dc: isize, object: isize) -> isize;
        pub fn BitBlt(to: isize, x: i32, y: i32, w: i32, h: i32, from: isize, from_x: i32, from_y: i32, how: u32) -> i32;
        pub fn DeleteObject(object: isize) -> i32;
        pub fn DeleteDC(dc: isize) -> i32;
    }
}

/// A part of the screen as Windows composes it.
#[cfg(windows)]
fn light([x, y, w, h]: [i32; 4]) -> Option<Picture> {
    use win::*;
    const COPY: u32 = 0x00CC_0020;
    if w <= 0 || h <= 0 {
        return None;
    }
    let info = Info { size: 40, w, h: -h, planes: 1, bits: 32, rest: [0; 6], colours: [0] };
    let mut out = None;
    // SAFETY: Windows hands out the memory of the picture, `w * h` points of four bytes, which lives until the
    // picture is deleted; it is copied before that. Everything made here is given back here
    unsafe {
        let screen = GetDC(0);
        let dc = CreateCompatibleDC(screen);
        let mut bits = std::ptr::null_mut();
        let map = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
        if map != 0 && !bits.is_null() {
            let old = SelectObject(dc, map);
            if BitBlt(dc, 0, 0, w, h, screen, x, y, COPY) != 0 {
                out = Some(Picture { w: w as usize, h: h as usize, bgra: std::slice::from_raw_parts(bits, (w * h * 4) as usize).to_vec() });
            }
            SelectObject(dc, old);
            DeleteObject(map);
        }
        DeleteDC(dc);
        ReleaseDC(0, screen);
    }
    out
}

/// The whole picture of a monitor from the graphics card (DXGI Desktop Duplication), which also has a game in
/// full screen. Windows composes the screen for it while it is open, which may cost the game a few frames, so it
/// is open only while the ship scans.
#[cfg(windows)]
mod full {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
        D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO};

    use super::Picture;

    pub struct Monitor {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        copies: IDXGIOutputDuplication,
        /// Where the monitor is on the desktop: left, top, right, bottom.
        place: [i32; 4],
        /// The part taken last, where the processor can read it, and its size.
        part: Option<(ID3D11Texture2D, i32, i32)>,
        /// That part has a picture: the first answer after opening has none yet.
        filled: bool,
        /// The monitor's picture is gone (another mode of the screen), or the part is not on this monitor.
        pub lost: bool,
    }

    impl Monitor {
        /// The monitor that shows this point of the desktop.
        pub fn at(x: i32, y: i32) -> Option<Self> {
            // SAFETY: Windows' own objects, each released when it is dropped
            unsafe {
                let cards: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
                for card in (0..).map_while(|k| cards.EnumAdapters1(k).ok()) {
                    for output in (0..).map_while(|k| card.EnumOutputs(k).ok()) {
                        let r = output.GetDesc().ok()?.DesktopCoordinates;
                        if !(r.left..r.right).contains(&x) || !(r.top..r.bottom).contains(&y) {
                            continue;
                        }
                        let (mut device, mut context) = (None, None);
                        D3D11CreateDevice(&card, D3D_DRIVER_TYPE_UNKNOWN, Default::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).ok()?;
                        let device: ID3D11Device = device?;
                        let copies = output.cast::<IDXGIOutput1>().ok()?.DuplicateOutput(&device).ok()?;
                        return Some(Self { device, context: context?, copies, place: [r.left, r.top, r.right, r.bottom], part: None, filled: false, lost: false });
                    }
                }
                None
            }
        }

        /// A part of the desktop: left, top, width, height. None while there is no picture yet, and with `lost`
        /// set when there will be none.
        // shortcut: a monitor turned on its side gives its picture unturned; nobody plays so
        pub fn take(&mut self, [x, y, w, h]: [i32; 4]) -> Option<Picture> {
            let [left, top, right, bottom] = self.place;
            self.lost = w <= 0 || h <= 0 || x < left || y < top || x + w > right || y + h > bottom;
            if self.lost {
                return None;
            }
            // SAFETY: as above; the mapped memory is `h` rows of at least `w` points of four bytes, and is copied
            // before it is given back
            unsafe {
                if self.part.as_ref().is_none_or(|p| (p.1, p.2) != (w, h)) {
                    let like = D3D11_TEXTURE2D_DESC {
                        Width: w as u32,
                        Height: h as u32,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_STAGING,
                        BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        MiscFlags: 0,
                    };
                    let mut part = None;
                    self.device.CreateTexture2D(&like, None, Some(&mut part)).ok()?;
                    (self.part, self.filled) = (Some((part?, w, h)), false);
                }
                let part = &self.part.as_ref()?.0;
                let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                match self.copies.AcquireNextFrame(0, &mut info, &mut frame) {
                    Ok(()) => {
                        // without a time it tells only of the mouse, and its picture is empty
                        if info.LastPresentTime != 0 {
                            let all: ID3D11Texture2D = frame?.cast().ok()?;
                            let from = D3D11_BOX { left: (x - left) as u32, top: (y - top) as u32, front: 0, right: (x - left + w) as u32, bottom: (y - top + h) as u32, back: 1 };
                            self.context.CopySubresourceRegion(part, 0, 0, 0, 0, &all, 0, Some(&from));
                            self.filled = true;
                        }
                        self.copies.ReleaseFrame().ok()?;
                    }
                    // nothing changed on the screen since the last look: the part from then is still right
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                    Err(_) => {
                        self.lost = true;
                        return None;
                    }
                }
                if !self.filled {
                    return None;
                }
                let mut rows = D3D11_MAPPED_SUBRESOURCE::default();
                self.context.Map(part, 0, D3D11_MAP_READ, 0, Some(&mut rows)).ok()?;
                let mut bgra = Vec::with_capacity((w * h * 4) as usize);
                for row in 0..h as usize {
                    bgra.extend_from_slice(std::slice::from_raw_parts((rows.pData as *const u8).add(row * rows.RowPitch as usize), w as usize * 4));
                }
                self.context.Unmap(part, 0);
                Some(Picture { w: w as usize, h: h as usize, bgra })
            }
        }
    }
}

#[cfg(windows)]
impl Eye {
    /// Gives back what only a look needs.
    fn rest(&mut self) {
        (self.monitor, self.black, self.failed) = (None, 0, None);
    }

    /// The whole inside of the game's window as it was found last; `half`: every other point of it.
    fn whole(&self, half: bool) -> Option<Picture> {
        let all = light(self.at?)?;
        if !half {
            return Some(all);
        }
        let (w, h) = (all.w / 2, all.h / 2);
        let bgra = (0..w * h * 4).map(|k| all.bgra[(k / 4 / w * 2 * all.w + k / 4 % w * 2) * 4 + k % 4]).collect();
        Some(Picture { w, h, bgra })
    }

    /// Where the inside of the game's window is on the screen: left, top, width, height.
    fn place(&mut self) -> Option<[i32; 4]> {
        use win::*;
        /// Windows' list of programs is not asked more often.
        const ASK_EVERY: Duration = Duration::from_secs(3);
        const NEXT: u32 = 2;
        // SAFETY: plain questions about windows; one that is gone answers with an error
        unsafe {
            if self.window == 0 {
                if self.asked.is_some_and(|at| at.elapsed() < ASK_EVERY) {
                    return None;
                }
                self.asked = Some(Instant::now());
                // the one in front, or the first of the game's below it: StarMFD itself may be in front
                let game = crate::gamedata::game()?;
                let mut window = GetForegroundWindow();
                let of_game = |window: isize| {
                    let mut id = 0;
                    GetWindowThreadProcessId(window, &mut id);
                    id == game && IsWindowVisible(window) != 0
                };
                while window != 0 && !of_game(window) {
                    window = GetWindow(window, NEXT);
                }
                if window == 0 {
                    return None;
                }
                self.window = window;
            }
            let (mut rect, mut at) = ([0; 4], Point { x: 0, y: 0 });
            if GetClientRect(self.window, &mut rect) == 0 || ClientToScreen(self.window, &mut at) == 0 {
                self.window = 0;
                return None;
            }
            Some([at.x, at.y, rect[2], rect[3]])
        }
    }

    fn look(&mut self, mode: u8) -> Option<Picture> {
        use win::*;
        const ROOT: u32 = 2;
        const BLACK_AFTER: u8 = 6;
        /// Opening the monitor costs more than a look, so one that fails is not asked at each.
        const AGAIN: Duration = Duration::from_secs(3);
        self.at = self.place();
        let [left, top, w, h] = self.at?;
        let [x, y, rw, rh] = region(w, h)?;
        let part = [left + x, top + y, rw, rh];
        // SAFETY: a plain question; another window may lie over the place, StarMFD's own too
        if unsafe { GetAncestor(WindowFromPoint(Point { x: part[0] + rw / 2, y: part[1] + rh / 2 }), ROOT) } != self.window {
            return None;
        }
        if mode == FULL {
            BLACK.store(false, Ordering::Relaxed);
            if self.failed.is_some_and(|at| at.elapsed() < AGAIN) {
                return None;
            }
            if self.monitor.is_none() {
                self.monitor = full::Monitor::at(part[0] + rw / 2, part[1] + rh / 2);
            }
            let p = self.monitor.as_mut().and_then(|m| m.take(part));
            self.monitor.take_if(|m| m.lost);
            self.failed = self.monitor.is_none().then(Instant::now);
            NO_MONITOR.store(self.failed.is_some(), Ordering::Relaxed);
            return p;
        }
        self.monitor = None;
        let p = light(part)?;
        let dark = |p: &Picture| p.bgra.chunks_exact(4).all(|c| c[..3] == [0; 3]);
        // space is black too, but not the line through the middle of the HUD
        // shortcut: taken for "no picture" after some looks; a HUD switched off in the dark reads the same
        if dark(&p) && light([left, top + h * 11 / 20, w, 1]).is_none_or(|line| dark(&line)) {
            self.black = self.black.saturating_add(1);
        } else {
            self.black = 0;
        }
        BLACK.store(self.black >= BLACK_AFTER, Ordering::Relaxed);
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: [u8; 3] = [250, 240, 235];

    /// Digits as a grid of points, to draw them; a "1" is a bar.
    #[rustfmt::skip]
    const SHAPES: [[u8; 7]; 10] = [
        [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        [0; 7],
        [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        [0b11111, 0b00010, 0b00100, 0b00110, 0b00001, 0b10001, 0b01110],
        [0b00100, 0b01100, 0b11000, 0b10010, 0b11111, 0b00010, 0b00010],
        [0b01111, 0b11000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110],
        [0b00110, 0b01100, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b01000],
        [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        [0b01110, 0b10001, 0b10001, 0b10010, 0b01110, 0b00100, 0b01000],
    ];

    /// A picture as high as the part of a screen of `screen` rows, with numbers of noise as its ground.
    struct Sheet(Picture, [u8; 3]);

    impl Sheet {
        fn new(screen: i32, ground: std::ops::Range<u32>) -> Self {
            let [_, _, w, h] = region(screen * 16 / 9, screen).unwrap();
            let mut seed = 7u32;
            let mut bgra = Vec::new();
            for _ in 0..w * h {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let v = (ground.start + (seed >> 16) % (ground.end - ground.start)) as u8;
                bgra.extend([v, v / 2, v / 3, 0]);
            }
            Self(Picture { w: w as usize, h: h as usize, bgra }, WHITE)
        }

        fn dot(&mut self, x: usize, y: usize) {
            let at = (y * self.0.w + x) * 4;
            self.0.bgra[at..at + 3].copy_from_slice(&self.1);
        }

        /// A shape of the grid, `w` by `h` points.
        fn shape(&mut self, rows: &[u8; 7], x: usize, y: usize, w: usize, h: usize) {
            for py in 0..h {
                for px in 0..w {
                    if rows[py * 7 / h] >> (4 - px * 5 / w) & 1 == 1 {
                        self.dot(x + px, y + py);
                    }
                }
            }
        }

        /// The sign and "12,300" with digits `d` points high; returns where it ends.
        fn number(&mut self, text: &str, sign: bool, x: usize, y: usize, d: usize) -> usize {
            let (w, gap) = ((d * 5).div_ceil(7), (d / 4).max(2));
            let mut x = x;
            if sign {
                // a pin on a base, higher than the digits and in the colour of a HUD
                let pin = [0b01110, 0b11011, 0b11011, 0b11011, 0b01110, 0b00100, 0b00100];
                let (up, wide) = (d * 2 / 5, d * 7 / 5);
                self.1 = [225, 105, 123];
                self.shape(&pin, x + d * 3 / 10, y - up, d * 4 / 5, d + d / 10);
                self.shape(&[0b11111; 7], x, y + d - d / 8, wide, (d * 2 / 5).max(2));
                self.1 = WHITE;
                x += wide + d * 4 / 5;
            }
            for c in text.chars() {
                match c {
                    ',' => {
                        (0..(d / 4).max(2)).for_each(|k| self.dot(x, y + d - 1 + k));
                        x += 1 + gap;
                    }
                    '1' => {
                        (0..d).for_each(|k| (0..(d / 5).max(1)).for_each(|t| self.dot(x + t, y + k)));
                        x += (d / 5).max(1) + gap;
                    }
                    c => {
                        self.shape(&SHAPES[c.to_digit(10).unwrap() as usize], x, y, w, d);
                        x += w + gap;
                    }
                }
            }
            x
        }
    }

    fn digits(p: &Picture) -> Option<usize> {
        find(p).map(|f| f.digits)
    }

    #[test]
    fn a_number_behind_its_sign_is_found() {
        // 1080p, 1440p and 4K
        for screen in [1080, 1440, 2160] {
            let d = (screen as f32 * 0.0085).round() as usize;
            for text in ["2,000", "12,300", "4,567", "890", "36,900", "101,010"] {
                // anywhere in the part
                for (fx, fy) in [(0.1, 0.1), (0.4, 0.45), (0.55, 0.8)] {
                    let mut s = Sheet::new(screen, 20..60);
                    let (x, y) = ((s.0.w as f32 * fx) as usize, (s.0.h as f32 * fy) as usize);
                    s.number(text, true, x, y, d);
                    let found = find(&s.0).unwrap_or_else(|| panic!("{text} at {screen}, {fx} {fy}"));
                    assert_eq!(found.digits, text.chars().filter(char::is_ascii_digit).count(), "{text} at {screen}, {fx} {fy}");
                    // large enough to read, and no larger than a number needs
                    let (w, h) = (found.picture.w as f32, found.picture.h as f32);
                    assert!((OCR_H..3.0 * OCR_H).contains(&h) && w < 9.0 * OCR_H && found.picture.bgra.len() == found.picture.w * found.picture.h * 4, "{w} x {h}");
                }
            }
        }
    }

    fn done(_: usize) {}

    #[test]
    fn in_doubt_nothing_is_found() {
        let (screen, d) = (1440, 12);
        let sheet = |draw: &dyn Fn(&mut Sheet, usize, usize)| {
            let mut s = Sheet::new(screen, 20..60);
            let (x, y) = (s.0.w / 3, s.0.h / 2);
            draw(&mut s, x, y);
            digits(&s.0)
        };
        assert_eq!(sheet(&|s, x, y| done(s.number("2,000", true, x, y, d))), Some(4));
        assert_eq!(sheet(&|_, _, _| {}), None, "an empty sky");
        assert_eq!(sheet(&|s, x, y| done(s.number("2,000", false, x, y, d))), None, "no sign: another number");
        assert_eq!(sheet(&|s, x, y| done(s.number("12,300", false, x, y, d))), None, "a 1 is no sign");
        // the mark of the speed limit before its number, as the game shows it: a block, no pin on a base
        let block = |s: &mut Sheet, x: usize, y: usize| {
            s.shape(&[0b11111; 7], x - 2 * d, y - d / 2, d + d / 2, 2 * d);
            s.number("1000", false, x, y, d);
        };
        assert_eq!(sheet(&block), None);
        // "60.00": a dot where no comma belongs
        assert_eq!(sheet(&|s, x, y| done(s.number("60,00", true, x, y, d))), None);
        assert_eq!(sheet(&|s, x, y| done(s.number("90", true, x, y, d))), None, "too short for a signature");
        // a unit behind it, low and wide like an "m"
        let unit = |s: &mut Sheet, x: usize, y: usize| {
            let end = s.number("2,000", true, x, y, d);
            s.shape(&[0b11111, 0b10101, 0b10101, 0b10101, 0b10101, 0b10101, 0b10101], end + 2, y + d / 3, d, d - d / 3);
        };
        assert_eq!(sheet(&unit), None);
        assert_eq!(sheet(&|s, x, y| done(s.number("1,234,567", true, x, y, d))), None, "more digits than any has");

        // a ground as bright as the type swallows it
        let mut s = Sheet::new(screen, 225..256);
        let (x, y) = (s.0.w / 3, s.0.h / 2);
        s.number("2,000", true, x, y, d);
        assert_eq!(digits(&s.0), None);
        // two numbers: the one nearer to the middle
        let mut s = Sheet::new(screen, 20..60);
        let (w, h) = (s.0.w, s.0.h);
        s.number("8,200", true, 4, h / 5, d);
        s.number("20,000", true, w / 2 - 40, h * 3 / 5, d);
        assert_eq!(digits(&s.0), Some(5));
        assert_eq!(digits(&Picture { w: 10, h: 10, bgra: vec![0; 400] }), None);
        assert_eq!(digits(&Picture { w: 100, h: 100, bgra: vec![0; 10] }), None, "less than it says");
    }

    #[test]
    fn only_a_known_signature_is_a_number() {
        let known = [2000, 8000, 11700, 17080];
        let of = |text: &str, digits| number(text, digits, &known);
        // as the recognition read pictures of the game: a point for the comma, a dot for a speck, letters for digits
        assert_eq!([of("11,700", 5), of("11.700", 5), of("11,700 •", 5), of("2 000", 4), of("z,ooo", 4)], [Some(11700), Some(11700), Some(11700), Some(2000), Some(2000)]);
        assert_eq!(of("B,OOO", 4), None, "it read both a 6 and an 8 so");
        assert_eq!([of("17,020", 5), of("11,642", 5)], [None; 2], "misread, or a ship: not on the list");
        assert_eq!(of("e,ooo", 4), None, "a letter that looks like no digit");
        assert_eq!(of("1,700", 5), None, "StarMFD counted another digit");
        assert_eq!([of("0,200", 4), of("", 0), of("", 3), of("99999999999", 11), number("2,000", 4, &[])], [None; 5]);
        // the sample has signatures, and each may lie together with its like
        let all = super::known(crate::blueprints::Catalogue::sample());
        assert!(all.len() > 10 && all.iter().all(|n| *n > 0));
    }

    fn of_glyphs(glyphs: Vec<Glyph>) -> Found {
        Found { digits: glyphs.len(), picture: Picture { w: 0, h: 0, bgra: Vec::new() }, glyphs }
    }

    #[test]
    fn digits_seen_in_the_game_are_told() {
        let glyph = |p: &(u8, f32, Cells)| Glyph { cells: p.2, wide: p.1 };
        let first = |d: u8| glyph(SEEN.iter().find(|p| p.0 == d).unwrap());
        // each pattern is the digit it stands for, behind a 1
        for p in SEEN {
            assert_eq!(as_seen(&of_glyphs(vec![first(1), glyph(p)])), Some(10 + p.0 as u32), "{} {}", p.0, p.1);
        }
        let number = || of_glyphs([1, 2, 3, 0, 0].map(first).into());
        assert_eq!([tell(&number(), &[12300]), tell(&number(), &[12000])], [Some(12300), None], "only what the catalogue knows");
        assert_eq!(as_seen(&of_glyphs(vec![first(0), first(5)])), None, "none begins with 0");
        assert_eq!(as_seen(&of_glyphs(vec![first(1), Glyph { cells: [9; GRID.0 * GRID.1], wide: 0.7 }])), None, "like no digit");
    }

    #[test]
    fn digits_of_the_games_typefaces_are_told() {
        // made up: cells of noise, unlike any digit and one another
        let mut seed = 7u32;
        let mut noise = || -> Cells {
            std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if seed >> 16 & 1 == 1 { 250 } else { 5 }
            })
        };
        let shapes: [Cells; 10] = std::array::from_fn(|_| noise());
        // as the file beside the catalogue keeps them, of two typefaces
        let keep = |typeface: u8, digit: usize, cells: &Cells| [&[typeface, digit as u8][..], &0.7f32.to_le_bytes(), cells].concat();
        let mut kept: Vec<u8> = (0..10).flat_map(|d| [keep(1, d, &noise()), keep(3, d, &shapes[d])].concat()).collect();
        let number = || of_glyphs([4, 0, 9, 6].map(|d| Glyph { cells: shapes[d], wide: 0.75 }).into());
        assert_eq!(by_shape(&number(), &patterns(&kept)), Ok(4096));
        assert_eq!(by_shape(&number(), &[]), Err(true), "a type without patterns: Windows is asked");
        // a 9 that looks like the 6: in doubt, and nobody is asked
        kept.extend(keep(3, 6, &shapes[9]));
        assert_eq!(by_shape(&number(), &patterns(&kept)), Err(false));
    }

    #[test]
    fn most_of_the_last_looks_must_agree() {
        let mut s = Steady::default();
        let mut told = |seen: &[Option<u32>]| seen.iter().map(|seen| s.take(*seen)).last().unwrap();
        let (a, wrong, b) = (Some(17080), Some(17020), Some(8000));
        assert_eq!(told(&[a, a]), None, "not yet");
        assert_eq!(told(&[None, a]), a, "three of the last six");
        // misread now and then, and missed
        assert_eq!(told(&[wrong, a, None, wrong, a]), a);
        assert_eq!(told(&[None; 4]), a, "it stays while it may only be missed");
        assert_eq!(told(&[None]), None, "gone");
        // another rock: once it is seen more often than the one before
        assert_eq!(told(&[a, a, a, b, b, b]), a);
        assert_eq!(told(&[b]), b);
    }

    #[test]
    fn a_sample_keeps_what_the_window_knew() {
        // no game here: the notes alone, and the count goes up
        let dir = std::env::temp_dir().join(format!("starmfd-sample-{}", std::process::id()));
        let n = SAMPLES.load(Ordering::Relaxed);
        Keep { dir: dir.clone(), n: 0, at: Instant::now() }.sample(&mut Eye::default(), "ship: Made Up | XXXX_Made_Up | Nobody", &[2000], Some(2000));
        let notes = std::fs::read_to_string(dir.join(format!("sample-{n:04}.txt"))).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(notes.contains("XXXX_Made_Up") && notes.contains("told to the page: Some(2000)") && notes.contains("digits found: None"), "{notes}");
        assert_eq!(SAMPLES.load(Ordering::Relaxed), n + 1);
    }

    #[test]
    fn the_part_follows_the_height_of_the_window() {
        assert_eq!(region(2560, 1440), Some([963, 288, 633, 518]));
        // a wide screen adds nothing
        assert_eq!(region(5120, 1440).map(|r| (r[2], r[3])), Some((633, 518)));
        assert_eq!((region(640, 360), region(0, 0), region(100, 1440)), (None, None, None));
    }

    #[test]
    fn a_kept_picture_is_a_file_that_reads_back() {
        let mut s = Sheet::new(1080, 20..60);
        s.number("12,300", true, 30, 40, 9);
        let back = from_bmp(&bmp(&s.0)).unwrap();
        assert_eq!((back.w, back.h, digits(&back)), (s.0.w, s.0.h, Some(5)));
    }

    /// A picture of 32 bits as `bmp` writes it, the bottom row first or the top one.
    fn from_bmp(b: &[u8]) -> Option<Picture> {
        let num = |at| crate::gamedata::num(b, at, 4) as u32 as i32;
        let (start, w, h) = (num(10) as usize, num(18) as usize, num(22));
        let rows = b.get(start..start + w * h.unsigned_abs() as usize * 4).filter(|_| b.starts_with(b"BM") && num(28) & 0xFFFF == 32)?.chunks_exact(w * 4);
        let bgra = if h > 0 { rows.rev().flatten().copied().collect() } else { rows.flatten().copied().collect() };
        Some(Picture { w, h: h.unsigned_abs() as usize, bgra })
    }

    /// Both ways give the same picture of a part of this PC's desktop, whatever is on it. Needs a screen:
    /// `cargo test real_screen -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_screen() {
        let part = [200, 200, 518, 216];
        let start = Instant::now();
        let a = light(part).expect("the light way");
        let t_light = start.elapsed();
        let mut monitor = full::Monitor::at(210, 210).expect("a monitor at the top left");
        // the first answers may have no picture yet
        let (mut b, mut looks) = (None, Vec::new());
        while b.is_none() && looks.len() < 10 {
            let start = Instant::now();
            b = monitor.take(part);
            looks.push(start.elapsed());
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("light {t_light:?}, full {looks:?}");
        let b = b.expect("the full way");
        // once more, right behind it: the screen goes on changing
        let a = light(part).unwrap_or(a);
        assert_eq!((a.w, a.h, a.bgra.len()), (b.w, b.h, b.bgra.len()));
        let differ = a.bgra.chunks_exact(4).zip(b.bgra.chunks_exact(4)).filter(|(a, b)| a[..3] != b[..3]).count();
        assert!(a.bgra.iter().any(|v| *v != 0), "the desktop is not black");
        // a window may have drawn anew in between; another place on the screen would differ all over
        assert!(differ * 3 < a.w * a.h, "{differ} points differ");
        assert!(monitor.take([-5000, 0, 10, 10]).is_none() && monitor.lost, "not on this monitor");
    }

    /// `SEEN="folder;folder" cargo test --release real_patterns -- --ignored --nocapture` makes `src/digits.rs` anew
    /// from pictures named by what they show (`12300-….bmp`): every digit the search finds in them, those alike
    /// as one pattern.
    #[test]
    #[ignore]
    fn real_patterns() {
        const JOIN: f32 = 0.85;
        // digit, widths and cells added up, how many
        let mut all: Vec<(u8, f32, Vec<f32>, usize)> = Vec::new();
        let (mut used, mut skipped) = (0, 0);
        for folder in std::env::var("SEEN").expect("SEEN=folder;folder").split(';') {
            for file in std::fs::read_dir(folder).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "bmp")) {
                let name = file.file_name().unwrap().to_string_lossy().to_string();
                let Some(truth) = name.split('-').next().filter(|t| t.parse::<u32>().is_ok()) else { continue };
                let Some(found) = from_bmp(&std::fs::read(&file).unwrap()).and_then(|p| find(&p)).filter(|f| f.digits == truth.len()) else {
                    skipped += 1;
                    continue;
                };
                used += 1;
                for (g, d) in found.glyphs.iter().zip(truth.bytes().map(|b| b - b'0')) {
                    let mean = |p: &(u8, f32, Vec<f32>, usize)| -> Cells { std::array::from_fn(|k| (p.2[k] / p.3 as f32) as u8) };
                    match all.iter_mut().find(|p| p.0 == d && (p.1 / p.3 as f32 - g.wide).abs() <= 0.25 * g.wide && g.alike(&mean(p)) >= JOIN) {
                        Some(p) => {
                            (p.1, p.3) = (p.1 + g.wide, p.3 + 1);
                            p.2.iter_mut().zip(&g.cells).for_each(|(sum, c)| *sum += *c as f32);
                        }
                        None => all.push((d, g.wide, g.cells.iter().map(|c| *c as f32).collect(), 1)),
                    }
                }
            }
        }
        all.sort_by(|a, b| (a.0, b.3).cmp(&(b.0, a.3)));
        let mut out = String::from("// Made by `cargo test real_patterns` from pictures of the game on the user's PC; see `screen.rs`.\n// A digit, its width by its height, and how bright each of its cells is.\n#[rustfmt::skip]\nconst SEEN: &[(u8, f32, Cells)] = &[\n");
        for (d, wide, cells, n) in &all {
            let cells: Vec<String> = cells.iter().map(|c| ((c / *n as f32) as u8).to_string()).collect();
            out += &format!("    ({d}, {:.2}, [{}]), // of {n}\n", wide / *n as f32, cells.join(", "));
        }
        std::fs::write("src/digits.rs", out + "];\n").unwrap();
        println!("{used} pictures used, {skipped} without as many digits as their name; {} patterns", all.len());
    }

    /// `cargo test real_fonts -- --ignored --nocapture`, with the game closed: what this PC's `Data.p4k` has that
    /// may be a typeface. If the HUD's types are files there, the patterns could be made on the player's PC
    /// instead of being shipped (the user's question on 2027-01-01; not looked at yet).
    #[test]
    #[ignore]
    fn real_fonts() {
        let game = crate::gamedata::tests::real_game();
        // `FONTS=.gfx,\ui\` looks for other parts of a name; `FONTS_GET=name` with `FONTS_OUT=file` takes one out
        let parts: Vec<String> = std::env::var("FONTS").map_or(vec![".ttf".into(), ".otf".into(), ".ttc".into(), ".fnt".into(), "font".into()], |p| p.split(',').map(str::to_lowercase).collect());
        let may_be = |name: &[u8]| {
            let name = String::from_utf8_lossy(name).to_lowercase();
            parts.iter().any(|part| name.contains(part.as_str()))
        };
        let archive = crate::gamedata::Archive::open(&game.join("Data.p4k"), may_be).unwrap();
        if let (Ok(name), Ok(out)) = (std::env::var("FONTS_GET"), std::env::var("FONTS_OUT")) {
            std::fs::write(out, archive.get(&name.to_lowercase()).unwrap()).unwrap();
            return;
        }
        let mut names: Vec<&String> = archive.names().collect();
        names.sort();
        names.iter().for_each(|n| println!("{n}"));
        println!("{} files", names.len());
    }

    /// `INK=file,x,y cargo test real_ink -- --ignored --nocapture`: what counts as ink around a point of a kept
    /// picture, and how much brighter than its surroundings each point is.
    #[test]
    #[ignore]
    fn real_ink() {
        let spec = std::env::var("INK").expect("INK=file,x,y");
        let v: Vec<&str> = spec.split(',').collect();
        let p = from_bmp(&std::fs::read(v[0]).unwrap()).unwrap();
        let (cx, cy): (usize, usize) = (v[1].parse().unwrap(), v[2].parse().unwrap());
        let (over, ink) = ink(&p, p.h as f32 / HIGH);
        for y in cy.saturating_sub(13)..(cy + 13).min(p.h) {
            let row = |f: &dyn Fn(usize) -> char| (cx.saturating_sub(36)..(cx + 40).min(p.w)).map(|x| f(y * p.w + x)).collect::<String>();
            println!("INK {}  {}", row(&|k| if ink[k] { '#' } else { '.' }), row(&|k| b" .:-=+*#%@"[(over[k] as usize / 16).min(9)] as char));
        }
    }

    /// `SCAN=folder CATALOGUE=file cargo test --release real_scan -- --ignored --nocapture`: reads pictures of the
    /// game on this PC, as `SCAN_OUT` kept them, with the signatures of this PC's catalogue. A file's name begins
    /// with what it shows: `12300-….bmp`, `none-….bmp`. Needs Windows' text recognition. Half may be missed and
    /// one in twenty misread in a single look, which `Steady` is for; one the catalogue does not know cannot be
    /// read at all. `SCAN_KEPT=folder` plays the pictures `SCAN_OUT` kept through in their order and prints what
    /// the player would have been told.
    #[test]
    #[ignore]
    fn real_scan() {
        let dir = std::env::var("SCAN").expect("SCAN=folder");
        // `FONTS_GFX=file`: with the patterns of that library of typefaces, else Windows reads alone
        if let Ok(library) = std::env::var("FONTS_GFX") {
            set_patterns(&crate::fonts::patterns(&std::fs::read(library).unwrap()));
        }
        let known = super::known(crate::blueprints::catalogue());
        let (mut wrong, mut missed, mut unknown, mut with, mut got, mut took) = (Vec::new(), Vec::new(), Vec::new(), 0, 0, Duration::ZERO);
        let (mut shaped, mut misshaped) = (0, 0);
        for file in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "bmp")) {
            let name = file.file_name().unwrap().to_string_lossy().to_string();
            let truth: Option<u32> = name.split('-').next().and_then(|t| t.parse().ok());
            let p = from_bmp(&std::fs::read(&file).unwrap()).unwrap();
            let start = Instant::now();
            let found = find(&p);
            let text = found.as_ref().and_then(|f| ocr::text(&f.picture));
            let read = found.as_ref().zip(text.as_deref()).and_then(|(f, text)| number(text, f.digits, &known));
            // what the patterns alone say, and what both together
            let shape = found.as_ref().map(|f| by_shape(f, &PATTERNS.read().unwrap()));
            (shaped, misshaped) = (shaped + (truth.is_some() && shape.and_then(Result::ok) == truth) as usize, misshaped + (truth.is_some() && shape.is_some_and(|s| s.is_ok_and(|n| Some(n) != truth))) as usize);
            let read = match shape {
                Some(Ok(n)) => known.contains(&n).then_some(n),
                Some(Err(false)) => None,
                _ => read,
            };
            took = took.max(start.elapsed());
            // `SCAN_CROPS=folder` keeps what the recognition got, named by what it made of it
            if let (Some(dir), Some(f)) = (std::env::var_os("SCAN_CROPS"), &found) {
                let text: String = text.clone().unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                std::fs::write(std::path::Path::new(&dir).join(format!("{}-{text}.bmp", name.split('-').nth(1).unwrap_or(&name))), bmp(&f.picture)).unwrap();
            }
            let can = truth.is_some_and(|n| known.contains(&n));
            (with, got) = (with + can as usize, got + (can && read == truth) as usize);
            match read {
                Some(_) if read != truth => wrong.push(format!("{name}: {read:?}")),
                None if can => missed.push(format!("{name}: {:?}", text.unwrap_or_default())),
                None if truth.is_some() => unknown.push(name),
                _ => {}
            }
        }
// what the player would have seen, picture by picture in the order they were kept
        if let Ok(kept) = std::env::var("SCAN_KEPT") {
            let mut files: Vec<_> = std::fs::read_dir(kept).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "bmp")).collect();
            files.sort_by_key(|f| f.file_name().unwrap().to_string_lossy().split('-').nth(1).map(str::to_string));
            let (mut steady, mut was) = (Steady::default(), None);
            for file in files {
                let told = steady.take(from_bmp(&std::fs::read(&file).unwrap()).and_then(|p| tell(&find(&p)?, &known)));
                if told != was {
                    println!("TOLD {told:?} from {}", file.file_name().unwrap().to_string_lossy());
                    was = told;
                }
            }
        }
                println!("by the patterns alone: {shaped} right, {misshaped} wrong");
        println!("{got} of {with} read, {} wrong, {took:?} at most\nmissed: {}\nno known signature: {}\nwrong: {}", wrong.len(), missed.join(" "), unknown.join(" "), wrong.join(" "));
        assert!(wrong.len() * 20 <= got && got * 2 >= with);
    }
}
