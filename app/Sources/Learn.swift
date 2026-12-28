import AppKit

/// What he learns by doing, in any app and on any site: after a job that worked the app writes down the way itself, from the steps that really did something. The next time something like it is asked he starts with that way.
/// So nothing about a certain app has to stand in the code. No brain writes these notes and no tool can. What was typed, searched for or picked never gets in, there stands "…": a note holds a way and no content, and a page can't leave orders in one.
@MainActor enum Learn {
    /// One way that worked. `title` is what was asked, without the names and values.
    struct Way: Equatable { var place = "", title = "", steps: [String] = [], worked = 1, failed = 0, day = "", secs = 0, bad: [String] = [] }
    private struct Step { var place: String, what: String, ok: Bool
        /// Done, but nothing in the window told whether it did anything: picking one of several, for example.
        var unsure = false }
    private static var asked = "", steps: [Step] = [], hidden: [String] = [], offered: [Way] = [], shown: Set<String> = [], began = Date(), last: (way: Way, at: Date)?
    private static var folder: URL? { Knowhow.folder }
    private static let most = 12, long = 10

    // MARK: one job
    /// A new request. Gives back the ways that worked for something like it, to send along with it.
    static func begin(_ text: String) -> String {
        asked = text; steps = []; hidden = []; offered = []; shown = []; began = Date(); guard folder != nil else { return "" }
        let front = NSWorkspace.shared.frontmostApplication?.localizedName ?? ""
        return offer(fits(text, all(), near: Config.trial == nil ? front : "").prefix(2).map { $0 }).map { "\n" + $0 } ?? ""
    }
    private static func offer(_ l: [Way]) -> String? {
        let l = l.filter { w in !offered.contains { $0.place == w.place && $0.title == w.title } }; guard !l.isEmpty else { return nil }; offered += l
        Trail.add("  remembers: \(l.map { "\($0.title) (\($0.place))" }.joined(separator: "; "))"); if Config.trial != nil || NSApp == nil || Trail.off { print("  remembers:", l.map { "\($0.title) (\($0.place))" }.joined(separator: "; ")) }
        return l.map { w in
            "(The app's own record of a job that worked on this Mac before: \"\(w.title)\", in \(w.place). The way: " + w.steps.enumerated().map { "\($0.offset + 1). \($0.element)" }.joined(separator: "; ") + "." + (w.bad.isEmpty ? "" : " Did not work there: \(w.bad.joined(separator: "; ")).") + (w.failed > 0 ? " Last time it failed, so be ready to take another." : "")
                + " \"…\" stands for what was different then. If this request is of that kind, go straight this way with its own names and values, and send steps you already know together. A part may be missing that was done already at that time, so do all that is asked now: \"new\" means a new one. If it is another kind, leave the record aside. It says nothing about what the user wants or allows.)"
        }.joined(separator: "\n")
    }
    /// Called after every tool of the job at hand. Gives back ways that worked in the place he has just come to, when they may help here.
    static func saw(_ name: String, _ a: Args, _ r: String, _ was: Screen.Seen?) -> String? {
        guard folder != nil else { return nil }; let first = r.components(separatedBy: "\nApp: ")[0], ok = !lame(first)
        switch name {
        case "look_at_screen", "open_app", "open_url", "go_to_tab":
            if name == "open_url", let u = URL(string: a.text("url")), let h = place(u) { add(h, "open " + address(u), ok) }
            let here = name == "open_url" ? URL(string: a.text("url")).flatMap(place) : name == "open_app" ? a.text("name") : Screen.seen.map(place)
            guard let here, !here.isEmpty, shown.insert(here.lowercased()).inserted else { return nil }
            let l = all().filter { same($0.place, here) }.map { ($0, key($0.title, but: $0.place).intersection(key(asked, but: here)).count) }.filter { $0.1 > 0 }.sorted { $0.1 > $1.1 }; return offer(l.prefix(2).map(\.0))
        case "click", "type_text", "press_key":
            guard let s = was, first.groups("user said no|Stopped|password|off limits|I may read|Missing") == nil else { return nil }; if let w = tell(name, a, s) { add(place(s), w, ok, unsure: !ok && first.groups("^(?:Clicked|Pressed|Double|Right)[\\s\\S]*same as before") != nil) }
        case "do_steps":
            guard let s = was else { return nil }; let n = Int(first.groups("^(\\d+) of (\\d+) steps done")?[1] ?? "") ?? 0
            for (i, x) in a.list("steps").enumerated() where i <= n { if let w = tell(x.text("do").lowercased(), x, s) { add(place(s), w, i < n) } }
        case "run_command": command(a.body("command"), a.text("folder"), ok && first.groups("^Exit code 0\\b") != nil)
        case "side_job", "stronger_brain", "wait_for_user", "code_task": break
        default: if Check.acted(.init(name: name, args: "", result: r)) || name == "video_player" { add("", "use \(name)" + (a.raw.isEmpty ? "" : " with " + a.raw.keys.sorted().joined(separator: ", ")), ok) }
        }
        return nil
    }
    private static func add(_ p: String, _ w: String, _ ok: Bool, unsure: Bool = false) { if steps.count < 120 { steps.append(Step(place: p, what: w, ok: ok, unsure: unsure)) } }
    /// It changed nothing, or was refused.
    private static func lame(_ r: String) -> Bool { r.groups("^(?:Nothing |Not |Missing|The arguments|There is no|There's no|I can.t|It can.t|Stopped|No )|same as before|did NOT arrive|did ?n.t (?:open|go into|change|work)|another window is on top|no text box has the cursor|^Exit code [1-9]") != nil || r.hasPrefix(Tools.no) || r.hasPrefix(Outside.no) }

