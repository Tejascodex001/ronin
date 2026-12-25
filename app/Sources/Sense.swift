import CryptoKit
import Foundation

/// A small model on this Mac that guesses what a short sentence means when the fixed rules don't know it: "I can barely hear it", "let the third Claude answer".
/// It may only do things that are undone with one word: sound, music, screen light, and which brain answers. Everything else goes to the brain as always, and nothing about safety is decided here.
@MainActor final class Sense: ObservableObject {
    static let shared = Sense()
    /// d3-lite, Apache-2.0. Pinned: another file under this name is never used.
    nonisolated static let folder = Config.dir.appending(path: "understand"), file = folder.appending(path: "d3-lite.gguf"), sha = "14e1d3ad398bdc245b5afe42e4e2a90e12b17fac699d3ab28c3b7632aaacc827"
    private static let from = URL(string: "https://huggingface.co/ggml-org/vllm-d3-lite-GGUF/resolve/0d544132bc35075d6346013f56454ea6dc19e640/vllm-d3-lite-Q8_0.gguf")!
    private static let exe = Bundle.main.bundleURL.appending(path: "Contents/Helpers/llama-server")
    @Published private(set) var here = FileManager.default.fileExists(atPath: Sense.file.path)
    @Published private(set) var part: Double?
    @Published private(set) var trouble = ""
    var fits: Bool { FileManager.default.isExecutableFile(atPath: Sense.exe.path) }

