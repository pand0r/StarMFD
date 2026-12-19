//! Graphical tiles: shield faces, flight dial, heading tape, warning panel, vitals rings and more.

use eframe::egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use sc_telemetry_proto::v1::{
    countermeasures::CountermeasureType, vehicle_annunciator::AnnunciatorState, QuantumTravelState,
    VehicleType,
};

use crate::context::Frame;
use crate::i18n::tr;
use crate::pages::{actor, distance, instr, ratio, veh};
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
    }
}

/// Draws widget `w` into `body` (the tile minus padding and label). `unit` is one cell's height,
/// so text sizes match the plain tiles.
pub fn draw(w: Widget, p: &Painter, body: Rect, f: &Frame, th: &Theme, unit: f32, now: f64) {
    let s = Sizes {
        big: (unit * 0.26).clamp(13.0, 34.0),
        small: (unit * 0.13).clamp(10.0, 16.0),
    };
    match w {
        Widget::Shields => shields(p, body, f, th, &s),
        Widget::Flight => flight(p, body, f, th, &s),
        Widget::Heading => heading(p, body, f, th, &s),
        Widget::Fuel => fuel(p, body, f, th, &s),
        Widget::Warnings => warnings(p, body, f, th, now),
        Widget::Quantum => quantum(p, body, f, th, &s),
        Widget::Weapons => weapons(p, body, f, th, &s),
        Widget::Vitals => vitals(p, body, f, th, &s),
        Widget::Pulse => pulse(p, body, f, th, &s, now),
        Widget::Power => power(p, body, f, th, &s),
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

/// Value arc with a soft glow underneath.
fn glow_arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, width: f32, col: Color32) {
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
fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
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
        p.text(body.right_top(), Align2::RIGHT_TOP, format!("{:.0}%", sh.level * 100.0), display(s.big), th.text);
    }

    // ship glyph, filled by hull health; two triangles because the arrow shape is concave
    let fill = v.health.map_or(th.panel, |h| level_col(th, h).gamma_multiply(0.2 + 0.6 * h));
    let stroke = Stroke::new(1.5, th.primary);
    let nose = c + vec2(0.0, -glyph);
    let tail = c + vec2(0.0, glyph * 0.45);
    let right = c + vec2(glyph * 0.75, glyph * 0.85);
    let left = c + vec2(-glyph * 0.75, glyph * 0.85);
    p.add(Shape::convex_polygon(vec![nose, right, tail], fill, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![nose, tail, left], fill, Stroke::NONE));
    p.add(Shape::closed_line(vec![nose, right, tail, left], stroke));
    if let Some(h) = v.health {
        let at = pos2(body.left(), body.bottom());
        p.text(at, Align2::LEFT_BOTTOM, format!("{} {:.0}%", tr("HÜLLE"), h * 100.0), font(s.small), level_col(th, h));
    }
}

