import SwiftUI

/// One entry as a row: check circle, title, the beginning of its text and a line with what matters about it.
struct EntryRow: View {
    @Environment(PalaceStore.self) private var store
    @Environment(Navigator.self) private var navigator: Navigator?
    @Environment(\.dynamicTypeSize) private var typeSize
    let entry: Entry
    var showsTopic = true

    var body: some View {
        let done = entry.done || store.completing.contains(entry.id)
        NavigationLink(value: Route.entry(entry.id)) {
            HStack(alignment: .top, spacing: 12) {
                EntryMark(isTask: entry.isTask, done: done, urgent: entry.priority == .urgent) { store.tick(entry.id) }
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(verbatim: entry.title)
                            .font(.ui(.body, weight: .medium))
                            .textRenderer(StrikeOut(progress: done ? 1 : 0))
                            .foregroundStyle(done ? .inkFaint : .ink)
                            .lineLimit(typeSize.isAccessibilitySize ? 4 : 2)
                            .accessibilityLabel(Text(verbatim: entry.title))
                        Spacer(minLength: 0)
                        if entry.pinned {
                            Image(systemName: "pin.fill")
                                .font(.system(.caption))
                                .foregroundStyle(.inkFaint)
                                .accessibilityLabel("Angepinnt")
                        }
                        if entry.isOpenTask && entry.priority != .none { PriorityMark(priority: entry.priority) }
                    }
                    if let text = entry.firstLine {
                        Text(verbatim: text)
                            .font(.ui(.subheadline))
                            .foregroundStyle(.inkMuted)
                            .lineLimit(1)
                    }
                    EntryMeta(entry: entry, topic: showsTopic ? store.topic(entry.topicID) : nil)
                }
                .opacity(done && !entry.done ? 0.7 : 1)
            }
            .padding(.vertical, 5)
            .animation(.easeInOut(duration: 0.45), value: done)
        }
        .navigationLinkIndicatorVisibility(.hidden)
        .canvasRow()
        .swipeActions(edge: .leading) {
            if entry.isTask {
                Button(entry.done ? "Wieder öffnen" : "Erledigt", systemImage: entry.done ? "arrow.uturn.backward" : "checkmark") {
                    store.tick(entry.id)
                }
                .tint(.success)
            }
        }
        .swipeActions(edge: .trailing) {
            Button("Löschen", systemImage: "trash", role: .destructive) { store.delete(entry.id) }
            Button("Archivieren", systemImage: "archivebox") { store.setArchived(entry.id, true) }
                .tint(.indigo)
        }
        .contextMenu {
            if let navigator {
                Button("Öffnen", systemImage: "arrow.up.forward.app") { navigator.path.append(.entry(entry.id)) }
            }
            if entry.isTask {
                Button(entry.done ? "Wieder öffnen" : "Erledigen", systemImage: entry.done ? "arrow.uturn.backward" : "checkmark.circle") {
                    store.tick(entry.id)
                }
            }
            EntryActions(id: entry.id, pinned: entry.pinned)
        } preview: {
            // drawn outside the page, so it brings along everything it needs
            EntryPreview(entry: entry, topic: store.topic(entry.topicID), people: store.people)
                .paper()
        }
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
    var noneIcon = "tray"
    /// Left out together with its subtopics: a topic cannot move into itself.
    var excluded: Topic.ID?
    let choose: (Topic.ID?) -> Void

    private var topics: [Topic] {
        store.topics.filter { topic in !topic.archived && excluded.map { !store.isInside(topic, $0) } ?? true }
    }

    var body: some View {
        Button { choose(nil) } label: { Label { Text(none) } icon: { Image(systemName: noneIcon) } }
        Divider()
        ForEach(topics) { topic in
            Button { choose(topic.id) } label: {
                Label { Text(verbatim: topic.path) } icon: { IconLibrary.image(topic.icon) }
            }
        }
    }
}

