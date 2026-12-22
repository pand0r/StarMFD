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
- **State icons:** for toggles with an off/on variant (`door_closed`/`door_open`, `door_unlocked`/`door_locked`, `lights_off`/`lights_on`) the pair goes into `icons::pair`.
- **Landing gear:** `landing_wheel` and `landing_arrow` are the two shapes of `v_toggle_landing_system`, split so the tile can turn the arrow alone (`icons::landing_gear`, up = retracted). The whole icon stays for the tile without a reported state.
- **CrimeStat:** in the original, shield outline and stars are separate layers (`9-law/crimestat__…_outline.svg`, `…_N_star.svg`, `…_tick_neutral.svg`). `crimestat_0`…`crimestat_5` are composed from them (outline + tick or N stars).
- **Ship images:** the licensed set only has the generic `ship` (`3-ship/ship_status__ui_icon_vehicle_ship.svg`). Per-ship images (website, game files) are not covered by the license.

## Emote icons (`emotes/`)

- Our own drawings, MIT like the code; no CIG material. They live outside `icons/` so the CIG licence file there does not seem to cover them, and the other way round.
- Reason: the official set has three emote icons (hand, heart, figure) for thirty emotes.
- One file per action (`emote_wave.svg` …), 64 × 64, white, like the official icons. Add a match arm in `src/icons.rs` (`emote!`) for a new one; a test checks that every emote tile has an icon of its own.
- Figures are a stylised character in generic armour, with no detail (requested by the user; stick figures were too plain, round shoulders and a ball helmet looked like another game's heroine): angular helmet with a wide visor cut out, chest plate tapering to the waist, hip plate, angular shoulder plates that taper into the arm and turn only halfway with it, fists, boots widening to the ground. Limbs are one continuous stroke each (arms 4.6, legs 5.2, round joints), so elbows and knees have no seams; plates are polygons with slightly rounded corners (0.6 to 0.8). Hard corners where two parts meet look unfinished at large sizes. The parts read through their gaps (helmet / chest, chest / hip, arm / body, between the legs): keep each gap at 1.6 units or more, smaller ones vanish at tile size. Side views (bow, sit) move the visor to the facing side. Thumbs, hands and faces are plain filled shapes.
- Faces (laugh, angry, cry, whistle …) are solid discs with the features cut out through an SVG `<mask>` (resvg draws it); the first outline circles looked cheap next to the solid hands and figures (user feedback). The small ones (whistle, burp, flirt, smell) carry their sign at the top right. Give every mask its own id.
- Sit is on the ground with the knees drawn up, as the game plays it, and drawn 1.2 times as large because the crouched figure fills only half the grid.
- Paired meanings share a form: agree / disagree (thumb up / down), point / come (arrow away from / towards the figure).

## Salvage icons (`salvage/`)

- Our own drawings, MIT like the code, in their own folder for the same reason as the emotes. The official set has no icon for the salvage heads and their focus modes.
- `fracture` (a ship breaking in two), `disintegrate` (a beam drawing the shards into its emitter), `heads_all` / `heads_left` / `heads_right` (two heads side by side, the unfocused one at 30 % opacity). A head is only the dish, seen from above and facing up (lip, four segments, a short base), with a faint beam that draws in shards; the housing behind the dish made it look like an engine (user feedback). 64 × 64, white; match arms via `salvage!` in `src/icons.rs`. A test checks that every salvage tile has an icon.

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
