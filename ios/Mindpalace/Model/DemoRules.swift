import Foundation

// Stand-ins for rules that live in `crates/palace` (filters, order, tree, dates). Only for the click-through version:
// they are deleted when the Rust core is connected, so nothing here should grow.

extension PalaceStore {
    var live: [Entry] { entries.filter { !$0.archived } }

    func matches(_ e: Entry, _ filter: EntryFilter) -> Bool {
        switch filter {
        case .open: !e.done
        case .urgent: e.isOpenTask && e.priority == .urgent
        case .soon: e.isOpenTask && e.due.map { (0...7).contains(daysUntil($0)) } == true
        case .overdue: e.isOpenTask && e.due.map { daysUntil($0) < 0 } == true
        case .thoughts: !e.isTask
        case .done: e.done
        }
    }

    func count(_ filter: EntryFilter) -> Int {
        live.count { matches($0, filter) }
    }

    func groups(_ filter: EntryFilter) -> [EntryGroup] {
        let list = sorted(live.filter { matches($0, filter) })
        guard filter == .open else { return list.isEmpty ? [] : [EntryGroup(id: .all, entries: list)] }
        let buckets = Dictionary(grouping: list) { e -> EntryGroup.ID in
            // a note just written stays in sight until it is sorted or has been there for a while
            if e.draft != .none || (e.topicID == nil && e.createdAt.timeIntervalSinceNow > -600) { return .fresh }
            if e.pinned { return .pinned }
            guard e.isTask else { return .thoughts }
            guard let due = e.due else { return .undated }
            let days = daysUntil(due)
            return days < 0 ? .overdue : days < 2 ? .soon : .later
        }
        let order: [EntryGroup.ID] = [.fresh, .pinned, .overdue, .soon, .later, .undated, .thoughts]
        return order.compactMap { id in buckets[id].map { EntryGroup(id: id, entries: $0) } }
    }

    func sorted(_ list: [Entry]) -> [Entry] {
        list.sorted { a, b in
            if a.done != b.done { return !a.done }
            if a.isTask != b.isTask { return a.isTask }
            if a.priority != b.priority { return a.priority.rawValue > b.priority.rawValue }
            if a.due != b.due { return (a.due ?? .distantFuture) < (b.due ?? .distantFuture) }
            return a.createdAt > b.createdAt
        }
    }

    func search(_ query: String) -> [Entry] {
        let words = query.split(separator: " ")
        return sorted(live.filter { e in
            let text = [e.title, e.body, path(e.topicID), e.bullets.joined(separator: " ")].joined(separator: " ")
            return words.allSatisfy { text.localizedStandardContains($0) }
        })
    }

    // MARK: Topics

    func topic(_ id: Topic.ID?) -> Topic? {
        topics.first { $0.id == id }
    }

    func children(_ id: Topic.ID?) -> [Topic] {
        topics.filter { $0.parentID == id }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    func subtree(_ id: Topic.ID) -> Set<Topic.ID> {
        children(id).reduce(into: [id]) { $0.formUnion(subtree($1.id)) }
    }

    func path(_ id: Topic.ID?) -> String {
        var names: [String] = []
        var current = topic(id)
        while let t = current {
            names.insert(t.name, at: 0)
            current = topic(t.parentID)
        }
        return names.joined(separator: " › ")
    }

    func openTasks(in id: Topic.ID) -> Int {
        let ids = subtree(id)
        return live.count { $0.isOpenTask && $0.topicID.map(ids.contains) == true }
    }

    func rows(expanded: Set<Topic.ID>, parent: Topic.ID? = nil, depth: Int = 0) -> [TopicRow] {
        children(parent).flatMap { t -> [TopicRow] in
            let row = TopicRow(topic: t, depth: depth, hasChildren: !children(t.id).isEmpty, openTasks: openTasks(in: t.id))
            return [row] + (expanded.contains(t.id) ? rows(expanded: expanded, parent: t.id, depth: depth + 1) : [])
        }
    }

    func entries(in id: Topic.ID?) -> [Entry] {
        sorted(live.filter { $0.topicID == id })
    }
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
