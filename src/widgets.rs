//! Graphical tiles: shield faces, flight dial, heading tape, warning panel, vitals rings and more.

use eframe::egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use crate::proto::v1::{
    countermeasures::CountermeasureType, vehicle_annunciator::AnnunciatorState, QuantumTravelState,
    VehicleType,
};

use crate::context::Frame;
use crate::debug::{Health, Level, Monitor};
use crate::i18n::tr;
use crate::pages::{actor, clock, contract, debug_info, distance, game_time_ms, in_space, instr, ratio, span, stall, veh};
use crate::stats;
use crate::theme::{GaugeStyle, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Shields,
    Flight,
    Heading,
    Fuel,
    Warnings,
    Quantum,
    Weapons,
    Vitals,
    Pulse,
    Power,
    Mission,
    Log,
    Fps,
    ServerFps,
    Network,
    FrameTimes,
    ServerHealth,
}

pub fn has_data(w: Widget, f: &Frame) -> bool {
    match w {
        Widget::Shields => veh(f).is_some_and(|v| v.shields.is_some() || v.health.is_some()),
        Widget::Flight | Widget::Heading | Widget::Fuel => instr(f).is_some(),
        Widget::Warnings => veh(f).is_some_and(|v| v.annunciators.is_some()),
        Widget::Quantum => veh(f).is_some_and(|v| v.quantum_travel.is_some()),
        Widget::Weapons => f.weapons.is_some(),
        Widget::Vitals | Widget::Pulse => actor(f).is_some_and(|a| a.vitals.is_some()),
        Widget::Power => veh(f).is_some_and(|v| v.power.is_some()),
        Widget::Mission => contract(f).is_some(),
        Widget::Log => true,
        Widget::Fps | Widget::FrameTimes | Widget::ServerHealth => debug_info(f).is_some(),
        Widget::ServerFps => debug_info(f).is_some_and(|d| d.server.is_some()),
        Widget::Network => debug_info(f).is_some_and(|d| d.network.is_some()),
    }
}

/// Draws widget `w` into `body` (the tile minus padding and label). `unit` is one cell's height,
/// so text sizes match the plain tiles.
#[allow(clippy::too_many_arguments)]
pub fn draw(w: Widget, p: &Painter, body: Rect, f: &Frame, th: &Theme, unit: f32, now: f64, mon: &Monitor, keys: &PowerKeys) {
    let s = Sizes {
        big: (unit * 0.26).clamp(13.0, 34.0),
        small: (unit * 0.13).clamp(10.0, 16.0),
    };
    match w {
        Widget::Shields => shields(p, body, f, th, &s),
        Widget::Flight => flight(p, body, f, th, &s),
        Widget::Heading => heading(p, body, f, th, &s),
        Widget::Fuel => fuel(p, body, f, th, &s),
        Widget::Warnings => warnings(p, boxed(body, unit), f, th, now),
        Widget::Quantum => quantum(p, body, f, th, &s),
        Widget::Weapons => weapons(p, body, f, th, &s),
        Widget::Vitals => vitals(p, body, f, th, &s),
        Widget::Pulse => pulse(p, body, f, th, &s, now),
        Widget::Power => power(p, body, f, th, &s, unit, now, keys),
        Widget::Mission => mission(p, body, f, th, &s),
        Widget::Log => log(p, body, th, &s),
        Widget::Fps => fps(p, body, f, th, &s, mon),
        Widget::ServerFps => server_fps(p, body, f, th, &s, mon),
        Widget::Network => network(p, body, f, th, &s, mon),
        Widget::FrameTimes => frame_times(p, body, f, th, &s),
        Widget::ServerHealth => server_health(p, body, th, &s, mon.health(now), now),
    }
}

struct Sizes {
    big: f32,
    small: f32,
}

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Font family name of the display font (numbers, headlines), registered in `ui::install_fonts`.
pub const DISPLAY: &str = "display";

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}

/// Smallest type that still reads on a tablet at arm's length. Where a detail would need less,
/// drop the detail; only `fitted` goes below it, as the last resort against overlapping text.
const MIN_TEXT: f32 = 9.0;

/// `text` with every digit as the widest one. Text is measured in this form, so its size depends
/// on how many digits a number has, not on which: "36 ms" and "41 ms" get the same size, and only
/// "100 ms" may shrink. Otherwise a reading near the tile's width wobbles with every new value.
pub(crate) fn steady(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_digit() { '8' } else { c }).collect()
}

/// Largest size up to `size` at which `text` fits into `width` on one line.
fn fitted(p: &Painter, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId) -> f32 {
    let w = p.layout_no_wrap(steady(text), font_of(size), Color32::WHITE).size().x;
    if w > width && w > 0.0 { (size * width / w).max(6.0) } else { size }
}

/// Text shrunk to fit `width`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_in(p: &Painter, pos: Pos2, align: Align2, text: &str, size: f32, width: f32, font_of: fn(f32) -> FontId, col: Color32) {
    let size = fitted(p, text, size, width, font_of);
    p.text(pos, align, text, font_of(size), col);
}

/// Value arc with a soft glow underneath.
pub(crate) fn glow_arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, width: f32, col: Color32) {
    arc(p, c, r, a0, a1, Stroke::new(width * 2.2, col.gamma_multiply(0.18)));
    arc(p, c, r, a0, a1, Stroke::new(width, col));
}

fn level_col(th: &Theme, v: f32) -> Color32 {
    if v < 0.25 {
        th.alert
    } else if v < 0.5 {
        th.warn
    } else {
        th.primary
    }
}

fn track(th: &Theme) -> Color32 {
    th.primary.gamma_multiply(0.15)
}

/// Arc from angle `a0` to `a1` (degrees, 0 = right, -90 = up).
pub(crate) fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let (a0, a1) = (a0.to_radians(), a1.to_radians());
    let n = ((a1 - a0).abs() / 0.04).ceil().max(2.0) as usize;
    let pts = (0..=n).map(|k| c + Vec2::angled(a0 + (a1 - a0) * k as f32 / n as f32) * r).collect();
    p.add(Shape::line(pts, stroke));
}

