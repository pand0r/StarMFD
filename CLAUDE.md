# StarMFD – project knowledge

Desktop app (Rust, eframe/egui 0.38) for mouse and touch that shows Star Citizen MFDs. The same UI code runs as a WebAssembly client on the iPad (PWA), served by the desktop app's web server. It reacts to the game situation and triggers actions in the game. Explicitly **not** a Stream Deck plugin. The reference was the official plugin `cig-oss/sc-stardeck-plugin`.

## Language

- **English is the primary language** for code, comments, UI texts in the source, CLAUDE.md files, commit messages and docs.
- German exists only as a UI translation (`i18n.rs`).

## Building and testing

- `protoc` (Protobuf compiler) is required: `sc-telemetry-proto` compiles the `.proto` files in its build script.
  - On this machine it is installed via winget at `%LOCALAPPDATA%\Microsoft\WinGet\Packages\Google.Protobuf_Microsoft.Winget.Source_8wekyb3d8bbwe\bin\protoc.exe`.
  - The winget link is missing from the Claude shell's `PATH`, so set `PROTOC` to this path before `cargo`.
- **Web client (iPad):** once, `rustup target add wasm32-unknown-unknown` and `cargo install --locked trunk`.
  - `trunk build --release` writes `dist/` (config `Trunk.toml`, page `web/index.html`). The desktop build embeds `dist/` via `build.rs`, so **trunk first, then cargo**. Without `dist/` the app still builds; the server then reports "not built".
  - On its first run trunk downloads `wasm-bindgen` (matching the version in the lockfile) and `wasm-opt` itself.
- `cargo test`: unit tests for context logic, themes, grid packing, crash heuristic, session stats, demo, icons and i18n. Every skin is drawn without a window in `ui/looks.rs` (no action lost, no overlap, contrast, text size). Plus a real gRPC test against `sc-telemetry-mock` in `telemetry.rs`.
- `cargo run -- --demo`: without the game, with simulated frames.
  - More flags: `--fullscreen`, `--headless` (server mode), `--profile <name>`. Each profile has its own settings and window position under `%APPDATA%\StarMFD-<name>\data\app.ron`.
- A running `starmfd.exe` locks the build on Windows ("Access denied"). Stop only the instances you started yourself first.

## Architecture (`src/`)

| File | Purpose |
|---|---|
| `telemetry.rs` | `Session`: either live (SDK `stream::spawn`, watch channels) or a demo task. The clonable `Link` (channels + sim) triggers actions and is also used by the web server. Native only. |
| `web.rs` | Web server for the iPad (axum, port 8942): embedded `dist/` under `/<token>/`, WebSocket `/<token>/ws` with one `Update` per frame, commands back. Native only. |
| `remote.rs` | Web client counterpart of `telemetry::Session` (same methods) over `ewebsock`, with reconnect. wasm only. |
| `wire.rs` | Protocol desktop ↔ iPad: `Update` and `Command` as `prost::Message`, and `Prefs`, the settings all devices share. |
| `stats.rs` | `Stats`: what a session adds up over time (time in game, earnings, fuel time left, log). `Tracker` counts it in the session's task from every frame; it goes to the iPad in `Update`. Tiles read the newest through `stats::with`. |
| `proto.rs` | `crate::proto::v1`: native the SDK types, on the web the same schemas from `proto/` with prost (see below). |
| `context.rs` | Pure function: frame → `Context` (on foot, EVA, pilot, driver, gunner, crew …) and page list. The operator mode mining/salvage/scan pulls its page to the front. |
| `pages.rs` | Pages as data. `Tile` with `Kind` (Text, Flag, Switch, Mode, Ignition, Button, Widget), optional action and span `w × h`. |
| `readings.rs` | `Data`: what the instruments show, worked out of the frame (shields, flight, fuel, lamps, quantum, weapons, vitals, pulse, contract, power, debug). Thresholds and all reading of game types for drawing live here. |
| `tiles.rs` | What a tile knows and does: presses, holds, the game's answer, favourites, ignition, state changes. Its result is a `TileView`, plain data with every text already resolved ("Starting …", "Hold …", "Sent"). |
| `skin/mod.rs` | The look the player chooses (⚙ › Display › "Theme"): trait `Skin`, list `SKINS`, `install_fonts`. |
| `skin/classic.rs` | "HUD", the default look: grid packing (`pack`), instruments, power panel, `reboot`. |
| `skin/{glass,console,livery,manual}.rs` | "Glass cockpit", "Switch panel", "Livery", "Manual" (day and night). |
| `skin/layout.rs`, `skin/parts.rs` | Shared by the newer skins: pages as blocks (`arrange`), and pieces such as `key`, `words`, `trace`, `ship`. |
| `skin/leaf.rs` | A page that turns like the leaf of a book: bends shapes that were already painted. |
| `paint.rs` | Drawing helpers for every skin: `fitted`/`text_in` (shrink text to the available space), `fit`, `arc`/`glow_arc`, `icon`, `flip`, `plate`, `outline`. |
| `controls.rs` | Controls of the settings sheet. |
| `ui.rs` | Window, status bar, STALE (5 s without a new frame) and DOWNED tracking, 1–3 panels, page choice, settings, saving. `ui/looks.rs` (tests only) runs the app without a window. |
| `theme.rs` | `Theme`: the manufacturers' colours, and the cross-fade (`Fader`). Not the "Theme" of the settings, that is a `Skin`. |
| `debug.rs` | `Monitor`: history of the debug values and heuristic for the server state. |
| `demo.rs` | `Sim`: scenarios, reacts to actions (incl. intermediate states, reactor start). |
| `i18n.rs` | `tr()`: texts are English in the code, German comes from a table. |
| `icons.rs` | Action or label → embedded SVG (`include_image!`). |
| `update.rs` | Self-update via GitHub releases (`self_update`): check at startup in the background, install with a click in the status bar, restart. Not in debug builds. |

