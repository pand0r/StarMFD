//! Demo mode: made-up frames for each situation, so layout and themes can be checked without
//! the game. Pressed actions flip the matching simulated state.

use sc_telemetry_proto::v1::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    OnFoot,
    Eva,
    Pilot,
    Ground,
    Gunner,
    Mining,
    Salvage,
    Dead,
}

impl Scenario {
    pub const ALL: [Scenario; 8] = [
        Scenario::OnFoot,
        Scenario::Eva,
        Scenario::Pilot,
        Scenario::Ground,
        Scenario::Gunner,
        Scenario::Mining,
        Scenario::Salvage,
        Scenario::Dead,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Scenario::OnFoot => "Zu Fuß",
            Scenario::Eva => "EVA",
            Scenario::Pilot => "Pilot (Schiff)",
            Scenario::Ground => "Bodenfahrzeug",
            Scenario::Gunner => "Schütze",
            Scenario::Mining => "Mining",
            Scenario::Salvage => "Salvage",
            Scenario::Dead => "Tot",
        }
    }
}

pub struct Sim {
    pub scenario: Scenario,
    /// Manufacturer name sent in the vehicle frame.
    pub manufacturer: String,
    last_scenario: Option<Scenario>,
    seq: u64,
    gear: bool,
    lights: bool,
    power: [bool; 4],
    nav: bool,
    coupled: bool,
    esp: bool,
    gsafe: bool,
    qt: QuantumTravelState,
    gimbals: bool,
    doors_open: bool,
}

impl Sim {
    pub fn new() -> Self {
        Self {
            scenario: Scenario::OnFoot,
            manufacturer: "Aegis Dynamics".into(),
            last_scenario: None,
            seq: 0,
            gear: true,
            lights: false,
            power: [true; 4],
            nav: false,
            coupled: true,
            esp: true,
            gsafe: true,
            qt: QuantumTravelState::Idle,
            gimbals: false,
            doors_open: false,
        }
    }

    pub fn apply(&mut self, action: &str) {
        match action {
            "v_toggle_landing_system" => self.gear = !self.gear,
            "v_lights" => self.lights = !self.lights,
            "v_power_toggle" => self.power[0] = !self.power[0],
            "v_power_toggle_thrusters" => self.power[1] = !self.power[1],
            "v_power_toggle_weapons" => self.power[2] = !self.power[2],
            "v_power_toggle_shields" => self.power[3] = !self.power[3],
            "v_master_mode_cycle" => self.nav = !self.nav,
            "v_ifcs_vector_decoupling_toggle" => self.coupled = !self.coupled,
            "v_ifcs_toggle_esp" => self.esp = !self.esp,
            "v_ifcs_toggle_gforce_safety" => self.gsafe = !self.gsafe,
            "v_weapon_gimbals_state_toggle" => self.gimbals = !self.gimbals,
            "v_toggle_all_doors" => self.doors_open = !self.doors_open,
            "v_toggle_qdrive_engagement" => {
                self.qt = if self.qt == QuantumTravelState::Traveling {
                    QuantumTravelState::Cooldown
                } else {
                    QuantumTravelState::Traveling
                }
            }
            _ => {}
        }
    }