/// Horizontal level bar in the theme's gauge style.
fn bar(p: &Painter, r: Rect, v: f32, col: Color32, th: &Theme) {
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

fn shields(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(v) = veh(f) else { return };
    let c = body.center();
    let rad = body.width().min(body.height()) / 2.0 - 2.0;
    let width = (rad * 0.13).clamp(4.0, 16.0);
    let ring = rad - width / 2.0;
    let mut glyph = rad * 0.5;
    let mut level = None;

    if let Some(sh) = &v.shields {
        let faces: Vec<f32> = if sh.faces.is_empty() { vec![sh.level] } else { sh.faces.clone() };
        // Face order from the schema: Front, Back, Left, Right.
        let spans: &[(f32, f32)] = match faces.len() {
            1 => &[(-90.0, 270.0)],
            2 => &[(-175.0, -5.0), (5.0, 175.0)],
            _ => &[(-132.0, -48.0), (48.0, 132.0), (138.0, 222.0), (-42.0, 42.0)],
        };
        for (val, (a0, a1)) in faces.iter().zip(spans) {
            arc(p, c, ring, *a0, *a1, Stroke::new(width, track(th)));
            if *val > 0.0 {
                let col = level_col(th, *val).gamma_multiply(0.35 + 0.65 * val);
                glow_arc(p, c, ring, *a0, *a1, width, col);
            }
            if faces.len() > 1 {
                let mid = ((a0 + a1) / 2.0).to_radians();
                let at = c + Vec2::angled(mid) * (ring - width - s.small);
                p.text(at, Align2::CENTER_CENTER, format!("{:.0}", val * 100.0), font(s.small), th.text);
            }
        }
        if faces.len() > 1 {
            glyph = rad * 0.32;
        }
        level = Some(sh.level);
    }

    // official ship icon, coloured by hull health
    let tint = v.health.map_or(th.primary.gamma_multiply(0.6), |h| level_col(th, h).gamma_multiply(0.45 + 0.55 * h));
    let at = Rect::from_center_size(c, Vec2::splat(glyph * 2.1));
    p.circle_filled(c, glyph * 0.9, tint.gamma_multiply(0.08));
    icon(p, crate::icons::ship(), at.size(), at, tint);
    // overall level in the middle under the ship, where the ring never reaches
    if let Some(l) = level {
        let size = (rad * 0.2).clamp(9.0, s.big * 0.8);
        p.text(c + vec2(0.0, glyph * 0.9 + size * 0.6), Align2::CENTER_CENTER, format!("{:.0}%", l * 100.0), display(size), th.text);
    }
    if let Some(h) = v.health {
        let at = pos2(body.left(), body.bottom());
        p.text(at, Align2::LEFT_BOTTOM, format!("{} {:.0}%", tr("HULL"), h * 100.0), font(s.small), level_col(th, h));
    }
}

fn flight(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    let ground = veh(f).is_some_and(|v| matches!(v.r#type(), VehicleType::Ground | VehicleType::Gravlev | VehicleType::Boat));
    let max = if ground { 60.0 } else { 1200.0 };

    // the dial takes at most 55% of the width, the rest goes to the readouts and the V/S bar
    let d = body.height().min(body.width() * 0.55);
    let dial = Rect::from_center_size(pos2(body.left() + d / 2.0, body.center().y), vec2(d, d));
    // in space ALT, RADAR and V/S mean nothing (no ALT, RADAR f32::MAX, V/S 0; seen in 5.0.4):
    // the readouts are pushed out and the dial glides to the middle
    let h = ease(p.ctx().animate_bool_with_time(eframe::egui::Id::unique("flight_space"), in_space(f), 0.8));
    let c = pos2(dial.center().x + (body.center().x - dial.center().x) * h, dial.center().y);
    let rad = d / 2.0 - 2.0;
    let width = (rad * 0.11).clamp(3.0, 12.0);
    let r = rad - width / 2.0;
    // in quantum travel the game's speed freezes: show the derived one, dial full in the accent colour
    let qt = veh(f)
        .and_then(|v| v.quantum_travel.as_ref())
        .filter(|q| q.state() == QuantumTravelState::Traveling)
        .and_then(|q| quantum_speed(p.ctx(), q));
    // k: 0 normal, 1 quantum. `swing` peaks halfway through the change, in both directions
    let ctx = p.ctx();
    let k = ctx.animate_bool_with_time(eframe::egui::Id::unique("flight_qt"), qt.is_some(), 0.9);
    let (e, swing) = (ease(k), swell(k));
    // keep the last quantum speed, so leaving quantum still has a number to fade out
    let last = eframe::egui::Id::unique("flight_qt_last");
    let qv = qt.or_else(|| ctx.data(|d| d.get_temp::<f64>(last))).unwrap_or(0.0);
    if let Some(v) = qt {
        ctx.data_mut(|d| d.insert_temp(last, v));
    }
    let ratio = (i.speed / max).clamp(0.0, 1.0) * (1.0 - e) + e;
    let col = th.primary.lerp_to_gamma(th.accent, e);
    arc(p, c, r, 135.0, 405.0, Stroke::new(width, track(th)));
    if ratio > 0.0 {
        glow_arc(p, c, r, 135.0, 135.0 + 270.0 * ratio, width, col);
    }
    if swing > 0.01 {
        // warp: streaks rush outward from the hub and a shock ring sweeps over the dial
        for n in 0..18 {
            let a = (n as f32 * 20.0 + 7.0 * (n % 3) as f32).to_radians();
            let r0 = rad * (0.15 + 0.7 * e);
            let r1 = r0 + rad * (0.1 + 0.25 * swing) * (1.0 + 0.4 * (n % 2) as f32);
            p.line_segment([c + Vec2::angled(a) * r0, c + Vec2::angled(a) * r1.min(rad)], Stroke::new(1.5, th.accent.gamma_multiply(swing * 0.8)));
        }
        p.circle_stroke(c, rad * (0.2 + 0.8 * e), Stroke::new(width * 0.6, th.accent.gamma_multiply(swing * 0.35)));
        p.circle_filled(c, rad * 0.7, th.accent.gamma_multiply(swing * 0.06));
    }
    for k in 0..=10 {
        // the ticks turn once through the change
        let a = (135.0 + 27.0 * k as f32 + 360.0 * e).to_radians();
        let (r0, r1) = (r - width * 1.7, r - width * if k % 5 == 0 { 0.6 } else { 1.1 });
        p.line_segment([c + Vec2::angled(a) * r0, c + Vec2::angled(a) * r1], Stroke::new(1.0, th.primary.gamma_multiply(0.6)));
    }
    if let Some(b) = &i.boost {
        // critical: the boost cut out and stays locked until it has recharged
        let col = if b.critical { th.alert } else if b.engaged { th.warn } else { th.accent };
        let rb = r - width * 2.4;
        arc(p, c, rb, 135.0, 405.0, Stroke::new(width * 0.45, track(th)));
        if b.reserves > 0.0 {
            arc(p, c, rb, 135.0, 135.0 + 270.0 * b.reserves.clamp(0.0, 1.0), Stroke::new(width * 0.45, col));
        }
    }
    // fixed size for both readings, fitted to their widest form: a size that follows the digits wobbles
    let speed_size = ["8888", "888.8"].iter().fold((s.big * 1.2).min(rad * 0.5), |size, t| fitted(p, t, size, rad * 1.1, display));
    let unit_font = font((s.small).min(rad * 0.22));
    // "24.8 Mm" -> "24.8" over "Mm/s"
    let text = distance(qv);
    let (n, u) = text.split_once(' ').unwrap_or((&text, "m"));
    // the old reading drops away while the new one slides in from above (fixed sizes: no new glyph atlases)
    let slide = speed_size * 0.7;
    for (value, unit, alpha, dy) in [
        (format!("{:.0}", i.speed), "m/s".to_owned(), 1.0 - e, e * slide),
        (n.to_owned(), format!("{u}/s"), e, (e - 1.0) * slide),
    ] {
        if alpha > 0.01 {
            let at = c + vec2(0.0, dy);
            p.text(at, Align2::CENTER_CENTER, &value, display(speed_size), th.text.gamma_multiply(alpha));
            p.text(at + vec2(0.0, speed_size * 0.8), Align2::CENTER_CENTER, unit, unit_font.clone(), th.primary.gamma_multiply(alpha));
        }
    }
    // one word above the speed: STALL while the stick shaker runs, LANDED on the ground
    let landed = !ground && veh(f).and_then(|v| v.flight.as_ref()?.state.as_ref()).is_some_and(|s| s.is_landed);
    let blink = ((p.ctx().input(|i| i.time) * 4.0).sin() * 0.5 + 0.5) as f32;
    let word = if stall(f) { Some(("STALL", th.alert.gamma_multiply(0.55 + 0.45 * blink))) } else { landed.then_some(("LANDED", th.primary)) };
    if let Some((word, col)) = word.filter(|_| e < 0.01) {
        let size = s.small.min(rad * 0.2).max(MIN_TEXT);
        text_in(p, c - vec2(0.0, speed_size * 0.6 + size * 0.7), Align2::CENTER_CENTER, tr(word), size, rad * 1.1, font, col);
    }
    if e > 0.01 {
        let size = Vec2::splat((rad * 0.3).round());
        let at = Rect::from_center_size(c - vec2(0.0, speed_size * 0.6 + size.y * 0.6 + (1.0 - e) * size.y), size);
        icon(p, crate::icons::quantum(), size, at, th.accent.gamma_multiply(e));
    }

    // V/S bar in its own strip at the right edge
    let vsi_w = (body.width() * 0.03).clamp(5.0, 10.0);
    if body.right() - dial.right() < vsi_w + 6.0 {
        return;
    }
    let vsi = Rect::from_min_max(pos2(body.right() - vsi_w, body.top()), body.right_bottom());
    if h < 0.999 {
        // the bar folds into its zero line, then the line fades
        let fold = ease((h / 0.7).min(1.0));
        let bar = vsi.shrink2(vec2(0.0, vsi.height() / 2.0 * fold));
        let alpha = 1.0 - ((h - 0.5) / 0.5).clamp(0.0, 1.0);
        p.rect_filled(bar, 1.0, track(th).gamma_multiply(alpha));
        let mid = bar.center().y;
        let v = (i.vertical_speed_indicator / 50.0).clamp(-1.0, 1.0) * (1.0 - fold);
        let fill = Rect::from_x_y_ranges(bar.x_range(), if v >= 0.0 { mid - v * vsi.height() / 2.0..=mid } else { mid..=mid - v * vsi.height() / 2.0 });
        p.rect_filled(fill, 1.0, th.primary.gamma_multiply(alpha));
        let wide = 3.0 + 6.0 * swell(h);
        p.line_segment([pos2(vsi.left() - wide, mid), pos2(vsi.right() + wide, mid)], Stroke::new(1.0, th.text.gamma_multiply(alpha)));
    }

    // readouts between dial and bar, sized to the room they get
    let col = Rect::from_min_max(pos2(dial.right() + 8.0, body.top()), pos2(vsi.left() - 6.0, body.bottom()));
    if col.width() < 36.0 {
        return;
    }
    let rows = [
        ("ALT", i.altitude.map(|a| distance(a as f64))),
        // in space the game sends f32::MAX (no terrain below, seen in 5.0.4)
        ("RADAR", (i.radar_altitude < 1e9).then(|| distance(i.radar_altitude as f64))),
        ("V/S", Some(format!("{:+.0} m/s", i.vertical_speed_indicator))),
        // air density: thick air means drag, heat and wings that work
        ("ATMO", (i.atmospheric_density > 0.0).then(|| format!("{:.2} kg/m³", i.atmospheric_density))),
    ];
    let row_h = col.height() / rows.len() as f32;
    let label = (row_h * 0.26).clamp(MIN_TEXT, s.small);
    let value = (row_h * 0.5).min(s.big * 0.75);
    for (k, (name, text)) in rows.iter().enumerate() {
        // staggered top to bottom: each row slides off to the right and fades, a scan bar wipes it
        let out = ease((h * 1.6 - k as f32 * 0.6 / (rows.len() - 1) as f32).clamp(0.0, 1.0));
        if out > 0.999 {
            continue;
        }
        let y = col.top() + k as f32 * row_h + (row_h - label - value - 2.0).max(0.0) / 2.0;
        let x = col.left() + out * col.width() * 0.4;
        // no reading: greyed out like an inactive instrument
        let dim = if text.is_some() { 1.0 } else { 0.35 } * (1.0 - out);
        p.text(pos2(x, y), Align2::LEFT_TOP, *name, font(label), th.primary.gamma_multiply(dim));
        let text = text.as_deref().unwrap_or("—");
        text_in(p, pos2(x, y + label + 2.0), Align2::LEFT_TOP, text, value, col.width(), display, th.text.gamma_multiply(dim));
        if out > 0.0 {
            let sx = col.left() + col.width() * out;
            p.line_segment([pos2(sx, y), pos2(sx, y + label + 2.0 + value)], Stroke::new(2.0, th.accent.gamma_multiply(swell(out) * 0.9)));
        }
    }
}

fn heading(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    // in space the heading freezes: the tape sinks away and the location rises in its place
    let h = ease(p.ctx().animate_bool_with_time(eframe::egui::Id::unique("heading_space"), in_space(f), 0.8));
    // one after the other, never both at once: the tape leaves in the first half, the location arrives in the second
    let (out, inn) = ((h / 0.5).min(1.0), ((h - 0.4) / 0.6).clamp(0.0, 1.0));
    if inn > 0.0 {
        location(p, body, f, th, s, inn);
    }
    if out >= 1.0 {
        return;
    }
    let fade = 1.0 - out;
    let th = &Theme { primary: th.primary.gamma_multiply(fade), text: th.text.gamma_multiply(fade), accent: th.accent.gamma_multiply(fade), ..*th };
    let body = body.translate(vec2(0.0, out * body.height() * 0.5));
    let hdg = i.heading.rem_euclid(360.0);
    let span = 120.0;
    let px = body.width() / span;
    let base = body.bottom() - 2.0;
    // tick, label and the number share the height, so short tiles never overlap
    let tick = (body.height() * 0.2).clamp(4.0, 20.0);
    let label = s.small.min(body.height() * 0.2).max(MIN_TEXT);
    let number = s.big.min(body.height() - tick - label - 6.0).max(MIN_TEXT);
    p.line_segment([pos2(body.left(), base), pos2(body.right(), base)], Stroke::new(1.0, th.primary.gamma_multiply(0.5)));
    let from = (hdg - span / 2.0).floor() as i32;
    let to = (hdg + span / 2.0).ceil() as i32;
    for d in from..=to {
        if d % 5 != 0 {
            continue;
        }
        let x = body.center().x + (d as f32 - hdg) * px;
        let len = if d % 30 == 0 { tick } else if d % 10 == 0 { tick * 0.6 } else { tick * 0.3 };
        p.line_segment([pos2(x, base), pos2(x, base - len)], Stroke::new(1.0, th.primary));
        if d % 30 == 0 {
            let name = match d.rem_euclid(360) {
                0 => "N".to_string(),
                90 => "E".to_string(),
                180 => "S".to_string(),
                270 => "W".to_string(),
                n => format!("{:02}", n / 10),
            };
            p.text(pos2(x, base - tick - 2.0), Align2::CENTER_BOTTOM, tr(&name), font(label), th.text);
        }
    }
    let c = body.center().x;
    let m = tick * 0.5;
    p.add(Shape::convex_polygon(vec![pos2(c, base - m), pos2(c + m * 0.7, base), pos2(c - m * 0.7, base)], th.accent, Stroke::NONE));
    p.text(pos2(c, body.top()), Align2::CENTER_TOP, format!("{hdg:03.0}°"), display(number), th.accent);
}

/// Where the player is (the last two levels of the hierarchy), who has jurisdiction, armistice.
/// `k` 0..1 brings it in: lines rise from below one after the other, a scan line opens over them.
fn location(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, k: f32) {
    let Some(loc) = actor(f).and_then(|a| a.state.as_ref()?.location.as_ref()) else { return };
    let names: Vec<&str> = loc.hierarchy.iter().rev().take(2).rev().map(|l| l.display_name.as_str()).collect();
    let mut sub = loc.jurisdiction.as_ref().map(|j| j.display_name.clone()).unwrap_or_default();
    if loc.armistice_zone {
        sub = if sub.is_empty() { tr("ARMISTICE").to_string() } else { format!("{sub} · {}", tr("ARMISTICE")) };
    }
    let big = s.big.min(body.height() * 0.42);
    let small = s.small.min(body.height() * 0.25).max(MIN_TEXT);
    let gap = (body.height() - big - small).max(0.0) / 3.0;
    for (n, (text, size, of, col)) in
        [(names.join(" › "), big, display as fn(f32) -> FontId, th.accent), (sub, small, font as fn(f32) -> FontId, th.text)]
            .into_iter()
            .enumerate()
    {
        let t = ((k * 1.4 - n as f32 * 0.25) / 1.0).clamp(0.0, 1.0);
        let y = body.top() + gap + n as f32 * (big + gap) + (1.0 - ease(t)) * body.height() * 0.4;
        text_in(p, pos2(body.left(), y), Align2::LEFT_TOP, &text, size, body.width(), of, col.gamma_multiply(t));
    }
    // scan line: opens from the middle, glows while the change runs
    let w = body.width() * k;
    let y = body.bottom() - 1.0;
    p.line_segment([pos2(body.center().x - w / 2.0, y), pos2(body.center().x + w / 2.0, y)], Stroke::new(1.0 + 1.5 * swell(k), th.accent.gamma_multiply(0.4 + 0.6 * swell(k))));
}

fn fuel(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    // how long each fuel lasts at the rate of the last minute (`stats`), `None` while it holds
    let (h2_left, qt_left) = stats::with(|st| (st.h2_left_s, st.qt_left_s));
    let boost = i.boost.as_ref();
    let rows: Vec<(&str, f32, String, Color32)> = [
        ("H2", Some(i.hydrogen_fuel), h2_left, None),
        ("QT", i.quantum_fuel, qt_left, None),
        // critical: the boost cut out and stays locked until it has recharged
        ("BOOST", boost.map(|b| b.reserves), None, boost.filter(|b| b.critical).map(|_| th.alert)),
    ]
    .into_iter()
    .filter_map(|(l, v, left, col)| {
        let v = v?;
        let text = format!("{:.0}%", v * 100.0) + &left.map(|s| format!(" · {}", span(s))).unwrap_or_default();
        Some((l, v, text, col.unwrap_or(level_col(th, v))))
    })
    .collect();
    let row_h = body.height() / rows.len().max(1) as f32;
    let label_w = s.small * 4.0;
    // one column for all readings, as wide as the longest needs
    let wide = |t: &str| p.layout_no_wrap(steady(t), display(s.small), Color32::WHITE).size().x;
    let pct_w = rows.iter().map(|r| wide(&r.2) + 6.0).fold(s.small * 3.2, f32::max);
    for (k, (label, v, text, col)) in rows.iter().enumerate() {
        let y = body.top() + k as f32 * row_h + row_h / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, *label, font(s.small), th.primary);
        p.text(pos2(body.right(), y), Align2::RIGHT_CENTER, text, display(s.small), th.text);
        let h = (row_h * 0.38).clamp(5.0, 14.0);
        let r = Rect::from_min_max(pos2(body.left() + label_w, y - h / 2.0), pos2(body.right() - pct_w, y + h / 2.0));
        bar(p, r, *v, *col, th);
    }
}

fn warnings(p: &Painter, body: Rect, f: &Frame, th: &Theme, now: f64) {
    let Some(a) = veh(f).and_then(|v| v.annunciators.as_ref()) else { return };
    let lamps = [
        ("PWR", a.pwr()),
        ("WPN", a.wpn()),
        ("THR", a.thr()),
        ("SHLD", a.shld()),
        ("COOL", a.cool()),
        ("QDRV", a.qdrv()),
        ("RADR", a.radr()),
        ("PROX", a.prox()),
        ("HIT", a.hit()),
        ("MISL", a.misl()),
    ];
    let cols = 5;
    let gap = 4.0;
    let w = (body.width() - gap * (cols - 1) as f32) / cols as f32;
    let h = (body.height() - gap) / 2.0;
    let blink = (now * 2.0).fract() < 0.5;
    // As large as the lamp allows, and one size for all ten: the widest name sets it.
    let size = lamps.iter().fold((h * 0.74).clamp(MIN_TEXT, 20.0), |size, (label, _)| fitted(p, label, size, w - 6.0, font));
    for (k, (label, state)) in lamps.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(body.left() + (k % cols) as f32 * (w + gap), body.top() + (k / cols) as f32 * (h + gap)),
            vec2(w, h),
        );
        use AnnunciatorState as A;
        let (fill, text) = match state {
            A::MajorOn => (th.alert, Color32::BLACK),
            A::MajorFlashing if blink => (th.alert, Color32::BLACK),
            A::MinorOn => (th.warn, Color32::BLACK),
            A::MinorFlashing if blink => (th.warn, Color32::BLACK),
            A::Off | A::Unspecified => (Color32::TRANSPARENT, th.text.gamma_multiply(0.3)),
            _ => (th.primary.gamma_multiply(0.12), th.primary),
        };
        p.rect(r, 2.0, fill, Stroke::new(1.0, th.primary.gamma_multiply(0.4)), eframe::egui::StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, *label, font(size), text);
    }
}

