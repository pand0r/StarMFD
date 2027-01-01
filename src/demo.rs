//! Demo mode: made-up frames for each situation, so layout and themes can be checked without
//! the game. Pressed actions flip the matching simulated state.

use crate::proto::v1::*;
use crate::stats::Helmet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    OnFoot,
    Eva,
    Pilot,
    Space,
    Ground,
    Hover,
    Gunner,
    Mining,
    Salvage,
    Dead,
    ServerCrash,
    Attack,
    Scan,
}

impl Scenario {
    pub const ALL: [Scenario; 13] = [
        Scenario::OnFoot,
        Scenario::Eva,
        Scenario::Pilot,
        Scenario::Space,
        Scenario::Ground,
        Scenario::Hover,
        Scenario::Gunner,
        Scenario::Mining,
        Scenario::Salvage,
        Scenario::Dead,
        Scenario::ServerCrash,
        Scenario::Attack,
        Scenario::Scan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Scenario::OnFoot => "On foot",
            Scenario::Eva => "EVA",
            Scenario::Pilot => "Pilot (atmosphere)",
            Scenario::Space => "Pilot (space)",
            Scenario::Ground => "Ground vehicle",
            Scenario::Hover => "Hover bike",
            Scenario::Gunner => "Gunner",
            Scenario::Mining => "Mining",
            Scenario::Salvage => "Salvage",
            Scenario::Dead => "Dead",
            Scenario::ServerCrash => "Server crash",
            Scenario::Attack => "Under attack",
            Scenario::Scan => "Scan",
        }
    }
}

/// Where the demo's clocks start, in UTC milliseconds.
const DEMO_EPOCH_MS: i64 = 1_900_000_000_000;

pub struct Sim {
    pub scenario: Scenario,
    /// Manufacturer name sent in the vehicle frame.
    pub manufacturer: String,
    /// The class of the ship: one of this PC's models, or none for the made-up one. Only a debug build names
    /// one (`SHOT_SHIP`, the list of `web::ships`).
    pub class: String,
    last_scenario: Option<Scenario>,
    scenario_at: u64,
    seq: u64,
    gear: bool,
    /// Frame number of the last gear / master-mode switch, to play the in-between state.
    gear_at: u64,
    vtol: bool,
    vtol_at: u64,
    nav_at: u64,
    lights: bool,
    power: [bool; 4],
    /// Pending ship start / shutdown: (frame of the press, target state).
    power_switch: Option<(u64, bool)>,
    nav: bool,
    /// What NAV mode adds to the speed, in m/s: it builds up once the mode is spooled.
    dash: f32,
    coupled: bool,
    esp: bool,
    gsafe: bool,
    qt: QuantumTravelState,
    /// When the quantum drive last changed its state.
    qt_at: u64,
    gimbals: bool,
    doors_open: bool,
    helmet: bool,
    /// Frame number of the last move of the helmet.
    helmet_at: u64,
    /// It stays in the hand (a long press on its tile) until it is put on again.
    helmet_held: bool,
    /// Other toggle actions pressed an odd number of times: each flips its setting from the default.
    toggled: std::collections::HashSet<String>,
}

/// Screenshot switch `SHOT_<key>` from the environment, set by `scripts/screenshots.ps1`: start
/// scenario (`SCENARIO`, index into `Scenario::ALL`), manufacturer (`MAKER`), theme (`THEME`, a skin's id), debug page shown
/// and in front on the third panel (`DEBUG`), one panel (`ONE`), gear up so a ship flies instead of standing (`FLYING`),
/// pages in front, one for each panel (`PAGES`, "Blueprints+Contract"), a number typed into the signature scanner (`TYPED`),
/// for the website a real ship (`SHIP`, its class, from the models StarMFD made on this PC) and its `NAME`.
/// Not for pictures: another port for the web server (`PORT`).
/// Debug builds only.
pub fn shot(key: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(format!("SHOT_{key}")).ok() } else { None }
}

