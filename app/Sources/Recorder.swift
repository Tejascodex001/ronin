import AppKit

/// Records the screen with the recorder that is part of macOS, and ends a recording, also one the user began themselves.
@MainActor enum Recorder {
    private static var p: Process?, file: URL?, began = Date()
    static var on: Bool { p?.isRunning == true }
    /// Where the user's own recordings go.
    static var folder: URL {
        if let t = Config.trial { return t }
        let s = (CFPreferencesCopyAppValue("location" as CFString, "com.apple.screencapture" as CFString) as? String).map { URL(filePath: ($0 as NSString).expandingTildeInPath) }
        if let s, Mac.isFolder(s) { return s }; return URL(filePath: NSHomeDirectory() + "/Desktop")
    }
    static func start(sound: Bool = false) async -> String {
        if on { return "I'm already recording the screen." }
        if Config.trial == nil, !CGPreflightScreenCaptureAccess() { CGRequestScreenCaptureAccess(); return "I may not record the screen yet. Allow Ronin in System Settings, Privacy & Security, Screen Recording." }
        let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd 'at' HH.mm.ss"
        let u = folder.appending(path: "Screen Recording \(f.string(from: Date())).mov"), x = Process()
        x.executableURL = URL(filePath: "/usr/sbin/screencapture"); x.arguments = ["-v", "-k", "-x"] + (sound ? ["-g"] : []) + [u.path]
        x.standardInput = FileHandle.nullDevice; x.standardOutput = FileHandle.nullDevice; x.standardError = FileHandle.nullDevice
        do { try x.run() } catch { return "The recorder didn't start: \(error.localizedDescription)" }
        // Four hours at most, so one that was forgotten doesn't fill the disk. The recorder's own time limit would throw the film away when it is stopped sooner.
        Task { try? await Task.sleep(for: .seconds(14_400)); if p === x { _ = await stop() } }
        if Config.trial == nil { try? "\(x.processIdentifier)".write(to: note, atomically: true, encoding: .utf8) }
        p = x; file = u; began = Date(); try? await Task.sleep(for: .milliseconds(900))
        guard x.isRunning else { p = nil; return "The recorder stopped at once, so nothing is being recorded." }
        return "Recording the whole screen\(sound ? " with the microphone" : ", without sound"). Say \"stop the recording\" when you're done."
    }
    static func stop() async -> String {
        if let x = p, let u = file {
            p = nil; guard x.isRunning else { return "The recording had ended already\(FileManager.default.fileExists(atPath: u.path) ? ". It's in \(u.deletingLastPathComponent().lastPathComponent)" : "")." }
            let n = Int(Date().timeIntervalSince(began)); x.interrupt()
            // On a busy Mac it can miss the first word, and saving a long film takes a while.
            for i in 1..<300 where x.isRunning { if i % 20 == 0 { x.interrupt() }; try? await Task.sleep(for: .milliseconds(100)) }
            guard !x.isRunning, FileManager.default.fileExists(atPath: u.path) else { return "The recorder didn't save the recording." }
            last = u; return "Stopped. \(n < 60 ? "\(n) seconds" : "\(n / 60) minutes \(n % 60) seconds") are saved in \(u.deletingLastPathComponent().lastPathComponent)."
        }
        // One the user began with the Mac's own tool, which ends with this shortcut.
        guard Config.trial == nil, !(await run("/usr/bin/pgrep", ["-x", "screencaptureui|screencapture"], timeout: 5)).out.trimmed.isEmpty else { return "Nothing is being recorded right now." }
        let before = newest(); guard AXIsProcessTrusted(), let d = CGEvent(keyboardEventSource: nil, virtualKey: 53, keyDown: true), let e = CGEvent(keyboardEventSource: nil, virtualKey: 53, keyDown: false) else { return "I can't press the stop button for you. Press Command, Control and Escape." }
        for x in [d, e] { x.flags = [.maskCommand, .maskControl]; x.post(tap: .cghidEventTap) }
        for _ in 0..<60 { try? await Task.sleep(for: .milliseconds(250)); if let u = newest(), u != before { last = u; return "Stopped. It's saved in \(u.deletingLastPathComponent().lastPathComponent) as \(u.lastPathComponent)." } }
        return "I sent the stop command, but no new recording has appeared in \(folder.lastPathComponent)."
    }
    /// The last recording he ended, for "open that video".
    private(set) static var last: URL?
    private static func newest() -> URL? {
        let l = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.contentModificationDateKey], options: .skipsHiddenFiles)) ?? []
        func d(_ u: URL) -> Date { (try? u.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast }
        return l.filter { ["mov", "mp4"].contains($0.pathExtension.lowercased()) }.max { d($0) < d($1) }
    }
    private static let note = Config.dir.appending(path: "recording")
    /// At the start: if he broke off in the middle of a recording, the recorder is still filming. It is ended, and the film kept.
    static func tidy() async {
        guard let s = try? String(contentsOf: note, encoding: .utf8) else { return }; try? FileManager.default.removeItem(at: note)
        guard let n = Int32(s.trimmed), n > 1, (await run("/bin/ps", ["-o", "command=", "-p", "\(n)"], timeout: 5)).out.hasPrefix("/usr/sbin/screencapture -v -k -x") else { return }
        for _ in 0..<10 { guard kill(n, SIGINT) == 0 else { return }; try? await Task.sleep(for: .seconds(1)) }
    }
    /// Ronin ends: the recording is saved, not lost.
    static func quit() { guard let x = p, x.isRunning else { return }; p = nil; for i in 0..<200 { guard x.isRunning else { return }; if i % 20 == 0 { x.interrupt() }; usleep(50_000) }; x.terminate() }

    /// "Start recording my screen", "stop the video recording": 1 to begin, 0 to end, nil for anything else.
    static func meant(_ t: String) -> Bool? {
        let what = "(?:the |a |my |this |that |new )*(?:(?:screen|video|display)[ -]?)*record(?:ing|er)?(?: (?:of )?(?:a |the |my |this )*(?:screen|video|display))?"
        if t.groups("^(?:start|begin) \(what)$") != nil || t.groups("^record (?:the |my |this )?(?:whole |entire )?(?:screen|display)$") != nil { return true }
        if t.groups("^(?:stop|end|finish) \(what)$") != nil { return false }; return nil
    }
}