fn quantum(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(q) = veh(f).and_then(|v| v.quantum_travel.as_ref()) else { return };
    let (state, col) = match q.state() {
        QuantumTravelState::Off => ("OFF", th.text.gamma_multiply(0.5)),
        QuantumTravelState::Idle => ("READY", th.primary),
        QuantumTravelState::Aligning => ("ALIGNING", th.warn),
        QuantumTravelState::Traveling => ("TRAVELLING", th.accent),
        QuantumTravelState::Cooldown => ("COOLDOWN", th.warn),
        _ => ("—", th.text),
    };

    // bottom band: spool and calibration bars
    let label = (s.small * 0.85).max(MIN_TEXT);
    let bar_h = (body.height() * 0.07).clamp(3.0, 7.0);
    let row = label.max(bar_h) + 3.0;
    // a short tile puts both bars into one row, so the state and the destination keep readable type
    let per_row = if body.height() < 5.0 * row { 2 } else { 1 };
    let gap = 10.0;
    let bw = (body.width() - gap * (per_row - 1) as f32) / per_row as f32;
    let bars_top = body.bottom() - (2 / per_row) as f32 * row;
    for (k, (name, v)) in [("SPOOL", q.spool_ratio), ("CAL", q.calibration_ratio)].iter().enumerate() {
        let left = body.left() + (k % per_row) as f32 * (bw + gap);
        let y = bars_top + (k / per_row) as f32 * row + row / 2.0;
        p.text(pos2(left, y), Align2::LEFT_CENTER, tr(name), font(label), th.primary);
        let r = Rect::from_min_max(pos2(left + label * 4.0, y - bar_h / 2.0), pos2(left + bw, y + bar_h / 2.0));
        bar(p, r, *v, th.accent, th);
    }

    // top area: state on the left, destination / distance / ETA on the right
    let top = Rect::from_min_max(body.min, pos2(body.right(), bars_top - 3.0));
    if top.height() < 8.0 {
        return;
    }
    // most important first: a short tile shows only as many lines as fit in readable type
    let mut right = Vec::new();
    let named = q.destination.is_some();
    if let Some(d) = &q.destination {
        right.push(d.display_name.clone());
    }
    if let Some(e) = q.eta_seconds {
        right.push(format!("ETA {:.0} s", e));
    }
    if let Some(m) = q.remaining_distance_m {
        right.push(distance(m));
    }
    // asked every frame, shown or not: the speed is derived from frame to frame
    if let Some(v) = quantum_speed(p.ctx(), q) {
        right.push(format!("{}/s", distance(v)));
    }
    right.truncate(((top.height() * 0.85 / MIN_TEXT.max(s.small * 0.75)) as usize).max(1));
    let line_h = top.height() / right.len().max(1) as f32;
    // one size for all lines, fitted to the widest each number can get: changing digits must not resize the text
    let width = top.width() * 0.44;
    // the name shrinks on its own, so a long destination does not make the numbers small
    let max = (line_h * 0.85).min(s.small * 1.5);
    let line = right.iter().skip(named as usize).fold(max, |size, text| fitted(p, &widest(text), size, width, font));
    for (k, text) in right.iter().enumerate() {
        let size = if named && k == 0 { fitted(p, text, line, width, font) } else { line };
        p.text(pos2(top.right(), top.top() + k as f32 * line_h), Align2::RIGHT_TOP, text, font(size), th.text);
    }
    let size = (s.big * 0.8).min(top.height() * 0.8);
    text_in(p, top.left_top(), Align2::LEFT_TOP, tr(state), size, top.width() * 0.52, display, col);
}

