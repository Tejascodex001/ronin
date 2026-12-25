import AppKit
import WebKit

/// Tests a whole site in one go. What takes long in testing is the thinking between two clicks, so here there is none:
/// the brain writes all checks down once, this Mac runs them side by side, and only what went wrong goes back to the brain.
@MainActor enum Site {
    struct Line { var said: String, args: Args }
    struct Check { var name: String, phone = false, lines: [Line] = [], odd: [String] = [] }
    /// How one check went. `at` is the line that failed.
    private struct Went { var at: Int?, why = "", shows = "", notes: [String] = [], ran = true }
    private static let most = 240.0
    private static var busy = false

    static func use(_ a: Args, _ b: Brain) async -> String {
        guard !busy else { return "Another test of a site is still running." }; busy = true; defer { busy = false }
        let t = Tester.shared; guard let u = t.address(a.text("url")) else { return "That is not a web address or a page file." }
        if let no = await t.refuse(u, b) { return no }
        let plan = (a.raw["plan"] as? [String])?.joined(separator: "\n") ?? a.body("plan")
        b.sawOutside = true; if t.local(u) { b.sawPrivate = true }
        return plan.trimmed.isEmpty ? await walk(u, b) : await run(plan, u, b)
    }

    // MARK: the plan
    static func read(_ plan: String) -> [Check] {
        var before: [Line] = [], odd: [String] = [], l: [(Check, both: Bool)] = [], first = false
        for raw in plan.components(separatedBy: "\n") {
            let s = raw.trimmed.replacing(regex: "^(?:[-*•]|\\d+[.)])\\s+", with: "").trimmed; if s.isEmpty || s.hasPrefix("```") || s.hasPrefix("//") { continue }
            if s.hasPrefix("#") {
                var n = s.replacing(regex: "^#+\\s*", with: "").trimmed; first = n.groups("^(?:before\\b|always\\b|set-?up$)") != nil; if first { continue }
                let size = n.groups("\\s*\\((phone|mobile|desktop|computer|both)(?: sizes?)?\\)$")?[1].lowercased() ?? ""; if !size.isEmpty { n = n.replacing(regex: "\\s*\\([^()]*\\)$", with: "") }
                l.append((Check(name: String(n.prefix(120)), phone: ["phone", "mobile"].contains(size)), size == "both")); continue
            }
            let x = line(s)
            if first { if let x { before.append(x) } else { odd.append(s) }; continue }
            if l.isEmpty { l.append((Check(name: "The plan"), false)) }
            if let x { l[l.count - 1].0.lines.append(x) } else { l[l.count - 1].0.odd.append(s) }
        }
        return l.filter { !$0.0.lines.isEmpty || !$0.0.odd.isEmpty }.flatMap { c, both -> [Check] in
            var c = c; c.lines = before + c.lines; c.odd = odd + c.odd; guard both else { return [c] }; var p = c; p.phone = true; return [c, p]
        }
    }
    /// One line of the plan, also in the other ways a model may put it. Nil when it can't be read.
    static func line(_ s: String) -> Line? {
        func bare(_ s: String) -> String { let t = s.trimmed; return t.count > 1 && ["\"\"", "''", "``", "“”"].contains(String([t.first!, t.last!])) ? String(t.dropFirst().dropLast()) : t }
        func made(_ d: [String: Any]) -> Line { Line(said: s, args: Args(raw: d)) }
        /// "Email = a@b.co", "Email: a@b.co", "a@b.co into Email"
        func pair(_ r: String) -> (String, String)? {
            if let g = r.groups("^(\"[^\"]+\"|.+?)\\s*=\\s*([\\s\\S]*)$") { return (bare(g[1]), bare(g[2])) }; if let g = r.groups("^(\"[^\"]*\"|.+)\\s+(?:in|into|from)\\s+(?:the\\s+)?(.+)$") { return (bare(g[2]), bare(g[1])) }
            if let g = r.groups("^(\"[^\"]+\"|[^:]+):\\s*([\\s\\S]*)$") { return (bare(g[1]), bare(g[2])) }; return nil
        }
        if s.groups("^(?:go )?back$") != nil { return made(["do": "back"]) }; if s.groups("^(?:reload|refresh)\\b") != nil { return made(["do": "reload"]) }
        if let g = s.groups("^(?:not see|don['’]?t see|do not see|should not see|no longer see|not)\\s+(.+)$") { return made(["do": "gone", "text": bare(g[1])]) }
        guard let g = s.groups("^(open|go to|goto|visit|click|tap|type|enter|fill in|fill|choose|select|press|scroll|wait for|wait|see|should see|expect|value|count|at)\\b\\s*:?\\s*([\\s\\S]*)$") else { return nil }
        let r = g[2].trimmed
        if r.isEmpty { return ["scroll", "wait"].contains(g[1].lowercased()) ? made(["do": g[1].lowercased()]) : g[1].lowercased() == "enter" ? made(["do": "press", "keys": "enter"]) : nil }
        switch g[1].lowercased() {
        case "open", "go to", "goto", "visit": return made(["do": "open", "url": bare(r)])
        case "click", "tap": return made(["do": "click", "name": bare(r)])
        case "type", "enter", "fill in", "fill": guard let (n, v) = pair(r) else { return nil }; return made(["do": "type", "name": n, "text": v])
        case "choose", "select": guard let (n, v) = pair(r) else { return nil }; return made(["do": "select", "name": n, "text": v])
        case "press":
            let k = r.groups("^((?:(?:cmd|command|meta|ctrl|control|alt|option|shift)\\+)*(?:enter|return|escape|esc|tab|space|up|down|left|right|delete|backspace|home|end|pageup|pagedown|\\S))(?:\\s+(?:in|on)\\s+(.+))?$")
            return k.map { made(["do": "press", "keys": $0[1], "name": bare($0[2])]) } ?? made(["do": "click", "name": bare(r)])
        case "scroll": let d = r.replacing(regex: "^to (?:the )?", with: ""); return made(["up", "down", "top", "bottom", "left", "right"].contains(d.lowercased()) ? ["do": "scroll", "direction": d] : ["do": "scroll", "name": bare(d)])
        case "wait for": return made(["do": "see", "text": bare(r), "seconds": 20])
        case "wait": if let n = r.groups("^(\\d+)")?[1] { return made(["do": "wait", "seconds": Int(n) ?? 2]) }; return made(["do": "see", "text": bare(r), "seconds": 20])
        case "see", "should see", "expect": return made(["do": "see", "text": bare(r)])
        case "value": guard let (n, v) = pair(r) else { return nil }; return made(["do": "value", "name": n, "text": v])
        case "count": guard let (n, v) = pair(r), Int(v) != nil else { return nil }; return made(["do": "count", "name": n, "text": v])
        case "at": return made(["do": "at", "url": bare(r)])
        default: return nil
        }
    }
    /// An address in the plan: from the front page on, or whole.
    static func place(_ s: String, _ base: URL) -> URL? {
        if s.groups("^(?:https?|file):") != nil { return Tester.shared.address(s) }; guard base.isFileURL else { return URL(string: s, relativeTo: base)?.absoluteURL ?? s.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed).flatMap { URL(string: $0, relativeTo: base)?.absoluteURL } }
        if s.hasPrefix(NSHomeDirectory()) || s.hasPrefix("~") { return Mac.path(s) }; let dir = base.deletingLastPathComponent(), t = String(s.drop { $0 == "/" }); return t.isEmpty ? base : URL(string: t, relativeTo: dir)?.absoluteURL
    }

    private static func run(_ plan: String, _ base: URL, _ b: Brain) async -> String {
        var checks = read(plan), said = ""; if checks.isEmpty { return "There is no check in that plan. Start each with a # line." }
        let odd = checks.filter { !$0.odd.isEmpty }
        if odd.count == checks.count { return "Nothing was run. These lines can't be read: " + Set(odd.flatMap(\.odd)).sorted().prefix(12).joined(separator: " | ") + ". Use the lines from the description of plan." }
        if checks.count > 80 { said += "(Only the first 80 checks.)\n"; checks = Array(checks.prefix(80)) }
        // Every question comes before the start, so nothing waits for a Yes in the middle.
        var asked = Set<String>()
        for l in checks.flatMap(\.lines) where l.args.text("do") == "open" {
            guard let u = place(l.args.text("url"), base) else { return "Nothing was run: \"\(l.said)\" is not an address." }
            if !asked.insert(u.absoluteString).inserted || Tester.shared.local(u) { continue }; if let no = await Tester.shared.refuse(u, b) { return no }
        }
        let typed = checks.flatMap(\.lines).filter { ["type", "select"].contains($0.args.text("do")) }.map(\.said)
        if !Tester.shared.local(base), b.sawPrivate, !typed.isEmpty { guard await b.ronin.confirm("Fill in this site?", "On \(base.host() ?? "the site"):\n" + Set(typed).sorted().prefix(40).joined(separator: "\n"), always: true) else { return Tools.no } }
        b.ronin.step("Running \(checks.count) check\(checks.count == 1 ? "" : "s") on \(name(base))")
        let t0 = Date(), agreed = Tester.shared.agreed, all = checks
        var went = await together(Array(all.indices), Tester.shared.local(base) ? 3 : 2) { i, t in all[i].odd.isEmpty ? await one(all[i], base, t, agreed, t0) : Went(ran: false) }
        // Checks that run side by side can get in each other's way, for example in one shared list. So what failed is tried once more, alone.
        var alone: [Int: Went] = [:]
        if all.count > 1 { for i in all.indices where went[i]?.at != nil { if Task.isCancelled || Date().timeIntervalSince(t0) > most * 0.75 { break }; let t = Tester(); let w = await one(all[i], base, t, agreed, t0); t.close(); if w.ran { alone[i] = w } } }
        if Task.isCancelled { return "Stopped by the user." }
        var wrong: [String] = [], shaky: [String] = [], right: [String] = [], left: [String] = [], notes: [(String, [String])] = []
        for (i, c) in all.enumerated() {
            let n = c.name + (c.phone ? " (phone)" : ""), w = went[i] ?? Went(ran: false)
            if !c.odd.isEmpty { left.append("\(n): can't read " + c.odd.prefix(4).map { "\"\($0.prefix(80))\"" }.joined(separator: ", ")); continue }; if !w.ran { left.append("\(n): no time left"); continue }
            for x in (alone[i] ?? w).notes { if let k = notes.firstIndex(where: { $0.0 == x }) { notes[k].1.append(n) } else { notes.append((x, [n])) } }
            guard let at = w.at else { right.append(n); continue }
            func tell(_ w: Went, _ at: Int) -> String { "at line \(at + 1), \"\(c.lines[at].said.prefix(160))\": \(w.why)" }
            if let x = alone[i], x.at == nil { shaky.append("\(n): \(tell(w, at)) Alone, a moment later, it was right."); continue }
            if let x = alone[i], let k = x.at, k != at || x.why != w.why { went[i] = x; wrong.append("WRONG  \(n)\n  \(tell(w, at))\n  Tried again alone: \(tell(x, k))\n  The page then: \(x.shows)") } else { wrong.append("WRONG  \(n)\n  \(tell(w, at))\n  The page then: \(w.shows)") }
        }
        said += "\(all.count) checks in \(Int(Date().timeIntervalSince(t0).rounded(.up))) s: \(right.count) right, \(wrong.count) wrong" + (shaky.isEmpty ? "" : ", \(shaky.count) unsure") + (left.isEmpty ? "" : ", \(left.count) not run") + ".\n"
        if !wrong.isEmpty { said += "\n" + wrong.prefix(12).joined(separator: "\n") + "\n" + (wrong.count > 12 ? "… and \(wrong.count - 12) more wrong: " + wrong.dropFirst(12).map { $0.components(separatedBy: "\n")[0].dropFirst(7) }.joined(separator: "; ") + "\n" : "") + "A check can be wrong itself: see whether the page or the check is at fault before you call it a mistake of the site.\n" }
        if !shaky.isEmpty { said += "\nUnsure (they may have got in each other's way, or the page is sometimes slow):\n- " + shaky.joined(separator: "\n- ") + "\n" }
        if !left.isEmpty { said += "\nNot run:\n- " + left.prefix(20).joined(separator: "\n- ") + "\n" }
        if !notes.isEmpty { said += "\nThe page itself reported (may be meant so, such as a refusal of wrong input):\n" + notes.prefix(20).map { "- \($0.0) [\($0.1.prefix(3).joined(separator: "; "))\($0.1.count > 3 ? " and \($0.1.count - 3) more" : "")]" }.joined(separator: "\n") + "\n" }
        return said + (right.isEmpty ? "" : "\nRight: " + right.joined(separator: "; "))
    }
    /// Does the same work for many, a few at a time, each worker with a browser of its own.
    private static func together<K: Hashable & Sendable, R: Sendable>(_ l: [K], _ wide: Int, _ work: @escaping @MainActor (K, Tester) async -> R) async -> [K: R] {
        var next = 0, out: [K: R] = [:]
        await withTaskGroup(of: Void.self) { g in
            for _ in 0..<min(wide, l.count) { g.addTask { @MainActor in let t = Tester(); defer { t.close() }; while next < l.count, !Task.isCancelled { let k = l[next]; next += 1; out[k] = await work(k, t) } } }
        }
        return out
    }
    private static func one(_ c: Check, _ base: URL, _ t: Tester, _ agreed: Set<String>, _ t0: Date) async -> Went {
        if Date().timeIntervalSince(t0) > most || Task.isCancelled { return Went(ran: false) }
        t.close(); t.agreed = agreed; t.phone = c.phone; var w = Went(), started = false, seen = ""
        func notes() async -> [String] { t.notes.map { $0.0 + ($0.1 > 1 ? " (\($0.1) times)" : "") } + (await look(t).0) }
        for (i, l) in c.lines.enumerated() {
            if !started, l.args.text("do") != "open" { await t.visit(base); seen = t.failed.isEmpty ? "" : t.failed }; started = true
            let (ok, r) = seen.isEmpty ? await t.check(l.args, base) : (false, "the front page did not open: \(seen)")
            if ok { continue }
            let (_, items, text) = await look(t); w.at = i; w.why = r
            w.shows = "\(t.web?.url.map(name) ?? "nothing") · " + (text.isEmpty ? "(no text)" : String(text.replacing(regex: "\\s*\\n\\s*", with: " / ").prefix(700))) + (r.contains("There is no") || r.contains("fits several") ? "\n  Its controls: " + items.prefix(40).map(plain).joined(separator: ", ") : ""); break
        }
        w.notes = await notes(); return w
    }
    /// What the page says of itself: problems, controls, text.
    private static func look(_ t: Tester, fresh: Bool = false) async -> ([String], [String], String) {
        guard let w = t.web, let d = await t.ask(w, "return JSON.stringify(__ronin.report(small,fresh))", ["small": t.phone, "fresh": fresh]), let j = (try? JSONSerialization.jsonObject(with: Data(d.utf8))) as? [String: Any] else { return ([], [], "") }
        return (j["problems"] as? [String] ?? [], j["items"] as? [String] ?? [], j["text"] as? String ?? "")
    }
    private static func plain(_ item: String) -> String { item.replacing(regex: "^\\d+ ", with: "") }
    static func name(_ u: URL) -> String { if u.isFileURL { return u.lastPathComponent }; let p = u.path() + (u.query().map { "?" + $0 } ?? "") + (u.fragment().map { "#" + $0 } ?? ""); return p == "/" || p.isEmpty ? u.host() ?? "/" : p }

    // MARK: a walk through all pages
    private struct Page: Sendable { var url: URL, title = "", items: [String] = [], text = "", bad: [String] = [], small: [String] = [], links: [URL] = [] }
    private static func walk(_ base: URL, _ b: Brain) async -> String {
        b.ronin.step("Walking through \(base.isFileURL ? base.lastPathComponent : base.host() ?? "the site")")
        let mine = Tester.shared.local(base), limit = mine ? 40 : 12, agreed = Tester.shared.agreed, t0 = Date()
        var queue = [base], known: Set<String> = [key(base)], from: [String: String] = [:], kinds: [String: Int] = [:], pages: [Page] = [], alike = 0, over = 0, risky = Set<String>()
        while !queue.isEmpty, pages.count < limit, !Task.isCancelled, Date().timeIntervalSince(t0) < most * 0.6 {
            let now = Array(queue.prefix(limit - pages.count)); queue.removeFirst(now.count)
            let got = await together(now, mine ? 3 : 2) { u, t in await visit(u, t, agreed, t0) }
            for u in now { guard let p = got[u] else { continue }; pages.append(p)
                for l in p.links where inside(l, base) && known.insert(key(l)).inserted {
                    if l.path().groups("log-?out|sign-?out|delete|remove|unsubscribe|destroy|cancel") != nil { risky.insert(name(l)); continue }
                    if l.pathExtension.groups("^(?:pdf|zip|dmg|pkg|csv|xlsx?|docx?|pptx?|png|jpe?g|gif|svg|webp|mp[34]|xml|json|txt|ics)$") != nil { continue }
                    // Hundreds of products or posts are one kind of page: a few of them are enough.
                    let dir = l.deletingLastPathComponent().path(), kind = l.path().replacing(regex: "\\d+|[0-9a-f-]{20,}", with: "N"); kinds[kind, default: 0] += 1; kinds["in " + dir, default: 0] += 1
                    if kinds[kind]! > 3 && kind != l.path() || kinds["in " + dir]! > 8 && l.pathComponents.count > 2 || kinds[kind]! > 4 { alike += 1; continue }
                    from[key(l)] = name(p.url); queue.append(l)
                } }
        }
        over = queue.count; if Task.isCancelled { return "Stopped by the user." }; guard let first = pages.first else { return "The site could not be opened." }
        if pages.count == 1, first.items.isEmpty, first.text.isEmpty, let x = first.bad.first { return x + (Servers.all.isEmpty && ["localhost", "127.0.0.1"].contains(base.host() ?? "") ? " No server that I started is running." : "") }
        var shown = Set<String>(), count = 0
        let body = pages.map { p -> String in
            // The menu is on every page; it is told once.
            let new = p.items.map(plain).filter { shown.insert($0).inserted }; count += Set(p.bad + p.small).count; var bad: [String] = []
            for x in p.bad + p.small where !bad.contains(where: { $0.hasPrefix(x) }) { bad.append(x + (p.bad.contains(x) ? (p.small.contains(x) ? "" : " [computer size]") : " [phone size]")) }
            return "\(name(p.url))  \"\(p.title.prefix(80))\"" + (p.bad.contains { $0.contains("error 4") } ? "  (linked from \(from[key(p.url)] ?? "the start"))" : "") + "\n" + bad.prefix(12).map { "  PROBLEM: \($0)\n" }.joined()
                + (new.isEmpty ? "" : "  Controls: " + new.prefix(30).joined(separator: ", ") + (new.count > 30 ? ", and \(new.count - 30) more" : "") + "\n") + "  Text: " + (p.text.isEmpty ? "(none)" : String(p.text.replacing(regex: "\\s*\\n\\s*", with: " / ").prefix(pages.count > 12 ? 160 : 420)))
        }
        return "\(pages.count) page\(pages.count == 1 ? "" : "s") at computer and phone size in \(Int(Date().timeIntervalSince(t0).rounded(.up))) s, \(count == 0 ? "nothing broke by itself" : "\(count) problem\(count == 1 ? "" : "s")")."
            + (alike > 0 ? " \(alike) more of the same kind left out." : "") + (over > 0 ? " \(over) found but not opened: too many." : "") + (risky.isEmpty ? "" : " Not opened, because opening may change something: \(risky.sorted().prefix(8).joined(separator: ", ")).")
            + "\n\n" + body.joined(separator: "\n") + "\n\nThis shows only what breaks by itself, not whether the site does the right thing. For that, write one plan with all checks."
    }
    private static func visit(_ u: URL, _ t: Tester, _ agreed: Set<String>, _ t0: Date) async -> Page {
        var p = Page(url: u); if Date().timeIntervalSince(t0) > most * 0.75 { p.bad = ["No time left to open it."]; return p }
        for small in [false, true] {
            t.agreed = agreed; t.phone = small; t.notes = []; await t.visit(u); var bad = t.notes.map { $0.0 + ($0.1 > 1 ? " (\($0.1) times)" : "") }
            if !t.failed.isEmpty { bad = ["It did not open: \(t.failed)"]; if small { p.small = bad } else { p.bad = bad; return p }; break }
            if t.status >= 400 { bad.insert("The server answered with error \(t.status).", at: 0) }; if t.open > 0 { bad.append("\(t.open) request\(t.open == 1 ? "" : "s") got no answer.") }
            let (x, items, text) = await look(t, fresh: true); bad += x
            if small { p.small = bad } else {
                p.bad = bad; p.title = t.web?.title ?? ""; p.items = items; p.text = text
                if let w = t.web, let s = await t.ask(w, "return JSON.stringify(__ronin.links())"), let l = (try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String] { p.links = l.compactMap { URL(string: $0) } }
            }
            if Task.isCancelled { break }
        }
        return p
    }
    /// One page, whatever stands behind the # in its address, unless that is where the app keeps its pages.
    private static func key(_ u: URL) -> String { let s = u.absoluteString; guard let i = s.firstIndex(of: "#"), String(s[i...]).groups("^#!?/") == nil else { return s.replacing(regex: "/$", with: "") }; return String(s[..<i]).replacing(regex: "/$", with: "") }
    private static func inside(_ u: URL, _ base: URL) -> Bool {
        if base.isFileURL { return u.isFileURL && ["html", "htm", ""].contains(u.pathExtension.lowercased()) && u.path.hasPrefix((Mac.project(base) ?? base.deletingLastPathComponent()).path + "/") }
        return u.host() == base.host() && u.port == base.port && u.scheme == base.scheme
    }
}

