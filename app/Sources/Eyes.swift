import CryptoKit
import Foundation

/// Finds the spot for "the brush tool in the bar on the left" in a picture of a window. Most brains see a picture but miss by a hand's width when they point; this small model is made for pointing and hits within a few pixels.
/// It runs on this Mac only, shut off from the internet and your files. It says where, never whether: every rule about what may be clicked stays in Screen.
@MainActor final class Eyes: ObservableObject {
    static let shared = Eyes()
    /// Holo 3.1 4B by H Company, Apache-2.0. Measured with bench/eyes. Pinned: another file under this name is never used.
    nonisolated static let folder = Config.dir.appending(path: "eyes")
    private static let from = "https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF/resolve/72283b3ae666b79a6408dfa69d8b38643dac7fa8/"
    nonisolated private static let parts: [(name: String, file: String, sha: String, size: Int64)] = [
        ("model.gguf", "Holo-3.1-4B.Q4_K_M.gguf", "cfdd26e8e9ee34de0c052ea68fb5c61dd8f34986fa3e1b631e2bab6ab1b44ac9", 3_066_386_464),
        ("eyes.gguf", "Holo-3.1-4B.mmproj-Q8_0.gguf", "5118fd0455a94250a52ef741d5c3c836a6187e0ca18f851caf4abd746769aeac", 366_895_424)]
    #if RONIN_TEST
    /// Tests try other models here.
    nonisolated private static let other = ProcessInfo.processInfo.environment["RONIN_EYES"].map { URL(filePath: $0) }
    #else
    nonisolated private static let other: URL? = nil
    #endif
    nonisolated private static func file(_ n: String) -> URL { (other ?? folder).appending(path: n) }
    nonisolated private static func there() -> Bool { other != nil || parts.allSatisfy { p in ((try? FileManager.default.attributesOfItem(atPath: file(p.name).path))?[.size] as? NSNumber)?.int64Value == p.size } }
    @Published private(set) var here = Eyes.there()
    @Published private(set) var part: Double?
    @Published private(set) var trouble = ""
    var ready: Bool { here && FileManager.default.isExecutableFile(atPath: Sense.exe.path) }

    // MARK: the helper
    private var p: Process?, line: Pipe?, port = 0, key = "", mark = "", rest: Task<Void, Never>?, reading: (pic: Data, job: Task<Bool, Never>)?
    /// It takes about four gigabytes while it runs, so after two quiet minutes it goes and gives them back.
    private func start() -> Bool {
        rest?.cancel(); rest = Task { try? await Task.sleep(for: .seconds(120)); if !Task.isCancelled { quit() } }
        if let p, p.isRunning { return true }
        // A Mac that is short of memory gets slow for everything else: then he does without.
        if Eyes.tight { Trail.add("  the eyes stay shut: the Mac is short of memory"); return false }
        line = nil; mark = ""; reading = nil; guard ready, let n = Sense.freePort() else { return false }; port = n; key = UUID().uuidString
        let (q, i) = Sense.helper(Eyes.parts.map { Eyes.file($0.name) }, port, key, ["--mmproj", Eyes.file("eyes.gguf").resolvingSymlinksInPath().path, "-c", "8192", "-cms", "0", "-ctxcp", "4", "-cram", "0"])
        do { try q.run() } catch { Trail.add("  the eyes didn't start: \(error.localizedDescription)"); return false }; p = q; line = i; return true
    }
    /// What macOS itself says about it: 1 is fine, 2 tight, 4 critical.
    private static var tight: Bool { var v: Int32 = 1, n = MemoryLayout<Int32>.size; return sysctlbyname("kern.memorystatus_vm_pressure_level", &v, &n, nil, 0) == 0 && v >= 4 }
    func quit() { rest?.cancel(); rest = nil; reading?.job.cancel(); reading = nil; try? line?.fileHandleForWriting.close(); line = nil; p = nil; mark = "" }
    private func send(_ path: String, _ body: [String: Any]? = nil, wait: Double) async -> [String: Any]? {
        guard let u = URL(string: "http://127.0.0.1:\(port)\(path)") else { return nil }; var r = URLRequest(url: u, timeoutInterval: wait); r.setValue("Bearer " + key, forHTTPHeaderField: "Authorization")
        if let body { r.httpMethod = "POST"; r.setValue("application/json", forHTTPHeaderField: "Content-Type"); r.httpBody = try? JSONSerialization.data(withJSONObject: body) }
        guard let (d, h) = try? await URLSession.shared.data(for: r, delegate: NoDetour.one), (h as? HTTPURLResponse)?.statusCode == 200 else { return nil }; return (try? JSONSerialization.jsonObject(with: d)) as? [String: Any]
    }
    /// Loading it takes two seconds, the first time a little more.
    private func up() async -> Bool {
        guard start() else { return false }; if !mark.isEmpty { return true }
        for _ in 0..<150 { if Task.isCancelled || p?.isRunning != true { return false }; if await send("/health", wait: 1)?["status"] as? String == "ok", let m = await send("/props", wait: 3)?["media_marker"] as? String ?? Optional("<__media__>") { mark = m; return true }; try? await Task.sleep(for: .milliseconds(100)) }
        return false
    }
    private var head: String { "<|im_start|>user\n\(mark)This is a window on a computer.\n" }

