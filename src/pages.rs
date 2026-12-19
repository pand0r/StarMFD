//! MFD pages as data: each tile reads a value from the frame and/or triggers a game action.

use crate::proto::v1::{
    vehicle_door_state::{DoorLockState, DoorOpenState}, ActorFrame, ActorOperatorMode, Availability, Gauge,
    VehicleComponentDeploymentState, VehicleFlight, VehicleFlightInstruments,
    VehicleMasterMode, VehicleState, WeaponsFrame,
};

use crate::context::Frame;
use crate::widgets::Widget;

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
    Debug,
}

impl PageId {
    pub fn label(self) -> &'static str {
        match self {
            PageId::Status => "STATUS",
            PageId::SelfPage => "SELF",
            PageId::Social => "SOCIAL",
            PageId::Pilot => "PILOT",
            PageId::Drive => "DRIVE",
            PageId::Ship => "SHIP",
            PageId::Weapons => "WEAPONS",
            PageId::Ifcs => "IFCS",
            PageId::Mining => "MINING",
            PageId::Salvage => "SALVAGE",
            PageId::Scanning => "SCAN",
            PageId::Debug => "DEBUG",
        }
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
    /// A drawn instrument (see `widgets`).
    Widget(Widget),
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

#[derive(Clone, Copy)]
pub struct Tile {
    pub label: &'static str,
    pub kind: Kind,
    pub action: Option<&'static str>,
    /// Cells taken in width and height.
    pub w: u8,
    pub h: u8,
}

impl Tile {
    /// Label and action for the current frame (only the ignition tile changes them).
    pub fn current(&self, f: &Frame) -> (&'static str, Option<&'static str>) {
        match self.kind {
            Kind::Ignition(read) if read(f) == Some(true) => ("Power off", Some(POWER_OFF)),
            _ => (self.label, self.action),
        }
    }
}

const fn t(label: &'static str, kind: Kind, action: Option<&'static str>) -> Tile {
    Tile { label, kind, action, w: 1, h: 1 }
}
const fn widget(label: &'static str, w: Widget, cols: u8, rows: u8) -> Tile {
    Tile { label, kind: Kind::Widget(w), action: None, w: cols, h: rows }
}
const fn text(label: &'static str, f: fn(&Frame) -> Option<String>) -> Tile {
    t(label, Kind::Text(f), None)
}
const fn wide(label: &'static str, f: fn(&Frame) -> Option<String>) -> Tile {
    Tile { label, kind: Kind::Text(f), action: None, w: 2, h: 1 }
}
const fn flag(label: &'static str, f: fn(&Frame) -> Option<bool>) -> Tile {
    t(label, Kind::Flag(f), None)
}
const fn toggle(label: &'static str, f: fn(&Frame) -> Option<bool>, action: &'static str) -> Tile {
    t(label, Kind::Flag(f), Some(action))
}
const fn cycle(label: &'static str, f: fn(&Frame) -> Option<String>, action: &'static str) -> Tile {
    t(label, Kind::Text(f), Some(action))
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
fn flight(f: &Frame) -> Option<&VehicleFlight> {
    veh(f)?.flight.as_ref()
}
pub fn instr(f: &Frame) -> Option<&VehicleFlightInstruments> {
    flight(f)?.instruments.as_ref()
}
fn weapons(f: &Frame) -> Option<&WeaponsFrame> {
    f.weapons.as_ref()
}
pub fn ratio(g: &Gauge) -> f32 {
    if g.max > 0.0 { (g.current / g.max).clamp(0.0, 1.0) } else { 0.0 }
}
fn avail(a: Option<&Availability>) -> Option<bool> {
    a.filter(|a| a.enabled).map(|a| a.active)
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
fn power(f: &Frame) -> Option<&crate::proto::v1::VehiclePowerState> {
    veh(f)?.power.as_ref()
}
pub fn distance(m: f64) -> String {
    if m >= 1.0e9 {
        format!("{:.1} Gm", m / 1.0e9)
    } else if m >= 1.0e6 {
        format!("{:.1} Mm", m / 1.0e6)
    } else if m >= 1.0e4 {
        format!("{:.1} km", m / 1.0e3)
    } else {
        format!("{m:.0} m")
    }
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

pub fn operator_mode_label(f: &Frame) -> Option<String> {
    let s = actor(f)?.state.as_ref()?;
    s.operator_mode?;
    Some(
        match s.operator_mode() {
            ActorOperatorMode::Flight => "FLIGHT",
            ActorOperatorMode::Combat => "COMBAT",
            ActorOperatorMode::Turret => "TURRET",
            ActorOperatorMode::Missile => "MISSILES",
            ActorOperatorMode::Scanning => "SCAN",
            ActorOperatorMode::Mining => "MINING",
            ActorOperatorMode::QuantumNavigation => "QUANTUM",
            ActorOperatorMode::Refuel => "REFUEL",
            ActorOperatorMode::Salvage => "SALVAGE",
            _ => "—",
        }
        .into(),
    )
}

// ---- tiles shared by several pages ----

const OPERATOR: Tile = cycle("Mode", operator_mode_label, "v_operator_mode_cycle_forward");
const LIGHTS: Tile = toggle("Lights", |f| veh(f).map(|v| v.lights_enabled), "v_lights");
const POWER: Tile = toggle("Power", |f| power(f).map(|p| p.powerplants), "v_power_toggle");
const DOORS: Tile =
    toggle("Doors open", |f| Some(veh(f)?.doors.as_ref()?.open_state() == DoorOpenState::Opened), "v_toggle_all_doors");

fn pilot() -> Vec<Tile> {
    vec![
        widget("Shields", Widget::Shields, 2, 2),
        widget("Flight", Widget::Flight, 2, 2),
        widget("Heading", Widget::Heading, 2, 1),
        widget("Fuel", Widget::Fuel, 2, 1),
        widget("Warnings", Widget::Warnings, 2, 1),
        Tile { action: Some("v_toggle_qdrive_engagement"), ..widget("Quantum", Widget::Quantum, 2, 1) },
        t("Landing gear", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.gear)), Some("v_toggle_landing_system")),
        t(
            "Master",
            Kind::Mode(|f| {
                let m = veh(f)?.master_mode.as_ref()?;
                let name = match m.mode() {
                    VehicleMasterMode::Navigation => "NAV",
                    VehicleMasterMode::Scm => "SCM",
                    VehicleMasterMode::Stealth => "STEALTH",
                    _ => "—",
                };
                Some((name.to_string(), !m.spooled))
            }),
            Some("v_master_mode_cycle"),
        ),
        OPERATOR,
        button("Ping", "v_invoke_ping"),
        LIGHTS,
        t("VTOL", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.vtol)), Some("v_vtol_toggle")),
        t("Transformation", Kind::Switch(|f| deployment(flight(f)?.state.as_ref()?.transformation)), Some("v_transform_cycle")),
        text("G", |f| instr(f)?.g_meter.as_ref().map(|g| format!("{:.1} G\nmax {:.1}", g.current, g.max))),
        t("Flight Ready", Kind::Ignition(|f| power(f).map(|p| p.powerplants)), Some("v_flightready")),
        button("ATC", "v_atc_request"),
        button("Docking", "v_toggle_docking_request"),
        button("Hail", "v_target_hail"),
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
        OPERATOR,
        DOORS,
    ]
}

