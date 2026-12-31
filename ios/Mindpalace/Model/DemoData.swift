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

    /// The invented data in English, for the English screenshots.
    private static let english = [
        "Team": "Team",
        "Anna Berger": "Anna Berger",
        "Datenmigration": "Data migration",
        "Mehmet Kaya": "Mehmet Kaya",
        "Kundenportal": "Customer portal",
        "Kunden": "Customers",
        "Nordwind Logistik": "Nordwind Logistics",
        "Rechnungen": "Invoices",
        "Produktentwicklung": "Product development",
        "Privat": "Personal",
        "Reisen": "Travel",
        "Rahmenvertrag verlängern\nDer Vertrag läuft Ende des Monats aus. Konditionen vom letzten Jahr als Grundlage nehmen.": "Renew the framework contract\nThe contract runs out at the end of the month. Start from last year's terms.",
        "Entwurf prüfen": "Check the draft",
        "Rabattstaffel abstimmen": "Agree on the discounts",
        "Zur Unterschrift schicken": "Send it for signature",
        "Rückruf bei Frau Petersen\nEs geht um den Lieferverzug. Vormittags erreichbar.": "Call Ms Petersen back\nIt is about the late delivery. Best reached in the morning.",
        "Rechnung 2026-118 anmahnen": "Send a reminder for invoice 2026-118",
        "Mapping der Altdaten prüfen\n14 Felder sind noch ohne Zuordnung.": "Check the mapping of the old data\n14 fields are not mapped yet.",
        "Login mit Passkeys umsetzen": "Build the login with passkeys",
        "Entwurf": "Design",
        "Umsetzung": "Build",
        "Test auf iOS": "Test on iOS",
        "Kubernetes-Schulung buchen": "Book the Kubernetes training",
        "Statusrunde vorbereiten": "Prepare the status meeting",
        "Reisepass verlängern": "Renew my passport",
        "Teamtag im Februar\nDrei Vorschläge stehen im Raum, das Budget liegt bei etwa 60 € pro Kopf.": "Team day in February\nThree ideas so far, the budget is about €60 per person.",
        "Teamtag im Februar": "Team day in February",
        "Altsystem liefert Datumsfelder in drei Formaten": "The old system delivers dates in three formats",
        "Dunkles Farbschema wird oft gewünscht": "Many people ask for a dark theme",
        "Podcast über Gedächtnistechniken anhören": "Listen to the podcast on memory techniques",
        "Podcast zu Gedächtnistechniken hören": "Podcast about memory techniques",
        "Testplan abstimmen": "Agree on the test plan",
        "Kletterhalle: gut erreichbar": "Climbing hall: easy to get to",
        "Kochkurs: maximal 12 Personen": "Cooking class: 12 people at most",
        "Offen: Termin mit allen abstimmen": "Open: find a date that suits everyone",
        "Rahmenvertrag verlängern": "Renew the framework contract",
    ]

    private func fill() {
        let english = Locale.preferredLanguages.first?.hasPrefix("de") != true
        func t(_ text: String) -> String { english ? Self.english[text]! : text }
        func day(_ n: Int) -> Date { Calendar.current.date(byAdding: .day, value: n, to: .now)! }
        func steps(_ list: String...) -> [Subtask] { list.map { Subtask(id: $0, text: $0) } }
        var ids: [String: Topic.ID] = [:]
        for (name, parent, icon) in [
            ("Team", nil, "users"), ("Anna Berger", "Team", "user-round"), ("Datenmigration", "Anna Berger", "database"),
            ("Mehmet Kaya", "Team", "user-round"), ("Kundenportal", "Mehmet Kaya", nil), ("Kunden", nil, "building-2"),
            ("Nordwind Logistik", "Kunden", "truck"), ("Rechnungen", "Nordwind Logistik", "receipt"), ("Produktentwicklung", nil, "rocket"),
            ("Privat", nil, "house"), ("Reisen", "Privat", "plane"),
        ] as [(String, String?, String?)] {
            ids[name] = core.addTopic(name: t(name), icon: icon, parent: parent.flatMap { ids[$0] })
        }
        for (code, name) in [("AB", "Anna Berger"), ("JS", "Jana Sommer"), ("MK", "Mehmet Kaya"), ("PW", "Paul Winter"), ("SN", "Sofia Neumann")] {
            try? core.savePerson(oldCode: nil, code: code, name: name, aliases: "", me: code == "JS")
        }
        let notes = [
            Note(text: t("Rahmenvertrag verlängern\nDer Vertrag läuft Ende des Monats aus. Konditionen vom letzten Jahr als Grundlage nehmen."), topicID: ids["Nordwind Logistik"], priority: .urgent, due: day(1), assignees: ["JS"], subtasks: steps(t("Entwurf prüfen"), t("Rabattstaffel abstimmen"), t("Zur Unterschrift schicken"))),
            Note(text: t("Rückruf bei Frau Petersen\nEs geht um den Lieferverzug. Vormittags erreichbar."), topicID: ids["Nordwind Logistik"], priority: .high, due: day(0), assignees: ["PW"]),
            Note(text: t("Rechnung 2026-118 anmahnen"), topicID: ids["Rechnungen"], priority: .high, due: day(-9), assignees: ["SN"]),
            Note(text: t("Mapping der Altdaten prüfen\n14 Felder sind noch ohne Zuordnung."), topicID: ids["Datenmigration"], priority: .high, due: day(-2), assignees: ["AB"]),
            Note(text: t("Login mit Passkeys umsetzen"), topicID: ids["Kundenportal"], priority: .high, due: day(9), assignees: ["MK", "AB"], subtasks: steps(t("Entwurf"), t("Umsetzung"), t("Test auf iOS"))),
            Note(text: t("Kubernetes-Schulung buchen"), topicID: ids["Anna Berger"], priority: .medium, due: day(12), assignees: ["AB"]),
            Note(text: t("Statusrunde vorbereiten"), topicID: ids["Team"], due: day(4), recurrence: Recurrence(kind: "weekly"), assignees: ["JS"]),
            Note(text: t("Reisepass verlängern"), kind: .task, topicID: ids["Reisen"], priority: .low),
            Note(text: t("Teamtag im Februar\nDrei Vorschläge stehen im Raum, das Budget liegt bei etwa 60 € pro Kopf."), topicID: ids["Team"]),
            Note(text: t("Altsystem liefert Datumsfelder in drei Formaten"), topicID: ids["Datenmigration"]),
            Note(text: t("Dunkles Farbschema wird oft gewünscht"), topicID: ids["Kundenportal"]),
            Note(text: t("Podcast über Gedächtnistechniken anhören")),
            Note(text: t("Podcast zu Gedächtnistechniken hören")),
            Note(text: t("Testplan abstimmen"), kind: .task, topicID: ids["Datenmigration"], assignees: ["AB"]),
        ]
        var made: [String: Entry.ID] = [:]
        for n in notes { made[n.title] = (try? core.capture(c: Capture(n, useAI: false))) ?? nil }
        if let id = made[t("Testplan abstimmen")] { _ = core.toggleDone(id: id) }
        if let id = made[t("Teamtag im Februar")] {
            core.setPinned(id: id, pinned: true)
            refresh()
            self[entry: id].bullets = [t("Kletterhalle: gut erreichbar"), t("Kochkurs: maximal 12 Personen"), t("Offen: Termin mit allen abstimmen")]
        }
        refresh()
        if let id = made[t("Rahmenvertrag verlängern")], let first = entry(id)?.subtasks.first { toggleSubtask(id, first.id) }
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