## Telemetry: facts from the SDK (tag `sc-5.0.4`)

- gRPC `sc.game.telemetry.v1.GameTelemetryService` on `127.0.0.1:2942`, plaintext, header `authorization: Bearer <passphrase>`. The client takes the passphrase only as a string; it is not read from the game profile.
- Needed in the game (or in `user.cfg`):
  - `server.game.telemetry.enabled = 1`
  - for actions `server.game.telemetry.trigger.actions.enabled = 1`
  - for debug info `server.game.telemetry.debug.displayinfo = 1`
- The SDK crates are not on crates.io, only as a git dependency pinned to a tag. Each SDK version matches a game version. When updating, set all SDK crates to the same tag **and copy `proto/sc/game/telemetry/v1/*.proto` from the new tag**. Reason: `sc-telemetry-proto` pulls in `socket2` via tonic `channel`, which does not build for wasm; the web client compiles the copy with `prost-build`. The test `proto::tests` catches missing fields using the demo frames.
- Situation: `actor.state.locomotion` (ON_FOOT/EVA/SEATED), `crew_role` (PILOT/GUNNER/CREW), `vehicle.state.type` (SPACESHIP/GROUND/GRAVLEV/BOAT); a present `TurretFrame` means gunner. Death and DOWNED start only via events; both are counted in the session's own task from every frame (`fallen_after` in `telemetry.rs`) and go to the iPad as flags. They end on another life event or on health rising by `REVIVED_BY` (a guess): there is no "revived" event for a med pen, and a hospital respawn sent no respawn event (seen in the game, 5.0.4), so the SDK's `LifeEvents` is not used. The UI itself sees only the newest frame, so never read events there.
- Sitting down and getting up: for about 6 s each the game reports SEATED with no crew role, no vehicle and operator mode MINING, even in a ship that cannot mine (logged in the game, 5.0.4, C8R Pisces; other ships not checked). So `context::pages` heeds the operator mode only once the role is there; until then it stays on foot.
- Tracked contract: the game sends `details` once per change, then only the revision. The SDK keeps them (`Receivers::contract`); the session puts them into `Stats` and the UI back into each frame (`Stats::fill`), so readers just use `pages::contract`. The countdown runs against the frame's `game_time_unix_ms`, not the PC clock.
- **A single ship has no id**, only `name`, `class_name` and `manufacturer`: two of the same model look alike. A ship switched off reports 0 hydrogen and leaves quantum fuel out (seen in the game, 5.0.4), so `Stats` holds the last levels above zero until the player gets up; `Data::fuel` shows them (`Tank::held`) and every skin marks them with `paint::remembered`.
- There is **no helmet state** in the SDK: missing air shows only as blood oxygen dropping (alert `O2 LOW`), never as "put your helmet on".
- Shields: `faces` in the order front, back, left, right; 1, 2 or 4 faces. Hull, fuel, boost and quantum progress are values from 0 to 1.
- Intermediate states: `VehicleComponentDeploymentState` (DEPLOYING/RETRACTING) for landing gear, VTOL and transformation; `master_mode.spooled == false` means the switch is in progress.
- **Power distribution (power points) does not exist**, only on/off per system group (`VehiclePowerState`). The power tile therefore deliberately shows only on/off per group.
- Debug info (`GameFrame.debug`) arrives about once per second. The server values are "as last reported by the server", so they freeze when the server is dead. `hitch_count` is no running total: it counts only the second since the report before (recorded in the game, 5.0.4), so `Monitor::hitches_in` sums the reports. A report is new when any server value changed.
- **ATC, docking and hail have no state** in the SDK (neither field nor event). The tile only shows the response to the button press (`TriggerGameActionResponse`): "SENT", "BLOCKED", "TOO FAST" … This applies to all `Kind::Button`. `tiles.rs` reads the result line `action: STATUS` for this (`ack_label`). The status bar shows only refusals, with the tile's label (`pages::label_of`): a switch with a state shows no answer on its tile.
- Action names: see `actions.toml` in the StarDeck repo. At runtime `ListTriggerableActions` is authoritative; tiles only appear if their action is listed there.

