//! MFD pages as data: each tile reads a value from the frame and/or triggers a game action.

use crate::proto::v1::{
    vehicle_annunciator::AnnunciatorState, vehicle_door_state::{DoorLockState, DoorOpenState}, ActorFrame, ActorOperatorMode, Availability, Gauge, QuantumTravelState,
    VehicleComponentDeploymentState, VehicleFlight, VehicleFlightInstruments,
    VehicleMasterMode, VehiclePowerState, VehicleState, VehicleType, WeaponsFrame,
};

use crate::context::{self, Context, Frame};
use crate::stats::{self, Helmet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageId {
    Status,
    SelfPage,
    Social,
    Pilot,
    Drive,
    Ship,
    Weapons,
    Ifcs,
    Mining,
    Salvage,
    Scanning,
    Log,
    Blueprints,
    Mission,
    Debug,
}

impl PageId {
    pub fn label(self) -> &'static str {
        match self {
            PageId::Status => "Status",
            PageId::SelfPage => "Self",
            PageId::Social => "Social",
            PageId::Pilot => "Pilot",
            PageId::Drive => "Drive",
            PageId::Ship => "Ship",
            PageId::Weapons => "Weapons",
            PageId::Ifcs => "IFCS",
            PageId::Mining => "Mining",
            PageId::Salvage => "Salvage",
            PageId::Scanning => "Scan",
            PageId::Log => "Log",
            PageId::Blueprints => "Blueprints",
            PageId::Mission => "Contract",
            PageId::Debug => "Server info",
        }
    }

    /// The name on the tab: a rover is no ship.
    pub fn title(self, f: Option<&Frame>) -> &'static str {
        if self == PageId::Ship && f.is_some_and(ground) { "Vehicle" } else { self.label() }
    }
}

/// What a tile shows. Every reader returns `None` when the game sends no such value.
#[derive(Clone, Copy)]
pub enum Kind {
    Text(fn(&Frame) -> Option<String>),
    /// On/off state; with an action it is a toggle.
    Flag(fn(&Frame) -> Option<bool>),
    /// On/off with an in-between state (landing gear moving, …).
    Switch(fn(&Frame) -> Option<Switch>),
    /// A mode name, and whether the game is still switching to it.
    Mode(fn(&Frame) -> Option<(String, bool)>),
    /// Start button: flight ready while the reactor is off, power off once it runs.
    Ignition(fn(&Frame) -> Option<bool>),
    /// Only a button.
    Button,
    /// A drawn instrument (`readings.rs` has its values, the skin draws it).
    Widget(Widget),
}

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

