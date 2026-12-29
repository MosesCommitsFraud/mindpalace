import AVFAudio
import Foundation
import Observation

/// One recording at a time: into a file, over the gateway to the speech model, and back as text. The file is gone as
/// soon as its text is here.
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

    @ObservationIgnored private var recorder: AVAudioRecorder?
    @ObservationIgnored private var meter: Task<Void, Never>?
    @ObservationIgnored private var attempt = 0
    private let file = URL.temporaryDirectory.appending(path: "dictation-\(UUID().uuidString).wav")

    var isActive: Bool { phase != .idle }

    func start() async {
        guard phase == .idle else { return }
        guard await AVAudioApplication.requestRecordPermission() else {
            phase = .failed(String(localized: "Mindpalace darf das Mikrofon nicht benutzen. Erlaube es in den Einstellungen von iOS unter „Apps“ und „Mindpalace“."), canRetry: false)
            return
        }
        attempt += 1
        let mine = attempt
        levels = .init(repeating: 0, count: Self.bars)
        seconds = 0
        phase = .starting
        do {
            let recorder = try await Microphone.shared.open(file)
            // given up in the meantime
            guard mine == attempt else { return await Microphone.shared.close(recorder) }
            self.recorder = recorder
            phase = .recording
            meter = Task { await listen() }
        } catch {
            if mine == attempt {
                phase = .failed(String(localized: "Die Aufnahme lässt sich nicht starten: \(error.localizedDescription)"), canRetry: false)
            }
        }
    }

    private func listen() async {
        while phase == .recording, let recorder {
            recorder.updateMeters()
            // the same scale as on the PC, where speech is about -45 to -15 decibels
            let level = min(1, max(0, (recorder.averagePower(forChannel: 0) + 60) / 45))
            levels = levels.dropFirst() + [level]
            seconds = Int(recorder.currentTime)
            if recorder.currentTime >= Self.limit || !recorder.isRecording { return interrupt() }
            guard (try? await Task.sleep(for: .milliseconds(70))) != nil else { return }
        }
    }

    /// A call, another app or the time limit ended the recording. What was said is kept.
    func interrupt() {
        guard phase == .recording else { return }
        let full = seconds >= Int(Self.limit)
        close()
        phase = .failed(full ? String(localized: "Mehr als 5 Minuten gehen nicht am Stück.") : String(localized: "Die Aufnahme wurde unterbrochen."), canRetry: true)
    }

    /// Ends the recording, or tries again with the one that is there. nil when there is no text; the phase says why.
    func finish(send: Bool, with store: PalaceStore) async -> String? {
        switch phase {
        case .recording, .failed(_, canRetry: true): break
        default: return nil
        }
        close()
        attempt += 1
        let mine = attempt
        phase = .transcribing(send: send)
        do {
            let text = try await store.transcribe(Data(contentsOf: file))
            // given up in the meantime
            guard mine == attempt else { return nil }
            guard !text.isEmpty else {
                discard()
                phase = .failed(String(localized: "Es war nichts zu verstehen."), canRetry: false)
                return nil
            }
            cancel()
            return text
        } catch {
            if mine == attempt { phase = .failed(message(of: error), canRetry: true) }
            return nil
        }
    }

    func cancel() {
        attempt += 1
        close()
        discard()
        phase = .idle
    }

    private func close() {
        meter?.cancel()
        meter = nil
        guard let recorder else { return }
        // the file is complete once this returns
        recorder.stop()
        self.recorder = nil
        Task { await Microphone.shared.close(recorder) }
    }

    private func discard() {
        try? FileManager.default.removeItem(at: file)
    }
}

/// Opening the microphone can take a moment, so it happens away from the main thread, and one after the other.
private actor Microphone {
    static let shared = Microphone()
    private var current: ObjectIdentifier?

    func open(_ file: URL) throws -> sending AVAudioRecorder {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record, mode: .default)
        try session.setActive(true)
        // what speech models work with; more would only take longer to send
        let recorder = try AVAudioRecorder(url: file, settings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16_000, AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
        ])
        recorder.isMeteringEnabled = true
        guard recorder.record() else { throw CocoaError(.fileWriteUnknown) }
        current = ObjectIdentifier(recorder)
        return recorder
    }

    /// Lets music go on, unless the next recording has already begun.
    func close(_ recorder: sending AVAudioRecorder) {
        if recorder.isRecording { recorder.stop() }
        guard current == ObjectIdentifier(recorder) else { return }
        current = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

extension String {
    /// Adds dictated words to what is there already.
    mutating func dictate(_ words: String) {
        if let last, !last.isWhitespace { append(" ") }
        append(words)
    }
}
