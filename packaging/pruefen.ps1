# PATH, Menü im Explorer, Terminalprogramm und Schutz vor fremden Bibliotheken.
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine nach dem Installieren und nach dem Entfernen auf.
param([ValidateSet('installiert', 'entfernt')] $step, $dir)
$ErrorActionPreference = 'Stop'
$file = "$env:RUNNER_TEMP\path-ohne-platzwart.txt"
# ohne aufgelöste Variablen, so wie es in der Registry steht
$path = (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$bin = "$dir\bin"
$rest = @($path -split ';' | Where-Object { $_ -and $_ -ne $bin }) -join ';'
$menu = [ordered]@{ Directory = '"%1"'; Drive = '"%1\"' }
if ($step -eq 'entfernt') {
  foreach ($kind in $menu.Keys) {
    if (Test-Path "HKCU:\Software\Classes\$kind\shell\Platzwart") { throw "Menü nicht entfernt: $kind" }
  }
  if ($path.TrimEnd(';') -ne "$(Get-Content $file -Raw)") { throw "PATH danach: $path" }
  exit
}
# auch nach dem Installieren über eine frühere Version nur einmal, und ohne den Programmordner von damals
if (@($path -split ';' -eq $bin).Count -ne 1 -or $path -split ';' -contains $dir) { throw "PATH: $path" }
Set-Content $file $rest -NoNewline
foreach ($kind in $menu.Keys) {
  $command = (Get-Item "HKCU:\Software\Classes\$kind\shell\Platzwart\command").GetValue('')
  if ($command -ne "`"$dir\Platzwart.exe`" $($menu[$kind])") { throw "Menü für ${kind}: $command" }
}
$want = & "$dir\platzwart-cli.exe" --version
if ($LASTEXITCODE -or !$want) { throw "platzwart-cli: $LASTEXITCODE" }
# beide Befehle aus dem PATH starten das Terminalprogramm und geben Argumente und Ergebnis weiter
$before = $env:Path
$env:Path = "$path;$before"
foreach ($name in 'platzwart', 'platzwart-cli') {
  & $name --gibt-es-nicht 2>$null
  if ($LASTEXITCODE -ne 2) { throw "$name mit falscher Option: $LASTEXITCODE" }
  $got = & $name --version
  if ($LASTEXITCODE -or $got -ne $want) { throw "${name}: $LASTEXITCODE $got" }
}
$env:Path = $before
# Bibliotheken neben dem Programm darf es nicht laden: es läuft oft mit Administratorrechten
$foreign = 'dxgi', 'glu32', 'opengl32', 'umpdc' | ForEach-Object { Copy-Item "$env:SystemRoot\System32\$_.dll" $dir -PassThru }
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