impl Widget {
    fn has_data(self, f: &Frame) -> bool {
        match self {
            Widget::Shields => veh(f).is_some_and(|v| v.shields.is_some() || v.health.is_some()),
            Widget::Flight | Widget::Heading | Widget::Fuel => instr(f).is_some(),
            Widget::Warnings => veh(f).is_some_and(|v| v.annunciators.is_some()),
            Widget::Quantum => veh(f).is_some_and(|v| v.quantum_travel.is_some()),
            Widget::Weapons => f.weapons.is_some(),
            Widget::Vitals | Widget::Pulse => actor(f).is_some_and(|a| a.vitals.is_some()),
            Widget::Power => power(f).is_some(),
            Widget::Mission => contract(f).is_some(),
            Widget::Log => true,
            Widget::Fps | Widget::FrameTimes | Widget::ServerHealth => debug_info(f).is_some(),
            Widget::ServerFps => debug_info(f).is_some_and(|d| d.server.is_some()),
            Widget::Network => debug_info(f).is_some_and(|d| d.network.is_some()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Off,
    On,
    Moving { to_on: bool },
}

impl From<bool> for Switch {
    fn from(on: bool) -> Self {
        if on { Switch::On } else { Switch::Off }
    }
}

/// Action of the ignition tile while the ship is powered.
pub const POWER_OFF: &str = "v_power_set_off";

/// The ship's switchable power groups: name, action, and how to read their state. The reactor first.
pub type PowerButton = (&'static str, &'static str, fn(&VehiclePowerState) -> bool);
pub const POWER_BUTTONS: [PowerButton; 4] = [
    ("Power plant", "v_power_toggle", |p| p.powerplants),
    ("Engines", "v_power_toggle_thrusters", |p| p.engines),
    ("Weapons", "v_power_toggle_weapons", |p| p.weapons),
    // generators and emitters are switched together in the game
    ("Shields", "v_power_toggle_shields", |p| p.shield_generators && p.shield_emitters),
];

/// The power groups as tiles of their own, for a layout without the power panel.
pub fn power_switches() -> [Tile; 4] {
    [
        toggle("Power plant", |f| power(f).map(POWER_BUTTONS[0].2), POWER_BUTTONS[0].1),
        toggle("Engines", |f| power(f).map(POWER_BUTTONS[1].2), POWER_BUTTONS[1].1),
        toggle("Weapons", |f| power(f).map(POWER_BUTTONS[2].2), POWER_BUTTONS[2].1),
        toggle("Shields", |f| power(f).map(POWER_BUTTONS[3].2), POWER_BUTTONS[3].1),
    ]
}

/// Actions a stray touch must not send, because it costs the cargo or, in a fight, the ship: a tap does nothing,
/// they need a deliberate hold (`CONFIRM_MS` in `tiles.rs`).
pub const HOLD_TO_SEND: &[&str] = &["v_jettison_volatile_cargo", POWER_OFF];

/// Takes the helmet off, into the hand, or puts it on.
pub const HELMET: &str = "toggleEquipHelmet";
pub const VISOR: &str = "visor_wipe";

#[derive(Clone, Copy)]
pub struct Tile {
    pub label: &'static str,
    pub kind: Kind,
    pub action: Option<&'static str>,
    /// Cells taken in width and height.
    pub w: u8,
    pub h: u8,
    /// Shown only while the game reports a value, not merely because the action is listed
    /// (the action list is the same for every ship).
    pub needs_value: bool,
    /// Value words for off and on, where On/Off reads oddly (landing gear Up/Down).
    pub words: [&'static str; 2],
}

impl Tile {
    /// The same tile with its own words for off and on.
    const fn says(mut self, off: &'static str, on: &'static str) -> Tile {
        self.words = [off, on];
        self
    }

    /// Label and action for the current frame (only the ignition tile changes them).
    pub fn current(&self, f: &Frame) -> (&'static str, Option<&'static str>) {
        match self.kind {
            Kind::Ignition(read) if read(f) == Some(true) => ("Power off", Some(POWER_OFF)),
            // the heading tape shows the location in space, where heading means nothing, and in quantum travel where it goes
            Kind::Widget(Widget::Heading) if destination(f).is_some() => ("Destination", self.action),
            Kind::Widget(Widget::Heading) if in_space(f) => ("Location", self.action),
            _ => (self.label, self.action),
        }
    }

    pub fn has_value(&self, f: &Frame) -> bool {
        match self.kind {
            Kind::Text(r) => r(f).is_some(),
            Kind::Flag(r) => r(f).is_some(),
            Kind::Switch(r) => r(f).is_some(),
            Kind::Mode(r) => r(f).is_some(),
            Kind::Ignition(r) => r(f).is_some(),
            Kind::Widget(w) => w.has_data(f),
            Kind::Button => false,
        }
    }

    /// Second eyebrow right above the value: the vehicle tile names its maker.
    pub fn eyebrow(&self, f: &Frame) -> Option<String> {
        Some(veh(f).filter(|_| self.label == "Vehicle")?.manufacturer.clone()).filter(|m| !m.is_empty())
    }
}

/// Makers whose ship names start with a short form other than the maker's first word.
/// shortcut: names as shown in the game's UI, unverified against telemetry; add one when a ship shows its maker twice.
const SHORT_NAMES: &[&str] = &["RSI", "MISC", "C.O.", "CNOU", "Xi'an"];

/// Ship name without the maker's short name in front ("Drake Marauder" → "Marauder"); it already stands in the eyebrow.
pub fn model_name<'a>(name: &'a str, maker: &str) -> &'a str {
    maker
        .split_whitespace()
        .next()
        .into_iter()
        .chain(SHORT_NAMES.iter().copied())
        .find_map(|short| name.strip_prefix(short)?.strip_prefix(' ').filter(|rest| !rest.is_empty()))
        .unwrap_or(name)
}

const ON_OFF: [&str; 2] = ["Off", "On"];

const fn t(label: &'static str, kind: Kind, action: Option<&'static str>) -> Tile {
    Tile { label, kind, action, w: 1, h: 1, needs_value: false, words: ON_OFF }
}
const fn widget(label: &'static str, w: Widget, cols: u8, rows: u8) -> Tile {
    Tile { label, kind: Kind::Widget(w), action: None, w: cols, h: rows, needs_value: false, words: ON_OFF }
}
const fn text(label: &'static str, f: fn(&Frame) -> Option<String>) -> Tile {
    t(label, Kind::Text(f), None)
}
const fn wide(label: &'static str, f: fn(&Frame) -> Option<String>) -> Tile {
    Tile { label, kind: Kind::Text(f), action: None, w: 2, h: 1, needs_value: false, words: ON_OFF }
}
const fn flag(label: &'static str, f: fn(&Frame) -> Option<bool>) -> Tile {
    t(label, Kind::Flag(f), None)
}
const fn toggle(label: &'static str, f: fn(&Frame) -> Option<bool>, action: &'static str) -> Tile {
    t(label, Kind::Flag(f), Some(action))
}
const fn button(label: &'static str, action: &'static str) -> Tile {
    t(label, Kind::Button, Some(action))
}

// ---- frame accessors ----

pub fn actor(f: &Frame) -> Option<&ActorFrame> {
    f.actor.as_ref()
}
pub fn veh(f: &Frame) -> Option<&VehicleState> {
    f.vehicle.as_ref()?.state.as_ref()
}
/// In something that drives, hovers or floats, not in a ship.
pub fn ground(f: &Frame) -> bool {
    veh(f).is_some_and(|v| matches!(v.r#type(), VehicleType::Ground | VehicleType::Gravlev | VehicleType::Boat))
}
fn flight(f: &Frame) -> Option<&VehicleFlight> {
    veh(f)?.flight.as_ref()
}
pub fn instr(f: &Frame) -> Option<&VehicleFlightInstruments> {
    flight(f)?.instruments.as_ref()
}

/// Far from any planet: no altitude, RADAR at f32::MAX, V/S 0 and a frozen heading (seen in 5.0.4).
/// In quantum travel the instruments can keep a stale RADAR (seen in 5.0.4), so that counts as space too.
pub fn in_space(f: &Frame) -> bool {
    travelling(f) || instr(f).is_some_and(|i| i.altitude.is_none() && i.radar_altitude >= 1e9)
}
/// On the way through quantum.
pub fn travelling(f: &Frame) -> bool {
    veh(f).and_then(|v| v.quantum_travel.as_ref()).is_some_and(|q| q.state() == QuantumTravelState::Traveling)
}
/// Where quantum travel leads, while it runs.
pub fn destination(f: &Frame) -> Option<&str> {
    let to = veh(f).filter(|_| travelling(f))?.quantum_travel.as_ref()?.destination.as_ref()?;
    Some(to.display_name.as_str())
}
fn weapons(f: &Frame) -> Option<&WeaponsFrame> {
    f.weapons.as_ref()
}
/// The stick shaker runs: the ship is about to stall.
// shortcut: threshold is a guess, untested in the game; raise it if STALL shows in normal flight.
pub fn stall(f: &Frame) -> bool {
    f.force_feedback.as_ref().is_some_and(|x| x.stick_shaker > 0.1)
}

// shortcut: any light counts, minor or major: when the game uses which is not known. If MISSILE shows
// for a mere lock-on, take only the major ones.
fn lit(s: AnnunciatorState) -> bool {
    !matches!(s, AnnunciatorState::Unspecified | AnnunciatorState::Nominal | AnnunciatorState::Off)
}
/// The missile warning lamp is on. The game tells neither distance nor direction.
pub fn missile(f: &Frame) -> bool {
    veh(f).and_then(|v| v.annunciators.as_ref()).is_some_and(|a| lit(a.misl()))
}
/// The lamp for hits is on.
pub fn hit(f: &Frame) -> bool {
    veh(f).and_then(|v| v.annunciators.as_ref()).is_some_and(|a| lit(a.hit()))
}

/// Blood oxygen below this ratio is a warning.
// shortcut: a guess, untested in the game.
const LOW_O2: f32 = 0.75;

/// Where the helmet is, `None` as long as the game's log has not told (`gamelog.rs`).
pub fn helmet() -> Option<Helmet> {
    stats::with(|s| s.helmet).and_then(|h| Helmet::try_from(h).ok())
}
/// Nothing to breathe around the player, and the helmet is not on the head.
pub fn exposed(f: &Frame) -> bool {
    !matches!(context::context(Some(f)), Context::Offline | Context::Menu)
        && helmet().is_some_and(|h| h != Helmet::On)
        && actor(f).and_then(|a| a.environment.as_ref()).is_some_and(|e| !e.breathable_atmosphere)
}

/// Dangers worth a word on every page, most urgent first (status bar).
pub fn alerts(f: &Frame) -> Vec<&'static str> {
    let mut v = Vec::new();
    if missile(f) {
        v.push("MISSILE");
    }
    if exposed(f) {
        v.push("NO HELMET");
    }
    if stall(f) {
        v.push("STALL");
    }
    if instr(f).and_then(|i| i.boost.as_ref()).is_some_and(|b| b.critical) {
        v.push("BOOST EMPTY");
    }
    if let Some(vitals) = actor(f).and_then(|a| a.vitals.as_ref()) {
        // an unset gauge (max 0) is no reading
        if vitals.oxygen.as_ref().is_some_and(|o| o.max > 0.0 && ratio(o) < LOW_O2) {
            v.push("O2 LOW");
        }
        if vitals.intoxication_level >= 3 {
            v.push("OVERDOSE");
        }
    }
    v
}

/// The tracked contract's details. The game sends them once per change; the UI puts the kept ones
/// back into every frame (`Stats::fill`).
pub fn contract(f: &Frame) -> Option<&crate::proto::v1::ContractDetails> {
    actor(f)?.state.as_ref()?.tracked_contract.as_ref()?.details.as_ref()
}

/// The game's clock in UTC milliseconds, `None` when the frame carries none.
pub fn game_time_ms(f: &Frame) -> Option<i64> {
    f.header.as_ref().map(|h| h.game_time_unix_ms).filter(|t| *t > 0)
}

pub fn ratio(g: &Gauge) -> f32 {
    if g.max > 0.0 { (g.current / g.max).clamp(0.0, 1.0) } else { 0.0 }
}
/// On/off of a flight system. The SDK documents `enabled: false` as "not installed", but the game
/// also sends it for a system the player switched off (seen with Proximity Assist), so it reads OFF, not "—".
fn avail(a: Option<&Availability>) -> Option<bool> {
    a.map(|a| a.enabled && a.active)
}
fn ifcs(f: &Frame) -> Option<&crate::proto::v1::VehicleFlightSettings> {
    flight(f)?.settings.as_ref()
}
fn deployment(s: Option<i32>) -> Option<Switch> {
    use VehicleComponentDeploymentState as D;
    Some(match D::try_from(s?).ok()? {
        D::Deployed => Switch::On,
        D::Retracted => Switch::Off,
        D::Deploying => Switch::Moving { to_on: true },
        D::Retracting => Switch::Moving { to_on: false },
        D::Unspecified => return None,
    })
}
/// Whether it is out or on its way out.
fn out(s: Option<i32>) -> Option<bool> {
    deployment(s).map(|s| matches!(s, Switch::On | Switch::Moving { to_on: true }))
}
/// Whether the landing gear is down or on its way down.
pub fn gear(f: &Frame) -> Option<bool> {
    out(flight(f)?.state.as_ref()?.gear)
}
/// Whether the thrusters are turned for VTOL or on their way there; unset where the game does not say.
pub fn vtol(f: &Frame) -> Option<bool> {
    out(flight(f)?.state.as_ref()?.vtol)
}
fn power(f: &Frame) -> Option<&VehiclePowerState> {
    veh(f)?.power.as_ref()
}
/// Whether the ship runs. A cold ship already reports reactor, coolers and life support on (game 5.0.4);
/// only flight ready powers the rest. Engines alone are not enough: with them switched off the ship still
/// runs and Flight Ready does nothing, so Power off must stay.
// shortcut: assumes a cold ship has sensors, shields and weapons off; untested for ships without them.
fn running(f: &Frame) -> Option<bool> {
    let p = power(f)?;
    Some(p.powerplants && (p.engines || p.sensors || p.shield_generators || p.weapons))
}
/// "950 m", "12.5 km", "24.6 Mm", "1.2 Gm".
pub fn distance(m: f64) -> String {
    crate::i18n::num(if m >= 1.0e9 {
        format!("{:.1} Gm", m / 1.0e9)
    } else if m >= 1.0e6 {
        format!("{:.1} Mm", m / 1.0e6)
    } else if m >= 1.0e4 {
        format!("{:.1} km", m / 1.0e3)
    } else {
        format!("{m:.0} m")
    })
}

/// A time span in its natural unit: "45 s", "18 min", "3.2 h".
pub fn span(secs: f32) -> String {
    if secs < 59.5 {
        format!("{secs:.0} s")
    } else if secs < 5970.0 {
        format!("{:.0} min", secs / 60.0)
    } else {
        crate::i18n::num(format!("{:.1} h", secs / 3600.0))
    }
}

/// The heading as three digits: "047°". Just below north it is "000°", never "360°".
pub fn bearing(deg: f32) -> String {
    format!("{:03.0}°", deg.round().rem_euclid(360.0))
}

/// Vertical speed: "+13 m/s".
pub fn climb(v: f32) -> String {
    format!("{v:+.0} m/s")
}

/// The density of the air: "1.10 kg/m³".
pub fn air(a: f32) -> String {
    crate::i18n::num(format!("{a:.2} kg/m³"))
}

/// A G load, the number alone: "1.1".
pub fn g_load(g: f32) -> String {
    crate::i18n::num(format!("{g:.1}"))
}

/// Seconds as a running clock: "12:40", "1:02:03". Past zero it stays at "0:00".
pub fn clock(secs: i64) -> String {
    let s = secs.max(0);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// `compact` with a plus sign for gains.
fn gain(n: i64) -> String {
    format!("{}{}", if n > 0 { "+" } else { "" }, compact(n, crate::i18n::is_german()))
}

/// Rounds to three significant digits with a unit: 1_284_310 → "1.28 M" ("1,28 Mio" in German).
pub fn compact(n: i64, german: bool) -> String {
    let units = if german { ["", "k", "Mio", "Mrd", "Bio"] } else { ["", "k", "M", "B", "T"] };
    let (mut v, mut i) = (n.unsigned_abs() as f64, 0);
    while v >= 999.5 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    let digits = if i == 0 || v >= 99.95 { 0 } else if v >= 9.995 { 1 } else { 2 };
    let mut s = format!("{v:.digits$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if german {
        s = s.replace('.', ",");
    }
    let sign = if n < 0 { "-" } else { "" };
    if i == 0 { format!("{sign}{s}") } else { format!("{sign}{s} {}", units[i]) }
}

/// Name of the ship's master mode, and whether it is still switching to it.
pub fn master_mode(f: &Frame) -> Option<(String, bool)> {
    let m = veh(f)?.master_mode.as_ref()?;
    let name = match m.mode() {
        VehicleMasterMode::Navigation => "NAV",
        VehicleMasterMode::Scm => "SCM",
        VehicleMasterMode::Stealth => "Stealth",
        _ => "—",
    };
    Some((name.to_string(), !m.spooled))
}

/// The ship is in NAV, or on its way there: its shields are down then, as the game has it.
pub fn nav(f: &Frame) -> bool {
    veh(f).and_then(|v| v.master_mode.as_ref()).is_some_and(|m| m.mode() == VehicleMasterMode::Navigation)
}

pub fn operator_mode_label(f: &Frame) -> Option<String> {
    let s = actor(f)?.state.as_ref()?;
    s.operator_mode?;
    Some(
        match s.operator_mode() {
            ActorOperatorMode::Flight => "Flight",
            ActorOperatorMode::Combat => "Combat",
            ActorOperatorMode::Turret => "Turret",
            ActorOperatorMode::Missile => "Missiles",
            ActorOperatorMode::Scanning => "Scan",
            ActorOperatorMode::Mining => "Mining",
            ActorOperatorMode::QuantumNavigation => "Quantum",
            ActorOperatorMode::Refuel => "Refuel",
            ActorOperatorMode::Salvage => "Salvage",
            _ => "—",
        }
        .into(),
    )
}

/// Ships with a mining or a salvage mode, by one word of their name or class name. Taken once
/// from the Star Citizen Wiki API (api.star-citizen.wiki, 2026-12-20): every vehicle whose role is
/// mining or salvage or that carries its own mining or salvage arm.
/// shortcut: the game reports no such capability, so a new ship needs an entry here; until then
/// its mode is still reachable through the mode cycle tile.
const MINERS: &[&str] = &["prospector", "mole", "golem", "roc", "geo", "hyun"];
const SALVAGERS: &[&str] = &["vulture", "reclaimer", "fortune", "salvation", "moth", "hyun"];
/// Variants of a listed ship that lost the tool: Golem OX (cargo), ATLS GEO IKTI (combat).
const NEITHER: &[&str] = &["ox", "ikti"];

/// Whether a tile belongs on this vehicle: the mining and salvage mode buttons only where the ship can.
pub fn fits(t: &Tile, f: &Frame) -> bool {
    let ships = match t.action {
        Some("v_set_mining_mode") => MINERS,
        Some("v_set_salvage_mode") => SALVAGERS,
        _ => return true,
    };
    listed(f, ships)
}

/// A ship that mines or salvages: it gets a silhouette of its own.
pub fn industrial(f: &Frame) -> bool {
    !ground(f) && (listed(f, MINERS) || listed(f, SALVAGERS))
}

fn listed(f: &Frame, ships: &[&str]) -> bool {
    let Some(v) = veh(f) else { return false };
    let names = format!("{} {}", v.name, v.class_name).to_lowercase();
    let words: Vec<&str> = names.split(|c: char| !c.is_alphanumeric()).collect();
    words.iter().any(|w| ships.contains(w)) && !words.iter().any(|w| NEITHER.contains(w))
}

// ---- tiles shared by several pages ----

const OPERATOR: Tile = t("Mode", Kind::Mode(|f| operator_mode_label(f).map(|m| (m, false))), Some("v_operator_mode_cycle_forward"));
const LIGHTS: Tile = toggle("Lights", |f| veh(f).map(|v| v.lights_enabled), "v_lights");
const POWER: Tile = toggle("Power", |f| power(f).map(|p| p.powerplants), "v_power_toggle");
const STARMAP: Tile = button("Starmap", "v_starmap");
const MOBIGLAS: Tile = button("mobiGlas", "mobiglas");
const DOORS: Tile =
    toggle("Doors", |f| Some(veh(f)?.doors.as_ref()?.open_state() == DoorOpenState::Opened), "v_toggle_all_doors")
        .says("Closed", "Open");

fn pilot() -> Vec<Tile> {
    vec![
        // higher than the others: the ship stands in it
        widget("Shields", Widget::Shields, 2, 3),
        widget("Flight", Widget::Flight, 2, 2),
        // before the heading: on a small window the last ones are out of sight
        widget("Warnings", Widget::Warnings, 2, 1),
        widget("Fuel", Widget::Fuel, 2, 1),
        widget("Heading", Widget::Heading, 2, 1),
        Tile { action: Some("v_toggle_qdrive_engagement"), ..widget("Quantum", Widget::Quantum, 2, 1) },
        t("Landing gear", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.gear)), Some("v_toggle_landing_system"))
            .says("Up", "Down"),
        t("Master", Kind::Mode(master_mode), Some("v_master_mode_cycle")),
        button("Ping", "v_invoke_ping"),
        STARMAP,
        MOBIGLAS,
        LIGHTS,
        t("VTOL", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.vtol)), Some("v_vtol_toggle")),
        // only ships that can transform report a transformation state
        Tile {
            needs_value: true,
            ..t("Transformation", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.transformation)), Some("v_transform_cycle"))
                .says("Retracted", "Deployed")
        },
        button("ATC", "v_atc_request"),
        button("Docking", "v_toggle_docking_request"),
        button("Hail", "v_target_hail"),
        t("G", Kind::Text(|f| instr(f)?.g_meter.as_ref().map(|g| format!("{} G\nmax {}", g_load(g.current), g_load(g.max)))), None),
        t("Flight Ready", Kind::Ignition(running), Some("v_flightready")),
    ]
}