/// A check circle for tasks, a light bulb for thoughts.
struct EntryMark: View {
    let isTask: Bool
    let done: Bool
    let urgent: Bool
    let toggle: () -> Void
    @ScaledMetric(relativeTo: .body) private var size = 24

    var body: some View {
        ZStack {
            if isTask {
                Button(action: toggle) {
                    CheckBox(done: done, urgent: urgent, size: size * 0.92)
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
                Image(systemName: "lightbulb")
                    .font(.system(size: size * 0.72))
                    .foregroundStyle(.inkFaint)
                    .accessibilityLabel("Gedanke")
            }
        }
        .frame(width: size, height: size)
        .alignmentGuide(.firstTextBaseline) { [size] in $0[VerticalAlignment.center] + size * 0.26 }
    }
}

struct EntryMeta: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let entry: Entry
    let topic: Topic?

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 11))
        layout {
            switch entry.draft {
            case .waiting(let reason) where !reason.isEmpty:
                Fact(icon: "clock", text: Text("Wartet auf die KI"))
            case .working, .waiting:
                HStack(spacing: 6) {
                    WorkingDots()
                    Text("Wird ausformuliert")
                }
            case .proposed:
                Fact(icon: "pencil.and.list.clipboard", text: Text("Vorschlag prüfen")).foregroundStyle(.ink)
            case .none:
                if let due = entry.due, !entry.done { DueFact(due: due) }
                if let topic {
                    Label { Text(verbatim: topic.name) } icon: { TopicIcon(name: topic.icon, size: 14) }
                        .labelStyle(TightLabel())
                        .layoutPriority(-1)
                }
                if !entry.subtasks.isEmpty {
                    Progress(done: entry.subtasksDone, total: entry.subtasks.count)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("\(entry.subtasksDone) von \(entry.subtasks.count) Unteraufgaben erledigt")
                }
                if !entry.assignees.isEmpty {
                    HStack(spacing: 4) {
                        ForEach(entry.assignees, id: \.self) { PersonTag(code: $0) }
                    }
                    .fixedSize()
                }
                if let recurrence = entry.recurrence {
                    Image(systemName: "repeat").accessibilityLabel(Text(recurrence.label))
                }
                if entry.resources.contains(where: { $0.size != nil }) {
                    Image(systemName: "paperclip").accessibilityLabel("Mit Datei")
                }
                if !entry.versions.isEmpty {
                    Image(systemName: "arrow.triangle.branch")
                        .foregroundStyle(.danger)
                        .accessibilityLabel("Zwei Fassungen")
                }
            }
        }
        .font(.ui(.footnote))
        .imageScale(.small)
        .foregroundStyle(.inkMuted)
        .lineLimit(1)
    }
}

private struct Fact: View {
    let icon: String
    let text: Text

    var body: some View {
        Label { text } icon: { Image(systemName: icon) }
            .labelStyle(TightLabel())
    }
}

/// Red when it is too late, in ink when it is up today.
private struct DueFact: View {
    let due: Date

    var body: some View {
        let days = daysUntil(due)
        Text(verbatim: dueLabel(due))
            .font(.mono(.caption, weight: days <= 0 ? .medium : .regular))
            .foregroundStyle(days < 0 ? .danger : days == 0 ? .ink : .inkMuted)
            .fixedSize()
    }
}

/// A slim line and "3/8", as on the PC.
private struct Progress: View {
    let done: Int
    let total: Int

    var body: some View {
        HStack(spacing: 6) {
            Capsule()
                .fill(Color.line)
                .frame(width: 26, height: 3)
                .overlay(alignment: .leading) {
                    Capsule().fill(Color.ink).frame(width: 26 * Double(done) / Double(max(total, 1)))
                }
            Text(verbatim: "\(done)/\(total)").font(.mono(.caption))
        }
        .fixedSize()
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

extension Entry {
    /// What a list shows below the title.
    var firstLine: String? {
        let text = body.split(whereSeparator: \.isNewline).first.map(String.init) ?? bullets.first
        return text.flatMap { $0.isEmpty || $0 == title ? nil : $0 }
    }
}
