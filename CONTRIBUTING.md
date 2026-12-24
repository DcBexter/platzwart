# Entwickeln

Gebraucht werden [Rust](https://rustup.rs) (die Version steht in `rust-toolchain.toml`) und unter Windows die C++-Build-Tools von Visual Studio.

```
cargo run            # starten
cargo run --bin platzwart-cli   # im Terminal
cargo test           # Tests
cargo fmt
cargo clippy --all-targets -- -D warnings
```

Für Bilder der Oberfläche: `platzwart --scan Ordner --screenshot bild.png`, wahlweise mit `--show files`, `dups`, `light`, `dark`, `about`, `update` oder `delete`, auch mehrere: `light,about`.

## Prüfungen

- **Build** (`.github/workflows/release.yml`): Format, Clippy und Tests auf Windows und Linux, dazu alle Pakete mit Probelauf, bei jedem PR und Push auf `main`.
- **SonarQube**: `pwsh tools/sonar.ps1`, braucht Docker und Node, läuft auf dem eigenen Rechner.
- **Renovate** sammelt Updates einmal im Monat. Sicherheitsupdates kommen sofort.

## Release

1. `version` in `Cargo.toml` erhöhen, `cargo check` ausführen (aktualisiert `Cargo.lock`), die Neuerungen in `packaging/neuerungen.md` beschreiben, per PR nach `main` bringen.
2. Auf dem neuen Stand von `main`: `git tag vX.Y.Z` und `git push origin vX.Y.Z`.

Der Workflow testet, baut, probiert die Installation aus und veröffentlicht. Installierte Programme bieten die neue Version danach von selbst an.
