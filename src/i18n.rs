//! UI language. Texts are written in German in the code; `tr` gives the English text unless
//! German is selected. Unknown texts (names from the game) pass through unchanged.

use std::sync::atomic::{AtomicBool, Ordering};

static GERMAN: AtomicBool = AtomicBool::new(false);

pub fn set_german(on: bool) {
    GERMAN.store(on, Ordering::Relaxed);
}

pub fn is_german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}

pub fn tr(de: &str) -> &str {
    if is_german() {
        return de;
    }
    english(de).unwrap_or(de)
}

fn english(de: &str) -> Option<&'static str> {
    Some(match de {
        // pages and situations
        "SOZIAL" => "SOCIAL",
        "FAHRT" => "DRIVE",
        "SCHIFF" => "SHIP",
        "WAFFEN" => "WEAPONS",
        "MENÜ" => "MENU",
        "ZU FUSS" => "ON FOOT",
        "FAHRER" => "DRIVER",
        "SCHÜTZE" => "GUNNER",
        // values
        "AN" => "ON",
        "AUS" => "OFF",
        "FÄHRT AUS" => "DEPLOYING",
        "FÄHRT EIN" => "RETRACTING",
        "Ausschalten" => "Power off",
        "ZÜNDUNG …" => "STARTING …",
        "FÄHRT HERUNTER …" => "SHUTTING DOWN …",
        "FLUG" => "FLIGHT",
        "KAMPF" => "COMBAT",
        "RAKETEN" => "MISSILES",
        "TANKEN" => "REFUEL",
        "BEREIT" => "READY",
        "AUSRICHTEN" => "ALIGNING",
        "SPRUNG" => "TRAVELLING",
        "KAL" => "CAL",
        "HÜLLE" => "HULL",
        "GESUNDHEIT" => "HEALTH",
        "DURST" => "THIRST",
        "REAKTOR" => "REACTOR",
        "ANTRIEB" => "ENGINES",
        "KÜHLER" => "COOLERS",
        "LEBEN" => "LIFE",
        "SCHILD-G" => "SHIELD-G",
        "O" => "E",
        // tiles
        "Schilde" => "Shields",
        "Flug" => "Flight",
        "Fahrt" => "Drive",
        "Kurs" => "Heading",
        "Treibstoff" => "Fuel",
        "Warnungen" => "Warnings",
        "Hülle" => "Hull",
        "Fahrwerk" => "Landing gear",
        "Modus" => "Mode",
        "Licht" => "Lights",
        "Fahrzeug" => "Vehicle",
        "Energie" => "Power",
        "Triebwerke" => "Thrusters",
        "Waffen" => "Weapons",
        "Türen" => "Doors",
        "Türen offen" => "Doors open",
        "Türen zu" => "Doors locked",
        "Ports sperren" => "Lock ports",
        "Restlicht" => "Night vision",
        "Gimbal fix" => "Gimbal lock",
        "Gestaffelt" => "Staggered",
        "Präz.-Linien" => "Precision lines",
        "PIP blenden" => "Fade PIP",
        "UI groß" => "Large UI",
        "Waffenmodus" => "Guns mode",
        "Gekoppelt" => "Coupled",
        "Stabilität" => "Stability",
        "Grav.-Komp." => "Grav. comp.",
        "Wind-Komp." => "Wind comp.",
        "Vitalwerte" => "Vitals",
        "Puls" => "Pulse",
        "Körper" => "Body",
        "Außen" => "Outside",
        "Strahlung" => "Radiation",
        "Atembar" => "Breathable",
        "Schwerkraft" => "Gravity",
        "Ort" => "Location",
        "Lampe" => "Flashlight",
        "Helm" => "Helmet",
        "Visier" => "Visor",
        "Winken" => "Wave",
        "Grüßen" => "Greet",
        "Salut" => "Salute",
        "Zustimmen" => "Agree",
        "Ablehnen" => "Disagree",
        "Klatschen" => "Clap",
        "Jubeln" => "Cheer",
        "Lachen" => "Laugh",
        "Zeigen" => "Point",
        "Komm" => "Come",
        "Warten" => "Wait",
        "Verbeugen" => "Bow",
        "Tanzen" => "Dance",
        "Sitzen" => "Sit",
        "Rührt euch" => "At ease",
        "Achtung" => "Attention",
        "Pfeifen" => "Whistle",
        "Mining-Modus" => "Mining mode",
        "Laser-Typ" => "Laser type",
        "Modul 1" => "Module 1",
        "Modul 2" => "Module 2",
        "Modul 3" => "Module 3",
        "Perm. Modul" => "Perm. module",
        "Instabile Ladung abwerfen" => "Jettison volatile cargo",
        "Salvage-Modus" => "Salvage mode",
        "Gimbal-Modus" => "Gimbal mode",
        "Abstand +" => "Spacing +",
        "Abstand -" => "Spacing -",
        "Achse" => "Axis",
        "Alle Köpfe" => "All heads",
        "Links" => "Left",
        "Rechts" => "Right",
        "Traktor +" => "Tractor +",
        "Traktor -" => "Tractor -",
        "Scan-Modus" => "Scan mode",
        "Scannen" => "Scan",
        "Fokus +" => "Focus +",
        "Fokus -" => "Focus -",
        // status bar, overlay, status page
        "VERBUNDEN" => "CONNECTED",
        "VERBINDE …" => "CONNECTING …",
        "PASSPHRASE FALSCH" => "WRONG PASSPHRASE",
        "GETRENNT" => "DISCONNECTED",
        "VOLLBILD" => "FULLSCREEN",
        "FENSTER" => "WINDOW",
        "TOT" => "DEAD",
        "BEWUSSTLOS" => "DOWNED",
        "Keine Daten" => "No data",
        "Passphrase abgelehnt" => "Passphrase rejected",
        "Spiel lädt …" => "Game is loading …",
        "Im Spiel – warte auf Spielerfigur" => "In game – waiting for your character",
        "Im Hauptmenü" => "In main menu",
        "Keine Verbindung zum Spiel" => "No connection to the game",
        "Verbinde …" => "Connecting …",
        "Einrichtung im Spielordner, Datei user.cfg:" => "Setup in the game folder, file user.cfg:",
        "Passphrase unter Options > Comms, FOIP, VR & Head Tracking kopieren und über ⚙ eintragen." => {
            "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it under ⚙."
        }
        "Ohne Spiel ausprobieren: ⚙ > Demo-Modus." => "Try it without the game: ⚙ > Demo mode.",
        "nicht verbunden" => "not connected",
        // settings and demo
        "Einstellungen" => "Settings",
        "Adresse" => "Address",
        "Verbinden" => "Connect",
        "Sprache" => "Language",
        "MFDs im Fenster" => "MFDs per window",
        "Demo-Modus" => "Demo mode",
        "ohne Spiel" => "without the game",
        "Situation" => "Situation",
        "Hersteller" => "Manufacturer",
        "Unbekannt" => "Unknown",
        "Mehrere Fenster: StarMFD mit --profile <name> erneut starten." => {
            "Several windows: start StarMFD again with --profile <name>."
        }
        "Zu Fuß" => "On foot",
        "Pilot (Schiff)" => "Pilot (ship)",
        "Bodenfahrzeug" => "Ground vehicle",
        "Schütze" => "Gunner",
        "Tot" => "Dead",
        // debug
        "Server-Zustand" => "Server state",
        "Netzwerk" => "Network",
        "Frame-Zeiten" => "Frame times",
        "Hänger" => "hitches",
        "Verlust" => "Loss",
        "UNTER LAST" => "STRAINED",
        "CRASH-VERDACHT" => "CRASH SUSPECTED",
        "SERVER: UNTER LAST" => "SERVER: STRAINED",
        "SERVER: CRASH-VERDACHT" => "SERVER: CRASH SUSPECTED",
        "Server meldet keine neuen Werte" => "Server reports no new values",
        "Server-FPS seit Sekunden nahe 0" => "Server FPS near 0 for seconds",
        "Kaum Daten vom Server" => "Hardly any data from the server",
        "Verbindung zum Server verloren" => "Connection to the server lost",
        "Universums-Uhr steht" => "Universe clock stopped",
        "Sehr hoher Paketverlust" => "Very high packet loss",
        "Paketverlust" => "Packet loss",
        "Hoher Ping" => "High ping",
        "Server-FPS niedrig" => "Low server FPS",
        "Sehr lange Server-Frames" => "Very long server frames",
        "Viele Server-Hänger" => "Many server hitches",
        "Keine Debug-Infos vom Spiel" => "No debug info from the game",
        "Im Spiel „Game Telemetry Debug Info“ einschalten oder in der user.cfg:" => {
            "Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:"
        }
        "Debug-Infos" => "Debug info",
        "anzeigen (FPS, Server, Netzwerk)" => "show (FPS, server, network)",
        "Smooth Motion aktiv (FPS × 2)" => "Smooth Motion on (FPS × 2)",
        "Server-Crash" => "Server crash",
        "NEU STARTEN" => "RESTART",
        "UPDATE FEHLGESCHLAGEN" => "UPDATE FAILED",
        "beim Start suchen" => "check at startup",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_by_default_german_on_request_unknown_passes() {
        set_german(false);
        assert_eq!(tr("Schilde"), "Shields");
        assert_eq!(tr("Aegis Dynamics"), "Aegis Dynamics");
        set_german(true);
        assert_eq!(tr("Schilde"), "Schilde");
        set_german(false);
    }
}
