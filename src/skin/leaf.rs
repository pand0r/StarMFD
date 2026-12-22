//! A page that turns like the leaf of a book: whatever was painted on it is bent around a
//! cylinder that rolls over it from the lower right corner to the spine on the left.

use std::f32::consts::PI;

use eframe::egui::epaint::{ClippedShape, Primitive, Vertex};
use eframe::egui::{vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::theme::luminance;

/// Strips the bend is made of.
const BANDS: usize = 14;
/// How far the leaf rises on the screen per point of height: it is seen from slightly below.
const LIFT: f32 = 0.16;
/// The print shines through to the back of the leaf.
const GHOST: f32 = 0.09;

/// Paints the page flat, as it was.
pub fn lay(p: &Painter, r: Rect, page: &[ClippedShape], paper: Color32) {
    let r = r.intersect(p.clip_rect());
    p.rect_filled(r, 0.0, paper);
    for s in page {
        p.with_clip_rect(s.clip_rect.intersect(r)).add(s.shape.clone());
    }
}

/// Paints the page while it turns; `k` runs from 0 (flat) to 1 (gone).
pub fn turn(p: &Painter, r: Rect, page: &[ClippedShape], k: f32, paper: Color32, ink: Color32) {
    if k >= 1.0 {
        return;
    }
    // also keeps the first frame, which may still add letters to the font texture, from being bent
    if k <= 0.0 {
        return lay(p, r, page, paper);
    }
    let p = &p.with_clip_rect(r.intersect(p.clip_rect()));
    // off at once under the finger, then slower
    let mut bend = Bend::new(r, k * (1.6 - 0.6 * k));
    // on dark paper the light has the tone of the print
    if luminance(ink) > luminance(paper) {
        bend.light = ink;
    }
    let mut sheet = Mesh::default();
    sheet.add_colored_rect(r, paper);
    let (front, back) = bend.fold(&sheet, r);

    let ppp = p.ctx().pixels_per_point();
    let mut prints = Vec::new();
    let edge = Shape::rect_stroke(r, 0.0, Stroke::new(1.5, ink.gamma_multiply((k * 8.0).min(0.7))), StrokeKind::Inside);
    for (shapes, through) in [(page.to_vec(), GHOST), (vec![ClippedShape::new(r, edge)], 1.0)] {
        for c in p.ctx().tessellate(shapes, ppp) {
            if let Primitive::Mesh(m) = c.primitive {
                let (front, mut back) = bend.fold(&m, c.clip_rect.intersect(r));
                back.vertices.iter_mut().for_each(|v| v.color = v.color.gamma_multiply(through));
                prints.push((front, back));
            }
        }
    }

    // soft shadows: the same outline again and again, a little further out each time
    let shadow = |m: &Mesh, step: Vec2, n: usize, a: f32| {
        for i in 1..=n {
            let mut m = m.clone();
            m.vertices.iter_mut().for_each(|v| v.color = Color32::from_black_alpha((a * 255.0) as u8));
            m.translate(step * i as f32);
            p.add(Shape::mesh(m));
        }
    };
    let (mut fronts, mut backs) = (vec![front], vec![back]);
    for (f, b) in prints {
        fronts.push(f);
        backs.push(b);
    }
    shadow(&fronts[0], vec2(2.4, 0.6), 15, 0.02);
    fronts.into_iter().filter(|m| !m.is_empty()).for_each(|m| _ = p.add(Shape::mesh(m)));
    shadow(&backs[0], vec2(-1.8, 1.4), 12, 0.02);
    backs.into_iter().filter(|m| !m.is_empty()).for_each(|m| _ = p.add(Shape::mesh(m)));
}

/// The cylinder's place at one moment. What lies before `fold` is still flat, what lies more than
/// half a turn behind it is flat again, upside down.
struct Bend {
    min: Pos2,
    /// Across the fold, towards the edge that turns.
    dir: Vec2,
    fold: f32,
    rad: f32,
    light: Color32,
}

impl Bend {
    fn new(r: Rect, k: f32) -> Self {
        let rad = (r.width() * 0.13).clamp(36.0, 90.0);
        // the lower corner leads; at the end the fold stands upright at the spine
        let dir = Vec2::angled(0.4 * (1.0 - k));
        Self { min: r.min, dir, fold: dir.dot(r.size()) * (1.0 - k) - rad * k, rad, light: Color32::WHITE }
    }

    fn along(&self, p: Pos2) -> f32 {
        (p - self.min).dot(self.dir)
    }

    /// Where on the cylinder: 0 flat, half a turn is upside down.
    fn angle(&self, p: Pos2) -> f32 {
        ((self.along(p) - self.fold) / self.rad).clamp(0.0, PI)
    }

    fn place(&self, p: Pos2) -> Pos2 {
        let (s, t) = (self.along(p), self.angle(p));
        let to = if t <= 0.0 { s } else { self.fold + self.rad * t.sin() - (s - self.fold - PI * self.rad).max(0.0) };
        p + self.dir * (to - s) - vec2(0.0, LIFT * self.rad * (1.0 - t.cos()))
    }

    /// The light on the paper: darkest where it stands upright, a sheen where it leans over.
    fn lit(&self, c: Color32, p: Pos2, back: bool) -> Color32 {
        let up = self.angle(p) / (PI / 2.0);
        let (shade, sheen) = if back { (1.0 - 0.3 * (2.0 - up).powi(2), 0.24 * ((up - 1.0) * PI).sin()) } else { (1.0 - 0.3 * up * up, 0.0) };
        let [r, g, b, a] = c.to_array();
        let f = |v: u8, light: u8| {
            let v = v as f32 * shade;
            (v + (light as f32 * a as f32 / 255.0 - v) * sheen) as u8
        };
        Color32::from_rgba_premultiplied(f(r, self.light.r()), f(g, self.light.g()), f(b, self.light.b()), a)
    }

    /// Cuts a mesh along the bend and puts the pieces in place: the side facing up, and the back.
    fn fold(&self, m: &Mesh, clip: Rect) -> (Mesh, Mesh) {
        let mut out = [Mesh::with_texture(m.texture_id), Mesh::with_texture(m.texture_id)];
        let band = PI * self.rad / BANDS as f32;
        for tri in m.indices.chunks_exact(3) {
            let mut piece: Vec<Vertex> = tri.iter().map(|i| m.vertices[*i as usize]).collect();
            if !piece.iter().all(|v| clip.contains(v.pos)) {
                piece = keep(&piece, |p| p.x - clip.left());
                piece = keep(&piece, |p| clip.right() - p.x);
                piece = keep(&piece, |p| p.y - clip.top());
                piece = keep(&piece, |p| clip.bottom() - p.y);
            }
            // 0 is flat, 1..=BANDS on the cylinder, then upside down
            let nr = |v: &Vertex| (((self.along(v.pos) - self.fold) / band).floor() + 1.0).clamp(0.0, BANDS as f32 + 1.0) as usize;
            let (Some(lo), Some(hi)) = (piece.iter().map(nr).min(), piece.iter().map(nr).max()) else { continue };
            for n in lo..=hi {
                let mut part = piece.clone();
                if n > lo {
                    part = keep(&part, |p| self.along(p) - self.fold - band * (n - 1) as f32);
                }
                if n < hi {
                    part = keep(&part, |p| self.fold + band * n as f32 - self.along(p));
                }
                let back = n > BANDS / 2;
                let to = &mut out[back as usize];
                let first = to.vertices.len() as u32;
                to.vertices.extend(part.iter().map(|v| Vertex { pos: self.place(v.pos), uv: v.uv, color: self.lit(v.color, v.pos, back) }));
                for i in 2..part.len() as u32 {
                    to.add_triangle(first, first + i - 1, first + i);
                }
            }
        }
        let [front, back] = out;
        (front, back)
    }
}

/// The part of a convex polygon where `inside` is not negative.
fn keep(poly: &[Vertex], inside: impl Fn(Pos2) -> f32) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        let (da, db) = (inside(a.pos), inside(b.pos));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da < 0.0) != (db < 0.0) {
            let t = da / (da - db);
            out.push(Vertex { pos: a.pos.lerp(b.pos, t), uv: a.uv.lerp(b.uv, t), color: a.color.lerp_to_gamma(b.color, t) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn a_leaf_lies_flat_then_bends_then_is_gone() {
        let r = Rect::from_min_size(pos2(20.0, 50.0), vec2(600.0, 700.0));
        let mut sheet = Mesh::default();
        sheet.add_colored_rect(r, Color32::WHITE);
        let area = |m: &Mesh| {
            let at = |i: u32| m.vertices[i as usize].pos;
            m.indices.chunks_exact(3).map(|t| (at(t[1]) - at(t[0])).rot90().dot(at(t[2]) - at(t[0])).abs() / 2.0).sum::<f32>()
        };
        let (front, back) = Bend::new(r, 0.001).fold(&sheet, r);
        assert!((area(&front) - r.area()).abs() < 5.0 && back.is_empty());
        // half way it shows both sides, and nothing sticks out to the right
        let (front, back) = Bend::new(r, 0.5).fold(&sheet, r);
        assert!(!front.is_empty() && !back.is_empty());
        assert!(front.calc_bounds().union(back.calc_bounds()).right() < r.right());
        let (front, back) = Bend::new(r, 1.0).fold(&sheet, r);
        assert!(front.calc_bounds().union(back.calc_bounds()).right() < r.left() + 0.1);
    }
}
