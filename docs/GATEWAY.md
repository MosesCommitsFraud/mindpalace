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
docker build -f crates/gateway/Dockerfile -t ghcr.io/mosescommitsfraud/mindpalace-gateway:0.6.1 .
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
| `AI_CA_CERT` | Nur für `https://` mit einem Zertifikat aus dem eigenen Netz, siehe unten. Gilt auch für das Diktat |
| `DICTATION_BASE_URL` | Server mit einem Sprachmodell für das Diktat, z. B. `http://ki-server.example:8001/v1`. Leer = kein Diktat |
| `DICTATION_MODEL` | Sprachmodell. Leer = das Gateway fragt den Server und nimmt das Modell, das umschreiben kann. Auch ein eingetragener Name gilt nur, solange der Server ihn kennt |
| `DICTATION_API_KEY` | Nur wenn der Server einen verlangt |
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz, siehe unten |
| `STORAGE_LIMIT_MB` | Speicher pro Person für Einträge und Dateien zusammen, in MB. Leer = 2048 |
| `GATEWAY_ADMIN_TOOLS` | `off` blendet Einladen, Teamcodes und Entfernen in den MCP-Werkzeugen aus |

Aus dem Container heraus meint `localhost` den Container selbst. Läuft die KI auf demselben Rechner, nimm dessen Namen oder Adresse im Netz.

### Ohne Relay (`RELAY_URL=off`)

Ohne Relay erfahren die Geräte keine neue Adresse. Sie kennen nur die aus ihrer Einladung, also IP-Adresse und UDP-Port. Beides muss gleich bleiben:

- Den Port wählt das Gateway beim ersten Start und behält ihn ab Version 0.6.1 in `/data`. Ist er beim Start belegt, steht das im Protokoll, und das Gateway nimmt vorübergehend einen anderen.
- Die IP-Adresse des Rechners im Router oder im DHCP-Server fest vergeben.

Findet ein Gerät das Gateway nicht mehr, hilft neues Koppeln.

### HTTPS zum KI-Server

Zwischen Gateway und KI-Server gehen Fragen und Diktate im Klartext, solange die Adresse mit `http://` beginnt. Das Gateway lässt das nur zu, wenn sie in ein privates Netz oder VPN führt, und lehnt es sonst mit einem Hinweis ab. Der Abgleich läuft in jedem Fall weiter. Besser ist HTTPS:

1. Den KI-Server über HTTPS anbieten, zum Beispiel mit einem Reverse Proxy wie Caddy davor.
2. `AI_BASE_URL` und, falls gesetzt, `DICTATION_BASE_URL` auf `https://…` ändern.
3. Kommt das Zertifikat aus dem eigenen Netz (Firmen-CA, Caddy mit `tls internal`), das Zertifikat dieser Stelle in `AI_CA_CERT` einfügen, von `-----BEGIN CERTIFICATE-----` bis `-----END CERTIFICATE-----`. Zeilenumbrüche dürfen dabei verloren gehen. Bei einem öffentlich anerkannten Zertifikat bleibt es leer.
4. Neu starten und auf der Verwaltungsseite unter **Übersicht › Status** nachsehen: Dort steht, ob die Server antworten und ob die Verbindung HTTPS nutzt.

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
- Du kannst ihn später wieder anzeigen, damit noch jemand dazukommt: auf der Verwaltungsseite, mit `show-team-code <id>` oder `show_team_code`. Dafür liegt er lesbar in der Datenbank des Gateways. Codes von vor 0.5 kennt es nur als Prüfwert. Wer den Code hat, kommt hinein: also nicht öffentlich ablegen.
- `team-codes` oder `list_team_codes` zeigt, wie oft er benutzt wurde. `revoke-team-code <id>` oder `revoke_team_code` zieht ihn zurück; schon gekoppelte Geräte bleiben.
- Das zweite Gerät derselben Person kommt **nicht** mit dem Teamcode dazu, sondern wie unter 6. beschrieben. Sonst entsteht ein zweiter, leerer Palace. Die App fragt deshalb nach.

