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

/// A text with a number the way the language writes it: "3.2 h" is "3,2 h" in German.
/// Only for texts we format ourselves, never for names from the game.
pub fn num(text: String) -> String {
    if is_german() { text.replace('.', ",") } else { text }
}

pub fn tr(en: &str) -> &str {
    if !is_german() {
        return en;
    }
    german(en).unwrap_or(en)
}

/// Whether the German table has the text.
#[cfg(test)]
pub fn knows(en: &str) -> bool {
    german(en).is_some()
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
        "Spooling" => "Spult hoch",
        "Quantum drive" => "Quantumdrive",
        "Aligning" => "Ausrichten",
        "Travelling" => "Sprung",
        "Cal" => "Kal",
        "Health" => "Gesundheit",
        "Thirst" => "Durst",
        "Power plant" => "Power Plant",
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
        "Weapons" => "Waffen",
        "Doors" => "Türen",
        "Sent" => "Gesendet",
        "Blocked" => "Blockiert",
        "Too fast" => "Zu schnell",
        "Not active" => "Nicht aktiv",
        "Error" => "Fehler",
        "Door lock" => "Türschloss",
        "Toggle ports" => "Ports umschalten",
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
        "CONTRACT COMPLETE" => "AUFTRAG ERFÜLLT",
        "COMPLETED" => "ERFÜLLT",
        "RECEIVED" => "ERHALTEN",
        "SPENT" => "AUSGEGEBEN",
        "The LOG page shows" => "Die Seite LOGBUCH zeigt",
        "Contracts completed" => "Erfüllte Aufträge",
        "aUEC received" => "Erhaltene aUEC",
        "aUEC spent" => "Ausgegebene aUEC",
        "Blueprints received" => "Erhaltene Blueprints",
        "Deaths and respawns" => "Tod und Wiederbelebung",
        "Boarding and leaving" => "Ein- und Aussteigen",
        "Places" => "Orte",
        "Law and CrimeStat" => "Recht und CrimeStat",
        "DIED" => "GESTORBEN",
        "RESPAWNED" => "WIEDERBELEBT",
        "BOARDED" => "EINGESTIEGEN",
        "LEFT" => "VERLASSEN",
        "ARRIVED" => "ANKUNFT",
        "LEFT ARMISTICE" => "ARMISTICE VERLASSEN",
        "JURISDICTION" => "JURISDIKTION",
        "NO JURISDICTION" => "KEINE JURISDIKTION",
        "Flashlight" => "Lampe",
        "Helmet" => "Helm",
        "Worn" => "Auf",
        "In hand" => "Hand",
        "On hip" => "Hüfte",
        "None" => "Keiner",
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
        "NO HELMET" => "KEIN HELM",
        "No breathable air" => "Keine atembare Luft",
        "Under attack" => "Unter Beschuss",
        "DOWNED" => "BEWUSSTLOS",
        "No data" => "Keine Daten",
        "Nothing happened yet" => "Noch nichts passiert",
        "Passphrase rejected" => "Passphrase abgelehnt",
        "Game is loading …" => "Spiel lädt …",
        "In game – waiting for your character" => "Im Spiel – warte auf Spielerfigur",
        "In main menu" => "Im Hauptmenü",
        "Waiting for Star\u{a0}Citizen" => "Warte auf Star\u{a0}Citizen",
        "StarMFD connects by itself once the game is running." => "StarMFD verbindet sich von selbst, sobald das Spiel läuft.",
        "The MFDs come up once you are in the game." => "Die MFDs erscheinen, sobald du im Spiel bist.",
        "Waiting for StarMFD" => "Warte auf StarMFD",
        "Setup" => "Einrichtung",
        "Game" => "Spiel",
        "Channel" => "Kanal",
        "Sheet" => "Blatt",
        "1, before the start" => "1, vor dem Start",
        "Ship, laid up" => "Schiff, abgestellt",
        "Ship, ready" => "Schiff, bereit",
        "Set it up once" => "Einmal einrichten",
        "Add these two lines to the file user.cfg in the game folder" => "Diese zwei Zeilen in die Datei user.cfg im Spielordner",
        "Copy the passphrase in the game" => "Im Spiel die Passphrase kopieren",
        "Enter the passphrase in StarMFD" => "Passphrase in StarMFD eintragen",
        "Enter" => "Eintragen",
        "Or have a look without the game first:" => "Oder erst einmal ohne das Spiel ansehen:",
        "No connection to Star Citizen yet. Is the game running? It reads the two lines from step 1 only when it starts." => {
            "Noch keine Verbindung zu Star Citizen. Läuft das Spiel? Die zwei Zeilen aus Schritt 1 liest es nur beim Start."
        }
        "The passphrase is still missing: steps 2 and 3." => "Die Passphrase fehlt noch: Schritte 2 und 3.",
        "Game data" => "Spieldaten",
        "Wrong or missing passphrase. Copy it from Options > Comms, FOIP, VR & Head Tracking in the game." => {
            "Passphrase falsch oder nicht eingetragen. Im Spiel unter Options > Comms, FOIP, VR & Head Tracking kopieren."
        }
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
        "Scan with the tablet's camera. On an iPad then Share › Add to Home Screen." => {
            "Mit der Kamera des Tablets scannen. Auf dem iPad dann Teilen › Zum Home-Bildschirm."
        }
        "StarMFD on the PC is not reachable" => "StarMFD auf dem PC nicht erreichbar",
        "Devices connected" => "Geräte verbunden",
        // server mode
        "Server mode" => "Servermodus",
        "no MFDs here, only serve the tablet" => "keine MFDs hier, nur das Tablet versorgen",
        "The MFDs are shown on the tablet." => "Die MFDs erscheinen auf dem Tablet.",
        "Show MFDs here" => "MFDs hier zeigen",
        // settings and demo
        "Settings" => "Einstellungen",
        "Display" => "Anzeige",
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
        "No server info from the game" => "Keine Server-Infos vom Spiel",
        "Turn on “Game Telemetry Debug Info” in the game, or in user.cfg:" => {
            "Im Spiel „Game Telemetry Debug Info“ einschalten oder in der user.cfg:"
        }
        "Server info" => "Server-Info",
        "show (FPS, server, network)" => "anzeigen (FPS, Server, Netzwerk)",
        "Smooth Motion on (FPS × 2)" => "Smooth Motion aktiv (FPS × 2)",
        "Alarm sound" => "Alarmton",
        "This PC" => "Dieser PC",
        "Test the alarm" => "Alarm testen",
        "Tap for alarm sound" => "Für Alarmton antippen",
        "This device can play it. If you hear nothing, turn up its volume." => "Dieses Gerät kann ihn abspielen. Hörst du nichts, stelle es lauter.",
        "This device does not allow sound yet: tap the page once." => "Dieses Gerät erlaubt noch keinen Ton: Tippe die Seite einmal an.",
        "No tablet or browser is connected at the moment." => "Zurzeit ist kein Tablet oder Browser verbunden.",
        "Both" => "Beide",
        "Sounds when you have no helmet on where there is no air. A tablet or browser stays silent until you have tapped the page once." => {
            "Ertönt, wenn du ohne Helm bist, wo es keine Atemluft gibt. Ein Tablet oder Browser bleibt stumm, bis du die Seite einmal angetippt hast."
        }
        "Server crash" => "Server-Crash",
        "Restart" => "Neu starten",
        "Update failed" => "Update fehlgeschlagen",
        "check for updates at startup and every hour" => "beim Start und stündlich nach Updates suchen",
        "New version:" => "Neue Version:",
        "“Later” leaves the button in the status bar." => "Bei „Später“ bleibt der Knopf in der Statuszeile.",
        "Update now" => "Jetzt aktualisieren",
        "Later" => "Später",
        "StarMFD goes on working meanwhile." => "StarMFD läuft währenddessen weiter.",
        "The update is installed" => "Das Update ist installiert",
        "It takes effect after a restart of StarMFD." => "Es wirkt nach einem Neustart von StarMFD.",
        "Try again" => "Erneut versuchen",
        // the settings page
        "Game & channel" => "Spiel & Kanal",
        "Updates & info" => "Updates & Info",
        "Help, ideas, bugs and news about StarMFD, in English and German." => "Hilfe, Ideen, Fehler und Neues zu StarMFD, auf Deutsch und Englisch.",
        "Open Discord" => "Discord öffnen",
        "Come and join us on Discord!" => "Komm zu uns auf Discord!",
        "StarMFD has a community now. Get help, share your ideas and your cockpit, and hear first what is new, in English and German. We would be happy to see you there." => "StarMFD hat jetzt eine Community. Hol dir Hilfe, teile deine Ideen und dein Cockpit und erfahre als Erstes, was es Neues gibt, auf Deutsch und Englisch. Wir freuen uns auf dich.",
        "Join" => "Beitreten",
        "No, thanks" => "Nein, danke",
        "StarMFD asks only this once. You find the Discord again under ⚙ › Community." => "StarMFD fragt nur dieses eine Mal. Den Discord findest du wieder unter ⚙ › Community.",
        "Note" => "Hinweis",
        "device" => "Gerät",
        "devices" => "Geräte",
        "Up to date" => "Aktuell",
        "Write again" => "Neu schreiben",
        "Release channel" => "Release-Kanal",
        "Automatic" => "Automatisch",
        "not installed" => "nicht installiert",
        "Follows the channel you started last in the launcher. Now:" => "Folgt dem Kanal, den du zuletzt im Launcher gestartet hast. Jetzt:",
        "LIVE and HOTFIX share your blueprints and the passphrase." => "LIVE und HOTFIX teilen sich deine Blueprints und die Passphrase.",
        "A test server has blueprints, texts in the game and a passphrase of its own. Those of LIVE stay as they are." => {
            "Ein Testserver hat eigene Blueprints, eigene Texte im Spiel und eine eigene Passphrase. Die von LIVE bleiben, wie sie sind."
        }
        "Blueprint tracker" => "Blueprint-Tracker",
        "shows the BLUEPRINTS page and reads new ones from the game's log" => "zeigt die Seite BLUEPRINTS und liest neue aus dem Log des Spiels",
        "Also in a ship" => "Auch im Schiff",
        "keeps the BLUEPRINTS tab while you sit in a ship or vehicle" => "der Tab BLUEPRINTS bleibt, solange du in einem Schiff oder Fahrzeug sitzt",
        "The log is not read. Your list stays as it is; once you switch the tracker on again, StarMFD makes up for what came in between." => {
            "Das Log wird nicht gelesen. Deine Liste bleibt, wie sie ist; schaltest du den Tracker wieder ein, holt StarMFD nach, was inzwischen dazukam."
        }
        "Test server" => "Testserver",
        "It has a list of its own, because accounts there are reset or copied from LIVE now and then." => {
            "Er hat eine eigene Liste, denn Accounts werden dort ab und zu zurückgesetzt oder von LIVE kopiert."
        }
        "Take over the list of LIVE" => "Liste von LIVE übernehmen",
        "Delete the list" => "Liste löschen",
        "Delete the list …" => "Liste löschen …",
        "Takes every blueprint off the list. The crafting plan stays." => "Nimmt alle Blueprints von der Liste. Der Bauplan bleibt.",
        "Delete the list of" => "Diese Liste löschen:",
        "blueprints vanish from StarMFD. Nothing changes in the game." => "Blueprints verschwinden aus StarMFD. Im Spiel ändert sich nichts.",
        "Really delete all of it?" => "Wirklich alles löschen?",
        "This cannot be undone. Old logs do not fill the list again." => "Das lässt sich nicht rückgängig machen. Alte Logs füllen die Liste nicht wieder auf.",
        "Cancel" => "Abbrechen",
        "Continue" => "Weiter",
        "Delete for good" => "Endgültig löschen",
        "The list is deleted." => "Die Liste ist gelöscht.",
        "The list is empty." => "Die Liste ist leer.",
        // the iPad's settings
        "Connection" => "Verbindung",
        "Connected to the PC" => "Verbunden mit dem PC",
        "Is StarMFD running on the PC, and is this device in the same network?" => "Läuft StarMFD auf dem PC, und ist dieses Gerät im selben Netzwerk?",
        "Load the page again" => "Ansicht neu laden",
        "Gets the page anew from the PC, if something looks out of date. Your settings stay." => {
            "Holt die Seite frisch vom PC, falls etwas veraltet aussieht. Deine Einstellungen bleiben."
        }
        "Only once the PC is reachable again: the page would stay empty." => "Erst wenn der PC wieder erreichbar ist: Die Seite bliebe sonst leer.",
        "Theme, language, demo and everything else is set in StarMFD on the PC." => "Theme, Sprache, Demo und alles Weitere stellst du in StarMFD am PC ein.",
        "New in" => "Neu in",
        "Hold 1 s" => "1 s halten",
        "Hold …" => "Halten …",
        "Release" => "Loslassen",
        "Favourite" => "Favorit",
        "Favourite …" => "Favorit …",
        "In hand …" => "Hand …",
        "Helmet tile presses the game's key" => "Helm-Kachel drückt die Taste im Spiel",
        "hangs the helmet on the armour; hold the tile to take it in the hand. Without it the helmet always goes into the hand. Cloud Imperium has not said whether programs may press keys." => {
            "hängt den Helm an die Rüstung; Kachel gedrückt halten nimmt ihn in die Hand. Ohne den Schalter kommt er immer in die Hand. Cloud Imperium hat nicht gesagt, ob Programme Tasten drücken dürfen."
        }
        "Press the keys …" => "Tasten drücken …",
        "Scanner" => "Scanner",
        "Full screen" => "Vollbild",
        "Reads the signature off the game's picture while the ship is in scan mode, three times a second, with Windows' text recognition, and shows on the SCAN page what it is once several looks agree. Only signatures the catalogue knows are read. Light costs next to nothing, but a game in full screen may give it only black. Full screen reads that too and may cost a few frames while scanning. Cloud Imperium has not said whether programs may read the picture." => {
            "Liest die Signatur vom Bild des Spiels ab, solange das Schiff im Scan-Modus ist, dreimal pro Sekunde, mit der Texterkennung von Windows, und zeigt sie auf der SCAN-Seite, sobald mehrere Blicke übereinstimmen. Gelesen werden nur Signaturen, die der Katalog kennt. Leicht kostet so gut wie nichts, bekommt von einem Spiel im Vollbild aber vielleicht nur Schwarz. Vollbild liest auch das und kann beim Scannen ein paar Bilder kosten. Cloud Imperium hat nicht gesagt, ob Programme das Bild lesen dürfen."
        }
        "Gets no picture of the game: choose Full screen" => "Bekommt kein Bild vom Spiel: Vollbild wählen",
        "Gets no picture of this monitor. Move the game's window all onto one monitor, or choose Light." => "Bekommt kein Bild von diesem Monitor. Schieb das Fenster des Spiels ganz auf einen Monitor oder wähle Leicht.",
        "Windows has no text recognition for your languages. Add one in its language settings." => "Windows hat für deine Sprachen keine Texterkennung. Füge in seinen Spracheinstellungen eine hinzu.",
        "The key as you have it in the game. Press the button to change it, Esc keeps the old one." => "Die Taste, wie du sie im Spiel hast. Zum Ändern auf den Knopf drücken, Esc behält die alte.",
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
        // blueprints
        "Armor" => "Rüstung",
        "FPS weapons" => "Handwaffen",
        "Ship weapons" => "Schiffswaffen",
        "Components" => "Komponenten",
        "Industry" => "Bergbau",
        "Other" => "Sonstiges",
        "Torso" => "Brust",
        "Arms" => "Arme",
        "Legs" => "Beine",
        "Backpack" => "Rucksack",
        "Undersuit" => "Unteranzug",
        "Weapon" => "Waffe",
        "Attachment" => "Zubehör",
        "Gun" => "Geschütz",
        "Cooler" => "Kühler",
        "Shield" => "Schild",
        "Radar" => "Radar",
        "Quantum" => "Quantum",
        "Docking collar" => "Dockkragen",
        "Mining laser" => "Laser",
        "Module" => "Modul",
        "Scraper" => "Scraper",
        "Salvage head" => "Bergekopf",
        "Gadget" => "Gadget",
        "Light" => "Leicht",
        "Medium" => "Mittel",
        "Heavy" => "Schwer",
        "Civilian" => "Zivil",
        "Industrial" => "Industrie",
        "Military" => "Militär",
        "Stealth" => "Tarnung",
        "Competition" => "Wettbewerb",
        "Collection" => "Sammlung",
        "Received" => "Erhalten",
        "by hand" => "von Hand",
        "Missing only" => "Nur fehlende",
        "Nothing is missing here" => "Hier fehlt nichts mehr",
        "Search" => "Suche",
        "Name or kind" => "Name oder Art",
        "Type a name or a kind" => "Tippe einen Namen oder eine Art",
        "Nothing found" => "Nichts gefunden",
        "found" => "gefunden",
        "I have it" => "Habe ich",
        "From the start" => "Von Anfang an",
        "Crafting time" => "Bauzeit",
        "Material" => "Material",
        "Contracts" => "Aufträge",
        "No contract gives it at present" => "Zurzeit bringt ihn kein Auftrag",
        "One of these blueprints" => "Einer dieser Blueprints",
        "No blueprints known for this contract" => "Keine Blueprints zu diesem Auftrag bekannt",
        "Crafting plan" => "Bauplaner",
        "Empty" => "Leer",
        "to craft" => "zu bauen",
        "To craft" => "Zu bauen",
        "Minerals and other" => "Mineralien und mehr",
        "Materials" => "Materialien",
        "Back to the list" => "Zurück",
        "Add to the crafting plan" => "In den Bauplaner",
        "On the crafting plan" => "Im Bauplaner",
        "on the plan" => "geplant",
        "For the plan" => "Für den Bauplaner",
        "Open a blueprint and add it to the plan" => "Einen Blueprint öffnen und hinzufügen",
        "Material for all of it" => "Material für alles",
        "By ship" => "Mit dem Schiff",
        "By hand" => "Von Hand",
        "By vehicle" => "Mit dem Fahrzeug",
        "Harvested" => "Gesammelt",
        "Loot" => "Beute",
        "Hand" => "Hand",
        "Plants" => "Pflanzen",
        "By salvage" => "Durch Bergung",
        "Commodity" => "Handelsware",
        "QV Breaker Stations" => "QV Breaker Stations",
        "Aberdeen, Hathor caves" => "Aberdeen, Hathor-Höhlen",
        "Daymar, Hathor caves" => "Daymar, Hathor-Höhlen",
        "all Lagrange points" => "alle Lagrange-Punkte",
        "Reading the game's data …" => "Lese die Daten des Spiels …",
        "Game data not read yet: ⚙ › Game & channel on the PC" => "Spieldaten noch nicht gelesen: ⚙ › Spiel & Kanal am PC",
        "May StarMFD read the game's data?" => "Darf StarMFD die Spieldaten lesen?",
        "The game or StarMFD has been updated. For blueprints, materials, places and scan signatures to be right again, StarMFD has to read the game's file Data.p4k once more." => {
            "Das Spiel oder StarMFD wurde aktualisiert. Damit Blueprints, Materialien, Fundorte und Scan-Signaturen wieder stimmen, muss StarMFD die Datei Data.p4k des Spiels noch einmal lesen."
        }
        "Blueprints, materials, places and scan signatures come from the game on this PC. For them StarMFD has to read the game's file Data.p4k once." => {
            "Blueprints, Materialien, Fundorte und Scan-Signaturen kommen aus dem Spiel auf diesem PC. Dafür muss StarMFD die Datei Data.p4k des Spiels einmal lesen."
        }
        "StarMFD reads only while Star Citizen is closed, and never changes that file. What it finds stays on this PC and goes to your own tablet only." => {
            "StarMFD liest nur, solange Star Citizen geschlossen ist, und ändert nie etwas an der Datei. Was es findet, bleibt auf diesem PC und geht nur an dein eigenes Tablet."
        }
        "What else do you want to use?" => "Was möchtest du außerdem nutzen?",
        "Yes, read them" => "Ja, lesen",
        "Typefaces for the signature scanner" => "Schriften für den Signatur-Scanner",
        "the digits as the game draws them, to read the scanner's number off the picture once you switch that on under ⚙ › Game & channel" => {
            "die Ziffern, wie das Spiel sie zeichnet, um die Zahl des Scanners vom Bild abzulesen, sobald du das unter ⚙ › Spiel & Kanal einschaltest"
        }
        "more in contract titles and names of ship components, once you press the button under ⚙ › Texts in the game; switched off, the original comes back" => {
            "mehr in Auftragstiteln und Namen von Schiffskomponenten, sobald du den Knopf unter ⚙ › Texte im Spiel drückst; ausgeschaltet kommt das Original zurück"
        }
        "Waiting until Star Citizen is closed" => "Wartet, bis Star Citizen geschlossen ist",
        "Star Citizen is running. Close it first." => "Star Citizen läuft. Bitte zuerst schließen.",
        "All ships in 3D" => "Alle Schiffe in 3D",
        "made from the game's data, some 240 MB on this PC; without them the instruments show a plain drawing" => {
            "aus den Spieldaten erzeugt, etwa 240 MB auf diesem PC; ohne sie zeigen die Instrumente eine einfache Grafik"
        }
        "Making the 3D models …" => "Erzeuge die 3D-Modelle …",
        "The 3D models could not be made:" => "Die 3D-Modelle ließen sich nicht erzeugen:",
        "StarMFD is already running with this profile. For another window start it with --profile <name>." => {
            "StarMFD läuft mit diesem Profil bereits. Für ein weiteres Fenster starte es mit --profile <name>."
        }
        "The last try failed:" => "Der letzte Versuch ist gescheitert:",
        "Not now" => "Jetzt nicht",
        "You find all of this again under ⚙." => "Du findest das alles später unter ⚙.",
        "The game's data" => "Spieldaten",
        "They are from before the last update." => "Sie stammen von vor dem letzten Update.",
        "Not read yet: blueprints, materials and scan signatures are missing." => "Noch nicht gelesen: Blueprints, Materialien und Scan-Signaturen fehlen.",
        "StarMFD reads Data.p4k only when you allow it, and changes nothing in it." => "StarMFD liest die Data.p4k nur, wenn du es erlaubst, und ändert nichts daran.",
        "Read the game's data" => "Spieldaten lesen",
        "Read and up to date." => "Gelesen und aktuell.",
        "First let StarMFD read the game's data: ⚙ › Game & channel." => "Lass StarMFD zuerst die Spieldaten lesen: ⚙ › Spiel & Kanal.",
        "Scan signature" => "Scan-Signatur",
        "No places known" => "Keine Fundorte bekannt",
        "Where to find it" => "Fundorte",
        "share of the deposits there" => "Anteil an den Vorkommen dort",
        "more places" => "weitere Orte",
        "Nearest first" => "Nächste zuerst",
        "Only" => "Nur",
        "Not found in this system" => "In diesem System nicht zu finden",
        // the calculator on the SCAN page
        "Signature" => "Signatur",
        "Signature scanner" => "Signatur-Scanner",
        "Find materials" => "Materialsuche",
        "Type a number or pin a material" => "Eintippen oder Material anpinnen",
        "Fits exactly" => "Passt genau",
        "Several fit exactly" => "Mehrere passen genau",
        "May become" => "Könnte werden",
        "possible" => "möglich",
        "unusual number" => "seltene Anzahl",
        "No known signature" => "Keine bekannte Signatur",
        "Last scanned" => "Zuletzt gescannt",
        "Type a number" => "Zahl eintippen",
        "Hide the keys" => "Tasten ausblenden",
        "Ships and some other things have none of their own. The closest are:" => "Schiffe und manches andere haben keine feste. Am nächsten liegen:",
        "Hand mining" => "Handabbau",
        "Vehicle mining" => "Fahrzeugabbau",
        "Several materials" => "Mehrere Materialien",
        "Wreckage" => "Wrackteile",
        "They read the same" => "Gleiche Signatur",
        "Usually" => "Meist",
        "together" => "zusammen",
        "to" => "bis",
        "Clear" => "Alles löschen",
        "Delete the last digit" => "Letzte Ziffer löschen",
        "Pin" => "Anpinnen",
        "Unpin" => "Pin lösen",
        "Blueprints that take it" => "Blueprints damit",
        // texts in the game
        "Texts in the game" => "Texte im Spiel",
        "Adds to the texts in the game itself, to contracts and ship components. For that, StarMFD puts a global.ini into the game's folder when you press the button. It is always built from the game's own texts: what other programs changed in that file is replaced. The button also lets StarMFD read those texts in Data.p4k." => {
            "Ergänzt die Texte im Spiel selbst, bei Aufträgen und Schiffskomponenten. Dafür legt StarMFD eine global.ini in den Ordner des Spiels, wenn du den Knopf drückst. Sie entsteht immer aus den Originaltexten des Spiels: Was andere Programme in dieser Datei geändert haben, wird ersetzt. Mit dem Knopf erlaubst du StarMFD auch, diese Texte in der Data.p4k zu lesen."
        }
        "Use StarMFD's texts" => "Texte von StarMFD verwenden",
        "switched off, the original comes back into the game" => "ausgeschaltet kommt das Original zurück ins Spiel",
        "Write again by itself" => "Automatisch neu schreiben",
        "after the game is closed, when you received new blueprints; the first time takes the button" => {
            "nach dem Beenden des Spiels, wenn du neue Blueprints bekommen hast; beim ersten Mal braucht es den Knopf"
        }
        "Nothing of StarMFD is in the game" => "Von StarMFD steht nichts im Spiel",
        "StarMFD's texts are still in the game" => "Die Texte von StarMFD stehen noch im Spiel",
        "Still in the game" => "Noch im Spiel",
        "Blueprints in the title" => "Blueprints im Titel",
        "[BP 2/7]: you have two of the seven; [~BP 2/7]: not every time" => "[BP 2/7]: du hast zwei von sieben; [~BP 2/7]: nicht garantiert",
        "Reputation in the title" => "Ruf im Titel",
        "Route in the title" => "Route im Titel",
        "Shorter freight titles" => "Kürzere Frachttitel",
        "[S direct] [Jr]; direct: only one stop" => "[S direct] [Jr]; direct: nur ein Ziel",
        "Target and risk in bounty titles" => "Ziel und Risiko bei Kopfgeldern",
        "Blueprint list in the description" => "Blueprint-Liste in der Beschreibung",
        "with those you have" => "mit denen, die du hast",
        "Contract details in the description" => "Auftragsdetails in der Beschreibung",
        "difficulty, cooldown" => "Schwierigkeit, Wartezeit",
        "Tags on ship components" => "Kürzel an Schiffskomponenten",
        "Looking for the game …" => "Suche das Spiel …",
        "No game found" => "Kein Spiel gefunden",
        "One moment …" => "Einen Moment …",
        "Not written yet" => "Noch nicht geschrieben",
        "The game has been updated: write the texts again" => "Das Spiel wurde aktualisiert: Texte neu schreiben",
        "Written and up to date" => "Geschrieben und aktuell",
        "Your blueprints or these settings have changed: write the texts again" => "Deine Blueprints oder diese Einstellungen haben sich geändert: Texte neu schreiben",
        "Write into the game" => "In das Spiel schreiben",
        "Restore the original" => "Original wiederherstellen",
        "Written. The game shows it after its next start." => "Geschrieben. Das Spiel zeigt es nach dem nächsten Start.",
        "Restored. The game shows it after its next start." => "Wiederhergestellt. Das Spiel zeigt es nach dem nächsten Start.",
        "Game texts out of date" => "Spieltexte veraltet",
        "The game's data do not know this ship" => "Die Spieldaten kennen dieses Schiff nicht",
        "Data.p4k is not laid out as expected" => "Data.p4k ist anders aufgebaut als erwartet",
        "Only the English texts of the game can be changed" => "Nur die englischen Texte des Spiels lassen sich ändern",
        "The game's folder cannot be written" => "In den Ordner des Spiels kann nicht geschrieben werden",
        "Another program has changed the file since, so it stays as it is" => "Ein anderes Programm hat die Datei seitdem geändert, sie bleibt darum, wie sie ist",
        "Contracts with blueprints you lack" => "Aufträge mit fehlenden Blueprints",
        "All" => "Alle",
        "rep" => "Ruf",
        "of" => "von",
        "missing" => "fehlen",
        "complete" => "vollständig",
        "New address" => "Neue Adresse",
        "Really make a new address?" => "Wirklich eine neue Adresse?",
        "Every device with the old address loses access, home-screen icons included." => {
            "Jedes Gerät mit der alten Adresse verliert den Zugriff, auch Icons auf dem Home-Bildschirm."
        }
        "No local network found. Connect this PC to the tablet's network." => {
            "Kein lokales Netzwerk gefunden. Verbinde diesen PC mit dem Netzwerk des Tablets."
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
