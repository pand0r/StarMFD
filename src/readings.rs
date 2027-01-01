//! What the instruments show: plain values read out of a frame, judged (low, urgent …) but not
//! drawn. The skins (`skin/`) see only these, never the game's own types, so every look tells
//! the same facts and a new one needs no telemetry knowledge.

use eframe::egui::{Context, Id};

use crate::context::Frame;
use crate::debug::{Level, Monitor};
use crate::i18n::{num, tr};
use crate::pages::{self, actor, clock, debug_info, distance, game_time_ms, in_space, instr, ratio, span, stall, veh, POWER_BUTTONS};
use crate::proto::v1::{
    countermeasures::CountermeasureType, vehicle_annunciator::AnnunciatorState, QuantumTravelState, VehicleQuantumTravel, VehicleType,
};
use crate::stats;
use crate::theme::Tone;

/// Everything a skin may know while it draws one frame.
pub struct Data<'a> {
    f: &'a Frame,
    ctx: &'a Context,
    mon: &'a Monitor,
    pub now: f64,
    /// Stale data, or the game's pause menu is open: the page steps back.
    pub dim: bool,
}

/// Shield levels 0..1. Faces are front, back, left, right; 2 are front and back, 1 is all around.
pub struct Shields {
    pub faces: Vec<f32>,
    /// `None`: the vehicle has no shields.
    pub level: Option<f32>,
    pub hull: Option<f32>,
    /// In NAV the game takes the shields down: once they ran out the pilot's page leaves their levels out (the
    /// user's wish).
    pub off: bool,
    /// What takes their place then, until the quantum drive is ready.
    pub charge: Charge,
}

impl Shields {
    /// The ship has all the room: neither shields nor the quantum drive's spool-up around it.
    pub fn free(&self) -> bool {
        self.off && !self.charge.on
    }

    /// The faces that join for the quantum drive; a ship without shields has empty ones then.
    pub fn ring(&self) -> Vec<f32> {
        if self.faces.is_empty() && self.off { vec![0.0; 4] } else { self.faces.clone() }
    }
}

/// The quantum drive spooling up in NAV.
#[derive(Clone, Copy, Default)]
pub struct Charge {
    /// It shows. What it showed last stays in `level` and `ready`, to fade away with.
    pub on: bool,
    pub level: f32,
    pub ready: bool,
    /// 1 when it became ready, 0 a moment later.
    pub flash: f32,
}

impl Charge {
    pub fn text(&self) -> String {
        if self.ready { tr("Ready").to_owned() } else { format!("{:.0} %", self.level * 100.0) }
    }
}

/// What the way into NAV needs to know of the frames before.
#[derive(Clone, Copy)]
struct Nav {
    /// When it was asked last.
    seen: f64,
    on: bool,
    off: bool,
    /// Sum of the faces, and when it changed last.
    level: f32,
    moved: f64,
    full: bool,
    /// When the drive became ready before the player's eyes.
    done: f64,
    shown: Charge,
}

/// Shields that stand still this long in NAV are left out too, in s. That the game takes their levels down to 0
/// is not checked.
const SHIELDS_STILL: f64 = 3.0;
/// How long empty shields wait for the quantum drive to begin, in s: they turn into its ring.
const SPOOL_WAIT: f64 = 1.0;
/// How long "Ready" stays, in s.
const READY_TIME: f64 = 1.4;

#[derive(Clone, Copy)]
pub struct Boost {
    pub reserves: f32,
    pub engaged: bool,
    /// The boost cut out and stays locked until it has recharged.
    pub critical: bool,
}

pub struct Flight {
    pub speed: f32,
    /// Top of the speed scale.
    pub max: f32,
    pub ground: bool,
    /// Far from any planet: altitude, radar, climb and heading mean nothing there.
    pub space: bool,
    /// Speed in m/s while travelling through quantum.
    pub quantum: Option<f64>,
    pub boost: Option<Boost>,
    pub altitude: Option<f32>,
    pub radar: Option<f32>,
    pub climb: f32,
    /// Air density in kg/m³, `None` in a vacuum. Thick air means drag, heat and wings that work.
    pub air: Option<f32>,
    /// Degrees, 0..360.
    pub heading: f32,
    /// Current and highest G.
    pub g: Option<(f32, f32)>,
    /// Master mode ("SCM"), and whether the ship is still switching to it.
    pub mode: Option<(String, bool)>,
    pub stall: bool,
    pub landed: bool,
}

