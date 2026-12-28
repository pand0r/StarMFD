# Retakes every screenshot the README and the website use, and the share preview.
#
#   cargo build                      (debug build: the SHOT_* switches exist only there)
#   pwsh scripts/screenshots.ps1     (all shots; or: pwsh scripts/screenshots.ps1 pilot touch)
#
# The list below is the source of truth: file, client size, demo scenario (index into
# Scenario::ALL), manufacturer, extras. Where each file is used: CLAUDE.md, "Screenshots".
# Each shot starts its own demo instance with a new profile, so your settings stay untouched, stops
# it again and removes the profile. So several of these scripts can run side by side, each with
# other shots. Nothing is clicked: PrintWindow reads the window even when it is covered.
param([Parameter(ValueFromRemainingArguments)][string[]]$Only = @())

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
    # one per theme: the skin's id
    @("theme-hud.png",     1280, 720, 2,  "Anvil Aerospace",      $false, $false,    5, "classic"),
    @("theme-glass.png",   1280, 720, 2,  "Aegis Dynamics",       $false, $false,    5, "glass"),
    @("theme-console.png", 1280, 720, 2,  "Drake Interplanetary", $false, $false,    5, "console"),
    @("theme-livery.png",  1280, 720, 2,  "Crusader Industries",  $false, $false,    5, "livery"),
    @("theme-manual.png",  1280, 720, 2,  "Origin Jumpworks",     $false, $false,    5, "manual"),
    @("theme-night.png",   1280, 720, 2,  "Esperia",              $false, $false,    5, "manual-night")
)

$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "target\debug\starmfd.exe"
$out = Join-Path $root "docs\screenshots"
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

foreach ($shot in $shots) {
    $file, $wide, $high, $scenario, $maker, $debug, $one, $settle, $theme, $pages, $typed = $shot
    $name = [IO.Path]::GetFileNameWithoutExtension($file)
    if ($Only.Count -gt 0 -and $Only -notcontains $name) { continue }

    $env:SHOT_SCENARIO = "$scenario"
    $env:SHOT_MAKER = $maker
    $env:SHOT_FLYING = "1"
    $env:SHOT_THEME = if ($theme) { $theme } else { "classic" }
    if ($debug) { $env:SHOT_DEBUG = "1" } else { Remove-Item Env:SHOT_DEBUG -ErrorAction SilentlyContinue }
    if ($one) { $env:SHOT_ONE = "1" } else { Remove-Item Env:SHOT_ONE -ErrorAction SilentlyContinue }
    if ($pages) { $env:SHOT_PAGES = $pages } else { Remove-Item Env:SHOT_PAGES -ErrorAction SilentlyContinue }
    if ($typed) { $env:SHOT_TYPED = $typed } else { Remove-Item Env:SHOT_TYPED -ErrorAction SilentlyContinue }
    $proc = Start-Process -FilePath $exe -ArgumentList @("--profile", "shots-$name", "--demo") -PassThru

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
    Start-Sleep -Seconds $settle

    $bmp = New-Object System.Drawing.Bitmap $wide, $high
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $gfx.GetHdc()
    [Shot]::PrintWindow($win, $dc, 3) | Out-Null   # client area only, rendered content
    $gfx.ReleaseHdc($dc); $gfx.Dispose()
    $bmp.Save((Join-Path $out $file))
    $bmp.Dispose()
    Stop-Process -Id $proc.Id -Force
    $proc.WaitForExit()
    Remove-Item (Join-Path $env:APPDATA "StarMFD-shots-$name") -Recurse -Force -ErrorAction SilentlyContinue
    "saved docs/screenshots/$file"
}
Remove-Item Env:SHOT_SCENARIO, Env:SHOT_MAKER, Env:SHOT_FLYING, Env:SHOT_THEME, Env:SHOT_DEBUG, Env:SHOT_ONE, Env:SHOT_PAGES, Env:SHOT_TYPED -ErrorAction SilentlyContinue

# The share preview embeds pilot.png.
if ($Only.Count -eq 0 -or $Only -contains "pilot") {
    $edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($edge) {
        $docs = Join-Path $root "docs"
        & $edge --headless --hide-scrollbars --window-size=1200,630 "--screenshot=$docs\social.png" "file:///$($docs -replace '\\', '/')/social.html" 2>$null | Out-Null
        "saved docs/social.png"
    } else {
        "Edge not found: docs/social.png not rendered (command in docs/social.html)."
    }
}
