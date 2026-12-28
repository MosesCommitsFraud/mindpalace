import SwiftUI

/// Quick capture: the keyboard is open at once, everything except the text is optional.
struct CaptureView: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var note = UserDefaults.standard.string(forKey: "note") ?? ""
    @State private var kind: Entry.Kind?
    @State var topicID: Topic.ID?
    @FocusState private var writing: Bool

    private var isEmpty: Bool { note.allSatisfy(\.isWhitespace) }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 0) {
                TextField("Was geht dir durch den Kopf?", text: $note, axis: .vertical)
                    .font(.ui(.title3))
                    .focused($writing)
                    .frame(maxHeight: .infinity, alignment: .topLeading)
                    .contentShape(.rect)
                    .onTapGesture { writing = true }
                CaptureOptions(kind: $kind, topicID: $topicID, usesAI: store.ai != .off)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 12)
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "arrow.up", action: save)
                        .disabled(isEmpty)
                }
            }
        }
        .font(.ui(.body))
        .presentationDetents([.medium, .large])
        .interactiveDismissDisabled(!isEmpty)
        .onAppear { writing = true }
    }

    private func save() {
        store.capture(note, kind: kind, topic: topicID)
        dismiss()
    }
}

private struct CaptureOptions: View {
    @Environment(PalaceStore.self) private var store
    @Binding var kind: Entry.Kind?
    @Binding var topicID: Topic.ID?
    let usesAI: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Menu {
                    Picker("Art", selection: $kind) {
                        if usesAI { Text("Automatisch").tag(Entry.Kind?.none) }
                        Text("Aufgabe").tag(Entry.Kind?.some(.task))
                        Text("Gedanke").tag(Entry.Kind?.some(.thought))
                    }
                } label: {
                    OptionChip {
                        switch kind {
                        case .task: Label("Aufgabe", systemImage: "checkmark.square")
                        case .thought: Label("Gedanke", systemImage: "lightbulb")
                        case nil where usesAI: Label("Automatisch", systemImage: "sparkles")
                        case nil: Label("Gedanke", systemImage: "lightbulb")
                        }
                    }
                }
                Menu {
                    TopicChoices { topicID = $0 }
                } label: {
                    OptionChip {
                        Label { Text(store.topic(topicID)?.name ?? String(localized: "Thema")) } icon: {
                            TopicIcon(name: store.topic(topicID)?.icon ?? "folder").scaleEffect(0.85)
                        }
                    }
                }
            }
            Text(usesAI ? "Die Notiz ist sofort gesichert. Danach formuliert die KI sie aus." : "Die Notiz ist sofort gesichert, du kannst sie später sortieren.")
                .font(.ui(.footnote))
                .foregroundStyle(.inkMuted)
        }
    }
}

private struct OptionChip<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        content
            .labelStyle(TightLabel())
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(.ink)
            .lineLimit(1)
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color.fill, in: .capsule)
    }
}
