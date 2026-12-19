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

## Fonts (`fonts/`)

- Orbitron Medium (numbers, tabs; family `"display"`) and Saira Condensed SemiBold (labels), both under the SIL OFL 1.1 (`fonts/OFL.txt`). Copied from `crates/sc-streamdeck/assets/fonts/` in the StarDeck repo.
- The CIG font `CIGGEOCON.otf` there is under the CIG asset license and is not used.
- Orbitron lacks some characters. The family chain in `ui::install_fonts` therefore falls back to Saira and the egui default fonts. Still check new special characters in a screenshot.

## App icon (`app/` and `web/`)

- The project's own icon (compass ring, arrow, star), supplied by the user as `StarMFD-Icons.zip`. Source `app/StarMFD.svg`; no CIG material in it.
- `app/StarMFD.ico` (16–256 px, the small sizes are simplified by hand) goes into the exe as Windows resource via `winresource` in `build.rs`. It needs the resource compiler from the Windows SDK, which comes with the MSVC toolchain.
- The window icon is set separately (`with_icon` in `main.rs`, from `web/icon-192.png`); otherwise eframe shows its own egui logo in the title bar.
- PWA files in `web/`, copied to `dist/` by trunk (`copy-file` in `web/index.html`):
  - `icon-192.png`, `icon-512.png`: rounded corners with transparency (`purpose: any`, favicon).
  - `maskable-512.png`: square, opaque, motif inside the safe zone; Android crops it to its own shape.
  - `apple-touch-icon.png` (180 px): square and opaque on purpose, iOS rounds the corners itself. Transparent corners would turn black on the home screen.
