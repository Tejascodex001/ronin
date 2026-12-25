import Vision
import AppKit
import ApplicationServices
import Carbon.HIToolbox
import ScreenCaptureKit

/// Seeing and using the app in front: reads its window through Accessibility, clicks, types and scrolls.
/// The rules about what needs your Yes are here in code, so no brain can talk its way around them.
@MainActor enum Screen {
    struct Permission { var name: String, ok: Bool, ask: () -> Void }
    static func permissions() -> [Permission] {
        [Permission(name: "Accessibility: click and type", ok: AXIsProcessTrusted()) { AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary) },
         Permission(name: "Screen Recording: see pictures", ok: CGPreflightScreenCaptureAccess()) { CGRequestScreenCaptureAccess() }]
    }

    struct Item: @unchecked Sendable { var el: AXUIElement, role = "", sub = "", label = "", value = "", frame = CGRect.zero; var secure: Bool { sub == "AXSecureTextField" }; var text: Bool { Screen.textRoles.contains(role) } }
    struct Seen: @unchecked Sendable { var pid: pid_t = 0, id = "", app = "", title = "", frame = CGRect.zero, items: [Item] = [], text = "", web = false, scale: CGFloat = 0, area = CGRect.zero }
    static var seen: Seen?
    /// The panels step aside: `true` lets a click through them and gives the keyboard back to the app in front.
    static var aside: ((Bool) -> Void)?
    /// The clipboard as Ronin last filled it, so pasting that needs no question.
    static var ownCopy = -1

    // MARK: where he may not go
    private static let never = "^(local\\.ronin|com\\.apple\\.(terminal|scripteditor2|automator|keychainaccess|passwords|systempreferences|diskutility|installer|migrateassistant|securityagent|loginwindow|coreauth)|com\\.googlecode\\.iterm2|dev\\.warp|com\\.mitchellh\\.ghostty|net\\.kovidgoyal\\.kitty|org\\.alacritty|io\\.alacritty|com\\.github\\.wez|co\\.zeit\\.hyper|org\\.tabby)|1password|bitwarden|dashlane|lastpass|keepass|enpass|nordpass|proton.*pass|t3code|t3tools|t3-code|\\.t3\\."
    private static let coder = "^(com\\.microsoft\\.vscode|com\\.todesktop|com\\.exafunction|dev\\.zed|com\\.jetbrains|com\\.google\\.android\\.studio|com\\.apple\\.dt\\.xcode|com\\.sublimetext|com\\.vscodium|dev\\.kiro|com\\.google\\.antigravity)"
    private static let editor = "^(com\\.apple\\.(textedit|notes|iwork|pages)|com\\.microsoft\\.(word|onenote)|md\\.obsidian|local\\.ronin\\.test)"
    static func refuses(_ id: String, _ name: String) -> Bool { id.isEmpty || id.groups(never) != nil || name.groups("^(terminal|t3 code|iterm|warp|passwords|1password)") != nil }
    /// Buttons that send, spend, delete, publish or agree to something.
    static func serious(_ s: String) -> Bool {
        s.groups("\\b(send|post|publish|reply|submit|pay|payment|buy|order|book|checkout|purchase|subscribe|unsubscribe|donate|transfer|withdraw|confirm|delete|remove|erase|trash|bin|discard|empty|clear|reset|share|invite|call|dial|install|uninstall|update|upgrade|accept|agree|allow|approve|authori[sz]e|grant|merge|deploy|run|execute|log ?out|sign ?out|log ?in|sign ?in|sign ?up|register|block|report|archive|cancel (order|subscription|booking)|restart|shut ?down|quit|save|replace|overwrite|upload|follow|unfollow|like|comment|join|leave|connect|disconnect|move to|turn (on|off)|enable|disable|yes|ok|continue|proceed|place|bid|rent|tweet|retweet|repost)\\b") != nil
    }

    // MARK: reading the window
    nonisolated static let textRoles: Set<String> = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"]
    nonisolated private static let useful: [String: String] = ["AXButton": "button", "AXLink": "link", "AXTextField": "text box", "AXTextArea": "text box", "AXSearchField": "text box", "AXComboBox": "text box", "AXCheckBox": "checkbox", "AXRadioButton": "option", "AXPopUpButton": "menu button", "AXMenuButton": "menu button", "AXMenuItem": "menu item", "AXMenuBarItem": "menu", "AXSlider": "slider", "AXDisclosureTriangle": "arrow", "AXIncrementor": "stepper", "AXRow": "row", "AXTab": "tab"]
    nonisolated static func get(_ e: AXUIElement, _ a: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? v : nil }
    nonisolated static func el(_ v: CFTypeRef?) -> AXUIElement? { v.flatMap { CFGetTypeID($0) == AXUIElementGetTypeID() ? ($0 as! AXUIElement) : nil } }
    nonisolated private static let wanted = ["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPlaceholderValue", "AXPosition", "AXSize", "AXEnabled", "AXChildren", "AXHelp", "AXSelected"]
    /// One element, read in a single round trip.
    nonisolated static func read(_ e: AXUIElement) -> (item: Item, kids: [AXUIElement], enabled: Bool, on: Bool, named: Bool)? {
        var out: CFArray?; guard AXUIElementCopyMultipleAttributeValues(e, wanted as CFArray, [], &out) == .success, let v = out as? [AnyObject], v.count == wanted.count else { return nil }
        func s(_ i: Int) -> String { ((v[i] as? String) ?? (v[i] as? NSNumber)?.stringValue ?? "").replacing(regex: "\\s+", with: " ").trimmed }
        var p = CGPoint.zero, z = CGSize.zero
        if CFGetTypeID(v[6]) == AXValueGetTypeID() { AXValueGetValue(v[6] as! AXValue, .cgPoint, &p) }; if CFGetTypeID(v[7]) == AXValueGetTypeID() { AXValueGetValue(v[7] as! AXValue, .cgSize, &z) }
        var i = Item(el: e, role: s(0), sub: s(1), frame: CGRect(origin: p, size: z)); let name = [s(2), s(3), s(5), s(10)].first { !$0.isEmpty } ?? ""
        i.label = String(name.prefix(120)); i.value = i.secure ? "" : s(4)
        return (i, (v[9] as? [AXUIElement]) ?? [], (v[8] as? Bool) ?? true, (v[11] as? Bool) ?? false, !name.isEmpty)
    }
    nonisolated private static func inner(_ e: AXUIElement, _ depth: Int = 0) -> String {
        guard depth < 5, let r = read(e) else { return "" }; if r.item.role == "AXStaticText" { return r.item.value.isEmpty ? r.item.label : r.item.value }; if depth > 0, r.named { return r.item.label }
        return r.kids.prefix(8).map { inner($0, depth + 1) }.filter { !$0.isEmpty }.prefix(4).joined(separator: " ")
    }
    nonisolated static func actions(_ e: AXUIElement) -> [String] { var a: CFArray?; return AXUIElementCopyActionNames(e, &a) == .success ? (a as? [String]) ?? [] : [] }

    nonisolated private static func walk(_ pid: pid_t, _ id: String, _ name: String) -> Seen {
        let app = AXUIElementCreateApplication(pid); AXUIElementSetMessagingTimeout(app, 0.8); var s = Seen(pid: pid, id: id, app: name), lines: [String] = [], size = 0, nodes = 0; let end = Date() + 3
        guard let w = el(get(app, "AXFocusedWindow")) ?? el(get(app, "AXMainWindow")) ?? (get(app, "AXWindows") as? [AXUIElement])?.first, let top = read(w) else { return s }
        s.title = top.item.label; s.frame = top.item.frame; let focus = el(get(app, "AXFocusedUIElement")), all = CGDisplayBounds(CGMainDisplayID()).union(top.item.frame)
        func add(_ l: String) { if lines.last != l { lines.append(l); size += l.count } }
        func go(_ e: AXUIElement, _ clip: CGRect, _ depth: Int, _ inRow: Bool) {
            nodes += 1; guard nodes < 5000, depth < 60, s.items.count < 170, size < 9000, Date() < end, let r = read(e) else { return }
            var i = r.item, clip = clip, row = inRow; if i.role == "AXMenu" { clip = all }; if i.role == "AXWebArea" { s.web = true }
            let real = i.frame.width > 1 && i.frame.height > 1, seen = i.frame.intersection(clip)
            if real, seen.isNull || seen.width < 2 || seen.height < 2 { return }
            var kind = useful[i.role]
            if kind == nil, r.named, ["AXImage", "AXGroup", "AXCell"].contains(i.role), actions(e).contains("AXPress") { kind = "button" }
            if i.sub == "AXTabButton" { kind = "tab" }; if i.sub == "AXSwitch" { kind = "switch" }
            if let kind, real, r.enabled, !(inRow && i.role == "AXTextField" && i.value == s.items.last?.label) {
                if i.label.isEmpty, !textRoles.contains(i.role) { i.label = String((i.role == "AXPopUpButton" ? i.value : inner(e)).prefix(120)) }
                i.frame = seen; s.items.append(i); var l = "[\(s.items.count)] \(i.secure ? "password box" : kind)" + (i.label.isEmpty ? "" : " \"\(i.label)\"")
                if textRoles.contains(i.role), !i.secure { l += i.value.isEmpty ? " (empty)" : ": \(i.value.prefix(300))" }
                if ["checkbox", "option", "switch"].contains(kind), !i.value.isEmpty { l += i.value == "0" ? " (off)" : " (on)" } else if r.on { l += " (selected)" }
                if let focus, CFEqual(focus, e) { l += " (typing goes here)" }; add(l)
                if textRoles.contains(i.role) || ["button", "link", "tab", "menu"].contains(kind) { for k in r.kids { if let m = read(k), m.item.role == "AXMenu", m.item.frame.height > 1 { go(k, all, depth + 1, false) } }; return }
                if kind == "row" { row = true }
            } else if i.role == "AXStaticText" || i.role == "AXHeading" { let t = i.value.isEmpty ? i.label : i.value; if !t.isEmpty, !(inRow && s.items.last?.label.contains(t.prefix(60)) == true) { add(String(t.prefix(400))) }; if i.role == "AXStaticText" { return } }
            else if i.role == "AXImage", r.named { add("(picture: \(i.label.prefix(80)))") }
            if i.role == "AXScrollArea" || i.role == "AXWebArea", real, seen.width * seen.height > s.area.width * s.area.height { s.area = seen }
            if i.role == "AXScrollArea", real { clip = clip.intersection(i.frame) }
            for k in r.kids { go(k, clip, depth + 1, row) }
        }
        go(w, s.frame, 0, false)
        // The menu bar, and the menu that is open in it. The Apple menu is left out.
        if let bar = el(get(app, "AXMenuBar")), let b = read(bar) {
            var names: [String] = []
            for k in b.kids.dropFirst() { guard let m = read(k), !m.item.label.isEmpty else { continue }; s.items.append(m.item); names.append("[\(s.items.count)] \(m.item.label)"); if m.on { for x in m.kids { size = min(size, 6000); go(x, all, 1, false) } } }
            if !names.isEmpty { lines.append("Menu bar: " + names.joined(separator: ", ")) }
        }
        s.text = lines.joined(separator: "\n"); return s
    }
    nonisolated private static func off<T: Sendable>(_ f: @escaping @Sendable () -> T) async -> T { await withCheckedContinuation { c in DispatchQueue.global(qos: .userInitiated).async { c.resume(returning: f()) } } }

    // MARK: the gate: which app, and has the user agreed
    private static func front(_ b: Brain) async -> (NSRunningApplication?, String) {
        guard AXIsProcessTrusted() else { if !b.ronin.headless { permissions()[0].ask() }; return (nil, "I need permission first. Tell the user to allow Ronin in System Settings, Privacy & Security, Accessibility.") }
        guard let a = NSWorkspace.shared.frontmostApplication, let id = a.bundleIdentifier else { return (nil, "I can't tell which app is in front.") }
        let n = a.localizedName ?? id
        if id == "com.apple.loginwindow" { return (nil, "The Mac is locked, so I can't use the screen.") }
        if id == Bundle.main.bundleIdentifier { return (nil, "Only my own window is in front. Open the app you mean first.") }
        if refuses(id, n) { return (nil, "\(n) is off limits for clicking and reading. \(n.lowercased().contains("t3") ? "Use code_task for coding work." : "Tell the user to do that part.")") }
        if !b.allowed.contains(id) {
            guard await b.ronin.confirm("Let me see and use \(n)?", "What is on its window goes to \(b.who). I'll still ask before I send, buy or delete anything.") else { return (nil, Tools.no) }
            b.allowed.insert(id); start = Date() + 1.2
        }
        return (a, "")
    }
    /// Reads the front window again. Turns on page reading in browsers that keep it off until asked.
    @discardableResult static func refresh(_ a: NSRunningApplication) async -> Seen {
        let pid = a.processIdentifier, id = a.bundleIdentifier ?? "", n = a.localizedName ?? id; var s = await off { walk(pid, id, n) }
        if s.items.filter({ $0.role != "AXMenuBarItem" }).count < 6 || (isBrowser(id) && !s.web) {
            let app = AXUIElementCreateApplication(pid)
            for k in ["AXManualAccessibility", "AXEnhancedUserInterface"] where !s.web && AXUIElementSetAttributeValue(app, k as CFString, kCFBooleanTrue) == .success { try? await Task.sleep(for: .milliseconds(900)); s = await off { walk(pid, id, n) } }
        }
        seen = s; return s
    }
    private static func isBrowser(_ id: String) -> Bool { browsers.contains(id.lowercased()) }
    private static let browsers = Set(NSWorkspace.shared.urlsForApplications(toOpen: URL(string: "https://example.com")!).compactMap { Bundle(url: $0)?.bundleIdentifier?.lowercased() })
    private static func said(_ s: Seen) -> String { "In front: \(s.app)" + (s.title.isEmpty ? "" : ", window \"\(s.title)\"") + "\n" + (s.text.isEmpty ? "This app shows nothing to Accessibility." : s.text) }

    static func look(_ b: Brain, picture: Bool) async -> String {
        let (a, no) = await front(b); guard let a else { return no }; b.ronin.step("Looking at \(a.localizedName ?? "the app")", quiet: true)
        b.sawPrivate = true; b.sawOutside = true; b.limit = max(b.limit, 45); await refresh(a); var t = said(seen!)
        if picture { if !b.sees { t += "\n(You can't see pictures, so go by this list.)" } else if let p = await shot() { b.picture = p.0; let w = await words(p.3); if !w.isEmpty { t += "\nWords found in the picture, which click takes by number too:\n" + w }; if b.aims { t += "\nThe picture of this window is \(p.1) by \(p.2). click also takes x and y in that picture." } } else { t += "\n(No picture: Screen Recording isn't allowed yet for Ronin in System Settings, Privacy & Security.)" } }
        return t
    }
    /// A picture of the front window only.
    private static func shot() async -> (Data, Int, Int, CGImage)? {
        guard CGPreflightScreenCaptureAccess() else { CGRequestScreenCaptureAccess(); return nil }; guard let s = seen else { return nil }
        guard let c = try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true),
              let w = c.windows.filter({ $0.owningApplication?.processID == s.pid && (0..<20).contains($0.windowLayer) }).min(by: { gap($0.frame, s.frame) < gap($1.frame, s.frame) }), w.frame.width > 10 else { return nil }
        let k = min(1, 1100 / w.frame.width), f = SCStreamConfiguration(); f.width = Int(w.frame.width * k); f.height = Int(w.frame.height * k); f.showsCursor = false; f.ignoreShadowsSingleWindow = true
        guard let i = try? await SCScreenshotManager.captureImage(contentFilter: SCContentFilter(desktopIndependentWindow: w), configuration: f), let d = NSBitmapImageRep(cgImage: i).representation(using: .jpeg, properties: [.compressionFactor: 0.7]) else { return nil }
        seen?.scale = k; seen?.frame = w.frame; return (d, f.width, f.height, i)
    }
    /// Text the Mac itself reads in the picture, for windows that name nothing. Only what the list does not have yet.
    private static func words(_ i: CGImage) async -> String {
        guard let s = seen, s.scale > 0 else { return "" }; let box = s.frame, old = s.items.map(\.frame)
        let got: [(String, CGRect)] = await off {
            let q = VNRecognizeTextRequest(); q.recognitionLevel = .accurate; q.usesLanguageCorrection = false; try? VNImageRequestHandler(cgImage: i).perform([q])
            return (q.results ?? []).compactMap { o in guard let c = o.topCandidates(1).first, c.confidence > 0.4 else { return nil }; let b = o.boundingBox
                return (String(c.string.prefix(80)), CGRect(x: box.minX + b.minX * box.width, y: box.minY + (1 - b.maxY) * box.height, width: b.width * box.width, height: b.height * box.height)) }
        }
        var l: [String] = []
        for (t, r) in got where l.count < 80 && !old.contains(where: { $0.contains(CGPoint(x: r.midX, y: r.midY)) && $0.height < 80 }) {
            seen!.items.append(Item(el: AXUIElementCreateApplication(s.pid), role: "word", sub: "", label: t, frame: r)); l.append("[\(seen!.items.count)] \"\(t)\"")
        }
        return l.joined(separator: "\n")
    }
    private static func gap(_ a: CGRect, _ b: CGRect) -> CGFloat { abs(a.minX - b.minX) + abs(a.minY - b.minY) + abs(a.width - b.width) + abs(a.height - b.height) }

    // MARK: before and after each action
    /// Nil when the same app he last looked at is still in front and he may act now.
    private static func ready(_ b: Brain) async -> String? {
        let (a, no) = await front(b); guard let a else { return no }
        for _ in 0..<100 where b.ronin.userTalking && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(150)) }   // you are talking: hands still
        if Task.isCancelled { return "Stopped by the user." }
        guard let s = seen, s.pid == a.processIdentifier else { b.sawPrivate = true; b.sawOutside = true; b.limit = max(b.limit, 45); return "Nothing was done: the app in front changed. This is there now.\n" + said(await refresh(a)) }
        return nil
    }
    private static func after(_ did: String, _ b: Brain) async -> String {
        acted = Date(); try? await Task.sleep(for: .milliseconds(550)); if Task.isCancelled { return "Stopped by the user." }
        guard let a = NSWorkspace.shared.frontmostApplication else { return did }
        if a.processIdentifier != seen?.pid { return did + " Another app is in front now: \(a.localizedName ?? "unknown"). Look at the screen before going on." }
        return did + "\n" + said(await refresh(a))
    }
    /// After a question the window may have changed, so an action only goes ahead on the very same thing.
    private static func same(_ i: Item) -> Bool { guard NSWorkspace.shared.frontmostApplication?.processIdentifier == seen?.pid, let n = read(i.el) else { return false }; return n.item.role == i.role && (!n.named || n.item.label == i.label) }
    private static let moved = "Nothing was done: the screen changed meanwhile. Look again."
    private static func ask(_ b: Brain, _ t: String, _ d: String) async -> Bool { let ok = await b.ronin.confirm(t, d, serious: true); start = Date() + 1.2; return ok }

    // MARK: click
    static func click(_ b: Brain, number: Int?, x: Double?, y: Double?, double: Bool, right: Bool, mouse: Bool) async -> String {
        if let n = await ready(b) { return n }; guard let s = seen else { return moved }; var item: Item?, at: CGPoint?
        if let number { guard number > 0, number <= s.items.count else { return "There is no [\(number)]. Look at the screen again." }; item = s.items[number - 1] }
        else if let x, let y { guard b.aims else { return "You can't aim in a picture well enough. Use a number; a picture also gives numbers for the words in it. If what you need has no number, tell the user which button to press." }; guard s.scale > 0 else { return "Take a picture with look_at_screen first, or use a number." }
            let p = CGPoint(x: s.frame.minX + x / s.scale, y: s.frame.minY + y / s.scale); guard s.frame.contains(p) else { return "That is outside the window." }; at = p
            var h: AXUIElement?; if AXUIElementCopyElementAtPosition(AXUIElementCreateApplication(s.pid), Float(p.x), Float(p.y), &h) == .success, let h, let r = read(h) { item = r.item; if useful[r.item.role] == nil, !r.named || r.item.role == "AXWindow" || !actions(h).contains("AXPress") { item = nil } else if !r.named { item!.label = inner(h) } }
        } else { return "Give the number of what to click, or x and y in the picture." }
        if let w = item, w.role == "word" { at = CGPoint(x: w.frame.midX, y: w.frame.midY) }
        if item?.secure == true { return "That is a password box. The user must fill it in." }
        let l = item?.label ?? "", what = l.isEmpty ? (item?.text == true ? "the text box" : "") : "\"\(l)\""; let kind = item.flatMap { useful[$0.role] }
        let risky = serious(l) || what.isEmpty || (at != nil && kind == nil && item?.role != "word") || s.id.groups(coder) != nil || (double && s.id == "com.apple.finder")
        let p = at ?? CGPoint(x: item!.frame.midX, y: item!.frame.midY)
        if risky, !(item?.role == "AXMenuBarItem") { Ring.shared.show(p, hold: true); defer { Ring.shared.hide() }; guard await ask(b, "Click \(what.isEmpty ? "here" : what) in \(s.app)?", what.isEmpty ? "I can't read what this button is called. The blue ring shows it." : s.title) else { return Tools.no }; if let item, item.role == "word" ? NSWorkspace.shared.frontmostApplication?.processIdentifier != s.pid : !same(item) { return moved } }
        if Task.isCancelled { return "Stopped by the user." }
        b.ronin.step("Clicking \(what.isEmpty ? "the screen" : what)", quiet: true); Ring.shared.show(p); watch(b.ronin)
        if let item, at == nil, !double, !right, !mouse, !item.text, item.role != "AXRow" {
            let e = item.el; AXUIElementSetMessagingTimeout(e, 1.5)
            let r = await off { actions(e).contains("AXPress") ? AXUIElementPerformAction(e, "AXPress" as CFString) : .actionUnsupported }
            // An opened menu holds up the answer, which is fine.
            if r == .success || r == .cannotComplete { return await after("Clicked \(what).", b) }
        }
        if let item, item.text, at == nil, AXUIElementSetAttributeValue(item.el, "AXFocused" as CFString, kCFBooleanTrue) == .success, (get(item.el, "AXFocused") as? Bool) == true { return await after("The cursor is in \(what).", b) }
        if let no = await point(p, s.pid, { q in for n in 1...(double ? 2 : 1) { for down in [true, false] { let e = CGEvent(mouseEventSource: source, mouseType: right ? (down ? .rightMouseDown : .rightMouseUp) : (down ? .leftMouseDown : .leftMouseUp), mouseCursorPosition: q, mouseButton: right ? .right : .left)
            e?.setIntegerValueField(.mouseEventClickState, value: Int64(n)); post(e) } } }) { return no }
        return await after("Clicked \(what.isEmpty ? "there" : what).", b)
    }
    private static let source = CGEventSource(stateID: .privateState)
    private static let mine: Int64 = 0x524F4E
    private static func post(_ e: CGEvent?) { e?.setIntegerValueField(.eventSourceUserData, value: mine); e?.post(tap: .cghidEventTap) }
    /// Puts the pointer on `p` for a moment, only when the app he looked at is what is really there.
    private static func point(_ p: CGPoint, _ pid: pid_t, _ act: (CGPoint) -> Void) async -> String? {
        aside?(true); defer { aside?(false) }; try? await Task.sleep(for: .milliseconds(40))
        guard top(p) == pid else { return "Nothing was done: another window is on top at that spot." }
        if Task.isCancelled { return "Stopped by the user." }
        let back = CGEvent(source: nil)?.location; post(CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left)); try? await Task.sleep(for: .milliseconds(60))
        act(p); try? await Task.sleep(for: .milliseconds(120)); if let back { CGWarpMouseCursorPosition(back) }; return nil
    }
    private static func top(_ p: CGPoint) -> pid_t? {
        let whole = CGDisplayBounds(CGMainDisplayID())
        for w in CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? [] {
            guard let q = w[kCGWindowOwnerPID as String] as? pid_t, q != getpid(), (w[kCGWindowAlpha as String] as? Double ?? 1) > 0.05, let d = w[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: d), r.contains(p) else { continue }
            // The Dock and the window server keep clear sheets over the whole screen.
            if (w[kCGWindowLayer as String] as? Int ?? 0) > 0, r.width >= whole.width, r.height >= whole.height * 0.9 { continue }
            return q
        }
        return nil
    }

    // MARK: type and keys
    private static func focused(_ pid: pid_t) -> Item? { el(get(AXUIElementCreateApplication(pid), "AXFocusedUIElement")).flatMap { read($0)?.item } }
    private static func key(_ code: Int, _ f: CGEventFlags = [], _ pid: pid_t, _ s: String? = nil) {
        for down in [true, false] { guard let e = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(code), keyDown: down) else { continue }; e.flags = f; if let s { let u = Array(s.utf16); e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u) }; e.setIntegerValueField(.eventSourceUserData, value: mine); e.postToPid(pid) }
    }
    static func type(_ b: Brain, _ text: String, number: Int?, replace: Bool) async -> String {
        if let n = await ready(b) { return n }; guard let s = seen else { return moved }
        if s.id.groups(coder) != nil { guard await ask(b, "Type this in \(s.app)?", text) else { return Tools.no } }
        aside?(true); defer { aside?(false) }
        if let number {
            guard number > 0, number <= s.items.count, s.items[number - 1].text else { return "[\(number)] is not a text box." }; let i = s.items[number - 1]; if i.secure { return "That is a password box. The user must fill it in." }
            if !same(i) { return moved }; watch(b.ronin); Ring.shared.show(CGPoint(x: i.frame.midX, y: i.frame.midY))
            AXUIElementSetAttributeValue(i.el, "AXFocused" as CFString, kCFBooleanTrue); try? await Task.sleep(for: .milliseconds(120))
            if (get(i.el, "AXFocused") as? Bool) != true, let no = await point(CGPoint(x: i.frame.midX, y: i.frame.midY), s.pid, { q in for t in [CGEventType.leftMouseDown, .leftMouseUp] { post(CGEvent(mouseEventSource: source, mouseType: t, mouseCursorPosition: q, mouseButton: .left)) } }) { return no }
            try? await Task.sleep(for: .milliseconds(150))
        }
        guard let f = focused(s.pid), f.text else { return "Nothing was typed: no text box has the cursor. Click one first." }
        if f.secure || IsSecureEventInputEnabled() { return "Nothing was typed: that is a password box, or one is open. The user must do that part." }
        b.ronin.step("Typing in \(s.app)", quiet: true); watch(b.ronin); if replace { key(kVK_ANSI_A, .maskCommand, s.pid); try? await Task.sleep(for: .milliseconds(80)) }
        let plain = s.id.groups(editor) != nil, one = f.role != "AXTextArea"
        for (n, line) in text.replacingOccurrences(of: "\r", with: "").components(separatedBy: "\n").enumerated() {
            // In most apps Return sends, so a new line is Shift+Return there.
            if n > 0 { one ? key(kVK_Space, [], s.pid, " ") : key(kVK_Return, plain ? [] : .maskShift, s.pid); try? await Task.sleep(for: .milliseconds(15)) }
            var part = ""; for c in line { if part.utf16.count + c.utf16.count > 18 { if let no = still(b, s.pid) { return no }; key(0, [], s.pid, part); part = ""; try? await Task.sleep(for: .milliseconds(12)) }; part.append(c) }
            if !part.isEmpty { if let no = still(b, s.pid) { return no }; key(0, [], s.pid, part); try? await Task.sleep(for: .milliseconds(12)) }
        }
        return await after("Typed it. Nothing was sent.", b)
    }
    /// Checked between keystrokes: a cut-off, another app or a password box ends the typing.
    private static func still(_ b: Brain, _ pid: pid_t) -> String? {
        if Task.isCancelled { return "Stopped by the user." }
        return NSWorkspace.shared.frontmostApplication?.processIdentifier == pid && !IsSecureEventInputEnabled() ? nil : "I stopped typing: another app or a password box came up."
    }
    private static let codes: [String: Int] = ["return": kVK_Return, "enter": kVK_Return, "escape": kVK_Escape, "esc": kVK_Escape, "tab": kVK_Tab, "space": kVK_Space, "delete": kVK_Delete, "backspace": kVK_Delete, "up": kVK_UpArrow, "down": kVK_DownArrow, "left": kVK_LeftArrow, "right": kVK_RightArrow, "pageup": kVK_PageUp, "pagedown": kVK_PageDown, "home": kVK_Home, "end": kVK_End,
        "a": kVK_ANSI_A, "b": kVK_ANSI_B, "c": kVK_ANSI_C, "d": kVK_ANSI_D, "e": kVK_ANSI_E, "f": kVK_ANSI_F, "g": kVK_ANSI_G, "h": kVK_ANSI_H, "i": kVK_ANSI_I, "j": kVK_ANSI_J, "k": kVK_ANSI_K, "l": kVK_ANSI_L, "m": kVK_ANSI_M, "n": kVK_ANSI_N, "o": kVK_ANSI_O, "p": kVK_ANSI_P, "q": kVK_ANSI_Q, "r": kVK_ANSI_R, "s": kVK_ANSI_S, "t": kVK_ANSI_T, "u": kVK_ANSI_U, "v": kVK_ANSI_V, "w": kVK_ANSI_W, "x": kVK_ANSI_X, "y": kVK_ANSI_Y, "z": kVK_ANSI_Z,
        "0": kVK_ANSI_0, "1": kVK_ANSI_1, "2": kVK_ANSI_2, "3": kVK_ANSI_3, "4": kVK_ANSI_4, "5": kVK_ANSI_5, "6": kVK_ANSI_6, "7": kVK_ANSI_7, "8": kVK_ANSI_8, "9": kVK_ANSI_9, "[": kVK_ANSI_LeftBracket, "]": kVK_ANSI_RightBracket, "-": kVK_ANSI_Minus, "=": kVK_ANSI_Equal, ",": kVK_ANSI_Comma]
    /// Shortcuts that only move around, find or undo.
    private static let free: Set<String> = Set(["escape", "tab", "shift+tab", "up", "down", "left", "right", "pageup", "pagedown", "home", "end", "ctrl+tab", "ctrl+shift+tab"] + ["a", "c", "f", "g", "l", "t", "n", "z", "shift+z", "r", "[", "]", "-", "=", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "left", "right", "up"].map { "cmd+" + $0 })
    static func press(_ b: Brain, _ keys: String) async -> String {
        if let n = await ready(b) { return n }; guard let s = seen else { return moved }
        let names = ["command": "cmd", "⌘": "cmd", "control": "ctrl", "option": "alt", "opt": "alt", "meta": "cmd", "arrowup": "up", "arrowdown": "down", "arrowleft": "left", "arrowright": "right", "esc": "escape", "enter": "return", "backspace": "delete"]
        let p = keys.lowercased().replacingOccurrences(of: " ", with: "").split(separator: "+").map { names[String($0)] ?? String($0) }
        guard let last = p.last, let code = codes[last], p.dropLast().allSatisfy({ ["cmd", "ctrl", "alt", "shift"].contains($0) }) else { return "I don't know the key \(keys). Examples: return, tab, escape, down, cmd+f." }
        let mods = ["cmd", "ctrl", "alt", "shift"].filter { p.dropLast().contains($0) }, combo = (mods + [last]).joined(separator: "+"), f = focused(s.pid)
        if f?.secure == true || IsSecureEventInputEnabled() { return "A password box has the cursor. The user must do that part." }
        var ok = free.contains(combo), why = s.title; let inText = f?.text == true, plain = s.id.groups(editor) != nil && f?.role == "AXTextArea"
        if ["delete", "alt+delete", "space", "shift+left", "shift+right", "shift+up", "shift+down", "cmd+x", "cmd+b", "cmd+i", "cmd+u", "alt+left", "alt+right"].contains(combo) || (mods.isEmpty && last.count == 1) { ok = inText }
        if combo == "cmd+v" { ok = inText && NSPasteboard.general.changeCount == ownCopy; why = "This pastes what you last copied." }
        if combo == "return" || combo == "shift+return" {
            let v = f?.value ?? "", bar = isBrowser(s.id) && f?.text == true && f.map { $0.role == "AXTextField" && !inPage($0.el) } == true
            if plain || (combo == "shift+return" && inText) { ok = true }
            else if bar {
                // The address bar: words are a search, a link follows the same rule as opening a link.
                if v.groups("^(javascript|data|file|about|chrome|blob)[: ]") != nil { return "I don't open that kind of address." }
                if let u = Mac.site(v) { guard await b.mayOpen(u) else { return Tools.no }; start = Date() + 1.2; ok = true } else { ok = !v.contains("://") }
            } else if let f, f.text, f.sub == "AXSearchField" || f.label.groups("\\b(search|find|filter)\\b") != nil { ok = true }
            why = v.isEmpty ? s.title : "This may send: \(v.prefix(600))"
        }
        if s.id.groups(coder) != nil { ok = false }
        if !ok { guard await ask(b, "Press \(combo) in \(s.app)?", why) else { return Tools.no }; if focused(s.pid)?.value != f?.value || NSWorkspace.shared.frontmostApplication?.processIdentifier != s.pid { return moved } }
        if Task.isCancelled { return "Stopped by the user." }
        b.ronin.step("Pressing \(combo)", quiet: true); watch(b.ronin); aside?(true); defer { aside?(false) }; try? await Task.sleep(for: .milliseconds(40))
        key(code, mods.reduce(into: CGEventFlags()) { $0.insert($1 == "cmd" ? .maskCommand : $1 == "ctrl" ? .maskControl : $1 == "alt" ? .maskAlternate : .maskShift) }, s.pid); return await after("Pressed \(combo).", b)
    }
    private static func inPage(_ e: AXUIElement) -> Bool { var x: AXUIElement? = e; for _ in 0..<40 { guard let y = x else { return false }; if get(y, "AXRole") as? String == "AXWebArea" { return true }; x = el(get(y, "AXParent")) }; return false }

    static func scroll(_ b: Brain, _ way: String, _ amount: Int, number: Int?) async -> String {
        if let n = await ready(b) { return n }; guard let s = seen else { return moved }; let d = way.lowercased(); guard ["up", "down", "left", "right"].contains(d) else { return "Scroll up, down, left or right." }
        let area = s.area.isEmpty ? s.frame : s.area; var p = CGPoint(x: area.midX, y: area.midY); if let number, number > 0, number <= s.items.count { p = CGPoint(x: s.items[number - 1].frame.midX, y: s.items[number - 1].frame.midY) }
        b.ronin.step("Scrolling \(d)", quiet: true); watch(b.ronin); let n = Int32(max(1, min(20, amount))) * 100 * (["up", "left"].contains(d) ? 1 : -1), side = ["left", "right"].contains(d)
        if let no = await point(p, s.pid, { q in for _ in 0..<5 { let e = CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 2, wheel1: side ? 0 : n / 5, wheel2: side ? n / 5 : 0, wheel3: 0); e?.location = q; post(e) } }) { return no }
        return await after("Scrolled \(d).", b)
    }

    // MARK: your hand on the mouse wins
    private static var monitor: Any?, acted = Date.distantPast, start = Date.distantPast, far: CGFloat = 0, since = Date.distantPast
    private static func watch(_ r: Ronin) {
        acted = Date(); guard monitor == nil, !r.headless else { return }
        monitor = NSEvent.addGlobalMonitorForEvents(matching: [.mouseMoved, .leftMouseDown, .rightMouseDown, .leftMouseDragged]) { [weak r] e in
            let tag = e.cgEvent?.getIntegerValueField(.eventSourceUserData) ?? 0, far = hypot(e.deltaX, e.deltaY), click = e.type == .leftMouseDown || e.type == .rightMouseDown
            MainActor.assumeIsolated { if let r { hand(r, tag, far, click) } }
        }
    }
    private static func hand(_ r: Ronin, _ tag: Int64, _ d: CGFloat, _ click: Bool) {
        let now = Date(); if tag == mine || !r.busy || r.ask != nil || r.choice != nil || now < start || now.timeIntervalSince(acted) > 6 { far = 0; return }
        if now.timeIntervalSince(since) > 0.6 { far = 0 }; since = now; far += d
        if click || far > 60 { far = 0; r.stop(); r.by = "paused" }
    }
}