fn drive() -> Vec<Tile> {
    vec![
        widget("Drive", Widget::Flight, 2, 2),
        widget("Hull", Widget::Shields, 2, 2),
        widget("Heading", Widget::Heading, 2, 1),
        widget("Fuel", Widget::Fuel, 2, 1),
        LIGHTS,
        POWER,
        DOORS,
    ]
}

fn ship() -> Vec<Tile> {
    vec![
        wide("Vehicle", |f| {
            let v = veh(f)?;
            Some(model_name(&v.name, &v.manufacturer).to_string())
        }),
        // The game reports only on/off per system group, no power distribution.
        // Overhead panel: reactor, engines, weapons and shields are switched in it (`POWER_BUTTONS`).
        widget("Power", Widget::Power, 3, 1),
        LIGHTS,
        DOORS,
        toggle("Door lock", |f| Some(veh(f)?.doors.as_ref()?.lock_state() == DoorLockState::Locked), "v_toggle_all_doorlocks")
            .says("Unlocked", "Locked"),
        button("Toggle ports", "v_toggle_all_portlocks"),
        toggle(
            "Night vision",
            |f| f.turret.as_ref().map(|t| t.light_amplification).or_else(|| ifcs(f).map(|s| s.flight_light_amplification)),
            "v_light_amplification_toggle",
        ),
        // Straight into a mode, here rather than on the mode's own page: that page only comes to the
        // front once the mode is on. Mining and salvage only on ships that can (`fits`).
        button("Scan mode", "v_set_scan_mode"),
        button("Mining mode", "v_set_mining_mode"),
        button("Salvage mode", "v_set_salvage_mode"),
    ]
}

