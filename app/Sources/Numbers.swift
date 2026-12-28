import AppKit
import QuartzCore

/// "Show numbers": a small number on everything that can be pressed in the window in front, and then you say the one you mean. No model is asked, so it helps just where a name isn't enough: icons without one, or five buttons called the same.
/// A number belongs to the very thing it was put on. When that thing has moved, changed or got covered, nothing is pressed.
@MainActor final class Numbers {
    static let shared = Numbers()
    enum Want: Equatable { case show, hide, press(Int, double: Bool = false, right: Bool = false) }
    /// `at` is where the badge belongs, `raw` where the thing itself said it was, `spot` a place in it that nothing covers.
    struct Tag { var item: Int, at: CGRect, raw: CGRect, spot: CGPoint }
    private(set) var tags: [Tag] = [], seen: Screen.Seen?, since = Date()
    var up: Bool { !tags.isEmpty }
    /// Set when they went by themselves a moment ago. A number said now still means them, and gets an answer.
    private var lost = Date.distantPast
    var late: Bool { !up && Date().timeIntervalSince(lost) < 15 }
    private var panels: [NSPanel] = [], watch: Task<Void, Never>?, ears: [Any] = []

    // MARK: what was said
    private static let small: [String: Int] = ["zero": 0, "oh": 0, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8, "nine": 9, "ten": 10, "eleven": 11, "twelve": 12, "thirteen": 13, "fourteen": 14, "fifteen": 15, "sixteen": 16, "seventeen": 17, "eighteen": 18, "nineteen": 19]
    private static let tens: [String: Int] = ["twenty": 20, "thirty": 30, "forty": 40, "fourty": 40, "fifty": 50, "sixty": 60, "seventy": 70, "eighty": 80, "ninety": 90]
    /// What a number alone is often heard as.
    private static let alike: [String: Int] = ["won": 1, "to": 2, "too": 2, "for": 4, "fore": 4, "ate": 8]
    /// 1 to 999, in figures or in words. Nil when anything else is in it: a number is never guessed out of a sentence.
    nonisolated static func number(_ t: String) -> Int? { MainActor.assumeIsolated {
        let t = t.lowercased().trimmed; if let n = alike[t] { return n }
        if let g = t.groups("^(\\d):(\\d\\d)$") { return Int(g[1] + g[2]) }   // "one thirty" is written down as a time
        if t.groups("^\\d{1,3}$") != nil { return Int(t).flatMap { $0 > 0 ? $0 : nil } }
        let w = t.replacing(regex: "[- ]+", with: " ").components(separatedBy: " ").filter { !$0.isEmpty }; guard !w.isEmpty, w.count < 6 else { return nil }
        func two(_ w: ArraySlice<String>) -> Int? {   // 0 to 99
            guard let a = w.first else { return nil }; if w.count == 1 { return small[a] ?? tens[a] }
            guard w.count == 2, let b = small[w.last!], b < 10 else { return nil }; if let t = tens[a] { return b > 0 ? t + b : nil }; return ["zero", "oh"].contains(a) ? b : nil
        }
        if let i = w.firstIndex(of: "hundred") {
            guard i < 2, let h = i == 0 ? 1 : w[0] == "a" ? 1 : small[w[0]], h > 0, h < 10 else { return nil }
            var r = w[(i + 1)...]; if r.first == "and" { r = r.dropFirst(); if r.isEmpty { return nil } }; return r.isEmpty ? h * 100 : two(r).flatMap { $0 > 0 ? h * 100 + $0 : nil }
        }
        if let n = two(w[...]) { return n > 0 ? n : nil }
        if w.count > 1, let h = small[w[0]], h > 0, h < 10, let n = two(w.dropFirst()), n > 9 || w[1] == "oh" { return h * 100 + n }   // "one twenty three", "two oh five"
        return nil
    } }
    /// Nil when it is about something else. A bare number means something only while numbers show.
    static func meant(_ raw: String, up: Bool) -> Want? {
        let t = Words.tidy(raw).lowercased().replacing(regex: "[.!?,]+$", with: "").replacing(regex: "^(?:(?:hey|hi|ok|okay|so|um|uh|well|now|alright|all right|yes|yeah|ronin|just|please|can you|could you|will you|would you)[,.]* +)+", with: "").replacing(regex: "(?:,? (?:please|for me|right now|now|ronin))+$", with: "").trimmed
        if t.groups("^(?:show|display|give|put up|bring up|turn on)(?: me)?(?: the| all the| all)? numbers?(?: again)?(?: on (?:the |my |this )?(?:screen|buttons?|page|window|everything))?$") != nil { return .show }
        if t.groups("^(?:hide|remove|clear|take away|take off|turn off|no more|get rid of)(?: the| all the| all| these| those)? numbers?(?: again)?$") != nil { return .hide }
        guard up, let g = t.groups("^(?:(double|right)[- ]?click(?: on)? |(?:(?:left[- ]?)?click|press|tap|hit|push|choose|pick|select|take|open|go to|go for)(?: on)? )?(?:the )?(?:(?:number|button|no\\.?|#) ?)?(.+)$"), let n = number(g[2]) else { return nil }
        return .press(n, double: g[1] == "double", right: g[1] == "right")
    }