## Decisions and reasons

- **Skins: logic and look are separate.** The player picks the look in ⚙ › Display › "Theme"; in the code it is a `Skin`, because `Theme` already means the maker's colours. The default stays the look of 0.3 ("HUD").
  - A skin arranges and paints, nothing more. It gets `TileView` and `Data`, never `Session` or a proto type: so it can neither send an action nor misread a value. Whatever needs the frame goes into `readings.rs` or `tiles.rs`, for all skins at once.
  - **Adding one:** a file in `src/skin/` with `impl Skin`, a line in `SKINS`, the German name in `i18n.rs`. `id()` is stored in the profile (key `theme`) and sent to the iPad, so never change it. The tests in `ui/looks.rs` take every skin from `SKINS` by themselves.
  - `layout` names the tiles it wants where (`Block::Hero`, `Keys`, `Side`); what it does not name follows at the end, what the page lacks is left out. So a new tile in `pages.rs` shows up in every skin without touching any. A tile with an action is never swallowed by a hero.
  - `dress` turns the maker's colours into the skin's own. Type on coloured ground goes through `theme::legible` or `Theme::over`; the test wants 4.5 : 1 for every maker. Only the Switch panel has a table of its own (`PAINT`, one paint per maker, our choice).
  - Every skin fills the same font families (body, `"display"`, `"matrix"`), and only the chosen skin's fonts are loaded. Saira stands behind every body font for signs others lack (↓ ↑).
  - Names and states are written "Landing gear", "On" in the code; the skins that want capitals raise them (`Theme::label`, `word`). Warnings, log lines and names from the game stay as they are.
  - **Page turn** (Manual, `Skin::turn_time`): the old page itself turns, with its print on the front and shining through on the back. `notice_turn` in `ui.rs` keeps what each panel painted in the last frame (only for such a skin), `leaf::turn` tessellates it, cuts it along the bend and moves the pieces; the new page below is live and takes presses at once. An earlier tab turns the leaf back. A change of situation turns two leaves: the old page with its tabs, then a title page (`switch_over`).
  - Looking at skins without a window: `SNAP="glass,2,Aegis,632x740,Ship;manual,0,Drake,372x660,Self,de" SNAP_OUT=out.png cargo test snap -- --ignored` renders each spec (skin, index into `Scenario::ALL`, maker, size, pages joined by `+`; then optionally `de`, `settings` or a held point `x:y`, steps, actions joined by `+`, or `stall`, or `tank`/`turret` for the driver/gunner of an armed ground vehicle) into one PNG.