## 5. KI einschalten

**Mehr › KI › Über das Gateway**. Die App fragt einmal, ob sie Notizen dorthin senden darf. Darunter steht, welche Modelle das Gateway anbietet.

## 6. Diktat einschalten

Dafür braucht es ein Sprachmodell, das Aufnahmen in Text umwandelt, zum Beispiel Whisper auf demselben Rechner wie die KI. Es läuft meist als eigener Server auf einem eigenen Port und muss `POST /v1/audio/transcriptions` wie OpenAI anbieten. Mit vLLM:

```bash
vllm serve openai/whisper-large-v3-turbo --port 8001
```

Dann `DICTATION_BASE_URL` am Gateway setzen, es neu starten und mit `check` prüfen: Es schickt eine Sekunde Stille an das Sprachmodell. In der App ist nichts einzustellen. Sobald sie wieder verbunden ist, nimmt das Mikrofon beim Erfassen und unter **Fragen** auf.

Eine Aufnahme darf 5 Minuten lang sein. Sie geht verschlüsselt ans Gateway, von dort an das Sprachmodell und wird nicht gespeichert.

## 7. Weitere Geräte

Dafür braucht es keine neue Einladung. Auf einem gekoppelten Gerät **Geräte › Gerät hinzufügen** wählen, den Code auf dem neuen Gerät einlesen und auf dem ersten bestätigen. Dieser Code gilt 10 Minuten und enthält den Schlüssel, zeig ihn also niemandem.

Eine neue Einladung ist für eine andere Person mit eigenen Einträgen gedacht.

## Verbindung von außen testen

`try` löst eine Einladung ein, legt etwas ab, liest es zurück, fragt die KI und räumt wieder auf. Auf einem anderen Rechner, am besten in einem anderen Netz:

```bash
docker run --rm ghcr.io/mosescommitsfraud/mindpalace-gateway:0.6.1 try MP1-…
```

## Verwaltungsseite

