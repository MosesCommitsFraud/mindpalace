import SwiftUI

/// The AI, wherever it shows itself: light points that lie on the page like a ball. They glint while it rests, follow
/// the voice while it listens, circle while it thinks and flash once when it is done.
struct Orb: View {
    enum Mood { case resting, listening, thinking, done, failed }

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scene
    @Environment(\.colorScheme) private var colorScheme
    let mood: Mood
    var size: CGFloat = 20
    /// How loud it was, 0 to 1, the latest last.
    var levels: [Float] = []
    @State private var field: OrbField
    @State private var touches = 0

    init(mood: Mood, size: CGFloat = 20, levels: [Float] = []) {
        self.mood = mood
        self.size = size
        self.levels = levels
        _field = State(initialValue: OrbField(across: size < 26 ? 5 : size < 40 ? 7 : size < 60 ? 9 : size < 150 ? 13 : 17))
    }

    var body: some View {
        // light shines only in the dark, and in a line of text the points are text
        let ink: Color? = colorScheme == .dark && size >= 28 ? nil : .ink
        TimelineView(.animation(minimumInterval: mood == .resting ? 1 / 24 : 1 / 60, paused: reduceMotion || scene != .active)) { time in
            let _ = field.step(to: time.date, mood: mood, levels: levels, still: reduceMotion)
            Canvas { context, canvas in
                // read here, so that every step draws anew
                _ = time.date
                field.draw(in: &context, size: canvas, ink: ink)
            }
        }
        .frame(width: size, height: size)
        .contentShape(.circle)
        .modifier(Ripples(isOn: size > 60, touches: $touches) { point in
            let r = size / 2
            field.touch(x: (point.x - size / 2) / r, y: (point.y - size / 2) / r)
        })
        .accessibilityHidden(true)
    }
}

/// A big orb answers a tap where it is touched.
private struct Ripples: ViewModifier {
    let isOn: Bool
    @Binding var touches: Int
    let touch: (CGPoint) -> Void

    func body(content: Content) -> some View {
        if isOn {
            content
                .onTapGesture(coordinateSpace: .local) { point in
                    touch(point)
                    touches += 1
                }
                .sensoryFeedback(.impact(flexibility: .soft, intensity: 0.7), trigger: touches)
        } else {
            content
        }
    }
}

/// The colours of light. Warm is the user's voice, cool is the AI.
enum Light {
    static let cool = SIMD3(0.78, 0.87, 1.0)
    static let warm = SIMD3(1.0, 0.80, 0.56)
    static let good = SIMD3(0.42, 0.96, 0.68)
    static let bad = SIMD3(1.0, 0.40, 0.38)

    static func color(_ c: SIMD3<Double>, _ brightness: Double) -> Color {
        // the brightest points burn white
        let c = c + (SIMD3(repeating: 1) - c) * max(0, brightness - 0.75) * 2.2
        return Color(.sRGB, red: min(1, c.x), green: min(1, c.y), blue: min(1, c.z), opacity: min(1, 0.09 + brightness))
    }
}

/// The light of every point. A point takes a moment to go dark, like phosphor, so one mood flows into the next.
@MainActor
final class OrbField {
    private struct Point {
        let x, y, z, seed: Double
    }

    private let points: [Point]
    private let pitch: Double
    private var light: [Double]
    private var tint = Light.cool
    private var last: Date?
    private var clock = 0.0
    private var mood = Orb.Mood.resting
    private var since = 0.0
    private var ripple: (x: Double, y: Double, at: Double)?

    init(across: Int) {
        let half = Double(across - 1) / 2
        let pitch = 1 / (half + 0.5)
        self.pitch = pitch
        points = (0..<across * across).compactMap { i in
            let (x, y) = ((Double(i % across) - half) * pitch, (Double(i / across) - half) * pitch)
            let r = x * x + y * y
            guard r <= 1 else { return nil }
            // the same every time, but without a pattern
            let noise = sin(Double(i) * 12.9898) * 43758.5453
            return Point(x: x, y: y, z: (1 - r).squareRoot(), seed: noise - noise.rounded(.down))
        }
        light = .init(repeating: 0, count: points.count)
    }

