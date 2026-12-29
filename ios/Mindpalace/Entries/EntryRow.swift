import SwiftUI

/// One entry as a row: check box, title and a line with what matters about it.
struct EntryRow: View {
    @Environment(PalaceStore.self) private var store
    let entry: Entry
    var showsTopic = true

    var body: some View {
        NavigationLink(value: Route.entry(entry.id)) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                EntryMark(isTask: entry.isTask, done: entry.done, urgent: entry.priority == .urgent) {
                    store.toggleDone(entry.id)
                }
                VStack(alignment: .leading, spacing: 5) {
                    Text(entry.title)
                        .font(.ui(.body, weight: .medium))
                        .foregroundStyle(entry.done ? .inkFaint : .ink)
                        .strikethrough(entry.done, color: .inkFaint)
                        .lineLimit(3)
                    EntryMeta(entry: entry, topic: showsTopic ? store.topic(entry.topicID) : nil)
                }
                Spacer(minLength: 0)
                if entry.isOpenTask && entry.priority != .none {
                    PriorityMark(priority: entry.priority)
                }
            }
            .padding(.vertical, 4)
        }
        .navigationLinkIndicatorVisibility(.hidden)
        .plateRow()
        .swipeActions(edge: .leading) {
            if entry.isTask {
                Button(entry.done ? "Wieder öffnen" : "Erledigt", systemImage: entry.done ? "arrow.uturn.left" : "checkmark") {
                    store.toggleDone(entry.id)
                }
                .tint(.success)
            }
        }
        .swipeActions(edge: .trailing) {
            Button("Löschen", systemImage: "trash", role: .destructive) { store.delete(entry.id) }
            Button("Archivieren", systemImage: "archivebox") { store.setArchived(entry.id, true) }
                .tint(.inkMuted)
        }
        .contextMenu { EntryActions(id: entry.id, pinned: entry.pinned) }
    }
}

struct EntryActions: View {
    @Environment(PalaceStore.self) private var store
    let id: Entry.ID
    let pinned: Bool

    var body: some View {
        Button(pinned ? "Lösen" : "Anpinnen", systemImage: pinned ? "pin.slash" : "pin") { store.setPinned(id, !pinned) }
        Menu("Verschieben", systemImage: "folder") {
            TopicChoices { store.move(id, to: $0) }
        }
        Button("Archivieren", systemImage: "archivebox") { store.setArchived(id, true) }
        Button("Löschen", systemImage: "trash", role: .destructive) { store.delete(id) }
    }
}

/// Every topic as a menu item with its full path.
struct TopicChoices: View {
    @Environment(PalaceStore.self) private var store
    /// What choosing no topic means here.
    var none: LocalizedStringResource = "Unsortiert"
    /// Left out together with its subtopics: a topic cannot move into itself.
    var excluded: Topic.ID?
    let choose: (Topic.ID?) -> Void

    private var topics: [Topic] {
        store.topics.filter { topic in !topic.archived && excluded.map { !store.isInside(topic, $0) } ?? true }
    }

    var body: some View {
        Button { choose(nil) } label: { Text(none) }
        ForEach(topics) { topic in
            Button { choose(topic.id) } label: {
                Label { Text(verbatim: topic.path) } icon: { IconLibrary.image(topic.icon) }
            }
        }
    }
}

/// A check box for tasks, a small dot for thoughts.
struct EntryMark: View {
    let isTask: Bool
    let done: Bool
    let urgent: Bool
    let toggle: () -> Void
    @ScaledMetric(relativeTo: .body) private var size = 21

    var body: some View {
        ZStack {
            if isTask {
                Button(action: toggle) {
                    RoundedRectangle(cornerRadius: 6)
                        .strokeBorder(done ? .clear : urgent ? .danger : .inkFaint, lineWidth: 1.5)
                        .background(done ? Color.ink : .clear, in: .rect(cornerRadius: 6))
                        .overlay {
                            if done {
                                Image(systemName: "checkmark")
                                    .font(.system(size: size * 0.55, weight: .bold))
                                    .foregroundStyle(.onInk)
                            }
                        }
                        .frame(width: size, height: size)
                        .padding(10)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .padding(-10)
                .accessibilityLabel(done ? "Erledigt" : "Offen")
                .accessibilityHint("Ändert den Status")
                .sensoryFeedback(.success, trigger: done) { _, new in new }
            } else {
                RoundedRectangle(cornerRadius: 2)
                    .fill(.inkFaint)
                    .frame(width: 6, height: 6)
                    .accessibilityLabel("Gedanke")
            }
        }
        .frame(width: size, height: size)
        .alignmentGuide(.firstTextBaseline) { [size] in $0[VerticalAlignment.center] + size * 0.28 }
    }
}

struct EntryMeta: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let entry: Entry
    let topic: Topic?

    private var overdue: Bool {
        entry.isOpenTask && entry.due.map { daysUntil($0) < 0 } == true
    }

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 10))
        layout {
            switch entry.draft {
            case .working:
                HStack(spacing: 6) {
                    WorkingDots()
                    Text("Wird ausformuliert")
                }
            case .waiting:
                Label("Wartet auf die KI", systemImage: "clock")
                    .labelStyle(TightLabel())
            case .proposed:
                Label("Vorschlag prüfen", systemImage: "pencil.line")
                    .labelStyle(TightLabel())
                    .foregroundStyle(.ink)
            case .none:
                if let topic {
                    Label { Text(topic.name) } icon: { TopicIcon(name: topic.icon, size: 14) }
                        .labelStyle(TightLabel())
                        .layoutPriority(-1)
                }
                if let due = entry.due, !entry.done {
                    Text(dueLabel(due))
                        .font(.mono(.caption))
                        .foregroundStyle(overdue ? .danger : .inkMuted)
                }
                if let recurrence = entry.recurrence {
                    Image(systemName: "repeat")
                        .imageScale(.small)
                        .accessibilityLabel(Text(recurrence.label))
                }
                if !entry.versions.isEmpty {
                    Image(systemName: "arrow.triangle.branch")
                        .imageScale(.small)
                        .foregroundStyle(.danger)
                        .accessibilityLabel("Zwei Fassungen")
                }
                if entry.resources.contains(where: { $0.size != nil }) {
                    Image(systemName: "paperclip")
                        .imageScale(.small)
                        .accessibilityLabel("Mit Datei")
                }
                if !entry.subtasks.isEmpty {
                    Text(verbatim: "\(entry.subtasksDone)/\(entry.subtasks.count)")
                        .font(.mono(.caption))
                        .accessibilityLabel("\(entry.subtasksDone) von \(entry.subtasks.count) Unteraufgaben erledigt")
                }
                if !entry.assignees.isEmpty {
                    Text(entry.assignees.joined(separator: " "))
                        .font(.mono(.caption))
                }
            }
        }
        .font(.ui(.footnote))
        .foregroundStyle(.inkMuted)
        .lineLimit(1)
    }
}

struct TightLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.icon
            configuration.title
        }
    }
}
