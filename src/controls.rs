//! Controls of the settings sheet. They take everything from the theme they are given: colours, corners, fonts.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::i18n::tr;
use crate::paint::{display, outline, text_in};
use crate::skin::Skin;
use crate::theme::{legible, Theme};

/// Text that steps back (`a` = how strong), still readable on the sheet, which some skins have light.
fn quiet(th: &Theme, a: f32) -> Color32 {
    let ground = th.bg.lerp_to_gamma(th.panel, 0.5);
    legible(ground.lerp_to_gamma(th.text, a), th.text, &[ground, th.bg], 4.6)
}

/// Background of the settings sheet: opaque panel, the skin's pattern, glowing left edge with accent ticks.
pub fn sheet_bg(p: &egui::Painter, r: Rect, skin: &dyn Skin, th: &Theme) {
    p.rect_filled(r, 0.0, th.bg.lerp_to_gamma(th.panel, 0.5));
    skin.pattern(p, r, th);
    let glow = Rect::from_min_size(r.min, vec2(48.0, r.height()));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(glow.left_top(), th.primary.gamma_multiply(0.14));
    mesh.colored_vertex(glow.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(glow.right_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(glow.left_bottom(), th.primary.gamma_multiply(0.14));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
    p.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.5, th.primary));
    for y in [r.top(), r.bottom() - 90.0] {
        p.line_segment([pos2(r.left() + 1.5, y), pos2(r.left() + 1.5, y + 90.0)], Stroke::new(4.0, th.accent));
    }
}

/// Bigger type and theme-coloured, slightly angular controls inside the settings sheet.
pub fn sheet_style(ui: &mut Ui, th: &Theme) {
    let st = ui.style_mut();
    st.text_styles.insert(egui::TextStyle::Body, FontId::proportional(17.0));
    st.text_styles.insert(egui::TextStyle::Button, FontId::proportional(17.0));
    st.text_styles.insert(egui::TextStyle::Small, FontId::proportional(13.5));
    st.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(15.0));
    st.spacing.interact_size.y = 40.0;
    st.spacing.item_spacing = vec2(10.0, 8.0);
    st.spacing.button_padding = vec2(12.0, 8.0);
    let v = &mut st.visuals;
    v.extreme_bg_color = th.bg;
    v.selection.stroke = Stroke::new(1.5, th.accent);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(2);
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, th.primary.gamma_multiply(0.4));
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, th.primary);
}

/// Title, version and close button; true when the close button was clicked.
pub fn sheet_header(ui: &mut Ui, th: &Theme) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
    let close = Rect::from_center_size(pos2(r.right() - 20.0, r.top() + 40.0), vec2(40.0, 40.0));
    let resp = ui.interact(close, egui::Id::unique("settings_close"), Sense::click());
    let p = ui.painter();
    let title = th.word(tr("Settings"));
    let room = close.left() - r.left() - 16.0;
    let size = (24.0 * room / p.layout_no_wrap(title.clone(), display(24.0), th.ink).size().x.max(1.0)).clamp(12.0, 24.0);
    p.text(pos2(r.left(), r.top() + 32.0), Align2::LEFT_CENTER, title, display(size), th.ink);
    p.text(
        pos2(r.left(), r.top() + 58.0),
        Align2::LEFT_CENTER,
        concat!("StarMFD v", env!("CARGO_PKG_VERSION")),
        FontId::proportional(13.5),
        quiet(th, 0.5),
    );
    let col = if resp.hovered() { th.accent } else { th.text.gamma_multiply(0.7) };
    if resp.hovered() {
        p.add(Shape::convex_polygon(outline(close, th.corner), th.primary.gamma_multiply(0.15), Stroke::new(1.0, th.primary)));
    }
    let x = close.shrink(13.0);
    p.line_segment([x.left_top(), x.right_bottom()], Stroke::new(2.0, col));
    p.line_segment([x.right_top(), x.left_bottom()], Stroke::new(2.0, col));
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, th.primary.gamma_multiply(0.35)));
    p.line_segment([r.left_bottom(), r.left_bottom() + vec2(64.0, 0.0)], Stroke::new(2.5, th.accent));
    resp.on_hover_text(tr("Close")).clicked()
}

/// Section heading: accent marker, display font, rule to the right edge.
pub fn section(ui: &mut Ui, th: &Theme, title: &str) {
    ui.add_space(18.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    let y = r.center().y;
    p.rect_filled(Rect::from_min_size(pos2(r.left(), y - 7.0), vec2(4.0, 14.0)), 0.0, th.accent);
    let g = p.layout_no_wrap(th.word(title), display(14.0), th.ink);
    let end = r.left() + 14.0 + g.size().x;
    p.galley(pos2(r.left() + 14.0, y - g.size().y / 2.0), g, th.ink);
    if end + 12.0 < r.right() {
        p.line_segment([pos2(end + 12.0, y), pos2(r.right(), y)], Stroke::new(1.0, th.primary.gamma_multiply(0.3)));
    }
    ui.add_space(4.0);
}

pub fn caption(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).size(13.5).color(quiet(th, 0.6)));
}

