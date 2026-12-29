# Mindpalace Gateway

Startet das Mindpalace-Gateway in einem eigenen Container: verschlüsselter Abgleich zwischen Geräten und Zugang zur eigenen KI. Ausführliche Anleitung: [docs/GATEWAY.md](../../docs/GATEWAY.md).

| Einstellung | Bedeutung |
|---|---|
| `AI_BASE_URL` | OpenAI-kompatibler Server, z. B. `http://ki-server.example:8000/v1`. Leer = nur Abgleich |
| `AI_MODEL` | Modell. Leer = das erste, das der Server nennt |
| `AI_API_KEY` | Nur wenn der Server einen verlangt |
| `AI_SCHEMA_IN_PROMPT` | `on`, wenn der Server `response_format` ignoriert |
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz |
| `STORAGE_LIMIT_MB` | Speicher pro Person für Einträge und Dateien zusammen, in MB. Leer = 2048 |
| `GATEWAY_ADMIN_TOOLS` | `off` blendet Einladungen, Teamcodes und `revoke_device` aus |

| Werkzeug | Zweck |
|---|---|
| `gateway_status` | Läuft es, ist die KI erreichbar, was fehlt |
| `create_invitation` | Einmal-Code für das erste Gerät eines Nutzers. Nur für Betreiber |
| `create_team_code` | Ein Code für mehrere Personen, jede bekommt einen eigenen Palace. Nur für Betreiber |
| `list_team_codes`, `revoke_team_code` | Teamcodes ansehen und zurückziehen. Nur für Betreiber |
| `list_devices` | Gekoppelte Geräte |
| `revoke_device` | Gerät entfernen. Nur für Betreiber |

Der Container muss dauerhaft laufen, nicht nur während eines Chats. Notizen und KI-Anfragen laufen nie über MCP.