impl Sim {
    pub fn new() -> Self {
        Self {
            scenario: shot("SCENARIO").and_then(|s| Scenario::ALL.get(s.parse::<usize>().ok()?).copied()).unwrap_or(Scenario::OnFoot),
            manufacturer: shot("MAKER").unwrap_or_else(|| "Aegis Dynamics".into()),
            class: shot("SHIP").unwrap_or_default(),
            last_scenario: None,
            scenario_at: 0,
            seq: 0,
            gear: shot("FLYING").is_none(),
            gear_at: 0,
            vtol: false,
            vtol_at: 0,
            nav_at: 0,
            lights: false,
            power: [true; 4],
            power_switch: None,
            // in quantum travel, which needs NAV: for the picture of it
            nav: shot("QUANTUM").is_some(),
            dash: 0.0,
            coupled: true,
            esp: true,
            gsafe: true,
            qt: if shot("QUANTUM").is_some() { QuantumTravelState::Traveling } else { QuantumTravelState::Idle },
            qt_at: 0,
            gimbals: false,
            doors_open: false,
            helmet: true,
            helmet_at: 0,
            helmet_held: false,
            toggled: Default::default(),
        }
    }

    pub fn apply(&mut self, action: &str) {
        match action {
            "v_toggle_landing_system" => {
                self.gear = !self.gear;
                self.gear_at = self.seq;
            }
            "v_vtol_toggle" => {
                self.vtol = !self.vtol;
                self.vtol_at = self.seq;
            }
            "v_lights" => self.lights = !self.lights,
            "v_power_toggle" => self.power[0] = !self.power[0],
            "v_flightready" => self.power_switch = Some((self.seq, true)),
            "v_power_set_off" => self.power_switch = Some((self.seq, false)),
            "v_power_toggle_thrusters" => self.power[1] = !self.power[1],
            "v_power_toggle_weapons" => self.power[2] = !self.power[2],
            "v_power_toggle_shields" => self.power[3] = !self.power[3],
            "v_master_mode_cycle" => {
                self.nav = !self.nav;
                self.nav_at = self.seq;
            }
            "v_ifcs_vector_decoupling_toggle" => self.coupled = !self.coupled,
            "v_ifcs_toggle_esp" => self.esp = !self.esp,
            "v_ifcs_toggle_gforce_safety" => self.gsafe = !self.gsafe,
            "v_weapon_gimbals_state_toggle" => self.gimbals = !self.gimbals,
            "toggleEquipHelmet" => {
                // out of the hand it goes on the head
                self.helmet = std::mem::take(&mut self.helmet_held) || !self.helmet;
                self.helmet_at = self.seq;
            }
            "v_toggle_all_doors" => self.doors_open = !self.doors_open,
            "v_toggle_qdrive_engagement" => {
                self.qt = if self.qt == QuantumTravelState::Traveling {
                    QuantumTravelState::Cooldown
                } else {
                    // the drive engages only in NAV, as in the game
                    self.nav = true;
                    QuantumTravelState::Traveling
                };
                self.qt_at = self.seq;
            }
            _ => {
                if !self.toggled.remove(action) {
                    self.toggled.insert(action.into());
                }
            }
        }
    }

    /// A long press on the helmet tile: into the hand, or from there on the head.
    pub fn hold_helmet(&mut self) {
        let held = self.helmet_held;
        (self.helmet, self.helmet_held) = (held, !held);
    }

    /// Like the real one: 2.5 s in the hand on the way between head and hip.
    pub fn helmet(&self) -> Helmet {
        match self.helmet {
            _ if self.helmet_held => Helmet::Hand,
            _ if self.helmet_at > 0 && self.seq - self.helmet_at < 50 => Helmet::Hand,
            true => Helmet::On,
            false => Helmet::Hip,
        }
    }