    /// Reads a picture while the brain still thinks about it. The question then takes half a second and not two and a half.
    func ahead(_ pic: Data) {
        guard ready, reading?.pic != pic else { return }; reading?.job.cancel()
        reading = (pic, Task { guard await up(), !Task.isCancelled else { return false }; return await send("/completion", ["prompt": ["prompt_string": head, "multimodal_data": [pic.base64EncodedString()]] as [String: Any], "n_predict": 0, "cache_prompt": true], wait: 30) != nil })
    }
    /// Where it is, counted from 0 to 1 across and down. Nil when the eyes don't work.
    func find(_ what: String, _ pic: Data) async -> CGPoint? {
        guard ready else { return nil }; ahead(pic); if let r = reading { _ = await r.job.value }; guard await up() else { return nil }; let began = Date()
        // What is asked for is one line of plain words: nothing in it can pass for the end of the question.
        let ask = String(what.replacing(regex: "<\\|[^>]*>|\\s+", with: " ").trimmed.prefix(200)), int = ["type": "integer", "minimum": 0, "maximum": 1000] as [String: Any]
        let q: [String: Any] = ["prompt": ["prompt_string": head + "Where do you click for: \(ask)? Answer with the middle of it as JSON {\"x\": .., \"y\": ..}, from 0 to 1000 on both axes, (0,0) is the top left and (1000,1000) the bottom right.<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n", "multimodal_data": [pic.base64EncodedString()]] as [String: Any],
            "n_predict": 40, "temperature": 0, "cache_prompt": true, "json_schema": ["type": "object", "properties": ["x": int, "y": int], "required": ["x", "y"], "additionalProperties": false] as [String: Any]]
        guard let t = await send("/completion", q, wait: 30)?["content"] as? String, let o = try? JSONSerialization.jsonObject(with: Data(t.utf8)) as? [String: Any], let x = (o["x"] as? NSNumber)?.doubleValue, let y = (o["y"] as? NSNumber)?.doubleValue else { Trail.add("  the eyes gave no answer"); return nil }
        Trail.add("  the eyes: \"\(ask)\" is at \(Int(x)), \(Int(y)) of 1000, in \(Int(Date().timeIntervalSince(began) * 1000)) ms"); return CGPoint(x: min(0.999, x / 1000), y: min(0.999, y / 1000))
    }

    /// One answer in a fixed form, for the private brain. The rules come first and never change, so they are read only once.
    func think(_ rules: String, _ ask: String, _ pic: Data?, _ grammar: String) async -> [String: Any]? {
        guard ready, await up() else { return nil }; reading = nil
        let text = "<|im_start|>system\n\(rules)<|im_end|>\n<|im_start|>user\n\(pic == nil ? "" : mark)\(ask)<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n"
        let q: [String: Any] = ["prompt": pic.map { ["prompt_string": text, "multimodal_data": [$0.base64EncodedString()]] as [String: Any] } ?? text, "n_predict": 400, "temperature": 0, "cache_prompt": true, "grammar": grammar]
        guard let r = await send("/completion", q, wait: 60), let t = r["content"] as? String else { return nil }
        if let m = r["timings"] as? [String: Any] { if ProcessInfo.processInfo.environment["RONIN_EYES"] != nil { print("  read \((m["prompt_n"] as? NSNumber)?.intValue ?? 0) in \((m["prompt_ms"] as? NSNumber)?.intValue ?? 0) ms, wrote \((m["predicted_n"] as? NSNumber)?.intValue ?? 0) in \((m["predicted_ms"] as? NSNumber)?.intValue ?? 0) ms") }; Trail.add("  this Mac read \((m["prompt_n"] as? NSNumber)?.intValue ?? 0) in \((m["prompt_ms"] as? NSNumber)?.intValue ?? 0) ms, wrote \((m["predicted_n"] as? NSNumber)?.intValue ?? 0) in \((m["predicted_ms"] as? NSNumber)?.intValue ?? 0) ms") }
        return (try? JSONSerialization.jsonObject(with: Data(t.utf8))) as? [String: Any]
    }
    /// Loads it ahead of time, while the user still talks.
    func wake(_ rules: String) { guard ready, p?.isRunning != true || mark.isEmpty else { return }; Task { if await up() { _ = await send("/completion", ["prompt": "<|im_start|>system\n\(rules)<|im_end|>\n<|im_start|>user\n", "n_predict": 0, "cache_prompt": true], wait: 30) } } }

    // MARK: getting it
    private var load: Task<Void, Never>?
    func get() {
        guard load == nil else { return }; trouble = ""; part = 0
        load = Task {
            defer { load = nil; part = nil }; let all = Double(Eyes.parts.map(\.size).reduce(0, +)); var had = 0.0
            do {
                Config.lock(); try FileManager.default.createDirectory(at: Eyes.folder, withIntermediateDirectories: true)
                for x in Eyes.parts {
                    let to = Eyes.file(x.name), before = had, share = Double(x.size) / all; defer { had += share }
                    if await Task.detached(operation: { Sense.right(to, x.sha) }).value { continue }
                    let w = Sense.Watch { v in Task { @MainActor in if Eyes.shared.part != nil { Eyes.shared.part = before + v * share } } }, (tmp, h) = try await URLSession.shared.download(from: URL(string: Eyes.from + x.file)!, delegate: w); defer { try? FileManager.default.removeItem(at: tmp) }
                    guard (h as? HTTPURLResponse)?.statusCode == 200 else { trouble = "The download didn't work. Try again later."; return }
                    guard await Task.detached(operation: { Sense.right(tmp, x.sha) }).value else { trouble = "The file that came is not the right one, so it was thrown away."; return }
                    try? FileManager.default.removeItem(at: to); try FileManager.default.moveItem(at: tmp, to: to)
                }
                here = Eyes.there()
            } catch { if !Task.isCancelled { trouble = "The download broke off: \(error.localizedDescription)" } }
        }
    }
    func stopGetting() { load?.cancel() }
    func remove() { quit(); try? FileManager.default.removeItem(at: Eyes.folder); here = false }
}
