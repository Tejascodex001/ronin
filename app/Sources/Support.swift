import Foundation

/// Settings, kept in ~/Library/Application Support/Ronin/config.json.
struct Config: Codable {
    /// The brains, first choice first. The next one answers when the one before it can't be reached.
    var minds = Mind.first()
    var coder = "claudeAgent", coderModel = "claude-opus-5-6"   // for new T3 Code threads, and for coding here
    var coding = "ask"       // who does the programming: "ask" me which Claude, "same" brain as everything else, or the id of one
    var long = "ask"         // the same for long jobs, and when he is stuck
    var listen = true        // opening him also switches the microphone on, hands-free
    var spot: [Double]? = nil   // where you dragged the icon to
    var speak = false        // most people would rather read
    var speakAll = false     // or else only the short result
    var voice = 6            // Supertonic speaker: 6 = A, 9 = B, 7 = C
    var voiceFrom = "ronin"  // "ronin" is the small one that comes with him, "mac" a voice of the Mac, "server" your own
    var macVoice = "", voiceURL = "", voiceModel = "", voiceName = ""
    var pitch = 0.96
    var metallic = true
    var showSteps = true     // the small "Running a command" lines in the panel
    var small = SmallModel() // the small model that helps the fixed rules, see Sense
    var welcomed = false     // the "Set up" page was gone through
    var overdrive = false    // asks nothing and goes everywhere, see Overdrive
    var pointer = 1.0        // his own pointer: 0 is off, 1 normal, 2 slow
    var lend = false         // other agents may use his eyes and hands, see Lend
    var talk = ""            // live talk: which model hears and sees all the time, or empty for off, see Live
    var updates = true       // looks for new versions once a day, see Update
    var onlyMe = false       // hands-free he only listens to your voice, see Owner

