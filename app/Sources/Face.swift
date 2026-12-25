import AppKit
import SwiftUI

extension Ronin.Mood {
    var color: Color { switch self { case .idle: .white; case .listening: Color(red: 0.36, green: 0.9, blue: 0.55); case .thinking: Color(red: 0.74, green: 0.62, blue: 1); case .working: Color(red: 0.45, green: 0.72, blue: 1); case .speaking: Color(red: 0.35, green: 0.9, blue: 0.92); case .asking: Color(red: 1, green: 0.76, blue: 0.3) } }
}

/// His face: a straw hat with two eyes under it. Everything is drawn on a square of 100 by 100, so it is sharp at any size.
enum Face {
    enum Look { case resting, narrow, round, happy, bars }
    static let straw = Color(red: 0.914, green: 0.89, blue: 0.855), ember = Color(red: 1, green: 0.31, blue: 0.24)
    static let night = LinearGradient(colors: [Color(red: 0.14, green: 0.075, blue: 0.094), Color(red: 0.055, green: 0.027, blue: 0.035)], startPoint: .top, endPoint: .bottom)

    static var hat: Path {
        Path { p in p.move(to: CGPoint(x: 8, y: 55))
            p.addCurve(to: CGPoint(x: 50, y: 21), control1: CGPoint(x: 28, y: 47), control2: CGPoint(x: 41, y: 31))
            p.addCurve(to: CGPoint(x: 92, y: 55), control1: CGPoint(x: 59, y: 31), control2: CGPoint(x: 72, y: 47))
            p.addCurve(to: CGPoint(x: 8, y: 55), control1: CGPoint(x: 76, y: 63), control2: CGPoint(x: 24, y: 63)); p.closeSubpath() }
    }
    /// Both eyes as one filled shape. `open` goes from 0, shut, to 1. `aside` moves them left or right.
    static func eyes(_ l: Look, open: Double = 1, aside: Double = 0, wide: Double = 1) -> Path {
        var p = Path()
        for left in [true, false] {
            let c = left ? 36.0 : 64.0, d = left ? 1.0 : -1.0
            var one: Path
            switch l {
            case .resting: one = Path { $0.move(to: CGPoint(x: c - 8, y: 75)); $0.addLine(to: CGPoint(x: c + 8, y: 75)) }.strokedPath(StrokeStyle(lineWidth: 5, lineCap: .round))
            case .happy: one = Path { $0.move(to: CGPoint(x: c - 8, y: 79)); $0.addQuadCurve(to: CGPoint(x: c + 8, y: 79), control: CGPoint(x: c, y: 66)) }.strokedPath(StrokeStyle(lineWidth: 5.5, lineCap: .round))
            case .bars: let h = 4 + 8 * open; one = Path(roundedRect: CGRect(x: c - 4.5, y: 75 - h, width: 9, height: h * 2), cornerRadius: 4.5)   // like the bars of a sound meter
            case .round: let r = 8.0 * wide, h = max(1.8, r * open); one = Path(ellipseIn: CGRect(x: c - r, y: 75 - h, width: r * 2, height: h * 2))
            case .narrow:   // slants down towards the nose
                one = Path { $0.move(to: CGPoint(x: c - 10 * d, y: 69)); $0.addLine(to: CGPoint(x: c + 9 * d, y: 74)); $0.addCurve(to: CGPoint(x: c - 10 * d, y: 69), control1: CGPoint(x: c + 6 * d, y: 83), control2: CGPoint(x: c - 7 * d, y: 83)); $0.closeSubpath() }
                if open < 1 { let y = 75.0; one = one.applying(CGAffineTransform(translationX: 0, y: -y).concatenating(CGAffineTransform(scaleX: 1, y: max(0.2, open))).concatenating(CGAffineTransform(translationX: 0, y: y))) }
            }
            p.addPath(one)
        }
        return p.applying(CGAffineTransform(translationX: aside, y: 0))
    }
    /// 1 with open eyes. Every few seconds they shut for a moment.
    static func blink(_ t: Double) -> Double { let x = t.truncatingRemainder(dividingBy: 4.3); return x < 0.16 ? abs(x - 0.08) / 0.08 : 1 }
}