    // MARK: the helper
    private var p: Process?, line: Pipe?, port = 0, key = "", up = false, rest: Task<Void, Never>?
    /// Starts the helper, so it is ready when you have finished speaking. After ten quiet minutes it ends and gives its memory back.
    func wake() {
        guard here, fits else { return }; rest?.cancel(); rest = Task { try? await Task.sleep(for: .seconds(600)); if !Task.isCancelled { quit() } }
        if let p, p.isRunning { return }
        quit(again: true); guard let n = Sense.freePort() else { return }; port = n; key = UUID().uuidString
        let p = Process(), i = Pipe(); func q(_ s: String) -> String { "\"" + s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\"" }
        // It needs neither the internet nor your files, so it gets neither.
        let wall = "(version 1)(allow default)(deny network-outbound)(deny file-write*)(allow file-write* (subpath \"/private/var/folders\") (subpath \"/dev\"))(deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\"))(allow file-read-data (subpath \(q(Bundle.main.bundleURL.resolvingSymlinksInPath().path))) (subpath \(q(Sense.folder.resolvingSymlinksInPath().path))))"
        // `cat` ends when Ronin does, however he ends, and takes the helper with it.
        p.executableURL = URL(filePath: "/usr/bin/sandbox-exec")
        p.arguments = ["-p", wall, "/bin/sh", "-c", "\"$0\" \"$@\" </dev/null & c=$!; trap 'kill $c' TERM; cat >/dev/null; kill $c; wait $c", Sense.exe.path, "-m", Sense.file.path, "--host", "127.0.0.1", "--port", String(port), "-ngl", "99", "-c", "4096", "-b", "2048", "-ub", "2048", "-np", "1", "--offline", "--no-ui", "--no-slots"]
        p.environment = ["PATH": "/usr/bin:/bin", "LLAMA_API_KEY": key, "TMPDIR": NSTemporaryDirectory()]; p.currentDirectoryURL = URL(filePath: "/"); p.standardInput = i; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { Trail.add("  the small model didn't start: \(error.localizedDescription)"); return }; self.p = p; line = i
    }
    func quit(again: Bool = false) { if !again { rest?.cancel(); rest = nil }; up = false; try? line?.fileHandleForWriting.close(); line = nil; p = nil }
    nonisolated private static func freePort() -> Int? {
        let s = socket(AF_INET, SOCK_STREAM, 0); guard s >= 0 else { return nil }; defer { close(s) }
        var a = sockaddr_in(); a.sin_family = sa_family_t(AF_INET); a.sin_addr.s_addr = inet_addr("127.0.0.1"); var n = socklen_t(MemoryLayout<sockaddr_in>.size)
        return withUnsafeMutablePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(s, $0, n) == 0 && getsockname(s, $0, &n) == 0 } } ? Int(UInt16(bigEndian: a.sin_port)) : nil
    }
    private func send(_ path: String, _ body: String? = nil, wait: Double) async -> [String: Any]? {
        var r = URLRequest(url: URL(string: "http://127.0.0.1:\(port)\(path)")!, timeoutInterval: wait); r.setValue("Bearer " + key, forHTTPHeaderField: "Authorization")
        if let body { r.httpMethod = "POST"; r.setValue("application/json", forHTTPHeaderField: "Content-Type"); r.httpBody = Data(body.utf8) }
        guard let (d, h) = try? await URLSession.shared.data(for: r, delegate: NoDetour.one), (h as? HTTPURLResponse)?.statusCode == 200 else { return nil }; return (try? JSONSerialization.jsonObject(with: d)) as? [String: Any]
    }

    // MARK: what it means
    enum Act: Equatable { case level(String), media(String), brain(String), brains, usual }
    typealias List = [(String, String)]
    // Always in this order, so the same sentence always gets the same answer.
    private static let levels = [("louder", "turn the sound of the Mac up"), ("quieter", "turn the sound of the Mac down"), ("mute", "no sound at all"), ("unmute", "sound on again"), ("brighter", "the screen brighter"), ("dimmer", "the screen darker")]
    private static let medias = [("play", "play or go on with the music or video that is on"), ("pause", "pause the music or video that is on"), ("next", "skip to the next song"), ("previous", "back to the song before")]
    private static let leave = [("question", "asks something, or wants to know or compare something, also about songs, sound, screens, Claude or DeepSeek"), ("thing", "change something in a photo, design, web page, project, file or app, not the Mac itself"), ("job", "work to do: find, buy, write, read, send, open, stop, fix, move or mark something"), ("talk", "small talk, thanks, or a sentence that is cut off")]
    private static let nth = ["first", "second", "third", "fourth", "fifth"]
    /// Measured with bench/decide: at 60% two of 186 sentences went wrong, the surest of them at 77%. From 80% on none did.
    private static let sure = 0.84
    /// The brains by the names people use for them, with what is written when the name is misheard.
    static func brains(_ l: [Switch.Door]) -> List {
        guard l.count > 1 else { return [] }; var out: List = [], n = 0
        func add(_ k: String, _ v: String) { if !out.contains(where: { $0.0 == k }) { out.append((k, v)) } }
        for d in l {
            if d.mind.kind == .claude { n += 1; let k = Int(d.title.groups("\\b(\\d)\\b")?[1] ?? "") ?? n; guard k > 0, k <= nth.count else { continue }; add("Claude \(k)", "the \(nth[k - 1]) Claude answers from now on" + (n == 1 ? ". Claude may be written as \"clot\" or \"cloud\"" : "")) }
            else if (d.title + d.mind.model).groups("deep ?seek") != nil { add("DeepSeek", "DeepSeek answers from now on. Speech recognition writes it as \"deep sick\", \"dipsik\" or \"deep sea\"") }
            else { add(d.title, "\(d.title) answers from now on") }
        }
        add("list", "another AI model or brain should answer, not said which"); add("usual", "back to the usual, normal brain"); return out
    }
    /// Nil when it is anything else, when it isn't sure, or when the helper isn't ready: then the brain takes it as always.
    func read(_ raw: String, _ doors: [Switch.Door], wait: Double = 1) async -> (act: Act, sure: Double)? {
        let t = Words.tidy(raw).lowercased().replacing(regex: "[.!?,]+", with: " ").replacing(regex: "\\s+", with: " ").trimmed, n = t.split(separator: " ").count
        guard here, fits, n > 1, n < 16, !raw.contains("\n") else { return nil }
        wake(); let t0 = Date(); while !up { if await send("/health", wait: 1)?["status"] as? String == "ok" { up = true; break }; guard Date().timeIntervalSince(t0) < wait, !Task.isCancelled else { return nil }; try? await Task.sleep(for: .milliseconds(60)) }
        let all = Sense.levels + Sense.medias + Sense.brains(doors) + Sense.leave
        func q(_ s: String) -> String { (try? JSONSerialization.data(withJSONObject: s, options: .fragmentsAllowed)).map { String(decoding: $0, as: UTF8.self) } ?? "\"\"" }
        let ask = "{\"state\":{\"user said\":\(q(t))},\"questions\":{\"a\":{\"type\":\"choice\",\"instructions\":\"What does the user want the assistant on their Mac to do right now?\",\"criteria\":{\(all.map { q($0.0) + ":" + q($0.1) }.joined(separator: ","))}}}}"
        guard let a = await send("/v1/systemone", ask, wait: 2) else { quit(); return nil }
        guard let r = (a["answers"] as? [String: Any])?["a"] as? [String: Any], let c = r["choice"] as? String, let p = (r["probabilities"] as? [String: Any])?[c] as? Double, p >= Sense.sure, !Sense.leave.contains(where: { $0.0 == c }) else { return nil }
        return Sense.stands(c, t).map { ($0, p) }
    }
    /// The model is quick to see a brightness in every "bright". These plain checks on the words catch that.
    static func stands(_ c: String, _ t: String) -> Act? {
        if t.groups("^(?:what|which|who|whose|when|where|how|why (?!is it (?:muted|so (?:loud|quiet|dark|bright)))|is|are|was|were|did|does|do you|compare|find|buy|write|explain|open|tell|read|add|fix|send|translate|log)\\b") != nil { return nil }
        let sound = levels.contains { $0.0 == c }, media = medias.contains { $0.0 == c }
        if sound || media {
            // "The brightness of the photo", "the volume in the design": that is some other thing.
            if t.groups("\\b(?:of|in|on|from|for|at) (?:the |my |a |our |this |that )?(?!(?:\\w+ )?(?:screen|display|mac|sound|volume|music|song|track|video|playlist|audio|light|brightness|bit|little|moment|second|while|now|minute)\\b|(?:here|now|from|it|again|the last|before)\\b)\\w+") != nil { return nil }
            if media { return t.groups("\\b(?:music|songs?|tracks?|videos?|movie|film|playlist|audio|sound|playing|it|that|this)\\b") == nil ? nil : .media(c) }; return .level(c)
        }
        if c == "list" { return .brains }; if c == "usual" { return .usual }
        // A name it did not hear is a guess, so you get the list.
        let name = ["Claude 1": "1|one|won|first", "Claude 2": "2|two|to|too|second", "Claude 3": "3|three|tree|third", "Claude 4": "4|four|for|fourth", "Claude 5": "5|five|fifth"][c].map { "\\b(?:\($0))\\b" } ?? (c == "DeepSeek" ? "\\b(?:deep|dip|deap)" : "\\b" + NSRegularExpression.escapedPattern(for: String(c.lowercased().split(separator: " ").first ?? "")))
        return t.groups(name) == nil ? .brains : .brain(c)
    }

    // MARK: getting it
    private var load: Task<Void, Never>?
    func get() {
        guard load == nil else { return }; trouble = ""; part = 0
        load = Task {
            defer { load = nil; part = nil }
            do {
                let w = Watch { x in Task { @MainActor in if Sense.shared.part != nil { Sense.shared.part = x } } }, (tmp, h) = try await URLSession.shared.download(from: Sense.from, delegate: w); defer { try? FileManager.default.removeItem(at: tmp) }
                guard (h as? HTTPURLResponse)?.statusCode == 200 else { trouble = "The download didn't work. Try again later."; return }
                part = 1; guard await Task.detached(operation: { Sense.right(tmp) }).value else { trouble = "The file that came is not the right one, so it was thrown away."; return }
                Config.lock(); try FileManager.default.createDirectory(at: Sense.folder, withIntermediateDirectories: true); try? FileManager.default.removeItem(at: Sense.file); try FileManager.default.moveItem(at: tmp, to: Sense.file); here = true
            } catch { if !Task.isCancelled { trouble = "The download broke off: \(error.localizedDescription)" } }
        }
    }
    func stopGetting() { load?.cancel() }
    func remove() { quit(); try? FileManager.default.removeItem(at: Sense.folder); here = false }
    nonisolated static func right(_ f: URL) -> Bool {
        guard let h = try? FileHandle(forReadingFrom: f) else { return false }; defer { try? h.close() }; var s = SHA256()
        while let d = try? h.read(upToCount: 8 << 20), !d.isEmpty { s.update(data: d) }; return s.finalize().map { String(format: "%02x", $0) }.joined() == sha
    }
    private final class Watch: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
        let tell: @Sendable (Double) -> Void; private var o: NSKeyValueObservation?
        init(_ t: @escaping @Sendable (Double) -> Void) { tell = t }
        func urlSession(_ s: URLSession, didCreateTask task: URLSessionTask) { let tell = tell; o = task.progress.observe(\.fractionCompleted) { p, _ in tell(p.fractionCompleted) } }
    }
}

