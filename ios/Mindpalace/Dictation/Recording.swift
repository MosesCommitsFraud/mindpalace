import AVFAudio
import Foundation
import Speech
import Synchronization

/// One recording: every piece of sound goes into the file for the gateway and at the same time to whoever listens along.
/// The sound arrives on a thread of its own, everything it touches lies behind the lock.
nonisolated final class Recording: @unchecked Sendable {
    /// What speech models work with; more would only take longer to send.
    static let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true)!

    private struct State {
        var level: Float = 0
        var frames: AVAudioFramePosition = 0
        var isOpen = true
        var isBroken = false
    }

    let sound: AsyncStream<AnalyzerInput>
    private let pass: AsyncStream<AnalyzerInput>.Continuation
    private let engine = AVAudioEngine()
    private let file: AVAudioFile
    private let state = Mutex(State())

    init(to url: URL) throws {
        file = try AVAudioFile(forWriting: url, settings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16_000, AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
        ], commonFormat: .pcmFormatInt16, interleaved: true)
        (sound, pass) = AsyncStream.makeStream()
    }

    var isRunning: Bool {
        #if DEBUG
        if UserDefaults.standard.string(forKey: "voice") != nil { return true }
        #endif
        return engine.isRunning && !state.withLock(\.isBroken)
    }
    /// 0 to 1.
    var level: Float { state.withLock(\.level) }
    var seconds: TimeInterval { Double(state.withLock(\.frames)) / Self.format.sampleRate }

    /// Also goes on after headphones came or went: the engine stops then, and the microphone may sound different.
    func start() throws {
        #if DEBUG
        // launch argument for trying out without a microphone: -voice /path/to/speech.wav
        if let path = UserDefaults.standard.string(forKey: "voice") { return try play(AVAudioFile(forReading: URL(filePath: path))) }
        #endif
        let input = engine.inputNode
        input.removeTap(onBus: 0)
        let natural = input.outputFormat(forBus: 0)
        guard natural.sampleRate > 0, natural.channelCount > 0, let resampler = Resampler(from: natural, to: Self.format) else {
            throw CocoaError(.featureUnsupported)
        }
        input.installTap(onBus: 0, bufferSize: 2048, format: natural) { [weak self] buffer, _ in
            if let piece = resampler.convert(buffer) { self?.take(piece) }
        }
        engine.prepare()
        try engine.start()
    }

    /// The file is complete once this returns.
    func stop() {
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        state.withLock {
            guard $0.isOpen else { return }
            $0.isOpen = false
            file.close()
        }
        pass.finish()
    }

    #if DEBUG
    private func play(_ speech: sending AVAudioFile) throws {
        guard let resampler = Resampler(from: speech.processingFormat, to: Self.format) else { throw CocoaError(.featureUnsupported) }
        Task.detached { [weak self] in
            while speech.framePosition < speech.length, let piece = AVAudioPCMBuffer(pcmFormat: speech.processingFormat, frameCapacity: 2048) {
                try speech.read(into: piece)
                if let small = resampler.convert(piece) { self?.take(small) }
                try await Task.sleep(for: .seconds(Double(piece.frameLength) / speech.processingFormat.sampleRate))
            }
        }
    }
    #endif

    private func take(_ piece: AVAudioPCMBuffer) {
        let level = Self.level(of: piece)
        let isOpen = state.withLock {
            guard $0.isOpen else { return false }
            do {
                try file.write(from: piece)
                $0.frames += AVAudioFramePosition(piece.frameLength)
            } catch {
                $0.isBroken = true
            }
            $0.level = level
            return true
        }
        if isOpen { pass.yield(AnalyzerInput(buffer: piece)) }
    }

    /// The same scale as on the PC, where speech is about -45 to -15 decibels.
    private static func level(of piece: AVAudioPCMBuffer) -> Float {
        guard let samples = piece.int16ChannelData?[0], piece.frameLength > 0 else { return 0 }
        var sum: Float = 0
        for i in 0..<Int(piece.frameLength) {
            let s = Float(samples[i]) / 32768
            sum += s * s
        }
        let decibels = 10 * log10(max(sum / Float(piece.frameLength), 1e-10))
        return min(1, max(0, (decibels + 60) / 45))
    }
}

/// Turns sound from one format into another, piece by piece. Used by one thread at a time.
nonisolated final class Resampler: @unchecked Sendable {
    private let converter: AVAudioConverter
    private let target: AVAudioFormat

    init?(from source: AVAudioFormat, to target: AVAudioFormat) {
        guard let converter = AVAudioConverter(from: source, to: target) else { return nil }
        self.converter = converter
        self.target = target
    }

    func convert(_ piece: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let room = Double(piece.frameLength) * target.sampleRate / piece.format.sampleRate
        guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: AVAudioFrameCount(room) + 64) else { return nil }
        // the converter asks for more until it is told that there is none
        nonisolated(unsafe) var next: AVAudioPCMBuffer? = piece
        let status = converter.convert(to: out, error: nil) { _, state in
            defer { next = nil }
            state.pointee = next == nil ? .noDataNow : .haveData
            return next
        }
        return status == .error || out.frameLength == 0 ? nil : out
    }
}
