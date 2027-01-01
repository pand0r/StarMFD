//! Drawing primitives shared by the skins: text that fits, arcs, bars, icons.

use std::sync::{Arc, LazyLock};

use eframe::egui::{Align2, Color32, FontFamily, FontId, Galley, ImageSource, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureId, Vec2, pos2, text, vec2};

use crate::i18n::tr;
use crate::readings::level_tone;
use crate::theme::{Corner, GaugeStyle, Theme};

/// Type sizes come in steps: half a point up to 32, a point up to 64, 4 % above (large type costs by its area).
/// egui keeps the glyphs of every size it ever laid out, in a texture that only grows. With sizes that followed
/// the window by the hair, one drag of its edge left 17 to 268 MB behind, and as much again on the graphics card
/// (measured on 2026-12-30). Rounded down, so what was fitted still fits; `MIN_TEXT` is a step itself.
fn step(size: f32) -> f32 {
    if size < 32.0 {
        (size * 2.0).floor() / 2.0
    } else if size < 64.0 {
        size.floor()
    } else {
        64.0 * 1.04f32.powf(((size / 64.0).ln() / 1.04f32.ln() + 1e-3).floor())
    }
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(step(size))
}

/// Font family name of the display font (numbers, headlines), registered in `skin::install_fonts`.
pub const DISPLAY: &str = "display";

pub fn display(size: f32) -> FontId {
    static FAMILY: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name(DISPLAY.into()));
    FontId::new(step(size), FAMILY.clone())
}

/// Font family name of the dot-matrix font.
pub const MATRIX: &str = "matrix";

pub fn matrix(size: f32) -> FontId {
    static FAMILY: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name(MATRIX.into()));
    FontId::new(step(size), FAMILY.clone())
}

/// Smallest type that still reads on a tablet at arm's length. Where a detail would need less,
/// drop the detail; only `fitted` goes below it, as the last resort against overlapping text.
pub const MIN_TEXT: f32 = 9.0;

/// `text` with every digit as the widest one. Text is measured in this form, so its size depends
/// on how many digits a number has, not on which: "36 ms" and "41 ms" get the same size, and only
/// "100 ms" may shrink. Otherwise a reading near the tile's width wobbles with every new value.
pub fn steady(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_digit() { '8' } else { c }).collect()
}

/// Above this size type is measured smaller and its width scaled up: what is laid out stays in egui's font
/// texture, also when it is only measured, and the Livery asks for sizes of some hundred points that it never
/// paints.
const MEASURE: f32 = 64.0;

/// How wide `text` is on one line at `size`, its digits as `steady` has them.
pub fn width(p: &Painter, text: &str, size: f32, font_of: fn(f32) -> FontId) -> f32 {
    // at a size that is a step, or the width would be that of another size than the one it is scaled from
    let at = step(size.min(MEASURE)).max(1.0);
    p.layout_no_wrap(steady(text), font_of(at), Color32::WHITE).size().x * size / at
}

/// Largest size up to `size` at which `text` fits into `width` on one line.
pub fn fitted(p: &Painter, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId) -> f32 {
    let w = self::width(p, text, size, font_of);
    if w > width && w > 0.0 { (size * width / w).max(6.0) } else { size }
}

/// Text shrunk to fit `width`.
#[allow(clippy::too_many_arguments)]
pub fn text_in(p: &Painter, pos: Pos2, align: Align2, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId, col: Color32) {
    let size = fitted(p, text, size, width, font_of);
    p.text(pos, align, text, font_of(size), col);
}

/// `text` as `text_in` can write it into `width` at six tenths of `size` or more: the end of a longer one
/// gives way to "…". For lines of the log, whose contract titles have up to some 70 letters.
pub fn cut(p: &Painter, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId) -> String {
    let least = (size * 0.6).max(MIN_TEXT + 1.0).min(size);
    let w = self::width(p, text, least, font_of);
    if w <= width {
        return text.into();
    }
    let all = text.chars().count();
    // a first guess from the mean letter, then one by one
    let mut n = ((all as f32 * width / w) as usize + 2).min(all);
    loop {
        n = n.saturating_sub(1);
        let s = text.chars().take(n).collect::<String>().trim_end().to_string() + "…";
        if n == 0 || self::width(p, &s, least, font_of) <= width {
            return s;
        }
    }
}

