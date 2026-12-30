# assets/ – icons, fonts and app icon

Everything here is embedded into the exe (`include_bytes!`/`include_image!`, the .ico as resource); the app reads nothing from here at runtime.

## Icons (`icons/`)

- Source: `cig-oss/sc-stardeck-plugin`, folder `tools/sc-icons/` (about 200 official game icons, 64×64 SVG). The SDK itself only contains an app icon.
- License: CIG asset license (`icons/LICENSE.md`, also `LICENSES/LicenseRef-CIG-Assets.txt`). Use in free software for Star Citizen is allowed. Conditions:
  - keep the notice with the files,
  - do not redistribute the icons on their own or as an asset pack,
  - sell nothing and put no features behind a paywall,
  - do not give the impression the tool is made by CIG.
- **No logos:** the license only covers copyright, not trademarks. The folders `1-logo` and `11-makers` (manufacturer logos) are therefore deliberately left out.
- Our copies are renamed (file name = action name or short name) and **recoloured white**:
  - Some originals have dark or coloured fills (#231F20, #010202, red, green …). Tinted with `tint` they would come out almost black.
  - Some paths have no fill at all, which defaults to black.
  - So every hex fill is set to `#FFFFFF`, and every `<svg>` element has `fill="#FFFFFF"` as default. The change is noted at the end of `icons/LICENSE.md`.
- **Adding an icon:**
  1. Copy the SVG from `tools/sc-icons/<category>/<action>__<name>.svg` to `icons/<key>.svg`.
  2. Recolour it white as described above.
  3. Add a match arm in `src/icons.rs`. The key is the action; for tiles without an action, the (English) label.
- **State icons:** `lights_off`/`lights_on` have a function of their own in `icons.rs`, and `Motion` in `tiles.rs` says how the tile goes from one to the other.
- **Landing gear:** `landing_wheel` and `landing_arrow` are the two shapes of `v_toggle_landing_system`, split so the tile can turn the arrow alone (`icons::landing_gear`, up = retracted). The whole icon stays for the tile without a reported state.
- **CrimeStat:** in the original, shield outline and stars are separate layers (`9-law/crimestat__…_outline.svg`, `…_N_star.svg`, `…_tick_neutral.svg`). `crimestat_0`…`crimestat_5` are composed from them (outline + tick or N stars).
- **Ship images:** the licensed set only has the generic `ship` (`3-ship/ship_status__ui_icon_vehicle_ship.svg`). Per-ship images (website, game files) are not covered by the license; the 3D models of the ships are therefore made on the player's own PC (`src/gamemodel.rs`) and never shipped.

## Emote icons (`emotes/`)

- Our own drawings, MIT like the code; no CIG material. They live outside `icons/` so the CIG licence file there does not seem to cover them, and the other way round.
- Reason: the official set has three emote icons (hand, heart, figure) for thirty emotes.
- One file per action (`emote_wave.svg` …), 64 × 64, white, like the official icons. Add a match arm in `src/icons.rs` (`emote!`) for a new one; a test checks that every emote tile has an icon of its own.
- **Look:** a marine in generic armour, mostly as a half figure, doing the gesture. Chosen by the user on 2026-12-22 out of five directions. Earlier sets missed: stick figures were too plain, round shoulders and a ball helmet looked like another game's heroine, faces as discs looked cheap.
- **Tones** are white at four strengths (`fill-opacity`), so one tint colours them in every theme: helmet and gloves full, shoulders and forearms next, trunk and an arm that only hangs quiet, the visor weakest. Helmet and hands must carry the picture; a brighter trunk hides the gesture in a small tile.
- **Signs:** a gesture that is not clear by itself gets one plain sign at full strength in a free corner (motion lines, speech bubble, note, heart, drops, chevrons, `#!`). Keep it 2 units away from the figure.
- **Sit** is on the ground with the knees drawn up, never on a box or a chair: that is how the game plays it (said by the user twice).
- Pairs share a form: agree / disagree (thumb up / down), attention / at ease (down to the shins; arms at the sides / legs apart).
- **They are generated, do not edit the paths by hand.** `design/emotes/` (git-ignored, only on the maintainer's machine) holds the tool (a posed 3D model, traced into curves), the other four directions and a README. After a change run its `export.mjs` and copy `icons/ruestung/*.svg` here.
- Judge them at tile size, not large: about 36 px in the HUD (`classic.rs` gives emotes a larger share of the tile than other icons), 28 px and up in the others. The set is about 290 KB; an icon of 10 KB takes well under a millisecond to rasterise.

## Helmet icons (`helmet/`)

- `on`, `hand`, `hip`, `off`: the marine of the emotes and where his helmet is, for the helmet tile. Our own drawing, MIT, 64 × 64, white. Picked by the user on 2026-12-30 out of three directions (the others: the game's icon with a sign, and only the helmet with what holds it).
- The helmet is the only bright part, so it carries the picture; man and suit stay dim. On and off come close to the head, or they looked alike at 28 px.
- On the hip he is seen **from behind** (the user's wish): that is where the helmet hangs in the game.
- Generated like the emotes: `design/emotes/tool/helm.mjs`, then `node helm-export.mjs` there and copy `design/helm/marine/*.svg` here (git-ignored, with the other two directions).
- Without a known place (no line in the log yet) the tile keeps the official `toggleEquipHelmet`, as do the helmet warning and the armour of the blueprints.

## Visor icons (`visor/`)

- `wipe_0` … `wipe_10`: a glove wipes the visor of a helmet, for "Wipe visor". `wipe_0` is the icon, the others are the way of the hand to the far side; the tile plays them there and back once for each press (`Motion::Wipe`). Right of the hand the glass is clean, so on the way back it leaves it clean behind. Our own drawing, MIT, 64 × 64, white. Picked by the user on 2026-12-30 out of three (the others: the marine with his glove, a shine with drops); the animation was their wish.
- Whole pictures, not layers: the dark rim around the fingers is a gap in the helmet behind them.
- Generated: `design/emotes/tool/wipe.mjs`, then `node wipe-export.mjs` there and copy `design/wipe/wipe_*.svg` here (git-ignored).

## Figure (`body/`)

- A marine like the one of the emotes, standing, from the front, as a line drawing for the SELF page of the theme Manual (requested by the user: the two should look alike). Same helmet and gloves, but a person in a soft suit with human proportions and few plates: the emotes' fully plated body looked like a robot in outline (user feedback). Two files, because outlines (`lines`) and glass (`visor`) get different tints. Our own drawing, MIT.
- Generated like the emotes: `design/emotes/tool/body.mjs` (git-ignored). `figure` in `skin/manual.rs` places the numbered notes by hand, so check them after a change.

## Ships (`ships/`)

- `industrial`: the ship that mines or salvages, from above, nose up, white, on the 64 × 64 grid of `icons/ship.svg`. Our own drawing, MIT. Its points stand in `skin/parts.rs` too (`INDUSTRIAL`), because some skins draw the outline; a test compares them.

## Salvage icons (`salvage/`)

- Our own drawings, MIT like the code, in their own folder for the same reason as the emotes. The official set has no icon for the salvage heads and their focus modes.
- `fracture` (a ship breaking in two), `disintegrate` (a beam drawing the shards into its emitter), `heads_all` / `heads_left` / `heads_right` (two heads side by side, the unfocused one at 30 % opacity). A head is only the dish, seen from above and facing up (lip, four segments, a short base), with a faint beam that draws in shards; the housing behind the dish made it look like an engine (user feedback). 64 × 64, white; match arms via `salvage!` in `src/icons.rs`. A test checks that every salvage tile has an icon.

## Doors (`doors/`)

- `frame`, `left`, `right`: a sliding door, closed, in three layers, so the tile can move the leaves apart (`icons::doors`). Our own drawing, MIT, 64 × 64, white; the website draws the same one. The tile without a reported state keeps the official `v_toggle_all_doors`.

## Lock (`lock/`)

- A padlock in two layers, so the tile can sink the `shackle` (drawn open) into the body (`door`). Our own drawing, MIT, 64 × 64, white; the website draws the same one.

## Ports (`ports/`)

- `ship`, `left`, `right`: a ship from above and the weapons at its wings, docked, in three layers, for "Toggle ports". Our own drawing, MIT, 64 × 64, white.

## Fonts (`fonts/`)

- All under the SIL OFL 1.1 (`fonts/OFL.txt`, with the copyright line of each). Orbitron and Saira Condensed were copied from `crates/sc-streamdeck/assets/fonts/` in the StarDeck repo, the others from `github.com/google/fonts` (folder `ofl/`), unmodified.

| Theme | Labels | Large type |
|---|---|---|
| HUD | Saira Condensed SemiBold | Orbitron Medium |
| Glass cockpit | B612 Regular | B612 Bold |
| Switch panel | National Park 600 | National Park 800; dot matrix: Doto 900 |
| Livery | Saira Condensed SemiBold | Saira Extra Condensed ExtraBold |
| Manual | Barlow Semi Condensed SemiBold | Barlow Semi Condensed Bold |

- National Park and Doto are variable fonts; `skin::Face::weight` picks the weight.
- The CIG font `CIGGEOCON.otf` there is under the CIG asset license and is not used.
- Every font lacks some characters. The family chain in `skin::install_fonts` therefore falls back to the theme's label font, Saira and the egui default fonts. Still check new special characters in a screenshot.

## App icon (`app/` and `web/`)

- The project's own icon (compass ring, arrow, star), supplied by the user as `StarMFD-Icons.zip`. Source `app/StarMFD.svg`; no CIG material in it.
- `app/StarMFD.ico` (16–256 px, the small sizes are simplified by hand) goes into the exe as Windows resource via `winresource` in `build.rs`. It needs the resource compiler from the Windows SDK, which comes with the MSVC toolchain.
- The window icon is set separately (`with_icon` in `main.rs`, from `web/icon-192.png`); otherwise eframe shows its own egui logo in the title bar.
- PWA files in `web/`, copied to `dist/` by trunk (`copy-file` in `web/index.html`):
  - `icon-192.png`, `icon-512.png`: rounded corners with transparency (`purpose: any`, favicon).
  - `maskable-512.png`: square, opaque, motif inside the safe zone; Android crops it to its own shape.
  - `apple-touch-icon.png` (180 px): square and opaque on purpose, iOS rounds the corners itself. Transparent corners would turn black on the home screen.
