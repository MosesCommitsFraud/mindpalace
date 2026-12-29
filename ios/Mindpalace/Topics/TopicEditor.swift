import SwiftUI

struct TopicDraft: Identifiable {
    let id = UUID()
    /// nil = a new topic
    var topicID: Topic.ID?
    var name = ""
    var icon: String?
    var parentID: Topic.ID?
    /// Who gets new tasks in this topic.
    var assignee: Person.ID?

    init(parentID: Topic.ID? = nil) {
        self.parentID = parentID
    }

    init(_ topic: Topic) {
        (topicID, name, icon, parentID, assignee) = (topic.id, topic.name, topic.icon, topic.parentID, topic.defaultAssignee)
    }
}

struct TopicEditor: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State var draft: TopicDraft
    @State private var iconQuery = ""
    @FocusState private var naming: Bool

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $draft.name)
                        .focused($naming)
                    Menu {
                        TopicChoices(none: "Oberste Ebene", excluded: draft.topicID) { draft.parentID = $0 }
                    } label: {
                        PropertyRow(label: "Liegt in", value: store.topic(draft.parentID)?.path ?? String(localized: "Oberste Ebene"))
                    }
                    if !store.people.isEmpty {
                        Picker(selection: $draft.assignee) {
                            Text("Niemand").tag(Person.ID?.none)
                            ForEach(store.people) { Text(verbatim: $0.name.isEmpty ? $0.id : $0.name).tag(Person.ID?.some($0.id)) }
                        } label: {
                            Text("Neue Aufgaben gehen an").foregroundStyle(.inkMuted)
                        }
                    }
                }
                .plateRow()
                Section {
                    TextField("Symbol suchen, z. B. „Haus“", text: $iconQuery)
                        .autocorrectionDisabled()
                    IconGrid(names: icons, selection: $draft.icon)
                } header: {
                    GroupHeader(title: "Symbol")
                }
                .plateRow()
            }
            .scrollContentBackground(.hidden)
            .background { Backdrop() }
            .navigationTitle(draft.topicID == nil ? "Neues Thema" : "Thema bearbeiten")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "checkmark") {
                        if store.save(draft) { dismiss() }
                    }
                    .disabled(draft.name.allSatisfy(\.isWhitespace))
                }
            }
        }
        .paper()
        .onAppear { naming = draft.topicID == nil }
    }

    private var icons: [String] {
        guard iconQuery.allSatisfy(\.isWhitespace) else { return Array(IconLibrary.tidied(store.findIcons(iconQuery).filter(IconLibrary.has)).prefix(60)) }
        // the current one stays visible even if it is a rare one
        let current = draft.icon.map { icon in IconLibrary.suggestions.contains { IconLibrary.same($0, icon) } ? [] : [icon] } ?? []
        return current + IconLibrary.suggestions
    }
}

private struct IconGrid: View {
    let names: [String]
    @Binding var selection: String?

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 44))], spacing: 6) {
            ForEach(names, id: \.self) { name in
                let selected = IconLibrary.same(name, selection ?? IconLibrary.fallback)
                Button { selection = name } label: {
                    TopicIcon(name: name)
                        .foregroundStyle(selected ? .onInk : .ink)
                        .frame(width: 44, height: 44)
                        .background(selected ? Color.ink : .clear, in: .rect(cornerRadius: 12))
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: name))
                .accessibilityAddTraits(selected ? .isSelected : [])
            }
        }
        .padding(.vertical, 4)
    }
}