fn ship() -> Vec<Tile> {
    vec![
        wide("Vehicle", |f| {
            let v = veh(f)?;
            Some(format!("{}\n{}", v.name, v.manufacturer))
        }),
        // The game reports only on/off per system group, no power distribution.
        widget("Power", Widget::Power, 3, 1),
        POWER,
        toggle("Thrusters", |f| power(f).map(|p| p.engines), "v_power_toggle_thrusters"),
        toggle("Weapons", |f| power(f).map(|p| p.weapons), "v_power_toggle_weapons"),
        toggle("Shields", |f| power(f).map(|p| p.shield_generators), "v_power_toggle_shields"),
        LIGHTS,
        DOORS,
        toggle(
            "Doors locked",
            |f| Some(veh(f)?.doors.as_ref()?.lock_state() == DoorLockState::Locked),
            "v_toggle_all_doorlocks",
        ),
        button("Lock ports", "v_toggle_all_portlocks"),
        toggle(
            "Night vision",
            |f| f.turret.as_ref().map(|t| t.light_amplification).or_else(|| ifcs(f).map(|s| s.flight_light_amplification)),
            "v_light_amplification_toggle",
        ),
        OPERATOR,
    ]
}

fn weapons_page() -> Vec<Tile> {
    vec![
        widget("Weapons", Widget::Weapons, 2, 2),
        toggle("Gimbal lock", |f| weapons(f)?.settings.as_ref().map(|s| s.gimbals_locked), "v_weapon_gimbals_state_toggle"),
        toggle("Staggered", |f| weapons(f)?.settings.as_ref().map(|s| s.staggered_fire), "v_weapon_staggered_fire_toggle"),
        toggle("Precision lines", |f| weapons(f)?.settings.as_ref().map(|s| s.precision_lines), "v_weapon_pip_prec_line_toggle"),
        toggle("Lag-PIP", |f| weapons(f)?.settings.as_ref().map(|s| s.use_lag_pips), "v_weapon_pip_toggle_lead_lag"),
        toggle("Fade PIP", |f| weapons(f)?.settings.as_ref().map(|s| s.use_fading_pips), "v_weapon_pip_fade_toggle"),
        toggle("Large UI", |f| weapons(f)?.settings.as_ref().map(|s| s.magnified_ui), "v_weapon_ui_scale_toggle"),
        button("Guns mode", "v_set_guns_mode"),
        OPERATOR,
    ]
}

