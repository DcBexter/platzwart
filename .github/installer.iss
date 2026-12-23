; Installiert ohne Administratorrechte in das Benutzerprofil, dort kann sich das Programm selbst aktualisieren.
#define Exe "..\target\release\platzwart.exe"

[Setup]
AppId={{7C0E4B52-93D6-4F1A-A8B7-2E65D10F9C34}
AppName=Platzwart
AppVersion={#GetVersionNumbersString(Exe)}
AppPublisher=DcBexter
AppPublisherURL=https://github.com/DcBexter/platzwart
UninstallDisplayName=Platzwart
UninstallDisplayIcon={app}\Platzwart.exe
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
DefaultDirName={autopf}\Platzwart
DisableDirPage=yes
DisableProgramGroupPage=yes
SetupIconFile=..\packaging\icon.ico
WizardStyle=modern
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Platzwart-Setup

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "Platzwart.exe"

[Icons]
Name: "{autoprograms}\Platzwart"; Filename: "{app}\Platzwart.exe"
Name: "{autodesktop}\Platzwart"; Filename: "{app}\Platzwart.exe"

[Run]
Filename: "{app}\Platzwart.exe"; Description: "{cm:LaunchProgram,Platzwart}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\Platzwart.exe.alt"
