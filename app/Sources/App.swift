import AppKit
import Carbon.HIToolbox
import SwiftUI

@main struct Main {
    static func main() {
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--voice-host" { VoiceHost.serve(URL(filePath: CommandLine.arguments[2])) }
        let a = Array(CommandLine.arguments.dropFirst()), app = NSApplication.shared
        MainActor.assumeIsolated {
            let d = Delegate(a); app.delegate = d
            app.setActivationPolicy(.accessory); withExtendedLifetime(d) { app.run() }
        }
    }
}

@MainActor final class Delegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    let args: [String], res = Bundle.main.resourceURL!
    var ronin: Ronin!, avatar: Avatar!, card: KeyPanel!, item: NSStatusItem!, hot: EventHotKeyRef?, pressed: Date?, holding = false
    init(_ a: [String]) { args = a }
    func value(_ f: String) -> String? { args.firstIndex(of: f).flatMap { $0 + 1 < args.count ? args[$0 + 1] : nil } }

    func applicationDidFinishLaunching(_ n: Notification) {
        ronin = Ronin(resources: res)
        if args.contains(where: { ["--ask", "--say", "--hear", "--tool", "--tools", "--memory"].contains($0) }) { Task { await headless() }; return }
        if !args.contains("--demo"), NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "").count > 1 { NSApp.terminate(nil); return }
        ronin.voice.silent = args.contains("--quiet")
        avatar = Avatar(root: res.appending(path: "web")); avatar.show(true)
        card = KeyPanel(contentRect: NSRect(x: 0, y: 0, width: 340, height: 560), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        card.isOpaque = false; card.backgroundColor = .clear; card.hasShadow = false; card.level = .statusBar; card.hidesOnDeactivate = false; card.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        card.contentView = NSHostingView(rootView: Card(r: ronin)); card.onEscape = { [weak self] in self?.ronin.close() }
        ronin.onMood = { [weak self] m in self?.avatar.state(m.rawValue) }
        ronin.onLevel = { [weak self] v in self?.avatar.js("level(\(v))") }
        ronin.onOpen = { [weak self] v in guard let self else { return }; if v { self.place(); self.card.orderFrontRegardless() } else { self.card.orderOut(nil) } }
        place(); menus(); hotkey()
        NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.place() } }
        if args.contains("--demo") { Task { await demo() } }
    }
    func place() { avatar.place(); let f = avatar.panel.frame; card.setFrameOrigin(NSPoint(x: f.minX - 340 + 45, y: f.minY + 12)) }

    // MARK: Control+Option+Space. Hold to talk, tap to type.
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
    func up() { pressed = nil; if holding { holding = false; ronin.endListening() } else if ronin.typing && ronin.open { ronin.close() } else { type() } }
    @objc func type() { ronin.startTyping(); card.makeKeyAndOrderFront(nil) }

    // MARK: menus
    func menus() {
        // A main menu is needed for ⌘C, ⌘V and ⌘A to work in the typing box.
        let main = NSMenu(), e = NSMenuItem(), edit = NSMenu(title: "Edit"); main.addItem(NSMenuItem()); main.items[0].submenu = NSMenu(); main.addItem(e); e.submenu = edit
        for (t, s, k) in [("Undo", "undo:", "z"), ("Cut", "cut:", "x"), ("Copy", "copy:", "c"), ("Paste", "paste:", "v"), ("Select All", "selectAll:", "a")] { edit.addItem(withTitle: t, action: Selector((s)), keyEquivalent: k) }
        NSApp.mainMenu = main
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength); item.button?.image = NSImage(systemSymbolName: "theatermasks.fill", accessibilityDescription: "Ronin"); let m = NSMenu(); m.delegate = self; item.menu = m
    }
    func menuNeedsUpdate(_ m: NSMenu) {
        m.removeAllItems()
        func add(_ t: String, _ a: Selector, on: Bool = false, tag: Int = 0, to: NSMenu? = nil) { let i = NSMenuItem(title: t, action: a, keyEquivalent: ""); i.target = self; i.state = on ? .on : .off; i.tag = tag; (to ?? m).addItem(i) }
        m.addItem(withTitle: "Hold ⌃⌥Space to talk, tap to type", action: nil, keyEquivalent: ""); m.addItem(.separator())
        add("Type to Ronin…", #selector(type)); add("Stop", #selector(halt)); add(avatar.panel.isVisible ? "Hide Ronin" : "Show Ronin", #selector(toggleShow)); m.addItem(.separator())
        add("Use DeepSeek on the DGX", #selector(toggleBrain), on: ronin.cfg.brainOn); add("Speak out loud", #selector(toggleVoice), on: ronin.cfg.speak)
        let v = NSMenu(); for (t, s) in [("A: deepest", 6), ("B: deep", 9), ("C: higher, faster", 7)] { add(t, #selector(pickVoice(_:)), on: ronin.cfg.voice == s, tag: s, to: v) }; v.addItem(.separator()); add("Metallic edge", #selector(toggleMetal), on: ronin.cfg.metallic, to: v)
        let vi = NSMenuItem(title: "Voice", action: nil, keyEquivalent: ""); vi.submenu = v; m.addItem(vi); m.addItem(.separator())
        add("Open settings folder", #selector(folder)); m.addItem(withTitle: "Quit Ronin", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }
    @objc func halt() { ronin.stop() }
    @objc func toggleShow() { avatar.show(!avatar.panel.isVisible) }
    @objc func toggleBrain() { ronin.cfg.brainOn.toggle() }
    @objc func toggleVoice() { ronin.cfg.speak.toggle(); if !ronin.cfg.speak { ronin.voice.stop() } }
    @objc func toggleMetal() { ronin.cfg.metallic.toggle(); ronin.voice.say("This is how I sound now.", ronin.cfg) }
    @objc func pickVoice(_ i: NSMenuItem) { ronin.cfg.voice = i.tag; ronin.voice.say("This is how I sound now.", ronin.cfg) }
    @objc func folder() { ronin.cfg.save(); NSWorkspace.shared.open(Config.dir) }

    // MARK: test modes
    func headless() async {
        setvbuf(stdout, nil, _IOLBF, 0); ronin.headless = true; ronin.cfg.brainOn = false
        if let b = value("--brain") { ronin.cfg.brainURL = b; ronin.cfg.brainOn = true }
        if let t = value("--say"), let o = value("--out") { let took = ronin.voice.render(t, ronin.cfg, to: URL(filePath: o)); print("made in", took ?? -1) }
        if let f = value("--hear") { do { print("heard:", try await ronin.ear.hear(file: URL(filePath: f), hints: ["Ronin"] + Mac.apps().map(\.name))) } catch { print("hearing failed:", error) } }
        if args.contains("--memory") {
            let u = FileManager.default.temporaryDirectory.appending(path: "ronin-mem.wav"); print("start", memoryMB())
            for _ in 0..<2 { _ = ronin.voice.render("The voice model is loaded, and I am speaking one full sentence.", ronin.cfg, to: u); print("voice loaded", memoryMB(), "+ helper", ronin.voice.hostMB); ronin.voice.dropNow(); print("voice dropped", memoryMB(), "+ helper", ronin.voice.hostMB) }
        }
        ronin.agree = args.contains("--yes")
        if args.contains("--tools"), let d = try? JSONSerialization.data(withJSONObject: Tools.all.map(\.schema), options: [.prettyPrinted, .sortedKeys]) { print(String(decoding: d, as: UTF8.self)) }
        for (i, x) in args.enumerated() where x == "--tool" && i + 2 < args.count { print("\(args[i + 1]) ->", (await Tools.call(args[i + 1], args[i + 2], ronin.brain)).prefix(400)) }
        for (i, x) in args.enumerated() where x == "--ask" && i + 1 < args.count {
            print("YOU:", args[i + 1]); let t = Date(); ronin.hits = []; ronin.reply = ""; await ronin.work(args[i + 1])
            print("RONIN:", ronin.reply); ronin.hits.prefix(3).forEach { print("   -", $0.title, "|", $0.isFile ? "file" : $0.target) }; print(String(format: "  (%.2fs)", Date().timeIntervalSince(t)))
        }
        exit(0)
    }
    /// Shows him for real and writes pictures of both windows, for checking without anyone at the Mac.
    func demo() async {
        guard let out = value("--demo") else { return }
        ronin.headless = false; for _ in 0..<60 where avatar.status == "loading" { try? await Task.sleep(for: .milliseconds(250)) }
        try? "status: \(avatar.status)\nhotkey: \(hot != nil)\nwindow: \(card.windowNumber) \(avatar.panel.windowNumber)\n".write(toFile: out + "/status.txt", atomically: true, encoding: .utf8)
        func mem(_ s: String) { let l = "\(s) \(memoryMB()) MB, voice helper \(ronin.voice.hostMB) MB\n"; print(l); if let h = FileHandle(forWritingAtPath: out + "/status.txt") { h.seekToEndOfFile(); h.write(Data(l.utf8)) } }
        mem("ready")
        try? await Task.sleep(for: .seconds(2)); mem("before pictures"); await snap(out + "/1-idle.png")
        ronin.handle(value("--do") ?? "search latest Swift version"); for i in 0..<40 { try? await Task.sleep(for: .milliseconds(250)); if ronin.mood == .speaking || i == 39 { break } }
        try? await Task.sleep(for: .seconds(1)); await snap(out + "/2-speaking.png")
        mem("speaking"); while ronin.voice.busy { try? await Task.sleep(for: .milliseconds(200)) }
        Task { _ = await ronin.confirm("Run this command?", "git -C ~/Projects/Hum status --short") }
        try? await Task.sleep(for: .seconds(2)); await snap(out + "/3-asking.png"); ronin.decide(false); type(); try? await Task.sleep(for: .seconds(1)); await snap(out + "/4-typing.png")
        ronin.close(); ronin.set(.working); try? await Task.sleep(for: .seconds(2)); await snap(out + "/5-working.png"); ronin.set(.idle)
        mem("after pictures"); ronin.voice.dropNow(); mem("voice dropped")
        // Draw at the normal idle rate by hand for a while, so memory and processor use can be measured even on a locked Mac.
        try? "measure".write(toFile: out + "/measure.txt", atomically: true, encoding: .utf8)
        for _ in 0..<(15 * 25) { avatar.js("tick()"); try? await Task.sleep(for: .milliseconds(66)) }
    }
    func snap(_ path: String) async {
        if args.contains("--no-pictures") { return }
        guard let u = try? await avatar.web.evaluateJavaScript("window.ronin.shot('\(ronin.mood.rawValue)')") as? String, let d = Data(base64Encoded: String(u.dropFirst(22))), let a = NSImage(data: d), let v = card.contentView, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return }
        v.cacheDisplay(in: v.bounds, to: rep); let c = NSImage(size: v.bounds.size); c.addRepresentation(rep); let open = ronin.open
        let img = NSImage(size: NSSize(width: 640, height: 580), flipped: false) { r in
            NSGradient(colors: [NSColor(red: 0.55, green: 0.62, blue: 0.72, alpha: 1), NSColor(red: 0.2, green: 0.25, blue: 0.36, alpha: 1)])!.draw(in: r, angle: -60)
            a.draw(in: NSRect(x: 300, y: 0, width: 340, height: 460)); if open { c.draw(in: NSRect(x: 5, y: 12, width: 340, height: 560)) }; return true
        }
        if let t = img.tiffRepresentation, let b = NSBitmapImageRep(data: t), let p = b.representation(using: .png, properties: [:]) { try? p.write(to: URL(filePath: path)) }
    }
}
