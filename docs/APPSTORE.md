# Texte und Angaben für App Store Connect

Zum Kopieren. Die Zahl in Klammern ist die Höchstlänge. Einladungscodes für die Prüfer kommen nur in App Store Connect, nie in dieses Repo.

## Allgemein

| Feld | Wert |
|---|---|
| Name (30) | Mindpalace |
| Bundle-ID | app.mindpalace.ios |
| Hauptsprache | Deutsch |
| Kategorie | Produktivität, zweite: Dienstprogramme |
| Preis | Kostenlos, keine In-App-Käufe |
| Copyright | Moritz Schäfer, davor das Jahr der Veröffentlichung |
| Datenschutz-URL, Deutsch | https://github.com/MosesCommitsFraud/mindpalace/blob/master/docs/DATENSCHUTZ.md |
| Datenschutz-URL, Englisch | https://github.com/MosesCommitsFraud/mindpalace/blob/master/docs/PRIVACY.md |
| Support-URL | https://github.com/MosesCommitsFraud/mindpalace/blob/master/docs/SUPPORT.md |
| Veröffentlichung | Manuell |

## Deutsch

### Untertitel (30)

```text
Gedanken und Aufgaben sortiert
```

### Werbetext (170)

```text
Schreib auf, was dir einfällt. Mindpalace ordnet es nach Themen, erinnert dich und findet es wieder. Ohne Konto, mit KI nur, wenn du willst.
```

### Stichwörter (100)

```text
Notizen,Todo,Liste,Erinnerung,Themen,Projekt,Planer,KI,Assistent,Diktat,privat,offline,Notizbuch
```

### Beschreibung (4000)

```text
Mindpalace ist der Ort für alles, was dir durch den Kopf geht. Du schreibst einen Gedanken oder eine Aufgabe auf, die App ordnet beides nach Themen.

SCHNELL FESTHALTEN
Ein Tipp auf das Plus und losschreiben. Thema, Frist, Priorität und Personen kannst du gleich dazu wählen oder später ergänzen. Fotos und Dateien hängst du einfach an.

AUFGABEN IM GRIFF
Teilaufgaben, Fristen, Wiederholungen und Erinnerungen. Filter zeigen dir, was überfällig ist und was bald ansteht.

KI, WENN DU WILLST
Auf Wunsch macht eine KI aus schnellen Notizen klare Einträge und beantwortet Fragen zu dem, was du aufgeschrieben hast. Zu jeder Antwort siehst du die Einträge, aus denen sie stammt. Du wählst, welche KI das ist: das Apple-Modell auf deinem iPhone oder dein eigener Server mit OpenAI-kompatibler Schnittstelle. Bevor Notizen an einen Server gehen, fragt die App dich. Ohne KI funktioniert alles andere genauso.

DEINE DATEN BLEIBEN BEI DIR
Kein Konto, keine Werbung, keine Auswertung. Deine Einträge liegen auf deinem iPhone, auch ohne Internet. Du kannst jederzeit alles als ZIP-Datei mit lesbaren Textdateien exportieren.

MEHRERE GERÄTE
Wer möchte, betreibt ein eigenes Gateway. Es gleicht deine Geräte ab, und zwar Ende-zu-Ende-verschlüsselt: Lesen können deine Einträge nur deine Geräte. Über das Gateway kannst du auch diktieren und deine eigene KI von unterwegs nutzen. Eine Anleitung findest du auf der Support-Seite.

Das Apple-Modell braucht ein iPhone, das Apple Intelligence unterstützt. Abgleich und Diktat brauchen ein eigenes Gateway. Mindpalace ist Open Source.
```

### Neu in dieser Version (4000)

```text
Die erste Version von Mindpalace im App Store.
```

## Englisch

### Subtitle (30)

```text
Thoughts and tasks, sorted
```

### Promotional text (170)

```text
Write down whatever comes to mind. Mindpalace sorts it by topic, reminds you and finds it again. No account, and AI only if you want it.
```

### Keywords (100)

```text
notes,todo,list,reminder,topics,project,planner,AI,assistant,dictation,private,offline,notebook
```

### Description (4000)

