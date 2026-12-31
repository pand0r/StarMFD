# Retakes every screenshot the README and the website use, and the share preview.
#
#   cargo build                      (debug build: the SHOT_* switches exist only there)
#   pwsh scripts/screenshots.ps1     (all shots; or: pwsh scripts/screenshots.ps1 pilot touch)
#
# The list below is the source of truth: file, client size, demo scenario (index into
# Scenario::ALL), manufacturer, extras. Where each file is used: CLAUDE.md, "Screenshots".
# Each shot starts its own demo instance with a new profile, so your settings stay untouched, stops
# it again and removes the profile. So several of these scripts can run side by side, each with
# other shots, and one with -Site beside one without. Nothing is clicked: PrintWindow reads the window even when it is covered.
#
#   pwsh scripts/screenshots.ps1 -Site   (the pictures of the website, with real ships, into docs/site)
#
# Real ships are the property of Cloud Imperium. RSI's "Fankit and Fandom FAQ" allows pictures of them on a
# free fan site under conditions, so each of these gets a strip with the logo "Made by the Community" (from the
# Fan Kit, docs/site/made-by-the-community.png) and the notices it asks for. The README has the made-up ship. The models come from the export on
# this PC: allow it in StarMFD first (Settings > Game & channel).
param([switch]$Site, [Parameter(ValueFromRemainingArguments)][string[]]$Only = @())

$shots = @(
    #  file         width height scenario  manufacturer            debug  one panel  seconds to settle
    @("pilot.png",  1600, 760,  2,        "Aegis Dynamics",       $false, $false,    5),
    @("onfoot.png", 1280, 720,  0,        "Aegis Dynamics",       $false, $false,    5),
    @("mining.png", 1280, 720,  7,        "Argo Astronautics",    $false, $false,    5),
    @("gunner.png", 1280, 720,  6,        "Crusader Industries",  $false, $false,    5),
    @("touch.png",  600,  900,  2,        "Aegis Dynamics",       $false, $true,     5),
    @("ipad.png",   768,  1024, 0,        "Aegis Dynamics",       $false, $true,     5),
    # the crash warning needs about 20 s of bad server values before it shows
    @("server.png", 1600, 800,  10,       "Drake Interplanetary", $true,  $false,    25),
    # pages in front, one for each panel; a number typed into the signature scanner
    @("blueprints.png", 1280, 720, 0,     "Aegis Dynamics",       $false, $false,    5, "classic", "Blueprints+Contract"),
    @("scan.png",   1280, 720,  12,       "MISC",                 $false, $false,    5, "classic", "Scan+Ship", "12"),
    # in quantum travel (last column), in the theme that shows the ship largest
    @("quantum.png", 1280, 720, 3,        "Roberts Space Industries", $false, $false, 5, "glass", "Pilot+Ship", $null, $true),
    # one per theme: the skin's id
    @("theme-hud.png",     1280, 720, 2,  "Anvil Aerospace",      $false, $false,    5, "classic"),
    @("theme-glass.png",   1280, 720, 2,  "Aegis Dynamics",       $false, $false,    5, "glass"),
    @("theme-console.png", 1280, 720, 2,  "Drake Interplanetary", $false, $false,    5, "console"),
    @("theme-livery.png",  1280, 720, 2,  "Crusader Industries",  $false, $false,    5, "livery"),
    @("theme-manual.png",  1280, 720, 2,  "Origin Jumpworks",     $false, $false,    5, "manual"),
    @("theme-night.png",   1280, 720, 2,  "Esperia",              $false, $false,    5, "manual-night")
)

