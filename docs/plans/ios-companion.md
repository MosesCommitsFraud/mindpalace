# Plan: Mindpalace fürs iPhone

Stand: 25.12.2026 · Status: Entwurf, noch nichts umgesetzt

Dieses Dokument reicht aus, um an einem anderen Rechner weiterzumachen. Einstieg: [Womit es losgeht](#12-womit-es-losgeht).

## 1. Ziel

- Auf dem iPhone erfassen, lesen, bearbeiten und die KI nutzen, auch wenn der Laptop aus ist.
- Der Abgleich mit dem PC läuft ohne Sync-Knopf. Beide Geräte müssen nicht gleichzeitig an sein.
- Die Daten liegen bei den Nutzern: vollständige Kopie auf PC und iPhone, keine lesbare Kopie auf einem Server.
- Jeder kann seine eigene lokale KI anbinden. Claude und ChatGPT sind zusätzlich möglich, aber nie Voraussetzung (Abschnitt 6).
- Im Repo und in den fertigen Apps stehen keine festen Server, Namen oder Zugänge. Alles davon trägt der Nutzer selbst ein.
- Kein Tailscale und keine VPN-App auf dem iPhone.

Vorerst nicht dabei: Android, iPad-Layout, gemeinsame Palaces mehrerer Personen.

## 2. Entscheidungen

| Thema | Entscheidung | Grund |
|---|---|---|
| Repo | Monorepo: PC, iPhone und Gateway in `mindpalace` | Kern, Sync und Protokoll ändern sich gemeinsam, in einem Commit |
| Gestaltung | Liquid Glass für Systemelemente, Mindpalace-Look für Inhalte | Wirkt auf dem iPhone richtig und bleibt erkennbar |
| Oberfläche | Swift mit SwiftUI | Nur iPhone; Widget, Teilen-Menü und Siri direkt nutzbar |
| Logik | Gemeinsamer Rust-Kern, per UniFFI angebunden | Prompts, Einsortierung, Wiederholungen und Sync gibt es nur einmal |
| Verbindung | [iroh](https://iroh.computer/blog/v1) 1.x | Verschlüsselt, ohne offenen Port, seit Juni 2026 stabil |
| Immer erreichbare Stelle | Mindpalace-Gateway, als Container selbst betrieben | Der KI-Server selbst bleibt von außen unerreichbar |
| KI | Jeder OpenAI-kompatible Server, Adresse frei einstellbar | Funktioniert z. B. mit vLLM, Ollama oder LM Studio |
| Sync | Änderungen pro Feld, verschlüsselt über einen Briefkasten | Offline-fähig, Konflikte bleiben klein |
| Verteilung | TestFlight intern | Bis zu 100 Tester ohne Beta-Prüfung |
| Mindestversion | Vorschlag: iOS 26 | Weniger Sonderfälle; vorher Geräte im Team prüfen |

## 3. Aufbau

```mermaid
flowchart LR
  subgraph iPhone
    UI[SwiftUI] --> RK[Rust-Kern und lokale Kopie]
  end
  subgraph PC
    APP[Mindpalace, GPUI] --> PK[Rust-Kern und lokale Kopie]
  end
  subgraph SRV["Eigener Rechner oder Server"]
    GW[Gateway] --> BK[(Briefkasten, nur Chiffrat)]
  end
  GW -->|eingestellte Adresse| LLM[Eigene lokale KI]
  GW -->|optional| ASR[Eigene Spracherkennung]
  RK <-->|iroh| GW
  PK <-->|iroh| GW
```

iroh baut nur ausgehende Verbindungen auf. Klappt der direkte Weg nicht, leitet ein Relay den verschlüsselten Verkehr weiter.

### Neue Teile im Repo

| Pfad | Inhalt |
|---|---|
| `crates/palace` | Plattformneutraler Teil von `crates/core` |
| `crates/sync` | Änderungen erkennen, zusammenführen, verschlüsseln; kein Netzwerk |
| `crates/link` | iroh-Verbindung, Protokoll, Kopplung; für Clients und Gateway |
| `crates/gateway` | Selbst betriebener Dienst, Docker-Image für linux/amd64 und linux/arm64 |
| `crates/mobile` | UniFFI-Schnittstelle, ergibt ein XCFramework |
| `ios/` | Xcode-Projekt, Widget, Teilen-Erweiterung |

### Regeln fürs Monorepo

- Gemeinsame Rust-Crates werden direkt über den Pfad eingebunden, nicht als eigene Pakete veröffentlicht.
- CI prüft je nach geänderten Pfaden: PC auf Windows, `ios/` auf macOS, Gateway auf Linux. Änderungen an `palace`, `sync` oder `link` prüfen alle drei.
- Jeder Teil hat eigene Versionen und Tags: `v…` für den PC wie bisher, `ios-v…` und `gateway-v…` für die neuen. Für iPhone und Gateway nur Tags anlegen, keine GitHub-Releases, damit sie dem Updater der PC-App nicht in die Quere kommen.
- `crates/app` läuft nur unter Windows. Auf Mac und Linux deshalb gezielt mit `cargo … -p <crate>` bauen.
- Das Repo ist öffentlich: keine Signaturschlüssel, Gateway-Kennungen, internen Adressen oder echten Notizen einchecken.

### Nichts fest eingebaut

| Einstellung | Wo sie eingetragen wird |
|---|---|
| Adresse, API-Schlüssel und Modell der KI | Konfiguration des Gateways |
| Spracherkennung (optional) | Konfiguration des Gateways |
| Relay | Konfiguration des Gateways; Standard sind die öffentlichen iroh-Relays |
| Gateway-Kennung | Wird beim ersten Start erzeugt, kommt per Einladung auf den PC und per QR-Code aufs iPhone |
| Apple-Team, Bundle-ID, App-Group | Lokale `ios/Config/Local.xcconfig`, von Git ignoriert; dazu eine Vorlage |
| Signaturschlüssel | Schlüsselbund am Mac oder CI-Geheimnisse |

- Das Gateway liest Umgebungsvariablen oder eine Datei. Eingecheckt wird nur `gateway.example.toml` mit Platzhaltern wie `http://ki-server.example:8000/v1`.
- Ohne eingetragene KI startet das Gateway trotzdem und bietet nur Sync an.
- Fehlt eine Einstellung, erklärt die App, was einzutragen ist. Es gibt keinen heimlichen Standardserver.
- Einrichtungstexte, Beispiele und Tests verwenden neutrale Namen.
- Eine CI-Prüfung sucht nach privaten IP-Adressen und Zugangsdaten.

## 4. Was am heutigen Code zu ändern ist

### 4.1 Rust-Kern aufteilen

`crates/core` enthält auch CLI-Verwaltung, Updater, PowerShell-Aufrufe und den Windows-Papierkorb. Das gehört nicht auf iOS.

Nach `crates/palace` wandern: `model`, `ops`, `capture`, `ai`, `chat`, `markdown`, `search`, `hints`, `reminders`, `people`, `time`, `icons`, `i18n` und die Datentypen aus `resources`.

Vorher zu lösen:

- `chat.rs` hängt an `settings`, `providers`, `run_ai`, `model_catalog` und `storage`. Prompt und Auswertung vom Ausführen trennen.
- `reminders.rs` schreibt `reminders.json` über `settings`. Diesen Teil in `core` lassen.
- `local_model.rs` mischt Anfrage, Transport und Auswertung. Das iPhone nutzt Aufbau und Auswertung, aber iroh statt HTTP.
- `core` exportiert die verschobenen Module weiter, damit `crates/app` kaum geändert werden muss.

### 4.2 Rückgängig am PC

**Muss vor dem Sync fertig sein.** `push_undo` in `crates/app/src/history.rs` sichert den kompletten Datenbestand, und `undo` stellt ihn komplett wieder her. Kommt dazwischen eine Änderung vom iPhone an, würde Rückgängig sie mit entfernen und das auch noch synchronisieren.

Lösung: Pro Schritt nur die geänderten Felder mit altem und neuem Wert merken und nur diese zurücksetzen.

### 4.3 Eingehende Änderungen am PC

- Die App hält alle Daten im Speicher und schreibt immer die ganze Datei. Der Sync muss deshalb in der App laufen und eingehende Änderungen auf `Workspace.data` anwenden, nie direkt auf `mindpalace.json`.
- Ein geöffneter Editor darf seinen Text nicht verlieren. Ändert sich der Eintrag von außen, zeigt er einen Hinweis und führt beim Speichern feldweise zusammen.
- Eingehende Änderungen kommen nicht in den Rückgängig-Verlauf.

### 4.4 Datum bei später KI-Verarbeitung

`build_formulate_prompt_with` in `ai.rs` setzt immer das heutige Datum ein. Eine Notiz „morgen anrufen“, die erst zwei Tage später ausformuliert wird, bekäme die falsche Fälligkeit. Der Erfassungszeitpunkt (samt Zeitzone) muss als Parameter hinein.

### 4.5 Eingebettete Dateien

`Resource` speichert Dateien bis 8 MB als Text oder Base64 direkt in `mindpalace.json`. Der Sync überträgt sie getrennt als verschlüsselte Blöcke, benannt nach ihrem Hash. Das iPhone lädt sie erst beim Öffnen. Lokale Pfade (`Content::Path`) zeigt es nur als „liegt auf dem PC“ an.

### 4.6 Lokale KI ohne feste Namen

Am PC erledigt: Server-URL, Anzeigename, Modell und API-Schlüssel trägt der Nutzer unter Einstellungen › Provider ein. Ein leerer Anzeigename erscheint als „Lokales Modell“. Die iPhone-App übernimmt dieses Verhalten.

## 5. Sync

### 5.1 Änderungen erkennen

Jedes Gerät merkt sich den zuletzt synchronisierten Stand. Nach jedem Speichern und beim Start vergleicht es diesen mit den aktuellen Daten und erzeugt daraus Änderungen:

```text
Änderung = Gerät, laufende Nummer, Zeitstempel, Datensatz, ID, Feld, neuer Wert, zuvor gesehener Zeitstempel
```

- Als Zeitstempel dient eine Hybrid Logical Clock. Leicht falsch gehende Uhren bringen die Reihenfolge so nicht durcheinander.
- Der Vergleich erfasst auch Änderungen durch ältere Versionen oder eine zurückgespielte Sicherung.
- **Schutz:** Würden dabei ungewöhnlich viele Einträge verschwinden, fragt die App nach, bevor sie das weitergibt.
- Der Sync-Zustand liegt beim Gerät (`%APPDATA%\Mindpalace\sync`), nicht im Datenordner. Der könnte selbst in OneDrive liegen.

### 5.2 Zusammenführen

| Daten | Regel |
|---|---|
| Einfache Felder (Titel, Fälligkeit, Priorität, Thema …) | Neuere Änderung gewinnt, pro Feld |
| Text, Stichpunkte | Neuere gewinnt; bei echtem Konflikt bleibt die andere Fassung als Version am Eintrag |
| Unteraufgaben | Einzeln nach ID, nicht als ganze Liste |
| Bearbeiter, Verknüpfungen | Hinzufügen und Entfernen einzeln |
| Löschen | Löschvermerk; der Eintrag bleibt im Papierkorb wiederherstellbar |
| Löschen gegen Bearbeiten | Die spätere Aktion gewinnt |
| Themen verschieben | Neuere gewinnt; entsteht ein Kreis, kommt das Thema auf die oberste Ebene |
| Unbekannte Felder (`extra`) | Unverändert mitführen |

**Wiederholungen:** Wird dieselbe Aufgabe auf beiden Geräten offline erledigt, entstünden zwei Folgeaufgaben. Die neue ID muss daher fest aus Ursprungs-ID und Fälligkeit berechnet werden.

**Synchronisiert werden:** Einträge, Themen, Papierkorb, Personen, Zusammenfassungen, ausgeblendete Hinweise und Chats (`chats.json`).
**Lokal bleiben:** Darstellung, Fenster, KI-Anbieter, Schlüssel, Pfade.

### 5.3 Briefkasten

1. Das Gerät verschlüsselt seine Änderungen und legt sie im Gateway ab.
2. Andere Geräte desselben Palaces holen alles ab ihrer letzten Nummer und bestätigen erst nach dem lokalen Speichern.
3. Haben alle Geräte bestätigt, löscht das Gateway das Paket.
4. Nach 30 Tagen (Vorschlag) wird auch Unbestätigtes gelöscht. Ein länger abwesendes Gerät braucht dann einen neuen Gesamtstand.

Doppelt zugestellte Änderungen dürfen nichts ändern. Den ersten Stand eines neuen iPhones lädt der PC als verschlüsselten Gesamtstand hoch.

### 5.4 Wann synchronisiert wird

- **PC:** beim Start, nach Änderungen und über eine dauerhaft offene Verbindung.
- **iPhone, App offen:** sofort.
- **iPhone, App wird verlassen:** iOS gewährt kurz Zeit, um Offenes noch zu senden.
- **iPhone, App geschlossen:** Hintergrund-Aktualisierung, deren Zeitpunkt iOS bestimmt. Änderungen vom PC erscheinen unter Umständen erst beim Öffnen. Stille Push-Nachrichten (Phase 7) verbessern das, garantieren es aber nicht.

## 6. Gateway und KI

### Eigene KI anbinden

Voraussetzung ist ein Server mit OpenAI-kompatibler Schnittstelle (`/v1/models`, `/v1/chat/completions`). Der Ablauf für jeden Nutzer:

1. Gateway starten, auf dem KI-Server oder einem anderen Rechner, der ihn erreicht.
2. Adresse, bei Bedarf API-Schlüssel und Modell eintragen.
3. `gateway check` ausführen. Der Befehl prüft Verbindung, Modell und eine Antwort im JSON-Format.
4. PC und iPhone koppeln.

**Strukturierte Antworten:** Am besten unterstützt der Server `response_format` mit JSON-Schema. Lehnt er es ab, nutzt Mindpalace heute schon einfachere Stufen mit dem Schema im Prompt. Manche Zwischenserver verwerfen die Angabe aber ohne Fehler. `gateway check` muss das erkennen und dauerhaft auf „Schema im Prompt“ umstellen können.

**Ohne Gateway:** Die App bleibt für Notizen auf dem iPhone nutzbar. Später möglich: eine KI-Adresse direkt in der App eintragen, wenn das iPhone den Server selbst erreicht, etwa im Heimnetz.

### Claude und ChatGPT mit Abo

Stand Dezember 2026, vor der Umsetzung erneut prüfen:

| Weg | Abo nutzbar? | Bedingung | Phase |
|---|---|---|---|
| Eigene lokale KI über das Gateway | – | Standardweg | 5 |
| Claude oder Codex **über den eigenen PC** | ja | PC ist an, dort angemeldet | 6 |
| ChatGPT-Abo direkt in der App | voraussichtlich | Weg für Open-Source-Apps; für native iPhone-Apps noch zu klären | 6, nach Prüfung |
| Claude-Abo direkt in der App | nein | Von Anthropic nicht erlaubt | – |
| Eigener API-Schlüssel (Anthropic, OpenAI) | nein, Abrechnung nach Verbrauch | Schlüssel nur im Schlüsselbund | 6 |

**Über den eigenen PC:** Das iPhone legt einen verschlüsselten KI-Auftrag in den Briefkasten. Der PC führt ihn mit dem dort installierten Claude Code oder Codex aus und schickt das Ergebnis zurück.

- Die Anmeldung bleibt beim jeweiligen Programm auf dem PC. Zugangsdaten gehen nie ans iPhone oder Gateway.
- Der PC nimmt nur die festen Mindpalace-Aufgaben an (ausformulieren, fragen, zusammenfassen …), keine freien Befehle. Die Einschränkungen aus `cli_policy.json` gelten weiter.
- Nur für das eigene Konto und die eigenen Geräte. Ist der PC aus, bleibt der Auftrag liegen oder die lokale KI übernimmt, je nach Einstellung.
- Anthropic erlaubt die Anmeldung am unveränderten Claude Code mit eigenem Abo, regelt diesen Fernaufruf aber nicht ausdrücklich.

**Claude:** [Anthropics Regeln](https://code.claude.com/docs/en/legal-and-compliance) verbieten Drittanbietern, eine Claude.ai-Anmeldung einzubauen oder Anfragen über Abo-Zugänge ihrer Nutzer zu leiten.

**ChatGPT:** „Sign in with ChatGPT“ kann das Abo-Kontingent freigeben. Für kommerzielle Apps nur für ausgewählte Partner, für [Open-Source- und lokal betriebene Apps](https://developers.openai.com/siwc/token-sharing-open-source) ist es dokumentiert. Die [Seite für iOS](https://developers.openai.com/siwc/native-mobile) beschreibt nur die Anmeldung, nicht das Kontingent. Vor dem Bauen klären.

### Aufgaben

| Bereich | Anfragen |
|---|---|
| Kopplung | Einladung einlösen, Geräte auflisten, Gerät sperren |
| Briefkasten | Ablegen, abholen, bestätigen, Gesamtstand, Dateiblöcke |
| KI | Modelle auflisten, Anfrage mit JSON-Schema, abbrechen |
| Sprache | Audio in Text umwandeln (Phase 7) |

- Das iPhone baut den Prompt selbst, weil nur dort die Themen im Klartext liegen.
- Das Gateway akzeptiert nur diese Anfragen. **Es leitet keine frei wählbaren Adressen weiter** und ist damit kein Zugang zum Intranet.
- Grenzen pro Gerät für Größe, Anzahl und gleichzeitige KI-Anfragen.
- Protokolle enthalten Zeit, Gerät, Dauer und Fehler, nie Inhalte.
- Speicher: SQLite auf einem Docker-Volume.
- Das Protokoll trägt eine Versionsnummer, damit ältere Apps eine verständliche Meldung bekommen.

Der PC kann dieselbe KI-Schnittstelle nutzen und erreicht die eigene KI dann auch von unterwegs.

## 7. Kopplung und Sicherheit

1. Der Betreiber erzeugt am Gateway einen Einladungscode für einen Nutzer.
2. Der PC löst ihn ein, legt den Palace an und erzeugt den Palace-Schlüssel.
3. Der PC zeigt einen QR-Code mit Gateway-Kennung, kurzlebigem Einmal-Code und Palace-Schlüssel.
4. Das iPhone scannt ihn. Der PC zeigt den Gerätenamen und fragt nach Bestätigung.

Der Palace-Schlüssel geht nie an das Gateway.

- **iPhone:** Schlüssel im Schlüsselbund, nur auf diesem Gerät; Daten mit iOS-Dateischutz; optional Face ID.
- **PC:** Schlüssel über den Windows-Anmeldeinformationsspeicher (DPAPI).
- **Verschlüsselung:** XChaCha20-Poly1305 aus einer geprüften Bibliothek, nichts Eigenes.
- **Verlorenes iPhone:** Gerät sperren und den Palace-Schlüssel erneuern. Daten, die schon auf dem Gerät liegen, lassen sich damit nicht zurückholen.
- **QR-Code:** läuft nach wenigen Minuten ab. Ein Foto davon ist trotzdem vertraulich, weil er den Schlüssel enthält.

**Grenze:** Für KI-Anfragen sehen Gateway und KI-Server den nötigen Text im Klartext. Nur der Briefkasten ist Ende-zu-Ende verschlüsselt.

### Bei Betrieb in einem Firmennetz mit der IT klären

- Darf im Firmennetz ein Dienst laufen, den gekoppelte Geräte von außen erreichen?
- Dürfen Firmennotizen auf (privaten) iPhones liegen?
- Sind ausgehendes UDP und HTTPS zum Relay erlaubt? Wird TLS aufgebrochen?
- Wo darf das eigene Relay stehen?

## 8. iPhone-App

### 8.1 Aufbau

```text
Einträge   Themen   ( + )   Fragen   Mehr
```

- **Einträge:** Aufgaben und Gedanken mit den Filtern vom PC (offen, dringend, bald fällig, überfällig, erledigt).
- **Themen:** Baum mit Unterthemen und Unsortiert.
- **( + ):** Schnellerfassung, von überall erreichbar, Tastatur sofort offen.
- **Fragen:** KI-Chat mit Verweisen auf Einträge.
- **Mehr:** Personen, Archiv, Papierkorb, Einstellungen, Geräte.

**Erfassen:** Die Notiz ist sofort gespeichert, danach formuliert die KI sie aus. Ohne Verbindung bleibt sie als Rohtext und wird später nachgeholt. Wer den Eintrag inzwischen geändert hat, behält seine Fassung, genau wie bei der Schnellerfassung am PC. Damit nur ein Gerät ausformuliert, übernimmt das erfassende Gerät.

### 8.2 Funktionen

| Funktion | PC | iPhone | Phase |
|---|---|---|---|
| Erfassen, KI-Ausformulierung, Vorschläge prüfen | ja | ja | 5 |
| Einträge ansehen, bearbeiten, abhaken, löschen | ja | ja | 5 |
| Themen ansehen, Eintrag verschieben | ja | ja | 5 |
| Suche und Filter | ja | ja | 5 |
| Unteraufgaben, Priorität, Fälligkeit, Wiederholung | ja | ja | 5 |
| Rückgängig | ja | ja | 5 |
| Themen anlegen, umbenennen, verschieben, Icons | ja | ja | 6 |
| Personen und mehrere Bearbeiter | ja | ja | 6 |
| Archiv, Papierkorb, Verknüpfungen | ja | ja | 6 |
| Fragen (Chat), Zusammenfassungen | ja | ja | 6 |
| Schritte vorschlagen, strukturieren, Dubletten zusammenführen | ja | ja | 6 |
| Erinnerungen | ja | ja, lokale Mitteilungen | 6 |
| Einträge per Mindpalace-Link teilen und importieren | ja | ja | 6 |
| Ressourcen | ja | Web, Text, Bilder, PDF | 6 |
| Farbschemata, Deutsch und Englisch | ja | ja | 6 |
| Diktat | ja | ja, über eigene Spracherkennung | 7 |
| Teilen-Menü, Widget, Siri, Aktionstaste | – | ja | 7 |
| Cloud-Dienste durchsuchen | ja | später, eigene Anmeldung nötig | offen |
| Backup-Import, Markdown-Kopie, Datenordner | ja | nein, bleibt am PC | – |
| Claude und Codex mit Abo | ja | über den eigenen PC; ChatGPT eventuell direkt | 6 |
| CLI-Verwaltung, Nutzungsseite | ja | nein | – |
| Globales Tastenkürzel, eigener Updater | ja | nein, TestFlight | – |

### 8.3 Technische Hinweise

- Das Rust-Modul liefert fertige Ansichtsdaten (z. B. „Liste für Thema X“), Swift enthält keine eigenen Datenregeln.
- `ios/build-rust.sh` baut das XCFramework für Gerät und Simulator.
- iroh direkt in `crates/mobile` einbinden, nicht zusätzlich die [Swift-Bindings](https://iroh.computer/blog/iroh-language-support). Sonst steckt iroh doppelt in der App.
- Teilen-Erweiterung und Widget haben wenig Speicher. Sie legen Notizen nur im gemeinsamen App-Group-Ordner ab, die App verarbeitet sie.
- iOS merkt sich höchstens 64 geplante lokale Mitteilungen. Nur die nächsten einplanen und bei jeder Gelegenheit erneuern.
- Eine am PC erledigte Aufgabe kann auf dem iPhone noch klingeln, solange es nicht synchronisiert hat.

### 8.4 Gestaltung

Alles, was über dem Inhalt schwebt, ist Liquid Glass. Der Inhalt selbst sieht nach Mindpalace aus: fast schwarz oder warmes Hellgrau, feine Linien, wenig Farbe, Punktmatrix als Akzent.

| Liquid Glass vom System | Mindpalace |
|---|---|
| Tab-Leiste, Navigationsleiste, Werkzeugleisten | Hintergrund und Farbschemata |
| Erfassen-Knopf, schwebende Aktionen | Listen, Eintragskarten, Editor |
| Sheets, Menüs, Suchfeld | Schriften, Prioritäten, Fälligkeiten |
| Schalter und Systemdialoge | Themen-Icons, Punktmatrix, leere Zustände |

- Standard-Elemente von SwiftUI verwenden, statt Glas nachzubauen. So passen neue iOS-Versionen automatisch.
- Karten und Listen bleiben matt. Glas auf Glas wird unruhig und schlecht lesbar.
- Die Akzentfarbe des gewählten Farbschemas färbt nur wichtige Aktionen, etwa den Erfassen-Knopf.
- „Transparenz reduzieren“ und „Kontrast erhöhen“ in allen Farbschemata testen.

| Token (`crates/app/src/theme.rs`) | Hell | Dunkel |
|---|---|---|
| Hintergrund | `#f6f6f4` | `#070707` |
| Karte | `#ffffff` | `#0e0e0f` |
| Text | `#0c0d0f` | `#f2f2ef` |
| Text, gedämpft | `#63666c` | `#9b9da3` |
| Text, blass | `#8d9096` | `#6f737a` |

- **Schriften** aus `crates/app/assets/fonts`: Funnel Sans für die Oberfläche, Geist Mono für Zahlen und Daten. Lizenzen (OFL) mitliefern und Dynamic Type unterstützen.
- **Farbschemata** aus `crates/app/assets/themes.json`, per Rust in feste Farben umgerechnet.
- **Icons:** dieselben Themen-Icons wie am PC, damit ein Thema überall gleich aussieht. SF Symbols nur für Systemaktionen.
- **Punktmatrix:** `crates/dotscope` hat keine UI-Abhängigkeiten und rechnet auf der CPU. Sparsam einsetzen, etwa beim Laden der KI-Antwort, und Akkuverbrauch messen. „Bewegung reduzieren“ beachten.
- **App-Icon:** Motiv aus `assets/icon.svg` (drei gestapelte Karten). iOS rundet selbst ab, deshalb ohne eigene Rundung und Rand, Hintergrund randlos. Karten als einzelne Ebenen für Icon Composer, dazu dunkle und getönte Variante.

## 9. Phasen

### Phase 0: Verbindung beweisen
- [ ] Bei Firmennetz: Fragen an die IT stellen (Abschnitt 7)
- [ ] Kleiner iroh-Server und Client in Rust
- [ ] Test: Laptop im Mobilfunk-Hotspot, ohne VPN, zum Gateway
- [ ] KI-Anfrage mit JSON-Schema über diese Verbindung, Adresse nur aus der Konfiguration

**Fertig, wenn** eine Notiz von außerhalb eine gültige KI-Antwort vom eigenen Server bekommt, einmal direkt und einmal erzwungen über das Relay. **Klappt das nicht, hier stoppen** und den Weg mit der IT neu wählen, bevor der Rest gebaut wird.

### Phase 1: Kern aufteilen
- [ ] `crates/palace` herauslösen, `core` exportiert weiter
- [ ] Erfassungszeit im Prompt
- [x] Feste Namen entfernen (4.6)
- [ ] CI baut `palace` zusätzlich für iOS und linux/arm64

**Fertig, wenn** alle Tests laufen und sich die PC-App unverändert verhält.

### Phase 2: Sync-Logik ohne Netzwerk
- [ ] Änderungen erkennen, zusammenführen, verschlüsseln
- [ ] Feste IDs für Wiederholungen
- [ ] Zufallstests: beliebige Änderungen, Reihenfolgen und Doppelzustellung ergeben auf allen Geräten denselben Stand

**Fertig, wenn** die Zufallstests stabil laufen und unbekannte Felder erhalten bleiben.

### Phase 3: Gateway
- [ ] Kopplung, Briefkasten, KI, Grenzen, Sperren
- [ ] Beispielkonfiguration und `gateway check`
- [ ] Docker-Image für amd64 und arm64, Anleitung „Eigene KI anbinden“

**Fertig, wenn** zwei Test-Clients nacheinander online gehen und trotzdem gleiche Daten haben, und wenn die Einrichtung nach Anleitung mit zwei verschiedenen KI-Servern klappt.

### Phase 4: PC-App
- [ ] Rückgängig umbauen (4.2)
- [ ] Sync einbinden, Editor-Konflikte behandeln
- [ ] Einstellungen › Geräte: QR-Code, Geräteliste, letzter Sync, Trennen
- [ ] Vor dem ersten Sync automatische Sicherung

**Fertig, wenn** zwei PC-Instanzen mit getrenntem `MINDPALACE_USER_DATA` und eigenem Datenordner sauber synchronisieren. **Nur mit Kopien echter Daten testen.**

### Phase 5: iPhone-App, erste Version
- [ ] Xcode-Projekt, Rust-Anbindung, Design-Grundlage, App-Icon
- [ ] Kopplung, Erfassen mit KI, Listen, Themen, Bearbeiten, Suche
- [ ] Offline-Warteschlange und Sync-Status
- [ ] Erste TestFlight-Version

**Fertig, wenn** du eine Woche damit arbeiten kannst, ohne dass etwas verloren geht oder doppelt erscheint.

### Phase 6: Funktionsumfang wie am PC
- [ ] Alle mit „6“ markierten Funktionen aus 8.2
- [ ] KI-Aufträge über den eigenen PC
- [ ] Regeln für ChatGPT-Abo in iPhone-Apps klären, dann entscheiden

### Phase 7: iPhone-Extras
- [ ] Teilen-Menü, Widget, Siri und Aktionstaste
- [ ] Diktat
- [ ] Stille Push-Nachrichten ohne Inhalt. Der Apple-Schlüssel dafür gehört zum Herausgeber der App; fremde Gateways brauchen einen eigenen App-Build oder verzichten darauf

### Phase 8: Im Team ausrollen
- [ ] Eigenes oder bezahltes Relay
- [ ] Sicherheitsprüfung von Kopplung und Gateway
- [ ] Kurzanleitung, Überwachung, Umgang mit verlorenen Geräten

Phase 1 und 2 gehen unabhängig von der IT-Antwort.

**Aufwand:** Mit Claude Code grob 30–60 Minuten reine Schreibzeit über alle Phasen. Dazu kommen Builds, Fehlersuche, Tests auf dem Gerät und deine Entscheidungen. Wie lange die IT braucht, ist offen.

## 10. Risiken

| Risiko | Umgang |
|---|---|
| Firmennetz blockiert iroh | Phase 0 zuerst; Relay über HTTPS; sonst Tailscale oder Reverse-Proxy der IT |
| Sync verliert Daten | Zufallstests, Sicherung vor dem ersten Sync, Papierkorb, Konfliktversionen, Schutz vor Massenlöschung |
| Öffentliche Relays fallen aus oder drosseln | Laut [iroh-Doku](https://docs.iroh.computer/relays/rate-limiting) nur für Entwicklung gedacht; vor Phase 8 ersetzen |
| Gateway oder KI-Server ist aus | Erfassen und Bearbeiten gehen weiter, KI und Sync warten |
| TestFlight-Version läuft nach 90 Tagen ab | Regelmäßig neu hochladen, z. B. monatlich per CI |
| Verschiedene App-Versionen | Unbekannte Felder erhalten, Protokollversion prüfen |

## 11. Verteilung

- **TestFlight intern:** bis zu 100 Personen mit Zugang zum App-Store-Connect-Team, ohne Beta-Prüfung.
- **TestFlight extern:** bis zu 10.000 Personen, die erste Version wird geprüft.
- **Später:** nicht gelisteter App-Store-Eintrag. Dafür braucht die Prüfung einen Weg, die App ohne Firmennetz zu testen, etwa einen Demo-Modus.

Quelle: [Apple, TestFlight-Übersicht](https://developer.apple.com/help/app-store-connect/test-a-beta-version/testflight-overview/)

## 12. Womit es losgeht

**Voraussetzungen auf dem Mac:** aktuelles Xcode, Rust, dieses Repo, ein OpenAI-kompatibler KI-Server zum Testen, Zugang zum Apple-Entwicklerkonto.

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

Die PC-App ist nur für Windows gedacht. Phase 4 also dort bauen und testen, Phase 5 bis 7 auf dem Mac. Phase 1 bis 3 gehen auf beiden, sofern sich `core` auf macOS bauen lässt.

**Erster Auftrag für eine neue Sitzung:**

> Lies `docs/plans/ios-companion.md`. Setze Phase 0 um: ein minimaler iroh-Server und ein Client in `crates/link`, der eine Anfrage mit JSON-Schema an einen einstellbaren OpenAI-kompatiblen Server weitergibt. Adresse, Schlüssel und Modell kommen nur aus der Konfiguration, nichts davon steht im Code. Noch kein Sync und keine iPhone-App.

### Offene Entscheidungen

1. Welche iOS-Version haben die iPhones im Team mindestens?
2. Wo läuft später das eigene Relay?
3. Sollen Chats mit synchronisiert werden? Der Plan geht von Ja aus.
4. Reichen 30 Tage Aufbewahrung im Briefkasten?
5. Wer verwaltet Einladungen und gesperrte Geräte?
