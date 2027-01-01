//! Pieces the newer skins share: text that wraps, gradients, stripes, the ship's outline, the
//! layout of a key, and which tiles belong together on the pages without a picture.

use std::sync::{Arc, Mutex};

use eframe::egui::epaint::{PathShape, PathStroke};
use eframe::egui::{text::LayoutJob, Align, Align2, Color32, FontId, Galley, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, Vec2, pos2, vec2};

use super::layout::{group, keys, Block};
use super::{Alarm, Standby};
use crate::i18n::tr;
use crate::gpu;
use crate::icons;
use crate::model::{self, Ship, Shown, View};
use crate::readings::{Charge, Data, Lamp, Shields};
use crate::paint::{arc, display, ease, glow_arc, fitted, font, icon, left_of, shine, text_in, width, MIN_TEXT};
use crate::theme::{Theme, Tone};
use crate::tiles::{is_emote, Look, TileView};

/// The ten warning lamps and their places in `r`: in one row from the width `wide` on, else in two.
pub fn lamp_cells(lamps: [(&'static str, Lamp); 10], r: Rect, gap: f32, wide: f32) -> impl Iterator<Item = (&'static str, Lamp, Rect)> {
    let cols = if r.width() < wide { 5 } else { 10 };
    let size = (r.size() + Vec2::splat(gap)) / vec2(cols as f32, (10 / cols) as f32) - Vec2::splat(gap);
    lamps.into_iter().enumerate().map(move |(k, (name, lamp))| {
        let at = vec2((k % cols) as f32, (k / cols) as f32) * (size + Vec2::splat(gap));
        (name, lamp, Rect::from_min_size(r.min + at, size))
    })
}

/// Outline of the generic ship, nose up, in the 64 × 64 grid of `assets/icons/ship.svg`
/// (Star Citizen UI icon by CIG, see assets/icons/LICENSE.md).
const SHIP: &[[f32; 2]] = &[
    [52.7, 31.2], [52.7, 40.6], [42.4, 39.1], [40.9, 38.2], [39.9, 38.9], [40.6, 40.4], [40.6, 44.7], [42.7, 47.4], [42.7, 52.7],
    [36.9, 54.3], [36.9, 44.5], [34.9, 43.5], [34.2, 46.3], [32.0, 47.3], [29.8, 46.3], [29.0, 43.5], [27.1, 44.5], [27.1, 54.3],
    [21.3, 52.7], [21.3, 47.4], [23.4, 44.7], [23.4, 40.4], [24.1, 38.9], [23.1, 38.2], [21.6, 39.1], [11.3, 40.6], [11.3, 31.2],
    [12.9, 30.2], [13.9, 33.6], [26.2, 25.4], [29.1, 8.3], [34.9, 8.3], [37.8, 25.4], [50.1, 33.6], [51.1, 30.2],
];

/// A ship that mines or salvages: blunt cab, tool arms, containers along the sides (own drawing).
/// In the same grid and as `assets/ships/industrial.svg`.
const INDUSTRIAL: &[[f32; 2]] = &[
    [32.0, 9.6], [36.0, 9.6], [38.4, 12.8], [39.2, 22.0], [42.6, 25.0], [44.4, 18.6], [43.9, 16.2], [43.9, 12.6], [45.0, 11.4],
    [45.0, 9.2], [47.2, 9.2], [47.2, 11.4], [48.3, 12.6], [48.3, 16.2], [47.8, 18.6], [48.4, 26.6], [51.9, 26.6], [52.7, 27.4],
    [52.7, 30.8], [51.9, 31.6], [50.0, 31.6], [50.0, 33.1], [51.9, 33.1], [52.7, 33.9], [52.7, 37.3], [51.9, 38.1],
    [50.0, 38.1], [50.0, 39.6], [51.9, 39.6], [52.7, 40.4], [52.7, 43.8], [51.9, 44.6], [44.4, 44.6], [44.4, 52.8],
    [43.2, 54.3], [38.0, 54.3], [37.0, 52.8], [37.0, 47.4], [34.9, 46.4], [34.2, 48.6], [32.0, 49.6], [29.8, 48.6],
    [29.1, 46.4], [27.0, 47.4], [27.0, 52.8], [26.0, 54.3], [20.8, 54.3], [19.6, 52.8], [19.6, 44.6], [12.1, 44.6],
    [11.3, 43.8], [11.3, 40.4], [12.1, 39.6], [14.0, 39.6], [14.0, 38.1], [12.1, 38.1], [11.3, 37.3], [11.3, 33.9],
    [12.1, 33.1], [14.0, 33.1], [14.0, 31.6], [12.1, 31.6], [11.3, 30.8], [11.3, 27.4], [12.1, 26.6], [15.6, 26.6],
    [16.2, 18.6], [15.7, 16.2], [15.7, 12.6], [16.8, 11.4], [16.8, 9.2], [19.0, 9.2], [19.0, 11.4], [20.1, 12.6], [20.1, 16.2],
    [19.6, 18.6], [21.4, 25.0], [24.8, 22.0], [25.6, 12.8], [28.0, 9.6],
];

/// The ship's outline around `c`; `s` is the size of one of its 64 grid units.
pub fn ship(c: Pos2, s: f32, industrial: bool) -> Vec<Pos2> {
    let outline = if industrial { INDUSTRIAL } else { SHIP };
    outline.iter().map(|[x, y]| c + vec2(x - 32.0, y - 31.3) * s).collect()
}

/// Icon rect that covers `ship(c, s, …)` exactly, to fill the outline with the icon itself.
pub fn ship_rect(c: Pos2, s: f32) -> Rect {
    Rect::from_min_size(c - vec2(32.0, 31.3) * s, vec2(64.0, 64.0) * s)
}

/// Where the shield faces sit around the ship, as arcs in degrees (0 = right, -90 = ahead).
/// Order as in `Shields::faces`: front, back, left, right; two faces are front and back.
pub fn faces(n: usize) -> &'static [(f32, f32)] {
    match n {
        0 => &[],
        1 => &[(-265.0, 85.0)],
        2 => &[(-166.0, -14.0), (14.0, 166.0)],
        _ => &[(-128.0, -52.0), (52.0, 128.0), (142.0, 218.0), (-38.0, 38.0)],
    }
}

/// The shields as a ring around the ship, each face lit from its middle outwards.
pub struct Ring {
    pub c: Pos2,
    pub rad: f32,
    pub width: f32,
    /// Of the numbers. Those of front and back stand in the line, those of the sides beside it, where no
    /// wing covers them.
    pub size: f32,
    /// No room beside it: all of them stand in the line.
    pub tight: bool,
    pub glow: bool,
    pub back: Color32,
    /// How far the faces have joined to a closed ring (`Around::join`), which leaves `foot` degrees to either side
    /// of its foot free.
    pub join: f32,
    pub foot: f32,
}

impl Ring {
    pub fn paint(&self, p: &Painter, vals: &[f32], lit: impl Fn(f32) -> Color32, ink: impl Fn(f32) -> Color32) {
        let wide = p.layout_no_wrap("100".into(), display(self.size), Color32::WHITE).size().x / 2.0;
        if self.join >= 1.0 {
            return arc(p, self.c, self.rad, 90.0 + self.foot, 450.0 - self.foot, Stroke::new(self.width, self.back));
        }
        let closer = |from: f32, to: f32| from + (to - from) * self.join;
        for (k, (v, (a0, a1))) in vals.iter().zip(faces(vals.len())).enumerate() {
            let (mid, half) = ((a0 + a1) / 2.0, (a1 - a0) / 2.0);
            let (side, dir) = (k >= 2, Vec2::angled(((a0 + a1) / 2.0).to_radians()));
            let gap = match (side, self.tight) {
                (false, _) => ((wide + 3.0) / self.rad).to_degrees(),
                (true, true) => (self.size * 0.8 / self.rad).to_degrees(),
                (true, false) => 0.0,
            };
            // they grow towards each other, and into the room of their numbers
            let gap = closer(gap, if k == 1 { self.foot } else { 0.0 });
            let half = closer(half, match vals.len() { 1 => 180.0 - self.foot, 2 => 90.0, _ => 45.0 });
            for s in [-1.0, 1.0] {
                let piece = |to: f32, col: Color32, glow: bool| {
                    let (from, to) = (mid + s * gap, mid + s * (gap + (half - gap) * to));
                    let draw = if glow { glow_arc } else { |p: &Painter, c, r, a0, a1, w, col| arc(p, c, r, a0, a1, Stroke::new(w, col)) };
                    draw(p, self.c, self.rad, from.min(to), from.max(to), self.width, col);
                };
                piece(1.0, self.back, false);
                if *v > 0.0 {
                    piece(v.min(1.0), lit(*v), self.glow);
                }
            }
            let out = if side && !self.tight { self.width / 2.0 + wide + 4.0 } else { 0.0 };
            p.text(self.c + dir * (self.rad + out), Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), display(self.size), ink(*v));
        }
    }
}

