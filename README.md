# StarMFD

MFD-Anzeige für Star Citizen auf einem zweiten Bildschirm, Tablet-Monitor oder Touch-Display. Bedienung mit Maus oder Touch, im Fenster oder im Vollbild.

> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.

## Was es tut

- Liest die offizielle lokale Telemetrie des Spiels (`127.0.0.1:2942`) über das Star Citizen SDK.
- Erkennt, was du gerade tust (zu Fuß, EVA, Pilot, Fahrer, Schütze, Crew, Mining/Salvage/Scan), und zeigt passende Seiten: SELF, SOZIAL, PILOT, FAHRT, SCHIFF, WAFFEN, IFCS, MINING, SALVAGE, SCAN.
- Schaltet Dinge im Spiel (Fahrwerk, Power, Lichter, Quantum, IFCS, Emotes …), aber nur, wenn du eine Kachel antippst, und nur Aktionen, die das Spiel freigibt. Selbstzerstörung und Schleudersitz werden nie angeboten.
- Das Aussehen folgt dem Hersteller des Fahrzeugs, in dem du sitzt. Zu Fuß ist es neutral im Stil des HUD. Farben und Formen sind eigene Annäherungen, keine Spielgrafiken.
- Das Layout passt sich der Fenstergröße an: 1 bis 3 MFDs nebeneinander (oder fest 1), die Kachelgröße wächst mit.
- Grafische Instrumente (Schildflächen, Tacho, Kompass, Vitalringe, EKG …) und die offiziellen Icons aus dem Spiel.
- Sprache wählbar über ⚙: Englisch (Standard) oder Deutsch.
- Debug-Seite (über ⚙ zuschaltbar): FPS (optional × 2 für Smooth Motion), Frame-Zeiten, VRAM, Ping, Paketverlust, Server-FPS, Shard. Braucht im Spiel „Game Telemetry Debug Info“ bzw. `server.game.telemetry.debug.displayinfo = 1`.
- Server-Crash-Verdacht: Aus Server-FPS, eingefrorenen Server-Werten, ausbleibenden Daten, Ping und Paketverlust schätzt die App, ob der Server gerade abstürzt, und warnt in der Statusleiste. Das ist eine Heuristik, kein Signal vom Spiel.
- Die Telemetrie verlässt deinen PC nicht.

## Einrichten

1. In der `user.cfg` im Spielordner:
   ```
   server.game.telemetry.enabled = 1
   server.game.telemetry.trigger.actions.enabled = 1
   ```
2. Spiel starten, Passphrase unter *Options > Comms, FOIP, VR & Head Tracking* kopieren.
3. StarMFD starten, über ⚙ die Passphrase eintragen und *Verbinden* drücken.

Ohne Spiel ausprobieren: `starmfd --demo` (oder ⚙ > Demo-Modus, dort Situation und Hersteller wählen).

## Bedienung

| | |
|---|---|
| Vollbild | F11 oder Button *VOLLBILD*, Start mit `--fullscreen` |
| MFDs im Fenster | ⚙ > *Auto (1–3)* oder *1* |
| Mehrere Fenster/Monitore | `starmfd --profile links`, `starmfd --profile rechts` … jedes Profil speichert eigene Einstellungen und Fensterposition |
| Halten | Haltbare Aktionen (Ping, Scan) senden die Haltedauer mit |

Einstellungen liegen im eframe-Profilordner (`%APPDATA%\StarMFD…`). Die Passphrase steht dort im Klartext, so wie das Spiel sie auch in seinem Profil ablegt.

## Bauen

Voraussetzungen: Rust ≥ 1.88 und `protoc` (Protobuf-Compiler) im `PATH`, z. B. `winget install Google.Protobuf`.

```
cargo run --release -- --demo
cargo test
```

## Lizenz

Nutzt die Crates des [Star Citizen SDK](https://github.com/cig-oss/starcitizen-sdk) unter den *Star Citizen Developer Terms and Licence* (siehe `LICENSES/` und `NOTICE`): kostenlos, nicht-kommerziell, nur für Star-Citizen-Projekte.

- `assets/icons/`: offizielle Star-Citizen-Icons aus dem StarDeck-Plugin, unter der CIG-Asset-Lizenz (`assets/icons/LICENSE.md`). Sie dürfen nur in kostenloser Software für Star Citizen verwendet und nicht einzeln weitergegeben werden. Für unsere Kopien sind sie umbenannt und weiß eingefärbt.
- `assets/fonts/`: Orbitron und Saira Condensed unter der SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).

Support und Datenschutz-Kontakt: *bitte vor einer Veröffentlichung eintragen* (von der Lizenz für Tools gefordert, die sich mit dem Spiel verbinden).
