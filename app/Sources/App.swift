import Contacts
import EventKit
import AppKit
import AVFoundation
import Carbon.HIToolbox
import Combine
import SwiftUI

@main struct Main {
    static func main() {
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--voice-host" { VoiceHost.serve(URL(filePath: CommandLine.arguments[2])) }
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--ear-host" { EarHost.serve(URL(filePath: CommandLine.arguments[2])) }
        if CommandLine.arguments.dropFirst().first == "--mcp" { Lend.pipe() }
        let a = Array(CommandLine.arguments.dropFirst()), app = NSApplication.shared
        MainActor.assumeIsolated {
            let d = Delegate(a); app.delegate = d
            app.setActivationPolicy(.accessory); withExtendedLifetime(d) { app.run() }
        }
    }
}

@MainActor final class Delegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    let args: [String], res = Bundle.main.resourceURL!
    var ronin: Ronin!, icon: IconPanel!, card: KeyPanel!, tall: CGFloat = 120, escaped = Date.distantPast, item: NSStatusItem!, hot: EventHotKeyRef?, pressed: Date?, holding = false, settings: NSWindow?, watch: AnyCancellable?
    init(_ a: [String]) { args = a }
    func value(_ f: String) -> String? { args.firstIndex(of: f).flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil } }

    func applicationDidFinishLaunching(_ n: Notification) {
        Config.lock(); ronin = Ronin(resources: res); Hand.pace = ronin.cfg.pointer
        Hand.busy = { [weak ronin] in ronin?.working == true || Lend.shared.busy }
        Marks.busy = { [weak ronin] in ronin?.busy == true || ronin?.voice.busy == true }
        #if RONIN_TEST
        if args.contains(where: { ["--learn", "--lend", "--draw", "--ask", "--pointer", "--say", "--hear", "--hears", "--mends", "--tool", "--guard", "--link", "--terminal-rule", "--apart", "--compose", "--heard", "--plain", "--instant", "--tools", "--memory", "--lists", "--talk", "--live", "--pages", "--sense", "--clicks", "--small", "--small-get", "--login", "--names", "--drop", "--accounts-list", "--show-config", "--check", "--near", "--keytest", "--fix", "--borrow", "--voice-url", "--schedule-test", "--remote", "--job", "--esc", "--pretend", "--connections", "--rights", "--day-test", "--numbers", "--letter", "--hearing-get", "--update", "--versions"].contains($0) }) { Task { await headless() }; return }
        #endif
        #if RONIN_TEST
        let shown = args.contains("--demo") || args.contains("--film")
        #else
        let shown = false
        #endif
        if !shown, NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "").count > 1 { NSApp.terminate(nil); return }
        ronin.voice.silent = args.contains("--quiet")
        menus()
        icon = IconPanel(ronin, menu: item.menu!); icon.onClick = { [weak self] in self?.toggle() }; icon.onMove = { [weak self] in self?.placeCard() }
        icon.onDrop = { [weak self] in guard let self else { return }; self.ronin.cfg.spot = [self.icon.frame.minX, self.icon.frame.minY]; self.place() }
        card = KeyPanel(contentRect: NSRect(x: 0, y: 0, width: 330, height: 120), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        card.isOpaque = false; card.backgroundColor = .clear; card.hasShadow = true; card.level = .statusBar; card.hidesOnDeactivate = false; card.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        var c = Card(r: ronin); c.onSize = { [weak self] h in self?.tall = h; self?.placeCard() }
        let host = NSHostingView(rootView: c); host.sizingOptions = []; card.contentView = host; card.onEscape = { [weak self] in if let e = NSApp.currentEvent, e.type == .keyDown, e.isARepeat { return }; self?.escape() }   // holding Esc is one press
        ronin.onOpen = { [weak self] v in guard let self else { return }; if v { self.icon.orderFrontRegardless(); self.placeCard(); self.card.orderFrontRegardless() } else { self.card.orderOut(nil) } }
        ronin.onPlace = { [weak self] in self?.place() }; ronin.onLog = { [weak self] in self?.trail() }
        ronin.onHide = { [weak self] in self?.ronin.close(); self?.icon.orderOut(nil) }
        // While he clicks or types, his own panels let the mouse through and give the keyboard back.
        Screen.aside = { [weak self] on in guard let self else { return }; self.icon.ignoresMouseEvents = on; self.card.ignoresMouseEvents = on; if on, self.card.isKeyWindow { self.card.orderOut(nil); self.card.orderFrontRegardless() } }
        // Esc twice stops him from any app. (Needs Accessibility, like clicking does.)
        NSEvent.addGlobalMonitorForEvents(matching: .keyDown) { [weak self] e in guard e.keyCode == 53, !e.isARepeat, e.cgEvent?.getIntegerValueField(.eventSourceUserData) == 0 else { return }; MainActor.assumeIsolated { self?.farEscape() } }
        Lend.shared.set(ronin); place(); icon.orderFrontRegardless(); hotkey()
        Screen.prepare(); ronin.brain.wake(ronin.cfg)
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.place() } }
        #if RONIN_TEST
        if args.contains("--film") { Task { await film() }; return }
        if shown { Task { await demo() }; return }
        #endif
        Overdrive.on = ronin.cfg.overdrive   // a setting that was only read doesn't tell anybody
        Schedules.shared.start(ronin); Remote.shared.start(ronin); Update.shared.start { [weak self] in self?.ronin.cfg.updates == true }; Task { await Recorder.tidy() }
        if !ronin.cfg.welcomed { openSettings() }
    }
    /// Opening the app again, from Spotlight or the Dock, brings him back and opens the panel.
    func applicationShouldHandleReopen(_ s: NSApplication, hasVisibleWindows: Bool) -> Bool { if card != nil { type() }; return false }
    func applicationWillTerminate(_ n: Notification) { Lend.shared.shut(); Remote.shared.quit(); Recorder.quit(); Sense.shared.quit(); Eyes.shared.quit(); EarHost.shared.quit(); Servers.quit(); Phone.quit(); Connect.shared.quit(); ronin?.sides.forEach { $0.brain.quitLogins() }; ronin?.brain.quitLogins(); ronin?.quietBrain?.quitLogins() }
    /// The icon sits where you left it, or in the bottom right corner. The panel opens towards the free side.
    func place() {
        let z = CGFloat(44), main = NSScreen.main?.visibleFrame ?? .zero; var p = NSPoint(x: main.maxX - z - 16, y: main.minY + 16)
        if let s = ronin.cfg.spot, s.count == 2 { let q = NSPoint(x: s[0], y: s[1]); if let f = NSScreen.screens.first(where: { $0.frame.insetBy(dx: -z, dy: -z).contains(NSPoint(x: q.x + z / 2, y: q.y + z / 2)) })?.visibleFrame { p = NSPoint(x: min(max(q.x, f.minX), f.maxX - z), y: min(max(q.y, f.minY), f.maxY - z)) } }
        icon.setFrameOrigin(p); placeCard()
    }
    func placeCard() {
        let i = icon.frame, f = (icon.screen ?? NSScreen.main)?.visibleFrame ?? .zero, up = i.midY < f.midY
        let x = i.midX > f.midX ? i.maxX - 330 : i.minX, y = up ? i.maxY + 8 : i.minY - 8 - tall
        card.setFrame(NSRect(x: min(max(x, f.minX + 8), f.maxX - 338), y: min(max(y, f.minY + 8), f.maxY - tall - 8), width: 330, height: tall), display: true); card.invalidateShadow()
    }

    // MARK: Control+Option+Space. Tap to open or close him, hold to talk. A tap while he is busy stops him.
    func hotkey() {
        var kinds = [EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed)), EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyReleased))]
        InstallEventHandler(GetApplicationEventTarget(), { _, e, p in
            let down = GetEventKind(e) == UInt32(kEventHotKeyPressed), me = Unmanaged<Delegate>.fromOpaque(p!).takeUnretainedValue()
            MainActor.assumeIsolated { down ? me.down() : me.up() }; return noErr
        }, 2, &kinds, Unmanaged.passUnretained(self).toOpaque(), nil)
        let e = RegisterEventHotKey(UInt32(kVK_Space), UInt32(controlKey | optionKey), EventHotKeyID(signature: 0x524F_4E49, id: 1), GetApplicationEventTarget(), 0, &hot)
        if e != noErr { NSLog("Ronin: hotkey unavailable (%d)", e) }
    }
    func down() {
        let now = Date(); pressed = now; holding = false
        Task { try? await Task.sleep(for: .milliseconds(180)); if pressed == now { holding = true; ronin.beginListening() } }
    }
    func up() { pressed = nil; if holding { holding = false; ronin.endListening() } else { toggle() } }
    /// One tap: stop him if he is busy, close him if he is open, otherwise open him and listen.
    func toggle() { if ronin.busy || ronin.voice.busy { ronin.stop() } else if ronin.open { ronin.close() } else { type(); if ronin.cfg.listen { ronin.beginLive() } } }
    @objc func type() { icon.orderFrontRegardless(); ronin.startTyping(); placeCard(); card.makeKeyAndOrderFront(nil) }
    /// Esc in the panel: stop first, then close.
    func escape() { if twice() { return ronin.end() }; if Numbers.shared.up, !ronin.busy { return Numbers.shared.hide() }; if ronin.busy || ronin.voice.busy { ronin.stop() } else { ronin.close() } }
    /// Esc twice ends everything, side jobs too, also when the panel is hidden. The first of the two may have gone to the panel and closed it.
    func farEscape() { Numbers.shared.hide(); if twice() { ronin.end() } }
    private func twice() -> Bool { let now = Date(), t = now.timeIntervalSince(escaped) < 0.6; escaped = t ? .distantPast : now; return t }

    // MARK: menus
    func menus() {
        // A main menu is needed for ⌘C, ⌘V and ⌘A to work in the typing box.
        let main = NSMenu(), e = NSMenuItem(), edit = NSMenu(title: "Edit"); main.addItem(NSMenuItem()); main.items[0].submenu = NSMenu(); main.addItem(e); e.submenu = edit
        for (t, s, k) in [("Undo", "undo:", "z"), ("Cut", "cut:", "x"), ("Copy", "copy:", "c"), ("Paste", "paste:", "v"), ("Select All", "selectAll:", "a")] { edit.addItem(withTitle: t, action: Selector((s)), keyEquivalent: k) }
        NSApp.mainMenu = main
        // A full menu bar hides the newest icon behind the camera. So it starts out near the clock; once you drag it with ⌘, it stays where you put it.
        let spot = "NSStatusItem Preferred Position Item-0"; if UserDefaults.standard.object(forKey: spot) == nil { UserDefaults.standard.set(260, forKey: spot) }
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength); item.button?.image = Delegate.menuMark(); let m = NSMenu(); m.delegate = self; item.menu = m
    }
    static func menuMark() -> NSImage {
        let i = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { r in guard let c = NSGraphicsContext.current?.cgContext else { return false }; let k = r.width / 100 * 1.12; c.translateBy(x: r.midX - 50 * k, y: r.midY - 51 * k); c.scaleBy(x: k, y: k); c.addPath(Face.hat.cgPath); c.addPath(Face.eyes(.narrow).cgPath); c.fillPath(); return true }
        i.isTemplate = true; i.accessibilityDescription = "Ronin"; return i
    }
    func menuNeedsUpdate(_ m: NSMenu) {
        m.removeAllItems()
        let new = Update.shared.new
        func add(_ t: String, _ a: Selector, on: Bool = false, tag: Int = 0, to: NSMenu? = nil) { let i = NSMenuItem(title: t, action: a, keyEquivalent: ""); i.target = self; i.state = on ? .on : .off; i.tag = tag; (to ?? m).addItem(i) }
        m.addItem(withTitle: "⌃⌥Space: tap to open or stop, hold to talk", action: nil, keyEquivalent: ""); m.addItem(.separator())
        if let new { add("Update to Ronin \(new.version)…", #selector(update)); m.addItem(.separator()) }
        add("Stop", #selector(halt)); add("Type to Ronin…", #selector(type)); add(ronin.live ? "Turn microphone off" : "Turn microphone on", #selector(toggleMic)); add(icon.isVisible ? "Hide Ronin" : "Show Ronin", #selector(toggleShow)); m.addItem(.separator())
        add("Settings…", #selector(openSettings)); for (i, b) in ronin.cfg.minds.enumerated() { add("Use \(b.name)", #selector(toggleBrain(_:)), on: b.on, tag: i) }; add("Speak out loud", #selector(toggleVoice), on: ronin.cfg.speak); add("Show the steps", #selector(toggleSteps), on: ronin.cfg.showSteps)
        if ronin.cfg.overdrive { add("Turn Overdrive off", #selector(calm), on: true) }
        let v = NSMenu(); for (t, s) in [("A: deepest", 6), ("B: deep", 9), ("C: higher, faster", 7)] { add(t, #selector(pickVoice(_:)), on: ronin.cfg.voice == s, tag: s, to: v) }; v.addItem(.separator()); add("Metallic edge", #selector(toggleMetal), on: ronin.cfg.metallic, to: v)
        let vi = NSMenuItem(title: "Voice", action: nil, keyEquivalent: ""); vi.submenu = v; m.addItem(vi); m.addItem(.separator())
        add("Open settings folder", #selector(folder)); add("Show what he did", #selector(trail)); m.addItem(withTitle: "Quit Ronin", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }
    @objc func trail() { if FileManager.default.fileExists(atPath: Trail.file.path) { NSWorkspace.shared.open([Trail.file], withApplicationAt: URL(filePath: "/System/Applications/TextEdit.app"), configuration: NSWorkspace.OpenConfiguration()) } }
    @objc func openSettings() {
        if settings == nil { let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 680, height: 500), styleMask: [.titled, .closable], backing: .buffered, defer: false); w.title = "Ronin Settings"; w.isReleasedWhenClosed = false; w.center(); settings = w }
        settings?.contentView = NSHostingView(rootView: SettingsView(r: ronin, page: ronin.cfg.welcomed ? .general : .start)); NSApp.activate(); settings?.makeKeyAndOrderFront(nil)
    }
    @objc func update() { openSettings() }
    @objc func halt() { ronin.stop() }
    @objc func toggleShow() { if icon.isVisible { ronin.close(); icon.orderOut(nil) } else { icon.orderFrontRegardless() } }
    @objc func toggleMic() { ronin.live ? ronin.endLive() : ronin.beginLive() }
    @objc func toggleBrain(_ i: NSMenuItem) { if ronin.cfg.minds.indices.contains(i.tag) { ronin.cfg.minds[i.tag].on.toggle() } }
    @objc func calm() { ronin.cfg.overdrive = false }
    @objc func toggleSteps() { ronin.cfg.showSteps.toggle() }
    @objc func toggleVoice() { ronin.cfg.speak.toggle(); if !ronin.cfg.speak { ronin.voice.stop() } }
    @objc func toggleMetal() { ronin.cfg.metallic.toggle(); ronin.voice.say("This is how I sound now.", ronin.cfg) }
    @objc func pickVoice(_ i: NSMenuItem) { ronin.cfg.voice = i.tag; ronin.voice.say("This is how I sound now.", ronin.cfg) }
    @objc func folder() { ronin.cfg.save(); NSWorkspace.shared.open(Config.dir) }

    // MARK: test modes
    // They can say yes to everything, so they are only in test builds (TEST=1 or FAST=1). In the real app, whatever starts him can't make him do things.
    #if RONIN_TEST
    func headless() async {
        setvbuf(stdout, nil, _IOLBF, 0); ronin.headless = true; ronin.voice.silent = args.contains("--quiet"); Trail.off = true; await brains()
        Schedules.place = FileManager.default.temporaryDirectory.appending(path: "ronin-schedules-\(getpid()).json")
        if args.contains("--draw"), args.contains("--lent") { ronin.cfg.lend = true }
        // Draws a page of the settings into a picture, without a window on the screen.
        if let n = value("--draw"), let g = SettingsView.Page(rawValue: n), let out = value("--to") {
            let v = NSHostingView(rootView: SettingsView(r: ronin, page: g, tall: 1300)); v.frame = NSRect(x: 0, y: 0, width: 680, height: 1300)
            let w = NSWindow(contentRect: v.frame, styleMask: .borderless, backing: .buffered, defer: false); w.contentView = v; try? await Task.sleep(for: .seconds(1)); v.layoutSubtreeIfNeeded()
            if let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) { v.cacheDisplay(in: v.bounds, to: rep); try? rep.representation(using: .png, properties: [:])?.write(to: URL(filePath: out)) }; exit(0)
        }
        if args.contains("--lend"), ProcessInfo.processInfo.environment["RONIN_SOCK"] != nil { ronin.agree = args.contains("--yes"); ronin.never = value("--no") ?? ""; ronin.cfg.lend = true; try? await Task.sleep(for: .seconds(value("--for").flatMap(Double.init) ?? 60)); Lend.shared.shut() }
        // Esc twice ends the side jobs, with the panel open or hidden, and when the first Esc only closed the panel. Closing it another way leaves them alone.
        if args.contains("--esc") {
            func on(_ open: Bool) { escaped = .distantPast; ronin.mockSides(); ronin.show(open) }; func say(_ n: String) { print("\(n): \(ronin.sides.filter(\.running).count) running, panel \(ronin.open ? "open" : "hidden")") }
            on(false); farEscape(); say("once, hidden"); farEscape(); say("twice, hidden"); on(true); farEscape(); farEscape(); say("twice, open")
            on(true); escape(); say("once in the panel"); farEscape(); say("then once outside"); on(true); farEscape(); try? await Task.sleep(for: .milliseconds(700)); farEscape(); say("twice, slowly"); on(true); ronin.close(); say("closed"); ronin.mockSides(false)
        }
        if args.contains("--schedule-test") { let ok = ronin.cfg.minds.isEmpty ? await Schedules.test() : await Schedules.rehearse(ronin); exit(ok ? 0 : 1) }
        Knowhow.folder = ProcessInfo.processInfo.environment["RONIN_KNOWHOW"].map { URL(filePath: $0) }
        if let t = value("--t3") { T3.cli = t }
        ronin.picks = value("--pick")?.components(separatedBy: "|") ?? []
        if args.contains("--lists") { for a in Logins.claudes() { print("account", a.id, "|", a.name) }; for p in T3.projects().prefix(5) { print("project", p.title, "|", p.path) } }
        if let f = value("--words") { Words.file = URL(filePath: f) }
        if let u = value("--voice-url") { ronin.cfg.voiceFrom = "server"; ronin.cfg.voiceURL = u; ronin.cfg.voiceName = value("--voice") ?? ""; let k = ProcessInfo.processInfo.environment["RONIN_TEST_KEY"]; if let k, let b = Speech.base(u) { print("key kept:", VoiceKey.set(k, b) ?? "true", VoiceKey.get(b) == k) }; defer { if k != nil, let b = Speech.base(u) { VoiceKey.set("", b); print("key gone:", VoiceKey.get(b) == nil) } }; print("address", Speech.base(u)?.absoluteString ?? "not valid"); do { print("voices", try await Speech.voices(ronin.cfg).prefix(5)) } catch { print("voices:", error.localizedDescription) } }
        if args.contains("--mac-voice") { ronin.cfg.voiceFrom = "mac" }
        if let o = value("--pointer") { await Hand.shared.test(o) }
        if let t = value("--say"), let o = value("--out") { let v = ronin.voice, c = ronin.cfg, took = await Task.detached(operation: { v.render(t, c, to: URL(filePath: o)) }).value; print("made in", took ?? -1, ronin.voice.trouble) }
        if let f = value("--hear") { do { let h = try await ronin.ear.hear(file: URL(filePath: f), hints: ["Ronin"] + Words.hints + Mac.apps().map(\.name)); print("heard:", h); if Words.fix(h) != h { print("fixed:", Words.fix(h)) } } catch { print("hearing failed:", error) } }
        // "--hears FILE": many sound files at once, each line "file<TAB>names on the window<TAB>what was said". Shows what each recogniser made of it.
        if let f = value("--hears"), let l = try? String(contentsOfFile: f, encoding: .utf8) {
            let apps = Mac.apps().map(\.name)
            for x in l.split(separator: "\n") { let c = x.components(separatedBy: "\t"); guard c.count == 3 else { continue }; let names = c[1].split(separator: "|").map(String.init), t = Date()
                ronin.ear.expect(Sound.names(names)); let h = (try? await ronin.ear.both(file: URL(filePath: c[0]), hints: ["Ronin"] + Words.hints + apps)) ?? ("", ""); print("HEARS\t\(c[2])\t\(h.0)\t\(h.1)\t\(Int(Date().timeIntervalSince(t) * 1000))\t\(c[1])\t\(c[0].split(separator: "/").last ?? "")") }
        }
        // "--mends FILE": the same lines as --hears prints them, put right with the names on the window.
        if let f = value("--mends"), let l = try? String(contentsOfFile: f, encoding: .utf8) {
            let apps = Sound.names(Mac.apps().map(\.name))
            for x in l.split(separator: "\n") { let c = x.components(separatedBy: "\t"); guard c.count == 7 else { continue }; let names = Sound.names(c[5].split(separator: "|").map(String.init)), t = Date()
                let m = Sound.mend(c[2], c[3], there: names, apps: apps), ms = Date().timeIntervalSince(t) * 1000; print("MENDS\t\(c[1])\t\(c[2])\t\(c[3])\t\(m)\t\(Sound.command(Words.tidy(m).lowercased().replacing(regex: "[.!?]+$", with: "")) { Screen.known($0) } ?? "")\t\(Sound.maybe(m, names).joined(separator: ", "))\t\(Int(ms))\t\(c[6])") }
        }
        if let a = value("--borrow")?.components(separatedBy: "|"), a.count == 2 { print(Words.borrow(a[0], into: a[1], Words.hints)) }
        for (i, x) in args.enumerated() where x == "--fix" && i + 1 < args.count { print(Words.fix(args[i + 1])) }
        if args.contains("--memory") {
            let u = FileManager.default.temporaryDirectory.appending(path: "ronin-mem.wav"); print("start", memoryMB())
            for _ in 0..<2 { _ = ronin.voice.render("The voice model is loaded, and I am speaking one full sentence.", ronin.cfg, to: u); print("voice loaded", memoryMB(), "+ helper", ronin.voice.hostMB); ronin.voice.dropNow(); print("voice dropped", memoryMB(), "+ helper", ronin.voice.hostMB) }
        }
        ronin.cfg.overdrive = args.contains("--overdrive")   // never your own setting
        ronin.agree = args.contains("--yes"); ronin.never = value("--no") ?? ""; if let l = value("--asks") { for i in ronin.cfg.minds.indices { ronin.cfg.minds[i].ask = l } }; await Connect.headless(args)
        // Pictures of the settings pages and the panel, drawn without showing a window.
        if let d = value("--pages") {
            func draw<V: View>(_ v: V, _ w: CGFloat, _ h: CGFloat, _ n: String) async { let x = NSWindow(contentRect: NSRect(x: 0, y: 0, width: w, height: h), styleMask: [.titled], backing: .buffered, defer: false), c = NSHostingView(rootView: v); x.appearance = NSAppearance(named: args.contains("--light") ? .aqua : .darkAqua); x.isReleasedWhenClosed = false; x.contentView = c; c.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(400)); if let p = c.bitmapImageRepForCachingDisplay(in: c.bounds) { c.cacheDisplay(in: c.bounds, to: p); try? p.representation(using: .png, properties: [:])?.write(to: URL(filePath: "\(d)/\(n).png")) } }
            Schedules.shared.sample()
            for p in SettingsView.Page.allCases { await draw(SettingsView(r: ronin, page: p).background(Color(nsColor: .windowBackgroundColor)), 680, 500, "settings-\(p.rawValue.lowercased())") }
            // The Brain page has more faces than one. Made-up brains, so nobody's address or account ends up in a picture.
            func brain(_ n: String, _ h: CGFloat, _ v: BrainPage) async { await draw(Form { v }.formStyle(.grouped).background(Color(nsColor: .windowBackgroundColor)), 510, h, "brain-\(n)") }
            let kept = ronin.cfg.minds; ronin.cfg.minds = []; await brain("empty", 260, BrainPage(r: ronin)); await brain("pick", 1130, BrainPage(r: ronin, step: .pick))
            var own = Mind.deepseek("http://localhost:1/v1"), paid = Service.all[0].mind(); paid.id = "paid"; paid.model = "gpt-x"; paid.on = false; own.model = "deepseek-x"
            await brain("new", 560, BrainPage(r: ronin, step: .edit, m: paid, word: .init(ok: false, text: Wire.Trouble.status(401, "", paid).localizedDescription)))
            ronin.cfg.minds = [own, paid]; await brain("found", 640, BrainPage(r: ronin, found: [.init(url: "http://127.0.0.1:11434/v1", name: "Ollama", place: "This Mac", models: ["qwen-x:8b", "llama-x:8b"]), .init(url: "http://100.64.0.9:8000/v1", name: "vLLM", place: "workshop", models: ["big-model"])]))
            await brain("change", 480, BrainPage(r: ronin, step: .edit, m: own, word: .init(ok: true, text: "Works, answers in 40 ms. It can't see pictures, so he works from the words on the screen."))); ronin.cfg.minds = kept
            let had = ronin.cfg.small; for p in [SmallModel(from: "ours"), .init(from: "file", file: "/x/my-model.gguf"), .init(from: "server", url: "https://models.example.com/v1", model: "small-1")] { ronin.cfg.small = p; await draw(Form { SmallModelView(r: ronin) }.formStyle(.grouped).background(Color(nsColor: .windowBackgroundColor)), 510, p.from == "server" ? 560 : 400, "small-\(p.from)") }; ronin.cfg.small = had
            await draw(Form { ConnectView(open: "google-gmail") }.formStyle(.grouped).background(Color(nsColor: .windowBackgroundColor)), 510, 2100, "connections-whole")
            ronin.you = "Tidy my Downloads folder"; ronin.steps = ["Listing Downloads", "Running a command"]; ronin.reply = "Done: 42 files in four folders."
            ronin.mockSides(); await draw(Card(r: ronin), 330, 430, "panel-sides"); ronin.mockSides(false)
            for on in [true, false] { ronin.cfg.showSteps = on; await draw(Card(r: ronin), 330, 170, on ? "panel-steps" : "panel-plain") }
            // His face in every mood, at the size it has on screen and larger, and the app's own picture.
            let moods: [(Ronin.Mood, Bool)] = [(.idle, false), (.listening, false), (.thinking, false), (.working, false), (.speaking, false), (.asking, false), (.idle, true)]
            await draw(VStack(spacing: 14) { ForEach([44.0, 22.0, 110.0], id: \.self) { z in HStack(spacing: 14) { ForEach(moods.indices, id: \.self) { i in
IconPicture(mood: moods[i].0, glad: moods[i].1, level: 0.5, t: 1).frame(width: z, height: z) } } }
                HStack(spacing: 20) { Image(nsImage: Delegate.menuMark()); Image(nsImage: Delegate.menuMark()).resizable().frame(width: 72, height: 72) }.foregroundStyle(.white) }.padding(20), 940, 340, "moods")
            await draw(AppPicture(), 1024, 1024, "app-icon")
        }
        for (i, x) in args.enumerated() where x == "--heard" && i + 1 < args.count {
            let l = ["DeepSeek", "Claude 1", "Claude 2 (a.b)", "Claude 3 (c.d)"].enumerated().map { i, n -> Switch.Door in var m = i == 0 ? Mind.deepseek("http://127.0.0.1:1/v1") : .claude("\(i)"); m.id = n; m.name = n; return .init(title: n, note: "", mind: m) }
            guard let w = Switch.hear(args[i + 1], names: l.map(\.title)) else { print("NOTHING"); continue }
            func f(_ n: String) -> String { let r = Switch.find(n, l); return r.doors.map { $0.title.components(separatedBy: " (")[0] }.joined(separator: "/") + (r.model.map { " " + $0 } ?? "") }
            print({ switch w.kind { case .to(let n): "TO " + f(n); case .any: "ANY"; case .back: "BACK"; case .coding(let n): "CODING " + f(n); case .long(let n): "LONG " + f(n) } }() + (w.once ? " ONCE" : "") + (w.job.isEmpty ? "" : " | " + w.job))
        }
        if args.contains("--day-test") { print(await Day.test(ronin.brain)) }
        for (i, x) in args.enumerated() where x == "--letter" && i + 3 < args.count { let l = Tools.letter(to: args[i + 1], args[i + 2], args[i + 3], handler: value("--as")); print(l.0?.absoluteString ?? "no link", l.web, l.cut) }
        if args.contains("--rights") { print("calendar \(EKEventStore.authorizationStatus(for: .event).rawValue), reminders \(EKEventStore.authorizationStatus(for: .reminder).rawValue), contacts \(CNContactStore.authorizationStatus(for: .contacts).rawValue) (0 not asked yet, 2 no, 3 yes), test calendars left: \((Mac.store.calendars(for: .event) + Mac.store.calendars(for: .reminder)).filter { $0.title == "Ronin Test" }.count)") }   // asks nobody
        for (i, x) in args.enumerated() where x == "--instant" && i + 1 < args.count { let t = args[i + 1].lowercased().replacing(regex: "[.!?]+$", with: ""); print(Web.onSite(t).map { "SITE \($0.absoluteString)" } ?? Screen.moment(t).map { "TIME \($0)" } ?? "-", "|", args[i + 1]) }
        for (i, x) in args.enumerated() where x == "--plain" && i + 1 < args.count { print(Tools.plain(args[i + 1]) ? "PLAIN" : "SERIOUS") }
        for (i, x) in args.enumerated() where x == "--apart" && i + 1 < args.count { print(Side.apart(args[i + 1], beside: value("--beside") ?? "") ? "BESIDE" : "SAME  ", args[i + 1], "|", Side.name(args[i + 1])) }
        for (i, x) in args.enumerated() where x == "--terminal-rule" && i + 1 < args.count { let c = args[i + 1]; print({ if case .block = Guard.shown(c) { return "BLOCK" }; return Screen.simple(c) ? "RUNS " : "ASKS " }(), Guard.knocks(c) ? "KNOCK" : "     ", c) }
        for (i, x) in args.enumerated() where x == "--compose" && i + 2 < args.count { print(Compose.project(args[i + 2], Mac.path(args[i + 1])) == nil ? "ALONE" : "COVERED") }
        for (i, x) in args.enumerated() where x == "--link" && i + 3 < args.count {   // what you asked | a page he had open | the new address
            let b = Brain(ronin); b.hear(args[i + 1]); b.trust([args[i + 2]]); print(Outside.hisWords(URL(string: args[i + 3])!, b) ? "FREE" : "ASKS", args[i + 3])
        }
        for (i, x) in args.enumerated() where x == "--guard" && i + 1 < args.count { print({ switch Guard.verdict($0) { case .run: "RUNS "; case .ask: "ASKS "; case .block: "BLOCK" } }(args[i + 1]), args[i + 1]) }
        if args.contains("--tools"), let d = try? JSONSerialization.data(withJSONObject: Tools.all.map(\.schema), options: [.prettyPrinted, .sortedKeys]) { print(String(decoding: d, as: UTF8.self)) }
        if let s = value("--said") { ronin.brain.hear(s) }
        // "--job TEXT --tool … --pretend …" does by hand what a brain would do for that question, so know-how can be tried without one.
        if let j = value("--job") { print("know-how:", Knowhow.teach(j) ?? Knowhow.begin(j)) }
        for (i, x) in args.enumerated() where x == "--pretend" && i + 1 < args.count { print("pretend ->", Knowhow.pretend(args[i + 1])) }
        for (i, x) in args.enumerated() where x == "--tool" && i + 2 < args.count { print("\(args[i + 1]) ->", (await Tools.call(args[i + 1], args[i + 2], ronin.brain)).prefix(Int(value("--cut") ?? "") ?? 400)) }
        if args.contains("--job") { Knowhow.end() }
        if args.contains("--numbers") { Numbers.check(); exit(0) }
        if let f = value("--learn"), let t = try? String(contentsOfFile: f, encoding: .utf8) { Learn.rehearse(t); exit(0) }
        // The remote control for the phone, on this Mac alone: "--remote PORT --remote-folder DIR". Lines on stdin steer it, see Remote.say.
        if let p = value("--remote").flatMap({ UInt16($0) }), let d = value("--remote-folder") {
            ronin.waits = true; Remote.shared.trial(ronin, p, URL(filePath: d)); try? await Task.sleep(for: .milliseconds(300)); print("REMOTE", Remote.shared.place ?? "-", Remote.shared.trouble); print("READY")
            let (said, c) = AsyncStream.makeStream(of: String.self); Thread.detachNewThread { while let l = readLine() { c.yield(l) }; c.finish() }
            for await l in said { if l.hasPrefix("no-brain") { ronin.cfg.minds = [] }
                else if l.hasPrefix("picture ") {   // the Phone page as it is now, drawn without showing a window
                    let x = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 680, height: 760), styleMask: [.titled], backing: .buffered, defer: false), v = NSHostingView(rootView: SettingsView(r: ronin, page: .phone).background(Color(nsColor: .windowBackgroundColor))); x.contentView = v
                    try? await Task.sleep(for: .seconds(1)); v.layoutSubtreeIfNeeded(); if let b = v.bitmapImageRepForCachingDisplay(in: v.bounds) { v.cacheDisplay(in: v.bounds, to: b); try? b.representation(using: .png, properties: [:])?.write(to: URL(filePath: String(l.dropFirst(8)))) }; print("PICTURE")
                } else { Remote.shared.say(l) } }
        }
        for (i, x) in args.enumerated() where x == "--ask" && i + 1 < args.count {
            print("YOU:", args[i + 1]); let t = Date(); ronin.hits = []; ronin.reply = ""; await ronin.work(args[i + 1])
            print("RONIN (\(ronin.by)):", ronin.reply); if let p = ronin.brain.pid { print("  helper process", memoryMB(p), "MB") }; ronin.hits.prefix(3).forEach { print("   -", $0.title, "|", $0.isFile ? "file" : $0.target) }; print(String(format: "  (%.2fs)", Date().timeIntervalSince(t)))
        }
        // "--talk A|2|B" says A, waits two seconds and cuts in with B, like a person would.
        if args.contains("--waits") { ronin.waits = true }
        if args.contains("--hand") { ronin.cfg.small = SmallModel(from: "ours"); Sense.shared.wake(ronin.cfg.small); await Sense.shared.ahead(ronin.brain, ronin.cfg.small); try? await Task.sleep(for: .seconds(4)) }
        if let t = value("--talk") {
            let t0 = Date(); func at() -> String { String(format: "%.1fs", Date().timeIntervalSince(t0)) }
            for x in t.components(separatedBy: "|") {
                if let s = Double(x) { try? await Task.sleep(for: .seconds(s)); print(at(), "so far (\(ronin.mood.rawValue)):", ronin.reply.prefix(160).replacingOccurrences(of: "\n", with: " ")) }
                else if x == "stop" { ronin.stop(); print(at(), "STOP") } else if x == "end" { await ronin.finished(); print(at(), "RONIN (\(ronin.by)):", ronin.reply.prefix(400)) } else if x.hasPrefix("png ") { Numbers.shared.test(String(x.dropFirst(4))) } else if x.hasPrefix("~") { print(at(), "YOU (in between):", x.dropFirst()); ronin.spoken(String(x.dropFirst())) }   // as in hands-free talk
                else { print(at(), "YOU:", x); ronin.handle(x) }
            }
            await ronin.finished(); print(at(), "RONIN (\(ronin.by)):", ronin.reply.prefix(600))
        }
        if let f = value("--owner"), let a = try? AVAudioFile(forReading: URL(filePath: f)), let b = AVAudioPCMBuffer(pcmFormat: a.processingFormat, frameCapacity: AVAudioFrameCount(a.length)), (try? a.read(into: b)) != nil { let t = Tape(); t.add(b); Print.mine = Print.learn(t.voiced(nil)); ronin.cfg.onlyMe = true; print("owner:", Print.mine == nil ? "not learned" : "learned") }
        if let f = value("--live") { ronin.cfg.talk = value("--with") ?? ""; let t0 = Date(); ronin.beginLive(file: f == "mic" ? nil : URL(filePath: f)); var said = ""; while ronin.live, Date().timeIntervalSince(t0) < (Double(value("--for") ?? "") ?? 40) { try? await Task.sleep(for: .milliseconds(100)); if !ronin.busy, ronin.reply != said { said = ronin.reply; if !said.isEmpty { print("  \(String(format: "%.1f", Date().timeIntervalSince(t0))) s answered: \(said.prefix(200))") } } }; await ronin.finished(); print("RONIN (\(ronin.by)):", ronin.reply.prefix(600)) }
        await Knowhow.saved(); Screen.rest(); Screen.shut(); Recorder.quit(); Servers.quit(); Phone.quit(); Connect.shared.quit(); ronin.brain.quitLogins(); exit(0)
    }
    /// Which brains a test uses: only the ones it names, in this order. `--config` reads another settings file, `--minds` a list of brains, `--keys` made-up keys for them.
    func brains() async {
        let mine = ronin.cfg.minds; Quirks.off = true; ronin.cfg.minds = []
        func json<T: Decodable>(_ f: String, _ t: T.Type) -> T? { value(f).flatMap { try? JSONDecoder().decode(t, from: Data(contentsOf: URL(filePath: $0))) } }
        if let k = json("--keys", [String: String].self) { Keys.fake = k }; if let c = value("--config") { ronin.cfg = Config.load(URL(filePath: c)) }
        if args.contains("--show-config"), let d = { let e = JSONEncoder(); e.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]; return try? e.encode(ronin.cfg) }() { print(String(decoding: d, as: UTF8.self)) }
        Claude.fake = value("--claude-exe"); if let l = value("--accounts") { Logins.pretend = l.components(separatedBy: ",").map { Account(id: $0, name: $0, home: nil) } }; if let c = value("--coding") { ronin.cfg.coding = c }; if let c = value("--long") { ronin.cfg.long = c }; Codex.fake = value("--codex-exe"); if let t = value("--tailscale") { Near.tailscale = [t] }
        if let b = value("--brain") { var m = mine.first { $0.id == "deepseek" } ?? { var d = Mind.deepseek(b); d.ask = "never"; return d }(); m.url = b; m.on = true; if let x = value("--model"), value("--claude") == nil { m.model = x }; ronin.cfg.minds.append(m) }
        if let l = json("--minds", [Mind].self) { ronin.cfg.minds += l }
        if let c = value("--claude") { var m = Mind.claude(c, value("--model") ?? "claude-haiku-5-5"); m.ask = mine.first { $0.kind == .claude }?.ask ?? "never"; ronin.cfg.minds.append(m) }
        if args.contains("--private") { var m = Private.mind(); m.ask = "never"; ronin.cfg.minds.append(m) }
        if let x = value("--codex") { var m = Mind(); m.kind = .codex; m.name = "ChatGPT"; m.model = x == "auto" ? "" : x; m.ask = "never"; ronin.cfg.minds.append(m) }
        if args.contains("--check") { for m in ronin.cfg.minds { print("check \(m.name):", await BrainPage.check(m, key: nil).text) } }
        // Adds an account with a pretend program. `--code` is what the page would have shown.
        if let k = value("--login") {
            let kind: Mind.Kind = k == "codex" ? .codex : .claude; var got: Login?; Logins.shared.signIn(kind, name: value("--name") ?? "") { got = $0; Logins.use($0, self.ronin) }
            let t = Date(); while got == nil, let s = Logins.shared.signing, s.trouble.isEmpty, Date().timeIntervalSince(t) < 15 { if s.link != nil, let c = value("--code") { s.code = c; s.send() }; if args.contains("--stop"), s.link != nil { s.stop() }; try? await Task.sleep(for: .milliseconds(100)) }
            print("login:", got.map { "\($0.name) added" } ?? "none", Logins.shared.signing?.trouble ?? "")
        }
        // What each said name would open, among these apps: "--apps A|B --names x|y".
        if let l = value("--apps") { Mac.pretend = l.components(separatedBy: "|") }
        if let l = value("--names") { for n in l.components(separatedBy: "|") { let t = Date(); let r = switch Mac.named(n) { case .one(let a, _): a; case .several(let l): "ask: " + l.map(\.name).joined(separator: ", "); case .none: "none" }; print("name\t\(n)\t\(r)\t\(String(format: "%.1f", Date().timeIntervalSince(t) * 1000))") } }
        if args.contains("--accounts-list") { for k in [Mind.Kind.claude, .codex] { for a in Logins.accounts(k) { print("account", k.rawValue, "|", a.name, "|", await Logins.signedIn(k, a.home).ok ? "in" : "out") } }; print("brains:", ronin.cfg.minds.map(\.name).joined(separator: ", ")) }
        if let n = value("--drop") { if let l = Logins.shared.own.first(where: { $0.name == n }) { await Logins.shared.remove(l); print("dropped", n) } }
        ronin.cfg.small = SmallModel(from: args.contains("--sensed") ? "ours" : "")   // off, for its start would shift the timing of the other tests
        // A small model of your own, by file or address: tried first, as in Settings.
        if let s = value("--small") {
            var p = SmallModel(); if s.hasPrefix("/") { p.from = "file"; p.file = s } else { p.from = "server"; p.url = s; p.model = value("--small-name") ?? ""; if let k = ProcessInfo.processInfo.environment["RONIN_TEST_KEY"] { Keys.fake = [:]; print("key:", SmallKey.set(k, s) ?? "kept") } }
            var over = false; Sense.shared.check(p) { self.ronin.cfg.small = $0; over = true }; while !over { try? await Task.sleep(for: .milliseconds(50)) }
            let v = Sense.shared.verdict, c = ronin.cfg.small; print("small:", v?.ok == true ? "ok" : "no", "|", v?.text ?? "", "|", c.chat ? "chat" : "decide", c.sure, c.model);
        }
        // The download button of the small model, in whatever home folder this runs in.
        if args.contains("--small-get") {
            print("folder", Sense.folder.path, "here", Sense.shared.here); Sense.shared.get(); while Sense.shared.part != nil { try? await Task.sleep(for: .milliseconds(100)) }
            print("here", Sense.shared.here, Sense.shared.trouble, (try? FileManager.default.contentsOfDirectory(atPath: Sense.folder.path)) ?? [])
        }
        // An update from a list of the test, the whole way to the new app in place of this one. "--versions FILE": only which one would be picked.
        if let f = value("--versions"), let d = try? Data(contentsOf: URL(filePath: f)) { for v in (value("--over") ?? Update.mine).split(separator: ",") { print("over", v, Update.pick(d, over: String(v)).map { "\($0.version) \($0.file)" } ?? "none") } }
        if args.contains("--update") {
            print("signed", Update.signed); await Update.shared.look(); print("mine", Update.mine, "new", Update.shared.new?.version ?? "none", Update.shared.note, Update.shared.trouble); Update.shared.get()
            while Update.shared.part != nil { try? await Task.sleep(for: .milliseconds(100)) }; print("trouble:", Update.shared.trouble)
        }
        // The download button of the better hearing.
        if args.contains("--hearing-get") {
            Parakeet.shared.get(); var n = 0.0; while let x = Parakeet.shared.part { if x > n + 0.2 { n = x; print("part", x) }; try? await Task.sleep(for: .milliseconds(100)) }
            print("here", Parakeet.shared.here, Parakeet.shared.trouble, (try? FileManager.default.contentsOfDirectory(atPath: Parakeet.folder.path)) ?? [])
        }
        // Only says what the small model makes of each line; nothing is done.
        if let f = value("--sense") {
            if ronin.cfg.small.from.isEmpty { ronin.cfg.small.from = "ours" }; print("sense ready:", Sense.shared.ready(ronin.cfg.small))
            // Made-up brains, so the test is the same on every Mac.
            let doors = [Switch.Door(title: "DeepSeek", note: "", mind: Mind.deepseek("http://localhost:1/v1"))] + (1...3).map { Switch.Door(title: "Claude \($0)", note: "", mind: Mind.claude("c\($0)", "")) }
            for l in ((try? String(contentsOfFile: f, encoding: .utf8)) ?? "").split(separator: "\n") { let t = Date(), r = await Sense.shared.read(String(l), doors, ronin.cfg.small, wait: 20); print("sense\t\(l)\t\(r.map { "\($0.act)" } ?? "other")\t\(Int(Date().timeIntervalSince(t) * 1000))") }; Sense.shared.quit()
        }
        // "--clicks LIST": each line "window file|what was said", in the folder of LIST. Only says what the hand would do there; nothing is done.
        if let f = value("--clicks") {
            let p = SmallModel(from: "ours"), d = URL(filePath: f).deletingLastPathComponent(); _ = await Sense.shared.hand("hello", "", p); try? await Task.sleep(for: .seconds(4))
            for l in ((try? String(contentsOfFile: f, encoding: .utf8)) ?? "").split(separator: "\n") {
                let x = l.split(separator: "|", maxSplits: 2).map(String.init); guard x.count > 1, let w = try? String(contentsOf: d.appending(path: x[0] + ".txt"), encoding: .utf8) else { continue }
                let t = Date(), r = await Sense.shared.hand(x[1], w, p), ms = Int(Date().timeIntervalSince(t) * 1000); var risky = false; if case .click(_, let n)? = r?.hand { risky = Private.final(n) || Screen.serious(n) }
                print("click\t\(l)\t\(r.map { $0.sure < 0.8 ? "unsure" : risky ? "risky: \($0.hand)" : "\($0.hand)" } ?? "none")\t\(ms)")
            }; Sense.shared.quit()
        }
        if args.contains("--near") { if let p = value("--ports") { Near.ports = p.components(separatedBy: ",").compactMap { Int($0).map { ($0, "Model server") } } }; for f in await Near.look() { print("found", f.name, "|", f.place, "|", f.url, "|", f.models.joined(separator: ", ")) } }
        // Whether a key survives an update: "make" with one build, "read" with the next. macOS may not put up a question while this runs.
        if let w = value("--keytest") {
            var m = Mind(); m.id = "test"; m.url = "https://keytest.invalid/v1"; m.name = "test"; if let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "SecKeychainSetUserInteractionAllowed") { _ = unsafeBitCast(f, to: (@convention(c) (UInt8) -> Int32).self)(0) }
            switch w { case "make": print("key", Keys.save("made-up-key-123", m) ?? "saved"); case "read": print("key", Keys.read(m) == "made-up-key-123" ? "read" : "NOT readable"); default: Keys.forget(m); print("key", Keys.read(m) == nil ? "gone" : "STILL there") }
        }
    }
    /// He himself, on the real screen, for filming: each sound file 1.wav, 2.wav … that appears in the folder is heard as if it came from the microphone, and he answers aloud. times.txt says when each thing happened. A file called stop ends it.
    func film() async {
        guard let dir = value("--film") else { return }; func nap(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }; func there(_ n: String) -> Bool { FileManager.default.fileExists(atPath: dir + "/" + n) }
        func note(_ s: String) { let l = "\(Date().timeIntervalSince1970) \(s.replacingOccurrences(of: "\n", with: " "))\n"; if let h = FileHandle(forWritingAtPath: dir + "/times.txt") { h.seekToEndOfFile(); h.write(Data(l.utf8)); try? h.close() } else { try? l.write(toFile: dir + "/times.txt", atomically: true, encoding: .utf8) } }
        Config.frozen = true; await brains(); ronin.cfg.speak = true; ronin.brain.wake(ronin.cfg); defer { NSApp.terminate(nil) }; note("ready"); var n = 1
        while !there("stop") {
            guard there("\(n).wav") else { await nap(0.1); continue }
            await nap(0.3); let before = ronin.you; note("\(n) speaks"); ronin.beginLive(file: URL(filePath: dir + "/\(n).wav")); let t = Date()
            while ronin.you == before, Date().timeIntervalSince(t) < 25 { await nap(0.03) }
            note("\(n) heard \(ronin.you)"); ronin.endLive()
            while ronin.busy { await nap(0.05) }; note("\(n) answers \(ronin.reply)"); await ronin.finished(); note("\(n) done"); n += 1
        }
    }
    /// Shows him for real and writes pictures of the icon and panel, for checking without anyone at the Mac.
    func demo() async {
        guard let out = value("--demo") else { return }; func nap(_ s: Double) async { try? await Task.sleep(for: .seconds(s)) }
        var log = "hotkey \(hot != nil)\nready \(memoryMB()) MB\n"; await nap(1); snap(out + "/1-idle.png")
        ronin.startTyping(); ronin.set(.listening); ronin.pulse.level = 0.7; ronin.heard = "find me a good ramen place near"; await nap(0.6); snap(out + "/2-listening.png"); ronin.heard = ""
        if let d = value("--do") { ronin.handle(d); for _ in 0..<160 { await nap(0.25); if !ronin.busy { break } }; await nap(0.5); snap(out + "/3-answer.png"); log += "with the answer: \(ronin.mood.rawValue)\n"; await ronin.finished(); await nap(0.4); log += "afterwards: \(ronin.mood.rawValue)\n"; log += "after an answer \(memoryMB()) MB, voice helper \(ronin.voice.hostMB) MB\n" }
        ronin.voice.stop(); Task { _ = await ronin.confirm("Click \"Send\" in Mail?", "Re: dinner on Friday") }; await nap(0.8); snap(out + "/4-asking.png"); ronin.decide(false); ronin.close(); await nap(0.3)
        openSettings(); await nap(1); if let v = settings?.contentView, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) { v.cacheDisplay(in: v.bounds, to: rep); try? rep.representation(using: .png, properties: [:])?.write(to: URL(filePath: out + "/5-settings.png")) }
        try? log.write(toFile: out + "/status.txt", atomically: true, encoding: .utf8); NSApp.terminate(nil)
    }
    func snap(_ path: String) {
        func pic(_ v: NSView?) -> NSImage? { guard let v, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return nil }; v.cacheDisplay(in: v.bounds, to: rep); let i = NSImage(size: v.bounds.size); i.addRepresentation(rep); return i }
        let a = pic(icon.contentView), c = ronin.open ? pic(card.contentView) : nil, h = max(tall + 84, 200)
        let img = NSImage(size: NSSize(width: 420, height: h), flipped: false) { r in
            NSGradient(colors: [NSColor(red: 0.62, green: 0.7, blue: 0.78, alpha: 1), NSColor(red: 0.3, green: 0.36, blue: 0.46, alpha: 1)])!.draw(in: r, angle: -60)
            a?.draw(in: NSRect(x: 360, y: 16, width: 44, height: 44)); c?.draw(in: NSRect(x: 74, y: 68, width: 330, height: self.tall)); return true
        }
        if let t = img.tiffRepresentation, let b = NSBitmapImageRep(data: t), let p = b.representation(using: .png, properties: [:]) { try? p.write(to: URL(filePath: path)) }
    }
    #endif
}