/// The ship seen from behind and above, its nose up in the picture like in the shield ring around it.
pub const TILTED: View = View { turn: 0.0, pitch: 0.95 };
/// In quantum travel: from behind, with enough of its back to know it by. The user wanted the eye lower than
/// the 0.3 of the drafts (2026-12-31).
pub const CHASE: View = View { turn: 0.0, pitch: 0.18 };

/// What stands around the ship, each from 0 to 1 and never at once (the user's wish).
pub struct Around {
    /// Shields or the quantum drive spooling up; the ship grows into their room when neither is there.
    pub ring: f32,
    /// How far the parts of the shields have joined for the quantum drive: nothing fades in between (the user's
    /// wish on 2027-01-01, who picked the ring from three drafts).
    pub join: f32,
    /// What the ring tells of the shields: gone when the parts are half way.
    pub levels: f32,
    /// What it tells of the quantum drive, from then on.
    pub charge: f32,
}

pub fn around(p: &Painter, s: Option<&Shields>) -> Around {
    let part = |id: &str, on: bool, time: f32| p.ctx().animate_bool_with_time(Id::unique(id), on, time);
    // slow at both ends, so one sees the parts set off and meet
    let join = part("nav_join", s.is_some_and(|s| s.off), 0.8);
    let join = join * join * (3.0 - 2.0 * join);
    let ring = 1.0 - ease(part("nav_free", s.is_some_and(|s| s.free()), 0.4));
    Around {
        ring,
        join,
        levels: (1.0 - 2.0 * join).max(0.0) * ring,
        charge: ease(part("nav_charge", s.is_some_and(|s| s.charge.on), 0.4)) * (2.0 * join - 1.0).max(0.0),
    }
}

/// The quantum drive's spool-up in the ring of the joined shields: it fills from the engines up both sides to the
/// nose. At its foot `gap` degrees to either side stay free for the number.
#[allow(clippy::too_many_arguments)]
pub fn charge_ring(p: &Painter, c: Pos2, rad: f32, width: f32, gap: f32, col: Color32, s: &Charge, glow: bool) {
    let draw = if glow { glow_arc } else { |p: &Painter, c, r, a0, a1, w, col| arc(p, c, r, a0, a1, Stroke::new(w, col)) };
    for side in [-1.0, 1.0] {
        let (a, b) = (90.0 + side * gap, 90.0 + side * (gap + (180.0 - gap) * s.level));
        draw(p, c, rad, a.min(b), a.max(b), width, col);
        if !s.ready {
            // its head is the brightest
            let b0 = b - side * 3.0;
            arc(p, c, rad, b.min(b0), b.max(b0), Stroke::new(width, Color32::WHITE.gamma_multiply(col.a() as f32 / 255.0)));
        }
    }
    if s.flash > 0.0 {
        p.circle_stroke(c, rad + width * 2.2 * (1.0 - s.flash), Stroke::new(width * (0.4 + s.flash), col.gamma_multiply(0.55 * s.flash)));
    }
}

/// Half the room its number takes, as wide as it gets, so the gap of the ring keeps its size.
pub fn charge_room(p: &Painter, word: &str, size: f32) -> f32 {
    ["100 %", word].into_iter().map(|t| width(p, t, size, display)).fold(0.0, f32::max) / 2.0 + 5.0
}
/// From right above, for a drawing.
pub const PLAN: View = View { turn: 0.0, pitch: std::f32::consts::FRAC_PI_2 };

/// A picture of the ship that was drawn before.
struct Drawn {
    ship: Arc<Ship>,
    how: ([f32; 2], View, model::Paint, usize, [usize; 2]),
    pic: Pic,
    shown: Shown,
    /// Frame that used it last.
    used: u64,
}

/// Drawn by the processor, or by the graphics card.
enum Pic {
    Soft(TextureHandle),
    Card(gpu::Canvas),
}

/// Where the streaks of a quantum jump end: at a round rim (the dial of the Switch panel, a ring of shields),
/// or they fade towards the edges of the free space (the user's wish: a circle in an empty tile looked made up).
#[derive(Clone, Copy)]
pub enum Reach {
    Ring(f32),
    Rect(Rect),
}

