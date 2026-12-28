import CryptoKit
import Foundation

/// Which small model he uses. Nothing comes with the app: everybody picks one, or none.
struct SmallModel: Codable, Equatable, Sendable {
    /// "" nobody picked yet, "ours" the one that was tested, "file" a model file of yours, "server" one that runs somewhere else, "off" none.
    var from = "", file = "", url = "", model = ""
    /// Found out by trying it: an ordinary chat model is asked in another way, and `sure` is how sure this one must be. 0 is "not tried yet", and then it is not used.
    var chat = false, sure = 0.0
}

/// A small model that guesses what a short sentence means when the fixed rules don't know it: "the screen hurts my eyes", "let the third Claude answer".
/// It may only do things that are undone with one word: sound, music, screen light, and which brain answers. Everything else goes to the brain as always, and nothing about safety is decided here.
@MainActor final class Sense: ObservableObject {
    static let shared = Sense()
    /// Ronin Quick, Qwen3 0.6B trained for Ronin, Apache-2.0. Pinned: another file under this name is never used.
    nonisolated static let folder = Config.dir.appending(path: "understand"), ours = folder.appending(path: "ronin-quick.gguf"), sha = "dce4e1c1fdc06cba9f812c2d2d7cd74405d386af85b7e55a246e6dba1226c965"
    /// The second one: Qwen3.5 0.8B, trained for Ronin. It knows what to click in the window you look at, see `hand`, and does nothing else: Ronin Quick is better with the short commands.
    nonisolated static let two = folder.appending(path: "ronin-quick-2.gguf")
    private(set) var second = FileManager.default.fileExists(atPath: Sense.two.path)
    /// The one that was recommended before. Ronin fetched it himself, so he also clears it away once the new one is here.
    nonisolated private static let before = folder.appending(path: "d3-lite.gguf")
    private static let from = URL(string: "https://huggingface.co/Tejascodex001/ronin-quick-0.6b-GGUF/resolve/4f7dbf13356225f554ce73b37d237164e5a27b10/ronin-quick-0.6b-q8_0.gguf")!
    static let exe = Bundle.main.bundleURL.appending(path: "Contents/Helpers/llama-server")
    @Published private(set) var here = FileManager.default.fileExists(atPath: Sense.ours.path)
    @Published private(set) var part: Double?
    @Published private(set) var trouble = ""
    var fits: Bool { FileManager.default.isExecutableFile(atPath: Sense.exe.path) }
    /// The one in use. The helper only runs for a file on this Mac.
    private var pick = SmallModel()
    private var file: URL? { switch pick.from { case "ours": Sense.ours; case "file": pick.file.isEmpty ? nil : URL(filePath: pick.file).resolvingSymlinksInPath(); default: nil } }
    func ready(_ p: SmallModel) -> Bool { switch p.from { case "ours": here && fits; case "file": p.sure > 0 && fits && FileManager.default.fileExists(atPath: p.file); case "server": p.sure > 0; default: false } }
    private func use(_ p: SmallModel) { if p != pick { words.quit(); pick = p } }
    /// Whether the one for clicking may work: it belongs to ours, and goes when you pick another or none.
    private func clicks(_ p: SmallModel) -> Bool { trying == nil && p.from == "ours" && second && fits }

