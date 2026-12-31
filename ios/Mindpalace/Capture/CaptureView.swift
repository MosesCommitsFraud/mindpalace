import SwiftUI

/// Quick capture: one piece of glass over the keyboard that holds the words and grows with them. With an AI the words are
/// enough: it finds title, date, priority, steps and topic, and what it made can be changed right away. Without one, the
/// choices are icons in the same field, and only what was chosen is written out.
struct CaptureView: View {
    private enum Stage: Equatable {
        case writing
        case reviewing(Entry.ID)
    }

    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var note: Note
    @State private var stage = Stage.writing
    @State private var dictation = Dictation()

    init(topicID: Topic.ID?) {
        // launch argument for screenshots: -note "Text"
        _note = State(initialValue: Note(text: UserDefaults.standard.string(forKey: "note") ?? "", topicID: topicID))
    }

    var body: some View {
        ZStack {
            switch stage {
            case .writing: NotePage(note: $note, usesAI: store.aiReady, dictation: dictation, send: send)
            case .reviewing(let id): CaptureReview(id: id)
            }
        }
        .paper()
        .presentationDetents([.large])
        .presentationDragIndicator(.hidden)
        .interactiveDismissDisabled(stage == .writing && !note.isEmpty || dictation.isActive)
        .onDisappear {
            PickedFile.tidy()
            dictation.cancel()
        }
    }

    private func send(useAI: Bool) {
        guard let id = store.capture(note, useAI: useAI) else { return }
        if useAI {
            Keyboard.close()
            withAnimation(.snappy) { stage = .reviewing(id) }
        } else {
            dismiss()
        }
    }
}

extension Entry {
    /// The AI has not finished its version yet.
    var isBeingWritten: Bool {
        switch draft {
        case .working, .waiting: true
        case .none, .proposed: false
        }
    }
}

private struct NotePage: View {
    @Environment(PalaceStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Binding var note: Note
    let usesAI: Bool
    let dictation: Dictation
    let send: (_ useAI: Bool) -> Void
    @State private var writing = false
    @FocusState private var step: Subtask.ID?
    @State private var choosingDate: DateChoice?

    private var typing: Bool { writing || step != nil }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                CaptureGreeting(orb: usesAI || dictation.isActive, dictation: dictation)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .contentShape(.rect)
                    .onTapGesture { if typing { Keyboard.close() } else { writing = true } }
                // the words take the room they need, the greeting gets what is left
                composer
                    .padding(.horizontal, typing ? 8 : 16)
                    .padding(.bottom, 8)
                    .layoutPriority(1)
            }
            .animation(.snappy(duration: 0.25), value: typing)
            .background { Backdrop() }
            .navigationTitle("Erfassen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() }
                }
            }
        }
        .onAppear { writing = true }
        .sheet(item: $choosingDate) { DateSheet(choice: $0, note: $note) }
    }

    private var composer: some View {
        VStack(spacing: 4) {
            GrowingScroll {
                CapturePaper(note: $note, usesAI: usesAI, writing: $writing, step: $step, addStep: addStep)
                    .padding(EdgeInsets(top: 14, leading: 16, bottom: 6, trailing: 16))
            }
            if !usesAI {
                CaptureFacts(note: $note, choosingDate: $choosingDate)
                    .padding(.horizontal, 16)
            }
            ZStack {
                if dictation.isActive {
                    DictationBar(dictation: dictation, finish: dictated)
                } else {
                    actions
                }
            }
            .animation(.snappy(duration: 0.25), value: dictation.isActive)
            .padding(.horizontal, 5)
            .padding(.bottom, 5)
        }
        .clipShape(.rect(cornerRadius: 28))
        // behind the controls, not around them: menus opened from inside interactive glass take no taps
        .background { Color.clear.glassEffect(.regular, in: .rect(cornerRadius: 28)) }
    }

    private var actions: some View {
        HStack(spacing: 0) {
            AttachMenu {
                note.files += $0
            } more: {
                if !usesAI { RareChoices(note: $note, choosingDate: $choosingDate, addStep: addStep) }
            } label: {
                RoundIcon(icon: "plus", style: .plain)
            }
            .accessibilityLabel("Hinzufügen")
            if usesAI {
                TopicField(topicID: $note.topicID)
            } else {
                CaptureChoices(note: $note, choosingDate: $choosingDate)
            }
            Spacer(minLength: 0)
            MicButton(dictation: dictation, text: $note.text)
            Button { send(usesAI) } label: { RoundIcon(icon: "arrow.up", style: .filled) }
                .buttonStyle(.plain)
                .keyboardShortcut(.return, modifiers: .command)
                .accessibilityLabel(usesAI ? "Senden" : "Sichern")
                .contextMenu {
                    if usesAI {
                        Button("Ohne KI sichern", systemImage: "tray.and.arrow.down") { send(false) }
                    }
                }
                .modifier(NothingToSend(note.isEmpty))
        }
    }

    private func dictated(_ sends: Bool) {
        Task {
            if await dictation.finish(send: sends, with: store), sends { send(usesAI) }
        }
    }

    private func addStep() {
        let new = Subtask(id: UUID().uuidString, text: "")
        if note.kind == .thought { note.kind = .task }
        note.subtasks.append(new)
        // the field has to exist before it can take the keyboard
        Task { step = new.id }
    }
}