/// Streaks of light that rush past a ship in quantum travel (picked by the user on 2026-12-31 from four drafts).
/// They come out of the point it flies towards, `ahead` of its middle `c`, so it looks as if it flew through
/// them (the user's wish); each fills its own way from there to where they end. `k`: how far it is into the jump.
fn streaks(p: &Painter, c: Pos2, ahead: Vec2, reach: Reach, k: f32, col: Color32) {
    let now = p.ctx().input(|i| i.time);
    let chance = |i: usize, n: f32| ((i as f32 * 127.1 + n * 311.7).sin() * 43758.547).rem_euclid(1.0);
    // the point they come from stays well inside, however far ahead the ship looks; at an edge they fade over `soft`
    let (o, soft) = match reach {
        Reach::Ring(r) => (c + ahead * (0.5 * r / ahead.length().max(0.5 * r)), 0.0),
        Reach::Rect(r) => (r.shrink2(r.size() * 0.15).clamp(c + ahead), 0.15 * r.size().min_elem()),
    };
    // how far a point is from where they end, and how far it is to there from their point
    let room = |at: Pos2| match reach {
        Reach::Ring(r) => r - at.distance(c),
        Reach::Rect(r) => -r.signed_distance_to_pos(at),
    };
    let way = |dir: Vec2| match reach {
        Reach::Ring(r) => {
            let b = dir.dot(o - c);
            -b + (b * b - (o - c).length_sq() + r * r).max(0.0).sqrt()
        }
        Reach::Rect(r) => {
            let to = |d: f32, o: f32, min: f32, max: f32| if d > 0.0 { (max - o) / d } else if d < 0.0 { (min - o) / d } else { f32::INFINITY };
            to(dir.x, o.x, r.left(), r.right()).min(to(dir.y, o.y, r.top(), r.bottom()))
        }
    };
    let p = &match reach {
        Reach::Ring(_) => p.clone(),
        Reach::Rect(r) => p.with_clip_rect(r.intersect(p.clip_rect())),
    };
    // a little haze drifts out with them (the user's wish): soft clouds that come and go
    for i in 0..6 {
        let u = (chance(i, 5.0) as f64 + now * (0.05 + 0.04 * chance(i, 6.0)) as f64).fract() as f32;
        let dir = Vec2::angled(chance(i, 4.0) * std::f32::consts::TAU);
        let at = o + dir * way(dir) * (0.1 + 0.5 * u);
        let size = (way(dir) * (0.3 + 0.25 * u)).min(room(at));
        if size > 0.0 {
            shine(p, at, size, col.gamma_multiply(0.14 * k * (u * std::f32::consts::PI).sin()));
        }
    }
    for i in 0..STREAKS {
        // each one again and again, faster and longer the further out it has come
        let u = (chance(i, 3.0) as f64 + now * (0.25 + 0.5 * chance(i, 2.0)) as f64).fract() as f32;
        let dir = Vec2::angled(chance(i, 1.0) * std::f32::consts::TAU);
        let far = way(dir);
        let from = far * (0.08 + 1.5 * u.powf(1.7));
        let to = from + far * (0.012 + 0.6 * u * u * k);
        // a rim cuts it off, an edge lets it fade
        let (to, fade) = if soft > 0.0 { (to, (room(o + dir * to) / soft).clamp(0.0, 1.0)) } else { (to.min(far), 1.0) };
        if to > from && fade > 0.0 {
            let (mid, width, col) = ((from + to) / 2.0, 0.7 + 1.8 * u, col.gamma_multiply(k * fade * (u * 1.8).min(1.0)));
            // its tail fades
            p.line_segment([o + dir * from, o + dir * mid], Stroke::new(width, col.gamma_multiply(0.4)));
            p.line_segment([o + dir * mid, o + dir * to], Stroke::new(width, col));
        }
    }
    // a flash on the way in and on the way out
    let flash = col.gamma_multiply(1.2 * k * (1.0 - k));
    match reach {
        Reach::Ring(r) => drop(p.circle_filled(c, r, flash)),
        Reach::Rect(_) => shine(p, c, room(c), flash.gamma_multiply(2.0)),
    }
    crate::paint::scrolling(p);
}

/// So many at once: a quarter of them or more is beyond the reach at any time.
const STREAKS: usize = 110;

/// The player's ship in 3D, as large as fits into `r`, and where in it something is. Without a model of
/// it `outline` paints instead. `rush`: in quantum travel this picture shows the ship from behind (`CHASE`), with
/// streaks in this colour; `None` for a drawing that explains something.
pub fn craft(p: &Painter, r: Rect, d: &Data, paint: model::Paint, view: View, rush: Option<(Color32, Reach)>, outline: impl FnOnce()) -> Option<(Rect, Shown)> {
    let Some(model::Now { ship, out, tilt, down, jump, behind }) = d.craft() else {
        outline();
        return None;
    };
    // while its gear is out the eye looks straight at the ship. Only an eye behind it goes up for a ship that
    // stands up then (`model::landed`): one beside it stays where it is
    let to = if down > view.pitch && view.turn != 0.0 { view.pitch } else { down };
    let mut view = View { pitch: view.pitch + (to - view.pitch) * ease(tilt), ..view };
    let behind = if rush.is_some() { behind } else { 0.0 };
    if let Some((col, reach)) = rush.filter(|_| jump > 0.0) {
        let k = ease(behind);
        view = View { turn: view.turn * (1.0 - k), pitch: view.pitch + (CHASE.pitch - view.pitch) * k };
        // where the ship flies to, as an eye with a lens sees it: right above its middle from behind, far up from
        // above, where the streaks then run down past it
        let ((st, ct), (sp, cp)) = (view.turn.sin_cos(), view.pitch.sin_cos());
        let ahead = vec2(st, -ct * sp) * (1.3 * r.width().max(r.height()) / (ct * cp).max(0.05));
        streaks(p, r.center(), ahead, reach, jump, col);
    }
    let ppp = p.ctx().pixels_per_point();
    // more would be finer than the model
    let size = r.size() * (ppp.min(900.0 / r.width().max(r.height()).max(1.0)));
    if size.min_elem() < 4.0 {
        return None;
    }
    let fine = if !gpu::ready() && (out.iter().any(|o| o.fract() != 0.0) || tilt.fract() != 0.0 || behind.fract() != 0.0) { 1 } else { model::FINE };
    let how = (out, view, paint, fine, [size.x.round() as usize, size.y.round() as usize]);
    let now = p.ctx().cumulative_pass_nr();
    let all = p.ctx().data_mut(|m| Arc::clone(m.get_temp_mut_or_default::<Arc<Mutex<Vec<Drawn>>>>(Id::unique("ships"))));
    let mut all = all.lock().unwrap();
    all.retain(|o| o.used + 200 > now);
    let known = all.iter().position(|o| o.how == how && Arc::ptr_eq(&o.ship, &ship));
    let at = known.unwrap_or_else(|| {
        // while it moves every frame is another picture: they take turns in the same few textures. Of its own
        // size: two pictures of different sizes took each other's, and each was thrown away and made anew in
        // every frame (Glass cockpit with two panels, Manual always; measured on 2026-12-30)
        let old = all.iter().position(|o| o.used + 1 < now && o.how.4 == how.4).map(|i| all.swap_remove(i).pic);
        let (old, soft) = match old {
            Some(Pic::Card(canvas)) => (Some(canvas), None),
            Some(Pic::Soft(tex)) => (None, Some(tex)),
            None => (None, None),
        };
        let (pic, shown) = match gpu::draw(&ship, out, view, paint, how.4, old) {
            Some((canvas, shown)) => (Pic::Card(canvas), shown),
            None => {
                let (image, shown) = model::picture(&ship, out, view, paint, fine, how.4);
                let tex = match soft {
                    Some(mut tex) => {
                        tex.set(image, TextureOptions::LINEAR);
                        tex
                    }
                    None => p.ctx().load_texture("ship", image, TextureOptions::LINEAR),
                };
                (Pic::Soft(tex), shown)
            }
        };
        all.push(Drawn { ship, how, pic, shown, used: now });
        all.len() - 1
    });
    let o = &mut all[at];
    o.used = now;
    let id = match &o.pic {
        Pic::Soft(tex) => tex.id(),
        Pic::Card(canvas) => canvas.id,
    };
    p.image(id, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    Some((r, o.shown))
}

/// Where the ship's engines or guns are in its picture: on the left and on the right.
pub fn sides((r, shown): (Rect, Shown), of: &[model::Point]) -> Option<[Pos2; 2]> {
    Some(shown.sides(of)?.map(|[x, y]| r.lerp_inside(vec2(x, y))))
}

/// Where a line may end; not at a no-break space.
const BREAKS: [char; 2] = [' ', '\n'];

/// `text` as large as fits into `area`, up to `size`, wrapped at words but never inside one.
/// Readings (anything with a digit) stay on one line: "36.8 / °C" reads badly.
pub fn words(p: &Painter, text: &str, size: f32, area: Vec2, font_of: fn(f32) -> FontId, col: Color32) -> Arc<Galley> {
    wrapped(p, text, size, area, font_of, col, false)
}

/// Like `words`, but paints with `pos.x` as its middle.
pub fn words_mid(p: &Painter, text: &str, size: f32, area: Vec2, font_of: fn(f32) -> FontId, col: Color32) -> Arc<Galley> {
    wrapped(p, text, size, area, font_of, col, true)
}

fn wrapped(p: &Painter, text: &str, size: f32, area: Vec2, font_of: fn(f32) -> FontId, col: Color32, mid: bool) -> Arc<Galley> {
    let mut s = size;
    if !mid && text.chars().any(|c| c.is_ascii_digit()) && text.len() < 14 {
        let w = width(p, text, s, font_of);
        return p.layout_no_wrap(text.to_owned(), font_of((s * (area.x / w).min(1.0)).max(6.0)), col);
    }
    loop {
        let longest = text.split(BREAKS).map(|w| width(p, w, s, font_of)).fold(0.0, f32::max);
        let mut job = LayoutJob::simple(text.to_owned(), font_of(s), col, area.x);
        job.halign = if mid { Align::Center } else { Align::Min };
        let mut g = p.layout_job(job.clone());
        if g.rows.len() > 1 {
            // lines of one name stand closer than the font's own spacing
            job.sections[0].format.line_height = Some(s * 1.15);
            g = p.layout_job(job);
        }
        if longest <= area.x && g.size().y <= area.y || s <= MIN_TEXT {
            return g;
        }
        s = (s * 0.92).max(MIN_TEXT);
    }
}

/// Text standing on a baseline: `x` is its left end for `align` -1, its middle for 0, its right
/// end for 1. Shrinks to `width`. Returns what it covers, from the top of the capitals down to `base`.
#[allow(clippy::too_many_arguments)]
pub fn based(p: &Painter, x: f32, base: f32, align: i8, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId, col: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_owned(), font_of(fitted(p, text, size, width, font_of)), col);
    let w = g.size().x;
    let left = x - w * (align as f32 + 1.0) / 2.0;
    let Some((line, glyph)) = g.rows.first().and_then(|r| Some((r.pos.y, r.row.glyphs.first()?))) else { return Rect::from_min_size(pos2(x, base), Vec2::ZERO) };
    let line = line + glyph.pos.y;
    let cap = glyph.font_ascent * 0.72;
    p.galley(pos2(left, base - line), g, col);
    Rect::from_min_max(pos2(left, base - cap), pos2(left + w, base))
}

