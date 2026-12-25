; ISCC /DVersion=0.5.1 packaging\windows.iss
; Der gemeinsame Teil liegt in https://github.com/DcBexter/rust-bausteine, hier steht nur, was Platzwart eigen ist.
; Auf dem eigenen Rechner vorher: git clone https://github.com/DcBexter/rust-bausteine .gemeinsam
#define Id "7C0E4B52-93D6-4F1A-A8B7-2E65D10F9C34"
#define Name "Platzwart"
#define Programm "platzwart"
; das Setup davor lief nicht im 64-Bit-Modus, so bleibt es bei einem Deinstallationsprogramm
#define Modus32
; darin liegt platzwart fürs Terminal, siehe src\bin\platzwart-launcher.rs
#define Pfad "bin"

#include "..\.gemeinsam\installer\basis.iss"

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
Type: files; Name: "{app}\platzwart-cli.exe.neu"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
begin
  // bis 0.5.1 stand der Programmordner selbst im PATH, dort öffnet platzwart das Fenster
  if CurStep = ssPostInstall then
    ChangePath(ExpandConstant('{app}'), False);
end;
