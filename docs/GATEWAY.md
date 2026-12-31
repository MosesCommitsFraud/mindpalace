# Gateway einrichten

Das Gateway ist optional. Es gleicht mehrere Geräte ab und gibt ihnen Zugang zu einer eigenen KI, auch von unterwegs. Einträge und Dateien liegen dort nur verschlüsselt, den Schlüssel haben allein die Geräte. KI-Anfragen dagegen gehen im Klartext durch das Gateway an den KI-Server.

Es muss kein Port geöffnet werden: Gateway und Geräte verbinden sich ausgehend über [iroh](https://www.iroh.computer), direkt oder über ein Relay.

## Was du brauchst

- Einen Rechner oder Cluster mit Docker, der dauerhaft läuft.
- Optional einen KI-Server mit OpenAI-kompatibler Schnittstelle (`/v1/models` und `/v1/chat/completions`), zum Beispiel vLLM. Der Container muss ihn erreichen.
- Ausgehend HTTPS zum Relay. Ausgehendes UDP macht direkte Verbindungen möglich und damit schneller.
- In einem Firmennetz vorher die Erlaubnis der IT.

## 1. Image besorgen

Veröffentlichte Versionen liegen unter `ghcr.io/mosescommitsfraud/mindpalace-gateway:<version>`. Gibt es die Version noch nicht oder willst du einen anderen Stand testen, baust du das Image selbst, im Hauptordner des Repos:

```bash
docker build -f crates/gateway/Dockerfile -t ghcr.io/mosescommitsfraud/mindpalace-gateway:0.4.0 .
```

Mit genau diesem Namen finden es auch Plugin und Beispiele, solange sie auf demselben Rechner laufen.

## 2. Starten

Nimm **einen** der drei Wege. Es darf immer nur ein Gateway auf denselben Daten laufen.

**Als Plugin.** In einer Plattform mit Unterstützung für Agent Plugins die Repo-Adresse als Quelle hinzufügen, `mindpalace-gateway` installieren und die Einstellungen eintragen. Kennt die Plattform nur MCP-Server, trägst du den Befehl aus [`mcp.json`](../plugins/mindpalace-gateway/mcp.json) von Hand ein. Die Plattform muss den Container dauerhaft laufen lassen. Startet sie ihn nur während eines Chats, erreichen ihn die Geräte sonst nicht; dann nimm Docker Compose.

**Mit Docker Compose.** [`compose.example.yml`](../crates/gateway/compose.example.yml) kopieren, `AI_BASE_URL` anpassen und starten:

```bash
docker compose -f compose.example.yml up -d
```

**Mit Kubernetes.** [`kubernetes.example.yml`](../crates/gateway/kubernetes.example.yml) anpassen und anwenden. Immer eine Instanz, mit dauerhaftem Speicher.

| Einstellung | Bedeutung |
|---|---|
| `AI_BASE_URL` | KI-Server, z. B. `http://ki-server.example:8000/v1`. Leer = nur Abgleich |
| `AI_MODEL` | Modell. Leer = das erste, das der Server nennt |
| `AI_API_KEY` | Nur wenn der Server einen verlangt |
| `AI_SCHEMA_IN_PROMPT` | `on`, wenn der Server `response_format` ignoriert |
| `DICTATION_BASE_URL` | Server mit einem Sprachmodell für das Diktat, z. B. `http://ki-server.example:8001/v1`. Leer = kein Diktat |
| `DICTATION_MODEL` | Sprachmodell. Leer = das Gateway fragt den Server und nimmt das Modell, das umschreiben kann. Auch ein eingetragener Name gilt nur, solange der Server ihn kennt |
| `DICTATION_API_KEY` | Nur wenn der Server einen verlangt |
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz |
| `STORAGE_LIMIT_MB` | Speicher pro Person für Einträge und Dateien zusammen, in MB. Leer = 2048 |
| `GATEWAY_ADMIN_TOOLS` | `off` blendet Einladen, Teamcodes und Entfernen in den MCP-Werkzeugen aus |

Aus dem Container heraus meint `localhost` den Container selbst. Läuft die KI auf demselben Rechner, nimm dessen Namen oder Adresse im Netz.

## 3. Prüfen

Beim Plugin beantwortet das Werkzeug `gateway_status`, ob alles läuft. Mit Docker Compose:

```bash
docker compose -f compose.example.yml exec gateway /usr/local/bin/gateway check
```

`check` testet Verbindung, Modell und ob die KI Antworten im verlangten JSON-Format gibt. Hält sich der Server nicht an `response_format`, geht es trotzdem; `AI_SCHEMA_IN_PROMPT=on` spart dann den ersten, vergeblichen Versuch.

## 4. Erstes Gerät koppeln

Einladung erzeugen, mit dem Werkzeug `create_invitation` oder so:

```bash
docker compose -f compose.example.yml exec gateway /usr/local/bin/gateway invite
```

Die Einladung gilt einmal und 60 Minuten. Auf dem iPhone: **Mehr › Geräte › Code eingeben**, dann den QR-Code einlesen oder den Text einsetzen und **Koppeln** antippen.

Danach zeigt das iPhone den Wiederherstellungsschlüssel. Sichere ihn: Sind alle Geräte verloren, kommen die Einträge nur mit ihm zurück. Auch der Betreiber des Gateways kann sie nicht lesen.

### Mehrere Personen: Teamcode

Mit einem Teamcode muss der Betreiber nicht für jede Person eine Einladung erzeugen. Alle geben denselben Code ein, und jede Person bekommt einen eigenen Palace mit eigenem Schlüssel. Niemand sieht die Einträge der anderen; gemeinsame Palaces gibt es nicht.

Erzeugen mit dem Werkzeug `create_team_code` oder so, hier für 12 Personen und 14 Tage:

```bash
docker compose -f compose.example.yml exec gateway /usr/local/bin/gateway team-code 12 14 Team
```

- Ohne Angaben gilt der Code für 20 Personen und ein Jahr. 0 Tage heißt ohne Ablauf. Beides lässt sich auf der Verwaltungsseite nachträglich ändern, der Code bleibt derselbe.
- Er wird nur einmal angezeigt, das Gateway kennt danach nur noch seinen Prüfwert. Wer ihn hat, kommt hinein: also nicht öffentlich ablegen.
- `team-codes` oder `list_team_codes` zeigt, wie oft er benutzt wurde. `revoke-team-code <id>` oder `revoke_team_code` zieht ihn zurück; schon gekoppelte Geräte bleiben.
- Das zweite Gerät derselben Person kommt **nicht** mit dem Teamcode dazu, sondern wie unter 6. beschrieben. Sonst entsteht ein zweiter, leerer Palace. Die App fragt deshalb nach.

## 5. KI einschalten

**Mehr › KI › Über das Gateway**. Die App fragt einmal, ob sie Notizen dorthin senden darf. Darunter steht, welche Modelle das Gateway anbietet.

## 6. Diktat einschalten

Dafür braucht es ein Sprachmodell, das Aufnahmen in Text umwandelt, zum Beispiel Whisper auf demselben Rechner wie die KI. Es läuft meist als eigener Server auf einem eigenen Port und muss `POST /v1/audio/transcriptions` wie OpenAI anbieten. Mit vLLM:

```bash
vllm serve openai/whisper-large-v3-turbo --port 8001
```

Dann `DICTATION_BASE_URL` am Gateway setzen, es neu starten und mit `check` prüfen: Es schickt eine Sekunde Stille an das Sprachmodell. In der App ist nichts einzustellen. Sobald sie wieder verbunden ist, erscheint das Mikrofon beim Erfassen und unter **Fragen**. App-Versionen vor 0.3.12 zeigen es immer.

Eine Aufnahme darf 5 Minuten lang sein. Sie geht verschlüsselt ans Gateway, von dort an das Sprachmodell und wird nicht gespeichert.

## 7. Weitere Geräte

Dafür braucht es keine neue Einladung. Auf einem gekoppelten Gerät **Geräte › Gerät hinzufügen** wählen, den Code auf dem neuen Gerät einlesen und auf dem ersten bestätigen. Dieser Code gilt 10 Minuten und enthält den Schlüssel, zeig ihn also niemandem.

Eine neue Einladung ist für eine andere Person mit eigenen Einträgen gedacht.

## Eigenes Relay

Ohne `RELAY_URL` helfen die öffentlichen Server von iroh beim Verbinden. Die sind [laut Anbieter](https://docs.iroh.computer/relays/rate-limiting) für Entwicklung und Hobby gedacht, können drosseln und sehen IP-Adressen und Gerätekennungen, aber keine Inhalte. Für den Dauerbetrieb nimmst du besser ein eigenes. Dann fragen Gateway und Geräte die öffentlichen Server nicht mehr.

Du brauchst einen Server mit öffentlicher Adresse, einen eigenen Namen dafür und die offenen Ports TCP 80, TCP 443 und UDP 7842. Das Gateway darf auf demselben Server laufen oder woanders.

1. [`compose.relay.example.yml`](../crates/gateway/compose.relay.example.yml) und [`relay.example.toml`](../crates/gateway/relay.example.toml) in denselben Ordner kopieren.
2. Den Namen in beiden Dateien eintragen, in der zweiten auch eine Mailadresse für Let's Encrypt.
3. `docker compose -f compose.relay.example.yml up -d`

Das Zertifikat holt sich das Relay selbst. Ob der Umweg allein reicht, zeigt `try` mit `-e MINDPALACE_RELAY_ONLY=1`; am Ende steht dann „over the relay“.

Die Adresse des Relays steckt in der Einladung. Stell es deshalb **vor** dem ersten Koppeln ein. Schon gekoppelte Geräte kennen es nicht und müssen neu gekoppelt werden.

## Verbindung von außen testen

`try` löst eine Einladung ein, legt etwas ab, liest es zurück, fragt die KI und räumt wieder auf. Auf einem anderen Rechner, am besten in einem anderen Netz:

```bash
docker run --rm ghcr.io/mosescommitsfraud/mindpalace-gateway:0.4.0 try MP1-…
```

## Verwaltungsseite

Das Plugin bringt eine Seite für den Betreiber mit, nach dem Standard [MCP Apps](https://github.com/modelcontextprotocol/ext-apps). Plattformen, die ihn unterstützen, zeigen sie im Verwaltungsbereich an. Dort gibt es:

- **Übersicht:** belegter Speicher insgesamt, nach Art der Dateien und pro Person, Größe der Datenbank, Zustand von Gateway und KI
- **Dateien:** Größe, Art, Person und Datum, mit Filter und Löschen
- **Personen:** Geräte ansehen und entfernen, einen Namen vermerken, eine eigene Speichergrenze setzen, alles löschen
- **Team-Codes:** erstellen, verlängern, zurückziehen
- **Einstellungen:** Speicher und Geräte pro Person, KI-Anfragen pro Stunde, Vorgaben für neue Codes. Sie gelten sofort und gehen den Umgebungsvariablen vor.

**Was das Gateway sieht:** Größe, Datum und Art der Dateien (zum Beispiel `pdf`), Namen der Geräte und Zeitpunkte. Namen und Inhalte von Dateien und Einträgen sind verschlüsselt. Die Art kennt es erst, wenn die App sie mitschickt; bis dahin steht dort „Unbekannt“.

**Dateien löschen:** Geräte laden eine gelöschte Datei nicht wieder hoch, bis du sie wieder zulässt. Hat ein iPhone seine eigene Kopie mit „Platz schaffen“ entfernt, war die Kopie am Gateway die letzte, und die Datei ist verloren. Die Seite fragt deshalb nach.

`GATEWAY_ADMIN_TOOLS=off` schaltet auch die Seite ab.

## Betrieb

| Aufgabe | Weg |
|---|---|
| Geräte ansehen | `gateway devices` oder `list_devices` |
| Gerät entfernen | In der App unter **Geräte**, sonst `gateway revoke <id>` oder `revoke_device` |
| iPhone verloren | Gerät entfernen, danach in der App **Schlüssel erneuern** und die übrigen Geräte neu koppeln |
| Teamcodes verwalten | `gateway team-codes` und `gateway revoke-team-code <id>`, oder `list_team_codes` und `revoke_team_code` |
| Speicher | Jede Person sieht ihren Verbrauch in der App unter **Mehr › Speicher**. Die Grenze setzt `STORAGE_LIMIT_MB` oder die Verwaltungsseite; eine Datei darf höchstens 100 MB groß sein |
| Sicherung | Das Volume `/data` sichern, während das Gateway steht. Geht es verloren, müssen alle Geräte neu gekoppelt werden; die Einträge auf den Geräten bleiben |
| Aktualisieren | Neues Image starten, `/data` behalten |

## Wenn es nicht klappt

| Anzeige | Ursache |
|---|---|
| Gateway nicht erreichbar | Container läuft nicht, oder das Relay ist gesperrt. Mit `try` von einem anderen Rechner eingrenzen |
| Code ungültig | Abgelaufen oder schon benutzt. Neue Einladung erzeugen |
| „Dein Gateway ist zu alt für Dateien“ | Dateien, Speicheranzeige und Teamcodes brauchen Version 0.2.0. Image aktualisieren, `/data` behalten |
| „Kein Platz mehr für alle Dateien“ | Grenze erreicht. Dateien in der App löschen oder die Grenze erhöhen (Verwaltungsseite oder `STORAGE_LIMIT_MB`) |
| Kein Mikrofon in der App, oder „Diktieren ist noch nicht eingerichtet“ | Das Gateway braucht Version 0.3.0 und `DICTATION_BASE_URL`. Danach die App einmal öffnen und verbinden lassen |
| „Das Sprachmodell meldet HTTP …“ | Der Server hat die Aufnahme abgelehnt. `check` ausführen; meist stimmen Modellname oder Port nicht, oder es ist ein reines Textmodell |
| Abgleich geht, KI nicht | `check` ausführen. Meist ist `AI_BASE_URL` aus dem Container nicht erreichbar |
