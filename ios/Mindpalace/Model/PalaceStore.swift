import Foundation
import Observation
import PalaceCore

/// The only thing the views talk to. It hands every call to the Rust core and publishes what comes back.
@Observable
final class PalaceStore {
    struct Toast: Equatable {
        let id: Int
        let message: String
        /// How many steps "Rückgängig" takes back; 0 = there is nothing to take back.
        let undoes: Int
    }

    private(set) var entries: [Entry] = []
    private(set) var topics: [Topic] = []
    /// The figures of what has no topic.
    private(set) var unsorted = Topic(id: "")
    private(set) var people: [Person] = []
    var me: Person? { people.first(where: \.isMe) }
    private(set) var trash: [TrashItem] = []
    private(set) var counts: [EntryFilter: Int] = [:]
    private(set) var chat: [ChatMessage] = []
    private(set) var chats: [ChatInfo] = []
    private(set) var chatID: String?
    private(set) var answering = false
    private(set) var ai = AISettings()
    /// An answer can be expected: a way is chosen, agreed to and complete.
    private(set) var aiReady = false
    /// The gateway turns speech into text.
    private(set) var dictationReady = false
    private(set) var canUndo = false
    private(set) var sync = SyncInfo()
    private(set) var storage = StorageInfo()
    private(set) var toast: Toast?
    /// Ticked off just now. They stay in their list for a moment, so that the tick can be seen and taken back.
    private(set) var completing: Set<Entry.ID> = []
    /// An error the user has to see, wherever they are.
    var failure: String?
    /// Opened from outside: a reminder or a link.
    var opened: Entry.ID?

    @ObservationIgnored let core: Palace
    @ObservationIgnored private let link: CoreLink
    @ObservationIgnored private let reminders = Reminders()
    @ObservationIgnored private var raw: [Entry.ID: PalaceCore.EntryView] = [:]
    @ObservationIgnored private var places: [Entry.ID: Int] = [:]
    @ObservationIgnored private var toasts = 0
    @ObservationIgnored private var completion: Task<Void, Never>?
    @ObservationIgnored private var refreshing = false

    init(folder: URL) throws {
        // the core's texts follow the language iOS shows this app in
        setLanguage(code: Bundle.main.preferredLocalizations.first?.hasPrefix("de") == true ? "de" : "en")
        link = CoreLink()
        core = try Palace.open(folder: folder.path(percentEncoded: false), observer: link, secrets: Keychain(), apple: AppleModel())
        link.store = self
        refresh()
        refreshSync()
        reminders.open = { [weak self] in self?.opened = $0 }
    }

    /// The palace lies in the app's own folder and is part of the iPhone's backup.
    static func launch() throws -> PalaceStore {
        #if DEBUG
        if let demo = UserDefaults.standard.string(forKey: "demo") { return try .demo(filled: demo != "empty") }
        #endif
        return try PalaceStore(folder: URL.applicationSupportDirectory.appending(path: "Palace"))
    }

    // MARK: What the core reports

    /// Several changes in a row are drawn once.
    fileprivate func refreshSoon() {
        guard !refreshing else { return }
        refreshing = true
        Task {
            refreshing = false
            refresh()
        }
    }

    private func set<T: Equatable>(_ path: ReferenceWritableKeyPath<PalaceStore, T>, _ new: T) {
        if self[keyPath: path] != new { self[keyPath: path] = new }
    }

    func refresh() {
        let s = core.state()
        raw = Dictionary(uniqueKeysWithValues: s.entries.map { ($0.id, $0) })
        places = Dictionary(uniqueKeysWithValues: s.entries.enumerated().map { ($1.id, $0) })
        set(\.entries, s.entries.map(Entry.init))
        set(\.topics, s.topics.map(Topic.init))
        set(\.unsorted, Topic(s.unsorted))
        set(\.people, s.people.map(Person.init))
        set(\.trash, s.trash.map(TrashItem.init))
        set(\.counts, Dictionary(uniqueKeysWithValues: s.counts.map { (EntryFilter($0.filter), Int($0.count)) }))
        set(\.chat, s.chat.map(ChatMessage.init))
        set(\.chats, s.chats.map { ChatInfo(id: $0.id, title: $0.title, updatedAt: Date(ms: $0.updatedAt)) })
        set(\.chatID, s.chatId)
        set(\.answering, s.answering)
        set(\.ai, AISettings(s.ai))
        set(\.aiReady, s.aiReady)
        set(\.canUndo, s.canUndo)
        set(\.storage, StorageInfo(core.storageView()))
        reminders.update(core)
    }