/// Asks for the next picture of a curve that scrolls by itself (the pulse). Smooth scrolling needs more than the
/// 20 Hz the rest of the UI repaints at, but not the monitor's full rate: asked for at once, as four of the
/// skins did up to 0.5.2, the whole window was drawn as often as the screen could, all the time on foot.
pub fn scrolling(p: &Painter) {
    p.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}

/// Value arc with a soft glow underneath.
pub fn glow_arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, width: f32, col: Color32) {
    arc(p, c, r, a0, a1, Stroke::new(width * 2.2, col.gamma_multiply(0.18)));
    arc(p, c, r, a0, a1, Stroke::new(width, col));
}

pub fn level_col(th: &Theme, v: f32) -> Color32 {
    th.tone(level_tone(v))
}

pub fn track(th: &Theme) -> Color32 {
    th.primary.gamma_multiply(0.15)
}

/// Arc from angle `a0` to `a1` (degrees, 0 = right, -90 = up).
pub fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let (a0, a1) = (a0.to_radians(), a1.to_radians());
    let n = ((a1 - a0).abs() / 0.04).ceil().max(2.0) as usize;
    let pts = (0..=n).map(|k| c + Vec2::angled(a0 + (a1 - a0) * k as f32 / n as f32) * r).collect();
    p.add(Shape::line(pts, stroke));
}

/// Horizontal level bar in the theme's gauge style.
pub fn bar(p: &Painter, r: Rect, v: f32, col: Color32, th: &Theme) {
    let v = v.clamp(0.0, 1.0);
    if th.gauge == GaugeStyle::Segments {
        let n = 10;
        let gap = 2.0;
        let w = (r.width() - gap * (n - 1) as f32) / n as f32;
        let lit = (v * n as f32).round() as usize;
        for k in 0..n {
            let s = Rect::from_min_size(pos2(r.left() + k as f32 * (w + gap), r.top()), vec2(w, r.height()));
            p.rect_filled(s, 0.0, if k < lit { col } else { track(th) });
        }
    } else {
        p.rect_filled(r, 1.0, track(th));
        p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * v, r.height())), 1.0, col);
    }
}

/// `text` wrapped into `width` at whole words and cut with "…" after `rows` lines.
pub fn lines(p: &Painter, text: &str, size: f32, col: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = text::LayoutJob::simple(text.to_owned(), font(size), col, width);
    job.wrap.max_rows = rows.max(1);
    p.layout_job(job)
}

/// Letter of a main direction in degrees: 0 "N", 90 "E" …
pub fn heading_name(deg: i32) -> &'static str {
    tr(["N", "E", "S", "W"][(deg / 90).rem_euclid(4) as usize])
}

/// 0 at both ends, 1 halfway: for effects that live only during a change.
pub fn swell(k: f32) -> f32 {
    // the sine of PI is a hair below zero, and egui panics on a colour times that
    (k.clamp(0.0, 1.0) * std::f32::consts::PI).sin().max(0.0)
}

