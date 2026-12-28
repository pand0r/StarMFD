; Inno Setup script for the StarMFD installer. Built by .github/workflows/release.yml:
;   ISCC /DVersion=X.Y.Z installer\starmfd.iss   ->   target\starmfd-vX.Y.Z-setup.exe
;
; Per user and without admin rights: the app replaces its own exe on update (src/update.rs),
; which a folder under "Program Files" would refuse.
; The output name must not contain the target triple: self_update picks its asset (the zip) by it.

#ifndef Version
  #error Pass /DVersion=X.Y.Z
#endif

[Setup]
; Never change the AppId: it is how an installer finds the earlier installation.
AppId={{B7C2D0E4-5A3F-4E61-9C8B-2F4D1A6E7C35}
AppName=StarMFD
AppVersion={#Version}
AppPublisher=pand0r
AppPublisherURL=https://github.com/pand0r/StarMFD
AppSupportURL=https://github.com/pand0r/StarMFD/issues
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\StarMFD
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\app\StarMFD.ico
UninstallDisplayIcon={app}\starmfd.exe
OutputDir=..\target
OutputBaseFilename=starmfd-v{#Version}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
; no umlauts: without a byte order mark this file counts as ANSI
en.TextsLeft=The game still has texts written by StarMFD. After its next patch new texts would show as raw keys.%n%nTo take them out, start StarMFD and press Settings > Texts in the game > Restore the original.%n%nUninstall anyway?
de.TextsLeft=Im Spiel stehen noch Texte von StarMFD. Nach dem kommenden Patch zeigt es sonst Platzhalter statt neuer Texte.%n%nZum Entfernen StarMFD starten und Einstellungen > Texte im Spiel > Original wiederherstellen anklicken.%n%nTrotzdem deinstallieren?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\starmfd.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\NOTICE"; DestDir: "{app}"
Source: "..\LICENSES\*"; DestDir: "{app}\LICENSES"; Flags: recursesubdirs

[Icons]
Name: "{autoprograms}\StarMFD"; Filename: "{app}\starmfd.exe"
Name: "{autodesktop}\StarMFD"; Filename: "{app}\starmfd.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\starmfd.exe"; Description: "{cm:LaunchProgram,StarMFD}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; what a self-update may have left behind (see update::sweep)
Type: files; Name: "{app}\.starmfd.*.exe"
Type: files; Name: "{app}\starmfd.old.exe"
Type: files; Name: "{app}\starmfd.new.exe"

[Code]
{ StarMFD keeps a written.txt for every channel whose texts are its own; "Restore the original" removes it. }
function TextsLeft(): Boolean;
var
  Found: TFindRec;
  Dir: String;
begin
  Result := False;
  Dir := ExpandConstant('{userappdata}\StarMFD\data\texts\');
  if FindFirst(Dir + '*', Found) then
  try
    repeat
      if FileExists(Dir + Found.Name + '\written.txt') then
        Result := True;
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  if TextsLeft() then
    Result := SuppressibleMsgBox(CustomMessage('TextsLeft'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDYES) = IDYES;
end;
