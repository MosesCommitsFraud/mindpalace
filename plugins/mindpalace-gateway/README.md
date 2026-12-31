# Mindpalace Gateway

Startet das Mindpalace-Gateway in einem eigenen Container: verschlüsselter Abgleich zwischen Geräten, Zugang zur eigenen KI und Diktat. Ausführliche Anleitung: [docs/GATEWAY.md](../../docs/GATEWAY.md).

| Einstellung | Bedeutung |
|---|---|
| `AI_BASE_URL` | OpenAI-kompatibler Server, z. B. `http://ki-server.example:8000/v1`. Leer = nur Abgleich |
| `AI_MODEL` | Modell. Leer = das erste, das der Server nennt |
| `AI_API_KEY` | Nur wenn der Server einen verlangt |
| `AI_SCHEMA_IN_PROMPT` | `on`, wenn der Server `response_format` ignoriert |
| `AI_CA_CERT` | Nur für `https://` mit einem Zertifikat aus dem eigenen Netz: das Zertifikat der ausstellenden Stelle als PEM-Text |
| `DICTATION_BASE_URL` | Sprachmodell für das Diktat (`/v1/audio/transcriptions`), z. B. `http://ki-server.example:8001/v1`. Leer = kein Mikrofon-Knopf in der App |
| `DICTATION_MODEL` | Sprachmodell. Leer = das Gateway erkennt es selbst |
| `DICTATION_API_KEY` | Nur wenn der Server einen verlangt |
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz |
| `STORAGE_LIMIT_MB` | Speicher pro Person für Einträge und Dateien zusammen, in MB. Leer = 2048 |
| `GATEWAY_ADMIN_TOOLS` | `off` blendet Einladungen, Teamcodes und `revoke_device` aus |

| Werkzeug | Zweck |
|---|---|
| `gateway_status` | Läuft es, sind KI und Sprachmodell erreichbar, was fehlt |
| `create_invitation` | Einmal-Code für das erste Gerät eines Nutzers. Nur für Betreiber |
| `create_team_code` | Ein Code für mehrere Personen, jede bekommt einen eigenen Palace. Nur für Betreiber |
| `list_team_codes`, `show_team_code`, `revoke_team_code` | Teamcodes ansehen, wieder anzeigen und zurückziehen. Nur für Betreiber |
| `update_team_code` | Teamcode verlängern oder für mehr Personen öffnen. Nur für Betreiber |
| `storage_overview`, `list_files` | Belegter Speicher pro Person, Dateien mit Größe und Art, nie Namen oder Inhalte. Nur für Betreiber |
| `delete_files`, `allow_files` | Dateien löschen und wieder zulassen. Nur für Betreiber |
| `set_person`, `delete_person` | Name und eigene Grenze einer Person, alles einer Person löschen. Nur für Betreiber |
| `update_settings`, `compact_storage` | Grenzen und Vorgaben, freien Platz zurückgeben. Nur für Betreiber |
| `list_devices` | Gekoppelte Geräte |
| `revoke_device` | Gerät entfernen. Nur für Betreiber |

Plattformen mit MCP Apps zeigen statt der einzelnen Werkzeuge eine Verwaltungsseite (`ui://mindpalace-gateway/admin`).

Der Container muss dauerhaft laufen, nicht nur während eines Chats. Notizen und KI-Anfragen laufen nie über MCP.
