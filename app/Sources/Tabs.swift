import AppKit

/// The tabs of the user's browser: a page opens as a new tab of the window they already have, and one can be brought up or closed by its name.
/// Handing a link to macOS instead lets some browsers show it in a small window of its own that hangs over the real one.
@MainActor enum Tabs {
    struct Tab: Equatable { var window: Int, index: Int, id: String, front: Bool, title: String, url: String }
    struct Window: Equatable { var index: Int, name: String }
    /// The way that worked for a browser. They don't share one language: a script a browser doesn't understand isn't started at all.
    private static var ways: [String: Int] = [:]

    /// Asks the browser something. While a menu of a page is open it answers nobody, for a minute or longer. So when it stays silent and a menu of its own hangs there, that menu is closed.
    static func tell(_ id: String, _ script: String, _ timeout: Double) async -> Ran {
        let look = Task { @MainActor in
            for wait in [2.5, 4.0] {
                try? await Task.sleep(for: .seconds(wait)); if Task.isCancelled { return }
                guard let pid = NSRunningApplication.runningApplications(withBundleIdentifier: id).first?.processIdentifier, Screen.menuOpen(pid) else { continue }
                Trail.add("  a menu held the browser up, closed it"); Screen.escape(pid)
            }
        }
        let r = await run("/usr/bin/osascript", ["-e", script], timeout: timeout); look.cancel(); return r
    }