    // MARK: the helper
    /// One helper program with one model in it. Sentences and windows each have their own, so one that fails doesn't stop the other.
    @MainActor private final class Runner {
        private var p: Process?, line: Pipe?, up = false, rest: Task<Void, Never>?; private(set) var port = 0, key = ""
        /// After ten quiet minutes it ends and gives its memory back.
        func start(_ file: URL, _ more: [String]) {
            rest?.cancel(); rest = Task { try? await Task.sleep(for: .seconds(600)); if !Task.isCancelled { quit() } }
            if let p, p.isRunning { return }
            quit(again: true); guard let n = Sense.freePort() else { return }; port = n; key = UUID().uuidString
            let (p, i) = Sense.helper([file], port, key, more)
            do { try p.run() } catch { Trail.add("  the small model didn't start: \(error.localizedDescription)"); return }; self.p = p; line = i
        }
        func quit(again: Bool = false) { if !again { rest?.cancel(); rest = nil }; up = false; try? line?.fileHandleForWriting.close(); line = nil; p = nil }
        func awake(_ wait: Double) async -> Bool {
            let t0 = Date()
            while !up { if await Sense.post("http://127.0.0.1:\(port)/health", nil, key, wait: 1).json["status"] as? String == "ok" { up = true; break }; guard Date().timeIntervalSince(t0) < wait, p?.isRunning == true, !Task.isCancelled else { return false }; try? await Task.sleep(for: .milliseconds(60)) }; return true
        }
    }
    private let words = Runner(), windows = Runner()
    /// Starts the helper, so it is ready when you have finished speaking.
    func wake(_ p: SmallModel) { if trying == nil, ready(p) { use(p); start() } }
    private func start() { if let file { words.start(file, ["-c", "4096"]) } }
    /// A model of this Mac's own, shut in: it needs neither the internet nor your files, so it gets neither. The eyes use the same way, see Eyes.
    static func helper(_ files: [URL], _ port: Int, _ key: String, _ more: [String]) -> (Process, Pipe) {
        let p = Process(), i = Pipe(); func q(_ s: String) -> String { "\"" + s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\"" }
        let wall = "(version 1)(allow default)(deny network-outbound)(deny file-write*)(allow file-write* (subpath \"/private/var/folders\") (subpath \"/dev\"))(deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\"))(allow file-read-data (subpath \(q(Bundle.main.bundleURL.resolvingSymlinksInPath().path))) \(files.map { "(literal \(q($0.resolvingSymlinksInPath().path)))" }.joined(separator: " ")))"
        // `cat` ends when Ronin does, however he ends, and takes the helper with it. When the helper ends by itself, so does the rest, and he sees that at once.
        p.executableURL = URL(filePath: "/usr/bin/sandbox-exec")
        p.arguments = ["-p", wall, "/bin/sh", "-c", "exec 3<&0; \"$0\" \"$@\" </dev/null 3<&- & c=$!; trap 'kill $c' TERM; { cat <&3 >/dev/null; kill $c; } & exec 3<&-; wait $c", Sense.exe.path, "-m", files[0].resolvingSymlinksInPath().path, "--host", "127.0.0.1", "--port", String(port), "-ngl", "99", "-b", "2048", "-ub", "2048", "-np", "1", "--offline", "--no-ui", "--no-slots"] + more
        p.environment = ["PATH": "/usr/bin:/bin", "LLAMA_API_KEY": key, "TMPDIR": NSTemporaryDirectory()]; p.currentDirectoryURL = URL(filePath: "/"); p.standardInput = i; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        return (p, i)
    }
    func quit() { words.quit(); windows.quit() }
    nonisolated static func freePort() -> Int? {
        let s = socket(AF_INET, SOCK_STREAM, 0); guard s >= 0 else { return nil }; defer { close(s) }
        var a = sockaddr_in(); a.sin_family = sa_family_t(AF_INET); a.sin_addr.s_addr = inet_addr("127.0.0.1"); var n = socklen_t(MemoryLayout<sockaddr_in>.size)
        return withUnsafeMutablePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(s, $0, n) == 0 && getsockname(s, $0, &n) == 0 } } ? Int(UInt16(bigEndian: a.sin_port)) : nil
    }
    /// Where the questions go: the helper on this Mac, or your server.
    private var base: String { file != nil ? "http://127.0.0.1:\(words.port)/v1" : pick.url }
    private func send(_ path: String, _ body: String? = nil, wait: Double) async -> (code: Int, json: [String: Any]) { await Sense.post(base + path, body, file != nil ? words.key : SmallKey.get(pick.url), wait: wait) }
    private static func post(_ to: String, _ body: String?, _ key: String?, wait: Double) async -> (code: Int, json: [String: Any]) {
        guard let u = URL(string: to) else { return (0, [:]) }
        var r = URLRequest(url: u, timeoutInterval: wait); if let k = key, !k.isEmpty { r.setValue("Bearer " + k, forHTTPHeaderField: "Authorization") }
        if let body { r.httpMethod = "POST"; r.setValue("application/json", forHTTPHeaderField: "Content-Type"); r.httpBody = Data(body.utf8) }
        guard let (d, h) = try? await URLSession.shared.data(for: r, delegate: NoDetour.one) else { return (0, [:]) }
        return ((h as? HTTPURLResponse)?.statusCode ?? 0, (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] ?? [:])
    }

    // MARK: what it means
    enum Act: Equatable {
        case level(String), media(String), brain(String), brains, usual
        /// The words don't say that the music or the screen is meant.
        func loose(_ t: String) -> Bool {
            switch self {
            case .media: t.lowercased().groups("\\b(?:music|songs?|tracks?|tunes?|playlist|podcasts?|album)\\b") == nil
            case .level("brighter"), .level("dimmer"): t.lowercased().groups("\\b(?:screen|display|monitor|brightness|mac|laptop|eyes|room|in here)\\b") == nil
            default: false
            }
        }
    }
    typealias List = [(String, String)]
    // Always in this order, so the same sentence always gets the same answer.
    private static let levels = [("louder", "turn the sound of the Mac up"), ("quieter", "turn the sound of the Mac down"), ("mute", "no sound at all"), ("unmute", "sound on again"), ("brighter", "the screen brighter"), ("dimmer", "the screen darker")]
    private static let medias = [("play", "play or go on with the music or video that is on"), ("pause", "pause the music or video that is on"), ("next", "skip to the next song"), ("previous", "back to the song before")]
    private static let leave = [("question", "asks something, or wants to know or compare something, also about songs, sound, screens, Claude or DeepSeek"), ("thing", "change something in a photo, design, web page, project, file or app, not the Mac itself"), ("job", "work to do: find, buy, write, read, send, open, stop, fix, move or mark something"), ("talk", "small talk, thanks, or a sentence that is cut off")]
    private static let nth = ["first", "second", "third", "fourth", "fifth"]
    /// The least for any model. For ours it is more: the surest wrong guess on the 94 known sentences was at 86%.
    private static let sure = 0.84, oursSure = 0.88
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
    /// Nil when it is anything else, when it isn't sure, or when the model isn't ready: then the brain takes it as always.
    func read(_ raw: String, _ doors: [Switch.Door], _ p: SmallModel, wait: Double = 1) async -> (act: Act, sure: Double)? {
        kind = ""; let n = raw.split(separator: " ").count; guard trying == nil, ready(p), n > 1, n < 16, !raw.contains("\n") else { return nil }
        use(p); start(); guard await awake(wait), let a = await guess(raw, doors, wait: 2), a.sure >= (p.from == "ours" ? Sense.oursSure : max(Sense.sure, p.sure)) else { return nil }; return a
    }
    private func awake(_ wait: Double) async -> Bool { file == nil ? true : await words.awake(wait) }
    /// What it takes the sentence for, however sure it is. Nil when that is nothing quick, or no answer came.
    private func guess(_ raw: String, _ doors: [Switch.Door], wait: Double) async -> (act: Act, sure: Double)? {
        let t = Words.tidy(raw).lowercased().replacing(regex: "[.!?,]+", with: " ").replacing(regex: "\\s+", with: " ").trimmed
        // More than 26 choices is more than some servers take, and there are 26 letters.
        let fixed = Sense.levels + Sense.medias, all = fixed + Sense.brains(doors).prefix(26 - fixed.count - Sense.leave.count) + Sense.leave
        guard let p = await odds(t, all, wait: wait).odds, let c = all.map(\.0).max(by: { p[$0] ?? 0 < p[$1] ?? 0 }) else { return nil }; kind = c; guard !Sense.leave.contains(where: { $0.0 == c }) else { return nil }
        return Sense.stands(c, t, trained: trained).map { ($0, p[c] ?? 0) }
    }
    /// What the last sentence was, whatever came of it: "question", "job", "louder" and so on. Empty when it was not asked.
    private(set) var kind = ""

    // MARK: the second model
    private static func turn(_ who: String, _ t: String) -> String { "<|im_start|>\(who)\n\(t.replacing(regex: "<\\|[^>]*>", with: ""))<|im_end|>\n" }
    private static let go = "<|im_start|>assistant\n"
    private func complete(_ prompt: String, _ n: Int, wait: Double) async -> (text: String, tokens: [[String: Any]])? {
        guard let d = try? JSONSerialization.data(withJSONObject: ["prompt": prompt, "n_predict": n, "temperature": 0, "n_probs": n == 0 ? 0 : 1, "cache_prompt": true, "stop": ["<|im_end|>"]] as [String: Any]) else { return nil }
        let a = await Sense.post("http://127.0.0.1:\(windows.port)/completion", String(decoding: d, as: UTF8.self), windows.key, wait: wait); if a.code == 0, !Task.isCancelled { windows.quit() }
        guard let t = a.json["content"] as? String, let l = a.json["completion_probabilities"] as? [[String: Any]] else { return nil }; return (t, l)
    }
    private func look(_ wait: Double) async -> Bool { windows.start(Sense.two, ["-c", "6144", "-ctxcp", "4", "-cram", "0", "-ub", "256"]); return await windows.awake(wait) }
    private static func scene(_ w: String) -> String { turn("system", "window") + turn("user", w.replacing(regex: "(?m)^\\[(\\d+)\\] (.*)$", with: "$2 [$1]")) + turn("assistant", "ok") }
    /// Reads the window while you still speak, so only your sentence is left to read then.
    func ahead(_ b: Brain, _ p: SmallModel) async {
        guard clicks(p), let t = await Screen.quietly(b, ""), await look(3) else { return }
        let w = Sense.lean(t); guard w.count < 9000, Sense.things(w).count > 1 else { return }; _ = await complete(Sense.scene(w), 0, wait: 3)
    }
    enum Hand: Equatable { case click(Int, String), scroll(String), fill(Int, String, String) }
    /// What to do in the window for a short sentence: "open bluetooth", "sort by memory", "scroll down". Nil when it isn't sure, or when it is no work for one hand. It names the thing and its number, and both must fit what stands in the window.
    func hand(_ raw: String, _ window: String, _ p: SmallModel) async -> (hand: Hand, sure: Double)? {
        guard clicks(p), await look(1) else { return nil }
        let w = Sense.lean(window), things = Sense.things(w); guard things.count > 1, w.count < 9000 else { return nil }
        let ask = Sense.scene(w) + Sense.turn("user", Words.tidy(raw).lowercased().replacing(regex: "[.!?]+$", with: "")) + Sense.go
        guard let (t, l) = await complete(ask, 40, wait: 2.5) else { return nil }
        let sure = exp(l.compactMap { $0["logprob"] as? Double }.min() ?? -9), a = t.trimmed; Trail.add("  the small model, for this window: \(a.prefix(120)) (\(Int(sure * 100))%)")
        func place(_ name: String, _ n: String) -> (Int, String)? {
            let k = Sense.plain(name); if let i = Int(n), let x = things[i], !k.isEmpty, Sense.plain(x).contains(k) { return (i, x) }
            let same = things.filter { Sense.plain(Sense.brief($0.value)) == k }; return same.count == 1 ? same.first.map { ($0.key, $0.value) } : nil
        }
        /// Who says "open the mail from Ana" means the row, not the star or the bin beside it.
        func owner(_ x: String) -> (Int, String)? {
            let r = " " + Sense.plain(raw) + " "; guard r.groups("^ (?:please |can you |could you |now )*(?:open|read|view|show(?: me)?|pull up|bring up|go to) ") != nil, let g = x.groups("^(?:button|checkbox|link) (.+?) of (.+)$") ?? x.groups("^(?:button|checkbox|link) (\\w+) (.+)$"), !r.contains(" " + Sense.plain(g[1]) + " ") else { return nil }
            let k = Sense.plain(g[2]), l = things.filter { $0.value.hasPrefix("row ") && !k.isEmpty && Sense.plain($0.value).contains(k) }; return l.count == 1 ? l.first.map { ($0.key, $0.value) } : nil
        }
        func bare(_ x: String) -> String { Sense.brief(x).replacing(regex: "^(?:menu button|text box|button|link|row|tab|checkbox|option|slider) ", with: "") }
        if let g = a.groups("^click (.*?) ?\\[(\\d+)\\]$"), let x = place(g[1], g[2]) {
            // "Look up Tokyo" is not done with the cursor in the box.
            if x.1.hasPrefix("text box"), raw.lowercased().groups("\\b(?:click|press|tap|select|focus|cursor|box|field)\\b") == nil { return nil }
            let y = owner(x.1) ?? x
            // "Open the parcel mail": when something else here has more of the said words in its name, this is not the one.
            let said = Set(Sense.plain(raw).split(separator: " ").map(String.init)).subtracting(Sense.small)
            func fits(_ t: String) -> Int { said.intersection(Sense.plain(t.replacing(regex: "^(?:menu button|text box|button|link|row|tab|checkbox|option|slider) ", with: "")).split(separator: " ").map(String.init)).count }
            let mine = fits(y.1); if things.contains(where: { $0.key != y.0 && fits($0.value) > mine }) { Trail.add("  not done by hand: something else here fits the words better"); return nil }
            return (.click(y.0, bare(y.1)), sure) }
        if let g = a.groups("^scroll (up|down)$") { return (.scroll(g[1]), sure) }
        // Only words he heard are written, never ones that were made up.
        if let g = a.groups("^fill ([^;]*?) ?\\[(\\d+)\\] = ([^;]+)$"), let x = place(g[1], g[2]), Sense.plain(raw).contains(Sense.plain(g[3])) { return (.fill(x.0, bare(x.1), g[3].trimmed), sure) }
        return nil
    }
    /// Words that say nothing about which thing is meant.
    private static let small: Set<String> = ["a", "an", "the", "to", "in", "on", "of", "from", "for", "and", "with", "by", "at", "it", "is", "i", "me", "my", "this", "that", "please", "can", "could", "you", "now", "want", "open", "go", "show", "click", "press", "tap", "take", "see"]
    private static func plain(_ t: String) -> String { t.lowercased().replacing(regex: "[^\\p{L}\\p{N}]+", with: " ").trimmed }
    private static func brief(_ t: String) -> String { (t.components(separatedBy: " · ")[0].components(separatedBy: " — ")[0]).split(separator: " ").prefix(9).joined(separator: " ").replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")") }
    /// The window without what nobody asks for by name: pictures, buttons without a name, the menu bar, the three buttons in the corner.
    static func lean(_ w: String) -> String {
        w.components(separatedBy: "\n").prefix { !$0.hasPrefix("Words found in the picture") }.filter { $0.groups("^\\((?:picture|\\d+ of)|^Menu bar:|^\\[\\d+\\] (?:\"|arrow|[a-z ]+$|button \"(?:Close window|Zoom window|Minimi[sz]e window|Full screen)\")") == nil }.joined(separator: "\n").replacing(regex: "^(App: [^\\n(]*?) \\((?:the user is in it|behind the user's app)\\)", with: "$1 (in front)")
    }
    /// number -> what it is and its name: "row Hiro Tanaka · New sign-in page"
    private static func things(_ w: String) -> [Int: String] {
        var o: [Int: String] = [:]
        for l in w.components(separatedBy: "\n") { if let g = l.groups("^\\[(\\d+)\\] ([a-z ]+?) ?\"([^\"]*)\"(?: of \"([^\"]*)\")?"), let n = Int(g[1]) { o[n] = g[2] + " " + g[3] + (g.count > 4 && !g[4].isEmpty ? " of " + g[4] : "") } }; return o
    }
    /// Our own model learned from thousands of sentences what is not meant for the Mac, so it needs fewer checks on the words than any other.
    private var trained: Bool {
        #if RONIN_TEST
        if CommandLine.arguments.contains("--trained") { return true }
        #endif
        return pick.from == "ours"
    }
    /// How likely each choice is. Decision models answer that directly, and llama.cpp, vLLM and Ollama all take the same question. A chat model picks a letter, and the server says how likely each letter was.
    private func odds(_ t: String, _ all: List, wait: Double) async -> (odds: [String: Double]?, code: Int) {
        func q(_ s: String) -> String { (try? JSONSerialization.data(withJSONObject: s, options: .fragmentsAllowed)).map { String(decoding: $0, as: UTF8.self) } ?? "\"\"" }
        let name = pick.model.isEmpty ? "" : "\"model\":\(q(pick.model)),"
        if !pick.chat, pick.from != "ours" {
            let a = await send("/systemone", "{\(name)\"state\":{\"user said\":\(q(t))},\"questions\":{\"a\":{\"type\":\"choice\",\"instructions\":\"What does the user want the assistant on their Mac to do right now?\",\"criteria\":{\(all.map { q($0.0) + ":" + q($0.1) }.joined(separator: ","))}}}}", wait: wait)
            if a.code == 0 { words.quit() }; return (((a.json["answers"] as? [String: Any])?["a"] as? [String: Any])?["probabilities"] as? [String: Double], a.code)
        }
        let letters = all.indices.map { String(UnicodeScalar(UInt8(65 + $0))) }
        let ask = "Somebody says one sentence to the assistant on their Mac. What should the assistant do?\nA complaint asks for the opposite: too loud means quieter, too dark means brighter.\nA question, or work on a file, a page or a message, is none of the quick things.\n\n" + zip(letters, all).map { "\($0): \($1.0) - \($1.1)" }.joined(separator: "\n") + "\n\nThe sentence: \"\(t)\"\n\nAnswer with one letter only."
        let a = await send("/chat/completions", "{\(name)\"messages\":[{\"role\":\"user\",\"content\":\(q(ask))}],\"max_tokens\":1,\"temperature\":0,\"logprobs\":true,\"top_logprobs\":20,\"chat_template_kwargs\":{\"enable_thinking\":false}}", wait: wait)
        if a.code == 0 { words.quit() }
        let first = (((a.json["choices"] as? [[String: Any]])?.first?["logprobs"] as? [String: Any])?["content"] as? [[String: Any]])?.first?["top_logprobs"] as? [[String: Any]]
        guard let first else { return (nil, a.code) }; var p: [String: Double] = [:]
        for x in first { if let k = (x["token"] as? String)?.trimmed, let i = letters.firstIndex(of: k), let l = x["logprob"] as? Double { p[all[i].0, default: 0] += exp(l) } }
        return (p, a.code)
    }

    // MARK: trying one
    /// Whether a model of yours is good enough. It gets sentences whose meaning is known. One that is surely wrong is worse than none, so how sure it must be comes from its own mistakes.
    @Published private(set) var trying: Double?
    @Published var verdict: (ok: Bool, text: String)?
    @Published private(set) var models: [String] = []
    private var test: Task<Void, Never>?
    func stopTrying() { test?.cancel() }
    func check(_ p: SmallModel, _ done: @escaping (SmallModel) -> Void) {
        guard trying == nil else { return }; trying = 0; verdict = nil
        test = Task { let (q, ok, t) = await attempt(p); quit(); pick = SmallModel(); let off = Task.isCancelled; trying = nil; test = nil; verdict = off ? nil : (ok, t); if !off { done(q) } }
    }
    private func attempt(_ was: SmallModel) async -> (SmallModel, Bool, String) {
        var p = was; p.sure = 0; p.chat = false; func no(_ t: String) -> (SmallModel, Bool, String) { p.sure = 0; return (p, false, t) }
        if p.from == "file" {
            guard fits else { return no("This copy of Ronin came without the helper that opens model files.") }
            guard let h = FileHandle(forReadingAtPath: p.file) else { return no("I can't open that file.") }; defer { try? h.close() }
            guard (try? h.read(upToCount: 4)) == Data("GGUF".utf8) else { return no("That is not a GGUF file, the kind I can open.") }
            let size = (try? h.seekToEnd()) ?? 0; guard size < ProcessInfo.processInfo.physicalMemory / 2 else { return no("That model is too big for this Mac. It would take more than half of the memory.") }
        } else {
            guard let u = Address.tidy(p.url) else { return no("That is not an address I can use.") }; p.url = u; guard Address.mayCarryKey(u) else { return no("What you say would travel there unprotected. Use an https address, or a computer in your own network or Tailscale.") }
        }
        use(p); start(); guard await awake(90) else { return no("The helper can't open this model. Maybe it is damaged, only a part, or of a kind it doesn't know.") }
        if p.from == "server" {
            let l = await send("/models", wait: 8); models = (l.json["data"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
            if l.code == 401 || l.code == 403 { return no("The server wants a key, or doesn't accept this one.") }
            if p.model.isEmpty { if models.count == 1 { p.model = models[0] } else if models.count > 1 { return no("There are \(models.count) models on that server. Pick one.") } }
        }
        // Made-up brains, so the test is the same everywhere.
        let doors = [Switch.Door(title: "DeepSeek", note: "", mind: Mind.deepseek("http://localhost:1/v1"))] + (1...3).map { Switch.Door(title: "Claude \($0)", note: "", mind: Mind.claude("c\($0)", "")) }
        use(p); start(); guard await awake(90) else { return no("The helper stopped.") }
        let few: List = [("yes", "it is a greeting"), ("no", "it is not a greeting")]; var a = await odds("good morning", few, wait: 60)
        if a.odds == nil, a.code != 401, a.code != 403 { p.chat = true; use(p); start(); guard await awake(90) else { return no("The helper stopped.") }; a = await odds("good morning", few, wait: 60) }
        guard a.odds != nil else { switch a.code { case 0: return no("Nobody answers at that address."); case 401, 403: return no("The server wants a key, or doesn't accept this one."); case 200: return no("This server doesn't say how sure its model is, so I can't rely on it. llama.cpp, vLLM and Ollama do."); case 300..<400: return no("The server sends me on to another address. Type that one instead."); case 404: return no("That server doesn't have this model, or no model service at that address."); case 429: return no("The server is busy, or your limit there is reached."); default: return no("The server answered with error \(a.code).") } }
        let l = Sense.known.flatMap { k, v in v.map { (k, $0) } }.sorted { $0.1 < $1.1 }; var times: [Double] = [], good: [Double] = [], bad = 0.0
        for (i, (want, t)) in l.enumerated() {
            if Task.isCancelled { return no("") }; let t0 = Date(), r = await guess(t, doors, wait: 5); times.append(Date().timeIntervalSince(t0)); trying = Double(i + 1) / Double(l.count)
            #if RONIN_TEST
            if CommandLine.arguments.contains("--why") { print("why\t\(want)\t\(r.map { "\($0.act)\t\($0.sure)" } ?? "-\t0")\t\(t)") }
            #endif
            if let r { let n = switch r.act { case .level(let x), .media(let x), .brain(let x): x; case .brains: "list"; case .usual: "usual" }; if n == want { good.append(r.sure) } else if n != "list" || want == "other" { bad = max(bad, r.sure) } }   // the list instead of a name only asks once more
            if i == 9, times.sorted()[5] > 1.5 { return no("It works, but takes \(String(format: "%.1f", times.sorted()[5])) seconds for a sentence. That is no quicker than asking a brain.") }
        }
        let all = l.filter { $0.0 != "other" }.count; p.sure = max(Sense.sure, bad + 0.02); let n = good.filter { $0 >= p.sure }.count
        if p.sure > 0.97 { return no("It isn't good enough: it was \(Int(bad * 100))% sure of a wrong answer. Everything goes to the brain, as before.") }
        if n * 4 < all { return no("It isn't good enough: it was sure of only \(n) of \(all) quick sentences. Everything goes to the brain, as before.") }
        return (p, true, "Good enough. It understood \(n) of \(all) quick sentences and got none wrong, in about \(String(format: "%.1f", max(0.1, times.sorted()[times.count / 2]))) seconds each. The others go to the brain.")
    }
    /// The same as `tune` in bench/decide/acts.py. Only for trying a model, not for training one.
    private static let known: [(String, [String])] = [
        ("louder", ["make it a bit louder", "i cant hear anything turn it up", "pump up the sound", "the video is too quiet"]),
        ("quieter", ["its too loud", "bring the sound down a little", "make it softer", "my ears hurt turn that down"]),
        ("mute", ["kill the sound", "make the mac silent", "no sound please", "shut the audio off"]),
        ("unmute", ["bring the sound back", "turn the sound on again", "take it off mute"]),
        ("brighter", ["i can hardly see the screen its so dark", "make the screen brighter", "more light on the display"]),
        ("dimmer", ["its too bright man", "the screen is hurting my eyes", "make the display darker"]),
        ("play", ["go on with the music", "start the song again", "resume the music"]),
        ("pause", ["hold the music", "stop the song for a second", "can you pause that video"]),
        ("next", ["skip this song", "i dont like this track give me another", "jump to the next one in the playlist"]),
        ("previous", ["play the last song again", "go one song back", "the track before this one please"]),
        ("DeepSeek", ["go to dipsik", "i dont want claude any more give me deep sick", "from here on i want to talk with deep seek", "not claude two the deep seek one", "deep seek should answer now"]),
        ("Claude 1", ["the first claude please", "let claude number one answer", "i want claude one back"]),
        ("Claude 2", ["let clot two do it from now on", "use the second claude account", "clawed two should take over"]),
        ("Claude 3", ["put me on cloud three", "i dont want deep seek use claude three", "get me the third claude"]),
        ("list", ["i told you to use the other model right", "no not this one the other brain", "some other brain please", "i want a different model"]),
        ("usual", ["back to the normal model please", "go back to the brain we had before", "your normal brain is fine again"]),
        ("other", ["which model are you", "what does claude cost per month", "open the claude website", "is deep seek better than claude at rust", "what do you think of deep seek", "how loud is a jet engine", "write a song about rain", "which song is this", "find me a brighter lamp under two thousand rupees", "add dark mode to the dashboard project", "the login page crashes when the password is empty fix it", "go through my mails and tell me which ones need a reply", "open whats app", "whats the time now", "how are you doing today", "tell me a joke", "wake me in twenty minutes", "mute the notifications from the team channel for a day", "pause the download", "stop the docker container", "play chess with me", "skip the intro of my talk and read the second part", "go back to the last page", "the next meeting is when", "able try", "hmm", "and then the", "can you please", "take the notes of todays meeting and make a list", "ask claude code in my terminal what it is doing", "compare claude two and claude three on speed", "turn the brightness of the photo up a little", "make the title louder in the design", "how do i change the model in t3 code", "change the model in the config file to sonnet", "did you switch", "send the deep seek paper to ravi", "summarise the deep seek paper", "pause my subscription", "make the background darker on the home page"]),
    ]
    private static let plain = Set("a an the this that these it its is my me i im you we us he to on off of for from in at with and or but so not no dont do does did can could would will want wanna like liked love let lets please ok okay hey ronin now again more another other one ones different next previous last before first back then here there just only really go going get give put turn keep make start stop hold pause halt freeze play playing plays run resume continue skip jump change switch hear second moment minute while bit little sec music song songs track tracks video videos movie film playlist audio sound man bro dude yeah yes".split(separator: " ").map(String.init))
    /// The model is quick to see a brightness in every "bright". These plain checks on the words catch that.
    static func stands(_ c: String, _ t: String, trained: Bool = false) -> Act? {
        if t.groups("^(?:what|which|who|whose|when|where|how|why (?!is it (?:muted|so (?:loud|quiet|dark|bright)))|is|are|was|were|did|does|do you|compare|find|buy|write|explain|open|tell|read|add|fix|send|translate|log)\\b") != nil { return nil }
        let sound = levels.contains { $0.0 == c }, media = medias.contains { $0.0 == c }
        if (sound || media) && trained {
            // Not now, or on some other thing than this Mac: the brain takes it.
            if t.groups("\\b(?:later|tomorrow|tonight|next time|from next|eventually|some ?day|usually|always|until|till|unless|if|remind|every|schedule|timer|at (?:\\d|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|noon|midnight)|in (?:\\w+ ){1,3}(?:minutes?|hours?|seconds?)|(?:when|once|after|before|as soon as) (?:i|we|he|she|they|you|my|the|it) (?!(?:one|song|track|tune|last|previous)\\b))\\b") != nil { return nil }
            if t.groups("\\b(?:photos?|pictures?|images?|logo|design|figma|pages?|site|website|tabs?|apps?|projects?|files?|folder|documents?|slides?|deck|title|header|heading|hero|section|buttons?|slider|toggle|icon|theme|css|code|config|repo|commit|tests?|server|container|build|download|upload|recording|recoding|record|zoom|teams|slack|meetings?|notifications?|reminders?|alarms?|phone|tv|television|radio|lamps?|lights|bulb|fan|keyboard|mail|emails?|messages?|subscription|named|called|spotify|youtube|netflix|apple|browser|window)\\b") != nil { return nil }
            if media { return t.groups("\\b(?:close|quit|open|launch|install|find|search|look for|add|delete|remove|save|send|share|buy|by|some|any|new|make|create|write|loop|shuffle)\\b") == nil ? .media(c) : nil }; return .level(c)
        }
        if sound || media {
            // "The brightness of the photo", "the volume in the design": that is some other thing.
            if t.groups("\\b(?:of|in|on|from|for|at) (?:the |my |a |our |this |that )?(?!(?:\\w+ )?(?:screen|display|mac|sound|volume|music|song|track|video|playlist|audio|light|brightness|bit|little|moment|second|while|now|minute)\\b|(?:here|now|from|it|again|the last|before)\\b)\\w+") != nil { return nil }
            // One word more than these, such as "recording", "close", "Apple" or a name, and something else is meant.
            if media { return t.groups("\\b(?:music|songs?|tracks?|videos?|movie|film|playlist|audio|sound|playing|it|that|this)\\b") != nil && t.split(separator: " ").allSatisfy({ plain.contains(String($0)) }) ? .media(c) : nil }; return .level(c)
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
                Config.lock(); try FileManager.default.createDirectory(at: Sense.folder, withIntermediateDirectories: true); try? FileManager.default.removeItem(at: Sense.ours); try FileManager.default.moveItem(at: tmp, to: Sense.ours); here = true; try? FileManager.default.removeItem(at: Sense.before)
            } catch { if !Task.isCancelled { trouble = "The download broke off: \(error.localizedDescription)" } }
        }
    }
    func stopGetting() { load?.cancel() }
    func remove() { quit(); try? FileManager.default.removeItem(at: Sense.folder); here = false; second = false }
    nonisolated static func right(_ f: URL, _ want: String = Sense.sha) -> Bool {
        guard let h = try? FileHandle(forReadingFrom: f) else { return false }; defer { try? h.close() }; var s = SHA256()
        while let d = try? h.read(upToCount: 8 << 20), !d.isEmpty { s.update(data: d) }; return s.finalize().map { String(format: "%02x", $0) }.joined() == want
    }
    final class Watch: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
        let tell: @Sendable (Double) -> Void; private var o: NSKeyValueObservation?
        init(_ t: @escaping @Sendable (Double) -> Void) { tell = t }
        func urlSession(_ s: URLSession, didCreateTask task: URLSessionTask) { let tell = tell; o = task.progress.observe(\.fractionCompleted) { p, _ in tell(p.fractionCompleted) } }
    }
}