fn weapons_page() -> Vec<Tile> {
    vec![
        widget("Weapons", Widget::Weapons, 2, 2),
        toggle("Gimbals", |f| weapons(f)?.settings.as_ref().map(|s| s.gimbals_locked), "v_weapon_gimbals_state_toggle")
            .says("Free", "Locked"),
        toggle("Staggered", |f| weapons(f)?.settings.as_ref().map(|s| s.staggered_fire), "v_weapon_staggered_fire_toggle"),
        toggle("Precision lines", |f| weapons(f)?.settings.as_ref().map(|s| s.precision_lines), "v_weapon_pip_prec_line_toggle"),
        toggle("PIP", |f| weapons(f)?.settings.as_ref().map(|s| s.use_lag_pips), "v_weapon_pip_toggle_lead_lag").says("Lead", "Lag"),
        toggle("Fade PIP", |f| weapons(f)?.settings.as_ref().map(|s| s.use_fading_pips), "v_weapon_pip_fade_toggle"),
        toggle("Large UI", |f| weapons(f)?.settings.as_ref().map(|s| s.magnified_ui), "v_weapon_ui_scale_toggle"),
        button("Guns mode", "v_set_guns_mode"),
        OPERATOR,
    ]
}

fn ifcs_page() -> Vec<Tile> {
    vec![
        toggle("Coupling", |f| avail(ifcs(f)?.ifcs_coupled.as_ref()), "v_ifcs_vector_decoupling_toggle")
            .says("Decoupled", "Coupled"),
        toggle("ESP", |f| avail(ifcs(f)?.ifcs_esp.as_ref()), "v_ifcs_toggle_esp"),
        toggle("G-Safe", |f| avail(ifcs(f)?.ifcs_g_safe.as_ref()), "v_ifcs_toggle_gforce_safety"),
        toggle("Limiter", |f| avail(ifcs(f)?.ifcs_speed_limiter.as_ref()), "v_ifcs_speed_limiter_toggle"),
        // Prox-Assist hidden: in the game (5.0.4) its telemetry never changes, not even when toggled
        // on the in-game MFD. Bring back: toggle("Prox-Assist", |f| avail(ifcs(f)?.ifcs_proximity_assist.as_ref()), "v_ifcs_proximity_assist_toggle"),
        toggle("Stability", |f| avail(ifcs(f)?.ifcs_stability.as_ref()), "v_ifcs_stability_toggle"),
        toggle("Core", |f| avail(ifcs(f)?.ifcs_core.as_ref()), "v_ifcs_core_toggle"),
        toggle("Grav. comp.", |f| avail(ifcs(f)?.ifcs_gravity_compensation.as_ref()), "v_ifcs_gravity_compensation_toggle"),
        toggle("Wind comp.", |f| avail(ifcs(f)?.ifcs_wind_compensation.as_ref()), "v_ifcs_wind_compensation_toggle"),
        toggle("Command", |f| avail(ifcs(f)?.ifcs_command_behaviour.as_ref()), "v_ifcs_command_toggle"),
        flag("Cruise", |f| avail(ifcs(f)?.ifcs_cruise_mode.as_ref())),
        toggle("Adv. HUD", |f| ifcs(f).map(|s| s.advanced_hud_enabled_scm), "v_flight_advanced_hud_toggle"),
        button("G max reset", "v_ifcs_reset_gmeter_max"),
        // 13th and 14th: there the HUD's grid keeps the pair in one row at every width
        button("Limit -", "v_ifcs_speed_limiter_down"),
        button("Limit +", "v_ifcs_speed_limiter_up"),
    ]
}

