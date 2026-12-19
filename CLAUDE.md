# StarMFD – Projektwissen

Desktop-App (Rust, eframe/egui 0.38) für Maus und Touch, die Star-Citizen-MFDs darstellt. Sie reagiert auf die Spielsituation und löst Aktionen im Spiel aus. Ausdrücklich **kein** Stream-Deck-Plugin. Referenz war das offizielle Plugin `cig-oss/sc-stardeck-plugin`.

## Bauen und Testen

- `protoc` (Protobuf-Compiler) ist Pflicht: `sc-telemetry-proto` kompiliert die `.proto`-Dateien im Build-Skript.
  - Auf dieser Maschine liegt er per winget unter `%LOCALAPPDATA%\Microsoft\WinGet\Packages\Google.Protobuf_Microsoft.Winget.Source_8wekyb3d8bbwe\bin\protoc.exe`.
  - Der winget-Link fehlt im `PATH` der Claude-Shell, deshalb vor `cargo` `PROTOC` auf diesen Pfad setzen.
- `cargo test`: Unit-Tests für Kontextlogik, Themes, Raster-Packing, Crash-Heuristik, Demo, Icons und i18n. Dazu ein echter gRPC-Test gegen `sc-telemetry-mock` in `telemetry.rs`.
- `cargo run -- --demo`: ohne Spiel, mit simulierten Frames.
  - Weitere Flags: `--fullscreen`, `--profile <name>`. Jedes Profil hat eigene Einstellungen und Fensterposition unter `%APPDATA%\StarMFD-<name>\data\app.ron`.
- Die laufende `starmfd.exe` sperrt den Build unter Windows („Zugriff verweigert“). Vorher nur die selbst gestarteten Instanzen beenden.

## Architektur (`src/`)

| Datei | Aufgabe |
|---|---|
| `telemetry.rs` | `Session`: entweder live (SDK `stream::spawn`, watch-Kanäle) oder Demo-Task. Löst Aktionen aus, erkennt veraltete Daten (5 s). |
| `context.rs` | Reine Funktion: Frame → `Context` (zu Fuß, EVA, Pilot, Fahrer, Schütze, Crew …) und Seitenliste. Der Operator-Modus Mining/Salvage/Scan zieht seine Seite nach vorn. |
| `pages.rs` | Seiten als Daten. `Tile` mit `Kind` (Text, Flag, Switch, Mode, Ignition, Button, Widget), optionaler Aktion und Span `w × h`. |
| `widgets.rs` | Gezeichnete Instrumente (Schilde, Flug, Kompass, Treibstoff, Warnlampen, Quantum, Waffen, Vitalwerte, Puls, Energie, Debug-Kacheln). Dazu die Helfer `fitted`/`text_in` (Text auf verfügbaren Platz schrumpfen) und `arc`/`glow_arc`. |
| `ui.rs` | Fenster, Statusleiste, 1–3 Panels, Raster-Packing (`pack`), Kachel-Rendering, Animationen, Einstellungen, Schriften. |
| `theme.rs` | Hersteller-Themes und Überblendung (`Fader`). |
| `debug.rs` | `Monitor`: Verlauf der Debug-Werte und Heuristik für den Server-Zustand. |
| `demo.rs` | `Sim`: Szenarien, reagiert auf Aktionen (inkl. Zwischenzustände, Reaktor-Start). |
| `i18n.rs` | `tr()`: Texte stehen auf Deutsch im Code, Englisch kommt aus einer Tabelle. |
| `icons.rs` | Aktion bzw. Label → eingebettetes SVG (`include_image!`). |
| `update.rs` | Selbst-Update über GitHub-Releases (`self_update`): Check beim Start im Hintergrund, Installation per Klick in der Statusleiste, Neustart. Nicht in Debug-Builds. |

## Telemetrie: Fakten aus dem SDK (Tag `sc-5.0.4`)

- gRPC `sc.game.telemetry.v1.GameTelemetryService` auf `127.0.0.1:2942`, Klartext, Header `authorization: Bearer <Passphrase>`. Der Client nimmt die Passphrase nur als String; sie wird nicht aus dem Spielprofil gelesen.
- Im Spiel (bzw. in der `user.cfg`) nötig:
  - `server.game.telemetry.enabled = 1`
  - für Aktionen `server.game.telemetry.trigger.actions.enabled = 1`
  - für Debug-Infos `server.game.telemetry.debug.displayinfo = 1`
