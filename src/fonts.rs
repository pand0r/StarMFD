//! The digits of the typefaces the game draws its HUDs with, out of its own library of them in `Data.p4k`: what
//! the reader of the scanner's number (`screen.rs`) compares a digit on the screen with. Made on the player's PC
//! with the catalogue. Beside them the exe has patterns from pictures of the game (`digits.rs`). Native only.
//!
//! The library is a Scaleform file: tags, of which number 75 (`DefineFont3`) is a typeface: id, flags, language,
//! the name, the count of glyphs, a table of where each shape begins (from the table's own start), the shapes,
//! then the sign each glyph is. A shape is straight and curved edges, written in bits.

use crate::gamedata::num;
use crate::screen::GRID;

/// The game's library of typefaces in its archive.
pub const LIBRARY: &str = "data\\ui\\fonts\\shared\\fonts_en.gfx";
/// A pattern as it is kept: its typeface (a number), the digit, its width by its height (four bytes), then how
/// full each cell is.
pub const ONE: usize = 6 + GRID.0 * GRID.1;
/// So many rows and columns of points are counted for a cell.
const FINE: usize = 6;
/// How far an edge is softened, in those points.
const SOFT: usize = 3;

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn some(&mut self, n: u32) -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | (*self.bytes.get(self.at / 8)? >> (7 - self.at % 8) & 1) as u32;
            self.at += 1;
        }
        Some(v)
    }

    /// A number that may be below zero.
    fn signed(&mut self, n: u32) -> Option<f32> {
        let v = self.some(n)? as i64;
        Some(if n > 0 && v >> (n - 1) != 0 { v - (1 << n) } else { v } as f32)
    }
}

/// The outlines of a glyph, curves as a few straight pieces.
fn outlines(bytes: &[u8], at: usize) -> Option<Vec<Vec<(f32, f32)>>> {
    let mut b = Bits { bytes, at: at * 8 };
    let (fills, lines) = (b.some(4)?, b.some(4)?);
    let (mut x, mut y) = (0.0, 0.0);
    let mut all: Vec<Vec<(f32, f32)>> = Vec::new();
    loop {
        if b.some(1)? == 0 {
            let what = b.some(5)?;
            if what == 0 {
                return Some(all);
            }
            if what & 1 != 0 {
                let n = b.some(5)?;
                (x, y) = (b.signed(n)?, b.signed(n)?);
                all.push(vec![(x, y)]);
            }
            // styles: a glyph has none that matter
            for (bit, n) in [(2, fills), (4, fills), (8, lines)] {
                if what & bit != 0 {
                    b.some(n)?;
                }
            }
        } else if b.some(1)? == 1 {
            let n = b.some(4)? + 2;
            match (b.some(1)?, 0) {
                (1, _) => (x, y) = (x + b.signed(n)?, y + b.signed(n)?),
                _ if b.some(1)? == 1 => y += b.signed(n)?,
                _ => x += b.signed(n)?,
            }
            all.last_mut()?.push((x, y));
        } else {
            let n = b.some(4)? + 2;
            let (cx, cy) = (x + b.signed(n)?, y + b.signed(n)?);
            let (ax, ay) = (cx + b.signed(n)?, cy + b.signed(n)?);
            for k in 1..=6 {
                let t = k as f32 / 6.0;
                all.last_mut()?.push(((1.0 - t) * (1.0 - t) * x + 2.0 * t * (1.0 - t) * cx + t * t * ax, (1.0 - t) * (1.0 - t) * y + 2.0 * t * (1.0 - t) * cy + t * t * ay));
            }
            (x, y) = (ax, ay);
        }
    }
}