fn ifcs_page() -> Vec<Tile> {
    vec![
        toggle("Coupled", |f| avail(ifcs(f)?.ifcs_coupled.as_ref()), "v_ifcs_vector_decoupling_toggle"),
        toggle("ESP", |f| avail(ifcs(f)?.ifcs_esp.as_ref()), "v_ifcs_toggle_esp"),
        toggle("G-Safe", |f| avail(ifcs(f)?.ifcs_g_safe.as_ref()), "v_ifcs_toggle_gforce_safety"),
        toggle("Limiter", |f| avail(ifcs(f)?.ifcs_speed_limiter.as_ref()), "v_ifcs_speed_limiter_toggle"),
        toggle("Prox-Assist", |f| avail(ifcs(f)?.ifcs_proximity_assist.as_ref()), "v_ifcs_proximity_assist_toggle"),
        toggle("Stability", |f| avail(ifcs(f)?.ifcs_stability.as_ref()), "v_ifcs_stability_toggle"),
        toggle("Core", |f| avail(ifcs(f)?.ifcs_core.as_ref()), "v_ifcs_core_toggle"),
        toggle("Grav. comp.", |f| avail(ifcs(f)?.ifcs_gravity_compensation.as_ref()), "v_ifcs_gravity_compensation_toggle"),
        toggle("Wind comp.", |f| avail(ifcs(f)?.ifcs_wind_compensation.as_ref()), "v_ifcs_wind_compensation_toggle"),
        toggle("Command", |f| avail(ifcs(f)?.ifcs_command_behaviour.as_ref()), "v_ifcs_command_toggle"),
        flag("Cruise", |f| avail(ifcs(f)?.ifcs_cruise_mode.as_ref())),
        toggle("Adv. HUD", |f| ifcs(f).map(|s| s.advanced_hud_enabled_scm), "v_flight_advanced_hud_toggle"),
        button("Limit +", "v_ifcs_speed_limiter_up"),
        button("Limit -", "v_ifcs_speed_limiter_down"),
        button("G max reset", "v_ifcs_reset_gmeter_max"),
    ]
}