/// Ease-out cubic, 0..1.
pub fn ease(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// The SVG as a texture rasterised for `size`, and the part of `at` it fills in its own
/// proportions: several of the game's icons are not square.
fn raster(p: &Painter, src: ImageSource<'_>, size: Vec2, at: Rect) -> Option<(TextureId, Rect)> {
    use eframe::egui::{emath::GuiRounding as _, load::TexturePoll, SizeHint, TextureOptions};
    let ppp = p.ctx().pixels_per_point();
    let px = (size * ppp).round().max(Vec2::splat(1.0));
    let hint = SizeHint::Size { width: px.x as u32, height: px.y as u32, maintain_aspect_ratio: true };
    let Ok(TexturePoll::Ready { texture }) = src.load(p.ctx(), TextureOptions::LINEAR, hint) else { return None };
    // the size egui reports is that of the SVG, not of its raster
    let share = texture.size * (size / texture.size).min_elem() / size;
    if share.min_elem() > 0.99 {
        return Some((texture.id, at));
    }
    let fit = Rect::from_center_size(at.center(), at.size() * share);
    // whole pixels keep a resting icon sharp
    Some((texture.id, if at.size() == size { fit.round_to_pixels(ppp) } else { fit }))
}

/// Paints a tinted SVG into `at`, rasterised at `size`. Keep `size` fixed while `at` animates:
/// every new size is a new cached texture.
pub fn icon(p: &Painter, src: ImageSource<'_>, size: Vec2, at: Rect, tint: Color32) {
    if let Some((id, at)) = raster(p, src, size, at) {
        p.image(id, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
    }
}

/// Like `icon`, but turned by `angle` (radians) around `pivot`.
pub fn icon_turned(p: &Painter, src: ImageSource<'_>, size: Vec2, at: Rect, tint: Color32, angle: f32, pivot: Pos2) {
    if let Some((id, at)) = raster(p, src, size, at) {
        let mut mesh = Mesh::with_texture(id);
        mesh.add_rect_with_uv(at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        mesh.rotate(eframe::egui::emath::Rot2::from_angle(angle), pivot);
        p.add(Shape::mesh(mesh));
    }
}

/// Line chart of the last values with a soft fill below; `max` is the top of the scale.
pub fn sparkline(p: &Painter, r: Rect, values: &[f32], max: f32, col: Color32) {
    if values.len() < 2 || max <= 0.0 {
        return;
    }
    let step = r.width() / (values.len() - 1) as f32;
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(k, v)| pos2(r.left() + k as f32 * step, r.bottom() - (v / max).clamp(0.0, 1.0) * r.height()))
        .collect();
    let mut mesh = Mesh::default();
    for (k, pt) in pts.iter().enumerate() {
        mesh.colored_vertex(*pt, col.gamma_multiply(0.25));
        mesh.colored_vertex(pos2(pt.x, r.bottom()), Color32::TRANSPARENT);
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(pts, Stroke::new(1.5, col)));
}

/// Lays out text at `size` or smaller, so no word is split and it fits inside `area`.
/// `big` selects the display font (values), otherwise the body font (labels).
pub fn fit(p: &Painter, text: String, size: f32, area: Rect, color: Color32, big: bool) -> Arc<Galley> {
    let font = |s: f32| if big { display(s) } else { self::font(s) };
    // Keep each line whole if that costs at most 60% of the size: wrapped values ("36." / "8 °C") read badly.
    let one_line = p.layout_no_wrap(text.clone(), font(size), color);
    // measured with the widest digits, so a changing number keeps its size (`steady`)
    let wide = p.layout_no_wrap(steady(&text), font(size), color).size().x;
    let shrink = (area.width() * 0.95 / wide).min(1.0);
    if shrink >= 0.4 && one_line.size().y * shrink <= area.height() {
        return if shrink < 1.0 { p.layout_no_wrap(text, font(size * shrink), color) } else { one_line };
    }
    let mut size = size;
    let widest = text
        .split_whitespace()
        .map(|w| p.layout_no_wrap(w.to_string(), font(size), color).size().x)
        .fold(0.0, f32::max);
    // 0.95: room for rounding, otherwise egui breaks a word that measures exactly the width
    if widest > area.width() * 0.95 {
        size *= area.width() * 0.95 / widest;
    }
    for _ in 0..6 {
        let g = p.layout(text.clone(), font(size), color, area.width());
        if g.size().y <= area.height() || size <= 9.0 {
            return g;
        }
        size = (size * (area.height() / g.size().y).sqrt().min(0.9)).max(9.0);
    }
    p.layout(text, font(size), color, area.width())
}

/// The part of a convex outline left of `x`.
pub fn left_of(pts: &[Pos2], x: f32) -> Vec<Pos2> {
    let mut out = Vec::new();
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        if a.x <= x {
            out.push(*a);
        }
        if (a.x <= x) != (b.x <= x) {
            out.push(*a + (b - *a) * ((x - a.x) / (b.x - a.x)));
        }
    }
    out
}

/// A five-pointed star as a fan around its centre (egui fills only convex polygons).
pub fn star(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, col);
    for k in 0..10u32 {
        let a = std::f32::consts::TAU * k as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
        mesh.colored_vertex(c + vec2(a.cos(), a.sin()) * if k % 2 == 0 { r } else { r * 0.42 }, col);
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
    }
    p.add(Shape::mesh(mesh));
}

/// A clock running backwards: the value beside it is remembered, not measured.
pub fn remembered(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let stroke = Stroke::new((r * 0.26).max(1.0), col);
    arc(p, c, r, 180.0, 460.0, stroke);
    let tip = c - vec2(r, 0.0);
    p.add(Shape::convex_polygon(vec![tip + vec2(-0.6, -0.15) * r, tip + vec2(0.6, -0.15) * r, tip + vec2(0.0, 0.65) * r], col, Stroke::NONE));
    p.line_segment([c - vec2(0.0, r * 0.55), c], stroke);
    p.line_segment([c, c + vec2(r * 0.45, r * 0.25)], stroke);
}