/// How full each cell of the grid is with the glyph, stretched to the grid as the reader stretches a digit, and
/// the glyph's width by its height.
fn cells(outlines: &[Vec<(f32, f32)>]) -> Option<(f32, Vec<u8>)> {
    let points = || outlines.iter().flatten();
    let (x0, x1) = (points().map(|p| p.0).reduce(f32::min)?, points().map(|p| p.0).reduce(f32::max)?);
    let (y0, y1) = (points().map(|p| p.1).reduce(f32::min)?, points().map(|p| p.1).reduce(f32::max)?);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = (GRID.0 * FINE, GRID.1 * FINE);
    let mut fine = vec![0.0f32; w * h];
    for row in 0..h {
        let y = y0 + (row as f32 + 0.5) * (y1 - y0) / h as f32;
        // where the row crosses an outline; inside is between every other pair
        let mut crossings: Vec<f32> = Vec::new();
        for outline in outlines {
            for (k, a) in outline.iter().enumerate() {
                let b = outline[(k + 1) % outline.len()];
                if (a.1 <= y) != (b.1 <= y) {
                    crossings.push(a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1));
                }
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let column = |x: f32| (((x - x0) * w as f32 / (x1 - x0) + 0.5) as usize).min(w);
            fine[row * w..][column(pair[0])..column(pair[1])].fill(1.0);
        }
    }
    // on the screen a digit is some ten points high and its edges are soft: as soft here
    for _ in 0..2 {
        let from = fine.clone();
        for y in 0..h {
            for x in 0..w {
                let (xs, ys) = (x.saturating_sub(SOFT)..(x + SOFT + 1).min(w), y.saturating_sub(SOFT)..(y + SOFT + 1).min(h));
                let n = (xs.len() * ys.len()) as f32;
                fine[y * w + x] = ys.flat_map(|y| xs.clone().map(move |x| y * w + x)).map(|k| from[k]).sum::<f32>() / n;
            }
        }
    }
    let mut full = vec![0.0f32; GRID.0 * GRID.1];
    (0..w * h).for_each(|k| full[k / w / FINE * GRID.0 + k % w / FINE] += fine[k]);
    let most = full.iter().copied().fold(f32::MIN_POSITIVE, f32::max);
    Some(((x1 - x0) / (y1 - y0), full.iter().map(|v| (v / most * 255.0) as u8).collect()))
}