    fileprivate func refreshSync() {
        set(\.sync, SyncInfo(core.syncView()))
        set(\.storage, StorageInfo(core.storageView()))
        // pairing decides whether the gateway's AI can be used
        set(\.aiReady, core.aiReady())
        set(\.dictationReady, core.dictationReady())
    }

    /// Runs a step, draws the result and says what happened.
    @discardableResult
    private func act<T>(_ message: LocalizedStringResource? = nil, _ step: () throws -> T) rethrows -> T {
        let result = try step()
        refresh()
        if let message { show(String(localized: message), canUndo: true) }
        return result
    }

    private func show(_ message: String, canUndo: Bool, steps: Int = 1) {
        toasts += 1
        toast = Toast(id: toasts, message: message, undoes: canUndo ? steps : 0)
    }

    /// Runs something that may take a while or fail; an error is shown wherever the user is by then.
    func attempt(_ work: () async throws -> Void) async {
        do {
            try await work()
        } catch {
            failure = message(of: error)
        }
        refresh()
    }

    func undoLast() { undo(1) }

    func undo(_ steps: Int) {
        completing = []
        let labels = (0..<steps).compactMap { _ in core.undo() }
        guard let label = labels.last else { return }
        refresh()
        show(String(localized: "Zurückgenommen: \(label)"), canUndo: false)
    }

    func dismissToast(_ id: Int) {
        if toast?.id == id { toast = nil }
    }

    // MARK: The app comes and goes

    func becameActive() {
        refresh()
        core.startSync()
        core.workOnNotes()
    }

    func wentToBackground() async {
        finishCompleting()
        core.flush()
        if sync.isPaired {
            _ = await core.syncOnce()
            core.stopSync()
        }
    }

    func syncInBackground() async {
        _ = await core.syncOnce()
        refresh()
        core.flush()
    }

    // MARK: Lists

    func entry(_ id: Entry.ID) -> Entry? {
        // reads `entries` first, so that views follow every change
        let all = entries
        return places[id].flatMap { all.indices.contains($0) ? all[$0] : nil }
    }

    private func entries(_ ids: [Entry.ID]) -> [Entry] {
        ids.compactMap(entry)
    }

    private func groups(_ list: [GroupView]) -> [EntryGroup] {
        list.map { EntryGroup(id: .init($0.group), entries: entries($0.entries)) }
    }

    func groups(_ filter: EntryFilter, person: Person.ID? = nil) -> [EntryGroup] {
        _ = entries
        return groups(core.groups(filter: filter.core, person: person))
    }

    /// What the list shows for a filter.
    func count(_ filter: EntryFilter, person: Person.ID?) -> Int {
        person == nil ? counts[filter] ?? 0 : groups(filter, person: person).reduce(0) { $0 + $1.entries.count }
    }

    /// What lies in a topic itself; with a filter the matching entries including its subtopics.
    func groups(in topic: Topic.ID?, _ filter: EntryFilter? = nil) -> [EntryGroup] {
        _ = entries
        return groups(core.topicGroups(topic: topic, filter: filter?.core))
    }

    func search(_ query: String) -> [Entry] {
        _ = entries
        return entries(core.search(query: query, archive: false))
    }

    // MARK: Entries

    /// For bindings in the editor; an entry that is gone reads as an empty one and ignores changes.
    subscript(entry id: Entry.ID) -> Entry {
        get { entry(id) ?? Entry(id: id) }
        set {
            guard let i = places[id], let old = raw[id], entries[i] != newValue else { return }
            let new = old.edited(newValue)
            entries[i] = newValue
            raw[id] = new
            toast = nil
            core.updateEntry(before: old, after: new)
        }
    }

    /// Returns the new entry. nil when a file could not be taken over; then nothing is stored and the note stays open.
    func capture(_ note: Note, useAI: Bool) -> Entry.ID? {
        do {
            return try act { try core.capture(c: Capture(note, useAI: useAI)) }
        } catch {
            failure = message(of: error)
            return nil
        }
    }

    /// Ticks a task off in a list: first seen, then done. A second tap in between takes the tick back.
    func tick(_ id: Entry.ID) {
        guard completing.remove(id) == nil else { return }
        guard entry(id)?.isOpenTask == true else { return toggleDone(id) }
        completing.insert(id)
        // several in a row leave together, so that no row moves away under the finger
        completion?.cancel()
        completion = Task {
            guard (try? await Task.sleep(for: .seconds(1.2))) != nil else { return }
            finishCompleting()
        }
    }

