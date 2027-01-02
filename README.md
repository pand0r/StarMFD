<p align="center">
  <img src="docs/banner.svg" alt="StarMFD – multi-function displays for Star Citizen" width="100%">
</p>

<p align="center">
  <a href="https://github.com/pand0r/StarMFD/releases/latest"><img src="https://img.shields.io/github/v/release/pand0r/StarMFD?style=for-the-badge&labelColor=050A14&color=5AA9FF&label=release" alt="Latest release"></a>
  <a href="https://github.com/pand0r/StarMFD/releases"><img src="https://img.shields.io/github/downloads/pand0r/StarMFD/total?style=for-the-badge&labelColor=050A14&color=3FE0B0" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-windows-FFC233?style=for-the-badge&labelColor=050A14" alt="Windows">
  <a href="https://discord.gg/fNS6yaMdSc"><img src="https://img.shields.io/badge/community-discord-5865F2?style=for-the-badge&labelColor=050A14" alt="Discord"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-B98CFF?style=for-the-badge&labelColor=050A14" alt="MIT"></a>
</p>

<p align="center"><b><a href="https://pand0r.github.io/StarMFD/">→ Website with a step-by-step guide for beginners</a></b></p>

<p align="center">
  <b>Turn a second screen, tablet monitor or touch display into the cockpit panels of your ship.</b><br>
  StarMFD reads the game's official local telemetry, knows what you are doing and shows the right MFD pages –<br>
  tap a tile and it flips the switch in the game.
</p>

<p align="center"><sub>This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games.</sub></p>

<p align="center">
  <img src="docs/screenshots/pilot.png" alt="Three MFDs side by side while piloting an Aegis ship" width="100%">
</p>

## ◢ Features