- Die SDK-Crates gibt es nicht auf crates.io, nur als Git-Abhängigkeit, auf einen Tag gepinnt. Jede SDK-Version passt zu einer Spielversion. Beim Update alle SDK-Crates auf denselben Tag setzen.
- Situation: `actor.state.locomotion` (ON_FOOT/EVA/SEATED), `crew_role` (PILOT/GUNNER/CREW), `vehicle.state.type` (SPACESHIP/GROUND/GRAVLEV/BOAT), `TurretFrame` vorhanden heißt Schütze. Tod nur über Events (`LifeEvents` im SDK); DOWNED zählt die UI selbst mit.
- Schilde: `faces` in der Reihenfolge Front, Back, Left, Right; 1, 2 oder 4 Flächen. Hülle, Treibstoff, Boost und Quantum-Fortschritt sind Werte von 0 bis 1.
- Zwischenzustände: `VehicleComponentDeploymentState` (DEPLOYING/RETRACTING) für Fahrwerk, VTOL und Transformation; `master_mode.spooled == false` heißt, der Wechsel läuft.
- **Energieverteilung (Powerpoints) gibt es nicht**, nur An/Aus pro Systemgruppe (`VehiclePowerState`). Die Energie-Kachel zeigt deshalb bewusst nur einen An/Aus-Bus.
- Debug-Infos (`GameFrame.debug`) kommen etwa 1×/s. Die Server-Werte gelten „as last reported by the server“, frieren bei einem toten Server also ein.
- Aktionsnamen: siehe `actions.toml` im StarDeck-Repo. Maßgeblich ist zur Laufzeit `ListTriggerableActions`; Kacheln erscheinen nur, wenn die Aktion dort gelistet ist.

## Entscheidungen und Begründungen

- **Keine destruktiven Aktionen:** `v_self_destruct` und `v_eject` werden nie angeboten; ein Test prüft das. `v_power_set_off` ist erlaubt (reversibel, vom Nutzer gewünscht).
- **Haltbare Aktionen** senden die echte Haltedauer (`hold_ms`, ab 250 ms, max. 10 s).
- **Theme** nach `manufacturer` (Teilstring) oder dem Präfix der `class_name` (`AEGS_…`), weil das Spiel beides liefern kann. Zu Fuß und bei unbekanntem Hersteller: neutrales HUD-Theme. Farben und Formen sind eigene Annäherungen, keine Spielgrafiken.
- **Layout:** Panels ab 480 px Breite (max. 3), Kacheln min. 140 × 72 px (Touch). `pack()` belegt Mehrfach-Spans in der ersten freien Lücke. Bei zu wenig Höhe wird gescrollt.
- **Text nie mitten im Wort umbrechen:** `fit()` in `ui.rs` hält Werte einzeilig, solange höchstens 60 % verkleinert werden muss; egui würde sonst nach Punkten umbrechen („36.“ / „8 °C“). In Instrumenten schrumpft jede Beschriftung per `fitted`/`text_in` auf ihren Platz. Neue Widgets müssen das auch tun, sonst überlappt bei manchen Fenstergrößen etwas.
- **Animationen nur bei diskreten Wechseln** (Flag/Switch/Mode/Ignition): Überblendung, Lichtimpuls, LED-Hof. Messwerte (G, Speed) ändern sich jeden Frame; animiert würden sie dauerhaft doppelt erscheinen.
- **Repaint:** pauschal 20 Hz (Telemetrie-Rate, als `shortcut:` markiert). Animationen und die Pulskurve fordern solange aktiv Repaints an.
- **Pulskurve** bewusst ruhig statt realistisch: weiche Welle, 0,6 Wellen/s bis 100 bpm, darüber schneller (max. 2/s), rot ab 120 bpm. Die Phase wird über die Zeit integriert; sonst springt die Kurve bei jeder Pulsänderung.
- **Zünd-Button (`Kind::Ignition`):** Label und Aktion hängen vom Reaktorzustand ab (`Tile::current`). Die Sequenz läuft UI-seitig, bis das Spiel den Zielzustand meldet (max. 10 s).
- **Smooth Motion:** verdoppelt nur die angezeigten Client-FPS (Frame Generation); Frame-Zeiten bleiben echt.
- **Server-Crash-Erkennung** (`debug.rs`) ist eine Heuristik, kein Spielsignal. Die Schwellen sind Schätzungen (`shortcut:`) und mit echten Abstürzen ungeprüft. Unklar ist auch, ob die Universums-Uhr vom Server oder vom Client kommt. Eine Crash-Warnung erscheint auch bei ausgeblendeter Debug-Seite, „unter Last“ nur bei eingeblendeter.
- **Sprache:** Standard ist Englisch. Neue sichtbare Texte auf Deutsch schreiben und in `i18n.rs` ergänzen; was in der Tabelle fehlt, erscheint auch in der englischen UI auf Deutsch.
- **Passphrase** steht im Klartext im eframe-Profil (Loopback-Geheimnis; das Spiel speichert sie ebenso).