extension Ronin {
    /// What the small model understood, done at once. It is written down, so wrong guesses can be found later.
    /// A short sentence about the window in front, done by the small model's own hand in a third of a second. Whatever sends, spends or deletes, and whatever it isn't sure of, goes to the brain as always.
    func handy(_ text: String) async -> String? {
        let s = Sense.shared, n = text.split(separator: " ").count; if headless { print("  hand? kind \(s.kind.isEmpty ? "-" : s.kind), small \(cfg.small.from), second \(s.second), in hand \(brain.inHand)") }
        guard s.second, s.kind != "question", n > 1, n < 12, !Private.asks(text) else { return nil }
        // More than one step, or one that hangs on something else.
        guard text.lowercased().groups("\\b(?:and|then|after|before|when|if|every|each|all|both|until|while|not|don.?t)\\b|[,;:]") == nil else { return nil }
        let t0 = Date(); var times: [Int] = []; func lap() { times.append(Int(Date().timeIntervalSince(t0) * 1000)) }
        guard let w = await Screen.quietly(brain, text), !Task.isCancelled else { if headless { print("  hand: no window") }; return nil }
        lap(); guard let (h, p) = await s.hand(text, w, cfg.small), p >= 0.8, !Task.isCancelled else { return nil }
        func call(_ t: String, _ a: [String: Any]) async -> String { let r = await Tools.call(t, (try? JSONSerialization.data(withJSONObject: a)).map { String(decoding: $0, as: UTF8.self) } ?? "{}", brain); brain.picture = nil; return r }
        var r = "", say = ""; lap()
        switch h {
        case .click(let n, let name): guard !Private.final(name), !Screen.serious(name) else { return nil }; r = await brain.quickly(text) { await Screen.swift { await call("click", ["number": n]) } }; say = name.split(separator: " ").count > 5 ? "Done" : name      // a whole mail is not read out
        case .scroll(let d): r = await brain.quickly(text) { await call("scroll", ["direction": d]) }; say = "Scrolled \(d)"
        case .fill(let n, let name, let v): guard name.lowercased().groups("\\b(?:search|find|filter)\\b") != nil else { return nil }; r = await brain.quickly(text) { let a = await call("type_text", ["number": n, "text": v, "replace": true]); return a.hasPrefix("Typed") ? a + "\n" + (await call("press_key", ["keys": "return"])) : a }; say = "Searched for \(v)"
        }
        // A line in brackets before it tells of something else, such as a question of macOS.
        r = r.components(separatedBy: "\n").drop { $0.hasPrefix("(") }.joined(separator: "\n")
        let ok = r.groups("^(?:Clicked|Selected|The cursor is in|Typed|Scrolled|.{1,60} is now )") != nil; Trail.add("  \(ok ? "done" : "not done") by the small model's hand in \(Int(Date().timeIntervalSince(t0) * 1000)) ms: \(r.prefix(120))")
        if headless { print("  hand: \(h) \(Int(p * 100))% \(ok) \(Int(Date().timeIntervalSince(t0) * 1000)) ms, window \(times[0]), thought \(times[1] - times[0])") }
        // Told at once, looked at afterwards: when nothing moved, that is said too, and the brain hears of it.
        if ok, case .click(_, let name) = h { Task { if await Screen.unmoved(), !self.busy { self.reply = "I clicked \(name), but nothing changed that I can see."; self.brain.beside(text, self.reply); if self.headless { print("  hand: nothing changed") } }; await Sense.shared.ahead(self.brain, self.cfg.small) } }
        return ok ? say + "." : nil
    }
    func sensed(_ text: String) async -> String? {
        guard let (a, p) = await Sense.shared.read(text, Switch.doors(cfg), cfg.small, wait: headless ? 20 : 1), !Task.isCancelled else { return nil }
        // The small model hears one sentence and not the talk before it. What "it" is, only the brain knows.
        if brain.inHand, a.loose(text) { Trail.add("  the small model took it for \(a), but it may mean the work just done, so the brain takes it"); return nil }
        Trail.add("  understood by the small model (\(Int(p * 100))%): \(a)"); guessed = Date()
        if headless { print("  sensed: \(a) \(Int(p * 100))%") }
        switch a {
        case .level(let w):
            switch w {
            case "mute": step("Muting"); return await Mac.mute(true)
            case "unmute": step("Unmuting"); return await Mac.mute(false)
            case "brighter", "dimmer": step(w == "brighter" ? "Brighter" : "Dimmer"); return Mac.brightness(nil, change: w == "brighter" ? 15 : -15)
            default: step(w == "louder" ? "Louder" : "Quieter"); return await Mac.volume(by: w == "louder" ? 15 : -15)
            }
        case .media(let w): return await media(w, resume: true)
        case .brain(let n): return await brain.turn("switch to \(n)", cfg).say
        case .brains: return await brain.turn("switch the model", cfg).say
        case .usual: return await brain.turn("switch back", cfg).say
        }
    }
}

/// The key for a server with a small model, in the Keychain. It belongs to that address and goes nowhere else.
enum SmallKey {
    private static func mind(_ u: String) -> Mind? { guard let a = Address.tidy(u), let x = URL(string: a) else { return nil }; var m = Mind.deepseek(a); m.id = "small:\(x.port ?? 0)"; m.name = "small model server"; return m }
    static func get(_ u: String) -> String? { mind(u).flatMap { Address.mayCarryKey($0.url) ? Keys.read($0) : nil } }
    /// What is wrong with the key, or nil when it was saved. An empty one takes the old key away.
    @discardableResult static func set(_ k: String, _ u: String) -> String? { guard let m = mind(u) else { return "That is not an address I can use." }; if k.trimmed.isEmpty { Keys.forget(m); return nil }; return Address.mayCarryKey(m.url) ? Keys.save(k, m) : Address.refused }
}