    func finishCompleting() {
        completion?.cancel()
        let ids = completing.filter { entry($0)?.isOpenTask == true }
        guard !ids.isEmpty else { return completing = [] }
        for id in ids { _ = core.toggleDone(id: id) }
        refresh()
        // the row keeps its tick while it leaves
        Task {
            try? await Task.sleep(for: .seconds(0.6))
            completing.subtract(ids)
        }
        show(ids.count == 1 ? String(localized: "Erledigt") : String(localized: "\(ids.count) Aufgaben erledigt"), canUndo: true, steps: ids.count)
    }

    func toggleDone(_ id: Entry.ID) {
        completing.remove(id)
        let done = entry(id)?.done == true
        act(done ? "Wieder offen" : "Erledigt") { core.toggleDone(id: id) }
    }

    func toggleSubtask(_ id: Entry.ID, _ subtask: Subtask.ID) {
        act { core.toggleSubtask(id: id, subtask: subtask) }
    }

    func setPinned(_ id: Entry.ID, _ pinned: Bool) {
        act { core.setPinned(id: id, pinned: pinned) }
    }

    func setArchived(_ id: Entry.ID, _ archived: Bool) {
        act(archived ? "Archiviert" : "Zurückgeholt") { core.setArchived(id: id, archived: archived) }
    }

    func move(_ id: Entry.ID, to topic: Topic.ID?) {
        guard entry(id)?.topicID != topic else { return }
        act("Verschoben") { core.moveEntry(id: id, topic: topic) }
    }

    func delete(_ id: Entry.ID) {
        act("In den Papierkorb gelegt") { core.deleteEntry(id: id) }
    }

    func connect(_ a: Entry.ID, _ b: Entry.ID) {
        act { core.connectEntries(a: a, b: b) }
    }

    func disconnect(_ a: Entry.ID, _ b: Entry.ID) {
        act("Verknüpfung entfernt") { core.disconnectEntries(a: a, b: b) }
    }

    func addWebLink(_ address: String, to owner: String) {
        do {
            try act { try core.addWebLink(owner: owner, address: address, name: "") }
        } catch {
            failure = message(of: error)
        }
    }

    func removeResource(_ id: Resource.ID, of owner: String) {
        act("Entfernt") { core.removeResource(owner: owner, resource: id) }
    }

    func settleVersion(_ id: Entry.ID, _ version: TextVersion.ID, take: Bool) {
        act(take ? "Fassung übernommen" : "Fassung verworfen") { core.settleVersion(id: id, version: version, take: take) }
    }

    /// The AI's version stays, or everything goes back to the note as it was typed.
    func settleProposal(_ id: Entry.ID, accept: Bool) {
        act { core.settleProposal(id: id, accept: accept) }
    }

    /// Throws away what the AI made of a note, and the note.
    func discardProposal(_ id: Entry.ID) {
        core.settleProposal(id: id, accept: false)
        delete(id)
    }

    func skipAI(_ id: Entry.ID) {
        act { core.skipAi(id: id) }
    }

    func shareLink(_ id: Entry.ID) -> URL? {
        core.shareLink(id: id).flatMap(URL.init(string:))
    }

    func open(_ url: URL) {
        guard let id = act("Eintrag hinzugefügt", { core.openLink(link: url.absoluteString) }) else {
            toast = nil
            failure = String(localized: "In diesem Link steckt kein Eintrag.")
            return
        }
        opened = id
    }

    // MARK: Topics

    func topic(_ id: Topic.ID?) -> Topic? {
        id.flatMap { id in topics.first { $0.id == id } }
    }

    func children(_ id: Topic.ID?) -> [Topic] {
        topics.filter { $0.parentID == id && !$0.archived }
    }

    func isInside(_ topic: Topic, _ ancestor: Topic.ID) -> Bool {
        var current: Topic? = topic
        while let t = current {
            if t.id == ancestor { return true }
            current = self.topic(t.parentID)
        }
        return false
    }

    /// Saves a new topic or a changed one; false when the core refused.
    func save(_ d: TopicDraft) -> Bool {
        let name = d.name.trimmingCharacters(in: .whitespaces)
        do {
            try act {
                if let id = d.topicID {
                    try core.updateTopic(id: id, name: name, icon: d.icon, parent: d.parentID, defaultAssignee: d.assignee)
                } else {
                    let id = core.addTopic(name: name, icon: d.icon, parent: d.parentID)
                    if let a = d.assignee { try core.updateTopic(id: id, name: name, icon: d.icon, parent: d.parentID, defaultAssignee: a) }
                }
            }
            return true
        } catch {
            failure = message(of: error)
            return false
        }
    }

