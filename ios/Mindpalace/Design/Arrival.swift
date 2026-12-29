import SwiftUI

/// Text that comes in from its first letter to its last, each one out of a slight blur.
nonisolated private struct ArrivingText: TextRenderer, Animatable {
    var progress: Double

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        let letters = layout.reduce(0) { $0 + $1.reduce(0) { $0 + $1.count } }
        // so many letters are on their way at once
        let front = 14.0
        let head = progress * (Double(letters) + front)
        var i = 0.0
        for line in layout {
            for run in line {
                for letter in run {
                    let there = min(1, max(0, (head - i) / front))
                    i += 1
                    guard there > 0 else { continue }
                    if there == 1 {
                        context.draw(letter)
                    } else {
                        var c = context
                        c.opacity = there
                        c.translateBy(x: 0, y: (1 - there) * 5)
                        c.addFilter(.blur(radius: (1 - there) * 3))
                        c.draw(letter)
                    }
                }
            }
        }
    }
}

/// When a part of an answer comes in. nil: it was there before.
struct ArrivalTime: Equatable {
    var delay: Double
    var duration: Double

    /// One after the other in the pace of quick reading, and never so slow that one has to wait for the end.
    static func plan(_ lengths: [Int]) -> (parts: [ArrivalTime], end: Double) {
        let pace = min(0.007, 1.8 / Double(max(1, lengths.reduce(0, +))))
        var at = 0.05
        let parts = lengths.map { n in
            let part = ArrivalTime(delay: at, duration: 0.25 + Double(n) * pace)
            at += 0.06 + Double(n) * pace
            return part
        }
        return (parts, at)
    }
}

extension View {
    func arrives(_ time: ArrivalTime?) -> some View { modifier(TextArrival(time: time)) }

    /// Comes up into its place, for everything that is not text.
    func risesIn(after delay: Double?) -> some View { modifier(RisesIn(delay: delay)) }
}

private struct TextArrival: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let time: ArrivalTime?
    @State private var progress = 0.0
    @State private var isThere = false

    func body(content: Content) -> some View {
        if let time, !isThere, !reduceMotion {
            content
                .textRenderer(ArrivingText(progress: progress))
                .onAppear {
                    withAnimation(.linear(duration: time.duration).delay(time.delay)) { progress = 1 } completion: { isThere = true }
                }
        } else {
            content
        }
    }
}

private struct RisesIn: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let delay: Double?
    @State private var isThere = false

    func body(content: Content) -> some View {
        let hidden = delay != nil && !isThere
        content
            .opacity(hidden ? 0 : 1)
            .offset(y: hidden && !reduceMotion ? 14 : 0)
            .onAppear {
                guard let delay else { return }
                withAnimation(.spring(duration: 0.5, bounce: 0.15).delay(reduceMotion ? 0 : delay)) { isThere = true }
            }
    }
}