fn flight(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    let ground = veh(f).is_some_and(|v| matches!(v.r#type(), VehicleType::Ground | VehicleType::Gravlev | VehicleType::Boat));
    let max = if ground { 60.0 } else { 1200.0 };

    let d = body.height().min(body.width() * 0.6);
    let dial = Rect::from_center_size(pos2(body.left() + d / 2.0, body.center().y), vec2(d, d));
    let c = dial.center();
    let rad = d / 2.0 - 2.0;
    let width = (rad * 0.11).clamp(4.0, 12.0);
    let r = rad - width / 2.0;
    let ratio = (i.speed / max).clamp(0.0, 1.0);
    arc(p, c, r, 135.0, 405.0, Stroke::new(width, track(th)));
    if ratio > 0.0 {
        glow_arc(p, c, r, 135.0, 135.0 + 270.0 * ratio, width, th.primary);
    }
    for k in 0..=10 {
        let a = (135.0 + 27.0 * k as f32).to_radians();
        let (r0, r1) = (r - width * 1.7, r - width * if k % 5 == 0 { 0.6 } else { 1.1 });
        p.line_segment([c + Vec2::angled(a) * r0, c + Vec2::angled(a) * r1], Stroke::new(1.0, th.primary.gamma_multiply(0.6)));
    }
    if let Some(b) = &i.boost {
        let col = if b.engaged { th.warn } else { th.accent };
        let rb = r - width * 2.4;
        arc(p, c, rb, 135.0, 405.0, Stroke::new(width * 0.45, track(th)));
        if b.reserves > 0.0 {
            arc(p, c, rb, 135.0, 135.0 + 270.0 * b.reserves.clamp(0.0, 1.0), Stroke::new(width * 0.45, col));
        }
    }
    p.text(c, Align2::CENTER_CENTER, format!("{:.0}", i.speed), display(s.big * 1.2), th.text);
    p.text(c + vec2(0.0, s.big * 0.9), Align2::CENTER_CENTER, "m/s", font(s.small), th.primary);

    // right column: altitude readouts and vertical-speed bar
    let col = Rect::from_min_max(pos2(dial.right() + 10.0, body.top()), body.right_bottom());
    if col.width() < 60.0 {
        return;
    }
    let vsi_w = 10.0;
    let vsi = Rect::from_min_max(pos2(col.right() - vsi_w, col.top()), col.right_bottom());
    p.rect_filled(vsi, 1.0, track(th));
    let mid = vsi.center().y;
    let v = (i.vertical_speed_indicator / 50.0).clamp(-1.0, 1.0);
    let fill = Rect::from_x_y_ranges(vsi.x_range(), if v >= 0.0 { mid - v * vsi.height() / 2.0..=mid } else { mid..=mid - v * vsi.height() / 2.0 });
    p.rect_filled(fill, 1.0, th.primary);
    p.line_segment([pos2(vsi.left() - 3.0, mid), pos2(vsi.right() + 3.0, mid)], Stroke::new(1.0, th.text));

    let rows = [
        ("ALT", i.altitude.map_or("—".into(), |a| distance(a as f64))),
        ("RADAR", distance(i.radar_altitude as f64)),
        ("V/S", format!("{:+.0} m/s", i.vertical_speed_indicator)),
    ];
    let row_h = col.height() / rows.len() as f32;
    for (k, (label, value)) in rows.iter().enumerate() {
        let y = col.top() + k as f32 * row_h;
        p.text(pos2(col.left(), y + row_h * 0.15), Align2::LEFT_TOP, *label, font(s.small), th.primary);
        p.text(pos2(col.left(), y + row_h * 0.15 + s.small + 2.0), Align2::LEFT_TOP, value, display(s.big * 0.75), th.text);
    }
}

fn heading(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    let hdg = i.heading.rem_euclid(360.0);
    let span = 120.0;
    let px = body.width() / span;
    let base = body.bottom() - 2.0;
    let tick = (body.height() * 0.22).clamp(6.0, 20.0);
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
            let label = match d.rem_euclid(360) {
                0 => "N".to_string(),
                90 => "O".to_string(),
                180 => "S".to_string(),
                270 => "W".to_string(),
                n => format!("{:02}", n / 10),
            };
            p.text(pos2(x, base - len - 2.0), Align2::CENTER_BOTTOM, tr(&label), font(s.small), th.text);
        }
    }
    let c = body.center().x;
    let m = tick * 0.5;
    p.add(Shape::convex_polygon(vec![pos2(c, base - m), pos2(c + m * 0.7, base), pos2(c - m * 0.7, base)], th.accent, Stroke::NONE));
    p.text(pos2(c, body.top()), Align2::CENTER_TOP, format!("{hdg:03.0}°"), display(s.big), th.accent);
}

fn fuel(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(i) = instr(f) else { return };
    let rows: Vec<(&str, f32)> = [
        ("H2", Some(i.hydrogen_fuel)),
        ("QT", i.quantum_fuel),
        ("BOOST", i.boost.as_ref().map(|b| b.reserves)),
    ]
    .into_iter()
    .filter_map(|(l, v)| v.map(|v| (l, v)))
    .collect();
    let row_h = body.height() / rows.len().max(1) as f32;
    let label_w = s.small * 4.0;
    let pct_w = s.small * 3.2;
    for (k, (label, v)) in rows.iter().enumerate() {
        let y = body.top() + k as f32 * row_h + row_h / 2.0;
        p.text(pos2(body.left(), y), Align2::LEFT_CENTER, *label, font(s.small), th.primary);
        p.text(pos2(body.right(), y), Align2::RIGHT_CENTER, format!("{:.0}%", v * 100.0), display(s.small), th.text);
        let h = (row_h * 0.38).clamp(5.0, 14.0);
        let r = Rect::from_min_max(pos2(body.left() + label_w, y - h / 2.0), pos2(body.right() - pct_w, y + h / 2.0));
        bar(p, r, *v, level_col(th, *v), th);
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
        p.text(r.center(), Align2::CENTER_CENTER, *label, font((h * 0.4).clamp(9.0, 16.0)), text);
    }
}

