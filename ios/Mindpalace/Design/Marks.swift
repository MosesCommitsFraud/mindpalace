import SwiftUI

extension Priority {
    /// The marks of Apple's Reminders; what is urgent gets a sign of its own.
    var icon: String {
        switch self {
        case .none: "minus"
        case .low: "exclamationmark"
        case .medium: "exclamationmark.2"
        case .high: "exclamationmark.3"
        case .urgent: "exclamationmark.triangle.fill"
        }
    }

    var color: Color {
        switch self {
        case .none, .low, .medium: .inkMuted
        case .high: .warning
        case .urgent: .danger
        }
    }
}

/// Rising bars, and a red square for what is urgent: the marks of the desktop app.
struct PriorityMark: View {
    let priority: Priority
    @ScaledMetric(relativeTo: .subheadline) private var size = 14

    var body: some View {
        Group {
            if priority == .urgent {
                Image(systemName: "exclamationmark.square.fill")
                    .font(.system(size: size * 1.15))
                    .foregroundStyle(.danger)
            } else {
                HStack(alignment: .bottom, spacing: size * 0.14) {
                    ForEach(1..<4) { bar in
                        Capsule()
                            .fill(bar <= priority.rawValue ? Color.ink : .ink.opacity(0.18))
                            .frame(width: size * 0.2, height: size * Double(bar) / 3)
                    }
                }
                .frame(height: size)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(priority.label))
    }
}

/// A person's code in a colour of its own, the same one as on the PC.
struct PersonTag: View {
    let code: Person.ID
    var style = Font.TextStyle.caption2

    var body: some View {
        let (back, text) = Palette.person(code)
        Text(verbatim: code)
            .font(.mono(style, weight: .medium))
            .foregroundStyle(text)
            .padding(.horizontal, 5)
            .padding(.vertical, 2)
            .background(back, in: .rect(cornerRadius: 5))
    }
}

/// The mark and the name, as at the top of the desktop app.
struct Wordmark: View {
    var body: some View {
        HStack(spacing: 9) {
            Image(.logo).resizable().frame(width: 26, height: 26)
            Text(verbatim: "MINDPALACE")
                .font(.ui(.body, weight: .bold))
                .kerning(2)
                .fixedSize()
        }
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "Mindpalace"))
    }
}

/// While the AI works.
struct WorkingDots: View {
    @ScaledMetric(relativeTo: .footnote) private var size = 17

    var body: some View {
        Orb(mood: .thinking, size: min(size, 25))
    }
}

/// The box in front of a task, filled with ink once it is done. It lights up for a moment, as on the PC.
struct CheckBox: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let done: Bool
    var urgent = false
    var size: CGFloat = 22
    @State private var glow = 0.0

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.29, style: .continuous)
        ZStack {
            shape.strokeBorder(urgent ? Color.danger : .ink.opacity(0.32), lineWidth: 1.4)
                .opacity(done ? 0 : 1)
            shape.fill(Color.ink)
                .shadow(color: .ink.opacity(0.5 * glow), radius: size * 0.45)
                .scaleEffect(done ? 1 : 0.6)
                .opacity(done ? 1 : 0)
            Image(systemName: "checkmark")
                .font(.system(size: size * 0.55, weight: .bold))
                .foregroundStyle(.onInk)
                .scaleEffect(done ? 1 : 0.3)
                .opacity(done ? 1 : 0)
        }
        .frame(width: size, height: size)
        .animation(reduceMotion ? nil : .spring(duration: 0.32, bounce: 0.35), value: done)
        .onChange(of: done) { _, now in
            guard now, !reduceMotion else { return glow = 0 }
            glow = 1
            withAnimation(.easeOut(duration: 0.7)) { glow = 0 }
        }
    }
}

/// Draws the line through a finished title from its first word to its last, over all its lines.
nonisolated struct StrikeOut: TextRenderer, Animatable {
    var progress: Double

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        for line in layout { context.draw(line) }
        guard progress > 0 else { return }
        let bounds = layout.map(\.typographicBounds)
        var rest = bounds.reduce(0) { $0 + $1.width } * progress
        for b in bounds where rest > 0 {
            var path = Path()
            let y = b.origin.y - b.ascent * 0.3
            path.move(to: CGPoint(x: b.origin.x, y: y))
            path.addLine(to: CGPoint(x: b.origin.x + min(rest, b.width), y: y))
            context.stroke(path, with: .foreground, lineWidth: 1.4)
            rest -= b.width
        }
    }
}