/// As high as its content, until there is no more room; then it scrolls.
struct GrowingScroll<Content: View>: View {
    var most = CGFloat.infinity
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 40

    var body: some View {
        ScrollView {
            content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        // dictated words stay in sight
        .defaultScrollAnchor(.bottom, for: .sizeChanges)
        .frame(maxHeight: min(height, most))
        .animation(.snappy(duration: 0.25), value: height)
    }
}

/// Stands on the free page and makes room as the words need it.
private struct CaptureGreeting: View {
    let orb: Bool
    let dictation: Dictation

    var body: some View {
        ViewThatFits(in: .vertical) {
            if orb {
                VStack(spacing: 22) {
                    ListeningOrb(dictation: dictation, size: 112)
                    title
                }
                .padding(.vertical, 16)
            }
            title.padding(.vertical, 24)
            Color.clear.frame(height: 0)
        }
    }

    private var title: some View {
        Text("Was geht dir durch den Kopf?")
            .font(.ui(.title2, weight: .semibold))
            .multilineTextAlignment(.center)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 24)
    }
}

private struct FileStrip: View {
    @Binding var files: [PickedFile]

    var body: some View {
        if !files.isEmpty {
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    ForEach(files) { file in
                        CaptureFile(file: file) { files.removeAll { $0.id == file.id } }
                    }
                }
            }
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
        }
    }
}

private struct CapturePaper: View {
    @Binding var note: Note
    let usesAI: Bool
    @Binding var writing: Bool
    @FocusState.Binding var step: Subtask.ID?
    let addStep: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            if !usesAI { KindMark(note: $note) }
            words
        }
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 10) {
            PaperEditor(text: $note.text, isFocused: $writing, titled: !usesAI)
                .overlay(alignment: .topLeading) {
                    if note.text.isEmpty {
                        Text("Gedanke oder Aufgabe …")
                            .font(usesAI ? .ui(.body) : .ui(.title3, weight: .semibold))
                            .foregroundStyle(.inkFaint)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
            if !usesAI && !note.text.contains(where: \.isNewline) {
                Text("Neue Zeile für die Beschreibung")
                    .foregroundStyle(.inkFaint)
                    .contentShape(.rect)
                    .onTapGesture {
                        if !note.text.isEmpty { note.text += "\n" }
                        writing = true
                    }
                    .accessibilityHidden(true)
            }
            ForEach($note.subtasks) { $item in
                CaptureStep(text: $item.text, next: addStep) { note.subtasks.removeAll { [id = item.id] in $0.id == id } }
                    .focused($step, equals: item.id)
            }
            FileStrip(files: $note.files)
                .padding(.top, 6)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct CaptureStep: View {
    @Binding var text: String
    let next: () -> Void
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            CheckBox(done: false, size: 20)
                .accessibilityHidden(true)
            TextField("Schritt", text: $text)
                .submitLabel(.next)
                .onSubmit { if text.isEmpty { remove() } else { next() } }
            Button("Schritt entfernen", systemImage: "xmark", action: remove)
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .foregroundStyle(.inkFaint)
        }
    }
}

private struct CaptureFile: View {
    let file: PickedFile
    let remove: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            FileThumb(name: file.name, url: file.url, size: 36)
            Text(verbatim: file.name)
                .font(.ui(.footnote))
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: 130)
            Button("„\(file.name)“ entfernen", systemImage: "xmark", action: remove)
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .imageScale(.small)
                .foregroundStyle(.inkMuted)
                .frame(width: 28, height: 36)
                .contentShape(.rect)
        }
        .padding(6)
        .background(Color.fill, in: .rect(cornerRadius: 16))
    }
}

/// The topic for the AI, or its own choice.
private struct TopicField: View {
    @Environment(PalaceStore.self) private var store
    @Binding var topicID: Topic.ID?

    var body: some View {
        let topic = store.topic(topicID)
        Menu {
            TopicChoices(none: "Thema: automatisch", noneIcon: "folder.badge.gearshape") { topicID = $0 }
        } label: {
            HStack(spacing: 7) {
                if let topic {
                    TopicIcon(name: topic.icon, size: 16)
                    Text(verbatim: topic.path).truncationMode(.head)
                } else {
                    Image(systemName: "folder.badge.gearshape").imageScale(.small).accessibilityHidden(true)
                    Text("Thema: automatisch")
                }
                Image(systemName: "chevron.up.chevron.down").imageScale(.small).foregroundStyle(.inkFaint).accessibilityHidden(true)
            }
            .font(.ui(.subheadline, weight: .medium))
            .foregroundStyle(topic == nil ? .inkMuted : .ink)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .padding(.horizontal, 4)
            .frame(minHeight: 44)
            .contentShape(.rect)
        }
    }
}