/// One line of the fuel display.
pub struct Tank {
    /// "H2", "QT", "Boost".
    pub name: &'static str,
    pub level: f32,
    pub tone: Tone,
    /// Time left at the current burn rate: "18 min".
    pub left: Option<String>,
    /// The ship is switched off and reports nothing: `level` is the last one known (mark it with `paint::remembered`).
    pub held: bool,
}

impl Tank {
    /// "95 %", with the time left behind it where one is known.
    pub fn text(&self) -> String {
        format!("{:.0} %", self.level * 100.0) + &self.left.as_ref().map(|l| format!(" · {l}")).unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    Dark,
    Nominal,
    Minor,
    Major,
}

pub struct Quantum {
    pub word: &'static str,
    pub tone: Tone,
    pub destination: Option<String>,
    pub eta_s: Option<f32>,
    pub distance_m: Option<f64>,
    /// m/s, derived.
    pub speed: Option<f64>,
    pub spool: f32,
    pub calibration: f32,
}

pub struct Gun {
    pub name: String,
    pub powered: bool,
    pub ready: bool,
    /// Part of the selected group.
    pub selected: bool,
}

pub struct Weapons {
    /// Counts from 1.
    pub group: u32,
    pub preset: String,
    pub guns: Vec<Gun>,
    /// Countermeasures: name and how many are left.
    pub counters: Vec<(&'static str, u32)>,
}

pub struct Vital {
    pub name: &'static str,
    pub level: f32,
}

pub struct Pulse {
    pub bpm: f32,
    pub high: bool,
    /// Where the wave stands, in waves. Integrated over time, so a changing rate bends the wave
    /// instead of making it jump.
    pub phase: f64,
    /// Waves per second on screen.
    pub rate: f64,
}

pub struct Power {
    /// On/off of `POWER_BUTTONS`, in the same order.
    pub groups: [bool; 4],
    /// Groups the game only reports: coolers, life support, radar …
    pub lamps: Vec<(&'static str, bool)>,
}

pub struct Contract {
    pub title: String,
    pub objective: String,
    pub giver: String,
    pub left_s: Option<i64>,
    pub done: u32,
    /// 0: the contract counts no objectives.
    pub total: u32,
}

impl Contract {
    /// The countdown as text, and how urgent it is.
    pub fn time_left(&self) -> Option<(String, Tone)> {
        let l = self.left_s?;
        Some((clock(l), if l < CONTRACT_URGENT_S { Tone::Alert } else if l < CONTRACT_SOON_S { Tone::Warn } else { Tone::Accent }))
    }
}

pub struct Place {
    /// "Location", or "Destination" while the ship travels through quantum.
    pub label: &'static str,
    /// The last two levels of the hierarchy, the nearest last.
    pub names: Vec<String>,
    /// Who has jurisdiction, and an armistice.
    pub law: String,
}

/// A log line: how long ago, what happened, and whether the law around the player changed.
pub struct LogLine {
    pub ago: String,
    pub text: String,
    pub notice: bool,
}

/// A debug value with its history.
pub struct Stat {
    pub value: String,
    pub tone: Tone,
    pub details: Vec<String>,
    pub history: Vec<f32>,
    /// Top of the history's scale.
    pub max: f32,
}

/// Server hitches: in the newest report (about a second), in the window, the window in seconds, and
/// whether that is many.
pub struct Hitches {
    pub latest: u32,
    pub sum: u32,
    pub window_s: u32,
    pub many: bool,
}

/// Time left below which the contract's countdown turns amber, then red.
const CONTRACT_SOON_S: i64 = 900;
const CONTRACT_URGENT_S: i64 = 300;

/// Pulse rate at or above which the wave turns red.
const HIGH_BPM: f32 = 120.0;

/// Windows for the sum of hitches; a tap on the server tile steps through them (`tiles.rs`).
pub const HITCH_WINDOWS: [u32; 3] = [30, 60, 120];

pub fn hitch_window_id() -> Id {
    Id::unique("hitch_window")
}

/// Tone of a level 0..1 that should be full.
pub fn level_tone(v: f32) -> Tone {
    if v < 0.25 {
        Tone::Alert
    } else if v < 0.5 {
        Tone::Warn
    } else {
        Tone::Normal
    }
}

/// Waves per second on screen: slow and constant at rest, faster only once the pulse runs high.
fn wave_rate(bpm: f32) -> f64 {
    (0.6 + ((bpm as f64 - 100.0) / 60.0).max(0.0)).min(2.0)
}

/// Calm pulse wave, `phase` in 0..1: one soft hump and a shallow dip, deliberately not an ECG.
pub fn heartbeat(phase: f32) -> f32 {
    let g = |c: f32, w: f32| (-((phase - c) / w).powi(2)).exp();
    0.85 * g(0.35, 0.12) - 0.15 * g(0.62, 0.1)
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

fn scale(values: &[f32], floor: f32) -> f32 {
    values.iter().copied().fold(floor, f32::max) * 1.15
}

fn kbit(bits: u32) -> String {
    if bits >= 1_000_000 { num(format!("{:.1} Mbit/s", bits as f32 / 1e6)) } else { format!("{:.0} kbit/s", bits as f32 / 1e3) }
}

impl<'a> Data<'a> {
    pub fn new(f: &'a Frame, ctx: &'a Context, mon: &'a Monitor, now: f64, dim: bool) -> Self {
        Self { f, ctx, mon, now, dim }
    }

    pub fn shields(&self) -> Option<Shields> {
        let v = veh(self.f)?;
        let faces = v.shields.as_ref().map(|s| if s.faces.is_empty() { vec![s.level] } else { s.faces.clone() }).unwrap_or_default();
        let (off, charge) = self.nav(faces.iter().sum());
        Some(Shields {
            faces,
            level: v.shields.as_ref().map(|s| s.level),
            hull: v.health,
            off,
            charge,
        })
    }

    /// Whether the shields ran out on the way into NAV, and how far the quantum drive is. Asked more than once in a
    /// frame, it answers the same.
    fn nav(&self, level: f32) -> (bool, Charge) {
        let key = Id::unique("nav_shields");
        let last = self.ctx.data(|d| d.get_temp::<Nav>(key));
        let shown = last.map_or(Charge::default(), |m| m.shown);
        let keep = |m: Nav| self.ctx.data_mut(|d| d.insert_temp(key, m));
        let spool = veh(self.f).and_then(|v| v.quantum_travel.as_ref()).map_or(0.0, |q| q.spool_ratio);
        let full = spool >= 0.995;
        let fresh = Nav { seen: self.now, on: false, off: false, level, moved: self.now, full, done: f64::MIN, shown: Charge { on: false, ..shown } };
        if !pages::nav(self.f) {
            keep(fresh);
            return (false, fresh.shown);
        }
        // no frame of the time before: a page that was opened in NAV
        let first = !last.is_some_and(|m| m.on || self.now - m.seen < 1.0);
        let mut m = last.filter(|m| m.on).unwrap_or(Nav { on: true, ..fresh });
        if (level - m.level).abs() > 0.001 {
            (m.level, m.moved) = (level, self.now);
        }
        let travelling = pages::travelling(self.f);
        let still = self.now - m.moved;
        let off = m.off || travelling || level <= 0.01 && (first || spool > 0.005 || still > SPOOL_WAIT) || still > SHIELDS_STILL;
        // ready now, or already when the shields made room for it; not for a page opened later
        if full && (!m.full || off && !m.off && !first) {
            m.done = self.now;
        }
        (m.off, m.full, m.seen) = (off, full, self.now);
        // a drive that reports no progress shows none
        let on = off && !travelling && if full { self.now - m.done < READY_TIME } else { spool > 0.005 };
        if on {
            let flash = if full { (1.0 - (self.now - m.done) / 0.9).max(0.0) as f32 } else { 0.0 };
            m.shown = Charge { on, level: spool.clamp(0.0, 1.0), ready: full, flash };
        }
        m.shown.on = on;
        keep(m);
        (off, m.shown)
    }

    /// Name and maker of the vehicle.
    pub fn vehicle(&self) -> Option<(String, String)> {
        veh(self.f).map(|v| (pages::model_name(&v.name, &v.manufacturer).to_string(), v.manufacturer.clone()))
    }

    /// The vehicle in 3D, once there is a model of it (`parts::craft`).
    pub fn craft(&self) -> Option<crate::model::Now> {
        // the made-up one has no name, and is a ship
        let class = veh(self.f).map(|v| v.class_name.as_str()).filter(|c| !c.is_empty() || !self.ground())?;
        crate::model::now(class)
    }

    /// A ground vehicle, not a ship: draw `parts::vehicle`.
    pub fn ground(&self) -> bool {
        pages::ground(self.f)
    }

    /// A ship that mines or salvages: `parts::ship` and `icons::ship` draw it with containers and tool arms.
    pub fn industrial(&self) -> bool {
        pages::industrial(self.f)
    }

    /// It has no wheels: a hover bike.
    pub fn hovers(&self) -> bool {
        veh(self.f).is_some_and(|v| v.r#type() == VehicleType::Gravlev)
    }

    pub fn flight(&self) -> Option<Flight> {
        let i = instr(self.f)?;
        let v = veh(self.f)?;
        let ground = self.ground();
        Some(Flight {
            speed: i.speed,
            max: if ground { 60.0 } else { 1200.0 },
            ground,
            space: in_space(self.f),
            // in quantum travel the game's speed freezes: the derived one takes over
            quantum: v.quantum_travel.as_ref().filter(|_| pages::travelling(self.f)).and_then(|q| self.quantum_speed(q)),
            boost: i.boost.as_ref().map(|b| Boost { reserves: b.reserves, engaged: b.engaged, critical: b.critical }),
            // in space the game sends f32::MAX for RADAR (no terrain below, seen in 5.0.4) and no altitude;
            // an altitude of that kind would be none either
            altitude: i.altitude.filter(|a| a.abs() < 1e9),
            radar: (i.radar_altitude < 1e9).then_some(i.radar_altitude),
            climb: i.vertical_speed_indicator,
            air: (i.atmospheric_density > 0.0).then_some(i.atmospheric_density),
            heading: i.heading.rem_euclid(360.0),
            g: i.g_meter.as_ref().map(|g| (g.current, g.max)),
            mode: pages::master_mode(self.f),
            stall: stall(self.f),
            landed: !ground && v.flight.as_ref().and_then(|f| f.state.as_ref()).is_some_and(|s| s.is_landed),
        })
    }

    pub fn fuel(&self) -> Vec<Tank> {
        let Some(i) = instr(self.f) else { return Vec::new() };
        // how long each fuel lasts at the rate of the last minute (`stats`), `None` while it holds
        let (h2_left, qt_left, h2_held, qt_held) = stats::with(|st| (st.h2_left_s, st.qt_left_s, st.h2_held, st.qt_held));
        let boost = i.boost.as_ref();
        [
            ("H2", Some(i.hydrogen_fuel), h2_left, h2_held, false),
            ("QT", i.quantum_fuel, qt_left, qt_held, false),
            ("Boost", boost.map(|b| b.reserves), None, None, boost.is_some_and(|b| b.critical)),
        ]
        .into_iter()
        .filter_map(|(name, level, left, last, critical)| {
            // switched off the game sends 0 for H2 and nothing at all for QT (seen in 5.0.4)
            let level = level.or(last.map(|_| 0.0))?;
            // a tank that really runs dry passes through the smallest levels, so its last one is next to nothing
            let kept = last.filter(|l| level <= 0.0 && *l >= 0.005);
            let level = kept.unwrap_or(level);
            Some(Tank { name, level, tone: if critical { Tone::Alert } else { level_tone(level) }, left: left.filter(|_| kept.is_none()).map(span), held: kept.is_some() })
        })
        .collect()
    }

    /// The ten warning lamps, flashing ones already resolved for this moment.
    pub fn lamps(&self) -> Option<[(&'static str, Lamp); 10]> {
        use AnnunciatorState as A;
        let a = veh(self.f)?.annunciators.as_ref()?;
        let blink = (self.now * 2.0).fract() < 0.5;
        let lamp = |s: A| match s {
            A::MajorOn => Lamp::Major,
            A::MajorFlashing if blink => Lamp::Major,
            A::MinorOn => Lamp::Minor,
            A::MinorFlashing if blink => Lamp::Minor,
            A::Off | A::Unspecified => Lamp::Dark,
            _ => Lamp::Nominal,
        };
        Some([
            ("PWR", lamp(a.pwr())),
            ("WPN", lamp(a.wpn())),
            ("THR", lamp(a.thr())),
            ("SHLD", lamp(a.shld())),
            ("COOL", lamp(a.cool())),
            ("QDRV", lamp(a.qdrv())),
            ("RADR", lamp(a.radr())),
            ("PROX", lamp(a.prox())),
            ("HIT", lamp(a.hit())),
            ("MISL", lamp(a.misl())),
        ])
    }

    pub fn quantum(&self) -> Option<Quantum> {
        let q = veh(self.f)?.quantum_travel.as_ref()?;
        let (word, tone) = match q.state() {
            QuantumTravelState::Off => ("Off", Tone::Muted),
            // the game calls it idle already while it spools up
            QuantumTravelState::Idle if pages::nav(self.f) && (0.005..0.995).contains(&q.spool_ratio) => ("Spooling", Tone::Warn),
            QuantumTravelState::Idle => ("Ready", Tone::Normal),
            QuantumTravelState::Aligning => ("Aligning", Tone::Warn),
            QuantumTravelState::Traveling => ("Travelling", Tone::Accent),
            QuantumTravelState::Cooldown => ("Cooldown", Tone::Warn),
            _ => ("—", Tone::Text),
        };
        Some(Quantum {
            word,
            tone,
            destination: q.destination.as_ref().map(|d| d.display_name.clone()),
            eta_s: q.eta_seconds,
            distance_m: q.remaining_distance_m,
            // asked every frame, shown or not: the speed is derived from frame to frame
            speed: self.quantum_speed(q),
            spool: q.spool_ratio,
            calibration: q.calibration_ratio,
        })
    }

    /// Speed during quantum travel in m/s. The game's `speed` freezes while travelling (5.0.4),
    /// so this is the drop in remaining distance over the drop in ETA between two frames.
    fn quantum_speed(&self, q: &VehicleQuantumTravel) -> Option<f64> {
        let (Some(d), Some(eta)) = (q.remaining_distance_m, q.eta_seconds) else { return None };
        let key = Id::unique("quantum_speed");
        self.ctx.data_mut(|data| {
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

    pub fn weapons(&self) -> Option<Weapons> {
        let w = self.f.weapons.as_ref()?;
        Some(Weapons {
            group: w.preset_index + 1,
            preset: w.preset_name.clone(),
            guns: w
                .weapons
                .iter()
                .map(|x| Gun { name: weapon_name(&x.name), powered: x.is_powered, ready: x.ready_to_fire, selected: x.contained_in_preset })
                .collect(),
            counters: w
                .countermeasures
                .iter()
                .map(|c| {
                    let name = match c.r#type() {
                        CountermeasureType::Decoy => "Decoy",
                        CountermeasureType::Noise => "Noise",
                        _ => "?",
                    };
                    (name, c.amount)
                })
                .collect(),
        })
    }

    /// Decoys and noise left, all pods together.
    pub fn counters(&self) -> Vec<(&'static str, u32)> {
        let mut sums: Vec<(&'static str, u32)> = Vec::new();
        for (name, n) in self.weapons().map(|w| w.counters).unwrap_or_default() {
            match sums.iter_mut().find(|s| s.0 == name) {
                Some(s) => s.1 += n,
                None => sums.push((name, n)),
            }
        }
        sums
    }

    pub fn vitals(&self) -> Vec<Vital> {
        let Some(v) = actor(self.f).and_then(|a| a.vitals.as_ref()) else { return Vec::new() };
        [("Health", v.health.as_ref()), ("O2", v.oxygen.as_ref()), ("Hunger", v.hunger.as_ref()), ("Thirst", v.thirst.as_ref())]
            .into_iter()
            // an unset gauge (max 0) is no reading, as for the alerts: it stood there empty and red
            .filter_map(|(name, g)| g.filter(|g| g.max > 0.0).map(|g| Vital { name, level: ratio(g) }))
            .collect()
    }

    pub fn pulse(&self) -> Option<Pulse> {
        let bpm = actor(self.f)?.vitals.as_ref()?.heart_rate.max(1.0);
        let rate = wave_rate(bpm);
        let phase = self.ctx.data_mut(|d| {
            let key = Id::unique("pulse_phase");
            let (last, phase) = d.get_temp::<(f64, f64)>(key).unwrap_or((self.now, 0.0));
            // once per frame, even if several panels show the pulse
            let phase = phase + (self.now - last).clamp(0.0, 0.5) * rate;
            d.insert_temp(key, (self.now, phase));
            phase
        });
        Some(Pulse { bpm, high: bpm >= HIGH_BPM, phase, rate })
    }

    pub fn power(&self) -> Option<Power> {
        let v = veh(self.f)?;
        let pw = v.power.as_ref()?;
        // The game reports no "has a gravity generator", only on/off: show it once this ship had it on.
        // shortcut: a ship with gravity shows it only after its first power-up in this session.
        let id = Id::unique(("grav", &v.name));
        if pw.gravity_generators {
            self.ctx.data_mut(|d| d.insert_temp(id, true));
        }
        let mut lamps = vec![("Coolers", pw.coolers), ("Life", pw.life_support)];
        if self.ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
            lamps.push(("Grav", pw.gravity_generators));
        }
        lamps.push(("Radar", pw.sensors));
        Some(Power { groups: POWER_BUTTONS.map(|(_, _, read)| read(pw)), lamps })
    }

    pub fn contract(&self) -> Option<Contract> {
        let d = pages::contract(self.f)?;
        Some(Contract {
            title: d.title.clone(),
            objective: d.current_objective.as_ref().map(|o| o.text.clone()).unwrap_or_default(),
            giver: d.giver_name.clone(),
            // against the game's own clock, so a wrong PC clock does not matter
            left_s: d.ends_at_unix_ms.zip(game_time_ms(self.f)).map(|(end, now)| (end - now) / 1000),
            done: d.objectives_completed,
            total: d.objectives_total,
        })
    }

    pub fn place(&self) -> Option<Place> {
        // on the way through quantum the place left behind says nothing
        if let Some(to) = pages::destination(self.f) {
            return Some(Place { label: "Destination", names: vec![to.to_owned()], law: String::new() });
        }
        let loc = actor(self.f)?.state.as_ref()?.location.as_ref()?;
        let mut law = loc.jurisdiction.as_ref().map(|j| j.display_name.clone()).unwrap_or_default();
        if loc.armistice_zone {
            law = if law.is_empty() { tr("ARMISTICE").to_string() } else { format!("{law} · {}", tr("ARMISTICE")) };
        }
        Some(Place { label: "Location", names: loc.hierarchy.iter().rev().take(2).rev().map(|l| l.display_name.clone()).collect(), law })
    }

    /// The session's log, newest first, at most `max` lines.
    pub fn log(&self, max: usize) -> Vec<LogLine> {
        stats::with(|st| {
            st.log
                .iter()
                .rev()
                .take(max)
                .map(|e| LogLine { ago: span(st.in_game_s.saturating_sub(e.at_s) as f32), text: e.text(), notice: e.notice })
                .collect()
        })
    }

    // ---- debug page ----

    pub fn fps(&self) -> Option<Stat> {
        let d = debug_info(self.f)?;
        let k = self.mon.fps_factor();
        let mut details = vec![num(format!("{:.1} ms", d.frame_time_ms))];
        if self.mon.smooth {
            details.push(format!("{:.0} × 2 Smooth Motion", d.fps));
        }
        let history: Vec<f32> = self.mon.samples.iter().map(|x| x.fps * k).collect();
        Some(Stat {
            value: format!("{:.0}", d.fps * k),
            tone: if d.fps < 15.0 { Tone::Alert } else if d.fps < 30.0 { Tone::Warn } else { Tone::Normal },
            details,
            max: scale(&history, 60.0),
            history,
        })
    }

    /// The second detail line stays empty: it belongs to the hitches.
    pub fn server_fps(&self) -> Option<(Stat, Hitches)> {
        let sv = debug_info(self.f)?.server.as_ref()?;
        let history: Vec<f32> = self.mon.samples.iter().filter_map(|x| x.server_fps).collect();
        let k: usize = self.ctx.data(|d| d.get_temp(hitch_window_id())).unwrap_or(0);
        let window_s = HITCH_WINDOWS[k % HITCH_WINDOWS.len()];
        let sum = self.mon.hitches_in(window_s as f64);
        Some((
            Stat {
                value: num(format!("{:.1}", sv.fps)),
                tone: if sv.fps < 1.5 { Tone::Alert } else if sv.fps < 6.0 { Tone::Warn } else { Tone::Normal },
                details: vec![format!("{:.0}–{:.0} ms", sv.min_frame_time_ms, sv.max_frame_time_ms), String::new()],
                max: scale(&history, 30.0),
                history,
            },
            // the rate the health heuristic calls "many"
            Hitches { latest: sv.hitch_count, sum, window_s, many: sum * 30 >= crate::debug::HITCHES_PER_30S * window_s },
        ))
    }

    pub fn network(&self) -> Option<Stat> {
        let n = debug_info(self.f)?.network.as_ref()?;
        let history: Vec<f32> = self.mon.samples.iter().filter_map(|x| x.ping).collect();
        Some(Stat {
            value: format!("{:.0} ms", n.ping_ms),
            tone: if n.ping_ms >= 300.0 || n.packet_loss_percent >= 5.0 { Tone::Warn } else { Tone::Normal },
            details: vec![
                num(format!("{} {:.1} %", tr("Loss"), n.packet_loss_percent)),
                format!("↓ {}  ↑ {}", kbit(n.bits_per_second_in), kbit(n.bits_per_second_out)),
            ],
            max: scale(&history, 100.0),
            history,
        })
    }

    /// Frame times in ms, and the top of their scale. The slowest sets the frame time.
    pub fn frame_times(&self) -> Option<(Vec<(&'static str, f32)>, f32)> {
        let d = debug_info(self.f)?;
        let rows: Vec<_> = [("MAIN", Some(d.main_thread_ms)), ("RENDER", Some(d.render_thread_ms)), ("GPU", d.gpu_ms)]
            .into_iter()
            .filter_map(|(l, v)| v.map(|v| (l, v)))
            .collect();
        let max = rows.iter().map(|r| r.1).fold(d.frame_time_ms, f32::max).max(1.0) * 1.1;
        Some((rows, max))
    }

    /// State of the server and why, `None` while there is nothing to judge.
    pub fn server_health(&self) -> Option<(&'static str, Tone, Vec<&'static str>)> {
        let h = self.mon.health(self.now)?;
        let (word, tone) = match h.level {
            Level::Ok => ("OK", Tone::Normal),
            Level::Strained => ("Strained", Tone::Warn),
            Level::Critical => ("Crash suspected", Tone::Alert),
        };
        Some((word, tone, h.reasons))
    }
}

/// "24.8 Mm" → ("24.8", "Mm"): a distance as number and unit.
pub fn split_distance(m: f64) -> (String, String) {
    let text = distance(m);
    let (n, u) = text.split_once(' ').unwrap_or((&text, "m"));
    (n.to_owned(), u.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_names_are_readable() {
        assert_eq!(weapon_name("KLWE_LaserRepeater_S3_1003628084142"), "KLWE Laser Repeater S3");
        assert_eq!(weapon_name("APAR_BallisticGatling_S4"), "APAR Ballistic Gatling S4");
        assert_eq!(weapon_name("CF-227 Badger Laser Repeater"), "CF-227 Badger Laser Repeater");
    }

    /// What `shields` says at each time: whether they are off, and the drive's progress while it shows.
    fn on_the_way(frames: &[(f64, bool, f32, f32)]) -> Vec<(bool, Option<(u8, bool)>)> {
        let (ctx, mon) = (Context::default(), Monitor::default());
        let mut f = crate::demo::Sim::new();
        f.scenario = crate::demo::Scenario::Pilot;
        let mut f = f.frame();
        let mut ask = |(now, nav, level, spool): (f64, bool, f32, f32)| {
            let v = f.vehicle.as_mut().unwrap().state.as_mut().unwrap();
            v.master_mode.as_mut().unwrap().mode = if nav { crate::proto::v1::VehicleMasterMode::Navigation } else { crate::proto::v1::VehicleMasterMode::Scm } as i32;
            v.shields.as_mut().unwrap().faces = vec![level; 4];
            v.quantum_travel.as_mut().unwrap().spool_ratio = spool;
            let d = Data::new(&f, &ctx, &mon, now, false);
            d.shields();
            let s = d.shields().unwrap();
            (s.off, s.charge.on.then(|| ((s.charge.level * 100.0).round() as u8, s.charge.ready)))
        };
        frames.iter().map(|x| ask(*x)).collect()
    }

    #[test]
    fn shields_run_out_before_the_quantum_drive_shows() {
        let seen = on_the_way(&[(0.0, false, 0.9, 1.0), (0.1, true, 0.9, 0.0), (1.0, true, 0.4, 0.1), (2.0, true, 0.0, 0.2), (3.0, true, 0.0, 0.6), (4.0, true, 0.0, 1.0), (5.0, true, 0.0, 1.0), (6.0, true, 0.0, 1.0), (7.0, false, 0.2, 1.0)]);
        assert_eq!(seen, [(false, None), (false, None), (false, None), (true, Some((20, false))), (true, Some((60, false))), (true, Some((100, true))), (true, Some((100, true))), (true, None), (false, None)]);
        // a drive that begins late is waited for, one that tells nothing shows nothing
        assert_eq!(on_the_way(&[(0.0, false, 0.9, 0.0), (0.1, true, 0.0, 0.0), (0.6, true, 0.0, 0.0), (1.2, true, 0.0, 0.0)])[1..], [(false, None), (false, None), (true, None)]);
        // levels the game leaves standing go after a while
        let seen = on_the_way(&[(0.0, false, 0.9, 1.0), (0.1, true, 0.9, 1.0), (2.0, true, 0.9, 1.0), (3.2, true, 0.9, 1.0), (5.0, true, 0.9, 1.0)]);
        assert_eq!(seen, [(false, None), (false, None), (false, None), (true, Some((100, true))), (true, None)]);
        // in NAV from the start and ready: nothing to tell
        assert_eq!(on_the_way(&[(0.0, true, 0.0, 1.0)]), [(true, None)]);
    }

    #[test]
    fn a_ship_switched_off_shows_the_last_fuel_and_says_so() {
        let mut sim = crate::demo::Sim::new();
        sim.scenario = crate::demo::Scenario::Pilot;
        sim.apply("v_power_toggle");
        let (f, ctx, mon) = (sim.frame(), Context::default(), Monitor::default());
        let fuel = |h2_held, qt_held| {
            stats::set(stats::Stats { h2_held, qt_held, h2_left_s: Some(600.0), ..Default::default() });
            Data::new(&f, &ctx, &mon, 0.0, false).fuel()
        };
        let qt = fuel(Some(0.8), Some(0.7)).remove(1);
        assert_eq!((qt.name, qt.level, qt.held), ("QT", 0.7, true), "the game leaves the value out");
        assert!(fuel(None, None).iter().all(|t| t.name != "QT"), "no quantum drive, or never seen");
        let shown = |h2_held| {
            let tank = fuel(h2_held, None).remove(0);
            (tank.level, tank.held, tank.left.is_some())
        };
        assert_eq!(shown(Some(0.8)), (0.8, true, false));
        assert_eq!(shown(Some(0.0001)), (0.0, false, true), "run dry");
        assert_eq!(shown(None), (0.0, false, true));
    }

    #[test]
    fn wave_is_calm_at_rest_and_faster_only_when_high() {
        assert_eq!(wave_rate(60.0), wave_rate(100.0));
        assert!(wave_rate(150.0) > wave_rate(100.0));
        assert!(wave_rate(250.0) <= 2.0);
        assert!(heartbeat(0.35) > 0.8 && heartbeat(0.95).abs() < 0.01);
    }
}
