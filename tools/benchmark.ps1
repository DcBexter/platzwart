# Misst, wie lange Platzwart und andere Programme zum Einlesen eines Laufwerks brauchen (Windows, PowerShell 7).
#   .\tools\benchmark.ps1 -Drive D:\ -Programs C:\Tools, 'C:\Program Files\WizTree'
# Als Administrator gestartet, dürfen alle Programme die Dateitabelle lesen. Was in -Programs fehlt, wird ausgelassen.
param(
    [Parameter(Mandatory)][string]$Drive,
    [Parameter(Mandatory)][string[]]$Programs,
    [string]$Platzwart = "$PSScriptRoot\..\target\release\platzwart.exe",
    [int]$Runs = 5,
    [string[]]$Only,
    [string]$To
)
$ErrorActionPreference = 'Stop'
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
# WizTree soll nicht selbst nach Administratorrechten fragen
$env:__COMPAT_LAYER = 'RunAsInvoker'
$tmp = Join-Path ([IO.Path]::GetTempPath()) "platzwart-benchmark-$PID"
New-Item -ItemType Directory $tmp | Out-Null
$out = "$tmp\out.csv"
$limit = 180000
Add-Type 'using System; using System.Runtime.InteropServices; public static class Load {
    [DllImport("kernel32")] static extern bool GetProcessIoCounters(IntPtr process, ulong[] counters);
    // wie viele Bytes ein Programm gelesen hat
    public static ulong Read(IntPtr process) { var c = new ulong[6]; GetProcessIoCounters(process, c); return c[3]; }
    [DllImport("kernel32")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
    // wie lange alle Kerne zusammen gerechnet haben, in ms; in der Kernelzeit steckt der Leerlauf
    public static double Busy() { long i, k, u; GetSystemTimes(out i, out k, out u); return (k + u - i) / 10000.0; } }'
