import Foundation

// Invented data for the click-through version; names follow crates/core/examples/testdaten.md.

extension PalaceStore {
    static func demo() -> PalaceStore {
        func day(_ n: Int) -> Date { Calendar.current.date(byAdding: .day, value: n, to: .now)! }
        func steps(_ list: [(String, Bool)]) -> [Subtask] {
            list.enumerated().map { Subtask(id: "s\($0.offset)", text: $0.element.0, done: $0.element.1) }
        }
        let topics = [
            Topic(id: "team", name: "Team", icon: "users"),
            Topic(id: "anna", name: "Anna Berger", parentID: "team", icon: "user-round"),
            Topic(id: "migration", name: "Datenmigration", parentID: "anna", icon: "database"),
            Topic(id: "mehmet", name: "Mehmet Kaya", parentID: "team", icon: "user-round"),
            Topic(id: "portal", name: "Kundenportal", parentID: "mehmet"),
            Topic(id: "kunden", name: "Kunden", icon: "building-2"),
            Topic(id: "nordwind", name: "Nordwind Logistik", parentID: "kunden"),
            Topic(id: "rechnungen", name: "Rechnungen", parentID: "nordwind", icon: "receipt"),
            Topic(id: "produkt", name: "Produktentwicklung", icon: "rocket"),
            Topic(id: "privat", name: "Privat", icon: "house"),
            Topic(id: "reisen", name: "Reisen", parentID: "privat", icon: "plane"),
        ]
        let entries = [
            Entry(id: "e1", kind: .task, title: "Rahmenvertrag verlängern", body: "Der Vertrag läuft Ende des Monats aus. Konditionen vom letzten Jahr als Grundlage nehmen.", topicID: "nordwind", due: day(1), priority: .urgent, subtasks: steps([("Entwurf prüfen", true), ("Rabattstaffel abstimmen", false), ("Zur Unterschrift schicken", false)]), assignees: ["JS"], remindAt: day(1), original: "nordwind rahmenvertrag verlängern bis morgen dringend, vorher rabatt abstimmen"),
            Entry(id: "e2", kind: .task, title: "Rückruf bei Frau Petersen", body: "Es geht um den Lieferverzug. Vormittags erreichbar.", topicID: "nordwind", due: day(0), priority: .high, assignees: ["PW"], original: "petersen zurückrufen wegen lieferverzug"),
            Entry(id: "e3", kind: .task, title: "Rechnung 2026-118 anmahnen", topicID: "rechnungen", due: day(-9), priority: .high, assignees: ["SN"], original: "rechnung 118 mahnen"),
            Entry(id: "e4", kind: .task, title: "Mapping der Altdaten prüfen", body: "14 Felder sind noch ohne Zuordnung.", topicID: "migration", due: day(-2), priority: .high, assignees: ["AB"], original: "mapping altdaten prüfen, 14 felder offen"),
            Entry(id: "e5", kind: .task, title: "Login mit Passkeys umsetzen", topicID: "portal", due: day(9), priority: .high, subtasks: steps([("Entwurf", true), ("Umsetzung", false), ("Test auf iOS", false)]), assignees: ["MK", "AB"], original: "passkey login bauen"),
            Entry(id: "e6", kind: .task, title: "Kubernetes-Schulung buchen", topicID: "anna", due: day(12), priority: .medium, assignees: ["AB"], original: "k8s schulung für anna"),
            Entry(id: "e7", kind: .task, title: "Statusrunde vorbereiten", topicID: "team", due: day(4), assignees: ["JS"], recurrence: .weekly, original: "jede woche status vorbereiten"),
            Entry(id: "e8", kind: .task, title: "Reisepass verlängern", topicID: "reisen", priority: .low, original: "reisepass"),
            Entry(id: "e9", kind: .thought, title: "Teamtag im Februar", body: "Drei Vorschläge stehen im Raum, das Budget liegt bei etwa 60 € pro Kopf.", bullets: ["Kletterhalle: gut erreichbar", "Kochkurs: maximal 12 Personen", "Offen: Termin mit allen abstimmen"], topicID: "team", pinned: true, original: "teamtag februar kletterhalle kochkurs wanderung 60 euro"),
            Entry(id: "e10", kind: .thought, title: "Altsystem liefert Datumsfelder in drei Formaten", topicID: "migration", original: "altsystem 3 datumsformate"),
            Entry(id: "e11", kind: .thought, title: "Dunkles Farbschema wird oft gewünscht", topicID: "portal", original: "viele wollen dark mode"),
            Entry(id: "e12", kind: .thought, title: "Podcast über Gedächtnistechniken anhören", original: "podcast gedächtnistechniken"),
            Entry(id: "e13", kind: .task, title: "Testplan abstimmen", topicID: "migration", done: true, assignees: ["AB"], original: "testplan"),
            Entry(id: "e14", kind: .task, title: "Laptop bestellen", topicID: "team", done: true, assignees: ["JS"], original: "laptop"),
            Entry(id: "e15", kind: .thought, title: "Notizen zur Messe 2025", topicID: "produkt", archived: true, original: "messe"),
        ]
        let people = [
            Person(id: "AB", name: "Anna Berger"), Person(id: "JS", name: "Jana Sommer"), Person(id: "MK", name: "Mehmet Kaya"),
            Person(id: "PW", name: "Paul Winter"), Person(id: "SN", name: "Sofia Neumann"),
        ]
        return PalaceStore(entries: entries.map { e in var e = e; e.createdAt = day(-3); return e }, topics: topics, people: people)
    }
}