/// Words stacked with little space between the lines (`lead` times the type size), as large as they
/// fit into `area`, in the display font. Returns the lines and their size, for `based`.
pub fn stacked(p: &Painter, text: &str, size: f32, area: Vec2, lead: f32) -> (Vec<String>, f32) {
    let wide = |t: &str, s: f32| width(p, t, s, display);
    let mut s = size;
    loop {
        let mut rows: Vec<String> = Vec::new();
        for word in text.split(BREAKS).filter(|w| !w.is_empty()) {
            match rows.last_mut() {
                Some(row) if wide(&format!("{row} {word}"), s) <= area.x => *row = format!("{row} {word}"),
                _ => rows.push(word.to_owned()),
            }
        }
        let fits = rows.len() as f32 * lead * s <= area.y && rows.iter().all(|r| wide(r, s) <= area.x);
        if fits || s <= MIN_TEXT {
            return (rows, s);
        }
        s = (s * 0.94).max(MIN_TEXT);
    }
}

/// Vertical gradient through `stops` (position 0..1 and colour) in a rounded rect.
pub fn gradient(p: &Painter, r: Rect, rad: f32, stops: &[(f32, Color32)]) {
    tapered(p, r, rad, (0.0, 0.0), stops);
}

/// Like `gradient`, but narrower at the top and bottom by `taper` on each side: the end further away.
pub fn tapered(p: &Painter, r: Rect, rad: f32, taper: (f32, f32), stops: &[(f32, Color32)]) {
    let rad = rad.min(r.height() / 2.0).min(r.width() / 2.0);
    let mut rows: Vec<f32> = stops.iter().map(|s| r.top() + s.0 * r.height()).collect();
    if rad > 0.5 {
        for k in 0..=6 {
            let dy = rad * (1.0 - (k as f32 / 6.0 * std::f32::consts::FRAC_PI_2).cos());
            rows.extend([r.top() + dy, r.bottom() - dy]);
        }
    }
    rows.sort_by(f32::total_cmp);
    let color = |y: f32| {
        let k = (y - r.top()) / r.height().max(1.0);
        let i = stops.iter().position(|s| s.0 >= k).unwrap_or(stops.len() - 1);
        let (a, b) = (stops[i.saturating_sub(1)], stops[i]);
        a.1.lerp_to_gamma(b.1, ((k - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0))
    };
    let mut mesh = Mesh::default();
    for (k, y) in rows.into_iter().enumerate() {
        let edge = (y - r.top()).min(r.bottom() - y);
        let inset = if edge < rad { rad - (rad * rad - (rad - edge).powi(2)).max(0.0).sqrt() } else { 0.0 };
        let inset = inset + taper.0 + (taper.1 - taper.0) * (y - r.top()) / r.height().max(1.0);
        mesh.colored_vertex(pos2(r.left() + inset, y), color(y));
        mesh.colored_vertex(pos2(r.right() - inset, y), color(y));
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Slanted stripes over `r`, `w` wide with gaps of the same width, moving with `shift` 0..1.
pub fn stripes(p: &Painter, r: Rect, w: f32, col: Color32, shift: f32) {
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    let lean = r.height() * 0.5;
    let mut x = r.left() - lean - 2.0 * w + shift * 2.0 * w;
    while x < r.right() {
        let pts = vec![pos2(x + lean, r.top()), pos2(x + lean + w, r.top()), pos2(x + w, r.bottom()), pos2(x, r.bottom())];
        p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        x += 2.0 * w;
    }
}

/// The part of a tile a long press has filled so far; `pts` is the tile's outline.
pub fn hold_fill(p: &Painter, pts: &[Pos2], t: &TileView, th: &Theme) {
    let Some(k) = t.hold else { return };
    let part = left_of(pts, t.rect.left() + t.rect.width() * k);
    if part.len() > 2 {
        p.add(Shape::convex_polygon(part, if k < 1.0 { th.warn } else { th.accent }.gamma_multiply(0.4), Stroke::NONE));
    }
}

/// Colours of a key's contents.
pub struct Ink {
    pub label: Color32,
    pub value: Color32,
    pub icon: Color32,
    pub glow: Color32,
}

/// Contents of a key in `r`: a small name over the strong value (or only the strong name) on the
/// left, the icon on the right. A plain button that is tall or narrow stands the icon over its name.
/// `small` and `big` are type sizes; both shrink together when `r` is low.
pub fn key(p: &Painter, t: &TileView, r: Rect, ink: &Ink, small: f32, big: f32, th: &Theme) {
    let has_icon = t.icon.is_some() && ink.icon != Color32::TRANSPARENT;
    let side = if t.ring.is_some() {
        (r.height() * 0.9).min(r.width() * 0.4)
    } else {
        let plain = (big * 1.55).min(r.height()).min(44.0);
        // a figure takes what room there is; it stands beside its words wherever a plain icon would
        if t.figure() { (r.width() - big * 3.2 - 1.0).min(r.height()).min(64.0).max(plain) } else { plain }
    };
    // narrow keys do without the icon rather than without a readable name
    let pic = has_icon && r.width() > side + big * 3.2;
    // a figure stands over the words then, like the icon of a button
    let stands = t.figure() && t.look == Look::Value && has_icon && !pic && r.height() > 44.0;
    if t.look == Look::Button || stands {
        let (label, col) = if stands { (format!("{}: {}", th.label(&t.label), th.word(&t.value)), ink.value) } else { button_text(t, ink, th) };
        if has_icon && r.height() > 44.0 && (!pic || r.height() > 96.0) {
            let size = if pic { big } else { big * 0.72 };
            let name = |high| words_mid(p, &label, size, vec2(r.width(), high), display, col);
            // one line below a figure, so it gets the height
            let mut g = name(size * if t.figure() { 1.7 } else { 2.6 });
            // an emote is told by its figure: a name in two lines must not squeeze it out
            if t.action.is_some_and(is_emote) && g.rows.len() > 1 && g.size().y > r.height() * 0.6 {
                g = name(r.height() * 0.45);
            }
            let side = (r.height() - g.size().y - 6.0).min(r.width() * 0.8).min(r.height() * 0.5).max(14.0);
            let foot = r.center().y + (side - 6.0 - g.size().y) / 2.0;
            // a figure grows upwards only: its words stay in line with those of the keys beside it
            let side = if t.figure() { (foot - r.top()).min(r.width() * 0.8).max(side) } else { side };
            let at = Rect::from_center_size(pos2(r.center().x, foot - side / 2.0), vec2(side, side));
            t.paint_icon(p, at, 0.06, ink.icon, ink.glow);
            p.galley(pos2(r.center().x, foot + 6.0), g, col);
            return;
        }
        let text = icon_right(p, t, r, side, pic, ink);
        let g = words(p, &label, big, text.size(), display, col);
        p.galley(pos2(text.left(), text.center().y - g.size().y / 2.0), g, col);
        return;
    }
    // nor without a readable name over the value ("Power plant" in the middle of the Glass cockpit's ship)
    let pic = pic && fitted(p, &th.label(&t.label), small, r.width() - side - 8.0, font) >= MIN_TEXT;
    let text = icon_right(p, t, r, side, pic, ink);
    let mut lines = t.value.split('\n');
    let first = lines.next().unwrap_or_default();
    let first = if t.word { th.word(first) } else { first.to_owned() };
    let mut more: Vec<&str> = lines.collect();
    // how much height a line takes differs a lot from font to font
    let high = |f: FontId| p.layout_no_wrap("X".into(), f, ink.value).size().y;
    // too low for three lines: the detail moves up beside the name, so the type keeps its size
    let mut detail = None;
    if more.len() == 1 && high(font(small)) * 2.0 + high(display(big)) > text.height() {
        let wide = |s: &str| p.layout_no_wrap(s.to_owned(), font(small), ink.label).size().x;
        if wide(&th.label(&t.label)) + 12.0 + wide(more[0]) <= text.width() {
            detail = more.pop();
        }
    }
    let need = high(font(small)) * (1 + more.len()) as f32 + high(display(big));
    let k = (text.height() / need).min(1.0);
    let (small, big) = ((small * k).max(MIN_TEXT), (big * k).max(MIN_TEXT));
    let step = high(font(small));
    let room = (text.height() - step * (1 + more.len()) as f32).max(high(display(big)));
    // a new state fades in
    let col = ink.value.gamma_multiply(0.2 + 0.8 * ease(t.since / 0.3));
    let g = words(p, &first, big, vec2(text.width(), room), display, col);
    let mut y = text.center().y - (g.size().y + step * (1 + more.len()) as f32) / 2.0;
    text_in(p, pos2(text.left(), y), Align2::LEFT_TOP, &th.label(&t.label), small, text.width(), font, ink.label);
    if let Some(detail) = detail {
        text_in(p, pos2(text.right(), y), Align2::RIGHT_TOP, detail, small, text.width(), font, ink.label);
    }
    y += step;
    let h = g.size().y;
    p.galley(pos2(text.left(), y), g, col);
    y += h;
    for line in more {
        text_in(p, pos2(text.left(), y), Align2::LEFT_TOP, line, small, text.width(), font, ink.label);
        y += step;
    }
}

/// A tile's share of something as a bar along its lower edge.
pub fn level(p: &Painter, t: &TileView, col: Color32) {
    let Some(v) = t.level else { return };
    let r = Rect::from_min_max(pos2(t.rect.left() + 12.0, t.rect.bottom() - 13.0), t.rect.max - vec2(12.0, 9.0));
    p.rect_filled(r, 1.0, col.gamma_multiply(0.22));
    p.rect_filled(r.with_max_x(r.left() + r.width() * v), 1.0, col);
}

/// How much larger than normal a key's type may be. A state fills a tall key better than a name with its icon.
pub fn key_scale(t: &TileView) -> f32 {
    let most = if t.look == Look::Button { 1.3 } else { (t.rect.width() / 130.0).clamp(1.3, 1.9) };
    (t.rect.height() / 73.0).clamp(0.85, most)
}

/// What stands on a plain button: its name, or for a moment what the press does.
pub fn button_text(t: &TileView, ink: &Ink, th: &Theme) -> (String, Color32) {
    match &t.note {
        Some((text, tone)) => (th.word(text), if *tone == Tone::Text { ink.value } else { on_ground(th.tone(*tone), ink.value) }),
        None => (th.label(&t.label), ink.value),
    }
}

/// The icon at the right edge if it fits; returns the room left for text.
fn icon_right(p: &Painter, t: &TileView, r: Rect, side: f32, pic: bool, ink: &Ink) -> Rect {
    if !pic {
        return r;
    }
    t.paint_icon(p, Rect::from_center_size(pos2(r.right() - side / 2.0, r.center().y), vec2(side, side)), 0.06, ink.icon, ink.glow);
    Rect::from_min_max(r.min, pos2(r.right() - side - 8.0, r.bottom()))
}

/// `tone` where `ink` is light; on a light key the dark ink says it better than a pale yellow.
fn on_ground(tone: Color32, ink: Color32) -> Color32 {
    if crate::theme::luminance(ink) > 0.35 { tone } else { ink }
}

/// Axles of the ground vehicle along its length (nose at -50, tail at 46), and its wheels' radius.
pub const AXLES: [f32; 3] = [-31.0, 9.0, 34.0];
pub const WHEEL: f32 = 12.0;

/// Right half of its hull from above, nose up (own drawing).
const ROVER: [[f32; 2]; 11] = [
    [5.0, -50.0], [9.0, -44.0], [11.0, -30.0], [17.0, -18.0], [19.0, -6.0], [15.0, 2.0], [15.0, 10.0], [19.0, 16.0], [19.0, 37.0], [14.0, 45.0],
    [8.0, 46.0],
];

/// Length of the ship's outline in its grid units: a rover that stands in for it is as long.
pub const SHIP_LEN: f32 = 46.0;

/// The ground vehicle from above: around a middle, this long, its nose towards a unit vector, with
/// the colours of hull and windows and the pen for its lines.
pub fn vehicle(d: &Data) -> fn(&Painter, Pos2, f32, Vec2, Color32, Color32, Stroke) {
    if d.hovers() { bike } else { rover }
}

/// An armoured rover on six wheels.
fn rover(p: &Painter, c: Pos2, s: f32, ahead: Vec2, fill: Color32, glass: Color32, edge: Stroke) {
    let k = s / 100.0;
    let thin = Stroke::new(edge.width * 0.65, edge.color);
    let at = |x: f32, y: f32| c + (vec2(-ahead.y, ahead.x) * x - ahead * y) * k;
    let both = |a: [f32; 2], b: [f32; 2], line: Stroke| {
        for side in [-1.0, 1.0] {
            p.line_segment([at(a[0] * side, a[1]), at(b[0] * side, b[1])], line);
        }
    };
    let plates = |pts: &[[f32; 2]], fill: Color32, line: Stroke| {
        for side in [-1.0, 1.0] {
            p.add(Shape::convex_polygon(pts.iter().map(|[x, y]| at(x * side, *y)).collect(), fill, line));
        }
    };
    // axles, wheels with their tread, armour over the wheels
    for y in AXLES {
        both([12.0, y - 3.5], [26.0, y - 2.0], edge);
        both([12.0, y + 3.5], [26.0, y + 2.0], edge);
        let (x0, x1, y0, y1, cut) = (24.0, 37.0, y - WHEEL, y + WHEEL, 3.0);
        plates(&[[x0 + cut, y0], [x1 - cut, y0], [x1, y0 + cut], [x1, y1 - cut], [x1 - cut, y1], [x0 + cut, y1], [x0, y1 - cut], [x0, y0 + cut]], fill, edge);
        for n in 1..6 {
            let y = y0 + n as f32 * (y1 - y0) / 6.0;
            both([31.0, y - 1.6], [x1, y + 1.0], thin);
        }
    }
    plates(&[[21.0, -40.0], [29.0, -45.0], [33.0, -39.0], [33.0, -25.0], [28.0, -17.0], [21.0, -20.0]], fill, edge);
    plates(&[[21.0, 0.0], [28.0, -5.0], [33.0, 2.0], [33.0, 38.0], [27.0, 47.0], [21.0, 42.0]], fill, edge);
    both([26.0, -37.0], [26.0, -23.0], thin);
    both([26.0, 3.0], [26.0, 39.0], thin);
    // nozzles, lamp housings
    plates(&[[6.0, 44.0], [13.0, 44.0], [12.0, 51.0], [7.0, 51.0]], fill, edge);
    plates(&[[8.0, -51.0], [15.0, -46.0], [16.0, -37.0], [11.0, -33.0]], fill, edge);
    hull(p, &ROVER, at, fill, edge);
    // visor, plates of the hull, lamps
    plates(&[[0.0, -37.0], [2.5, -37.0], [7.0, -28.0], [10.0, -15.0], [6.5, -7.0], [0.0, -10.0]], glass, thin);
    both([5.0, -50.0], [2.5, -37.0], thin);
    both([10.0, -15.0], [18.2, -11.0], thin);
    both([6.5, -7.0], [15.0, 2.0], thin);
    both([10.5, -48.0], [14.0, -45.3], Stroke::new(edge.width * 1.7, edge.color));
    // hatch, engines with their cooling slots
    p.add(Shape::closed_line((0..6).map(|n| at(0.0, 4.0) + Vec2::angled(n as f32 / 6.0 * std::f32::consts::TAU) * 5.0 * k).collect(), thin));
    plates(&[[4.0, 18.0], [7.0, 14.0], [13.0, 14.0], [15.5, 19.0], [15.5, 36.0], [12.0, 41.0], [6.0, 41.0], [4.0, 37.0]], fill, thin);
    for n in 0..5 {
        let y = 21.0 + 3.6 * n as f32;
        both([6.5, y + 1.2], [13.0, y - 1.2], thin);
    }
}

/// Right half of the bike's hull from above, nose up (own drawing).
const BIKE: [[f32; 2]; 10] = [
    [2.0, -43.0], [5.0, -36.0], [6.0, -22.0], [9.0, -10.0], [7.0, 1.0], [6.0, 12.0], [10.0, 20.0], [12.0, 29.0], [11.0, 40.0], [6.0, 46.0],
];

/// A hover bike: a slim hull with a saddle, carried by two blades in front and two pods behind.
fn bike(p: &Painter, c: Pos2, s: f32, ahead: Vec2, fill: Color32, glass: Color32, edge: Stroke) {
    let k = s / 100.0;
    let thin = Stroke::new(edge.width * 0.65, edge.color);
    let at = |x: f32, y: f32| c + (vec2(-ahead.y, ahead.x) * x - ahead * y) * k;
    let both = |a: [f32; 2], b: [f32; 2], line: Stroke| {
        for side in [-1.0, 1.0] {
            p.line_segment([at(a[0] * side, a[1]), at(b[0] * side, b[1])], line);
        }
    };
    let plates = |pts: &[[f32; 2]], fill: Color32, line: Stroke| {
        for side in [-1.0, 1.0] {
            p.add(Shape::convex_polygon(pts.iter().map(|[x, y]| at(x * side, *y)).collect(), fill, line));
        }
    };
    // struts, then blades and pods with their lifting fields
    for (y, out) in [(-33.0, 12.0), (-21.0, 12.0), (24.0, 15.0), (36.0, 15.0)] {
        both([4.0, y - 1.5], [out, y - 1.5], edge);
        both([4.0, y + 1.5], [out, y + 1.5], edge);
    }
    plates(&[[10.0, -44.0], [13.0, -51.0], [17.0, -48.0], [21.0, -36.0], [21.0, -18.0], [16.0, -12.0], [10.0, -16.0]], fill, edge);
    plates(&[[13.0, -40.0], [15.0, -43.0], [17.5, -35.0], [17.5, -20.0], [15.0, -17.0], [13.0, -19.0]], glass, thin);
    plates(&[[14.0, 18.0], [18.0, 14.0], [24.0, 20.0], [24.0, 38.0], [19.0, 45.0], [14.0, 41.0]], fill, edge);
    plates(&[[17.0, 22.0], [21.0, 22.0], [21.0, 37.0], [19.0, 40.0], [17.0, 38.0]], glass, thin);
    // nozzles, foot rests
    plates(&[[3.0, 43.0], [9.0, 43.0], [8.0, 51.0], [4.0, 51.0]], fill, edge);
    both([6.0, 7.0], [12.0, 9.0], edge);
    hull(p, &BIKE, at, fill, edge);
    // windscreen, bonnet, handlebar with its grips
    plates(&[[0.0, -29.0], [2.5, -29.0], [5.5, -18.0], [4.0, -13.0], [0.0, -14.5]], glass, thin);
    both([2.0, -43.0], [2.5, -29.0], thin);
    both([0.0, -11.0], [9.0, -13.0], edge);
    both([9.0, -13.0], [14.5, -9.0], Stroke::new(edge.width * 1.7, edge.color));
    // saddle, engine cover with its slots
    plates(&[[0.0, -7.0], [3.0, -6.0], [4.0, 2.0], [3.0, 15.0], [0.0, 17.0]], fill, thin);
    both([0.0, 3.0], [3.9, 3.0], thin);
    both([3.0, 21.0], [7.0, 25.0], thin);
    both([7.0, 25.0], [7.0, 40.0], thin);
    for n in 0..4 {
        let y = 27.0 + 3.6 * n as f32;
        both([0.0, y - 1.2], [4.5, y + 1.2], thin);
    }
}

/// Fills and outlines a hull from its right half. It is not convex, so it is filled in slices.
fn hull(p: &Painter, half: &[[f32; 2]], at: impl Fn(f32, f32) -> Pos2, fill: Color32, edge: Stroke) {
    let mut body = Mesh::default();
    for [x, y] in half {
        body.colored_vertex(at(-x, *y), fill);
        body.colored_vertex(at(*x, *y), fill);
    }
    for i in (0..2 * half.len() as u32 - 2).step_by(2) {
        body.add_triangle(i, i + 1, i + 2);
        body.add_triangle(i + 1, i + 2, i + 3);
    }
    p.add(Shape::mesh(body));
    let outline = half.iter().map(|[x, y]| at(*x, *y)).chain(half.iter().rev().map(|[x, y]| at(-x, *y))).collect();
    p.add(Shape::closed_line(outline, edge));
}

/// Curve that fades out to the left, for a trace that runs from right to left.
pub fn trace(p: &Painter, pts: Vec<Pos2>, width: f32, col: Color32) {
    let fade = move |r: Rect, at: Pos2| col.gamma_multiply(0.12 + 0.88 * ((at.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    p.add(Shape::Path(PathShape { points: pts, closed: false, fill: Color32::TRANSPARENT, stroke: PathStroke::new_uv(width, fade) }));
}

// ---- missile and hit ----

/// Colours of a missile and of a hit. Where the maker's own colour is red (`Theme::off`), red would
/// not stand out: there it is yellow and white.
pub fn danger(th: &Theme, red: Color32, yellow: Color32) -> (Color32, Color32) {
    if th.off.g() > th.off.r() / 2 { (yellow, Color32::WHITE) } else { (red, yellow) }
}

/// Calm beat of a warning, once a second; never dark, so it is no flicker.
pub fn beat(now: f64) -> f32 {
    0.78 + 0.22 * (now * std::f64::consts::TAU).cos() as f32
}

/// The band's room for the word, and on the right that for the countermeasures: they need the
/// height `min_h` to be readable, otherwise they are left out.
pub fn alarm_parts(r: Rect, a: &Alarm, min_h: f32) -> (Rect, Option<Rect>) {
    if a.counters.is_empty() || r.width() < 420.0 || r.height() < min_h {
        return (r, None);
    }
    let x = r.right() - (r.width() * 0.14).clamp(134.0, 180.0);
    (Rect::from_min_max(r.min, pos2(x, r.bottom())), Some(Rect::from_min_max(pos2(x, r.top()), r.max)))
}

/// Room for the word in the middle of the whole band `r`, for a skin that draws no border between
/// word and countermeasures: there the word has to stand in the middle of the window.
pub fn alarm_middle(r: Rect, main: Rect) -> Rect {
    r.shrink2(vec2(r.right() - main.right(), 0.0))
}

/// The alarm's word in the middle of `r`, with arrows running towards it from both sides. With a
/// hint it is the helmet's: that stands above the word, the hint below.
pub fn call(p: &Painter, r: Rect, a: &Alarm, size: f32, col: Color32) {
    // where it is tight, rather a larger word than more arrows
    let helmet = !a.hint.is_empty();
    let share = if helmet || r.width() < 400.0 { 0.62 } else { 0.52 };
    let size = fitted(p, a.word, if helmet { size.min(r.height() * 0.24) } else { size }, r.width() * share, display);
    // helmet, word and hint together stand in the middle
    let r = if helmet { r.translate(vec2(0.0, size * 0.45)) } else { r };
    let half = p.text(r.center(), Align2::CENTER_CENTER, a.word, display(size), col).width() / 2.0;
    if helmet {
        let at = Rect::from_center_size(r.center() - vec2(0.0, size * 1.3), Vec2::splat((size * 1.5).round()));
        icon(p, icons::helmet(), at.size(), at, col);
        text_in(p, r.center() + vec2(0.0, size * 0.9), Align2::CENTER_CENTER, a.hint, size * 0.45, r.width() * 0.86, display, col);
    }
    let h = size * 0.56;
    let (w, step, near) = (h * 0.3, h * 0.58, half + size * 0.4);
    let n = ((r.width() / 2.0 - near - h * 0.7) / step).floor().clamp(0.0, 4.0) as usize;
    // the clip cuts the ends level
    let p = p.with_clip_rect(Rect::from_center_size(r.center(), vec2(r.width(), h)).intersect(p.clip_rect()));
    for side in [-1.0, 1.0] {
        for k in 0..n {
            let tip = pos2(r.center().x + side * (near + k as f32 * step), r.center().y);
            // the light runs inwards
            let dim = (a.now * 1.2 + k as f64 * 0.22).fract() as f32;
            let arm = |up: f32| tip + vec2(side * h * 0.56, up * h * 0.7);
            p.add(Shape::line(vec![arm(-1.0), tip, arm(1.0)], Stroke::new(w, col.gamma_multiply(1.0 - 0.7 * dim))));
        }
    }
}

/// Countermeasures left, one below the other; returns where each row's gap between name and number is.
pub fn rounds(p: &Painter, r: Rect, a: &Alarm, size: f32, name: Color32, number: Color32, th: &Theme, font_of: fn(f32) -> FontId) -> Vec<Rect> {
    let n = a.counters.len().max(1) as f32;
    let row = (r.height() / n).min(size * 1.35);
    let names: Vec<String> = a.counters.iter().map(|c| th.label(tr(c.0))).collect();
    // one size for all rows
    let size = a.counters.iter().zip(&names).map(|(c, name)| fitted(p, &format!("{name}  {}", c.1), size.min(row / 1.2), r.width(), font_of)).fold(size, f32::min);
    let top = r.center().y - row * n / 2.0;
    let row_at = |k: usize| top + row * (k as f32 + 0.5);
    a.counters
        .iter()
        .zip(names)
        .enumerate()
        .map(|(k, ((_, left), what))| {
            let y = row_at(k);
            let count = p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, left, font_of(size), number);
            let what = p.text(pos2(r.left(), y), Align2::LEFT_CENTER, what, font_of(size), name);
            Rect::from_min_max(pos2(what.right(), y - size / 2.0), pos2(count.left(), y + size / 2.0))
        })
        .collect()
}

/// Light that falls inwards from the edges of `r`.
pub fn edge_glow(p: &Painter, r: Rect, w: f32, col: Color32) {
    let inner = r.shrink(w);
    let (o, i) = ([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()]);
    let mut mesh = Mesh::default();
    for k in 0..4 {
        mesh.colored_vertex(o[k], col);
        mesh.colored_vertex(i[k], Color32::TRANSPARENT);
    }
    for k in 0..4u32 {
        let (a, b) = (2 * k, 2 * ((k + 1) % 4));
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b, b + 1);
    }
    p.add(Shape::mesh(mesh));
}

/// The four strips along the edges of `r`.
pub fn rim(r: Rect, w: f32) -> [Rect; 4] {
    let (l, t, b) = (r.left(), r.top(), r.bottom());
    [
        Rect::from_min_max(r.min, pos2(r.right(), t + w)),
        Rect::from_min_max(pos2(l, b - w), r.max),
        Rect::from_min_max(pos2(l, t + w), pos2(l + w, b - w)),
        Rect::from_min_max(pos2(r.right() - w, t + w), pos2(r.right(), b - w)),
    ]
}

/// Full names of the systems the power reading abbreviates.
pub fn system(name: &'static str) -> &'static str {
    match name {
        "Life" => "Life support",
        "Grav" => "Gravity",
        n => n,
    }
}

/// Name of a system as `write` puts it, the short one where the full one would have to shrink a lot.
pub fn system_in(p: &Painter, name: &'static str, size: f32, width: f32, font_of: fn(f32) -> FontId, write: impl Fn(&str) -> String) -> String {
    let full = write(tr(system(name)));
    if fitted(p, &full, size, width, font_of) < size * 0.85 { write(tr(name)) } else { full }
}

pub const LAMP_ROW: &[(&str, usize)] = &[("Warnings", 1)];

/// A beam that turns around `c`, brightest at its front edge at `deg`.
fn beam(p: &Painter, c: Pos2, rad: f32, deg: f32, col: Color32) {
    const N: u32 = 24;
    let mut mesh = Mesh::default();
    for k in 0..=N {
        let part = k as f32 / N as f32;
        let col = col.gamma_multiply(0.45 * part);
        mesh.colored_vertex(c, col);
        mesh.colored_vertex(c + Vec2::angled((deg - 60.0 * (1.0 - part)).to_radians()) * rad, col);
        if k > 0 {
            mesh.add_triangle(2 * k - 2, 2 * k - 1, 2 * k + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The beam of `Skin::search`, once around in 4 s. Without it once the game is found.
pub fn search_beam(p: &Painter, c: Pos2, rad: f32, s: &Standby, col: Color32) {
    if s.searching {
        beam(p, c, rad, (s.now * 90.0 % 360.0) as f32, col);
    }
}

/// The player's ship on a scope that looks for the game; filled once it is found.
pub fn scope(p: &Painter, c: Pos2, rad: f32, s: &Standby, col: Color32, ground: Color32) {
    let thin = |a: f32| Stroke::new(1.0, col.gamma_multiply(a));
    p.circle_stroke(c, rad, Stroke::new(1.5, col.gamma_multiply(0.8)));
    p.circle_stroke(c, rad * 0.72, thin(0.45));
    p.circle_stroke(c, rad * 0.44, thin(0.45));
    for dir in [Vec2::X, Vec2::Y] {
        p.line_segment([c - dir * rad * 0.94, c + dir * rad * 0.94], thin(0.25));
    }
    for deg in (0..360).step_by(10) {
        let dir = Vec2::angled((deg as f32).to_radians());
        let len = if deg % 30 == 0 { 0.075 } else { 0.04 };
        p.line_segment([c + dir * rad, c + dir * rad * (1.0 - len)], Stroke::new(1.3, col.gamma_multiply(0.8)));
    }
    search_beam(p, c, rad, s, col);
    let k = rad * 0.0115;
    icon(p, icons::ship(false), Vec2::splat(256.0), ship_rect(c, k), if s.found { col } else { ground });
    p.add(Shape::closed_line(ship(c, k, false), Stroke::new(2.0, col)));
}

/// The start page as one column in the middle: picture, title, hint. Returns the place of the buttons.
pub fn standby(p: &Painter, r: Rect, s: &Standby, th: &Theme, picture: impl Fn(Rect)) -> Rect {
    let r = r.shrink2(vec2(16.0, 12.0));
    let w = r.width();
    let size = (w / 18.0).clamp(22.0, 38.0);
    let title = words_mid(p, s.title, size, vec2(w, size * 2.6), display, th.text);
    let hint = words_mid(p, s.hint, (w / 30.0).clamp(15.0, 19.0), vec2(w.min(620.0), 90.0), font, th.ink);
    let foot = if s.buttons.y > 0.0 { 22.0 + s.buttons.y } else { 0.0 };
    let h = title.size().y + 12.0 + hint.size().y + foot;
    let d = (r.height() - h - 22.0).min(w * 0.9).min(400.0);
    // too small a picture says nothing
    let d = if d < 90.0 { 0.0 } else { d };
    let mut y = r.center().y - (h + if d > 0.0 { d + 22.0 } else { 0.0 }) / 2.0;
    if d > 0.0 {
        picture(Rect::from_min_size(pos2(r.center().x - d / 2.0, y), Vec2::splat(d)));
        y += d + 22.0;
    }
    let x = r.center().x;
    let next = y + title.size().y + 12.0;
    p.galley(pos2(x, y), title, th.text);
    let below = next + hint.size().y + 22.0;
    p.galley(pos2(x, next), hint, th.ink);
    Rect::from_min_size(pos2(x - s.buttons.x / 2.0, below), s.buttons)
}

/// The keys of the pilot's page: rows of four, on a narrow page of three, all full.
pub fn pilot(low: bool, h: f32, max_h: f32) -> Block {
    if low {
        return keys(3, h, max_h, &[
            ("Landing gear", 1), ("Master", 2), ("Lights", 1), ("VTOL", 1), ("Ping", 1), ("Quantum", 2), ("Starmap", 1), ("mobiGlas", 1),
            ("Transformation", 1), ("ATC", 1), ("Docking", 1), ("Hail", 1), ("Flight Ready", 2),
        ]);
    }
    keys(4, h, max_h, &[
        ("Landing gear", 1), ("Master", 1), ("Lights", 1), ("VTOL", 1), ("Quantum", 1), ("Ping", 1), ("Starmap", 1), ("mobiGlas", 1),
        ("Transformation", 1), ("ATC", 1), ("Docking", 1), ("Hail", 1), ("Flight Ready", 1),
    ])
}

/// Which switches belong together on the flight control page.
pub fn ifcs(cols: usize, h: f32, max_h: f32) -> Vec<Block> {
    vec![
        group("Assistance", cols, h, max_h, &[("Coupling", 1), ("ESP", 1), ("G-Safe", 1), ("Stability", 1), ("Core", 1), ("Command", 1)]),
        group("Speed", cols, h, max_h, &[("Limiter", 1), ("Cruise", 1), ("Limit -", 1), ("Limit +", 1)]),
        group("Compensation", cols, h, max_h, &[("Grav. comp.", 1), ("Wind comp.", 1)]),
        group("Display", cols, h, max_h, &[("Adv. HUD", 1), ("G max reset", 1)]),
    ]
}

pub fn salvage(cols: usize, h: f32, max_h: f32) -> Vec<Block> {
    vec![
        group("Tool", cols, h, max_h, &[("Fracture", 1), ("Disintegrate", 1), ("Modifier", 1)]),
        group("Heads", cols, h, max_h, &[("Activate left head", 1), ("Activate all heads", 1), ("Activate right head", 1)]),
        group("Beam", cols, h, max_h, &[("Spacing -", 1), ("Axis", 1), ("Spacing +", 1)]),
        group("Gimbal", cols, h, max_h, &[("Gimbal mode", 1), ("Gimbal reset", 1)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The made-up ship as the website's mini MFD shows it (`docs/ship.png`): ten views in a row, from above
    /// as in flight to behind as in quantum travel, in greys that the page tints.
    /// `SITE_SHIP=docs/ship.png cargo test site_ship -- --ignored`
    #[test]
    #[ignore]
    fn site_ship() {
        use crate::model::{picture, Paint, FINE};
        use eframe::icon_data::IconDataExt as _;
        const N: usize = 10;
        let (w, h) = (480, 360);
        let paint = Paint { dark: Color32::from_gray(96), light: Color32::WHITE, line: Color32::from_gray(24) };
        let mut rgba = vec![0u8; N * w * h * 4];
        for k in 0..N {
            let pitch = TILTED.pitch + (CHASE.pitch - TILTED.pitch) * k as f32 / (N - 1) as f32;
            let img = picture(&Ship::sample(), [0.0; 2], View { turn: 0.0, pitch }, paint, FINE, [w, h]).0;
            for (i, c) in img.pixels().iter().enumerate() {
                let at = ((i / w) * N * w + k * w + i % w) * 4;
                rgba[at..at + 4].copy_from_slice(&c.to_srgba_unmultiplied());
            }
        }
        let png = eframe::egui::IconData { rgba, width: (N * w) as u32, height: h as u32 }.to_png_bytes().unwrap();
        std::fs::write(std::env::var("SITE_SHIP").unwrap(), png).unwrap();
    }


    /// Outline and icon are drawn on top of each other, so they must be the same shape.
    #[test]
    fn the_outlines_match_their_icons() {
        let icons = [(SHIP, include_str!("../../assets/icons/ship.svg")), (INDUSTRIAL, include_str!("../../assets/ships/industrial.svg"))];
        for (outline, svg) in icons {
            let points = svg.split("points=\"").nth(1).unwrap().split('"').next().unwrap();
            let mut icon: Vec<[f32; 2]> = points
                .split_whitespace()
                .map(|p| p.split_once(',').unwrap())
                .map(|(x, y)| [x.parse().unwrap(), y.parse().unwrap()])
                .collect();
            icon.dedup();
            assert_eq!(outline, icon);
        }
    }
}
