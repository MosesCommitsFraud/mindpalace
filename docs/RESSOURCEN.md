# Ressourcen in MindPalace

Öffne ein Thema und klappe **Ressourcen** auf. Über das Menü eines Eintrags oder einer Aufgabe kannst du die Ablage auf diesen Punkt eingrenzen. Die Themenansicht zeigt auch Ressourcen der aktiven Einträge im selben Thema.

## Dateien und Links

- Ziehe eine oder mehrere Dateien aus dem Explorer auf die geöffnete Ablage. Das erzeugt Kopien bis 8 MiB je Datei. Ordner werden verknüpft. Außerhalb der Ablage bleibt der bisherige Nachrichtenimport aktiv.
- Wähle **Hinzufügen → Dateien verknüpfen** für große Dateien, Netzlaufwerke und synchronisierte Dateien, deren aktueller Stand wichtig ist. Ein lokaler Pfad kann auf einem anderen PC fehlen. Eine Vorschau kann den Download einer nur online verfügbaren Datei auslösen. Beim erneuten Öffnen der Vorschau prüft die App den Änderungszeitpunkt gegen den Zeitpunkt der Verknüpfung.
- Kopiere einen HTTP- oder HTTPS-Link und wähle **Link einfügen**. Öffne das Ziel über das Menü der Ressource. Der Browser verwendet sein aktuelles Profil.
- Für Code aus der Zwischenablage gibt es **Code aus Zwischenablage**. Dockerfiles ohne Endung funktionieren auch direkt als Datei.
- Gespeicherte E-Mails im MSG- oder EML-Format bleiben als Kopie mit den ursprünglichen Anhängen erhalten. Die Vorschau zeigt den lesbaren Nachrichtentext, der beim Import gekürzt werden kann. Mit **Speichern unter …** erhältst du wieder das Original.
- Die Suche erfasst Namen, Links, Pfade und den Text eingebetteter UTF-8-Dateien. Sie durchsucht verknüpfte Dateien und externe Postfächer nicht automatisch.
- **In Chatentwurf einfügen** übernimmt bis zu 16.000 Zeichen. Prüfe den Entwurf vor dem Senden, insbesondere bei Zugangsdaten oder vertraulichen Nachrichten. Der Chat verwendet den konfigurierten KI-Anbieter.

Die Daten und ZIP-Sicherungen enthalten die vollständigen Kopien. Sie sind nicht verschlüsselt. Verweise sichern nur das Ziel. Das Entfernen eines Verweises löscht das Original nicht. Bei vielen großen Dateien sind Verweise sinnvoll, weil jede Kopie die Datendatei und spätere Sicherungen vergrößert.

## Optionale Online-Suche

Unter **Einstellungen → Allgemein → Integrationen** findest du die Installationsanleitungen. Für lokale Ressourcen und eingefügte Links brauchst du keines dieser Werkzeuge. Für die Suche wähle **Hinzufügen → Online suchen**, dann den Dienst, und gib den Suchbegriff ein. Erst ein Klick auf **Suchen** übermittelt ihn an den ausgewählten Dienst. Mit **+** speicherst du einen Treffer als Link. Die Anmeldung verwaltet das jeweilige Werkzeug.

| Dienst | Voraussetzung |
| --- | --- |
| OneDrive und SharePoint | Microsoft.Graph.Authentication in Windows PowerShell 5.1 mit Zugriff auf Microsoft Search im Geschäfts- oder Schulkonto. Die Suche fragt Files.Read.All an. |
| Outlook | Dasselbe Modul mit Mail.ReadBasic für die Nachrichtensuche. Der erste Aufruf kann eine Kontoauswahl oder Zustimmung auslösen. |
| Google Drive und Gmail | Google Workspace CLI als gws.exe im PATH mit angemeldetem Konto und Leserechten für den gewünschten Dienst. Die Gmail-Suche verwendet Betreff und Nachrichten-ID. Bei mehreren Konten öffnet der Link das erste Gmail-Browserkonto. |
| GitHub und GitLab | gh.exe beziehungsweise glab.exe im PATH mit angemeldetem Konto für die Repository-Suche. |
| Dropbox, Nextcloud, iCloud und weitere | Synchronisierten Ordner verknüpfen oder Weblink einfügen. |

Starte MindPalace nach Änderungen am PATH neu. Microsoft-Anmeldung und Zustimmungsdialoge hängen von der installierten Modulversion und den Richtlinien deiner Organisation ab. Verwende bei gesperrten Zugriffsrechten stattdessen einen vorhandenen Link.
