; ISCC /DVersion=0.5.1 packaging\windows.iss
; Der gemeinsame Teil liegt in https://github.com/DcBexter/rust-bausteine, hier steht nur, was Platzwart eigen ist.
; Auf dem eigenen Rechner vorher: git clone https://github.com/DcBexter/rust-bausteine .gemeinsam
#define Id "7C0E4B52-93D6-4F1A-A8B7-2E65D10F9C34"
#define Name "Platzwart"
#define Programm "platzwart"
; das Setup davor lief nicht im 64-Bit-Modus, so bleibt es bei einem Deinstallationsprogramm
#define Modus32

#include "..\.gemeinsam\installer\basis.iss"

[Setup]
; der PATH, siehe [Code]
ChangesEnvironment=yes

[CustomMessages]
en.Show=Show disk usage with Platzwart
de.Show=Speicherplatz mit Platzwart anzeigen
en.ShowTask=Add "Show disk usage with Platzwart" to the menu of folders and drives
de.ShowTask=„Speicherplatz mit Platzwart anzeigen“ in das Menü von Ordnern und Laufwerken aufnehmen

[Tasks]
Name: "menu"; Description: "{cm:ShowTask}"

[Registry]
Root: HKA; Subkey: "Software\Classes\Directory\shell\Platzwart"; ValueType: string; ValueData: "{cm:Show}"; Flags: uninsdeletekey; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Platzwart"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#Exe}"",0"; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Platzwart\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Drive\shell\Platzwart"; ValueType: string; ValueData: "{cm:Show}"; Flags: uninsdeletekey; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Drive\shell\Platzwart"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#Exe}"",0"; Tasks: menu
; aus C:\ wird "C:\\": ein einzelner Schrägstrich vor dem Anführungszeichen würde es aufheben
Root: HKA; Subkey: "Software\Classes\Drive\shell\Platzwart\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1\"""; Tasks: menu

[Files]
Source: "..\target\release\platzwart-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
; beide Namen starten {app}\platzwart-cli.exe, siehe src\bin\platzwart-launcher.rs
Source: "..\target\release\platzwart-launcher.exe"; DestDir: "{app}\bin"; DestName: "platzwart.exe"; Flags: ignoreversion
Source: "..\target\release\platzwart-launcher.exe"; DestDir: "{app}\bin"; DestName: "platzwart-cli.exe"; Flags: ignoreversion

[UninstallDelete]
Type: files; Name: "{app}\platzwart-cli.exe.alt"
Type: files; Name: "{app}\platzwart-cli.exe.neu"

[Code]
// Damit platzwart in jedem Terminal gefunden wird: Der Ordner bin kommt in den PATH der Person und beim Entfernen wieder heraus.
procedure ChangePath(Dir: String; Add: Boolean);
var
  Path: String;
  At: Integer;
begin
  // was sich nicht lesen laesst, darf auch nicht ueberschrieben werden
  if RegValueExists(HKCU, 'Environment', 'Path') and not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    exit;
  At := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';');
  if Add = (At > 0) then
    exit;
  if not Add then begin
    // mit dem Semikolon dahinter, oder mit dem davor, wenn er am Ende steht
    if (At > 1) and (At + Length(Dir) > Length(Path)) then
      At := At - 1;
    Delete(Path, At, Length(Dir) + 1);
  end else if (Path = '') or (Path[Length(Path)] = ';') then
    Path := Path + Dir
  else
    Path := Path + ';' + Dir;
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then begin
    // bis 0.5.1 stand der Programmordner selbst darin, dort öffnet platzwart das Fenster
    ChangePath(ExpandConstant('{app}'), False);
    ChangePath(ExpandConstant('{app}\bin'), True);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    ChangePath(ExpandConstant('{app}\bin'), False);
end;
