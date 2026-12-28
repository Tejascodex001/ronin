import AppKit
import EventKit

/// The things Ronin can do on the Mac. Each one returns a plain sentence.
enum Mac {
    /// Where the user's Obsidian notes are, the ones in use first. Looked up once, so the instructions stay the same for the whole run and the model server can reuse them.
    static let vaults: [String] = {
        guard let d = try? Data(contentsOf: FileManager.default.homeDirectoryForCurrentUser.appending(path: "Library/Application Support/obsidian/obsidian.json")), let l = ((try? JSONSerialization.jsonObject(with: d)) as? [String: Any])?["vaults"] as? [String: [String: Any]] else { return [] }
        return l.values.sorted { ($0["open"] as? Bool == true ? 1 : 0, $0["ts"] as? Double ?? 0) > ($1["open"] as? Bool == true ? 1 : 0, $1["ts"] as? Double ?? 0) }.compactMap { $0["path"] as? String }.filter { $0.count < 300 && !$0.contains("\n") && FileManager.default.fileExists(atPath: $0) }.prefix(3).map { $0 }
    }()

    // MARK: apps
    nonisolated(unsafe) static var pretend: [String]?   // the test mode puts made-up names here
    /// Every app on this Mac, read fresh each time: that takes a few thousandths of a second, and a new app counts at once.
    static func apps() -> [(name: String, url: URL)] {
        if let pretend { return pretend.map { ($0, URL(filePath: "/Applications/\($0).app")) } }
        let home = NSHomeDirectory(), m = FileManager.default
        var out: [(String, URL)] = [("Finder", URL(filePath: "/System/Library/CoreServices/Finder.app"))]
        func add(_ d: String, deeper: Bool) {
            for f in ((try? m.contentsOfDirectory(atPath: d)) ?? []).sorted() { if f.hasSuffix(".app") { out.append((String(f.dropLast(4)), URL(filePath: d + "/" + f))) } else if deeper, !f.hasPrefix("."), f != "Utilities", !f.contains(".") { add(d + "/" + f, deeper: false) } }
        }
        // Some makers put their apps in a folder of their own.
        for d in ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", home + "/Applications"] { add(d, deeper: d == "/Applications" || d.hasPrefix(home)) }
        return out
    }
    static func key(_ s: String) -> String { String(s.lowercased().unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }) }
    /// The name of your own browser, looked up once, so the instructions stay the same.
    static let browserName = app("browser")?.name
    /// What a said name means. The same words always give the same answer, whatever is open or was used last.
    enum Named { case one(name: String, url: URL), several([(name: String, url: URL)]), none }
    static func named(_ name: String) -> Named {
        // "My browser" is always the one macOS opens links in, whichever that is.
        if name.groups("^(?:the |my |a |default |web |internet |usual )*browser(?: app)?$") != nil, let id = browser(mine: true), let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) { return .one(name: u.deletingPathExtension().lastPathComponent, url: u) }
        let bare = name.replacing(regex: "^(?:the|my) | app(?:lication)?$", with: ""), k = key(bare); guard k.count > 1 else { return .none }
        let nick = ["vscode": "visualstudiocode", "code": "visualstudiocode", "chrome": "googlechrome", "edge": "microsoftedge", "brave": "bravebrowser", "word": "microsoftword", "excel": "microsoftexcel", "powerpoint": "microsoftpowerpoint", "outlook": "microsoftoutlook", "teams": "microsoftteams", "settings": "systemsettings", "systempreferences": "systemsettings", "calender": "calendar", "quicktime": "quicktimeplayer"]
        var seen: Set<String> = []; let all = apps().filter { seen.insert(key($0.name)).inserted }
        // 1. The very name, then its usual short form.
        for w in [k, nick[k]].compactMap({ $0 }) { if let a = all.first(where: { key($0.name) == w }) { return .one(name: a.name, url: a.url) } }
        // "Google" is a website, and no reason to open Google Docs.
        if sites[k] != nil { return .none }
        // 2. A part of it: every said word begins a word of the name. One app: that one. More than one: nobody guesses.
        let said = words(bare), part = all.filter { a in key(a.name).hasPrefix(k) && k.count > 2 || fits(said, words(a.name)) }
        if part.count == 1 { return .one(name: part[0].name, url: part[0].url) }; if part.count > 1 { return .several(part) }
        // 3. Misheard by a letter or two, when only one app is that near.
        guard k.count > 3 else { return .none }
        let far = all.map { ($0, distance(key($0.name), k)) }.filter { $0.1 <= max(1, k.count / 5) }, best = far.map(\.1).min(), near = far.filter { $0.1 == best }.map(\.0)
        return near.isEmpty ? .none : near.count == 1 ? .one(name: near[0].name, url: near[0].url) : .several(near)
    }
    static func app(_ name: String) -> (name: String, url: URL)? { if case .one(let n, let u) = named(name) { return (n, u) }; return nil }
    /// Only the full name of an app and nothing else was said: "WhatsApp."
    static func exact(_ t: String) -> Bool { let k = key(t); return k.count > 3 && t.split(separator: " ").count < 5 && apps().contains { key($0.name) == k } }
    private static func words(_ s: String) -> [String] { s.replacingOccurrences(of: "([a-z])([A-Z])", with: "$1 $2", options: .regularExpression).lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { !$0.isEmpty } }
    private static func fits(_ said: [String], _ name: [String]) -> Bool {
        guard said.joined().count > 1 else { return false }; var i = 0
        for w in said { guard let n = name[i...].firstIndex(where: { $0 == w || w.count > 2 && $0.hasPrefix(w) }) else { return false }; i = n + 1 }; return true
    }
    static func distance(_ a: String, _ b: String) -> Int {
        let a = Array(a), b = Array(b); var r = Array(0...b.count)
        for i in 0..<a.count { var last = r[0]; r[0] = i + 1; for j in 0..<b.count { let t = r[j + 1]; r[j + 1] = min(t + 1, r[j] + 1, last + (a[i] == b[j] ? 0 : 1)); last = t } }
        return r[b.count]
    }
    /// The pages of System Settings with the words people use for them. macOS opens each by its own address, which is sure and takes no clicking.
    private static let pages: [(words: String, id: String)] = [
        ("wi-? ?fi|wireless|wlan", "com.apple.wifi-settings-extension"), ("bluetooth", "com.apple.BluetoothSettings"), ("network|ethernet|internet", "com.apple.Network-Settings.extension"), ("vpn", "com.apple.NetworkExtensionSettingsUI.NESettingsUIExtension"),
        ("battery|power|energy|low power", "com.apple.Battery-Settings.extension"), ("storage|disk space", "com.apple.settings.Storage"), ("(?:software )?updates?", "com.apple.Software-Update-Settings.extension"), ("about(?: this mac)?", "com.apple.SystemProfiler.AboutExtension"),
        ("airdrop(?: and handoff)?|handoff", "com.apple.AirDrop-Handoff-Settings.extension"), ("login items|startup items", "com.apple.LoginItems-Settings.extension"), ("languages?(?: and region)?|region", "com.apple.Localization-Settings.extension"), ("date(?: and time)?|time|time ?zone|clock", "com.apple.Date-Time-Settings.extension"),
        ("sharing", "com.apple.Sharing-Settings.extension"), ("time machine|backups?", "com.apple.Time-Machine-Settings.extension"), ("accessibility", "com.apple.Accessibility-Settings.extension"), ("appearance|dark mode", "com.apple.Appearance-Settings.extension"),
        ("control cent(?:er|re)|menu bar", "com.apple.ControlCenter-Settings.extension"), ("(?:desktop(?: and)? )?dock|desktop|stage manager|hot corners", "com.apple.Desktop-Settings.extension"), ("displays?|screen|monitor|resolution|brightness", "com.apple.Displays-Settings.extension"), ("wallpaper|background|screen ?saver", "com.apple.Wallpaper-Settings.extension"),
        ("siri(?: and apple intelligence)?|apple intelligence", "com.apple.Siri-Settings.extension"), ("spotlight", "com.apple.Spotlight-Settings.extension"), ("notifications?", "com.apple.Notifications-Settings.extension"), ("sounds?|audio|volume", "com.apple.Sound-Settings.extension"),
        ("focus|do not disturb", "com.apple.Focus-Settings.extension"), ("screen time", "com.apple.Screen-Time-Settings.extension"), ("lock screen", "com.apple.Lock-Screen-Settings.extension"), ("privacy(?: and security)?|security", "com.apple.settings.PrivacySecurity.extension"),
        ("touch id(?: and password)?|fingerprint", "com.apple.Touch-ID-Settings.extension"), ("users?(?: and groups)?|accounts?", "com.apple.Users-Groups-Settings.extension"), ("internet accounts", "com.apple.Internet-Accounts-Settings.extension"), ("keyboard|dictation|shortcuts?", "com.apple.Keyboard-Settings.extension"),
        ("mouse", "com.apple.Mouse-Settings.extension"), ("track ?pad", "com.apple.Trackpad-Settings.extension"), ("printers?(?: and scanners?)?|scanners?", "com.apple.Print-Scan-Settings.extension"), ("apple (?:id|account)|icloud", "com.apple.systempreferences.AppleIDSettings")]
    static func page(_ said: String) -> URL? {
        let t = said.lowercased().replacingOccurrences(of: "&", with: "and").replacing(regex: "^(?:the|my) | (?:settings?|preferences|page|pane|options)$", with: "").trimmed
        return pages.first { t.groups("^(?:\($0.words))$") != nil }.flatMap { URL(string: "x-apple.systempreferences:" + $0.id) }
    }
    /// The title of its window is read back: a page this Mac doesn't have, such as the mouse's with no mouse there, leaves the old one standing.
    static func openPage(_ u: URL, _ name: String) async -> String {
        if Config.trial != nil { return "Opening \(name)." }
        func title() -> String? {
            guard let a = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences").first else { return nil }
            var w: AnyObject?, t: AnyObject?; let e = AXUIElementCreateApplication(a.processIdentifier); AXUIElementSetMessagingTimeout(e, 0.5)
            guard AXUIElementCopyAttributeValue(e, "AXFocusedWindow" as CFString, &w) == .success || AXUIElementCopyAttributeValue(e, "AXMainWindow" as CFString, &w) == .success, let w else { return nil }
            AXUIElementCopyAttributeValue(w as! AXUIElement, "AXTitle" as CFString, &t); return (t as? String).flatMap { $0.isEmpty ? nil : $0.components(separatedBy: " – ")[0] }
        }
        let id = String(u.absoluteString.dropFirst("x-apple.systempreferences:".count)), words = pages.first { $0.id == id }?.words ?? "", was = title()
        guard NSWorkspace.shared.open(u) else { return "System Settings didn't open." }; var now: String?
        for _ in 0..<20 {
            try? await Task.sleep(for: .milliseconds(120)); now = title(); guard let n = now else { continue }
            if n.lowercased().replacingOccurrences(of: "\u{2011}", with: "-").replacingOccurrences(of: "&", with: "and").groups("(?:\(words))") != nil { return "The \(n) settings are open." }
        }
        guard let now else { return AXIsProcessTrusted() ? "System Settings is opening." : "System Settings is open at \(name)." }
        return now == was ? "This Mac shows no \(name) page right now, maybe because there is no such device. System Settings still shows \(now)." : "System Settings is open at \(now)."
    }
    static func openApp(_ name: String, show: Bool = true) async -> String {
        let a: (name: String, url: URL)
        switch named(name) { case .one(let n, let u): a = (n, u); case .several(let l): return "Several apps fit \"\(name)\": \(l.map(\.name).joined(separator: ", ")). Nothing was opened. Use the full name, and ask the user if it isn't clear which one."; case .none: return "I can't find an app called \(name)." }
        if pretend != nil || Config.trial != nil { return "Opening \(a.name)." }
        let c = NSWorkspace.OpenConfiguration(); c.activates = show; if Bundle(url: a.url)?.bundleIdentifier == Blender.id { c.arguments = Blender.start }
        // Said out loud, or he later takes an app for one that he opened himself and closes it.
        let up = !running(a.url).isEmpty
        do { _ = try await NSWorkspace.shared.openApplication(at: a.url, configuration: c); return show ? up ? "\(a.name) was open already. It's in front now." : "Opening \(a.name)." : "\(a.name) \(up ? "was open already, " : "is open ")behind the user's window. Look at it with look_at_screen." } catch { return "\(a.name) didn't open: \(error.localizedDescription)" }
    }
    /// The list of running apps can lag behind for one that has only just started, so its id is asked for as well.
    private static func running(_ u: URL) -> [NSRunningApplication] {
        let l = NSWorkspace.shared.runningApplications.filter { $0.bundleURL?.standardizedFileURL == u.standardizedFileURL }
        return (l.isEmpty ? Bundle(url: u)?.bundleIdentifier.map(NSRunningApplication.runningApplications(withBundleIdentifier:)) ?? [] : l).filter { !$0.isTerminated }
    }
    static func quitApp(_ name: String, said: String = "") async -> String {
        guard let a = app(name) else { return "I can't find an app called \(name)." }
        if Config.trial != nil { return "Closed \(a.name)." }
        let l = running(a.url); guard !l.isEmpty else { return "\(a.name) isn't running." }; l.forEach { $0.terminate() }
        for _ in 0..<30 { if running(a.url).isEmpty { return "Closed \(a.name)." }; if Task.isCancelled { return "Stopped by the user." }; try? await Task.sleep(for: .milliseconds(100)) }
        // "Close it, don't save": the user has answered that question already.
        if said.groups("(?i)^(?!.*\\bdid\\b).*\\b(don['’]?t|do not|without|never) (save|saving)\\b") != nil, let r = running(a.url).first, await Screen.letGo(r.processIdentifier) {
            for _ in 0..<20 { if running(a.url).isEmpty { return "Closed \(a.name) without saving, as the user said." }; try? await Task.sleep(for: .milliseconds(100)) }
        }
        return "\(a.name) is still open. It may be asking whether to save something: look at it with look_at_screen and tell the user what it asks. Never pick Delete or Don't Save unless they said so."
    }

    // MARK: web and files
    static let sites = ["youtube": "https://www.youtube.com", "gmail": "https://mail.google.com", "github": "https://github.com", "google": "https://www.google.com", "chatgpt": "https://chatgpt.com", "claude": "https://claude.ai", "instagram": "https://www.instagram.com", "reddit": "https://www.reddit.com", "linkedin": "https://www.linkedin.com", "netflix": "https://www.netflix.com", "twitter": "https://x.com", "x": "https://x.com", "whatsapp": "https://web.whatsapp.com", "spotify": "https://open.spotify.com", "googlecalendar": "https://calendar.google.com", "googledrive": "https://drive.google.com", "amazon": Web.amazon, "wikipedia": "https://en.wikipedia.org", "hackernews": "https://news.ycombinator.com"]
    static func site(_ s: String) -> URL? {
        if let u = sites[key(s)] ?? sites[key(s.lowercased().replacing(regex: "^(?:the|my) | (?:web ?site|web ?page|site|page)$", with: ""))] { return URL(string: u) }
        let t = s.lowercased().replacing(regex: "^(?:the |a )?(?:web ?site|web ?page|site|page) ", with: "").replacingOccurrences(of: " dot ", with: ".").trimmingCharacters(in: CharacterSet(charactersIn: " .!?"))
        guard t.groups("^(https?://)?([a-z0-9-]+\\.)+[a-z]{2,}(:\\d+)?(/\\S*)?$") != nil else { return nil }
        return URL(string: t.hasPrefix("http") ? t : "https://" + t)
    }
    /// Always uses the default browser, whichever that is.
    static func openURL(_ u: URL) -> String {
        guard Web.allowed(u) else { return "I only open http and https links." }
        if Config.trial != nil { print("  opened: \(u.absoluteString)"); return "Opening \(u.host() ?? "the page")." }
        return NSWorkspace.shared.open(u) ? "Opening \(u.host() ?? "the page")." : "The browser didn't open it."
    }
    /// In the browser the user named, when it isn't the usual one.
    @MainActor static func openURL(_ u: URL, in name: String) async -> String? {
        guard Web.allowed(u), let a = app(name), let id = Bundle(url: a.url)?.bundleIdentifier, Screen.isBrowser(id), a.url != NSWorkspace.shared.urlForApplication(toOpen: u) else { return nil }
        if Config.trial != nil { return openURL(u) }
        do { _ = try await NSWorkspace.shared.open([u], withApplicationAt: a.url, configuration: NSWorkspace.OpenConfiguration()); return "Opened \(u.host() ?? "the page") in \(a.name). The browser_ tools and do_steps on pages work in the usual browser only: here use look_at_screen with app \"\(a.name)\", or read_page for its words." } catch { return "\(a.name) didn't open it: \(error.localizedDescription)" }
    }
    /// Opens a page without bringing the browser forward, for a job he does himself.
    static func openBehind(_ u: URL) async -> String {
        if Config.trial != nil { return openURL(u) }
        guard Web.allowed(u) else { return "I only open http and https links." }; let c = NSWorkspace.OpenConfiguration(); c.activates = false
        do { let a = try await NSWorkspace.shared.open(u, configuration: c); return "Opened in \(a.localizedName ?? "the browser"), behind the user's window. Use look_at_screen with that app name." } catch { return "The browser didn't open it." }
    }

    /// Files that hold keys, whatever folder they are in, and words that mark a file or folder as private.
    private static let keyFile = "\\.pem|\\.p12|\\.keychain|\\.key(?![a-z])|id_rsa|id_ed25519|/\\.ssh|/\\.aws|/\\.gnupg|/\\.netrc|/\\.npmrc|\\.env(rc)?(?![a-z])(?!\\.(example|sample|template)$)", privateWord = "credential|secret|password|passwd|token"
    static let code: Set<String> = ["swift", "py", "js", "mjs", "cjs", "jsx", "ts", "tsx", "vue", "svelte", "html", "css", "scss", "go", "rs", "java", "kt", "c", "h", "cpp", "hpp", "cc", "m", "mm", "cs", "rb", "php", "lua", "dart", "scala", "r", "sql", "scad", "ipynb"]
    /// The project a file belongs to: the nearest folder above it, inside home, with a project file in it.
    static func project(_ u: URL) -> URL? {
        var d = isFolder(u) ? u : u.deletingLastPathComponent()
        while d.path.hasPrefix(NSHomeDirectory() + "/") {
            if [".git", "package.json", "pyproject.toml", "requirements.txt", "Cargo.toml", "Package.swift", "go.mod", "pom.xml", "build.gradle", "Gemfile", "composer.json"].contains(where: { FileManager.default.fileExists(atPath: d.path + "/" + $0) }) { return d }
            d = d.deletingLastPathComponent()
        }
        return nil
    }
    /// Hidden files, app bundles and Library folders can change how the Mac starts or behaves, and only the home folder is his to change.
    static func mayChange(_ u: URL) -> Bool { if Overdrive.on { return !Overdrive.vital(u.path) && !Overdrive.inside(u.resolvingSymlinksInPath().path) }; let p = u.resolvingSymlinksInPath().path; return p.hasPrefix(NSHomeDirectory() + "/") && !hiddenFromModel(p) && !odd(String(p.dropFirst(NSHomeDirectory().count + 1))) && !p.contains(".app/") && !p.hasPrefix(NSHomeDirectory() + "/Library/") }
    /// Hidden names, apart from the harmless ones every code project has.
    private static func odd(_ p: String) -> Bool {
        let l = p.components(separatedBy: "/")
        return l[0].hasPrefix(".") || l.contains { $0.hasPrefix(".") && $0.groups("^\\.(gitignore|gitattributes|editorconfig|prettierrc[.a-z]*|prettierignore|eslintrc[.a-z]*|nvmrc|node-version|python-version|dockerignore|stylelintrc[.a-z]*|babelrc|env\\.(example|sample|template)|github)$") == nil }
    }
    /// A real Keynote file, or a name where nothing stands yet. Anything else that ends in .key may be a private key.
    nonisolated static func keynote(_ u: URL) -> Bool {
        let u = u.resolvingSymlinksInPath(), m = FileManager.default; var dir: ObjCBool = false
        guard m.fileExists(atPath: u.path, isDirectory: &dir) else { return (try? m.attributesOfItem(atPath: u.path)) == nil }
        if dir.boolValue { return ["Index.zip", "Index", "index.apxl", "index.apxl.gz"].contains { m.fileExists(atPath: u.path + "/" + $0) } }
        guard let h = try? FileHandle(forReadingFrom: u) else { return false }; defer { try? h.close() }
        guard (try? h.read(upToCount: 4)) == Data([0x50, 0x4B, 3, 4]), let n = try? h.seekToEnd() else { return false }
        try? h.seek(toOffset: n > 2_000_000 ? n - 2_000_000 : 0); guard let end = try? h.readToEnd() else { return false }   // the list of what is inside stands at the end
        return end.range(of: Data("Index/Document.iwa".utf8)) != nil || end.range(of: Data("index.apxl".utf8)) != nil
    }
    /// "token" or "password" in the name of a source file or of a folder in a project (tokenizer.py) says nothing. Anywhere else it does.
    static func hiddenFromModel(_ path: String) -> Bool {
        if Overdrive.on { return false }
        // Keynote's files end in .key, just as private keys do. What stands in the file tells them apart.
        let named = path.lowercased().hasSuffix(".key") && keynote(URL(filePath: path)) ? String(path.dropLast(4)) : path
        if named.groups(keyFile) != nil { return true }; if path.groups(privateWord) == nil { return false }
        let u = URL(filePath: path), folder = isFolder(u), root = project(u)
        guard code.contains(u.pathExtension.lowercased()) || folder && root != nil else { return true }
        let above = (root ?? u).deletingLastPathComponent().path; if above.groups(privateWord) != nil { return true }
        let exact = "^(secret|credential|password|passwd|token)s?$", inner = path.dropFirst(above.count).split(separator: "/").map(String.init)
        return inner.dropLast(folder ? 0 : 1).contains { $0.groups(exact) != nil } || (inner.last as NSString?)?.deletingPathExtension.groups("^(secret|credential|password)s?$") != nil
    }
    static func findFiles(_ words: String) async -> [Hit] {
        let terms = words.components(separatedBy: CharacterSet(charactersIn: "'\"*\\()&|=<> ")).filter { !$0.isEmpty }; guard !terms.isEmpty else { return [] }
        let home = NSHomeDirectory()
        func look(_ q: [String]) async -> [String] {
            (await run("/usr/bin/mdfind", ["-onlyin", home] + q, timeout: 8, cap: 2_000_000)).out.split(separator: "\n").map(String.init)
                .filter { $0.hasPrefix("/") && !$0.contains("/Library/") && !$0.contains("/node_modules/") && !$0.contains("/.") && !$0.contains(".app/") && !hiddenFromModel($0) }
        }
        var found = await look([terms.map { "kMDItemFSName == '*\($0)*'cd" }.joined(separator: " && ")])
        if found.isEmpty { found = await look([terms.map { "kMDItemTextContent == '\($0)*'cd" }.joined(separator: " && ")]) }
        let dated = found.prefix(3000).map { ($0, (try? URL(filePath: $0).resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast) }
        let f = DateFormatter(); f.dateFormat = "d MMM yyyy"
        return dated.sorted { $0.1 > $1.1 }.prefix(8).map { Hit(title: ($0.0 as NSString).lastPathComponent, target: $0.0, note: "\((($0.0 as NSString).deletingLastPathComponent as NSString).abbreviatingWithTildeInPath) · \(f.string(from: $0.1))", isFile: true) }
    }
    static let safe: Set<String> = ["pdf", "txt", "md", "rtf", "doc", "docx", "xls", "xlsx", "csv", "ppt", "pptx", "key", "pages", "numbers", "png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "mp3", "m4a", "wav", "flac", "mp4", "mov", "mkv", "epub", "json"]
    static func path(_ p: String) -> URL { URL(filePath: (p as NSString).expandingTildeInPath).standardizedFileURL.resolvingSymlinksInPath() }
    /// Documents, media and plain folders open straight away. Anything that could run code asks first.
    static func isSafe(_ u: URL) -> Bool {
        var dir: ObjCBool = false; guard FileManager.default.fileExists(atPath: u.path, isDirectory: &dir) else { return false }
        return safe.contains(u.pathExtension.lowercased()) || (dir.boolValue && !NSWorkspace.shared.isFilePackage(atPath: u.path))
    }
    static func openFile(_ u: URL) -> String {
        guard FileManager.default.fileExists(atPath: u.path) else { return "That file isn't there." }
        let who = NSWorkspace.shared.urlForApplication(toOpen: u).map { " in " + $0.deletingPathExtension().lastPathComponent } ?? ""
        return NSWorkspace.shared.open(u) ? "Opening \(u.lastPathComponent)\(who)." : "\(u.lastPathComponent) didn't open."
    }
    static func openFile(_ u: URL, in a: (name: String, url: URL)) async -> String {
        guard FileManager.default.fileExists(atPath: u.path) else { return "That file isn't there." }
        do { _ = try await NSWorkspace.shared.open([u], withApplicationAt: a.url, configuration: .init()); return "\(u.lastPathComponent) is open in \(a.name)." } catch { return "\(a.name) didn't open it: \(error.localizedDescription)" }
    }

    // MARK: the page you're looking at
    static func browserScript(_ id: String) -> String {
        id == "com.apple.Safari"
            ? "tell application id \"\(id)\"\nset t to current tab of front window\nset r to (URL of t) & linefeed & (name of t)\ntry\nset r to r & linefeed & (do JavaScript \"document.body.innerText.slice(0,7000)+'\\\\n\\\\nLinks on this page:\\\\n'+Array.from(document.links).filter(a=>a.innerText.trim().length>14&&a.href.startsWith('http')&&a.href.length<300).slice(0,30).map(a=>a.innerText.trim().slice(0,110)+' -> '+a.href).join('\\\\n')\" in t)\nend try\nreturn r\nend tell"
            : "tell application id \"\(id)\"\nset t to active tab of front window\nset r to (URL of t) & linefeed & (title of t)\ntry\nset r to r & linefeed & (execute t javascript \"document.body.innerText.slice(0,7000)+'\\\\n\\\\nLinks on this page:\\\\n'+Array.from(document.links).filter(a=>a.innerText.trim().length>14&&a.href.startsWith('http')&&a.href.length<300).slice(0,30).map(a=>a.innerText.trim().slice(0,110)+' -> '+a.href).join('\\\\n')\")\nend try\nreturn r\nend tell"
    }
    /// The browser in use: the front one, else the default one, else any that is running.
    /// `mine`: the user's own default browser, running or not. Some other apps take web links too, so a browser is one that says it browses the web.
    /// Whether it is a browser. "Audio" also fits Audio MIDI Setup, but nobody means that by "my audio browser".
    static func surfs(_ u: URL) -> Bool { (Bundle(url: u)?.object(forInfoDictionaryKey: "NSUserActivityTypes") as? [String])?.contains("NSUserActivityTypeBrowsingWeb") == true }
    static func browser(mine: Bool = false) -> String? {
        let probe = URL(string: "https://example.com")!
        let browsers = Set(NSWorkspace.shared.urlsForApplications(toOpen: probe).compactMap { u in Bundle(url: u).flatMap { b in (b.object(forInfoDictionaryKey: "NSUserActivityTypes") as? [String])?.contains("NSUserActivityTypeBrowsingWeb") == true ? b.bundleIdentifier : nil } })
        let main = NSWorkspace.shared.urlForApplication(toOpen: probe).flatMap { Bundle(url: $0)?.bundleIdentifier }
        if mine, let main { return main }
        let up = NSWorkspace.shared.runningApplications.filter { browsers.contains($0.bundleIdentifier ?? "") }
        guard let id = (up.first { $0.isActive } ?? up.first { $0.bundleIdentifier == main } ?? up.first)?.bundleIdentifier, id.groups("^[A-Za-z0-9.-]+$") != nil else { return nil }
        return id
    }
    /// The names of all browsers on this Mac, in small letters.
    static let browserNames: [String] = NSWorkspace.shared.urlsForApplications(toOpen: URL(string: "https://example.com")!).filter { (Bundle(url: $0)?.object(forInfoDictionaryKey: "NSUserActivityTypes") as? [String])?.contains("NSUserActivityTypeBrowsingWeb") == true }.map { $0.deletingPathExtension().lastPathComponent.lowercased() }
    static func currentPage(_ b: Brain) async -> (url: String, text: String)? {
        guard let id = browser() else { return nil }
        let r = await Tabs.tell(id, browserScript(id), 45); guard r.code == 0 else { return nil }
        let parts = r.out.split(separator: "\n", maxSplits: 2, omittingEmptySubsequences: false).map(String.init); guard let u = parts.first, u.hasPrefix("http") else { return nil }
        let title = parts.count > 1 ? parts[1] : "", body = parts.count > 2 ? parts[2].trimmed : ""
        if body.count > 40, body != "missing value" { return (u, title + "\n\n" + body) }
        if let t = await Screen.webPage(b, id, u) { return (u, title + "\n\n" + t) }
        return (u, title + "\n\n(This is what somebody who isn't signed in gets at this address. What the user sees may differ: look_at_screen shows it.)\n" + ((try? await Web.page(URL(string: u)!, links: true)) ?? "(I can see the address and title, but not the text of this page.)"))
    }

    static func isFolder(_ u: URL) -> Bool { var d: ObjCBool = false; return FileManager.default.fileExists(atPath: u.path, isDirectory: &d) && d.boolValue }
    static func status() async -> String {
        async let bat = run("/usr/bin/pmset", ["-g", "batt"]), mem = run("/usr/bin/memory_pressure", ["-Q"])
        let v = try? URL(filePath: "/").resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey, .volumeTotalCapacityKey]), gb = { (n: Int64) in "\(n / 1_000_000_000) GB" }
        let b = (await bat).out.groups("(\\d+)%; ([a-zA-Z ]+)"), m = (await mem).out.groups("free percentage: (\\d+)")
        return "Battery \(b.map { "\($0[1])%, \($0[2])" } ?? "unknown"). Disk: \(gb(v?.volumeAvailableCapacityForImportantUsage ?? 0)) free of \(gb(Int64(v?.volumeTotalCapacity ?? 0))). Memory: \(m?[1] ?? "?")% free of \(ProcessInfo.processInfo.physicalMemory >> 30) GB."
    }

    // MARK: sound
    static func volume(_ n: Int) async -> String { let v = max(0, min(100, n)); if Config.trial == nil { _ = await run("/usr/bin/osascript", ["-e", "set volume output volume \(v) without output muted"]) }; return "Volume \(v)." }
    /// Louder or quieter by so much. Less sound on a silent Mac must not switch the sound on.
    static func volume(by d: Int) async -> String {
        if d < 0, (await run("/usr/bin/osascript", ["-e", "output muted of (get volume settings)"])).out.trimmed == "true" { return "It is muted already." }
        return await volume(await volumeNow() + d)
    }
    static func volumeNow() async -> Int { Int((await run("/usr/bin/osascript", ["-e", "output volume of (get volume settings)"])).out.trimmed) ?? 50 }
    /// The built-in screen's brightness, set to a value or changed by some points. No command and no permission needed.
    static func brightness(_ to: Int?, change: Int?) -> String {
        typealias G = @convention(c) (CGDirectDisplayID, UnsafeMutablePointer<Float>) -> Int32; typealias S = @convention(c) (CGDirectDisplayID, Float) -> Int32
        var ids = [CGDirectDisplayID](repeating: 0, count: 8), n: UInt32 = 0; CGGetOnlineDisplayList(8, &ids, &n)
        guard let h = dlopen("/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices", RTLD_NOW), let g = dlsym(h, "DisplayServicesGetBrightness"), let s = dlsym(h, "DisplayServicesSetBrightness"),
              let d = ids.prefix(Int(n)).first(where: { CGDisplayIsBuiltin($0) != 0 }) else { return "I can only change the brightness of the Mac's own screen, and it isn't on." }
        var now: Float = 0; guard unsafeBitCast(g, to: G.self)(d, &now) == 0 else { return "I couldn't read the brightness." }
        guard to != nil || change != nil else { return "Brightness is at \(Int((now * 100).rounded()))." }
        let v = max(1, min(100, to ?? Int((now * 100).rounded()) + (change ?? 0)))
        return Config.trial != nil || unsafeBitCast(s, to: S.self)(d, Float(v) / 100) == 0 ? "Brightness \(v)." : "I couldn't change the brightness."
    }
    static func mute(_ on: Bool) async -> String { if Config.trial == nil { _ = await run("/usr/bin/osascript", ["-e", "set volume \(on ? "with" : "without") output muted"]) }; return on ? "Muted." : "Sound is back." }
    /// play 0, pause 1, toggle 2, next 4, previous 5: the same commands the keyboard's media keys send, so Hum and others answer.
    static func media(_ c: Int32) -> Bool {
        if Config.trial != nil { return true }
        guard let h = dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_NOW), let s = dlsym(h, "MRMediaRemoteSendCommand") else { return false }
        typealias F = @convention(c) (Int32, CFDictionary?) -> Bool; return unsafeBitCast(s, to: F.self)(c, nil)
    }

    // MARK: calendar, reminders, notes
    static let store = EKEventStore()
    static func events(from: Date, days: Int) async -> [String]? {
        guard await within(60, { try? await store.requestFullAccessToEvents() }) == true else { return nil }
        let end = Calendar.current.date(byAdding: .day, value: max(1, min(31, days)), to: from)!
        let f = DateFormatter(); f.dateFormat = days > 1 ? "EEE d MMM, h:mm a" : "h:mm a"
        return store.events(matching: store.predicateForEvents(withStart: from, end: end, calendars: nil)).sorted { $0.startDate < $1.startDate }.prefix(40).map { ($0.isAllDay ? "All day" : f.string(from: $0.startDate)) + ": " + ($0.title ?? "Untitled") }
    }
    static func remind(_ text: String, at: Date?) async -> String {
        guard await within(60, { try? await store.requestFullAccessToReminders() }) == true else { return "I don't have permission for Reminders yet. Allow it in System Settings, Privacy." }
        guard let list = store.defaultCalendarForNewReminders() else { return "Reminders has no list to add to." }
        let r = EKReminder(eventStore: store); r.title = text; r.calendar = list
        if let at { r.dueDateComponents = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: at); r.addAlarm(EKAlarm(absoluteDate: at)) }
        do { try store.save(r, commit: true) } catch { return "I couldn't save that reminder." }
        let f = DateFormatter(); f.dateFormat = "EEEE d MMMM 'at' h:mm a"; return "Reminder set: \(text)" + (at.map { ", " + f.string(from: $0) } ?? "") + "."
    }
    static func trash(_ u: URL) throws {
        guard let t = Config.trial?.appending(path: "Trash/" + UUID().uuidString) else { return try FileManager.default.trashItem(at: u, resultingItemURL: nil) }
        try FileManager.default.createDirectory(at: t, withIntermediateDirectories: true); try FileManager.default.moveItem(at: u, to: t.appending(path: u.lastPathComponent))
    }
    static func append(_ line: String, to u: URL) -> Bool {
        try? FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
        if !FileManager.default.fileExists(atPath: u.path) { FileManager.default.createFile(atPath: u.path, contents: nil) }
        guard let h = try? FileHandle(forWritingTo: u) else { return false }; defer { try? h.close() }
        return (try? h.seekToEnd()) != nil && (try? h.write(contentsOf: Data((line + "\n").utf8))) != nil
    }
    static func note(_ t: String) -> String {
        let f = DateFormatter(); f.dateFormat = "yyyy-MM-dd HH:mm"
        return append("- \(f.string(from: Date())) \(t.replacingOccurrences(of: "\n", with: " "))", to: (Config.trial ?? URL(filePath: NSHomeDirectory() + "/Documents/Ronin")).appending(path: "Notes.md")) ? "Noted." : "I couldn't write the note."
    }
}