    static let dir = FileManager.default.homeDirectoryForCurrentUser.appending(path: "Library/Application Support/Ronin")
    static let file = dir.appending(path: "config.json")
    /// For the test bench only: memory, notes and old copies go to this folder, and nothing shows on the screen or leaves the Mac. The real app has no such switch.
    #if RONIN_TEST
    static let trial: URL? = Set(CommandLine.arguments).isDisjoint(with: ["--ask", "--tool", "--remote", "--talk", "--live"]) ? nil : ProcessInfo.processInfo.environment["RONIN_TRIAL"].map { URL(filePath: $0) }
    /// For a test in a practice window: he has only his eyes and hands, and only in this one program. Nothing else on the Mac can be reached.
    static let only: pid_t? = ProcessInfo.processInfo.environment["RONIN_ONLY"].flatMap { pid_t($0) }
    /// What a look at the screen shows in the test bench.
    static let staged = ProcessInfo.processInfo.environment["RONIN_SCREEN"] != nil
    static let screen = ProcessInfo.processInfo.environment["RONIN_SCREEN"] ?? "Done."
    #else
    static let trial: URL? = nil
    static let only: pid_t? = nil
    static let staged = false
    static let screen = "Done."
    #endif
    static let memory = (trial ?? dir).appending(path: "memory.md")
    /// Settings, memory and words are nobody else's business: other accounts on this Mac can't look into the folder.
    static func lock() { let m = FileManager.default; try? m.createDirectory(at: dir, withIntermediateDirectories: true); try? m.setAttributes([.posixPermissions: 0o700], ofItemAtPath: dir.path) }
    init() {}
    init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self), z = Config()
        minds = try c.decodeIfPresent([Mind].self, forKey: .minds) ?? Config.old(d) ?? z.minds
        speak = try c.decodeIfPresent(Bool.self, forKey: .speak) ?? z.speak
        speakAll = try c.decodeIfPresent(Bool.self, forKey: .speakAll) ?? z.speakAll
        voiceFrom = try c.decodeIfPresent(String.self, forKey: .voiceFrom) ?? z.voiceFrom; macVoice = try c.decodeIfPresent(String.self, forKey: .macVoice) ?? z.macVoice
        voiceURL = try c.decodeIfPresent(String.self, forKey: .voiceURL) ?? z.voiceURL; voiceModel = try c.decodeIfPresent(String.self, forKey: .voiceModel) ?? z.voiceModel; voiceName = try c.decodeIfPresent(String.self, forKey: .voiceName) ?? z.voiceName
        voice = try c.decodeIfPresent(Int.self, forKey: .voice) ?? z.voice
        pitch = try c.decodeIfPresent(Double.self, forKey: .pitch) ?? z.pitch
        metallic = try c.decodeIfPresent(Bool.self, forKey: .metallic) ?? z.metallic
        coder = try c.decodeIfPresent(String.self, forKey: .coder) ?? z.coder
        coderModel = try c.decodeIfPresent(String.self, forKey: .coderModel) ?? z.coderModel
        long = try c.decodeIfPresent(String.self, forKey: .long) ?? z.long
        coding = try c.decodeIfPresent(String.self, forKey: .coding) ?? z.coding
        listen = try c.decodeIfPresent(Bool.self, forKey: .listen) ?? z.listen
        spot = try c.decodeIfPresent([Double].self, forKey: .spot)
        showSteps = try c.decodeIfPresent(Bool.self, forKey: .showSteps) ?? z.showSteps
        // Before there was a choice, there was one switch, on from the start, and one model.
        small = try c.decodeIfPresent(SmallModel.self, forKey: .small) ?? SmallModel(from: (try? d.container(keyedBy: Was.self).decodeIfPresent(Bool.self, forKey: .sense)) == false ? "off" : FileManager.default.fileExists(atPath: Sense.ours.path) ? "ours" : "")
        welcomed = try c.decodeIfPresent(Bool.self, forKey: .welcomed) ?? !minds.isEmpty
        overdrive = try c.decodeIfPresent(Bool.self, forKey: .overdrive) ?? z.overdrive
        pointer = try c.decodeIfPresent(Double.self, forKey: .pointer) ?? z.pointer
        lend = try c.decodeIfPresent(Bool.self, forKey: .lend) ?? z.lend
        onlyMe = try c.decodeIfPresent(Bool.self, forKey: .onlyMe) ?? z.onlyMe; updates = try c.decodeIfPresent(Bool.self, forKey: .updates) ?? z.updates; talk = try c.decodeIfPresent(String.self, forKey: .talk) ?? z.talk
    }
    private enum Was: String, CodingKey { case sense }
    /// Settings from before there was a list: one DeepSeek server, and Claude behind it. Both come over with their models, switches and "ask me" choices.
    private enum Old: String, CodingKey, CaseIterable { case brainURL, model, brainOn, claudeBackup, claude, claudeModel, askDeep, askClaude }
    private static func old(_ d: Decoder) -> [Mind]? {
        guard let c = try? d.container(keyedBy: Old.self), !c.allKeys.isEmpty else { return nil }
        func text(_ k: Old) -> String? { try? c.decodeIfPresent(String.self, forKey: k) }
        func yes(_ k: Old) -> Bool? { try? c.decodeIfPresent(Bool.self, forKey: k) }
        var a = Mind.deepseek(text(.brainURL) ?? Bundle.main.object(forInfoDictionaryKey: "RoninBrain") as? String ?? ""), b = Mind.claude()
        a.model = text(.model) ?? a.model; a.on = yes(.brainOn) ?? true; a.ask = text(.askDeep) ?? "never"
        b.account = text(.claude) ?? b.account; b.model = text(.claudeModel) ?? b.model; b.on = yes(.claudeBackup) ?? true; b.ask = text(.askClaude) ?? "never"
        return a.url.isEmpty ? [b] : [a, b]
    }
    static func load(_ f: URL = file) -> Config { trial != nil ? Config() : (try? JSONDecoder().decode(Config.self, from: Data(contentsOf: f))) ?? Config() }
    /// While he is filmed his settings are changed for the film only.
    nonisolated(unsafe) static var frozen = false
    func save() {
        try? FileManager.default.createDirectory(at: Config.dir, withIntermediateDirectories: true)
        let e = JSONEncoder(); e.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        // Before the list of brains is written for the first time, the old file is put aside, so going back to an older Ronin loses nothing.
        if let d = try? Data(contentsOf: Config.file), let j = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any], j["minds"] == nil { try? d.write(to: Config.dir.appending(path: "config.before-brains.json")) }
        try? e.encode(self).write(to: Config.file, options: .atomic)
    }
}

/// Lets only the first of several finishers answer.
final class Once: @unchecked Sendable {
    private let lock = NSLock(); private var used = false
    func first() -> Bool { lock.withLock { defer { used = true }; return !used } }
}

/// Runs `work`, giving up after `seconds` (a permission prompt may sit unanswered).
func within<T: Sendable>(_ seconds: Double, _ work: @escaping @Sendable () async -> T?) async -> T? {
    let once = Once()
    return await withCheckedContinuation { c in
        let t = Task { let v = await work(); if once.first() { c.resume(returning: v) } }
        DispatchQueue.global().asyncAfter(deadline: .now() + seconds) { if once.first() { t.cancel(); c.resume(returning: nil) } }
    }
}

/// Waits for `work`, but leaves at once when the surrounding task is cancelled. The work is told to stop too.
@MainActor func unlessCut(_ work: @escaping @MainActor () async -> String) async throws -> String {
    let (s, c) = AsyncStream.makeStream(of: String.self), t = Task { @MainActor in c.yield(await work()); c.finish() }
    for await v in s { try Task.checkCancellation(); return v }
    t.cancel(); throw CancellationError()
}