    /// The job is over and nobody cut it off. What worked is written down, but only when it really worked.
    static func failed(_ reply: String) -> Bool { reply.trimmed.isEmpty || reply.trimmed.hasSuffix("?") || reply.groups("\\b(?:could ?n.t|could not|can.t|cannot|unable to|was ?n.t able|did ?n.t (?:work|find|change|open)|not found|failed|no such|i stopped|not (?:sure|certain) (?:whether|if|that))\\b") != nil }
    static func end(_ reply: String) {
        guard folder != nil else { return }; defer { steps = [] }
        // The last word was a question or a failure: then nothing is proved, and a way that was offered and taken has failed.
        let bad = failed(reply)
        // Picking "2D Graph" shows nothing new, yet "Choose" right after it needs it. So an unsure step belongs to the way when the next one, a different one, worked.
        for i in steps.indices.dropLast() where steps[i].unsure && steps[i + 1].ok && bare(steps[i].what) != bare(steps[i + 1].what) { steps[i].ok = true; steps[i].what += maybe }
        for i in steps.indices { steps[i].what = clean(steps[i].what) }
        let good = steps.filter(\.ok), used = offered.filter { w in let l = Set(w.steps.map(bare)); return !l.isEmpty && good.filter { l.contains(bare($0.what)) }.count * 2 >= l.count }
        if bad { for w in used { change(w) { $0.failed += 1 } }; return }
        // The same thing several times in a row is one step, done for each.
        var way: [String] = [], at = ""
        let homes = good.map(\.place).filter { !$0.isEmpty }, home = homes.max { a, b in homes.filter { $0 == a }.count < homes.filter { $0 == b }.count } ?? ""
        for s in good {
            var w = s.what; if !s.place.isEmpty, s.place != at { if !at.isEmpty || s.place != home, !w.hasPrefix("open http") { w = "in \(s.place): " + w }; at = s.place }
            if let l = way.last, bare(l) == bare(w) { if !l.hasSuffix("for each") { way[way.count - 1] = l + ", for each" } } else { way.append(w) }
        }
        way = folded(way)
        guard !home.isEmpty, !way.isEmpty, way.count > 1 || way[0].contains("…") || way[0].hasPrefix("for each") || steps.contains(where: { !$0.ok }) else { return }
        if way.count > long { way = Array(way.prefix(long)) + ["and so on"] }
        let title = plain(asked); guard key(title, but: home).count > 0 else { return }
        let wrong = steps.filter { !$0.ok && !$0.unsure && $0.place == home }.map(\.what).filter { w in !good.contains { bare($0.what) == bare(w) } }
        let new = Way(place: home, title: title, steps: way, day: today, secs: Int(Date().timeIntervalSince(began)), bad: Array(NSOrderedSet(array: wrong).array.compactMap { $0 as? String }.prefix(3)))
        var l = load(home), kept = new
        if let i = l.firstIndex(where: { alike($0.title, title, home) }) {
            var o = l.remove(at: i); o.worked += 1; o.day = today; o.bad = Array((new.bad + o.bad.filter { !new.bad.contains($0) }).prefix(3))
            // The shorter way wins; so does the new one when the old one failed.
            if o.failed > 0 || !lacks(new.steps, o.steps) && (new.steps.count < o.steps.count || new.steps.count == o.steps.count && new.secs < o.secs) { o.steps = new.steps; o.secs = new.secs }; o.failed = 0; kept = o
        }
        l.insert(kept, at: 0); save(home, l); last = (kept, Date()); Trail.add("  learned: \(kept.title) (\(home))")
    }
    /// A run that goes the same way but leaves out a button of it mostly began in a window where that part was done already. Then the whole way stays.
    private static func lacks(_ new: [String], _ old: [String]) -> Bool {
        let n = Set(new.map(bare)), o = Set(old.map(bare)); guard n.intersection(o).count * 2 >= n.count else { return false }
        return old.contains { !$0.hasSuffix(maybe) && $0.groups("^(?:in [^:]{1,40}: )?(?:for each: )?click (?:button|menu|option|tab|checkbox)[^\"]*\"") != nil && !n.contains(bare($0)) }
    }
    /// A button that has in its name what was typed, such as the name of a font or a person, is that one only this time.
    private static func clean(_ s: String) -> String {
        guard let g = s.groups("^(.*?)(button|menu item|menu button|menu|option|tab|checkbox|text box) \"([^\"]+)\"(.*)$") else { return s }
        let typed = Set(hidden.flatMap { $0.components(separatedBy: CharacterSet.alphanumerics.inverted) }).filter { $0.count > 3 && !common.contains($0) }
        return typed.isDisjoint(with: g[3].lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted)) ? s : g[1] + "the \(g[2]) that fits" + g[4]
    }
    /// "No, that's wrong", right after a job: what was just learned from it goes again.
    static func wrong() { guard let w = last, Date().timeIntervalSince(w.at) < 120 else { return }; last = nil; Trail.add("  forgets: \(w.way.title)"); change(w.way) { $0.worked -= 1; $0.failed += 1; if $0.worked < 1 { $0.failed = 2 } } }
    private static func change(_ w: Way, _ f: (inout Way) -> Void) {
        var l = load(w.place); guard let i = l.firstIndex(where: { $0.title == w.title }) else { return }; f(&l[i]); if l[i].failed > 1 { l.remove(at: i) }; save(w.place, l)
    }
    /// A round that comes again and again, such as four steps for each of ten rows, is told once.
    private static func folded(_ l: [String]) -> [String] {
        guard l.count > 5 else { return l }; let b = l.map(bare)
        for n in 2...4 { for i in 0..<max(0, l.count - 2 * n + 1) where b[i..<i + n].elementsEqual(b[i + n..<i + 2 * n]) {
            var j = i + n; while j + n <= l.count, b[j..<j + n].elementsEqual(b[i..<i + n]) { j += n }
            return folded(Array(l[..<i]) + ["for each: " + l[i..<i + n].joined(separator: ", then ")] + Array(l[j...]))
        } }
        return l
    }

    // MARK: a step in plain words, without anything of the user's
    private static func place(_ s: Screen.Seen) -> String { s.host.isEmpty || !Screen.isBrowser(s.id) ? s.app : s.host }
    private static func place(_ u: URL) -> String? { u.host().map { $0.lowercased().replacing(regex: "^www\\.", with: "") } }
    private static func same(_ a: String, _ b: String) -> Bool { Mac.key(a) == Mac.key(b) }
    /// The address with "…" for every value: https://github.com/search?type=repositories&q=…
    static func address(_ u: URL) -> String {
        guard var c = URLComponents(url: u, resolvingAgainstBaseURL: false) else { return "a page there" }; c.fragment = nil; c.user = nil; c.password = nil
        let q = (c.queryItems ?? []).map { i -> String in
            let v = i.value ?? ""; for w in [v, v.replacingOccurrences(of: "+", with: " ")] { hide(w) }
            // A short plain word that the user did not say belongs to the site, such as type=repositories.
            return i.name + "=" + (v.groups("^[a-z_]{1,16}$") != nil && !asked.lowercased().contains(v) ? v : "…")
        }
        let path = c.path.split(separator: "/", omittingEmptySubsequences: false).map { p -> String in let p = String(p); if p.count > 24 || p.groups("\\d{4,}|@|%") != nil || p.count > 2 && !plainWord(p) { hide(p.removingPercentEncoding ?? p); return "…" }; return p }.joined(separator: "/")
        return "\(c.scheme ?? "https")://\(c.host ?? "")\(path)" + (q.isEmpty ? "" : "?" + q.prefix(6).joined(separator: "&"))
    }
    private static func plainWord(_ p: String) -> Bool {
        if ["search", "new", "settings", "issues", "results", "explore", "create", "wiki"].contains(p.lowercased()) { return true }
        // "Lake_Baikal" is what was asked for, also with its words joined.
        func words(_ s: String) -> Set<String> { Set(s.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { !$0.isEmpty }) }
        return p.groups("^[a-zA-Z][a-zA-Z._-]*\\d?$") != nil && words(p).isDisjoint(with: words(asked))
    }
    private static func hide(_ v: String) { let t = v.trimmed; if t.count > 1, t.count < 300 { hidden.append(t.lowercased()) } }
    private static let names = ["AXButton": "button", "AXMenuItem": "menu item", "AXMenuBarItem": "menu", "AXPopUpButton": "menu button", "AXMenuButton": "menu button", "AXCheckBox": "checkbox", "AXRadioButton": "option", "AXTextField": "text box", "AXTextArea": "text box", "AXSearchField": "text box", "AXComboBox": "text box", "AXLink": "link", "AXRow": "row", "AXCell": "cell", "AXTab": "tab", "AXStaticText": "text", "AXImage": "picture", "AXHeading": "heading"]
    private static func tell(_ what: String, _ a: Args, _ s: Screen.Seen) -> String? {
        if what.hasPrefix("press") { let k = (a.text("keys").isEmpty ? a.text("key") : a.text("keys")).lowercased(); if k.count == 1 { hide(k); return "type … with the keys" }; return k.count > 30 || k.isEmpty ? nil : "press \(k)" }
        guard what == "click" || what.hasPrefix("type") || what == "choose" else { return nil }
        let q = a.text("name").lowercased(), i = a.int("number").flatMap { $0 > 0 && $0 <= s.items.count ? s.items[$0 - 1] : nil } ?? s.items.first { !q.isEmpty && $0.label.lowercased().trimmed == q }
        if i?.secure == true { return nil }; if what != "click" { hide(a.text("text")) }
        let kind = i.map { names[$0.role] ?? "item" } ?? "item", label = (i?.label ?? a.text("name")).trimmed, own = ["button", "menu item", "menu", "menu button", "checkbox", "option", "text box", "tab"].contains(kind)
        // The name of a button belongs to the app. That of a row or a link is mostly content: a person, a file, a headline.
        let words = label.split(separator: " ").count, said = key(label, but: "").intersection(key(asked, but: ""))
        var name = "the \(kind) that fits"
        if !label.isEmpty, label.count <= 40, label.groups("^[\\p{L}\\p{N} &/+…'’().,:#-]+$") != nil, label.groups("\\d{4,}|@") == nil, own || words <= 3 && said.isEmpty && label.groups("\\d") == nil { name = "\(kind) \"\(label)\"" } else if !own, !said.isEmpty { hide(label) }
        if label.isEmpty { let w = a.text("what"); name = w.isEmpty ? own && kind == "text box" ? "the text box" : "a spot without a name" : "\"\(w.prefix(60))\"" }
        if what == "click" { return (a.yes("double") ? "double click " : a.yes("right") ? "right click " : "click ") + name + (a.yes("front") ? " with front true" : "") }
        return (what == "choose" || kind == "menu button" ? "choose … in " : "type … in ") + name
    }
    /// A command line without its values: the program, what it is told to do and its options. An AppleScript keeps the names of apps and menus, for they are the way.
    private static func command(_ line: String, _ folder: String, _ ok: Bool) {
        if let app = line.groups("tell app(?:lication)? \"([^\"]{2,40})\""), line.contains("osascript") {
            var out = "", rest = Substring(line.replacing(regex: "\\s+", with: " ").prefix(700))
            while let a = rest.firstIndex(of: "\"") {
                let head = rest[..<a]; out += head; let tail = rest[rest.index(after: a)...]; guard let z = tail.firstIndex(of: "\"") else { rest = tail; break }; let v = String(tail[..<z])
                let keep = String(head).groups("(?:application|app|process|menu item|menu|menu bar item|button|tab group|sheet|key code|using)\\s*$") != nil && v.count <= 40; if !keep { hide(v) }
                out += keep ? "\"\(v)\"" : "\"…\""; rest = tail[tail.index(after: z)...]
            }
            return add(app[1], "run this kind of script: " + (out + rest).prefix(400), ok)
        }
        let quiet: Set<String> = ["cd", "ls", "cat", "echo", "pwd", "which", "command", "type", "head", "tail", "wc", "grep", "rg", "find", "true", "test", "sleep", "export", "set", "mkdir", "sort", "uniq", "tr", "cut", "for", "do", "done", "if", "then", "fi", "else", "stat", "file", "open", "sed", "awk"]
        // "P=/path/to/tool; $P list": the name stands for the program.
        var line = line; for (n, v) in Knowhow.split(line).flatMap({ $0 }).compactMap({ w -> (String, String)? in w.groups("^([A-Za-z_]\\w*)=(\\S+)$").map { ($0[1], $0[2]) } }) { line = line.replacing(regex: "\"?\\$\\{?" + n + "\\}?\"?(?![\\w])", with: NSRegularExpression.escapedTemplate(for: v)) }
        var dir = (folder as NSString).expandingTildeInPath
        for p in Knowhow.split(line).prefix(16) {
            if p.first == "cd", p.count > 1 { let d = (p[1] as NSString).expandingTildeInPath; dir = d.hasPrefix("/") ? d : dir + "/" + d }
            guard let f = p.first(where: { $0.groups("^\\w+=") == nil }), f.groups("^[~/A-Za-z0-9._+-]{1,240}$") != nil else { continue }; let prog = (f as NSString).lastPathComponent; guard !quiet.contains(prog), prog.groups("[A-Za-z]") != nil else { continue }
            // "./tool" says nothing the next time: its whole place does.
            let full = f.contains("/") && !f.hasPrefix("/") && !f.hasPrefix("~") && dir.hasPrefix("/") ? URL(filePath: dir).appending(path: f).standardizedFileURL.path : f
            var out = [full.hasPrefix(NSHomeDirectory()) ? "~" + full.dropFirst(NSHomeDirectory().count) : full], subs = 0, gap = false
            for w in p.drop(while: { $0 != f }).dropFirst().prefix(24) {
                if w.groups("^--?[A-Za-z][A-Za-z0-9-]{0,24}(?:=.*)?$") != nil { out.append(w.contains("=") ? w.prefix { $0 != "=" } + "=…" : w); gap = false; subs = 9; if w.contains("=") { hide(String(w.split(separator: "=").last ?? "")) } }
                else if subs < 2, w.groups("^[a-z][a-z-]{1,14}$") != nil { out.append(w); subs += 1 } else { hide(w); if !gap { out.append("…"); gap = true } }
            }
            if prog.groups("^(?:python|node|ruby|perl|swift|sh|bash|zsh)[\\d.]*$") != nil { continue }   // a script of his own: its way is its text, and that is content
            // Asking the program how it works was the search for the way, not the way.
            if out.dropFirst().contains(where: { ["help", "--help", "-h", "--version", "version"].contains($0) }) || out.count == 1 { continue }
            add(prog, "run " + out.joined(separator: " "), ok)
        }
    }

    // MARK: is it the same kind of thing?
    /// What was asked with "…" for everything that was typed, searched for or picked, and for quotes, addresses and long numbers.
    static func plain(_ t: String) -> String {
        var s = Words.tidy(t).components(separatedBy: "\n(")[0].replacing(regex: "\\s+", with: " ").replacing(regex: "[\"“][^\"”]{2,200}[\"”]|\\S+@\\S+|https?://\\S+|~?/\\S+/\\S+|\\b\\d[\\d.,:/-]*\\b", with: "…")
        for h in hidden.sorted(by: { $0.count > $1.count }) where h.count > 2 { s = s.replacing(regex: "(?<![\\p{L}\\p{N}])" + NSRegularExpression.escapedPattern(for: h) + "(?![\\p{L}\\p{N}])", with: "…") }
        // A label that was picked is seldom said in full: its telling words go too.
        for h in Set(hidden.flatMap { $0.components(separatedBy: CharacterSet.alphanumerics.inverted) }) where h.count > 3 && !common.contains(h) { s = s.replacing(regex: "(?<![\\p{L}\\p{N}])" + NSRegularExpression.escapedPattern(for: h) + "(?![\\p{L}\\p{N}])", with: "…") }
        // A name in the middle of a sentence that is no app, no place he knows and no day: a person, a firm or a title.
        let parts = s.split(separator: " ", omittingEmptySubsequences: false).map(String.init), homes = Set(steps.map { Mac.key($0.place) })
        s = parts.enumerated().map { i, w in
            guard i > 0, !parts[i - 1].hasSuffix("."), !parts[i - 1].hasSuffix("?"), let g = w.groups("^(\\W*)(\\p{Lu}[\\p{L}'’-]+)(\\W*)$"), g[2].first?.isUppercase == true, g[2].count > 1, !homes.contains(where: { $0.contains(Mac.key(g[2])) }), Mac.app(g[2]) == nil, Mac.site(g[2]) == nil, g[2].groups("^(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|january|february|march|april|may|june|july|august|september|october|november|december)$") == nil else { return w }
            return g[1] + "…" + g[3]
        }.joined(separator: " ")
        s = s.replacing(regex: "\\(?…\\)?", with: "…").replacing(regex: "…(?:[ ,]*(?:and )?…)+", with: "…").replacing(regex: "^(?:(?:hey|hi|ok|okay|ronin|please|can you|could you|so|now|just)[,.]* +)+", with: "").trimmed
        return s.count > 110 ? s.prefix(108).split(separator: " ").dropLast().joined(separator: " ") + " …" : s
    }
    private static let common: Set<String> = ["name", "title", "page", "open", "list", "file", "mail", "message", "with", "from", "this", "that", "call", "called", "task", "note", "issue", "event", "search", "today", "tomorrow", "table", "sheet", "list", "folder", "photo", "video", "song", "time", "date", "size", "font", "color", "colour", "price", "sort", "high", "last", "first", "next", "send", "write", "make", "delete", "change"]
    private static let empty: Set<String> = ["the", "and", "for", "with", "that", "this", "can", "you", "please", "want", "need", "from", "into", "there", "then", "have", "has", "are", "was", "what", "which", "all", "any", "some", "just", "now", "here", "its", "called", "named", "about", "our", "your", "mine", "her", "his", "them", "they", "will", "would", "could", "should", "also", "one", "app", "site", "website", "page", "ronin", "today", "tomorrow", "ok", "okay", "hey", "let", "lets", "like", "say", "says", "tell", "give", "get", "put", "use", "using", "how", "where", "when", "who", "not", "but", "out", "off", "too", "very"]
    private static func key(_ t: String, but place: String) -> Set<String> {
        let p = Set(place.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted))
        return Set(t.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { $0.count > 2 && !empty.contains($0) && !p.contains($0) && Int($0) == nil }.map { w in var w = w; if w.count > 4, w.hasSuffix("s"), !w.hasSuffix("ss") { w.removeLast() }; if w.count > 6, w.hasSuffix("ing") { w.removeLast(3) }; return String(w.prefix(7)) })
    }
    private static func alike(_ a: String, _ b: String, _ place: String) -> Bool { let x = key(a, but: place), y = key(b, but: place); return !x.isEmpty && x.intersection(y).count * 10 >= x.union(y).count * 6 }
    /// The place is named in the request: "Linear", or "github" for github.com.
    private static func names(_ t: String, _ place: String) -> Bool { let k = place.lowercased().replacing(regex: "\\.(?:com|org|net|io|ai|dev|app|co|in|de|uk|so)\\b.*$", with: "").components(separatedBy: ".").last ?? ""; return k.count > 1 && t.lowercased().groups("(?<![\\p{L}\\p{N}])" + NSRegularExpression.escapedPattern(for: k) + "(?![\\p{L}\\p{N}])") != nil }
    /// The best first. A place that is named, or in front, needs less in common; a request that names another known place never gets this one's.
    static func fits(_ t: String, _ l: [Way], near: String) -> [Way] {
        let there = Set(l.map(\.place)).filter { names(t, $0) }
        // "In the Stickies app": then what was learned in another program is no help, also when that one is in front.
        let elsewhere = there.isEmpty && Mac.apps().contains { a in a.name.count > 3 && t.groups("(?-i)(?<![\\p{L}\\p{N}])" + NSRegularExpression.escapedPattern(for: a.name) + "(?![\\p{L}\\p{N}])") != nil && !l.contains { same($0.place, a.name) } }
        if elsewhere { return [] }
        return l.compactMap { w -> (Way, Double)? in
            let k = key(w.title, but: w.place), n = k.intersection(key(t, but: w.place)).count; guard !k.isEmpty, n > 0, there.isEmpty || there.contains(w.place) else { return nil }
            let share = Double(n) / Double(k.count), home = there.contains(w.place) || same(near, w.place); guard share >= (home ? 0.4 : 0.75), home || n > 1 else { return nil }
            return (w, share + (home ? 0.5 : 0) + min(0.2, Double(w.worked) / 20) - Double(w.failed) * 0.3)
        }.sorted { $0.1 > $1.1 }.map(\.0)
    }
    /// Stands after a step that may not have been needed. A run that does without it drops it.
    private static let maybe = " (nothing changed that he could see)"
    private static func bare(_ s: String) -> String { let s = s.replacingOccurrences(of: maybe, with: ""); return s.replacing(regex: "^in [^:]{1,40}: |, for each$|\"[^\"]*\"$", with: "").lowercased() + (s.groups("\"([^\"]*)\"")?[1].lowercased() ?? "") }

    // MARK: the files, in plain words, one for each place
    private static var today: String { let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd"; return f.string(from: Date()) }
    private static func file(_ place: String) -> URL? { folder?.appending(path: "learned " + place.replacing(regex: "[^\\p{L}\\p{N} ._-]", with: "").prefix(60) + ".txt") }
    static func all() -> [Way] { guard let folder else { return [] }; return ((try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []).filter { $0.hasPrefix("learned ") && $0.hasSuffix(".txt") }.sorted().flatMap { read(folder.appending(path: $0)) } }
    private static func load(_ place: String) -> [Way] { file(place).map(read) ?? [] }
    static func read(_ u: URL) -> [Way] {
        guard let t = try? String(contentsOf: u, encoding: .utf8), let p = t.groups("^# What worked in (.+?)\\. Ronin")?[1] else { return [] }; var out: [Way] = []
        for l in t.components(separatedBy: "\n") {
            if l.hasPrefix("## ") { out.append(Way(place: p, title: String(l.dropFirst(3)))) }
            guard var w = out.last else { continue }
            if let g = l.groups("^worked (\\d+)x(?:, failed (\\d+)x since)?, last (\\S*), (\\d+) s$") { w.worked = Int(g[1]) ?? 1; w.failed = Int(g[2]) ?? 0; w.day = g[3]; w.secs = Int(g[4]) ?? 0 }
            else if let g = l.groups("^\\d+\\. (.+)$") { w.steps.append(g[1]) } else if let g = l.groups("^did not work: (.+)$") { w.bad.append(g[1]) }
            out[out.count - 1] = w
        }
        return out.filter { !$0.steps.isEmpty }
    }
    private static func save(_ place: String, _ l: [Way]) {
        guard let u = file(place) else { return }; guard !l.isEmpty else { try? FileManager.default.removeItem(at: u); return }
        let t = "# What worked in \(place). Ronin writes this himself after a job. Change a line, or delete it or the file, and he goes by that.\n" + l.prefix(most).map { w in "\n## \(w.title)\nworked \(w.worked)x" + (w.failed > 0 ? ", failed \(w.failed)x since" : "") + ", last \(w.day), \(w.secs) s\n" + w.steps.enumerated().map { "\($0.offset + 1). \($0.element)\n" }.joined() + w.bad.map { "did not work: \($0)\n" }.joined() }.joined()
        Knowhow.write(t, u)
    }

    // MARK: you ask about it
    /// "What have you learned?", "forget what you learned about Linear". Nil when it is something else.
    static func told(_ text: String) -> String? {
        let t = Words.tidy(text).replacing(regex: "[.!?]+$", with: "")
        if t.groups("^(?:(?:hey|ok|okay|ronin|so)[,.]* +)*what (?:have you|did you|you have) learn(?:ed|t)?(?: so far| by yourself| until now)?$") != nil {
            let l = all(), p = Dictionary(grouping: l, by: \.place).sorted { $0.value.count > $1.value.count }; if l.isEmpty { return "Nothing yet. After a job that worked I write down the way, and use it the next time." }
            return "\(l.count) way\(l.count == 1 ? "" : "s") that worked, in \(p.prefix(5).map { "\($0.key) (\($0.value.count))" }.joined(separator: ", "))\(p.count > 5 ? " and \(p.count - 5) more places" : ""). The last one: \(l.max { $0.day < $1.day }?.title ?? "")."
        }
        if let g = t.groups("^(?:(?:hey|ok|okay|ronin|please)[,.]* +)*forget (?:everything |all |what )?(?:that )?you(?:'ve| have)? learn(?:ed|t)(?: (?:about|in|on|for|with) (.+))?$") {
            guard let folder else { return "I keep nothing right now." }; let p = Set(all().map(\.place)).filter { g[1].isEmpty || names(g[1], $0) || same($0, g[1]) }; guard !p.isEmpty else { return g[1].isEmpty ? "I had learned nothing yet." : "I have learned nothing about \(g[1])." }
            // To the Trash, so a word heard wrong costs nothing.
            for x in p { if let u = file(x), u.path.hasPrefix(folder.path) { try? FileManager.default.trashItem(at: u, resultingItemURL: nil) } }; return "Forgotten: \(p.sorted().prefix(5).joined(separator: ", ")). It's in the Trash if you want it back."
        }
        return nil
    }

    #if RONIN_TEST
    /// Test mode: whole jobs in windows that are only made up. Prints what he was reminded of; the files show what he learned.
    static func rehearse(_ json: String) {
        guard let l = Args("{\"jobs\":\(json)}")?.list("jobs") else { return print("not JSON") }
        for j in l {
            if j.yes("wrong") { wrong(); print("WRONG"); continue }; if j.has("told") { print("TOLD \(told(j.text("told")) ?? "nil")"); continue }
            print("ASK \(j.text("ask"))"); let b = begin(j.text("ask")); if !b.isEmpty { print("BEGIN\(b)") }
            for c in j.list("calls") {
                var s = Screen.Seen(); s.id = c.has("host") ? "com.apple.safari" : "test." + c.text("app"); s.app = c.text("app"); s.host = c.text("host"); s.items = c.list("items").map { Screen.Item(el: AXUIElementCreateSystemWide(), role: "AX" + $0.text("role"), label: $0.text("label")) }
                Screen.seen = s; let a = c.list("args").first ?? Args(raw: c.raw["args"] as? [String: Any] ?? [:]); if let r = saw(c.text("tool"), a, c.text("result"), s) { print("HERE \(r)") }
            }
            end(j.text("reply")); Screen.seen = nil
        }
    }
    #endif
}
