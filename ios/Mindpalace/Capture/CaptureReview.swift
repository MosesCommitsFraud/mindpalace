import SwiftUI

/// After a note was sent: first the AI writes it up, then everything it decided can be changed. Closing the sheet loses
/// nothing, the entry waits in the list.
struct CaptureReview: View {
    private enum Stage { case writing, finished, result }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let id: Entry.ID
    @State private var stage = Stage.writing
    /// Several entries can come out of one note.
    @State private var written: [Entry.ID] = []

    var body: some View {
        let entry = store.entry(id)
        ZStack {
            if stage == .result {
                ReviewResult(id: id, written: written.filter { store.entry($0) != nil })
                    .transition(.identity)
            } else {
                ReviewWaiting(text: entry?.original ?? "", problem: entry?.problem, id: id, isFinished: stage == .finished)
                    // lies above the result and uncovers it
                    .zIndex(1)
                    .transition(.asymmetric(insertion: .identity, removal: .opacity))
            }
        }
        .sensoryFeedback(.success, trigger: stage) { _, new in new == .finished }
        .task(id: entry?.isBeingWritten) {
            guard entry?.isBeingWritten != true else { return stage = .writing }
            // long enough to see that it is done
            withAnimation(.smooth(duration: 0.4)) { stage = .finished }
            guard (try? await Task.sleep(for: .milliseconds(700))) != nil else { return }
            withAnimation(reduceMotion ? .easeInOut(duration: 0.25) : .smooth(duration: 0.55)) { stage = .result }
        }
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

private extension Entry {
    /// Why the AI cannot write it up right now.
    var problem: String? {
        if case .waiting(let reason) = draft, !reason.isEmpty { reason } else { nil }
    }
}

/// The AI at work, or why it cannot.
private struct ReviewWaiting: View {
    @Environment(\.dismiss) private var dismiss
    let text: String
    let problem: String?
    let id: Entry.ID
    let isFinished: Bool

    var body: some View {
        NavigationStack {
            ZStack {
                if let problem {
                    ReviewProblem(text: text, problem: problem, id: id)
                } else {
                    ViewThatFits(in: .vertical) {
                        writing(showsNote: true)
                        writing(showsNote: false)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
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

    private func writing(showsNote: Bool) -> some View {
        VStack(spacing: 10) {
            Spacer(minLength: 16)
            Orb(mood: isFinished ? .done : .thinking, size: 176)
                .scaleEffect(isFinished ? 1.08 : 1)
                .padding(.bottom, 26)
            Text(isFinished ? "Fertig" : "Wird ausformuliert")
                .font(.ui(.title2, weight: .semibold))
                .contentTransition(.opacity)
            if showsNote {
                Text(verbatim: text)
                    .foregroundStyle(.inkMuted)
                    .lineLimit(3)
            }
            Spacer(minLength: 16)
            Text("Du kannst das Fenster schließen. Das Ergebnis wartet dann in deinen Einträgen.")
                .font(.ui(.footnote))
                .foregroundStyle(.inkMuted)
                .opacity(isFinished ? 0 : 1)
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 36)
        .padding(.bottom, 12)
    }
}

private struct ReviewProblem: View {
    @Environment(PalaceStore.self) private var store
    let text: String
    let problem: String
    let id: Entry.ID

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(verbatim: text)
                    .lineLimit(4)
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
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.vertical, 8)
        }
        .scrollBounceBehavior(.basedOnSize)
    }
}

/// What came out, ready to be changed. The check mark keeps it.
private struct ReviewResult: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let id: Entry.ID
    let written: [Entry.ID]
    /// The page rises into its place while the orb makes room; the bar above stays where it is.
    @State private var arrived = false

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
            .offset(y: arrived || reduceMotion ? 0 : 44)
            .palaceList()
            .onAppear { withAnimation(.smooth(duration: 0.6)) { arrived = true } }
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
