//! Tests of the looks: every skin draws every page at every size, without a window.

use std::collections::HashMap;

use eframe::egui::epaint::{ImageData, Primitive, TextShape};
use eframe::egui::{TextureId, Vec2};

use super::*;
use crate::demo::Sim;
use crate::proto::v1::{ActorCrewRole, ActorOperatorMode};
use crate::skin::SKINS;

/// Changes every frame before the app gets it.
type Tweak = Box<dyn Fn(&mut Frame)>;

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
    /// Where the helmet is, else where the simulator has it.
    helmet: Option<stats::Helmet>,
    /// The iPad's settings instead of the app; whether the PC answers.
    pad: Option<bool>,
    /// The start page in this state of the connection instead of the app.
    wait: Option<ConnectionStatus>,
    tweak: Option<Tweak>,
    /// The largest texture the graphics card takes, else egui's guess (2048).
    side: Option<usize>,
    stats: stats::Stats,
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
}

impl Rig {
    pub fn new(size: Vec2) -> Self {
        let ctx = egui::Context::default();
        let opts = Options { app_name: "StarMFD".into(), demo: true, fullscreen: false, headless: false };
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), opts);
        // it has a test of its own, and would stand over the others
        app.host.invite = false;
        Self { app, ctx, sim: Sim::new(), t: 0.0, size, mode: None, stall: false, tank: None, helmet: None, pad: None, wait: None, tweak: None, side: None, stats: Default::default(), textures: HashMap::new() }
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
                entry(900, "COMPLETED", "Verified Bounty: Demo Name of some Length | Very Low-Risk Target", false),
                entry(905, "RECEIVED", "48500", false),
                entry(1190, "DIED", "", false),
                entry(1290, "JURISDICTION", "Hurston Dynamics", true),
            ],
            log_rev: 8,
            h2_held: Some(0.62),
            qt_held: Some(0.73),
            // both tanks burn, so every skin shows a time left
            h2_left_s: Some(1080.0),
            qt_left_s: Some(11_520.0),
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
        if let Some(tweak) = &self.tweak {
            tweak(&mut f);
        }
        f
    }

    /// One frame, 50 ms after the last one; returns what it painted.
    pub fn step(&mut self, events: Vec<egui::Event>) -> Vec<ClippedShape> {
        self.t += 0.05;
        let mut input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            max_texture_side: self.side,
            events,
            ..Default::default()
        };
        // a real window tells that it is none: without it the app would ask for one in every frame, and with
        // that for the next picture at once
        input.viewports.entry(input.viewport_id).or_default().fullscreen = Some(false);
        let mut out = self.ctx.clone().run_ui(input, |ui| {
            let frame = self.frame();
            self.app.watch(Some(&frame), self.t);
            self.stats.helmet = Some(self.helmet.unwrap_or(self.sim.helmet()) as i32);
            if let Some(reach) = self.pad {
                let th = self.app.skin.dress(theme::NEUTRAL);
                self.app.apply_visuals(ui.ctx(), &th);
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap)).show(ui, |ui| self.app.pad_settings(ui, &th, reach, "PTU"));
                return;
            }
            if let Some(status) = self.wait.clone() {
                // in the menu the game may already tell its debug values
                let menu = (status == ConnectionStatus::Connected).then(|| Frame {
                    game: Some(crate::proto::v1::GameFrame { debug: pages::debug_info(&frame).cloned(), ..Default::default() }),
                    ..Default::default()
                });
                let th = self.app.skin.dress(theme::NEUTRAL);
                self.app.apply_visuals(ui.ctx(), &th);
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(th.bg).inner_margin(th.gap)).show(ui, |ui| {
                    let r = ui.max_rect();
                    self.app.skin.pattern(ui.painter(), r, &th);
                    self.app.skin.panel(ui.painter(), r, true, &th);
                    let inner = r.shrink(self.app.skin.margin());
                    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| self.app.status_page(ui, &th, status, menu.as_ref(), menu.is_none(), self.t));
                });
                return;
            }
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

    /// Where the text `what` stands, else the lowest that contains it.
    fn find(&mut self, what: &str) -> egui::Pos2 {
        let shapes = self.step(vec![]);
        let hit = |(clip, t): &(Rect, TextShape)| {
            let c = t.galley.rect.translate(t.pos.to_vec2()).center();
            let (text, what) = (t.galley.text().to_lowercase(), what.to_lowercase());
            (text.contains(&what) && clip.contains(c)).then_some((text == what, c))
        };
        texts(&shapes).iter().filter_map(hit).max_by(|a, b| a.0.cmp(&b.0).then(a.1.y.total_cmp(&b.1.y))).unwrap_or_else(|| panic!("no {what} on the page")).1
    }

    /// Taps the text `what`, else the lowest that contains it.
    fn tap(&mut self, what: &str) {
        let at = self.find(what);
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

/// What `part` finds wrong with each skin, all at the same time.
fn in_every_skin(part: impl Fn(usize, &'static dyn Skin) -> Vec<String> + Sync) {
    let part = &part;
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = SKINS.iter().copied().enumerate().map(|(n, skin)| s.spawn(move || part(n, skin))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// Every area of the settings reads in every skin, whatever its state.
#[test]
fn the_settings_read() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        let texts = [written(true), written(false), Default::default(), gametext::Now { status: Some(gametext::Status::Untouched), ..Default::default() }];
        // high enough for a whole area; one as wide as three MFDs, one narrow, one hardly wider than a phone
        for (j, w) in [1280.0, 640.0, 400.0].into_iter().enumerate() {
            let german = (n + j) % 2 == 0;
            for (k, area) in Area::ALL.into_iter().enumerate() {
                let mut rig = Rig::dressed(vec2(w, 1500.0), skin, Scenario::OnFoot, theme::THEMES[(n * 4 + j + k) % theme::THEMES.len()].1.name);
                i18n::set_german(german);
                rig.app.show_settings = true;
                rig.app.settings.area = area;
                // on a test server, with another list on the shelf
                if (j + k) % 2 == 0 {
                    rig.app.host.swap_group("PTU".into());
                }
                rig.app.no_tracker = j == 1;
                rig.app.foot_only = j == 2;
                rig.app.show_debug = j != 1;
                rig.app.alarm = [sound::BOTH, sound::PC, 0][j];
                rig.app.host.game = here();
                rig.app.host.ask = (j < 2).then(|| asked(j == 0));
                (rig.app.host.ships, rig.app.host.waits) = (j != 1, j == 0);
                rig.app.host.export_error = (j == 2).then(|| "Data.p4k is not laid out as expected".into());
                rig.app.host.export = (j == 1).then(|| Export { done: std::sync::mpsc::channel().1, progress: Arc::new(crate::gamemodel::Progress { done: 120.into(), all: 335.into() }), stop: Default::default() });
                rig.app.host.texts_on = j != 1;
                rig.app.deck.helmet_key = j != 1;
                rig.app.settings.listening = (j == 2).then(Vec::new);
                rig.app.settings.unfolded = if (j + n) % 2 == 0 { !0 } else { 0 };
                rig.app.settings.wipe = if area == Area::Blueprints { j as u8 } else { 0 };
                rig.app.host.texts.show(texts[(j + n) % texts.len()].clone());
                let shapes = rig.settle();
                check(&rig, shapes, &format!("{} {area:?} {w}{}", skin.id(), if german { " de" } else { "" }), &mut bad);
            }
        }
        for reach in [true, false] {
            let mut rig = Rig::dressed([vec2(768.0, 1024.0), vec2(380.0, 900.0)][n % 2], skin, Scenario::OnFoot, "Aegis");
            i18n::set_german(reach);
            rig.pad = Some(reach);
            let shapes = rig.settle();
            check(&rig, shapes, &format!("{} iPad, PC there: {reach}", skin.id()), &mut bad);
        }
        bad
    });
}

fn here() -> tokio::sync::watch::Receiver<gamelog::Game> {
    tokio::sync::watch::Sender::new(gamelog::Game { dir: Some("C:/Games/StarCitizen/LIVE".into()), installed: vec!["LIVE".into()] }).subscribe()
}

fn asked(again: bool) -> Ask {
    Ask { stamp: "6 LIVE 100".into(), game: "C:/Games/StarCitizen/LIVE".into(), again, failed: again.then(|| "Data.p4k is not laid out as expected".into()), uses: None }
}

/// The switches of the question count once the player says yes, and a no changes nothing. The first time the
/// ships are proposed, later it is what the player has.
#[test]
fn the_question_asks_what_the_data_are_for() {
    let mut rig = Rig::new(vec2(1280.0, 1000.0));
    rig.app.host.demo = false;
    assert_eq!(rig.app.host.uses(), Uses { ships: false, fonts: true, texts: true });
    rig.app.host.ask = Some(asked(false));
    rig.settle();
    rig.tap("Texts in the game");
    rig.tap("Typefaces for the signature scanner");
    assert_eq!(rig.app.host.uses(), Uses { ships: false, fonts: true, texts: true }, "not before the yes");
    rig.tap("Yes, read them");
    assert_eq!(rig.app.host.uses(), Uses { ships: true, fonts: false, texts: false });
    assert!(rig.app.host.reading.take().is_some() && rig.app.host.ask.is_none());
    // after a patch
    rig.app.host.ask = Some(asked(true));
    rig.settle();
    rig.tap("All ships in 3D");
    rig.tap("Not now");
    assert_eq!(rig.app.host.uses(), Uses { ships: true, fonts: false, texts: false });
    rig.app.host.refused.clear();
    rig.app.host.ask = Some(asked(true));
    rig.settle();
    rig.tap("Typefaces for the signature scanner");
    rig.tap("Yes, read them");
    assert_eq!(rig.app.host.uses(), Uses { ships: true, fonts: true, texts: false });
}

/// Without our texts there is nothing to write, but what is still in the game can be taken out.
#[test]
fn the_texts_in_the_game_are_switched_off_as_a_whole() {
    let mut rig = Rig::dressed(vec2(1280.0, 1000.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.show_settings = true;
    rig.app.settings.area = Area::Texts;
    rig.app.host.game = here();
    rig.app.host.texts.show(written(false));
    let shows = |rig: &mut Rig, what: &str| texts(&rig.settle()).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case(what));
    assert!(shows(&mut rig, "Write into the game") && shows(&mut rig, "Route in the title"));
    rig.app.host.texts_on = false;
    assert!(!shows(&mut rig, "Write into the game") && !shows(&mut rig, "Route in the title"));
    assert!(shows(&mut rig, "Restore the original") && shows(&mut rig, "Still in the game"));
    rig.app.host.texts.show(gametext::Now { status: Some(gametext::Status::Untouched), ..written(false) });
    assert!(!shows(&mut rig, "Restore the original") && shows(&mut rig, "Off"));
}

/// The hint that a page scrolls fades in and out at the edges.
#[test]
fn the_scroll_hint_comes_and_goes_softly() {
    let mut rig = Rig::dressed(vec2(1280.0, 400.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.show_settings = true;
    // how strong the hints are, the upper one first
    let hints = |shapes: &[ClippedShape]| {
        let mut all: Vec<(f32, u8)> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Mesh(m) if m.vertices.len() == 4 && (m.calc_bounds().height() - FADE).abs() < 0.1 => Some((m.calc_bounds().top(), m.vertices[0].color.a())),
                _ => None,
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|h| h.1).collect::<Vec<_>>()
    };
    assert_eq!(hints(&rig.settle()), [255], "only below");
    rig.step(vec![egui::Event::PointerMoved(pos2(800.0, 250.0))]);
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
    let mut seen = hints(&rig.step(vec![wheel]));
    for _ in 0..30 {
        seen.extend(hints(&rig.step(vec![])));
    }
    assert!(seen.iter().filter(|a| (1..255).contains(*a)).count() >= 4, "{seen:?}");
    assert_eq!(hints(&rig.settle()), [255], "only above");
}

/// Every page keeps its own place: scrolled down on one, the next began without its instruments.
#[test]
fn every_page_scrolls_for_itself() {
    let mut rig = Rig::dressed(vec2(480.0, 400.0), SKINS[0], Scenario::OnFoot, "Aegis");
    i18n::set_german(false);
    rig.app.one_panel = true;
    rig.settle();
    rig.turn(0, PageId::Social);
    rig.settle();
    rig.step(vec![egui::Event::PointerMoved(pos2(240.0, 250.0))]);
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -5000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
    assert!(reads(&mut rig, "Salute"));
    rig.step(vec![wheel]);
    rig.settle();
    assert!(!reads(&mut rig, "Salute"), "it does not scroll");
    // into the ship
    rig.sim.scenario = Scenario::Pilot;
    rig.settle();
    assert!(reads(&mut rig, "Shields"), "the page begins further down");
}

/// The status bar tells a danger first and whole, and nothing in it runs under the buttons.
#[test]
fn the_status_bar_has_room_for_a_danger() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, w) in [372.0, 480.0, 560.0, 632.0, 900.0].into_iter().enumerate() {
            for (scenario, danger) in [(Scenario::Pilot, true), (Scenario::ServerCrash, false)] {
                let mut rig = Rig::dressed(vec2(w, 400.0), skin, scenario, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
                let german = (n + j) % 2 == 0;
                i18n::set_german(german);
                rig.stall = danger;
                rig.app.host.texts.show(written(true));
                // the crash monitor takes some seconds
                (0..if danger { 20 } else { 200 }).for_each(|_| drop(rig.step(vec![])));
                rig.app.message = Some((format!("{}: {}", tr("Landing gear"), tr("Blocked")), rig.t));
                let mut shapes = rig.step(vec![]);
                let top = rig.size.y - BAR_H;
                shapes.retain(|s| s.shape.visual_bounding_rect().top() >= top - 1.0);
                let at = format!("{} {w} {scenario:?}{}", skin.id(), if german { " de" } else { "" });
                let told: Vec<String> = texts(&shapes).iter().map(|(_, t)| t.galley.text().to_string()).collect();
                if danger && !told.iter().any(|t| t == tr("STALL")) {
                    bad.push(format!("{at}: no danger in {told:?}"));
                }
                let mut found = Vec::new();
                check(&rig, shapes, &at, &mut found);
                bad.extend(found.into_iter().filter(|f| f.contains("cut off") || f.contains("runs into")));
            }
        }
        bad
    });
}

