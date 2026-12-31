//! Turns one telemetry frame into "what is the player doing" and the pages that fit.

use crate::proto::v1::{
    ActorCrewRole, ActorLocomotionState, ActorOperatorMode, GameState, TelemetryStreamResponse,
};

use crate::pages::PageId;

pub type Frame = TelemetryStreamResponse;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Context {
    Offline,
    Menu,
    OnFoot,
    Eva,
    Pilot,
    Driver,
    Gunner,
    Crew,
}

impl Context {
    pub fn label(self) -> &'static str {
        match self {
            Context::Offline => "Offline",
            Context::Menu => "Menu",
            Context::OnFoot => "On foot",
            Context::Eva => "EVA",
            Context::Pilot => "Pilot",
            Context::Driver => "Driver",
            Context::Gunner => "Gunner",
            Context::Crew => "Crew",
        }
    }
}

pub fn context(frame: Option<&Frame>) -> Context {
    let Some(frame) = frame else {
        return Context::Offline;
    };
    let in_game = frame.game.as_ref().map(|g| g.state()) == Some(GameState::InGame);
    let Some(state) = frame.actor.as_ref().and_then(|a| a.state.as_ref()) else {
        return Context::Menu;
    };
    if !in_game {
        return Context::Menu;
    }
    match state.locomotion() {
        ActorLocomotionState::Eva => Context::Eva,
        ActorLocomotionState::Seated => {
            if frame.turret.is_some() || state.crew_role() == ActorCrewRole::Gunner {
                Context::Gunner
            } else if state.crew_role() == ActorCrewRole::Pilot {
                if crate::pages::ground(frame) { Context::Driver } else { Context::Pilot }
            } else if state.crew_role() == ActorCrewRole::Crew {
                Context::Crew
            } else {
                // Sitting down: the role arrives a few frames after SEATED; don't flash CREW.
                Context::OnFoot
            }
        }
        _ => Context::OnFoot,
    }
}

