import AVFAudio
import Observation
import SwiftUI

/// One recording at a time: into a file, over the gateway to the speech model, and back as text. The file is gone as
/// soon as its text is here. Until then the field shows what the iPhone itself understands.
@Observable
final class Dictation {
    enum Phase: Equatable {
        case idle, starting, recording
        case transcribing(send: Bool)
        /// `canRetry`: the recording is still there.
        case failed(String, canRetry: Bool)
    }

    /// Longer ones take too long and are hard to correct.
    static let limit: TimeInterval = 300
    static let bars = 72

    private(set) var phase = Phase.idle
    /// How loud it was, 0 to 1, the latest last.
    private(set) var levels = [Float](repeating: 0, count: bars)
    private(set) var seconds = 0

    @ObservationIgnored private var recording: Recording?
    @ObservationIgnored private var meter: Task<Void, Never>?
    @ObservationIgnored private var listener: Task<Void, Never>?
    /// Where the words go, what stood there before, and the words that stand there now.
    @ObservationIgnored private var field: Binding<String>?
    @ObservationIgnored private var before = ""
    @ObservationIgnored private var heard = ""
    @ObservationIgnored private var attempt = 0
    private let file = URL.temporaryDirectory.appending(path: "dictation-\(UUID().uuidString).wav")

    var isActive: Bool { phase != .idle }

    func start(into field: Binding<String>, language: String) async {
        guard phase == .idle else { return }
        guard await AVAudioApplication.requestRecordPermission() else {
            phase = .failed(String(localized: "Mindpalace darf das Mikrofon nicht benutzen. Erlaube es in den Einstellungen von iOS unter „Apps“ und „Mindpalace“."), canRetry: false)
            return
        }
        attempt += 1
        let mine = attempt
        levels = .init(repeating: 0, count: Self.bars)
        seconds = 0
        (self.field, before, heard) = (field, field.wrappedValue, "")
        phase = .starting
        do {
            let recording = try await Microphone.shared.open(file)
            // given up in the meantime
            guard mine == attempt else { return await Microphone.shared.close(recording) }
            self.recording = recording
            phase = .recording
            meter = Task { await measure() }
            listener = Task { [weak self, sound = recording.sound] in
                // without it the words come at the end
                try? await LiveWords.follow(sound, language: language) { words in
                    if let self, self.phase == .recording, mine == self.attempt { self.write(words) }
                }
            }
        } catch {
            if mine == attempt {
                phase = .failed(String(localized: "Die Aufnahme lässt sich nicht starten: \(error.localizedDescription)"), canRetry: false)
            }
        }
    }

    private func measure() async {
        while phase == .recording, let recording {
            levels = levels.dropFirst() + [recording.level]
            seconds = Int(recording.seconds)
            if recording.seconds >= Self.limit { return interrupt() }
            // headphones came or went
            if !recording.isRunning, (try? recording.start()) == nil { return interrupt() }
            guard (try? await Task.sleep(for: .milliseconds(70))) != nil else { return }
        }
    }

    /// Puts the words behind what stood in the field, in place of the ones before.
    private func write(_ words: String) {
        guard let field else { return }
        let now = field.wrappedValue
        // something was typed in front of them meanwhile
        if now != before.dictated(heard), now.hasSuffix(heard) { before = String(now.dropLast(heard.count)) }
        heard = words
        field.wrappedValue = before.dictated(words)
    }

    /// A call, another app or the time limit ended the recording. What was said is kept.
    func interrupt() {
        guard phase == .recording else { return }
        let full = seconds >= Int(Self.limit)
        close()
        phase = .failed(full ? String(localized: "Mehr als 5 Minuten gehen nicht am Stück.") : String(localized: "Die Aufnahme wurde unterbrochen."), canRetry: true)
    }

    /// Ends the recording, or tries again with the one that is there. False when there is no text; the phase says why.
    func finish(send: Bool, with store: PalaceStore) async -> Bool {
        switch phase {
        case .recording, .failed(_, canRetry: true): break
        default: return false
        }
        close()
        attempt += 1
        let mine = attempt
        phase = .transcribing(send: send)
        do {
            let text = try await store.transcribe(Data(contentsOf: file))
            // given up in the meantime
            guard mine == attempt else { return false }
            guard !text.isEmpty || !heard.isEmpty else {
                discard()
                phase = .failed(String(localized: "Es war nichts zu verstehen."), canRetry: false)
                return false
            }
            if !text.isEmpty { write(text) }
            cancel(keepsWords: true)
            return true
        } catch {
            if mine == attempt { phase = .failed(message(of: error), canRetry: true) }
            return false
        }
    }

    /// The words go with the recording, unless they are to stay or are all that is left of it.
    func cancel(keepsWords: Bool = false) {
        attempt += 1
        close()
        discard()
        if case .failed = phase {} else if !keepsWords && !heard.isEmpty { write("") }
        (field, before, heard) = (nil, "", "")
        phase = .idle
    }

    private func close() {
        meter?.cancel()
        meter = nil
        listener?.cancel()
        listener = nil
        guard let recording else { return }
        recording.stop()
        self.recording = nil
        Task { await Microphone.shared.close(recording) }
    }

    private func discard() {
        try? FileManager.default.removeItem(at: file)
    }
}

/// Opening the microphone can take a moment, so it happens away from the main thread, and one after the other.
private actor Microphone {
    static let shared = Microphone()
    private var current: ObjectIdentifier?

    func open(_ file: URL) throws -> Recording {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record, mode: .default)
        try session.setActive(true)
        let recording = try Recording(to: file)
        try recording.start()
        current = ObjectIdentifier(recording)
        return recording
    }

    /// Lets music go on, unless the next recording has already begun.
    func close(_ recording: Recording) {
        recording.stop()
        guard current == ObjectIdentifier(recording) else { return }
        current = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

extension String {
    /// With dictated words behind it.
    nonisolated func dictated(_ words: String) -> String {
        guard let last, let first = words.first, !last.isWhitespace, !first.isWhitespace, !".,;:!?".contains(first) else { return self + words }
        return self + " " + words
    }
}