Das Plugin bringt eine Seite für den Betreiber mit, nach dem Standard [MCP Apps](https://github.com/modelcontextprotocol/ext-apps). Plattformen, die ihn unterstützen, zeigen sie im Verwaltungsbereich an. Dort gibt es:

- **Übersicht:** was Aufmerksamkeit braucht (wartende Geräte, Personen ohne Namen, unvollständige Uploads, fast voller Speicher), Zustand von Gateway, KI und Diktat, Speicher pro Person und nach Art der Dateien
- **Personen:** mit dem Namen, den jede in Mindpalace als „Das bin ich“ eingetragen hat. Geräte ansehen und entfernen, selbst einen Namen eintragen, eine eigene Speichergrenze setzen, alles löschen
- **Geräte:** alle Geräte aller Personen, mit Suche nach Gerät oder Person. Hier entfernst du ein verlorenes Gerät
- **Dateien:** Größe, Art, Person und Datum, mit Filter und Löschen. Dateien lädt nur die iPhone-App hoch
- **Team-Codes:** erstellen, wieder anzeigen und kopieren, verlängern, zurückziehen
- **Einstellungen:** Speicher und Geräte pro Person, KI-Anfragen pro Stunde, Vorgaben für neue Codes. Sie gelten sofort und gehen den Umgebungsvariablen vor.

**Was das Gateway sieht:** den Namen der Person unter „Das bin ich“, Größe, Datum und Art der Dateien (zum Beispiel `pdf`), Namen der Geräte und Zeitpunkte. Der Name ist eine Angabe der Person selbst und nicht geprüft. Wer „Das bin ich“ schon früher gesetzt hat, dessen Name erscheint nach dem Update der App ohne weitere Rückfrage. Namen und Inhalte von Dateien und Einträgen sind verschlüsselt. Die Art kennt es erst, wenn die App sie mitschickt; bis dahin steht dort „Unbekannt“.

**Personen ohne Namen** stehen dort als „Ohne Namen“, darunter ihre Geräte. Beim Öffnen sagt die Seite, woran es liegt: Entweder ist „Das bin ich“ nicht festgelegt, oder die App ist zu alt, um den Namen zu melden. Bis dahin kannst du selbst einen eintragen.

**Dateien löschen:** Geräte laden eine gelöschte Datei nicht wieder hoch, bis du sie wieder zulässt. Hat ein iPhone seine eigene Kopie mit „Platz schaffen“ entfernt, war die Kopie am Gateway die letzte, und die Datei ist verloren. Die Seite fragt deshalb nach.

`GATEWAY_ADMIN_TOOLS=off` schaltet auch die Seite ab.

## Betrieb

| Aufgabe | Weg |
|---|---|
| Geräte ansehen | `gateway devices` oder `list_devices` |
| Gerät entfernen | In der App unter **Geräte** oder auf der Verwaltungsseite, sonst `gateway revoke <id>` oder `revoke_device` |
| iPhone verloren | Gerät entfernen, danach in der App **Schlüssel erneuern** und die übrigen Geräte neu koppeln |
| Teamcodes verwalten | `gateway team-codes` und `gateway revoke-team-code <id>`, oder `list_team_codes`, `show_team_code` und `revoke_team_code` |
| Speicher | Jede Person sieht ihren Verbrauch in der App unter **Mehr › Speicher**. Die Grenze setzt `STORAGE_LIMIT_MB` oder die Verwaltungsseite; eine Datei darf höchstens 100 MB groß sein |
| Sicherung | Das Volume `/data` sichern, während das Gateway steht. Geht es verloren, müssen alle Geräte neu gekoppelt werden; die Einträge auf den Geräten bleiben |
| Aktualisieren | Neues Image starten, `/data` behalten |

## Wenn es nicht klappt

| Anzeige | Ursache |
|---|---|
| Gateway nicht erreichbar | Container läuft nicht, oder das Relay ist gesperrt. Mit `try` von einem anderen Rechner eingrenzen |
| Nach einem Neustart nicht erreichbar, mit `RELAY_URL=off` | Adresse oder Port hat sich geändert, siehe [Ohne Relay](#ohne-relay-relay_urloff). Vor Version 0.6.1 war der Port nach jedem Start ein anderer |
| Code ungültig | Abgelaufen oder schon benutzt. Neue Einladung erzeugen |
| „Dein Gateway ist zu alt für Dateien“ | Dateien, Speicheranzeige und Teamcodes brauchen Version 0.2.0. Image aktualisieren, `/data` behalten |
| „Kein Platz mehr für alle Dateien“ | Grenze erreicht. Dateien in der App löschen oder die Grenze erhöhen (Verwaltungsseite oder `STORAGE_LIMIT_MB`) |
| „Diktieren ist noch nicht eingerichtet“ | Das Gateway braucht Version 0.3.0 und `DICTATION_BASE_URL`. Danach die App einmal öffnen und verbinden lassen |
| „Das Sprachmodell meldet HTTP …“ | Der Server hat die Aufnahme abgelehnt. `check` ausführen; meist stimmen Modellname oder Port nicht, oder es ist ein reines Textmodell |
| „… liegt außerhalb deines Netzes und wäre unverschlüsselt“ | `AI_BASE_URL` oder `DICTATION_BASE_URL` auf `https://` umstellen, siehe [HTTPS zum KI-Server](#https-zum-ki-server) |
| „invalid peer certificate“ | Das Zertifikat kommt aus dem eigenen Netz: `AI_CA_CERT` setzen |
| Abgleich geht, KI nicht | `check` ausführen. Meist ist `AI_BASE_URL` aus dem Container nicht erreichbar |
