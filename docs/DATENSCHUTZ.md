# Datenschutzerklärung der iPhone-App Mindpalace

Stand: 31. Dezember 2026 · [English version](PRIVACY.md)

## Kurz gesagt

Deine Einträge liegen auf deinem iPhone. Es gibt kein Konto, keine Werbung und keine Auswertung deiner Nutzung. Wir betreiben keinen Server, auf dem deine Einträge landen. Daten verlassen das iPhone nur, wenn du etwas teilst oder exportierst, eine KI einrichtest oder die App mit einem Gateway koppelst.

## Verantwortlich

Moritz Schäfer, erreichbar über [GitHub Issues](https://github.com/MosesCommitsFraud/mindpalace/issues). Issues sind öffentlich: Schreib dort nichts Vertrauliches hinein.

## Was auf dem iPhone bleibt

Einträge, Aufgaben, Themen, Personen, Erinnerungen, angehängte Fotos und Dateien, Fragen an die KI und deine Einstellungen speichert die App in ihrem eigenen Bereich auf dem iPhone. Dieser Bereich gehört zum Backup deines iPhones, also je nach deinen Einstellungen auch zum iCloud-Backup. Dafür gilt die Datenschutzerklärung von Apple.

Schlüssel und API-Schlüssel liegen im Schlüsselbund dieses iPhones. Sie werden nicht auf ein anderes Gerät übertragen.

## KI

Die KI ist ausgeschaltet, bis du sie einschaltest. Du wählst, wer deine Texte verarbeitet:

- **Apple-Modell:** läuft auf dem iPhone. Es wird nichts verschickt.
- **Eigener Server:** Die App schickt die Notiz oder Frage, den bisherigen Chat, deine Themen, Personen und passende Einträge an die Adresse, die du eingetragen hast.
- **Über das Gateway:** Dieselben Daten gehen durch das Gateway an den KI-Server, den dessen Betreiber eingestellt hat.

Bei den letzten beiden Wegen kann der Empfänger die Daten lesen. Die App fragt dich vorher einmal um Erlaubnis und nennt den Empfänger. Unter **Mehr › KI** schaltest du das jederzeit wieder aus. Was der Empfänger mit den Daten macht, bestimmt er. Frag ihn danach oder lies seine Datenschutzerklärung.

## Gateway und Abgleich

Ein Gateway ist ein Server, den du selbst oder zum Beispiel deine Firma betreibt. Ohne Kopplung nutzt die App keines.

**Einträge und Dateien** verschlüsselt das iPhone, bevor es sie abschickt. Den Schlüssel haben nur deine Geräte. Der Betreiber des Gateways kann Inhalte und Dateinamen nicht lesen.

**Der Betreiber sieht** die Namen deiner Geräte, deinen Namen, falls du ihn unter „Das bin ich“ festlegst, Zeitpunkte von Verbindungen sowie Größe, Art und Datum der Dateien. Verantwortlich dafür ist der Betreiber.

### Verbindung zum Gateway

iPhone und Gateway verbinden sich verschlüsselt über die Technik [iroh](https://www.iroh.computer).

- **Nutzt das Gateway ein eigenes Relay**, laufen Vermittlung und Umwege nur über dieses.
- **Sonst** helfen öffentliche Server des iroh-Anbieters n0 beim Verbindungsaufbau. Sie stehen in Europa, den USA und im asiatisch-pazifischen Raum. Dabei werden die IP-Adresse, eine technische Gerätekennung sowie Zeit und Menge der Übertragung verarbeitet. Inhalte sind auch dort nicht lesbar. Rechtsgrundlage ist Art. 6 Abs. 1 lit. b DSGVO: Ohne diese Angaben kommt die gewünschte Verbindung nicht zustande.

## Diktat

Das Mikrofon läuft nur, während du diktierst. Schon beim Sprechen zeigt das iPhone Wörter an, die es selbst erkennt. Fehlt dafür die Sprache, lädt iOS sie einmal von Apple.

Die Aufnahme geht verschlüsselt an dein Gateway und von dort für die Umwandlung in Text an das Sprachmodell, das der Betreiber eingestellt hat. Das Gateway speichert die Aufnahme nicht. Das iPhone löscht sie, sobald der Text da ist oder du verwirfst.

## Zugriffe, um die iOS dich fragt

| Zugriff | Wofür |
|---|---|
| Kamera | Kopplungscode scannen, Fotos an Einträge anhängen |
| Mikrofon | Diktat |
| Lokales Netzwerk | Gateway oder KI-Server im eigenen Netz erreichen |
| Mitteilungen | Erinnerungen. Das iPhone plant sie selbst, ohne Server |

Du kannst jeden Zugriff ablehnen und in den iPhone-Einstellungen ändern. Der Rest der App funktioniert weiter.

## Teilen und Export

„Als Link teilen“ erzeugt einen Link, in dem Titel, Text, Stichpunkte oder Teilaufgaben, Fälligkeit und Priorität stehen. Wer den Link hat, kann das lesen. Er lässt sich nicht zurückrufen. Die Exportdatei ist nicht verschlüsselt. An wen du beides gibst, entscheidest du.

## Löschen

- **Einzelne Einträge:** löschen und danach im Papierkorb endgültig entfernen.
- **Am Gateway:** **Mehr › Geräte › Alles am Gateway löschen**.
- **Auf dem iPhone:** App löschen. Einträge im Schlüsselbund kann iOS danach noch behalten. Ältere Backups enthalten deine Daten, bis du sie löschst.

## Absturzberichte und App Store

Die App enthält keine Dienste zur Auswertung oder Absturzmeldung. Hast du in iOS erlaubt, Analysedaten mit App-Entwicklern zu teilen, stellt Apple uns Absturzberichte und Nutzungszahlen bereit. Das änderst du in den iPhone-Einstellungen unter „Datenschutz & Sicherheit“. Wer die App über TestFlight testet, schickt uns außerdem über Apple Rückmeldungen und Absturzberichte.

## Wenn du uns schreibst

Fragen und Anliegen nehmen wir über GitHub Issues entgegen. Dafür brauchst du ein Konto bei GitHub. Wir verarbeiten deinen Nutzernamen und deine Nachricht, um zu antworten (Art. 6 Abs. 1 lit. f DSGVO). Beides ist öffentlich. Du kannst deinen Text dort jederzeit bearbeiten oder uns bitten, den Eintrag zu löschen. Für GitHub selbst gilt dessen Datenschutzerklärung.

## Deine Rechte

Du hast das Recht auf Auskunft, Berichtigung, Löschung, Einschränkung der Verarbeitung, Datenübertragbarkeit und Widerspruch. Du kannst dich außerdem bei einer Datenschutzbehörde beschweren. Deine Einträge können wir weder einsehen noch löschen, denn wir haben sie nicht. Für Daten auf einem Gateway oder KI-Server wendest du dich an dessen Betreiber.

## Änderungen

Ändert sich die App, passen wir diesen Text an. Frühere Fassungen stehen im [Verlauf auf GitHub](https://github.com/MosesCommitsFraud/mindpalace/commits/master/docs/DATENSCHUTZ.md).