```text
Mindpalace is the place for everything on your mind. You write down a thought or a task, and the app organizes both by topic.

CAPTURE QUICKLY
Tap the plus and start writing. Choose a topic, due date, priority and people right away or add them later. Attach photos and files as you like.

STAY ON TOP OF TASKS
Subtasks, due dates, repeats and reminders. Filters show you what is overdue and what is coming up.

AI IF YOU WANT IT
If you like, AI turns quick notes into clear entries and answers questions about what you have written down. Every answer shows the entries it is based on. You choose the AI: Apple's model on your iPhone or your own server with an OpenAI-compatible interface. The app asks you before any notes go to a server. Everything else works just as well without AI.

YOUR DATA STAYS WITH YOU
No account, no advertising, no tracking. Your entries are on your iPhone, even without internet. You can export everything at any time as a ZIP file with readable text files.

SEVERAL DEVICES
If you like, run a gateway of your own. It syncs your devices with end-to-end encryption: only your devices can read your entries. Through the gateway you can also dictate and use your own AI when you are away. The support page links to a guide.

Apple's model needs an iPhone that supports Apple Intelligence. Sync and dictation need a gateway of your own. Mindpalace is open source.
```

### What's new (4000)

```text
The first version of Mindpalace on the App Store.
```

## Hinweise für die Prüfer (4000, Englisch)

Kein Login ankreuzen. `[TEAM CODE]` durch den Code des Test-Gateways ersetzen.

```text
Mindpalace is a notes and task app. It works fully on its own: no account, no login, no server needed.

BASIC USE
1. Tap the plus button at the bottom right, type a note and save it.
2. Open it from the list to set a topic, due date, priority or subtasks, or to attach a photo or file.
3. More > Export and import saves all entries as a ZIP file.

AI (off by default)
More > AI. "Apple's model" runs on the device and needs Apple Intelligence. The other options send notes to a server chosen by the user. The app names the recipient and asks for permission first. We operate no AI service for users.

OPTIONAL GATEWAY
Users can run their own gateway (open source, instructions linked from the support page) for end-to-end encrypted sync, dictation and their own AI. We run a test gateway for this review:
1. More > Devices > Enter code.
2. Paste this code: [TEAM CODE]
3. Choose "No, I'm starting fresh", tap Pair, then tap Done on the recovery key screen.
4. More > AI > Through the gateway, then allow it. Now try the Ask tab.
5. Dictation: tap the microphone when capturing a note or in the Ask tab.
The code can be used several times. The test gateway contains no personal data.

PERMISSIONS
- Camera: scan a pairing code, attach photos.
- Microphone: dictation only.
- Local network: reach a gateway or AI server in the user's own network.
- Notifications: reminders, scheduled on the device.
- Background fetch: sync with a paired gateway.

Everything is free. Pairing codes only connect devices and unlock no paid content.
```

## Angaben, die du bestätigen musst

Das sind Vorschläge. Du gibst sie gegenüber Apple ab, also lies sie vorher durch.

| Frage | Vorschlag | Warum |
|---|---|---|
| Datenschutz: Erfasst die App Daten? | Nein | Wir betreiben keinen Server für Nutzer, es gibt keine Analyse-Dienste. Einträge gehen nur an Ziele, die der Nutzer einrichtet. Ohne eigenes Relay sehen die öffentlichen iroh-Server kurz IP-Adresse und Gerätekennung |
| Tracking | Nein | Keine Werbung, keine Kennungen |
| Altersfreigabe | Überall „Nein“ oder „Keine“ | Keine fremden Inhalte, kein freier Webzugang. Fragt Apple nach KI-Funktionen, dort die KI angeben |
| Verschlüsselung | Ja, übliche Algorithmen zusätzlich zu denen von iOS | XChaCha20-Poly1305 für den Abgleich, TLS über rustls. Für Frankreich kann Apple dabei einen Nachweis verlangen |
| Rechte an Inhalten | Keine Inhalte Dritter | Schriften, Icons und Bibliotheken sind frei lizenziert, die Texte stehen in der App |
| Händler in der EU (DSA) | Kein Händler, falls du die App privat und kostenlos anbietest | Steht eine Firma dahinter, gilt das nicht. Bei Händlern zeigt Apple Anschrift, Telefon und E-Mail öffentlich |

## Test-Gateway für die Prüfung

Es muss vom Einreichen bis zur Freigabe laufen, auch bei späteren Updates. Es braucht einen KI-Server und ein Sprachmodell, sonst können die Prüfer Schritt 4 und 5 nicht testen.

```bash
docker compose -f compose.relay.example.yml exec gateway /usr/local/bin/gateway check
```

```bash
docker compose -f compose.relay.example.yml exec gateway /usr/local/bin/gateway team-code 20 90 "App Review"
```

Der Code gilt für 20 Kopplungen und 90 Tage. Nach der Freigabe ziehst du ihn mit `revoke-team-code` zurück.