/// One tap on "New address" locks no tablet out, nor do two in the same place.
#[test]
fn a_new_address_takes_a_second_word() {
    i18n::set_german(false);
    let (ctx, th) = (egui::Context::default(), SKINS[0].dress(theme::NEUTRAL));
    skin::install_fonts(&ctx, SKINS[0].fonts());
    let (mut asking, mut t) = (false, 0.0);
    let mut step = |events: Vec<egui::Event>| {
        t += 0.05;
        let input = egui::RawInput { time: Some(t), events, screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))), ..Default::default() };
        let mut sure = false;
        let mut out = ctx.run_ui(input, |ui| sure |= settings::renew(ui, &th, &mut asking));
        out.textures_delta.clear();
        (sure, texts(&out.shapes))
    };
    // the button, not the text below it
    let find = |all: &[(Rect, TextShape)], what: &str| all.iter().find(|(_, t)| t.galley.text().eq_ignore_ascii_case(what)).map(|(_, t)| t.galley.rect.translate(t.pos.to_vec2()).center());
    let mut tap = |pos: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let a = step(vec![egui::Event::PointerMoved(pos), button(true)]).0;
        let b = step(vec![button(false)]).0;
        (a || b, step(vec![]).1)
    };
    let (_, all) = tap(pos2(590.0, 390.0));
    let first = find(&all, "New address").unwrap();
    let (sure, all) = tap(first);
    assert!(!sure && find(&all, "Cancel").is_some());
    let (sure, all) = tap(first);
    assert!(!sure && find(&all, "Cancel").is_none(), "a double tap cancels");
    assert!(find(&all, "New address").is_some());
    let (_, all) = tap(first);
    assert!(tap(find(&all, "New address").unwrap()).0, "the second button means it");
}

/// The step "Enter the passphrase" leads to its field, in sight and ready to type, and Enter connects.
#[test]
fn the_passphrase_is_typed_at_once() {
    for size in [vec2(480.0, 600.0), vec2(1280.0, 676.0)] {
        let mut rig = Rig::dressed(size, SKINS[0], Scenario::OnFoot, "Aegis");
        i18n::set_german(false);
        rig.app.host.game = here();
        rig.app.host.passphrase.clear();
        (rig.wait, rig.app.setup) = (Some(away()), Some(true));
        rig.settle();
        rig.tap("Enter");
        rig.wait = None;
        rig.settle();
        rig.step("secret".chars().map(|c| egui::Event::Text(c.into())).collect());
        assert_eq!(rig.app.host.passphrase, "secret", "{size:?}");
        assert!(reads(&mut rig, "Passphrase ·"), "{size:?}: out of sight");
        // a new session clears what the last one said about the passphrase
        rig.app.host.pass_error = Some("old".into());
        let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        rig.step(vec![key(true)]);
        rig.step(vec![key(false)]);
        assert_eq!(rig.app.host.pass_error, None, "{size:?}: Enter does not connect");
    }
}

/// A stray tap does not switch the ship off: it says how to, and a long press does.
#[test]
fn power_off_takes_a_long_press() {
    in_every_skin(|_, skin| {
        i18n::set_german(false);
        let mut rig = Rig::dressed(vec2(600.0, 1000.0), skin, Scenario::Pilot, "Aegis");
        rig.app.one_panel = true;
        rig.settle();
        let sent = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<(f64, Option<String>)>(crate::tiles::ack_id(pages::POWER_OFF))).is_some_and(|s| s.1.is_none());
        let at = rig.find("Power off");
        rig.press(at, true);
        rig.press(at, false);
        assert!(!sent(&rig), "{}: a tap switches the ship off", skin.id());
        assert!(reads(&mut rig, "Hold 1 s"), "{}: nothing tells how", skin.id());
        rig.press(at, true);
        (0..22).for_each(|_| drop(rig.step(vec![])));
        assert!(!sent(&rig));
        rig.press(at, false);
        assert!(sent(&rig), "{}: a long press does nothing", skin.id());
        vec![]
    });
}

/// What StarMFD reads off the scanner closes nothing the player opened: neither the places of that very number
/// nor the material finder.
#[test]
fn a_number_read_again_closes_nothing() {
    let mut rig = Rig::dressed(vec2(632.0, 740.0), SKINS[0], Scenario::Scan, "MISC");
    i18n::set_german(false);
    rig.app.one_panel = true;
    rig.settle();
    let copper = catalogue().materials.iter().find(|m| m.name == "Copper").or(catalogue().materials.iter().find(|m| m.signature.is_some())).unwrap();
    let sum = copper.signature.unwrap() * 3;
    (rig.stats.signature, rig.stats.scans) = (Some(sum), vec![sum]);
    rig.settle();
    rig.tap(&format!("3 × {}", copper.name));
    assert!(shows(&mut rig, "Back to the list"));
    // the player looks away and back
    rig.stats.signature = None;
    rig.settle();
    rig.stats.signature = Some(sum);
    rig.settle();
    assert!(shows(&mut rig, "Back to the list"), "the same number closed it");
    rig.app.scan = Default::default();
    rig.stats.signature = None;
    rig.settle();
    rig.tap("Find materials");
    rig.stats.signature = Some(sum);
    rig.settle();
    assert!(rig.app.scan.typed().is_empty(), "the finder is gone");
    // another number with the scanner open comes to the front as before
    rig.app.scan = Default::default();
    rig.settle();
    assert_eq!(rig.app.scan.typed(), sum.to_string());
}

