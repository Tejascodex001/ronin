import AppKit

/// Tries out a phone app the way a person does, on an emulator or simulator that shows no window: opens it, taps, types, turns it, and notes what goes wrong.
/// The twin of `Tester`. `Droid` and `Pod` are its hands: both answer with the same kind of screen, so everything a step does is written once, here.
@MainActor final class Phone {
    static let shared = Phone()
    private var hands: Hands?, app = App(), shown: [String] = [], places: [Box] = [], told: Set<String> = [], bad: [(String, Int)] = [], brief: [String] = [], gone = false, own = false, busy = false, drop: Task<Void, Never>?, tapped = Box([]), froze = "", blank = false
    /// What this talk found in which app, over all calls: a brain that forgets it goes on trying for ever.
    private var tried = (app: "", calls: 0, all: [String]())
    /// Real phones and unknown apps the user said Yes to in this talk.
    private var agreed: Set<String> = []
    struct App: Equatable { var id = "", start = "", name = "" }

    static func use(_ a: Args, _ b: Brain) async -> String {
        guard !shared.busy else { return "Another job is using the phone right now." }; shared.busy = true; defer { shared.busy = false }
        return await shared.go(a, b)
    }
    /// A new talk: the app is let go, and an emulator he started stays warm for the rest of its 15 minutes.
    func rest() { tried = ("", 0, []); letGo() }
    private func letGo() { hands?.close(); hands = nil; app = App(); shown = []; told = []; bad = []; agreed = []; gone = false }
    private func close() { letGo(); Droid.off(); Pod.off() }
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
            // Numbers and other texts of up to three letters can't give anything away, and testing needs many of them.
            if !own, b.sawPrivate, steps.contains(where: { s in let d = s.text("do").lowercased(); return (d == "type" || d == "select") && s.body("text").count > 3 || d == "press" && (s.text("keys") + s.text("text")).count == 1 }) {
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
            let s = try await look(h); if !gone, told.insert("clipped" + s.mark).inserted { for t in await h.clipped() { let p = "Text is cut off, now or when people choose larger letters: \"\(t.prefix(200))\"."; if told.insert(p).inserted { note(p) } } }
            if a.yes("picture") { if b.sees { b.picture = await h.picture() } else { said += "(No picture: you can't see pictures.)\n" } }
            return said + (list.isEmpty ? "" : "Steps:\n\(list)") + report(s, h, !steps.isEmpty)
        } catch let e as Trouble { return Task.isCancelled ? "Stopped by the user." : (said + e.text) } catch { return "Stopped by the user." }
    }
    /// Finds the phone, puts the app on it when it is a file, and starts it afresh.
    private func open(_ want: String, _ on: String, _ b: Brain) async throws -> String {
        let f = try file(want); var ios = f?.pathExtension.lowercased() == "app" || on.groups("iphone|ipad|\\bios\\b") != nil || f == nil && on.isEmpty && ((hands as AnyObject?) is Droid) == false && hands != nil
        if !ios, f == nil, !on.isEmpty { ios = await Pod.knows(on) }   // a simulator can have any name
        letGo(); own = f.map { Mac.project($0) != nil } ?? false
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
        let took = Date().timeIntervalSince(t0) + s.slow, secs = Int(took.rounded())
        if stuck, took < 2, !s.stuck {} else if stuck, took < 5, !s.stuck { froze = " The app didn't answer for \(secs) seconds after it."; note("The app didn't answer for about \(secs) seconds. On a busy Mac that can be the emulator; if it comes back at the same step, it is the app.") }
        else if stuck { froze = " The app FROZE after it."; note("The app froze: for about \(secs) seconds it didn't answer\(s.stuck ? ", and it still doesn't" : ""). After five, Android tells people that it is not responding.") }
        for t in s.toasts { brief.append(t) }
        for f in await h.faults(app) { note(f.text); if f.fatal { gone = true } }
        // Android's own "keeps stopping" and "isn't responding" questions: said, and answered like somebody with patience.
        if let i = s.nodes.first(where: { $0.id == "android:id/aerr_wait" }) ?? s.nodes.first(where: { $0.id == "android:id/aerr_close" }) {
            note("Android showed: \"\(s.nodes.first { $0.id == "android:id/alertTitle" }?.text ?? "The app has a problem")\"."); try await h.tap(i.box.mid, 50); try await h.quiet(250, 2000, 200); s = try await h.screen()
        }
        // A nameless thing at the top of a scrolled screen has nothing before it to tell it by: that one was said already.
        for p in s.problems(app.id) where !told.contains(p) && !(p.hasSuffix("is.") && told.contains { $0.hasPrefix(p) }) && told.insert(p).inserted { note(p) }
        return s
    }
    private func note(_ s: String) { if let i = bad.firstIndex(where: { $0.0 == s }) { bad[i].1 += 1 } else if bad.count < 60 { bad.append((s, 1)) } }
    /// Waits until the screen stops changing, and a little longer while a loading circle turns.
    @discardableResult private func settle(_ h: Hands, _ most: Double = 4) async throws -> PhoneScreen {
        try await h.quiet(250, Int(most * 1000), 150); var s = try await look(h); let t0 = Date()
        while !gone, s.loading || s.empty && !blank && Date().timeIntervalSince(t0) < 2.5, Date().timeIntervalSince(t0) < 6, !Task.isCancelled { try await h.quiet(250, 700, 400); s = try await look(h) }
        blank = s.empty; return s
    }
    /// Puts the keyboard away with the back key. That key would close the app when the keyboard is only just sliding out by itself, so it is looked at twice.
    private func hide(_ h: Hands) async throws -> PhoneScreen {
        var s = try await look(h); guard s.keys != nil else { return s }
        try await h.quiet(200, 900, 450); s = try await look(h); guard s.keys != nil, try await h.hideKeys() else { return s }; return try await settle(h, 1.5)
    }
    private func report(_ s: PhoneScreen, _ h: Hands, _ did: Bool) -> String {
        let l = s.controls(); shown = PhoneScreen.keys(l, s); places = l.map(\.box)
        let bad = self.bad.map { $0.0 + ($0.1 > 1 ? " (\($0.1) times)" : "") }; if tried.app != app.id { tried = (app.id, 0, []) }; tried.calls += 1; for (p, _) in self.bad where !tried.all.contains(p) { tried.all.append(p) }; self.bad = []; brief = []
        let sofar = tried.calls < 6 ? "" : "\n(Call \(tried.calls) for this app. Problems the phone showed so far: \(tried.all.isEmpty ? "none" : tried.all.prefix(15).map { String($0.prefix(140)) }.joined(separator: " | ")). Unless a main part of the app is still untried, stop now and tell the user everything that is wrong, wrong results too.)"
        let front = s.front == app.id || s.front.isEmpty ? app.name : "\(s.front), another app"
        let list = l.prefix(90).enumerated().map { "\($0.offset + 1) \(s.kind($0.element)) \"\(s.name($0.element))\"\(s.state($0.element))" } + (l.count > 90 ? ["… and \(l.count - 90) more"] : []), text = s.text
        let head = "\nScreen: \(gone ? "the app is closed" : front) (\(h.name), \(s.wide ? "on its side" : "upright"), \(s.size.r) by \(s.size.b))\n"
        let fine = "No crash, freeze or cut-off text was seen\(did ? " during these steps" : ""). That says nothing about whether it does the right thing: compare what it shows with what it should show.\n"
        let wrong = bad.isEmpty ? fine : "Problems seen:\n" + bad.prefix(25).map { "- \($0)" }.joined(separator: "\n") + "\n"; if gone { return head + wrong + sofar }
        let words = text.isEmpty ? "(The screen shows no text.)" : text.count > 5000 ? text.prefix(5000) + "\n… (\(text.count - 5000) more characters)" : text
        return head + wrong + "\nControls:\n" + (list.isEmpty ? "(none)" : list.joined(separator: "\n")) + (s.more ? "\n(There is more when you scroll.)" : "") + "\n\nText:\n" + words + sofar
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
            let was = try await hide(h).mark; try await h.back(); let n = try await settle(h); if gone { return (false, "Going back made the app CRASH.") }
            if n.home { gone = true; return (true, "Back closed the app." + told()) }; return (true, "Went back." + (n.mark == was ? " NOTHING on the screen changed after it." : "") + told())
        case "home", "rotate":
            let old = try await look(h); var r = "", to = old.wide
            if what == "home" { try await h.key(3); try? await Task.sleep(for: .seconds(Double(min(20, max(1, a.int("seconds") ?? 1))))); _ = try await h.launch(app, fresh: false); r = "Left the app and came back." }
            else { let side = text.lowercased(); to = side.isEmpty ? !old.wide : side.groups("land|side") != nil; try await h.rotate(to); r = "Turned the phone \(to ? "on its side" : "upright")." }
            var n = try await settle(h)
            for _ in 0..<5 where !gone && n.wide != to { try? await Task.sleep(for: .milliseconds(600)); n = try await settle(h) }   // a busy Mac turns it late
            if gone { return (false, r + " The app CRASHED.") }
            if what == "rotate", n.wide != to { r += " The app doesn't turn with it." }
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
        if let k = s.keys, n.box.mid.y >= k.t { s = try await hide(h); guard let x = s.same(n) else { return (false, "\(who) went away with the keyboard.") }; n = x
            for _ in 0..<4 { guard let k = s.keys, n.box.mid.y >= k.t else { break }; let m = s.mark; guard try await swipe("down", s, nil, h) else { break }; s = try await settle(h, 1.5); guard let x = s.same(n), s.mark != m else { break }; n = x }
            if let k = s.keys, n.box.mid.y >= k.t { note("The keyboard lies over \(who), and scrolling doesn't bring it up."); return (false, "\(who) is behind the keyboard, and scrolling doesn't bring it up. This phone has no key to put the keyboard away; in many apps enter does it.") }
        }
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
        if now.mark == was, brief.isEmpty { let a = try await h.glance(); r += seen != nil && a != nil && Phone.differ(seen!, a!, s.size, [tapped, n.box], [s.keys, now.keys]) ? " Only the picture on the screen changed after it, no text or control." : " NOTHING on the screen changed after it." }
        if now.home { gone = true; r += " The app closed itself." } else if now.front != s.front, now.front != app.id { r += now.front.groups("permissioncontroller|packageinstaller|springboard") != nil ? " The phone now asks whether the app may do something." : " That opened another app: \(now.front)." }
        return (true, r + told())
    }
    private func type(_ text: String, _ box: Node, _ who: String, _ more: String, _ p: Spot, _ h: Hands, _ told: () -> String) async throws -> (Bool, String) {
        try await h.tap(p, 60); var s = try await settle(h, 2); if gone { return (false, "Tapped \(who). The app CRASHED after it.") }
        for _ in 0..<4 where s.keys == nil && s.nodes.contains(where: { $0.can("e") && $0.can("f") }) { try? await Task.sleep(for: .milliseconds(150)); s = try await look(h) }   // the keyboard slides in
        guard var n = s.nodes.first(where: { $0.can("e") && $0.can("f") }) ?? s.same(box) else { return (false, "\(who) went away when it was tapped.") }
        // Looked at before and after typing: a slow phone is still sliding its keyboard in at first.
        func covered(_ n: Node) { let p = "The keyboard covers the box \(who), so a person can't see what they type."; if let k = s.keys, n.box.mid.y > k.t, self.told.insert(p).inserted { note(p) } }
        covered(n)
        let was = s.value(n), field = n.input & 15, numbers = (2...4).contains(field)
        if !was.isEmpty { _ = try await h.fill(n, ""); s = try await look(h); n = s.nodes.first { $0.can("e") && $0.can("f") } ?? s.same(n) ?? n }
        // Real key presses go through the app's own rules, such as "only numbers". Letters no keyboard has, and long texts, are put in at once.
        if !text.isEmpty { let typed = text.count > 300 ? false : try await h.keys(text); if !typed { _ = try await h.fill(n, text) } }
        try await h.quiet(150, 1500, 100); s = try await look(h); if gone { return (false, "Typed into \(who). The app CRASHED after it.") }
        func now() -> Node? { s.nodes.first { $0.can("e") && $0.can("f") } ?? s.same(n) }
        if let x = now(), !text.isEmpty, s.value(x).isEmpty, !numbers { _ = try await h.fill(x, text); try await h.quiet(150, 1500, 100); s = try await look(h) }
        if let x = now() { covered(x) }; guard let x = now() else { return (true, "Typed into \(who)\(more)." + told()) }; let v = s.value(x), hidden = x.can("p")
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
        else if let c = codes[last] ?? (meta != 0 && last.count == 1 ? last.unicodeScalars.first.flatMap { $0.value >= 97 && $0.value <= 122 ? Int($0.value) - 68 : $0.value >= 48 && $0.value <= 57 ? Int($0.value) - 41 : nil } : nil) { guard try await h.key(c, meta) else { return (false, "This phone has no key \"\(k)\".") } }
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
            var still = 0; for _ in 0..<12 { let m = s.mark; if Task.isCancelled || gone { return nil }; guard try await swipe(way, s, nil, h) else { return nil }; s = try await settle(h, 1.5); if let n = hit(s) { return n }; still = s.mark == m ? still + 1 : 0; if still > 1 { break } }   // twice: a slow phone may not have moved yet
        }
        return nil
    }
    private static func json(_ s: String) -> String { (try? JSONSerialization.data(withJSONObject: s, options: .fragmentsAllowed)).map { String(decoding: $0, as: UTF8.self) } ?? "\"\"" }
    /// Two small grey pictures, 32 by 62 without the top bar: is more than a blinking cursor different? A button that lights up under the finger doesn't count, nor the one before it, nor the keyboard with its suggested words.
    private static func differ(_ a: Data, _ b: Data, _ z: Box, _ lit: [Box], _ keys: [Box?]) -> Bool {
        let w = max(1, z.w / 32), h = max(1, z.h / 64), lit = lit.filter { $0.area < z.area / 4 } + keys.compactMap { $0 }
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
    func tap(_ p: Spot, _ ms: Int) async throws; func swipe(_ a: Spot, _ b: Spot) async throws; @discardableResult func key(_ code: Int, _ meta: Int) async throws -> Bool
    func back() async throws; /// False when the phone has no way to put its keyboard away.
    func hideKeys() async throws -> Bool; /// Texts that the phone itself says are cut off, when the screen didn't tell already.
    func clipped() async -> [String]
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
    /// Between two windows there is a moment with nothing on it. A game may always look like that.
    var empty: Bool { !nodes.contains { $0.can("v") && ($0.can("c") || $0.can("e") || !$0.text.isEmpty || !$0.desc.isEmpty) } }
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
    let p = Process(); private let lock = NSLock(), feed: FileHandle; private var rest = Data(), lines: [String] = [], waits: CheckedContinuation<String?, Never>?, turn = 0, over = false
    /// `through`: a folder with two pipes in it, for a program whose own output is taken up by something else.
    init(_ exe: String, _ a: [String], env: [String: String], through d: String? = nil) throws {
        let into: FileHandle, from: FileHandle, out = Pipe(), to = Pipe(); p.executableURL = URL(filePath: exe); p.arguments = a; p.environment = cleanEnvironment().merging(env) { $1 }; p.standardError = FileHandle.nullDevice
        if let d {   // open for both ways, so that opening doesn't wait for the other side
            let i = Darwin.open(d + "/in", O_RDWR), o = Darwin.open(d + "/out", O_RDWR); guard i >= 0, o >= 0 else { throw Trouble("I couldn't open a way to the phone.") }; _ = fcntl(i, F_SETFD, FD_CLOEXEC); _ = fcntl(o, F_SETFD, FD_CLOEXEC)
            into = FileHandle(fileDescriptor: i, closeOnDealloc: true); from = FileHandle(fileDescriptor: o, closeOnDealloc: true); p.standardInput = FileHandle.nullDevice; p.standardOutput = FileHandle.nullDevice
        } else { into = to.fileHandleForWriting; from = out.fileHandleForReading; p.standardInput = to; p.standardOutput = out }
        feed = into; _ = fcntl(into.fileDescriptor, F_SETNOSIGPIPE, 1); source = from
        if d != nil {
            // macOS never reports a line of 60 KB in such a pipe as readable, so a thread waits for it. An empty line of our own wakes it at the end.
            p.terminationHandler = { [weak self] _ in self?.got(Data()); try? from.write(contentsOf: Data([10])) }; try p.run()
            Thread.detachNewThread { [weak self] in var b = [UInt8](repeating: 0, count: 65536); while true { let n = read(from.fileDescriptor, &b, b.count); guard n > 0, let me = self, !me.lock.withLock({ me.over }) else { break }; me.got(Data(b[0..<n])) } }
        } else { from.readabilityHandler = { [weak self] h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil }; self?.got(d) }; try p.run() }
    }
    private let source: FileHandle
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
    func send(_ s: String) { try? feed.write(contentsOf: Data((s + "\n").utf8)) }
    func stop() { if p.standardOutput is Pipe { source.readabilityHandler = nil }; got(Data()); try? feed.close(); if p.isRunning { p.terminate() } }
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
    func key(_ c: Int, _ meta: Int) async throws -> Bool { try await ask("key", c, meta); return true }
    func back() async throws { try await key(4) }
    func hideKeys() async throws -> Bool { try await key(4, 0) }
    func clipped() async -> [String] { [] }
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
    private static let reader = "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"
}

