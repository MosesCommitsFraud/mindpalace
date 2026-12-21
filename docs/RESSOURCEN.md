# Ressourcen in MindPalace

Öffne ein Thema und klappe **Ressourcen** auf. Die Ablage steht unter den Einträgen oder bei breitem Fenster rechts unter den Details. Über das Menü eines Eintrags oder einer Aufgabe kannst du die Ablage auf diesen Punkt eingrenzen. Die Themenansicht zeigt auch Ressourcen der aktiven Einträge im selben Thema.

## Dateien und Links

- Ziehe eine oder mehrere Dateien aus dem Explorer auf die geöffnete Ablage. Das erzeugt Kopien bis 8 MiB je Datei. Ordner werden verknüpft. Außerhalb der Ablage bleibt der bisherige Nachrichtenimport aktiv.
- Wähle **Hinzufügen → Dateien verknüpfen** für große Dateien, Netzlaufwerke und synchronisierte Dateien, deren aktueller Stand wichtig ist. Ein lokaler Pfad kann auf einem anderen PC fehlen. Eine Vorschau kann den Download einer nur online verfügbaren Datei auslösen. Beim erneuten Öffnen der Vorschau prüft die App den Änderungszeitpunkt gegen den Zeitpunkt der Verknüpfung.
- Wähle **Link eingeben …** oder übernimm einen kopierten HTTP- oder HTTPS-Link mit **Link einfügen**. Öffne das Ziel über das Menü der Ressource. Der Browser verwendet sein aktuelles Profil.
- Für Code aus der Zwischenablage gibt es **Code aus Zwischenablage**. Dockerfiles ohne Endung funktionieren auch direkt als Datei.
- Gespeicherte E-Mails im MSG- oder EML-Format bleiben als Kopie mit den ursprünglichen Anhängen erhalten. Die Vorschau zeigt den lesbaren Nachrichtentext, der beim Import gekürzt werden kann. Mit **Speichern unter …** erhältst du wieder das Original.
- Die Suche erfasst Namen, Links, Pfade und den Text eingebetteter UTF-8-Dateien. Sie durchsucht verknüpfte Dateien und externe Postfächer nicht automatisch.
- **In Chatentwurf einfügen** übernimmt bis zu 16.000 Zeichen. Prüfe den Entwurf vor dem Senden, insbesondere bei Zugangsdaten oder vertraulichen Nachrichten. Der Chat verwendet den konfigurierten KI-Anbieter.

Die Daten und ZIP-Sicherungen enthalten die vollständigen Kopien. Sie sind nicht verschlüsselt. Verweise sichern nur das Ziel. Das Entfernen eines Verweises löscht das Original nicht. Bei vielen großen Dateien sind Verweise sinnvoll, weil jede Kopie die Datendatei und spätere Sicherungen vergrößert.

## Dateien und Nachrichten auswählen

Unter **Hinzufügen** öffnen erkannte Synchronisierungsordner wie OneDrive eine Auswahl für Dateien oder einen Ordner. Erst mit der Bestätigung wird die Auswahl verknüpft. Beim Abbrechen bleibt die Ablage unverändert.

Unter **Hinzufügen → Online auswählen** wählst du den Dienst. Klicke mit leerem Feld auf **Anzeigen**, um eine erste Liste abzurufen. Suche gezielt nach einem Namen oder Betreff, wenn dein Treffer fehlt. Die Auswahl zeigt nur die ersten Ergebnisse. Mit **+** speicherst du einen einzelnen Link. Der Dateiinhalt bleibt beim Anbieter.

## Anmeldung

Starte die Verbindung unter **Einstellungen → Allgemein → Integrationen** oder direkt bei der Online-Auswahl mit **Anmelden**. Das Windows-Setup bringt die Hilfsprogramme für Microsoft, Google, GitHub und GitLab mit. Bei einer unvollständigen Installation bietet die App bei Bedarf **Installieren & anmelden** an. Bestätige die Freigabe im Windows-Kontofenster oder im Browser. MindPalace speichert keine Passwörter. Die Werkzeuge verwalten die Anmeldungen. Die Statusanzeige bezieht sich auf den letzten Versuch in der laufenden App.

- **OneDrive und SharePoint** verwenden Microsoft.Graph.Authentication mit Files.Read.All. **Outlook** verwendet Mail.Read zum Lesen von Nachrichten. Windows kann ein vorhandenes Konto übernehmen. Deine Organisation kann eine zusätzliche Zustimmung verlangen.
- **Google Drive und Gmail** benötigen gws und einen eingerichteten Google Desktop-OAuth-Client. Fehlt dieser, wähle über **OAuth-JSON wählen** die Konfigurationsdatei des Desktop-Clients aus. Lege sie nicht in der Ressourcenablage ab. Die jeweilige Google-API muss für das Projekt freigeschaltet sein.
- **GitHub** verwendet eine vorhandene Anmeldung der GitHub CLI oder startet die Gerätefreigabe. Dabei kopiert die CLI den Einmalcode in die Zwischenablage. **GitLab** verwendet die GitLab CLI.
- **Dropbox, Nextcloud und iCloud** lassen sich über Synchronisierungsordner und Weblinks einbinden.

## Vorschau

Klicke auf den Namen einer Ressource. Erst dann fragt die App externe Inhalte ab. Bei unterstützten Links liest sie beispielsweise die README eines GitHub-Projekts, eine einzelne Datei, den Text einer Nachricht oder ein Google-Dokument. Die Vorschau zeigt bis zu 4.000 Zeichen. Für öffentliche HTTPS-Seiten versucht sie, den Text ohne Browser-Anmeldung zu laden. Bei Weiterleitungen, geschützten Seiten und unbekannten Formaten kann nur die Adresse oder eine Dateiinformation erscheinen.

Lokale Textdateien, Code, DOCX und gespeicherte Mails lassen sich direkt lesen. Die eingebaute PDF-Vorschau liest Text aus den ersten drei Seiten. Bildbasierte PDFs ohne Textebene werden nicht erkannt.


## Dateisymbole

MindPalace erkennt Dateien am Namen oder an der Endung, einschließlich zusammengesetzter Endungen. Für unbekannte Endungen fragt die App Windows nach dem zugeordneten Symbol, ohne die Datei zu öffnen. Gibt es keine passende Zuordnung, erscheint ein allgemeines Dateisymbol. Bei erkannten Cloud-Dateien steht das Anbieterlogo neben dem Dateisymbol.
