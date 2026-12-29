# Release & Updates

Mindpalace wird über **GitHub Releases** (`MosesCommitsFraud/mindpalace`) verteilt, installierte Apps aktualisieren
sich daraus selbst. Bis 0.1.x war Mindpalace eine Electron-App; diese Installationen aktualisieren sich weiterhin
automatisch in die heutige App. Der Electron-Code liegt nur noch in der Git-Historie.

## Veröffentlichen

*Actions → Release → Run workflow* (`.github/workflows/release.yml`), Branch `master` wählen,
Version eintragen (z. B. `0.2.0`), optional *Dry run*. Der Workflow

- prüft Versionsformat, Tag und dass die Version über dem höchsten Release liegt,
- führt alle Tests aus,
- setzt die Version in `Cargo.toml` (`[workspace.package] version`) und baut mit `installer/build.ps1`
  `Mindpalace-Setup-<version>.exe` und `latest.yml`,
- lädt beide in ein Entwurfs-Release und veröffentlicht es erst, wenn beide da sind.

Ein von Hand gepushtes Tag startet kein Release, der Workflow legt es selbst an. Im Repo steht die
Version auf `0.2.0-dev`; nur der Release-Workflow setzt die echte Version.

## Gateway

Das Image des Gateways hat eine eigene Version (`crates/gateway/Cargo.toml`). Dieselbe Nummer steht in `plugin.json`, `mcp.json` und den Beispielen; `ci-gateway.yml` prüft Plugin und Tag. Ein Tag `gateway-v<version>` veröffentlicht das Image für amd64 und arm64 unter `ghcr.io/mosescommitsfraud/mindpalace-gateway`. Nach dem ersten Mal das Paket auf GitHub einmal auf öffentlich stellen, sonst kann es niemand ohne Anmeldung laden.

## iPhone (TestFlight)

Einmalig: `ios/Config/Local.example.xcconfig` nach `Local.xcconfig` kopieren, Team und Bundle-ID eintragen und die App
mit derselben Bundle-ID in App Store Connect anlegen. In Xcode muss ein Konto dieses Teams angemeldet sein.

In Xcode als Ziel *Any iOS Device* wählen, dann *Product → Archive* und im Organizer *Distribute App → App Store Connect*.
Xcode baut dabei zuerst den Rust-Kern, falls sich in `crates/` etwas geändert hat. Version und Build-Nummer
stehen als `MARKETING_VERSION` und `CURRENT_PROJECT_VERSION` in `ios/project.yml`. Mit jeder Version steigt die Build-Nummer
um eins, ebenso wenn dieselbe Version noch einmal hochgeladen wird: App Store Connect nimmt jede Nummer je Version nur
einmal. Nach einer Änderung in `ios/` einmal `xcodegen` ausführen. Ein Build läuft nach 90 Tagen ab.

Greift die App auf weitere Schnittstellen zu, für die Apple eine Begründung verlangt, gehören sie in
`ios/Mindpalace/Resources/PrivacyInfo.xcprivacy`.

App Store Connect fragt bei jedem Build nach der Verschlüsselung (Exportkontrolle), erst danach können Tester ihn laden. Die
App bringt eigene mit: XChaCha20-Poly1305 für den Abgleich und TLS über rustls. Steht die Einstufung fest, erspart
`ITSAppUsesNonExemptEncryption` in `ios/project.yml` die Frage.

## Lokal bauen

```powershell
.\installer\build.ps1 -Version 0.2.0      # oder ohne -Version: Version aus Cargo.toml
```

Braucht NSIS 3 (`winget install NSIS.NSIS` oder `choco install nsis`; der electron-builder-Cache wird auch
gefunden). Die NSIS-Plugins INetC und WinShell kommen aus electron-builders `nsis-resources` (Cache oder
Download). Ergebnis in `installer/out/`.

## Code-Signing

Die Builds sind derzeit **nicht signiert**. Windows SmartScreen zeigt deshalb beim ersten Start des Installers
„Der Computer wurde durch Windows geschützt“ – über *Weitere Informationen → Trotzdem ausführen* lässt sich
die Installation fortsetzen.

## Der Installer (`installer/mindpalace.nsi`)

- Von Hand gestartet zeigt er das Setup-Fenster der App (`crates/app/src/setup`): Er entpackt sie in den
  temporären Plugin-Ordner und startet `Mindpalace.exe --setup`. Schritte: Sprache (entfällt, wenn sie schon gewählt
  ist), Ordner und Desktop-Verknüpfung, Fortschritt, fertig. Das Fenster startet denselben Installer noch einmal
  still (`/S`) und liest den Fortschritt aus der Datei in `MINDPALACE_SETUP_PROGRESS`.
