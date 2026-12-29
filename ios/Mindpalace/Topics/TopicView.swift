import SwiftUI

/// Inside a topic: how it stands, its subtopics as cards and its entries. nil shows what has no topic yet.
struct TopicView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Topic.ID?
    @State private var filter: EntryFilter?
    @State private var editing: TopicDraft?
    @State private var capturing = false

    var body: some View {
        let topic = store.topic(id)
        let figures = (id == nil ? store.unsorted : topic)?.figures ?? .init()
        let groups = store.groups(in: id, filter)
        let children = id == nil ? [] : store.children(id)
        List {
            Section {
                TopicHeader(figures: figures, filter: $filter)
                    .glassPadding()
                    .bareRow()
            }
            .glassSection()
            if filter == nil {
                if let summary = topic?.summary {
                    TopicSummaryCard(text: summary, at: topic?.summaryAt)
                }
                if !children.isEmpty {
                    Section {
                        TopicGrid(topics: children) { editing = $0 }
                            .glassPadding()
                            .bareRow()
                    } header: {
                        GroupHeader(title: "Unterthemen", count: children.count)
                            .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 20))
                    }
                    .glassSection()
                }
            }
            if groups.isEmpty {
                if filter != nil {
                    EmptyPlace(icon: "line.3.horizontal.decrease", title: "Nichts dabei", text: "Für diesen Filter gibt es hier keine Einträge.")
                        .bareRow()
                } else if children.isEmpty {
                    EmptyPlace(icon: "tray", title: "Keine Einträge", text: "Was du hier erfasst, landet direkt in diesem Thema.") {
                        Button("Erfassen") { capturing = true }
                            .buttonStyle(PlateButton(filled: true))
                    }
                    .bareRow()
                }
            }
            ForEach(groups) { group in
                Section {
                    // a filter also shows entries of subtopics, so the row says where they lie
                    ForEach(group.entries) { EntryRow(entry: $0, showsTopic: filter != nil && $0.topicID != id) }
                } header: {
                    GroupHeader(title: group.label, color: group.id == .overdue ? .danger : .inkMuted, count: group.entries.count)
                    .listRowInsets(EdgeInsets(top: 0, leading: 4, bottom: 6, trailing: 4))
                }
            }
        }
        .palaceList()
        .contentMargins(.top, 0, for: .scrollContent)
        .animation(.default, value: filter)
        .navigationTitle(topic?.name ?? (id == nil ? String(localized: "Unsortiert") : ""))
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            if let topic {
                ToolbarItem(placement: .principal) {
                    TopicTitle(topic: topic, path: store.topic(topic.parentID)?.path) { editing = TopicDraft(topic) }
                }
            }
            ToolbarItem {
                Button("Hier erfassen", systemImage: "square.and.pencil") { capturing = true }
            }
            if let topic {
                ToolbarItem {
                    TopicMenu(topic: topic) { editing = $0 }
                }
            }
        }
        .onChange(of: id != nil && topic == nil, initial: true) { _, gone in
            if gone { dismiss() }
        }
        .onChange(of: topic?.archived == true) { _, archived in
            if archived { dismiss() }
        }
        .sheet(item: $editing) { TopicEditor(draft: $0) }
        .sheet(isPresented: $capturing) { CaptureView(topicID: id) }
    }
}

private struct TopicMenu: View {
    @Environment(PalaceStore.self) private var store
    let topic: Topic
    let edit: (TopicDraft) -> Void
    @State private var confirming = false
    @State private var summarizing = false

    var body: some View {
        Menu {
            Button("Bearbeiten", systemImage: "pencil") { edit(TopicDraft(topic)) }
            Button("Unterthema anlegen", systemImage: "folder.badge.plus") { edit(TopicDraft(parentID: topic.id)) }
            if store.aiReady {
                Button(topic.summary == nil ? "Zusammenfassen" : "Neu zusammenfassen", systemImage: "text.line.3.summary") {
                    summarizing = true
                    Task {
                        await store.summarize(topic.id)
                        summarizing = false
                    }
                }
            }
            Button("Archivieren", systemImage: "archivebox") { store.setTopicArchived(topic.id, true) }
            Button("Löschen", systemImage: "trash", role: .destructive) { confirming = true }
        } label: {
            if summarizing { WorkingDots() } else { Label("Aktionen", systemImage: "ellipsis") }
        }
        .modifier(DeleteTopicDialog(topic: topic, isPresented: $confirming))
    }
}

/// Where you are, on glass like the buttons beside it. A tap changes the topic.
private struct TopicTitle: View {
    let topic: Topic
    let path: String?
    let edit: () -> Void

    var body: some View {
        Button(action: edit) {
            HStack(spacing: 9) {
                TopicIcon(name: topic.icon, size: 17)
                VStack(alignment: .leading, spacing: 0) {
                    Text(verbatim: topic.name)
                        .font(.ui(.subheadline, weight: .semibold))
                    if let path {
                        Text(verbatim: path)
                            .font(.ui(.caption2))
                            .foregroundStyle(.inkMuted)
                            .truncationMode(.head)
                    }
                }
                .lineLimit(1)
            }
            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
            .padding(.horizontal, 16)
            .frame(minHeight: 44)
            .contentShape(.capsule)
            .glass()
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .accessibilityHint("Bearbeiten")
    }
}

/// Four figures that are also the filters of the page.
private struct TopicHeader: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let figures: Topic.Figures
    @Binding var filter: EntryFilter?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            LazyVGrid(columns: Array(repeating: GridItem(spacing: 8), count: typeSize.isAccessibilitySize ? 2 : 4), spacing: 8) {
                FigureTile(label: "Offen", count: figures.open, color: .ink, filter: .open, selection: $filter)
                FigureTile(label: "Überfällig", count: figures.overdue, color: figures.overdue > 0 ? .danger : .ink, filter: .overdue, selection: $filter)
                FigureTile(label: "Bald", count: figures.soon, color: .ink, filter: .soon, selection: $filter)
                FigureTile(label: "Gedanken", count: figures.thoughts, color: .ink, filter: .thoughts, selection: $filter)
            }
        }
    }
}

private struct FigureTile: View {
    let label: LocalizedStringResource
    let count: Int
    let color: Color
    let filter: EntryFilter
    @Binding var selection: EntryFilter?

    private var selected: Bool { selection == filter }

    var body: some View {
        Button { selection = selected ? nil : filter } label: {
            VStack(alignment: .leading, spacing: 4) {
                Text(count, format: .number)
                    .font(.mono(.title3, weight: .medium))
                    .foregroundStyle(selected ? .onInk : count == 0 ? .inkFaint : color)
                Text(label)
                    .font(.ui(.caption, weight: .medium))
                    .foregroundStyle(selected ? .onInk : .inkMuted)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(12)
            .contentShape(.rect(cornerRadius: 18))
            .glass(.rect(cornerRadius: 18), filled: selected)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityHint(selected ? "Zeigt wieder alles" : "Zeigt nur diese Einträge")
    }
}

private struct TopicSummaryCard: View {
    let text: String
    let at: Date?

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 8) {
                Text(text)
                    .font(.ui(.subheadline))
                    .textSelection(.enabled)
                if let at {
                    Text(at, format: .relative(presentation: .named))
                        .font(.ui(.caption))
                        .foregroundStyle(.inkFaint)
                }
            }
            .padding(.vertical, 4)
            .plateRow()
        } header: {
            GroupHeader(title: "Zusammenfassung")
        }
    }
}
