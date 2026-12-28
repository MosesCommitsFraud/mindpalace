import Foundation
import PalaceCore

// Between the Rust core's records and the app's own types. Dates are "YYYY-MM-DD" or milliseconds over there.

enum Day {
    static func date(_ text: String?) -> Date? {
        guard let parts = text?.split(separator: "-").compactMap({ Int($0) }), parts.count == 3 else { return nil }
        return calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2]))
    }

    static func text(_ date: Date?) -> String? {
        guard let date else { return nil }
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    private static var calendar: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = .current
        return c
    }
}

extension Date {
    init(ms: Int64) {
        self.init(timeIntervalSince1970: Double(ms) / 1000)
    }

    var ms: Int64 { Int64((timeIntervalSince1970 * 1000).rounded()) }
}

extension Entry {
    init(_ e: PalaceCore.EntryView) {
        id = e.id
        kind = e.isTask ? .task : .thought
        title = e.title
        body = e.body
        bullets = e.bullets
        topicID = e.topicId
        due = Day.date(e.due)
        priority = Priority(rawValue: Int(e.priority)) ?? .none
        done = e.done
        subtasks = e.subtasks.map { Subtask(id: $0.id, text: $0.text, done: $0.done) }
        assignees = e.assignees
        pinned = e.pinned
        archived = e.archived
        inArchive = e.inArchive
        recurrence = e.repeat.map(Recurrence.init)
        remindAt = e.remindAt.map(Date.init(ms:))
        original = e.original
        createdAt = Date(ms: e.createdAt)
        links = e.links
        resources = e.resources.map { Resource(id: $0.id, name: $0.name, url: $0.url.flatMap(URL.init(string:)), device: $0.device) }
        versions = e.versions.map { TextVersion(id: $0.id, text: $0.text, at: Date(ms: $0.at)) }
        draft = switch e.draft {
        case .none: .none
        case .working: .working
        case .waiting(let reason): .waiting(reason: reason)
        case .proposed(let more): .proposed(more: Int(more))
        }
    }
}

extension PalaceCore.EntryView {
    /// This entry with the user's edits. Whatever is unchanged keeps its exact old value, so that the core sees
    /// only real differences.
    func edited(_ e: Entry) -> Self {
        let old = Entry(self)
        var new = self
        if e.kind != old.kind { new.isTask = e.isTask }
        new.title = e.title
        new.body = e.body
        new.bullets = e.bullets
        new.topicId = e.topicID
        if e.due != old.due { new.due = Day.text(e.due) }
        new.priority = UInt8(e.priority.rawValue)
        new.subtasks = e.subtasks.map { SubtaskView(id: $0.id, text: $0.text, done: $0.done) }
        new.assignees = e.assignees
        if e.recurrence != old.recurrence { new.repeat = e.recurrence.map(RepeatRule.init) }
        if e.remindAt != old.remindAt { new.remindAt = e.remindAt?.ms }
        return new
    }
}

extension Recurrence {
    init(_ r: RepeatRule) {
        self.init(kind: r.kind, interval: Int(r.interval ?? 1))
    }
}

extension RepeatRule {
    init(_ r: Recurrence) {
        self.init(kind: r.kind, interval: r.interval > 1 ? UInt32(r.interval) : nil)
    }
}

extension Topic {
    init(_ t: PalaceCore.TopicView) {
        id = t.id
        name = t.name
        parentID = t.parentId
        icon = t.icon
        path = t.path
        archived = t.archived
        defaultAssignee = t.defaultAssignee
        summary = t.summary
        summaryAt = t.summaryAt.map(Date.init(ms:))
        figures = Figures(open: Int(t.open), overdue: Int(t.overdue), soon: Int(t.soon), thoughts: Int(t.thoughts))
    }
}

extension Person {
    init(_ p: PersonView) {
        self.init(id: p.code, name: p.name, aliases: p.aliases, isMe: p.me, open: Int(p.open))
    }
}

extension TrashItem {
    init(_ t: PalaceCore.TrashView) {
        self.init(id: t.id, isTopic: t.isTopic, title: t.title, deletedAt: Date(ms: t.deletedAt))
    }
}

extension ChatMessage {
    init(_ m: PalaceCore.ChatView) {
        self.init(id: m.id, fromUser: m.fromUser, text: m.text, citations: m.citations, failed: m.failed)
    }
}

extension EntryFilter {
    init(_ f: ListFilter) {
        self = switch f {
        case .open: .open
        case .urgent: .urgent
        case .soon: .soon
        case .overdue: .overdue
        case .thoughts: .thoughts
        case .done: .done
        }
    }

    var core: ListFilter {
        switch self {
        case .open: .open
        case .urgent: .urgent
        case .soon: .soon
        case .overdue: .overdue
        case .thoughts: .thoughts
        case .done: .done
        }
    }
}

extension EntryGroup.ID {
    init(_ g: ListGroup) {
        self = switch g {
        case .fresh: .fresh
        case .pinned: .pinned
        case .overdue: .overdue
        case .soon: .soon
        case .later: .later
        case .undated: .undated
        case .thoughts: .thoughts
        case .done: .done
        }
    }
}

extension AISettings {
    init(_ s: AiSettings) {
        route = switch s.route {
        case .off: .off
        case .apple: .apple
        case .server: .server
        case .gateway: .gateway
        }
        (address, name, model, gatewayModel, schemaInPrompt) = (s.address, s.name, s.model, s.gatewayModel, s.schemaInPrompt)
    }

    var core: AiSettings {
        let r: AiRoute = switch route {
        case .off: .off
        case .apple: .apple
        case .server: .server
        case .gateway: .gateway
        }
        return AiSettings(route: r, address: address, name: name, model: model, gatewayModel: gatewayModel, schemaInPrompt: schemaInPrompt)
    }
}

extension SyncInfo {
    init(_ s: SyncView) {
        status = switch s.status {
        case .off: .off
        case .waitingForApproval: .waitingForApproval
        case .connecting: .connecting
        case .current: .current
        case .offline(let reason): .offline(reason: reason)
        case .lost(let reason): .lost(reason: reason)
        case .askAboutLoss(let gone, let total): .askAboutLoss(gone: Int(gone), total: Int(total))
        }
        lastSync = s.lastSync > 0 ? Date(ms: s.lastSync) : nil
        devices = s.devices.map { Device(id: $0.id, name: $0.name, seen: $0.seen > 0 ? Date(ms: $0.seen) : nil, waiting: $0.waiting, isThis: $0.this) }
        direct = s.direct
        pending = Int(s.pending)
        saveError = s.saveError
    }
}

extension PalaceCore.Capture {
    init(_ n: Note, useAI: Bool) {
        self.init(
            title: n.title, body: n.body, isTask: n.kind.map { $0 == .task }, topicId: n.topicID,
            priority: n.priority == .none ? nil : UInt8(n.priority.rawValue), due: Day.text(n.due), repeat: n.recurrence.map(RepeatRule.init),
            remindAt: n.remindAt?.ms, assignees: n.assignees, subtasks: n.subtasks.map(\.text), useAi: useAI)
    }
}

/// The text the core wrote for the user.
func message(of error: any Error) -> String {
    if case PalaceError.Message(let text) = error { text } else { error.localizedDescription }
}