/// Pages for the frame, the one to show first at the front.
pub fn pages(frame: Option<&Frame>) -> Vec<PageId> {
    use PageId::*;
    let context = context(frame);
    let mut pages = match context {
        Context::Offline | Context::Menu => vec![Status],
        Context::OnFoot | Context::Eva => vec![SelfPage, Social, Log, Blueprints],
        // the blueprints follow into every seat; the player may keep them on foot (`Prefs::foot_only`)
        Context::Pilot => vec![Pilot, Ship, Weapons, Ifcs, Blueprints],
        Context::Driver => vec![Drive, Ship, Blueprints],
        Context::Gunner => vec![Weapons, Ship, Blueprints],
        Context::Crew => vec![Ship, Blueprints],
    };
    // While the player sits down or gets up (no role yet) the game reports MINING, even in a ship that cannot mine.
    let seated = matches!(context, Context::Pilot | Context::Driver | Context::Gunner | Context::Crew);
    let mode = frame
        .filter(|_| seated)
        .and_then(|f| f.actor.as_ref())
        .and_then(|a| a.state.as_ref())
        .and_then(|s| s.operator_mode.is_some().then(|| s.operator_mode()));
    let mode_page = match mode {
        Some(ActorOperatorMode::Mining) => Some(Mining),
        Some(ActorOperatorMode::Salvage) => Some(Salvage),
        Some(ActorOperatorMode::Scanning) => Some(Scanning),
        _ => None,
    };
    if let Some(page) = mode_page {
        pages.retain(|p| *p != page);
        pages.insert(0, page);
    }
    // a tracked contract adds its page behind the others, in every seat; on foot it also lists the
    // contracts worth taking, so it is always there
    let tracked = frame.and_then(|f| f.actor.as_ref()?.state.as_ref()?.tracked_contract.as_ref()).is_some();
    if (tracked || !seated) && pages != [Status] {
        pages.push(Mission);
    }
    pages
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::proto::v1::{
        ActorFrame, ActorState, GameFrame, TurretFrame, VehicleFrame, VehicleState, VehicleType,
    };

    pub fn frame(
        loco: ActorLocomotionState,
        role: ActorCrewRole,
        vehicle: Option<VehicleType>,
    ) -> Frame {
        Frame {
            game: Some(GameFrame {
                state: GameState::InGame as i32,
                ..Default::default()
            }),
            actor: Some(ActorFrame {
                state: Some(ActorState {
                    locomotion: loco as i32,
                    crew_role: role as i32,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            vehicle: vehicle.map(|t| VehicleFrame {
                state: Some(VehicleState {
                    r#type: t as i32,
                    ..Default::default()
                }),
            }),
            ..Default::default()
        }
    }

    use ActorCrewRole as R;
    use ActorLocomotionState as L;
    use PageId::*;

    const ON_FOOT: [PageId; 5] = [SelfPage, Social, Log, Blueprints, Mission];

    #[test]
    fn no_frame_or_menu_shows_status() {
        assert_eq!(pages(None), vec![Status]);
        let mut f = frame(L::OnFoot, R::Unspecified, None);
        f.game.as_mut().unwrap().state = GameState::Loading as i32;
        assert_eq!(pages(Some(&f)), vec![Status]);
        f.game.as_mut().unwrap().state = GameState::InGame as i32;
        f.actor = None;
        assert_eq!(pages(Some(&f)), vec![Status]);
    }

    #[test]
    fn each_seat_gets_its_pages() {
        let cases = [
            (frame(L::OnFoot, R::Unspecified, None), ON_FOOT.to_vec()),
            (frame(L::Eva, R::Unspecified, None), ON_FOOT.to_vec()),
            (
                frame(L::Seated, R::Pilot, Some(VehicleType::Spaceship)),
                vec![Pilot, Ship, Weapons, Ifcs, Blueprints],
            ),
            (frame(L::Seated, R::Pilot, Some(VehicleType::Ground)), vec![Drive, Ship, Blueprints]),
            (frame(L::Seated, R::Gunner, Some(VehicleType::Spaceship)), vec![Weapons, Ship, Blueprints]),
            (frame(L::Seated, R::Crew, Some(VehicleType::Spaceship)), vec![Ship, Blueprints]),
            // Role not reported yet while sitting down: stay on foot.
            (frame(L::Seated, R::Unspecified, Some(VehicleType::Spaceship)), ON_FOOT.to_vec()),
        ];
        for (f, want) in cases {
            assert_eq!(pages(Some(&f)), want, "{:?}", context(Some(&f)));
        }
    }

    #[test]
    fn a_ground_vehicle_is_no_ship() {
        let title = |role, kind| Ship.title(Some(&frame(L::Seated, role, Some(kind))));
        assert_eq!(title(R::Pilot, VehicleType::Spaceship), "Ship");
        for role in [R::Pilot, R::Gunner, R::Crew] {
            for kind in [VehicleType::Ground, VehicleType::Gravlev, VehicleType::Boat] {
                assert_eq!(title(role, kind), "Vehicle");
            }
        }
    }

    #[test]
    fn turret_frame_means_gunner() {
        let mut f = frame(L::Seated, R::Crew, Some(VehicleType::Spaceship));
        f.turret = Some(TurretFrame::default());
        assert_eq!(context(Some(&f)), Context::Gunner);
    }

    #[test]
    fn operator_mode_moves_its_page_to_the_front() {
        let mut f = frame(L::Seated, R::Pilot, Some(VehicleType::Spaceship));
        let state = f.actor.as_mut().unwrap().state.as_mut().unwrap();
        state.operator_mode = Some(ActorOperatorMode::Mining as i32);
        assert_eq!(pages(Some(&f)), vec![Mining, Pilot, Ship, Weapons, Ifcs, Blueprints]);
        let state = f.actor.as_mut().unwrap().state.as_mut().unwrap();
        state.operator_mode = Some(ActorOperatorMode::Flight as i32);
        assert_eq!(pages(Some(&f))[0], Pilot);
    }

    #[test]
    fn mining_reported_while_sitting_down_is_ignored() {
        // Seen in the game (5.0.4, C8R Pisces): about 6 s without role and vehicle, both ways.
        let mut f = frame(L::Seated, R::Unspecified, None);
        f.actor.as_mut().unwrap().state.as_mut().unwrap().operator_mode = Some(ActorOperatorMode::Mining as i32);
        assert_eq!(pages(Some(&f)), ON_FOOT);
    }

    #[test]
    fn tracked_contract_adds_the_mission_page() {
        let mut f = frame(L::Seated, R::Crew, Some(VehicleType::Spaceship));
        f.actor.as_mut().unwrap().state.as_mut().unwrap().tracked_contract = Some(Default::default());
        assert_eq!(pages(Some(&f)), vec![Ship, Blueprints, Mission]);
        // not in the menu
        f.game.as_mut().unwrap().state = GameState::Loading as i32;
        assert_eq!(pages(Some(&f)), vec![Status]);
    }
}
