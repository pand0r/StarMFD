//! UI language. Texts are written in English in the code; `tr` gives the German text when
//! German is selected. Texts are in natural case; a skin that writes in capitals does that itself
//! (`Theme::word`). Unknown texts (names from the game, missing entries) pass through unchanged.

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(test))]
static GERMAN: AtomicBool = AtomicBool::new(false);
// tests run side by side: each thread has a language of its own
#[cfg(test)]
thread_local!(static GERMAN: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false))));

fn flag() -> &'static AtomicBool {
    #[cfg(not(test))]
    return &GERMAN;
    #[cfg(test)]
    GERMAN.with(|g| *g)
}

pub fn set_german(on: bool) {
    flag().store(on, Ordering::Relaxed);
}

pub fn is_german() -> bool {
    flag().load(Ordering::Relaxed)
}

pub fn tr(en: &str) -> &str {
    if !is_german() {
        return en;
    }
    german(en).unwrap_or(en)
}

fn german(en: &str) -> Option<&'static str> {
    Some(match en {
        // pages and situations
        "Social" => "Sozial",
        "Ship" => "Schiff",
        "Group" => "Gruppe",
        "Menu" => "Menü",
        "Driver" => "Fahrer",
        // values
        "On" => "An",
        "Off" => "Aus",
        "Deploying" => "Fährt aus",
        "Retracting" => "Fährt ein",
        "Up" => "Eingefahren",
        "Down" => "Ausgefahren",
        "Retracted" => "Eingefahren",
        "Deployed" => "Ausgefahren",
        "Open" => "Offen",
        "Closed" => "Zu",
        "Locked" => "Verriegelt",
        "Unlocked" => "Entriegelt",
        "Free" => "Frei",
        "Coupled" => "Gekoppelt",
        "Decoupled" => "Entkoppelt",
        "Yes" => "Ja",
        "No" => "Nein",
        "Power off" => "Ausschalten",
        "Starting …" => "Zündung …",
        "Shutting down …" => "Fährt herunter …",
        "Combat" => "Kampf",
        "Missiles" => "Raketen",
        "Refuel" => "Tanken",
        "Ready" => "Bereit",
        "Aligning" => "Ausrichten",
        "Travelling" => "Sprung",
        "Cal" => "Kal",
        "Health" => "Gesundheit",
        "Thirst" => "Durst",
        "Reactor" => "Reaktor",
        "Engines" => "Antrieb",
        "Coolers" => "Kühler",
        "Life" => "Leben",
        "E" => "O",
        // tiles
        "Shields" => "Schilde",
        "Flight" => "Flug",
        "Drive" => "Fahrt",
        "Heading" => "Kurs",
        "Fuel" => "Treibstoff",
        "Warnings" => "Warnungen",
        "Hull" => "Hülle",
        "Landing gear" => "Fahrwerk",
        "Mode" => "Modus",
        "Lights" => "Licht",
        "Vehicle" => "Fahrzeug",
        "Power" => "Energie",
        "Thrusters" => "Triebwerke",
        "Weapons" => "Waffen",
        "Doors" => "Türen",
        "Sent" => "Gesendet",
        "Blocked" => "Blockiert",
        "Too fast" => "Zu schnell",
        "Not active" => "Nicht aktiv",
        "Error" => "Fehler",
        "Door lock" => "Türschloss",
        "Lock ports" => "Ports sperren",
        "Night vision" => "Restlicht",
        "Staggered" => "Gestaffelt",
        "Precision lines" => "Präz.-Linien",
        "Fade PIP" => "PIP blenden",
        "Large UI" => "UI groß",
        "Guns mode" => "Waffenmodus",
        "Coupling" => "Kopplung",
        "Stability" => "Stabilität",
        "Grav. comp." => "Grav.-Komp.",
        "Wind comp." => "Wind-Komp.",
        "Vitals" => "Vitalwerte",
        "Pulse" => "Puls",
        "Body" => "Körper",
        "Outside" => "Außen",
        "Radiation" => "Strahlung",
        "Breathable" => "Atembar",
        "Gravity" => "Schwerkraft",
        "Location" => "Ort",
        "Destination" => "Ziel",
        "Pressure" => "Druck",
        "Intoxication" => "Rausch",
        "MILD" => "LEICHT",
        "INTOXICATED" => "BERAUSCHT",
        "OVERDOSE" => "ÜBERDOSIS",
        "Landed" => "Gelandet",
        "BOOST EMPTY" => "BOOST LEER",
        "O2 LOW" => "O2 NIEDRIG",
        // log and contract page
        "Contract" => "Auftrag",
        "Objective" => "Ziel",
        "Client" => "Auftraggeber",
        "Time left" => "Restzeit",
        "Objectives" => "Ziele",
        "In game" => "Im Spiel",
        "In vehicle" => "Im Fahrzeug",
        "Deaths" => "Tode",
        "Earned" => "Verdient",
        "Log" => "Logbuch",
        "DIED" => "GESTORBEN",
        "RESPAWNED" => "WIEDERBELEBT",
        "BOARDED" => "EINGESTIEGEN",
        "LEFT" => "VERLASSEN",
        "ARRIVED" => "ANKUNFT",
        "LEFT ARMISTICE" => "ARMISTICE VERLASSEN",
        "JURISDICTION" => "JURISDIKTION",
        "NO JURISDICTION" => "KEINE JURISDIKTION",
        "Flashlight" => "Lampe",
        "Helmet on/off" => "Helm auf/ab",
        "Wipe visor" => "Visier wischen",
        "Wave" => "Winken",
        "Greet" => "Grüßen",
        "Salute" => "Salut",
        "Agree" => "Zustimmen",
        "Disagree" => "Ablehnen",
        "Clap" => "Klatschen",
        "Cheer" => "Jubeln",
        "Laugh" => "Lachen",
        "Point" => "Zeigen",
        "Come" => "Komm",
        "Wait" => "Warten",
        "Sit" => "Sitzen",
        "At ease" => "Rührt euch",
        "Attention" => "Achtung",
        "Whistle" => "Pfeifen",
        "Angry" => "Wütend",
        "Blah" => "Blabla",
        "Bored" => "Gelangweilt",
        "Burp" => "Rülpsen",
        "Chicken" => "Huhn",
        "Cry" => "Weinen",
        "Failure" => "Fehlschlag",
        "Flirt" => "Flirten",
        "Gasp" => "Erschrecken",
        "Gloat" => "Schadenfreude",
        "Launch" => "Startsignal",
        "Rude" => "Unhöflich",
        "Smell" => "Riechen",
        "Threaten" => "Drohen",
        "Mining mode" => "Mining-Modus",
        "Laser type" => "Laser-Typ",
        "Module 1" => "Modul 1",
        "Module 2" => "Modul 2",
        "Module 3" => "Modul 3",
        "Perm. module" => "Perm. Modul",
        "Jettison volatile cargo" => "Instabile Ladung abwerfen",
        "Salvage mode" => "Salvage-Modus",
        "Gimbal mode" => "Gimbal-Modus",
        "Spacing +" => "Abstand +",
        "Spacing -" => "Abstand -",
        "Axis" => "Achse",
        "Activate all heads" => "Alle Köpfe aktivieren",
        "Activate left head" => "Linken Kopf aktivieren",
        "Activate right head" => "Rechten Kopf aktivieren",
        "Scan mode" => "Scan-Modus",
        "Focus +" => "Fokus +",
        "Focus -" => "Fokus -",
        // status bar, overlay, status page
        "Connected" => "Verbunden",
        "Connecting …" => "Verbinde …",
        "Wrong passphrase" => "Passphrase falsch",
        "Disconnected" => "Getrennt",
        "Fullscreen" => "Vollbild",
        "Window" => "Fenster",
        "DEAD" => "TOT",
        "MISSILE" => "RAKETE",
        "HIT" => "TREFFER",
        "Under attack" => "Unter Beschuss",
        "DOWNED" => "BEWUSSTLOS",
        "No data" => "Keine Daten",
        "Passphrase rejected" => "Passphrase abgelehnt",
        "Game is loading …" => "Spiel lädt …",
        "In game – waiting for your character" => "Im Spiel – warte auf Spielerfigur",
        "In main menu" => "Im Hauptmenü",
        "No connection to the game" => "Keine Verbindung zum Spiel",
        "Setup in the game folder, file user.cfg:" => "Einrichtung im Spielordner, Datei user.cfg:",
        "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it under ⚙." => {
            "Passphrase unter Options > Comms, FOIP, VR & Head Tracking kopieren und über ⚙ eintragen."
        }
        "Copy the passphrase from Options > Comms, FOIP, VR & Head Tracking and enter it in StarMFD on the PC under ⚙." => {
            "Passphrase unter Options > Comms, FOIP, VR & Head Tracking kopieren und in StarMFD auf dem PC über ⚙ eintragen."
        }
        "Try it without the game:" => "Ohne Spiel ausprobieren:",
        "Start demo" => "Demo starten",
        "Copy" => "Kopieren",
        "Copied" => "Kopiert",
        "Actions off" => "Aktionen aus",
        "The game offers no actions, so the buttons are hidden. Allow them in user.cfg:" => {
            "Das Spiel bietet keine Aktionen an, deshalb fehlen die Tasten. In user.cfg erlauben:"
        }
        "not connected" => "nicht verbunden",
        // web client (iPad)
        "serve on the local network" => "im WLAN bereitstellen",
        "Scan with the iPad camera, then Share › Add to Home Screen." => {
            "Mit der iPad-Kamera scannen, dann Teilen › Zum Home-Bildschirm."
        }
        "StarMFD on the PC is not reachable" => "StarMFD auf dem PC nicht erreichbar",
        "Devices connected" => "Geräte verbunden",
        // server mode
        "Server mode" => "Servermodus",
        "no MFDs here, only serve the iPad" => "keine MFDs hier, nur das iPad versorgen",
        "The MFDs are shown on the iPad." => "Die MFDs erscheinen auf dem iPad.",
        "Show MFDs here" => "MFDs hier zeigen",
        // settings and demo
        "Settings" => "Einstellungen",
        "Display" => "Anzeige",
        "Game" => "Spiel",
        "Close" => "Schließen",
        "Address" => "Adresse",
        "Connect" => "Verbinden",
        "Language" => "Sprache",
        "MFDs per window" => "MFDs im Fenster",
        "Demo mode" => "Demo-Modus",
        "without the game" => "ohne Spiel",
        "Manufacturer" => "Hersteller",
        "Unknown" => "Unbekannt",
        "Unofficial and independent. Neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games. Star Citizen is a trademark of Cloud Imperium Games." => {
            "Inoffiziell und unabhängig. Weder von Roberts Space Industries noch von Cloud Imperium Games unterstützt oder befürwortet. Star Citizen ist eine Marke von Cloud Imperium Games."
        }
        "Several windows: start StarMFD again with --profile <name>." => {
            "Mehrere Fenster: StarMFD mit --profile <name> erneut starten."
        }
        "On foot" => "Zu Fuß",
        "Pilot (atmosphere)" => "Pilot (Atmosphäre)",
        "Pilot (space)" => "Pilot (Weltall)",
        "Ground vehicle" => "Bodenfahrzeug",
        "Hover bike" => "Schwebebike",
        "Gunner" => "Schütze",
        "Dead" => "Tot",
        // debug
        "Server state" => "Server-Zustand",
        "Network" => "Netzwerk",
        "Frame times" => "Frame-Zeiten",
        "hitches" => "Hänger",
        "Loss" => "Verlust",
        "Strained" => "Unter Last",
        "Crash suspected" => "Crash-Verdacht",
        "Server: strained" => "Server: unter Last",
        "Server: crash suspected" => "Server: Crash-Verdacht",
        "Server reports no new values" => "Server meldet keine neuen Werte",
        "Server FPS near 0 for seconds" => "Server-FPS seit Sekunden nahe 0",
        "Hardly any data from the server" => "Kaum Daten vom Server",
        "Connection to the server lost" => "Verbindung zum Server verloren",
        "Universe clock stopped" => "Universums-Uhr steht",
        "Very high packet loss" => "Sehr hoher Paketverlust",
        "Packet loss" => "Paketverlust",
        "High ping" => "Hoher Ping",
        "Low server FPS" => "Server-FPS niedrig",
        "Very long server frames" => "Sehr lange Server-Frames",
        "Many server hitches" => "Viele Server-Hänger",
        "No debug info from the game" => "Keine Debug-Infos vom Spiel",
        "Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:" => {
            "Im Spiel „Game Telemetry Debug Info“ einschalten oder in der user.cfg:"
        }
        "Debug info" => "Debug-Infos",
        "show (FPS, server, network)" => "anzeigen (FPS, Server, Netzwerk)",
        "Smooth Motion on (FPS × 2)" => "Smooth Motion aktiv (FPS × 2)",
        "Server crash" => "Server-Crash",
        "Restart" => "Neu starten",
        "Update failed" => "Update fehlgeschlagen",
        "check at startup" => "beim Start suchen",
        "New in" => "Neu in",
        "Hold 1 s" => "1 s halten",
        "Hold …" => "Halten …",
        "Release" => "Loslassen",
        "Favourite" => "Favorit",
        "Favourite …" => "Favorit …",
        "Removed" => "Entfernt",
        "Add to favourites" => "Zu Favoriten hinzufügen",
        "Remove from favourites" => "Aus Favoriten entfernen",
        // names and words only some themes show
        "Glass cockpit" => "Glascockpit",
        "Switch panel" => "Schaltpult",
        "Livery" => "Lackierung",
        "Manual (day)" => "Handbuch (Tag)",
        "Manual (night)" => "Handbuch (Nacht)",
        "Assistance" => "Assistenz",
        "Speed" => "Tempo",
        "Compensation" => "Ausgleich",
        "Modules" => "Module",
        "Cargo" => "Fracht",
        "Tool" => "Werkzeug",
        "Heads" => "Köpfe",
        "Beam" => "Strahl",
        "Front" => "Bug",
        "Back" => "Heck",
        "Left" => "Links",
        "Right" => "Rechts",
        "Hydrogen" => "Wasserstoff",
        "Altitude" => "Höhe",
        "Climb" => "Steigen",
        "Air" => "Luft",
        "Life support" => "Lebenserhaltung",
        "Pulse, bpm" => "Puls, bpm",
        "Loading" => "Lädt",
        "Designation" => "Bezeichnung",
        "State" => "Zustand",
        "Fig." => "Abb.",
        "Ago" => "Vor",
        "Entry" => "Eintrag",
        "New address" => "Neue Adresse",
        "Every device with the old address loses access, home-screen icons included." => {
            "Jedes Gerät mit der alten Adresse verliert den Zugriff, auch Icons auf dem Home-Bildschirm."
        }
        "No local network found. Connect this PC to the iPad's network, then switch the server off and on." => {
            "Kein lokales Netzwerk gefunden. Diesen PC mit dem Netzwerk des iPads verbinden, dann den Server aus- und wieder einschalten."
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_by_default_german_on_request_unknown_passes() {
        set_german(false);
        assert_eq!(tr("Shields"), "Shields");
        set_german(true);
        assert_eq!(tr("Shields"), "Schilde");
        assert_eq!(tr("Aegis Dynamics"), "Aegis Dynamics");
        set_german(false);
    }
}