extension Tester {
    /// A line of a plan: what a person does, and what must be true then. What must be true may take a moment to come.
    func check(_ s: Args, _ base: URL) async -> (Bool, String) {
        let what = s.text("do"), text = s.body("text"), name = s.text("name")
        if what == "open" { guard let u = Site.place(s.text("url"), base) else { return (false, "that is not an address.") }; await visit(u); if !failed.isEmpty { return (false, "it did not open: \(failed)") }; if status >= 400 { note("The server answered \(Site.name(u)) with error \(status).") }; return (true, "") }
        guard let w = web, w.url != nil else { return (false, "no page is open.") }
        if what == "reload" { w.reload(); await settle(20); return (failed.isEmpty, failed) }
        func until(_ most: Double, _ ok: () async -> Bool) async -> Bool { let t0 = Date(); while !Task.isCancelled { if await ok() { return true }; if Date().timeIntervalSince(t0) > most { return false }; try? await Task.sleep(for: .milliseconds(120)) }; return false }
        func words() async -> String { Tester.even(await ask(w, "return document.body?document.body.innerText:''") ?? "") }
        let want = Tester.even(text)
        switch what {
        case "see": let n = Double(s.int("seconds") ?? 5); return (await until(n) { await words().contains(want) }, "\"\(text.prefix(200))\" is not on the page, also not after \(Int(n)) seconds.")
        case "gone": // It may come a moment later, so its absence has to last.
            var ok = await until(3) { await !words().contains(want) }; if ok { ok = await !until(1.2) { await words().contains(want) } }; return (ok, "\"\(text.prefix(200))\" is on the page.")
        case "count": var n = 0; let key = Tester.even(name); return (await until(4) { let t = await words() as NSString; n = (try? NSRegularExpression(pattern: "(?<![\\p{L}\\p{N}])" + NSRegularExpression.escapedPattern(for: key) + "(?![\\p{L}\\p{N}])"))?.numberOfMatches(in: t as String, range: NSRange(location: 0, length: t.length)) ?? 0; return n == Int(text) }, "\"\(name.prefix(200))\" is there \(n) times, not \(text).")
        case "at": let p = s.text("url"); return (await until(5) { guard let u = w.url else { return false }; return u == Site.place(p, base) || Site.name(u) == p || u.path() == p || u.absoluteString == p }, "the page is \(w.url.map(Site.name) ?? "none").")
        case "value":
            var why = ""
            return (await until(4) {
                guard let d = await ask(w, "return JSON.stringify(__ronin.get(n))", ["n": name]), let j = (try? JSONSerialization.jsonObject(with: Data(d.utf8))) as? [String: Any] else { why = "the page can't be read."; return false }
                guard j["ok"] as? Bool == true else { why = j["said"] as? String ?? ""; return false }; let v = j["val"] as? String ?? "", on = j["on"] as? String ?? "", off = j["off"] as? Bool == true
                why = "\"\(name)\" holds \"\(v.prefix(200))\"" + (on.isEmpty ? "" : on == "true" ? ", on" : ", off") + (off ? ", disabled." : want == "disabled" ? ", and can be used." : ".")
                switch want { case "on" where !on.isEmpty, "checked" where !on.isEmpty: return on == "true"; case "off" where !on.isEmpty, "unchecked" where !on.isEmpty: return on != "true"; case "disabled": return off; case "enabled": return !off; case "", "empty": return v.trimmed.isEmpty; default: return Tester.even(v) == want }
            }, why)
        default: return await step(s, w)
        }
    }
    /// The same words, however the page sets its letters and spaces.
    static func even(_ s: String) -> String { s.lowercased().replacing(regex: "[\\s\u{a0}]+", with: " ").replacingOccurrences(of: "’", with: "'").trimmed }
}