/// `text` with every digit as the widest one and the longest unit, to fit text whose numbers change.
fn widest(text: &str) -> String {
    steady(text).replace(" m/s", " Gm/s").replace(" m", " Gm").replace("km", "Gm").replace("Mm", "Gm")
}

/// Speed during quantum travel in m/s. The game's `speed` freezes while travelling (5.0.4),
/// so this is the drop in remaining distance over the drop in ETA between two frames.
fn quantum_speed(ctx: &eframe::egui::Context, q: &crate::proto::v1::VehicleQuantumTravel) -> Option<f64> {
    let (Some(d), Some(eta)) = (q.remaining_distance_m, q.eta_seconds) else { return None };
    let key = eframe::egui::Id::unique("quantum_speed");
    ctx.data_mut(|data| {
        let Some((last_d, last_eta, speed)) = data.get_temp::<(f64, f32, Option<f64>)>(key) else {
            data.insert_temp(key, (d, eta, None::<f64>));
            return None;
        };
        if (last_d, last_eta) == (d, eta) {
            return speed; // same frame (or another panel drew it already)
        }
        let dt = (last_eta - eta) as f64;
        // ETA going up means a new jump: wait for the next frame
        let raw = (dt > 0.0 && d < last_d).then(|| (last_d - d) / dt);
        // smoothed, so the number doesn't flicker frame to frame (about 0.2 s at 20 Hz)
        let speed = raw.map(|v| speed.map_or(v, |s| s + (v - s) * 0.25));
        data.insert_temp(key, (d, eta, speed));
        speed
    })
}

/// The game (5.0.4) sends the entity name ("KLWE_LaserRepeater_S3_1003628084142")
/// instead of the display name the SDK promises. Make that readable; real names pass through.
fn weapon_name(raw: &str) -> String {
    if raw.contains(' ') || !raw.contains('_') {
        return raw.to_owned();
    }
    let base = match raw.rsplit_once('_') {
        Some((b, id)) if id.len() > 4 && id.bytes().all(|c| c.is_ascii_digit()) => b,
        _ => raw,
    };
    let mut out = String::new();
    let mut prev_lower = false;
    for c in base.chars() {
        if c == '_' || (c.is_uppercase() && prev_lower) {
            out.push(' ');
        }
        if c != '_' {
            out.push(c);
        }
        prev_lower = c.is_lowercase();
    }
    out
}