/// A no holds for the game as it is, but without any data only until the next version of StarMFD.
#[test]
fn an_update_asks_again_while_there_are_no_data() {
    let ask = |usable| Ask::new("6 LIVE 100".into(), "C:/Games/StarCitizen/LIVE".into(), true, usable).stamp;
    assert_eq!(ask(true), "6 LIVE 100");
    assert_eq!(ask(false), concat!("6 LIVE 100 v", env!("CARGO_PKG_VERSION")));
}

/// The game's data are read only with the player's word; a no is not asked again until the next patch.
#[test]
fn it_asks_before_it_reads_the_game() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(1280.0, 720.0), vec2(372.0, 660.0)].into_iter().enumerate() {
            let german = (n + j) % 2 == 0;
            let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
            i18n::set_german(german);
            rig.app.host.demo = false;
            let question = |rig: &mut Rig| texts(&rig.settle()).iter().any(|(_, t)| t.galley.text() == tr("May StarMFD read the game's data?"));
            assert!(!question(&mut rig));
            rig.app.host.ask = Some(asked(j == 0));
            assert!(question(&mut rig));
            // the page below is another test's: only what lies on the plate
            let shapes = rig.settle();
            let from = shapes.iter().position(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == tr("May StarMFD read the game's data?"))).expect("the question is on top");
            check(&rig, shapes[from - 1..].to_vec(), &format!("{} question {size:?}", skin.id()), &mut bad);
            rig.tap(tr("Not now"));
            assert!(!question(&mut rig));
            assert!(rig.app.host.making.is_none() && rig.app.host.ask.is_some(), "the settings still offer it");
            rig.app.host.ask = Some(Ask { stamp: "6 LIVE 200".into(), ..asked(true) });
            assert!(question(&mut rig), "the next patch asks anew");
        }
        bad
    });
}

const NOTES: &str = "- An incoming missile shows as a large MISSILE band across the bottom of the window, in every theme; the instruments stay free\n- A hit flashes around the edge of the whole window\n\n### Deutsch\n- Eine anfliegende Rakete erscheint in jedem Theme als großes Band RAKETE am unteren Fensterrand, die Instrumente bleiben frei\n- Ein Treffer blitzt am Rand des ganzen Fensters auf";

fn found() -> update::State {
    update::State::Available("9.9.9".into(), NOTES.into())
}

/// An update found at the start is offered and reads at every step; "Later" puts it away.
#[test]
fn an_update_is_offered_at_the_start() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(1280.0, 720.0), vec2(372.0, 660.0)].into_iter().enumerate() {
            let german = (n + j) % 2 == 0;
            let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
            i18n::set_german(german);
            // the last one: the status bar says some of it too
            let shown = |shapes: &[ClippedShape], title: &str| shapes.iter().rposition(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == title));
            let steps = [
                (found(), format!("{} v9.9.9", tr("New version:"))),
                (update::State::Installing, tr("Update …").into()),
                (update::State::Ready, tr("The update is installed").into()),
                (update::State::Failed("a reason".into()), tr("Update failed").into()),
            ];
            assert!(rig.app.host.offer && rig.app.host.question().is_none());
            for (state, title) in &steps {
                rig.app.host.updater.set(state.clone());
                let shapes = rig.settle();
                let from = shown(&shapes, title).unwrap_or_else(|| panic!("{}: no {title}", skin.id()));
                check(&rig, shapes[from - 1..].to_vec(), &format!("{} {title} {size:?}", skin.id()), &mut bad);
            }
            rig.tap(tr("Later"));
            assert!(shown(&rig.settle(), "a reason").is_none() && !rig.app.host.offer, "{}: still there", skin.id());
        }
        bad
    });
}

/// The invitation to the Discord waits for the other questions, reads in every skin and comes once: either
/// answer ends it.
#[test]
fn the_discord_invites_once() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(1280.0, 720.0), vec2(372.0, 660.0)].into_iter().enumerate() {
            let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
            i18n::set_german((n + j) % 2 == 0);
            (rig.app.host.invite, rig.app.host.ready) = (true, true);
            assert_eq!(rig.app.host.question(), None, "the demo asks nothing");
            (rig.app.host.demo, rig.app.host.ready) = (false, false);
            assert_eq!(rig.app.host.question(), None, "the setup comes first");
            rig.app.host.ready = true;
            rig.app.host.ask = Some(asked(false));
            assert_eq!(rig.app.host.question(), Some(Question::Read));
            rig.app.host.allow(Word::No);
            let title = tr("Come and join us on Discord!");
            let shapes = rig.settle();
            let from = shapes.iter().position(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == title)).unwrap_or_else(|| panic!("{}: no invitation", skin.id()));
            check(&rig, shapes[from - 1..].to_vec(), &format!("{} invitation {size:?}", skin.id()), &mut bad);
            rig.tap(tr(if j == 0 { "Join" } else { "No, thanks" }));
            assert!(!rig.app.host.invite && rig.app.host.question().is_none(), "{}: asks again", skin.id());
        }
        bad
    });
}

/// One found later shows in the status bar only, and never two questions at once: the first one stays.
#[test]
fn a_later_find_asks_nothing_and_one_question_waits_for_the_other() {
    let mut rig = Rig::new(vec2(1000.0, 700.0));
    let h = &mut rig.app.host;
    h.demo = false;
    h.updater.set(found());
    assert_eq!(h.question(), Some(Question::Update));
    h.ask = Some(asked(false));
    assert_eq!(h.question(), Some(Question::Update));
    h.offer = false;
    assert_eq!(h.question(), Some(Question::Read));
    h.offer = true;
    assert_eq!(h.question(), Some(Question::Read), "it was there first");
    h.allow(Word::No);
    assert_eq!(h.question(), Some(Question::Update));
    h.updater.set(update::State::Idle);
    h.check_again();
    h.updater.set(found());
    assert_eq!(h.question(), None, "not found at the start");
}