/// The iPhone simulator, with what comes with Xcode. simctl starts and installs; seeing and tapping is a user interface test that never ends by itself (`eyes`), so no window is needed and none comes up.
@MainActor final class Pod: Hands {
    let name: String, limits = " (On an iPhone simulator I can't tell where in the code an app hangs.)", cant: [String: String] = [:]
    private let id: String; private var line: Line?, app = "", exe = "", state = 0, since = Date(), said = false, owed: Date?, used: Set<String> = []
    /// The simulator he started himself, and what turns it off when Ronin is gone.
    private static var mine: (id: String, watch: Process?)?
    private init(_ i: String, _ n: String) { id = i; name = n }
    @discardableResult private static func sim(_ a: [String], _ t: Double = 60) async -> Ran { await run("/usr/bin/xcrun", ["simctl"] + a, timeout: t, cap: 2_000_000, clean: true) }

    static func knows(_ on: String) async -> Bool {
        guard await run("/usr/bin/xcode-select", ["-p"]).out.trimmed.hasSuffix(".app/Contents/Developer"), let d = object(await sim(["list", "devices", "available", "-j"]).out)?["devices"] as? [String: [[String: Any]]] else { return false }
        return d.values.joined().contains { $0["udid"] as? String == on || ($0["name"] as? String)?.lowercased() == on.lowercased() }
    }
    static func find(_ on: String, _ b: Brain) async throws -> Hands {
        // Without Xcode, asking for its tools would open a window that offers to install them.
        let x = await run("/usr/bin/xcode-select", ["-p"]).out.trimmed; guard x.hasSuffix(".app/Contents/Developer"), FileManager.default.fileExists(atPath: x + "/Platforms/iPhoneSimulator.platform") else { throw Trouble("Testing iPhone apps needs Xcode with its iPhone simulator on this Mac.") }
        guard let j = object(await sim(["list", "devices", "available", "-j"]).out), let d = j["devices"] as? [String: [[String: Any]]] else { throw Trouble("Xcode's simulators don't answer.") }
        func age(_ k: String) -> Double { k.groups("iOS-(\\d+)-(\\d+)").flatMap { Double("\($0[1]).\($0[2])") } ?? 0 }
        let all = d.filter { $0.key.contains("SimRuntime.iOS") }.sorted { age($0.key) > age($1.key) }.flatMap(\.value).compactMap { x -> (id: String, name: String, up: Bool)? in guard let i = x["udid"] as? String, let n = x["name"] as? String else { return nil }; return (i, n, x["state"] as? String == "Booted") }
        func plain(_ s: String) -> String { s.lowercased().replacing(regex: "[^a-z0-9]+|simulator|^ios$", with: "") }
        let q = plain(on), l = q.isEmpty ? all.filter { $0.name.contains("iPhone") } : all.filter { $0.id == on || plain($0.name) == q } + all.filter { plain($0.name).contains(q) }
        guard let c = l.first(where: { $0.id == mine?.id }) ?? l.first(where: { $0.up && (q.isEmpty || plain($0.name) == q) }) ?? l.first else { throw Trouble(q.isEmpty ? "No iPhone simulator is set up. Add one in Xcode, Settings, Components." : "There is no simulator \"\(on)\". There are: \(all.prefix(20).map(\.name).joined(separator: ", ")).") }
        if !c.up {
            if mine != nil { off() }; b.ronin.step("Starting the simulator \(c.name)"); let r = await sim(["boot", c.id]); guard r.code == 0 || r.err.contains("current state: Booted") else { throw Trouble("The simulator \(c.name) didn't start: \(r.err.trimmed.suffix(300))") }
            // When Ronin is gone, also after a crash of his, nobody else would turn off one without a window.
            let p = Process(); p.executableURL = URL(filePath: "/bin/sh"); p.arguments = ["-c", "while kill -0 $1 2>/dev/null; do sleep 2; done; /usr/bin/xcrun simctl shutdown \"$2\"", "sh", "\(getpid())", c.id]; p.standardInput = FileHandle.nullDevice; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; try? p.run(); mine = (c.id, p)
        }
        _ = await sim(["bootstatus", c.id], 180); if Task.isCancelled { throw CancellationError() }; return Pod(c.id, c.name)
    }
    static func off() { guard let m = mine else { return }; mine = nil; m.watch?.terminate(); Task { _ = await sim(["shutdown", m.id]) } }
    /// The watcher sees that Ronin is gone, and turns the simulator off.
    static func quit() {}
    private static func object(_ s: String) -> [String: Any]? { (try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String: Any] }
    func fits(_ on: String) -> Bool { on == id || !on.isEmpty && name.lowercased().contains(on.lowercased()) }