fn self_page() -> Vec<Tile> {
    vec![
        widget("Vitals", Widget::Vitals, 2, 2),
        widget("Pulse", Widget::Pulse, 2, 1),
        text("Body", |f| {
            actor(f)?.vitals.as_ref()?.body_temperature.as_ref().map(|g| crate::i18n::num(format!("{:.1} °C", g.current)))
        }),
        text("Outside", |f| actor(f)?.environment.as_ref().map(|e| format!("{:.0} °C", e.external_temperature))),
        text("Radiation", |f| actor(f)?.environment.as_ref().map(|e| crate::i18n::num(format!("{:.2}", e.ambient_radiation_rate)))),
        flag("Breathable", |f| actor(f)?.environment.as_ref().map(|e| e.breathable_atmosphere)).says("No", "Yes"),
        text("Gravity", |f| actor(f)?.vitals.as_ref().map(|v| crate::i18n::num(format!("{:.2} G", v.gravity)))),
        text("Pressure", |f| actor(f)?.vitals.as_ref().map(|v| crate::i18n::num(format!("{:.2} atm", v.pressure)))),
        // only while intoxicated
        text("Intoxication", |f| {
            // the only text tile with words of ours: the tile itself translates nothing
            Some(crate::i18n::tr(match actor(f)?.vitals.as_ref()?.intoxication_level {
                1 => "MILD",
                2 => "INTOXICATED",
                3.. => "OVERDOSE",
                _ => return None,
            })
            .into())
        }),
        wide("Location", |f| {
            let loc = actor(f)?.state.as_ref()?.location.as_ref()?;
            let names: Vec<&str> = loc.hierarchy.iter().map(|l| l.display_name.as_str()).collect();
            let mut s = names.iter().rev().take(2).rev().copied().collect::<Vec<_>>().join(" › ");
            if loc.armistice_zone {
                s += "\nARMISTICE";
            }
            Some(s)
        }),
        // the balance, and under it what this session brought in
        text("aUEC", |f| {
            let balance = compact(actor(f)?.state.as_ref()?.uec_balance, crate::i18n::is_german());
            Some(match stats::with(|s| s.earned) {
                0 => balance,
                earned => format!("{balance}\n{}", gain(earned)),
            })
        }),
        text("CrimeStat", |f| actor(f)?.state.as_ref().map(|s| s.crime_stat.to_string())),
        widget("Contract", Widget::Mission, 2, 1),
        MOBIGLAS,
        STARMAP,
        button("Flashlight", "toggle_flashlight"),
        t(
            "Helmet",
            Kind::Mode(|_| {
                let place = match helmet()? {
                    Helmet::On => "Worn",
                    Helmet::Hand => "In hand",
                    Helmet::Hip => "On hip",
                    Helmet::Off => "None",
                };
                Some((place.into(), false))
            }),
            Some(HELMET),
        ),
        button("Wipe visor", VISOR),
    ]
}

