import SwiftUI

/// Priority as rising dot columns, like the PC app: up to three lit, "Dringend" lights all of them in red.
struct PriorityMark: View {
    let priority: Priority
    @ScaledMetric(relativeTo: .body) private var size = 15

    var body: some View {
        // read here: a change of the colour scheme redraws what the body itself has read
        let color: Color = priority == .urgent ? .danger : .ink
        let unlit = Color.ink.opacity(0.15)
        Canvas { context, canvas in
            let gap = canvas.height * 0.09
            let cell = (canvas.height - 3 * gap) / 4
            let lit = min(priority.rawValue, 3)
            for column in 0..<3 {
                let height = Int((Double((column + 1) * 4) / 3).rounded(.up))
                for row in 0..<height {
                    let rect = CGRect(
                        x: CGFloat(column) * (cell + gap), y: canvas.height - cell - CGFloat(row) * (cell + gap),
                        width: cell, height: cell)
                    context.fill(
                        Path(roundedRect: rect, cornerRadius: cell * 0.3),
                        with: .color(column < lit ? color : unlit))
                }
            }
        }
        .frame(width: size * 0.75, height: size)
        .accessibilityLabel(Text(priority.label))
    }
}

/// Three dots that breathe while the AI works.
struct WorkingDots: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 20, paused: reduceMotion)) { timeline in
            let time = timeline.date.timeIntervalSinceReferenceDate
            HStack(spacing: 3) {
                ForEach(0..<3, id: \.self) { i in
                    RoundedRectangle(cornerRadius: 1.2)
                        .frame(width: 4, height: 4)
                        .opacity(reduceMotion ? 0.6 : 0.2 + 0.8 * pow(max(0, sin(time * 4 - Double(i) * 0.9)), 2))
                }
            }
        }
        .foregroundStyle(.ink)
        .accessibilityHidden(true)
    }
}

/// The app's three stacked cards as a dot matrix, lit from back to front.
struct DotCards: View {
    private static let columns = 21
    private static let rows = 17

    /// Brightness of a cell: the front card covers the middle one, which covers the back one.
    private static func level(_ x: Int, _ y: Int) -> Double {
        func inside(_ left: Int, _ top: Int, _ right: Int, _ bottom: Int) -> Bool {
            guard (left...right).contains(x), (top...bottom).contains(y) else { return false }
            return !((x == left || x == right) && (y == top || y == bottom))
        }
        let off = 0.06
        if inside(1, 9, 19, 16) { return 0.9 }
        // a dark seam keeps the cards apart
        if inside(0, 8, 20, 17) { return off }
        if inside(3, 5, 17, 10) { return 0.45 }
        if inside(2, 4, 18, 11) { return off }
        if inside(5, 1, 15, 6) { return 0.22 }
        return off
    }

    var body: some View {
        let ink = Color.ink
        Canvas { context, size in
            let pitch = min(size.width / CGFloat(Self.columns), size.height / CGFloat(Self.rows))
            let cell = pitch * 0.74
            let left = (size.width - pitch * CGFloat(Self.columns)) / 2
            for y in 0..<Self.rows {
                for x in 0..<Self.columns {
                    let rect = CGRect(x: left + CGFloat(x) * pitch, y: CGFloat(y) * pitch, width: cell, height: cell)
                    context.fill(
                        Path(roundedRect: rect, cornerRadius: cell * 0.3),
                        with: .color(ink.opacity(Self.level(x, y))))
                }
            }
        }
        .accessibilityHidden(true)
    }
}