/// A word on a dark plate between two brackets, centred on `c`; `a` 0..1 fades it.
#[allow(clippy::too_many_arguments)]
pub fn plate(p: &Painter, c: Pos2, text: &str, size: f32, col: Color32, edge: Color32, bg: Color32, a: f32) {
    let g = p.layout_no_wrap(text.to_string(), display(size), col.gamma_multiply(a));
    let plate = Rect::from_center_size(c, g.size() + vec2(size * 1.6, size * 0.6));
    p.rect_filled(plate, 2.0, bg.gamma_multiply(0.92 * a));
    for side in [-1.0, 1.0] {
        let x = c.x + side * plate.width() / 2.0;
        let tick = side * size * 0.3;
        let pts = vec![pos2(x - tick, plate.top()), pos2(x, plate.top()), pos2(x, plate.bottom()), pos2(x - tick, plate.bottom())];
        p.add(Shape::line(pts, Stroke::new(1.5, edge.gamma_multiply(a))));
    }
    p.galley(c - g.size() / 2.0, g, col);
}

/// Soft light around `c`: `col` in the middle, nothing at the radius `r`.
pub fn shine(p: &Painter, c: Pos2, r: f32, col: Color32) {
    const N: u32 = 32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, col);
    for k in 0..N {
        mesh.colored_vertex(c + Vec2::angled(std::f32::consts::TAU * k as f32 / N as f32) * r, Color32::TRANSPARENT);
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % N);
    }
    p.add(Shape::mesh(mesh));
}

/// Outline points of a tile in the theme's corner style (always convex).
pub fn outline(r: Rect, corner: Corner) -> Vec<Pos2> {
    match corner {
        Corner::Chamfer(c) => {
            let c = c.min(r.height() / 3.0);
            vec![
                pos2(r.left() + c, r.top()),
                r.right_top(),
                pos2(r.right(), r.bottom() - c),
                pos2(r.right() - c, r.bottom()),
                r.left_bottom(),
                pos2(r.left(), r.top() + c),
            ]
        }
        Corner::Round(rad) => {
            let rad = rad.min(r.height() / 2.0).min(r.width() / 2.0);
            if rad < 0.5 {
                return vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
            }
            let corners = [
                (pos2(r.left() + rad, r.top() + rad), 180.0f32),
                (pos2(r.right() - rad, r.top() + rad), 270.0),
                (pos2(r.right() - rad, r.bottom() - rad), 0.0),
                (pos2(r.left() + rad, r.bottom() - rad), 90.0),
            ];
            corners
                .iter()
                .flat_map(|(c, a0)| (0..=6).map(move |k| *c + Vec2::angled((a0 + 15.0 * k as f32).to_radians()) * rad))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swell_never_goes_below_zero() {
        assert_eq!((swell(0.0), swell(1.0)), (0.0, 0.0));
        assert!(swell(0.5) > 0.99);
    }

    #[test]
    fn text_size_follows_the_digit_count_not_the_digits() {
        assert_eq!(steady("36 ms"), steady("41 ms"));
        assert_ne!(steady("36 ms"), steady("100 ms"));
        assert_eq!(steady("+20 m/s"), "+88 m/s");
    }

    #[test]
    fn icons_keep_their_proportions() {
        let ctx = eframe::egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let p = Painter::new(ctx, eframe::egui::LayerId::background(), Rect::EVERYTHING);
        let square = Rect::from_min_size(pos2(10.0, 10.0), Vec2::splat(100.0));
        let drawn = |src| raster(&p, src, square.size(), square).unwrap().1;
        let wide = eframe::egui::include_image!("../assets/icons/v_flight_advanced_hud_toggle.svg");
        assert_eq!(drawn(wide), Rect::from_min_size(pos2(10.0, 35.0), vec2(100.0, 50.0)));
        assert_eq!(drawn(crate::icons::ship(false)), square);
    }

    #[test]
    fn hold_progress_cuts_the_outline_at_x() {
        let square = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        assert_eq!(left_of(&square, 4.0), vec![pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 10.0), pos2(0.0, 10.0)]);
        assert!(left_of(&square, -1.0).is_empty());
        assert_eq!(left_of(&square, 10.0).len(), 4);
    }
}
