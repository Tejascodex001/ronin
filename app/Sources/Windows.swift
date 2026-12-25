import AppKit
import SwiftUI

/// How loud you or he is right now. Kept apart, so only the mark redraws with it.
@MainActor final class Pulse: ObservableObject { @Published var level: Float = 0 }

extension Ronin.Mood {
    var color: Color { switch self { case .idle: .white; case .listening: Color(red: 0.36, green: 0.9, blue: 0.55); case .thinking, .working, .speaking: Color(red: 0.45, green: 0.72, blue: 1); case .asking: Color(red: 1, green: 0.76, blue: 0.3) } }
}

/// His mark: one wave. Ronin means "wave person". It moves with the sound while someone talks, and runs while he works.
struct Mark: View {
    @ObservedObject var r: Ronin; @ObservedObject var pulse: Pulse; var size: CGFloat
    private var still: Bool { r.mood == .idle || r.mood == .asking }
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: still)) { t in
            let s = still ? 0 : t.date.timeIntervalSinceReferenceDate, talk = r.mood == .listening || r.mood == .speaking
            Wave(phase: s * (r.mood == .working ? 7 : talk ? 5 : 4), swell: talk ? 0.09 + 0.3 * Double(pulse.level) : 0.17)
                .stroke(r.mood.color, style: StrokeStyle(lineWidth: size * 0.1, lineCap: .round, lineJoin: .round)).frame(width: size, height: size)
        }.accessibilityHidden(true)
    }
}
struct Wave: Shape {
    var phase: Double, swell: Double
    func path(in b: CGRect) -> Path {
        Path { p in for i in 0...40 { let x = Double(i) / 40, y = 0.5 - sin(x * 2 * .pi + phase) * swell * (0.45 + 0.55 * sin(x * .pi)); let q = CGPoint(x: b.minX + b.width * (0.16 + 0.68 * x), y: b.minY + b.height * y); i == 0 ? p.move(to: q) : p.addLine(to: q) } }
    }
}
struct Icon: View {
    @ObservedObject var r: Ronin
    var body: some View {
        Circle().fill(Color(red: 0.07, green: 0.075, blue: 0.09)).overlay(Circle().strokeBorder(r.mood.color.opacity(r.mood == .idle ? 0.22 : 0.85), lineWidth: 1.5)).overlay(Mark(r: r, pulse: r.pulse, size: 32)).padding(2)
            .accessibilityElement().accessibilityLabel("Ronin").accessibilityAddTraits(.isButton)
    }
}

/// The small round icon. Click it to talk or type, drag it anywhere, right-click for the menu.
@MainActor final class IconPanel: NSPanel {
    var onClick: (() -> Void)?, onMove: (() -> Void)?, onDrop: (() -> Void)?; private var from = NSPoint.zero, start = NSPoint.zero, moved = false
    init(_ r: Ronin, menu: NSMenu) {
        super.init(contentRect: NSRect(x: 0, y: 0, width: 44, height: 44), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        isOpaque = false; backgroundColor = .clear; hasShadow = true; level = .statusBar; hidesOnDeactivate = false; collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        contentView = NSHostingView(rootView: Icon(r: r)); contentView?.menu = menu
    }
    override func sendEvent(_ e: NSEvent) {
        switch e.type {
        case .leftMouseDown: from = NSEvent.mouseLocation; start = frame.origin; moved = false
        case .leftMouseDragged: let m = NSEvent.mouseLocation; if moved || hypot(m.x - from.x, m.y - from.y) > 4 { moved = true; setFrameOrigin(NSPoint(x: start.x + m.x - from.x, y: start.y + m.y - from.y)); onMove?() }
        case .leftMouseUp: moved ? onDrop?() : onClick?()
        default: super.sendEvent(e)
        }
    }
}

/// A short-lived ring where he clicked, so you can follow what he does.
@MainActor final class Ring {
    static let shared = Ring(); static var on = true; private var w: NSPanel?, gone: Task<Void, Never>?
    func hide() { gone?.cancel(); w?.orderOut(nil) }
    func show(_ p: CGPoint, hold: Bool = false) {   // `hold` belongs to a question, so that one always shows. p counts from the top left of the main screen
        guard hold || Ring.on else { return }
        let n = w ?? { let n = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 46, height: 46), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            n.isOpaque = false; n.backgroundColor = .clear; n.hasShadow = false; n.level = .statusBar; n.ignoresMouseEvents = true; n.hidesOnDeactivate = false; n.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
            n.contentView = NSHostingView(rootView: Circle().strokeBorder(Color(red: 0.45, green: 0.72, blue: 1), lineWidth: 3).padding(3)); return n }()
        w = n; n.setFrameOrigin(NSPoint(x: p.x - 23, y: (NSScreen.screens.first?.frame.height ?? 0) - p.y - 23)); n.orderFrontRegardless()
        gone?.cancel(); if hold { return }; gone = Task { try? await Task.sleep(for: .milliseconds(700)); if !Task.isCancelled { n.orderOut(nil) } }
    }
}