/// A kind switched off leaves the log, not the notices over the panels, and comes back with its lines.
#[test]
fn the_log_shows_what_the_player_chose() {
    let mut rig = Rig::dressed(vec2(1280.0, 760.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.show_settings = true;
    rig.app.settings.area = Area::Display;
    rig.settle();
    let logged = |kind| stats::with(|s| s.log.iter().any(|e| e.kind() == kind));
    assert!(logged(1) && logged(7));
    rig.tap("aUEC received");
    rig.settle();
    assert_eq!((rig.app.log_off, logged(1), logged(0)), (0b10, false, true));
    rig.app.log_off = 1 << 7;
    rig.stats.log.push(stats::Entry { at_s: 1300, what: "CRIMESTAT".into(), name: "2".into(), notice: true });
    rig.stats.log_rev += 1;
    rig.settle();
    assert!(rig.app.toast.as_ref().is_some_and(|t| t.0 == "CRIMESTAT 2") && !logged(7), "{:?}", rig.app.toast);
    rig.app.log_off = 0;
    rig.settle();
    assert!(logged(1) && logged(7));
}

/// Two questions stand before the list is gone, the buttons change places, and the list of another
/// channel stays.
#[test]
fn the_list_is_wiped_only_after_two_questions() {
    let mut rig = Rig::dressed(vec2(1280.0, 760.0), SKINS[0], Scenario::OnFoot, "Aegis");
    let one = catalogue().blueprints.iter().find(|b| !b.starter).unwrap().name;
    rig.app.host.change_real(|b| b.mark(one, true));
    rig.app.host.swap_group("PTU".into());
    rig.app.show_settings = true;
    rig.app.settings.area = Area::Blueprints;
    rig.settle();
    let listed = |rig: &mut Rig| rig.app.host.real(|b| b.owned.len());
    assert_eq!(listed(&mut rig), 0, "a test server starts with an empty list");
    rig.tap("Take over the list of LIVE");
    assert_eq!(listed(&mut rig), 1);
    let place = |rig: &mut Rig, what: &str| texts(&rig.step(vec![])).iter().find(|(_, t)| t.galley.text().eq_ignore_ascii_case(what)).unwrap().1.pos.x;
    rig.tap("Delete the list …");
    let left = place(&mut rig, "Cancel") < place(&mut rig, "Continue");
    rig.tap("Continue");
    assert_eq!((listed(&mut rig), place(&mut rig, "Cancel") < place(&mut rig, "Delete for good")), (1, !left), "a double tap must not delete");
    rig.tap("Delete for good");
    assert_eq!(listed(&mut rig), 0);
    rig.app.host.swap_group("LIVE".into());
    assert_eq!(listed(&mut rig), 1, "the list of LIVE is another one");
}

/// A new invite must reach all three places.
#[test]
fn the_discord_invite_is_the_same_everywhere() {
    for (place, text) in [("README.md", include_str!("../../README.md")), ("docs/index.html", include_str!("../../docs/index.html"))] {
        assert!(text.contains(settings::DISCORD), "{place} has another one");
        assert_eq!(text.matches("discord.gg/").count(), text.matches(settings::DISCORD).count(), "{place} has an old one");
    }
}

/// The newest entry of the changelog is open, the four before it fold out one by one.
#[test]
fn older_changes_fold_out() {
    let mut rig = Rig::dressed(vec2(1280.0, 1500.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.show_settings = true;
    rig.app.settings.area = Area::About;
    let own: Vec<_> = update::changes().take(6).map(|(v, text)| (format!("New in v{v}"), update::bullets(text, false).remove(0))).collect();
    // of each version: whether it is listed, whether its first line shows
    let look = |rig: &mut Rig| {
        let shapes = rig.settle();
        let on = |what: &str| texts(&shapes).iter().any(|(_, t)| t.galley.text().trim_start_matches("›  ") == what);
        own.iter().map(|(title, line)| (on(title), on(line))).collect::<Vec<_>>()
    };
    let (open, shut, none) = ((true, true), (true, false), (false, false));
    assert_eq!(look(&mut rig), [open, shut, shut, shut, shut, none]);
    rig.tap(&own[1].0);
    rig.tap(&own[3].0);
    assert_eq!(look(&mut rig), [open, open, shut, open, shut, none]);
    rig.tap(&own[1].0);
    assert_eq!(look(&mut rig), [open, shut, shut, open, shut, none]);
    // a waiting update is the newest then, and the oldest makes room
    rig.app.host.updater.set(found());
    assert_eq!(look(&mut rig).iter().map(|l| l.0).collect::<Vec<_>>(), [true, true, true, true, false, false]);
}

/// Without the tracker there is no page of blueprints; the contracts still name theirs.
/// Whatever marks the list as changed sends all of it to every iPad.
#[test]
fn looking_at_the_settings_sends_no_blueprints() {
    for area in Area::ALL {
        let mut rig = Rig::new(vec2(1000.0, 700.0));
        // as without the demo: the player's own list is the shared one
        rig.app.host.kept = None;
        rig.app.show_settings = true;
        rig.app.settings.area = area;
        let sent = rig.app.host.blueprints.subscribe();
        rig.step(vec![]);
        assert!(!sent.has_changed().unwrap(), "{area:?}");
    }
}

/// A tap on the contract on the SELF page opens the CONTRACT page in the same MFD, in every skin.
#[test]
fn a_tap_on_the_contract_opens_its_page() {
    in_every_skin(|_, skin| {
        let mut rig = Rig::dressed(vec2(632.0, 740.0), skin, Scenario::OnFoot, "Aegis");
        rig.app.one_panel = true;
        rig.settle();
        rig.turn(0, PageId::SelfPage);
        rig.settle();
        let on = |rig: &Rig| *rig.app.panels[0].chosen.values().next().unwrap();
        let at = rig.find("Cargo delivery to Everus Harbor");
        rig.press(at, true);
        assert_eq!(on(&rig), PageId::SelfPage, "only with the release");
        rig.press(at, false);
        assert_eq!(on(&rig), PageId::Mission, "{}", skin.id());
        // there the same place leads nowhere
        rig.settle();
        rig.press(at, true);
        rig.press(at, false);
        assert_eq!(on(&rig), PageId::Mission);
        vec![]
    });
}

#[test]
fn without_the_tracker_the_page_is_gone() {
    let mut rig = Rig::dressed(vec2(632.0, 740.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.one_panel = true;
    let tab = |rig: &mut Rig| texts(&rig.settle()).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case("Blueprints"));
    assert!(tab(&mut rig));
    rig.app.no_tracker = true;
    assert!(!tab(&mut rig));
}

/// The blueprints follow into every seat as a tab, never as an MFD more, unless the player keeps them on foot.
#[test]
fn in_a_seat_the_blueprints_are_a_tab_until_switched_off() {
    for scenario in [Scenario::Pilot, Scenario::Ground, Scenario::Gunner] {
        let mut rig = Rig::dressed(vec2(1600.0, 740.0), SKINS[0], scenario, "Aegis");
        let tab = |rig: &mut Rig| texts(&rig.settle()).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case("Blueprints"));
        assert!(tab(&mut rig), "{scenario:?}");
        let others = context::pages(Some(&rig.frame())).iter().filter(|p| **p != PageId::Blueprints).count();
        assert_eq!(rig.app.panels.len(), others.min(3), "{scenario:?}");
        rig.app.foot_only = true;
        assert!(!tab(&mut rig), "{scenario:?}");
        rig.app.foot_only = false;
        rig.app.no_tracker = true;
        assert!(!tab(&mut rig), "{scenario:?}");
    }
    // on foot the switch changes nothing
    let mut rig = Rig::dressed(vec2(632.0, 740.0), SKINS[0], Scenario::OnFoot, "Aegis");
    rig.app.foot_only = true;
    assert!(texts(&rig.settle()).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case("Blueprints")));
}

fn away() -> ConnectionStatus {
    ConnectionStatus::Disconnected { last_error: Some("tcp connect error: connection refused".into()) }
}

/// The start page reads in every skin at every size and in every state, and its buttons work. Every other
/// size has the server info built in: each skin meets each state with it and without.
#[test]
fn the_start_page_reads_and_works() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        let sizes = [vec2(1280.0, 676.0), vec2(768.0, 980.0), vec2(372.0, 620.0), vec2(1600.0, 420.0), vec2(1920.0, 1036.0), vec2(600.0, 420.0)];
        for (j, size) in sizes.into_iter().enumerate() {
            for (k, status) in [away(), ConnectionStatus::Unauthenticated, ConnectionStatus::Connected].into_iter().enumerate() {
                let (german, info) = ((n + j + k) % 2 == 0, (n + j) % 2 == 0);
                let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, "Aegis");
                i18n::set_german(german);
                rig.wait = Some(status);
                rig.app.show_debug = info;
                (rig.app.host.passphrase, rig.app.host.met) = ("secret".into(), true);
                let at = format!("{} start {k} {size:?}{}{}", skin.id(), if info { " info" } else { "" }, if german { " de" } else { "" });
                let shapes = rig.settle();
                check(&rig, shapes, &at, &mut bad);
                if k == 0 {
                    rig.tap(tr("Setup"));
                    let shapes = rig.settle();
                    check(&rig, shapes, &format!("{at} setup"), &mut bad);
                    rig.app.setup = Some(false);
                    // not "user.cfg": the server info names it too
                    assert!(!shows(&mut rig, tr("Copy the passphrase in the game")), "{at}");
                }
            }
        }
        bad
    });
}

fn reads(rig: &mut Rig, what: &str) -> bool {
    let what = what.to_lowercase();
    texts(&rig.step(vec![])).iter().any(|(clip, t)| t.galley.text().to_lowercase().contains(&what) && clip.contains(t.galley.rect.translate(t.pos.to_vec2()).center()))
}

fn shows(rig: &mut Rig, what: &str) -> bool {
    texts(&rig.settle()).iter().any(|(_, t)| t.galley.text().contains(what))
}

/// The server info is part of the start page, not an MFD of its own; in the game it is one.
#[test]
fn the_start_page_has_the_server_info_built_in() {
    let mut rig = Rig::new(vec2(1600.0, 760.0));
    rig.app.show_debug = true;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), rig.size)), ..Default::default() };
    let mut out = rig.ctx.clone().run_ui(input, |ui| rig.app.show(ui, None, Default::default()));
    out.textures_delta.clear();
    assert_eq!(rig.app.panels.len(), 1);
    assert!(texts(&out.shapes).iter().any(|(_, t)| t.galley.text() == "No server info from the game"));
    rig.step(vec![]);
    assert_eq!(rig.app.panels.len(), 3);
}

/// While the game does not run, the start page hints at the server info's setting only where the setup is
/// not done.
#[test]
fn a_finished_setup_gets_no_hint_at_the_server_info_while_the_game_is_away() {
    let mut rig = Rig::dressed(vec2(1280.0, 676.0), SKINS[1], Scenario::OnFoot, "Aegis");
    i18n::set_german(false);
    rig.app.show_debug = true;
    for (status, passphrase, met, hint) in [(away(), "", true, true), (away(), "secret", false, true), (away(), "secret", true, false), (ConnectionStatus::Unauthenticated, "secret", true, true)] {
        rig.wait = Some(status);
        (rig.app.host.passphrase, rig.app.host.met) = (passphrase.into(), met);
        assert_eq!(shows(&mut rig, "No server info from the game"), hint, "{passphrase} {met}");
    }
}