    // MARK: eyes and hands
    var alive: Bool { line?.alive == true }
    /// Builds the test with the user's own Xcode, once for each version of it: three seconds.
    private static func built() async throws -> URL {
        let x = await run("/usr/bin/xcode-select", ["-p"]).out.trimmed, v = await run("/usr/bin/xcodebuild", ["-version"]).out, m = FileManager.default; var h: UInt64 = 5381; for c in (eyes + v).utf8 { h = h &* 33 &+ UInt64(c) }
        let all = Config.dir.appending(path: "phone"), to = all.appending(path: "eyes-\(String(h, radix: 36))"); if m.fileExists(atPath: to.path) { return to }
        let t = m.temporaryDirectory.appending(path: "ronin-eyes-\(getpid())-\(UInt32.random(in: 0 ... .max))"), a = t.appending(path: "Eyes-Runner.app"), b = a.appending(path: "PlugIns/Eyes.xctest"), p = x + "/Platforms/iPhoneSimulator.platform/Developer"; defer { try? m.removeItem(at: t) }
        do {
            try m.createDirectory(at: t, withIntermediateDirectories: true); try m.copyItem(atPath: p + "/Library/Xcode/Agents/XCTRunner.app", toPath: a.path); try m.moveItem(at: a.appending(path: "XCTRunner"), to: a.appending(path: "Eyes-Runner")); try m.createDirectory(at: b, withIntermediateDirectories: true)
            func info(_ u: URL, _ more: [String: Any]) throws { let f = u.appending(path: "Info.plist"); let was = (try? PropertyListSerialization.propertyList(from: Data(contentsOf: f), format: nil)) as? [String: Any] ?? [:]; try PropertyListSerialization.data(fromPropertyList: was.merging(more) { $1 }, format: .xml, options: 0).write(to: f) }
            try info(a, ["CFBundleExecutable": "Eyes-Runner", "CFBundleName": "Eyes-Runner", "CFBundleIdentifier": Pod.runner]); try info(b, ["CFBundleExecutable": "Eyes", "CFBundleName": "Eyes", "CFBundleIdentifier": "local.ronin.eyes", "CFBundlePackageType": "BNDL", "CFBundleVersion": "1", "MinimumOSVersion": "17.0"])
            let f = t.appending(path: "Eyes.swift"); try ("import ObjectiveC\nimport UIKit\nimport XCTest\n" + eyes).write(to: f, atomically: true, encoding: .utf8); let sdk = await run("/usr/bin/xcrun", ["--sdk", "iphonesimulator", "--show-sdk-path"], clean: true).out.trimmed
            let r = await run("/usr/bin/xcrun", ["--sdk", "iphonesimulator", "swiftc", "-swift-version", "5", "-parse-as-library", "-emit-library", "-Xlinker", "-bundle", "-module-name", "Eyes", "-target", "arm64-apple-ios17.0-simulator", "-sdk", sdk, "-F", p + "/Library/Frameworks", "-I", p + "/usr/lib", "-L", p + "/usr/lib", "-framework", "XCTest", "-Xlinker", "-rpath", "-Xlinker", "@executable_path/Frameworks", f.path, "-o", b.path + "/Eyes"], timeout: 120)
            guard r.code == 0 else { throw Trouble("My eyes for the simulator can't be built with this Xcode:\n" + r.out.components(separatedBy: "\n").filter { $0.contains("error") }.prefix(3).joined(separator: "\n")) }
            for u in [b, a] { _ = await run("/usr/bin/codesign", ["-fs", "-", u.path]) }
            // Those of older versions are his own and no longer of use.
            try? m.removeItem(at: all); try m.createDirectory(at: to, withIntermediateDirectories: true); try m.moveItem(at: a, to: to.appending(path: "Eyes-Runner.app")); return to
        } catch let e as Trouble { throw e } catch { throw Trouble("My eyes for the simulator can't be built: \(error.localizedDescription)") }
    }
    private static let runner = "local.ronin.eyes.xctrunner"
    func wake() async throws {
        if alive { return }
        // A new simulator covers its first keyboard with a tip about swiping. It counts as seen, as it does after the first Continue.
        await Pod.sim(["spawn", id, "defaults", "write", "com.apple.keyboard.preferences", "DidShowContinuousPathIntroduction", "-bool", "true"], 20)
        let m = FileManager.default, from = try await Pod.built(), d = m.temporaryDirectory.appending(path: "ronin-pipes-\(getpid())-\(UInt32.random(in: 0 ... .max))"), x = await run("/usr/bin/xcode-select", ["-p"]).out.trimmed + "/Platforms/iPhoneSimulator.platform/Developer"
        do {
            try m.createDirectory(at: d, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700]); guard mkfifo(d.path + "/in", 0o600) == 0, mkfifo(d.path + "/out", 0o600) == 0 else { throw Trouble("I couldn't open a way to the phone.") }; try m.copyItem(at: from.appending(path: "Eyes-Runner.app"), to: d.appending(path: "Eyes-Runner.app"))
            let run: [String: Any] = ["__xctestrun_metadata__": ["FormatVersion": 1], "Eyes": ["TestBundlePath": "__TESTHOST__/PlugIns/Eyes.xctest", "TestHostPath": "__TESTROOT__/Eyes-Runner.app", "TestHostBundleIdentifier": Pod.runner, "UseUITargetAppProvidedByTests": true, "IsUITestBundle": true, "IsXCTRunnerHostedTestBundle": true, "ProductModuleName": "Eyes", "SystemAttachmentLifetime": "keepNever", "UserAttachmentLifetime": "keepNever", "TestTimeoutsEnabled": false,
                "TestingEnvironmentVariables": ["RONIN_PIPES": d.path, "DYLD_FRAMEWORK_PATH": "\(x)/Library/Frameworks:\(x)/Library/PrivateFrameworks", "DYLD_LIBRARY_PATH": x + "/usr/lib"]] as [String: Any]]
            try PropertyListSerialization.data(fromPropertyList: run, format: .xml, options: 0).write(to: d.appending(path: "eyes.xctestrun"))
            // The shell around it waits for the end of it, or of Ronin, however that comes, and then clears up: the helper leaves the simulator, and the folder goes.
            let guarded = "me=$1 id=$2 app=$3 dir=$4; shift 4; bye() { trap '' TERM; kill $p 2>/dev/null; /usr/bin/xcrun simctl uninstall \"$id\" \"$app\"; sleep 1; /bin/rm -rf \"$dir\"; exit; }; trap bye TERM; /usr/bin/xcodebuild \"$@\" & p=$!; while kill -0 $me 2>/dev/null && kill -0 $p 2>/dev/null; do sleep 0.5; done; bye"
            line = try Line("/bin/sh", ["-c", guarded, "sh", "\(getpid())", id, Pod.runner, d.path, "test-without-building", "-xctestrun", d.path + "/eyes.xctestrun", "-destination", "id=" + id, "-derivedDataPath", d.path + "/out.d"], env: [:], through: d.path)
        } catch let e as Trouble { throw e } catch { throw Trouble("The simulator can't be used: \(error.localizedDescription)") }
        guard await line?.next(90)?.contains("ready") == true else { close(); if Task.isCancelled { throw CancellationError() }; throw Trouble("I can't look into \(name): Xcode's test tool didn't start there.") }
    }
    func close() { line?.stop(); line = nil }
    @discardableResult private func ask(_ w: Any..., wait: Double = 60) async throws -> [String: Any] {
        guard let line, line.alive else { throw Trouble("The connection to \(name) was lost. Give app again.") }; line.send(w.map { "\($0)" }.joined(separator: "\t"))
        guard let s = await line.next(wait), let j = Pod.object(s) else { close(); if Task.isCancelled { throw CancellationError() }; throw Trouble("\(name) stopped answering for \(Int(wait)) seconds; the app may hang. Give app again.") }; return j
    }
    private static func pack(_ s: String) -> String { Data(s.utf8).base64EncodedString() }
    func screen() async throws -> PhoneScreen { let j = try await ask("tree"); state = j["state"] as? Int ?? 0; var s = PhoneScreen(j, home: "-", app: app); if s.nodes.isEmpty, state == 2 || state == 3 { s.front = "another app" }; return s }
    func quiet(_ gap: Int, _ most: Int, _ least: Int) async throws { try await ask("quiet", gap, most, least) }
    func tap(_ p: Spot, _ ms: Int) async throws { try await ask("tap", p.x, p.y) }
    func swipe(_ a: Spot, _ b: Spot) async throws { try await ask("swipe", a.x, a.y, b.x, b.y) }
    func key(_ c: Int, _ meta: Int) async throws -> Bool { if c == 3 { try await ask("home"); return true }; if c == 4 { try await back(); return true }; guard meta == 0, let s = [66: "\n", 61: "\t", 62: " ", 67: "\u{8}"][c] else { return false }; return try await keys(s) }
    /// An iPhone has no back button: a swipe from the left edge does it.
    func back() async throws { let s = try await screen(); try await swipe(.init(x: 1, y: s.size.b / 2), .init(x: s.size.r * 3 / 4, y: s.size.b / 2)) }
    func hideKeys() async throws -> Bool { false }
    func keys(_ s: String) async throws -> Bool { try await ask("chars", Pod.pack(s))["ok"] as? Bool ?? false }
    func fill(_ n: Node, _ s: String) async throws -> Bool { if s.isEmpty { try await ask("clear"); return true }; return try await keys(s) }
    func enter(_ n: Node) async throws -> Bool { try await keys("\n") }
    func rotate(_ side: Bool) async throws { try await ask("rotate", side ? 1 : 0); try await quiet(300, 3000, 900) }
    func glance() async throws -> Data? { (try await ask("look")["grey"] as? String).flatMap { Data(base64Encoded: $0) } }
    func picture() async -> Data? { ((try? await ask("shot"))?["jpeg"] as? String).flatMap { Data(base64Encoded: $0) } }
    func clipped() async -> [String] { ((try? await ask("audit"))?["clipped"] as? [String] ?? []).filter { !$0.isEmpty } }

    // MARK: apps
    private func list() async -> [String: [String: Any]] {
        let r = await Pod.sim(["listapps", id]); return (try? PropertyListSerialization.propertyList(from: Data(r.out.utf8), format: nil)) as? [String: [String: Any]] ?? [:]
    }
    func apps() async throws -> [Phone.App] { await list().filter { !$0.key.hasPrefix("local.ronin.eyes") }.map { .init(id: $0.key, start: $0.value["CFBundleExecutable"] as? String ?? "", name: $0.value["CFBundleDisplayName"] as? String ?? $0.value["CFBundleName"] as? String ?? $0.key) }.sorted { $0.name < $1.name } }
    func install(_ f: URL) async throws -> Phone.App {
        guard let i = (try? PropertyListSerialization.propertyList(from: Data(contentsOf: f.appending(path: "Info.plist")), format: nil)) as? [String: Any], let b = i["CFBundleIdentifier"] as? String else { throw Trouble("That is not an iPhone app.") }
        if let p = i["CFBundleSupportedPlatforms"] as? [String], !p.contains("iPhoneSimulator") { throw Trouble("That app is built for \(p.joined(separator: ", ")), not for the simulator. Build it with -sdk iphonesimulator.") }
        let r = await Pod.sim(["install", id, f.path], 180); guard r.code == 0 else { throw Trouble("The app didn't install: \(r.err.trimmed.suffix(400))") }
        return .init(id: b, start: i["CFBundleExecutable"] as? String ?? "", name: i["CFBundleDisplayName"] as? String ?? i["CFBundleName"] as? String ?? b)
    }
    func launch(_ a: Phone.App, fresh: Bool) async throws -> Double? { app = a.id; exe = a.start; since = Date(); said = false; let j = try await ask("app", a.id, fresh ? 1 : 0); return fresh ? j["took"] as? Double : nil }

    /// macOS writes a report for a crash in the simulator too: mostly after six seconds, on a busy Mac after half a minute. One that is late is told at a later look.
    func faults(_ a: Phone.App) async -> [Fault] {
        if let o = owed, let c = report(o) { owed = nil; return [.init(text: "CRASH, from the report about the time before: " + c, fatal: false)] }
        guard state == 1, !said else { return [] }; said = true
        for _ in 0..<50 { if let c = report(since) { return [.init(text: "CRASH: " + c, fatal: true)] }; if Task.isCancelled { break }; try? await Task.sleep(for: .milliseconds(400)) }
        owed = since; return [.init(text: "CRASH, or the app closed itself: macOS has written no report about it yet. If one comes, you get it with a later call.", fatal: true)]
    }
    private func report(_ after: Date) -> String? {
        let d = NSHomeDirectory() + "/Library/Logs/DiagnosticReports", m = FileManager.default
        for f in (try? m.contentsOfDirectory(atPath: d)) ?? [] where f.hasPrefix(exe) && f.hasSuffix(".ips") && !used.contains(f) {
            guard let t = (try? m.attributesOfItem(atPath: d + "/" + f))?[.modificationDate] as? Date, t > after, let s = try? String(contentsOfFile: d + "/" + f, encoding: .utf8), let cut = s.firstIndex(of: "\n"), let j = Pod.object(String(s[cut...])), (j["procPath"] as? String ?? "").contains(id) else { continue }
            used.insert(f); return Pod.cause(j, exe)
        }
        return nil
    }
    private static func cause(_ j: [String: Any], _ exe: String) -> String {
        let e = j["exception"] as? [String: Any] ?? [:], notes = ((j["asi"] as? [String: Any])?.values.compactMap { ($0 as? [String])?.joined(separator: " ") } ?? []).filter { !$0.isEmpty }.joined(separator: ". "), images = j["usedImages"] as? [[String: Any]] ?? []
        let threads = j["threads"] as? [[String: Any]] ?? [], n = j["faultingThread"] as? Int ?? 0, frames = j["lastExceptionBacktrace"] as? [[String: Any]] ?? (threads.indices.contains(n) ? threads[n]["frames"] as? [[String: Any]] : nil) ?? []
        func image(_ f: [String: Any]) -> String { let i = f["imageIndex"] as? Int ?? -1; return images.indices.contains(i) ? images[i]["name"] as? String ?? "" : "" }
        let own = frames.first { image($0).hasPrefix(exe) && $0["symbol"] != nil }, first = frames.first?["symbol"] as? String ?? ""
        let what = !notes.isEmpty ? notes : first.contains("assertionFailure") ? "the app stopped itself: a failed check, such as a missing value it counted on" : "\(e["type"] as? String ?? "")\((e["signal"] as? String).map { " (\($0))" } ?? "")"
        return String(what.prefix(500)) + (own.map { ". In the app's own code: \($0["symbol"] as? String ?? "")" + (($0["sourceFile"] as? String).map { f in " (\(f):\(own?["sourceLine"] as? Int ?? 0))" } ?? "") } ?? "")
    }

    /// Runs inside the simulator, built on this Mac. It gets one line at a time through a pipe in a private folder, and answers with one line of JSON.
    private static let eyes = #"""
