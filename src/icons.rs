//! Official Star Citizen UI icons (CIG asset licence, see assets/icons/LICENSE.md) and our own
//! emote, helmet, visor, salvage, door, lock and port icons (assets/emotes/, assets/helmet/, assets/visor/, assets/salvage/, assets/doors/, assets/lock/, assets/ports/), all white SVGs that the tiles tint in the theme colour.

use eframe::egui::{include_image, ImageSource};

use crate::context::Frame;
use crate::pages::{self, actor, Tile};
use crate::stats::Helmet;

macro_rules! icon {
    ($name:literal) => {
        include_image!(concat!("../assets/icons/", $name, ".svg"))
    };
}

/// Our own drawings: the game's set has three emote icons for thirty emotes.
macro_rules! emote {
    ($name:literal) => {
        include_image!(concat!("../assets/emotes/", $name, ".svg"))
    };
}

/// Our own drawings: the game's set has none for the salvage heads and their focus modes.
macro_rules! salvage {
    ($name:literal) => {
        include_image!(concat!("../assets/salvage/", $name, ".svg"))
    };
}

/// A padlock's body and its open shackle.
pub fn lock() -> (ImageSource<'static>, ImageSource<'static>) {
    (include_image!("../assets/lock/door.svg"), include_image!("../assets/lock/shackle.svg"))
}

/// A ship from above and what hangs on it left and right, all in place. "Ports" are the places for weapons
/// and components: unlocked, they can be taken off.
pub fn ports() -> [ImageSource<'static>; 3] {
    [include_image!("../assets/ports/ship.svg"), include_image!("../assets/ports/left.svg"), include_image!("../assets/ports/right.svg")]
}

/// The lamp as an outline, and the same one filled.
pub fn lamp() -> (ImageSource<'static>, ImageSource<'static>) {
    (icon!("lights_off"), icon!("lights_on"))
}

/// The doors in three layers (frame, left and right leaf, closed), so the leaves can slide apart.
pub fn doors() -> [ImageSource<'static>; 3] {
    [include_image!("../assets/doors/frame.svg"), include_image!("../assets/doors/left.svg"), include_image!("../assets/doors/right.svg")]
}

/// The landing gear icon in two layers (wheel, arrow pointing down), so the arrow alone can turn.
pub fn landing_gear() -> (ImageSource<'static>, ImageSource<'static>) {
    (icon!("landing_wheel"), icon!("landing_arrow"))
}

/// A marine like the one of the emotes, standing, from the front: outlines, and the glass of the visor.
pub fn body() -> (ImageSource<'static>, ImageSource<'static>) {
    (include_image!("../assets/body/lines.svg"), include_image!("../assets/body/visor.svg"))
}

/// Generic ship silhouette (the licensed set has no per-ship images), or our own for ships that mine or salvage.
pub fn ship(industrial: bool) -> ImageSource<'static> {
    if industrial { include_image!("../assets/ships/industrial.svg") } else { icon!("ship") }
}

pub fn helmet() -> ImageSource<'static> {
    icon!("toggleEquipHelmet")
}

/// The marine of the emotes and where his helmet is: the only bright part of the picture.
fn helmet_at(place: Helmet) -> ImageSource<'static> {
    match place {
        Helmet::On => include_image!("../assets/helmet/on.svg"),
        Helmet::Hand => include_image!("../assets/helmet/hand.svg"),
        Helmet::Hip => include_image!("../assets/helmet/hip.svg"),
        Helmet::Off => include_image!("../assets/helmet/off.svg"),
    }
}

/// How many pictures the way of the hand over the visor has.
pub const WIPES: usize = 11;

/// A glove wipes the visor of a helmet: 0 at rest, the last one at the far side of the glass. Whole pictures and
/// not layers, because the dark rim around the fingers is a gap in the helmet behind them.
pub fn wipe(step: usize) -> ImageSource<'static> {
    macro_rules! pictures {
        ($($n:literal)*) => {
            match step {
                $($n => include_image!(concat!("../assets/visor/wipe_", $n, ".svg")),)*
                _ => wipe(WIPES - 1),
            }
        };
    }
    pictures!(0 1 2 3 4 5 6 7 8 9 10)
}

/// Groups of the blueprints; the game's set has no icons for them, so they borrow the nearest.
pub fn blueprint(group: &str) -> ImageSource<'static> {
    match group {
        "guns" => icon!("v_set_guns_mode"),
        "gimbal" => icon!("v_weapon_gimbals_state_toggle"),
        "power" => icon!("v_power_toggle"),
        "mining" => icon!("v_set_mining_mode"),
        _ => icon!("consumable"),
    }
}

/// Quantum drive, marks the speedometer during quantum travel.
pub fn quantum() -> ImageSource<'static> {
    icon!("v_toggle_qdrive_engagement")
}