    func deleteTopic(_ id: Topic.ID) {
        act("Thema in den Papierkorb gelegt") { core.deleteTopic(id: id) }
    }

    func setTopicArchived(_ id: Topic.ID, _ archived: Bool) {
        act(archived ? "Thema archiviert" : "Thema zurückgeholt") { core.setTopicArchived(id: id, archived: archived) }
    }

    func findIcons(_ query: String) -> [String] {
        core.findIcons(query: query)
    }

    // MARK: People and trash

    func savePerson(_ old: Person.ID?, _ p: Person) throws {
        try act { try core.savePerson(oldCode: old, code: p.id, name: p.name, aliases: p.aliases, me: p.isMe) }
    }

    func deletePerson(_ id: Person.ID) {
        act("Person entfernt") { core.deletePerson(code: id) }
    }

    func restore(_ id: TrashItem.ID) {
        act("Wiederhergestellt") { core.restore(trashId: id) }
    }

    func purge(_ id: TrashItem.ID) {
        act { core.purge(trashId: id) }
    }

    func emptyTrash() {
        act { core.emptyTrash() }
    }

    // MARK: Tidying up

    func duplicates() -> [EntryPair] {
        _ = entries
        return core.duplicates().compactMap { p in
            entry(p.a).flatMap { a in entry(p.b).map { EntryPair(a: a, b: $0) } }
        }
    }

    func ignoreDuplicate(_ p: EntryPair) {
        act { core.ignoreDuplicate(a: p.a.id, b: p.b.id) }
    }

    func mergeDuplicate(_ p: EntryPair) async {
        await attempt { try await core.mergeEntries(a: p.a.id, b: p.b.id) }
    }

    func sameTopics() -> [TopicPair] {
        core.sameTopics().compactMap { p in
            topic(p.a).flatMap { a in topic(p.b).map { TopicPair(a: a, b: $0) } }
        }
    }

    func mergeTopics(_ p: TopicPair) {
        act("Themen zusammengelegt") { core.mergeTopics(keep: p.a.id, from: p.b.id) }
    }

    // MARK: AI

    func ask(_ question: String, archive: Bool = false) async {
        await attempt { try await core.ask(question: question, archive: archive) }
    }

    func stopAnswer() {
        core.stopAnswer()
    }

    func askAgain(archive: Bool) async {
        await attempt { try await core.askAgain(archive: archive) }
    }

    /// A model hears better when it knows the language; the app's is the best guess.
    var spokenLanguage: String { Bundle.main.preferredLocalizations.first?.hasPrefix("de") == true ? "de" : "en" }

    func transcribe(_ recording: Data) async throws -> String {
        try await core.transcribe(audio: recording, language: spokenLanguage)
    }

    /// Keeps an answer as a thought.
    func keepAnswer(_ id: ChatMessage.ID) {
        act("Als Gedanke gesichert") { _ = core.keepAnswer(message: id) }
    }

    func openChat(_ id: String?) {
        act { core.openChat(id: id) }
    }

    func deleteChat(_ id: String) {
        act { core.deleteChat(id: id) }
    }

    func summarize(_ topic: Topic.ID) async {
        await attempt { try await core.summarizeTopic(topic: topic) }
    }

    func suggestSteps(_ id: Entry.ID) async {
        await attempt {
            let n = try await core.suggestSteps(id: id)
            show(n == 0 ? String(localized: "Keine weiteren Schritte nötig") : String(localized: "\(Int(n)) Schritte ergänzt"), canUndo: n > 0)
        }
    }

    func structure(_ id: Entry.ID) async {
        await attempt { try await core.structure(id: id) }
    }

    /// Why the model on this iPhone cannot be used; nil when it can.
    var appleProblem: String? { AppleModel().unavailable() }

    var hasAIKey: Bool { core.hasAiKey() }

    func needsConsent(_ s: AISettings) -> Bool {
        core.needsConsent(settings: s.core)
    }

    /// `key`: nil leaves it as it is, an empty one deletes it.
    func setAI(_ s: AISettings, key: String? = nil, agreed: Bool = false) {
        do {
            try act { try core.setAi(settings: s.core, key: key, agreed: agreed) }
        } catch {
            failure = message(of: error)
        }
    }

