# PATH, Terminalprogramm und Schutz vor fremden Bibliotheken.
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine nach dem Installieren und nach dem Entfernen auf.
param([ValidateSet('installiert', 'entfernt')] $step, $dir)
$ErrorActionPreference = 'Stop'
$file = "$env:RUNNER_TEMP\path-ohne-platzwart.txt"
# ohne aufgelöste Variablen, so wie es in der Registry steht
$path = (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$rest = @($path -split ';' | Where-Object { $_ -and $_ -ne $dir }) -join ';'
if ($step -eq 'entfernt') {
  if ($path.TrimEnd(';') -ne "$(Get-Content $file -Raw)") { throw "PATH danach: $path" }
  exit
}
# auch nach dem Installieren über eine frühere Version nur einmal
if (@($path -split ';' -eq $dir).Count -ne 1) { throw "PATH: $path" }
Set-Content $file $rest -NoNewline
& "$dir\platzwart-cli.exe" --version
if ($LASTEXITCODE) { throw "platzwart-cli: $LASTEXITCODE" }
# Bibliotheken neben dem Programm darf es nicht laden: es läuft oft mit Administratorrechten
$foreign = 'dxgi', 'glu32', 'umpdc' | ForEach-Object { Copy-Item "$env:SystemRoot\System32\$_.dll" $dir -PassThru }
$app = Start-Process "$dir\Platzwart.exe" -PassThru
$null = $app.Handle # sonst bleibt ExitCode leer
for ($i = 0; $i -lt 60 -and !$app.HasExited -and !$app.MainWindowTitle; $i++) { Start-Sleep 1; $app.Refresh() }
if ($app.HasExited -or !$app.MainWindowTitle) { throw "Kein Fenster, Exit: $($app.ExitCode)" }
Start-Sleep 5
$app.Refresh()
$own = $app.Modules.FileName -like "$dir\*.dll"
if ($own) { throw "Aus dem Programmordner geladen: $own" }
$null = $app.CloseMainWindow()
if (!$app.WaitForExit(30000)) { $app.Kill(); throw 'Fenster schließt nicht' }
Remove-Item $foreign