|  |  |
|---|---|
| **🧭 Knows where you are** | On foot, EVA, pilot, driver, gunner, crew, mining, salvage or scanning – StarMFD detects the situation and brings up the matching pages: SELF, SOCIAL, LOG, BLUEPRINTS, PILOT, DRIVE, SHIP or VEHICLE, WEAPONS, IFCS, MINING, SALVAGE, SCAN. While you track a contract, a CONTRACT page joins them with its title, objective, client and time left; a tap on the contract on the SELF page opens it. |
| **👆 Touch to act** | Landing gear, power, lights, quantum, IFCS, doors, emotes … one tap sends the action to the game. Hold an emote for a second (or right-click it) to make it a favourite; favourites come first. A tap on the helmet hangs it on your armour, a long press takes it in your hand. Only actions the game allows are shown, and only when *you* press them. Self-destruct and eject are never offered. |
| **🎨 Looks like your ship** | The colours and shapes follow the manufacturer of the vehicle you are sitting in – Aegis, Drake, Anvil, Origin, MISC, Argo and many more. On foot you get a neutral HUD look. |
| **🖼️ Six themes** | Pick the look you like under ⚙ › *Display* › *Theme*: the HUD, a glass cockpit, a panel full of switches, bold liveries, or the ship's manual by day and by night. Each one arranges every page in its own way and still wears your ship's colours. [See them all](#-themes). |
| **📟 Real instruments** | Shield faces, speed and altitude, compass, fuel bars, warning lamps, quantum spool, vitals rings and a calm heart-rate line – drawn live, not just numbers. |
| **⏱️ Keeps count** | The tracked contract with its countdown and progress, what you earned this session and per hour, how long the fuel lasts at the current burn, and a log of where you went and what happened: contracts completed, aUEC received and spent, blueprints, deaths, ships boarded (⚙ › *Display* chooses what it shows). An incoming missile puts a band across the bottom of every page, with the decoys and noise you have left, and a hit makes the edge of the window flash. Without your helmet where there is no air, a warning fills the whole window and an alarm sounds, on the PC, on the iPad or on both (⚙ › *Display*); the SELF page shows with a picture whether it is on your head, in your hand or on your hip. Stall, empty boost, low oxygen and an overdose blink in the status bar; leaving an armistice zone or a new CrimeStat pops up over the panels. |
| **🚀 Your own ship in 3D** | The instruments show the very ship you sit in as a small 3D model, drawn in the style of the theme. Put the landing gear out, and the view tilts down behind the ship, shows legs and doors moving and stays there until the gear is up again. Switch VTOL on, and the thrusters turn as they do in the game. In NAV mode the shields run out, and their ring closes and fills while the quantum drive spools up. In quantum travel you see the ship from behind too, with streaks of light rushing past it. The models are made on your PC from your own game files, if you allow it; otherwise you see a plain drawing. |
| **📐 Tracks your blueprints** | The BLUEPRINTS page shows which crafting blueprints you have and which are missing, by kind, size and class, with the material, the crafting time and the contracts that give each one. New ones are picked up from the game's log the moment you receive them, earlier ones from the logs the game has kept; anything older you tick off by hand. Put several on the crafting plan and it adds up the material; for every mineral you see where to find it and what can be made from it. A search field finds a blueprint by its name or kind. The page stays a tab while you sit in a ship or vehicle (not on a screen as narrow as a phone's), unless you switch that off under ⚙ › *Blueprints*. On foot the CONTRACT page also shows what your tracked contract may give and which contracts still have something for you. |
| **📡 Reads scan signatures** | In scan mode, open the *signature scanner* and type the number your scanner shows, on its keys or on the PC's keyboard: from the first digit on, StarMFD tells what it may be and how many lie together. *Find materials* goes the other way: every mineral, plant and part with the places to get it, how common it is there and what is nearest to you. Pin up to three you are looking for; both share the pins. If you like, StarMFD reads the number off the game's picture itself (⚙ › *Game & channel* › *Scanner*, off by default): the matches come up without typing, and the last five scans stay below. It reads only mining and salvage signatures, a ship's it leaves alone. |
| **📝 Better contract texts** | If you like, StarMFD adds to the contract texts in the game itself: how many of the blueprints a contract may give you already have, the reputation, the route, whether a bounty is on a ship or on foot, and in the description the blueprints, difficulty and waiting time. Ship components carry their kind, size, grade and class in front of the name. Pick what you want under ⚙ › *Texts in the game* and press *Write into the game*; *Restore the original* takes it back. After new blueprints StarMFD writes them again by itself once you close the game (can be switched off). English game only; write again after a game patch. |
| **🖥️ Fits any screen** | 1 to 3 MFDs side by side, tiles grow with the window, big touch targets, window or fullscreen. Switch pages with the tabs or a sideways swipe. Run several windows with their own profile on several monitors. |
| **🛰️ Server watch** | Optional server info page with FPS, frame times, VRAM, ping, packet loss and server FPS. A heuristic warns you when the server looks like it is about to crash. |
| **📱 iPad as MFD** | Use an iPad (or any tablet browser) as a touch MFD: StarMFD serves the very same display over your local network. Scan the QR code, add it to the home screen, and taps go straight to the game. |
| **⬆️ Updates itself** | Checks GitHub for a new release at start and every hour. One click downloads it, replaces the app and restarts. |
| **🔒 Stays local** | Telemetry is read from `127.0.0.1`. It only leaves your PC if you switch on the iPad server, and then only to devices in your local network that know the secret link. |

## ◢ Gallery

<p align="center">
  <img src="docs/screenshots/quantum.png" alt="Quantum travel in the theme Glass cockpit: the ship seen from behind, streaks of light rushing past it" width="100%"><br>
  <sub><b>Quantum travel</b> – your ship from behind, streaks of light rushing past it</sub>
</p>

| | |
|:---:|:---:|
| <img src="docs/screenshots/onfoot.png" alt="On foot: vitals, pulse, location and emotes"><br><sub>**On foot** – vitals, pulse, location, emotes</sub> | <img src="docs/screenshots/mining.png" alt="Mining in an Argo ship"><br><sub>**Mining** – the operator mode moves its page to the front</sub> |
| <img src="docs/screenshots/gunner.png" alt="Gunner seat in a Crusader ship"><br><sub>**Gunner** – weapons, gimbal and fire modes</sub> | <img src="docs/screenshots/server.png" alt="Drake ship with the server info page showing a server crash warning"><br><sub>**Server watch** – debug page with crash suspicion</sub> |
| <img src="docs/screenshots/blueprints.png" alt="Blueprint collection by kind, next to the tracked contract and the blueprints it may give"><br><sub>**Blueprints** – your collection, and what the tracked contract may give (made-up examples)</sub> | <img src="docs/screenshots/scan.png" alt="Signature scanner in a MISC ship: two digits typed, four materials they may stand for"><br><sub>**Signature scanner** – type a number, see what it may be (made-up examples)</sub> |

<p align="center">
  <img src="docs/screenshots/touch.png" alt="Single MFD on a narrow portrait touch display" width="360"><br>
  <sub><b>Portrait touch display</b> – one MFD, large tiles</sub>