    func touch(x: Double, y: Double) {
        ripple = (x, y, clock)
    }

    func step(to now: Date, mood new: Orb.Mood, levels: [Float], still: Bool) {
        // after a pause it goes on where it was
        let dt = min(0.05, max(0, last.map { now.timeIntervalSince($0) } ?? 0))
        last = now
        clock += dt
        if new != mood { (mood, since) = (new, clock) }
        let goal = switch mood {
        case .resting, .thinking: Light.cool
        case .listening: Light.warm
        case .done: Light.good
        case .failed: Light.bad
        }
        tint += (goal - tint) * (still ? 1 : 1 - exp(-dt * 7))
        let bands = [band(tilt: 1.15 + 0.35 * sin(clock * 0.7), turn: clock * 0.9, head: clock * 4.1), band(tilt: -0.75, turn: 2 - clock * 0.6, head: -clock * 3.2)]
        for (i, p) in points.enumerated() {
            var goal = still ? pose(p) : target(p, bands: bands, levels: levels)
            if let ripple {
                let t = clock - ripple.at
                let d = hypot(p.x - ripple.x, p.y - ripple.y)
                goal += exp(-pow((d - t * 2.4) / 0.2, 2)) * max(0, 1 - t / 1.1)
            }
            let speed = goal > light[i] ? 26.0 : 5.5
            light[i] += (goal - light[i]) * (still ? 1 : 1 - exp(-dt * speed))
        }
        if let ripple, clock - ripple.at > 1.1 { self.ripple = nil }
    }

    /// Where it stands without motion.
    private func pose(_ p: Point) -> Double {
        switch mood {
        case .resting: p.seed > 0.7 ? 0.6 : 0.12
        case .thinking: abs(p.y) < 0.25 ? 0.85 : 0.15
        case .listening: abs(p.x) < 0.3 ? 0.85 : 0.2
        case .done, .failed: 0.35 + 0.45 * p.z
        }
    }

    private func target(_ p: Point, bands: [Band], levels: [Float]) -> Double {
        let t = clock - since
        switch mood {
        case .resting:
            let own = sin(clock * (0.8 + p.seed * 0.9) + p.seed * 40) * 0.5 + 0.5
            return pow(own, 9) * 0.9 + 0.10 * p.z * (0.75 + 0.25 * sin(clock * 0.9))
        case .thinking:
            // the far side shines through, faintly
            return bands.reduce(0.14 * p.z) { max($0, $1.light(p.x, p.y, p.z), 0.5 * $1.light(p.x, p.y, -p.z)) }
        case .listening:
            // the voice starts in the middle and runs to the sides
            let ago = Int(abs(p.x) * 11)
            let loud = ago < levels.count ? Double(levels[levels.count - 1 - ago]) : 0
            let height = 0.10 + 0.85 * loud * p.z.squareRoot()
            let over = max(0, abs(p.y) - height)
            return exp(-pow(over / 0.13, 2)) * (0.95 - 0.35 * abs(p.x)) + 0.05
        case .done:
            let r = hypot(p.x, p.y)
            return exp(-pow((r - t * 2.2) / 0.28, 2)) * 1.1 + (0.18 + 0.3 * p.z) * min(1, t * 2)
        case .failed:
            return (0.25 + 0.3 * p.z) + exp(-t * 4) * 0.7
        }
    }

    /// A comet on a great circle.
    private struct Band {
        let n, u, v: SIMD3<Double>
        let head: Double

        func light(_ x: Double, _ y: Double, _ z: Double) -> Double {
            let p = SIMD3(x, y, z)
            let off = (p * n).sum()
            guard abs(off) < 0.6 else { return 0 }
            let angle = atan2((p * v).sum(), (p * u).sum())
            var lag = ((head - angle) / (2 * .pi)).truncatingRemainder(dividingBy: 1)
            if lag < 0 { lag += 1 }
            // the tail always lies behind the way it flies
            return exp(-pow(off / 0.24, 2)) * pow(1 - lag, 2.4)
        }
    }

