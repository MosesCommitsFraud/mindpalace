# Release & Updates

Mindpalace wird über **GitHub Releases** (`MosesCommitsFraud/mindpalace`) verteilt. Installierte Apps
aktualisieren sich daraus selbst (electron-updater).

## Neue Version veröffentlichen

**Variante A – über GitHub Actions (empfohlen)**

1. Auf GitHub: *Actions → Release → Run workflow*.
2. Branch/Commit wählen (meist `master`), Version eintragen, z. B. `0.2.0`.
3. Optional *Dry run* anhaken: baut nur den Installer und legt ihn als Workflow-Artefakt ab – ohne Tag und Release.

Der Workflow legt das Tag `v0.2.0` auf dem gewählten Commit an.

**Variante B – per Tag**

```bash
git tag v0.2.0
git push --tags
```

**Was der Workflow macht** (`.github/workflows/release.yml`):

- prüft das Versionsformat (`1.2.3` oder `1.2.3-beta.1`),
- bricht ab, wenn das Tag schon auf einem anderen Commit liegt oder die Version nicht höher ist als das höchste bestehende Release,
- setzt die Version in `package.json`, führt Typecheck, Tests und Build aus,
- lädt `Mindpalace-Setup-<version>.exe`, die `.blockmap` und `latest.yml` in ein **Entwurfs-Release** hoch,
- veröffentlicht das Release erst, wenn alle Dateien vorhanden sind – der Update-Feed zeigt also nie auf ein halb hochgeladenes Release.

Versionen mit Bindestrich (`0.3.0-beta.1`) werden als *Pre-Release* veröffentlicht und nur von Installationen
mit Update-Kanal „Beta“ gefunden.

Die Versionsnummer in `package.json` muss im Repo nicht von Hand gepflegt werden; der Workflow setzt sie beim Bauen.

## Wie Installationen aktualisieren

- Die App prüft **10 Sekunden nach dem Start** und danach **alle 4 Stunden** auf ein neues Release
  (abschaltbar in den Einstellungen: „Automatisch nach Updates suchen“).
- Gibt es eine neue Version, erscheint in der Seitenleiste ein Hinweis („Update verfügbar“). Ein Klick lädt das Update
  herunter, danach „Neu starten & installieren“.
- Ein heruntergeladenes Update wird spätestens beim nächsten Beenden der App installiert.
- In Entwicklungs-Builds (`npm run dev`) sind Updates deaktiviert.

## Code-Signing

Die Builds sind derzeit **nicht signiert**. Windows SmartScreen zeigt deshalb beim ersten Start des Installers
„Der Computer wurde durch Windows geschützt“ – über *Weitere Informationen → Trotzdem ausführen* lässt sich
die Installation fortsetzen.

Für signierte Builds später im Repo unter *Settings → Secrets and variables → Actions* hinterlegen:

- `CSC_LINK` – Code-Signing-Zertifikat (.pfx) als Base64 oder HTTPS-Link,
- `CSC_KEY_PASSWORD` – Passwort des Zertifikats.

Der Release-Workflow reicht beide bereits an electron-builder weiter; ohne Secrets wird unsigniert gebaut.

## Lokal bauen

```bash
npm ci
npm run dist      # Installer nach release/, ohne Veröffentlichung
```

---

# Rust-App (ab 0.2.0)

Ab 0.2.0 ist Mindpalace eine native Rust-App (GPUI, Branch `rust-rewrite`). Sie wird über **dieselben GitHub
Releases** verteilt; bestehende Electron-Installationen (0.1.x) aktualisieren sich automatisch in die Rust-App.

## Veröffentlichen

*Actions → Release (Rust) → Run workflow* (`.github/workflows/release-rust.yml`), Branch `rust-rewrite` wählen,
Version eintragen (z. B. `0.2.0`), optional *Dry run*. Der Workflow

- prüft Versionsformat, Tag und dass die Version über dem höchsten Release liegt,
- führt die Tests von `mindpalace-core` und `mindpalace-dotscope` aus,
- setzt die Version in `Cargo.toml` (`[workspace.package] version`) und baut mit `installer/build.ps1`
  `Mindpalace-Setup-<version>.exe` und `latest.yml`,
- lädt beide in ein Entwurfs-Release und veröffentlicht es erst, wenn beide da sind.

Kein Tag-Trigger: ein `v*.*.*`-Tag startet weiterhin den Electron-Workflow `release.yml`. Im Repo steht die
Version auf `0.2.0-dev`; nur der Release-Workflow setzt die echte Version.

## Lokal bauen

```powershell
.\installer\build.ps1 -Version 0.2.0      # oder ohne -Version: Version aus Cargo.toml
```

Braucht NSIS 3 (`winget install NSIS.NSIS` oder `choco install nsis`; der electron-builder-Cache wird auch
gefunden). Die NSIS-Plugins INetC und WinShell kommen aus electron-builders `nsis-resources` (Cache oder
Download). Ergebnis in `installer/out/`.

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
`trf!("{n} offen", "{n} open")` (`crates/core/src/i18n.rs`). Sinngemäß übersetzen, nicht Wort für Wort. Dasselbe
deutsche Wort kann je nach Stelle ein anderes englisches brauchen („Fragen“ = „Ask“ als Bereich, „questions“ beim
Zählen). Screenshots in einer Sprache: `MINDPALACE_DEBUG_LANG=en`.

## Mitgelieferte Hilfsprogramme

Beim Windows-Build lädt `installer/helpers.ps1` die festgelegten x64-Pakete von GitHub CLI, GitLab CLI, Google Workspace CLI und Microsoft Graph Authentication in den Cache unter `installer/out/helper-cache`. Jeder Build prüft vor dem Entpacken die SHA-256-Werte. Bei Versionswechseln die Downloadadresse, Herstellerprüfsumme, Lizenz und benötigten Befehlsoptionen gemeinsam prüfen. Die Werkzeuge und ihre Lizenzen liegen nach der Installation in `mindpalace-tools` neben der App. Kontodaten gehören nicht in diesen Ordner.

Für einen lokalen Debug-Build die Hilfsprogramme nach dem Kompilieren bei Bedarf so bereitstellen:

```powershell
.\installer\helpers.ps1 -Destination "$PWD\target\debug\mindpalace-tools"
```

Die PDF-Vorschau wird mit der App kompiliert. Das eingebettete Material Icon Theme lässt sich über `python scripts/file-icons.py` aus der festgelegten npm-Version neu erzeugen. Das Skript überprüft die Prüfsumme und aktualisiert auch die Lizenzdatei.