</p>

## ◢ Contract texts in the game

Switched on under ⚙ › *Texts in the game*, written when you press the button. From then on StarMFD writes them again by itself after you close the game, when you received new blueprints; *Write again by itself* switches that off. Every part has a switch of its own, and one switches all of it off and brings the original back. These titles are made up; the tags look exactly like this.

| Before | With StarMFD | What it tells |
|---|---|---|
| Small cargo haul | `[S direct] [Jr] Area18 to Lorville [+200 Rep]` | Size of the cargo, one stop each, for hauler rank Junior, route, reputation |
| Medium cargo haul | `[M] [Mem] Everus Harbor to Area18 +2 [+350 Rep]` | The same with two more stops |
| Wanted: Jax Moreno | `[Ship] [HRT] Wanted: Jax Moreno [BP 2/7] [+500 Rep]` | In your ship, high-risk target; gives one of seven blueprints, you have two |
| Wanted: Rhea Stone | `[FPS] [LRT] Wanted: Rhea Stone [~BP 0/3] [+150 Rep]` | On foot, low-risk target; `~`: not every contract with this title gives a blueprint |
| Bulwark | `[SHLD S2 B IND] Bulwark` | A ship component: shield, size 2, grade B, industrial |

The description lists the blueprints, those you have marked as yours, with the difficulty, the waiting time and the reputation. [Try it on the website](https://pand0r.github.io/StarMFD/#contracts).

## ◢ Themes

Switch them any time under ⚙ › *Display* › *Theme*. Every picture shows the same two pages, each in a ship of another manufacturer.

| | |
|:---:|:---:|
| <img src="docs/screenshots/theme-hud.png" alt="Theme HUD: glowing frames, round gauges and large tiles in an Anvil ship"><br><sub>**HUD** – the look StarMFD starts with (Anvil)</sub> | <img src="docs/screenshots/theme-glass.png" alt="Theme Glass cockpit: the ship in the ring of its shields, with speed and altitude tapes, in an Aegis ship"><br><sub>**Glass cockpit** – your ship between speed and altitude tapes (Aegis)</sub> |
| <img src="docs/screenshots/theme-console.png" alt="Theme Switch panel: dials, toggle switches and rockers in a Drake ship"><br><sub>**Switch panel** – dials, toggle switches, a gear lever (Drake)</sub> | <img src="docs/screenshots/theme-livery.png" alt="Theme Livery: huge numbers on solid colour in a Crusader ship"><br><sub>**Livery** – huge numbers on your ship's colours (Crusader)</sub> |
| <img src="docs/screenshots/theme-manual.png" alt="Theme Manual (day): technical drawings with dimension lines in an Origin ship"><br><sub>**Manual (day)** – technical drawings and checklists (Origin)</sub> | <img src="docs/screenshots/theme-night.png" alt="Theme Manual (night): the same drawings on dark paper in an Esperia ship"><br><sub>**Manual (night)** – the same handbook on dark paper (Esperia)</sub> |

## ◢ Quick start

1. **Download** from [Releases](https://github.com/pand0r/StarMFD/releases/latest): either the installer `starmfd-…-setup.exe` (per user, no admin rights, start menu entry) or the portable `starmfd-…-windows-msvc.zip`, which you unzip anywhere and start with `starmfd.exe`. Both update themselves the same way. New to this? The [website](https://pand0r.github.io/StarMFD/) walks you through every step.
   <sub>The app is not code-signed, so Windows SmartScreen may ask once: *More info → Run anyway*.</sub>
2. **Enable telemetry** in the game, either in the options or in `user.cfg` in your game folder:
   ```ini
   server.game.telemetry.enabled = 1
   server.game.telemetry.trigger.actions.enabled = 1
   # optional, for the server info page:
   server.game.telemetry.debug.displayinfo = 1
   ```
3. **Connect:** start the game, copy the passphrase from *Options › Comms, FOIP, VR & Head Tracking*, paste it in StarMFD under ⚙ and press *Connect*.

At the first start StarMFD asks whether it may read the game's data on your PC. That is for blueprints, materials and scan signatures. Three switches in the question choose what else you want to use: 3D models of all ships, the game's typefaces for reading the signature scanner, and StarMFD's texts in the game. It reads only while Star Citizen is closed. Everything else works without it, and you can change all of it later under ⚙.

No game running? Start `starmfd.exe --demo`, or turn on ⚙ › *Demo* › *Demo mode* and pick a situation and a manufacturer.

## ◢ Usage

| | |
|---|---|
| Fullscreen | `F11`, the *FULLSCREEN* button, or start with `--fullscreen` |
| Theme | ⚙ › *Display* › *Theme* |
| MFDs per window | ⚙ › *Display* › *Auto (1–3)* or *1*, on each device for itself |
| LIVE, HOTFIX, PTU … | StarMFD follows the channel you started last in the launcher; ⚙ › *Game & channel* pins one. LIVE and HOTFIX share your blueprints and the passphrase, every test server has its own, as well as its own texts in the game |
| Signature scanner, materials | On the SCAN page while your ship is in scan mode. On the PC just type: digits open the scanner, letters narrow down *Find materials* |
| Reading the scanner by itself | ⚙ › *Game & channel* › *Scanner*: *Light* for most setups, *Full screen* if it says it gets no picture. StarMFD then looks at a small part of the game's picture three times a second while you scan. This is not part of the game's interface for tools, and Cloud Imperium has not said whether programs may read the picture; that is why it is off until you switch it on |
| Helmet | A tap hangs it on your armour, holding the tile for a second takes it in your hand. Another tap puts it back on. For the tap StarMFD presses the game's own key (left `Alt + H`), because the telemetry service can only take it in the hand. Your key is another one, or you don't want that? ⚙ › *Game & channel* › *Helmet* |
| Keyboard | In fullscreen, taps and clicks on the MFDs leave the keyboard with the game. To type in StarMFD then, switch to it with `Alt+Tab`; in the settings and in the blueprint search a click is enough |
| Blueprint tracker | ⚙ › *Blueprints*: switch it off, keep its page out of the ship, or delete the list |
| Server mode (iPad only) | ⚙ › *Tablet / Browser* › *Server mode* or start with `--headless`: no MFDs on the PC, only the link, the QR code and the connected iPads |
| Several windows / monitors | `starmfd --profile left`, `starmfd --profile right` … each profile keeps its own settings and window position. Only StarMFD without a profile renews the texts in the game by itself |
| Hold actions | Holdable actions (ping, scan) send how long you held the tile |
| Language | ⚙ › *Display* › English or Deutsch |
| Server info page | ⚙ › *Display* › *Server info* (optionally × 2 FPS for Smooth Motion / frame generation) |

## ◢ iPad

1. In StarMFD on the PC: ⚙ › *Tablet / Browser* › *serve on the local network*. A link and a QR code appear.
2. Scan the QR code with the iPad camera (iPad and PC in the same network). The MFD opens in Safari.
3. *Share › Add to Home Screen*: from now on it starts like an app, in fullscreen.
4. On the first start Windows may ask whether StarMFD may use the network: allow **private networks**.
5. Set *Settings › Display & Brightness › Auto-Lock* on the iPad to *Never* while playing. Over a plain local `http://` link the page cannot keep the screen awake by itself.

The iPad shows exactly what the PC shows, with its own page choice. Settings are made on the PC and hold for every device. Favourite emotes and pinned materials can be changed on the iPad too, and all follow. Only the number of MFDs per window is each device's own. If the page ever looks out of date, press ⚙ › *Load the page again* on the iPad. Address and passphrase stay on the PC. StarMFD has to keep running on the PC (the window may be minimized). Only using the iPad? Switch on ⚙ › *Tablet / Browser* › *Server mode* or start with `--headless`. The link contains a random key; anyone in your network who has it can press your buttons, so do not share it.

## ◢ Updates

StarMFD asks GitHub for the latest release at start and then every hour. When a newer version exists, an **UPDATE vX.Y.Z** button appears in the status bar; one found at start is also offered in a window with what is new. Click it, wait a moment, then press **RESTART**. The check can be switched off under ⚙ › *Updates & info*, where you also find what the last five versions changed. Downloads are verified against the checksum GitHub publishes for the release file.

## ◢ Privacy

- Game telemetry is read from the game on your own PC (`127.0.0.1:2942`) and never sent anywhere.
- Where your helmet is comes from the game's own log file (`Game.log`), because the telemetry does not say it. StarMFD finds the folder through the RSI Launcher's log. The blueprints you receive come from the same log and the older ones beside it, and so do the contracts you complete. All of them are only read, and nothing in them leaves your PC except the helmet's place, your blueprints and the titles of those contracts, to your own iPad.
- The lists of blueprints, minerals and contracts, the 3D models of the ships, and the digits for reading the signature scanner, come from your own `Data.p4k`. StarMFD asks before it reads that file, the first time and again after every patch; it changes nothing in it, and reading takes a few seconds in the background. The result stays on your PC and goes only to your own iPad. You choose whether it also makes 3D models of all ships: about half a minute and 120 MB in `%APPDATA%\StarMFD\data\ships`, and whether it takes the digits. No model comes with StarMFD. For the scanner it also brings small patterns of digits of its own, made from pictures of the game; they work without `Data.p4k`.
- StarMFD opens `Data.p4k` only while Star Citizen is closed. If the game runs, it waits, and it stops when you start the game. During play it only reads the log, `Game.log`, and looks whether its own `global.ini` is still in place.
- StarMFD changes nothing in the game's folder until you press *Write into the game*. Then it puts a `global.ini` into `data\Localization\english`, the place Cloud Imperium opened for community translations, and the line `g_language = english` into `user.cfg` if it is missing. After that it renews only its own `global.ini`, when you received new blueprints and closed the game, unless you switch off *Write again by itself*. The original texts are read from your own `Data.p4k`, which stays untouched. A file that was there before is kept and comes back with *Restore the original*, or when you switch the texts off. Do that before you uninstall StarMFD: the texts would stay in the game, and new ones would show as raw keys after its next patch.
- The only outside connection is the update check to `api.github.com` (and the download from GitHub when you click update). It sends nothing about you or the game. You can turn it off.
- The iPad server is off by default. When on, it listens on port 8942, answers only devices from your local network (private, loopback and link-local addresses) and only under the secret link. The passphrase is never sent to the iPad.
- Actions go through the telemetry service of the game, with one exception: a tap on the helmet tile presses the game's helmet key once, and only in Star Citizen. Cloud Imperium has not said whether programs may do that; ⚙ › *Game & channel* › *Helmet* switches it off. Nothing else presses keys, and no keys are recorded: StarMFD looks at the keyboard only while you set that key.
- Settings, including the passphrase, are stored in plain text in `%APPDATA%\StarMFD…`, just as the game stores it in its own profile.

## ◢ Build from source

You need Rust ≥ 1.89 and `protoc` (the Protobuf compiler) in your `PATH`, e.g. `winget install Google.Protobuf`.

```sh
cargo run --release -- --demo
cargo test
```

The iPad client is the same code compiled to WebAssembly. Build it first; the desktop build embeds `dist/`:

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
trunk build --release
cargo build --release
```

**Releasing:** bump `version` in `Cargo.toml`, commit, then `git tag vX.Y.Z && git push origin vX.Y.Z`. The [release workflow](.github/workflows/release.yml) builds `starmfd.exe` on Windows and publishes it as a GitHub release, where every installed copy will find it.

## ◢ License & credits

- StarMFD's own code: [MIT](LICENSE).
- Uses the crates of the [Star Citizen SDK](https://github.com/cig-oss/starcitizen-sdk) under the *Star Citizen Developer Terms and Licence* (see [`LICENSES/`](LICENSES) and [`NOTICE`](NOTICE)): free, non-commercial, for Star Citizen projects only.
- `assets/icons/`: official Star Citizen icons from the StarDeck plugin under the CIG asset licence ([`assets/icons/LICENSE.md`](assets/icons/LICENSE.md)). They may only be used in free software for Star Citizen and must not be redistributed on their own. Our copies are renamed and recoloured white.
- `assets/emotes/`, `assets/salvage/`, `assets/doors/`, `assets/lock/`, `assets/ports/`, `assets/body/`, `assets/ships/`: the emote, salvage, door, lock and port icons, the figure of the Manual and the silhouette of mining and salvage ships are our own drawings, MIT like the code.
- Blueprints, minerals and contracts of the game are not part of StarMFD: it reads them from your own installation. `assets/sample.tsv` holds made-up examples.
- `assets/fonts/`: Orbitron, Saira, B612, Barlow, Doto and National Park under the SIL Open Font License 1.1 ([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt), also in [`LICENSES/`](LICENSES)).
- Theme colours and shapes are our own approximations, not game graphics. No CIG or manufacturer logos are included.
- Star Citizen, Roberts Space Industries and Cloud Imperium are trademarks of Cloud Imperium Games.

## ◢ Support

Questions, bugs, ideas: come to the [Discord](https://discord.gg/fNS6yaMdSc) (English and German), or open an [issue](https://github.com/pand0r/StarMFD/issues). Privacy concerns: please open an issue.