- Kann das Fenster nicht öffnen (keine Datei `ui-opened`), installiert die schlichte NSIS-Seite. Damit es auch ohne
  Visual-C++-Runtime startet, legt `build.ps1` deren drei DLLs aus Visual Studio bei.
- Die gewählte Sprache kommt als `/language` in die `settings.json`; alles andere darin bleibt. Updates aus der App
  (`--updated /S`) zeigen kein Fenster.
- Setup-Fenster ohne Installer ansehen: `cargo run -p mindpalace -- --setup` (nur Debug, schreibt nichts).
- Pro Benutzer nach `%LOCALAPPDATA%\Programs\mindpalace`, `Mindpalace.exe`, Verknüpfungen „Mindpalace“ mit
  AppUserModelID `app.mindpalace.desktop`.
- Dieselben Registry-Schlüssel wie electron-builder (GUID `e051c1ac-87a4-5396-b298-866c4f44232a` = UUID v5 der appId):
  `HKCU\Software\<GUID>` und `HKCU\…\Uninstall\<GUID>` – in „Apps & Features“ bleibt es ein Eintrag.
- Liegt dort noch die Electron-App (`resources\app.asar`), ruft er deren Deinstallationsprogramm wie
  electron-builder auf (`/S /KEEP_APP_DATA --keep-shortcuts --updated`) – Einstellungen (`%APPDATA%\Mindpalace`),
  Datenordner und Verknüpfungen/Taskleisten-Pins bleiben.
- Parameter wie bei electron-builder: `/S` still, `--updated` (Update: Desktop-Verknüpfung nicht neu anlegen),
  `--force-run` (nach stiller Installation starten), `/D=<Ordner>`.
- Installiert bei Bedarf die Visual-C++-Runtime (wie bisher fürs Diktieren).
- Das Deinstallationsprogramm löscht nur die eigenen Dateien, nie Einstellungen oder Daten.

## Wie Installationen aktualisieren

- **Electron 0.1.x:** electron-updater liest `latest.yml` des neuesten Releases, lädt
  `Mindpalace-Setup-<version>.exe` (SHA-512 aus `latest.yml`, ohne `.blockmap` voller Download; keine
  Signaturprüfung, da `app-update.yml` kein `publisherName` hat) und startet ihn mit `--updated /S --force-run`
  („Neu starten & installieren“) bzw. `--updated /S` beim Beenden.
- **Rust-App:** prüft 10 s nach dem Start und alle 4 h (abschaltbar), Kanal „Stabil“ = neuestes Release ohne
  Vorabversion, „Beta“ mit Vorabversionen. Einstellungen › Über & Updates: Herunterladen (SHA-512-Prüfung, nach
  `%LOCALAPPDATA%\mindpalace-updater\pending`), dann „Neu starten und installieren“ startet den Installer mit
  `--updated /S --force-run` und beendet die App. In Debug-Builds aus, außer mit `MINDPALACE_UPDATER_TEST=1`.

## Sprachen

Deutsch und Englisch stehen im Code nebeneinander: `tr!("Öffnen", "Open")`, mit Platzhaltern
`trf!("{n} offen", "{n} open")` (`crates/palace/src/i18n.rs`). Sinngemäß übersetzen, nicht Wort für Wort. Dasselbe
deutsche Wort kann je nach Stelle ein anderes englisches brauchen („Fragen“ = „Ask“ als Bereich, „questions“ beim
Zählen). Screenshots in einer Sprache: `MINDPALACE_DEBUG_LANG=en`.

## Mitgelieferte Hilfsprogramme

Beim Windows-Build lädt `installer/helpers.ps1` die festgelegten x64-Pakete von GitHub CLI, GitLab CLI und Microsoft Graph Authentication in den Cache unter `installer/out/helper-cache`. Jeder Build prüft vor dem Entpacken die SHA-256-Werte. Bei Versionswechseln die Downloadadresse, Herstellerprüfsumme, Lizenz und benötigten Befehlsoptionen gemeinsam prüfen. Die Werkzeuge und ihre Lizenzen liegen nach der Installation in `mindpalace-tools` neben der App. Kontodaten gehören nicht in diesen Ordner.

Für einen lokalen Debug-Build die Hilfsprogramme nach dem Kompilieren bei Bedarf so bereitstellen:

```powershell
.\installer\helpers.ps1 -Destination "$PWD\target\debug\mindpalace-tools"
```

Die PDF-Vorschau wird mit der App kompiliert. Das eingebettete Material Icon Theme lässt sich über `python scripts/file-icons.py` aus der festgelegten npm-Version neu erzeugen. Das Skript überprüft die Prüfsumme und aktualisiert auch die Lizenzdatei.
