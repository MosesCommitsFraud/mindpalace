import Foundation

// What the views draw. The names follow `crates/palace/src/model.rs`; once the Rust core is connected, it fills these
// types and the rules in `DemoRules.swift` go away.

struct Entry: Identifiable, Hashable {
    enum Kind: Hashable { case thought, task }

    /// What the AI is doing with a captured note.
    enum Draft: Hashable { case none, working, proposed }

    let id: String
    var kind: Kind
    var title: String
    var body = ""
    var bullets: [String] = []
    var topicID: Topic.ID?
    var due: Date?
    var priority = Priority.none
    var done = false
    var subtasks: [Subtask] = []
    var assignees: [String] = []
    var pinned = false
    var archived = false
    var recurrence = Recurrence.never
    var remindAt: Date?
    var original = ""
    var createdAt = Date.now
    var draft = Draft.none

    var isTask: Bool { kind == .task }
    var isOpenTask: Bool { isTask && !done }
    var subtasksDone: Int { subtasks.count(where: \.done) }
}

struct Subtask: Identifiable, Hashable {
    let id: String
    var text: String
    var done = false
}

enum Priority: Int, CaseIterable, Identifiable, Hashable {
    case none, low, medium, high, urgent

    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .none: "Keine Priorität"
        case .low: "Niedrig"
        case .medium: "Mittel"
        case .high: "Hoch"
        case .urgent: "Dringend"
        }
    }
}

enum Recurrence: CaseIterable, Identifiable, Hashable {
    case never, daily, weekdays, weekly, monthly

    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .never: "Nicht wiederholen"
        case .daily: "Täglich"
        case .weekdays: "Werktags"
        case .weekly: "Wöchentlich"
        case .monthly: "Monatlich"
        }
    }
}

struct Topic: Identifiable, Hashable {
    let id: String
    var name: String
    var parentID: Topic.ID?
    var icon = "folder"
}

struct Person: Identifiable, Hashable {
    /// The short code, "EM".
    let id: String
    var name: String
}

struct ChatMessage: Identifiable, Hashable {
    let id: String
    var fromUser: Bool
    var text: String
    var citations: [Entry.ID] = []
}

enum AIChoice: String, CaseIterable, Identifiable, Hashable {
    case off, apple, server

    var id: Self { self }
}

struct AIServer: Hashable {
    var address = ""
    var name = ""
    var model = ""
    var key = ""
}

enum EntryFilter: CaseIterable, Identifiable, Hashable {
    case open, urgent, soon, overdue, thoughts, done

    var id: Self { self }

    var label: LocalizedStringResource {
        switch self {
        case .open: "Offen"
        case .urgent: "Dringend"
        case .soon: "Bald fällig"
        case .overdue: "Überfällig"
        case .thoughts: "Gedanken"
        case .done: "Erledigt"
        }
    }
}

struct EntryGroup: Identifiable, Hashable {
    enum ID: Hashable { case fresh, pinned, overdue, soon, later, undated, thoughts, all }

    let id: ID
    var entries: [Entry]

    var label: LocalizedStringResource? {
        switch id {
        case .fresh: "Neu erfasst"
        case .pinned: "Angepinnt"
        case .overdue: "Überfällig"
        case .soon: "Heute und morgen"
        case .later: "Später"
        case .undated: "Ohne Termin"
        case .thoughts: "Gedanken"
        case .all: nil
        }
    }
}

/// One visible row of the topic tree.
struct TopicRow: Identifiable, Hashable {
    let topic: Topic
    let depth: Int
    let hasChildren: Bool
    let openTasks: Int

    var id: Topic.ID { topic.id }
}