    // MARK: on and off
    func show(_ s: Screen.Seen, _ l: [Tag], draw: Bool) {
        hide(); seen = s; tags = l; since = Date(); guard up else { return }
        if draw { paint()
            // Your own hand is at work again: what the numbers stood on may be gone the next moment.
            for m in [NSEvent.EventTypeMask.leftMouseDown, .rightMouseDown, .scrollWheel] { if let e = NSEvent.addGlobalMonitorForEvents(matching: m, handler: { _ in MainActor.assumeIsolated { Numbers.shared.hide(); Numbers.shared.lost = Date() } }) { ears.append(e) } } }
        watch = Task { while !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(400)); if Task.isCancelled { return }
            let on = Date().timeIntervalSince(since) < 180, still = on ? await Screen.stands(s, l) : false; if Task.isCancelled { return }
            if !still { Trail.add("  the numbers went: \(on ? "the window changed" : "nobody used them")"); hide(); lost = Date(); return }
        } }
    }
    func hide() { lost = .distantPast; watch?.cancel(); watch = nil; ears.forEach(NSEvent.removeMonitor); ears = []; panels.forEach { $0.orderOut(nil) }; panels = []; tags = []; seen = nil }

    // MARK: the picture
    nonisolated static let font = NSFont.systemFont(ofSize: 11, weight: .bold)
    nonisolated static func size(_ n: Int) -> CGSize { CGSize(width: [0, 17, 22, 29][min(3, String(n).count)], height: 15) }
    /// Where each badge goes: on its own thing, and neither on another badge nor on the middle of something else.
    nonisolated static func places(_ l: [Tag], in all: CGRect) -> [CGRect] {
        var out: [CGRect] = []; let mids = l.map { CGPoint(x: $0.at.midX, y: $0.at.midY) }
        for (i, t) in l.enumerated() {
            let z = size(i + 1), f = t.at, w = z.width, h = z.height, y = f.midY - h / 2, tall = f.height > 60
            // Beside the words of it first, half over its left edge; then its corners; last of all right on it.
            var l: [CGPoint] = tall ? [] : [CGPoint(x: f.minX - w + 5, y: y)]
            l += [CGPoint(x: f.minX - w / 2, y: f.minY - h / 2), CGPoint(x: f.maxX - w / 2, y: f.minY - h / 2), CGPoint(x: f.minX - w / 2, y: f.maxY - h / 2), CGPoint(x: f.maxX - w / 2, y: f.maxY - h / 2), CGPoint(x: f.maxX - 5, y: y), CGPoint(x: f.midX - w / 2, y: f.minY - h + 4), CGPoint(x: f.midX - w / 2, y: f.maxY - 4), CGPoint(x: f.minX + 1, y: y), CGPoint(x: f.maxX - w - 1, y: y), CGPoint(x: f.midX - w / 2, y: y)]
            var best = CGRect.zero, low = CGFloat.infinity
            for (k, p) in l.enumerated() {
                var r = CGRect(origin: p, size: z); r.origin.x = min(max(r.minX, all.minX), all.maxX - w); r.origin.y = min(max(r.minY, all.minY), all.maxY - h)
                func over(_ a: CGRect) -> CGFloat { let x = a.intersection(r); return x.isNull ? 0 : x.width * x.height }
                var c = CGFloat(k); for o in out { c += over(o) * 10 }
                for (j, m) in mids.enumerated() where j != i && r.insetBy(dx: -1, dy: -1).contains(m) { c += 300 }
                if over(f) < 1 { c += 2000 }; if r.contains(mids[i]) { c += 6 }
                if c < low { low = c; best = r }
            }
            out.append(best)
        }
        return out
    }
    nonisolated private static let still: [String: CAAction] = Dictionary(uniqueKeysWithValues: ["position", "bounds", "opacity", "contents", "string", "sublayers"].map { ($0, NSNull()) })
    private static func art(_ l: [(Int, CGRect)], _ size: CGSize, sharp: CGFloat) -> CALayer {
        let root = CALayer(); root.actions = still; root.isGeometryFlipped = true; root.frame = CGRect(origin: .zero, size: size)
        for (n, r) in l {
            let b = CALayer(), t = CATextLayer(); for x in [b, t] { x.actions = still; x.contentsScale = sharp }
            b.frame = r; b.cornerRadius = 4.5; b.backgroundColor = CGColor(srgbRed: 0.05, green: 0.36, blue: 0.86, alpha: 1); b.borderColor = CGColor(gray: 1, alpha: 0.95); b.borderWidth = 1
            b.shadowOpacity = 0.35; b.shadowRadius = 1.5; b.shadowOffset = CGSize(width: 0, height: 1)
            t.font = font; t.fontSize = font.pointSize; t.string = String(n); t.alignmentMode = .center; t.foregroundColor = CGColor(gray: 1, alpha: 1); t.frame = CGRect(x: 0, y: 0.5, width: r.width, height: r.height); b.addSublayer(t); root.addSublayer(b)
        }
        return root
    }
    private func paint() {
        let tall = NSScreen.screens.first?.frame.height ?? 0
        for s in NSScreen.screens {
            let on = CGRect(x: s.frame.minX, y: tall - s.frame.maxY, width: s.frame.width, height: s.frame.height), l = Numbers.places(tags, in: on), mine = tags.indices.filter { on.contains(CGPoint(x: tags[$0].at.midX, y: tags[$0].at.midY)) }; guard !mine.isEmpty else { continue }
            let n = NSPanel(contentRect: s.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            n.isOpaque = false; n.backgroundColor = .clear; n.hasShadow = false; n.level = NSWindow.Level(rawValue: NSWindow.Level.popUpMenu.rawValue + 1); n.ignoresMouseEvents = true; n.hidesOnDeactivate = false; n.animationBehavior = .none; n.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
            let v = NSView(), base = CALayer(); v.layer = base; v.wantsLayer = true; base.addSublayer(Numbers.art(mine.map { ($0 + 1, l[$0].offsetBy(dx: -on.minX, dy: -on.minY)) }, s.frame.size, sharp: s.backingScaleFactor)); v.setAccessibilityElement(false); n.contentView = v
            n.setFrame(s.frame, display: false); n.orderFrontRegardless(); panels.append(n)
        }
    }
    #if RONIN_TEST
    /// The badges over the outlines of what they stand on, as a picture, and whether each touches its own thing and no other badge.
    func test(_ file: String) {
        guard let s = seen else { return }; let f = s.frame.insetBy(dx: -30, dy: -30), l = Numbers.places(tags, in: f).map { $0.offsetBy(dx: -f.minX, dy: -f.minY) }
        guard let c = CGContext(data: nil, width: Int(f.width) * 2, height: Int(f.height) * 2, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
        c.translateBy(x: 0, y: CGFloat(c.height)); c.scaleBy(x: 2, y: -2); c.setFillColor(gray: 0.96, alpha: 1); c.fill(CGRect(origin: .zero, size: f.size)); c.setStrokeColor(gray: 0.6, alpha: 1)
        for t in tags { c.stroke(t.at.offsetBy(dx: -f.minX, dy: -f.minY)) }
        Numbers.art(l.enumerated().map { ($0.offset + 1, $0.element) }, f.size, sharp: 2).render(in: c)
        if let i = c.makeImage(), let d = NSBitmapImageRep(cgImage: i).representation(using: .png, properties: [:]) { try? d.write(to: URL(filePath: file)) }
        var loose = 0, over = 0, hides = 0
        for i in l.indices { let me = tags[i].at.offsetBy(dx: -f.minX, dy: -f.minY); if !me.intersects(l[i]) { loose += 1 }
            for j in l.indices where j != i { if j > i, l[i].insetBy(dx: 1, dy: 1).intersects(l[j].insetBy(dx: 1, dy: 1)) { over += 1 }; let o = tags[j].at.offsetBy(dx: -f.minX, dy: -f.minY); if l[i].contains(CGPoint(x: o.midX, y: o.midY)) { hides += 1 } } }
        print("  badges: \(l.count), beside their thing \(loose), on another badge \(over), on the middle of another thing \(hides)")
    }
    static func check() {
        var bad = 0; func same<T: Equatable>(_ a: T, _ b: T, _ t: String) { if a != b { bad += 1; print("WRONG \(t): \(a), not \(b)") } }
        for (t, n) in ["7": 7, "seven": 7, "twenty-one": 21, "twenty one": 21, "Forty Two": 42, "one hundred and three": 103, "a hundred": 100, "one twenty three": 123, "two oh five": 205, "1:30": 130, "to": 2, "for": 4, "ate": 8, "won": 1, "nineteen": 19, "ninety": 90] as [String: Int] { same(number(t), n, t) }
        for t in ["zero", "0", "seven eight", "twenty ten", "seven mails", "one of them", "hundred and", "", "1234", "twenty zero", "a"] { same(number(t), nil, t) }
        for t in ["show numbers", "Show me the numbers.", "ok show numbers please", "show the numbers", "show numbers again", "Ronin, show numbers on the screen", "show number"] { same(meant(t, up: false), .show, t) }
        for t in ["hide numbers", "hide the numbers.", "remove the numbers"] { same(meant(t, up: true), .hide, t) }
        for t in ["seven", "7", "seven.", "number seven", "click seven", "click on 7", "press number 7", "7 please", "button seven", "okay, seven", "tap the number seven", "open 7"] { same(meant(t, up: true), .press(7), t); same(meant(t, up: false), nil, "not up: " + t) }
        same(meant("double click 12", up: true), .press(12, double: true), "double"); same(meant("right-click twelve", up: true), .press(12, right: true), "right"); same(meant("To.", up: true), .press(2), "To."); same(meant("click for", up: true), .press(4), "click for")
        for t in ["open numbers", "open numbers for me", "switch to numbers", "show me the numbers app", "show page numbers", "show line numbers", "show me the numbers in this sheet", "show numbers app", "close numbers", "quit numbers", "numbers", "open seven mails", "show the numbers of last month", "show numbers for March", "set a timer for 7 minutes", "volume 30", "scroll down", "stop", "yes", "add two numbers", "open the second one", "what is seven times eight"] { same(meant(t, up: true), nil, t) }
        print(bad == 0 ? "NUMBERS: all right" : "NUMBERS: \(bad) wrong")
    }
    #endif
}

extension Ronin {
    /// "Show numbers", "seven", "hide the numbers". Nil when it is about something else.
    func numbered(_ text: String) async -> String? {
        let n = Numbers.shared; guard let w = Numbers.meant(text, up: n.up || n.late) else { return nil }
        switch w {
        case .hide: let was = n.up; n.hide(); return was ? "" : "There are no numbers up."
        case .show:
            n.hide(); step("Numbering the buttons", quiet: true); let (s, l, why) = await Screen.numbers(brain); if Task.isCancelled { return "" }
            guard let s, !l.isEmpty else { return why }; n.show(s, l, draw: !headless || agree)
            if headless { for (i, t) in l.enumerated() { let x = s.items[t.item]; print("  number \(i + 1): \(x.role) \"\(x.label.prefix(60))\"\(x.of.isEmpty ? "" : " of " + x.of) \(Int(t.at.minX)),\(Int(t.at.minY)) \(Int(t.at.width))x\(Int(t.at.height))") } }
            Trail.add("  numbers up: \(l.count)\(s.cut ? ", and the window has more" : "")"); return ""   // they are there to see: nothing to say
        case .press(let k, let double, let right):
            if n.late { n.hide(); return "The window changed, so the numbers are gone and I pressed nothing. Say \"show numbers\" again." }
            guard let s = n.seen, k > 0, k <= n.tags.count else { return n.tags.count == 1 ? "There is only number 1." : "There is no \(k). They go from 1 to \(n.tags.count)." }
            let t = n.tags[k - 1], i = s.items[t.item]; n.hide()
            if let no = await Screen.gone(s, t) { return no + " I pressed nothing. Say \"show numbers\" again." }; if Task.isCancelled { return "" }
            let name = i.label.trimmed, known = name.isEmpty || name.split(separator: " ").count > 5 ? "number \(k)" : name, how = double ? "double-click" : right ? "right-click" : "click"
            var r = await brain.quickly("\(how.prefix(1).uppercased() + how.dropFirst()) number \(k)") { await Screen.press(brain, s, t, double: double, right: right) }
            r = r.components(separatedBy: "\n").drop { $0.hasPrefix("(") }.joined(separator: "\n"); Trail.add("  number \(k), \(i.role) \"\(name.prefix(60))\": \(r.prefix(120))"); if headless { print("  pressed \(k): \(r.prefix(200))") }
            if r.hasPrefix("The cursor is in") { return "The cursor is in \(known)." }
            if r.groups("^(?:Clicked|Selected)") != nil {
                Task { if await Screen.idle(after: s), !self.busy { self.reply = "I clicked \(known), but nothing changed that I can see."; self.brain.beside(text, self.reply); if self.headless { print("  number: nothing changed") } } }
                return (double ? "Double-clicked " : right ? "Right-clicked " : r.hasPrefix("Selected") ? "Selected " : "Clicked ") + known + "."
            }
            if r == Tools.no { return "All right, I left it." }; if r.hasPrefix("Stopped") { return "Stopped." }
            if r.contains("about paying") { return "That one is about paying, so I pressed nothing. If you want it, say \"click \(name)\"." }
            if r == Overdrive.noTapWord { return "That would switch the Mac off, log you out or erase a disk, so that click stays yours." }
            if r.hasPrefix("I may read") { return "I may only look at \(s.app), not press anything in it." }
            if r.hasPrefix("The Mac is locked") { return r }
            if r.contains("the window changed") { return "The window changed meanwhile, so I pressed nothing. Say \"show numbers\" again." }
            return "I couldn't press number \(k)."
        }
    }
}