fn social() -> Vec<Tile> {
    [
        ("Wave", "emote_wave"),
        ("Greet", "emote_greet"),
        ("Salute", "emote_salute"),
        ("Agree", "emote_agree"),
        ("Disagree", "emote_disagree"),
        ("Clap", "emote_clap"),
        ("Cheer", "emote_cheer"),
        ("Laugh", "emote_laugh"),
        ("Point", "emote_point"),
        ("Come", "emote_come"),
        ("Wait", "emote_wait"),
        ("Sit", "emote_sit"),
        ("At ease", "emote_atease"),
        ("Attention", "emote_attention"),
        ("Whistle", "emote_whistle"),
        ("Flex", "emote_flex"),
        // CIG's action list also has bow, dance, sleep and taunt: they do nothing in the game (5.0.4).
        ("Angry", "emote_angry"),
        ("Blah", "emote_blah"),
        ("Bored", "emote_bored"),
        ("Burp", "emote_burp"),
        ("Chicken", "emote_chicken"),
        ("Cry", "emote_cry"),
        ("Failure", "emote_failure"),
        ("Flirt", "emote_flirt"),
        ("Gasp", "emote_gasp"),
        ("Gloat", "emote_gloat"),
        ("Launch", "emote_launch"),
        ("Rude", "emote_rude"),
        ("Smell", "emote_smell"),
        ("Threaten", "emote_threaten"),
    ]
    .into_iter()
    .map(|(l, a)| button(l, a))
    .collect()
}

fn mining() -> Vec<Tile> {
    vec![
        button("Laser type", "v_toggle_mining_laser_type"),
        button("Module 1", "v_mining_use_consumable1"),
        button("Module 2", "v_mining_use_consumable2"),
        button("Module 3", "v_mining_use_consumable3"),
        button("Perm. module", "v_mining_use_permanent_modifier"),
        button("Jettison volatile cargo", "v_jettison_volatile_cargo"),
        OPERATOR,
    ]
}

fn salvage() -> Vec<Tile> {
    vec![
        button("Gimbal mode", "v_salvage_toggle_gimbal_mode"),
        button("Gimbal reset", "v_salvage_reset_gimbal"),
        button("Spacing +", "v_salvage_increase_beam_spacing"),
        button("Spacing -", "v_salvage_decrease_beam_spacing"),
        button("Axis", "v_salvage_toggle_beam_spacing_axis"),
        button("Activate all heads", "v_salvage_focus_all_heads"),
        button("Activate left head", "v_salvage_focus_left"),
        button("Activate right head", "v_salvage_focus_right"),
        button("Fracture", "v_salvage_focus_fracture"),
        button("Disintegrate", "v_salvage_focus_disintegrate"),
        button("Modifier", "v_salvage_cycle_modifiers_focused"),
    ]
}

fn scanning() -> Vec<Tile> {
    vec![
        button("Scan", "v_scanning_trigger_scan"),
        button("Ping", "v_invoke_ping"),
        button("Focus -", "v_dec_scan_focus_level"),
        button("Focus +", "v_inc_scan_focus_level"),
    ]
}

/// Earnings per hour are shown once the session is this long; before, a single sale reads as millions per hour.
const RATE_AFTER_S: u32 = 600;

/// What this session added up (`stats`), and its log.
fn log_page() -> Vec<Tile> {
    vec![
        text("In game", |_| Some(clock(stats::with(|s| s.in_game_s) as i64))),
        text("In vehicle", |_| Some(clock(stats::with(|s| s.seated_s) as i64))),
        text("Deaths", |_| Some(stats::with(|s| s.deaths).to_string())),
        text("Earned", |_| {
            stats::with(|s| {
                let per_hour = s.earned * 3600 / s.in_game_s.max(1) as i64;
                Some(if s.in_game_s < RATE_AFTER_S { gain(s.earned) } else { format!("{}\n{}/h", gain(s.earned), gain(per_hour)) })
            })
        }),
        widget("Log", Widget::Log, 4, 3),
    ]
}

/// Everything the game tells about the tracked contract, each text with room for its full length.
fn mission_page() -> Vec<Tile> {
    fn some(s: &str) -> Option<String> {
        Some(s.to_string()).filter(|s| !s.is_empty())
    }
    vec![
        Tile { w: 4, ..wide("Contract", |f| some(&contract(f)?.title)) },
        Tile { w: 4, ..wide("Objective", |f| some(&contract(f)?.current_objective.as_ref()?.text)) },
        wide("Client", |f| some(&contract(f)?.giver_name)),
        // against the game's own clock, like the mission tile
        text("Time left", |f| Some(clock((contract(f)?.ends_at_unix_ms? - game_time_ms(f)?) / 1000))),
        text("Objectives", |f| contract(f).filter(|d| d.objectives_total > 0).map(|d| format!("{}/{}", d.objectives_completed, d.objectives_total))),
    ]
}

pub fn debug_info(f: &Frame) -> Option<&crate::proto::v1::GameDebugInfo> {
    f.game.as_ref()?.debug.as_ref()
}