/// Settings row with a sliding switch in the theme's corner style; true when it was flipped.
pub fn toggle(ui: &mut Ui, th: &Theme, on: &mut bool, label: &str, hint: Option<&str>) -> bool {
    let w = ui.available_width();
    let sw = vec2(50.0, 26.0);
    let text_w = w - sw.x - 32.0;
    let title = ui.painter().layout(label.to_string(), FontId::proportional(17.0), th.text, text_w);
    let sub = hint.map(|h| ui.painter().layout(h.to_string(), FontId::proportional(13.5), quiet(th, 0.55), text_w));
    let text_h = title.size().y + sub.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, (text_h + 20.0).max(50.0)), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, 2.0, th.primary.gamma_multiply(0.08));
    }
    let mut y = r.center().y - text_h / 2.0;
    let title_h = title.size().y;
    p.galley(pos2(r.left() + 10.0, y), title, th.text);
    y += title_h + 3.0;
    if let Some(g) = sub {
        p.galley(pos2(r.left() + 10.0, y), g, th.text);
    }
    let s = Rect::from_center_size(pos2(r.right() - 10.0 - sw.x / 2.0, r.center().y), sw);
    let edge = th.primary.gamma_multiply(0.5).lerp_to_gamma(th.accent, t);
    p.add(Shape::convex_polygon(outline(s, th.corner), th.bg.lerp_to_gamma(th.accent.gamma_multiply(0.45), t), Stroke::new(1.0, edge)));
    let knob = Rect::from_center_size(pos2(egui::lerp(s.left() + 13.0..=s.right() - 13.0, t), s.center().y), vec2(18.0, 18.0));
    if t > 0.01 {
        p.circle_filled(knob.center(), 15.0, th.accent.gamma_multiply(0.18 * t));
    }
    p.add(Shape::convex_polygon(outline(knob, th.corner), th.text.gamma_multiply(0.6).lerp_to_gamma(th.text, t), Stroke::NONE));
    resp.changed()
}

/// Segmented selector; the highlight slides to the chosen option. True on change.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, value: &mut T, options: &[(T, &str)]) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let cw = r.width() / options.len() as f32;
    let sel = options.iter().position(|(v, _)| v == value).unwrap_or(0);
    let x = ui.ctx().animate_value_with_time(resp.id, sel as f32, 0.18);
    let p = ui.painter();
    p.add(Shape::convex_polygon(outline(r, th.corner), th.bg, Stroke::new(1.0, th.primary.gamma_multiply(0.4))));
    let hi = Rect::from_min_size(pos2(r.left() + x * cw, r.top()), vec2(cw, r.height())).shrink(4.0);
    p.add(Shape::convex_polygon(outline(hi, th.corner), th.primary.gamma_multiply(0.3), Stroke::new(1.0, th.primary)));
    p.line_segment([pos2(hi.left() + 12.0, hi.bottom() - 4.0), pos2(hi.right() - 12.0, hi.bottom() - 4.0)], Stroke::new(2.0, th.accent));
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + i as f32 * cw, r.top()), vec2(cw, r.height()));
        let c = ui.interact(cell, resp.id.with(i), Sense::click());
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, v == value, *label));
        if c.clicked() && v != value {
            *value = *v;
            changed = true;
        }
        let col = if i == sel { th.text } else { quiet(th, if c.hovered() { 0.85 } else { 0.55 }) };
        p.text(cell.center(), Align2::CENTER_CENTER, *label, FontId::proportional(16.0), col);
    }
    changed
}

/// Grid of choices, for more options than a `segmented` row holds. True on change.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, value: &mut T, options: &[(T, &str)], cols: usize) -> bool {
    let (gap, h) = (6.0, 40.0);
    let rows = options.len().div_ceil(cols);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (h + gap) - gap), Sense::hover());
    let cw = (r.width() - gap * (cols - 1) as f32) / cols as f32;
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + (i % cols) as f32 * (cw + gap), r.top() + (i / cols) as f32 * (h + gap)), vec2(cw, h));
        let c = ui.interact(cell, resp.id.with(i), Sense::click());
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, v == value, *label));
        if c.clicked() && v != value {
            *value = *v;
            changed = true;
        }
        let t = ui.ctx().animate_bool_with_time(resp.id.with(("on", i)), v == value, 0.18);
        let p = ui.painter();
        let edge = th.primary.gamma_multiply(if c.hovered() { 0.8 } else { 0.4 }).lerp_to_gamma(th.primary, t);
        p.add(Shape::convex_polygon(outline(cell, th.corner), th.bg.lerp_to_gamma(th.primary, 0.3 * t), Stroke::new(1.0, edge)));
        if t > 0.01 {
            let y = cell.bottom() - 4.0;
            p.line_segment([pos2(cell.left() + 12.0, y), pos2(cell.right() - 12.0, y)], Stroke::new(2.0, th.accent.gamma_multiply(t)));
        }
        // long names (makers) shrink instead of running into the next cell
        text_in(p, cell.center(), Align2::CENTER_CENTER, label, 16.0, cw - 16.0, FontId::proportional, quiet(th, 0.55 + 0.45 * t));
    }
    changed
}
