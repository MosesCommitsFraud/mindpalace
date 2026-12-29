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
                    EmptyPlace(title: "Frag deine Notizen", text: "Mit einer KI beantwortet Mindpalace Fragen wie „Was ist diese Woche dringend?“ und zeigt die passenden Einträge. Alles andere geht auch ohne.") {
                        NavigationLink(value: Route.ai) { Text("KI einrichten") }
                            .buttonStyle(PlateButton(filled: true))
                    }
                }
                .background(Color.canvas)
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

    var body: some View {
        ScrollView {
            if store.chat.isEmpty {
                ChatStart(searchesArchive: $searchesArchive, ask: ask)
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
        // the keyboard itself is asked: a focus state is not reported out of the bar below
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in typing = true }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        .background(Color.canvas)
        .contentShape(.rect)
        .onTapGesture { Keyboard.close() }
        .safeAreaBar(edge: .bottom) {
            Composer(question: $question, typing: typing, answering: store.answering, stop: store.stopAnswer) {
                ask(question)
                question = ""
            }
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
    @Binding var searchesArchive: Bool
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
            VStack(alignment: .leading, spacing: 8) {
                Text("Was willst du wissen?")
                    .font(.ui(.title, weight: .semibold))
                Text("Antworten kommen nur aus deinen Einträgen, mit Verweis auf die Stellen.")
                    .font(.ui(.subheadline))
                    .foregroundStyle(.inkMuted)
            }
            if !suggestions.isEmpty {
                Plate {
                    ForEach(suggestions) { s in
                        if s.id != suggestions.first?.id { Divider().overlay(Color.line) }
                        Button { ask(s.text) } label: {
                            PlateRow(icon: s.icon, text: s.text, trailing: "arrow.up.forward")
                        }
                        .buttonStyle(.plain)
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
            Toggle("Auch im Archiv suchen", isOn: $searchesArchive)
                .font(.ui(.subheadline))
                .foregroundStyle(.inkMuted)
                .tint(.ink)
                .padding(.horizontal, 4)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, 8)
    }
}

/// A matte card that holds rows outside a list.
struct Plate<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) { content }
            .background(Color.card, in: .rect(cornerRadius: 20))
            .overlay { RoundedRectangle(cornerRadius: 20).strokeBorder(.line) }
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
                VStack(alignment: .leading, spacing: 0) {
                    if message.fromUser {
                        Question(text: message.text)
                    } else {
                        AnswerView(message: message, again: message.id == last?.id && !answering ? again : nil)
                    }
                }
            }
            if answering {
                Searching()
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
}

private struct Question: View {
    let text: String

    var body: some View {
        Text(verbatim: text)
            .foregroundStyle(.onInk)
            .textSelection(.enabled)
            .padding(.horizontal, 16)
            .padding(.vertical, 11)
            .background(Color.ink, in: UnevenRoundedRectangle(topLeadingRadius: 20, bottomLeadingRadius: 20, bottomTrailingRadius: 6, topTrailingRadius: 20))
            .padding(.leading, 48)
            .frame(maxWidth: .infinity, alignment: .trailing)
            .accessibilityLabel("Deine Frage: \(text)")
    }
}

private struct Searching: View {
    @State private var since = Date.now

    var body: some View {
        HStack(spacing: 10) {
            WorkingDots()
            Text("Liest deine Einträge")
            TimelineView(.periodic(from: since, by: 1)) { t in
                let seconds = Int(t.date.timeIntervalSince(since))
                // only worth mentioning when it takes a while
                if seconds >= 4 {
                    Text(verbatim: "\(seconds) s").font(.mono(.caption)).foregroundStyle(.inkFaint)
                }
            }
        }
        .font(.ui(.subheadline))
        .foregroundStyle(.inkMuted)
    }
}

/// Where the question is typed. The keyboard has a button of its own to go away.
private struct Composer: View {
    @Binding var question: String
    let typing: Bool
    let answering: Bool
    let stop: () -> Void
    let send: () -> Void

    private var empty: Bool { question.allSatisfy(\.isWhitespace) }

    var body: some View {
        HStack(alignment: .bottom, spacing: 8) {
            if typing {
                KeyboardDownButton { Keyboard.close() }
                    .frame(width: 44, height: 48)
                    .glassEffect(.regular.interactive(), in: .capsule)
                    .transition(.opacity.combined(with: .scale(scale: 0.8)))
            }
            HStack(alignment: .bottom, spacing: 8) {
                TextField("Frage stellen", text: $question, axis: .vertical)
                    .lineLimit(1...6)
                    .padding(.vertical, 6)
                if answering {
                    RoundButton(title: "Antwort abbrechen", icon: "stop.fill", action: stop)
                } else {
                    RoundButton(title: "Senden", icon: "arrow.up", action: send)
                        .opacity(empty ? 0.3 : 1)
                        .disabled(empty)
                }
            }
            .padding(.leading, 18)
            .padding([.vertical, .trailing], 7)
            .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 24))
        }
        .animation(.snappy(duration: 0.2), value: typing)
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }
}

struct KeyboardDownButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "keyboard.chevron.compact.down")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .foregroundStyle(.ink)
        .accessibilityLabel("Tastatur schließen")
    }
}

private struct RoundButton: View {
    let title: LocalizedStringKey
    let icon: String
    let action: () -> Void

    var body: some View {
        Button(title, systemImage: icon, action: action)
            .labelStyle(.iconOnly)
            .fontWeight(.semibold)
            .foregroundStyle(.onInk)
            .frame(width: 34, height: 34)
            .background(Color.ink, in: .circle)
            .buttonStyle(.plain)
    }
}
