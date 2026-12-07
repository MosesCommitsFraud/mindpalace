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