/// "Show me where": rings with a few words, over any app. Clicks go through them, and they fade by themselves.
@MainActor final class Marks {
    static let shared = Marks(); private var all: [NSPanel] = [], gone: Task<Void, Never>?
    func hide() { gone?.cancel(); all.forEach { $0.orderOut(nil) }; all = [] }
    func show(_ l: [(CGRect, String)], seconds: Double = 8) {
        hide(); let tall = NSScreen.screens.first?.frame.height ?? 0, blue = Color(red: 0.45, green: 0.72, blue: 1)
        for (r, t) in l.prefix(12) {
            let ring = r.insetBy(dx: -8, dy: -8), words = !t.isEmpty, w = max(ring.width, words ? 260 : 0), h = ring.height + (words ? 34 : 0), left = max(4, ring.midX - w / 2)
            let n = NSPanel(contentRect: NSRect(x: left, y: tall - ring.minY - h, width: w, height: h), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            n.isOpaque = false; n.backgroundColor = .clear; n.hasShadow = false; n.level = .statusBar; n.ignoresMouseEvents = true; n.hidesOnDeactivate = false; n.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
            n.contentView = NSHostingView(rootView: ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: min(14, ring.height / 2)).strokeBorder(blue, lineWidth: 3).frame(width: ring.width, height: ring.height).offset(x: ring.minX - left)
                if words { Text(t).font(.system(size: 13, weight: .semibold)).foregroundStyle(.black).lineLimit(1).padding(.horizontal, 9).padding(.vertical, 4).background(blue, in: Capsule()).frame(width: w).offset(y: ring.height + 6) }
            }.frame(width: w, height: h, alignment: .topLeading)); n.orderFrontRegardless(); all.append(n)
        }
        gone = Task { try? await Task.sleep(for: .seconds(seconds)); if !Task.isCancelled { hide() } }
    }
}

final class KeyPanel: NSPanel { override var canBecomeKey: Bool { true }; var onEscape: (() -> Void)?; override func cancelOperation(_ s: Any?) { onEscape?() } }

