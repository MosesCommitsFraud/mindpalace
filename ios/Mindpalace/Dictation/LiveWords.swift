import AVFAudio
import Foundation
import Speech

/// Writes along while something is said. This happens on the iPhone itself and asks nobody; the words that stay come from
/// the better model at the gateway. Where iOS cannot do it, the words appear at the end, all at once.
nonisolated enum LiveWords {
    /// Everything understood so far, again and again. Ends with the sound.
    static func follow(_ sound: AsyncStream<AnalyzerInput>, language: String, say: @MainActor @Sendable (String) -> Void) async throws {
        let current = Locale.current
        let wanted = current.language.languageCode?.identifier == language ? current : Locale(identifier: language)
        if SpeechTranscriber.isAvailable, let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) {
            let model = SpeechTranscriber(locale: locale, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
            try await follow(sound, with: model, text: \.text, say: say)
        } else if let locale = await DictationTranscriber.supportedLocale(equivalentTo: wanted) {
            // older iPhones
            try await follow(sound, with: DictationTranscriber(locale: locale, preset: .progressiveLongDictation), text: \.text, say: say)
        }
    }

    private static func follow<Model: SpeechModule>(
        _ sound: AsyncStream<AnalyzerInput>, with model: Model, text: @Sendable (Model.Result) -> AttributedString, say: @MainActor @Sendable (String) -> Void
    ) async throws {
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [model]) {
            // iOS loads the language once. A task of its own, so that the end of a short dictation does not end this too;
            // what is said meanwhile waits and is caught up with
            try await Task { try await request.downloadAndInstall() }.value
        }
        try Task.checkCancellation()
        guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [model], considering: Recording.format) else { return }
        let resampler = format == Recording.format ? nil : Resampler(from: Recording.format, to: format)
        let input = sound.compactMap { piece in
            guard let resampler else { return piece }
            return resampler.convert(piece.buffer).map { AnalyzerInput(buffer: $0) }
        }
        let analyzer = SpeechAnalyzer(modules: [model])
        try await withTaskCancellationHandler {
            try await analyzer.start(inputSequence: input)
            var settled = ""
            for try await result in model.results {
                let words = settled.dictated(String(text(result).characters))
                if result.isFinal { settled = words }
                await say(words)
            }
        } onCancel: {
            Task { await analyzer.cancelAndFinishNow() }
        }
    }
}