fn self_page() -> Vec<Tile> {
    vec![
        widget("Vitals", Widget::Vitals, 2, 2),
        widget("Pulse", Widget::Pulse, 2, 1),
        text("Body", |f| {
            actor(f)?.vitals.as_ref()?.body_temperature.as_ref().map(|g| format!("{:.1} °C", g.current))
        }),
        text("Outside", |f| actor(f)?.environment.as_ref().map(|e| format!("{:.0} °C", e.external_temperature))),
        text("Radiation", |f| actor(f)?.environment.as_ref().map(|e| format!("{:.2}", e.ambient_radiation_rate))),
        flag("Breathable", |f| actor(f)?.environment.as_ref().map(|e| e.breathable_atmosphere)),
        text("Gravity", |f| actor(f)?.vitals.as_ref().map(|v| format!("{:.2} G", v.gravity))),
        wide("Location", |f| {
            let loc = actor(f)?.state.as_ref()?.location.as_ref()?;
            let names: Vec<&str> = loc.hierarchy.iter().map(|l| l.display_name.as_str()).collect();
            let mut s = names.iter().rev().take(2).rev().copied().collect::<Vec<_>>().join(" › ");
            if loc.armistice_zone {
                s += "\nARMISTICE";
            }
            Some(s)
        }),
        text("aUEC", |f| actor(f)?.state.as_ref().map(|s| compact(s.uec_balance, crate::i18n::is_german()))),
        text("CrimeStat", |f| actor(f)?.state.as_ref().map(|s| s.crime_stat.to_string())),
        wide("Mission", |f| {
            let d = actor(f)?.state.as_ref()?.tracked_contract.as_ref()?.details.as_ref()?;
            let mut s = d.title.clone();
            if let Some(o) = &d.current_objective {
                s += &format!("\n{}", o.text);
            }
            Some(s)
        }),
        button("mobiGlas", "mobiglas"),
        button("Starmap", "v_starmap"),
        button("Flashlight", "toggle_flashlight"),
        button("Helmet", "toggleEquipHelmet"),
        button("Visor", "visor_wipe"),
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
        ("Bow", "emote_bow"),
        ("Dance", "emote_dance"),
        ("Sit", "emote_sit"),
        ("At ease", "emote_atease"),
        ("Attention", "emote_attention"),
        ("Whistle", "emote_whistle"),
        ("Flex", "emote_flex"),
    ]
    .into_iter()
    .map(|(l, a)| button(l, a))
    .collect()
}

fn mining() -> Vec<Tile> {
    vec![
        button("Mining mode", "v_set_mining_mode"),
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
        button("Salvage mode", "v_set_salvage_mode"),
        button("Gimbal mode", "v_salvage_toggle_gimbal_mode"),
        button("Gimbal reset", "v_salvage_reset_gimbal"),
        button("Spacing +", "v_salvage_increase_beam_spacing"),
        button("Spacing -", "v_salvage_decrease_beam_spacing"),
        button("Axis", "v_salvage_toggle_beam_spacing_axis"),
        button("All heads", "v_salvage_focus_all_heads"),
        button("Left", "v_salvage_focus_left"),
        button("Right", "v_salvage_focus_right"),
        button("Fracture", "v_salvage_focus_fracture"),
        button("Disintegrate", "v_salvage_focus_disintegrate"),
        button("Modifier", "v_salvage_cycle_modifiers_focused"),
        button("Tractor +", "tractor_beam_vehicle_increase_distance"),
        button("Tractor -", "tractor_beam_vehicle_decrease_distance"),
        OPERATOR,
    ]
}

fn scanning() -> Vec<Tile> {
    vec![
        button("Scan mode", "v_set_scan_mode"),
        button("Scan", "v_scanning_trigger_scan"),
        button("Focus +", "v_inc_scan_focus_level"),
        button("Focus -", "v_dec_scan_focus_level"),
        button("Ping", "v_invoke_ping"),
        OPERATOR,
    ]
}

fn debug_info(f: &Frame) -> Option<&crate::proto::v1::GameDebugInfo> {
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
            Some(format!("{:.1} / {:.1} GB", v.used_mb as f32 / 1024.0, v.budget_mb as f32 / 1024.0))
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
        PageId::Status => vec![],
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
        PageId::Debug => debug_page(),
    }
}

/// Every action a page can send; the demo offers exactly these.
// the desktop app offers these to the game; the web client only forwards presses
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn all_actions() -> Vec<&'static str> {
    use PageId::*;
    let mut v: Vec<&str> = [SelfPage, Social, Pilot, Drive, Ship, Weapons, Ifcs, Mining, Salvage, Scanning]
        .into_iter()
        .flat_map(tiles)
        .filter_map(|t| t.action)
        .chain([POWER_OFF])
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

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
        f.vehicle.as_mut().unwrap().state.as_mut().unwrap().power.as_mut().unwrap().powerplants = true;
        assert_eq!(start.current(&f), ("Power off", Some(POWER_OFF)));
        assert!(all_actions().contains(&POWER_OFF));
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
    }
}
