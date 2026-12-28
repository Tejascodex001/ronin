import AppKit
import EventKit

/// Everything the brain (DeepSeek or Claude) can call. To add a tool, add one entry to `Tools.own`: its name, what it does, what it needs, and the code.
@MainActor struct Tool {
    struct Need { var name: String, type: String, about: String, optional = false, blank = false, items: [Need] = [] }
    var name: String, about: String, needs: [Need], run: (Args, Brain) async -> String
    init(_ n: String, _ a: String, _ needs: [Need] = [], _ run: @escaping (Args, Brain) async -> String) { name = n; about = a; self.needs = needs; self.run = run }
    /// The description in the format DeepSeek (and any OpenAI-style model) expects.
    var schema: [String: Any] { ["type": "function", "function": ["name": name, "description": about, "parameters": inputs] as [String: Any]] }
    /// The same description in the format Claude expects.
    var mcp: [String: Any] { ["name": name, "description": about, "inputSchema": inputs] }
    private var inputs: [String: Any] {
        Tool.shape(needs)
    }
    private static func shape(_ needs: [Need]) -> [String: Any] {
        var p: [String: Any] = [:]; for n in needs { p[n.name] = n.items.isEmpty ? ["type": n.type, "description": n.about] : ["type": n.type, "description": n.about, "items": shape(n.items)] as [String: Any] }
        return ["type": "object", "properties": p, "required": needs.filter { !$0.optional }.map(\.name)]
    }
}

struct Args {
    let raw: [String: Any]
    init?(_ json: String) { guard let o = (try? JSONSerialization.jsonObject(with: Data((json.trimmed.isEmpty ? "{}" : json).utf8))) as? [String: Any] else { return nil }; raw = o }
    init(raw: [String: Any]) { self.raw = raw }
    /// A list of smaller sets of arguments, also when the model wrote the list as text.
    func list(_ k: String) -> [Args] { ((raw[k] as? [[String: Any]]) ?? (raw[k] as? String).flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [[String: Any]] } ?? []).map(Args.init(raw:)) }
    func has(_ k: String) -> Bool { !text(k).isEmpty || (raw[k] as? [Any])?.isEmpty == false }
    func text(_ k: String) -> String { (raw[k] as? String ?? (raw[k] as? NSNumber)?.stringValue ?? "").trimmed }
    /// Text exactly as sent. A model may send the content of a JSON file as an object: then it is written out.
    func body(_ k: String) -> String {
        if let s = raw[k] as? String { return s }; guard let v = raw[k], v is [Any] || v is [String: Any], let d = try? JSONSerialization.data(withJSONObject: v, options: [.prettyPrinted, .withoutEscapingSlashes]) else { return text(k) }
        return String(decoding: d, as: UTF8.self) + "\n"
    }
    /// Whether a long text was copied from a shortened old call, with the gap in it.
    var gap: Bool { func has(_ v: Any) -> Bool { (v as? String)?.contains(Brain.left) == true || (v as? [Any])?.contains(where: has) == true || (v as? [String: Any])?.values.contains(where: has) == true }; return has(raw) }
    func int(_ k: String) -> Int? { let k = k == "number" && raw[k] == nil ? ["item", "index", "id"].first { raw[$0] != nil } ?? k : k; return (raw[k] as? NSNumber)?.intValue ?? Int(text(k)) }
    func yes(_ k: String) -> Bool { (raw[k] as? Bool) ?? (text(k).lowercased() == "true") }
    /// `show: false`, in the ways a model may write it.
    var hides: Bool { raw["show"] != nil && !yes("show") }
    func date(_ k: String) -> Date? {
        let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); let s = text(k).replacingOccurrences(of: "T", with: " ")
        for p in ["yyyy-MM-dd HH:mm:ss", "yyyy-MM-dd HH:mm", "yyyy-MM-dd"] { f.dateFormat = p; if let d = f.date(from: s) { return d } }
        return nil
    }
}

