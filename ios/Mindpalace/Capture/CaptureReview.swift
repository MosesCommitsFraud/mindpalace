import SwiftUI

/// After a note was sent: first the AI writes it up, then everything it decided can be changed. Closing the sheet loses
/// nothing, the entry waits in the list.
struct CaptureReview: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Entry.ID
    /// Several entries can come out of one note.
    @State private var written: [Entry.ID] = []

    var body: some View {
        let entry = store.entry(id)
        ZStack {
            switch entry?.draft {
            case .working, .waiting(reason: ""):
                ReviewWaiting(text: entry?.original ?? "", problem: nil, id: id)
            case .waiting(let reason):
                ReviewWaiting(text: entry?.original ?? "", problem: reason, id: id)
            case .proposed, .some(.none), nil:
                ReviewResult(id: id, written: written.filter { store.entry($0) != nil })
            }
        }
        .animation(.snappy, value: entry?.isBeingWritten)
        .sensoryFeedback(.success, trigger: entry?.isBeingWritten) { old, new in old == true && new == false }
        .onChange(of: entry?.draft, initial: true) { _, draft in
            switch draft {
            case .proposed(let added): written = [id] + added
            case .some(.none): if written.isEmpty { written = [id] }
            default: break
            }
        }
        .onChange(of: written.contains { store.entry($0) != nil }) { _, some in
            if !some { dismiss() }
        }
    }
}

/// The note while the AI works on it, or why it cannot.
private struct ReviewWaiting: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let text: String
    let problem: String?
    let id: Entry.ID

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Text(verbatim: text)
                        .foregroundStyle(problem == nil ? .inkMuted : .ink)
                        .lineLimit(4)
                    if let problem {
                        Label { Text(verbatim: problem) } icon: { Image(systemName: "exclamationmark.triangle") }
                            .font(.ui(.subheadline))
                            .foregroundStyle(.danger)
                        HStack(spacing: 8) {
                            Button("Nochmal versuchen") { store.core.workOnNotes() }
                                .buttonStyle(PlateButton(filled: true))
                            Button("Ohne KI bearbeiten") { store.skipAI(id) }
                                .buttonStyle(PlateButton(filled: false))
                        }
                        Text("Schließt du das Fenster, versucht Mindpalace es später von selbst.")
                            .font(.ui(.footnote))
                            .foregroundStyle(.inkMuted)
                    } else {
                        HStack(spacing: 14) {
                            Orb(mood: .thinking, size: 64)
                            VStack(alignment: .leading, spacing: 4) {
                                Text("Wird ausformuliert")
                                    .font(.ui(.body, weight: .semibold))
                                Text("Du kannst das Fenster schließen. Das Ergebnis wartet dann in deinen Einträgen.")
                                    .font(.ui(.footnote))
                                    .foregroundStyle(.inkMuted)
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.vertical, 8)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background { Backdrop() }
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
    }
}

/// What came out, ready to be changed. The check mark keeps it.
private struct ReviewResult: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Entry.ID
    let written: [Entry.ID]

    private var isProposal: Bool {
        if case .proposed = store.entry(id)?.draft { true } else { false }
    }

    var body: some View {
        NavigationStack {
            List {
                if written.count > 1 {
                    Section {
                        ForEach(written, id: \.self) { other in
                            NavigationLink(value: other) { WrittenRow(entry: store[entry: other]) }
                                .swipeActions {
                                    Button("Löschen", systemImage: "trash", role: .destructive) { store.delete(other) }
                                }
                        }
                    } footer: {
                        GroupFooter(text: "Aus deiner Notiz sind mehrere Einträge geworden. Tippe einen an, um ihn zu ändern.")
                    }
                    .plateRow()
                } else if let only = written.first {
                    EntryFields(id: only)
                }
                if let original = store.entry(id)?.original, !original.isEmpty {
                    OriginalNote(text: original)
                }
            }
            .palaceList()
            .contentMargins(.top, 8, for: .scrollContent)
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle(isProposal ? "Vorschlag prüfen" : "Bearbeiten")
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: Entry.ID.self) { WrittenPage(id: $0) }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem {
                    Menu("Aktionen", systemImage: "ellipsis") {
                        if isProposal {
                            Button("Notiz behalten", systemImage: "arrow.uturn.backward") {
                                store.settleProposal(id, accept: false)
                                dismiss()
                            }
                        }
                        Button("Verwerfen", systemImage: "trash", role: .destructive) {
                            if isProposal { store.discardProposal(id) } else { store.delete(id) }
                            dismiss()
                        }
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Übernehmen", systemImage: "checkmark") {
                        Keyboard.close()
                        if isProposal { store.settleProposal(id, accept: true) }
                        dismiss()
                    }
                }
                KeyboardClose()
            }
        }
    }
}

private struct WrittenRow: View {
    @Environment(PalaceStore.self) private var store
    let entry: Entry

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: entry.isTask ? "circle" : "lightbulb")
                .foregroundStyle(.inkFaint)
                .frame(width: 24, height: 24)
                .accessibilityLabel(entry.isTask ? "Aufgabe" : "Gedanke")
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: entry.title)
                    .font(.ui(.body, weight: .medium))
                    .lineLimit(2)
                EntryMeta(entry: settled, topic: store.topic(entry.topicID))
            }
        }
        .padding(.vertical, 5)
    }

    /// Here the facts count, not that they are a proposal.
    private var settled: Entry {
        var entry = entry
        entry.draft = .none
        return entry
    }
}

private struct WrittenPage: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let id: Entry.ID

    var body: some View {
        List { EntryFields(id: id) }
            .palaceList()
            .contentMargins(.top, 0, for: .scrollContent)
            .scrollDismissesKeyboard(.interactively)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { KeyboardClose() }
            .onChange(of: store.entry(id) == nil, initial: true) { _, gone in
                if gone { dismiss() }
            }
    }
}