fn weapons(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(w) = f.weapons.as_ref() else { return };
    p.text(body.left_top(), Align2::LEFT_TOP, format!("{} · {}", w.preset_index + 1, w.preset_name), font(s.small * 1.2), th.accent);
    let cm_h = if w.countermeasures.is_empty() { 0.0 } else { s.small * 2.2 };
    let list = Rect::from_min_max(pos2(body.left(), body.top() + s.small * 1.8), pos2(body.right(), body.bottom() - cm_h));
    let row_h = (list.height() / w.weapons.len().max(1) as f32).min(s.big * 1.2);
    for (k, x) in w.weapons.iter().enumerate() {
        let y = list.top() + k as f32 * row_h + row_h / 2.0;
        if y + row_h / 2.0 > list.bottom() + 1.0 {
            break;
        }
        let dot = pos2(list.left() + 7.0, y);
        if !x.is_powered {
            p.circle_stroke(dot, 5.0, Stroke::new(1.0, th.text.gamma_multiply(0.4)));
        } else if x.ready_to_fire {
            p.circle_filled(dot, 5.0, th.primary);
        } else {
            p.circle_filled(dot, 5.0, th.warn);
        }
        let col = if x.contained_in_preset { th.text } else { th.text.gamma_multiply(0.5) };
        p.text(pos2(list.left() + 20.0, y), Align2::LEFT_CENTER, weapon_name(&x.name), font(s.small * 1.1), col);
    }
    let n = w.countermeasures.len().max(1);
    let gap = 6.0;
    let cw = (body.width() - gap * (n - 1) as f32) / n as f32;
    for (k, c) in w.countermeasures.iter().enumerate() {
        let r = Rect::from_min_size(pos2(body.left() + k as f32 * (cw + gap), body.bottom() - cm_h + 4.0), vec2(cw, cm_h - 4.0));
        let name = match c.r#type() {
            CountermeasureType::Decoy => "FLARES",
            CountermeasureType::Noise => "CHAFF",
            _ => "?",
        };
        let col = if c.amount == 0 { th.alert } else { th.primary };
        p.rect_stroke(r, 2.0, Stroke::new(1.0, col), eframe::egui::StrokeKind::Inside);
        p.text(pos2(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, name, font(s.small * 0.9), col);
        p.text(pos2(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, c.amount.to_string(), font(s.small * 1.2), th.text);
    }
}

fn vitals(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(v) = actor(f).and_then(|a| a.vitals.as_ref()) else { return };
    // Fixed colour per value so ring and legend line pair up; none is amber or red, which mean "low".
    let rings: Vec<(&str, Color32, f32)> = [
        ("HEALTH", Color32::from_rgb(0x4C, 0xD9, 0x64), v.health.as_ref()),
        ("O2", Color32::from_rgb(0x50, 0xE3, 0xE3), v.oxygen.as_ref()),
        ("HUNGER", Color32::from_rgb(0xB4, 0x8C, 0xFF), v.hunger.as_ref()),
        ("THIRST", Color32::from_rgb(0x3C, 0x8C, 0xFF), v.thirst.as_ref()),
    ]
    .into_iter()
    .filter_map(|(l, col, g)| g.map(|g| (l, col, ratio(g))))
    .collect();
    let d = body.height().min(body.width() * 0.5);
    let c = pos2(body.left() + d / 2.0, body.center().y);
    let width = (d * 0.075).clamp(3.0, 12.0);
    for (k, (_, col, val)) in rings.iter().enumerate() {
        let r = d / 2.0 - width / 2.0 - k as f32 * (width + 3.0);
        if r <= width {
            break;
        }
        arc(p, c, r, -90.0, 270.0, Stroke::new(width, col.gamma_multiply(0.15)));
        if *val > 0.0 {
            glow_arc(p, c, r, -90.0, -90.0 + 360.0 * val, width, *col);
        }
    }
    let legend = Rect::from_min_max(pos2(body.left() + d + 12.0, body.top()), body.right_bottom());
    let row_h = legend.height() / rings.len().max(1) as f32;
    for (k, (label, col, val)) in rings.iter().enumerate() {
        let y = legend.top() + k as f32 * row_h + row_h / 2.0;
        p.circle_filled(pos2(legend.left() + 4.0, y), 4.0, *col);
        text_in(p, pos2(legend.left() + 14.0, y), Align2::LEFT_CENTER, tr(label), s.small, legend.width() * 0.55 - 14.0, font, *col);
        // the number still warns when a value runs low
        let num = if *val < 0.5 { level_col(th, *val) } else { th.text };
        p.text(pos2(legend.right(), y), Align2::RIGHT_CENTER, format!("{:.0}%", val * 100.0), display(s.small * 1.2), num);
    }
}

/// `text` wrapped into `width` at whole words and cut with "…" after `rows` lines.
fn lines(p: &Painter, text: &str, size: f32, col: Color32, width: f32, rows: usize) -> std::sync::Arc<eframe::egui::Galley> {
    let mut job = eframe::egui::text::LayoutJob::simple(text.to_owned(), font(size), col, width);
    job.wrap.max_rows = rows.max(1);
    p.layout_job(job)
}

/// Time left below which the mission's countdown turns amber, then red.
const MISSION_SOON_S: i64 = 900;
const MISSION_URGENT_S: i64 = 300;

/// The tracked contract: title and current objective on the left, time left and objectives done on
/// the right, a progress bar along the bottom.
fn mission(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(d) = contract(f) else { return };
    let done = (d.objectives_total > 0).then(|| format!("{}/{}", d.objectives_completed, d.objectives_total));
    // against the game's own clock, so a wrong PC clock does not matter
    let left = d.ends_at_unix_ms.zip(game_time_ms(f)).map(|(end, now)| (end - now) / 1000);

    let bar_h = if done.is_some() { (body.height() * 0.08).clamp(3.0, 6.0) } else { 0.0 };
    let area = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - bar_h - 3.0));
    let time = (s.big * 0.8).min(area.height() * 0.55);
    let wide = |t: &str, f: FontId| p.layout_no_wrap(steady(t), f, Color32::WHITE).size().x;
    let right_w = (left.map_or(0.0, |l| wide(&clock(l), display(time))))
        .max(done.as_ref().map_or(0.0, |d| wide(d, font(s.small * 1.1))))
        .min(area.width() * 0.4);
    let mut y = area.top();
    if let Some(l) = left {
        let col = if l < MISSION_URGENT_S { th.alert } else if l < MISSION_SOON_S { th.warn } else { th.accent };
        text_in(p, pos2(area.right(), y), Align2::RIGHT_TOP, &clock(l), time, right_w, display, col);
        y += time * 1.15;
    }
    if let Some(done) = done.as_ref().filter(|_| y + s.small <= area.bottom() + 1.0) {
        p.text(pos2(area.right(), y), Align2::RIGHT_TOP, done, font(s.small * 1.1), th.text);
    }

    // most important first; what does not fit in readable type is left out
    let text_w = area.width() - if right_w > 0.0 { right_w + 10.0 } else { 0.0 };
    let title = (s.small * 1.35).min(area.height() * 0.45).max(MIN_TEXT);
    let small = s.small.max(MIN_TEXT);
    let objective = d.current_objective.as_ref().map(|o| o.text.as_str()).unwrap_or_default();
    let mut y = area.top();
    for (text, size, col) in [(d.title.as_str(), title, th.text), (objective, small, th.primary), (d.giver_name.as_str(), small, th.text.gamma_multiply(0.6))] {
        let rows = ((area.bottom() + 1.0 - y) / (size * 1.25)) as usize;
        if text.is_empty() || rows == 0 {
            continue;
        }
        // a title may take a second line only where the objective still fits under it
        let g = lines(p, text, size, col, text_w, if size > small { rows.saturating_sub(1).clamp(1, 2) } else { rows.min(2) });
        y += g.size().y + 2.0;
        p.galley(pos2(area.left(), y - g.size().y - 2.0), g, col);
    }
    if let Some(total) = (d.objectives_total > 0).then_some(d.objectives_total as f32) {
        let r = Rect::from_min_max(pos2(body.left(), body.bottom() - bar_h), body.max);
        bar(p, r, d.objectives_completed as f32 / total, th.accent, th);
    }
}

/// The session's log, newest first: how long ago, and what happened. Changes of the law in accent.
fn log(p: &Painter, body: Rect, th: &Theme, s: &Sizes) {
    stats::with(|st| {
        let size = (s.small * 1.1).max(MIN_TEXT);
        if st.log.is_empty() {
            p.text(body.left_top(), Align2::LEFT_TOP, "—", font(size), th.text.gamma_multiply(0.5));
        }
        let row = size * 1.6;
        let ago_w = p.layout_no_wrap("888 min".into(), font(size), Color32::WHITE).size().x + 10.0;
        for (k, e) in st.log.iter().rev().take((body.height() / row) as usize).enumerate() {
            let y = body.top() + k as f32 * row + row / 2.0;
            let ago = span(st.in_game_s.saturating_sub(e.at_s) as f32);
            p.text(pos2(body.left(), y), Align2::LEFT_CENTER, ago, font(size), th.primary);
            let col = if e.notice { th.accent } else { th.text };
            text_in(p, pos2(body.left() + ago_w, y), Align2::LEFT_CENTER, &e.text(), size, body.width() - ago_w, font, col);
        }
    });
}

/// Calm pulse wave, `phase` in 0..1: one soft hump and a shallow dip, deliberately not an ECG.
fn heartbeat(phase: f32) -> f32 {
    let g = |c: f32, w: f32| (-((phase - c) / w).powi(2)).exp();
    0.85 * g(0.35, 0.12) - 0.15 * g(0.62, 0.1)
}

/// Pulse rate at or above which the wave turns red.
const HIGH_BPM: f32 = 120.0;

/// Waves per second on screen: slow and constant at rest, faster only once the pulse runs high.
fn wave_rate(bpm: f32) -> f64 {
    (0.6 + ((bpm as f64 - 100.0) / 60.0).max(0.0)).min(2.0)
}

fn pulse(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, now: f64) {
    let Some(v) = actor(f).and_then(|a| a.vitals.as_ref()) else { return };
    let bpm = v.heart_rate.max(1.0);
    let rate = wave_rate(bpm);
    let col = if bpm >= HIGH_BPM { th.alert } else { th.primary };
    let text_w = s.big * 3.0;
    let trace = Rect::from_min_max(body.min, pos2(body.right() - text_w - 6.0, body.bottom()));
    // slow, fixed paper speed: wider tiles show more waves, never denser ones
    let secs = (trace.width() / 40.0).max(2.0) as f64;
    let mid = trace.center().y + trace.height() * 0.15;
    let amp = trace.height() * 0.55;
    // Phase is integrated over time, so a changing rate bends the wave instead of making it jump.
    let key = eframe::egui::Id::unique("pulse_phase");
    let phase = p.ctx().data_mut(|d| {
        let (last, phase) = d.get_temp::<(f64, f64)>(key).unwrap_or((now, 0.0));
        // once per frame, even if several panels show the pulse
        let phase = phase + (now - last).clamp(0.0, 0.5) * rate;
        d.insert_temp(key, (now, phase));
        phase
    });
    let waves = secs * rate;
    let pts: Vec<Pos2> = (0..=(trace.width() as usize / 2))
        .map(|k| {
            let x = trace.left() + k as f32 * 2.0;
            let back = ((trace.right() - x) / trace.width()) as f64 * waves;
            pos2(x, mid - heartbeat((phase - back).rem_euclid(1.0) as f32) * amp)
        })
        .collect();
    p.add(Shape::line(pts.clone(), Stroke::new(5.0, col.gamma_multiply(0.15))));
    p.add(Shape::line(pts, Stroke::new(2.0, col)));
    // smooth scrolling needs more than the 20 Hz the rest of the UI repaints at, but not the monitor's full rate
    p.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let num = if bpm >= HIGH_BPM { th.alert } else { th.text };
    p.text(pos2(body.right(), body.center().y), Align2::RIGHT_CENTER, format!("{bpm:.0}"), display(s.big * 1.2), num);
    p.text(pos2(body.right(), body.center().y + s.big * 0.8), Align2::RIGHT_TOP, "bpm", font(s.small), th.primary);
}

/// 0 at both ends, 1 halfway: for effects that live only during a change.
fn swell(k: f32) -> f32 {
    (k.clamp(0.0, 1.0) * std::f32::consts::PI).sin()
}

