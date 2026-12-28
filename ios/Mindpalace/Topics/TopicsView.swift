import SwiftUI

struct TopicsView: View {
    @Environment(PalaceStore.self) private var store
    @State private var expanded: Set<Topic.ID> = ["team", "kunden"]
    @State private var editing: TopicDraft?

    var body: some View {
        let unsorted = store.entries(in: nil).count
        List {
            if store.topics.isEmpty {
                EmptyPlace(title: "Noch keine Themen", text: "Themen ordnen deine Einträge, auch ineinander verschachtelt. Ohne Thema landet alles unter Unsortiert.") {
                    Button("Thema anlegen") { editing = TopicDraft() }
                        .buttonStyle(PlateButton(filled: true))
                }
                .bareRow()
            } else {
                Section {
                    ForEach(store.rows(expanded: expanded)) { row in
                        TopicTreeRow(row: row, expanded: expanded.contains(row.id)) {
                            withAnimation(.snappy) { expanded.formSymmetricDifference([row.id]) }
                        } edit: {
                            editing = TopicDraft(row.topic)
                        }
                    }
                }
            }
            if unsorted > 0 {
                Section {
                    NavigationLink(value: Route.topic(nil)) {
                        TopicLabel(icon: "inbox", name: String(localized: "Unsortiert"), count: unsorted)
                    }
                    .plateRow()
                }
            }
        }
        .palaceList()
        .navigationTitle("Themen")
        .toolbarTitleDisplayMode(.inlineLarge)
        .toolbar {
            Button("Neues Thema", systemImage: "folder.badge.plus") { editing = TopicDraft() }
        }
        .sheet(item: $editing) { TopicEditor(draft: $0) }
    }
}

private struct TopicTreeRow: View {
    @Environment(PalaceStore.self) private var store
    let row: TopicRow
    let expanded: Bool
    let toggle: () -> Void
    let edit: () -> Void

    var body: some View {
        NavigationLink(value: Route.topic(row.id)) {
            HStack(spacing: 6) {
                ZStack {
                    if row.hasChildren {
                        Button(expanded ? "Zuklappen" : "Aufklappen", systemImage: "chevron.right", action: toggle)
                            .labelStyle(.iconOnly)
                            .buttonStyle(.plain)
                            .font(.system(.caption, weight: .semibold))
                            .foregroundStyle(.inkFaint)
                            .rotationEffect(.degrees(expanded ? 90 : 0))
                            .padding(12)
                            .contentShape(.rect)
                            .padding(-12)
                    }
                }
                .frame(width: 16)
                TopicLabel(icon: row.topic.icon, name: row.topic.name, count: row.openTasks)
            }
            .padding(.leading, CGFloat(row.depth) * 20)
        }
        .navigationLinkIndicatorVisibility(.hidden)
        .plateRow()
        .contextMenu {
            Button("Bearbeiten", systemImage: "pencil", action: edit)
            Button("Löschen", systemImage: "trash", role: .destructive) { store.deleteTopic(row.id) }
        }
    }
}

private struct TopicLabel: View {
    let icon: String
    let name: String
    let count: Int

    var body: some View {
        HStack(spacing: 10) {
            TopicIcon(name: icon)
                .foregroundStyle(.inkMuted)
            Text(name)
            Spacer()
            if count > 0 {
                Text(count, format: .number)
                    .font(.mono(.footnote))
                    .foregroundStyle(.inkMuted)
            }
        }
        .padding(.vertical, 3)
    }
}
