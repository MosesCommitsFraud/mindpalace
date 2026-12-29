#if DEBUG
import Foundation
import PalaceCore

// Invented data for screenshots and trying things out: launch argument `-demo filled`. It gets a folder of its own, so
// real notes are never touched. The names follow crates/core/examples/testdaten.md.

extension PalaceStore {
    static func demo(filled: Bool) throws -> PalaceStore {
        let folder = URL.temporaryDirectory.appending(path: "Demo")
        try? FileManager.default.removeItem(at: folder)
        let store = try PalaceStore(folder: folder)
        if filled { store.fill() }
        if let toast = store.toast { store.dismissToast(toast.id) }
        return store
    }

    private func fill() {
        func day(_ n: Int) -> Date { Calendar.current.date(byAdding: .day, value: n, to: .now)! }
        func steps(_ list: String...) -> [Subtask] { list.map { Subtask(id: $0, text: $0) } }
        var ids: [String: Topic.ID] = [:]
        for (name, parent, icon) in [
            ("Team", nil, "users"), ("Anna Berger", "Team", "user-round"), ("Datenmigration", "Anna Berger", "database"),
            ("Mehmet Kaya", "Team", "user-round"), ("Kundenportal", "Mehmet Kaya", nil), ("Kunden", nil, "building-2"),
            ("Nordwind Logistik", "Kunden", "truck"), ("Rechnungen", "Nordwind Logistik", "receipt"), ("Produktentwicklung", nil, "rocket"),
            ("Privat", nil, "house"), ("Reisen", "Privat", "plane"),
        ] as [(String, String?, String?)] {
            ids[name] = core.addTopic(name: name, icon: icon, parent: parent.flatMap { ids[$0] })
        }
        for (code, name) in [("AB", "Anna Berger"), ("JS", "Jana Sommer"), ("MK", "Mehmet Kaya"), ("PW", "Paul Winter"), ("SN", "Sofia Neumann")] {
            try? core.savePerson(oldCode: nil, code: code, name: name, aliases: "", me: code == "JS")
        }
        let notes = [
            Note(text: "Rahmenvertrag verlängern\nDer Vertrag läuft Ende des Monats aus. Konditionen vom letzten Jahr als Grundlage nehmen.", topicID: ids["Nordwind Logistik"], priority: .urgent, due: day(1), assignees: ["JS"], subtasks: steps("Entwurf prüfen", "Rabattstaffel abstimmen", "Zur Unterschrift schicken")),
            Note(text: "Rückruf bei Frau Petersen\nEs geht um den Lieferverzug. Vormittags erreichbar.", topicID: ids["Nordwind Logistik"], priority: .high, due: day(0), assignees: ["PW"]),
            Note(text: "Rechnung 2026-118 anmahnen", topicID: ids["Rechnungen"], priority: .high, due: day(-9), assignees: ["SN"]),
            Note(text: "Mapping der Altdaten prüfen\n14 Felder sind noch ohne Zuordnung.", topicID: ids["Datenmigration"], priority: .high, due: day(-2), assignees: ["AB"]),
            Note(text: "Login mit Passkeys umsetzen", topicID: ids["Kundenportal"], priority: .high, due: day(9), assignees: ["MK", "AB"], subtasks: steps("Entwurf", "Umsetzung", "Test auf iOS")),
            Note(text: "Kubernetes-Schulung buchen", topicID: ids["Anna Berger"], priority: .medium, due: day(12), assignees: ["AB"]),
            Note(text: "Statusrunde vorbereiten", topicID: ids["Team"], due: day(4), recurrence: Recurrence(kind: "weekly"), assignees: ["JS"]),
            Note(text: "Reisepass verlängern", kind: .task, topicID: ids["Reisen"], priority: .low),
            Note(text: "Teamtag im Februar\nDrei Vorschläge stehen im Raum, das Budget liegt bei etwa 60 € pro Kopf.", topicID: ids["Team"]),
            Note(text: "Altsystem liefert Datumsfelder in drei Formaten", topicID: ids["Datenmigration"]),
            Note(text: "Dunkles Farbschema wird oft gewünscht", topicID: ids["Kundenportal"]),
            Note(text: "Podcast über Gedächtnistechniken anhören"),
            Note(text: "Podcast zu Gedächtnistechniken hören"),
            Note(text: "Testplan abstimmen", kind: .task, topicID: ids["Datenmigration"], assignees: ["AB"]),
        ]
        var made: [String: Entry.ID] = [:]
        for n in notes { made[n.title] = (try? core.capture(c: Capture(n, useAI: false))) ?? nil }
        if let id = made["Testplan abstimmen"] { _ = core.toggleDone(id: id) }
        if let id = made["Teamtag im Februar"] {
            core.setPinned(id: id, pinned: true)
            refresh()
            self[entry: id].bullets = ["Kletterhalle: gut erreichbar", "Kochkurs: maximal 12 Personen", "Offen: Termin mit allen abstimmen"]
        }
        refresh()
        if let id = made["Rahmenvertrag verlängern"], let first = entry(id)?.subtasks.first { toggleSubtask(id, first.id) }
        // launch argument for screenshots: -ai http://127.0.0.1:8080/v1 -ask "Was ist dringend?"
        if let address = UserDefaults.standard.string(forKey: "ai") {
            setAI(AISettings(route: .server, address: address, model: "demo"), agreed: true)
            if let question = UserDefaults.standard.string(forKey: "ask") { Task { await ask(question) } }
        }
        // launch argument for trying out a gateway on this computer: -pair MP1-…
        if let code = UserDefaults.standard.string(forKey: "pair") { Task { _ = try? await pair(code: code, name: "Demo", recovery: nil) } }
        // launch argument for screenshots: -show Rahmenvertrag
        if let title = UserDefaults.standard.string(forKey: "show") { opened = made.first { $0.key.hasPrefix(title) }?.value }
    }
}
#endif