    static func quoted(_ s: String) -> String { "\"" + s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"").filter { !$0.isNewline } + "\"" }
    static func opening(_ id: String, _ u: URL, front: Bool = true, focus: Bool = true) -> [String] {
        // Once the tab is there the script must not fail any more, or the page would be opened a second time some other way.
        let head = "set r to \"\"\ntell application id \(quoted(id))\nif (count of windows) is 0 then error \"no window\" number 9001\n", p = "with properties {URL:\(quoted(u.absoluteString))}"
        func then(_ s: String) -> String { "\ntry\n\(focus ? s : "")\nend try\ntry\n\(front ? "activate" : "")\nend try\ntry\nset r to (id of t) as text\nend try\nend tell\nreturn r" }
        if id == "com.apple.Safari" { return [head + "set t to make new tab at end of tabs of front window \(p)" + then("set current tab of front window to t")] }
        return [
            head + "set t to make new tab \(p)" + then("focus t"),
            head + "set k to missing value\nrepeat with w in windows\nif mode of w is \"normal\" then\nset k to w\nexit repeat\nend if\nend repeat\nif k is missing value then error \"no window\" number 9001\ntell k to make new tab at end of tabs \(p)" + then("set index of k to 1"),
            head + "set t to make new tab at end of tabs of front window \(p)" + then("select t"),
        ]
    }
    /// False when this browser isn't open or can't be asked, such as Firefox: then the link goes to it the usual way.
    private static func fresh(_ u: URL, front: Bool, focus: Bool = true) async -> Bool {
        guard let id = Mac.browser(mine: true), id.groups("^[A-Za-z0-9.-]+$") != nil, !NSRunningApplication.runningApplications(withBundleIdentifier: id).isEmpty else { return false }
        let l = opening(id, u, front: front, focus: focus); guard ways[id] != -1 else { return false }
        for i in ways[id].map({ [$0] }) ?? Array(l.indices) {
            let r = await tell(id, l[i], 20); if r.code == 0 { ways[id] = i; made = r.out.trimmed; if !made.isEmpty { own.insert(made) }; return true }
            if Task.isCancelled { return true }
            // No window, not allowed (-1743), or no answer in time: other words won't help. Anything else means that it doesn't know these.
            guard r.out.groups("\\((?:9001|-1743|-1712|-600)\\)") == nil, r.code > 0 else { return false }
        }
        if !Task.isCancelled { ways[id] = -1 }; return false
    }
    /// The site he opened last, and the tab he made for it. Its next page goes into that same tab, so one errand leaves one tab.
    private static var last: (host: String, at: Date)?, made = ""
    /// Every tab he opened since he was started. The others are the user's.
    private static var own: Set<String> = []
    /// "Open a new tab", and then "go to …": the page belongs into that empty tab and not into one more.
    static var blank: Date?
    private static func filled(_ u: URL) async -> Bool {
        guard let d = blank, Date().timeIntervalSince(d) < 90 else { return false }; blank = nil
        guard let (id, tabs, _) = await open(), let t = tabs.first(where: { $0.front && $0.window == 1 }), t.url.isEmpty || t.url == "missing value" || t.url.groups("^(?:about:blank|[a-z-]+://(?:newtab|new-tab|new-tab-page|startpage)/?|favorites://)") != nil else { return false }
        let r = await tell(id, on(id, t, "set URL of t to \(quoted(u.absoluteString))\nactivate"), 20); if !t.id.isEmpty, r.out.contains("done") { own.insert(t.id); made = t.id }; return r.out.contains("done")
    }
    /// The page in front with only a setting changed: another moment of the video, another order of the list, a filter. That is no new page, so it needs no second tab, also when the first one is the user's.
    static func alike(_ a: URL, _ b: URL) -> Bool {
        func bare(_ u: URL) -> String { (u.host() ?? "").lowercased().replacing(regex: "^(?:www|m)\\.", with: "") + (u.path().isEmpty ? "/" : u.path()) }
        func said(_ u: URL) -> [String: String] { Dictionary((URLComponents(url: u, resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, ($0.value ?? "").replacingOccurrences(of: "+", with: " ").lowercased()) }, uniquingKeysWith: { $1 }) }
        let x = said(a), y = said(b); guard bare(a) == bare(b), x != y || a.fragment() != b.fragment() else { return false }
        // What the page is about must be the same: which video, which search.
        let about = ["v", "q", "k", "query", "search", "search_query", "id", "list", "p", "_nkw"]; guard about.allSatisfy({ x[$0] == y[$0] || $0 == "list" && y[$0] == nil }) else { return false }
        return about.contains { x[$0] != nil } || !x.isEmpty && x.keys.contains { y[$0] != nil }
    }
    private static func turned(_ u: URL) async -> Bool {
        guard u.query() != nil, let (id, tabs, _) = await open(), let t = tabs.first(where: { $0.front && $0.window == 1 }), let now = URL(string: t.url), alike(now, u) else { return false }
        return await turn(id, t, u)
    }
    private static func turn(_ id: String, _ t: Tab, _ u: URL) async -> Bool { (await tell(id, on(id, t, "set URL of t to \(quoted(u.absoluteString))\nactivate"), 20)).out.contains("done") }
    /// Another address for the tab in front.
    static func go(_ change: (URL) -> URL?) async -> Bool {
        guard let (id, tabs, _) = await open(), let t = tabs.first(where: { $0.front && $0.window == 1 }), let now = URL(string: t.url), let u = change(now) else { return false }
        return await turn(id, t, u)
    }
    private static func again(_ u: URL, front: Bool) async -> Bool {
        guard let h = u.host(), let l = last, l.host == h, Date().timeIntervalSince(l.at) < 300 else { return false }
        guard let (id, tabs, _) = await open() else { Trail.add("  same tab: the browser didn't list its tabs"); return false }
        // Only a tab of his own: the user may still need the page in theirs. A browser that gives its tabs no names can't tell, so there the one in front counts.
        let same = tabs.filter { URL(string: $0.url)?.host() == h && ($0.id.isEmpty ? $0.front && $0.window == 1 : own.contains($0.id)) }
        guard let t = same.first(where: { $0.front && $0.window == 1 }) ?? same.first(where: { !made.isEmpty && $0.id == made }) else { Trail.add("  same tab: none of his own of that site"); return false }
        let go = "set URL of t to \(quoted(u.absoluteString))\n"; var said = ""
        for act in t.front && t.window == 1 ? [""] + acts : acts {
            let r = await tell(id, on(id, t, go + act + (front ? "\nactivate" : "")), 20); if r.out.contains("done") { return true }; if Task.isCancelled { return true }; said = r.out + r.err
        }
        Trail.add("  same tab: \(said.trimmed.prefix(160))"); return false
    }
    /// A page the user wants to see, or with `front` false one he needs himself: then the browser stays behind the user's window.
    static func show(_ u: URL, front: Bool = true) async -> String {
        guard Web.allowed(u), Config.trial == nil else { return Mac.openURL(u) }
        let h = u.host() ?? "the page", tail = front ? "" : " The browser stays behind the user's window. browser_page reads it."
        if front, await turned(u) { last = u.host().map { ($0, Date()) }; return "Changed the page of \(h) that is in front. No new tab was needed." }
        let same = await again(u, front: front); defer { last = u.host().map { ($0, Date()) } }; if same { return "Opened it in the tab of \(h) that was there already." + tail }
        if front, await filled(u) { return "Opened \(h) in the new tab." }
        if await fresh(u, front: front) { return "Opened \(h) in a new tab." + tail }
        return Task.isCancelled ? "Stopped by the user." : front ? Mac.openURL(u) : await Mac.openBehind(u)
    }

    /// "In another tab in the background": the page is there to look at later, and the tab in front stays in front.
    static func back(_ u: URL) async -> String {
        guard Web.allowed(u), Config.trial == nil else { return Mac.openURL(u) }
        let h = u.host() ?? "the page", kept = made; defer { made = kept }
        guard let (id, tabs, _) = await open(), let t = tabs.first(where: { $0.front && $0.window == 1 }) else { return await fresh(u, front: false) ? "Opened \(h) in a new tab." : await Mac.openBehind(u) }
        guard await fresh(u, front: false, focus: false) else { return Task.isCancelled ? "Stopped by the user." : await Mac.openBehind(u) }
        // Most browsers go to a new tab by themselves.
        if let now = await open(), now.tabs.first(where: { $0.front && $0.window == 1 })?.id != t.id || t.id.isEmpty { for act in acts where (await tell(id, on(id, t, act), 20)).out.contains("done") { break } }
        return "Opened \(h) in a tab in the background. The user still sees \"\(t.title.prefix(60))\". To read it use read_page with its link."
    }

    // MARK: what is open
    static func listing(_ id: String) -> String {
        let name = id == "com.apple.Safari" ? "name" : "title", active = id == "com.apple.Safari" ? "index of current tab of w" : "active tab index of w"
        return """
        set d to character id 9
        set r to ""
        set i to 0
        tell application id \(quoted(id))
        repeat with w in windows
        set i to i + 1
        set j to 0
        set a to 0
        try
        set a to \(active)
        end try
        try
        set r to r & "W" & d & i & d & (name of w) & linefeed
        end try
        repeat with t in tabs of w
        set j to j + 1
        set k to ""
        try
        set k to (id of t) as text
        end try
        try
        set r to r & "T" & d & i & d & j & d & k & d & (a is j) & d & (\(name) of t) & d & (URL of t) & linefeed
        end try
        end repeat
        end repeat
        end tell
        return r
        """
    }
    static func parse(_ s: String) -> (tabs: [Tab], windows: [Window]) {
        var t: [Tab] = [], w: [Window] = [], had: Set<String> = []
        for l in s.components(separatedBy: .newlines) {
            let p = l.components(separatedBy: "\t")
            if p.count > 2, p[0] == "W", let i = Int(p[1]) { w.append(Window(index: i, name: p[2...].joined(separator: " "))) }
            // In some browsers every window lists the same tabs. Each is shown once.
            if p.count > 6, p[0] == "T", let i = Int(p[1]), let j = Int(p[2]), p[3].isEmpty || had.insert(p[3]).inserted { t.append(Tab(window: i, index: j, id: p[3], front: p[4] == "true", title: p[5..<(p.count - 1)].joined(separator: " "), url: p.last!)) }
        }
        return (t, w)
    }
    static func open() async -> (id: String, tabs: [Tab], windows: [Window])? {
        guard let id = Mac.browser(mine: true).flatMap({ NSRunningApplication.runningApplications(withBundleIdentifier: $0).isEmpty ? nil : $0 }) ?? Mac.browser(), id.groups("^[A-Za-z0-9.-]+$") != nil else { return nil }
        let r = await tell(id, listing(id), 45); guard r.code == 0 else { return nil }
        let (t, w) = parse(r.out); return (id, t, w)
    }
    static func text(_ t: [Tab], _ w: [Window]) -> String {
        var s = t.map { ($0.front && $0.window == 1 ? "(in front) " : "") + (own.contains($0.id) ? "(opened by you) " : "") + $0.title + "\t" + $0.url }.joined(separator: "\n")
        if w.count > 1 { s += "\n\nWindows, the front one first: " + w.map { "\"\($0.name.prefix(80))\"" }.joined(separator: ", ") }
        return String(s.prefix(9000))
    }
    /// The tabs somebody means with a few words: "this", a link, or words of the title or address in any order.
    static func match(_ said: String, _ t: [Tab]) -> [Tab] {
        let q = said.lowercased().trimmed
        if q.groups("^(?:this|current|front|active|the open)(?: (?:one|tab|page))?$") != nil { return t.filter { $0.front && $0.window == 1 } }
        let exact = t.filter { $0.url.lowercased() == q || $0.title.lowercased().trimmed == q }; if !exact.isEmpty { return exact }
        let w = q.components(separatedBy: CharacterSet.alphanumerics.inverted).filter { !$0.isEmpty && !["tab", "the", "page", "https", "http", "www"].contains($0) }; guard !w.isEmpty else { return [] }
        return t.filter { x in let all = (x.title + " " + x.url).lowercased(); return w.allSatisfy(all.contains) }
    }
    private static func on(_ id: String, _ t: Tab, _ act: String) -> String {
        """
        set i to 0
        tell application id \(quoted(id))
        repeat with w in windows
        set i to i + 1
        set j to 0
        repeat with t in tabs of w
        set j to j + 1
        \(t.id.isEmpty ? "if i is \(t.window) and j is \(t.index) and (URL of t) is \(quoted(t.url)) then" : "if ((id of t) as text) is \(quoted(t.id)) then")
        \(act)
        return "done"
        end if
        end repeat
        end repeat
        end tell
        return "gone"
        """
    }
    static func close(_ said: String, all: Bool, _ b: Brain) async -> String {
        guard let (id, tabs, windows) = await open() else { return Tabs.cannot }
        let l = match(said, tabs)
        if l.isEmpty {
            // A small window that hangs over the browser is often no tab of it.
            let q = said.lowercased().trimmed, w = windows.count > 1 ? windows.filter { $0.name.lowercased().contains(q) } : []
            guard w.count == 1, !q.isEmpty else { return "Nothing was closed: no tab fits \"\(said)\". Open now:\n" + text(tabs, windows) }
            guard await b.ronin.confirm("Close this browser window?", w[0].name) else { return Tools.no }; b.ronin.step("Closing a browser window")
            let r = await tell(id, "tell application id \(quoted(id))\nif (name of window \(w[0].index)) is not \(quoted(w[0].name)) then return \"gone\"\nclose window \(w[0].index)\nreturn \"done\"\nend tell", 20)
            return r.out.contains("done") ? "Closed the window \"\(w[0].name)\"." : "That window didn't close."
        }
        // "This extra tab" is one he opened, not a page the user had.
        let his = tabs.filter { own.contains($0.id) }
        if b.asked.groups("\\b(?:extra|additional) (?:tab|page|one)") != nil, l.count == 1, !own.contains(l[0].id), !his.isEmpty { return "Nothing was closed: \"\(l[0].title)\" is a tab the user had. The extra ones, which you opened:\n" + text(his, []) }
        guard l.count == 1 || all else { return "Nothing was closed: \(l.count) tabs fit. Say which, or set all to true if the user wants all of them closed:\n" + text(l, []) }
        guard await b.ronin.confirm(l.count == 1 ? "Close this tab?" : "Close these \(l.count) tabs?", l.map(\.title).joined(separator: "\n")) else { return Tools.no }
        b.ronin.step(l.count == 1 ? "Closing a tab" : "Closing \(l.count) tabs"); var done: [String] = []
        for t in l.reversed() { if (await tell(id, on(id, t, "close t"), 20)).out.contains("done") { done.append(t.title) }; if Task.isCancelled { break } }   // from the back, so the numbers of the others stay right
        guard !done.isEmpty else { return "That tab didn't close." }
        let left = await open().map { "\nThat is done and needs no checking. Still open:\n" + text($0.tabs, $0.windows) } ?? ""
        return "Closed: " + done.joined(separator: ", ") + "." + left
    }
    static func bring(_ said: String, _ b: Brain) async -> String {
        guard let (id, tabs, windows) = await open() else { return Tabs.cannot }
        let l = match(said, tabs); guard let t = l.first else { return "No tab fits \"\(said)\". Open now:\n" + text(tabs, windows) }
        guard l.count == 1 else { return "\(l.count) tabs fit. Say which:\n" + text(l, []) }; b.ronin.step("Going to a tab")
        for act in acts {
            let r = await tell(id, on(id, t, act + "\nactivate"), 20)
            if r.code == 0 { return r.out.contains("done") ? "Now in front: \(t.title)." : "That tab is gone." }; if Task.isCancelled { return "Stopped by the user." }
        }
        return "This browser doesn't let me pick a tab. Use look_at_screen."
    }
    /// "Go to YouTube": the tab that is open already, else a new one.
    static func visit(_ u: URL) async -> String {
        guard Config.trial == nil, let h = u.host()?.replacing(regex: "^www\\.", with: ""), let (id, tabs, _) = await open(), let t = tabs.first(where: { URL(string: $0.url)?.host()?.replacing(regex: "^www\\.", with: "") == h }) else { return await show(u) }
        for act in acts where (await tell(id, on(id, t, act + "\nactivate"), 20)).out.contains("done") { return "\(t.title) was open already in \(Mac.browserName ?? "your browser"). It's in front now." }
        return await show(u)
    }
    private static let acts = ["focus t", "select t", "set active tab index of w to j\nset index of w to 1", "set current tab of w to t\nset index of w to 1"]
    static let cannot = "Could not ask the browser about its tabs. It may need permission in System Settings, Privacy & Security, Automation, or this browser can't be asked, such as Firefox. Use look_at_screen with the browser's name instead: the tabs are in its window."
}
