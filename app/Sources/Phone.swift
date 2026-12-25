import AppKit

/// Tries out a phone app the way a person does, on an emulator or simulator that shows no window: opens it, taps, types, turns it, and notes what goes wrong.
/// The twin of `Tester`. `Droid` and `Pod` are its hands: both answer with the same kind of screen, so everything a step does is written once, here.
@MainActor final class Phone {
    static let shared = Phone()
    private var hands: Hands?, app = App(), shown: [String] = [], places: [Box] = [], told: Set<String> = [], bad: [(String, Int)] = [], brief: [String] = [], gone = false, own = false, busy = false, drop: Task<Void, Never>?, tapped = Box([]), froze = ""
    /// Real phones and unknown apps the user said Yes to in this talk.
    private var agreed: Set<String> = []
    struct App: Equatable { var id = "", start = "", name = "" }

    static func use(_ a: Args, _ b: Brain) async -> String {
        guard !shared.busy else { return "Another job is using the phone right now." }; shared.busy = true; defer { shared.busy = false }
        return await shared.go(a, b)
    }
    /// A new talk: the app is let go, and an emulator he started stays warm for the rest of its 15 minutes.
    func rest() { hands?.close(); hands = nil; app = App(); shown = []; told = []; bad = []; agreed = []; gone = false }
    private func close() { rest(); Droid.off(); Pod.off() }
    /// For when Ronin himself quits: there is no later.
    static func quit() { shared.drop?.cancel(); shared.hands?.close(); Droid.quit(); Pod.quit() }

    // MARK: the job
    private func go(_ a: Args, _ b: Brain) async -> String {
        drop?.cancel(); defer { drop = Task { try? await Task.sleep(for: .seconds(900)); if !Task.isCancelled { close() } } }
        var said = "", steps = a.list("steps"); let want = a.text("app"), on = a.text("device")
        do {
            if !want.isEmpty || !on.isEmpty && hands?.fits(on) == false { said += try await open(want.isEmpty ? app.id : want, on, b) }
            else {
                guard !app.id.isEmpty, hands != nil else { return "Give the app to test: its name, or the full path of an .apk file or a simulator .app." }
                b.ronin.step(steps.isEmpty ? "Looking at the app" : "Trying the app"); if hands?.alive != true { try await hands?.wake() }
                if gone { said += try await again() }
            }
            guard let h = hands else { return "Stopped by the user." }
            b.sawOutside = true; if own { b.sawPrivate = true }
            if !own, b.sawPrivate, steps.contains(where: { s in let d = s.text("do").lowercased(); return d == "type" || d == "select" || d == "press" && (s.text("keys") + s.text("text")).count == 1 }) {
                guard await b.ronin.confirm("Type this into the app?", "In \(app.name) on \(h.name):\n" + steps.filter { !$0.body("text").isEmpty }.map { "\($0.text("name").isEmpty ? $0.text("number") : $0.text("name")): \($0.body("text").prefix(200))" }.joined(separator: "\n"), always: true) else { return Tools.no }
            }
            if steps.count > 25 { steps = Array(steps.prefix(25)); said += "(Only the first 25 steps.)\n" }
            var list = ""; froze = ""
            for (i, s) in steps.enumerated() {
                if Task.isCancelled { return "Stopped by the user." }
                if gone { list += try await again() }
                let (ok, r) = try await step(s, h); list += "\(i + 1). \(r)\(froze)\n"; froze = ""
                if !ok { if i + 1 < steps.count { list += "Stopped there; \(steps.count - i - 1) steps not done.\n" }; break }
            }
            if Task.isCancelled { return "Stopped by the user." }
            let s = try await look(h); if a.yes("picture") { if b.sees { b.picture = await h.picture() } else { said += "(No picture: you can't see pictures.)\n" } }
            return said + (list.isEmpty ? "" : "Steps:\n\(list)") + report(s, h, !steps.isEmpty)
        } catch let e as Trouble { return Task.isCancelled ? "Stopped by the user." : (said + e.text) } catch { return "Stopped by the user." }
    }
    /// Finds the phone, puts the app on it when it is a file, and starts it afresh.
    private func open(_ want: String, _ on: String, _ b: Brain) async throws -> String {
        let f = try file(want), ios = f?.pathExtension.lowercased() == "app" || on.groups("iphone|ipad|\\bios\\b") != nil || f == nil && on.isEmpty && ((hands as AnyObject?) is Droid) == false && hands != nil
        rest(); own = f.map { Mac.project($0) != nil } ?? false
        let h: Hands = ios ? try await Pod.find(on, b) : try await Droid.find(on, f == nil ? want : "", b, ask: { [self] id, text in
            if agreed.contains(id) { return true }; guard await b.ronin.confirm("Use your real phone?", text, always: true) else { return false }; agreed.insert(id); return true })
        hands = h; try await h.wake(); var said = ""
        if let f {
            guard await b.ronin.confirm("Install this app on \(h.name)?", f.path) else { throw Trouble(Tools.no) }
            b.ronin.step("Installing \(f.lastPathComponent)"); app = try await h.install(f); said = "Installed \(f.lastPathComponent). "
        } else { app = try pick(want, await h.apps()) }
        b.ronin.step("Testing \(app.name)"); let t = try await h.launch(app, fresh: true); gone = false; _ = try await settle(h, 8)
        return said + "Opened \(app.name) (\(app.id)) on \(h.name)\(t.map { String(format: " in %.1f seconds", $0) } ?? "").\(h.limits)\n"
    }
    private func again() async throws -> String { guard let h = hands else { return "" }; _ = try await h.launch(app, fresh: false); gone = false; _ = try await settle(h, 6); return "(The app was closed, so I opened it again.)\n" }
    private func file(_ s: String) throws -> URL? {
        guard s.contains("/") || s.hasPrefix("~") || s.groups("\\.(apk|app|aab|ipa)$") != nil else { return nil }
        var u = Mac.path(s); guard u.path.hasPrefix(NSHomeDirectory() + "/"), !Mac.hiddenFromModel(u.path) else { throw Trouble("I can only install apps from the user's own folders.") }
        guard FileManager.default.fileExists(atPath: u.path) else { throw Trouble("That file isn't there.") }
        if Mac.isFolder(u), u.pathExtension.lowercased() != "app" {   // a project: the app that was built last
            var best: (URL, Date)?; let e = FileManager.default.enumerator(at: u, includingPropertiesForKeys: [.contentModificationDateKey], options: [.skipsHiddenFiles])
            while let x = e?.nextObject() as? URL {
                if ["node_modules", "Pods"].contains(x.lastPathComponent) { e?.skipDescendants(); continue }; let k = x.pathExtension.lowercased(); guard k == "apk" || k == "app" else { continue }; if k == "app" { e?.skipDescendants(); guard x.path.contains("simulator") else { continue } }
                if x.lastPathComponent.contains("androidTest") || x.lastPathComponent.contains("unsigned") { continue }
                if let d = try? x.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate, d > best?.1 ?? .distantPast { best = (x, d) }
            }
            guard let best else { throw Trouble("There is no built app in that folder yet. Build it first, for example with ./gradlew assembleDebug, and give the .apk.") }; u = best.0
        }
        switch u.pathExtension.lowercased() { case "apk", "app": return u; case "aab": throw Trouble("An .aab is only for the store. Build an .apk, for example with ./gradlew assembleDebug."); case "ipa": throw Trouble("An .ipa is for real iPhones. Build the app for the simulator and give the .app."); default: throw Trouble("Give an .apk file or a simulator .app.") }
    }
    private func pick(_ want: String, _ l: [App]) throws -> App {
        let q = want.lowercased(); if let x = l.first(where: { $0.id == want }) { return x }
        var r = l.filter { $0.name.lowercased() == q }; if r.isEmpty { r = l.filter { $0.name.lowercased().hasPrefix(q) } }; if r.isEmpty { r = l.filter { $0.name.lowercased().contains(q) || $0.id.lowercased().contains(q) } }
        if Set(r.map(\.id)).count > 1 { throw Trouble("\"\(want)\" fits several apps: " + r.prefix(8).map { "\($0.name) (\($0.id))" }.joined(separator: ", ") + ". Give the part in brackets.") }
        guard let x = r.first else { throw Trouble("There is no app \"\(want)\" on \(hands?.name ?? "the phone"). Give the .apk or .app file to install it. Installed: " + l.prefix(40).map(\.name).joined(separator: ", ")) }; return x
    }