/// The digits of every typeface in the library, as the reader keeps them (`ONE` bytes each). What cannot be
/// read is left out: a library laid out in another way gives none, and the reader asks Windows as before.
pub fn patterns(library: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let Some(body) = library.get(8..).filter(|_| library.starts_with(b"GFX")) else { return out };
    // the size of the stage, its frames, then tag after tag
    let mut at = (5 + 4 * (body.first().copied().unwrap_or(0) as usize >> 3)).div_ceil(8) + 4;
    let mut typeface = 0u8;
    while at + 2 <= body.len() {
        let head = num(body, at, 2) as usize;
        let (code, mut len) = (head >> 6, head & 0x3f);
        at += 2;
        if len == 0x3f {
            len = num(body, at, 4) as usize;
            at += 4;
        }
        let Some(tag) = body.get(at..at + len) else { break };
        at += len;
        if code == 0 {
            break;
        }
        if code != 75 || tag.len() < 8 {
            continue;
        }
        let table = 5 + tag[4] as usize + 2;
        let (glyphs, wide) = (num(tag, table - 2, 2) as usize, if tag[2] & 8 != 0 { 4 } else { 2 });
        let offset = |k: usize| num(tag, table + k * wide, wide) as usize;
        typeface = typeface.wrapping_add(1);
        for k in 0..glyphs {
            let sign = num(tag, table + offset(glyphs) + k * 2, 2);
            if !(48..58).contains(&sign) {
                continue;
            }
            if let Some((wide, cells)) = outlines(tag, table + offset(k)).and_then(|o| cells(&o)) {
                out.extend([typeface, sign as u8 - 48]);
                out.extend(wide.to_le_bytes());
                out.extend(cells);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_fills_the_cells_it_covers() {
        // a frame: a square with a square hole, as a "0" may be
        let square = |a: f32, b: f32| vec![(a, a), (b, a), (b, b), (a, b)];
        let (wide, full) = cells(&[square(0.0, 100.0), square(25.0, 75.0)]).unwrap();
        assert_eq!((wide, full.len()), (1.0, GRID.0 * GRID.1));
        let at = |x: usize, y: usize| full[y * GRID.0 + x];
        assert!(at(0, 5) > 200 && at(7, 4) > 200 && at(4, 0) > 200 && at(4, 5) < 30 && at(3, 4) < 30, "{full:?}");
        assert!(cells(&[]).is_none() && cells(&[vec![(1.0, 1.0), (1.0, 5.0)]]).is_none(), "nothing to fill");
    }

    /// Writes numbers of so many bits, the highest first.
    fn bits(all: &[(i32, u32)]) -> Vec<u8> {
        let bits: Vec<u8> = all.iter().flat_map(|(v, n)| (0..*n).rev().map(move |k| (v >> k & 1) as u8)).collect();
        bits.chunks(8).map(|c| c.iter().enumerate().fold(0, |b, (k, bit)| b | bit << (7 - k))).collect()
    }

    #[test]
    fn the_digits_of_a_library_are_read() {
        // edges with numbers of 9 bits, which is written as 7
        let from = |x, y| vec![(0, 4), (0, 4), (0, 1), (1, 5), (9, 5), (x, 9), (y, 9)];
        let across = |x| vec![(0b11, 2), (7, 4), (0b00, 2), (x, 9)];
        let down = |y| vec![(0b11, 2), (7, 4), (0b01, 2), (y, 9)];
        let line = |x, y| vec![(0b11, 2), (7, 4), (1, 1), (x, 9), (y, 9)];
        let curve = |cx, cy, x, y| vec![(0b10, 2), (7, 4), (cx, 9), (cy, 9), (x, 9), (y, 9)];
        let end = || vec![(0, 6)];
        let shapes = [
            // a quarter of a disc for a "7", its curve at the lower right
            ('7', bits(&[from(-20, 10), across(100), curve(0, 100, -100, 0), down(-100), end()].concat())),
            ('A', bits(&[from(0, 0), across(50), down(50), line(-50, -50), end()].concat())),
            // a triangle half as wide as high for a "2", its corner at the lower left
            ('2', bits(&[from(0, 0), line(100, 200), across(-100), down(-200), end()].concat())),
        ];
        let mut tag = vec![1, 0, 0, 0, 2, b'X', b'Y', shapes.len() as u8, 0];
        let mut at = (shapes.len() * 2 + 2) as u16;
        for len in shapes.iter().map(|s| s.1.len()).chain([0]) {
            tag.extend(at.to_le_bytes());
            at += len as u16;
        }
        shapes.iter().for_each(|s| tag.extend(&s.1));
        shapes.iter().for_each(|s| tag.extend((s.0 as u16).to_le_bytes()));
        // a stage without a size, its frames, a tag of another kind, the typeface
        let mut library = b"GFX\x0f\0\0\0\0\0\0\0\0\0".to_vec();
        library.extend([(9u16 << 6 | 3).to_le_bytes().as_slice(), &[1, 2, 3], &(75u16 << 6 | 0x3f).to_le_bytes(), &(tag.len() as u32).to_le_bytes(), &tag, &[0, 0]].concat());

        let kept = patterns(&library);
        let of = |k: usize| &kept[k * ONE..(k + 1) * ONE];
        assert_eq!((kept.len(), &of(0)[..2], &of(1)[..2]), (2 * ONE, &[1, 7][..], &[1, 2][..]), "the digits alone");
        let wide = |k: usize| f32::from_le_bytes(of(k)[2..6].try_into().unwrap());
        assert_eq!((wide(0), wide(1)), (1.0, 0.5));
        let cell = |k: usize, x: usize, y: usize| of(k)[6 + y * GRID.0 + x];
        // (5, 6) lies between the curve and the straight way
        assert!(cell(0, 0, 0) > 200 && cell(0, 7, 0) > 200 && cell(0, 5, 6) > 200 && cell(0, 7, 9) < 50, "{:?}", of(0));
        assert!(cell(1, 0, 9) > 200 && cell(1, 7, 0) < 50 && cell(1, 1, 6) > 200 && cell(1, 6, 3) < 50, "{:?}", of(1));
    }

    #[test]
    fn what_is_no_library_gives_no_patterns() {
        assert!(patterns(&[]).is_empty() && patterns(b"GFX").is_empty() && patterns(b"CWS\x0f0123456789").is_empty());
        // tags that end beyond the file, a typeface cut short
        let mut cut = b"GFX\x0f\0\0\0\0\0\0\0\0\0\0".to_vec();
        cut.extend([0xff, 0x12, 0xff, 0xff, 0xff, 0x7f]);
        assert!(patterns(&cut).is_empty());
        let mut short = b"GFX\x0f\0\0\0\0\0\0\0\0\0\0".to_vec();
        short.extend([(75u16 << 6 | 10).to_le_bytes().as_slice(), &[1, 0, 8, 0, 200, 0, 0, 0, 0, 0]].concat());
        assert!(patterns(&short).is_empty());
    }

    /// `FONTS_GFX=file cargo test real_library -- --ignored --nocapture`: the digits of a library taken out of
    /// this PC's game (`real_fonts` in `screen.rs` does that).
    #[test]
    #[ignore]
    fn real_library() {
        let kept = patterns(&std::fs::read(std::env::var("FONTS_GFX").unwrap()).unwrap());
        println!("{} patterns, of each digit {:?}", kept.len() / ONE, (0..10u8).map(|d| kept.chunks_exact(ONE).filter(|p| p[1] == d).count()).collect::<Vec<_>>());
        assert!(kept.len() / ONE >= 100 && kept.len() % ONE == 0);
    }
}