@MainActor enum Tools {
    /// In the test bench a look at the screen gives the bench's own text, and leaves the same mark as a real look.
    @MainActor private static func looked(_ b: Brain) -> String { b.sawPrivate = true; b.sawOutside = true; return Config.screen }
    static let no = "The user said no. Do not try again, and not in another way either: no other key, button, command or tool for the same thing. Say what you left out."
    static let locked = "That may hold passwords or keys, so it is off limits."
    static let settings = "That is outside the user's own files, or a hidden or settings file, so I don't change it."
    static func need(_ n: String, _ a: String, _ t: String = "string", optional: Bool = false, blank: Bool = false) -> Tool.Need { .init(name: n, type: t, about: a, optional: optional, blank: blank) }
    /// A link that opens a filled-in draft. When the browser is set as the mail app, a mailto: link mostly opens an empty page there, so the web mail itself is asked: Gmail, or Outlook when that is what the user has open.
    static func letter(to: String, _ subject: String, _ body: String, handler: String? = nil, outlook office: Bool = false) -> (URL?, web: Bool, cut: Bool) {
        let mail = handler ?? URL(string: "mailto:a@b.c").flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }.flatMap { Bundle(url: $0)?.bundleIdentifier } ?? "", web = URL(string: "https://a.b").flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }.flatMap { Bundle(url: $0)?.bundleIdentifier }
        func safe(_ s: String) -> String { s.replacingOccurrences(of: "\n", with: "\r\n").addingPercentEncoding(withAllowedCharacters: .init(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~@,")) ?? "" }
        let full = safe(body), cut = full.count > 7000, text = cut ? "" : full, t = safe(to), s = safe(subject)
        guard !mail.isEmpty, mail == web || handler == "browser" else { return (URL(string: "mailto:\(t)?subject=\(s)&body=\(text)"), false, cut) }
        return (URL(string: office ? "https://outlook.office.com/mail/deeplink/compose?to=\(t)&subject=\(s)&body=\(text)" : "https://mail.google.com/mail/?view=cm&fs=1&to=\(t)&su=\(s)&body=\(text)"), true, cut)
    }
    static func when(_ d: Date) -> String { let f = DateFormatter(); f.dateFormat = "EEEE d MMMM, h:mm a"; return f.string(from: d) }
    static func exists(_ u: URL) -> Bool { FileManager.default.fileExists(atPath: u.path) }

    /// A single command that only looks something up, so it is not a serious one.
    static func plain(_ c: String) -> Bool { looks(c) || c.trimmed.groups("^(?:ls|date|cal|df|du|uptime|whoami|sw_vers|say|which|wc|pwd|hostname|top -l 1|pmset -g|system_profiler|defaults read|ps)(?: [^;|&><`$\\n\\\\]*)?$") != nil }
    /// Several reading commands in a row or behind pipes are no more serious than reading a file. Nothing in them writes, runs other code or is still to be worked out by the shell.
    private static func looks(_ c: String) -> Bool {
        let t = c.replacing(regex: "\\s*(?:2>&1|2>\\s*/dev/null)", with: "").replacing(regex: "'[^']*'", with: "'q'").replacing(regex: "\"[^\"$`\\\\]*\"", with: "'q'"); if t.contains(where: { "$`<>\\\"(){}".contains($0) }) { return false }
        return t.replacing(regex: "&&|\\|\\||[;|\\n]", with: "\u{1}").components(separatedBy: "\u{1}").map(\.trimmed).filter { !$0.isEmpty }.allSatisfy {
            !$0.contains("&") && $0.groups("^(?:(?:cat|grep|egrep|rg|ls|head|tail|wc|diff|cmp|cd|echo|pwd|stat|file|uniq|cut|tr|nl|which|date|du|df|tree)(?: .*)?|sort(?!.* (?:-o|--output|--compress-program)).*|sed -n '?[\\d,$]*p?'? .*|sed -n 'q'(?! .*-(?:i|-in-place)) .*|find (?!.*-(?:delete|exec|ok|fprint|fls)).*|git (?:status|log|show|diff|branch|ls-files|blame)(?!.*(?:--output|--ext-diff|--textconv| -[dDmMcCf]\\b)).*)$") != nil && $0.groups("^rg .*--(?:pre|hostname-bin)") == nil
        }
    }

    /// How much of a tool's answer the brain gets to see.
    static func room(_ name: String) -> Int { ["gather": 30_000, "read_file": 24_000, "search_files": 22_000, "run_command": 14_000, "notes_todo": 36_000, "test_site": 20_000][name] ?? 12_000 }

    /// His own tools without those for programs that aren't on this Mac, see Packs, and two more when the user connected a service.
    static var all: [Tool] { Config.only != nil ? own.filter { Lend.lent.contains($0.name) } : Packs.fit(own) + Connect.tools }
    /// The same for one brain: it hears of stronger ones only when there are any.
    static func all(for m: Mind?, _ cfg: Config) -> [Tool] { Brains.offered(m, cfg) ? all : all.filter { $0.name != "stronger_brain" } }
    static let own: [Tool] = [
        // MARK: apps
        Tool("open_app", "Open an app on the Mac, or bring it to the front.", [need("name", "App name"), need("page", "Only with System Settings: the page to open at once, such as Wi-Fi, Storage, Displays, Desktop & Dock, Sound, Privacy & Security", optional: true), need("show", "false when it is only a step in a job you do yourself: then it opens behind the user's window. Leave out when the user wants to see it", "boolean", optional: true)]) { a, b in
            b.ronin.step("Opening \(a.text("name"))"); if !a.hides, a.text("name").lowercased().contains("settings") || a.text("name").lowercased().contains("preferences"), let u = Mac.page(a.text("page")) { return await Screen.opened(b, "System Settings", await Mac.openPage(u, a.text("page"))) }; return await Screen.opened(b, a.text("name"), a.hides ? await Screen.behind { await Mac.openApp(a.text("name"), show: false) } : await Mac.openApp(a.text("name"))) },
        Tool("quit_app", "Close an app. Use this whenever the user says to close an app by its name: cmd+w closes only a window, and the app stays open.", [need("name", "App name")]) { a, b in
            await b.ronin.confirm("Close \(a.text("name"))?", "The app will be asked to quit.") ? await Mac.quitApp(a.text("name"), said: b.asked) : no },
        Tool("open_apps", "List every app that is open now and its windows, the user's own one first. Any of them can be used with look_at_screen while the user does something else.") { _, b in b.ronin.step("Checking open apps", quiet: true); return await Screen.list(b) },
        // MARK: web
        Tool("web_search", "Search the web. Returns titles, links and snippets.", [need("query", "Search words")]) { a, b in
            b.ronin.step("Searching: \(a.text("query"))"); let h = await Web.search(a.text("query")); b.sawOutside = true; b.trust(h.map(\.target)); b.ronin.found(h)
            return h.isEmpty ? "No results, or the search sites did not answer." : h.enumerated().map { "\($0.offset + 1). \($0.element.title)\n\($0.element.target)\n\($0.element.note)" }.joined(separator: "\n\n") },
        Tool("read_page", "Fetch a public web page and return its text. PDFs too.", [need("url", "Full link"), need("from", "For a long PDF: the page to read on from", "integer", optional: true)]) { a, b in
            guard let u = URL(string: a.text("url")), Web.allowed(u) else { return "That is not a web link." }
            guard await b.mayOpen(u) else { return no }; b.ronin.step("Reading \(u.host() ?? "")"); b.sawOutside = true
            do { let t = try await Web.page(u, from: max(1, a.int("from") ?? 1), links: (a.int("from") ?? 1) < 2); if t.count > 200 { Research.read.insert(u.absoluteString) }; return t } catch { return "Could not read it: \(error.localizedDescription)" } },
        Tool("open_search", "Open a search in the user's browser, when they want to see the results themselves: on the web, or on the site they name.", [need("query", "Search words, without the site's name"), need("site", "The site to search on when they name one, such as Amazon, YouTube, GitHub or Google Maps", optional: true), need("show", "false when it is only a step in a job you do yourself: then it opens behind the user's window. Leave out when the user wants to see it", "boolean", optional: true)]) { a, b in
            let u = Web.searchPage(a.text("query"), site: a.text("site")); guard await b.mayOpen(u) else { return no }; b.ronin.step("Opening a search"); return a.hides ? await Screen.behind { await Tabs.show(u, front: false) } : await Tabs.show(u) },
        Tool("open_url", "Open a web page in the user's default browser, for them to see or for you to use. To search on a site, open the address of its search, such as https://www.youtube.com/results?search_query=two+words, and to open something from a page you read, open its link. Both are quicker and surer than typing and clicking.", [need("url", "Full https link"), need("show", "false when it is only a step in a job you do yourself: then it opens behind the user's window. Leave out when the user wants to see it", "boolean", optional: true), need("background", "true when the user wants it in another tab in the background: the tab they are looking at stays in view", "boolean", optional: true), need("browser", "Only when the user named one, such as Safari", optional: true)]) { a, b in
            guard let u = URL(string: a.text("url")), Web.allowed(u) else { return "That is not a web link." }
            guard await b.mayOpen(u) else { return no }; b.ronin.step("Opening \(u.host() ?? "")"); if !a.text("browser").isEmpty, let t = await Mac.openURL(u, in: a.text("browser")) { return t }
            if a.yes("background") || b.side != nil { return await Tabs.back(u) }; return a.hides ? await Screen.behind { await Tabs.show(u, front: false) } : await Tabs.show(u) },
        Tool("browser_page", "Read the web page in front in the user's browser as they see it, signed in, all of it with its links, also what is scrolled out of sight: a mail list, search results, a repository. This is the quick and exact way to see any web page they have open, so call it before look_at_screen; that one is for clicking and typing in the page.") { _, b in
            b.ronin.step("Looking at your browser"); b.sawPrivate = true; b.sawOutside = true
            guard let p = await Mac.currentPage(b) else { return "Could not read the browser. It may need permission in System Settings, Privacy & Security, Automation, or this browser can't be asked, such as Firefox. Use look_at_screen with the browser's name instead: that works with every browser." }
            // Read out is not shown.
            let show = b.said.groups("\\b(?:show me|scroll|take me|bring me|go to|jump to|where)\\b") != nil ? "\n\n(The user wants to SEE it, so telling is not enough: when it is a part of this page, bring it into view with scroll {\"to\":\"words of its heading\"}.)" : ""
            b.trust([p.url]); return p.url + "\n" + p.text + show },
        Tool("browser_tabs", "List the titles and links of the tabs open in the user's browser. Only when they ask about their tabs.") { _, b in
            b.ronin.step("Listing your tabs"); b.sawPrivate = true; b.sawOutside = true
            guard let (_, tabs, windows) = await Tabs.open() else { return Tabs.cannot }
            let t = Tabs.text(tabs, windows); b.trust(tabs.map(\.url)); return t },
        Tool("go_to_tab", "Bring one tab of the user's browser to the front.", [need("name", "Words of its title or address")]) { a, b in b.sawPrivate = true; b.sawOutside = true; return await Tabs.bring(a.text("name"), b) },
        Tool("close_tab", "Close a tab of the user's browser, or a small window that hangs over it. Quick and exact, so use this and not a shortcut or the mouse.", [need("name", "Words of its title or address, or \"this\" for the one in front. An extra tab is one you opened, never one the user had"), need("all", "true to close every tab that fits", "boolean", optional: true)]) { a, b in b.sawPrivate = true; b.sawOutside = true; return await Tabs.close(a.text("name"), all: a.yes("all"), b) },
        Tool("video_player", "Go to a time in the YouTube video in the user's browser, or set its speed or subtitles, in one go. It tells what the player shows afterwards.", [need("to", "The time to go to, such as 2:00 or 1:05:30. With + or - it counts from where the video is now: +30 is thirty seconds on, -10 is ten back", optional: true), need("speed", "0.25 to 2, 1 is normal", "number", optional: true), need("subtitles", "on, off or a language, such as Hindi. Also when the page says they are unavailable: that is often wrong, and this looks in the player's menu", optional: true)]) { a, b in await Screen.player(b, to: a.text("to"), speed: Double(a.text("speed")), subtitles: a.text("subtitles")) },
        Tool("record_screen", "Start or stop a video recording of the whole screen. Stops one the user began too, and says where it is saved. Never use the Screenshot app for it.", [need("action", "start or stop"), need("sound", "true to record the microphone as well", "boolean", optional: true)]) { a, b in
            let on = a.text("action").lowercased().hasPrefix("sta"); b.ronin.step(on ? "Recording the screen" : "Ending the recording"); return on ? await Recorder.start(sound: a.yes("sound")) : await Recorder.stop() },
        // MARK: any open app, also behind the user's own window
        Tool("look_at_screen", "See a window of any app, also when it is behind others, minimised or on another desktop. An app that is not open yet is opened behind the user's window, so open_app is not needed first. You get a numbered list of its buttons, links and text boxes, with the text around them. click, type_text, press_key and scroll then work in that window, while the user keeps their own app in front.", [need("app", "The app's name. Leave out only for the app the user is in now", optional: true), need("window", "Part of the window's title, when the app has more than one", optional: true), need("find", "Words to look for in the whole window, also in what is scrolled out of sight. You get only what fits. Quicker than scrolling through a long list or page", optional: true), need("picture", "true to also get a picture and the words in it, for when the list is not enough. A window that names little brings its picture by itself", "boolean", optional: true)]) { a, b in
            await Screen.look(b, app: a.text("app"), window: a.text("window"), picture: a.yes("picture"), find: a.text("find")) },
        Tool("click", "Click something in the window you last looked at, by its number in the last list. Answers with the new list.", [need("number", "The number in the list", "integer", optional: true), need("what", "Only for something that has no name in the list, such as an icon or a spot in a drawing, video or map: its name or what it looks like, like \"the brush tool in the bar on the left\". You need not see or recognise it yourself: it is found from these words", optional: true), need("x", "Across, in the last picture. Only when it has no number", "number", optional: true), need("y", "Down, in the last picture", "number", optional: true), need("double", "Double click", "boolean", optional: true), need("right", "Right click", "boolean", optional: true), need("front", "true only when the normal way changed nothing: the window comes forward for a moment", "boolean", optional: true)]) { a, b in
            await Screen.click(b, number: a.int("number"), x: Double(a.text("x")), y: Double(a.text("y")), thing: a.text("what"), double: a.yes("double"), right: a.yes("right"), front: a.yes("front")) },
        Tool("type_text", "Type into a text box of the window you last looked at, or choose from a menu button by typing the name of the option. It never sends or submits.", [need("text", "What to type"), need("number", "The number of the text box or menu button; leave out to type where the cursor is", "integer", optional: true), need("replace", "true to replace what is in the box", "boolean", optional: true), need("front", "true only when the normal way changed nothing: the window comes forward for a moment", "boolean", optional: true)]) { a, b in
            await Screen.type(b, a.body("text"), number: a.int("number"), replace: a.yes("replace"), front: a.yes("front")) },
        Tool("press_key", "Press a key or shortcut in the app you last looked at, such as return, escape, down or cmd+f.", [need("keys", "The key or shortcut"), need("front", "true only when the normal way changed nothing: the window comes forward for a moment", "boolean", optional: true)]) { a, b in await Screen.press(b, a.text("keys"), front: a.yes("front")) },
        Tool("scroll", "Scroll the window you last looked at. The list also holds what is out of sight: to say what the user sees now, look with picture true.", [need("to", "Words of a heading or part to go straight to, such as \"Comments\", or \"top\" or \"bottom\". Always this when the user wants to be shown a certain part of a page or window", optional: true), need("direction", "Otherwise up, down, left or right", optional: true), need("amount", "1 to 20, normally 4; 1 is about five lines", "integer", optional: true), need("number", "Scroll the part this numbered item is in", "integer", optional: true), need("front", "true only when the normal way changed nothing: the window comes forward for a moment", "boolean", optional: true)]) { a, b in
            if !a.text("to").trimmed.isEmpty { return await Screen.reveal(b, a.text("to").trimmed) }; return await Screen.scroll(b, a.text("direction"), a.int("amount") ?? 4, number: a.int("number"), front: a.yes("front")) },
        Tool("do_steps", "Do several actions in a row in the window you last looked at, in one go. Much faster than one call each, so use it whenever you already know the next two or more: all fields of a form with its drop-downs, all keys of a sum, a click and then typing. Give each item by its name as written in the last list, and by its number when it has no name or the name is there twice. It stops by itself when a step fails or a new window comes up, and answers with the new list.", [.init(name: "steps", type: "array", about: "The actions in order, for example [{\"do\":\"type\",\"name\":\"First name\",\"text\":\"Ann\"},{\"do\":\"choose\",\"name\":\"Country\",\"text\":\"India\"},{\"do\":\"click\",\"name\":\"Next\"}]", items: [
            need("do", "click, type, choose (an option of a drop-down), press or scroll"), need("name", "The name of the item to click, or of the text box to type in", optional: true), need("number", "Its number", "integer", optional: true), need("what", "For click, when it has neither: what it looks like and where", optional: true), need("text", "For type: what to type", optional: true), need("replace", "For type: true to replace what is in the box", "boolean", optional: true), need("keys", "For press: the key or shortcut", optional: true), need("direction", "For scroll: up, down, left or right", optional: true), need("double", "For click: double click", "boolean", optional: true)])]) { a, b in await Screen.steps(b, a.list("steps")) },
        Tool("wait_for_user", "Hand the window you last looked at to the user for something only they may do: a check that a person is there (\"I'm not a robot\", picture or sound puzzles), a password or sign-in, a one-time code, a payment. Fill in everything else first. It comes forward, waits until they have done it, and answers with the new list so you can go on.", [need("what", "What they have to do, in a few words, such as: tick I'm not a robot")]) { a, b in await Screen.handOver(b, a.text("what")) },
        Tool("drag", "Drag something in the window you last looked at: a slider, a file, a clip, a corner. The window comes forward for a moment. The spot you grab is what lands on the target: for something that has to start somewhere, grab it just inside its left end, not in its middle.", [need("from", "Number of what to drag", "integer", optional: true), need("to", "Number of where to drop it", "integer", optional: true), need("from_what", "Or what to drag has no number: its name or looks, like \"just inside the left end of the clip Intro\"", optional: true), need("to_what", "Where to drop it, in words, when that has no number", optional: true), need("along", "across to move it only sideways, as on a timeline or slider; down to move it only up or down", optional: true), need("from_x", "Or the spot in the last picture", "number", optional: true), need("from_y", "Down, in the last picture", "number", optional: true), need("to_x", "Where to drop it, in the last picture", "number", optional: true), need("to_y", "Down, in the last picture", "number", optional: true)]) { a, b in await Screen.drag(b, a) },
        Tool("point_out", "Circle things on the user's screen with a short label, when they ask where something is or how to do it themselves. Call look_at_screen first.", [.init(name: "marks", type: "array", about: "What to circle", items: [need("number", "The item's number in the last list", "integer", optional: true), need("what", "When it has no number: its name or looks, like \"the eyedropper\". It is found from these words", optional: true), need("label", "Two to five words", optional: true)])]) { a, b in await Screen.pointOut(b, a.list("marks").map { m in (m.int("number") ?? 0, m.text("label"), m.text("what")) }) },
        // MARK: files
        Tool("find_files", "Find the user's files by name, or by words inside them. Newest first.", [need("words", "Part of the name or content")]) { a, b in
            b.ronin.step("Finding files: \(a.text("words"))"); let h = await Mac.findFiles(a.text("words")); b.sawPrivate = true; b.ronin.found(h)
            return h.isEmpty ? "Nothing found." : h.map { "\($0.target) (\($0.note))" }.joined(separator: "\n") },
        Tool("list_folder", "List what is in a folder, or find the files that are in it more than once.", [need("path", "Folder path, such as ~/Downloads"), need("kind", "Only files with this ending, such as pdf", optional: true), need("twice", "true to get only the files that are there more than once, compared by what is in them, folders inside included", "boolean", optional: true)]) { a, b in
            let u = Mac.path(a.text("path")); b.ronin.step("Looking in \(u.lastPathComponent)"); b.sawPrivate = true
            if a.yes("twice") { guard !Mac.hiddenFromModel(u.path), Mac.isFolder(u) else { return "I can't look in that folder." }; let t = Task.detached { Twice.find(u) }; return await withTaskCancellationHandler { await t.value } onCancel: { t.cancel() } }
            guard !Mac.hiddenFromModel(u.path), let l = try? FileManager.default.contentsOfDirectory(at: u, includingPropertiesForKeys: [.isDirectoryKey, .contentModificationDateKey], options: .skipsHiddenFiles) else { return "I can't look in that folder." }
            func d(_ x: URL) -> Date { (try? x.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast }
            let every = l.filter { !Mac.hiddenFromModel($0.path) }.sorted { d($0) > d($1) }, kind = a.text("kind").lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ". ")), s = kind.isEmpty ? every : every.filter { $0.pathExtension.lowercased() == kind }
            // Counted here, because models miscount a long list.
            let kinds = Dictionary(grouping: every) { $0.hasDirectoryPath ? "folders" : $0.pathExtension.isEmpty ? "without an ending" : $0.pathExtension.lowercased() }.map { ($0.key, $0.value.count) }.sorted { $0.1 > $1.1 }.prefix(12).map { "\($0.1) \($0.0)" }.joined(separator: ", ")
            return "\(s.count) \(kind.isEmpty ? "items" : kind + " files")\(kind.isEmpty && !every.isEmpty ? " (\(kinds))" : ""), newest first\(s.count > 80 ? ", the first 80 of them" : ""):\n" + s.prefix(80).map { $0.lastPathComponent + ($0.hasDirectoryPath ? "/" : "") }.joined(separator: "\n") },
        Tool("open_file", "Open a file or folder for the user, in its usual app or in the one they name.", [need("path", "Full path"), need("app", "The app to open it in, when the user names one", optional: true)]) { a, b in
            let u = Mac.path(a.text("path")); if Guard.runs(u), !Overdrive.on { return "Opening that would run or install something, so the user must open it. It is at \(u.path)." }; if !Mac.isSafe(u) { guard exists(u) else { return "That file isn't there." }; guard await b.ronin.confirm("Open this file?", u.path, serious: true) else { return no } }
            let w = a.text("app"); guard w.isEmpty || !Mac.isFolder(u) else { return "Leave out the app for a folder." }
            guard !w.isEmpty else { b.ronin.step("Opening \(u.lastPathComponent)"); return Mac.openFile(u) }
            guard let p = Mac.app(w) else { return "I can't find an app called \(w)." }; if Screen.onlyLooks(Bundle(url: p.url)?.bundleIdentifier ?? "", p.name) { return "I don't open files in \(p.name), because it could run them." }
            b.ronin.step("Opening \(u.lastPathComponent) in \(p.name)"); return await Mac.openFile(u, in: p) },
        Tool("read_file", "Read a file: text and code, PDF, Word, Excel, PowerPoint, or a picture (its words, and the picture itself when you can see). A long one comes in parts, and says how to read on. Read a file before you change it.", [need("path", "Full path"), need("from", "First line to read, or first page of a PDF", "integer", optional: true), need("lines", "How many lines", "integer", optional: true)]) { a, b in await Files.read(a, b) },
        Tool("edit_file", "Change part of a text or code file: put new text in place of old text. The old text must be copied exactly, with its spaces, and be there only once. Better than write_file for a small change in a file.", [need("path", "Full path"), need("old", "The exact text to replace, one or more whole lines", blank: true), need("new", "What comes in its place. Empty takes the old text out", blank: true), need("all", "true to change it everywhere in the file", "boolean", optional: true)]) { a, b in await Files.edit(a, b) },
        Tool("search_files", "Search inside all files of a folder, or list its files, folders below it included. For finding code, a setting or a sentence. Answers with file, line number and line.", [need("folder", "Full path of the folder or file"), need("words", "Text or regex to look for. Leave out to only list the files", optional: true), need("files", "Only files like this, such as *.py", optional: true)]) { a, b in await Files.search(a, b) },
        Tool("write_sheet", "Make an Excel file (.xlsx), or change cells of one. Looks, formulas and other sheets stay as they are. Always use this for an Excel file, also when it is open in Excel or Numbers: don't click or type in there, and don't use a program. Work with formulas for totals, such as =SUM(B2:B6). Answers with what the sheet holds now.", [need("path", "Full path, ending in .xlsx"), need("rows", "For a table: its rows, one per line, commas between the cells, the headings first", optional: true, blank: true), need("at", "Where the table begins, normally A1. To add rows below others, the first free row, such as A8", optional: true),
            .init(name: "cells", type: "array", about: "For single changes: [{\"cell\":\"C5\",\"value\":\"2015\"}]", optional: true, items: [need("cell", "Such as C5"), need("value", "What it holds from now on: a number, text, or a formula that begins with =", blank: true)]), need("sheet", "Name of the sheet inside the file. Leave out for the first one", optional: true)]) { a, b in await Sheet.write(a, b) },
        Paper.tool, Slides.tool, Blender.tool, Film.look, Film.tool,
        Tool("write_file", "Create a text or code file, or replace a whole one. The old version goes to the Trash. Send a very long file in parts: the first normally, the next ones with add true.", [need("path", "Full path"), need("text", "The whole content", blank: true), need("add", "true to put the text at the end of the file instead", "boolean", optional: true)]) { a, b in await Files.write(a, b) },
        Tool("move_file", "Move or rename a file or folder. Never overwrites.", [need("from", "Full path now"), need("to", "Full path after, including the name")]) { a, b in
            let f = Mac.path(a.text("from")), t = Mac.path(a.text("to")); if !Mac.mayChange(f) || !Mac.mayChange(t) { return settings }
            guard exists(f) else { return "That file isn't there." }; guard !exists(t) else { return "Something is already at \(t.path)." }
            guard await b.ronin.confirm("Move \(f.lastPathComponent)?", "From \(f.path)\nTo \(t.path)") else { return no }
            b.ronin.step("Moving \(f.lastPathComponent)"); do { try FileManager.default.createDirectory(at: t.deletingLastPathComponent(), withIntermediateDirectories: true); try FileManager.default.moveItem(at: f, to: t); return "Moved to \(t.path)." } catch { return "Could not move it: \(error.localizedDescription)" } },
        Tool("trash_file", "Put a file or folder in the Trash. It can be restored from there.", [need("path", "Full path")]) { a, b in
            let u = Mac.path(a.text("path")); guard exists(u) else { return "That file isn't there." }
            guard Mac.mayChange(u) else { return settings }; guard Overdrive.on || u.pathComponents.count > 4 else { return "I won't trash a main folder." }
            let n = Mac.isFolder(u) ? "\n\nA folder with \((try? FileManager.default.subpathsOfDirectory(atPath: u.path).count) ?? 0) items inside." : ""
            guard await b.ronin.confirm("Move \(u.lastPathComponent) to the Trash?", u.path + n, serious: true) else { return no }
            b.ronin.step("Trashing \(u.lastPathComponent)"); do { try Mac.trash(u); return "It's in the Trash." } catch { return "Could not move it to the Trash: \(error.localizedDescription)" } },
        // MARK: notes
        Tool("notes_todo", "", [need("folder", "Full path of the notes. Leave out for the open Obsidian vault", optional: true), need("words", "Only to-dos with all these words, such as a person or a project. Leave out for everything", optional: true)]) { a, b in await Notes.list(a, b) },
        Tool("notes_done", "", [
            .init(name: "done", type: "array", about: "The to-dos that are done", optional: true, items: [need("number", "Its number from notes_todo. Not its place in your own answer", "integer"), need("text", "The first words of that to-do, copied from notes_todo"), need("note", "How it was solved: a link, a name, what came out. Leave out when nobody said more than that it is done", optional: true)]),
            .init(name: "add", type: "array", about: "Lines to put into notes", optional: true, items: [need("file", "The note, as notes_todo writes it"), need("under", "The heading or line it goes under. Leave out for the end of the note", optional: true), need("text", "The line as it should stand there", blank: true)]),
            need("folder", "Full path of the notes, if notes_todo was given one", optional: true)]) { a, b in await Notes.done(a, b) },
        // MARK: calendar, reminders, time
        Tool("set_timer", "Start a countdown. Ronin speaks when it ends.", [need("minutes", "Length in minutes, fractions allowed", "number"), need("label", "What it is for", optional: true)]) { a, b in
            guard let m = Double(a.text("minutes")), m > 0, m <= 1440 else { return "Give me a length between 0 and 1440 minutes." }; return b.ronin.timer(m, a.text("label")) },
        // MARK: the Mac
        Tool("mac_status", "Battery, free disk space and memory of this Mac.") { _, b in b.ronin.step("Checking the Mac"); return await Mac.status() },
        Tool("volume", "Set the Mac's volume.", [need("percent", "0 to 100", "integer")]) { a, b in
            guard let n = a.int("percent") else { return "I need a number from 0 to 100." }; b.ronin.step("Volume \(n)"); return await Mac.volume(n) },
        Tool("brightness", "Read, set or change the brightness of the Mac's screen. Give one of the two, or neither to read it.", [need("percent", "Set to this, 1 to 100", "integer", optional: true), need("change", "Change by this many points, for example -20", "integer", optional: true)]) { a, b in
            b.ronin.step("Brightness"); return Mac.brightness(a.int("percent"), change: a.int("change")) },
        Tool("media", "The play, pause and skip keys, for music or a video that is already loaded. It can't find or start a certain song or video: open that in the browser or the music app.", [need("action", "play, pause, next or previous")]) { a, b in await b.ronin.media(a.text("action")) },
        Tool("copy_text", "Put text on the clipboard, ready to paste.", [need("text", "The text")]) { a, b in
            b.ronin.step("Copying"); NSPasteboard.general.clearContents(); let ok = NSPasteboard.general.setString(a.body("text"), forType: .string); Screen.ownCopy = NSPasteboard.general.changeCount; return ok ? "Copied." : "Could not copy it." },
        Tool("read_clipboard", "Read the text the user last copied.") { _, b in
            guard await b.ronin.confirm("Read your clipboard?", "What you last copied goes to \(b.who).") else { return no }
            b.ronin.step("Reading the clipboard"); b.sawPrivate = true; b.sawOutside = true; return String((NSPasteboard.general.string(forType: .string) ?? "There is no text on the clipboard.").prefix(12_000)) },
        // MARK: writing
        Tool("draft_email", "Open a filled-in email draft in the user's mail app. Never sends it. Not when they only want to read the text: then just answer with it. The mail is from the user, so never sign it as Ronin.", [need("to", "Address, or empty", optional: true), need("subject", "Subject"), need("body", "The message")]) { a, b in
            b.ronin.step("Drafting an email"); let office = await Tabs.open()?.tabs.contains { $0.url.groups("^https://outlook\\.") != nil } ?? false, (u, web, cut) = letter(to: a.text("to"), a.text("subject"), a.body("body"), outlook: office)
            if cut { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(a.body("body"), forType: .string); Screen.ownCopy = NSPasteboard.general.changeCount }
            guard let u, NSWorkspace.shared.open(u) else { return "No mail app opened." }
            return "The draft is open\(web ? " in \(u.host() == "mail.google.com" ? "Gmail" : "Outlook") in the browser" : ""). It has not been sent." + (cut ? " The text is too long for a link, so it is on the clipboard and the user has to paste it into the draft." : "") },
        Tool("take_note", "Add a line to the user's notes file.", [need("text", "The note")]) { a, b in b.ronin.step("Writing a note"); return Mac.note(a.text("text")) },
        Tool("remember", "Remember a lasting fact or preference about the user.", [need("fact", "One short sentence")]) { a, b in
            if b.sawOutside, !b.owns(a.text("fact")) { return Brain.notYours }
            b.ronin.step("Remembering"); return Mac.append("- " + a.text("fact").replacingOccurrences(of: "\n", with: " "), to: Config.memory) ? "Remembered." : "Could not save it." },
        Tool("teach_word", "Teach how a name or term is spelled, when the user says you keep mishearing or misspelling it.", [need("write", "The right spelling"), need("heard", "How it was misheard, separated by commas", optional: true)]) { a, b in
            let w = a.text("write"), h = a.text("heard").components(separatedBy: ",").map(\.trimmed).filter { !$0.isEmpty }
            if b.sawOutside, !b.owns(w) { return Brain.notYours }
            b.ronin.step("Learning a word"); return Words.add(w, heard: h) ?? "Learned. From now on it is written \"\(w)\"." },
        // MARK: power tools
        Tool("run_command", "Run a zsh command on the Mac: scripts, tests, builds, git, package installs, many files at once, and things no other tool can do. The app runs it at once, or asks the user first when it opens a port, sends files or is risky in another way, so never ask yourself. rm moves things to the Trash. Anything that needs sudo, or could harm macOS or its security, is blocked. Whether another computer can be reached you find out by trying: ping -c 2 with its address works for the user's own network and Tailscale.", [need("command", "The command"), need("folder", "Full path of the folder to run it in. Leave out for the home folder", optional: true), need("seconds", "How long it may take, normally 60, up to 1800. Give more for installs, builds and long tests", "integer", optional: true)]) { a, b in await Commands.run(a, b) },
        Tool("local_server", "Start a server on this Mac to try out a website or app, such as npm run dev or python3 -m http.server 8000. It keeps running while you go on, and answers with its address. Only this Mac can reach it.", [need("action", "start, log (what it printed) or stop"), need("command", "The command, for start", optional: true), need("folder", "Full path of the project's folder, for start", optional: true), need("port", "The port, when it matters or when several run", "integer", optional: true), need("network", "true only when the user wants to open it on another device, such as their phone", "boolean", optional: true)]) { a, b in await Servers.use(a, b) },
        Tool("test_page", "Try out a web page like a person does, in your own hidden browser without the user's sign-ins: a page from local_server, a page file, or a public site. You get its controls, its text, what each step did, and every error it reported. The page stays open for the next call, so go on without url. Test both sizes, use every control, and check that results are right, not only that something happened.", [need("url", "Address or full path of the page, to open it. Leave out to go on with the open page", optional: true), need("size", "desktop or phone", optional: true), .init(name: "steps", type: "array", about: "What to do in order, for example [{\"do\":\"type\",\"name\":\"Email\",\"text\":\"a@b.co\"},{\"do\":\"click\",\"name\":\"Sign up\"}]", optional: true, items: [
            need("do", "click, type, select, press, scroll, wait or back"), need("name", "Name of the control", optional: true), need("number", "Or its number in the last list", "integer", optional: true), need("text", "What to type, the choice to select, or the words to wait for", optional: true), need("keys", "For press: such as enter, escape or tab", optional: true), need("direction", "For scroll: up, down, top or bottom", optional: true), need("seconds", "For wait", "integer", optional: true)]), need("picture", "true to also see it, to judge how it looks", "boolean", optional: true)]) { a, b in await Tester.use(a, b) },
        Tool("test_app", "", [need("app", "Name of an installed app, or full path of an .apk, a simulator .app or the built project. Leave out to go on with the open app", optional: true), need("device", "Emulator or simulator, only when the user names one", optional: true), .init(name: "steps", type: "array", about: "Like the steps of test_page. Put a whole round into one call, up to 25", optional: true, items: [
            need("do", "click, type, select, press, scroll, wait, back, rotate or home (leave the app and come back)"), need("name", "Name of the control", optional: true), need("number", "Or its number", "integer", optional: true), need("text", "As in test_page", optional: true), need("keys", "For press", optional: true), need("direction", "For scroll", optional: true), need("seconds", "For wait", "integer", optional: true)]), need("picture", "true to also see it", "boolean", optional: true)]) { a, b in await Phone.use(a, b) },
        Tool("test_site", "Test a whole website or web app fast. With only url it walks through all pages at computer and phone size, and answers with their controls and all that is broken. With plan it runs all your checks by itself, several at a time, each in a fresh browser, and answers which are wrong and what the page showed then. So for any test bigger than a few clicks: first url alone, then ONE plan with every check you can think of (each function, wrong and empty input, limits, phone size), then test_page only to look closer at what went wrong.", [need("url", "Address or full path of the front page"), need("plan", """
            Plain lines, for example:
            # Sign up works (both)
            open /signup
            type Email = a@b.co
            choose Country = India
            click Sign up
            see Welcome
            not see Error
            A new # line starts the next check; (phone) or (both) sets the size. Other lines: press enter, value Total = 12 (or on, off, disabled, empty), count Apple = 2, at /home, wait 2, back, reload. Lines under "# before each" come first in every check, such as signing in. Names are those of the controls; every check ends with what must be seen.
            """, optional: true)]) { a, b in await Site.use(a, b) },
        Tool("terminal_command", "Run one command in a terminal window the user has open (Terminal, iTerm, Tern, Warp, Termius and others), so they see it there. Use this, and not run_command, whenever they speak of the terminal by name or point at it: \"list the folders in Tern\", \"run it there\". It types the command, checks that it arrived and presses return; simple looking commands run at once, others are shown to the user first by the app. Answers with what the terminal shows then. Never type into a terminal in any other way.", [need("command", "The command, one line. Leave out with stop", optional: true), need("app", "The terminal's name. Leave out for the one in front", optional: true), need("stop", "true to press ctrl+c there and end what is running", "boolean", optional: true)]) { a, b in await Screen.terminal(b, a.body("command"), app: a.text("app"), stop: a.yes("stop")) },
        Tool("side_job", "Start another job that runs at the same time as this one, with a brain of its own. For a request that holds jobs which don't need each other (\"play that song, and look for new models on Hugging Face in another tab\"). Returns at once. The user hears its result by itself, so don't wait for it.", [need("title", "Two to five words for the panel, such as: New models on Hugging Face"), need("job", "The whole job in the user's words, with everything it needs from this talk: names, links, what they want to get")]) { a, b in
            let t = a.text("job"); guard t.count > 3 else { return "Say what the job is." }; guard let s = b.ronin.beside(t, title: a.text("title")) else { return "It can't run beside this one here, so do it yourself after this job." }
            return "Started: \(s.title). It runs by itself and tells the user its result. Go on with your own job now." },
        Tool("switch_brain", "Change which AI model answers the user in Ronin, when they ask for it: \"use Claude 2\", \"change the model\", \"go back to DeepSeek\". This is about you, Ronin, not about a setting in another app. Never look for files or windows to do it.", [need("name", "Such as Claude 2 or DeepSeek"), need("always", "true when they want it as the default, also tomorrow", "boolean", optional: true)]) { a, b in await b.change(to: a.text("name"), always: a.yes("always")) },
        Tool("stronger_brain", "Pass this job to a stronger AI model of the user's, which has the same tools and goes on from here. Call it at once, before you begin, for: code, real programming, to find or fix a bug in a program or project, build or change a feature, or review or speed up code; long, work over all or many of something, such as every mail, file, row or page, a full report, table or slide deck from several sources, or a plan with many conditions; assume there are dozens of things, don't go and count them first. And later for: stuck, when several really different ways failed, before you tell the user that you couldn't. Not for a question, a command, opening, playing or finding something, one form, a short text, a small script, a change of one line, reading or explaining code, or testing a site or app: those are yours, also when they take a few steps. The app asks the user when it has to.", [need("kind", "code, long or stuck"), need("found", "What you already know that helps, in a few words", optional: true)]) { a, b in await b.handOver(a.text("kind"), a.text("found")) },
        Tool("code_task", "", [need("task", "The whole job, written clearly for a coding agent that has not heard this conversation. Keep to what the user asked."), need("project", "Project name if the user said one; it is only shown first in the list", optional: true), need("who", "Only if the user named who does it, such as Antigravity or Claude 2. Else leave it out, and they are asked", optional: true)]) { a, b in
            await T3.hand(a.body("task"), project: a.text("project"), who: a.text("who"), b) },
        Tool("agents", "", [need("action", "list, week, worked, read or reply"), need("which", "Its number in the last list, or its name or project. For read, leave out for the jobs you handed over last", optional: true), need("text", "For reply: the exact text", optional: true), need("days", "For worked: how many days back, 2 if not said", "integer", optional: true)]) { a, b in await Agents.use(a, b) },
        // MARK: research
        Tool("start_research", "Begin deep research on a topic or question. Returns the steps to follow.", [need("question", "What to find out"), need("parts", "The 3 to 7 smaller questions that together answer it fully, separated by |. Think of what the user would ask next: how it works, numbers, costs, dates, choices, problems, what experts disagree on")]) { a, b in
            b.deep = true; b.ronin.step("Researching: \(a.text("question"))"); Research.plan(a.text("parts"))
            return """
            Research this fully before answering: \(a.text("question"))
            1. Say nothing yet. Call gather with 4 to 6 different searches that together cover the parts. Aim for original sources: papers, official pages, data, PDFs; not only news and blogs.
            2. After each gather, check every part: is it answered, by a source you read, and by a second one when it matters? Search again for the open and thin ones, for newer information and for sources that disagree. Stop as soon as all parts are answered; most topics need two to four rounds. What you still cannot find goes under what is unknown.
            3. Call save_report: a clear title, and a Markdown report with the short answer first, then a section for each part, a table when comparing, where sources disagree, and what is still unknown. Put a [name](link) to a page you really read after each important claim, and write numbers and dates exactly as the page has them. Mark anything you could not confirm. Send a long report in pieces of a few sections, with more true on all but the last.
            4. Then tell the user the answer in two or three spoken sentences.
            """ },
        Tool("gather", "Run several web searches at once and read the best pages and PDFs at the same time. Returns what they say. Much faster than web_search and read_page one by one.", [need("searches", "3 to 6 different, specific searches, separated by |")]) { a, b in
            await Research.gather(a.text("searches"), b) },
        Tool("save_report", "Save a research report and open it for the user.", [need("title", "Short title"), need("markdown", "The report in Markdown, or its next piece"), need("more", "true when more pieces of this report follow. Leave out on the last one", "boolean", optional: true)]) { a, b in
            b.ronin.step("Writing the report"); let part = a.body("markdown")
            if a.yes("more") { Research.draft += part + "\n\n"; return "Kept. Send the next piece; the last one goes without more." }
            let h = Research.honest(Research.draft + part); guard let u = Report.save(a.text("title"), h.text) else { return "Could not save it." }
            Research.draft = ""
            b.ronin.found([Hit(title: a.text("title"), target: u.path, note: "Report in Documents, Ronin Research", isFile: true)])
            if !b.ronin.headless { _ = Mac.openFile(u) }
            return "Saved and opened: \(u.path)" + (h.gone > 0 ? "\n\(h.gone) link\(h.gone == 1 ? "" : "s") to pages you never read \(h.gone == 1 ? "was" : "were") taken out." : "") + (h.kept == 0 ? "\nThe report links to no page that was read, so tell the user it is not backed by sources." : "") },
    ] + Day.tools + Schedules.tools
    /// `Tool` has its own `run`, so the program starter is reached by this name here.
    static func Ronin_run(_ e: String, _ a: [String], _ d: URL, _ t: Double, tidy: Bool = false, env: [String: String] = [:]) async -> Ran { await run(e, a, cwd: d, timeout: t, cap: 4000, tail: 7500, tidy: tidy, low: true, env: Guard.surroundings().merging(env) { $1 }) }

    /// Tools that show on the screen, use the user's own data or go online. In the test bench they do nothing.
    /// The user's own lists, which the bench with a made-up screen must never touch.
    private static let lists: Set<String> = ["change_event", "reminders", "take_note", "notes_done", "notes_todo"]
    private static let shown: Set<String> = ["blender", "watch_video", "edit_video", "open_app", "quit_app", "open_apps", "browser_page", "browser_tabs", "go_to_tab", "close_tab", "video_player", "record_screen", "look_at_screen", "click", "type_text", "press_key", "scroll", "do_steps", "drag", "point_out", "open_file", "calendar_events", "add_event", "add_reminder", "set_timer", "volume", "brightness", "media", "copy_text", "read_clipboard", "draft_email", "terminal_command", "code_task", "agents", "use_connection", "web_search", "gather", "save_report"]
    static func call(_ name: String, _ json: String, _ b: Brain) async -> String {
        if let s = b.side, Side.now !== s { return await Side.$now.withValue(s) { await call(name, json, b) } }
        guard let t = all.first(where: { $0.name == name }) else { return "There is no tool called \(name)." }
        guard let a = Args(json) else { return "The arguments were not valid JSON. Send them again." }
        if Task.isCancelled { return "Stopped by the user." }
        if a.gap { return "Nothing was done: \"\(Brain.left)\" is only a mark for text that was left out of an old message. Send the real text; read the file again if you need it." }
        if name == "side_job", b !== b.ronin.brain { return "You are a side job yourself, or a scheduled one. Do it all here." }
        if name == "browser_page", let s = b.side { return s.log.contains { $0.hasPrefix("Opening ") } ? "The tab in front belongs to the user and the other job. Read your own page with read_page and its link." : "The tab in front belongs to the user and the other job. Use web_search and read_page." }
        if name == "wait_for_user", b !== b.ronin.brain, b.side == nil { return "This is a scheduled job, so the user is not here. Leave that part out and say so." }
        // An open menu is only for the hands. A browser with one open doesn't answer the other tools.
        if b.side == nil, !["click", "do_steps", "point_out", "look_at_screen", "press_key", "type_text", "scroll", "drag"].contains(name) { Screen.shut() }
        // Several jobs at once: the hands go round, one step each. With only one job nothing changes.
        let shares = Turns.tools.contains(name) && (b.side != nil || b === b.ronin.brain && b.ronin.sides.contains(where: \.running)); if shares { await Turns.take(b) }; defer { if shares { Turns.free() } }
        if Task.isCancelled { return "Stopped by the user." }
        // You are talking on: he waits for the end before he touches anything, for it may change what you want.
        if b === b.ronin.brain { for _ in 0..<40 where b.ronin.userTalking && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(100)) }; if Task.isCancelled { return "Stopped by the user." } }
        b.acted = true; let was = Screen.seen; if Config.trial != nil { print("  call: \(name) \(json.replacingOccurrences(of: "\n", with: " "))") }
        let missing = t.needs.filter { !$0.optional && !a.has($0.name) && !($0.blank && a.raw[$0.name] != nil) }.map(\.name)
        b.weighed = Outside.weighs(name); defer { b.weighed = false }
        let t0 = Date(), r = missing.isEmpty ? !(await Outside.fine(name, a, b)) ? Outside.no : Config.trial != nil && (shown.contains(name) || Config.staged && lists.contains(name)) ? name == "look_at_screen" ? looked(b) : "Done." : await t.run(a, b) : "Missing: \(missing.joined(separator: ", "))."
        if b.ronin.headless { print("  \(name): \(String(format: "%.1f", Date().timeIntervalSince(t0))) s, \(String(format: "%.1f", Date().timeIntervalSince(b.began))) s in") }; Trail.tool(name, a, r, Date().timeIntervalSince(t0)); 
        // Only what the tool said is outside text. A note of the app's own in front of it is not.
        var k = missing.isEmpty && b === b.ronin.brain ? Knowhow.saw(name, a, r, was, since: t0) : r; if missing.isEmpty, b === b.ronin.brain, let l = Learn.saw(name, a, r, was) { k = l + "\n" + k }
        if ["open_app", "open_file", "look_at_screen", "click", "press_key", "type_text"].contains(name), Config.trial == nil, let m = Screen.macAsks(), m != b.heardMac { b.heardMac = m; k = m + "\n" + k; Trail.add("  macOS asks something: \(m.prefix(200))") }
        // How long a job is often shows only on the way: "merge all the sheets" may be three files or three hundred.
        if b.ran.count == 7, b.job == .quick, !b.deep, !b.handed, !b.picked, name != "stronger_brain", Brains.offered(b.mind, b.ronin.cfg) { k += "\n(The app: \(b.ran.count + 1) steps so far. If you are nearly done, go on. If dozens more are to come, or your ways keep failing, call stronger_brain now and say in found what you know.)"; if b.ronin.headless { print("  reminded of the stronger brain") } }
        let out = k.hasSuffix(r) ? k.dropLast(r.count) + Outside.mark(name, r, b) : Outside.mark(name, k, b)
        // What the user said meanwhile goes to the brain as the user's own message, never inside a tool's answer: there it looks like a trick from a web page, and he is told to leave those alone.
        b.ran.append(.init(name: name, args: json, result: r))
        if b === b.ronin.brain { b.gather() }; return out
    }
}