fn quantum(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(q) = veh(f).and_then(|v| v.quantum_travel.as_ref()) else { return };
    let (state, col) = match q.state() {
        QuantumTravelState::Off => ("AUS", th.text.gamma_multiply(0.5)),
        QuantumTravelState::Idle => ("BEREIT", th.primary),
        QuantumTravelState::Aligning => ("AUSRICHTEN", th.warn),
        QuantumTravelState::Traveling => ("SPRUNG", th.accent),
        QuantumTravelState::Cooldown => ("COOLDOWN", th.warn),
        _ => ("—", th.text),
    };
    p.text(body.left_top(), Align2::LEFT_TOP, tr(state), display(s.big * 0.8), col);
    if let Some(d) = &q.destination {
        p.text(pos2(body.left(), body.top() + s.big + 2.0), Align2::LEFT_TOP, &d.display_name, font(s.small * 1.1), th.text);
    }
    let mut right = Vec::new();
    if let Some(m) = q.remaining_distance_m {
        right.push(distance(m));
    }
    if let Some(e) = q.eta_seconds {
        right.push(format!("ETA {:.0} s", e));
    }
    for (k, line) in right.iter().enumerate() {
        p.text(pos2(body.right(), body.top() + k as f32 * (s.small + 4.0)), Align2::RIGHT_TOP, line, font(s.small), th.text);
    }
    let h = (body.height() * 0.1).clamp(4.0, 8.0);
    for (k, (label, v)) in [("SPOOL", q.spool_ratio), ("KAL", q.calibration_ratio)].iter().enumerate() {
        let y = body.bottom() - (1 - k) as f32 * (h + s.small * 0.9) - h;
        p.text(pos2(body.left(), y + h / 2.0), Align2::LEFT_CENTER, tr(label), font(s.small * 0.85), th.primary);
        bar(p, Rect::from_min_max(pos2(body.left() + s.small * 4.0, y), pos2(body.right(), y + h)), *v, th.accent, th);
    }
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
        p.text(pos2(list.left() + 20.0, y), Align2::LEFT_CENTER, &x.name, font(s.small * 1.1), col);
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
    let rings: Vec<(&str, f32)> = [
        ("GESUNDHEIT", v.health.as_ref()),
        ("O2", v.oxygen.as_ref()),
        ("HUNGER", v.hunger.as_ref()),
        ("DURST", v.thirst.as_ref()),
    ]
    .into_iter()
    .filter_map(|(l, g)| g.map(|g| (l, ratio(g))))
    .collect();
    let d = body.height().min(body.width() * 0.5);
    let c = pos2(body.left() + d / 2.0, body.center().y);
    let width = (d * 0.075).clamp(3.0, 12.0);
    for (k, (_, val)) in rings.iter().enumerate() {
        let r = d / 2.0 - width / 2.0 - k as f32 * (width + 3.0);
        if r <= width {
            break;
        }
        arc(p, c, r, -90.0, 270.0, Stroke::new(width, track(th)));
        if *val > 0.0 {
            glow_arc(p, c, r, -90.0, -90.0 + 360.0 * val, width, level_col(th, *val));
        }
    }
    let legend = Rect::from_min_max(pos2(body.left() + d + 12.0, body.top()), body.right_bottom());
    let row_h = legend.height() / rings.len().max(1) as f32;
    for (k, (label, val)) in rings.iter().enumerate() {
        let y = legend.top() + k as f32 * row_h + row_h / 2.0;
        p.circle_filled(pos2(legend.left() + 4.0, y), 4.0, level_col(th, *val));
        p.text(pos2(legend.left() + 14.0, y), Align2::LEFT_CENTER, tr(label), font(s.small), th.primary);
        p.text(pos2(legend.right(), y), Align2::RIGHT_CENTER, format!("{:.0}%", val * 100.0), display(s.small * 1.2), th.text);
    }
}