/// The face with his mood in the eyes. Resting when idle, wide open when he listens, looking around while he works.
struct Mark: View {
    @ObservedObject var r: Ronin; @ObservedObject var pulse: Pulse; var size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var calm
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: calm || r.mood == .idle)) { t in
            MarkPicture(mood: r.mood, glad: r.glad, level: Double(pulse.level), t: calm ? 1 : t.date.timeIntervalSinceReferenceDate, still: calm)
        }.frame(width: size, height: size).accessibilityHidden(true)
    }
}
struct MarkPicture: View {
    var mood: Ronin.Mood, glad = false, level = 0.0, t = 1.0, still = false
    var body: some View {
        Canvas { g, s in
            g.scaleBy(x: s.width / 100, y: s.height / 100)
            var tilt = 0.0, lift = 0.0, eyes: Path
            let blink = still ? 1 : Face.blink(t)
            let happy = glad && mood != .asking
            switch mood {
            case _ where happy: eyes = Face.eyes(.happy)
            case .idle: eyes = Face.eyes(.resting)
            case .listening: eyes = Face.eyes(.round, open: blink, wide: 0.95 + 0.35 * min(1, level)); lift = -4 * min(1, level)
            case .asking: eyes = Face.eyes(.round, open: blink); tilt = -9
            case .speaking: eyes = Face.eyes(.bars, open: min(1, level * 1.4)); lift = -7 * min(1, level)
            // Looks up and around, as people do when they think.
            case .thinking: eyes = Face.eyes(.round, open: blink, aside: still ? 3 : 6 * sin(t * 1.5), wide: 0.72).applying(CGAffineTransform(translationX: 0, y: still ? -2 : -2 - 1.5 * cos(t * 3)))
            case .working: eyes = Face.eyes(.narrow, open: blink, aside: still ? 0 : 6 * max(-1, min(1, 1.6 * sin(t * 3.4)))); tilt = still ? 0 : 2 * sin(t * 3.4)
            }
            // The hat turns around the middle of the brim, the eyes stay level with it.
            if tilt != 0 { g.translateBy(x: 50, y: 58); g.rotate(by: .degrees(tilt)); g.translateBy(x: -50, y: -58) }
            let c = happy ? Ronin.Mood.listening.color : mood == .idle ? Color.white.opacity(0.62) : mood.color
            g.fill(eyes, with: .color(c)); g.fill(Face.hat.applying(CGAffineTransform(translationX: 0, y: lift)), with: .color(Face.straw))
        }
    }
}
struct Icon: View {
    @ObservedObject var r: Ronin; @ObservedObject var pulse: Pulse
    @Environment(\.accessibilityReduceMotion) private var calm
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: calm || r.mood == .idle)) { t in
            IconPicture(mood: r.mood, glad: r.glad, level: Double(pulse.level), t: calm ? 1 : t.date.timeIntervalSinceReferenceDate, still: calm)
        }.accessibilityElement().accessibilityLabel("Ronin, \(r.mood.word)").accessibilityAddTraits(.isButton)
    }
}
/// The round icon: a light runs around the edge while he thinks, and the edge glows with his voice while he speaks.
struct IconPicture: View {
    var mood: Ronin.Mood, glad = false, level = 0.0, t = 1.0, still = false
    var body: some View {
        let happy = glad && mood != .asking, c = happy ? Ronin.Mood.listening.color : mood.color, loud = min(1, level * 1.4)
        GeometryReader { g in
            let d = min(g.size.width, g.size.height), line = max(1.2, d * 0.035)
            Circle().fill(Face.night).overlay {
                if mood == .thinking, !happy {
                    Circle().strokeBorder(c.opacity(0.2), lineWidth: line)
                    Circle().inset(by: line / 2).trim(from: 0, to: 0.3).stroke(AngularGradient(colors: [c.opacity(0), c], center: .center, startAngle: .zero, endAngle: .degrees(108)), style: StrokeStyle(lineWidth: line * 1.3, lineCap: .round)).rotationEffect(.degrees(t * 300))
                } else if mood == .speaking, !happy {
                    Circle().fill(RadialGradient(colors: [c.opacity(0), c.opacity(0.25 + 0.6 * loud)], center: .center, startRadius: d * 0.3, endRadius: d * 0.5))
                    Circle().strokeBorder(c.opacity(0.6 + 0.4 * loud), lineWidth: line * (1 + loud))
                } else { Circle().strokeBorder(c.opacity(mood == .idle && !happy ? 0.22 : 0.85), lineWidth: line) }
            }.overlay(MarkPicture(mood: mood, glad: glad, level: level, t: t, still: still).frame(width: d * 0.77, height: d * 0.77).offset(y: -d * 0.02))
        }.padding(2)
    }
}
extension Ronin.Mood { var word: String { switch self { case .idle: "resting"; case .listening: "listening"; case .thinking: "thinking"; case .working: "working"; case .speaking: "speaking"; case .asking: "waiting for your answer" } } }

/// The picture in the Dock, Finder and Settings: 1024 by 1024, with the usual empty edge around the tile.
struct AppPicture: View {
    var body: some View {
        Canvas { g, _ in
            let tile = Path(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerRadius: 186, style: .continuous)
            g.fill(tile, with: .linearGradient(Gradient(colors: [Color(red: 0.14, green: 0.075, blue: 0.094), Color(red: 0.055, green: 0.027, blue: 0.035)]), startPoint: CGPoint(x: 512, y: 100), endPoint: CGPoint(x: 512, y: 924)))
            g.translateBy(x: 162, y: 150); g.scaleBy(x: 7, y: 7)
            g.fill(Face.eyes(.narrow), with: .color(Face.ember)); g.fill(Face.hat, with: .color(Face.straw))
        }.frame(width: 1024, height: 1024)
    }
}