    /// Debug statistics, new ones once a second like in the game; in the server-crash scenario the server
    /// degrades over ~12 s, then goes silent.
    fn debug_info(&self, t: f32) -> GameDebugInfo {
        let t = t.floor();
        let wave = |period: f32| (t * std::f32::consts::TAU / period).sin() * 0.5 + 0.5;
        let fps = 58.0 + 8.0 * wave(11.0);
        let crash = (self.scenario == Scenario::ServerCrash).then(|| ((self.seq - self.scenario_at) as f32 * 0.05).floor());
        let server = match crash {
            // frozen: the server stopped reporting, so the last values repeat unchanged
            Some(c) if c > 12.0 => ServerPerformance { fps: 0.4, min_frame_time_ms: 1800.0, max_frame_time_ms: 2600.0, hitch_count: 1 },
            Some(c) => ServerPerformance {
                fps: (30.0 * (-c / 3.0).exp()).max(0.4),
                min_frame_time_ms: 30.0 + c * 150.0,
                max_frame_time_ms: 50.0 + c * 210.0,
                // more every second, but never more than the server still has frames
                hitch_count: (30.0 * (-c / 3.0).exp()).ceil().min(c) as u32,
            },
            None => ServerPerformance {
                fps: 28.0 + 3.0 * wave(17.0),
                min_frame_time_ms: 28.0 + 4.0 * wave(7.0),
                max_frame_time_ms: 45.0 + 15.0 * wave(13.0),
                hitch_count: (t % 20.0 == 10.0) as u32,
            },
        };
        let c = crash.unwrap_or(0.0);
        GameDebugInfo {
            fps,
            frame_time_ms: 1000.0 / fps,
            main_thread_ms: 11.0 + 2.0 * wave(5.0),
            render_thread_ms: 8.0 + 1.5 * wave(7.0),
            gpu_ms: Some(13.5 + 2.5 * wave(9.0)),
            vram: Some(VideoMemory { used_mb: 7400, budget_mb: 12000 }),
            network: Some(NetworkStats {
                ping_ms: (38.0 + 8.0 * wave(23.0) + c * 40.0).min(900.0),
                packet_loss_percent: ((c - 6.0) * 5.0).clamp(0.0, 40.0),
                bits_per_second_in: if c > 8.0 { 300 } else { (180_000.0 + 20_000.0 * wave(5.0)) as u32 },
                bits_per_second_out: 45_000,
            }),
            server: Some(server),
            universe_time_unix_ms: DEMO_EPOCH_MS + self.seq as i64 * 50,
            shard_id: Some("pub_euw1b_11218823_190".into()),
            shard_name: Some("EU Shard 190".into()),
        }
    }

    /// A new session takes over: the event of the situation comes once more. Without it a "Dead" from before
    /// was none for the session, which counts by the event.
    pub fn restart(&mut self) {
        self.last_scenario = None;
    }