/// Stylised ECG beat, `phase` in 0..1.
fn ekg(phase: f32) -> f32 {
    let g = |c: f32, w: f32, a: f32| a * (-((phase - c) / w).powi(2)).exp();
    g(0.15, 0.03, 0.12) - g(0.29, 0.01, 0.15) + g(0.32, 0.012, 1.0) - g(0.35, 0.012, 0.3) + g(0.55, 0.05, 0.25)
}

fn pulse(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes, now: f64) {
    let Some(v) = actor(f).and_then(|a| a.vitals.as_ref()) else { return };
    let bpm = v.heart_rate.max(1.0);
    let text_w = s.big * 3.0;
    let trace = Rect::from_min_max(body.min, pos2(body.right() - text_w, body.bottom()));
    let secs = 3.0;
    let mid = trace.center().y + trace.height() * 0.2;
    let amp = trace.height() * 0.7;
    let pts: Vec<Pos2> = (0..=(trace.width() as usize / 2))
        .map(|k| {
            let x = trace.left() + k as f32 * 2.0;
            let t = now as f32 - (trace.right() - x) / trace.width() * secs;
            pos2(x, mid - ekg((t * bpm / 60.0).rem_euclid(1.0)) * amp)
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(1.5, th.primary)));
    let col = if bpm > 150.0 || bpm < 40.0 { th.warn } else { th.text };
    p.text(pos2(body.right(), body.center().y), Align2::RIGHT_CENTER, format!("{bpm:.0}"), display(s.big * 1.2), col);
    p.text(pos2(body.right(), body.center().y + s.big * 0.8), Align2::RIGHT_TOP, "bpm", font(s.small), th.primary);
}

fn power(p: &Painter, body: Rect, f: &Frame, th: &Theme, s: &Sizes) {
    let Some(pw) = veh(f).and_then(|v| v.power.as_ref()) else { return };
    let items = [
        ("REAKTOR", pw.powerplants),
        ("ANTRIEB", pw.engines),
        ("WAFFEN", pw.weapons),
        ("KÜHLER", pw.coolers),
        ("LEBEN", pw.life_support),
        ("GRAV", pw.gravity_generators),
        ("SENSOR", pw.sensors),
        ("SCHILD-G", pw.shield_generators),
        ("EMITTER", pw.shield_emitters),
    ];
    let cols = if body.width() / items.len() as f32 >= s.small * 4.5 { items.len() } else { 5 };
    let rows = items.len().div_ceil(cols);
    let gap = 6.0;
    let w = (body.width() - gap * (cols - 1) as f32) / cols as f32;
    let h = (body.height() - gap * (rows - 1) as f32) / rows as f32;
    // bus line from the reactor through every consumer
    let bus = if pw.powerplants { th.primary } else { th.text.gamma_multiply(0.3) };
    for row in 0..rows {
        let y = body.top() + row as f32 * (h + gap) + h * 0.3;
        p.line_segment([pos2(body.left() + w / 2.0, y), pos2(body.right() - w / 2.0, y)], Stroke::new(2.0, bus));
    }
    for (k, (label, on)) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(body.left() + (k % cols) as f32 * (w + gap), body.top() + (k / cols) as f32 * (h + gap)),
            vec2(w, h),
        );
        let node = pos2(r.center().x, r.top() + h * 0.3);
        let rad = (h * 0.18).clamp(5.0, 14.0);
        if *on {
            p.circle_filled(node, rad, th.primary);
        } else {
            p.circle_filled(node, rad, th.bg);
            p.circle_stroke(node, rad, Stroke::new(1.5, th.text.gamma_multiply(0.35)));
        }
        let col = if *on { th.text } else { th.text.gamma_multiply(0.45) };
        p.text(pos2(r.center().x, r.bottom()), Align2::CENTER_BOTTOM, tr(label), font((s.small * 0.9).min(w / 5.0)), col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ekg_peaks_at_r_wave() {
        assert!(ekg(0.32) > 0.9);
        assert!(ekg(0.9).abs() < 0.05);
    }
}
