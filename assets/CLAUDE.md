# assets/ – Icons und Schriften

Beides wird per `include_bytes!`/`include_image!` in die exe eingebettet; zur Laufzeit liest die App nichts von hier.

## Icons (`icons/`)

- Herkunft: `cig-oss/sc-stardeck-plugin`, Ordner `tools/sc-icons/` (rund 200 offizielle Spiel-Icons, 64×64-SVG). Das SDK selbst enthält nur ein App-Icon.
- Lizenz: CIG-Asset-Lizenz (`icons/LICENSE.md`, auch `LICENSES/LicenseRef-CIG-Assets.txt`). Erlaubt ist die Nutzung in kostenloser Software für Star Citizen. Bedingungen:
  - den Hinweis bei den Dateien lassen,
  - die Icons nicht einzeln oder als Asset-Paket weitergeben,
  - nichts verkaufen und keine Funktionen hinter eine Bezahlschranke legen,
  - nicht den Eindruck erwecken, das Tool sei von CIG.
- **Keine Logos:** Die Lizenz deckt nur das Urheberrecht, keine Marken. Die Ordner `1-logo` und `11-makers` (Herstellerlogos) bleiben deshalb bewusst draußen.
- Unsere Kopien sind umbenannt (Dateiname = Aktionsname bzw. Kurzname) und **weiß umgefärbt**:
  - Einige Originale haben dunkle oder farbige Füllungen (#231F20, #010202, Rot, Grün …). Beim Einfärben per `tint` würden sie fast schwarz.
  - Manche Pfade haben gar keine Füllung, was standardmäßig Schwarz ergibt.
  - Deshalb sind alle Hex-Füllungen auf `#FFFFFF` gesetzt, und jedes `<svg>`-Element hat `fill="#FFFFFF"` als Standard. Die Änderung ist am Ende von `icons/LICENSE.md` vermerkt.
- **Neues Icon hinzufügen:**
  1. Das SVG aus `tools/sc-icons/<Kategorie>/<aktion>__<name>.svg` nach `icons/<key>.svg` kopieren.
  2. Weiß einfärben wie oben beschrieben.
  3. In `src/icons.rs` einen Match-Arm ergänzen. Schlüssel ist die Aktion; für Kacheln ohne Aktion das deutsche Label.

## Schriften (`fonts/`)

- Orbitron Medium (Zahlen, Reiter; Familie `"display"`) und Saira Condensed SemiBold (Beschriftungen), beide unter der SIL OFL 1.1 (`fonts/OFL.txt`). Kopiert aus `crates/sc-streamdeck/assets/fonts/` im StarDeck-Repo.
- Der CIG-Font `CIGGEOCON.otf` dort steht unter der CIG-Asset-Lizenz und wird nicht verwendet.
- Orbitron hat nicht alle Zeichen. Die Familienkette in `ui::install_fonts` fällt deshalb auf Saira und die egui-Standardschriften zurück. Neue Sonderzeichen trotzdem im Screenshot prüfen.
