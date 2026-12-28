import Foundation

// What the views draw. The Rust core fills these types (`CoreMapping.swift`); rules about them live there, not here.

struct Entry: Identifiable, Hashable {
    enum Kind: Hashable { case thought, task }

    /// What the AI is doing with a captured note.
    enum Draft: Hashable {
        case none, working
        /// Will be written up as soon as the AI can be reached.
        case waiting(reason: String)
        /// Shows the AI's version; `more` further entries came out of the same note.
        case proposed(more: Int)
    }

    let id: String
    var kind = Kind.thought
    var title = ""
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
    /// Archived itself or lying in an archived topic.
    var inArchive = false
    var recurrence: Recurrence?
    var remindAt: Date?
    var original = ""
    var createdAt = Date.now
    var links: [Entry.ID] = []
    var resources: [Resource] = []
    var versions: [TextVersion] = []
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

/// A web address, or a file that stays on another device.
struct Resource: Identifiable, Hashable {
    let id: String
    let name: String
    let url: URL?
    let device: String?
}

/// A text that another device had changed at the same time.
struct TextVersion: Identifiable, Hashable {
    let id: String
    let text: String
    let at: Date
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

struct Recurrence: Hashable {
    var kind: String
    var interval = 1

    /// The same choices as on the PC.
    static let choices = [
        Recurrence(kind: "daily"), Recurrence(kind: "weekdays"), Recurrence(kind: "weekly"), Recurrence(kind: "weekly", interval: 2),
        Recurrence(kind: "monthly"), Recurrence(kind: "monthly", interval: 3),
    ]

    var label: LocalizedStringResource {
        switch (kind, interval) {
        case ("daily", 1): "Täglich"
        case ("daily", let n): "Alle \(n) Tage"
        case ("weekdays", _): "Werktags"
        case ("weekly", 1): "Wöchentlich"
        case ("weekly", let n): "Alle \(n) Wochen"
        case ("monthly", 1): "Monatlich"
        case ("monthly", let n): "Alle \(n) Monate"
        default: "Wiederholt sich"
        }
    }
}

struct Topic: Identifiable, Hashable {
    let id: String
    var name = ""
    var parentID: Topic.ID?
    var icon: String?
    /// "Kunden › Nordwind"
    var path = ""
    var archived = false
    var defaultAssignee: String?
    var summary: String?
    var summaryAt: Date?
    var figures = Figures()

    /// All of them include the subtopics.
    struct Figures: Hashable {
        var open = 0
        var overdue = 0
        var soon = 0
        var thoughts = 0
    }
}

struct Person: Identifiable, Hashable {
    /// The short code, "EM".
    let id: String
    var name: String
    var aliases = ""
    var isMe = false
    var open = 0
}

struct TrashItem: Identifiable, Hashable {
    let id: String
    let isTopic: Bool
    let title: String
    let deletedAt: Date
}

struct ChatMessage: Identifiable, Hashable {
    let id: String
    let fromUser: Bool
    let text: String
    let citations: [Entry.ID]
    let failed: Bool
}

struct ChatInfo: Identifiable, Hashable {
    let id: String
    let title: String
}

enum AIRoute: Hashable {
    case off, apple, server, gateway
}

struct AISettings: Hashable {
    var route = AIRoute.off
    var address = ""
    var name = ""
    var model = ""
    /// Empty: the gateway's default.
    var gatewayModel = ""
    var schemaInPrompt = false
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
    enum ID: Hashable { case fresh, pinned, overdue, soon, later, undated, thoughts, done }

    let id: ID
    var entries: [Entry]

    var label: LocalizedStringResource {
        switch id {
        case .fresh: "Neu erfasst"
        case .pinned: "Angepinnt"
        case .overdue: "Überfällig"
        case .soon: "Heute und morgen"
        case .later: "Später"
        case .undated: "Ohne Termin"
        case .thoughts: "Gedanken"
        case .done: "Erledigt"
        }
    }
}

struct EntryPair: Identifiable, Hashable {
    let a: Entry
    let b: Entry
    var id: String { "\(a.id) \(b.id)" }
}

struct TopicPair: Identifiable, Hashable {
    let a: Topic
    let b: Topic
    var id: String { "\(a.id) \(b.id)" }
}

/// What the user fills in while capturing. Everything but the title is optional.
struct Note: Hashable {
    var title = ""
    var body = ""
    var kind: Entry.Kind?
    var topicID: Topic.ID?
    var priority = Priority.none
    var due: Date?
    var recurrence: Recurrence?
    var remindAt: Date?
    var assignees: [String] = []
    var subtasks: [Subtask] = []

    var isEmpty: Bool { title.allSatisfy(\.isWhitespace) && body.allSatisfy(\.isWhitespace) }
    /// Set by hand to something only a task has.
    var hasTaskDetails: Bool {
        priority != .none || due != nil || recurrence != nil || remindAt != nil || !assignees.isEmpty || !subtasks.isEmpty
    }
}

struct SyncInfo: Hashable {
    enum Status: Hashable {
        case off, waitingForApproval, connecting, current
        case offline(reason: String)
        /// Only pairing again helps.
        case lost(reason: String)
        /// Unusually many entries are missing here; shall that go to the other devices?
        case askAboutLoss(gone: Int, total: Int)
    }

    var status = Status.off
    var lastSync: Date?
    var devices: [Device] = []
    var direct: Bool?
    var pending = 0
    var saveError: String?

    var isPaired: Bool { status != .off }
}

struct Device: Identifiable, Hashable {
    let id: String
    let name: String
    let seen: Date?
    let waiting: Bool
    let isThis: Bool
}

func daysUntil(_ date: Date) -> Int {
    let calendar = Calendar.current
    return calendar.dateComponents([.day], from: calendar.startOfDay(for: .now), to: calendar.startOfDay(for: date)).day ?? 0
}

/// "heute", "morgen", "3 T. überfällig", "Fr., 11. Dez."
func dueLabel(_ date: Date) -> String {
    switch daysUntil(date) {
    case 0: String(localized: "heute")
    case 1: String(localized: "morgen")
    case -1: String(localized: "gestern")
    case let d where d < 0: String(localized: "\(-d) T. überfällig")
    case let d where d < 7: date.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated))
    default: date.formatted(.dateTime.day().month(.abbreviated))
    }
}
