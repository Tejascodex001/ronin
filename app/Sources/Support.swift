import Foundation

/// Settings, kept in ~/Library/Application Support/Ronin/config.json.
struct Config: Codable {
    var brainURL = "http://localhost:8888/v1"
    var model = "DeepSeek-V4.1-Flash-1214-DERISKED"
    var brainOn = true       // DeepSeek on the DGX first; Claude takes over when it can't be reached
    var claudeBackup = true  // Claude answers when DeepSeek is off or unreachable
    var claude = "claudeAgent", claudeModel = "claude-sonnet-5-6"
    var coder = "claudeAgent", coderModel = "claude-opus-5-6"   // for new T3 Code threads
    var listen = true        // opening him also switches the microphone on, hands-free
    var spot: [Double]? = nil   // where you dragged the icon to
    /// When he asks for a Yes: "never", "serious" (delete, send, buy, unusual commands) or "always". One for each brain.
    var askDeep = "never", askClaude = "never"
    var speak = true
    var voice = 6            // Supertonic speaker: 6 = A, 9 = B, 7 = C
    var pitch = 0.96
    var metallic = true

    static let dir = FileManager.default.homeDirectoryForCurrentUser.appending(path: "Library/Application Support/Ronin")
    static let file = dir.appending(path: "config.json")
    static let memory = dir.appending(path: "memory.md")
    init() {}
    init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self), z = Config()
        brainURL = try c.decodeIfPresent(String.self, forKey: .brainURL) ?? z.brainURL
        model = try c.decodeIfPresent(String.self, forKey: .model) ?? z.model
        brainOn = try c.decodeIfPresent(Bool.self, forKey: .brainOn) ?? z.brainOn
        speak = try c.decodeIfPresent(Bool.self, forKey: .speak) ?? z.speak
        voice = try c.decodeIfPresent(Int.self, forKey: .voice) ?? z.voice
        pitch = try c.decodeIfPresent(Double.self, forKey: .pitch) ?? z.pitch
        metallic = try c.decodeIfPresent(Bool.self, forKey: .metallic) ?? z.metallic
        claudeBackup = try c.decodeIfPresent(Bool.self, forKey: .claudeBackup) ?? z.claudeBackup
        claude = try c.decodeIfPresent(String.self, forKey: .claude) ?? z.claude
        claudeModel = try c.decodeIfPresent(String.self, forKey: .claudeModel) ?? z.claudeModel
        coder = try c.decodeIfPresent(String.self, forKey: .coder) ?? z.coder
        coderModel = try c.decodeIfPresent(String.self, forKey: .coderModel) ?? z.coderModel
        listen = try c.decodeIfPresent(Bool.self, forKey: .listen) ?? z.listen
        askDeep = try c.decodeIfPresent(String.self, forKey: .askDeep) ?? z.askDeep
        askClaude = try c.decodeIfPresent(String.self, forKey: .askClaude) ?? z.askClaude
        spot = try c.decodeIfPresent([Double].self, forKey: .spot)
    }
    static func load() -> Config { (try? JSONDecoder().decode(Config.self, from: Data(contentsOf: file))) ?? Config() }
    func save() {
        try? FileManager.default.createDirectory(at: Config.dir, withIntermediateDirectories: true)
        let e = JSONEncoder(); e.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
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
    private let lock = NSLock(); private var d = Data()
    func add(_ x: Data, cap: Int) { lock.withLock { if d.count < cap { d.append(x.prefix(cap - d.count)) } } }
    var text: String { lock.withLock { String(decoding: d, as: UTF8.self) } }
}

struct Ran: Sendable { var code: Int32; var out: String; var err = ""; var timedOut = false }

let searchPath = "/opt/homebrew/bin:/usr/local/bin:\(NSHomeDirectory())/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
/// Only the basics, so nothing left over from whatever started Ronin can change how `claude` or `t3` behave.
func cleanEnvironment() -> [String: String] {
    var e = ProcessInfo.processInfo.environment.filter { ["HOME", "USER", "LOGNAME", "TMPDIR", "LANG", "SHELL", "SSH_AUTH_SOCK"].contains($0.key) }
    e["PATH"] = searchPath; e["LANG"] = e["LANG"] ?? "en_US.UTF-8"; return e
}

/// Starts a program with a list of arguments. Nothing goes through a shell unless the program is one.
func run(_ exe: String, _ args: [String], cwd: URL? = nil, timeout: Double = 20, cap: Int = 60_000, input: String? = nil, clean: Bool = false) async -> Ran {
    if Task.isCancelled { return Ran(code: -3, out: "Stopped.") }
    let p = Process()
    // Being cut off also ends the program, and whatever it started.
    return await withTaskCancellationHandler { await withCheckedContinuation { c in
        let pipe = Pipe(), buf = Buffer(), once = Once(), errPipe = Pipe(), errs = Buffer(), feed = Pipe()
        p.executableURL = URL(filePath: exe); p.arguments = args; p.currentDirectoryURL = cwd
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = searchPath
        // A clean run keeps what the program prints as its answer apart from its warnings.
        p.environment = clean ? cleanEnvironment() : env; p.standardOutput = pipe; p.standardError = clean ? errPipe : pipe; p.standardInput = input == nil ? FileHandle.nullDevice : feed
        if clean { errPipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { errs.add(d, cap: 8000) } } }
        pipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { buf.add(d, cap: cap) } }
        p.terminationHandler = { q in
            DispatchQueue.global().asyncAfter(deadline: .now() + 0.08) { if once.first() { c.resume(returning: Ran(code: q.terminationStatus, out: buf.text, err: errs.text)) } }
        }
        do { try p.run() } catch { if once.first() { c.resume(returning: Ran(code: -1, out: error.localizedDescription)) }; return }
        if let input { let w = feed.fileHandleForWriting; _ = fcntl(w.fileDescriptor, F_SETNOSIGPIPE, 1); DispatchQueue.global().async { try? w.write(contentsOf: Data(input.utf8)); try? w.close() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout) {
            guard p.isRunning else { return }
            p.terminate(); DispatchQueue.global().asyncAfter(deadline: .now() + 2) { if p.isRunning { kill(p.processIdentifier, SIGKILL) } }
            if once.first() { c.resume(returning: Ran(code: -2, out: buf.text, err: errs.text, timedOut: true)) }
        }
    } } onCancel: { end(p) }
}
func end(_ p: Process) {
    guard p.isRunning else { return }; let k = Process(); k.executableURL = URL(filePath: "/usr/bin/pkill"); k.arguments = ["-TERM", "-P", "\(p.processIdentifier)"]
    if (try? k.run()) != nil { k.waitUntilExit() }; if p.isRunning { p.terminate() }
}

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