fn debug_page() -> Vec<Tile> {
    vec![
        widget("Server state", Widget::ServerHealth, 2, 1),
        widget("FPS", Widget::Fps, 2, 1),
        widget("Server-FPS", Widget::ServerFps, 2, 1),
        widget("Network", Widget::Network, 2, 1),
        widget("Frame times", Widget::FrameTimes, 2, 1),
        text("VRAM", |f| {
            let v = debug_info(f)?.vram.as_ref()?;
            Some(crate::i18n::num(format!("{:.1} / {:.1} GB", v.used_mb as f32 / 1024.0, v.budget_mb as f32 / 1024.0)))
        }),
        wide("Shard", |f| {
            let d = debug_info(f)?;
            let name = d.shard_name.as_deref().or(d.shard_id.as_deref())?;
            Some(match (&d.shard_name, &d.shard_id) {
                (Some(_), Some(id)) => format!("{name}\n{id}"),
                _ => name.to_string(),
            })
        }),
    ]
}

pub fn tiles(page: PageId) -> Vec<Tile> {
    match page {
        // the BLUEPRINTS page draws itself (`ui/browse.rs`)
        PageId::Status | PageId::Blueprints => vec![],
        PageId::SelfPage => self_page(),
        PageId::Social => social(),
        PageId::Pilot => pilot(),
        PageId::Drive => drive(),
        PageId::Ship => ship(),
        PageId::Weapons => weapons_page(),
        PageId::Ifcs => ifcs_page(),
        PageId::Mining => mining(),
        PageId::Salvage => salvage(),
        PageId::Scanning => scanning(),
        PageId::Log => log_page(),
        PageId::Mission => mission_page(),
        PageId::Debug => debug_page(),
    }
}

/// Every action a page can send; the demo offers exactly these.
pub fn all_actions() -> &'static [&'static str] {
    // built once: the status bar asks in every frame
    static ALL: std::sync::LazyLock<Vec<&str>> = std::sync::LazyLock::new(|| {
        let buttons = POWER_BUTTONS.iter().map(|b| b.1);
        let mut v: Vec<&str> = ACTION_PAGES.into_iter().flat_map(tiles).filter_map(|t| t.action).chain([POWER_OFF]).chain(buttons).collect();
        v.sort_unstable();
        v.dedup();
        v
    });
    &ALL
}

/// Every page whose tiles send actions.
const ACTION_PAGES: [PageId; 10] = {
    use PageId::*;
    [SelfPage, Social, Pilot, Drive, Ship, Weapons, Ifcs, Mining, Salvage, Scanning]
};

