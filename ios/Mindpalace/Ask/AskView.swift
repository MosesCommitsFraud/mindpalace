import SwiftUI

struct AskView: View {
    @Environment(PalaceStore.self) private var store

    var body: some View {
        ZStack {
            if !store.aiReady && store.chat.isEmpty { AskWithoutAI() } else { ChatPage() }
        }
        .navigationTitle("Fragen")
        .toolbarTitleDisplayMode(.inline)
    }
}

/// Without an AI this place explains the ways to get one and offers the ordinary search.
private struct AskWithoutAI: View {
    @Environment(PalaceStore.self) private var store
    @State private var query = ""

    var body: some View {
        ZStack {
            if query.isEmpty {
                ScrollView {
                    EmptyPlace(icon: "bubble.left.and.text.bubble.right", title: "Frag deine Notizen", text: "Mit einer KI beantwortet Mindpalace Fragen wie „Was ist diese Woche dringend?“ und zeigt die passenden Einträge. Alles andere geht auch ohne.") {
                        NavigationLink(value: Route.ai) { Text("KI einrichten") }
                            .buttonStyle(PlateButton(filled: true))
                    }
                }
                .background { Backdrop() }
            } else {
                List { SearchResults(entries: store.search(query)) }
                    .palaceList()
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Einträge durchsuchen")
    }
}

private struct ChatPage: View {
    @Environment(PalaceStore.self) private var store
    @AppStorage("chatSearchesArchive") private var searchesArchive = false
    @State private var question = ""
    @State private var position = ScrollPosition(idType: ChatMessage.ID.self)
    @State private var showsHistory = UserDefaults.standard.bool(forKey: "history")
    @State private var typing = false
    @State private var dictation = Dictation()
    /// The end of the chat is out of sight.
    @State private var isAway = false

    var body: some View {
        ScrollView {
            if store.chat.isEmpty {
                ChatStart(dictation: dictation, ask: ask)
                    .padding(20)
            } else {
                Conversation(messages: store.chat, answering: store.answering, again: again)
                    .padding(20)
            }
        }
        // an earlier chat opens at its end
        .id(store.chatID)
        .scrollPosition($position)
        .defaultScrollAnchor(store.chat.isEmpty ? .top : .bottom, for: .initialOffset)
        .scrollDismissesKeyboard(.interactively)
        .onScrollGeometryChange(for: Bool.self) { g in
            g.contentSize.height - g.visibleRect.maxY + g.contentInsets.bottom > 160
        } action: { _, away in
            isAway = away
        }
        // the keyboard itself is asked: a focus state is not reported out of the bar below
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in typing = true }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        .background { Backdrop() }
        .contentShape(.rect)
        .onTapGesture { Keyboard.close() }
        .safeAreaBar(edge: .bottom) {
            VStack(spacing: 8) {
                if isAway && !typing && !store.chat.isEmpty {
                    Button { withAnimation { position.scrollTo(edge: .bottom) } } label: { RoundIcon(icon: "arrow.down", style: .glass) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Zum Ende")
                        .transition(.opacity.combined(with: .scale(scale: 0.8)))
                }
                Composer(question: $question, searchesArchive: $searchesArchive, dictation: dictation, typing: typing, answering: store.answering, stop: store.stopAnswer) {
                    ask(question)
                    question = ""
                }
            }
            .animation(.snappy(duration: 0.2), value: isAway)
        }
        // the question goes to the top, so that its answer is read from the beginning
        .onChange(of: store.chat.count) { _, _ in showQuestion() }
        .onChange(of: store.answering) { _, _ in showQuestion() }
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Button("Frühere Chats", systemImage: "clock.arrow.circlepath") {
                    Keyboard.close()
                    showsHistory = true
                }
                .disabled(store.chats.isEmpty)
            }
            ToolbarItem {
                Button("Neuer Chat", systemImage: "square.and.pencil") { store.openChat(nil) }
                    .disabled(store.answering || store.chat.isEmpty)
            }
        }
        .sheet(isPresented: $showsHistory) { ChatHistory() }
    }