extension Ronin {
    /// What the small model understood, done at once. It is written down, so wrong guesses can be found later.
    func sensed(_ text: String) async -> String? {
        guard cfg.sense, let (a, p) = await Sense.shared.read(text, Switch.doors(cfg), wait: headless ? 20 : 1), !Task.isCancelled else { return nil }
        Trail.add("  understood by the small model (\(Int(p * 100))%): \(a)"); guessed = Date()
        if headless { print("  sensed: \(a) \(Int(p * 100))%") }
        switch a {
        case .level(let w):
            switch w {
            case "mute": step("Muting"); return await Mac.mute(true)
            case "unmute": step("Unmuting"); return await Mac.mute(false)
            case "brighter", "dimmer": step(w == "brighter" ? "Brighter" : "Dimmer"); return Mac.brightness(nil, change: w == "brighter" ? 15 : -15)
            default: step(w == "louder" ? "Louder" : "Quieter"); return await Mac.volume(await Mac.volumeNow() + (w == "louder" ? 15 : -15))
            }
        case .media(let w): return media(w)
        case .brain(let n): return await brain.turn("switch to \(n)", cfg).say
        case .brains: return await brain.turn("switch the model", cfg).say
        case .usual: return await brain.turn("switch back", cfg).say
        }
    }
}
