import SwiftUI

/// A topic with its subtopics and entries; nil shows what has no topic yet.
struct TopicView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Topic.ID?
    @State private var editing: TopicDraft?
    @State private var capturing = false
    @State private var confirmingDelete = false

    var body: some View {
        let topic = store.topic(id)
        let entries = store.entries(in: id)
        let children = id == nil ? [] : store.children(id)
        List {
            if let topic, topic.parentID != nil {
                Text(store.path(topic.parentID))
                    .font(.ui(.footnote))
                    .foregroundStyle(.inkMuted)
                    .padding(.horizontal, 16)
                    .bareRow()
            }
            if !children.isEmpty {
                SubtopicSection(topics: children)
            }
            if entries.isEmpty {
                EmptyPlace(title: "Keine Einträge", text: "Was du hier erfasst, landet direkt in diesem Thema.") {
                    Button("Erfassen") { capturing = true }
                        .buttonStyle(PlateButton(filled: true))
                }
                .bareRow()
            } else {
                Section {
                    ForEach(entries) { EntryRow(entry: $0, showsTopic: false) }
                } header: {
                    GroupHeader(title: "Einträge", count: entries.count)
                }
            }
        }
        .palaceList()
        .navigationTitle(topic?.name ?? String(localized: "Unsortiert"))
        .toolbar {
            ToolbarItem {
                Button("Hier erfassen", systemImage: "square.and.pencil") { capturing = true }
            }
            if let topic {
                ToolbarItem {
                    Menu("Aktionen", systemImage: "ellipsis") {
                        Button("Bearbeiten", systemImage: "pencil") { editing = TopicDraft(topic) }
                        Button("Unterthema anlegen", systemImage: "folder.badge.plus") { editing = TopicDraft(parentID: topic.id) }
                        Button("Löschen", systemImage: "trash", role: .destructive) { confirmingDelete = true }
                    }
                    .confirmationDialog("„\(topic.name)“ löschen?", isPresented: $confirmingDelete, titleVisibility: .visible) {
                        Button("Löschen", role: .destructive) { store.deleteTopic(topic.id) }
                    } message: {
                        Text("Unterthemen werden mit gelöscht. Die Einträge kommen in den Papierkorb.")
                    }
                }
            }
        }
        .onChange(of: id != nil && topic == nil, initial: true) { _, gone in
            if gone { dismiss() }
        }
        .sheet(item: $editing) { TopicEditor(draft: $0) }
        .sheet(isPresented: $capturing) { CaptureView(topicID: id) }
    }
}

private struct SubtopicSection: View {
    @Environment(PalaceStore.self) private var store
    let topics: [Topic]

    var body: some View {
        Section {
            ForEach(topics) { topic in
                NavigationLink(value: Route.topic(topic.id)) {
                    HStack(spacing: 10) {
                        TopicIcon(name: topic.icon)
                            .foregroundStyle(.inkMuted)
                        Text(topic.name)
                        Spacer()
                        Text(store.openTasks(in: topic.id), format: .number)
                            .font(.mono(.footnote))
                            .foregroundStyle(.inkMuted)
                    }
                }
                .plateRow()
            }
        } header: {
            GroupHeader(title: "Unterthemen", count: topics.count)
        }
    }
}