# picture of the website: the ship's class in the game, its name
$ships = @{
    "pilot"         = @("aegs_gladius", "Aegis Gladius")
    "mining"        = @("argo_mole", "ARGO MOLE")
    "server"        = @("drak_cutlass_black", "Drake Cutlass Black")
    "touch"         = @("aegs_sabre", "Aegis Sabre")
    "theme-hud"     = @("anvl_arrow", "Anvil Arrow")
    "theme-glass"   = @("aegs_gladius", "Aegis Gladius")
    "theme-console" = @("drak_clipper", "Drake Clipper")
    "theme-livery"  = @("crus_starfighter_ion", "Crusader Ares Ion")
    "theme-manual"  = @("orig_300i", "Origin 300i")
    "theme-night"   = @("espr_talon", "Esperia Talon")
    "quantum"       = @("rsi_scorpius", "RSI Scorpius")
}

$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "target\debug\starmfd.exe"
$out = Join-Path $root $(if ($Site) { "docs\site" } else { "docs\screenshots" })
New-Item -ItemType Directory -Force $out | Out-Null
$logo = Join-Path $root "docs\site\made-by-the-community.png"
if (-not (Test-Path $exe)) { throw "No debug build: run 'cargo build' first." }

Add-Type @"
using System; using System.Runtime.InteropServices;
public class Shot {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr win, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr win, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr win, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr win, out RECT r);
  public struct RECT { public int L, T, R, B; }
}
"@
Add-Type -AssemblyName System.Drawing

# A strip below the picture, so the notices cover nothing and stay readable.
function Add-Notice($bmp) {
    $high = 72
    $new = New-Object System.Drawing.Bitmap $bmp.Width, ($bmp.Height + $high)
    $gfx = [System.Drawing.Graphics]::FromImage($new)
    $gfx.TextRenderingHint = "AntiAliasGridFit"; $gfx.InterpolationMode = "HighQualityBicubic"
    $gfx.Clear([System.Drawing.Color]::FromArgb(11, 15, 20))
    $gfx.DrawImageUnscaled($bmp, 0, 0)
    $mark = [System.Drawing.Image]::FromFile($logo)
    $gfx.DrawImage($mark, 12, $bmp.Height + 4, 64, 64)
    $mark.Dispose()
    $size = if ($bmp.Width -lt 1000) { 15 } else { 18 }
    $font = New-Object System.Drawing.Font "Segoe UI", $size, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
    $grey = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(215, 224, 232))
    $lines = "Ships © Cloud Imperium Rights LLC and Cloud Imperium Rights Ltd.", "Star Citizen is their trademark. StarMFD is an unofficial fan project."
    foreach ($i in 0, 1) { $gfx.DrawString($lines[$i], $font, $grey, 86, [single]($bmp.Height + 10 + 26 * $i)) }
    $gfx.Dispose(); $bmp.Dispose()
    return $new
}

