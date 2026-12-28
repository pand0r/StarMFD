//! Tests of the looks: every skin draws every page at every size, without a window.

use std::collections::HashMap;

use eframe::egui::epaint::{ImageData, Primitive, TextShape};
use eframe::egui::{TextureId, Vec2};

use super::*;
use crate::demo::Sim;
use crate::proto::v1::{ActorCrewRole, ActorOperatorMode};
use crate::skin::SKINS;

/// The app without a window: feeds it frames of a simulator of its own at a fixed clock.
pub struct Rig {
    pub app: App,
    pub ctx: egui::Context,
    pub sim: Sim,
    pub t: f64,
    pub size: Vec2,
    /// Puts the player into this operator mode; the demo has no situation for scanning.
    mode: Option<ActorOperatorMode>,
    /// The demo never stalls.
    stall: bool,
    /// In this seat of a vehicle with guns and shields; the demo's rover has neither.
    tank: Option<ActorCrewRole>,
    stats: stats::Stats,
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
}

impl Rig {
    pub fn new(size: Vec2) -> Self {
        let ctx = egui::Context::default();
        let opts = Options { app_name: "test".into(), demo: true, fullscreen: false, headless: false };
        let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), opts);
        Self { app, ctx, sim: Sim::new(), t: 0.0, size, mode: None, stall: false, tank: None, stats: Default::default(), textures: HashMap::new() }
    }

    fn dressed(size: Vec2, skin: &'static dyn Skin, scenario: Scenario, maker: &str) -> Self {
        let mut rig = Self::new(size);
        rig.app.skin = skin;
        skin::install_fonts(&rig.ctx, skin.fonts());
        rig.sim.scenario = scenario;
        rig.sim.manufacturer = maker.into();
        let entry = |at_s, what: &str, name: &str, notice| stats::Entry { at_s, what: what.into(), name: name.into(), notice };
        rig.stats = stats::Stats {
            in_game_s: 1300,
            seated_s: 700,
            earned: 48_500,
            log: vec![
                entry(0, "ARRIVED", "Lorville", false),
                entry(35, "ARMISTICE", "", true),
                entry(410, "BOARDED", "Demo Cutlass", false),
                entry(630, "LEFT ARMISTICE", "", true),
                entry(1190, "DIED", "", false),
                entry(1290, "JURISDICTION", "Hurston Dynamics", true),
            ],
            log_rev: 6,
            h2_held: Some(0.62),
            qt_held: Some(0.73),
            ..Default::default()
        };
        rig
    }

    fn frame(&mut self) -> Frame {
        let mut f = self.sim.frame();
        if let (Some(m), Some(s)) = (self.mode, f.actor.as_mut().and_then(|a| a.state.as_mut())) {
            s.operator_mode = Some(m as i32);
        }
        if let Some(role) = self.tank {
            let mut armed = Sim::new();
            armed.scenario = Scenario::Gunner;
            let armed = armed.frame();
            let state = |f: Frame| f.vehicle.unwrap().state.unwrap();
            f.actor.as_mut().unwrap().state.as_mut().unwrap().crew_role = role as i32;
            f.vehicle.as_mut().unwrap().state.as_mut().unwrap().shields = state(armed.clone()).shields;
            f.weapons = armed.weapons;
        }
        if self.stall {
            f.force_feedback.get_or_insert_default().stick_shaker = 0.5;
        }
        f
    }

    /// One frame, 50 ms after the last one; returns what it painted.
    pub fn step(&mut self, events: Vec<egui::Event>) -> Vec<ClippedShape> {
        self.t += 0.05;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            events,
            ..Default::default()
        };
        let mut out = self.ctx.clone().run_ui(input, |ui| {
            let frame = self.frame();
            self.app.watch(Some(&frame), self.t);
            self.stats.helmet = Some(self.sim.helmet() as i32);
            self.app.show(ui, Some(frame), self.stats.clone());
        });
        for (id, deltas) in out.textures_delta.set.drain() {
            for delta in deltas {
                let ImageData::Color(image) = &delta.image;
                match delta.pos {
                    None => drop(self.textures.insert(id, (image.resolution(), image.pixels().to_vec()))),
                    Some([x, y]) => {
                        let ([w, _], pixels) = self.textures.get_mut(&id).unwrap();
                        for (row, line) in image.pixels().chunks(image.resolution()[0]).enumerate() {
                            let at = (y + row) * *w + x;
                            pixels[at..at + line.len()].copy_from_slice(line);
                        }
                    }
                }
            }
        }
        out.textures_delta.clear();
        out.shapes
    }

    pub fn press(&mut self, pos: egui::Pos2, pressed: bool) -> Vec<ClippedShape> {
        self.step(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
        ])
    }

    /// Taps the text `what`, else the lowest that contains it.
    fn tap(&mut self, what: &str) {
        let shapes = self.step(vec![]);
        let hit = |(clip, t): &(Rect, TextShape)| {
            let c = t.galley.rect.translate(t.pos.to_vec2()).center();
            let (text, what) = (t.galley.text().to_lowercase(), what.to_lowercase());
            (text.contains(&what) && clip.contains(c)).then_some((text == what, c))
        };
        let at = texts(&shapes).iter().filter_map(hit).max_by(|a, b| a.0.cmp(&b.0).then(a.1.y.total_cmp(&b.1.y))).unwrap_or_else(|| panic!("no {what} on the page")).1;
        self.press(at, true);
        self.press(at, false);
        self.step(vec![]);
    }

    /// Turns panel `i` to a page.
    fn turn(&mut self, i: usize, page: PageId) {
        let key = (self.app.switch.0, self.app.switch.1);
        self.app.panels[i].chosen.insert(key, page);
    }

    /// Runs until fades and the reboot effect are over.
    fn settle(&mut self) -> Vec<ClippedShape> {
        for _ in 0..34 {
            self.step(vec![]);
        }
        self.step(vec![])
    }

    /// Rasterises shapes into pixels, like the GPU would (gamma space, premultiplied).
    fn pixels(&self, shapes: Vec<ClippedShape>) -> Vec<[f32; 4]> {
        let (w, h) = (self.size.x as usize, self.size.y as usize);
        let mut out = vec![[0.0, 0.0, 0.0, 1.0f32]; w * h];
        for part in self.ctx.tessellate(shapes, 1.0) {
            let Primitive::Mesh(m) = part.primitive else { continue };
            let ([tw, th], tex) = &self.textures[&m.texture_id];
            let clip = part.clip_rect;
            let texel = |x: isize, y: isize| tex[y.clamp(0, *th as isize - 1) as usize * tw + x.clamp(0, *tw as isize - 1) as usize].to_array();
            for tri in m.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|k| m.vertices[tri[k] as usize]);
                let edge = |p: egui::Pos2, q: egui::Pos2, x: f32, y: f32| (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x);
                let area = edge(a.pos, b.pos, c.pos.x, c.pos.y);
                if area == 0.0 {
                    continue;
                }
                let bounds = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
                // solid colour: skip the texture
                let flat = a.uv == b.uv && b.uv == c.uv;
                for y in bounds.top().floor().max(0.0) as usize..(bounds.bottom().ceil().max(0.0) as usize).min(h) {
                    for x in bounds.left().floor().max(0.0) as usize..(bounds.right().ceil().max(0.0) as usize).min(w) {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        if !clip.contains(pos2(px, py)) {
                            continue;
                        }
                        let k = [edge(b.pos, c.pos, px, py) / area, edge(c.pos, a.pos, px, py) / area, edge(a.pos, b.pos, px, py) / area];
                        // the shared edge of two triangles belongs to one of them
                        if k[0] < 0.0 || k[1] < 0.0 || k[2] <= 0.0 {
                            continue;
                        }
                        let [ca, cb, cc] = [a.color, b.color, c.color].map(|c| c.to_array());
                        let mut col = [0, 1, 2, 3].map(|i| (ca[i] as f32 * k[0] + cb[i] as f32 * k[1] + cc[i] as f32 * k[2]) / 255.0);
                        if !flat {
                            let u = (a.uv.x * k[0] + b.uv.x * k[1] + c.uv.x * k[2]) * *tw as f32 - 0.5;
                            let v = (a.uv.y * k[0] + b.uv.y * k[1] + c.uv.y * k[2]) * *th as f32 - 0.5;
                            let (fu, fv) = (u - u.floor(), v - v.floor());
                            let (iu, iv) = (u.floor() as isize, v.floor() as isize);
                            let t = [texel(iu, iv), texel(iu + 1, iv), texel(iu, iv + 1), texel(iu + 1, iv + 1)];
                            for (i, col) in col.iter_mut().enumerate() {
                                let t = t.map(|t| t[i] as f32 / 255.0);
                                *col *= (t[0] * (1.0 - fu) + t[1] * fu) * (1.0 - fv) + (t[2] * (1.0 - fu) + t[3] * fu) * fv;
                            }
                        }
                        let dst = &mut out[y * w + x];
                        for i in 0..4 {
                            dst[i] = col[i] + dst[i] * (1.0 - col[3]);
                        }
                    }
                }
            }
        }
        out
    }
}