    pub fn frame(&mut self) -> TelemetryStreamResponse {
        self.seq += 1;
        let t = self.seq as f32 * 0.05;
        let wave = |period: f32| (t * std::f32::consts::TAU / period).sin() * 0.5 + 0.5;
        let s = self.scenario;

        let mut events = vec![];
        if self.last_scenario != Some(s) {
            let kind = match s {
                Scenario::Dead => game_event::GameEventType::ActorDead,
                _ if self.last_scenario == Some(Scenario::Dead) => game_event::GameEventType::ActorRespawn,
                _ => game_event::GameEventType::ActorSpawn,
            };
            events.push(GameEvent { r#type: kind as i32 });
            self.last_scenario = Some(s);
        }

        let seated = matches!(s, Scenario::Pilot | Scenario::Ground | Scenario::Gunner | Scenario::Mining | Scenario::Salvage);
        let (role, mode) = match s {
            Scenario::Gunner => (ActorCrewRole::Gunner, Some(ActorOperatorMode::Turret)),
            Scenario::Mining => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Mining)),
            Scenario::Salvage => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Salvage)),
            _ if seated => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Flight)),
            _ => (ActorCrewRole::Unspecified, None),
        };
        let loco = match s {
            Scenario::Eva => ActorLocomotionState::Eva,
            _ if seated => ActorLocomotionState::Seated,
            _ => ActorLocomotionState::OnFoot,
        };
        let gauge = |current: f32, max: f32| Some(Gauge { current, max });
        let name = |n: &str| LocationName { id: n.to_lowercase(), display_name: n.into() };

        let actor = ActorFrame {
            vitals: Some(ActorVitals {
                health: gauge(if s == Scenario::Dead { 0.0 } else { 82.0 }, 100.0),
                oxygen: gauge(if s == Scenario::Eva { 60.0 * wave(120.0) + 20.0 } else { 100.0 }, 100.0),
                hunger: gauge(64.0, 100.0),
                thirst: gauge(41.0, 100.0),
                body_temperature: gauge(36.8, 42.0),
                heart_rate: 72.0 + 18.0 * wave(8.0),
                gravity: if s == Scenario::Eva { 0.0 } else { 0.98 },
                pressure: 1.0,
                intoxication_level: 0,
            }),
            state: Some(ActorState {
                locomotion: loco as i32,
                crew_role: role as i32,
                seat_name: if seated { "Seat_Pilot".into() } else { String::new() },
                uec_balance: 1_284_310,
                operator_mode: mode.map(|m| m as i32),
                location: Some(ActorLocation {
                    hierarchy: vec![name("Stanton"), name("Hurston"), name("Lorville")],
                    jurisdiction: Some(name("Hurston Dynamics")),
                    armistice_zone: s == Scenario::OnFoot,
                }),
                tracked_contract: Some(ActorContract {
                    revision: 1,
                    details: Some(ContractDetails {
                        title: "Frachtlieferung nach Everus Harbor".into(),
                        current_objective: Some(ContractObjective { text: "Ladung abholen".into() }),
                        objectives_total: 3,
                        objectives_completed: 1,
                        ..Default::default()
                    }),
                }),
                crime_stat: 0,
                player_name: "Demo".into(),
            }),
            environment: Some(ActorEnvironment {
                external_temperature: if s == Scenario::Eva { -170.0 } else { 24.0 },
                ambient_radiation_rate: 0.02,
                breathable_atmosphere: s == Scenario::OnFoot,
            }),
        };

        let ann = |x: f32| {
            use vehicle_annunciator::AnnunciatorState as A;
            (if x > 0.92 { A::MajorFlashing } else if x > 0.8 { A::MinorOn } else { A::Nominal }) as i32
        };
        let deploy = |on: bool| {
            Some(if on { VehicleComponentDeploymentState::Deployed } else { VehicleComponentDeploymentState::Retracted } as i32)
        };
        let av = |on: bool| Some(Availability { enabled: true, active: on });
        let ground = s == Scenario::Ground;
        let speed = if self.gear { 0.0 } else { 180.0 + 120.0 * wave(20.0) };

        let vehicle = seated.then(|| VehicleFrame {
            state: Some(VehicleState {
                name: if ground { "Cyclone" } else { "Demo-Schiff" }.into(),
                class_name: String::new(),
                manufacturer: if ground { "Tumbril".into() } else { self.manufacturer.clone() },
                r#type: if ground { VehicleType::Ground } else { VehicleType::Spaceship } as i32,
                lights_enabled: self.lights,
                doors: Some(VehicleDoorState {
                    open_state: if self.doors_open { vehicle_door_state::DoorOpenState::Opened } else { vehicle_door_state::DoorOpenState::Closed } as i32,
                    lock_state: vehicle_door_state::DoorLockState::Unlocked as i32,
                }),
                annunciators: (!ground).then(|| VehicleAnnunciator {
                    pwr: ann(0.0),
                    wpn: ann(0.0),
                    thr: ann(0.0),
                    shld: ann(wave(17.0)),
                    cool: ann(0.0),
                    qdrv: ann(0.0),
                    radr: ann(0.0),
                    prox: ann(wave(11.0)),
                    hit: ann(wave(7.0)),
                    misl: ann(0.0),
                }),
                flight: Some(VehicleFlight {
                    state: Some(VehicleFlightState { is_landed: self.gear, gear: deploy(self.gear), vtol: None, transformation: None }),
                    settings: (!ground).then(|| VehicleFlightSettings {
                        ifcs_coupled: av(self.coupled),
                        ifcs_esp: av(self.esp),
                        ifcs_g_safe: av(self.gsafe),
                        ifcs_speed_limiter: av(true),
                        ifcs_proximity_assist: av(true),
                        ifcs_stability: av(true),
                        ifcs_core: av(true),
                        ifcs_cruise_mode: av(false),
                        ..Default::default()
                    }),
                    instruments: Some(VehicleFlightInstruments {
                        speed,
                        hydrogen_fuel: 0.55 + 0.4 * wave(90.0),
                        quantum_fuel: (!ground).then_some(0.73),
                        g_meter: gauge(1.0 + 2.0 * wave(5.0), 4.2),
                        boost: Some(VehicleThrusterBoost { engaged: false, output: 0.0, reserves: 0.4 + 0.6 * wave(15.0), critical: false }),
                        altitude: Some(1200.0 + 800.0 * wave(30.0)),
                        radar_altitude: 900.0 + 800.0 * wave(30.0),
                        vertical_speed_indicator: 40.0 * (wave(30.0) - 0.5),
                        atmospheric_density: 1.1,
                        heading: (t * 6.0) % 360.0,
                    }),
                }),
                power: Some(VehiclePowerState {
                    powerplants: self.power[0],
                    engines: self.power[1],
                    weapons: self.power[2],
                    coolers: true,
                    life_support: true,
                    gravity_generators: !ground,
                    sensors: true,
                    shield_generators: self.power[3],
                    shield_emitters: self.power[3],
                }),
                shields: (!ground).then(|| {
                    // Front, Back, Left, Right; front takes hits in the demo
                    let on = if self.power[3] { 1.0 } else { 0.0 };
                    let faces = vec![0.15 + 0.8 * wave(9.0), 0.95, 0.7 + 0.25 * wave(13.0), 0.85] .into_iter().map(|x| x * on).collect::<Vec<f32>>();
                    VehicleShields { level: faces.iter().sum::<f32>() / 4.0, faces }
                }),
                health: Some(0.91),
                master_mode: (!ground).then(|| VehicleMasterModeState {
                    mode: if self.nav { VehicleMasterMode::Navigation } else { VehicleMasterMode::Scm } as i32,
                    spooled: true,
                }),
                quantum_travel: (!ground).then(|| VehicleQuantumTravel {
                    state: self.qt as i32,
                    spool_ratio: 1.0,
                    calibration_ratio: 1.0,
                    destination: Some(name("ArcCorp")),
                    eta_seconds: Some(42.0),
                    remaining_distance_m: Some(3.2e10 * wave(60.0) as f64),
                }),
            }),
        });

        let weapons = matches!(s, Scenario::Pilot | Scenario::Gunner).then(|| WeaponsFrame {
            settings: Some(WeaponsSettings { gimbals_locked: self.gimbals, staggered_fire: true, ..Default::default() }),
            preset_index: 0,
            preset_name: "Alle Waffen".into(),
            weapons: ["Size 3 Laser Repeater", "Size 3 Laser Repeater", "Size 2 Ballistic Cannon"]
                .iter()
                .enumerate()
                .map(|(i, n)| WeaponState { name: (*n).into(), is_powered: self.power[2], ready_to_fire: i != 2 || wave(3.0) > 0.3, contained_in_preset: true })
                .collect(),
            countermeasures: vec![
                Countermeasures { r#type: countermeasures::CountermeasureType::Decoy as i32, amount: 24 },
                Countermeasures { r#type: countermeasures::CountermeasureType::Noise as i32, amount: 12 },
            ],
        });

        TelemetryStreamResponse {
            header: Some(FrameHeader { sequence: self.seq, game_time_unix_ms: 0 }),
            vehicle,
            weapons,
            events: (!events.is_empty()).then_some(EventsFrame { events }),
            actor: Some(actor),
            force_feedback: None,
            turret: (s == Scenario::Gunner).then_some(TurretFrame { light_amplification: false }),
            game: Some(GameFrame { state: GameState::InGame as i32, menu_open: false, game_mode: "SC_Default".into(), debug: None }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{context, Context};

    #[test]
    fn scenarios_map_to_their_context() {
        let mut sim = Sim::new();
        for (s, want) in [
            (Scenario::OnFoot, Context::OnFoot),
            (Scenario::Eva, Context::Eva),
            (Scenario::Pilot, Context::Pilot),
            (Scenario::Ground, Context::Driver),
            (Scenario::Gunner, Context::Gunner),
        ] {
            sim.scenario = s;
            assert_eq!(context(Some(&sim.frame())), want, "{s:?}");
        }
    }
}