/// Icon for a tile's current action, or for its label when it has none.
pub fn for_tile(t: &Tile, action: Option<&str>, f: &Frame) -> Option<ImageSource<'static>> {
    let key = action.unwrap_or(t.label);
    Some(match key {
        "v_toggle_landing_system" => icon!("v_toggle_landing_system"),
        "v_master_mode_cycle" => icon!("v_master_mode_cycle"),
        "v_operator_mode_cycle_forward" => icon!("v_operator_mode_cycle_forward"),
        "v_invoke_ping" => icon!("v_invoke_ping"),
        "v_toggle_qdrive_engagement" => icon!("v_toggle_qdrive_engagement"),
        "v_lights" => icon!("v_lights"),
        "v_vtol_toggle" => icon!("v_vtol_toggle"),
        "v_flightready" => icon!("v_flightready"),
        "v_atc_request" => icon!("v_atc_request"),
        "v_toggle_docking_request" => icon!("v_toggle_docking_request"),
        "v_target_hail" => icon!("v_target_hail"),
        "v_toggle_all_doors" => icon!("v_toggle_all_doors"),
        "v_power_toggle" | "v_power_set_off" => icon!("v_power_toggle"),
        "v_toggle_all_doorlocks" => lock().0,
        "v_toggle_all_portlocks" => {
            let [ship, ..] = ports();
            ship
        }
        "v_light_amplification_toggle" => icon!("v_light_amplification_toggle"),
        "v_weapon_gimbals_state_toggle" => icon!("v_weapon_gimbals_state_toggle"),
        "v_weapon_staggered_fire_toggle" => icon!("v_weapon_staggered_fire_toggle"),
        "v_weapon_pip_prec_line_toggle" => icon!("v_weapon_pip_prec_line_toggle"),
        "v_weapon_pip_toggle_lead_lag" => icon!("v_weapon_pip_toggle_lead_lag"),
        "v_weapon_pip_fade_toggle" => icon!("v_weapon_pip_fade_toggle"),
        "v_weapon_ui_scale_toggle" => icon!("v_weapon_ui_scale_toggle"),
        "v_set_guns_mode" => icon!("v_set_guns_mode"),
        "v_ifcs_vector_decoupling_toggle" => icon!("v_ifcs_vector_decoupling_toggle"),
        "v_ifcs_toggle_esp" => icon!("v_ifcs_toggle_esp"),
        "v_ifcs_toggle_gforce_safety" => icon!("v_ifcs_toggle_gforce_safety"),
        "v_ifcs_speed_limiter_toggle" => icon!("v_ifcs_speed_limiter_toggle"),
        "v_ifcs_proximity_assist_toggle" => icon!("v_ifcs_proximity_assist_toggle"),
        "v_ifcs_stability_toggle" => icon!("v_ifcs_stability_toggle"),
        "v_ifcs_core_toggle" => icon!("v_ifcs_core_toggle"),
        "v_ifcs_gravity_compensation_toggle" => icon!("v_ifcs_gravity_compensation_toggle"),
        "v_ifcs_wind_compensation_toggle" => icon!("v_ifcs_wind_compensation_toggle"),
        "v_ifcs_command_toggle" => icon!("v_ifcs_command_toggle"),
        "v_flight_advanced_hud_toggle" => icon!("v_flight_advanced_hud_toggle"),
        "v_ifcs_speed_limiter_up" => icon!("v_ifcs_speed_limiter_up"),
        "v_ifcs_speed_limiter_down" => icon!("v_ifcs_speed_limiter_down"),
        "v_ifcs_reset_gmeter_max" | "v_salvage_reset_gimbal" | "v_salvage_cycle_modifiers_focused" => icon!("reset"),
        "mobiglas" => icon!("mobiglas"),
        "v_starmap" => icon!("v_starmap"),
        "toggle_flashlight" => icon!("toggle_flashlight"),
        pages::HELMET => pages::helmet().map_or_else(helmet, helmet_at),
        pages::VISOR => wipe(0),
        "v_set_mining_mode" => icon!("v_set_mining_mode"),
        "v_toggle_mining_laser_type" => icon!("v_toggle_mining_laser_type"),
        "v_mining_use_consumable1" | "v_mining_use_consumable2" | "v_mining_use_consumable3" => icon!("consumable"),
        "v_mining_use_permanent_modifier" => icon!("v_mining_use_permanent_modifier"),
        "v_jettison_volatile_cargo" => icon!("v_jettison_volatile_cargo"),
        "v_set_salvage_mode" => icon!("v_set_salvage_mode"),
        "v_salvage_toggle_gimbal_mode" => icon!("v_salvage_toggle_gimbal_mode"),
        "v_salvage_increase_beam_spacing" | "v_salvage_decrease_beam_spacing" => icon!("beam_spacing"),
        "v_salvage_toggle_beam_spacing_axis" => icon!("v_salvage_toggle_beam_spacing_axis"),
        "v_salvage_focus_all_heads" => salvage!("heads_all"),
        "v_salvage_focus_left" => salvage!("heads_left"),
        "v_salvage_focus_right" => salvage!("heads_right"),
        "v_salvage_focus_fracture" => salvage!("fracture"),
        "v_salvage_focus_disintegrate" => salvage!("disintegrate"),
        "v_set_scan_mode" => icon!("v_set_scan_mode"),
        "v_scanning_trigger_scan" => icon!("v_scanning_trigger_scan"),
        "v_inc_scan_focus_level" | "v_dec_scan_focus_level" => icon!("scan_focus"),
        "emote_wave" => emote!("emote_wave"),
        "emote_greet" => emote!("emote_greet"),
        "emote_salute" => emote!("emote_salute"),
        "emote_agree" => emote!("emote_agree"),
        "emote_disagree" => emote!("emote_disagree"),
        "emote_clap" => emote!("emote_clap"),
        "emote_cheer" => emote!("emote_cheer"),
        "emote_laugh" => emote!("emote_laugh"),
        "emote_point" => emote!("emote_point"),
        "emote_come" => emote!("emote_come"),
        "emote_wait" => emote!("emote_wait"),
        "emote_sit" => emote!("emote_sit"),
        "emote_atease" => emote!("emote_atease"),
        "emote_attention" => emote!("emote_attention"),
        "emote_whistle" => emote!("emote_whistle"),
        "emote_flex" => emote!("emote_flex"),
        "emote_angry" => emote!("emote_angry"),
        "emote_blah" => emote!("emote_blah"),
        "emote_bored" => emote!("emote_bored"),
        "emote_burp" => emote!("emote_burp"),
        "emote_chicken" => emote!("emote_chicken"),
        "emote_cry" => emote!("emote_cry"),
        "emote_failure" => emote!("emote_failure"),
        "emote_flirt" => emote!("emote_flirt"),
        "emote_gasp" => emote!("emote_gasp"),
        "emote_gloat" => emote!("emote_gloat"),
        "emote_launch" => emote!("emote_launch"),
        "emote_rude" => emote!("emote_rude"),
        "emote_smell" => emote!("emote_smell"),
        "emote_threaten" => emote!("emote_threaten"),
        // read-only tiles, keyed by their label
        "Body" => icon!("temperature"),
        "Radiation" => icon!("radiation"),
        "Location" | "Destination" => icon!("location"),
        // the HUD's shield with one star per CrimeStat level, a tick when clean
        "CrimeStat" => match actor(f).and_then(|a| a.state.as_ref()).map_or(0, |s| s.crime_stat) {
            0 => icon!("crimestat_0"),
            1 => icon!("crimestat_1"),
            2 => icon!("crimestat_2"),
            3 => icon!("crimestat_3"),
            4 => icon!("crimestat_4"),
            _ => icon!("crimestat_5"),
        },
        "Breathable" => icon!("oxygen"),
        "Gravity" => icon!("gravity"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_action_with_an_icon_file_resolves() {
        // Spot checks: a toggle, a button and a label-keyed tile; every emote has its own icon.
        use crate::pages::{tiles, PageId};
        let all: Vec<Tile> = [PageId::Pilot, PageId::Social, PageId::SelfPage].into_iter().flat_map(tiles).collect();
        for key in ["v_toggle_landing_system", "v_invoke_ping"] {
            let t = all.iter().find(|t| t.action == Some(key)).expect(key);
            assert!(for_tile(t, t.action, &Frame::default()).is_some(), "{key}");
        }
        let mut seen = std::collections::HashSet::new();
        for t in tiles(PageId::Social) {
            match for_tile(&t, t.action, &Frame::default()) {
                Some(ImageSource::Bytes { uri, .. }) => assert!(seen.insert(uri.to_string()), "{} shares an icon", t.label),
                _ => panic!("{} has no icon", t.label),
            }
        }
        for t in tiles(PageId::Salvage) {
            assert!(for_tile(&t, t.action, &Frame::default()).is_some(), "{} has no icon", t.label);
        }
        let body = all.iter().find(|t| t.label == "Body").unwrap();
        assert!(for_tile(body, None, &Frame::default()).is_some());
    }

    #[test]
    fn crimestat_picks_stars() {
        use crate::proto::v1::{ActorFrame, ActorState};
        let tile = crate::pages::tiles(crate::pages::PageId::SelfPage).into_iter().find(|t| t.label == "CrimeStat").unwrap();
        let level = |n| Frame { actor: Some(ActorFrame { state: Some(ActorState { crime_stat: n, ..Default::default() }), ..Default::default() }), ..Default::default() };
        let uri = |n| match for_tile(&tile, None, &level(n)) { Some(ImageSource::Bytes { uri, .. }) => uri.to_string(), _ => panic!() };
        assert!(uri(0).ends_with("crimestat_0.svg"));
        assert!(uri(3).ends_with("crimestat_3.svg"));
        assert!(uri(7).ends_with("crimestat_5.svg"));
    }
}