    /// Tries a server without sending notes. Returns the settings that worked and the models on offer.
    func check(_ s: AISettings, key: String?) async throws -> (AISettings, [String]) {
        let r = try await core.checkServer(settings: s.core, key: key)
        var s = s
        if s.model.isEmpty { s.model = r.model }
        s.schemaInPrompt = !r.structured
        return (s, r.models)
    }

    func gatewayModels() async throws -> [String] {
        try await core.gatewayModels()
    }

    // MARK: Files

    func addFiles(_ files: [PickedFile], to owner: String) {
        for f in files {
            do {
                try act { try core.addFile(owner: owner, name: f.name, from: f.url.path(percentEncoded: false)) }
            } catch {
                failure = message(of: error)
            }
        }
    }

    /// Fetches the file if necessary. Returns a copy that carries its real name.
    func openFile(_ id: Resource.ID) async -> URL? {
        do {
            return URL(filePath: try await core.openFile(resource: id))
        } catch {
            failure = message(of: error)
            return nil
        }
    }

    /// Asks the gateway. Returns why it did not answer.
    func refreshStorage() async -> String? {
        do {
            try await core.refreshStorage()
            return nil
        } catch {
            return message(of: error)
        }
    }

    func freeSpace() async {
        await attempt {
            let freed = try await core.freeSpace()
            show(String(localized: "\(Int64(freed).formatted(.byteCount(style: .memory, spellsOutZero: false))) freigegeben"), canUndo: false)
        }
    }

    func export() -> PalaceArchive? {
        do {
            let x = try core.export()
            if x.leftOut > 0 {
                show(String(localized: "\(Int(x.leftOut)) Dateien sind zu groß oder nicht auf diesem iPhone und fehlen im Export"), canUndo: false)
            }
            return PalaceArchive(name: x.name, data: x.bytes)
        } catch {
            failure = message(of: error)
            return nil
        }
    }

    func importFile(_ url: URL) {
        do {
            let open = url.startAccessingSecurityScopedResource()
            defer { if open { url.stopAccessingSecurityScopedResource() } }
            let result = try act { try core.import(bytes: Data(contentsOf: url)) }
            show(result, canUndo: true)
        } catch {
            failure = message(of: error)
        }
    }

    var reminderTime: Date {
        get {
            let p = core.reminderTime().split(separator: ":").compactMap { Int($0) }
            return Calendar.current.date(bySettingHour: p.first ?? 9, minute: p.count > 1 ? p[1] : 0, second: 0, of: .now) ?? .now
        }
        set {
            let c = Calendar.current.dateComponents([.hour, .minute], from: newValue)
            core.setReminderTime(time: String(format: "%02d:%02d", c.hour ?? 9, c.minute ?? 0))
        }
    }

    // MARK: Devices

    /// What a scanned or pasted text is: nil = no complete code, true = from a paired device, false = an invitation.
    func readCode(_ text: String) -> Bool? {
        core.readCode(text: text)?.joins
    }

    /// Returns the recovery key when this is the first device of a new palace.
    func pair(code: String, name: String, recovery: String?) async throws -> String? {
        let result = try await core.pair(code: code, deviceName: name, recovery: recovery)
        refreshSync()
        return result == .first ? core.recoveryKey() : nil
    }

    var recoveryKey: String? { core.recoveryKey() }

    func newDeviceCode() async throws -> (text: String, until: Date) {
        let c = try await core.newDeviceCode()
        return (c.text, Date.now.addingTimeInterval(Double(c.seconds)))
    }

    func decide(_ device: Device.ID, accept: Bool) async {
        await attempt { try await core.decideDevice(device: device, accept: accept) }
    }

    func remove(_ device: Device.ID) async {
        await attempt { try await core.removeDevice(device: device) }
    }

    func renewKey() async throws -> String? {
        try await core.renewKey()
        return core.recoveryKey()
    }

    func unpair(everywhere: Bool) async {
        await attempt { try await core.unpair(everywhere: everywhere) }
    }

    func answerLoss(passOn: Bool) {
        act { core.answerLoss(passOn: passOn) }
    }

    func syncNow() async {
        _ = await core.syncOnce()
        core.startSync()
    }

    func networkChanged() async {
        await core.networkChanged()
    }
}

/// The core reports from its own threads.
private nonisolated final class CoreLink: Observer {
    @MainActor weak var store: PalaceStore?

    @MainActor init() {}

    func changed() {
        Task { @MainActor in store?.refreshSoon() }
    }

    func syncChanged() {
        Task { @MainActor in store?.refreshSync() }
    }
}
