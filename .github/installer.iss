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
ChangesEnvironment=yes
OutputDir=..\dist
OutputBaseFilename=Platzwart-Setup

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "Platzwart.exe"
Source: "..\target\release\platzwart-cli.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Platzwart"; Filename: "{app}\Platzwart.exe"
Name: "{autodesktop}\Platzwart"; Filename: "{app}\Platzwart.exe"

[Run]
Filename: "{app}\Platzwart.exe"; Description: "{cm:LaunchProgram,Platzwart}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\Platzwart.exe.alt"
Type: files; Name: "{app}\platzwart-cli.exe.alt"

[Code]
// Damit platzwart-cli in jedem Terminal gefunden wird: Der Ordner kommt in den PATH der Person und beim Entfernen wieder heraus.
procedure ChangePath(Add: Boolean);
var
  Path, Dir: String;
  At: Integer;
begin
  // was sich nicht lesen laesst, darf auch nicht ueberschrieben werden
  if RegValueExists(HKCU, 'Environment', 'Path') and not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    exit;
  Dir := ExpandConstant('{app}');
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
  if CurStep = ssPostInstall then
    ChangePath(True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    ChangePath(False);
end;