    private func band(tilt: Double, turn: Double, head: Double) -> Band {
        let u = SIMD3(cos(turn), 0, sin(turn))
        let v = SIMD3(-sin(turn) * sin(tilt), cos(tilt), cos(turn) * sin(tilt))
        let n = SIMD3(u.y * v.z - u.z * v.y, u.z * v.x - u.x * v.z, u.x * v.y - u.y * v.x)
        // backwards is the same circle seen from behind
        return head < 0 ? Band(n: n, u: u, v: -v, head: -head) : Band(n: n, u: u, v: v, head: head)
    }

    /// In one ink, or in light.
    func draw(in context: inout GraphicsContext, size: CGSize, ink: Color?) {
        let r = min(size.width, size.height) / 2
        let color: Color? = switch mood {
        case .done where ink != nil: .success
        case .failed where ink != nil: .danger
        default: ink
        }
        for (p, l) in zip(points, light) {
            let l = min(1.15, l)
            let dot = r * pitch * (0.24 + 0.08 * p.z + 0.12 * l)
            let center = CGPoint(x: size.width / 2 + p.x * r, y: size.height / 2 + p.y * r)
            func circle(_ radius: Double) -> Path { Path(ellipseIn: CGRect(x: center.x - radius, y: center.y - radius, width: 2 * radius, height: 2 * radius)) }
            if let color {
                context.fill(circle(dot * 1.15), with: .color(color.opacity(0.14 + 0.86 * min(1, l))))
            } else {
                if l > 0.3 { context.fill(circle(dot * 2.6), with: .color(Light.color(tint, 0).opacity(0.24 * l))) }
                context.fill(circle(dot), with: .color(Light.color(tint, l)))
            }
        }
    }
}

/// The dictation mark of the desktop app (`level_plate` in crates/app/src/dotscope.rs): a dark pill with bars that
/// follow the voice, and a spinner while it becomes text.
struct VoicePill: View {
    let level: Float
    let isReading: Bool
    @State private var voice = Voice()

    private static let size = CGSize(width: 104, height: 38)
    private static let bars = 9

    var body: some View {
        TimelineView(.animation) { time in
            Canvas { context, size in
                let now = time.date.timeIntervalSinceReferenceDate
                let white = GraphicsContext.Shading.color(.white.opacity(0.9))
                if isReading {
                    let turn = now.truncatingRemainder(dividingBy: 1 / 1.1) * 1.1
                    let arc = Path { $0.addArc(center: CGPoint(x: size.width / 2, y: size.height / 2), radius: 8.5, startAngle: .degrees(360 * turn), endAngle: .degrees(360 * turn + 270), clockwise: false) }
                    return context.stroke(arc, with: white, style: StrokeStyle(lineWidth: 2.2, lineCap: .round))
                }
                let loud = voice.follow(Double(level), now)
                let (width, gap) = (3.4, 4.4)
                let left = (size.width - Double(Self.bars) * width - Double(Self.bars - 1) * gap) / 2
                for i in 0..<Self.bars {
                    let wobble = 0.45 + 0.55 * abs(sin(now.truncatingRemainder(dividingBy: 1000) * 7 + Double(i) * 0.9))
                    let middle = 1 - abs(Double(i) - Double(Self.bars - 1) / 2) / Double(Self.bars)
                    let height = max(width, size.height * 0.72 * loud * wobble * middle)
                    let bar = CGRect(x: left + Double(i) * (width + gap), y: (size.height - height) / 2, width: width, height: height)
                    context.fill(Path(roundedRect: bar, cornerRadius: width / 2), with: white)
                }
            }
        }
        .frame(width: Self.size.width, height: Self.size.height)
        .background(Color(white: 0.09), in: .capsule)
        .overlay { Capsule().strokeBorder(.white.opacity(0.1)) }
    }

    /// The level comes in steps; the bars move smoothly between them.
    private final class Voice {
        private var level = 0.0
        private var last = 0.0

        func follow(_ goal: Double, _ now: Double) -> Double {
            let dt = min(0.05, max(0, now - last))
            last = now
            level += (goal - level) * (1 - exp(-dt * (goal > level ? 30 : 10)))
            return level
        }
    }
}