$d = $Drive.TrimEnd('\') + '\'

# until: exit  = das Programm endet
#        file  = es beginnt, das Ergebnis zu schreiben; das Schreiben selbst zählt nicht mit
#        title = die Titelzeile meldet, dass es fertig ist
#        quiet = es rechnet und liest 2 s lang nicht mehr; gezählt wird bis zuletzt davor
$all = @(
    @{ name = 'Platzwart'; exe = $Platzwart; arg = "--measure $d --to `"$tmp\platzwart.txt`""; until = 'exit' }
    @{ name = 'Platzwart (Fenster)'; exe = $Platzwart; arg = "--scan $d --screenshot `"$tmp\bild.png`""; until = 'quiet' }
    @{ name = 'WizTree'; exe = 'WizTree64.exe'; arg = "`"$($d.TrimEnd('\'))`" /export=`"$out`" /admin=$([int]$admin) /exportfiles=0 /exportmaxdepth=1"; until = 'file' }
    @{ name = 'WinDirStat'; exe = 'WinDirStat.exe'; arg = "/SaveTo `"$out`" $d"; until = 'file' }
    @{ name = 'TreeSize Free'; exe = 'TreeSizeFree.exe'; arg = $d; until = 'quiet' }
    @{ name = 'SpaceSniffer'; exe = 'SpaceSniffer.exe'; arg = "scan $d"; until = 'title' }
    @{ name = 'dua'; exe = 'dua.exe'; arg = "aggregate $d"; until = 'exit' }
    @{ name = 'gdu'; exe = 'gdu_windows_amd64.exe'; arg = "-n -p -s $d"; until = 'exit' }
    @{ name = 'dust'; exe = 'dust.exe'; arg = "-P -d 0 $d"; until = 'exit' }
)

# Wartet, bis der Rechner eine Sekunde lang fast nichts tut.
function Wait-Quiet {
    foreach ($i in 1..1800) {
        $b = [Load]::Busy()
        Start-Sleep 1
        if (([Load]::Busy() - $b) / 1000 / [Environment]::ProcessorCount -lt 0.08) { return }
    }
    throw 'Der Rechner kommt nicht zur Ruhe.'
}

# Die Zeit in ms, oder nichts, wenn das Programm nicht fertig wird. Rechnet nebenher etwas anderes, wird neu gemessen.
function Measure-Program($t) {
    foreach ($try in 1..20) {
        Wait-Quiet
        $script:own = 0
        $b = [Load]::Busy(); $w = [Diagnostics.Stopwatch]::StartNew()
        $ms = Measure-Once $t
        $other = ([Load]::Busy() - $b - $own) / $w.ElapsedMilliseconds / [Environment]::ProcessorCount
        if ($other -lt 0.2) { return $ms }
        Write-Host ('{0}: {1} ms verworfen, anderes lastet den Prozessor zu {2:p0} aus' -f $t.name, $ms, $other)
    }
    throw "$($t.name): nebenher läuft zu viel"
}

function Measure-Once($t) {
    Remove-Item $out -ErrorAction SilentlyContinue
    $start = @{ FilePath = $t.exe; ArgumentList = $t.arg; PassThru = $true }
    if ($t.until -eq 'exit') { $start += @{ NoNewWindow = $true; RedirectStandardOutput = "$tmp\1"; RedirectStandardError = "$tmp\2" } }
    $w = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process @start
    $null = $p.Handle
    try {
        if ($t.until -eq 'exit') {
            if (!$p.WaitForExit($limit)) { return }
            return $w.ElapsedMilliseconds
        }
        $cpu = 0; $read = 0; $seen = 0; $last = 0
        while ($w.ElapsedMilliseconds -lt $limit) {
            Start-Sleep -Milliseconds 10
            $now = $w.ElapsedMilliseconds
            if ($t.until -eq 'file') {
                if (Test-Path $out) { return $now }
                if ($p.HasExited) { throw "$($t.name): kein Ergebnis" }
                continue
            }
            $p.Refresh()
            if ($t.until -eq 'title') {
                if ($p.MainWindowTitle -like '*Ready*') { return $now }
                continue
            }
            # Platzwart endet nach dem Bildschirmfoto von selbst
            if ($p.HasExited) { return $last }
            # mehr als ein halber Kern oder 1 MB, gemessen über mindestens 100 ms
            if ($now - $seen -lt 100) { continue }
            $c = $p.TotalProcessorTime.TotalMilliseconds
            $r = [Load]::Read($p.Handle)
            if ($c - $cpu -gt ($now - $seen) / 2 -or $r - $read -gt 1MB) { $last = $now }
            $cpu = $c; $read = $r; $seen = $now
            if ($last -and $now - $last -gt 2000) { return $last }
        }
    } finally {
        $p.Refresh(); $script:own = $p.TotalProcessorTime.TotalMilliseconds
        if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
    }
}

try {
    $tools = foreach ($t in $all) {
        if ($Only -and $t.name -notin $Only) { continue }
        if (!(Test-Path $t.exe)) { $t.exe = (Get-ChildItem $Programs -Recurse -Filter $t.exe | Select-Object -First 1).FullName }
        if ($t.exe) { $t.ms = @(); $t } else { Write-Host "$($t.name) fehlt" }
    }
    # der erste Durchgang füllt den Zwischenspeicher von Windows und zählt nicht
    foreach ($run in 0..$Runs) {
        foreach ($t in $tools) {
            # wer lange braucht, schwankt wenig
            if ($t.late -or ($run -gt 3 -and $t.ms[0] -gt 10000)) { continue }
            $ms = Measure-Program $t
            if (!$ms) { $t.late = $true; Write-Host "$($t.name): nach $($limit / 1000) s nicht fertig"; continue }
            if ($run) { $t.ms += $ms }
        }
    }
    $table = foreach ($t in $tools) {
        $s = @($t.ms | Sort-Object)
        [pscustomobject]@{ Programm = $t.name; Median = $s[[int][Math]::Floor($s.Count / 2)]; Min = $s[0]; Max = $s[-1]; Läufe = $s.Count }
    }
    $text = "$d Administrator: $admin`n" + ($table | Format-Table | Out-String) + (Get-Content "$tmp\platzwart.txt" -Tail 1)
    if ($To) { Add-Content $To $text } else { $text }
} catch {
    if ($To) { Add-Content $To "FEHLER $_" }
    throw
} finally {
    Remove-Item $tmp -Recurse -Force
}
