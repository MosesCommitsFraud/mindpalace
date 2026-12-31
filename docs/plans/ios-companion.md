# Plan: Mindpalace fürs iPhone

Stand: 29.12.2026 · Status: iPhone-App, Abgleich und Gateway gebaut und gekoppelt getestet, dazu Dateien, Speicheranzeige, Teamcode, Farbschemata und Englisch. Seit 0.3.0 auch Diktat über das Gateway und eine neue Oberfläche der iPhone-App. Der Abgleich in der PC-App ist gebaut und im Kern getestet, die Oberfläche noch nicht von Hand. Offen: Dateien am PC (Phase 8), Phase 9

Dieses Dokument reicht aus, um an einem anderen Rechner weiterzumachen. Einstieg: [Womit es losgeht](#12-womit-es-losgeht).

## 1. Ziel

- **Die iPhone-App funktioniert vollständig allein:** ohne PC-App, Gateway, Konto oder eingerichtete KI. PC und Gateway sind Erweiterungen.
- Sie soll später ohne Umbau in den öffentlichen App Store können.
- Auf dem iPhone erfassen, lesen, bearbeiten und die KI nutzen, auch wenn der Laptop aus ist.
- Beliebig viele eigene Geräte lassen sich koppeln: iPhone mit PC, aber auch PC mit PC. Abgeglichen wird über das eigene, immer laufende Gateway.
- Synchronisiert werden Einträge, Erinnerungen, Themen, Links und Dateien. Der Abgleich läuft ohne Sync-Knopf. Beide Geräte müssen nicht gleichzeitig an sein.
- Die Daten liegen bei den Nutzern: vollständige Kopie auf jedem eigenen Gerät, keine lesbare Kopie auf einem Server.
- Jeder kann seine eigene lokale KI anbinden. Claude und ChatGPT sind zusätzlich möglich, aber nie Voraussetzung (Abschnitt 6).
- Im Repo und in den fertigen Apps stehen keine festen Server, Namen oder Zugänge. Alles davon trägt der Nutzer selbst ein.
- Kein Tailscale und keine VPN-App auf dem iPhone.

Vorerst nicht dabei: Android, iPad-Layout, gemeinsame Palaces mehrerer Personen.

## 2. Entscheidungen

| Thema | Entscheidung | Grund |
|---|---|---|
| Selbstständigkeit | iPhone-App ist eine eigene App, kein Zubehör zur PC-App | App Store; auch für Nutzer ohne Windows-PC |
| Repo | Monorepo: PC, iPhone, Gateway und Plugin in `mindpalace` | Kern, Sync und Protokoll ändern sich gemeinsam, in einem Commit |
| Gestaltung | Liquid Glass für Systemelemente, Mindpalace-Look für Inhalte | Wirkt auf dem iPhone richtig und bleibt erkennbar |
| Oberfläche | Swift mit SwiftUI | Nur iPhone; Widget, Teilen-Menü und Siri direkt nutzbar |
| Logik | Gemeinsamer Rust-Kern, per UniFFI angebunden | Prompts, Einsortierung, Wiederholungen und Sync gibt es nur einmal |
| Verbindung | [iroh](https://iroh.computer/blog/v1) 1.x | Verschlüsselt, ohne offenen Port, seit Juni 2026 stabil |
| Immer erreichbare Stelle | Mindpalace-Gateway, als Container selbst betrieben, optional | Der KI-Server selbst bleibt von außen unerreichbar |
| Betrieb des Gateways | Immer ein eigener Container; von Hand gestartet oder über ein [Agent Plugin](https://agent-plugins.org/specification) | Offener Standard; die Plattform muss Mindpalace nicht kennen |
| KI | Optional und frei wählbar: Apple-Modell auf dem Gerät, eigener OpenAI-kompatibler Server oder API-Schlüssel | Kein Anbieter ist Voraussetzung |
| Sync | Änderungen pro Feld über das Gateway, das den ganzen Stand verschlüsselt speichert | Offline-fähig, Konflikte bleiben klein |
| Verteilung | Erst TestFlight, danach öffentlicher App Store | Bis zu 100 interne Tester ohne Beta-Prüfung |
| Mindestversion | iOS 26.1 (für das Eingabefeld in der Tab-Leiste) | Weniger Sonderfälle; vorher Geräte im Team prüfen |

## 3. Aufbau

Das iPhone enthält Kern und Daten komplett selbst. Alles außerhalb des Kastens „iPhone“ ist optional.

```mermaid
flowchart LR
  subgraph iPhone
    UI[SwiftUI] --> RK[Rust-Kern und lokale Daten]
    RK -.-> AM[Apple-Modell]
  end
  subgraph PC["PC, optional"]
    APP[Mindpalace, GPUI] --> PK[Rust-Kern und lokale Kopie]
  end
  subgraph SRV["Eigener Rechner oder Server, optional"]
    GW[Gateway] --> BK[(Kleine Datenbank, nur Chiffrat)]
  end
  GW -->|eingestellte Adresse| LLM[Eigene lokale KI]
  RK <-.->|iroh| GW
  RK -.->|HTTP oder HTTPS| LLM
  PK <-.->|iroh| GW
```

iroh baut nur ausgehende Verbindungen auf. Klappt der direkte Weg nicht, leitet ein Relay den verschlüsselten Verkehr weiter.

### Betriebsarten

| Betrieb | Was geht |
|---|---|
| Nur iPhone | Alle Funktionen mit Einträgen, Themen, Suche, Erinnerungen, Export und Import |
| iPhone mit KI | Zusätzlich ausformulieren, fragen, zusammenfassen; über Apple-Modell, eigenen Server oder API-Schlüssel |
| iPhone mit Gateway | Zusätzlich eigene KI von unterwegs |
| Mehrere Geräte mit Gateway | Automatischer Abgleich, auch wenn sie nie gleichzeitig online sind; KI über den eigenen PC |
| Mehrere Geräte ohne Gateway | Später: direkter Abgleich, wenn beide gleichzeitig online sind |

Daraus folgt:

- Der Palace entsteht beim ersten Start auf dem iPhone. Gekoppelt werden kann jederzeit später.
- Kein Menüpunkt und keine Fehlermeldung setzt die PC-App voraus. Sync-Status und PC-Hinweise erscheinen erst nach dem Koppeln.
- Alle KI-Funktionen haben einen Weg ohne KI. Titel, Thema und Fälligkeit lassen sich immer von Hand setzen.

### Neue Teile im Repo

| Pfad | Inhalt |
|---|---|
| `crates/palace` | Plattformneutraler Teil von `crates/core` |
| `crates/sync` | Änderungen erkennen, zusammenführen, verschlüsseln; kein Netzwerk |
| `crates/link` | iroh-Verbindung, Protokoll, Kopplung; für Clients und Gateway |
| `crates/gateway` | Selbst betriebener Dienst, Docker-Image für linux/amd64 und linux/arm64 |
| `.agents/plugins/marketplace.json` | Katalog: sagt einer Plattform, wo im Monorepo Plugins liegen |
| `plugins/mindpalace-gateway/` | Agent Plugin: `plugin.json`, `mcp.json`, Symbol, Anleitung; kein eigener Programmcode |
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
| Adresse, API-Schlüssel und Modell der KI | In der iPhone-App oder in der Konfiguration des Gateways |
| Relay | Konfiguration des Gateways; Standard sind die öffentlichen iroh-Relays |
| Gateway-Kennung | Wird beim ersten Start erzeugt, kommt per Einladung auf das erste Gerät und per QR-Code auf weitere |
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

`Resource` speichert Dateien bis 8 MB als Text oder Base64 direkt in `mindpalace.json`. Das iPhone legt Dateien bis 100 MB einzeln neben den Einträgen ab (`Content::Stored`, `crates/mobile/src/files.rs`). Mit einem Gateway ab 0.2.0 gehen sie verschlüsselt und in Stücken mit; andere iPhones laden sie beim Öffnen. Der PC zeigt solche Dateien noch nicht an, und seine eingebetteten bleiben auf ihm: Andere Geräte zeigen dann, wo die Datei liegt.

Wichtig: Fehlender Dateiinhalt auf einem anderen Gerät ist keine Löschung. Der Sync darf ihn am Ursprungsgerät nie entfernen, auch nicht, wenn dort der Titel geändert wird.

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

**Synchronisiert werden:** Einträge, Themen, Links, Papierkorb, Personen, Zusammenfassungen, ausgeblendete Hinweise und Chats (`chats.json`).
**Lokal bleiben:** Darstellung, Fenster, KI-Anbieter, Schlüssel, Pfade.

### 5.3 Speicher im Gateway

Das Gateway hat eine kleine SQLite-Datenbank mit dem **vollständigen, aktuellen Stand, aber verschlüsselt**. Den Schlüssel kennen nur die eigenen Geräte. Es ist damit immer da, ohne etwas lesen zu können.

1. Ein Gerät speichert zuerst lokal, verschlüsselt dann die Änderung und schickt sie ans Gateway.
2. Verbundene Geräte bekommen sie sofort, andere beim nächsten Öffnen. Jedes holt alles ab seiner letzten Nummer.
3. Wird die Liste lang, fasst ein Gerät sie zu einem verschlüsselten Gesamtstand zusammen. Erst wenn der vollständig gespeichert ist, löscht das Gateway die darin enthaltenen Änderungen.
4. Ein neues oder lange abwesendes Gerät lädt Gesamtstand und spätere Änderungen. Kein anderes Gerät muss dafür an sein.

- Zusammengeführt wird auf den Geräten, weil das Gateway die Inhalte nicht lesen kann.
- Doppelt zugestellte Änderungen dürfen nichts ändern.
- Das Gateway sieht Zeitpunkte, Größen und Gerätekennungen, aber keine Titel oder Texte.
- **Wiederherstellung:** Beim Einrichten zeigt die App einen Wiederherstellungsschlüssel zum sicheren Aufbewahren. Gehen alle Geräte verloren, kommt der Palace damit und mit einer neuen Einladung vom Gateway zurück. Ohne ihn kann niemand die Daten entschlüsseln.

**Zwei gefüllte Palaces koppeln:** Wer zwei Geräte schon getrennt benutzt, hat auf beiden Daten. Vor dem Koppeln sichern beide Geräte ihren Stand, danach werden alle Einträge vereint. Gleichnamige Themen und Personen schlägt die App zum Zusammenlegen vor. Gelöscht wird dabei nichts.

### 5.4 Später: direkt zwischen Geräten

Mit iroh können sich zwei Geräte auch ohne Gateway abgleichen, aber nur, wenn beide gleichzeitig online sind. Das ist eine spätere Ergänzung für Nutzer ohne eigenen Server und nicht Teil der ersten Version. Das Änderungsformat ist dasselbe.

### 5.5 Wann synchronisiert wird

- **PC:** beim Start, nach Änderungen und über eine dauerhaft offene Verbindung zum Gateway.
- **iPhone, App wird geöffnet:** Der letzte Stand ist sofort sichtbar, Neues vom Gateway folgt, sobald die Verbindung steht. Der PC muss nicht an sein.
- **iPhone, App offen:** Änderungen erscheinen laufend.
- **iPhone, App wird verlassen:** iOS gewährt kurz Zeit, um Offenes noch zu senden.
- **iPhone, App geschlossen:** Hintergrund-Aktualisierung, deren Zeitpunkt iOS bestimmt. Änderungen vom PC erscheinen unter Umständen erst beim Öffnen. Stille Push-Nachrichten (Phase 9) verbessern das, garantieren es aber nicht.

## 6. Gateway und KI

### KI auf dem iPhone

Die KI ist nach der Installation aus. Der Nutzer wählt einen oder mehrere Wege:

| Weg | Voraussetzung | Phase |
|---|---|---|
| Apple-Modell auf dem Gerät | iOS 26 und ein Gerät mit eingeschalteter Apple Intelligence | 2 |
| Eigener Server, Adresse direkt in der App | iPhone erreicht den Server, z. B. im Heimnetz oder per HTTPS | 2 |
| Eigener API-Schlüssel | Konto beim Anbieter, Abrechnung nach Verbrauch | 3 |
| Eigener Server über das Gateway | Gateway eingerichtet und gekoppelt | 8 |
| Claude oder Codex über den eigenen PC | PC gekoppelt und an | 8 |

- **Apple-Modell:** kann feste Datenstrukturen ausgeben, passt also zum Ausformulieren. Es ist klein. Vor dem Bauen mit deutschen Notizen und vielen Themen testen; für Fragen über den ganzen Palace reicht es vermutlich nicht.
- **Direkte Adresse:** Für HTTP im lokalen Netz nur `NSAllowsLocalNetworking` freigeben, nicht die Sperre für unverschlüsselte Verbindungen insgesamt. Öffentliche Adressen nur per HTTPS. iOS fragt außerdem nach der Freigabe fürs lokale Netzwerk. Verhalten mit reinen IP-Adressen auf dem Gerät testen.
- **Einwilligung:** Bevor Notizen das iPhone erstmals verlassen, nennt die App Empfänger und Inhalt und fragt ausdrücklich nach. Das gilt je Anbieter und lässt sich widerrufen.

### Eigene KI über das Gateway

Voraussetzung ist ein Server mit OpenAI-kompatibler Schnittstelle (`/v1/models`, `/v1/chat/completions`). Der Ablauf für jeden Nutzer:

1. Gateway starten, auf dem KI-Server oder einem anderen Rechner, der ihn erreicht, als Plugin oder von Hand als Container (unten).
2. Adresse, bei Bedarf API-Schlüssel und Modell eintragen.
3. `gateway check` ausführen. Der Befehl prüft Verbindung, Modell und eine Antwort im JSON-Format.
4. Das erste Gerät per Einladung koppeln, iPhone oder PC.

**Strukturierte Antworten:** Am besten unterstützt der Server `response_format` mit JSON-Schema. Lehnt er es ab, nutzt Mindpalace heute schon einfachere Stufen mit dem Schema im Prompt. Manche Zwischenserver verwerfen die Angabe aber ohne Fehler. `gateway check` und der Verbindungstest in der App müssen das erkennen und dauerhaft auf „Schema im Prompt“ umstellen können.

### Diktat über das Gateway

Entschieden am 29.12.2026: Diktiert wird über denselben Weg wie die eigene KI. Das Sprachmodell läuft auf dem eigenen Rechner (z. B. neben dem KI-Server), eingetragen wird es im Gateway, nicht in der App.

- **Gateway ab 0.3.0:** eigene Einstellungen `DICTATION_BASE_URL`, `DICTATION_MODEL` und `DICTATION_API_KEY`, weil Sprachmodell und KI meist auf verschiedenen Ports laufen. Der Server braucht `POST /v1/audio/transcriptions` (OpenAI-kompatibel, z. B. vLLM), dieselbe Schnittstelle wie beim Diktat am PC (`crates/dictation/src/server.rs`). `gateway check` und `gateway_status` prüfen ihn mit.
- **Protokoll:** zwei neue Anfragen, `DictationInfo` (gibt es ein Sprachmodell?) und `Transcribe` (Aufnahme hinein, Text zurück). Die Protokollversion bleibt; ältere Gateways antworten mit „bitte aktualisieren“, der Knopf erklärt dann, was fehlt.
- **App:** Mikrofon-Knopf im Erfassen-Feld und bei „Fragen“, immer sichtbar; bietet das Gateway kein Sprachmodell an, sagt er, was fehlt. Aufgenommen wird WAV, 16 kHz, mono, höchstens 5 Minuten. Der rote Knopf beendet die Aufnahme und legt den Text ins Feld, der Pfeil daneben schickt ihn gleich ab. Schlägt es fehl, bleibt die Aufnahme zum Wiederholen da.
- **Mitlesen (ab 0.3.9):** Während der Aufnahme stehen die Wörter schon im Feld. Das macht die Spracherkennung von iOS auf dem Gerät (`LiveWords`: `SpeechTranscriber`, auf älteren iPhones `DictationTranscriber`), ohne Anfrage ans Gateway, denn dort zählt jede Umwandlung gegen das Limit pro Stunde. Am Ende ersetzt der Text vom Gateway die Vorschau. Die Sprache lädt iOS beim ersten Diktat einmal nach; kann das Gerät es nicht, kommt der Text wie bisher am Ende. Zum Ausprobieren ohne Mikrofon: Startargument `-voice datei.wav` (nur Debug).
- **Datenschutz:** Die Aufnahme geht verschlüsselt ans Gateway und von dort im Klartext an das Sprachmodell. Das Gateway speichert sie nicht und schreibt keine Inhalte ins Protokoll.

### Gateway als Plugin mit MCP-Server

Das Paket folgt der [Agent-Plugins-Spezifikation 1.1](https://agent-plugins.org/specification), einem offenen Format für Skills, MCP-Server und Hooks. Eine Plattform, die es unterstützt, braucht nur die Adresse dieses Repos.

**Ablauf für den Betreiber:** Repo-Adresse eintragen, Plugin installieren, KI-Adresse und Modell angeben, Einladung erzeugen, im iPhone oder PC einlösen. Alles, was dabei läuft, kommt aus diesem Repo.

**MCP startet und steuert das Gateway, transportiert aber keine Notizen und keine KI-Anfragen.** MCP gibt einer KI Werkzeuge. Hier ist es umgekehrt: Das iPhone will eine KI benutzen. Die passende MCP-Funktion („Sampling“) ist [abgekündigt](https://modelcontextprotocol.io/specification/draft/client/sampling).

```mermaid
flowchart LR
  PL[Plattform] -->|startet, MCP| GW[Gateway im eigenen Container]
  GW --> DB[(SQLite, verschlüsselt)]
  H[iPhone oder PC] <-->|iroh| GW
  GW -->|OpenAI-kompatibel| KI[Eigene lokale KI]
```

`.agents/plugins/marketplace.json` zeigt auf das Plugin im Monorepo. Dieser Katalog gehört nicht zur Spezifikation, wird aber z. B. von Codex benutzt:

```json
{
  "name": "mindpalace",
  "plugins": [
    {
      "name": "mindpalace-gateway",
      "source": { "source": "local", "path": "./plugins/mindpalace-gateway" }
    }
  ]
}
```

`plugins/mindpalace-gateway/plugin.json`:

```json
{
  "$schema": "https://agent-plugins.org/schemas/1.1.0/plugin.schema.json",
  "name": "mindpalace-gateway",
  "displayName": "Mindpalace Gateway",
  "version": "0.3.0",
  "description": "Encrypted sync and access to your own AI for Mindpalace devices",
  "license": "MIT"
}
```

`plugins/mindpalace-gateway/mcp.json`:

```json
{
  "$schema": "https://agent-plugins.org/schemas/1.1.0/mcp.schema.json",
  "mcpServers": {
    "gateway": {
      "type": "stdio",
      "command": "docker",
      "args": [
        "run", "-i", "--rm",
        "-v", "mindpalace-gateway:/data",
        "-e", "AI_BASE_URL", "-e", "AI_MODEL", "-e", "AI_API_KEY", "-e", "RELAY_URL",
        "ghcr.io/mosescommitsfraud/mindpalace-gateway:0.3.0", "mcp"
      ]
    }
  }
}
```

| MCP-Werkzeug | Zweck |
|---|---|
| `gateway_status` | Läuft es, ist die KI erreichbar, welche Einstellung fehlt |
| `create_invitation` | Kurzlebiger Code für das erste Gerät eines Nutzers |
| `create_team_code`, `list_team_codes`, `revoke_team_code` | Ein Code für mehrere Personen, jede mit eigenem Palace |
| `list_devices`, `revoke_device` | Gekoppelte Geräte ansehen und sperren |

- **Einstellungen:** `AI_BASE_URL`, `AI_MODEL`, `AI_API_KEY` und optional `RELAY_URL` und `STORAGE_LIMIT_MB` als Umgebungsvariablen. Die Spezifikation kennt kein Format für Einstellungen oder Geheimnisse; der Betreiber trägt sie in seiner Plattform ein. Fehlt etwas, startet das Gateway trotzdem und `gateway_status` nennt es.
- **KI-Adresse:** direkt der OpenAI-kompatible Server. Ein Endpunkt, der einen eigenen Assistenten mit Systemprompt dazwischenschaltet, verfälscht die Antworten.
- **Einladungen nur für Betreiber:** `create_invitation`, `create_team_code` und `revoke_device` dürfen im normalen Chat nicht freigegeben sein. Bietet die Plattform keine Freigabe pro Werkzeug, schaltet `GATEWAY_ADMIN_TOOLS=off` sie ab; dann gibt es Einladungen nur mit `gateway invite` auf dem Server.
- **Eigener Container:** `docker run` ist ein verbreiteter Startbefehl für MCP-Server. Das Gateway läuft so getrennt von der Plattform. Eine Plattform kann den Befehl auch auslesen und den Container selbst mit strengeren Grenzen starten.
- **Dauerbetrieb:** Die Plattform muss den Container dauerhaft laufen lassen, nicht nur während eines Chats. Die Datenbank liegt im Volume und übersteht Neustarts und Updates. Eine Sperrdatei verhindert zwei Gateways mit denselben Daten.
- **Ohne Plattform:** Derselbe Container läuft auch einzeln mit `serve` statt `mcp`, etwa über Docker Compose.
- Das Gateway braucht keinen offenen Port nach außen, nur ausgehende Verbindungen.
- Wer die Plattform betreibt, kann KI-Anfragen lesen, die gespeicherten Daten aber nicht.
- PC-App und iPhone-App werden wie bisher getrennt installiert.

**Veröffentlichen:** Der Tag `gateway-v…` baut das Docker-Image für amd64 und arm64 und legt es in der GitHub-Registry ab. Erst danach die Version in `plugin.json` und `mcp.json` anheben, sonst verweist das Plugin auf ein fehlendes Image. CI prüft beide Dateien gegen die offiziellen Schemas und vergleicht die Versionen.

### Claude und ChatGPT mit Abo

Stand Dezember 2026, vor der Umsetzung erneut prüfen:

| Weg | Abo nutzbar? | Bedingung | Phase |
|---|---|---|---|
| Claude oder Codex **über den eigenen PC** | ja | PC ist an, dort angemeldet | 8 |
| ChatGPT-Abo direkt in der App | voraussichtlich | Weg für Open-Source-Apps; für native iPhone-Apps noch zu klären | 3, nach Prüfung |
| Claude-Abo direkt in der App | nein | Von Anthropic nicht erlaubt | – |
| Eigener API-Schlüssel (Anthropic, OpenAI) | nein, Abrechnung nach Verbrauch | Schlüssel nur im Schlüsselbund | 3 |

**Über den eigenen PC:** Das iPhone legt einen verschlüsselten KI-Auftrag im Gateway ab. Der PC führt ihn mit dem dort installierten Claude Code oder Codex aus und schickt das Ergebnis zurück.

- Die Anmeldung bleibt beim jeweiligen Programm auf dem PC. Zugangsdaten gehen nie ans iPhone oder Gateway.
- Der PC nimmt nur die festen Mindpalace-Aufgaben an (ausformulieren, fragen, zusammenfassen …), keine freien Befehle. Die Einschränkungen aus `cli_policy.json` gelten weiter.
- Nur für das eigene Konto und die eigenen Geräte. Ist der PC aus, bleibt der Auftrag liegen oder die lokale KI übernimmt, je nach Einstellung.
- Anthropic erlaubt die Anmeldung am unveränderten Claude Code mit eigenem Abo, regelt diesen Fernaufruf aber nicht ausdrücklich.

**Claude:** [Anthropics Regeln](https://code.claude.com/docs/en/legal-and-compliance) verbieten Drittanbietern, eine Claude.ai-Anmeldung einzubauen oder Anfragen über Abo-Zugänge ihrer Nutzer zu leiten.

**ChatGPT:** „Sign in with ChatGPT“ kann das Abo-Kontingent freigeben. Für kommerzielle Apps nur für ausgewählte Partner, für [Open-Source- und lokal betriebene Apps](https://developers.openai.com/siwc/token-sharing-open-source) ist es dokumentiert. Die [Seite für iOS](https://developers.openai.com/siwc/native-mobile) beschreibt nur die Anmeldung, nicht das Kontingent. Vor dem Bauen klären.

### Aufgaben

| Bereich | Anfragen |
|---|---|
| Kopplung | Einladung oder Teamcode einlösen, Geräte auflisten, Gerät sperren |
| Speicher | Änderungen ablegen und abholen, bei Neuem benachrichtigen, Gesamtstand; Dateien in Stücken, belegter Platz und Grenze |
| KI | Modelle auflisten, Anfrage mit JSON-Schema, abbrechen |
| Diktat | Aufnahme in Text umwandeln, abbrechen |

- Das iPhone baut den Prompt selbst, weil nur dort die Themen im Klartext liegen.
- Das Gateway akzeptiert nur diese Anfragen. **Es leitet keine frei wählbaren Adressen weiter** und ist damit kein Zugang zum Intranet.
- Grenzen pro Gerät für Größe, Anzahl und gleichzeitige KI-Anfragen.
- Protokolle enthalten Zeit, Gerät, Dauer und Fehler, nie Inhalte.
- Speicher: SQLite auf einem Docker-Volume.
- Das Protokoll trägt eine Versionsnummer, damit ältere Apps eine verständliche Meldung bekommen.

Der PC kann dieselbe KI-Schnittstelle nutzen und erreicht die eigene KI dann auch von unterwegs.

## 7. Kopplung und Sicherheit

Kopplung ist freiwillig und kann von jedem Gerät ausgehen:

1. Der Betreiber erzeugt am Gateway eine Einladung. Das erste Gerät, iPhone oder PC, löst sie ein und erzeugt den Palace-Schlüssel.
2. Für ein weiteres Gerät zeigt es einen Code: als QR-Code und als Text zum Kopieren für PCs ohne Kamera. Er enthält die Gateway-Kennung, einen kurzlebigen Einmal-Code und den Palace-Schlüssel.
3. Das neue Gerät liest ihn ein. Das vorhandene zeigt dessen Namen und fragt nach Bestätigung.
4. Danach lädt das neue Gerät den Stand vom Gateway. Weitere Geräte kann jedes gekoppelte hinzufügen.

Der Palace-Schlüssel geht nie an das Gateway.

- **iPhone:** Schlüssel im Schlüsselbund, nur auf diesem Gerät; Daten mit iOS-Dateischutz; optional Face ID.
- **PC:** Schlüssel über den Windows-Anmeldeinformationsspeicher (DPAPI).
- **Verschlüsselung:** XChaCha20-Poly1305 aus einer geprüften Bibliothek, nichts Eigenes.
- **Verlorenes iPhone:** Gerät sperren und den Palace-Schlüssel erneuern. Daten, die schon auf dem Gerät liegen, lassen sich damit nicht zurückholen.
- **QR-Code:** läuft nach wenigen Minuten ab. Ein Foto davon ist trotzdem vertraulich, weil er den Schlüssel enthält.

- **Neues iPhone ohne PC:** Die lokalen Daten sind Teil des iPhone-Backups. Zusätzlich gibt es Export und Import als Datei. Der Palace-Schlüssel wandert nicht mit, ein gekoppeltes iPhone muss also neu gekoppelt werden.

**Grenze:** Für KI-Anfragen sieht der gewählte KI-Server den nötigen Text im Klartext, bei diesem Weg auch das Gateway. Nur der Speicher ist Ende-zu-Ende verschlüsselt.

### Bei Betrieb in einem Firmennetz mit der IT klären

- Darf im Firmennetz ein Dienst laufen, den gekoppelte Geräte von außen erreichen?
- Dürfen Firmennotizen auf (privaten) iPhones liegen?
- Sind ausgehendes UDP und HTTPS zum Relay erlaubt? Wird TLS aufgebrochen?
- Wo darf das eigene Relay stehen?

## 8. iPhone-App

### 8.1 Aufbau

**Erster Start:** Kein Konto, keine Pflichtfragen. Die App öffnet einen leeren Palace, erfassen geht sofort. KI und Kopplung bietet sie später in den Einstellungen an.

```text
Einträge   Themen   ( + )   Fragen   Mehr
```

- **Einträge:** Aufgaben und Gedanken mit den Filtern vom PC (offen, dringend, bald fällig, überfällig, erledigt).
- **Themen:** Baum mit Unterthemen und Unsortiert.
- **( + ):** Schnellerfassung, von überall erreichbar, Tastatur sofort offen.
- **Fragen:** KI-Chat mit Verweisen auf Einträge.
- **Mehr:** Personen, Archiv, Papierkorb, Einstellungen, KI, Geräte koppeln. Ohne eingerichtete KI erklärt „Fragen“ die Möglichkeiten und bietet die normale Suche an.

**Erfassen:** Mit KI gibt es nur ein Feld und die Themenwahl („Thema: automatisch“); Titel, Termin, Priorität, Schritte und Thema legt die KI fest. Danach zeigt dasselbe Fenster das Ergebnis zum Anpassen. Die Notiz ist sofort gespeichert, danach formuliert die KI sie aus. Ohne eingerichtete KI ist sie ein normaler Eintrag, den der Nutzer selbst einsortiert, ohne Wartestatus. Ist die KI nur gerade nicht erreichbar, bleibt sie als Rohtext und wird später nachgeholt. Wer den Eintrag inzwischen geändert hat, behält seine Fassung, genau wie bei der Schnellerfassung am PC. Damit nur ein Gerät ausformuliert, übernimmt das erfassende Gerät.

### 8.2 Funktionen

| Funktion | PC | iPhone | Phase |
|---|---|---|---|
| Erfassen, KI-Ausformulierung, Vorschläge prüfen | ja | ja | 2 |
| Einträge ansehen, bearbeiten, abhaken, löschen | ja | ja | 2 |
| Themen ansehen, Eintrag verschieben | ja | ja | 2 |
| Suche und Filter | ja | ja | 2 |
| Unteraufgaben, Priorität, Fälligkeit, Wiederholung | ja | ja | 2 |
| Rückgängig | ja | ja | 2 |
| Themen anlegen, umbenennen, verschieben, Icons | ja | ja | 2 |
| Personen und mehrere Bearbeiter | ja | ja | 3 |
| Archiv, Papierkorb, Verknüpfungen | ja | ja | 3 |
| Fragen (Chat), Zusammenfassungen | ja | ja | 3 |
| Schritte vorschlagen, strukturieren, Dubletten zusammenführen | ja | ja | 3 |
| Erinnerungen | ja | ja, lokale Mitteilungen | 3 |
| Einträge per Mindpalace-Link teilen und importieren | ja | ja | 3 |
| Ressourcen | ja | ja: Links, Dateien, Fotos und Videos, mit Abgleich; die KI liest sie nicht | 3 |
| Speicher auf Server und Gerät ansehen, Platz freigeben | – | ja | 3 |
| Farbschemata, Deutsch und Englisch | ja | ja | 3 |
| Diktat | ja | ja, mit einem Sprachmodell am Gateway; sonst über die Tastatur von iOS | 9 |
| Teilen-Menü, Widget, Siri, Aktionstaste | – | ja | 9 |
| Cloud-Dienste durchsuchen | ja | nein | – |
| Alles exportieren und importieren, gleiches Format wie am PC | ja | ja, über die Dateien-App | 2 |
| Markdown-Kopie, Datenordner | ja | nein | – |
| Eigene KI einrichten, Verbindung testen | ja | ja | 2 |
| Beliebig viele Geräte koppeln und abgleichen | ja | ja, optional | 8 |
| Claude und Codex mit Abo | ja | optional über den eigenen PC; ChatGPT eventuell direkt | 8 |
| CLI-Verwaltung, Nutzungsseite | ja | nein | – |
| Globales Tastenkürzel, eigener Updater | ja | nein, App Store | – |

### 8.3 Technische Hinweise

- Das Rust-Modul liefert fertige Ansichtsdaten (z. B. „Liste für Thema X“), Swift enthält keine eigenen Datenregeln.
- `ios/build-core.sh` baut das XCFramework für Gerät und Simulator.
- iroh direkt in `crates/mobile` einbinden, nicht zusätzlich die [Swift-Bindings](https://iroh.computer/blog/iroh-language-support). Sonst steckt iroh doppelt in der App.
- Teilen-Erweiterung und Widget haben wenig Speicher. Sie legen Notizen nur im gemeinsamen App-Group-Ordner ab, die App verarbeitet sie.
- iOS merkt sich höchstens 64 geplante lokale Mitteilungen. Nur die nächsten einplanen und bei jeder Gelegenheit erneuern.
- Eine am PC erledigte Aufgabe kann auf dem iPhone noch klingeln, solange es nicht synchronisiert hat.

### 8.4 Gestaltung

Seit 0.3.0 gilt: Bedienung wie bei Apple, Ruhe wie bei [opencode-mobile](https://github.com/anomalyco/opencode-mobile) (nur Ideen, eigener Code), und auf den ersten Blick dieselbe App wie am PC.

- **Alles, was man antippt, ist Liquid Glass:** untere Leiste mit dem Plus in der Ecke, Knöpfe, Filter, Themenkarten, Vorschläge und die Eingabefelder unter „Fragen“ und beim Erfassen. Glas liegt nie auf Glas.
- **Der Kopf schwebt** über Einträgen und Themen (`pageHead`): Die Suche ist ein Glaskreis, der sich zum Feld aufzieht, der Inhalt läuft weich darunter durch. Kein `safeAreaBar` am oberen Rand, dort kamen Tipps auf die Filter nicht an.
- **Eintrag:** Statt der Tab-Leiste stehen unten „Erledigen“, Anpinnen, Verschieben und Verknüpfen auf Glas. **Thema:** Der Titel ist eine Glaspille, ein Tipp bearbeitet das Thema.
- **Glas in Listen** braucht `glassSection()` und `glassPadding()`, sonst schneidet die Zeile den Schatten ab.
- **Listen** stehen direkt auf dem ruhigen, einfarbigen Hintergrund, mit Haarlinien dazwischen.
- **Erkennungszeichen der Desktop-App:** eckige Haken in Textfarbe, Prioritätsbalken und rotes Quadrat für „Dringend“, farbige Personenkürzel (gleiche Farbe wie am PC, `Palette.person`), Termine und Zahlen in Geist Mono, Fortschritt als schmale Linie mit „3/8“.
- **Die KI ist eine Kugel aus Punkten** (`Orb`), frei auf der Seite, ohne Scheibe oder Rahmen: Sie glimmt in Ruhe, folgt beim Diktat der Stimme und kreist, während sie arbeitet. Punkte gibt es nur dort, nicht für Aufgaben oder Zahlen.
- **Überschriften** über Gruppen sind einfacher Text (`GroupHeader`), mit der Anzahl dahinter. Die Glasblase darum ist seit 0.3.9 weg: Glas trägt nur, was man antippt.
- **Filter** über den Einträgen zeigen nur Name und Anzahl, kein Symbol.
- **Quellen** unter einer Antwort sind eine ruhige Liste ohne Karte, eine Zeile je Eintrag: Ziffer im Kreis, Titel, Termin oder Thema. Dieselbe Ziffer steht antippbar im Text. Abhaken liegt hinter langem Drücken.
- **Unter einer Antwort** steht wie bei opencode nur ein Symbol, Kopieren, bündig mit dem Text (`CopyAnswer`). „Nochmal fragen“ und „Als Gedanke sichern“ liegen im Menü des Chat-Titels und hinter langem Drücken auf Frage und Kopieren.
- **Kein Logo und kein Schriftzug** im Kopf: Über den Einträgen steht „Einträge“, wie „Themen“ über den Themen (`PageTitle`).
- **Größe der Kugel:** im Chat klein, in der Zeile neben „Liest deine Einträge“, so hoch wie der Text. Beim Erfassen groß in der Mitte; ist die KI fertig, läuft eine grüne Welle durch, dann blendet die Kugel weg, während der Vorschlag von unten kommt (`CaptureReview`).
- **Was man ändern kann, sieht aus wie ein Knopf:** Werte in Eintrag und Nachbearbeitung stehen in einer Kapsel mit Auf-/Ab-Pfeil oder Plus (`ValueChip`).
- **Chat:** Titel als Glaspille in der Mitte, Frage in einer Blase rechts, Antwort ohne Blase. In Ruhe liegt das Feld in der Tab-Leiste (`tabViewBottomAccessory`, `AskField`) und rückt beim Blättern in eine Reihe mit Chat und Plus. Zum Tippen und Diktieren übernimmt das große Feld (`Composer`), und nach einem Diktat bleibt es mit dem Text offen, bis man es schließt oder sendet; den Entwurf hält `AskDraft`. Der Pfeil nach unten ist da, solange es darunter weitergeht, aber nicht bei eingeklappter Leiste (`AskDraft.showsArrow`). Pfeil, Senden und Plus stehen genau übereinander.
- **Diktat** zeigt dieselbe Pille mit neun Balken wie die Desktop-App (`VoicePill`, dort `level_plate`).
- **Erfassen** ist ein einziges Glasfeld über der Tastatur, wie das Eingabefeld von opencode: Text, Plus-Menü, Mikrofon und Senden in einem Stück. Es wächst mit dem Text bis unter den Titel. Mit KI steht das Thema im Feld und die Punkte-Kugel auf der freien Seite, ohne KI gilt: Glühbirne oder Kästchen vor dem Titel sagt Gedanke oder Aufgabe (`KindMark`), Datum, Priorität und Thema sind Symbole neben dem Plus, Schritt, Erinnerung, Wiederholung und Person stehen im Plus-Menü. Gewähltes verlässt die Knöpfe und steht als Text unter dem Titel (`CaptureFacts`). Über dem Feld liegt nichts. Das Glas liegt hinter den Knöpfen (`background`): Menüs aus reagierendem Glas heraus nehmen keine Tipps an.
- **Keine Sparkles für KI.** In den Einstellungen steht `brain`, wie am PC. Einen Schalter „Mit KI“ gibt es nicht: Ist eine KI eingerichtet, formuliert sie aus; „Ohne KI sichern“ liegt hinter langem Drücken auf „Senden“.
- **Bewegung:** Fragen fliegen aus dem Eingabefeld in den Chat, Antworten laufen Buchstabe für Buchstabe ein (`Arrival.swift`), Abgehaktes wird erst durchgestrichen und geht dann. Mit „Bewegung reduzieren“ entfällt das.
- **Bausteine statt Einzellösungen:** `glass()`, `PlateButton`, `GroupHeader`, `EmptyPlace` in `ios/Mindpalace/Design/Surfaces.swift`, Haken, Priorität, Personenkürzel in `Marks.swift`.
- „Transparenz reduzieren“ und „Kontrast erhöhen“ in allen Farbschemata testen.

| Token (`crates/app/src/theme.rs`) | Hell | Dunkel |
|---|---|---|
| Hintergrund | `#f6f6f4` | `#070707` |
| Karte | `#ffffff` | `#0e0e0f` |
| Text | `#0c0d0f` | `#f2f2ef` |
| Text, gedämpft | `#63666c` | `#9b9da3` |
| Text, blass | `#8d9096` | `#6f737a` |

- **Schriften** aus `crates/app/assets/fonts`: Funnel Sans für die Oberfläche, Geist Mono nur für Code, Schlüssel und Kürzel. Lizenzen (OFL) mitliefern und Dynamic Type unterstützen.
- **Farbschemata** aus `crates/app/assets/themes.json`, per Rust in feste Farben umgerechnet.
- **Icons:** SF Symbols. Themen speichern weiter den Lucide-Namen vom PC; das iPhone zeigt Apples Symbol für dasselbe (`IconLibrary.symbols`) und nur ohne Entsprechung die Lucide-Form.
- **App-Icon:** Motiv aus `assets/icon.svg` (drei gestapelte Karten). iOS rundet selbst ab, deshalb ohne eigene Rundung und Rand, Hintergrund randlos. Karten als einzelne Ebenen für Icon Composer, dazu dunkle und getönte Variante.

## 9. Phasen

**Reihenfolge:** 1 → 2 → 5 → 6 → 7 → 8. Zuerst also eine App, die gut aussieht und allein funktioniert, dann gleich der Verbindungstest. Phase 3 und 4 folgen, wann es passt.

Phase 1 bis 4 ergeben die eigenständige App. Sie hängen weder von der PC-App noch vom Gateway oder der IT ab.

### Phase 1: Kern aufteilen
- [x] `crates/palace` herauslösen, `core` exportiert weiter
- [x] Erfassungszeit im Prompt
- [x] Feste Namen entfernen (4.6)
- [x] CI baut den Kern zusätzlich für iOS und linux/arm64 (`ci-ios.yml`)

**Fertig, wenn** alle Tests laufen und sich die PC-App unverändert verhält.

### Phase 2: Eigenständige iPhone-App, erste Version
- [x] **Zuerst die Gestaltung:** Xcode-Projekt, App-Icon und alle Hauptansichten zum Durchklicken. Freigegeben am 29.12.2026, nur die Themenseite wurde danach zu großen Karten mit Übersicht umgebaut
- [x] Rust-Anbindung, erfundene Daten durch echte ersetzen
- [x] Palace auf dem iPhone anlegen und sicher speichern
- [x] Erfassen, Listen, Themen anlegen und bearbeiten, Einträge bearbeiten, Suche, Rückgängig
- [x] KI: Apple-Modell und eigener Server mit direkter Adresse, Einwilligung, Warteschlange
- [x] Export und Import
- [ ] Erste TestFlight-Version

**Fertig, wenn** du auf einem iPhone ohne Kopplung eine Woche damit arbeiten kannst, einmal ohne und einmal mit KI, ohne dass etwas verloren geht.

### Phase 3: Funktionsumfang wie am PC
- [x] Alle mit „3“ markierten Funktionen aus 8.2
- [ ] Regeln für ChatGPT-Abo in iPhone-Apps klären, dann entscheiden

**Fertig, wenn** jede dieser Funktionen auf einem ungekoppelten iPhone läuft.

### Phase 4: App Store
- [ ] Punkte aus Abschnitt 11 abarbeiten
- [ ] Test auf einem frischen iPhone: installieren, im Flugmodus starten, erfassen, neu starten
- [ ] Einreichen, sobald du die App veröffentlichen willst

**Fertig, wenn** die Prüfung alle Funktionen ohne PC, Firmennetz und eigene Server nachvollziehen kann.

### Phase 5: Verbindung beweisen
- [ ] Bei Firmennetz: Fragen an die IT stellen (Abschnitt 7)
- [x] Kleiner iroh-Server und Client in Rust
- [ ] Test: iPhone im Mobilfunk und Laptop im Hotspot, ohne VPN, zum Gateway
- [ ] KI-Anfrage mit JSON-Schema über diese Verbindung, Adresse nur aus der Konfiguration

**Fertig, wenn** eine Notiz von außerhalb eine gültige KI-Antwort vom eigenen Server bekommt, einmal direkt und einmal erzwungen über das Relay. **Klappt das nicht, hier stoppen** und den Weg neu wählen, bevor Phase 7 und 8 gebaut werden. Die eigenständige App ist davon nicht betroffen.

### Phase 6: Sync-Logik ohne Netzwerk
- [x] Änderungen erkennen, zusammenführen, verschlüsseln
- [x] Feste IDs für Wiederholungen
- [x] Zufallstests: beliebige Änderungen, Reihenfolgen und Doppelzustellung ergeben auf allen Geräten denselben Stand

**Fertig, wenn** die Zufallstests stabil laufen und unbekannte Felder erhalten bleiben.

### Phase 7: Gateway
- [x] Kopplung, Speicher, KI, Grenzen, Sperren
- [x] Beispielkonfiguration und `gateway check`
- [x] Docker-Image für amd64 und arm64 (baut in der CI, noch nicht veröffentlicht), Anleitung `docs/GATEWAY.md`
- [x] MCP-Werkzeuge, Plugin-Paket und Katalog
- [x] Gesamtstand und Wiederherstellung auf einem leeren Gerät

**Fertig, wenn** zwei Test-Clients nacheinander online gehen und trotzdem gleiche Daten haben, und wenn die Einrichtung nach Anleitung mit zwei verschiedenen KI-Servern klappt. Das Plugin muss sich in einer Plattform mit Agent-Plugins-Unterstützung über die Repo-Adresse installieren lassen. Bis es eine gibt, trägt man denselben Befehl von Hand als MCP-Server ein.

### Phase 8: Geräte koppeln
- [x] Rückgängig umbauen (4.2)
- [x] Sync einbinden, Editor-Konflikte behandeln
- [x] Einstellungen › Geräte: Team-Code eingeben, QR-Code, Geräteliste, letzter Sync, Trennen
- [x] iPhone: Kopplung, Sync-Status, KI über das Gateway
- [x] PC mit PC koppeln
- [x] Zwei gefüllte Palaces zusammenführen (5.3)
- [x] PC: KI über das Gateway als eigener Anbieter
- [ ] PC: Dateien vom iPhone anzeigen und laden, eigene Dateien mitgeben (4.5)
- [ ] Oberfläche der PC-App von Hand durchgehen; geprüft ist sie bisher nur durch Tests des Kerns
- [ ] KI-Aufträge über den eigenen PC
- [x] Vor dem ersten Sync automatische Sicherung

**Fertig, wenn** zwei PC-Instanzen mit getrenntem `MINDPALACE_USER_DATA` und eigenem Datenordner sauber synchronisieren, ohne je gleichzeitig zu laufen, und ein vorher eigenständig genutztes iPhone ohne Verlust dazukommt. **Nur mit Kopien echter Daten testen.**

### Phase 9: iPhone-Extras
- [x] Diktat über das Gateway, mit Mikrofon-Knopf beim Erfassen und Fragen (Abschnitt 6). Mit einem nachgestellten Sprachmodell getestet, mit einem echten noch nicht
- [x] Neue Oberfläche: Liste, Abhaken mit Animation, Vorschau bei langem Drücken, Erfassen mit KI in einem Feld, Erkennungszeichen der Desktop-App (8.4)
- [ ] Teilen-Menü, Widget, Siri und Aktionstaste
- [ ] Direkter Abgleich ohne Gateway (5.4), falls gewünscht
- [ ] Stille Push-Nachrichten ohne Inhalt. Der Apple-Schlüssel dafür gehört zum Herausgeber der App; fremde Gateways brauchen einen eigenen App-Build oder verzichten darauf

### Phase 10: Im Team ausrollen
- [ ] Eigenes oder bezahltes Relay
- [ ] Sicherheitsprüfung von Kopplung und Gateway
- [ ] Kurzanleitung, Überwachung, Umgang mit verlorenen Geräten

Phase 1 bis 4 und 6 gehen unabhängig von der IT-Antwort.

**Aufwand:** Mit Claude Code grob 30–60 Minuten reine Schreibzeit über alle Phasen. Dazu kommen Builds, Fehlersuche, Tests auf dem Gerät und deine Entscheidungen. Wie lange die IT braucht, ist offen.

## 10. Risiken

| Risiko | Umgang |
|---|---|
| Firmennetz blockiert iroh | Phase 5 vor dem Gateway; Relay über HTTPS; sonst Tailscale oder Reverse-Proxy der IT |
| Sync verliert Daten | Zufallstests, Sicherung vor dem ersten Sync, Papierkorb, Konfliktversionen, Schutz vor Massenlöschung |
| Öffentliche Relays fallen aus oder drosseln | Laut [iroh-Doku](https://docs.iroh.computer/relays/rate-limiting) nur für Entwicklung gedacht; vor Phase 10 ersetzen |
| Gateway oder KI-Server ist aus | Erfassen und Bearbeiten gehen weiter, KI und Sync warten |
| TestFlight-Version läuft nach 90 Tagen ab | Regelmäßig neu hochladen, z. B. monatlich per CI |
| Ablehnung im App Store | Ohne PC und Server voll nutzbar; Anleitung und Testzugang für die Prüfung |
| Apple-Modell ist zu schwach oder fehlt auf dem Gerät | Eigener Server oder API-Schlüssel; alles geht auch von Hand |
| Agent Plugins ist jung und ändert sich | Version im `$schema` festlegen, CI prüft dagegen; der einzelne Container funktioniert immer |
| Verschiedene App-Versionen | Unbekannte Felder erhalten, Protokollversion prüfen |

## 11. Verteilung

- **TestFlight intern:** bis zu 100 Personen mit Zugang zum App-Store-Connect-Team, ohne Beta-Prüfung.
- **TestFlight extern:** bis zu 10.000 Personen, die erste Version wird geprüft.
- **Ziel:** öffentlicher App-Store-Eintrag.

### Voraussetzungen für den App Store

| Anforderung | Umsetzung |
|---|---|
| App funktioniert ohne eine andere App (Regel 4.2.3) | Eigenständiger Betrieb, Abschnitt 3 |
| Kein Login, wenn er nicht nötig ist (5.1.1) | Kein Konto |
| Prüfer kann alles testen (2.1) | Kernfunktionen direkt nutzbar. Für Gateway und Kopplung ein eigenes Test-Gateway mit erfundenen Daten, Einladung und Anleitung in den Prüfhinweisen |
| Einwilligung vor Weitergabe an fremde KI (5.1.2) | Abfrage je Anbieter, Abschnitt 6 |
| Datenschutzerklärung im Store und in der App (5.1.1) | Öffentliche Seite; dazu Datenschutzangaben in App Store Connect |
| Keine fremden Marken ohne Erlaubnis (5.2.1) | Rechte an den Logos in `model-icons` und `brand` prüfen, im Zweifel neutrale Symbole |
| Keine eigenen Freischaltcodes für Bezahlfunktionen (3.1.1) | Alles kostenlos; die Gateway-Einladung koppelt nur Geräte |

Vor dem Einreichen außerdem klären:

- Ist der Name „Mindpalace“ im App Store frei und markenrechtlich unbedenklich?
- Angaben zur Verschlüsselung (Exportkontrolle) und zum Händlerstatus in der EU.
- Lizenztexte der Schriften, Icons und Rust-Bibliotheken in der App anzeigen.
- Bildschirmfotos nur mit erfundenen Daten.

Quellen: [Apple, App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), abgerufen am 28.12.2026.
[Apple, TestFlight-Übersicht](https://developer.apple.com/help/app-store-connect/test-a-beta-version/testflight-overview/)

## 12. Womit es losgeht

**Voraussetzungen auf dem Mac:** aktuelles Xcode, Rust, dieses Repo, Zugang zum Apple-Entwicklerkonto. Zum Testen der KI optional ein OpenAI-kompatibler Server.

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

Die PC-App ist nur für Windows gedacht. Den PC-Teil von Phase 8 also dort bauen und testen, alles in `ios/` auf dem Mac. Phase 1 geht am Mac, sofern sich `core` auf macOS bauen lässt; das Verhalten der PC-App danach unter Windows prüfen.

**Nächste Schritte:**

1. Gateway nach [GATEWAY.md](../GATEWAY.md) aufstellen und die App auf einem echten iPhone damit koppeln, auch im Mobilfunk (Phase 5).
2. Unter Windows den Abgleich in die PC-App einbauen (Phase 8). Vorlage ist `crates/mobile/src/sync.rs`: Es nutzt `crates/sync` und `crates/link` genau so, wie es der PC auch braucht.

### Offene Entscheidungen

1. Welche iOS-Version haben die iPhones im Team mindestens?
2. Wo läuft später das eigene Relay?
3. Sollen Chats mit synchronisiert werden? Der Plan geht von Ja aus.
4. Wie oft soll das Gateway-Volume zusätzlich gesichert werden?
5. Wer verwaltet Einladungen und gesperrte Geräte?
6. Reicht Export und iPhone-Backup, oder soll es später auch Abgleich über iCloud für Nutzer ohne Gateway geben?
7. Unter welchem Konto erscheint die App, privat oder Firma?