- **No destructive actions:** `v_self_destruct` and `v_eject` are never offered; a test checks this. `v_power_set_off` is allowed (reversible, requested by the user). Actions that throw something away for good (`pages::HOLD_TO_SEND`, now jettison volatile cargo) fire only after a 1 s hold; a tap shows "HOLD 1 S". While held the tile fills from the left (it shows around the finger) and then says "RELEASE"; it still fires on the release.
- **Tile presses** count only on a real pointer release: a press left over from a tile that vanished mid-press (page switch, iPad offline) is dropped, never sent. Neither is the release that ends a page flick (`flick_at`).
- **Pages:** tabs, or a quick sideways flick over the page (`flick` in `ui.rs`). A panel remembers the page chosen by hand per situation (context + front page), so it is back after a walk on foot and an operator mode still pulls its page to the front. Not stored in the profile.
- **Session stats** (`stats.rs`): everything that needs more than the newest frame (earnings, time in game, fuel time left, the log) is counted in the session's task like DOWNED, never in the UI, and reaches tile readers through the thread-local `stats::with` (they stay `fn(&Frame)`). A new session (reconnect, demo on/off) starts from zero. Fuel time left is the level over the burn rate of the last minute; quantum travel does not count for hydrogen (requested by the user: `jumped`, `Burn::skip`), the estimate from before the jump stays; thresholds are guesses (`shortcut:`). The log (max. 30 lines) goes to the iPad only when it changed (`Stats::has_log`, like the action list).
- **LOG page** (on foot and EVA, third tab): the stats tiles and the log widget. Log lines are an English key plus a name from the game; the key is translated on display (`Entry::text`).
- **CONTRACT page** (`PageId::Mission`; the game's word is contract, requested by the user; last tab in every situation in the game, `context::pages`): only while the game reports a tracked contract; the SDK knows no other accepted ones. Plain text tiles with every field of `ContractDetails` except `contract_id` (a definition id, nothing a player reads); a tile without a value is hidden. The demo always tracks a contract, so the tab is in every screenshot.
- **Alerts** (`pages::alerts`): missile, stall (stick shaker), empty boost, low oxygen, overdose blink in the status bar, so they show on every page. Thresholds are guesses, untested in the game.
- **Missile and hit** (`App::warn` and `Threat` in `ui.rs`; look per skin: `missile`, `hit_edge`, `hit_plate`; band chosen by the user on 2026-12-27 over a full-screen alarm, because the instruments must stay free): they follow the lamps `misl` and `hit` of the warnings tile (`pages::missile`, `hit`), any light, minor or major. When the game uses which is untested. The SDK tells neither distance nor direction, so nothing hints at one.
  - The band lies over the status bar and the bottom row of keys, never over an instrument (`OnScreen::band`: widgets and heroes); where one reaches down to the status bar, the band shrinks to that bar, also for an instrument that is cut off there (the user's choice on 2026-12-27, over a band that stays large). It is an overlay: the page below never moves (a test checks it, also at iPad sizes). The word stands in the middle of the window, in the skins with a border inside the band in the middle of its cell. Decoys and noise left stand beside the word where they are readable (`parts::alarm_parts`).
  - A tap puts it away until the next missile (`Threat::seen`, per device); the status bar goes on blinking MISSILE. It outlasts its lamp by `MISSILE_HOLD`, a hit ends it at once.
  - A hit flashes once per lighting of its lamp (`HIT_TIME`), without its plate while the band is up.
  - Colours by `parts::danger`: red and yellow, for makers whose own colour is red yellow and white. The Switch panel keeps red and amber, it has its own paint.
  - The HUD's band has beams that run towards the word (`sweep` in `classic.rs`; requested by the user, it looked static).
  - Demo scenario "Under attack": a missile every 12 s, then a hit. The other scenarios have neither, so no screenshot catches one by chance.
- **Toast:** a change of the law around the player (armistice, jurisdiction, CrimeStat) is a log line with `notice`; the UI shows new ones for 4 s on a `plate` over the panels (`toast` in `ui.rs`). What was logged before the window joined is not shown.
- **Pause menu** (`GameFrame.menu_open`): pages dim like stale ones; the game filters actions then anyway.
- **Mode buttons** (scan, mining, salvage mode) sit on the SHIP page, not on the mode's own page: that page only comes to the front once the mode is on (requested by the user). The PILOT, SHIP and DRIVE pages have no mode cycle tile: a pilot is in flight mode nearly all the time, and a ground vehicle has none (requested by the user). It stays on the MINING and SCAN pages, as the way back to flight, and on WEAPONS; the SALVAGE page has neither it nor the tractor beam distance (requested by the user). Telemetry does not say which modes a ship has, so mining and salvage mode show only on ships from a name list (`pages::fits`, `MINERS`/`SALVAGERS`; taken once from the Star Citizen Wiki API on 2026-12-20: role mining/salvage or an own mining/salvage arm; add new ships there). The demo names its ship "Demo Prospector" / "Demo Vulture" in those scenarios for that reason. Scan mode shows on every ship.
- **Ground vehicles are no ships** (requested by the user): `pages::ground` (Ground, Gravlev, Boat) decides, for a driver as for a gunner. The SHIP page is then titled VEHICLE (`PageId::title`; same page, same tiles), and every skin draws `parts::vehicle` where a pilot sees the ship (skins ask `Data::ground`): a rover, or a hover bike for Gravlev, both our own drawings. The HUD's speed dial drops ALT, RADAR and V/S there, as in space. A new drawing of the ship needs all three.
- **Ships that mine or salvage** (`pages::industrial`: the name list of the mode buttons, never a ground vehicle) have a silhouette of their own in every skin, with a blunt cab, tool arms and containers (skins ask `Data::industrial`; requested and chosen by the user on 2026-12-25). It keeps the language of the generic ship: one closed outline of straight lines, in the same grid. Earlier drafts missed: shapes of separate parts looked weird, a pointed nose with swept wings looked like a fighter jet. The outline in `parts.rs` and `assets/ships/industrial.svg` must be the same points (a test checks it); the Manual has a side view, a cab window and its own place for the engines.
- **Long presses:** egui forgets a press after 0.8 s; `long_presses` in `tiles.rs` raises that limit, otherwise every hold over 0.8 s (hold-to-send!) is dropped silently. It also doubles the distance a finger may roll (6 → 12 points, a guess) before egui drops the press.
- **Holdable actions** send the real hold duration (`hold_ms`, from 250 ms, max. 10 s). A tap on a holdable action sends a short hold (`TAP_MS`, uncalibrated), not a zero-length press: the game steps e.g. the speed limiter ± only while held (`press` in `tiles.rs`).
- **IFCS `Availability`:** the game sends `enabled: false` also for a system the player switched off (seen with Proximity Assist), contrary to the SDK's "not installed". It reads as OFF.
- **Prox-Assist tile hidden** (`pages.rs`, commented out): with game 5.0.4 `ifcs_proximity_assist` never changes, not even when toggled on the in-game MFD (checked in CIG's Telemetry Viewer). Re-enable once the game reports it.
- **Switches without state:** the game may not report a state although the action works (VTOL on some ships). Such a tile is drawn like a button and shows the game's answer (SENT/BLOCKED). The transformation tile (`needs_value`) only appears while the game reports a transformation state, because the action list is the same for every ship.
- **Theme** by `manufacturer` (substring) or the prefix of `class_name` (`AEGS_…`), because the game can deliver either. Any seat in a vehicle counts, also a passenger's without a crew role (`theme_for`). On foot and for unknown manufacturers: neutral HUD theme. Colours are the values of the game's HUD style per maker (Base, Accent1, Bright, Background; data as of 4.x from a community dump, see `theme.rs`); shapes are our own approximations, not game graphics.
- **Layout** (HUD skin): panels from 480 px width (max. 3), tiles min. 140 × 72 px (touch). `pack()` places multi-cell spans in the first free gap. With too little height it scrolls; the cut-off edge fades under a chevron (`scroll_hint`), because egui's scroll bar never shows on touch. On a cramped page (cells lower than `WARNINGS_TALL_BELOW`) the warnings tile takes two rows, so its lamp names stay readable; the lamp text is as large as the lamp allows, one size for all ten.
- **Never break text mid-word:** `fit()` in `paint.rs` keeps values on one line as long as it has to shrink by at most 60 %; egui would otherwise break after dots ("36." / "8 °C"). In instruments every label shrinks to its space via `fitted`/`text_in`. New widgets must do the same, or something overlaps at some window sizes.
- **Steady text size:** both measure text with every digit as the widest one (`paint::steady`), so the size follows the digit count, not the digits: "36 ms" and "41 ms" are the same size, only "100 ms" may shrink. Measure new number readouts the same way.
- **Readable type:** `MIN_TEXT` in `paint.rs` is the floor. Where a detail would need less, drop the detail (quantum shows fewer lines and puts both bars in one row on a short tile) instead of shrinking it.
- **Animations only for discrete changes** (Flag/Switch/Mode/Ignition): cross-fade, light pulse, LED halo. Measurements (G, speed) change every frame; animated they would appear doubled all the time.
- **Repaint:** by timer (marked `shortcut:`): 20 Hz (telemetry rate) while frames arrive, 4 Hz without, so an idle window costs little. Animations, the pulse curve and the power bus request repaints actively while running.
- **Pulse curve** deliberately calm rather than realistic: soft wave, 0.6 waves/s up to 100 bpm, faster above (max. 2/s), red from 120 bpm. The phase is integrated over time; otherwise the curve jumps at every pulse change.
- **Never animate a font size:** egui keeps every size in its font atlas and clears it only near the maximum texture size. The growing word in `reboot` cost over 200 MB after 37 context switches (measured in the web client).
- **Icons by state:** doors, door lock and lights each have an official off/on icon (`icons::pair`); on change the icon flips like a card (`flip` in `paint.rs`). For animated sizes paint icons via `paint::icon` with a fixed grid size: every new size is otherwise a new texture in the cache. CrimeStat shows the HUD shield with 0–5 stars. Emotes use our own icons (`assets/emotes/`): the game has three for all thirty, so most tiles showed the same hand. The salvage heads and focus modes (fracture, disintegrate) have none in the game's set, so they use our own too (`assets/salvage/`).
- **Emotes:** a listed action is not a working one. CIG's `actions.toml` has 34 emotes; `emote_bow`, `emote_dance`, `emote_sleep` and `emote_taunt` answer but play nothing in the game (5.0.4, tested by the user on 2026-12-21), so they have no tiles. Retest them with a new game version.
- **Emote favourites** (`favs` in `tiles.rs`, storage key `fav_emotes`, shared by all devices): a 1 s hold on an emote tile stars it instead of sending it (`stars`; only a press that stayed in place, so scrolling stars nothing), on the PC also a right-click menu. Favourites lead the SOCIAL page in the order they were starred (`favs_first`); that order is the only sorting, requested as "at least favourites". A right click never sends an action, on any tile.
- **Context switch** (e.g. on foot → pilot): every panel "reboots" (`reboot` in `skin/classic.rs`; the other skins have their own `switch_over`): short flash, a scan line reveals the new page from the top, context name in the middle. Panels staggered by `REBOOT_STAGGER`, duration `REBOOT_TIME`. DEAD and DOWNED use the same look (`casualty`: red wash, scan lines, the word on a `plate`); DOWNED pulses because it can still end.
- **Status bar:** buttons via `bar_button` (tile frame style), also on the status page. Warnings (server health, "ACTIONS OFF", a failed update) open their detail on a tap (`notice`), because hover tooltips never show on touch.
- **"ACTIONS OFF":** in the game with a character but none of the MFD's actions offered: every button tile is hidden then, so the status bar and an empty page say why (`actions_off`).
- **Settings** are a themed side sheet (`settings` in `ui.rs`), not an `egui::Window`: slides in from the right over a dimmed backdrop (click outside or Esc closes). Use its own controls `section`, `caption`, `toggle` (switch), `segmented` and `choices` (grid, for many options) instead of egui checkboxes, radio buttons and combo boxes, so new settings match.
- **Power panel** (SHIP page, HUD skin only, `power` in `skin/classic.rs`; the other skins show the four groups as ordinary switches): an overhead panel instead of separate tiles. Reactor, engines, weapons and shields are lit pushbuttons (`POWER_BUTTONS`: bezel, cap that sinks when pressed, legend above a lit ON/OFF field, amber while the game has not answered). Coolers, life support and radar have no action in the game, so they are flat indicator lamps; a button whose action the game does not list joins them. `power_layout` gives drawing and hit-testing the same rects: square buttons, the lamps beside them or below, whichever leaves the buttons larger, the whole block centred. The tile is one row high and takes a second one only on cramped pages (`POWER_TALL_BELOW`), like the warnings tile; a fixed two rows left it mostly empty. Each button is its own press zone inside the tile (`press_zone` in `tiles.rs`, the one press path tiles use too). Coolers, life support and radar should always run, so every skin puts them on `Theme::off` while they are off (requested by the user): red, yellow for makers whose own colour is red. Their actions have no tiles, so `pages::all_actions` and `label_of` add them from `POWER_BUTTONS` (iPad allowlist, demo).
- **Ignition button (`Kind::Ignition`):** label and action depend on the reactor state (`Tile::current`). "Running" means `powerplants && engines`: a cold ship already reports the reactor on and the PWR lamp nominal (seen in the game, 5.0.4). StarDeck shows no state for flight ready at all. The sequence runs on the UI side until the game reports the target state (max. 10 s).
- **Smooth Motion:** only doubles the displayed client FPS (frame generation); frame times stay real.
- **Server crash detection** (`debug.rs`) is a heuristic, not a game signal. The thresholds are estimates (`shortcut:`) and untested against real crashes. It is also unclear whether the universe clock comes from the server or the client. A crash warning also appears with the debug page hidden, "strained" only with it shown.
- **Language:** the default UI language is English. Write new visible texts in English and add the German translation in `i18n.rs`; anything missing from the table shows in English in the German UI too.
- **Passphrase** is stored in plain text in the eframe profile (loopback secret; the game stores it the same way).
- **iPad client (PWA):** the same UI code as wasm instead of a second UI, so nothing drifts apart. Differences via `cfg(target_arch = "wasm32")` in `ui.rs` (struct `Host` native only).
  - Web server off by default (⚙ › iPad / Browser). Access only with a random token in the path (QR code in ⚙) and only from loopback, private and link-local addresses: telemetry stays in the local network. "New address" in ⚙ makes a new token, which locks out every device with the old one. Switching the server off also closes open iPad sockets (they end when the `Server`'s watch sender drops). Without a network route the ⚙ shows a hint instead of a loopback QR code.
  - **Server mode** (⚙ or `--headless`, stored in the profile): no MFDs on the PC, only status, URL/QR and the number of connected iPads. Repaints at 2 Hz so the game keeps the GPU; the iPad gets its data straight from the telemetry task anyway. Server mode always switches the web server on.
  - The server pings every client each second and drops it after 5 s of silence (an iPad in standby sends no close). Browsers answer pings themselves; that keeps the client count right. A send stuck for 3 s (`STUCK`) drops the client too, otherwise the loop would hang in it and never reach that check.
  - A start waits up to 2 s for the port (`bind`): after "New address" or a restart for an update the old server frees it a moment later.
  - `Update::version`: the page reloads itself when the desktop app has another version (after an update), once per version (sessionStorage), so a stale `dist/` causes no reload loop. Clients up to 0.3.1 don't know the field and need one manual reload.
  - Actions from the iPad only if they are in `pages::all_actions()` (never self-destruct/eject). They go straight from the WebSocket task to the game without a UI detour; `TCP_NODELAY` is on.
  - The action list (~2 KB) goes to the iPad first and then only when it changed (`Update::has_actions`); the client keeps the last one (`keep_actions`).
  - **Settings are the same on every device** (requested by the user): everything under ⚙ › Display plus the emote favourites (`wire::Prefs`). `Host::prefs`, a watch channel, holds them; the web server sends them first and after every change, a change on an iPad comes back as a `Command`, and `App::sync` (in `logic`) compares both sides with what was last exchanged. The last change wins; an iPad that connects takes the PC's, unless something was changed on it while the PC was out of reach. Its localStorage is only a copy for the start. A new display setting goes into `Prefs`, `App::prefs` and `App::set_prefs`. The page chosen per panel stays per device, and so do separate `--profile` windows.
  - Besides those, the iPad ⚙ shows the host's demo controls. Address and passphrase stay on the PC; the passphrase never goes over Wi-Fi.
  - Install hint: opened in a browser tab (not from the home screen) on iOS/Android, `web/index.html` shows a closable HTML overlay with the "add to home screen" steps. Plain JS outside the wasm app, so its EN/DE texts are inline, not in `i18n.rs`. Not remembered: it shows on every browser visit.
  - Commands go to the PC as hex text (`Command::to_text`), never binary: `ewebsock` 0.8 switches its receiving side to blobs on a binary send and then leaks a `FileReader` per message.
  - The socket is read in `App::logic` (`Session::poll`), which also runs while the page is hidden.
  - A lost WebGL context reloads the page (`web/index.html`); eframe does not recover and stays black.
  - No HTTPS: over `http://` in the LAN there is neither a service worker nor wake lock. "Add to Home Screen" still works; against dimming only "Auto-Lock: Never" on the iPad helps.
  - No WebGPU without a secure context; egui-wgpu falls back to WebGL2.

## License and trademarks (Star Citizen Developer Terms)

- Free and non-commercial only, only for Star Citizen. Own name, no CIG logos and no manufacturer logos.
- The README contains the line "unofficial and independent". License texts are in `LICENSES/`, notices in `NOTICE`.
- Tools that connect to the game may only send documented, player-triggered commands; telemetry stays local.
- Support and privacy contact: GitHub Issues (stated in the README). Do not add a private email.
- Our own code is MIT (`LICENSE`); the CIG terms apply additionally to the SDK and icons.
- Icons, fonts and the app icon: see `assets/CLAUDE.md`.

## egui/eframe 0.38 quirks

- `App::ui(&mut self, ui, frame)` instead of `update`; panels with `egui::Panel::bottom(..).show(ui, ..)`; `Id::unique` instead of the deprecated `Id::new`; `ui.scope_id()` instead of `ui.id()`.
- Send fullscreen only on change (`ViewportCommand::Fullscreen`); sent every frame it disturbs the window and input.
- While the window is minimized eframe calls only `App::logic`, never `App::ui`. Whatever the iPad needs from the app (demo on/off) is handled in `logic`; `ctx.request_repaint()` from another thread wakes it.
  - `ctx.input(|i| i.time)` stands still then; use `App::clock` (from `raw_input_hook`) in `logic`. The crash monitor is fed there (`App::watch`), so its sums and curves have no gap; `logic` asks for its own next run every 500 ms for that.
- Own font family `"display"` (Orbitron) with fallback to the body chain, so characters like °, ›, — and ● still render. Icons via `egui_extras::install_image_loaders` (feature `svg`), white SVGs coloured with `tint`.

## Repo, releases, updates

- Repo: `https://github.com/pand0r/StarMFD` (public), branch `main`.
- Release: bump the version in `Cargo.toml`, add its `## X.Y.Z` entry to `CHANGELOG.md` (1–7 short `- ` lines a player notices, then the same in German under `### Deutsch`; a test fails without either), commit, `git tag vX.Y.Z`, push the tag. `.github/workflows/release.yml` (tests on every push to `main`; third-party actions pinned to commit hashes) checks tag == Cargo version, tests, builds the web client (trunk) first, then the exe, and publishes `starmfd-vX.Y.Z-x86_64-pc-windows-msvc.zip` (exe in the zip root).
- The same job builds the installer `starmfd-vX.Y.Z-setup.exe` with Inno Setup (`installer/starmfd.iss`, installed on the runner via choco). It installs per user into `%LOCALAPPDATA%\Programs\StarMFD` without admin rights, so the self-update can still replace the exe; never move it to "Program Files". Keep its `AppId`.
- `self_update` picks the asset by the target triple in its name and compares semver (leading `v` allowed). So do not change asset names or the zip layout, or installed copies won't find updates any more. The installer's name must not contain the triple. An installed copy updates from the zip like a portable one (the version shown under Windows "Apps" then stays the installed one).
- Changelog: the app embeds `CHANGELOG.md` and shows its own version's entry in ⚙ › Updates (`update::whats_new`). The workflow publishes the same entry as the release notes; for a waiting update the app shows the `- ` lines of those notes instead. German lives in the changelog itself, not in `i18n.rs`: an installed copy cannot know the texts of a later release.
- The update does not use `self-replace` (inside `self_update`): its helper, a copy of the exe under a random name that deletes itself, made Bitdefender's behaviour monitor quarantine the whole app (`Atc4.Detection`, 0.3.0). `self_update` downloads to `starmfd.new.exe` instead (`bin_install_path`), then `update::swap` renames the running exe to `starmfd.old.exe` and the new one into place. `update::sweep` removes the parked exe at a later start, and the `.starmfd.<random>.__selfdelete__.exe` leftovers of older versions. Whether Bitdefender accepts this is untested (first real run: the update from 0.3.1).
- The exe is not signed (SmartScreen notice on first start).
- Website (GitHub Pages from `main` › `/docs`): `docs/index.html`, one static file for beginners, reusing `docs/screenshots/` and a copy of the OFL fonts in `docs/fonts/`. The share preview `docs/social.png` (1200 × 630) is rendered from `docs/social.html` with headless Edge (command in its header). The download buttons ask the GitHub API for the latest release (button: installer, `a.dl-zip` links: portable zip) and fall back to `/releases/latest`, so a release needs no page edit. Feature changes go into README and the page.
  - Section "Six themes": the panel wears the theme picked in it. One set of CSS values per theme (`[data-look]`) dresses the panel and its button in the picker; a new theme needs such a set, a line in `looks`, its font in `docs/fonts/` and a `theme-<id>.png`.
- README and website images: `docs/screenshots/` (see "Screenshots" below), banner `docs/banner.svg` (Orbitron embedded).

## Screenshots (README and website)

Retake them after any change that shows in them (tiles, instruments, status bar, themes, tabs):

```powershell
cargo build
pwsh scripts/screenshots.ps1
```

`pwsh scripts/screenshots.ps1 pilot touch` retakes only those. The script holds the list (file, size, scenario, manufacturer); keep this table in step with it. It starts one demo instance per shot with the profile `shots`, sizes the client area exactly, captures with `PrintWindow` and stops the instance. About 2 min in all.

| File | Size | Shows | Used in |
|---|---|---|---|
| `pilot.png` | 1600 × 760 | Pilot, Aegis, three panels | README hero, website hero and gallery, `docs/social.html` → `docs/social.png` |
| `onfoot.png` | 1280 × 720 | On foot, neutral theme, SELF and SOCIAL | README gallery, website gallery |
| `mining.png` | 1280 × 720 | Mining, Argo, mining page in front | README gallery, website gallery |
| `gunner.png` | 1280 × 720 | Gunner, Crusader | README gallery, website gallery |
| `server.png` | 1600 × 800 | Server crash, Drake, debug page on the third panel | README gallery, website gallery |
| `touch.png` | 600 × 900 | Pilot, Aegis, one panel, portrait | README, website gallery |
| `ipad.png` | 768 × 1024 | On foot, one panel, iPad format | website, "Use your iPad" |
| `theme-hud.png` | 1280 × 720 | Pilot, Anvil, theme HUD | README themes, website "Six themes" |
| `theme-glass.png` | 1280 × 720 | Pilot, Aegis, theme Glass cockpit | README themes, website "Six themes" |
| `theme-console.png` | 1280 × 720 | Pilot, Drake, theme Switch panel | README themes, website "Six themes" |
| `theme-livery.png` | 1280 × 720 | Pilot, Crusader, theme Livery | README themes, website "Six themes" |
| `theme-manual.png` | 1280 × 720 | Pilot, Origin, theme Manual (day) | README themes, website "Six themes" |
| `theme-night.png` | 1280 × 720 | Pilot, Esperia, theme Manual (night) | README themes, website "Six themes" |

- `docs/social.png` (share preview) embeds `pilot.png`; the script renders it again with headless Edge.
- Keep file names and sizes: `docs/index.html` has width and height of every image in its markup (hero, iPad, gallery list `shots`, themes list `looks`).
- A new screenshot needs a line in the script, a row here, and its place in `README.md` and/or `docs/index.html`.
- The script sets the state through `SHOT_*` environment switches (`demo::shot`): start scenario, manufacturer, theme, debug page shown and in front on the third panel, one panel, gear up (`SHOT_FLYING`, on in every shot: a ship with its gear down counts as landed, so all speed readouts would show 0). They exist in debug builds only. A state they cannot reach (open settings, a pressed tile) still needs a temporary change in code.
- `ipad.png` is the desktop app in iPad format, not the web client: same UI code, but it shows the FULLSCREEN button the web client lacks.

## Workflow and pitfalls (Windows)

- **Line endings:** Python writes CRLF on Windows. Always use `open(..., 'w', newline='\n')`. `.gitattributes` enforces LF.
- **Checking the UI without clicks:** synthetic mouse clicks don't reliably reach the window, computer use is not available. What works:
  - Screenshot via Win32 `PrintWindow(hwnd, hdc, 2)`. This works even when the window is covered and doesn't bring it to the front. `CopyFromScreen` instead captures whatever is on top, often the user's browser.
  - State for a screenshot: the `SHOT_*` switches of debug builds (see "Screenshots"); anything else temporarily in code, then build, capture, restore the file and rebuild.
  - `Process.MainWindowHandle` can return a 16 px helper window right after start, which captures as a black image: wait until the window is wider than that (`scripts/screenshots.ps1` does).
  - Window size via `SetWindowPos` with `SWP_NOACTIVATE`. **PowerShell does not distinguish `$h` from `$H`.** A parameter `$H` (height) gets overwritten by `$h = …MainWindowHandle`. That produced an absurd window height and a wgpu crash ("Surface width and height must be within the maximum supported texture size") that looked like an app bug.
- Use separate profiles for test runs (`--profile shotN`; the screenshot script uses `shots`) so the user's settings stay untouched. A profile with preset values can be prepared via `app.ron`, e.g. `{"lang": "de", "demo": "1", "debug": "1"}`.
- The user likes to try things in the running demo in parallel; screenshots may therefore show open settings or a maximised window.

## Open / not verified

- The iPad client is only tested in a browser on the PC, not on a real iPad (touch, home screen, waking from standby).
- Operation with the real game (context switches, actions, intermediate states, debug values) is untested.
- The crash heuristic is not calibrated.
- Theme overrides per ship (`class_name`) and a page editor are deliberately not built.
