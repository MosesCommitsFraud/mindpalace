# Gateway einrichten

Das Gateway ist optional. Es gleicht mehrere Geräte ab und gibt ihnen Zugang zu einer eigenen KI, auch von unterwegs. Einträge liegen dort nur verschlüsselt, den Schlüssel haben allein die Geräte. KI-Anfragen dagegen gehen im Klartext durch das Gateway an den KI-Server.

Es muss kein Port geöffnet werden: Gateway und Geräte verbinden sich ausgehend über [iroh](https://www.iroh.computer), direkt oder über ein Relay.

## Was du brauchst

- Einen Rechner oder Cluster mit Docker, der dauerhaft läuft.
- Optional einen KI-Server mit OpenAI-kompatibler Schnittstelle (`/v1/models` und `/v1/chat/completions`), zum Beispiel vLLM. Der Container muss ihn erreichen.
- Ausgehend HTTPS zum Relay. Ausgehendes UDP macht direkte Verbindungen möglich und damit schneller.
- In einem Firmennetz vorher die Erlaubnis der IT.

## 1. Image besorgen

Veröffentlichte Versionen liegen unter `ghcr.io/mosescommitsfraud/mindpalace-gateway:<version>`. Gibt es die Version noch nicht oder willst du einen anderen Stand testen, baust du das Image selbst, im Hauptordner des Repos:

```bash
docker build -f crates/gateway/Dockerfile -t ghcr.io/mosescommitsfraud/mindpalace-gateway:0.1.0 .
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
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz |
| `GATEWAY_ADMIN_TOOLS` | `off` blendet Einladen und Entfernen in den MCP-Werkzeugen aus |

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

## 5. KI einschalten

**Mehr › KI › Über das Gateway**. Die App fragt einmal, ob sie Notizen dorthin senden darf. Darunter steht, welche Modelle das Gateway anbietet.

## 6. Weitere Geräte

Dafür braucht es keine neue Einladung. Auf einem gekoppelten Gerät **Geräte › Gerät hinzufügen** wählen, den Code auf dem neuen Gerät einlesen und auf dem ersten bestätigen. Dieser Code gilt 10 Minuten und enthält den Schlüssel, zeig ihn also niemandem.

Eine neue Einladung ist für eine andere Person mit eigenen Einträgen gedacht.

## Verbindung von außen testen

`try` löst eine Einladung ein, legt etwas ab, liest es zurück, fragt die KI und räumt wieder auf. Auf einem anderen Rechner, am besten in einem anderen Netz:

```bash
docker run --rm ghcr.io/mosescommitsfraud/mindpalace-gateway:0.1.0 try MP1-…
```

## Betrieb

| Aufgabe | Weg |
|---|---|
| Geräte ansehen | `gateway devices` oder `list_devices` |
| Gerät entfernen | In der App unter **Geräte**, sonst `gateway revoke <id>` oder `revoke_device` |
| iPhone verloren | Gerät entfernen, danach in der App **Schlüssel erneuern** und die übrigen Geräte neu koppeln |
| Sicherung | Das Volume `/data` sichern, während das Gateway steht. Geht es verloren, müssen alle Geräte neu gekoppelt werden; die Einträge auf den Geräten bleiben |
| Aktualisieren | Neues Image starten, `/data` behalten |

## Wenn es nicht klappt

| Anzeige | Ursache |
|---|---|
| Gateway nicht erreichbar | Container läuft nicht, oder das Relay ist gesperrt. Mit `try` von einem anderen Rechner eingrenzen |
| Code ungültig | Abgelaufen oder schon benutzt. Neue Einladung erzeugen |
| Abgleich geht, KI nicht | `check` ausführen. Meist ist `AI_BASE_URL` aus dem Container nicht erreichbar |