final class Buffer: @unchecked Sendable {
    private let lock = NSLock(); private var d = Data(), end = Data(), lost = 0
    /// Keeps the first `cap` bytes, and with `tail` also the last ones: errors are usually said at the end.
    func add(_ x: Data, cap: Int, tail: Int = 0) {
        lock.withLock {
            let n = max(0, min(x.count, cap - d.count)); d.append(x.prefix(n)); guard tail > 0, n < x.count else { return }
            end.append(x.dropFirst(n)); if end.count > tail * 2 { lost += end.count - tail; end = Data(end.suffix(tail)) }
        }
    }
    var text: String { lock.withLock { String(decoding: d, as: UTF8.self) + (lost > 0 ? "\n[… \(lost) characters left out here …]\n" : "") + String(decoding: end, as: UTF8.self) } }
}

struct Ran: Sendable { var code: Int32; var out: String; var err = ""; var timedOut = false; var left = false }

let searchPath = "/opt/homebrew/bin:/usr/local/bin:\(NSHomeDirectory())/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
/// Only the basics, so nothing left over from whatever started Ronin can change how `claude` or `t3` behave.
func cleanEnvironment() -> [String: String] {
    var e = ProcessInfo.processInfo.environment.filter { ["HOME", "USER", "LOGNAME", "TMPDIR", "LANG", "SHELL", "SSH_AUTH_SOCK"].contains($0.key) }
    e["PATH"] = searchPath; e["LANG"] = e["LANG"] ?? "en_US.UTF-8"; return e
}

/// Starts a program with a list of arguments. Nothing goes through a shell unless the program is one.
func run(_ exe: String, _ args: [String], cwd: URL? = nil, timeout: Double = 20, cap: Int = 60_000, tail: Int = 0, input: String? = nil, clean: Bool = false, tidy: Bool = false, low: Bool = false, env more: [String: String] = [:]) async -> Ran {
    if Task.isCancelled { return Ran(code: -3, out: "Stopped.") }
    let p = Process()
    // Being cut off also ends the program, and whatever it started.
    return await withTaskCancellationHandler { await withCheckedContinuation { c in
        let pipe = Pipe(), buf = Buffer(), once = Once(), errPipe = Pipe(), errs = Buffer(), feed = Pipe()
        p.executableURL = URL(filePath: exe); p.arguments = args; p.currentDirectoryURL = cwd
        // Never the whole environment: whatever started Ronin may have keys in it.
        var env = cleanEnvironment(); env.merge(more) { $1 }
        // A clean run keeps what the program prints as its answer apart from its warnings.
        p.environment = env; p.standardOutput = pipe; p.standardError = clean ? errPipe : pipe; p.standardInput = input == nil ? FileHandle.nullDevice : feed
        if clean { errPipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { errs.add(d, cap: 8000) } } }
        pipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { buf.add(d, cap: cap, tail: tail) } }
        p.terminationHandler = { q in
            DispatchQueue.global().asyncAfter(deadline: .now() + 0.08) {
                // `tidy`: nothing the program left running in the background outlives it.
                let left = tidy && kill(-q.processIdentifier, 0) == 0; if left { end(group: q.processIdentifier) }
                if once.first() { c.resume(returning: Ran(code: q.terminationStatus, out: buf.text, err: errs.text, left: left)) }
            }
        }
        do { try p.run() } catch { if once.first() { c.resume(returning: Ran(code: -1, out: error.localizedDescription)) }; return }
        // Work he starts by himself lets everything you do go first. On a Mac with nothing else to do it is as fast as ever.
        if low { setpriority(PRIO_PROCESS, id_t(p.processIdentifier), 10) }
        if let input { let w = feed.fileHandleForWriting; _ = fcntl(w.fileDescriptor, F_SETNOSIGPIPE, 1); DispatchQueue.global().async { try? w.write(contentsOf: Data(input.utf8)); try? w.close() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout) {
            guard p.isRunning else { return }
            end(p)
            if once.first() { c.resume(returning: Ran(code: -2, out: buf.text, err: errs.text, timedOut: true)) }
        }
    } } onCancel: { end(p) }
}
/// Ends a program and everything it started. A program started here leads its own group, and children that made a group of their own are looked up.
func end(_ p: Process) { if p.isRunning { end(group: p.processIdentifier) } }
/// Every program that one started, and the ones those started.
func family(_ p: Int32) -> [Int32] {
    var l = [Int32](repeating: 0, count: 512); let n = proc_listchildpids(p, &l, Int32(l.count * 4)); return n > 0 ? l.prefix(Int(n)).filter { $0 > 1 }.flatMap { [$0] + family($0) } : []
}
func end(group pid: Int32) {
    guard pid > 1 else { return }
    let all = [pid] + family(pid); kill(-pid, SIGTERM); all.forEach { kill($0, SIGTERM) }
    DispatchQueue.global().asyncAfter(deadline: .now() + 2) { kill(-pid, SIGKILL); all.forEach { if getpgid($0) == pid || getppid(of: $0) != nil { kill($0, SIGKILL) } } }
}
/// The parent of a program, or nil when it is gone.
private func getppid(of pid: Int32) -> Int32? { var i = proc_bsdinfo(); return proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &i, Int32(MemoryLayout<proc_bsdinfo>.size)) > 0 ? Int32(i.pbi_ppid) : nil }

extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
    /// Regex groups of the first match, ignoring case; nil when there is none.
    func groups(_ pattern: String) -> [String]? {
        guard let r = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]),
              let m = r.firstMatch(in: self, range: NSRange(startIndex..., in: self)) else { return nil }
        return (0..<m.numberOfRanges).map { Range(m.range(at: $0), in: self).map { String(self[$0]) } ?? "" }
    }
    func replacing(regex: String, with s: String) -> String { replacingOccurrences(of: regex, with: s, options: [.regularExpression, .caseInsensitive]) }
}

/// A process's memory as Activity Monitor counts it, in MB.
func memoryMB(_ pid: Int32 = getpid()) -> Int {
    var r = rusage_info_v4(); let ok = withUnsafeMutablePointer(to: &r) { $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) } }
    return ok == 0 ? Int(r.ri_phys_footprint / 1_000_000) : -1
}

/// Places for results that arrive from several threads.
final class Slots: @unchecked Sendable {
    private let lock = NSLock(); private var a: [String]
    init(_ n: Int) { a = Array(repeating: "", count: n) }
    func set(_ i: Int, _ s: String) { lock.withLock { a[i] = s } }
    var all: [String] { lock.withLock { a } }
}

/// What he was asked and what he tried, kept on this Mac only, so a job that went wrong can be looked into. Never what was typed or what a window showed.
enum Trail {
    static let file = Config.dir.appending(path: "activity.log"); nonisolated(unsafe) static var off = false
    private static let q = DispatchQueue(label: "ronin.trail"), plain: Set<String> = ["app", "window", "number", "x", "y", "double", "right", "front", "keys", "direction", "amount", "name", "path", "from", "query", "searches", "command", "percent", "change", "action", "project", "question", "picture", "show", "replace", "url", "folder", "files", "words", "port", "size", "seconds", "lines", "add", "all"]
    static func add(_ s: String) {
        let now = Date(); if off { if ProcessInfo.processInfo.environment["RONIN_TRAIL"] != nil { print("  log:", s.trimmed) }; return }
        q.async {
            let f = DateFormatter(); f.dateFormat = "yyyy-MM-dd HH:mm:ss"; let l = Data("\(f.string(from: now)) \(s.replacingOccurrences(of: "\n", with: " ").replacing(regex: "((?:pass(?:word|wd)?|token|secret|key)\\S*\\s*[=:]\\s*)\\S+", with: "$1…").prefix(400))\n".utf8), m = FileManager.default
            if !m.fileExists(atPath: file.path) { try? m.createDirectory(at: Config.dir, withIntermediateDirectories: true); m.createFile(atPath: file.path, contents: nil, attributes: [.posixPermissions: 0o600]) }
            if let n = (try? m.attributesOfItem(atPath: file.path))?[.size] as? Int, n > 1_000_000, let d = try? Data(contentsOf: file) { try? Data(d.suffix(400_000)).write(to: file); try? m.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path) }
            if let h = try? FileHandle(forWritingTo: file) { _ = try? h.seekToEnd(); try? h.write(contentsOf: l); try? h.close() }
        }
    }
    static func tool(_ name: String, _ a: Args, _ result: String, _ took: Double) {
        let args = a.raw.filter { plain.contains($0.key) }.sorted { $0.key < $1.key }.map { "\($0.key)=\("\($0.value)".prefix(160))" }.joined(separator: " ")
        // Only the first line: that says what happened. The rest is what a window, page or file holds.
        let quiet = ["read_page", "browser_page", "browser_tabs", "go_to_tab", "read_file", "read_clipboard", "calendar_events", "reminders", "find_contact", "run_command", "find_files", "list_folder", "web_search", "gather", "search_files", "notes_todo", "notes_done", "edit_file", "local_server", "test_page", "test_app", "test_site", "agents"].contains(name)
        let first = result.components(separatedBy: "\n")[0].components(separatedBy: "now reads:")[0]; add("  \(name) \(args) -> \(quiet && first.count > 60 ? "\(result.count) characters" : String(first.prefix(160))) (\(String(format: "%.1f", took))s)")
    }
}

/// A login of a program such as Claude Code: its name for you, and the folder it lives in, or nil for the normal one.
struct Account: Identifiable, Hashable, Sendable { var id: String, name: String, home: String? }