    // MARK: looking
    /// Reads the screen, and keeps what went wrong since the last look.
    private func look(_ h: Hands) async throws -> PhoneScreen {
        var s = try await h.screen(); let t0 = Date(); var stuck = false
        // An app that is busy on its own screen thread does not answer. A person would wait, so we do too.
        while s.stuck, Date().timeIntervalSince(t0) < 25, !Task.isCancelled { stuck = true; s = try await h.screen() }
        if stuck { froze = " The app FROZE after it."; note("The app froze: for about \(Int((Date().timeIntervalSince(t0) + s.slow).rounded())) seconds it didn't answer\(s.stuck ? ", and it still doesn't" : ""). After five, Android tells people that it is not responding.") }
        for t in s.toasts { brief.append(t) }
        for f in await h.faults(app) { note(f.text); if f.fatal { gone = true } }
        // Android's own "keeps stopping" and "isn't responding" questions: said, and answered like somebody with patience.
        if let i = s.nodes.first(where: { $0.id == "android:id/aerr_wait" }) ?? s.nodes.first(where: { $0.id == "android:id/aerr_close" }) {
            note("Android showed: \"\(s.nodes.first { $0.id == "android:id/alertTitle" }?.text ?? "The app has a problem")\"."); try await h.tap(i.box.mid, 50); try await h.quiet(250, 2000, 200); s = try await h.screen()
        }
        for p in s.problems(app.id) where told.insert(p).inserted { note(p) }
        return s
    }
    private func note(_ s: String) { if let i = bad.firstIndex(where: { $0.0 == s }) { bad[i].1 += 1 } else if bad.count < 60 { bad.append((s, 1)) } }
    /// Waits until the screen stops changing, and a little longer while a loading circle turns.
    @discardableResult private func settle(_ h: Hands, _ most: Double = 4) async throws -> PhoneScreen {
        try await h.quiet(250, Int(most * 1000), 150); var s = try await look(h); let t0 = Date()
        while s.loading || s.empty && Date().timeIntervalSince(t0) < 2.5, Date().timeIntervalSince(t0) < 6, !Task.isCancelled { try await h.quiet(250, 700, 400); s = try await look(h) }
        return s
    }
    /// Puts the keyboard away with the back key. That key would close the app when the keyboard is only just sliding out by itself, so it is looked at twice.
    private func hide(_ h: Hands) async throws -> PhoneScreen {
        var s = try await look(h); guard s.keys != nil else { return s }
        try await h.quiet(200, 900, 450); s = try await look(h); guard s.keys != nil else { return s }; try await h.key(4); return try await settle(h, 1.5)
    }
    private func report(_ s: PhoneScreen, _ h: Hands, _ did: Bool) -> String {
        let l = s.controls(); shown = PhoneScreen.keys(l, s); places = l.map(\.box)
        let bad = self.bad.map { $0.0 + ($0.1 > 1 ? " (\($0.1) times)" : "") }; self.bad = []; brief = []
        let front = s.front == app.id || s.front.isEmpty ? app.name : "\(s.front), another app"
        let list = l.prefix(90).enumerated().map { "\($0.offset + 1) \(s.kind($0.element)) \"\(s.name($0.element))\"\(s.state($0.element))" } + (l.count > 90 ? ["… and \(l.count - 90) more"] : []), text = s.text
        let head = "\nScreen: \(gone ? "the app is closed" : front) (\(h.name), \(s.wide ? "on its side" : "upright"), \(s.size.r) by \(s.size.b))\n"
        let fine = "No crash, freeze or cut-off text was seen\(did ? " during these steps" : ""). That says nothing about whether it does the right thing: compare what it shows with what it should show.\n"
        let wrong = bad.isEmpty ? fine : "Problems seen:\n" + bad.prefix(25).map { "- \($0)" }.joined(separator: "\n") + "\n"; if gone { return head + wrong }
        let words = text.isEmpty ? "(The screen shows no text.)" : text.count > 5000 ? text.prefix(5000) + "\n… (\(text.count - 5000) more characters)" : text
        return head + wrong + "\nControls:\n" + (list.isEmpty ? "(none)" : list.joined(separator: "\n")) + (s.more ? "\n(There is more when you scroll.)" : "") + "\n\nText:\n" + words
    }

    // MARK: one step
    private func step(_ a: Args, _ h: Hands) async throws -> (Bool, String) {
        let what = a.text("do").lowercased(), name = a.text("name"), text = a.body("text"); brief = []
        let told = { [self] () -> String in let l = brief; brief = []; return l.isEmpty ? "" : " It briefly showed: " + l.map { "\"\($0.prefix(200))\"" }.joined(separator: ", ") + "." }
        if let why = h.cant[what] { return (false, why) }
        switch what {
        case "wait":
            let t0 = Date(), most = Double(min(20, max(1, a.int("seconds") ?? (text.isEmpty ? 2 : 10))))
            while Date().timeIntervalSince(t0) < most, !Task.isCancelled {
                if !text.isEmpty { let s = try await look(h); if s.text.lowercased().contains(text.lowercased()) || brief.contains(where: { $0.lowercased().contains(text.lowercased()) }) { return (true, "\"\(text)\" is on the screen.") }; if gone { return (false, "The app CRASHED while waiting.") } }
                try? await Task.sleep(for: .milliseconds(250))
            }
            if text.isEmpty { _ = try await look(h) }
            return gone ? (false, "The app CRASHED while waiting.") : text.isEmpty ? (true, "Waited \(Int(most)) seconds.") : (false, "\"\(text)\" did not come up within \(Int(most)) seconds.")
        case "back":
            let was = try await hide(h).mark; try await h.key(4); let n = try await settle(h); if gone { return (false, "Going back made the app CRASH.") }
            if n.home { gone = true; return (true, "Back closed the app." + told()) }; return (true, "Went back." + (n.mark == was ? " NOTHING on the screen changed after it." : "") + told())
        case "home", "rotate":
            let old = try await look(h); var r = ""
            if what == "home" { try await h.key(3); try? await Task.sleep(for: .seconds(Double(min(20, max(1, a.int("seconds") ?? 1))))); _ = try await h.launch(app, fresh: false); r = "Left the app and came back." }
            else { let side = text.lowercased(), to = side.isEmpty ? !old.wide : side.groups("land|side") != nil; try await h.rotate(to); r = "Turned the phone \(to ? "on its side" : "upright")." }
            let n = try await settle(h); if gone { return (false, r + " The app CRASHED.") }
            if what == "rotate", n.wide == old.wide, r.contains(old.wide ? "upright" : "on its side") { r += " The app doesn't turn with it." }
            let lost = old.lost(in: n); if !lost.isEmpty { let p = "\(what == "home" ? "After leaving the app and coming back" : "After turning the phone"), this was lost: \(lost.joined(separator: ", "))."; note(p); r += " " + p }
            return (true, r + told())
        case "scroll": return try await scroll(a, h)
        case "press": return try await press(a, h, told)
        case "click", "type", "select": break
        default: return (false, "\"\(what)\" is not a step. Use click, type, select, press, scroll, wait, back, rotate or home.")
        }
        let f = try await find(a, h, what == "type" ? { $0.can("e") } : nil, what); guard case .found(var s, var n, let more) = f else { if case .no(let why) = f { return (false, why) }; return (false, "") }
        let who = "\"\(s.name(n).isEmpty ? s.kind(n) + " without a name" : s.name(n))\""
        guard n.can("n") else { return (false, "\(who) is disabled, so a person can't use it now.") }
        // A person puts the keyboard away when it lies over what they want to tap.
        if let k = s.keys, n.box.mid.y >= k.t { s = try await hide(h); guard let x = s.same(n) else { return (false, "\(who) went away with the keyboard.") }; n = x }
        guard let p = s.spot(n) else { return (false, "\(who) is covered by \(s.cover(n)), so a person can't tap it.") }
        if what == "type" { return try await type(text, n, who, more, p, h, told) }
        let was = s.mark, seen = what == "click" ? try await h.glance() : nil; try await h.tap(p, 60); var now = try await settle(h); defer { tapped = n.box }
        if gone { return (false, "Clicked \(who). The app CRASHED after it.") }
        if what == "select" {
            let q = text.trimmed.lowercased(); func choice(_ s: PhoneScreen) -> Node? { let l = s.nodes.filter { $0.can("v") && !$0.text.isEmpty && !$0.can("e") }.reversed(); return l.first { $0.text.lowercased() == q } ?? l.first { $0.text.lowercased().contains(q) } }
            guard now.mark != was else { return (false, "\(who) showed no choices.") }; let list = now.texts.prefix(30).joined(separator: " / ")
            var c = choice(now); for _ in 0..<8 where c == nil { let m = now.mark; guard try await swipe("down", now, nil, h) else { break }; now = try await settle(h, 2); if now.mark == m { break }; c = choice(now) }
            guard let c, let p = now.spot(c) else { try await h.key(4); try await settle(h); return (false, "\(who) has no choice \"\(text)\". It has: \(list)") }
            try await h.tap(p, 60); try await settle(h); return gone ? (false, "Chose \"\(c.text)\". The app CRASHED after it.") : (true, "Chose \"\(c.text)\" in \(who)." + told())
        }
        // Slow answers come without a sign that something is going on, so "nothing" is only said after a second look.
        if now.mark == was, brief.isEmpty { try await h.quiet(300, 1500, 900); now = try await look(h); if gone { return (false, "Clicked \(who). The app CRASHED after it.") } }
        var r = "Clicked \(who)\(more)."
        if now.mark == was, brief.isEmpty { let a = try await h.glance(); r += seen != nil && a != nil && Phone.differ(seen!, a!, s.size, [tapped, n.box]) ? " Only the picture on the screen changed after it, no text or control." : " NOTHING on the screen changed after it." }
        if now.home { gone = true; r += " The app closed itself." } else if now.front != s.front, now.front != app.id { r += now.front.groups("permissioncontroller|packageinstaller") != nil ? " The phone now asks whether the app may do something." : " That opened another app: \(now.front)." }
        return (true, r + told())
    }
    private func type(_ text: String, _ box: Node, _ who: String, _ more: String, _ p: Spot, _ h: Hands, _ told: () -> String) async throws -> (Bool, String) {
        try await h.tap(p, 60); var s = try await settle(h, 2); if gone { return (false, "Tapped \(who). The app CRASHED after it.") }
        for _ in 0..<4 where s.keys == nil && s.nodes.contains(where: { $0.can("e") && $0.can("f") }) { try? await Task.sleep(for: .milliseconds(150)); s = try await look(h) }   // the keyboard slides in
        guard var n = s.nodes.first(where: { $0.can("e") && $0.can("f") }) ?? s.same(box) else { return (false, "\(who) went away when it was tapped.") }
        if let k = s.keys, n.box.mid.y > k.t, n.can("v") || n.box.b > k.t { note("The keyboard covers the box \(who), so a person can't see what they type.") }
        let was = s.value(n), field = n.input & 15, numbers = (2...4).contains(field)
        if !was.isEmpty { _ = try await h.fill(n, ""); s = try await look(h); n = s.nodes.first { $0.can("e") && $0.can("f") } ?? s.same(n) ?? n }
        // Real key presses go through the app's own rules, such as "only numbers". Letters no keyboard has, and long texts, are put in at once.
        if !text.isEmpty { let typed = text.count > 300 ? false : try await h.keys(text); if !typed { _ = try await h.fill(n, text) } }
        try await h.quiet(150, 1500, 100); s = try await look(h); if gone { return (false, "Typed into \(who). The app CRASHED after it.") }
        func now() -> Node? { s.nodes.first { $0.can("e") && $0.can("f") } ?? s.same(n) }
        if let x = now(), !text.isEmpty, s.value(x).isEmpty, !numbers { _ = try await h.fill(x, text); try await h.quiet(150, 1500, 100); s = try await look(h) }
        guard let x = now() else { return (true, "Typed into \(who)\(more)." + told()) }; let v = s.value(x), hidden = x.can("p")
        let odd = hidden ? (v.count == text.count ? "" : " It now holds \(v.count) characters, not \(text.count).") : v == text ? "" : v.isEmpty ? " It stayed empty." : " It now holds \"\(v.prefix(80))\", not what was typed."
        return (true, "Typed into \(who)\(more).\(odd)" + told())
    }
    private func press(_ a: Args, _ h: Hands, _ told: () -> String) async throws -> (Bool, String) {
        let k = (a.text("keys").isEmpty ? a.text("text") : a.text("keys")).trimmed; guard !k.isEmpty else { return (false, "Which key?") }
        if !a.text("name").isEmpty || a.int("number") != nil { let (ok, r) = try await step(Args("{\"do\":\"click\",\"name\":\(Phone.json(a.text("name"))),\"number\":\(a.int("number") ?? 0)}")!, h); if !ok { return (false, r) } }
        let s = try await look(h), was = s.mark; var parts = k.lowercased().components(separatedBy: "+").map(\.trimmed); if parts.count > 1, parts.last == "" { parts = ["+"] }; let last = parts.removeLast()
        let meta = parts.reduce(0) { $0 | (["ctrl": 4096, "control": 4096, "cmd": 65536, "meta": 65536, "shift": 1, "alt": 2, "option": 2][$1] ?? 0) }
        let codes = ["back": 4, "home": 3, "enter": 66, "return": 66, "tab": 61, "escape": 111, "esc": 111, "space": 62, "up": 19, "down": 20, "left": 21, "right": 22, "delete": 67, "backspace": 67, "end": 123, "pageup": 92, "pagedown": 93, "search": 84, "menu": 82, "volumeup": 24, "volumedown": 25]
        if ["enter", "return"].contains(last), meta == 0, let n = s.nodes.first(where: { $0.can("e") && $0.can("f") }), try await h.enter(n) {}
        else if let c = codes[last] ?? (meta != 0 && last.count == 1 ? last.unicodeScalars.first.flatMap { $0.value >= 97 && $0.value <= 122 ? Int($0.value) - 68 : $0.value >= 48 && $0.value <= 57 ? Int($0.value) - 41 : nil } : nil) { try await h.key(c, meta) }
        else if last.count == 1 { _ = try await h.keys(k.count == 1 ? k : last) } else { return (false, "I don't know the key \"\(k)\".") }
        let n = try await settle(h); if gone { return (false, "Pressed \(k). The app CRASHED after it.") }; if n.home { gone = true }
        return (true, "Pressed \(k)." + (n.mark == was && brief.isEmpty ? " NOTHING on the screen changed after it." : "") + told())
    }
    private func scroll(_ a: Args, _ h: Hands) async throws -> (Bool, String) {
        if !a.text("name").isEmpty || a.int("number") != nil { switch try await find(a, h, nil, "scroll") { case .no(let w): return (false, w); case .found(let s, let n, _): return (true, "Scrolled to \"\(s.name(n))\".") } }
        let to = (a.text("direction").isEmpty ? a.text("text") : a.text("direction")).lowercased(), d = to.isEmpty ? "down" : to, far = ["top", "bottom", "end"].contains(d), way = d == "top" ? "up" : far ? "down" : d
        guard ["up", "down", "left", "right"].contains(way) else { return (false, "Scroll up, down, left, right, top or bottom.") }
        var s = try await look(h), moved = 0
        for _ in 0..<(far ? 25 : 1) { let m = s.mark; guard try await swipe(way, s, nil, h) else { return (false, "There is nothing to scroll here.") }; s = try await settle(h, 2); if gone { return (false, "The app CRASHED while scrolling.") }; if s.mark == m { break }; moved += 1 }
        return (true, moved == 0 ? "Nothing moved: it doesn't go further \(way)." : far ? "Scrolled to the \(d == "top" ? "top" : "end")." : "Scrolled \(way).")
    }
    /// One slow swipe over most of the part that scrolls. False when nothing here does.
    private func swipe(_ way: String, _ s: PhoneScreen, _ inside: Node?, _ h: Hands) async throws -> Bool {
        let side = way == "left" || way == "right", l = s.nodes.filter { $0.can("r") && $0.can("v") && $0.box.w > 60 && $0.box.h > 60 }
        guard var b = (l.filter { ($0.cls.groups("Horizontal|Pager") != nil) == side }.max { $0.box.area < $1.box.area } ?? l.max { $0.box.area < $1.box.area })?.box else { return false }
        if let k = s.keys, b.b > k.t { b.b = k.t }; b.t = max(b.t, s.top); b.b = min(b.b, s.bottom)
        let x = b.l + b.w / 2, y = b.t + b.h / 2, near = 0.22, u = Int(Double(b.t) + Double(b.h) * near), d = Int(Double(b.b) - Double(b.h) * near), e = Int(Double(b.l) + Double(b.w) * near), r = Int(Double(b.r) - Double(b.w) * near)
        switch way { case "down": try await h.swipe(.init(x: x, y: d), .init(x: x, y: u)); case "up": try await h.swipe(.init(x: x, y: u), .init(x: x, y: d)); case "right": try await h.swipe(.init(x: r, y: y), .init(x: e, y: y)); default: try await h.swipe(.init(x: e, y: y), .init(x: r, y: y)) }
        return true
    }
    private enum Hit { case found(PhoneScreen, Node, String), no(String) }
    /// By number in the last list or by name. What is not on the screen yet is scrolled to, first down, then up.
    private func find(_ a: Args, _ h: Hands, _ want: ((Node) -> Bool)?, _ what: String) async throws -> Hit {
        var s = try await look(h); let name = a.text("name"), num = a.int("number") ?? 0
        if gone { return .no("The app CRASHED before this step.") }
        if name.isEmpty {
            guard num > 0 else { return .no("Give a name or a number.") }; guard num <= shown.count else { return .no("There is no number \(num) in the last list.") }
            func at(_ s: PhoneScreen) -> Node? { let l = s.controls(); if let i = PhoneScreen.keys(l, s).firstIndex(of: shown[num - 1]) { return l[i] }; return l.first { $0.box == places[num - 1] && PhoneScreen.keys([$0], s)[0].components(separatedBy: "\t")[0] == shown[num - 1].components(separatedBy: "\t")[0] } }
            if let n = at(s) { return .found(s, n, "") }
            return try await seek(&s, h) { at($0) }.map { .found(s, $0, "") } ?? .no("Number \(num) is no longer on the screen.")
        }
        var several = ""
        func at(_ s: PhoneScreen) -> (Node, Int)? {
            func tidy(_ t: String) -> String { t.lowercased().replacing(regex: "\\s+", with: " ").replacing(regex: "[*:\\s]+$", with: "").trimmed }
            let q = tidy(name), l = s.controls().filter { want?($0) ?? true }.map { ($0, tidy(s.name($0))) }; var r = l.filter { $0.1 == q }
            // Words on the screen that are no control of their own can be tapped as well.
            if r.isEmpty, want == nil, let t = s.nodes.first(where: { $0.can("v") && (tidy($0.text) == q || tidy($0.desc) == q) }) { return (t, 1) }
            if r.isEmpty { r = l.filter { $0.1.hasPrefix(q) } }; if r.isEmpty { r = l.filter { $0.1.contains(q) } }
            if r.count > 1, r[0].1 != q { several = "\"\(name)\" fits several: " + r.prefix(6).map { s.name($0.0) }.joined(separator: " / ") + ". Give the full name."; return nil }
            return r.first.map { ($0.0, r.count) }
        }
        var hit = at(s); if hit == nil, several.isEmpty { _ = try await seek(&s, h) { x in hit = at(x); return hit?.0 } }
        if let hit { return .found(s, hit.0, hit.1 > 1 ? " (\(hit.1) have that name; this was the first)" : "") }
        return .no(gone ? "The app CRASHED while scrolling to it." : !several.isEmpty ? several : "There is no \(what == "type" ? "text box" : "control") named \"\(name)\" on this screen, also not after scrolling.")
    }
    private func seek(_ s: inout PhoneScreen, _ h: Hands, _ hit: (PhoneScreen) -> Node?) async throws -> Node? {
        // What lies behind the keyboard is not found, however far the page scrolls.
        if s.keys != nil { s = try await hide(h); if let n = hit(s) { return n } }
        for way in ["down", "up"] {
            for _ in 0..<12 { let m = s.mark; if Task.isCancelled || gone { return nil }; guard try await swipe(way, s, nil, h) else { return nil }; s = try await settle(h, 1.5); if let n = hit(s) { return n }; if s.mark == m { break } }
        }
        return nil
    }
    private static func json(_ s: String) -> String { (try? JSONSerialization.data(withJSONObject: s, options: .fragmentsAllowed)).map { String(decoding: $0, as: UTF8.self) } ?? "\"\"" }
    /// Two small grey pictures, 32 by 62 without the top bar: is more than a blinking cursor different? A button that lights up under the finger doesn't count, nor the one before it.
    private static func differ(_ a: Data, _ b: Data, _ z: Box, _ lit: [Box]) -> Bool {
        let w = max(1, z.w / 32), h = max(1, z.h / 64), lit = lit.filter { $0.area < z.area / 4 }
        return a.count == b.count && zip(a, b).enumerated().filter { i, p in abs(Int(p.0) - Int(p.1)) > 12 && !lit.contains { b in let x = i % 32 * w, y = (i / 32 + 2) * h; return x > b.l - 2 * w && x < b.r + w && y > b.t - 2 * h && y < b.b + h } }.count > 8
    }
}

struct Trouble: Error { let text: String; init(_ t: String) { text = t } }
struct Spot { var x: Int, y: Int }
struct Box: Equatable {
    var l = 0, t = 0, r = 0, b = 0; var w: Int { r - l }; var h: Int { b - t }; var area: Int { max(0, w) * max(0, h) }; var mid: Spot { .init(x: (l + r) / 2, y: (t + b) / 2) }
    init(_ a: [Int]) { if a.count == 4 { l = a[0]; t = a[1]; r = a[2]; b = a[3] } }
    func has(_ p: Spot) -> Bool { p.x >= l && p.x < r && p.y >= t && p.y < b }
}
/// What a kind of phone has to be able to do.
@MainActor protocol Hands: AnyObject {
    var name: String { get }; var alive: Bool { get }
    /// Said once when the app opens, and steps that can't be done here with the reason.
    var limits: String { get }; var cant: [String: String] { get }
    func fits(_ device: String) -> Bool
    func wake() async throws; func close()
    func install(_ f: URL) async throws -> Phone.App; func apps() async throws -> [Phone.App]
    /// Seconds it took to open, when the phone says so.
    func launch(_ a: Phone.App, fresh: Bool) async throws -> Double?
    func screen() async throws -> PhoneScreen
    /// Waits until nothing moved for `gap` ms: at least `least`, at most `most`.
    func quiet(_ gap: Int, _ most: Int, _ least: Int) async throws
    func tap(_ p: Spot, _ ms: Int) async throws; func swipe(_ a: Spot, _ b: Spot) async throws; func key(_ code: Int, _ meta: Int) async throws
    func keys(_ s: String) async throws -> Bool; func fill(_ n: Node, _ s: String) async throws -> Bool; func enter(_ n: Node) async throws -> Bool
    func rotate(_ side: Bool) async throws; func glance() async throws -> Data?; func picture() async -> Data?
    func faults(_ a: Phone.App) async -> [Fault]
}
extension Hands { func key(_ c: Int) async throws { try await key(c, 0) } }
struct Fault { var text: String, fatal: Bool }

/// One thing on the screen. `flags`: c can be tapped, l held, e typed in, n enabled, f has the cursor, k can be ticked, x ticked, s selected, r scrolls, p password, v visible, h shows only its hint, g has a value.
struct Node {
    var i = 0, depth = 0, cls = "", text = "", desc = "", hint = "", id = "", error = "", state = "", flags = "", box = Box([]), cut = "", input = 0, up = -1, pkg = ""
    func can(_ c: Character) -> Bool { flags.contains(c) }
}
struct PhoneScreen {
    var nodes: [Node] = [], toasts: [String] = [], front = "", home = false, stuck = false, slow = 0.0, size = Box([]), keys: Box?, bars: [Box] = []
    /// One line of the reader on the phone.
    init(_ j: [String: Any], home: String, app: String) {
        var top = -1
        for w in (j["windows"] as? [[String: Any]] ?? []).sorted(by: { ($0["from"] as? Int ?? 0, $1["layer"] as? Int ?? 0) < ($1["from"] as? Int ?? 0, $0["layer"] as? Int ?? 0) }) {
            let type = w["type"] as? Int ?? 0, pkg = w["pkg"] as? String ?? "", box = Box(w["box"] as? [Int] ?? []), l = w["nodes"] as? [[Any]] ?? [], from = w["from"] as? Int ?? 0, layer = w["layer"] as? Int ?? 0
            if type == 2 { if box.h > 100 { keys = box }; continue }; if pkg == "com.android.systemui" { bars.append(box); continue }
            guard type == 1 || type == 3 else { continue }; if type == 1, box.area > size.area { size = box }
            if pkg.isEmpty, type == 1, w["active"] as? Bool == true { stuck = true }; if !pkg.isEmpty, layer > top, type == 1 || !l.isEmpty { top = layer; front = pkg }
            var path: [Int] = []; let base = nodes.count
            for (k, x) in l.enumerated() where x.count > 11 {
                let d = x[0] as? Int ?? 0; path = Array(path.prefix(d)); func s(_ i: Int) -> String { x[i] as? String ?? "" }
                nodes.append(Node(i: from + k, depth: d, cls: s(1).components(separatedBy: ".").last ?? "", text: s(2), desc: s(3), hint: s(4), id: s(5), error: s(6), state: s(7), flags: s(8), box: Box(x[9] as? [Int] ?? []), cut: s(10), input: x[11] as? Int ?? 0, up: path.last ?? -1, pkg: pkg)); path.append(base + k)
            }
        }
        self.home = front == home && home != app; slow = (j["ms"] as? Double ?? 0) / 1000
        // An app with a message to say shows it as a "toast". Other apps' ones are not its business.
        toasts = (j["toasts"] as? [String] ?? []).compactMap { let p = $0.components(separatedBy: "\t"); return p.count > 1 && p[0] == app ? p[1...].joined(separator: "\t") : nil }
        // Things with no size, or outside the screen, can't be seen.
        for i in nodes.indices where nodes[i].box.w <= 0 || nodes[i].box.h <= 0 { nodes[i].flags.removeAll { $0 == "v" } }
    }
    var wide: Bool { size.w > size.h }
    var top: Int { bars.filter { $0.t == 0 && $0.h < size.h / 4 && $0.w >= size.w }.map(\.b).max() ?? 0 }
    var bottom: Int { bars.filter { $0.b >= size.b && $0.h < size.h / 4 && $0.w >= size.w }.map(\.t).min() ?? size.b }
    var loading: Bool { nodes.contains { $0.can("v") && $0.cls == "ProgressBar" && !$0.can("g") } }
    /// Between two windows there is a moment with nothing on it.
    var empty: Bool { !nodes.contains { $0.can("v") } }
    var more: Bool { nodes.contains { $0.can("r") && $0.can("v") } }
    /// Everything a person would call a change. The keyboard coming or going is none.
    var mark: String { nodes.filter { $0.can("v") }.map { "\($0.cls)|\($0.text)|\($0.desc)|\($0.state)|\($0.error)|\($0.flags.filter { "nxs".contains($0) })\($0.can("e") && $0.can("f") ? "f" : "")|\($0.box.l),\($0.box.t),\($0.box.r),\($0.box.b)" }.joined(separator: "\n") + front }

    func below(_ n: Node) -> [Node] { guard let k = nodes.firstIndex(where: { $0.i == n.i }) else { return [] }; return Array(nodes[(k + 1)...].prefix { $0.depth > n.depth }) }
    private func above(_ n: Node, _ ok: (Node) -> Bool) -> Node? { var u = n.up; while u >= 0 { if ok(nodes[u]) { return nodes[u] }; u = nodes[u].up }; return nil }
    func controls() -> [Node] { nodes.filter { n in n.can("v") && (n.can("c") || n.can("l") || n.can("e") || n.can("g") && n.cls.groups("Seek|Slider|Rating") != nil || n.can("k") && above(n) { $0.can("c") } == nil) } }
    /// What a control is called by its own words, or by those inside it that are not a control themselves.
    func name(_ n: Node) -> String {
        func tidy(_ s: String) -> String { String(s.replacing(regex: "\\s+", with: " ").trimmed.prefix(90)) }
        if n.can("e") { return tidy(!n.hint.isEmpty ? n.hint : !n.desc.isEmpty ? n.desc : tail(n)) }
        if !n.desc.isEmpty { return tidy(n.desc) }; if !n.text.isEmpty { return tidy(n.text) }
        var skip = Int.max, l: [String] = []; for c in below(n) where c.can("v") { if c.depth > skip { continue }; skip = .max; if c.can("c") || c.can("e") { skip = c.depth; continue }; let w = c.desc.isEmpty ? c.text : c.desc; if !w.isEmpty { l.append(w) } }
        return tidy(l.isEmpty ? n.hint : l.joined(separator: ", "))
    }
    private func tail(_ n: Node) -> String { n.id.components(separatedBy: "/").last ?? "" }
    func kind(_ n: Node) -> String {
        if n.can("e") { return n.can("p") ? "password box" : (2...3).contains(n.input & 15) ? "number box" : "text box" }
        for (k, v) in [("ImageButton|ImageView", "picture button"), ("CheckBox|CheckedText", "checkbox"), ("Switch|Toggle", "switch"), ("RadioButton", "radio"), ("Spinner", "list"), ("Seek|Slider|Rating", "slider"), ("Button", "button"), ("Tab", "tab")] where n.cls.groups(k) != nil { return v }
        return n.can("k") ? "checkbox" : "clickable"
    }
    /// What is really in a text box: Android also gives the grey hint as its text.
    func value(_ n: Node) -> String { n.can("h") || !n.hint.isEmpty && n.text == n.hint && !n.can("f") ? "" : n.text }
    func state(_ n: Node) -> String {
        var s = ""; if n.can("e") { let v = value(n); s = v.isEmpty ? " (empty)" : n.can("p") ? " = (filled in)" : " = \"\(v.replacingOccurrences(of: "\n", with: " ").prefix(80))\"" }
        else if n.can("k") { s = n.can("x") ? " (on)" : " (off)" } else if n.cls.contains("Spinner"), let t = below(n).first(where: { !$0.text.isEmpty }) { s = " = \"\(t.text.prefix(60))\"" } else if n.can("g") || !n.state.isEmpty { s = " = \(n.state.isEmpty ? n.text : n.state)" }
        return s + (n.can("s") ? " (selected)" : "") + (n.can("n") ? "" : " (disabled)") + (name(n).isEmpty ? " (has no name\(tail(n).isEmpty ? "" : ", id \(tail(n))"))" : "") + (n.error.isEmpty ? "" : " error: \"\(n.error.prefix(120))\"")
    }
    var texts: [String] { var l: [String] = []; for n in nodes where n.can("v") && !n.can("e") { let t = (n.text.isEmpty ? n.desc : n.text).trimmed; if !t.isEmpty, l.last != t { l.append(t) } }; return l }
    var text: String { texts.joined(separator: "\n") }
    /// How a control is known again after the screen moved: what it is, what it is called, and the how-manieth of those.
    static func keys(_ l: [Node], _ s: PhoneScreen) -> [String] { var n: [String: Int] = [:]; return l.map { let k = "\($0.cls)|\($0.id)\t\(s.name($0))"; n[k, default: 0] += 1; return "\(k)\t\(n[k]!)" } }
    func same(_ n: Node) -> Node? { let me = nodes.filter { $0.cls == n.cls && $0.id == n.id && $0.hint == n.hint && $0.desc == n.desc && ($0.text == n.text || n.can("e")) && $0.can("v") }; return me.first { $0.box == n.box } ?? me.min { abs($0.box.t - n.box.t) < abs($1.box.t - n.box.t) } }
    /// What typed text and ticks are different or gone in a later screen. What is only scrolled away doesn't count.
    func lost(in s: PhoneScreen) -> [String] {
        nodes.filter { ($0.can("e") || $0.can("k")) && $0.can("v") }.compactMap { n in
            guard let x = s.nodes.first(where: { $0.cls == n.cls && $0.id == n.id && $0.hint == n.hint && $0.desc == n.desc && (n.can("e") || $0.text == n.text) }) else { return nil }
            if n.can("e") { let v = value(n); return v.isEmpty || value(x) == v || n.can("p") && !value(x).isEmpty ? nil : "\"\(n.can("p") ? "the password" : String(v.prefix(60)))\" in \"\(name(n))\"" }
            return n.can("x") == x.can("x") ? nil : "the tick at \"\(name(n))\"" }
    }
    /// A place inside a control that nothing else lies on: later things are drawn on top.
    func spot(_ n: Node) -> Spot? {
        guard let k = nodes.firstIndex(where: { $0.i == n.i }) else { return n.box.mid }; let kids = below(n).count
        let over = nodes[(k + 1 + kids)...].filter { $0.can("v") && $0.can("c") }.map(\.box) + bars.filter { $0.h < size.h / 4 } + (keys.map { [$0] } ?? []), inner = below(n).filter { $0.can("v") && $0.can("c") }.map(\.box), b = n.box
        let l = [(2, 2), (1, 2), (3, 2), (2, 1), (2, 3), (1, 1), (3, 3), (1, 3), (3, 1)].map { Spot(x: b.l + b.w * $0.0 / 4, y: b.t + b.h * $0.1 / 4) }.filter { p in !over.contains { $0.has(p) } }
        return l.first { p in !inner.contains { $0.has(p) } } ?? l.first
    }
    func cover(_ n: Node) -> String { if bars.contains(where: { $0.h < size.h / 4 && $0.has(n.box.mid) }) { return "the phone's own bar" }; if let k = keys, k.has(n.box.mid) { return "the keyboard" }; return nodes.last { $0.can("v") && $0.can("c") && $0.i > n.i && $0.box.has(n.box.mid) }.map { "\"\(name($0))\"" } ?? "something else" }
    /// What can be seen to be wrong without knowing the app.
    func problems(_ app: String) -> [String] {
        var l: [String] = [], before = ""
        for n in nodes where n.can("v") && n.pkg == app {
            if !n.cut.isEmpty {   // a line that is halfway out of a list is only scrolled
                let edge = above(n) { $0.can("r") }.map { n.box.t <= $0.box.t + 2 || n.box.b >= $0.box.b - 2 || n.box.l <= $0.box.l + 2 && $0.cls.contains("Horizontal") || n.box.r >= $0.box.r - 2 && $0.cls.contains("Horizontal") } ?? false
                if !edge { l.append("Text is cut off: \"\(n.text.prefix(200))\" shows only \"\(n.cut.prefix(200))\".") }
            }
            guard n.can("c") || n.can("e") else { continue }; let k = n.can("e") && n.hint.isEmpty && n.desc.isEmpty ? "" : name(n)
            if k.isEmpty, n.cls != "WebView", !below(n).contains(where: { $0.can("c") }) { l.append("A \(kind(n)) has no name, so a screen reader can't say what it is\(tail(n).isEmpty ? "" : " (id \(tail(n)))")\(before.isEmpty ? "" : ". It comes after \"\(before)\"").") } else if !k.isEmpty { before = k }
        }
        return l
    }
}

/// A program that stays on, and what it prints, line by line.
final class Line: @unchecked Sendable {
    let p = Process(); private let lock = NSLock(), feed = Pipe(); private var rest = Data(), lines: [String] = [], waits: CheckedContinuation<String?, Never>?, turn = 0, over = false
    init(_ exe: String, _ a: [String], env: [String: String]) throws {
        let out = Pipe(); p.executableURL = URL(filePath: exe); p.arguments = a; p.environment = cleanEnvironment().merging(env) { $1 }; p.standardInput = feed; p.standardOutput = out; p.standardError = FileHandle.nullDevice; _ = fcntl(feed.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        out.fileHandleForReading.readabilityHandler = { [weak self] h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil }; self?.got(d) }; try p.run()
    }
    var alive: Bool { p.isRunning && !lock.withLock { over } }
    private func got(_ d: Data) {
        lock.lock(); if d.isEmpty { over = true }; rest.append(d); while let i = rest.firstIndex(of: 10) { lines.append(String(decoding: rest[rest.startIndex..<i], as: UTF8.self)); rest = Data(rest[(i + 1)...]) }; if lines.count > 5000 { lines.removeFirst(lines.count - 5000) }
        var c: CheckedContinuation<String?, Never>?, s: String?; if waits != nil, !lines.isEmpty || over { c = waits; waits = nil; s = lines.isEmpty ? nil : lines.removeFirst() }; lock.unlock(); c?.resume(returning: s)
    }
    /// The next line, or nil when none came in time, the program ended or the job was stopped.
    func next(_ s: Double) async -> String? {
        await withTaskCancellationHandler { await withCheckedContinuation { c in
            lock.lock(); if !lines.isEmpty { let s = lines.removeFirst(); lock.unlock(); c.resume(returning: s); return }; if over || Task.isCancelled { lock.unlock(); c.resume(returning: nil); return }; waits = c; turn += 1; let me = turn; lock.unlock()
            DispatchQueue.global().asyncAfter(deadline: .now() + s) { self.giveUp(me) }
        } } onCancel: { giveUp(nil) }
    }
    private func giveUp(_ t: Int?) { lock.lock(); var c: CheckedContinuation<String?, Never>?; if t == nil || t == turn { c = waits; waits = nil }; lock.unlock(); c?.resume(returning: nil) }
    func all() -> [String] { lock.withLock { let l = lines; lines = []; return l } }
    func send(_ s: String) { try? feed.fileHandleForWriting.write(contentsOf: Data((s + "\n").utf8)) }
    func stop() { try? feed.fileHandleForWriting.close(); if p.isRunning { p.terminate() } }
}

/// Android, with adb and the emulator from the SDK. Every call names the emulator, because others may be running for somebody else's work.
@MainActor final class Droid: Hands {
    let name: String, limits = "", cant: [String: String] = [:]
    private let serial: String, real: Bool
    private var eyes: Line?, log: Line?, heard: [String] = [], since = 0.0, home = "", sdk = 0, wideBorn = false, turned = false, before: [(String, String, String)] = [], app = ""
    /// The emulator he started himself: the only one he ever turns off.
    private static var mine: (p: Process, serial: String, avd: String, log: Buffer)?
    private init(_ s: String, _ n: String, real r: Bool = false) { serial = s; name = n; real = r }

    // MARK: programs
    private static let root: String? = { let e = ProcessInfo.processInfo.environment; return [e["ANDROID_HOME"], e["ANDROID_SDK_ROOT"], NSHomeDirectory() + "/Library/Android/sdk", "/opt/homebrew/share/android-commandlinetools"].compactMap { $0 }.first { FileManager.default.isExecutableFile(atPath: $0 + "/platform-tools/adb") } }()
    private static let env: [String: String] = { var e = ProcessInfo.processInfo.environment.filter { ["ANDROID_AVD_HOME", "ANDROID_USER_HOME", "ANDROID_EMULATOR_HOME", "ANDROID_ADB_SERVER_PORT"].contains($0.key) }; if let root { e["ANDROID_HOME"] = root }; return e }()
    private static func adb(_ a: [String], _ t: Double = 20) async -> Ran { await run((root ?? "") + "/platform-tools/adb", a, timeout: t, cap: 300_000, env: env) }
    /// adb puts the words after `shell` in one line for the phone's shell. So each one is wrapped, and nothing in a name can become a command.
    static func quote(_ s: String) -> String { "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'" }
    private func shell(_ words: [String], _ t: Double = 20) async -> Ran { await Droid.adb(["-s", serial, "shell", words.map(Droid.quote).joined(separator: " ")], t) }
    /// Only for lines written out in full here, never with a name in them.
    private func fixed(_ line: StaticString, _ t: Double = 20) async -> Ran { await Droid.adb(["-s", serial, "shell", "\(line)"], t) }

    // MARK: which phone
    private static func plain(_ s: String) -> String { s.lowercased().replacing(regex: "[^a-z0-9]+", with: "") }
    /// The emulators that are set up on this Mac, newest Android first.
    private static func known() -> [String] {
        let e = ProcessInfo.processInfo.environment, d = e["ANDROID_AVD_HOME"] ?? (e["ANDROID_USER_HOME"] ?? NSHomeDirectory() + "/.android") + "/avd", l = ((try? FileManager.default.contentsOfDirectory(atPath: d)) ?? []).filter { $0.hasSuffix(".ini") }
        return l.map { f -> (String, Double, Date) in let t = (try? String(contentsOfFile: d + "/" + f, encoding: .utf8)) ?? ""
            return (String(f.dropLast(4)), t.groups("target=android-(\\d+(?:\\.\\d+)?)").flatMap { Double($0[1]) } ?? 0, (try? FileManager.default.attributesOfItem(atPath: d + "/" + f))?[.modificationDate] as? Date ?? .distantPast) }.sorted { ($0.1, $0.2) > ($1.1, $1.2) }.map(\.0)
    }
    func fits(_ on: String) -> Bool { !on.isEmpty && (serial == on || Droid.plain(name).contains(Droid.plain(on))) }
    static func find(_ on: String, _ app: String, _ b: Brain, ask: (String, String) async -> Bool) async throws -> Hands {
        guard root != nil else { throw Trouble("The Android SDK isn't on this Mac. It comes with Android Studio.") }
        var up: [Droid] = [], phones: [Droid] = []
        for l in await adb(["devices"]).out.components(separatedBy: "\n") {
            guard let g = l.groups("^(\\S+)\\t(\\w+)") else { continue }; let s = g[1]; guard g[2] == "device" else { continue }
            if s.hasPrefix("emulator-") { up.append(Droid(s, await adb(["-s", s, "emu", "avd", "name"], 5).out.components(separatedBy: "\n")[0].trimmed)) }
            else { phones.append(Droid(s, await adb(["-s", s, "shell", "getprop ro.product.model"], 5).out.trimmed, real: true)) }
        }
        let all = known(), real = phones.isEmpty ? "" : " A real phone is plugged in too (\(phones.map(\.name).joined(separator: ", "))). It is only used when the user wants that and device names it."
        if !on.isEmpty {
            if let d = up.first(where: { $0.fits(on) }) { return d }; if let n = all.first(where: { plain($0) == plain(on) }) ?? all.first(where: { plain($0).contains(plain(on)) }), !plain(on).isEmpty { return try await start(n, b) }
            if let d = phones.first(where: { $0.fits(on) }) { guard await ask(d.serial, "\(d.name) is a real phone, not an emulator. I would open apps on it, tap and type there.") else { throw Trouble(Tools.no) }; return d }
            throw Trouble("There is no emulator \"\(on)\". There are: \(all.isEmpty ? "none" : all.joined(separator: ", ")).\(real)")
        }
        // One that another test tool holds on to is left alone.
        up.sort { a, _ in a.serial == mine?.serial }; if app.contains("."), up.count > 1 { var has: [String] = []; for d in up where await d.shell(["pm", "path", app]).out.contains("package:") { has.append(d.serial) }; up.sort { a, b in has.contains(a.serial) && !has.contains(b.serial) } }
        for d in up { do { try await d.wake(); return d } catch let e as Trouble where e.text.hasPrefix(Droid.taken) { continue } }
        guard let n = all.first(where: { n in !up.contains { $0.name == n } }) else { throw Trouble(up.isEmpty ? "No Android emulator is set up on this Mac. Make one in Android Studio, Device Manager.\(real)" : "\(Droid.taken) \(up.map(\.name).joined(separator: ", ")) right now, and there is no other emulator.") }
        return try await start(n, b)
    }
    private static let taken = "Another test tool is using"

    // MARK: starting and stopping an emulator
    private static func start(_ avd: String, _ b: Brain) async throws -> Droid {
        await stop(); b.ronin.step("Starting the emulator \(avd.replacingOccurrences(of: "_", with: " "))")
        guard let port = stride(from: 5580, through: 5680, by: 2).first(where: { open($0) && open($0 + 1) }) else { throw Trouble("There is no room for another emulator.") }
        // It ends when Ronin ends, also after a crash of his: nobody would find one without a window. What happens in it is not kept in the saved state the user starts from.
        let watch = "me=$1; shift; \"$@\" & e=$!; trap 'kill $e; exit' TERM INT; while kill -0 $me 2>/dev/null && kill -0 $e 2>/dev/null; do sleep 2 & wait $!; done; kill $e 2>/dev/null; wait $e"
        let p = Process(), out = Pipe(), log = Buffer(); p.executableURL = URL(filePath: "/bin/sh"); p.environment = cleanEnvironment().merging(env) { $1 }
        p.arguments = ["-c", watch, "sh", "\(getpid())", root! + "/emulator/emulator", "-avd", avd, "-port", "\(port)", "-no-window", "-no-audio", "-no-boot-anim", "-no-snapshot-save"]
        p.standardInput = FileHandle.nullDevice; p.standardOutput = out; p.standardError = out; out.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { log.add(d, cap: 2000, tail: 3000) } }
        do { try p.run() } catch { throw Trouble("The emulator didn't start: \(error.localizedDescription)") }
        let d = Droid("emulator-\(port)", avd), t0 = Date(); mine = (p, d.serial, avd, log)
        while Date().timeIntervalSince(t0) < 180 {
            if Task.isCancelled { throw CancellationError() }
            guard p.isRunning else { mine = nil; throw Trouble("The emulator \(avd) didn't start. It said:\n" + log.text.components(separatedBy: "\n").filter { $0.groups("error|fatal|panic|not enough|running multiple|space") != nil }.suffix(5).joined(separator: "\n").prefix(900)) }
            if await d.fixed("getprop sys.boot_completed", 5).out.trimmed == "1", await d.fixed("pm path android", 8).out.contains("package:") { return d }
            try? await Task.sleep(for: .milliseconds(400))
        }
        await stop(); throw Trouble("The emulator \(avd) took more than three minutes to start, so I stopped it.")
    }
    private static func open(_ port: Int) -> Bool {
        let s = socket(AF_INET, SOCK_STREAM, 0); defer { Darwin.close(s) }; var a = sockaddr_in(); a.sin_family = sa_family_t(AF_INET); a.sin_port = in_port_t(port).bigEndian; a.sin_addr.s_addr = inet_addr("127.0.0.1")
        return withUnsafePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(s, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } } == 0
    }
    /// Asked nicely, so that its disk stays whole; never with force.
    private static func stop() async { guard let m = mine else { return }; mine = nil; _ = await adb(["-s", m.serial, "emu", "kill"], 5); for _ in 0..<40 where m.p.isRunning { try? await Task.sleep(for: .milliseconds(250)) }; bye(m.p) }
    private static func bye(_ p: Process) { if p.isRunning { let l = family(p.processIdentifier); l.forEach { kill($0, SIGTERM) }; p.terminate() } }
    static func off() { Task { await stop() } }
    static func quit() { if let m = mine { mine = nil; bye(m.p) } }

    // MARK: eyes and hands
    var alive: Bool { eyes?.alive == true }
    func wake() async throws {
        if alive { return }; let there = "/data/local/tmp/ronin-\(getpid())-\(UInt32.random(in: 0 ... .max)).dex", here = FileManager.default.temporaryDirectory.appending(path: "ronin-\(getpid()).dex"); defer { try? FileManager.default.removeItem(at: here) }
        guard let z = Data(base64Encoded: Droid.reader), let d = try? (z as NSData).decompressed(using: .zlib), (try? (d as Data).write(to: here)) != nil else { throw Trouble("My reader for the phone's screen is broken.") }
        let r = await Droid.adb(["-s", serial, "push", here.path, there]); guard r.code == 0 else { throw Trouble("\(name) doesn't answer: \(r.out.trimmed.suffix(300))") }
        // Both sides are written out by the code above, so nothing needs wrapping.
        let l = try Line(Droid.root! + "/platform-tools/adb", ["-s", serial, "shell", "-T", "CLASSPATH=\(there) app_process / Reader"], env: Droid.env); var first = await l.next(20); while let f = first, !f.hasPrefix("{") { first = await l.next(20) }
        guard let first, let j = Droid.object(first), let v = j["ready"] as? Int else {
            l.stop(); if Task.isCancelled { throw CancellationError() }; let why = first.flatMap(Droid.object)?["error"] as? String ?? ""
            throw Trouble(why.contains("UiAutomationManager.register") || why.contains("already registered") ? "\(Droid.taken) \(name) right now." : "I can't read the screen of \(name). It needs Android 8 or newer.\(why.isEmpty ? "" : " (\(why.prefix(200)))")") }
        eyes = l; sdk = v; since = j["now"] as? Double ?? 0; heard = []
        log = try? Line(Droid.root! + "/platform-tools/adb", ["-s", serial, "logcat", "-v", "epoch", "-b", "main,system,crash,events", "-T", "1", "AndroidRuntime:E", "am_anr:I", "DEBUG:F", "ReactNativeJS:E", "flutter:I", "*:S"], env: Droid.env)
        let s = await fixed("input keyevent 224; wm dismiss-keyguard; wm size; for k in 'secure show_ime_with_hard_keyboard' 'system accelerometer_rotation' 'system user_rotation'; do echo \"$k=$(settings get $k)\"; done; cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME").out
        home = s.components(separatedBy: "\n").last { $0.contains("/") && !$0.contains("=") }?.components(separatedBy: "/")[0].trimmed ?? ""; if let g = s.groups("size: (\\d+)x(\\d+)") { wideBorn = (Int(g[1]) ?? 0) > (Int(g[2]) ?? 0) }
        // Without this an emulator with the Mac's keyboard shows none of its own, and then nobody sees what it covers.
        if before.isEmpty { before = s.components(separatedBy: "\n").compactMap { $0.groups("^(secure|system) (\\w+)=(\\w*)") }.map { ($0[1], $0[2], $0[3]) } }; if !real { _ = await fixed("settings put secure show_ime_with_hard_keyboard 1") }
    }
    /// Lets go of the phone and puts its settings back.
    func close() {
        eyes?.stop(); log?.stop(); eyes = nil; log = nil; guard !before.isEmpty else { return }
        let l = before.filter { $0.0 == "secure" ? !real : turned }.map { $0.2 == "null" || $0.2.isEmpty ? "settings delete \($0.0) \($0.1)" : "settings put \($0.0) \($0.1) \($0.2)" }.joined(separator: "; "); before = []; turned = false
        guard !l.isEmpty, let r = Droid.root else { return }; let p = Process(); p.executableURL = URL(filePath: r + "/platform-tools/adb"); p.arguments = ["-s", serial, "shell", l]; p.environment = cleanEnvironment().merging(Droid.env) { $1 }; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; p.standardInput = FileHandle.nullDevice; try? p.run()
    }
    private static func object(_ s: String) -> [String: Any]? { (try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String: Any] }
    @discardableResult private func ask(_ w: Any..., wait: Double = 25) async throws -> [String: Any] {
        guard let eyes, eyes.alive else { throw Trouble("The connection to \(name) was lost. Give app again.") }; eyes.send(w.map { "\($0)" }.joined(separator: "\t"))
        while let s = await eyes.next(wait) { if s.hasPrefix("{"), let j = Droid.object(s) { if let e = j["error"] as? String { throw Trouble("\(name) refused that: \(e.prefix(200))") }; return j } }
        // An answer that comes later would be taken for the next one, so the talk is over.
        eyes.stop(); self.eyes = nil; if Task.isCancelled { throw CancellationError() }; throw Trouble("\(name) stopped answering. Give app again.")
    }
    private static func pack(_ s: String) -> String { Data(s.utf8).base64EncodedString() }
    func screen() async throws -> PhoneScreen { PhoneScreen(try await ask("tree", 1, wait: 45), home: home, app: app) }
    func quiet(_ gap: Int, _ most: Int, _ least: Int) async throws { try await ask("quiet", gap, most, least) }
    func tap(_ p: Spot, _ ms: Int) async throws { try await ask("tap", p.x, p.y, ms) }
    func swipe(_ a: Spot, _ b: Spot) async throws { try await ask("swipe", a.x, a.y, b.x, b.y, 300) }
    func key(_ c: Int, _ meta: Int) async throws { try await ask("key", c, meta) }
    func keys(_ s: String) async throws -> Bool { try await ask("chars", Droid.pack(s))["ok"] as? Bool ?? false }
    func fill(_ n: Node, _ s: String) async throws -> Bool { try await ask("act", n.i, 0x200000, Droid.pack(s))["ok"] as? Bool ?? false }
    func enter(_ n: Node) async throws -> Bool { sdk < 30 ? false : try await ask("act", n.i, 16_908_372)["ok"] as? Bool ?? false }
    func rotate(_ side: Bool) async throws { turned = true; try await ask("rotate", side == wideBorn ? 0 : 1); try await quiet(300, 3000, 700) }
    func glance() async throws -> Data? { (try await ask("look")["grey"] as? String).flatMap { Data(base64Encoded: $0) } }
    func picture() async -> Data? { ((try? await ask("shot"))?["jpeg"] as? String).flatMap { Data(base64Encoded: $0) } }

    // MARK: apps
    func apps() async throws -> [Phone.App] { (try await ask("apps")["apps"] as? [[String]] ?? []).filter { $0.count == 3 }.map { .init(id: $0[0], start: $0[1], name: $0[2]) } }
    func install(_ f: URL) async throws -> Phone.App {
        func places() async -> Set<String> { Set(await Droid.adb(["-s", serial, "shell", "pm list packages -f"], 30).out.components(separatedBy: "\n").map(\.trimmed)) }
        let was = await places(), r = await Droid.adb(["-s", serial, "install", "--no-incremental", "-r", "-t", f.path], 300)
        guard r.code == 0, r.out.contains("Success") else {
            let code = r.out.groups("INSTALL_[A-Z_]+")?[0] ?? "", why = ["INSTALL_FAILED_UPDATE_INCOMPATIBLE": "The app is on \(name) already, signed with another key. Android then wants the old one removed first, with its data. I don't remove apps I didn't install.", "INSTALL_FAILED_VERSION_DOWNGRADE": "A newer version is on \(name) already.", "INSTALL_FAILED_NO_MATCHING_ABIS": "The app isn't built for the kind of processor \(name) has.", "INSTALL_FAILED_OLDER_SDK": "The app needs a newer Android than \(name) has.", "INSTALL_FAILED_INSUFFICIENT_STORAGE": "\(name) is full.", "INSTALL_PARSE_FAILED_NO_CERTIFICATES": "The .apk isn't signed. Build the debug version."][code]
            throw Trouble("The app didn't install. \(why ?? "")\n\(r.out.trimmed.suffix(400))") }
        // An app gets a new folder each time it is installed. That tells which one it was, without reading the file.
        let new = (await places()).subtracting(was).compactMap { $0.groups("^package:.*=([\\w.]+)$")?[1] }; guard let id = new.first else { throw Trouble("It was installed, but I can't tell its name. Give app as the name on its icon.") }
        guard let a = try await apps().first(where: { $0.id == id }) else { throw Trouble("\(id) is installed, but it has nothing to open.") }; return a
    }
    func launch(_ a: Phone.App, fresh: Bool) async throws -> Double? {
        app = a.id; let r = await shell(["am", "start", "-W"] + (fresh ? ["-S"] : []) + ["-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER", "-f", "0x10200000", "-n", a.id + "/" + a.start], 40)
        if let e = r.out.groups("Error[^\\n]*") { throw Trouble("\(a.name) didn't open: \(e[0].prefix(300))") }; return r.out.groups("TotalTime: (\\d+)").flatMap { Double($0[1]) }.map { $0 / 1000 }
    }

    // MARK: what the phone's log says about this app
    func faults(_ a: Phone.App) async -> [Fault] {
        guard let log else { return [] }; heard += log.all(); guard !heard.isEmpty else { return [] }
        try? await Task.sleep(for: .milliseconds(250)); heard += log.all()   // the rest of the report
        let l = heard.compactMap { s -> (pid: String, tag: String, text: String)? in guard let g = s.groups("^\\s*(\\d+\\.\\d+)\\s+(\\d+)\\s+\\d+ [A-Z] (.*?)\\s*: (.*)$"), Double(g[1]) ?? 0 >= since else { return nil }; return (g[2], g[3], g[4]) }; heard = []
        func me(_ p: String) -> Bool { p == a.id || p.hasPrefix(a.id + ":") }; var out: [Fault] = []
        for (i, x) in l.enumerated() {
            let same = l[i...].filter { $0.pid == x.pid && $0.tag == x.tag }.map(\.text)
            if x.tag == "AndroidRuntime", x.text.hasPrefix("FATAL EXCEPTION"), let p = same.dropFirst().first?.groups("^Process: ([^,]+)"), me(p[1]) {
                out.append(.init(text: "CRASH: " + Droid.cause(Array(same.dropFirst(2).prefix { !$0.hasPrefix("FATAL EXCEPTION") }), a.id), fatal: true))
            } else if x.tag == "DEBUG", let p = x.text.groups(">>> (\\S+) <<<"), me(p[1]) {
                let frame = same.first { $0.groups("^\\s*#\\d+ pc .*(/data/app/|\(NSRegularExpression.escapedPattern(for: a.id)))") != nil }?.replacing(regex: "/data/app/\\S*/", with: "").trimmed
                out.append(.init(text: "CRASH in native code: \(same.first { $0.hasPrefix("signal ") } ?? "")\(same.first { $0.hasPrefix("Abort message") }.map { ". " + $0 } ?? "")\(frame.map { ". In the app's own code: " + $0 } ?? "")", fatal: true))
            } else if x.tag == "am_anr", let p = x.text.groups("^\\[\\d+,\\d+,([^,]+),[^,]+,(.*)\\]$"), me(p[1]) {
                out.append(.init(text: "NOT RESPONDING: \(p[2].replacing(regex: " ?\\(.*|Waited.*", with: "").trimmed), Android noted\(await stuck(a.id).map { ". It was stuck in " + $0 } ?? "")", fatal: false))
            } else if x.tag == "ReactNativeJS" || x.tag == "flutter" && x.text.groups("EXCEPTION CAUGHT BY|Unhandled Exception") != nil {
                guard await shell(["pidof", a.id]).out.split(whereSeparator: \.isWhitespace).contains(Substring(x.pid)) else { continue }
                out.append(.init(text: "Error in the app's log: " + (x.tag == "flutter" ? same.prefix(4).joined(separator: " ") : x.text).prefix(400), fatal: false))
            }
        }
        return out
    }
    /// The first words of what went wrong, what was behind it, and the line in the app's own code.
    static func cause(_ l: [String], _ id: String) -> String {
        var parts: [[String]] = []; for s in l { if parts.isEmpty || s.hasPrefix("Caused by:") { parts.append([s]) } else { parts[parts.count - 1].append(s) } }
        let first = parts.first?.first ?? "it doesn't say why", last = parts.count > 1 ? parts.last!.first!.replacingOccurrences(of: "Caused by: ", with: "") : ""
        let at = parts.reversed().lazy.compactMap { own($0, id) }.first; return "\(first.prefix(300))\(last.isEmpty ? "" : ". The cause: \(last.prefix(300))")\(at.map { ". In the app's own code: \($0)" } ?? "")"
    }
    private static func own(_ l: [String], _ id: String) -> String? {
        let f = l.compactMap { $0.groups("^\\s*at (.+)$")?[1] }, near = id.components(separatedBy: ".").prefix(2).joined(separator: ".") + "."
        return f.first { $0.hasPrefix(near) } ?? f.first { $0.groups("^(?:android|androidx|java|javax|kotlin|kotlinx|dalvik|libcore|jdk|sun|com\\.android|com\\.google\\.android|okhttp3|okio|retrofit2|io\\.reactivex|com\\.facebook\\.react|io\\.flutter)\\.") == nil }
    }
    /// Android notes where every thread was when an app hung.
    private func stuck(_ id: String) async -> String? {
        for _ in 0..<4 {
            let t = await fixed("dumpsys dropbox --print data_app_anr | tail -c 200000", 15).out
            if let r = t.range(of: "Process: \(id)\n", options: .backwards), let m = t[r.upperBound...].range(of: "\"main\" prio=") { return Droid.own(t[m.lowerBound...].components(separatedBy: "\n").prefix { !$0.trimmed.isEmpty }.map { $0 }, id) }
            try? await Task.sleep(for: .milliseconds(500))
        }
        return nil
    }
    /// bench/phone/Reader.java, built for Android and packed. After a change there, run bench/phone/build.py reader. bench/phone/run.py checks that the two match.
    private static let reader = "pXsJeFzVdf+5771ZNZJHI6+Dl/FItsdgS7IsyZJlG8tabBlZFpZsvABmNHqSBo/ejGZGkgUN2EDYAkkISw2lEMLeQoCQNgSclgZKCeWfkgYaF0gLIRukNGm2f0Ia6O/cd2f0Bki/9qv0/eace+65y7v33HPOfdIMm0f99etbKDF54qIlqa6rpv921dQLDzxtzo2Ir/e1t757+2aiDBEd3dcYIvVzahPRLmHL9wD3uIiGQf/NTbQA9PYyoi+BDgaIdNDvVxLtP4OoEz3cFkM9cCfwBeBe4IvAY8BTwDPA3wEvAr8A3gfEaiIXEASqgFXA6UAd0ABsANqALUAH0AP0Av3AILAfOA8YAS4E0sAUcDFwDPgkcAPwp8D9wBvAotOJmoB+4ELgeuBLwMvA+0AEz9MGDAIWcC1wJ/AU8BLwDmCsIToNaAb2AWngU8BJ4D2gdi3WDbgcuBP4KvAq8A5g1GIMYAMwCKSAy4GbgUeA54B/Bn4GuOqwJsBmYDeQAGaA64EHgJPAS8CPAG89UQ3QBgwASeBi4HrgbuBJ4BngG8DLwGvA94AfAG8D/w78HHgP8KwjKgOCQBiIAquANUAD0ARsBLYA24CdwG5gADgAnA8kgFHgCJAGrgHuBr4CvAi8CfwAeAf4OUANeF4gBNQCA8A0cCPwF8AHQN967CdwK3AXcD/wCPBl4CTwDPAC8AbwDvAL4PdAoBH9AiuBVqAd6AEOAHFgBBgHZoBLgSuAa4EbgNuAu4D7gYeAZ4B/At4A3gF+C3iacD6AWqAb6AfOB5JAHrgUuA64DXgA+BLwNeB54DXgJ8AHgL+ZaCGwHFgHdAP7gThwBMgDnwJuBu4CHgQeAZ4Avg48B5wC3gJ+AvwK0DYQlQNhoBqoA1qADqAfOASYwBRwFXAjcBfwMPA08C3gX4G3gZ8CvwLeA3wtmCuwFFgBnAHA3VAr0AnsBPqBvcBB4HwgDowCeeAi4DhwC3AH8AXgCeBrwAvAy8BbwI+B3wFGK8YEwkAUaAW2AjuBC4BRwAKmgIuBS4ArgHuBh4EngReAV4DXgDeBHwM/BX4NiI04Q8BcoAZYDdQBzUAH0A8cBIaAUcAC8sBFwDHgCuB64CbgBHAf8DDwl8BJ4BngReA7wKvAxW2wS5j9HABulKqA+cAKYCWwCoCLJLgsglsiuB2CayG4EIJrIBx5wlEldXQIZk4wRYIZEbadsEWEZSM8GmE4wnAE905w+7QFOBPYCrQD24AOoBPoArqB7cAOoAfYCZwF9AK7gD5gN9APnK1ixQDHBWAvsA84B9gPHAAOAoeAc4HzgPOBw8AFQBwYAhJkx5oRYBQYBy4CrgA+CVwJXAVcDVwDXAt8CrgOKFfx68sr7bXUVDmk+JMr7fXVlXyu4p+FfJ7iX1xpr7+hdBYo/mXIF4F6lXwZ2fv2opJXKPkiNR7/1Cj+degsV/z3lf58h/5CxS8Glqj5L1Vj/EzpL3foRx36UaW/SNlBYW6SX2XzDWqei5VtFPRbHP20KHm14r2qLfPBVbb+RqW/RPHPKn3mFyp95iOrZuUxh7zewfN8CnwL5BHFbwUfVna6A/xpiu9fZc+zTc1zmeIL67/F8exs0/vVHNi2L1Dz73CsYafiI4ofU/13OfpnPrNqlq9X8+RzcXSVvfbMH1NjMX/1Knvfmf+sasv8iVW2LW9X41qK57HSiuf1zCj+89CfUPwD4LOKfwJ8TvEvOfiHVs7yGYf8FPgpxb/hkP8M/LTifwN+pjC32KxOwMHPdfD1jn7ucYzLe5FX/FFH/4sdbWsc/BrwRxXfGJvV3wR+UvGdDv0TjnH3x2y/sEOt5x8pnm3mE4rntb1E8RdA/1LFZ8AfV/xR8Jcr/grwxxTPNlzg+XkvU/x1Mdt+ehz206Oed5HykQU77HXYOfvLm2K2fr/Sd8Frch7tgYf5vaSdVCNs2iqpn84Udn27YN+j06Nk0y9LalC5YL+3kXyKhgTHknL6DJ9b/C6UcaWSymRs0elPFf1A0WXCphsF+0CdxmSsWU2Vgn1FAyVlvKilL0p6Br1BPO8BzIlpC0Wh5wblshtRJCjn2wLeph5Ja+hCSTfQbZL20e2SrqM7JF1Gjyv9v5R0I70naTv9TtIB+k/VTpf97yFDUhd5JY1QtaTV1CjpOdQm6W7aJOk26gb1Y8W+TUxr6TVJD9Kbkp5JK2T9Plol6RaKSVpGDaBl4P6f9Pc75fMEyEc3SJ9fR6fJ9Z5PmmD/foDuln4+QPdLWk4PSKrTc5KeTS+p8qty/e31mUuCtguOCXZ5PqLhP0jaS4uk/CwKC45F9vgLMOLfS9pCtYLjRwvNF2x/buoQ7D+X02+Ifedh+jNJV9BD0m8P0bOSBkkIjjGbZH9LkQ14pM1WUoVg2kqrBdvqPPoraeM6PUN2+ZuS1tI/ydhTS1+VdCs9KelcOimpTl+T1G7P9GlFvy5pBf2tKv+d0n9e0ir6hpJ/U9IQfUuVX1bUHncJ/bOkg/QDRX+o6I8UfVvRnyj6b4q+q+jPFP0PRX+u6C8U/aWiv5J0P80VTM+jpYJ9vf281Zj3C5JW0T9KOo++o+SnJB2k78s8brtc35WY9xLBYdne51XIgJoFu1x7X2PQ/3OZ53XI8hr4AY/M87oU3UELBNOdktajvxbBud9e+jHZ9N8V/amiv5bxfwH9haRn0F8r+jeSrqEXZU7goip53hdSl+Cc0SCXpB5FNXIrOdMWNf+N8GQeFbfvlPQQ3avofZKeSw9LqtO/SjpI76gyTB40QWslXUp1kl5AGyRdQpsljcr5tKnx2tQ6tWEl/0TSVYrGFF2tqL0um3AeHpR+q5Uek7SaXpe0m1YKzoF7ZH+b0f/3JG2jNcIu87nagp14SuYTi8kvOJc4jd6SubI9nw48z79IuojKBOcR59JnZT7RQneRXb5X0jA9Iela+v+S6nSG4JzC7qcL0cGm9bRQyhsk7Vb13cjq7XKjok2KNkvqYh8ftHM1jsdBFYP+vs2mbkf9Q47611U9jyEc+eAH+DmKS8I7ql7DL9ffttLuKxPkyHhIsAcU8hf7r+o4958IVtCH64xiu4qS/gypX45yBbyap5hfcy4W8ogrxM3iPuNR4x+nvTyZgLfKpwWtyCY6QUM+g0KnN9yDz3BMC/mt+kV0jd/vneMtjEtkr81E8CLp5efIZxHFewE/dxiliUgj1iQgOOYFUC7cDzjmWcF2tAzA/95K2ci90PNTWOP7lE6VmhW8WkaHKv3H+kTkUuyfn6L6fDzpGagPGyco5LLqa6nDFTb+mCSHz8MU1v16q273sIP791uRNZhLwN/in6TldzUJA7acQXRtQ1+f5ucZEI2iu0nvIStyGezU7+n2+vUWbxUt887FLE/Hyvm983x05lqv17fZ64HeZ5FBin2xNRPBSc4lvC1et5LGolXeY9R0VRXWJq/qysFnmfe0eLCm27Gmqx6divkmgrmi9JTbLSYif4Qbmt84pesi9kRo44Z7FmP8mzBHPEXwOvk00TJ73mUY70b4tLC/V9gca5ZBo9JfqeloozvuWa2aS65tpZYNTmAfAnJ9NV5f8ZJnQ9CDeGDVX4tYG9AqNb6vzbYvl36a85+JSBNHYC0sUpSpP04RUUm2bmHfl0rdLsyQvcOe5XMwyz9nCwBf6eCDs3y0QvIR4pE5XntUXyc1zsOqsFPd6O9h1EzIO3iZK6R164QnuBJj259+o8rjp9D+UE9oY+iM0OLQ79cY56C9+PZq5KZhox5r9ElYiG0bsV+J3Grku2Fjcan87SrdB+sYQc3nqaTm9Srdi5oDqNlU2uYfQrnYrrBxeqn02VAiti1s6KXSr4rLYxvCxu2lfX9R3BhbEzbWl+reLe6OLQ8b75XqnhCPx+aHjetLpdeLZ2JlYWN5aQ+XiepwxRxxhs7bE6ZHYAFbhVX/KAltNZ0U3TCDiWAlW4F2WTVKZcVSDUr+Yul0lHzF0mrcubxc4nP/eCakGedMe+by6W8Tu5oDS2i+5sW5/xN42su+fpn+jYb7dX/Z89XPPX6/4St/vua5l9UuekJRu92pQEDEvj9fO6pahaIFDXGTuNvWCYUKMru8ms4tmf/xaLdhz9+ALRzfrrTLbi8vc60zyj1tRqeII6G/fY5Lg6a/oCkedFWW0fGdT703sfUT9O6TZf7byyr964wybaPBfmK1mO+fI+f1JInbYq9MBFtwHgI61gBjV8mM1Qp+yqaRDbDEAHy9QdgPTVRb9Y/RmzoydiGqlxtNHZoYQq/dHtJf9+pzq3xV1HDCR8u9jz2//nLsFw49Wj3P3jbvlT7ghzxOGGeX9zWC9Z6IzMM5WE3fRb5pYOQlcuRW4rl+G2V+n+XXrSC/3/Ib7E/YGi5bP9egY9d0fqNxnn7szInIJVIaNVbhXI2h7ZCnHKe/hjIa+wXZh+ey6ec3XDWtesId7fn6q2hi6wrKPh2gIS0Av3wWWVurKdJhBZPoI4C5NeMOBX+u/ZbYypZjTtfA882RM74CnFdyl5J48L+zvVmL8mtyBTWsgq9gccc9vBtXfcQiOHZsE6y/nGK7nP2jdVmh9USEo1Bss3hwSNMIXkRqwX/o2ch9sL2AtkyLOuLMcmPDTeUEi/HxbuMpjTD8jFW/lnKGs1+r/nzSdD/Fyoc0g2zrUDWR0+Ts5JMUPJh2ck+YPMLa+giJhgC/UdPK6NB3X33+c0cFHb5D0N1/LSj7wlq687kGeu/VJroj10zf/c7drsaVaffGM69zz6j3HAn1DnCXese4Qb3DXKbeiXHeQKJM+tOvIAZfC1wE9HBOBfAdmPN4zrU4r0ypd2+aylv4h9/fqXnjDivg39uxOp9HOYkVcpY0+a7OmSM4cxOPI6ZMy/zgc7CJKTliSFSH+rCD60RIt+pnKKLDEuvvpAbQ6rmoMV4hlm/Vcc4gRz2eETEwuFS2j2p2zNGwd7BA42bKRJbBysPGLdiBCLgA+l1O9SIgssH7OaKC3gWKSK+vpWzwCyzTl+lzKGrYfRk02FRGg3t5Dx9C9hUw7LKvWLYifL8K6BPBkKQsb1S0gWIvhXEX55Pg1irUO1DN8Z7MPsEL7Of/jwPCLW+aB4WX9ggP/YsQ/QdAh5CvWJHFMovj/FIrvotdMbsvIkTCFYo0uXAPLTewJ0sLNXqorCogRMgT+m3IL34ofjNVzneK0FL2MuUVp1wuIazYWxVyr4TKHu33xGH6AuZ3Jj+ZaBUueU+OuQoSK3KFzNhaUEIED27hU4RsYiutR15nBTdLXzgRvF4+X1gcwVNcrlqsw7PruEkU+mIt3hEruFWtp1vSqGbnOprMdULoRSiOPxtkxoODjrN7N/LDpRQzyvWltEp3WmuFfH9/hrTJgxhdkFc9Y418D/C6i/1JEH1u9/mo1Xda8YwKd2h10y1VMhuOiqVU5WmjkNeomfK2ogdev0Uya4u9WyH3lfMgIZqqK+QY9s+e4j4XPDWv1pAop5DGHjfInlRE4E23Umgu+9dgR8BVRU97qkUPpOStbj6LqsqgEYCGp8oboZAv5M97VyH/btLCdErXtnbqbv1NQw++0vkBvenSva/s/YAeHXxlPT4bXzMM/fqO3brQTmmaiP0oFGE/LeSefFda5xLMKACJoayT39OEy5AtwEtERS3O1uk0pFfhRKU4OleFDWR/Wy1a3jGkzcMOn+BTp8Uo7KpA6Y8xr4ArE7kQz24Fj/AdQL4lj2oLoBERmUidrFnHUd0Vdt8ofYCbAu6w5ybJeyjgqd7fh7W2ItPw9AGPFblD0sVe5Hirq2/to8X+hbTL73Ptcvtw2o7izhJwW8F6mdnWRHZTljNctFopPbqfkvDKi0HD7nuoekMfDSGz3+X1uNinDHkC2pDbwNgXs9V5aoK75RzYzwx52J9H3W7YIW7qsLsw9nNCvvO7QAuBu5ltxX3lyEJ7y7d+Zus3r4ziRpWJfAZWYEU+hxt0mC0AFoty/Q005gnTTqHKsGCvzB0y2IHYGsThIL9HDGgtmqfAU+zXUc3OgbXiiYq67bPhlj27ZU9u7gk7+iXZY5oz5uAt0kevxPqvwS4irtWPU4ORiYwgn7CCo2os3JB0QaFfWvXXoDagTeBGwGsZO61ci+r22Locm6VRwx7bfqoaObbBK46xH+ccAmMjCn+LR3dJv9Uo/7Yk6LfyXLKlnRT0SQ3ZvQYN+zz+Tr53rVSrGxV2XBEO3x6qqm48G1bT5zJc6pS653v3n/bUlWNuF1ZkM0U9Lqw8v8fORG6lKczsdqzKkIdP4EK5q+z9bXqXup3dKb0/ZN5l3mqKIivLBFcTe/kLYFdWcIh3CPcuexZl0H6A40agxT+XwuXsI3v5ZlbBq4OTVMGe8V3yl7fAE4vNyOjOa/Hj7hMc5ntkRaiu4X0/tZZ7SSuH/Zw3nw4+FtOZj1bY61xB4TlbhBbUC20Qub5I7+sBPVzxPmRxls1h2VtzWPZpyEwle0zJmuBLEzxvL+/JW17IvPNEqx+3Tz/78F77Zoy6y/1cdwf21odnDvikzMeyrxCPcXmA+YC8N1xeVohtmh5EJnf4A55lX9BAj7dhnZNCg1fZIXWD2pCAjxdhrVVEdaxd5M+w21wT0bPBe7CCS0UFYtlSwX+HfVu+S2cf/Rv4Rpd8t8A/t8I0eL39Mra87moOfk5UwY83+z4tCl4+jvwYPl7bLLPgywS/6+QdRIYU2YY14OhwreO+bwV7eGU0jtr2TXhArnKL7oHHTch7/Dpo7XdIU0XpoENqFqV7HVKrKD3HIR0pSs92SI8UpXsc0qNF6SGHNFeUHnRIs0XpAYc0U5Se55BOFaXnOqRjRek+hzRdlO7i1VLS0Q+tQxgJXou+AOWrOMuFFlv6WaoF52e7SzKkmObpYBnqXSzjWBF12yfLLd8D3CI9eRdreFhDemLY3BTLQffJ+u6Pr7dn4Wnx6ORpYOlKub/9cj7OLK1Byrd/rPwCPURV7qXUmOD595XoyPkX299kZy0oh2QW41P3wIdkfG0JLJTr4iI/8qdQYc3ABwr7IlqQ9U1E/MjhOZt8iLbK++ROWVd4Q8LyMs55gp1S3hTktycdPC+099ApzScmzp1Py588heSbsxGVLFbYOXyryuV9ihbyUE3+clmX8o1KbqhMoJJ2yPw9JDV2yLsE1+mynd2mQrVpod2yvFuV+X2RUH8r1yRtLr4HFervwpr8+55evCsIB/pU/UZwmlxVW6+qKNcVNRRtUXSH1OtX/RjqPaU9b10+u7+kPPsr1P8gCPW3R5f6+0kndcm/Twr1vyKazCflm3Zai5qNqq5W0briHOtleZuSdyt5N9rYz75Rvus6q2QWtu7Zanx7rQ35HPZezZc6QXyuVbLFqr+NqBPq76TCR8gqRYw8a6JWejqK3VhH3k2JVNJK5reQe5NNtS1tpG9pW00r2jsGe3b3HW7fs33vrq6+wcMDXYOHB7v2Dx7u2NG+Z6Dr7L1dfR1d5EP9tsMt+CHRQVpHD/k6etsHBvrbB7HunRTqbKmpGZix8mNmPpnoSMVzORLdpHd3dxPyWb2np4e0nl4SO0nfuXMnGTv7u7aT6CWtF931dgLQ6oWWp3fnzp7ubqj39kICsQsfPQeZ38kfUoqEvnePGR82szX1bbP8ujbyKr6NNvTGreFsOjlcF08kzFwuOZRMJfMzOTM7lUyYde1O4YAt7LFG0iUNM5m6vcn2yXx6PJ5Ppq2a3VZJs64p08r3JnN50+IRw3+wYRstKtYl0hb083UdTI/m22jhR6p6JGmj5R+pyYxj4vnkFAa3J1v9cSr98cSR+Ki5K27hExOLfJzSHjOXTk2pZ44VNUaz8cxYMpGr25bMj8czNR3p8UwWj9ydzuJZnH19VNMaSY46H/VDGm204KNVe8xEyRqUVHQ7FzWNfiaTqeGafV17BmC0bVRVWmcNp8wPNdgRZ2F2cCwLq/hQg950OsOrs9ApHJjBbo53pNKJI84a3qm6QXzszSdTuTaaV6yZhKBuWzxnNjc6H30qaU5jHzOTeWkkbbS0tOosc6ZjLJ6NJ/Jmdlfp0hTqVcNwacWuNBuUqqsrrSsx9LqPmmobbfofN+hLD0vbqNkTt0aVlTT8r1u3UeP/uM05SWs4PW23WtI7HE9NJY/UxS0rnZdnqG4gOWrF85NZuccfrcYep6dzvGkXxqfidck0LGJkxMyawwWPsGy2ZiZvtmez8Zndk3ls0UAe5jHeRhVFhe4km9LCknKnmUtkk5l8Wh51Z01pL/OKdXL/C+LTPk5cmNr8YuUf6qs/m7SK4mBRXOhATTWFzapjwxowJyZNK2EWuyjWSJNro0qnmB12qWbX0YSZsV1XlUPMnkm5lFJhNjuZyZvDjmZznRpQiA/xkgYd0l3x/FgbhRyS3UMXSnfgbLtn0rLstk5NrETSks7mwzLpI3iKJeryWJfKCk5hXqksPW2PtswhzpojKUyMfXYun51MOG2gRGGXmR9Lz/YpnYM0NI4SxW2W4o50ips410rK5VrJAYIOqd3+w5JNaJnOjtZdmMMB2Dmwu0+OxcOXSAvL6hnoPOtwT98gGYMH+hHViw6NXIPpeC5Prr2D3WsR4/eRtg8BeR+H7X07yb0PQRl8mU3lDyoQivchQHvxYYvc4Dg4QyzrDpKBD4R9iA6uRqcHEe0PQu8gQjzSAP0gcgINCsZBNESxV34cJO3QNgDKh3po4SGnf+6PZxNmyt4hR82HfGbo0Eetu+rQxxhaibBgU9ohzBfHhNxxjrUmBeKOmIuq4WEqw0dHHIchnZ2hsJpGLeJ+bSE+2+ZF1c66HmdSAGOybAOgqFPpD+gUB0nKEF4bl+LaXe09fRT5UF1Czay2t31vX8eOrj20o6DBK1Vb4oVrYQXZeG1n+2D7bOqHvLBrz+He3R3thfzwcG9X33ake7v+7z0NDLbvGYQhdnbtp/b/W3dndR3ANlm5aTMLmsmY1jAZoDlyD6XzWEbSh9JHyZ2A52uHgTOFuSdSZjxLcxPp8drC+DnpIiaT5E2olIc8CXv5WWTl40krR+Uqg+qamIzj3BiJdGaGQglsdd4cSMRT5rCd61BlYjKbheJgctzclUylkpjRsJlAXGSaMvMmVcBBozyYtg2P3KbdqQ5vSi58pLPkN9miB2cyJgYzjybzpI/U1JMxkszjMUZS8VFMcySd7YuPmyhj2mOozPJzj5p5moeP9ql4Up6YLl7Ozng+TpUQb0sjYcr1WAOYvGmRF6KO+GTOtLkxOFEqL3Ad0M1TgIt8mORgFVya9YdyqA57cQqRks12PsSdZiIVRyB2qvMoXfIRuduuwlOSr1DK2SzP2WZ3mMnRsTyVMQs7Z+cl28pwKttyqTc+ZPIuzMgReuMzMAxubWd7krWdtFyE0kxZPpMSyWcMyXLB40jnKnvoTx41sVE8XjE9Ig+X0um87MVxo6AqLiNLMZ3rEmShnWzaFwHZXj4UT3wwmU+ZtoifjBd3Hw5IzzCn7ZOYkZwfa56THM6PkV9ynEDBzsCb1hQZo1lzhjxj8Vyf7BbMWAcboJbE+EmLXeBsikq+ZCGOkztpTaWPoP9krt12gWXJXMeYiZXBOkDTLpjDUp5KKrknmetMjsJG/clc13AyXxB2jWfyM9yqS0Zy2ao7nZjMFXqTBcgxXq+ZxyxoToHbnbW7ZEHaGp0dDGP0wxan09lhCiRzMGME1ELNgMmxFT1Wgh9LT+N4FW0GPe1LwsekcPL24jrIrc8ZS+bNXCae4GdWAZiMC9NYKOPCjDlK+hEsZXkqPj40HK8ZhyvAISwUkZSZNevISMkQmpImZ6TMEaxjyrRGsTtGKo1Q4ONPaZ8sSB8hgzsifTx+FB/gtHFcmzGixXtbZmG7cV7iyOIg4pm7LOxejqqQ8yZHkgkZIdi/pCcxVHqIPRRp6Hdu+mPuqaSzWlnGYd7eDJwhbDRP5Tgb8CLj7Xas0TNHRqkSThAKOBxJS50eT4az0BQroK85+HDmmuSGgHubh3J2xr7FqnCYxLxdE5NJ+CQvx8XepGXSXKRN7LHOSebHZp2TKyvPuSubtvA87iwn+Cbp2UmLBJxgjr3VspyZ/+8u4+RmBX7eHB9K+4pAFbnSg+njsjxN6HYMJ9fIJS+CG82lTDMDkkG/IPl4FqcjNzmUs/20KzedxJn02xGDl4cq8vEjpu1JZUd6HiHAkMfalZdHuSyfLt46uMALZxe8+WIAyHMWhgCQT2P4fHoyAdNh6+LP5Dg+2RdoiFGeSeuIlZ62yAXHnExBlqEATu5ssHFNxVOTOH2S7B4hYzqeOkKuaektPNPKVfgujvJuzPCLok/QHeKSSzpbLo4OwUYQSKMbo8Pm0eiaKAdEhBBew7XjMEFUZHHAcOlFJbzK2gR7g9zkeC66cQQRzFwThTmvjWeS0Y0NzWuiubH42nVoVN/SGG9pXdfQHDfrm1qbE02tresa1w+PNG2INzc1Njc2x0caWtavW49ep8xsDsOhUWttQ23j2mFzKvoJEt87dh9pK8Sz2mKxcL1Ww4xrgb7AXNC/wLfgoC3wQrBtQRWE2xZ4F4wsuNgWs9bBBd7ZAmpJCEE3ROj4541na0TlGzUEiYbSf9bolTetcFEViR3CKxYCXuPqY8brTeL4MeNEs/B+dqXwvny68D4K/mqmKD/aIry/bBFXR15qxceX24T3xCbhe3EzpCuE9/bVwvs68BD4Z7cJ76lu+53fsTabXtNmv9e7rW1W9piif1X8v9HZ70sxn9lkv9cd26T+V3ST/T+YvZtsPaZzFA0qWqXoPEX5e1Pnbpr9H1bne9nCd5Y1x/eWdZr97rJBs99f5veWhe8wu2n2e8wiYuvwd5n1iHrGlZAH7e/T8f/XahF7LP6usxGx++I14Beyuvq/Wz1oy3nO7og9P/6fWp64UN+x/i8="
}

/// The iPhone simulator.
@MainActor enum Pod { static func find(_ on: String, _ b: Brain) async throws -> Hands { throw Trouble("iPhone apps are not there yet.") }; static func off() {}; static func quit() {} }