/// The setup comes by itself only while there is no passphrase or the game has never answered, and never
/// once it answers. The server mode goes by the same rule.
#[test]
fn the_setup_shows_only_before_the_first_time() {
    let mut rig = Rig::dressed(vec2(1280.0, 676.0), SKINS[1], Scenario::OnFoot, "Aegis");
    i18n::set_german(false);
    rig.wait = Some(away());
    rig.app.host.passphrase.clear();
    rig.app.host.met = true;
    assert!(shows(&mut rig, "user.cfg") && shows(&mut rig, "No connection to Star Citizen yet") && shows(&mut rig, "passphrase is still missing") && !shows(&mut rig, "refused"));
    rig.tap("Enter");
    assert!(rig.app.show_settings && rig.app.settings.area == Area::Game);
    rig.app.host.passphrase = "secret".into();
    assert!(!shows(&mut rig, "user.cfg") && shows(&mut rig, "Waiting for"));
    // a game that never answered may lack the two lines
    rig.app.host.met = false;
    assert!(shows(&mut rig, "user.cfg"));
    rig.app.host.passphrase.clear();
    rig.wait = Some(ConnectionStatus::Connected);
    assert!(!shows(&mut rig, "user.cfg") && shows(&mut rig, "In main menu") && !shows(&mut rig, "Setup"));

    let th = rig.app.skin.dress(theme::NEUTRAL);
    let server = |rig: &mut Rig, what: &str| {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), rig.size)), ..Default::default() };
        let mut out = rig.ctx.clone().run_ui(input, |ui| _ = rig.app.server_standby(ui, &th, None));
        out.textures_delta.clear();
        texts(&out.shapes).iter().any(|(_, t)| t.galley.text().contains(what))
    };
    for (passphrase, met, steps) in [("", true, true), ("secret", false, true), ("secret", true, false)] {
        (rig.app.host.passphrase, rig.app.host.met) = (passphrase.into(), met);
        assert_eq!(server(&mut rig, "user.cfg"), steps, "{passphrase} {met}");
        assert_eq!(server(&mut rig, &th.word("Setup")), !steps, "{passphrase} {met}");
    }
}

/// The calculator reads in every skin, whatever was typed, and its keys and pins work.
#[test]
fn the_scanner_reads_and_works() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(632.0, 740.0), vec2(372.0, 660.0), vec2(768.0, 1024.0)].into_iter().enumerate() {
            let german = (j + n) % 2 == 0;
            let mut rig = Rig::dressed(size, skin, Scenario::Scan, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
            i18n::set_german(german);
            rig.app.one_panel = true;
            (0..3).for_each(|_| drop(rig.step(vec![])));
            let mut look = |rig: &mut Rig, state: &str| {
                let mut shapes = rig.settle();
                // the tabs of the HUD are another test's (`texts_are_legible_and_apart` leaves them out)
                if n == 0 {
                    shapes.retain(|s| s.shape.visual_bounding_rect().bottom() > 52.0);
                }
                check(rig, shapes, &format!("{} {state} {size:?}{}", skin.id(), if german { " de" } else { "" }), &mut bad);
            };
            look(&mut rig, "closed");
            rig.tap(tr("Find materials"));
            look(&mut rig, "finder");
            // letters narrow it down, a tap opens the places, the pin there is the scanner's
            rig.step("copp".chars().map(|d| egui::Event::Text(d.into())).collect());
            look(&mut rig, "finder, letters");
            rig.tap("Copper");
            look(&mut rig, "finder, open");
            assert!(texts(&rig.step(vec![])).iter().any(|(_, t)| t.galley.text().contains(tr("Usually"))), "{}: no detail", skin.id());
            // only with a catalogue of the systems the demo flies in
            if texts(&rig.step(vec![])).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case(tr("Nearest first"))) {
                rig.tap(tr("Nearest first"));
                assert!(rig.app.order.near, "{}: the order stays", skin.id());
            }
            rig.app.scan = Default::default();
            rig.tap(tr("Signature scanner"));
            look(&mut rig, "empty");
            let c = catalogue();
            let copper = c.materials.iter().find(|m| m.name == "Copper").or(c.materials.iter().find(|m| m.signature.is_some())).unwrap();
            rig.app.scan.pins = vec![copper.name.into(), c.materials.iter().rfind(|m| m.signature.is_some()).unwrap().name.into()];
            let sum = (copper.signature.unwrap() * 3).to_string();
            // the first digit with the key on the page, the rest on the keyboard
            rig.tap(&sum[..1]);
            look(&mut rig, "one digit");
            rig.step(sum[1..].chars().map(|d| egui::Event::Text(d.into())).collect());
            look(&mut rig, "exact");
            let shown = texts(&rig.step(vec![]));
            assert!(shown.iter().any(|(_, t)| t.galley.text().contains(&format!("3 × {}", tr(copper.name)))), "{}: {sum} is not known", skin.id());
            rig.step("12000".chars().fold(vec![egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], |mut e, d| {
                e.push(egui::Event::Text(d.into()));
                e
            }));
            look(&mut rig, "several");
            rig.tap("12000");
            look(&mut rig, "open");
            rig.step(vec![egui::Event::Text("1".into())]);
            look(&mut rig, "unknown");
            // a number StarMFD read off the game's picture comes by itself, and the last ones stay below it
            let shown = |rig: &mut Rig, what: &str| texts(&rig.step(vec![])).iter().any(|(_, t)| t.galley.text().eq_ignore_ascii_case(what));
            rig.app.scan = Default::default();
            (rig.stats.signature, rig.stats.scans) = (sum.parse().ok(), vec![sum.parse().unwrap(), 12000, 999]);
            look(&mut rig, "read");
            // where StarMFD reads the number itself the keys are away, and a button brings them out
            let key = |rig: &mut Rig| texts(&rig.step(vec![])).iter().any(|(_, t)| t.galley.text() == "7");
            rig.stats.reads = true;
            look(&mut rig, "read, keys away");
            // the reader sees a number and is not sure yet, then it is
            (rig.stats.sees, rig.stats.signature) = (true, None);
            look(&mut rig, "the reader is at it");
            (rig.stats.sees, rig.stats.signature) = (true, sum.parse().ok());
            look(&mut rig, "the reader is sure");
            assert!(!key(&mut rig), "{}: the keys are still there", skin.id());
            rig.app.scan.show_keys();
            look(&mut rig, "read, keys out");
            assert!(key(&mut rig), "{}: the keys do not come out", skin.id());
            rig.stats.reads = false;
            assert!(rig.app.scan.typed() == sum && shown(&mut rig, tr("Last scanned")), "{}: {sum} is not taken over", skin.id());
            rig.tap("12000");
            look(&mut rig, "one of the last");
            assert_eq!(rig.app.scan.typed(), "12000", "{}: a tap shows it again", skin.id());
            // the stroke for "in sight" belongs to the number read, not to this one
            rig.stats.reads = true;
            let lines = |rig: &mut Rig| rig.settle().iter().filter(|s| matches!(&s.shape, Shape::LineSegment { stroke, .. } if stroke.width == 3.0)).count();
            let other = lines(&mut rig);
            (rig.stats.sees, rig.stats.signature) = (false, None);
            assert_eq!(lines(&mut rig), other, "{}: 12000 passes for the number in sight", skin.id());
            assert_eq!(rig.app.scan.typed(), "12000");
            // the next rock shows the same number as the one before
            (rig.stats.sees, rig.stats.signature) = (true, sum.parse().ok());
            assert_eq!(lines(&mut rig), other + 1, "{}: no stroke", skin.id());
            assert_eq!(rig.app.scan.typed(), sum, "{}: not taken over again", skin.id());
            // the running stroke does not draw the window at the screen's rate
            rig.stats.signature = None;
            rig.settle();
            let (tx, asked) = std::sync::mpsc::channel();
            rig.ctx.set_request_repaint_callback(move |i| {
                let _ = tx.send(i.delay);
            });
            rig.step(vec![]);
            let soonest = asked.try_iter().min();
            assert!(soonest.is_some_and(|d| d >= std::time::Duration::from_millis(30)), "{}: {soonest:?}", skin.id());
            (rig.stats.reads, rig.stats.sees) = (false, false);
            // nothing in sight any more: the list stays, on the closed page too
            rig.app.scan = Default::default();
            look(&mut rig, "closed, the last ones");
            assert!(rig.app.scan.typed().is_empty() && shown(&mut rig, tr("Last scanned")) && shown(&mut rig, "12000"), "{}: the last ones are gone", skin.id());
        }
        bad
    });
}

