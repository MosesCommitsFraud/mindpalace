import Foundation
import Observation

/// The only thing the views talk to. Today it keeps invented data in memory; later it hands every call to the Rust
/// core and publishes what comes back.
@Observable
final class PalaceStore {
    struct Undo: Equatable {
        let id: Int
        let message: LocalizedStringResource
        /// Only the entries the step changed, as they were before.
        let before: [Entry]
    }

    private(set) var entries: [Entry]
    private(set) var topics: [Topic]
    private(set) var people: [Person]
    private(set) var trash: [Entry] = []
    private(set) var undo: Undo?

    var ai = AIChoice.off
    var server = AIServer()
    private(set) var chat: [ChatMessage] = []
    private(set) var answering = false

    @ObservationIgnored private var undoCount = 0

    init(entries: [Entry] = [], topics: [Topic] = [], people: [Person] = []) {
        self.entries = entries
        self.topics = topics
        self.people = people
    }

    static func launch() -> PalaceStore {
        let defaults = UserDefaults.standard
        let store = defaults.string(forKey: "demo") == "empty" ? PalaceStore() : demo()
        if let ai = defaults.string(forKey: "ai").flatMap(AIChoice.init) {
            store.ai = ai
        }
        return store
    }

    func showDemo(_ filled: Bool) {
        let new = filled ? PalaceStore.demo() : PalaceStore()
        (entries, topics, people, trash, chat, undo) = (new.entries, new.topics, new.people, new.trash, [], nil)
    }

    // MARK: Entries

    func entry(_ id: Entry.ID) -> Entry? {
        entries.first { $0.id == id }
    }

    /// For bindings in the editor; an entry that is gone reads as an empty one and ignores changes.
    subscript(entry id: Entry.ID) -> Entry {
        get { entry(id) ?? Entry(id: id, kind: .thought, title: "") }
        set { if let i = entries.firstIndex(where: { $0.id == id }), entries[i] != newValue { entries[i] = newValue } }
    }

    func toggleDone(_ id: Entry.ID) {
        guard let e = entry(id) else { return }
        remember(e.done ? "Wieder offen" : "Erledigt", [e])
        self[entry: id].done.toggle()
    }

    func togglePinned(_ id: Entry.ID) {
        self[entry: id].pinned.toggle()
    }

    func setArchived(_ id: Entry.ID, _ archived: Bool) {
        guard let e = entry(id) else { return }
        remember(archived ? "Archiviert" : "Zurückgeholt", [e])
        self[entry: id].archived = archived
    }

    func move(_ id: Entry.ID, to topic: Topic.ID?) {
        guard let e = entry(id), e.topicID != topic else { return }
        remember("Verschoben", [e])
        self[entry: id].topicID = topic
    }

    func delete(_ id: Entry.ID) {
        guard let e = entry(id) else { return }
        remember("In den Papierkorb gelegt", [e])
        entries.removeAll { $0.id == id }
        trash.insert(e, at: 0)
    }

    func restore(_ id: Entry.ID) {
        guard let e = trash.first(where: { $0.id == id }) else { return }
        trash.removeAll { $0.id == id }
        entries.append(e)
    }

    func emptyTrash() {
        trash = []
    }

    private func remember(_ message: LocalizedStringResource, _ before: [Entry]) {
        undoCount += 1
        undo = Undo(id: undoCount, message: message, before: before)
    }

    func undoLast() {
        guard let step = undo else { return }
        for e in step.before {
            trash.removeAll { $0.id == e.id }
            if let i = entries.firstIndex(where: { $0.id == e.id }) { entries[i] = e } else { entries.append(e) }
        }
        undo = nil
    }

    func dismissUndo(_ id: Int) {
        if undo?.id == id { undo = nil }
    }

    // MARK: Topics

    @discardableResult
    func addTopic(name: String, icon: String, parent: Topic.ID?) -> Topic.ID {
        let t = Topic(id: UUID().uuidString, name: name, parentID: parent, icon: icon)
        topics.append(t)
        return t.id
    }

    func updateTopic(_ id: Topic.ID, name: String, icon: String, parent: Topic.ID?) {
        guard let i = topics.firstIndex(where: { $0.id == id }) else { return }
        topics[i].name = name
        topics[i].icon = icon
        if parent.map({ !subtree(id).contains($0) }) ?? true { topics[i].parentID = parent }
    }

    /// Removes the topic and its subtopics; their entries go to the trash.
    func deleteTopic(_ id: Topic.ID) {
        let ids = subtree(id)
        let gone = entries.filter { $0.topicID.map(ids.contains) == true }
        entries.removeAll { $0.topicID.map(ids.contains) == true }
        trash.insert(contentsOf: gone.map { e in var e = e; e.topicID = nil; return e }, at: 0)
        topics.removeAll { ids.contains($0.id) }
        undo = nil
    }

    // MARK: Capture

    /// The note is stored at once; the AI, if one is set up, works on it afterwards.
    func capture(_ note: String, kind: Entry.Kind?, topic: Topic.ID?) {
        let text = note.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        let lines = text.split(separator: "\n", maxSplits: 1).map(String.init)
        let e = Entry(
            id: UUID().uuidString, kind: kind ?? .thought, title: lines[0], body: lines.count > 1 ? lines[1] : "",
            topicID: topic, original: text, draft: ai == .off ? .none : .working)
        entries.append(e)
        if ai != .off { Task { await demoFormulate(e, forcedKind: kind) } }
    }

    /// Accepts the AI's version, or goes back to the note as it was typed.
    func resolveDraft(_ id: Entry.ID, keepOriginal: Bool) {
        var e = self[entry: id]
        e.draft = .none
        if keepOriginal {
            (e.title, e.body, e.subtasks, e.due) = (e.original, "", [], nil)
        }
        self[entry: id] = e
    }

    private func demoFormulate(_ before: Entry, forcedKind: Entry.Kind?) async {
        try? await Task.sleep(for: .seconds(2.5))
        // whoever changed the entry meanwhile keeps their version
        guard var e = entry(before.id), e.title == before.title, e.body == before.body else {
            self[entry: before.id].draft = .none
            return
        }
        e.kind = forcedKind ?? .task
        e.title = before.title.prefix(1).uppercased() + before.title.dropFirst()
        e.draft = .proposed
        self[entry: e.id] = e
    }

    // MARK: Ask

    func ask(_ question: String) {
        chat.append(ChatMessage(id: UUID().uuidString, fromUser: true, text: question))
        answering = true
        Task {
            try? await Task.sleep(for: .seconds(2))
            let hits = Array(sorted(live.filter { matches($0, .overdue) || matches($0, .urgent) }).prefix(3))
            chat.append(ChatMessage(
                id: UUID().uuidString, fromUser: false,
                text: String(localized: "Das ist eine Beispielantwort. So sieht es aus, wenn die KI auf deine Einträge verweist:"),
                citations: hits.map(\.id)))
            answering = false
        }
    }

    func clearChat() {
        chat = []
    }
}