/// Label of the tile that sends `action`, for a message about it.
pub fn label_of(action: &str) -> Option<&'static str> {
    if action == POWER_OFF {
        return Some("Power off");
    }
    if let Some((label, ..)) = POWER_BUTTONS.iter().find(|b| b.1 == action) {
        return Some(label);
    }
    ACTION_PAGES.into_iter().flat_map(tiles).find(|t| t.action == Some(action)).map(|t| t.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mining_and_salvage_mode_buttons_only_on_ships_that_can() {
        use crate::proto::v1::{VehicleFrame, VehicleState};
        let on = |name: &str, class: &str| Frame {
            vehicle: Some(VehicleFrame { state: Some(VehicleState { name: name.into(), class_name: class.into(), ..Default::default() }), ..Default::default() }),
            ..Default::default()
        };
        let shown = |f: &Frame| -> Vec<&str> { tiles(PageId::Ship).iter().filter(|t| fits(t, f)).filter_map(|t| t.action).filter(|a| a.starts_with("v_set_")).collect() };
        assert_eq!(shown(&on("MISC Prospector", "")), ["v_set_scan_mode", "v_set_mining_mode"]);
        assert_eq!(shown(&on("", "DRAK_Vulture")), ["v_set_scan_mode", "v_set_salvage_mode"]);
        assert_eq!(shown(&on("Drake Golem OX", "DRAK_Golem_OX")), ["v_set_scan_mode"]);
        assert_eq!(shown(&on("Gatac Hyun", "GAMA_Hyun")), ["v_set_scan_mode", "v_set_mining_mode", "v_set_salvage_mode"]);
        assert_eq!(shown(&on("Greycat ROC-DS", "")), ["v_set_scan_mode", "v_set_mining_mode"]);
        assert_eq!(shown(&on("", "ARGO_ATLS_GEO_IKTI")), ["v_set_scan_mode"]);
        assert_eq!(shown(&on("Aegis Gladius", "AEGS_Gladius")), ["v_set_scan_mode"]);
        // the same list picks the silhouette
        assert!(industrial(&on("MISC Prospector", "")) && industrial(&on("", "DRAK_Vulture")));
        assert!(!industrial(&on("Drake Golem OX", "DRAK_Golem_OX")) && !industrial(&on("Aegis Gladius", "AEGS_Gladius")));
        let mut roc = on("Greycat ROC-DS", "");
        roc.vehicle.as_mut().unwrap().state.as_mut().unwrap().set_type(VehicleType::Ground);
        assert!(!industrial(&roc), "a rover stays a rover");
        assert_eq!(shown(&Frame::default()), ["v_set_scan_mode"]);
    }

    #[test]
    fn model_name_drops_the_makers_short_name() {
        assert_eq!(model_name("Drake Marauder", "Drake Interplanetary"), "Marauder");
        assert_eq!(model_name("Gladius", "Aegis Dynamics"), "Gladius");
        assert_eq!(model_name("Drakefire", "Drake Interplanetary"), "Drakefire");
        assert_eq!(model_name("Drake", "Drake Interplanetary"), "Drake");
        assert_eq!(model_name("Cutlass", ""), "Cutlass");
        assert_eq!(model_name("RSI Constellation Andromeda", "Roberts Space Industries"), "Constellation Andromeda");
        assert_eq!(model_name("MISC Hull A", "Musashi Industrial & Starflight Concern"), "Hull A");
        assert_eq!(model_name("C.O. Mustang Alpha", "Consolidated Outland"), "Mustang Alpha");
        assert_eq!(model_name("Xi'an Nox", "Aopoa"), "Nox");
    }

    #[test]
    fn ignition_turns_into_power_off_once_the_reactor_runs() {
        use crate::proto::v1::{VehicleFrame, VehiclePowerState};
        let start = tiles(PageId::Pilot).into_iter().find(|t| t.action == Some("v_flightready")).unwrap();
        let mut f = Frame {
            vehicle: Some(VehicleFrame {
                state: Some(VehicleState { power: Some(VehiclePowerState::default()), ..Default::default() }),
            }),
            ..Default::default()
        };
        assert_eq!(start.current(&f), ("Flight Ready", Some("v_flightready")));
        // a cold ship as the game reports it: reactor, coolers and life support on, engines off
        let power = f.vehicle.as_mut().unwrap().state.as_mut().unwrap().power.as_mut().unwrap();
        (power.powerplants, power.coolers, power.life_support) = (true, true, true);
        assert_eq!(start.current(&f), ("Flight Ready", Some("v_flightready")));
        f.vehicle.as_mut().unwrap().state.as_mut().unwrap().power.as_mut().unwrap().engines = true;
        assert_eq!(start.current(&f), ("Power off", Some(POWER_OFF)));
        // engines switched off in a running ship: still Power off
        let power = f.vehicle.as_mut().unwrap().state.as_mut().unwrap().power.as_mut().unwrap();
        (power.engines, power.sensors) = (false, true);
        assert_eq!(start.current(&f), ("Power off", Some(POWER_OFF)));
        assert!(all_actions().contains(&POWER_OFF));
    }

    #[test]
    fn switched_off_system_reads_off() {
        let a = |enabled, active| avail(Some(&Availability { enabled, active }));
        assert_eq!(a(true, true), Some(true));
        assert_eq!(a(true, false), Some(false));
        assert_eq!(a(false, false), Some(false));
        assert_eq!(avail(None), None);
    }

    #[test]
    fn missile_and_hit_follow_their_lamps() {
        use crate::proto::v1::{VehicleAnnunciator, VehicleFrame};
        let with = |misl: AnnunciatorState, hit: AnnunciatorState| Frame {
            vehicle: Some(VehicleFrame {
                state: Some(VehicleState { annunciators: Some(VehicleAnnunciator { misl: misl as i32, hit: hit as i32, ..Default::default() }), ..Default::default() }),
                ..Default::default()
            }),
            ..Default::default()
        };
        use AnnunciatorState as A;
        let f = with(A::MajorFlashing, A::Off);
        assert_eq!((missile(&f), hit(&f), alerts(&f)), (true, false, vec!["MISSILE"]));
        let f = with(A::Nominal, A::MinorOn);
        assert_eq!((missile(&f), hit(&f)), (false, true));
        assert!(alerts(&f).is_empty());
        assert!(!missile(&Frame::default()) && !hit(&with(A::Unspecified, A::Unspecified)));
    }

    #[test]
    fn no_helmet_is_a_danger_only_without_air_and_when_known() {
        use crate::context::tests::frame;
        use crate::proto::v1::{ActorCrewRole, ActorEnvironment, ActorLocomotionState};
        let at = |helmet: Option<Helmet>, breathable_atmosphere: bool| {
            stats::set(stats::Stats { helmet: helmet.map(|h| h as i32), ..Default::default() });
            let mut f = frame(ActorLocomotionState::OnFoot, ActorCrewRole::Unspecified, None);
            f.actor.as_mut().unwrap().environment = Some(ActorEnvironment { breathable_atmosphere, ..Default::default() });
            (exposed(&f), alerts(&f).contains(&"NO HELMET"))
        };
        for h in [Helmet::Off, Helmet::Hand, Helmet::Hip] {
            assert_eq!(at(Some(h), false), (true, true), "{h:?}");
            assert_eq!(at(Some(h), true), (false, false), "{h:?}");
        }
        assert_eq!(at(Some(Helmet::On), false), (false, false));
        assert_eq!(at(None, false), (false, false), "the log has not told yet");
        at(Some(Helmet::Off), false);
        assert!(!exposed(&Frame::default()), "the main menu has no air either");
        stats::set(Default::default());
    }

    #[test]
    fn alerts_name_what_is_dangerous_now() {
        use crate::proto::v1::{ActorVitals, ForceFeedbackFrame};
        let mut f = Frame { actor: Some(ActorFrame { vitals: Some(ActorVitals::default()), ..Default::default() }), ..Default::default() };
        assert!(alerts(&f).is_empty(), "an unset oxygen gauge is no alarm");
        let v = f.actor.as_mut().unwrap().vitals.as_mut().unwrap();
        (v.oxygen, v.intoxication_level) = (Some(Gauge { current: 60.0, max: 100.0 }), 3);
        f.force_feedback = Some(ForceFeedbackFrame { stick_shaker: 0.6, ..Default::default() });
        assert_eq!(alerts(&f), ["STALL", "O2 LOW", "OVERDOSE"]);
    }

    #[test]
    fn spans_and_clocks_read_naturally() {
        assert_eq!((span(45.0), span(1080.0), span(11_520.0)), ("45 s".into(), "18 min".into(), "3.2 h".into()));
        assert_eq!((clock(760), clock(3723), clock(-5)), ("12:40".into(), "1:02:03".into(), "0:00".into()));
        // German writes a comma, as `compact` does for money
        crate::i18n::set_german(true);
        assert_eq!((distance(12_500.0), span(11_520.0)), ("12,5 km".into(), "3,2 h".into()));
        crate::i18n::set_german(false);
        assert_eq!(distance(12_500.0), "12.5 km");
        assert_eq!((bearing(359.7), bearing(359.4), bearing(0.2), bearing(47.0)), ("000°".into(), "359°".into(), "000°".into(), "047°".into()));
        assert_eq!((climb(13.4), climb(-7.0), air(1.1), g_load(4.23)), ("+13 m/s".into(), "-7 m/s".into(), "1.10 kg/m³".into(), "4.2".into()));
    }

    #[test]
    fn compact_rounds_to_units() {
        assert_eq!(compact(0, false), "0");
        assert_eq!(compact(999, false), "999");
        assert_eq!(compact(1_000, false), "1 k");
        assert_eq!(compact(12_340, false), "12.3 k");
        assert_eq!(compact(999_600, false), "1 M");
        assert_eq!(compact(1_284_310, false), "1.28 M");
        assert_eq!(compact(1_284_310, true), "1,28 Mio");
        assert_eq!(compact(2_500_000_000, true), "2,5 Mrd");
        assert_eq!(compact(-45_600, false), "-45.6 k");
    }

    #[test]
    fn no_page_offers_destructive_actions() {
        let all = all_actions();
        assert!(!all.contains(&"v_self_destruct"));
        assert!(!all.contains(&"v_eject"));
        assert!(all.contains(&"v_toggle_landing_system"));
        // the power panel's buttons have no tiles of their own
        for a in ["v_power_toggle", "v_power_toggle_thrusters", "v_power_toggle_weapons", "v_power_toggle_shields"] {
            assert!(all.contains(&a), "{a}");
            assert!(label_of(a).is_some(), "{a}");
        }
        for a in HOLD_TO_SEND {
            assert!(all.contains(a), "{a} is on no page");
        }
    }
}