/// The panel by the icon: your words, his answer, results, Yes/No and the typing box.
struct Card: View {
    @ObservedObject var r: Ronin; @FocusState private var focus: Bool; @FocusState private var find: Bool
    var onSize: (CGFloat) -> Void = { _ in }
    private let tint = Color(red: 0.45, green: 0.72, blue: 1)
    private var status: String { switch r.mood { case .listening: r.live ? "Listening, hands-free" : "Listening"; case .thinking: "Thinking"; case .working: "Working"; case .speaking: "Speaking"; case .asking: r.choice == nil ? "Needs your OK" : "Pick one"; case .idle: "Ronin" } }
    private func matching(_ c: Ronin.Choice) -> [(n: Int, o: Ronin.Option)] { c.options.enumerated().filter { r.filter.trimmed.isEmpty || ($0.element.title + " " + $0.element.note).localizedCaseInsensitiveContains(r.filter.trimmed) }.map { ($0.offset + 1, $0.element) } }
    private func picker(_ c: Ronin.Choice) -> some View {
        let l = matching(c)
        return VStack(alignment: .leading, spacing: 8) {
            Text(c.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white)
            if c.options.count > 6 { TextField("", text: $r.filter, prompt: Text("Type to narrow down").foregroundStyle(.white.opacity(0.45))).textFieldStyle(.plain).font(.system(size: 13)).foregroundStyle(.white).focused($find)
                .padding(.horizontal, 9).padding(.vertical, 6).background(.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 7)).onSubmit { if let f = l.first { r.pick(f.o.id) } }.onChange(of: r.typing) { if r.typing { find = true } } }
            ScrollView { VStack(alignment: .leading, spacing: 1) { ForEach(l, id: \.o.id) { x in
                Button { r.pick(x.o.id) } label: { HStack(alignment: .firstTextBaseline, spacing: 8) { Text("\(x.n)").font(.system(size: 11, design: .monospaced)).foregroundStyle(tint).frame(width: 18, alignment: .trailing)
                    VStack(alignment: .leading, spacing: 1) { Text(x.o.title).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(.white).lineLimit(1); if !x.o.note.isEmpty { Text(x.o.note).font(.system(size: 10.5)).foregroundStyle(.white.opacity(0.5)).lineLimit(1).truncationMode(.middle) } }
                }.padding(.vertical, 5).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()) }.buttonStyle(.plain) } } }.frame(height: min(230, CGFloat(max(1, l.count)) * 39))
            Text("Click one, or say its name or number.").font(.system(size: 10.5)).foregroundStyle(.white.opacity(0.5))
        }.padding(10).background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
    }
    var body: some View {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 7) { Mark(r: r, pulse: r.pulse, size: 20); Text(r.by.isEmpty ? status : "\(status) · \(r.by)").font(.system(size: 11, weight: .semibold)).lineLimit(1).foregroundStyle(.white.opacity(0.6)); Spacer()
                    if r.busy { Button { r.stop() } label: { Label("Stop", systemImage: "stop.fill").font(.system(size: 11, weight: .semibold)).foregroundStyle(.white).padding(.horizontal, 8).frame(height: 22).background(.white.opacity(0.14), in: Capsule()) }.buttonStyle(.plain) }
                    Button { r.live ? r.endLive() : r.beginLive() } label: { Image(systemName: r.live ? "mic.fill" : "mic.slash").font(.system(size: 12, weight: .semibold)).foregroundStyle(r.live ? Ronin.Mood.listening.color : .white.opacity(0.5)).frame(width: 24, height: 22).contentShape(Rectangle()) }.buttonStyle(.plain).accessibilityLabel(r.live ? "Turn the microphone off" : "Turn the microphone on")
                    Button { r.close() } label: { Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).foregroundStyle(.white.opacity(0.5)).frame(width: 22, height: 22).contentShape(Rectangle()) }.buttonStyle(.plain).accessibilityLabel("Close") }
                if !r.heard.isEmpty { Text(r.heard).font(.system(size: 14, weight: .medium)).foregroundStyle(Ronin.Mood.listening.color).lineLimit(5).truncationMode(.head).fixedSize(horizontal: false, vertical: true) }
                if !r.you.isEmpty { Text(r.you).font(.system(size: 13)).foregroundStyle(.white.opacity(0.6)).lineLimit(4).fixedSize(horizontal: false, vertical: true) }
                if r.cfg.showSteps { ForEach(Array(r.steps.suffix(4).enumerated()), id: \.offset) { _, s in Label(s, systemImage: "chevron.right").font(.system(size: 11, design: .monospaced)).foregroundStyle(tint.opacity(0.9)).lineLimit(1) } }
                if !r.reply.isEmpty { ScrollView { Text(r.reply).font(.system(size: 15, weight: .medium)).foregroundStyle(.white).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 170).fixedSize(horizontal: false, vertical: true) }
                if !r.hits.isEmpty, r.choice == nil { VStack(alignment: .leading, spacing: 2) { ForEach(r.hits.prefix(5)) { h in
                    Button { r.pick(h) } label: { VStack(alignment: .leading, spacing: 1) { Text(h.title).font(.system(size: 12, weight: .semibold)).foregroundStyle(.white).lineLimit(1)
                        Text(h.isFile || h.target.hasPrefix("t3app:") ? h.note : URL(string: h.target)?.host() ?? h.target).font(.system(size: 10.5)).foregroundStyle(.white.opacity(0.5)).lineLimit(1).truncationMode(.middle) }.padding(.vertical, 4).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()) }.buttonStyle(.plain) } } }
                if let a = r.ask { VStack(alignment: .leading, spacing: 8) { Text(a.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white)
                    ScrollView { Text(a.detail).font(.system(size: 11.5, design: .monospaced)).foregroundStyle(.white.opacity(0.85)).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 120).fixedSize(horizontal: false, vertical: true)
                    HStack { Button("Yes") { r.decide(true) }.buttonStyle(.borderedProminent).tint(tint); Button("No") { r.decide(false) }.buttonStyle(.bordered) } }.padding(10).background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: 10)) }
                if let c = r.choice { picker(c) }
                if r.typing, r.choice == nil { TextField("", text: $r.draft, prompt: Text("Tell Ronin what to do").foregroundStyle(.white.opacity(0.45))).textFieldStyle(.plain).font(.system(size: 14)).foregroundStyle(.white).focused($focus)
                    .padding(.horizontal, 10).padding(.vertical, 8).background(.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 8)).onSubmit { let t = r.draft; r.draft = ""; r.handle(t) }.onAppear { focus = true } }
            }.padding(14).frame(width: 330, alignment: .leading).background(Color(red: 0.07, green: 0.075, blue: 0.09).opacity(0.97), in: RoundedRectangle(cornerRadius: 16)).overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(.white.opacity(0.1))).environment(\.colorScheme, .dark).fixedSize()
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { onSize($0) }
    }
}