    private func showQuestion() {
        guard let last = store.chat.last(where: \.fromUser) else { return }
        withAnimation { position.scrollTo(id: last.id, anchor: .top) }
    }

    private func ask(_ question: String) {
        Keyboard.close()
        Task { await store.ask(question, archive: searchesArchive) }
    }

    private func again() {
        Task { await store.askAgain(archive: searchesArchive) }
    }
}

/// The empty chat: questions that fit what is in the palace right now.
private struct ChatStart: View {
    private struct Suggestion: Identifiable {
        let icon: Image
        let text: String
        var id: String { text }
    }

    @Environment(PalaceStore.self) private var store
    let dictation: Dictation
    let ask: (String) -> Void

    private var suggestions: [Suggestion] {
        var list: [Suggestion] = []
        let (overdue, soon) = (store.counts[.overdue] ?? 0, store.counts[.soon] ?? 0)
        if overdue > 0 {
            list.append(.init(icon: Image(systemName: "exclamationmark.circle"), text: String(localized: "Was ist überfällig, und womit fange ich an?")))
        }
        if soon > 0 {
            list.append(.init(icon: Image(systemName: "sun.max"), text: String(localized: "Was steht heute und morgen an?")))
        }
        // the innermost topics: the ones around them always count more
        let busy = store.topics.filter { t in !t.archived && t.figures.open > 0 && !store.children(t.id).contains { $0.figures.open > 0 } }
        if let topic = busy.max(by: { $0.figures.open < $1.figures.open }) {
            list.append(.init(icon: IconLibrary.image(topic.icon), text: String(localized: "Wie steht es um „\(topic.name)“?")))
        }
        if let person = store.people.filter({ !$0.isMe && $0.open > 0 && !$0.name.isEmpty }).max(by: { $0.open < $1.open }) {
            list.append(.init(icon: Image(systemName: "person"), text: String(localized: "Was liegt gerade bei \(person.name)?")))
        }
        if !store.entries.isEmpty {
            list.append(.init(icon: Image(systemName: "calendar"), text: String(localized: "Was habe ich diese Woche notiert?")))
        }
        return list
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 28) {
            VStack(spacing: 8) {
                ListeningOrb(dictation: dictation)
                    .padding(.bottom, 14)
                Text("Was willst du wissen?")
                    .font(.ui(.title2, weight: .semibold))
                Text("Antworten kommen nur aus deinen Einträgen, mit Verweis auf die Stellen.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(.inkMuted)
            }
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 12)
            if !suggestions.isEmpty {
                GlassEffectContainer(spacing: 4) {
                    VStack(spacing: 8) {
                        ForEach(suggestions) { s in
                            Button { ask(s.text) } label: {
                                PlateRow(icon: s.icon, text: s.text, trailing: "arrow.up.forward")
                                    .glass(.rect(cornerRadius: 24))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
            if !store.chats.isEmpty {
                VStack(alignment: .leading, spacing: 10) {
                    GroupHeader(title: "Zuletzt gefragt")
                        .padding(.leading, 4)
                    Plate {
                        ForEach(store.chats.prefix(3)) { chat in
                            if chat.id != store.chats.first?.id { Divider().overlay(Color.line) }
                            Button { store.openChat(chat.id) } label: {
                                PlateRow(icon: Image(systemName: "bubble.left"), text: chat.title, trailing: "chevron.forward")
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, 8)
    }
}

/// Listens while something is dictated. A view of its own, because it changes with every sound.
private struct ListeningOrb: View {
    let dictation: Dictation

    private var mood: Orb.Mood {
        switch dictation.phase {
        case .idle, .failed: .resting
        case .starting, .recording: .listening
        case .transcribing: .thinking
        }
    }

    var body: some View {
        Orb(mood: mood, size: 136, levels: dictation.levels)
    }
}

/// Glass that holds rows to choose from.
struct Plate<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) { content }
            .glassEffect(.regular, in: .rect(cornerRadius: 24))
    }
}

private struct PlateRow: View {
    let icon: Image
    let text: String
    let trailing: String

    var body: some View {
        HStack(spacing: 12) {
            icon
                .resizable()
                .scaledToFit()
                .frame(width: 18, height: 18)
                .foregroundStyle(.inkMuted)
                .accessibilityHidden(true)
            Text(verbatim: text)
                .multilineTextAlignment(.leading)
                .lineLimit(3)
            Spacer(minLength: 0)
            Image(systemName: trailing)
                .imageScale(.small)
                .foregroundStyle(.inkFaint)
                .accessibilityHidden(true)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
        .contentShape(.rect)
    }
}

private struct Conversation: View {
    let messages: [ChatMessage]
    let answering: Bool
    let again: () -> Void

    var body: some View {
        let last = messages.last
        LazyVStack(alignment: .leading, spacing: 22) {
            ForEach(messages) { message in
                VStack(alignment: .leading, spacing: 14) {
                    if message.fromUser {
                        if startsAnew(message) {
                            Text(verbatim: momentLabel(message.at))
                                .font(.ui(.caption, weight: .medium))
                                .foregroundStyle(.inkFaint)
                                .frame(maxWidth: .infinity)
                        }
                        Question(message: message)
                    } else {
                        AnswerView(message: message, again: message.id == last?.id && !answering ? again : nil)
                    }
                }
            }
            if answering {
                Searching()
                    .risesIn(after: 0.15)
                    .transition(.asymmetric(insertion: .identity, removal: .opacity))
            } else if last?.fromUser == true {
                HStack(spacing: 12) {
                    Text("Keine Antwort abgewartet.")
                        .font(.ui(.subheadline))
                        .foregroundStyle(.inkMuted)
                    Button("Nochmal fragen", action: again)
                        .buttonStyle(PlateButton(filled: false))
                }
            }
        }
        .scrollTargetLayout()
    }

    /// The time stands only where a chat begins or goes on after a break.
    private func startsAnew(_ message: ChatMessage) -> Bool {
        guard let i = messages.firstIndex(where: { $0.id == message.id }), i > 0 else { return true }
        return message.at.timeIntervalSince(messages[i - 1].at) > 3600
    }
}

/// Flies up out of the field it was typed in, and glows for a moment.
private struct Question: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let text: String
    @State private var landed: Bool
    @State private var glows: Bool

    init(message: ChatMessage) {
        text = message.text
        let isNew = message.isNew
        _landed = State(initialValue: !isNew)
        _glows = State(initialValue: isNew)
    }

    var body: some View {
        Text(verbatim: text)
            .textSelection(.enabled)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(Color.bubble, in: .rect(cornerRadius: 20))
            .overlay {
                let light = Light.color(Light.warm, 1)
                RoundedRectangle(cornerRadius: 20)
                    .strokeBorder(light, lineWidth: 1.5)
                    .shadow(color: light, radius: 7)
                    .shadow(color: light, radius: 3)
                    .clipShape(.rect(cornerRadius: 20))
                    .opacity(glows ? 1 : 0)
                    .allowsHitTesting(false)
            }
            .scaleEffect(landed || reduceMotion ? 1 : 0.86, anchor: .bottomTrailing)
            .offset(y: landed || reduceMotion ? 0 : 220)
            .opacity(landed ? 1 : 0)
            .onAppear {
                withAnimation(.spring(duration: 0.55, bounce: 0.22)) { landed = true }
                withAnimation(.easeOut(duration: 1.1).delay(0.45)) { glows = false }
            }
            .padding(.leading, 48)
            .frame(maxWidth: .infinity, alignment: .trailing)
            .accessibilityLabel("Deine Frage: \(text)")
    }
}

private struct Searching: View {
    @State private var since = Date.now

    var body: some View {
        HStack(spacing: 12) {
            Orb(mood: .thinking, size: 46)
            Text("Liest deine Einträge")
            TimelineView(.periodic(from: since, by: 1)) { t in
                let seconds = Int(t.date.timeIntervalSince(since))
                // only worth mentioning when it takes a while
                if seconds >= 4 {
                    Text(Duration.seconds(seconds), format: .units(allowed: [.minutes, .seconds], width: .narrow)).font(.ui(.caption)).monospacedDigit().foregroundStyle(.inkFaint)
                }
            }
        }
        .font(.ui(.subheadline))
        .foregroundStyle(.inkMuted)
    }
}

/// Where the question is typed: one piece of glass with everything in it. At rest a single line, while writing the
/// controls get a row of their own, which a dictation takes over.
private struct Composer: View {
    @Environment(PalaceStore.self) private var store
    @Binding var question: String
    @Binding var searchesArchive: Bool
    let dictation: Dictation
    let typing: Bool
    let answering: Bool
    let stop: () -> Void
    let send: () -> Void

    private var empty: Bool { question.allSatisfy(\.isWhitespace) }
    private var expanded: Bool { typing || !empty }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                TextField("Frage stellen", text: $question, axis: .vertical)
                    .lineLimit(1...6)
                    .padding(.leading, 14)
                    .padding(.vertical, 11)
                if !expanded && !dictation.isActive { controls }
            }
            if dictation.isActive {
                DictationBar(dictation: dictation, finish: dictated)
                    .transition(.opacity)
            } else if expanded {
                HStack(spacing: 0) {
                    if typing {
                        Button { Keyboard.close() } label: { RoundIcon(icon: "keyboard.chevron.compact.down", style: .plain) }
                            .accessibilityLabel("Tastatur schließen")
                    }
                    Button { searchesArchive.toggle() } label: {
                        Label("Archiv", systemImage: searchesArchive ? "archivebox.fill" : "archivebox")
                            .labelStyle(TightLabel())
                            .font(.ui(.footnote, weight: .medium))
                            .foregroundStyle(searchesArchive ? .onInk : .inkMuted)
                            .padding(.horizontal, 11)
                            .frame(minHeight: 32)
                            .background(searchesArchive ? Color.ink : .fill, in: .capsule)
                            .frame(minHeight: 44)
                            .contentShape(.rect)
                    }
                    .padding(.leading, typing ? 0 : 6)
                    .accessibilityLabel("Auch im Archiv suchen")
                    .accessibilityAddTraits(searchesArchive ? .isSelected : [])
                    Spacer(minLength: 8)
                    controls
                }
                .buttonStyle(.plain)
                .transition(.opacity)
            }
        }
        .padding(4)
        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 26))
        .animation(.snappy(duration: 0.25), value: expanded)
        .animation(.snappy(duration: 0.25), value: dictation.isActive)
        .padding(.horizontal, typing ? 8 : 16)
        .padding(.bottom, 8)
        .onDisappear { dictation.cancel() }
    }

    @ViewBuilder private var controls: some View {
        MicButton(dictation: dictation)
        if answering {
            Button(action: stop) { RoundIcon(icon: "stop.fill", style: .filled) }
                .buttonStyle(.plain)
                .accessibilityLabel("Antwort abbrechen")
        } else {
            Button(action: send) { RoundIcon(icon: "arrow.up", style: .filled) }
                .buttonStyle(.plain)
                .accessibilityLabel("Senden")
                .opacity(empty ? 0.3 : 1)
                .disabled(empty)
        }
    }

    private func dictated(_ sends: Bool) {
        Task {
            guard let words = await dictation.finish(send: sends, with: store) else { return }
            question.dictate(words)
            // while an answer is on its way, the question waits in the field
            if sends && !answering { send() }
        }
    }
}