/// Ease-out cubic, 0..1.
pub(crate) fn ease(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

/// Paints a tinted SVG into `at`, rasterised at `size`. Keep `size` fixed while `at` animates:
/// every new size is a new cached texture.
pub fn icon(p: &Painter, src: eframe::egui::ImageSource<'_>, size: Vec2, at: Rect, tint: Color32) {
    use eframe::egui::{load::TexturePoll, SizeHint, TextureOptions};
    let px = (size * p.ctx().pixels_per_point()).round().max(Vec2::splat(1.0));
    let hint = SizeHint::Size { width: px.x as u32, height: px.y as u32, maintain_aspect_ratio: false };
    if let Ok(TexturePoll::Ready { texture }) = src.load(p.ctx(), TextureOptions::LINEAR, hint) {
        p.image(texture.id, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
    }
}

/// Like `icon`, but turned by `angle` (radians) around `pivot`.
pub fn icon_turned(p: &Painter, src: eframe::egui::ImageSource<'_>, at: Rect, tint: Color32, angle: f32, pivot: Pos2) {
    use eframe::egui::{emath::Rot2, load::TexturePoll, Mesh, SizeHint, TextureOptions};
    let px = (at.size() * p.ctx().pixels_per_point()).round().max(Vec2::splat(1.0));
    let hint = SizeHint::Size { width: px.x as u32, height: px.y as u32, maintain_aspect_ratio: false };
    if let Ok(TexturePoll::Ready { texture }) = src.load(p.ctx(), TextureOptions::LINEAR, hint) {
        let mut mesh = Mesh::with_texture(texture.id);
        mesh.add_rect_with_uv(at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        mesh.rotate(Rot2::from_angle(angle), pivot);
        p.add(Shape::mesh(mesh));
    }
}

/// The power panel's pushbuttons: legend, action, and how to read their state. The reactor first.
pub type PowerButton = (&'static str, &'static str, fn(&crate::proto::v1::VehiclePowerState) -> bool);
pub const POWER_BUTTONS: [PowerButton; 4] = [
    ("REACTOR", "v_power_toggle", |p| p.powerplants),
    ("ENGINES", "v_power_toggle_thrusters", |p| p.engines),
    ("WEAPONS", "v_power_toggle_weapons", |p| p.weapons),
    // generators and emitters are switched together in the game
    ("SHIELDS", "v_power_toggle_shields", |p| p.shield_generators && p.shield_emitters),
];

/// What the UI knows about each power button (same order as `POWER_BUTTONS`): whether the game
/// offers its action, whether it is held down, and whether a press still waits for the game's answer.
#[derive(Default, Clone, Copy)]
pub struct PowerKeys {
    pub pressable: [bool; 4],
    pub pressed: [bool; 4],
    pub pending: [bool; 4],
}

/// Where the power panel's parts sit. Drawing and hit-testing both use it, so they cannot drift apart.
pub struct PowerLayout {
    /// Reactor first, then engines, weapons, shields.
    pub keys: [Rect; 4],
    /// Indicator lamps for the groups the game cannot switch: a column beside the buttons
    /// (`stacked`) or a row below them, whichever leaves the buttons larger.
    pub lamps: Rect,
    pub stacked: bool,
}

pub fn power_layout(body: Rect, unit: f32) -> PowerLayout {
    let body = boxed(body, unit);
    let (gap, apart) = (8.0, 10.0);     // between buttons; extra between the reactor and the groups it feeds
    let keys_w = |side: f32| 4.0 * side + 3.0 * gap + apart;
    // lamps beside the buttons or below them: take what leaves the square buttons larger
    let col_w = (body.width() * 0.22).clamp(76.0, 150.0);
    let row_h = (body.height() * 0.22).clamp(16.0, 34.0);
    let beside = ((body.width() - col_w - 2.0 * gap - 3.0 * gap - apart) / 4.0).min(body.height());
    let below = ((body.width() - 3.0 * gap - apart) / 4.0).min(body.height() - row_h - gap);
    let stacked = beside >= below;
    let side = beside.max(below);
    // the block sits in the middle, so spare room is shared around it instead of gathering in one place
    let (w, h) = if stacked { (keys_w(side) + 2.0 * gap + col_w, side) } else { (keys_w(side), side + gap + row_h) };
    let origin = pos2(body.center().x - w / 2.0, body.center().y - h / 2.0);
    let key = |k: usize| {
        let x = origin.x + k as f32 * (side + gap) + if k > 0 { apart } else { 0.0 };
        Rect::from_min_size(pos2(x, origin.y), vec2(side, side))
    };
    let lamps = if stacked {
        Rect::from_min_size(pos2(origin.x + w - col_w, origin.y), vec2(col_w, side))
    } else {
        Rect::from_min_size(pos2(origin.x, origin.y + side + gap), vec2(w, row_h))
    };
    PowerLayout { keys: [key(0), key(1), key(2), key(3)], lamps, stacked }
}

/// Body of a widget made of boxes (lamps, buttons): they fill it right up to its top, so without
/// more room they sit on the tile's label.
fn boxed(body: Rect, unit: f32) -> Rect {
    Rect::from_min_max(pos2(body.left(), body.top() + (unit * 0.05).clamp(3.0, 7.0)), body.max)
}

/// Lit pushbutton as on an overhead panel: bezel, cap that sinks when pressed, legend above a lit
/// field. `on` and `press` are eased 0..1.
#[allow(clippy::too_many_arguments)]
fn pushbutton(p: &Painter, r: Rect, th: &Theme, legend: &str, legend_size: f32, on: f32, press: f32, pending: bool, now: f64, core: bool) {
    let shape = |r: Rect| crate::ui::outline(r, th.corner);
    // bezel: a dark frame with a light upper edge, the cap sits inside
    p.add(Shape::convex_polygon(shape(r), th.bg.lerp_to_gamma(Color32::BLACK, 0.35), Stroke::new(1.0, th.text.gamma_multiply(0.22))));
    let cap = r.shrink(3.0).translate(vec2(0.0, 1.5 * press));
    let face = th.panel.lerp_to_gamma(th.primary, 0.14 + 0.06 * on).lerp_to_gamma(Color32::BLACK, 0.25 * press);
    p.add(Shape::convex_polygon(shape(cap), face, Stroke::new(1.0, th.primary.gamma_multiply(0.45 + 0.45 * on))));
    // a light line along the cap's upper edge, gone while it is pressed in
    let edge = cap.shrink2(vec2(cap.width() * 0.16, 0.0));
    p.line_segment([pos2(edge.left(), cap.top() + 2.0), pos2(edge.right(), cap.top() + 2.0)], Stroke::new(1.0, th.text.gamma_multiply(0.18 * (1.0 - press))));

    let inner = cap.shrink((cap.height() * 0.1).clamp(3.0, 8.0));
    let field_h = (inner.height() * 0.4).clamp(12.0, 34.0);
    let field = Rect::from_min_max(pos2(inner.left(), inner.bottom() - field_h), inner.max);
    let top = Rect::from_min_max(inner.min, pos2(inner.right(), field.top() - 2.0));
    let blink = ((now * std::f64::consts::TAU * 1.2).sin() * 0.5 + 0.5) as f32;
    let lit = if pending { th.warn.gamma_multiply(0.35 + 0.65 * blink) } else { th.accent };
    let glow = if pending { 1.0 } else { on };
    if core && top.height() > legend_size * 2.6 {
        // the reactor's core between legend and field: charges up, then a segment circles while it runs
        let c = pos2(top.center().x, top.top() + legend_size * 1.3 + (top.height() - legend_size * 1.3) / 2.0);
        let rad = ((top.height() - legend_size * 1.3) * 0.36).min(top.width() * 0.3).max(4.0);
        let w = (rad * 0.28).clamp(2.0, 5.0);
        arc(p, c, rad, 0.0, 360.0, Stroke::new(w, track(th)));
        if on > 0.0 {
            glow_arc(p, c, rad, -90.0, -90.0 + 360.0 * on, w, th.primary);
            let a = (now * 90.0 % 360.0) as f32;
            arc(p, c, rad * 0.55, a, a + 120.0, Stroke::new(w * 0.7, th.accent.gamma_multiply(on)));
            p.circle_filled(c, rad * 0.22, th.accent.gamma_multiply(on));
            p.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        text_in(p, pos2(top.center().x, top.top()), Align2::CENTER_TOP, legend, legend_size, top.width(), font, th.text);
    } else {
        text_in(p, top.center(), Align2::CENTER_CENTER, legend, legend_size, top.width(), font, th.text);
    }
    // lit field: dark glass when off, glowing when on, amber while the game has not answered
    if glow > 0.01 {
        p.rect_filled(field.expand(2.5), 3.0, lit.gamma_multiply(0.22 * glow));
    }
    p.rect(field, 2.0, th.bg.lerp_to_gamma(lit, 0.85 * glow), Stroke::new(1.0, th.text.gamma_multiply(0.2).lerp_to_gamma(lit, glow)), eframe::egui::StrokeKind::Inside);
    let word = tr(if on > 0.5 { "ON" } else { "OFF" });
    let size = fitted(p, word, (field.height() * 0.62).max(MIN_TEXT), field.width() - 6.0, display);
    p.text(field.center(), Align2::CENTER_CENTER, word, display(size), th.text.gamma_multiply(0.4).lerp_to_gamma(th.bg, glow));
    if pending {
        p.ctx().request_repaint();
    }
}

/// Power as an overhead panel: the reactor and one lit pushbutton per group the game can switch,
/// a row of indicator lamps for the groups it only reports. The game knows on/off only, no power
/// distribution.
#[allow(clippy::too_many_arguments)]
fn power(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, unit: f32, now: f64, keys: &PowerKeys) {
    let Some(v) = veh(f) else { return };
    let Some(pw) = v.power.as_ref() else { return };
    let lay = power_layout(body, unit);
    let ease = |id: &str, on: bool, secs: f32| p.ctx().animate_bool_with_time(eframe::egui::Id::unique(("power", id)), on, secs);
    let live = ease("live", pw.powerplants, 0.35);

    // The game reports no "has a gravity generator", only on/off: show GRAV once this ship had it on.
    // shortcut: a ship with gravity shows GRAV only after its first power-up in this session.
    let grav_id = eframe::egui::Id::unique(("grav", &v.name));
    let has_grav = pw.gravity_generators || p.ctx().data(|d| d.get_temp::<bool>(grav_id).unwrap_or(false));
    if pw.gravity_generators {
        p.ctx().data_mut(|d| d.insert_temp(grav_id, true));
    }
    let mut lamps: Vec<(&str, bool)> = vec![("COOLERS", pw.coolers), ("LIFE", pw.life_support)];
    if has_grav {
        lamps.push(("GRAV", pw.gravity_generators));
    }
    lamps.push(("RADAR", pw.sensors));
    // a button the game offers no action for only reports: it joins the lamps
    for (k, (legend, _, read)) in POWER_BUTTONS.iter().enumerate().skip(1) {
        if !keys.pressable[k] {
            lamps.insert(k - 1, (legend, read(pw)));
        }
    }

    // bus from the reactor behind the buttons, energised while the reactor runs
    let wire = th.text.gamma_multiply(0.2).lerp_to_gamma(th.primary, live);
    let bus_y = lay.keys[1].center().y;
    let bus = [pos2(lay.keys[0].right(), bus_y), pos2(lay.keys[3].center().x, bus_y)];
    p.line_segment(bus, Stroke::new(5.0, th.primary.gamma_multiply(0.15 * live)));
    p.line_segment(bus, Stroke::new(2.0, wire));

    // one legend size for all buttons: the longest word sets it
    let legend_w = lay.keys[1].width() - 16.0;
    let legend = POWER_BUTTONS.iter().fold(s.small * 1.15, |size, (l, ..)| fitted(p, tr(l), size, legend_w.min(lay.keys[0].width() - 16.0), font));
    for (k, (name, _, read)) in POWER_BUTTONS.iter().enumerate() {
        if k > 0 && !keys.pressable[k] {
            continue;
        }
        let on = ease(name, read(pw), 0.25);
        let press = ease(&format!("{name}_press"), keys.pressed[k], 0.08);
        pushbutton(p, lay.keys[k], th, tr(name), legend, on, press, keys.pending[k], now, k == 0);
    }

    // indicator lamps: flat fields without a bezel, plainly not buttons
    let (gap, n) = (if lay.stacked { 4.0 } else { 6.0 }, lamps.len() as f32);
    let (lw, lh) = if lay.stacked {
        (lay.lamps.width(), (lay.lamps.height() - gap * (n - 1.0)) / n)
    } else {
        ((lay.lamps.width() - gap * (n - 1.0)) / n, lay.lamps.height())
    };
    let size = lamps.iter().fold((lh * 0.6).clamp(MIN_TEXT, s.small * 1.1), |size, (l, _)| fitted(p, tr(l), size, lw - 22.0, font));
    for (k, (label, on)) in lamps.iter().enumerate() {
        let at = if lay.stacked { vec2(0.0, k as f32 * (lh + gap)) } else { vec2(k as f32 * (lw + gap), 0.0) };
        let r = Rect::from_min_size(lay.lamps.min + at, vec2(lw, lh));
        let t = ease(label, *on, 0.35) * (0.35 + 0.65 * live);
        p.rect(r, 2.0, th.panel.lerp_to_gamma(th.primary, 0.22 * t), Stroke::new(1.0, th.text.gamma_multiply(0.2).lerp_to_gamma(th.primary, t)), eframe::egui::StrokeKind::Inside);
        let led = pos2(r.left() + 9.0, r.center().y);
        p.circle_filled(led, 5.5, th.accent.gamma_multiply(0.22 * t));
        p.circle_stroke(led, 3.0, Stroke::new(1.0, th.text.gamma_multiply(0.4 * (1.0 - t))));
        p.circle_filled(led, 3.0 * t, th.accent);
        p.text(pos2((r.left() + 16.0 + r.right()) / 2.0, r.center().y), Align2::CENTER_CENTER, tr(label), font(size), th.text.gamma_multiply(0.45 + 0.55 * t));
    }
}

/// Line chart of the last values with a soft fill below; `max` is the top of the scale.
fn sparkline(p: &Painter, r: Rect, values: &[f32], max: f32, col: Color32) {
    if values.len() < 2 || max <= 0.0 {
        return;
    }
    let step = r.width() / (values.len() - 1) as f32;
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(k, v)| pos2(r.left() + k as f32 * step, r.bottom() - (v / max).clamp(0.0, 1.0) * r.height()))
        .collect();
    let mut mesh = eframe::egui::Mesh::default();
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

/// Big value on the left, detail lines under it, sparkline filling the right part. Returns the
/// chart and each detail line's slot, so a caller can draw into a line it left empty.
#[allow(clippy::too_many_arguments)]
fn stat(p: &Painter, body: Rect, th: &Theme, s: &Sizes, value: String, col: Color32, details: &[String], history: &[f32], max: f32) -> (Rect, Vec<Rect>) {
    let text_w = (body.width() * 0.45).min(body.width() - 30.0);
    let big = (s.big * 1.1).min(body.height() * 0.45);
    text_in(p, body.left_top(), Align2::LEFT_TOP, &value, big, text_w - 6.0, display, col);
    let small = s.small.min((body.height() - big * 1.15) / details.len().max(1) as f32 - 2.0).max(MIN_TEXT);
    let mut slots = Vec::new();
    for (k, line) in details.iter().enumerate() {
        let y = body.top() + big * 1.15 + k as f32 * (small + 2.0);
        if y + small > body.bottom() + 2.0 {
            break;
        }
        slots.push(Rect::from_min_size(pos2(body.left(), y), vec2(text_w - 6.0, small)));
        text_in(p, pos2(body.left(), y), Align2::LEFT_TOP, line, small, text_w - 6.0, font, th.text.gamma_multiply(0.8));
    }
    let chart = Rect::from_min_max(pos2(body.left() + text_w, body.top() + 2.0), body.right_bottom());
    p.rect_stroke(chart, 2.0, Stroke::new(1.0, track(th)), eframe::egui::StrokeKind::Inside);
    sparkline(p, chart.shrink(3.0), history, max, col);
    (chart, slots)
}

fn scale(values: &[f32], floor: f32) -> f32 {
    values.iter().copied().fold(floor, f32::max) * 1.15
}

fn fps(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, mon: &Monitor) {
    let Some(d) = debug_info(f) else { return };
    let k = mon.fps_factor();
    let shown = d.fps * k;
    let col = if d.fps < 15.0 { th.alert } else if d.fps < 30.0 { th.warn } else { th.primary };
    let mut details = vec![format!("{:.1} ms", d.frame_time_ms)];
    if mon.smooth {
        details.push(format!("{:.0} × 2 Smooth Motion", d.fps));
    }
    let hist: Vec<f32> = mon.samples.iter().map(|x| x.fps * k).collect();
    stat(p, body, th, s, format!("{shown:.0}"), col, &details, &hist, scale(&hist, 60.0));
}

fn server_fps(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, mon: &Monitor) {
    let Some(sv) = debug_info(f).and_then(|d| d.server.as_ref()) else { return };
    let col = if sv.fps < 1.5 { th.alert } else if sv.fps < 6.0 { th.warn } else { th.primary };
    // the hitch line stays empty here: `hitch_window` draws it with its chip
    let details = [format!("{:.0}–{:.0} ms", sv.min_frame_time_ms, sv.max_frame_time_ms), String::new()];
    let hist: Vec<f32> = mon.samples.iter().filter_map(|x| x.server_fps).collect();
    let (chart, slots) = stat(p, body, th, s, format!("{:.1}", sv.fps), col, &details, &hist, scale(&hist, 30.0));
    let k: usize = p.ctx().data(|d| d.get_temp(hitch_window_id())).unwrap_or(0);
    hitch_window(p, chart, slots.get(1).copied(), th, sv.hitch_count, mon, HITCH_WINDOWS[k % HITCH_WINDOWS.len()]);
}

/// Windows for the new-hitches readout; a tap on the server tile steps through them (`ui.rs`).
pub const HITCH_WINDOWS: [u32; 3] = [30, 60, 120];

pub fn hitch_window_id() -> eframe::egui::Id {
    eframe::egui::Id::unique("hitch_window")
}

/// "61 hitches" in `line`, followed by a chip with the new hitches in the last `secs` (Σ, count,
/// window), amber at the rate the health heuristic calls "many". The window is shaded on the
/// sparkline (one sample a second).
#[allow(clippy::too_many_arguments)]
fn hitch_window(p: &Painter, chart: Rect, line: Option<Rect>, th: &Theme, total: u32, mon: &Monitor, secs: u32) {
    let n = mon.hitches_in(secs as f64);
    let many = n * 30 >= crate::debug::HITCHES_PER_30S * secs;
    let inner = chart.shrink(3.0);
    let span = mon.samples.len().saturating_sub(1).max(1) as f32;
    let x = inner.right() - inner.width() * (secs as f32 / span).min(1.0);
    p.rect_filled(Rect::from_min_max(pos2(x, inner.top()), inner.max), 0.0, th.primary.gamma_multiply(0.07));
    p.line_segment([pos2(x, inner.top()), pos2(x, inner.bottom())], Stroke::new(1.0, th.primary.gamma_multiply(0.3)));

    let Some(line) = line else { return };
    let (edge, val) = if many { (th.warn, th.warn) } else { (th.primary.gamma_multiply(0.5), th.text) };
    let label = format!("{total} {}", tr("hitches"));
    let chip_text = format!("+{n} / {secs} S");
    // label, gap, chip (padding, Σ, its gap, text) shrink together to fit the line
    let natural = |size: f32| {
        let w = |t: &str| p.layout_no_wrap(steady(t), font(size), Color32::WHITE).size().x;
        w(&label) + size * 0.5 + size * 0.4 * 2.0 + size * 0.6 + size * 0.3 + w(&chip_text)
    };
    let size = line.height() * (line.width() / natural(line.height())).min(1.0);
    let text_col = th.text.gamma_multiply(0.8);
    let lr = p.text(line.left_center(), Align2::LEFT_CENTER, label, font(size), text_col);
    // the chip stays within the line's height, so it never touches the line above
    let g = p.layout_no_wrap(chip_text, font(size * 0.78), val);
    let pad = size * 0.4;
    let sigma = size * 0.5;
    let chip = Rect::from_min_size(
        pos2(lr.right() + size * 0.5, line.center().y - size / 2.0),
        vec2(pad + sigma + size * 0.3 + g.size().x + pad, size),
    );
    p.rect(chip, 2.0, th.panel.gamma_multiply(0.9), Stroke::new(1.0, edge), eframe::egui::StrokeKind::Inside);
    // Σ drawn as lines: the display font has no Greek
    let (l, t, h) = (chip.left() + pad, chip.center().y - sigma * 0.55, sigma * 1.1);
    let pts = [pos2(l + sigma, t), pos2(l, t), pos2(l + sigma * 0.55, t + h / 2.0), pos2(l, t + h), pos2(l + sigma, t + h)];
    p.add(Shape::line(pts.to_vec(), Stroke::new((size * 0.11).max(1.2), val)));
    p.galley(pos2(l + sigma + size * 0.3, chip.center().y - g.size().y / 2.0), g, val);
}

fn kbit(bits: u32) -> String {
    if bits >= 1_000_000 { format!("{:.1} Mbit/s", bits as f32 / 1e6) } else { format!("{:.0} kbit/s", bits as f32 / 1e3) }
}

fn network(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, mon: &Monitor) {
    let Some(n) = debug_info(f).and_then(|d| d.network.as_ref()) else { return };
    let col = if n.ping_ms >= 300.0 || n.packet_loss_percent >= 5.0 { th.warn } else { th.primary };
    let details = [
        format!("{} {:.1} %", tr("Loss"), n.packet_loss_percent),
        format!("↓ {}  ↑ {}", kbit(n.bits_per_second_in), kbit(n.bits_per_second_out)),
    ];
    let hist: Vec<f32> = mon.samples.iter().filter_map(|x| x.ping).collect();
    stat(p, body, th, s, format!("{:.0} ms", n.ping_ms), col, &details, &hist, scale(&hist, 100.0));
}

fn frame_times(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(d) = debug_info(f) else { return };
    let rows: Vec<(&str, f32)> = [("MAIN", Some(d.main_thread_ms)), ("RENDER", Some(d.render_thread_ms)), ("GPU", d.gpu_ms)]
        .into_iter()
        .filter_map(|(l, v)| v.map(|v| (l, v)))
        .collect();
    let max = rows.iter().map(|r| r.1).fold(d.frame_time_ms, f32::max).max(1.0) * 1.1;
    let row_h = body.height() / rows.len().max(1) as f32;
    let label_w = s.small * 4.2;
    let val_w = s.small * 4.0;
    // the slowest of the three sets the frame time, so it gets the accent colour
    let slowest = rows.iter().map(|r| r.1).fold(0.0, f32::max);
    for (k, (label, v)) in rows.iter().enumerate() {
        let y = body.top() + k as f32 * row_h + row_h / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, *label, font(s.small), th.primary);
        p.text(pos2(body.right(), y), Align2::RIGHT_CENTER, format!("{v:.1} ms"), display(s.small), th.text);
        let h = (row_h * 0.38).clamp(5.0, 14.0);
        let r = Rect::from_min_max(pos2(body.left() + label_w, y - h / 2.0), pos2(body.right() - val_w, y + h / 2.0));
        bar(p, r, v / max, if *v == slowest { th.accent } else { th.primary }, th);
    }
}

fn server_health(p: &Painter, body: Rect, th: &Theme, s: &Sizes, health: Option<Health>, now: f64) {
    let Some(h) = health else {
        p.text(body.left_top(), Align2::LEFT_TOP, "—", display(s.big), th.text);
        return;
    };
    let blink = ((now * 4.0).sin() * 0.5 + 0.5) as f32;
    let (text, col) = match h.level {
        Level::Ok => ("OK", th.primary),
        Level::Strained => ("STRAINED", th.warn),
        Level::Critical => ("CRASH SUSPECTED", th.alert.gamma_multiply(0.55 + 0.45 * blink)),
    };
    let dot = pos2(body.left() + s.big * 0.35, body.top() + s.big * 0.55);
    p.circle_filled(dot, s.big * 0.5, col.gamma_multiply(0.2));
    p.circle_filled(dot, s.big * 0.25, col);
    // shrink long states ("CRASH SUSPECTED") to the tile width
    let room = body.width() - s.big * 0.9;
    let wide = p.layout_no_wrap(tr(text).to_string(), display(s.big * 0.9), col).size().x;
    let size = s.big * 0.9 * (room / wide).min(1.0);
    p.text(pos2(body.left() + s.big * 0.9, body.top() + (s.big * 0.9 - size) / 2.0), Align2::LEFT_TOP, tr(text), display(size), col);
    for (k, reason) in h.reasons.iter().enumerate() {
        let y = body.top() + s.big * 1.3 + k as f32 * (s.small + 3.0);
        if y + s.small > body.bottom() + 2.0 {
            break;
        }
        p.text(pos2(body.left(), y), Align2::LEFT_TOP, format!("· {}", tr(reason)), font(s.small), th.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_follows_the_digit_count_not_the_digits() {
        assert_eq!(steady("36 ms"), steady("41 ms"));
        assert_ne!(steady("36 ms"), steady("100 ms"));
        assert_eq!(steady("+20 m/s"), "+88 m/s");
    }

    #[test]
    fn power_panel_parts_stay_inside_and_apart() {
        for (w, h) in [(280.0, 110.0), (900.0, 330.0)] {
            let body = Rect::from_min_size(pos2(10.0, 20.0), vec2(w, h));
            let lay = power_layout(body, h / 2.0);
            let parts: Vec<Rect> = lay.keys.iter().copied().chain([lay.lamps]).collect();
            for (i, a) in parts.iter().enumerate() {
                assert!(body.expand(0.01).contains_rect(*a), "{a:?} leaves {body:?}");
                // the reactor spans the full height; every other pair keeps apart
                for b in &parts[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn widest_covers_every_unit() {
        assert_eq!(widest("24.6 Mm/s"), "88.8 Gm/s");
        assert_eq!(widest("950 m"), "888 Gm");
        assert_eq!(widest("12.5 km"), "88.8 Gm");
        assert_eq!(widest("ETA 46 s"), "ETA 88 s");
    }

    #[test]
    fn weapon_names_are_readable() {
        assert_eq!(weapon_name("KLWE_LaserRepeater_S3_1003628084142"), "KLWE Laser Repeater S3");
        assert_eq!(weapon_name("APAR_BallisticGatling_S4"), "APAR Ballistic Gatling S4");
        assert_eq!(weapon_name("CF-227 Badger Laser Repeater"), "CF-227 Badger Laser Repeater");
    }

    #[test]
    fn wave_is_calm_at_rest_and_faster_only_when_high() {
        assert_eq!(wave_rate(60.0), wave_rate(100.0));
        assert!(wave_rate(150.0) > wave_rate(100.0));
        assert!(wave_rate(250.0) <= 2.0);
        assert!(heartbeat(0.35) > 0.8 && heartbeat(0.95).abs() < 0.01);
    }
}
