import AVFAudio
import SwiftUI

/// Starts a dictation. Always there; without a speech model it says what is missing.
struct MicButton: View {
    @Environment(PalaceStore.self) private var store
    let dictation: Dictation
    @Binding var text: String
    @State private var explains = false

    var body: some View {
        Button {
            if store.dictationReady {
                Task { await dictation.start(into: $text, language: store.spokenLanguage) }
            } else {
                explains = true
            }
        } label: {
            RoundIcon(icon: "microphone", style: .plain)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Diktieren")
        .alert("Diktieren ist noch nicht eingerichtet", isPresented: $explains) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Das Sprachmodell läuft über dein Gateway, wie die KI. Dafür muss es unter „Mehr“ und „Geräte“ gekoppelt sein, Version 0.3.0 haben und in seinen Einstellungen bei DICTATION_BASE_URL das Sprachmodell kennen.")
        }
    }
}

/// Takes the place of the controls while a dictation runs: give up, how loud it is, stop, and send right away.
struct DictationBar: View {
    let dictation: Dictation
    let finish: (_ send: Bool) -> Void

    private var sending: Bool? {
        if case .transcribing(let send) = dictation.phase { send } else { nil }
    }

    var body: some View {
        HStack(spacing: 6) {
            Button { dictation.cancel() } label: { RoundIcon(icon: "xmark", style: .plain) }
                .accessibilityLabel("Aufnahme verwerfen")
            if case .failed(let problem, let canRetry) = dictation.phase {
                DictationProblem(text: problem, retry: canRetry ? { finish(false) } : nil)
            } else {
                Spacer(minLength: 0)
                VoicePill(level: dictation.phase == .recording ? dictation.levels.last ?? 0 : 0, isReading: sending != nil)
                    .accessibilityElement()
                    .accessibilityLabel(sending == nil ? "Aufnahme läuft" : "Wird umgewandelt")
                Text(Duration.seconds(dictation.seconds), format: .time(pattern: .minuteSecond))
                    .font(.ui(.footnote, weight: .medium))
                    .monospacedDigit()
                    .foregroundStyle(.inkMuted)
                    .fixedSize()
                Spacer(minLength: 0)
                DictationEnd(finish: finish)
                    .disabled(dictation.phase != .recording)
                    .opacity(sending == nil ? 1 : 0.35)
            }
        }
        .buttonStyle(.plain)
        .modifier(DictationWatch(dictation: dictation))
    }
}

/// Stop puts the words into the field, send lets them go right away.
private struct DictationEnd: View {
    let finish: (_ send: Bool) -> Void

    var body: some View {
        HStack(spacing: 2) {
            Button { finish(false) } label: { RoundIcon(icon: "stop.fill", style: .record) }
                .accessibilityLabel("Aufnahme beenden")
                .accessibilityHint("Der Text kommt in das Feld, du kannst ihn noch ändern.")
            Button { finish(true) } label: { RoundIcon(icon: "arrow.up", style: .filled) }
                .accessibilityLabel("Senden")
        }
    }
}

private struct DictationProblem: View {
    let text: String
    let retry: (() -> Void)?

    var body: some View {
        Text(verbatim: text)
            .font(.ui(.footnote))
            .foregroundStyle(.danger)
            .lineLimit(3)
            .frame(maxWidth: .infinity, alignment: .leading)
        if let retry {
            Button("Umwandeln", action: retry)
                .font(.ui(.subheadline, weight: .semibold))
                .padding(.horizontal, 10)
                .frame(minHeight: 44)
        }
    }
}

/// Feels like recording, keeps the display on, and ends when the phone needs the microphone for something else.
private struct DictationWatch: ViewModifier {
    @Environment(\.scenePhase) private var scene
    let dictation: Dictation

    func body(content: Content) -> some View {
        let isRecording = dictation.phase == .recording
        content
            .sensoryFeedback(trigger: isRecording) { _, now in now ? .start : .stop }
            .onChange(of: scene) { _, now in
                if now == .background { dictation.interrupt() }
            }
            .onReceive(NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)) { _ in dictation.interrupt() }
            .onChange(of: isRecording, initial: true) { _, now in UIApplication.shared.isIdleTimerDisabled = now }
            .onDisappear { UIApplication.shared.isIdleTimerDisabled = false }
    }
}