foreach ($shot in $shots) {
    $file, $wide, $high, $scenario, $maker, $debug, $one, $settle, $theme, $pages, $typed, $jump = $shot
    $name = [IO.Path]::GetFileNameWithoutExtension($file)
    if ($Only.Count -gt 0 -and $Only -notcontains $name) { continue }
    if ($Site) {
        if (-not $ships.ContainsKey($name)) { continue }
        $class, $env:SHOT_NAME = $ships[$name]
        if (-not (Test-Path "$env:APPDATA\StarMFD\data\ships\LIVE\$class.bin")) { throw "No model of $class on this PC: let StarMFD make the ships first." }
        $env:SHOT_SHIP = $class
    }

    $env:SHOT_SCENARIO = "$scenario"
    $env:SHOT_MAKER = $maker
    $env:SHOT_FLYING = "1"
    $env:SHOT_THEME = if ($theme) { $theme } else { "classic" }
    if ($debug) { $env:SHOT_DEBUG = "1" } else { Remove-Item Env:SHOT_DEBUG -ErrorAction SilentlyContinue }
    if ($one) { $env:SHOT_ONE = "1" } else { Remove-Item Env:SHOT_ONE -ErrorAction SilentlyContinue }
    if ($pages) { $env:SHOT_PAGES = $pages } else { Remove-Item Env:SHOT_PAGES -ErrorAction SilentlyContinue }
    if ($typed) { $env:SHOT_TYPED = $typed } else { Remove-Item Env:SHOT_TYPED -ErrorAction SilentlyContinue }
    if ($jump) { $env:SHOT_QUANTUM = "1" } else { Remove-Item Env:SHOT_QUANTUM -ErrorAction SilentlyContinue }
    # a run for the README and one for the website may go side by side: each has its own profiles
    $own = if ($Site) { "shots-site-$name" } else { "shots-$name" }
    $proc = Start-Process -FilePath $exe -ArgumentList @("--profile", $own, "--demo") -PassThru

    # The first handle Windows reports can be a 16 px helper window: wait for the real one.
    $win = [IntPtr]::Zero
    foreach ($try in 1..40) {
        Start-Sleep -Milliseconds 500
        $proc.Refresh()
        $win = $proc.MainWindowHandle
        $rect = New-Object Shot+RECT
        if ($win -ne [IntPtr]::Zero -and [Shot]::GetWindowRect($win, [ref]$rect) -and ($rect.R - $rect.L) -gt 200) { break }
    }
    # Size the window so the client area (without title bar and borders) is exactly the wanted size.
    foreach ($pass in 1..2) {
        $outer = New-Object Shot+RECT; $inner = New-Object Shot+RECT
        [Shot]::GetWindowRect($win, [ref]$outer) | Out-Null
        [Shot]::GetClientRect($win, [ref]$inner) | Out-Null
        $padX = ($outer.R - $outer.L) - $inner.R
        $padY = ($outer.B - $outer.T) - $inner.B
        [Shot]::SetWindowPos($win, [IntPtr]::Zero, 0, 0, $wide + $padX, $high + $padY, 0x0012) | Out-Null   # no move, no activate
        Start-Sleep -Milliseconds 400
    }
    # Not the app's window, but a dialog of it ("already running with this profile") or a window that never came:
    # such a picture was saved four times for the README (0.5.3). A dialog does not take the size.
    $inner = New-Object Shot+RECT
    [Shot]::GetClientRect($win, [ref]$inner) | Out-Null
    if ($inner.R -ne $wide -or $inner.B -ne $high) {
        Stop-Process -Id $proc.Id -Force
        throw "$($file): the window is $($inner.R) x $($inner.B), not $wide x $high. Is another StarMFD running with the profile $($own)?"
    }
    Start-Sleep -Seconds $settle

    $bmp = New-Object System.Drawing.Bitmap $wide, $high
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $gfx.GetHdc()
    [Shot]::PrintWindow($win, $dc, 3) | Out-Null   # client area only, rendered content
    $gfx.ReleaseHdc($dc); $gfx.Dispose()
    if ($Site) { $bmp = Add-Notice $bmp }
    $bmp.Save((Join-Path $out $file))
    $bmp.Dispose()
    Stop-Process -Id $proc.Id -Force
    $proc.WaitForExit()
    Remove-Item (Join-Path $env:APPDATA "StarMFD-$own") -Recurse -Force -ErrorAction SilentlyContinue
    "saved $(Split-Path $out -Leaf)/$file"
}
Remove-Item Env:SHOT_SCENARIO, Env:SHOT_MAKER, Env:SHOT_FLYING, Env:SHOT_THEME, Env:SHOT_DEBUG, Env:SHOT_ONE, Env:SHOT_PAGES, Env:SHOT_TYPED, Env:SHOT_QUANTUM, Env:SHOT_SHIP, Env:SHOT_NAME -ErrorAction SilentlyContinue

# The share preview embeds the website's pilot.png.
if ($Site -and ($Only.Count -eq 0 -or $Only -contains "pilot")) {
    $edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($edge) {
        $docs = Join-Path $root "docs"
        & $edge --headless --hide-scrollbars --window-size=1200,630 "--screenshot=$docs\social.png" "file:///$($docs -replace '\\', '/')/social.html" 2>$null | Out-Null
        "saved docs/social.png"
    } else {
        "Edge not found: docs/social.png not rendered (command in docs/social.html)."
    }
}