/// Pages of a look as pictures, to judge it without opening a window:
/// `SNAP="glass,2,Aegis,632x740,Pilot,en;…" SNAP_OUT=sheet.png cargo test snap -- --ignored`
/// (skin, index into `Scenario::ALL`, maker, size, pages of the panels joined by `+`; then as needed
/// language, `settings` (`settings3` for its fourth area), `pad` for the iPad's, `pins` with some materials pinned, `hand`, `hip` or `off` for where the helmet is, `ask` for the question before the game is read, `update` for an update found at the start, `invite` for the invitation to the Discord, `wait`, `setup`, `menu` or `refused` for the start page, or a held point `x:y`, steps, actions joined by `+`, `stall`, `now` to catch animations half way (use few steps), `@text` to tap a text, or `#text` to type one).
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
        // a ship of this PC's game (`SHIP_BIN` of `real_ships`), or how the page looks before there is one
        let craft = match std::env::var("SNAP_SHIP").as_deref() {
            Ok("none") => Default::default(),
            Ok(file) => crate::model::Craft { ship: std::fs::read(file).unwrap(), ..Default::default() },
            Err(_) => crate::model::Craft::sample(),
        };
        let mut rig = Rig::dressed(size, skin::by_id(v[0]), Scenario::ALL[v[1].parse::<usize>().unwrap()], v[2]);
        rig.app.host.craft.send_replace(craft);
        // the app starts in English
        i18n::set_german(v.get(5) == Some(&"de"));
        rig.app.one_panel = pages.len() == 1;
        rig.mode = pages.contains(&"Scan").then_some(ActorOperatorMode::Scanning);
        rig.tank = match v.get(8) {
            Some(&"tank") => Some(ActorCrewRole::Pilot),
            Some(&"turret") => Some(ActorCrewRole::Gunner),
            _ => None,
        };
        rig.app.show_debug = pages.contains(&"Server info");
        // "settings", or the number of an area behind it
        if let Some(area) = v.get(6).and_then(|s| s.strip_prefix("settings")) {
            rig.app.show_settings = true;
            rig.app.settings.area = Area::ALL[area.parse().unwrap_or(0)];
        }
        rig.helmet = match v.get(6) {
            Some(&"hand") => Some(stats::Helmet::Hand),
            Some(&"hip") => Some(stats::Helmet::Hip),
            Some(&"off") => Some(stats::Helmet::Off),
            _ => None,
        };
        if v.get(6) == Some(&"pins") {
            rig.app.scan.pins = catalogue().materials.iter().filter(|m| m.signature.is_some()).step_by(6).take(3).map(|m| m.name.into()).collect();
        }
        rig.pad = (v.get(6) == Some(&"pad")).then_some(true);
        if v.get(6) == Some(&"ask") {
            rig.app.host.demo = false;
            rig.app.host.ask = Some(asked(false));
        }
        if v.get(6) == Some(&"invite") {
            (rig.app.host.demo, rig.app.host.invite, rig.app.host.ready) = (false, true, true);
        }
        if v.get(6) == Some(&"update") {
            rig.app.host.updater.set(found());
        }
        rig.wait = match v.get(6) {
            Some(&"wait" | &"setup") => Some(away()),
            Some(&"menu") => Some(ConnectionStatus::Connected),
            Some(&"refused") => Some(ConnectionStatus::Unauthenticated),
            _ => None,
        };
        rig.app.setup = Some(v.get(6) == Some(&"setup"));
        rig.app.host.texts.show(written(true));
        rig.app.deck.favs = ["emote_salute", "emote_cheer", "emote_sit"].map(String::from).to_vec().into();
        rig.step(vec![]);
        rig.step(vec![]);
        let all = {
            let mut p = context::pages(Some(&rig.frame()));
            p.push(PageId::Debug);
            p
        };
        // the start page has no tabs
        let tabs = if rig.wait.is_none() { &pages[..] } else { &[] };
        for (i, name) in tabs.iter().enumerate() {
            rig.turn(i, *all.iter().find(|p| p.label() == *name).unwrap_or_else(|| panic!("{name} not in {all:?}")));
        }
        // "action+action", or stall; tank and turret are the seats of an armed ground vehicle
        for what in v.get(8).iter().flat_map(|a| a.split('+')) {
            match what {
                "stall" => rig.stall = true,
                "tank" | "turret" | "now" => {}
                a if a.starts_with('@') => rig.tap(&a[1..]),
                a if a.starts_with('#') => drop(rig.step(a[1..].chars().map(|c| egui::Event::Text(c.into())).collect())),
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
        let now = v.get(8).is_some_and(|a| a.split('+').any(|w| w == "now"));
        let shapes = if now { rig.step(vec![]) } else { rig.settle() };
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
        for (n, skin) in SKINS.iter().copied().enumerate() {
            for (i, (scenario, page)) in PAGES.into_iter().enumerate() {
                if (n + i) % 8 != k {
                    continue;
                }
                let sizes = [vec2(632.0, 740.0), vec2(372.0, 660.0), vec2(1024.0, 768.0)];
                // in space and close to a stall the pilot's page shows other things; last, every reading as wide as it gets
                let states = if page == PageId::Pilot { 4 } else { 1 };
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
                    if j / 3 == 3 {
                        rig.stats.h2_left_s = Some(5940.0);
                        rig.tweak = Some(Box::new(widest));
                    }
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
                    let at = format!("{} {page:?} {maker} {size:?}{}{}", skin.id(), if german { " de" } else { "" }, ["", " space", " stall", " widest"][j / 3]);
                    check_page(&rig, shapes, &at, &mut bad);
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

/// The ship in 3D: without a model, and while its gear moves, on every page that shows it.
#[test]
fn the_ship_reads_in_every_state() {
    use crate::model::Craft;
    in_every_skin(|_, skin| {
        let mut bad = Vec::new();
        for page in [PageId::Pilot, PageId::Ship, PageId::Weapons] {
            for (state, craft) in [("none", Craft::default()), ("gear", Craft::sample())] {
                let mut rig = Rig::dressed(vec2(480.0, 700.0), skin, Scenario::Pilot, "Aegis");
                rig.app.one_panel = true;
                rig.app.host.craft.send_replace(craft);
                rig.step(vec![]);
                rig.step(vec![]);
                rig.turn(0, page);
                rig.settle();
                let still = rig.step(vec![]);
                if state == "gear" {
                    rig.sim.apply("v_toggle_landing_system");
                    (0..12).for_each(|_| drop(rig.step(vec![])));
                }
                let shapes = rig.step(vec![]);
                let at = format!("{} {page:?} {state}", skin.id());
                // its picture is a texture that no other state has
                let ships = |shapes: Vec<ClippedShape>| {
                    let names = rig.ctx.tex_manager();
                    let names = names.read();
                    let of = |id| names.meta(id).is_some_and(|m| m.name == "ship");
                    rig.ctx.tessellate(shapes, 1.0).into_iter().filter(|c| matches!(&c.primitive, Primitive::Mesh(m) if of(m.texture_id))).count()
                };
                let shown = (skin.id() != "console" || page == PageId::Pilot) && (skin.id() != "livery" || page == PageId::Ship) && (skin.id() != SKINS[0].id() || page == PageId::Pilot);
                if (ships(shapes.clone()) > 0) != (shown && state == "gear") {
                    bad.push(format!("{at}: {} pictures of the ship", ships(shapes.clone())));
                }
                check_page(&rig, still, &at, &mut bad);
                check_page(&rig, shapes, &format!("{at} on its way"), &mut bad);
            }
        }
        bad
    });
}

/// In quantum travel streaks of light rush past the ship in every skin, the page still reads, and they are
/// gone again after it.
#[test]
fn streaks_rush_past_the_ship_in_quantum_travel() {
    fn lines(shapes: &[ClippedShape]) -> usize {
        fn walk(s: &Shape) -> usize {
            match s {
                Shape::Vec(v) => v.iter().map(walk).sum(),
                Shape::LineSegment { .. } => 1,
                _ => 0,
            }
        }
        shapes.iter().map(|s| walk(&s.shape)).sum()
    }
    in_every_skin(|_, skin| {
        let mut bad = Vec::new();
        let mut rig = Rig::dressed(vec2(480.0, 700.0), skin, Scenario::Pilot, "Aegis");
        rig.app.one_panel = true;
        rig.app.host.craft.send_replace(crate::model::Craft::sample());
        rig.step(vec![]);
        rig.step(vec![]);
        rig.turn(0, if skin.id() == "livery" { PageId::Ship } else { PageId::Pilot });
        let before = lines(&rig.settle());
        rig.sim.apply("v_toggle_qdrive_engagement");
        // not checked on its way in: the HUD's speed dial lets the old reading drop through the new one then
        let during = rig.settle();
        rig.sim.apply("v_toggle_qdrive_engagement");
        let after = lines(&rig.settle());
        // many of them are out of reach at any time, and each has two parts
        if lines(&during) < before + 40 || after > before + 20 {
            bad.push(format!("{}: {before} lines before, {} in quantum travel, {after} after", skin.id(), lines(&during)));
        }
        check_page(&rig, during, &format!("{} in quantum", skin.id()), &mut bad);
        bad
    });
}

/// In NAV the game takes the shields down: no skin shows their levels on the pilot's page then.
#[test]
fn shields_are_left_out_in_nav() {
    in_every_skin(|_, skin| {
        let mut rig = Rig::dressed(vec2(480.0, 700.0), skin, Scenario::Pilot, "Aegis");
        rig.app.one_panel = true;
        rig.app.host.craft.send_replace(crate::model::Craft::sample());
        // levels that no other reading has
        rig.tweak = Some(Box::new(|f| {
            if let Some(s) = f.vehicle.as_mut().and_then(|v| v.state.as_mut()).and_then(|v| v.shields.as_mut()) {
                s.faces = vec![0.37, 0.41, 0.43, 0.47];
            }
        }));
        let shown = |shapes: &[ClippedShape]| texts(shapes).iter().filter(|t| ["37", "41", "43", "47"].contains(&t.1.galley.text())).count();
        let scm = shown(&rig.settle());
        rig.sim.apply("v_master_mode_cycle");
        // they do not vanish at once: each skin lets them go in its own way
        (0..2).for_each(|_| drop(rig.step(vec![])));
        let going = shown(&rig.step(vec![]));
        // levels that the game does not take down go too, after a while
        (0..60).for_each(|_| drop(rig.step(vec![])));
        let nav = shown(&rig.settle());
        // Livery writes each twice
        if scm < 4 || going < 4 || nav != 0 { vec![format!("{}: {scm} levels of the shields in SCM, {going} on the way to NAV, {nav} in NAV", skin.id())] } else { vec![] }
    });
}

/// On the way into NAV the shields run out, join to one for the quantum drive, and go once that is ready. Every
/// skin reads at each of these moments.
#[test]
fn the_quantum_drive_spools_up_in_the_place_of_the_shields() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (k, size) in [vec2(372.0, 660.0), vec2(620.0, 760.0), vec2(1024.0, 768.0)].into_iter().enumerate() {
            // the SHIP page only where it is narrowest: each of these takes 200 pictures
            for page in [PageId::Pilot, PageId::Ship].into_iter().take(if k == 0 { 2 } else { 1 }) {
                let german = (k + n) % 2 == 0;
                i18n::set_german(german);
                let maker = theme::THEMES[(k * 5 + n) % theme::THEMES.len()].1.name;
                let mut rig = Rig::dressed(size, skin, if k == 1 { Scenario::Space } else { Scenario::Pilot }, maker);
                rig.app.one_panel = true;
                rig.app.host.craft.send_replace(crate::model::Craft::sample());
                rig.sim.apply("v_toggle_landing_system");
                rig.step(vec![]);
                rig.step(vec![]);
                rig.turn(0, page);
                rig.settle();
                let named = |shapes: &[ClippedShape]| texts(shapes).iter().any(|t| [" %", "QD "].iter().any(|w| t.1.galley.text().contains(w)) && t.1.galley.text().contains("50"));
                rig.sim.apply("v_master_mode_cycle");
                let mut seen = false;
                for step in 1..=200 {
                    let shapes = rig.step(vec![]);
                    seen |= named(&shapes);
                    // spooling, ready, gone
                    if [90, 172, 200].contains(&step) {
                        let at = format!("{} {page:?} {maker} {size:?}{} step {step}", skin.id(), if german { " de" } else { "" });
                        let mut found = Vec::new();
                        check_page(&rig, shapes, &at, &mut found);
                        // the needle of the Switch panel's dial lies over its numbers at some speeds
                        bad.extend(found.into_iter().filter(|f| !f.contains(" contrast ") || ["QD", "Quantum", i18n::tr("Ready"), "%"].iter().any(|w| f.contains(w))));
                    }
                }
                if page == PageId::Pilot && !seen {
                    bad.push(format!("{} {size:?}: no progress of the drive", skin.id()));
                }
            }
        }
        bad
    });
}

/// Every reading of flight, shields, tanks and quantum drive as wide as it gets.
fn widest(f: &mut Frame) {
    let Some(v) = f.vehicle.as_mut().and_then(|v| v.state.as_mut()) else { return };
    v.health = Some(1.0);
    if let Some(s) = v.shields.as_mut() {
        (s.level, s.faces) = (1.0, vec![1.0; 4]);
    }
    if let Some(q) = v.quantum_travel.as_mut() {
        (q.eta_seconds, q.remaining_distance_m) = (Some(5940.0), Some(888.8e9));
        if let Some(to) = q.destination.as_mut() {
            to.display_name = "Seraphim Station".into();
        }
    }
    if let Some(i) = v.flight.as_mut().and_then(|f| f.instruments.as_mut()) {
        (i.speed, i.altitude, i.radar_altitude, i.vertical_speed_indicator, i.heading) = (1050.0, Some(98_765.0), 98_765.0, -188.0, 288.4);
        (i.hydrogen_fuel, i.quantum_fuel) = (1.0, i.quantum_fuel.map(|_| 1.0));
        if let Some(g) = i.g_meter.as_mut() {
            (g.current, g.max) = (9.9, 12.5);
        }
        if let Some(b) = i.boost.as_mut() {
            b.reserves = 1.0;
        }
    }
}

/// `check` for the pages in the game. The HUD keeps its colours of 0.3 there, which are below the contrast the
/// others hold; where its texts stand and how large they are counts all the same.
fn check_page(rig: &Rig, shapes: Vec<ClippedShape>, at: &str, bad: &mut Vec<String>) {
    let mut found = Vec::new();
    check(rig, shapes, at, &mut found);
    let hud = rig.app.skin.id() == SKINS[0].id();
    bad.extend(found.into_iter().filter(|f| !hud || !f.contains(" contrast ")));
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
            // the search field takes what the keyboard types
            rig.tap(tr("Search"));
            look(&mut rig, "search, empty");
            rig.step("shield s1".chars().map(|d| egui::Event::Text(d.into())).collect());
            look(&mut rig, "search");
            assert!(rig.app.searching, "{}: the field is not open", skin.id());
            // a tablet's keyboard comes with the tap on the field and goes with one elsewhere
            assert!(rig.app.keyboard.get(), "{}: no keyboard", skin.id());
            rig.press(pos2(size.x / 2.0, size.y - 1.0), true);
            assert!(!rig.app.keyboard.get(), "{}: the keyboard stays", skin.id());
            rig.press(pos2(size.x / 2.0, size.y - 1.0), false);
            rig.app.panels[0].browse = Default::default();
            // on a phone the groups lie below the fold: the wheel brings them up
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -120.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
            rig.step(vec![egui::Event::PointerMoved((size / 2.0).to_pos2()), wheel]);
            (0..8).for_each(|_| drop(rig.step(vec![])));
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
            let (label, chip) = (find(" hitches"), find(&format!("/ {window} s")));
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

/// A tap so short that its press and its release come with the same frame still presses the tile.
#[test]
fn a_tap_within_one_frame_counts() {
    use egui::PointerButton::{Primary, Secondary};
    let mut rig = Rig::dressed(vec2(600.0, 900.0), SKINS[0], Scenario::OnFoot, "");
    rig.settle();
    let at = rig.find("mobiglas");
    let tap = |rig: &mut Rig, button| {
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        rig.step(vec![egui::Event::PointerMoved(at), event(true), event(false), egui::Event::PointerGone]);
        rig.ctx.data(|d| d.get_temp::<(f64, Option<String>)>(crate::tiles::ack_id("mobiglas"))).map(|(sent, _)| sent)
    };
    assert_eq!(tap(&mut rig, Secondary), None, "a right click never sends");
    rig.step(vec![]);
    let sent = tap(&mut rig, Primary);
    assert_eq!(sent, Some(rig.t));
}

/// A press whose tile vanished under the finger is gone for good. It fired when the tile came back in a frame
/// with any release in it, like the tap that closes the settings: cargo was thrown away without a press.
#[test]
fn a_press_left_on_a_tile_that_vanished_never_fires() {
    let mut rig = Rig::dressed(vec2(600.0, 900.0), SKINS[0], Scenario::Mining, "");
    rig.settle();
    let sent = |rig: &Rig| rig.ctx.data(|d| d.get_temp::<(f64, Option<String>)>(crate::tiles::ack_id(pages::HOLD_TO_SEND[0]))).filter(|s| s.1.is_none()).map(|s| s.0);
    let gear = |rig: &mut Rig| {
        let at = rig.find("⚙");
        rig.press(at, true);
        rig.press(at, false);
    };
    // the finger is down when the situation changes, and goes up where the tile no longer is
    let at = rig.find("Jettison volatile cargo");
    rig.press(at, true);
    rig.step(vec![]);
    rig.sim.scenario = Scenario::OnFoot;
    rig.settle();
    rig.press(at, false);
    // the settings open, the player sits down to mine again meanwhile, and the same button closes them:
    // that frame draws the tile again and has a release in it
    gear(&mut rig);
    rig.step(vec![]);
    assert!(rig.app.show_settings);
    rig.sim.scenario = Scenario::Mining;
    rig.settle();
    gear(&mut rig);
    assert!(!rig.app.show_settings);
    assert_eq!(sent(&rig), None, "the old press fired");
    // held in place for a second it still fires, on the release
    rig.settle();
    let at = rig.find("Jettison volatile cargo");
    rig.press(at, true);
    (0..22).for_each(|_| drop(rig.step(vec![])));
    assert_eq!(sent(&rig), None, "not before the finger is up");
    rig.press(at, false);
    assert_eq!(sent(&rig), Some(rig.t));
}

/// A press makes the icon of its tile sink, which must be no new picture of it for every step: egui renders
/// each size from the SVG, and the newer skins went through a handful of them for one tap.
#[test]
fn a_press_renders_no_icon_anew() {
    in_every_skin(|_, skin| {
        let mut rig = Rig::dressed(vec2(600.0, 900.0), skin, Scenario::OnFoot, "");
        rig.settle();
        let at = rig.find("mobiglas");
        // every texture that was ever made is in here
        let before = rig.textures.len();
        rig.press(at, true);
        (0..6).for_each(|_| drop(rig.step(vec![])));
        rig.press(at, false);
        (0..6).for_each(|_| drop(rig.step(vec![])));
        let new = rig.textures.len() - before;
        if new > 0 { vec![format!("{}: {new} new pictures for one press", skin.id())] } else { Vec::new() }
    });
}

/// While the gear moves every picture of the ship is a new one, in a texture one before it had. One of its own
/// size: two pictures of different sizes took each other's, and both were made anew in every frame.
#[test]
fn ship_pictures_keep_their_textures_while_the_gear_moves() {
    in_every_skin(|_, skin| {
        let mut bad = Vec::new();
        for size in [vec2(1600.0, 760.0), vec2(1024.0, 768.0), vec2(768.0, 1024.0)] {
            let mut rig = Rig::dressed(size, skin, Scenario::Pilot, "Aegis");
            rig.settle();
            rig.sim.apply("v_toggle_landing_system");
            // without the font atlas, which grows
            let sizes = |rig: &Rig| rig.textures.iter().filter(|t| *t.0 != TextureId::default()).map(|(id, t)| (*id, t.0)).collect::<HashMap<_, _>>();
            let mut before = sizes(&rig);
            for _ in 0..40 {
                rig.step(vec![]);
                let now = sizes(&rig);
                let other = now.iter().filter(|(id, size)| before.get(*id).is_some_and(|b| b != *size)).count();
                if other > 0 {
                    bad.push(format!("{} {size:?}: {other} pictures took a texture of another size", skin.id()));
                    break;
                }
                before = now;
            }
        }
        bad
    });
}

/// At rest no skin asks for more pictures than the pulse curve needs, 30 a second. Four of them asked for the
/// next one at once: the whole window was drawn as often as the screen could.
#[test]
fn a_page_at_rest_is_not_drawn_at_the_screens_rate() {
    in_every_skin(|_, skin| {
        let mut bad = Vec::new();
        for scenario in [Scenario::OnFoot, Scenario::Eva, Scenario::Pilot] {
            let mut rig = Rig::dressed(vec2(1024.0, 768.0), skin, scenario, "Aegis");
            rig.settle();
            rig.settle();
            let (tx, asked) = std::sync::mpsc::channel();
            rig.ctx.set_request_repaint_callback(move |i| {
                let _ = tx.send(i.delay);
            });
            rig.step(vec![]);
            let soonest = asked.try_iter().min();
            if soonest.is_some_and(|d| d < std::time::Duration::from_millis(30)) {
                bad.push(format!("{} {}: asks for the next picture after {soonest:?}", skin.id(), scenario.label()));
            }
        }
        bad
    });
}

/// Names from the game are no words of ours: in German a ship called "Pulse" read "Puls", like the curve of the
/// heart. What the game calls its ships, places and contracts stays as it is.
#[test]
fn names_from_the_game_are_not_translated() {
    let mut rig = Rig::dressed(vec2(1600.0, 760.0), SKINS[0], Scenario::Pilot, "Mirai");
    i18n::set_german(true);
    rig.tweak = Some(Box::new(|f| {
        if let Some(v) = f.vehicle.as_mut().and_then(|v| v.state.as_mut()) {
            (v.name, v.manufacturer) = ("Mirai Pulse".into(), "Mirai".into());
        }
    }));
    let shapes = rig.settle();
    let words: Vec<String> = texts(&shapes).iter().map(|t| t.1.galley.text().to_lowercase()).collect();
    assert!(words.iter().any(|w| w == "pulse") && !words.iter().any(|w| w == "puls"), "{words:?}");
    i18n::set_german(false);
}

/// Every skin writes a reading the way the others do. Up to 0.5.2 the HUD alone told the time of a quantum
/// jump in seconds, however long it was.
#[test]
fn every_skin_writes_a_reading_alike() {
    in_every_skin(|_, skin| {
        // high enough for the whole page
        let mut rig = Rig::dressed(vec2(700.0, 1600.0), skin, Scenario::Pilot, "Aegis");
        rig.app.one_panel = true;
        rig.tweak = Some(Box::new(|f| {
            let Some(v) = f.vehicle.as_mut().and_then(|v| v.state.as_mut()) else { return };
            if let Some(q) = v.quantum_travel.as_mut() {
                (q.eta_seconds, q.remaining_distance_m) = (Some(1500.0), Some(30.2e9));
            }
            if let Some(i) = v.flight.as_mut().and_then(|f| f.instruments.as_mut()) {
                i.heading = 359.7;
            }
        }));
        rig.step(vec![]);
        rig.step(vec![]);
        rig.turn(0, PageId::Pilot);
        let all: Vec<String> = texts(&rig.settle()).iter().map(|t| t.1.galley.text().to_string()).collect();
        let mut bad = Vec::new();
        if !all.iter().any(|t| t.ends_with("25 min")) {
            bad.push(format!("{}: no \"25 min\" to go in {all:?}", skin.id()));
        }
        // the Switch panel's compass has no number
        if skin.id() != "console" && !all.iter().any(|t| t == "000°") {
            bad.push(format!("{}: no heading \"000°\" in {all:?}", skin.id()));
        }
        // not every skin has the room for the distance
        if let Some(other) = all.iter().find(|t| t.ends_with(" Gm") && *t != "30.2 Gm") {
            bad.push(format!("{}: the distance reads \"{other}\"", skin.id()));
        }
        bad
    });
}

/// A key that waits or starts up has stripes that run, also the first time: `since` is endless for a value that
/// never changed and for a plain key, and the stripes that went by it were none at all.
#[test]
fn a_busy_key_has_its_stripes_from_the_first_time() {
    fn filled(s: &Shape, ink: Color32) -> usize {
        match s {
            Shape::Vec(v) => v.iter().map(|s| filled(s, ink)).sum(),
            Shape::Path(p) => (p.fill == ink) as usize,
            _ => 0,
        }
    }
    for (id, ink) in [("manual", Color32::WHITE.gamma_multiply(0.35)), ("livery", Color32::BLACK.gamma_multiply(0.1))] {
        let mut rig = Rig::dressed(vec2(600.0, 900.0), skin::by_id(id), Scenario::Pilot, "Aegis");
        rig.settle();
        // the ship runs: the start button shuts it down, which takes a moment
        let at = rig.find("Power off");
        rig.press(at, true);
        (0..22).for_each(|_| drop(rig.step(vec![])));
        let shapes = rig.press(at, false);
        let stripes: usize = shapes.iter().map(|s| filled(&s.shape, ink)).sum();
        assert!(stripes > 3, "{id}: {stripes} stripes on the key that shuts down");
    }
}

/// A window that changes its size must not fill the font texture: egui keeps the glyphs of every size it ever
/// laid out. With type sizes in steps there are only so many (`paint::step`). Before, one drag of the window's
/// corner left 34 to 268 MB behind, and as much again on the graphics card.
#[test]
fn dragging_the_window_does_not_fill_the_font_texture() {
    in_every_skin(|_, skin| {
        let mut rig = Rig::dressed(vec2(1000.0, 600.0), skin, Scenario::Pilot, "Aegis");
        // as wide as a graphics card takes it: what grows is the height
        rig.side = Some(8192);
        rig.settle();
        // the corner out and back, two seconds each way and no size twice
        for (i, back) in (0..120).map(|i| (i, 0.0)).chain((0..120).rev().map(|i| (i, 1.0))) {
            rig.size = vec2(1000.0 + 5.0 * i as f32 + 2.0 * back, 600.0 + 3.0 * i as f32 + back);
            rig.step(vec![]);
        }
        let rows = rig.textures[&TextureId::default()].0[1];
        // the Livery sets type of some hundred points
        let most = if skin.id() == "livery" { 4096 } else { 1024 };
        let mb = rows * 8192 * 4 / 1_000_000;
        if rows > most { vec![format!("{}: the font texture has {rows} rows of 8192 pixels, {mb} MB", skin.id())] } else { Vec::new() }
    });
}

/// The game's mark for "none" is f32::MAX (seen for RADAR). A reading of that kind must hang no skin: the tape
/// of the Glass cockpit counted its ticks up to it, which a release build never finishes.
#[test]
fn a_reading_beyond_any_scale_hangs_nothing() {
    in_every_skin(|_, skin| {
        for value in [f32::MAX, f32::INFINITY, f32::MIN, f32::NAN, 1e12] {
            for scenario in [Scenario::Pilot, Scenario::Space, Scenario::Ground] {
                let mut rig = Rig::dressed(vec2(1024.0, 768.0), skin, scenario, "Aegis");
                rig.tweak = Some(Box::new(move |f| {
                    let flight = f.vehicle.as_mut().and_then(|v| v.state.as_mut()).and_then(|s| s.flight.as_mut());
                    if let Some(i) = flight.and_then(|f| f.instruments.as_mut()) {
                        (i.speed, i.altitude, i.radar_altitude, i.vertical_speed_indicator) = (value, Some(value), value, value);
                    }
                }));
                rig.settle();
            }
        }
        Vec::new()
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

/// The helmet tile tells where the helmet is, in words and as a figure, on a narrow page and a wide one.
#[test]
fn the_helmet_tile_reads_in_every_state() {
    in_every_skin(|n, skin| {
        let mut bad = Vec::new();
        for (j, size) in [vec2(600.0, 900.0), vec2(1000.0, 900.0), vec2(372.0, 660.0)].into_iter().enumerate() {
            let german = (n + j) % 2 == 0;
            for (place, word) in [(stats::Helmet::On, "Worn"), (stats::Helmet::Hand, "In hand"), (stats::Helmet::Hip, "On hip"), (stats::Helmet::Off, "None")] {
                let mut rig = Rig::dressed(size, skin, Scenario::OnFoot, theme::THEMES[(n * 3 + j) % theme::THEMES.len()].1.name);
                i18n::set_german(german);
                (rig.app.one_panel, rig.helmet) = (true, Some(place));
                let shapes = rig.settle();
                let at = format!("{} {size:?} {word}", skin.id());
                if !texts(&shapes).iter().any(|(_, t)| t.galley.text().to_lowercase().contains(&tr(word).to_lowercase())) {
                    bad.push(format!("{at}: the tile does not say it"));
                }
                check(&rig, shapes, &at, &mut bad);
            }
        }
        bad
    });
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

/// The alarm sounds once each time, only where the player wants it, and a tap on the warning is not needed.
#[test]
fn the_helmet_alarm_sounds_once_where_it_is_wanted() {
    let sounds = |rig: &mut Rig, steps: usize| {
        (0..steps)
            .filter(|_| {
                rig.step(vec![]);
                let (frame, stats) = (rig.frame(), rig.stats.clone());
                rig.app.alarm_due(Some(&frame), stats, rig.t)
            })
            .count()
    };
    for (who, want) in [(0, 0), (sound::PAD, 0), (sound::PC, 1), (sound::BOTH, 1)] {
        let mut rig = Rig::dressed(vec2(600.0, 400.0), SKINS[0], Scenario::Eva, "Aegis");
        rig.app.alarm = who;
        assert_eq!(sounds(&mut rig, 40), 0, "the helmet is on");
        for _ in 0..2 {
            rig.sim.apply("toggleEquipHelmet");
            assert_eq!(sounds(&mut rig, 100), want, "{who}: helmet off");
            rig.sim.apply("toggleEquipHelmet");
            assert_eq!(sounds(&mut rig, 100), 0, "{who}: helmet on again");
        }
    }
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
