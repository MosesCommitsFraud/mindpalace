import Foundation

// What the views draw. The Rust core fills these types (`CoreMapping.swift`); rules about them live there, not here.

struct Entry: Identifiable, Hashable {
    enum Kind: Hashable { case thought, task }

    /// What the AI is doing with a captured note.
    enum Draft: Hashable {
        case none, working
        /// Will be written up as soon as the AI can be reached.
        case waiting(reason: String)
        /// Shows the AI's version; the entries in `added` came out of the same note.
        case proposed(added: [Entry.ID])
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

/// A web address or a file.
struct Resource: Identifiable, Hashable {
    let id: String
    let name: String
    let url: URL?
    /// Set for a file that stays on another device.
    let device: String?
    /// Set for a file that can be opened.
    let size: Int64?
    /// The file lies on this iPhone, otherwise it is fetched first.
    let isHere: Bool
}

/// A file the user has chosen, copied into the app's temporary folder.
struct PickedFile: Identifiable, Hashable {
    let id = UUID()
    let name: String
    let url: URL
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
    /// Without markup.
    let text: String
    /// What to draw of an answer.
    let blocks: [ChatBlock]
    /// The entries an answer rests on; `ChatRun.cite` counts through them from 1.
    let citations: [Entry.ID]
    let failed: Bool
    let at: Date

    /// Written just now, so it may make an entrance.
    var isNew: Bool { abs(at.timeIntervalSinceNow) < 1.5 }
}

struct ChatRun: Hashable {
    let text: String
    var bold = false
    var italic = false
    var code = false
    var link: URL?
    var cite: Int?
}

enum ChatBlock: Hashable {
    case heading([ChatRun])
    case text([ChatRun])
    case item(depth: Int, marker: String, checked: Bool?, runs: [ChatRun])
    case quote([ChatRun])
    case code(String)
    /// The first row is the head.
    case table([[[ChatRun]]])
    case rule

    /// In letters.
    var length: Int {
        func count(_ runs: [ChatRun]) -> Int { runs.reduce(0) { $0 + $1.text.count } }
        return switch self {
        case .heading(let r), .text(let r), .quote(let r), .item(_, _, _, let r): count(r)
        case .code(let text): text.count
        case .table(let rows): rows.reduce(0) { $0 + $1.reduce(0) { $0 + count($1) } }
        case .rule: 0
        }
    }
}

struct ChatInfo: Identifiable, Hashable {
    let id: String
    let title: String
    let updatedAt: Date
}

/// Bytes, on this iPhone and at the gateway.
struct StorageInfo: Hashable {
    struct Server: Hashable {
        let entries: Int64
        let files: Int64
        let limit: Int64
        var used: Int64 { entries + files }
    }

    struct File: Identifiable, Hashable {
        /// The resource.
        let id: String
        let owner: Entry.ID
        let name: String
        let size: Int64
        let isHere: Bool
        let isOnServer: Bool
        /// Deleted there by whoever runs the gateway.
        let isDeletedOnServer: Bool
    }

    var entries: Int64 = 0
    var files: Int64 = 0
    var server: Server?
    var problem: String?
    var list: [File] = []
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

    var icon: String {
        switch self {
        case .open: "tray.full"
        case .urgent: "exclamationmark.triangle"
        case .soon: "calendar"
        case .overdue: "calendar.badge.exclamationmark"
        case .thoughts: "lightbulb"
        case .done: "checkmark.circle"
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
    /// As it is written: the first line is the title, the rest the description.
    var text = ""
    var kind: Entry.Kind?
    var topicID: Topic.ID?
    var priority = Priority.none
    var due: Date?
    var recurrence: Recurrence?
    var remindAt: Date?
    var assignees: [String] = []
    var subtasks: [Subtask] = []
    var files: [PickedFile] = []

    var isEmpty: Bool { text.allSatisfy(\.isWhitespace) && files.isEmpty }
    var title: String { String(text.drop(while: \.isWhitespace).prefix { !$0.isNewline }) }
    var body: String { text.drop(while: \.isWhitespace).drop { !$0.isNewline }.trimmingCharacters(in: .whitespacesAndNewlines) }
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
    /// Why files do not get to the other devices.
    var filesProblem: String?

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

/// "Heute", "Morgen", "3 Tage überfällig", "Fr., 11. Dez.", another year with its number. The order and the
/// abbreviations are those of the user's language and region.
func dueLabel(_ date: Date) -> String {
    let days = daysUntil(date)
    return days < -1 ? String(localized: "\(-days) Tage überfällig") : dayLabel(date)
}

/// The same for days that are simply over.
func dayLabel(_ date: Date) -> String {
    let near = Date.FormatStyle.dateTime.day().month(.abbreviated)
    return switch daysUntil(date) {
    case 0: String(localized: "Heute")
    case 1: String(localized: "Morgen")
    case -1: String(localized: "Gestern")
    case let d where abs(d) < 7: date.formatted(near.weekday(.abbreviated))
    default: date.formatted(Calendar.current.isDate(date, equalTo: .now, toGranularity: .year) ? near : near.year())
    }
}

/// "Heute, 18:00", "Today, 6:00 PM"
func momentLabel(_ date: Date) -> String {
    String(localized: "\(dayLabel(date)), \(date.formatted(date: .omitted, time: .shortened))")
}
