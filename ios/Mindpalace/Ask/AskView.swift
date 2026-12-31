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

/// The question being written. It outlives the page, because at rest the field lies in the tab bar.
@Observable
final class AskDraft {
    var text = ""
    let dictation = Dictation()
    /// The chat is on screen.
    var isOnPage = false
    /// The field has the keyboard or is about to get it.
    var isWriting = false
    /// Dictated words stay in the open field, so that they can be read and changed. Closing it is up to the user.
    var isHeld = false
    /// The tab bar has made itself small.
    var barIsSmall = false
    /// The chat goes on below what is on screen.
    var hasMoreBelow = false

    var isEmpty: Bool { text.allSatisfy(\.isWhitespace) }
    var isOpen: Bool { isWriting || dictation.isActive || isHeld && !isEmpty }
    /// The button to the end of the chat: only where there is a way to go, and not beside a small bar.
    var showsArrow: Bool { isOnPage && hasMoreBelow && (isOpen || !barIsSmall) }

    func send(with store: PalaceStore) {
        ask(text, with: store)
        text = ""
        isHeld = false
    }

    /// Puts the field back into the bar.
    func rest() {
        Keyboard.close()
        if !dictation.isActive { isHeld = false }
    }

    func ask(_ question: String, with store: PalaceStore) {
        Keyboard.close()
        Task { await store.ask(question, archive: UserDefaults.standard.bool(forKey: "chatSearchesArchive")) }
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
    @Environment(AskDraft.self) private var draft
    @AppStorage("chatSearchesArchive") private var searchesArchive = false
    @State private var position = ScrollPosition(idType: ChatMessage.ID.self)
    @State private var showsHistory = UserDefaults.standard.bool(forKey: "history")

    var body: some View {
        ScrollView {
            if store.chat.isEmpty {
                ChatStart(dictation: draft.dictation) { draft.ask($0, with: store) }
                    .padding(20)
            } else {
                // in line with the edges of the field below
                Conversation(messages: store.chat, answering: store.answering, again: again)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 20)
            }
        }
        // the distance and not just yes or no: of two changes in one frame SwiftUI reports only the first, and a yes that
        // was taken back at once would stay
        .onScrollGeometryChange(for: CGFloat.self) { g in
            (g.contentSize.height - g.visibleRect.maxY + g.contentInsets.bottom).rounded()
        } action: { _, below in
            if draft.hasMoreBelow != (below > 24) { draft.hasMoreBelow = below > 24 }
        }
        // an earlier chat opens at its end
        .id(store.chatID)
        .scrollPosition($position)
        .defaultScrollAnchor(store.chat.isEmpty ? .top : .bottom, for: .initialOffset)
        .scrollDismissesKeyboard(.interactively)
        .scrollEdgeEffectStyle(.soft, for: .top)
        // the keyboard itself is asked: a focus state is not reported out of the bar below
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
            if draft.isOpen { draft.isWriting = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            draft.isWriting = false
            if !draft.dictation.isActive { draft.isHeld = false }
        }
        .onAppear { draft.isOnPage = true }
        .onDisappear {
            draft.isOnPage = false
            draft.isWriting = false
            draft.isHeld = false
            draft.dictation.cancel(keepsWords: true)
        }
        .background { Backdrop() }
        .contentShape(.rect)
        .onTapGesture { draft.rest() }
        .overlay(alignment: .bottomTrailing) {
            // floats over the text and never moves it
            ZStack {
                if draft.showsArrow {
                    Button { withAnimation(.smooth(duration: 0.5)) { position.scrollTo(edge: .bottom) } } label: { RoundIcon(icon: "arrow.down", style: .glass) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Zum Ende")
                        .transition(.opacity.combined(with: .scale(scale: 0.8)))
                }
            }
            .animation(.snappy(duration: 0.25), value: draft.showsArrow)
            // right above the send button, which is right above the plus
            .padding(.trailing, draft.isWriting ? 12 : draft.isOpen ? 20 : 30)
            .padding(.bottom, 8)
        }
        .safeAreaBar(edge: .bottom) {
            if draft.isOpen {
                Composer(draft: draft, searchesArchive: $searchesArchive)
                    .transition(.opacity)
            }
        }
        .animation(.snappy(duration: 0.25), value: draft.isOpen)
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
            if let chat = store.chats.first(where: { $0.id == store.chatID }) {
                ToolbarItem(placement: .principal) { ChatTitle(chat: chat, again: again) }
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

    private func again() {
        Task { await store.askAgain(archive: searchesArchive) }
    }
}

/// Which chat this is, in a capsule between the buttons.
private struct ChatTitle: View {
    @Environment(PalaceStore.self) private var store
    let chat: ChatInfo
    let again: () -> Void

    var body: some View {
        Menu {
            Button("Neuer Chat", systemImage: "square.and.pencil") { store.openChat(nil) }
            Button("Nochmal fragen", systemImage: "arrow.clockwise", action: again)
            if let answer = store.chat.last(where: { !$0.fromUser && !$0.failed }) {
                Button("Letzte Antwort als Gedanke sichern", systemImage: "tray.and.arrow.down") { store.keepAnswer(answer.id) }
            }
            Button("Löschen", systemImage: "trash", role: .destructive) { store.deleteChat(chat.id) }
        } label: {
            Text(verbatim: chat.title)
                .font(.ui(.subheadline, weight: .semibold))
                .lineLimit(1)
                .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                .padding(.horizontal, 16)
                .frame(maxWidth: 220, minHeight: 44)
                .fixedSize(horizontal: false, vertical: true)
                .contentShape(.capsule)
                .glass()
        }
        .buttonStyle(.plain)
        .disabled(store.answering)
        .accessibilityAddTraits(.isHeader)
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
                ListeningOrb(dictation: dictation, size: 88)
                    .padding(.bottom, 10)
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
struct ListeningOrb: View {
    let dictation: Dictation
    let size: CGFloat

    private var mood: Orb.Mood {
        switch dictation.phase {
        case .idle, .failed: .resting
        case .starting, .recording: .listening
        case .transcribing: .thinking
        }
    }

    var body: some View {
        Orb(mood: mood, size: size, levels: dictation.levels)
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
        let lastQuestion = messages.last(where: \.fromUser)?.id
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
                        Question(message: message, again: message.id == lastQuestion && !answering ? again : nil)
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
    /// Only the last question can be asked again.
    let again: (() -> Void)?
    @State private var landed: Bool
    @State private var glows: Bool

    init(message: ChatMessage, again: (() -> Void)?) {
        text = message.text
        self.again = again
        let isNew = message.isNew
        _landed = State(initialValue: !isNew)
        _glows = State(initialValue: isNew)
    }

    var body: some View {
        Text(verbatim: text)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(Color.bubble, in: .rect(cornerRadius: 18))
            .contentShape(.contextMenuPreview, .rect(cornerRadius: 18))
            .contextMenu {
                Button("Kopieren", systemImage: "square.on.square") { UIPasteboard.general.string = text }
                if let again { Button("Nochmal fragen", systemImage: "arrow.clockwise", action: again) }
            }
            .overlay {
                let light = Light.color(Light.warm, 1)
                RoundedRectangle(cornerRadius: 18)
                    .strokeBorder(light, lineWidth: 1.5)
                    .shadow(color: light, radius: 7)
                    .shadow(color: light, radius: 3)
                    .clipShape(.rect(cornerRadius: 18))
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
            .padding(.leading, 72)
            .frame(maxWidth: .infinity, alignment: .trailing)
            .accessibilityLabel("Deine Frage: \(text)")
    }
}

/// A line of the answer to come, no bigger than its text.
private struct Searching: View {
    @State private var since = Date.now
    @ScaledMetric(relativeTo: .body) private var size = 20

    var body: some View {
        HStack(spacing: 9) {
            Orb(mood: .thinking, size: size)
            Text("Liest deine Einträge")
            TimelineView(.periodic(from: since, by: 1)) { t in
                let seconds = Int(t.date.timeIntervalSince(since))
                // only worth mentioning when it takes a while
                if seconds >= 4 {
                    Text(Duration.seconds(seconds), format: .units(allowed: [.minutes, .seconds], width: .narrow)).font(.ui(.caption)).monospacedDigit().foregroundStyle(.inkFaint)
                }
            }
        }
        .foregroundStyle(.inkMuted)
    }
}

/// The field at rest. It lies in the tab bar: above it, and between the round buttons once the bar is small.
struct AskField: View {
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement
    let draft: AskDraft

    var body: some View {
        HStack(spacing: 0) {
            Button { draft.isWriting = true } label: {
                (draft.isEmpty ? Text("Frage stellen") : Text(verbatim: draft.text))
                    .foregroundStyle(draft.isEmpty ? .inkMuted : .ink)
                    .lineLimit(1)
                    .padding(.leading, 18)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Öffnet die Tastatur")
            AskControls(draft: draft)
        }
        .padding(.trailing, 9)
        .paper()
        // the bar has one height, whatever the text size
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .onChange(of: placement, initial: true) { _, now in draft.barIsSmall = now == .inline }
    }
}

private struct AskControls: View {
    @Environment(PalaceStore.self) private var store
    @Bindable var draft: AskDraft

    var body: some View {
        MicButton(dictation: draft.dictation, text: $draft.text)
        if store.answering {
            Button(action: store.stopAnswer) { RoundIcon(icon: "stop.fill", style: .filled) }
                .buttonStyle(.plain)
                .accessibilityLabel("Antwort abbrechen")
        } else {
            Button { draft.send(with: store) } label: { RoundIcon(icon: "arrow.up", style: .filled) }
                .buttonStyle(.plain)
                .accessibilityLabel("Senden")
                .modifier(NothingToSend(draft.isEmpty))
        }
    }
}

/// Where the question is typed: one piece of glass with everything in it. The controls have a row of their own, which a
/// dictation takes over.
private struct Composer: View {
    @Environment(PalaceStore.self) private var store
    @Bindable var draft: AskDraft
    @Binding var searchesArchive: Bool
    @FocusState private var focused: Bool
    /// About six and a half lines: the half one says that there is more.
    @ScaledMetric(relativeTo: .body) private var mostHeight = 146

    var body: some View {
        VStack(spacing: 0) {
            GrowingScroll(most: mostHeight) {
                TextField("Frage stellen", text: $draft.text, axis: .vertical)
                    .focused($focused)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 11)
            }
            .scrollDismissesKeyboard(.never)
            .fixedSize(horizontal: false, vertical: true)
            if draft.dictation.isActive {
                DictationBar(dictation: draft.dictation, finish: dictated)
                    .transition(.opacity)
            } else {
                HStack(spacing: 0) {
                    Button { draft.rest() } label: { RoundIcon(icon: draft.isWriting ? "keyboard.chevron.compact.down" : "chevron.down", style: .plain) }
                        .accessibilityLabel(draft.isWriting ? "Tastatur schließen" : "Feld schließen")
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
                    .accessibilityLabel("Auch im Archiv suchen")
                    .accessibilityAddTraits(searchesArchive ? .isSelected : [])
                    Spacer(minLength: 8)
                    AskControls(draft: draft)
                }
                .buttonStyle(.plain)
                .transition(.opacity)
            }
        }
        .padding(4)
        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 26))
        .animation(.snappy(duration: 0.25), value: draft.dictation.isActive)
        .padding(.horizontal, draft.isWriting ? 8 : 16)
        .padding(.bottom, 8)
        .onAppear { focused = draft.isWriting }
        .onChange(of: draft.dictation.isActive, initial: true) { _, now in if now { draft.isHeld = true } }
        .onChange(of: draft.isWriting) { _, now in if now { focused = true } }
    }

    private func dictated(_ sends: Bool) {
        Task {
            // while an answer is on its way, the question waits in the field
            if await draft.dictation.finish(send: sends, with: store), sends, !store.answering { draft.send(with: store) }
        }
    }
}
