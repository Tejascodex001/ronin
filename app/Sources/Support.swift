import Foundation

/// Settings, kept in ~/Library/Application Support/Ronin/config.json.
struct Config: Codable {
    var brainURL = "http://localhost:8888/v1"
    var model = "DeepSeek-V4.1-Flash-1214-DERISKED"
    var brainOn = false      // stays off until the DGX is back; switch it on from the menu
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

final class Buffer: @unchecked Sendable {
    private let lock = NSLock(); private var d = Data()
    func add(_ x: Data, cap: Int) { lock.withLock { if d.count < cap { d.append(x.prefix(cap - d.count)) } } }
    var text: String { lock.withLock { String(decoding: d, as: UTF8.self) } }
}

struct Ran: Sendable { var code: Int32; var out: String; var timedOut = false }

/// Starts a program with a list of arguments. Nothing goes through a shell unless the program is one.
func run(_ exe: String, _ args: [String], cwd: URL? = nil, timeout: Double = 20, cap: Int = 60_000) async -> Ran {
    await withCheckedContinuation { c in
        let p = Process(), pipe = Pipe(), buf = Buffer(), once = Once()
        p.executableURL = URL(filePath: exe); p.arguments = args; p.currentDirectoryURL = cwd
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:\(NSHomeDirectory())/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
        p.environment = env; p.standardOutput = pipe; p.standardError = pipe; p.standardInput = FileHandle.nullDevice
        pipe.fileHandleForReading.readabilityHandler = { h in let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil } else { buf.add(d, cap: cap) } }
        p.terminationHandler = { q in
            DispatchQueue.global().asyncAfter(deadline: .now() + 0.08) { if once.first() { c.resume(returning: Ran(code: q.terminationStatus, out: buf.text)) } }
        }
        do { try p.run() } catch { if once.first() { c.resume(returning: Ran(code: -1, out: error.localizedDescription)) }; return }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout) {
            guard p.isRunning else { return }
            p.terminate(); DispatchQueue.global().asyncAfter(deadline: .now() + 2) { if p.isRunning { kill(p.processIdentifier, SIGKILL) } }
            if once.first() { c.resume(returning: Ran(code: -2, out: buf.text, timedOut: true)) }
        }
    }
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