    pub fn frame(&mut self) -> TelemetryStreamResponse {
        self.seq += 1;
        // the reactor needs 2.5 s to come up and 1 s to go down
        if let Some((at, on)) = self.power_switch {
            if self.seq - at >= if on { 50 } else { 20 } {
                self.power = [on; 4];
                self.power_switch = None;
            }
        }
        let t = self.seq as f32 * 0.05;
        let wave = |period: f32| (t * std::f32::consts::TAU / period).sin() * 0.5 + 0.5;
        let s = self.scenario;
        let space = s == Scenario::Space;

        // five seconds after a jump the drive is ready again; it stayed cooling down until the next one
        if self.qt == QuantumTravelState::Cooldown && self.seq - self.qt_at > 100 {
            self.qt = QuantumTravelState::Idle;
        }
        let mut events = vec![];
        if self.last_scenario != Some(s) {
            let kind = match s {
                Scenario::Dead => game_event::GameEventType::ActorDead,
                _ if self.last_scenario == Some(Scenario::Dead) => game_event::GameEventType::ActorRespawn,
                _ => game_event::GameEventType::ActorSpawn,
            };
            events.push(GameEvent { r#type: kind as i32 });
            self.last_scenario = Some(s);
            self.scenario_at = self.seq;
        }

        let seated = matches!(s, Scenario::Pilot | Scenario::Space | Scenario::Ground | Scenario::Hover | Scenario::Gunner | Scenario::Mining | Scenario::Salvage | Scenario::ServerCrash | Scenario::Attack | Scenario::Scan);
        let (role, mode) = match s {
            Scenario::Gunner => (ActorCrewRole::Gunner, Some(ActorOperatorMode::Turret)),
            Scenario::Mining => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Mining)),
            Scenario::Salvage => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Salvage)),
            Scenario::Scan => (ActorCrewRole::Pilot, Some(ActorOperatorMode::Scanning)),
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
                heart_rate: if s == Scenario::Eva { 130.0 } else { 72.0 } + 6.0 * wave(90.0),
                gravity: if s == Scenario::Eva { 0.0 } else { 0.98 },
                pressure: if s == Scenario::Eva { 0.0 } else { 1.0 },
                intoxication_level: 0,
            }),
            state: Some(ActorState {
                locomotion: loco as i32,
                crew_role: role as i32,
                seat_name: if seated { "Seat_Pilot".into() } else { String::new() },
                // a sale every minute, so the session shows earnings
                uec_balance: 1_284_310 + (self.seq / 1_200) as i64 * 9_000,
                operator_mode: mode.map(|m| m as i32),
                location: Some(ActorLocation {
                    hierarchy: ["Stanton", "Hurston", "Lorville"][..if space { 2 } else { 3 }].iter().map(|n| name(n)).collect(),
                    jurisdiction: Some(name("Hurston Dynamics")),
                    armistice_zone: s == Scenario::OnFoot,
                }),
                tracked_contract: Some(ActorContract {
                    revision: 1,
                    details: Some(ContractDetails {
                        // a cargo contract of the catalogue, so the page shows blueprints
                        contract_id: "44e71db6-73d6-4ca6-83b3-b83496306b63".into(),
                        title: "Cargo delivery to Everus Harbor".into(),
                        giver_name: "Covalex Shipping".into(),
                        current_objective: Some(ContractObjective { text: "Pick up cargo".into() }),
                        objectives_total: 3,
                        objectives_completed: 1,
                        // 20 minutes on the clock, starting over when they are up
                        ends_at_unix_ms: Some(DEMO_EPOCH_MS + (self.seq as i64 * 50 / 1_200_000 + 1) * 1_200_000),
                    }),
                }),
                crime_stat: 0,
                player_name: "Demo".into(),
            }),
            environment: Some(ActorEnvironment {
                external_temperature: if s == Scenario::Eva || space { -170.0 } else { 24.0 },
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
        let moving = |on: bool, at: u64, frames: u64| {
            if at > 0 && self.seq - at < frames {
                Some(if on { VehicleComponentDeploymentState::Deploying } else { VehicleComponentDeploymentState::Retracting } as i32)
            } else {
                deploy(on)
            }
        };
        let av = |on: bool| Some(Availability { enabled: true, active: on });
        let on = |action: &str, default: bool| default != self.toggled.contains(action);
        let ground = matches!(s, Scenario::Ground | Scenario::Hover);
        let spooled = self.nav_at == 0 || self.seq - self.nav_at >= 40;
        // in space there is no ground to stand on, whatever the gear does
        let landed = self.gear && !space && !ground && s != Scenario::Attack;
        // a missile every 12 s, which then hits
        let attack = (s == Scenario::Attack).then(|| (self.seq - self.scenario_at) as f32 * 0.05 % 12.0);
        let lamp = |from: f32, to: f32| ann(attack.is_some_and(|t| (from..to).contains(&t)) as u8 as f32);
        let dash = if self.nav && spooled && !ground && !landed { 650.0 } else { 0.0 };
        self.dash += (dash - self.dash).clamp(-7.0, 7.0);
        let speed = match (landed, ground) {
            (true, _) => 0.0,
            (_, true) => 14.0 + 20.0 * wave(20.0),
            _ => 180.0 + 120.0 * wave(20.0) + self.dash,
        };

        let vehicle = seated.then(|| VehicleFrame {
            state: Some(VehicleState {
                // the mining and salvage mode buttons go by the ship's name (`pages::fits`)
                name: shot("NAME").or_else(|| (!self.class.is_empty()).then(|| self.class.clone())).unwrap_or_else(|| match s {
                    Scenario::Ground => "Demo vehicle",
                    Scenario::Hover => "Demo bike",
                    Scenario::Mining | Scenario::Scan => "Demo Prospector",
                    Scenario::Salvage => "Demo Vulture",
                    _ => "Demo ship",
                }
                .into()),
                class_name: self.class.clone(),
                manufacturer: self.manufacturer.clone(),
                r#type: match s {
                    Scenario::Ground => VehicleType::Ground,
                    Scenario::Hover => VehicleType::Gravlev,
                    _ => VehicleType::Spaceship,
                } as i32,
                lights_enabled: self.lights,
                doors: Some(VehicleDoorState {
                    open_state: if self.doors_open { vehicle_door_state::DoorOpenState::Opened } else { vehicle_door_state::DoorOpenState::Closed } as i32,
                    lock_state: if on("v_toggle_all_doorlocks", false) { vehicle_door_state::DoorLockState::Locked } else { vehicle_door_state::DoorLockState::Unlocked } as i32,
                }),
                annunciators: (!ground).then(|| VehicleAnnunciator {
                    pwr: if self.power[0] { ann(0.0) } else { vehicle_annunciator::AnnunciatorState::Off as i32 },
                    wpn: ann(0.0),
                    thr: ann(0.0),
                    shld: ann(wave(17.0)),
                    cool: ann(0.0),
                    qdrv: ann(0.0),
                    radr: ann(0.0),
                    prox: ann(wave(11.0)),
                    hit: lamp(8.0, 9.0),
                    misl: lamp(1.0, 8.0),
                }),
                flight: Some(VehicleFlight {
                    state: Some(VehicleFlightState {
                        is_landed: landed,
                        // 3 s of moving gear (60 frames at 20 Hz) after each toggle, 2 s for VTOL
                        gear: moving(self.gear, self.gear_at, 60),
                        vtol: if ground { None } else { moving(self.vtol, self.vtol_at, 40) },
                        transformation: None,
                    }),
                    settings: (!ground).then(|| VehicleFlightSettings {
                        ifcs_coupled: av(self.coupled),
                        ifcs_esp: av(self.esp),
                        ifcs_g_safe: av(self.gsafe),
                        ifcs_speed_limiter: av(on("v_ifcs_speed_limiter_toggle", true)),
                        ifcs_proximity_assist: av(on("v_ifcs_proximity_assist_toggle", true)),
                        ifcs_stability: av(on("v_ifcs_stability_toggle", true)),
                        ifcs_core: av(on("v_ifcs_core_toggle", true)),
                        ifcs_gravity_compensation: av(on("v_ifcs_gravity_compensation_toggle", true)),
                        ifcs_wind_compensation: av(on("v_ifcs_wind_compensation_toggle", true)),
                        ifcs_command_behaviour: av(on("v_ifcs_command_toggle", false)),
                        ifcs_cruise_mode: av(false),
                        advanced_hud_enabled_scm: on("v_flight_advanced_hud_toggle", true),
                        flight_light_amplification: on("v_light_amplification_toggle", false),
                        ..Default::default()
                    }),
                    instruments: Some(VehicleFlightInstruments {
                        speed,
                        // burns down in ten minutes, then the tank is full again
                        // a ship switched off reports 0 hydrogen and no quantum fuel (seen in 5.0.4)
                        hydrogen_fuel: if self.power[0] { 0.95 - 0.4 * (t / 600.0).fract() } else { 0.0 },
                        quantum_fuel: (!ground && self.power[0]).then_some(0.73),
                        g_meter: gauge(1.0 + 2.0 * wave(5.0), 4.2),
                        boost: Some(VehicleThrusterBoost { engaged: false, output: 0.0, reserves: 0.4 + 0.6 * wave(15.0), critical: false }),
                        // as the game sends it far from any planet (seen in 5.0.4)
                        altitude: (!space).then_some(1200.0 + 800.0 * wave(30.0)),
                        radar_altitude: if space { f32::MAX } else { 900.0 + 800.0 * wave(30.0) },
                        vertical_speed_indicator: 40.0 * (wave(30.0) - 0.5),
                        atmospheric_density: if space { 0.0 } else { 1.1 },
                        heading: (t * 6.0) % 360.0,
                    }),
                }),
                power: Some(VehiclePowerState {
                    powerplants: self.power[0],
                    engines: self.power[1],
                    weapons: self.power[2],
                    coolers: self.power[0],
                    life_support: self.power[0],
                    // no ship in the game has a gravity generator yet (5.0.4): the demo shows what players see
                    gravity_generators: false,
                    sensors: self.power[0],
                    shield_generators: self.power[3],
                    shield_emitters: self.power[3],
                }),
                shields: (!ground).then(|| {
                    // on the way to NAV they run out within 2 s, and come back as fast
                    let way = if self.nav_at == 0 { 1.0 } else { ((self.seq - self.nav_at) as f32 / 40.0).min(1.0) };
                    let up = if self.nav { 1.0 - way } else { way };
                    // Front, Back, Left, Right; front takes hits in the demo
                    let on = if self.power[3] { up } else { 0.0 };
                    let faces = vec![0.15 + 0.8 * wave(9.0), 0.95, 0.7 + 0.25 * wave(13.0), 0.85] .into_iter().map(|x| x * on).collect::<Vec<f32>>();
                    VehicleShields { level: faces.iter().sum::<f32>() / 4.0, faces }
                }),
                health: Some(0.91),
                master_mode: (!ground).then(|| VehicleMasterModeState {
                    mode: if self.nav { VehicleMasterMode::Navigation } else { VehicleMasterMode::Scm } as i32,
                    spooled,
                }),
                quantum_travel: (!ground).then(|| VehicleQuantumTravel {
                    state: self.qt as i32,
                    // 6 s to spool up in NAV; it starts while the shields run out
                    spool_ratio: if self.nav && self.nav_at > 0 { ((self.seq - self.nav_at) as f32 / 120.0 - 0.25).clamp(0.0, 1.0) } else { 1.0 },
                    calibration_ratio: 1.0,
                    destination: Some(name("ArcCorp")),
                    // a 60 s jump over 32 Gm, repeating, so the widgets can derive a speed
                    eta_seconds: Some(60.0 * (1.0 - (t / 60.0).fract())),
                    remaining_distance_m: Some(3.2e10 * (1.0 - (t / 60.0).fract()) as f64),
                }),
            }),
        });

        let weapons = matches!(s, Scenario::Pilot | Scenario::Gunner | Scenario::Attack).then(|| WeaponsFrame {
            settings: Some(WeaponsSettings {
                gimbals_locked: self.gimbals,
                staggered_fire: on("v_weapon_staggered_fire_toggle", true),
                precision_lines: on("v_weapon_pip_prec_line_toggle", false),
                use_lag_pips: on("v_weapon_pip_toggle_lead_lag", false),
                use_fading_pips: on("v_weapon_pip_fade_toggle", false),
                magnified_ui: on("v_weapon_ui_scale_toggle", false),
                ..Default::default()
            }),
            preset_index: 0,
            preset_name: "All weapons".into(),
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
            header: Some(FrameHeader { sequence: self.seq, game_time_unix_ms: DEMO_EPOCH_MS + self.seq as i64 * 50 }),
            vehicle,
            weapons,
            events: (!events.is_empty()).then_some(EventsFrame { events }),
            actor: Some(actor),
            force_feedback: None,
            turret: (s == Scenario::Gunner).then_some(TurretFrame { light_amplification: on("v_light_amplification_toggle", false) }),
            game: Some(GameFrame { state: GameState::InGame as i32, menu_open: false, game_mode: "SC_Default".into(), debug: Some(self.debug_info(t)) }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{context, Context};

    #[test]
    fn a_new_session_finds_the_demo_as_it_is() {
        use game_event::GameEventType::ActorDead;
        let mut sim = Sim::new();
        sim.scenario = Scenario::Dead;
        let dies = |sim: &mut Sim| sim.frame().events.iter().flat_map(|e| &e.events).any(|e| e.r#type() == ActorDead);
        assert!(dies(&mut sim) && !dies(&mut sim), "told once");
        // a session counts by the event: the next one gets it again, or the dead player would be up for it
        sim.restart();
        assert!(dies(&mut sim));

        // the quantum drive cools down after a jump and is ready again
        sim.scenario = Scenario::Space;
        let drive = |sim: &mut Sim| crate::pages::veh(&sim.frame()).and_then(|v| v.quantum_travel.as_ref()).map(|q| q.state());
        (0..2).for_each(|_| sim.apply("v_toggle_qdrive_engagement"));
        assert_eq!(drive(&mut sim), Some(QuantumTravelState::Cooldown));
        (0..110).for_each(|_| drop(sim.frame()));
        assert_eq!(drive(&mut sim), Some(QuantumTravelState::Idle));
    }

    #[test]
    fn a_tap_hangs_the_helmet_on_the_hip_and_a_long_press_keeps_it_in_the_hand() {
        let mut sim = Sim::new();
        let after = |sim: &mut Sim, press: fn(&mut Sim)| {
            press(sim);
            // the way between head and hip is over
            (0..60).for_each(|_| drop(sim.frame()));
            sim.helmet()
        };
        let tap: fn(&mut Sim) = |s| s.apply(crate::pages::HELMET);
        let hold: fn(&mut Sim) = |s| s.hold_helmet();
        assert_eq!([tap, tap, hold, hold, hold, tap].map(|p| after(&mut sim, p)), [Helmet::Hip, Helmet::On, Helmet::Hand, Helmet::On, Helmet::Hand, Helmet::On]);
    }

    #[test]
    fn reactor_comes_up_after_flight_ready() {
        let power = |f: &TelemetryStreamResponse| f.vehicle.as_ref().unwrap().state.as_ref().unwrap().power.unwrap().powerplants;
        let mut sim = Sim::new();
        sim.scenario = Scenario::Pilot;
        sim.apply("v_power_set_off");
        for _ in 0..25 {
            sim.frame();
        }
        assert!(!power(&sim.frame()));
        sim.apply("v_flightready");
        assert!(!power(&sim.frame()));
        for _ in 0..50 {
            sim.frame();
        }
        assert!(power(&sim.frame()));
    }

    #[test]
    fn every_toggle_tile_flips() {
        use crate::pages::{tiles, Kind, PageId};
        let mut sim = Sim::new();
        sim.scenario = Scenario::Pilot;
        for page in [PageId::Pilot, PageId::Ship, PageId::Weapons, PageId::Ifcs] {
            for t in tiles(page) {
                let (Kind::Flag(read), Some(action)) = (t.kind, t.action) else { continue };
                let before = read(&sim.frame());
                assert!(before.is_some(), "{action} has no value");
                sim.apply(action);
                assert_ne!(read(&sim.frame()), before, "{action}");
            }
        }
    }

    #[test]
    fn gear_passes_through_retracting() {
        let gear = |f: &TelemetryStreamResponse| {
            f.vehicle.as_ref().unwrap().state.as_ref().unwrap().flight.as_ref().unwrap().state.as_ref().unwrap().gear
        };
        let mut sim = Sim::new();
        sim.scenario = Scenario::Pilot;
        sim.frame();
        sim.apply("v_toggle_landing_system");
        assert_eq!(gear(&sim.frame()), Some(VehicleComponentDeploymentState::Retracting as i32));
        for _ in 0..60 {
            sim.frame();
        }
        assert_eq!(gear(&sim.frame()), Some(VehicleComponentDeploymentState::Retracted as i32));
        // VTOL has a state of its own; a ground vehicle has none
        let vtol = |f: TelemetryStreamResponse| crate::pages::vtol(&f.into());
        assert_eq!(vtol(sim.frame()), Some(false));
        sim.apply("v_vtol_toggle");
        assert_eq!(vtol(sim.frame()), Some(true), "on its way");
        sim.scenario = Scenario::Ground;
        assert_eq!(vtol(sim.frame()), None);
    }

    #[test]
    fn nav_mode_flies_faster() {
        let mut sim = Sim::new();
        sim.scenario = Scenario::Pilot;
        let mut speed_after = |action: &str| {
            sim.apply(action);
            let frame = (0..200).map(|_| sim.frame()).last().unwrap();
            frame.vehicle.unwrap().state.unwrap().flight.unwrap().instruments.unwrap().speed
        };
        assert!(speed_after("v_toggle_landing_system") < 400.0);
        assert!(speed_after("v_master_mode_cycle") > 800.0);
        assert!(speed_after("v_master_mode_cycle") < 400.0);
    }

    #[test]
    fn scenarios_map_to_their_context() {
        let mut sim = Sim::new();
        for (s, want) in [
            (Scenario::OnFoot, Context::OnFoot),
            (Scenario::Eva, Context::Eva),
            (Scenario::Pilot, Context::Pilot),
            (Scenario::Space, Context::Pilot),
            (Scenario::Ground, Context::Driver),
            (Scenario::Hover, Context::Driver),
            (Scenario::Gunner, Context::Gunner),
        ] {
            sim.scenario = s;
            let frame = sim.frame();
            assert_eq!(context(Some(&frame)), want, "{s:?}");
            assert_eq!(crate::pages::in_space(&frame), s == Scenario::Space, "{s:?}");
        }
        // in quantum travel the height readings are stale, even with a planet's values in the frame
        sim.scenario = Scenario::Pilot;
        sim.qt = QuantumTravelState::Traveling;
        assert!(crate::pages::in_space(&sim.frame()));
    }
}
