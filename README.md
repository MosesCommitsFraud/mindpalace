<img src="assets/icon.svg" width="64" height="64" alt="">

# Mindpalace

Gedanken, Aufgaben und Themen schnell erfassen. Die KI formuliert sie aus und sortiert sie ein. Alles bleibt lokal auf dem Rechner.
Windows-Desktop-App (Electron + React), gebaut aus dem „Gedankenbuch“-Artefakt.

## Funktionen

- **Erfassen → Ausformulieren** (Strg+Enter): Titel, Text, Art (Gedanke/Aufgabe), Thema samt neuen Unterthemen, Fälligkeit („freitag“ → Datum), Dringend, Unteraufgaben und Bearbeiter (`@MF`). Mehrere Punkte werden zu mehreren Einträgen. Vor dem Speichern ist alles editierbar. „Direkt speichern“ geht ohne KI.
- **Themenbaum** in beliebiger Tiefe (Thema › Unterthema › Aufgabe › Unteraufgabe), Drag & Drop wie bei Ordnern, rote Punkte für Dringendes bis zur obersten Ebene, Hilfslinien, verstellbare Breite.
- **Liste** mit Drilldown je Ordnerebene, Filter (Alle/Gedanken/Offen/Erledigt), Bearbeiter-Chips, Sortierung für Aufgaben und Gedanken, eigene Reihenfolge per Ziehen. Dringendes steht immer oben.
- **Gedanken** als Kernsatz plus Stichpunkte („Strukturieren“, auch für alle langen Gedanken auf einmal). **Anheften**.
- **Zusammenfassen** pro Thema, mit „Aktualisieren“ und „Entfernen“.
- **Archiv** für Einträge und ganze Ordner. Ein Ordner ohne offene Aufgaben wandert komplett ins Archiv. Hinweis auf Gedanken, die seit 30/60/90/180 Tagen unverändert sind.
- **Papierkorb** (30 Tage) und **dauerhaftes Rückgängig** (Strg+Z, 40 Schritte).
- **Bearbeiter**-Kürzel (MF, MH, MS2, RS vorbelegt), Standard-Bearbeiter pro Ordner, Übernahme aus Ordnernamen.
- **Lokal speichern** in einem frei wählbaren Ordner: `mindpalace.json`, eine Markdown-Datei pro Thema (`Themen/*.md`), `Archiv.md` und tägliche Sicherungen unter `.backups/`. Dazu ZIP-Export und -Import. Der Import liest auch `gedankenbuch.json` aus dem Web-Artefakt.
- **KI über die CLIs** von Claude Code oder Codex, genau wie in DevBench. Angemeldet wird mit dem eigenen Claude- oder ChatGPT-Abo. Fehlende CLIs installiert die App selbst, mit SHA256-Prüfung, in ihren Tools-Ordner und hält sie aktuell.
- **Nutzung**: 5-Stunden- und Wochenlimits pro Provider, wie in DevBench.
- **Auto-Update** über GitHub Releases. Ein Hinweis in der Seitenleiste führt durch Herunterladen und Neustarten.
- Schnelltaste **Alt+Umschalt+N**, Anzahl offener Aufgaben am Taskleisten-Symbol, heller und dunkler Modus.

## Entwicklung

```bash
npm install
npm run dev        # Vite + Electron
npm run typecheck
npm test
npm run dist       # Installer nach release/
```

Releases: siehe [docs/RELEASE.md](docs/RELEASE.md).
