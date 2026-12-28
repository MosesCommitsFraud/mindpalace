import SwiftUI

struct TopicDraft: Identifiable {
    let id = UUID()
    /// nil = a new topic
    var topicID: Topic.ID?
    var name = ""
    var icon = "folder"
    var parentID: Topic.ID?

    init(parentID: Topic.ID? = nil) {
        self.parentID = parentID
    }

    init(_ topic: Topic) {
        (topicID, name, icon, parentID) = (topic.id, topic.name, topic.icon, topic.parentID)
    }
}

struct TopicEditor: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State var draft: TopicDraft
    @FocusState private var naming: Bool

    private var name: String { draft.name.trimmingCharacters(in: .whitespaces) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $draft.name)
                        .focused($naming)
                    Menu {
                        TopicChoices(none: "Oberste Ebene", excluded: draft.topicID) { draft.parentID = $0 }
                    } label: {
                        LabeledContent("Liegt in") {
                            Text(draft.parentID == nil ? String(localized: "Oberste Ebene") : store.path(draft.parentID))
                        }
                    }
                }
                .plateRow()
                Section {
                    IconGrid(selection: $draft.icon)
                        .plateRow()
                } header: {
                    GroupHeader(title: "Symbol")
                }
            }
            .scrollContentBackground(.hidden)
            .background(Color.canvas)
            .navigationTitle(draft.topicID == nil ? "Neues Thema" : "Thema bearbeiten")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "checkmark", action: save)
                        .disabled(name.isEmpty)
                }
            }
        }
        .font(.ui(.body))
        .onAppear { naming = draft.topicID == nil }
    }

    private func save() {
        if let id = draft.topicID {
            store.updateTopic(id, name: name, icon: draft.icon, parent: draft.parentID)
        } else {
            store.addTopic(name: name, icon: draft.icon, parent: draft.parentID)
        }
        dismiss()
    }
}

private struct IconGrid: View {
    @Binding var selection: String

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 44))], spacing: 6) {
            ForEach(topicIconNames, id: \.self) { name in
                Button { selection = name } label: {
                    TopicIcon(name: name)
                        .foregroundStyle(name == selection ? .onInk : .ink)
                        .frame(width: 44, height: 44)
                        .background(name == selection ? Color.ink : .clear, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: name))
                .accessibilityAddTraits(name == selection ? .isSelected : [])
            }
        }
        .padding(.vertical, 4)
    }
}