## Lizenz und Marken (Star Citizen Developer Terms)

- Nur kostenlos und nicht-kommerziell, nur für Star Citizen. Eigener Name, keine CIG-Logos und keine Herstellerlogos.
- In der README steht die Zeile „unofficial and independent“. Lizenztexte liegen in `LICENSES/`, Hinweise in `NOTICE`.
- Tools, die sich mit dem Spiel verbinden, dürfen nur dokumentierte, vom Spieler ausgelöste Befehle senden; Telemetrie bleibt lokal.
- Support- und Datenschutz-Kontakt: GitHub Issues (steht in der README). Keine private E-Mail eintragen.
- Eigener Code steht unter MIT (`LICENSE`); die CIG-Bedingungen gelten zusätzlich für SDK und Icons.
- Icons und Schriften: siehe `assets/CLAUDE.md`.

## egui/eframe 0.38: Eigenheiten

- `App::ui(&mut self, ui, frame)` statt `update`; Panels mit `egui::Panel::bottom(..).show(ui, ..)`; `Id::unique` statt des deprecated `Id::new`; `ui.scope_id()` statt `ui.id()`.
- Fullscreen nur bei Änderung senden (`ViewportCommand::Fullscreen`); jeden Frame gesendet stört es Fenster und Eingaben.
- Eigene Schriftfamilie `"display"` (Orbitron) mit Fallback auf die Body-Kette, damit Zeichen wie °, ›, — und ● weiter rendern. Icons über `egui_extras::install_image_loaders` (Feature `svg`), weiße SVGs per `tint` eingefärbt.

## Repo, Releases, Updates

- Repo: `https://github.com/pand0r/StarMFD` (öffentlich), Branch `main`.
- Release: Version in `Cargo.toml` erhöhen, committen, `git tag vX.Y.Z`, Tag pushen. `.github/workflows/release.yml` prüft Tag == Cargo-Version, testet, baut und veröffentlicht `starmfd-vX.Y.Z-x86_64-pc-windows-msvc.zip` (exe im Zip-Root).
- `self_update` wählt das Asset über das Target-Triple im Namen und vergleicht Semver (führendes `v` erlaubt). Asset-Namen und Zip-Aufbau deshalb nicht ändern, sonst finden installierte Kopien kein Update mehr.
- Die exe ist nicht signiert (SmartScreen-Hinweis beim ersten Start).
- README-Screenshots: `docs/screenshots/`, Banner `docs/banner.svg` (Orbitron eingebettet). Neue Screenshots wie unten beschrieben per `PrintWindow`.

## Arbeitsweise und Stolpersteine (Windows)

- **Zeilenenden:** Python schreibt unter Windows CRLF. Immer `open(..., 'w', newline='\n')` verwenden. Die `.gitattributes` erzwingt LF.
- **UI prüfen ohne Klicks:** Synthetische Mausklicks erreichen das Fenster nicht zuverlässig, Computer-Use ist nicht verfügbar. Bewährt hat sich:
  - Screenshot per Win32 `PrintWindow(hwnd, hdc, 2)`. Das geht auch, wenn das Fenster verdeckt ist, und holt es nicht nach vorn. `CopyFromScreen` fotografiert dagegen, was gerade obenauf liegt, oft den Browser des Nutzers.
  - Szenario oder Zustand für den Screenshot temporär im Code setzen (z. B. Startszenario in `Sim::new`), bauen, fotografieren, Datei wiederherstellen und neu bauen.
  - Fenstergröße per `SetWindowPos` mit `SWP_NOACTIVATE`. **PowerShell unterscheidet nicht zwischen `$h` und `$H`.** Ein Parameter `$H` (Höhe) wird von `$h = …MainWindowHandle` überschrieben. Das ergab eine absurde Fensterhöhe und einen wgpu-Absturz („Surface width and height must be within the maximum supported texture size“), der wie ein App-Fehler aussah.
- Für Testläufe eigene Profile verwenden (`--profile shotN`), damit die Einstellungen des Nutzers unangetastet bleiben. Ein Profil mit gesetzten Werten lässt sich per `app.ron` vorbereiten, z. B. `{"lang": "de", "demo": "1", "debug": "1"}`.
- Der Nutzer probiert gern parallel in der laufenden Demo; Screenshots können deshalb geöffnete Einstellungen oder ein maximiertes Fenster zeigen.

## Offen / nicht geprüft

- Betrieb mit dem echten Spiel (Kontextwechsel, Aktionen, Zwischenzustände, Debug-Werte) ist ungetestet.
- Die Crash-Heuristik ist nicht kalibriert.
- Theme-Überschreibungen pro Schiff (`class_name`) und ein Seiten-Editor sind bewusst nicht gebaut.