final class Eyes: XCTestCase {
    var app: XCUIApplication!, id = "", front: XCUIApplication!; let board = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    // A step that doesn't work is Ronin's to explain, not the end of the test.
    override func record(_ issue: XCTIssue) {}
    @MainActor func testEyes() throws {
        // XCTest waits until nothing moves any more before each tap. An app with a turning circle would hold everything up for a minute, so Ronin does his own waiting.
        if let c = NSClassFromString("XCUIApplicationProcess") {
            var n: UInt32 = 0; let l = class_copyMethodList(c, &n)
            for i in 0..<Int(n) { let m = l![i]; guard NSStringFromSelector(method_getName(m)).hasPrefix("waitForQuiescence"), let t = method_getTypeEncoding(m), t.pointee == 118 else { continue }; method_setImplementation(m, imp_implementationWithBlock({ _ in } as @convention(block) (AnyObject) -> Void)) }
        }
        let d = ProcessInfo.processInfo.environment["RONIN_PIPES"] ?? ""; guard let r = fopen(d + "/in", "r"), let w = fopen(d + "/out", "w") else { return }
        func say(_ j: [String: Any]) { fputs(String(decoding: (try? JSONSerialization.data(withJSONObject: j)) ?? Data("{}".utf8), as: UTF8.self) + "\n", w); fflush(w) }
        say(["ready": 1]); var p: UnsafeMutablePointer<CChar>?, n = 0
        while getline(&p, &n, r) > 0, let p { let t = Date(); var j = answer(String(cString: p).trimmingCharacters(in: .newlines).components(separatedBy: "\t")); j["ms"] = Date().timeIntervalSince(t) * 1000; say(j) }
    }
    @MainActor func answer(_ a: [String]) -> [String: Any] {
        func text() -> String { String(decoding: Data(base64Encoded: a[1]) ?? Data(), as: UTF8.self) }
        func at(_ i: Int) -> XCUICoordinate { (front ?? board).coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: Double(a[i]) ?? 0, dy: Double(a[i + 1]) ?? 0)) }
        switch a[0] {
        case "app": id = a[1]; app = XCUIApplication(bundleIdentifier: id); front = app; let t = Date(); if a[2] == "1" { app.launch() } else { app.activate() }; let ok = app.wait(for: .runningForeground, timeout: 15); return ["ok": ok, "took": Date().timeIntervalSince(t)]
        case "tree": return tree()
        case "quiet": let gap = Double(a[1])! / 1000, most = Double(a[2])! / 1000, least = Double(a[3])! / 1000, t = Date(); var was = Data(), since = Date()
            while Date().timeIntervalSince(t) < most { let s = (try? JSONSerialization.data(withJSONObject: tree(), options: .sortedKeys)) ?? Data(); if s != was { was = s; since = Date() } else if Date().timeIntervalSince(since) >= gap, Date().timeIntervalSince(t) >= least { break }; usleep(30_000) }
        case "tap": at(1).tap()
        case "swipe": at(1).press(forDuration: 0.02, thenDragTo: at(3), withVelocity: 900, thenHoldForDuration: 0.1)
        case "home": XCUIDevice.shared.press(.home)
        case "rotate":
            // An app that only just came to the front misses the turn, so it is sent again until it shows.
            for _ in 0..<3 {
                XCUIDevice.shared.orientation = a[1] == "1" ? .landscapeLeft : .portrait; let t = Date()
                while Date().timeIntervalSince(t) < 1.5 { if let f = try? app.snapshot().frame, (f.width > f.height) == (a[1] == "1") { return ["ok": true] }; usleep(60_000) }
            }
        case "chars": let t = Date(); while !app.keyboards.firstMatch.exists { if Date().timeIntervalSince(t) > 1.5 { return ["ok": false] }; usleep(50_000) }; app.typeText(text().replacingOccurrences(of: "\u{8}", with: XCUIKeyboardKey.delete.rawValue))
        case "clear": app.typeKey("a", modifierFlags: .command); app.typeText(XCUIKeyboardKey.delete.rawValue)
        case "audit": var l: [String] = []; try? app.performAccessibilityAudit(for: [.textClipped]) { i in l.append(i.element?.label ?? ""); return true }; return ["clipped": l]
        case "look": let g = draw(CGSize(width: 32, height: 64)).cgImage!, c = CGContext(data: nil, width: 32, height: 64, bitsPerComponent: 8, bytesPerRow: 32, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!; c.draw(g, in: CGRect(x: 0, y: 0, width: 32, height: 64)); return ["grey": Data(bytes: c.data! + 64, count: 32 * 62).base64EncodedString()]
        case "shot": let s = XCUIScreen.main.screenshot().image.size, k = min(1, 1100 / max(s.width, s.height)); return ["jpeg": draw(CGSize(width: s.width * k, height: s.height * k)).jpegData(compressionQuality: 0.75)?.base64EncodedString() ?? ""]
        default: return ["error": "unknown"]
        }
        return ["ok": true]
    }
    @MainActor func draw(_ z: CGSize) -> UIImage { let f = UIGraphicsImageRendererFormat(); f.scale = 1; let i = XCUIScreen.main.screenshot().image; return UIGraphicsImageRenderer(size: z, format: f).image { _ in i.draw(in: CGRect(origin: .zero, size: z)) } }

    /// The same shape as the Android reader's answer. A question of the phone itself, such as for the camera, belongs to the home screen and comes first.
    @MainActor func tree() -> [String: Any] {
        var w: [[String: Any]] = [], state = Int(app?.state.rawValue ?? 0), why = ""; front = app
        func add(_ s: XCUIElementSnapshot, _ pkg: String) {
            var n: [[Any]] = [], keys: CGRect?
            if let a = last(s, [.alert]) { walk(a, 0, &n, &keys, s.frame) } else {
                // The keyboard has windows of its own. What lies on it is the phone's; a bar that the app put above it is the app's.
                for c in s.children { var m: [[Any]] = [], k: CGRect?; walk(c, 0, &m, &k, s.frame); if let k { keys = keys?.union(k) ?? k; m.removeAll { let b = $0[9] as? [Int] ?? [0, 0, 0, 0]; return (b[1] + b[3]) / 2 >= Int(k.minY) } }; n += m }
            }
            if let k = keys, k.minY >= s.frame.maxY - 20 { keys = nil }   // slid out
            w.append(["type": 1, "layer": 0, "active": true, "pkg": pkg, "box": box(s.frame), "from": 0, "nodes": n]); if let keys { w.append(["type": 2, "layer": 1, "box": box(keys), "from": 0, "nodes": []]) }
        }
        if board.alerts.firstMatch.exists, let s = try? board.snapshot() { front = board; add(s, "com.apple.springboard") }
        else if state == 4 { do { add(try app.snapshot(), id) } catch { why = "\(error)"; state = Int(app.state.rawValue) } }
        return ["windows": w, "state": state, "why": why]
    }
    @MainActor func last(_ s: XCUIElementSnapshot, _ k: Set<XCUIElement.ElementType>) -> XCUIElementSnapshot? { for c in s.children.reversed() { if let x = last(c, k) { return x } }; return k.contains(s.elementType) ? s : nil }
    func box(_ r: CGRect) -> [Int] { r.isNull || r.isInfinite ? [0, 0, 0, 0] : [Int(r.minX), Int(r.minY), Int(r.maxX), Int(r.maxY)] }
    static let kinds: [XCUIElement.ElementType: (String, String)] = [.button: ("Button", "c"), .link: ("Link", "c"), .cell: ("Cell", "c"), .icon: ("Icon", "c"), .menuItem: ("MenuItem", "c"), .tab: ("Tab", "c"), .popUpButton: ("Button", "c"), .menuButton: ("Button", "c"), .comboBox: ("Button", "c"),
        .textField: ("TextField", "ce"), .searchField: ("TextField", "ce"), .textView: ("TextField", "ce"), .secureTextField: ("TextField", "cep"), .switch: ("Switch", "ck"), .toggle: ("Switch", "ck"), .checkBox: ("CheckBox", "ck"), .radioButton: ("RadioButton", "ck"), .slider: ("Slider", "g"), .pickerWheel: ("Slider", "g"), .stepper: ("Stepper", ""),
        .scrollView: ("ScrollView", "r"), .table: ("ScrollView", "r"), .collectionView: ("ScrollView", "r"), .webView: ("ScrollView", "r"), .image: ("Image", ""), .staticText: ("Text", ""), .activityIndicator: ("ProgressBar", "")]
    @MainActor func walk(_ s: XCUIElementSnapshot, _ d: Int, _ out: inout [[Any]], _ keys: inout CGRect?, _ clip: CGRect) {
        if s.elementType == .keyboard || ["inputView", "SystemInputAssistantView"].contains(s.identifier) { keys = keys?.union(s.frame) ?? s.frame; return }; if out.count > 1500 || s.label.contains("scroll bar, ") { return }
        let k = Eyes.kinds[s.elementType] ?? ("View", ""), r = s.frame.intersection(clip), value = s.value.map { "\($0)" } ?? "", hint = s.placeholderValue ?? "", edit = k.1.contains("e"); var f = k.1
        if s.isEnabled { f += "n" }; if s.isSelected { f += "s" }; if !r.isNull, r.width >= 1, r.height >= 1 { f += "v" }; if f.contains("k"), value == "1" { f += "x" }; let o = s as AnyObject, has = Selector(("hasKeyboardFocus")); if edit, o.responds(to: has), o.value(forKey: "hasKeyboardFocus") as? Bool == true { f += "f" }; if edit, value.isEmpty || value == hint { f += "h" }
        out.append([d, k.0, edit ? value : s.label, edit ? s.label : "", hint, s.identifier, "", edit || f.contains("k") ? "" : value, f, box(r), "", 0])
        let inner = k.1.contains("r") && !r.isNull ? r : clip; for c in s.children { walk(c, d + 1, &out, &keys, inner) }
    }
}
"""#
}