/// Every text with what it is clipped to.
fn texts(shapes: &[ClippedShape]) -> Vec<(Rect, TextShape)> {
    fn walk(s: &Shape, clip: Rect, out: &mut Vec<(Rect, TextShape)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            Shape::Text(t) => out.push((clip, t.clone())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut out));
    out
}

/// The game's texts as they stand after we wrote them, before a patch or after it.
fn written(patched: bool) -> gametext::Now {
    gametext::Now {
        status: Some(gametext::Status::Written { made_with: 0, patched }),
        game: Some(r"D:\Games\StarCitizen\LIVE".into()),
        result: Some(Err("a reason".into())),
        ..Default::default()
    }
}

/// The settings about the game's texts read in every skin, whatever their state.
#[test]
fn the_text_settings_read() {
    let part = |n: usize, skin: &'static dyn Skin| {
        let mut bad = Vec::new();
        for (j, now) in [written(true), written(false), Default::default(), gametext::Now { status: Some(gametext::Status::Untouched), ..Default::default() }].into_iter().enumerate() {
            // high enough for the whole sheet
            let mut rig = Rig::dressed(vec2([640.0, 420.0][j % 2], 2700.0), skin, Scenario::OnFoot, theme::THEMES[(n * 4 + j) % theme::THEMES.len()].1.name);
            i18n::set_german((n + j) % 2 == 0);
            rig.app.show_settings = true;
            rig.app.host.texts.show(now);
            let mut shapes = rig.settle();
            assert!(uncover(&mut shapes, &rig.app.applied.unwrap().word(tr("Settings"))), "no settings");
            // only the sheet's own section counts here
            let all = texts(&shapes);
            let y = |what: &str| all.iter().find(|(_, t)| t.galley.text().eq_ignore_ascii_case(what)).map(|(_, t)| t.pos.y).unwrap_or_else(|| panic!("no {what}"));
            let (from, to) = (y(tr("Texts in the game")), y("iPad / Browser"));
            shapes.retain(|s| !matches!(&s.shape, Shape::Text(t) if t.pos.y < from || t.pos.y >= to));
            check(&rig, shapes, &format!("{} {j}", skin.id()), &mut bad);
        }
        bad
    };
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = SKINS.iter().copied().enumerate().map(|(n, skin)| s.spawn(move || part(n, skin))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// Pages of a look as pictures, to judge it without opening a window:
/// `SNAP="glass,2,Aegis,632x740,Pilot,en;…" SNAP_OUT=sheet.png cargo test snap -- --ignored`
/// (skin, index into `Scenario::ALL`, maker, size, pages of the panels joined by `+`; then as needed
/// language, `settings` or a held point `x:y`, steps, actions joined by `+`, `stall`, or `@text` to tap a text).
#[test]
#[ignore]
fn snap() {
    let specs = std::env::var("SNAP").unwrap();
    let cols: usize = std::env::var("SNAP_COLS").ok().and_then(|c| c.parse().ok()).unwrap_or(2);
    let mut shots = Vec::new();
    for spec in specs.split(';') {
        let v: Vec<&str> = spec.split(',').collect();
        let (w, h) = v[3].split_once('x').unwrap();
        let size = vec2(w.parse().unwrap(), h.parse().unwrap());
        let pages: Vec<&str> = v[4].split('+').filter(|p| !p.is_empty()).collect();
        let mut rig = Rig::dressed(size, skin::by_id(v[0]), Scenario::ALL[v[1].parse::<usize>().unwrap()], v[2]);
        // the app starts in English
        i18n::set_german(v.get(5) == Some(&"de"));
        rig.app.one_panel = pages.len() == 1;
        rig.mode = pages.contains(&"Scan").then_some(ActorOperatorMode::Scanning);
        rig.tank = match v.get(8) {
            Some(&"tank") => Some(ActorCrewRole::Pilot),
            Some(&"turret") => Some(ActorCrewRole::Gunner),
            _ => None,
        };
        rig.app.show_debug = pages.contains(&"Debug");
        rig.app.show_settings = v.get(6) == Some(&"settings");
        rig.app.host.texts.show(written(true));
        rig.app.deck.favs = ["emote_salute", "emote_cheer", "emote_sit"].map(String::from).to_vec().into();
        rig.step(vec![]);
        rig.step(vec![]);
        let all = {
            let mut p = context::pages(Some(&rig.frame()));
            p.push(PageId::Debug);
            p
        };
        for (i, name) in pages.iter().enumerate() {
            rig.turn(i, *all.iter().find(|p| p.label() == *name).unwrap_or_else(|| panic!("{name} not in {all:?}")));
        }
        // "action+action", or stall; tank and turret are the seats of an armed ground vehicle
        for what in v.get(8).iter().flat_map(|a| a.split('+')) {
            match what {
                "stall" => rig.stall = true,
                "tank" | "turret" => {}
                a if a.starts_with('@') => rig.tap(&a[1..]),
                a => rig.sim.apply(a),
            }
        }
        // a scenario takes some seconds to fill the crash monitor and the curves
        for _ in 0..v.get(7).and_then(|n| n.parse().ok()).unwrap_or(30) {
            rig.step(vec![]);
        }
        // hold the pointer down somewhere: "x:y"
        if let Some((x, y)) = v.get(6).and_then(|p| p.split_once(':')) {
            rig.press(pos2(x.parse().unwrap(), y.parse().unwrap()), true);
            (0..8).for_each(|_| drop(rig.step(vec![])));
        }
        let shapes = rig.settle();
        shots.push((size, rig.pixels(shapes)));
    }
    let gap = 12.0;
    let rows: Vec<_> = shots.chunks(cols).collect();
    let width = rows.iter().map(|r| r.iter().map(|s| s.0.x + gap).sum::<f32>()).fold(0.0, f32::max) as usize;
    let height = rows.iter().map(|r| r.iter().map(|s| s.0.y + gap).fold(0.0, f32::max)).sum::<f32>() as usize;
    let mut rgba = vec![255u8; width * height * 4];
    let mut y0 = 0;
    for row in rows {
        let mut x0 = 0;
        for (size, px) in row {
            let w = size.x as usize;
            for (i, c) in px.iter().enumerate() {
                let at = ((y0 + i / w) * width + x0 + i % w) * 4;
                for k in 0..3 {
                    rgba[at + k] = (c[k].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            x0 += w + gap as usize;
        }
        y0 += (row.iter().map(|s| s.0.y).fold(0.0, f32::max) + gap) as usize;
    }
    use eframe::icon_data::IconDataExt as _;
    let png = egui::IconData { rgba, width: width as u32, height: height as u32 }.to_png_bytes().unwrap();
    std::fs::write(std::env::var("SNAP_OUT").unwrap(), png).unwrap();
}

/// Every page with the situation that shows it.
const PAGES: [(Scenario, PageId); 18] = [
    (Scenario::OnFoot, PageId::SelfPage),
    (Scenario::OnFoot, PageId::Social),
    (Scenario::OnFoot, PageId::Log),
    (Scenario::OnFoot, PageId::Blueprints),
    (Scenario::OnFoot, PageId::Mission),
    (Scenario::Pilot, PageId::Pilot),
    (Scenario::Pilot, PageId::Ship),
    (Scenario::Pilot, PageId::Weapons),
    (Scenario::Pilot, PageId::Ifcs),
    (Scenario::Ground, PageId::Drive),
    (Scenario::Ground, PageId::Ship),
    (Scenario::Ground, PageId::Weapons),
    (Scenario::Hover, PageId::Drive),
    (Scenario::Hover, PageId::Ship),
    (Scenario::Mining, PageId::Mining),
    (Scenario::Salvage, PageId::Salvage),
    (Scenario::Pilot, PageId::Scanning),
    (Scenario::Pilot, PageId::Debug),
];

/// Every tile that can be pressed keeps a place of its own, large enough for a finger, on every
/// page of every skin at every size; and a tile a skin forgets lands in the grid at the end.
#[test]
fn no_skin_loses_a_tile() {
    for skin in SKINS.iter().copied() {
        for maker in ["Aegis", "Origin"] {
            let th = skin.dress(theme::for_vehicle(maker, ""));
            // the blueprints are cards of their own (`browse`)
            for (_, page) in PAGES.into_iter().filter(|p| p.1 != PageId::Blueprints) {
                for w in [340.0, 360.0, 420.0, 480.0, 520.0, 590.0, 632.0, 756.0, 900.0, 1188.0] {
                    for h in [420.0, 560.0, 700.0, 960.0, 1240.0] {
                        for favs in [0, 3] {
                            let mut tiles = pages::tiles(page);
                            if !skin.power_panel() {
                                tiles = tiles.into_iter().flat_map(crate::tiles::split_power).collect();
                            }
                            let actions: Vec<_> = tiles.iter().filter(|t| t.action.is_some()).map(|t| (t.label, t.action)).collect();
                            let favs = if page == PageId::Social { favs } else { 0 };
                            let plan = skin.layout(Page { id: page, tiles, favs, room: vec2(w, h) }, &th);
                            let at = format!("{} {page:?} {w}x{h}", skin.id());
                            for a in &actions {
                                assert_eq!(plan.tiles.iter().filter(|(t, _)| (t.label, t.action) == *a).count(), 1, "{at}: {a:?}");
                            }
                            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, plan.height)).expand(0.5);
                            for (k, (t, r)) in plan.tiles.iter().enumerate() {
                                assert!(screen.contains_rect(*r), "{at}: {} sticks out: {r:?} of {screen:?}", t.label);
                                if t.action.is_some() {
                                    assert!(r.width() >= 44.0 && r.height() >= 44.0, "{at}: {} too small: {:?}", t.label, r.size());
                                }
                                for (o, q) in &plan.tiles[k + 1..] {
                                    assert!(!r.shrink(0.5).intersects(q.shrink(0.5)), "{at}: {} on {}", t.label, o.label);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Texts read on what lies behind them and never run into each other, for every skin, page and maker.
#[test]
fn texts_are_legible_and_apart() {
    let part = |k: usize| {
        let mut bad = Vec::new();
        for (n, skin) in SKINS.iter().copied().enumerate().skip(1) {
            for (i, (scenario, page)) in PAGES.into_iter().enumerate() {
                if (n + i) % 8 != k {
                    continue;
                }
                let sizes = [vec2(632.0, 740.0), vec2(372.0, 660.0), vec2(1024.0, 768.0)];
                // in space and close to a stall the pilot's page shows other things
                let states = if page == PageId::Pilot { 3 } else { 1 };
                for (j, size) in sizes.into_iter().cycle().take(3 * states).enumerate() {
                    // the makers take turns, so each skin meets all of them
                    let maker = theme::THEMES[(i * 3 + j * 5 + n) % theme::THEMES.len()].1.name;
                    let mut rig = Rig::dressed(size, skin, if j / 3 == 1 { Scenario::Space } else { scenario }, maker);
                    rig.app.one_panel = true;
                    rig.mode = (page == PageId::Scanning).then_some(ActorOperatorMode::Scanning);
                    rig.tank = match (scenario, page) {
                        (Scenario::Ground, PageId::Weapons) => Some(ActorCrewRole::Gunner),
                        // with shields and without
                        (Scenario::Ground, _) if (j + n) % 2 == 0 => Some(ActorCrewRole::Pilot),
                        _ => None,
                    };
                    rig.app.show_debug = page == PageId::Debug;
                    rig.stall = j / 3 == 2;
                    if j / 3 == 2 || (page == PageId::Ship && scenario != Scenario::Pilot) {
                        // switched off: the tanks show what is remembered, coolers and the like stand out
                        rig.sim.apply("v_power_toggle");
                    }
                    if j >= 3 {
                        for a in ["v_toggle_landing_system", "v_master_mode_cycle", "v_toggle_qdrive_engagement"] {
                            rig.sim.apply(a);
                        }
                    }
                    let german = (i + j + n) % 2 == 0;
                    i18n::set_german(german);
                    rig.step(vec![]);
                    rig.step(vec![]);
                    rig.turn(0, page);
                    let shapes = rig.settle();
                    let at = format!("{} {page:?} {maker} {size:?}{}", skin.id(), if german { " de" } else { "" });
                    check(&rig, shapes, &at, &mut bad);
                }
            }
        }
        bad
    };
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..8).map(|k| s.spawn(move || part(k))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

fn check(rig: &Rig, shapes: Vec<ClippedShape>, at: &str, bad: &mut Vec<String>) {
    let all = texts(&shapes);
    // the ground without any text on it
    let mut bare = shapes;
    fn strip(s: &mut Shape) {
        match s {
            Shape::Vec(v) => v.iter_mut().for_each(strip),
            Shape::Text(_) => *s = Shape::Noop,
            _ => {}
        }
    }
    bare.iter_mut().for_each(|s| strip(&mut s.shape));
    // what lies under the faded edge of a scrolling page is on its way out of sight
    let fades: Vec<Rect> = bare
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Mesh(m) if m.vertices.len() == 4 && m.vertices[2].color == Color32::TRANSPARENT => Some(m.calc_bounds()),
            _ => None,
        })
        .filter(|r| (r.height() - FADE).abs() < 0.1)
        .collect();
    let ground = rig.pixels(bare);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), rig.size);
    let mut boxes: Vec<(Rect, String)> = Vec::new();
    for (clip, t) in &all {
        let text = t.galley.text().to_string();
        if text.trim().is_empty() || t.angle != 0.0 {
            continue;
        }
        let r = t.galley.rect.translate(t.pos.to_vec2());
        let seen = r.intersect(*clip).intersect(screen);
        // the ink of a line is about 60 % of its height
        if seen.width() < 3.0 || seen.height() < r.height() * 0.8 {
            continue;
        }
        if seen.width() < r.width() - 2.0 {
            bad.push(format!("{at}: \"{text}\" cut off at {r:?}"));
        }
        let size = t.galley.job.sections[0].format.font_id.size;
        let col = t.override_text_color.unwrap_or(t.galley.job.sections[0].format.color);
        let mut worst = f32::MAX;
        for k in 0..12 {
            let x = egui::lerp(seen.left() + 1.0..=seen.right() - 1.0, (k as f32 + 0.5) / 12.0);
            let g = ground[seen.center().y as usize * rig.size.x as usize + x as usize];
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
            let back = Color32::from_rgb(byte(g[0]), byte(g[1]), byte(g[2]));
            // the status bar's alert blinks
            let a = if text == i18n::tr("STALL") { 1.0 } else { col.a() as f32 / 255.0 };
            let ink = |c: u8, b: u8| byte(c as f32 / 255.0 + b as f32 / 255.0 * (1.0 - a));
            worst = worst.min(theme::contrast(Color32::from_rgb(ink(col.r(), back.r()), ink(col.g(), back.g()), ink(col.b(), back.b())), back));
        }
        // WCAG: large type needs less
        let need = if size >= 18.0 { 3.0 } else { 4.4 };
        if worst < need && !fades.iter().any(|f| f.contains(seen.center())) {
            bad.push(format!("{at}: \"{text}\" size {size:.0} contrast {worst:.1} at {:?}", r.min));
        }
        if size < 8.9 {
            bad.push(format!("{at}: \"{text}\" is only {size:.1} high"));
        }
        for row in &t.galley.rows {
            let q = row.rect().translate(t.pos.to_vec2());
            boxes.push((q.shrink2(vec2(1.0, q.height() * 0.24)), text.clone()));
        }
    }
    for (k, (a, x)) in boxes.iter().enumerate() {
        for (b, y) in &boxes[k + 1..] {
            if a.intersects(*b) && x != y {
                bad.push(format!("{at}: \"{x}\" runs into \"{y}\" at {:?}", a.min));
            }
        }
    }
}

/// Every view behind the blueprints page and the contract page reads and holds together, and a mark
/// made there reaches the collection.
#[test]
fn the_blueprints_read_in_every_view() {
    let part = |n: usize, skin: &'static dyn Skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(632.0, 740.0), vec2(372.0, 660.0), vec2(1024.0, 768.0)].into_iter().enumerate() {
            let german = (j + n) % 2 == 0;
            let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, "Aegis");
            i18n::set_german(german);
            rig.app.one_panel = true;
            (0..3).for_each(|_| drop(rig.step(vec![])));
            let mut look = |rig: &mut Rig, view: &str| {
                let shapes = rig.settle();
                check(rig, shapes, &format!("{} {view} {size:?}{}", skin.id(), if german { " de" } else { "" }), &mut bad);
            };
            rig.turn(0, PageId::Blueprints);
            rig.tap(tr("Components"));
            look(&mut rig, "group");
            rig.tap(tr("Shield"));
            look(&mut rig, "kind");
            // the first of the wall: what the player has leads
            let marks = rig.app.blueprints().marks();
            let all = &catalogue().blueprints;
            let first = (0..all.len()).filter(|i| all[*i].kind == "Shield").min_by_key(|i| !marks[*i]).unwrap();
            rig.tap(all[first].name);
            look(&mut rig, "blueprint");
            let had = rig.app.blueprints().owned.len();
            rig.tap(tr("I have it"));
            assert_eq!(rig.app.blueprints().owned.len().abs_diff(had), 1, "{}: the mark is lost", skin.id());
            look(&mut rig, "marked");
            rig.turn(0, PageId::Mission);
            look(&mut rig, "contracts");
            rig.app.panels[0].browse = Default::default();
            rig.turn(0, PageId::Blueprints);
            rig.tap(tr("Crafting plan"));
            look(&mut rig, "plan");
            rig.tap(catalogue().materials[rig.app.blueprints().needs()[0].material].name);
            look(&mut rig, "material");
            rig.app.panels[0].browse = Default::default();
            rig.tap(tr("Materials"));
            look(&mut rig, "materials");
        }
        bad
    };
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = SKINS.iter().copied().enumerate().map(|(n, skin)| s.spawn(move || part(n, skin))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// The hitch line of the server tile keeps its text size whichever window a tap chose.
#[test]
fn hitch_line_keeps_its_size() {
    for size in [vec2(1600.0, 760.0), vec2(600.0, 900.0), vec2(360.0, 600.0)] {
        let mut rig = Rig::dressed(size, skin::by_id("manual"), Scenario::ServerCrash, "Drake");
        (rig.app.show_debug, rig.app.one_panel) = (true, true);
        rig.step(vec![]);
        rig.turn(0, PageId::Debug);
        // long enough for a sum of two digits
        (0..200).for_each(|_| drop(rig.step(vec![])));
        let mut seen = Vec::new();
        for (k, window) in crate::readings::HITCH_WINDOWS.iter().enumerate() {
            rig.ctx.data_mut(|d| d.insert_temp(crate::readings::hitch_window_id(), k));
            let all = texts(&rig.step(vec![]));
            let find = |end: &str| all.iter().map(|(_, t)| t).find(|t| t.galley.text().ends_with(end)).unwrap_or_else(|| panic!("no {end} at {size}"));
            let font = |t: &TextShape| t.galley.job.sections[0].format.font_id.size;
            let (label, chip) = (find(" hitches"), find(&format!("/ {window} S")));
            seen.push((font(label), font(chip)));
        }
        assert!(seen.iter().all(|s| *s == seen[0]), "{size}: {seen:?}");
    }
}

/// Every skin gets through every situation with every maker, in both languages, with presses.
#[test]
fn every_skin_draws_every_situation() {
    std::thread::scope(|s| {
        for (n, skin) in SKINS.iter().copied().enumerate() {
            s.spawn(move || {
                for (k, scenario) in Scenario::ALL.into_iter().enumerate() {
                    let size = [vec2(1600.0, 760.0), vec2(600.0, 900.0), vec2(360.0, 600.0)][(k + n) % 3];
                    let mut rig = Rig::dressed(size, skin, scenario, theme::THEMES[(k * 5 + n) % theme::THEMES.len()].1.name);
                    rig.app.show_debug = k % 2 == 0;
                    for i in 0..24 {
                        let pos = pos2(size.x * (0.1 + 0.17 * (i / 4) as f32) % size.x, size.y * (0.4 + 0.13 * (i / 4) as f32) % size.y);
                        match i % 4 {
                            0 => rig.press(pos, true),
                            2 => rig.press(pos, false),
                            _ => rig.step(vec![]),
                        };
                        rig.sim.apply(pages::all_actions()[(i * 7 + k) % pages::all_actions().len()]);
                    }
                }
            });
        }
    });
}

/// Takes away the texts below the last `word`: a warning covers them.
fn uncover(shapes: &mut [ClippedShape], word: &str) -> bool {
    let Some(first) = shapes.iter().rposition(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == word)) else { return false };
    for s in &mut shapes[..first] {
        if matches!(s.shape, Shape::Text(_)) {
            s.shape = Shape::Noop;
        }
    }
    true
}

/// No helmet and no air: the warning fills the window in every skin at every size, reads, leaves a
/// missile its band and goes on a tap; with the helmet on again there is none.
#[test]
fn the_helmet_warning_fills_the_window_and_goes_on_a_tap() {
    let id = egui::Id::unique("helmet");
    let part = |n: usize, skin: &'static dyn Skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(1024.0, 600.0), vec2(600.0, 900.0), vec2(372.0, 660.0)].into_iter().enumerate() {
            for m in 0..=j {
                let maker = theme::THEMES[(j * 3 + m * 7 + n * 2) % theme::THEMES.len()].1.name;
                let missile = (j + m) % 2 == 1;
                let mut rig = Rig::dressed(size, skin, if missile { Scenario::Attack } else { Scenario::Eva }, maker);
                i18n::set_german((j + n) % 2 == 0);
                let at = format!("{} {maker} {size:?}{}", skin.id(), if missile { " missile" } else { "" });
                let up = |rig: &Rig| rig.ctx.layer_id_at(pos2(size.x / 2.0, size.y / 3.0)).is_some_and(|l| l.id == id);
                (0..40).for_each(|_| drop(rig.step(vec![])));
                assert!(!up(&rig), "{at}: the helmet is on");
                rig.sim.apply("toggleEquipHelmet");
                let mut shapes = rig.settle();
                assert!(up(&rig) && uncover(&mut shapes, tr("NO HELMET")), "{at}: no warning");
                check(&rig, shapes, &at, &mut bad);
                let area = rig.ctx.memory(|m| m.area_rect(id)).unwrap();
                let bottom = if missile { rig.ctx.memory(|m| m.area_rect(egui::Id::unique("missile"))).unwrap().top() } else { size.y };
                assert!(area.min == pos2(0.0, 0.0) && (area.max - pos2(size.x, bottom)).length() < 0.6, "{at}: {area:?}");
                rig.press(area.center(), true);
                rig.press(area.center(), false);
                rig.settle();
                assert!(rig.app.exposure.seen && !up(&rig), "{at}: the tap did not put it away");
            }
        }
        bad
    };
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = SKINS.iter().copied().enumerate().map(|(n, skin)| s.spawn(move || part(n, skin))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// Missile and hit in every skin at every size: the words read, nothing runs into them, and a tap
/// puts the band away. The smallest window meets the most makers: it is the quickest to look at.
#[test]
fn warnings_are_legible_and_go_on_a_tap() {
    let part = |n: usize, skin: &'static dyn Skin, half: usize| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(1600.0, 760.0), vec2(1280.0, 720.0), vec2(1024.0, 600.0), vec2(600.0, 900.0), vec2(372.0, 660.0)].into_iter().enumerate().filter(|(j, _)| (*j == 0 || *j == 4) == (half == 0)) {
            for m in 0..if j == 4 { 5 } else { 1 } {
                let maker = theme::THEMES[(j * 3 + m * 7 + n * 2) % theme::THEMES.len()].1.name;
                let mut rig = Rig::dressed(size, skin, Scenario::Attack, maker);
                i18n::set_german((j + m) % 2 == 0);
                let at = format!("{} {maker} {size:?}", skin.id());
                // what lies below the warning is covered: its texts do not count
                let mut look = |rig: &Rig, mut shapes: Vec<ClippedShape>, word: &str| {
                    assert!(uncover(&mut shapes, word), "{at}: no {word}");
                    check(rig, shapes, &at, &mut bad);
                };
                (0..60).for_each(|_| drop(rig.step(vec![])));
                let shapes = rig.settle();
                look(&rig, shapes, tr("MISSILE"));
                // the band is the topmost thing at its place; its area says where it is
                let band = rig.ctx.memory(|m| m.area_rect(egui::Id::unique("missile"))).unwrap();
                let layer = |rig: &Rig| rig.ctx.layer_id_at(pos2(size.x / 2.0, size.y - 6.0)).map(|l| l.id);
                assert_eq!(layer(&rig), Some(egui::Id::unique("missile")), "{at}");
                assert!(band.height() >= BAR_H - 0.1 && band.bottom() >= size.y - 0.1, "{at}: {band:?}");
                rig.press(band.center(), true);
                rig.press(band.center(), false);
                assert!(rig.app.threat.seen, "{at}: the tap did not put it away");
                // 8 s after the start it hits
                let mut hit = Vec::new();
                while rig.app.threat.hit.is_none() {
                    hit = rig.step(vec![]);
                }
                look(&rig, hit, tr("HIT"));
            }
        }
        bad
    };
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = SKINS.iter().copied().enumerate().flat_map(|(n, skin)| [0, 1].map(|half| s.spawn(move || part(n, skin, half)))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// The band lies over the page: nothing on it moves when a missile comes, whatever the screen.
/// In the skins without a border inside the band its word stands in the middle of the window.
#[test]
fn a_missile_moves_nothing_on_the_page() {
    // iPads in both directions, a phone, a desktop window
    let sizes = [vec2(1024.0, 768.0), vec2(768.0, 1024.0), vec2(1366.0, 1024.0), vec2(1180.0, 820.0), vec2(390.0, 800.0), vec2(1600.0, 760.0)];
    let run = |skin: &'static dyn Skin| {
        for size in sizes {
            let mut rig = Rig::dressed(size, skin, Scenario::Pilot, "Aegis");
            rig.sim.apply("v_toggle_landing_system");
            let at = format!("{} {size:?}", skin.id());
            // the page's names (no readings, no letters of the compass, not whether a gun is ready) and where they stand, above the status bar
            let names = |shapes: &[ClippedShape]| -> Vec<(String, egui::Pos2)> {
                // the middle: a lamp that lights up gets bolder type
                let all = texts(shapes).into_iter().map(|(_, t)| (t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()).center()));
                all.filter(|(s, c)| s.len() > 1 && !s.eq_ignore_ascii_case("ready") && s.chars().all(|c| c.is_alphabetic() || c == ' ') && c.y < size.y - BAR_H).collect()
            };
            // the gear is up and the page has settled; the missile comes 1 s after the attack begins
            (0..80).for_each(|_| drop(rig.step(vec![])));
            rig.sim.scenario = Scenario::Attack;
            (0..10).for_each(|_| drop(rig.step(vec![])));
            let before = names(&rig.step(vec![]));
            assert!(rig.app.threat.missile.is_none() && before.len() > 8, "{at}: {before:?}");
            (0..12).for_each(|_| drop(rig.step(vec![])));
            let shapes = rig.step(vec![]);
            assert!(rig.app.threat.missile.is_some(), "{at}");
            let after = names(&shapes);
            let gone: Vec<_> = before.iter().filter(|b| !after.iter().any(|a| a.0 == b.0 && a.1.distance(b.1) < 1.5)).collect();
            assert!(gone.is_empty(), "{at}: moved: {gone:?}");
            if ["classic", "glass"].contains(&skin.id()) {
                let word = texts(&shapes).into_iter().rev().find(|(_, t)| t.galley.text() == tr("MISSILE")).unwrap().1;
                let x = word.pos.x + word.galley.rect.center().x;
                assert!((x - size.x / 2.0).abs() < 1.0, "{at}: the word stands at {x}");
            }
        }
    };
    std::thread::scope(|s| SKINS.iter().copied().for_each(|skin| drop(s.spawn(move || run(skin)))));
}
