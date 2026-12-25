import AVFoundation

/// Where his voice comes from: the small one that comes with him, a voice of the Mac, or a voice server you choose.
/// Nearly every voice server speaks the same way (POST /audio/speech), Svara among them, so one way in is enough.
enum Speech {
    struct Sound { var samples: [Float], rate: Double }
    struct Problem: LocalizedError { let text: String; var errorDescription: String? { text } }
    private static let longest = 60.0 * 5   // seconds of sound in one answer; more than that is a mistake

    // MARK: the Mac's own voices
    static var macVoices: [(id: String, name: String)] {
        AVSpeechSynthesisVoice.speechVoices().filter { !$0.voiceTraits.contains(.isNoveltyVoice) }.sorted { ($0.quality.rawValue, $1.name) > ($1.quality.rawValue, $0.name) }
            .map { ($0.identifier, "\($0.name) (\(Locale.current.localizedString(forIdentifier: $0.language) ?? $0.language))") }
    }
    static func mac(_ text: String, _ voice: String) -> Sound? {
        let u = AVSpeechUtterance(string: text), done = DispatchSemaphore(value: 0), s = AVSpeechSynthesizer(), box = Box()
        u.voice = AVSpeechSynthesisVoice(identifier: voice) ?? AVSpeechSynthesisVoice(language: "en-IN")
        s.write(u) { b in
            guard let b = b as? AVAudioPCMBuffer, b.frameLength > 0 else { done.signal(); return }
            box.add(mono(b), b.format.sampleRate)
        }
        guard done.wait(timeout: .now() + 20) == .success else { s.stopSpeaking(at: .immediate); return nil }
        return box.sound
    }
    private final class Box: @unchecked Sendable {
        private let lock = NSLock(); private var all: [Float] = [], rate = 0.0
        func add(_ s: [Float], _ r: Double) { lock.withLock { all += s; rate = r } }
        var sound: Sound? { lock.withLock { all.isEmpty ? nil : Sound(samples: all, rate: rate) } }
    }
    private static func mono(_ b: AVAudioPCMBuffer) -> [Float] {
        let n = Int(b.frameLength), gap = b.stride
        if let d = b.floatChannelData?[0] { return (0..<n).map { d[$0 * gap] } }
        if let d = b.int16ChannelData?[0] { return (0..<n).map { Float(d[$0 * gap]) / 32768 } }
        if let d = b.int32ChannelData?[0] { return (0..<n).map { Float(d[$0 * gap]) / 2_147_483_648 } }
        return []
    }

    // MARK: a voice server
    /// The address as typed, made whole: "10.0.0.5:8080" and "https://x.y/v1/" both work.
    static func base(_ typed: String) -> URL? {
        var t = typed.trimmed; guard !t.isEmpty else { return nil }
        if !t.contains("://") { t = (isNear(t.components(separatedBy: CharacterSet(charactersIn: ":/"))[0]) ? "http://" : "https://") + t }
        while t.hasSuffix("/") { t.removeLast() }; if t.hasSuffix("/audio/speech") { t.removeLast(13) }
        guard var c = URLComponents(string: t), let h = c.host, !h.isEmpty, c.user == nil, c.password == nil else { return nil }
        if c.path.isEmpty { c.path = "/v1" }; c.query = nil; c.fragment = nil; return c.url
    }
    /// This Mac, the same house or office network, and Tailscale. Only these may be used without https.
    static func isNear(_ host: String) -> Bool {
        let h = host.lowercased().trimmingCharacters(in: ["[", "]"]); if h == "localhost" || h == "::1" || h.hasSuffix(".local") || h.hasSuffix(".ts.net") { return true }
        let p = h.split(separator: ".", omittingEmptySubsequences: false).map { UInt8($0) }; guard p.count == 4, !p.contains(nil) else { return false }
        let a = p[0]!, b = p[1]!; return a == 127 || a == 10 || a == 192 && b == 168 || a == 172 && (16...31).contains(b) || a == 100 && (64...127).contains(b)
    }
    private static func ask(_ u: URL, _ seconds: Double) throws -> URLRequest {
        guard u.scheme == "https" || u.scheme == "http" && isNear(u.host() ?? "") else { throw Problem(text: "Use an https address. Plain http is only for this Mac, your own network and Tailscale.") }
        var q = URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: seconds)
        if let k = VoiceKey.get(u), !k.isEmpty { q.setValue("Bearer " + k, forHTTPHeaderField: "Authorization") }; return q
    }
    /// A server that sends us on to another host would get the text and the key there, so that is refused.
    private final class Stay: NSObject, URLSessionTaskDelegate {
        func urlSession(_ s: URLSession, task: URLSessionTask, willPerformHTTPRedirection r: HTTPURLResponse, newRequest q: URLRequest) async -> URLRequest? { nil }
    }
    private static let web: URLSession = { let c = URLSessionConfiguration.ephemeral; c.httpCookieStorage = nil; return URLSession(configuration: c, delegate: Stay(), delegateQueue: nil) }()
    private static func explain(_ code: Int) -> String { switch code { case 401, 403: "The voice server wants a key, or doesn't accept this one."; case 404: "There is no voice service at that address."; case 429: "The voice server is busy."; case 300..<400: "The voice server sends me on to another address. Type that one instead."; default: "The voice server answered with error \(code)." } }

    static func server(_ text: String, _ cfg: Config) async throws -> Sound {
        guard let b = base(cfg.voiceURL) else { throw Problem(text: "Type the address of your voice server in Settings, Voice.") }
        var q = try ask(b.appending(path: "audio/speech"), 15); q.httpMethod = "POST"; q.setValue("application/json", forHTTPHeaderField: "Content-Type")
        q.httpBody = try JSONSerialization.data(withJSONObject: ["model": cfg.voiceModel.isEmpty ? "tts-1" : cfg.voiceModel, "input": String(text.prefix(4000)), "voice": cfg.voiceName.isEmpty ? "alloy" : cfg.voiceName, "response_format": "wav"])
        let (d, r) = try await web.data(for: q), h = r as? HTTPURLResponse; if let c = h?.statusCode, c != 200 { throw Problem(text: explain(c)) }
        guard let s = decode(d, h?.value(forHTTPHeaderField: "Content-Type") ?? "", Double(h?.value(forHTTPHeaderField: "X-Sample-Rate") ?? "")) else { throw Problem(text: "The voice server sent something that is no sound.") }; return s
    }
    /// The voices a server offers. Servers answer in a few shapes: names, or objects with an id.
    static func voices(_ cfg: Config) async throws -> [String] {
        guard let b = base(cfg.voiceURL) else { throw Problem(text: "That address is not valid.") }; var last = "It answered, but has no list of voices. Type the name of one."
        for p in ["voices", "audio/voices"] {
            let (d, r) = try await web.data(for: try ask(b.appending(path: p), 6)); let c = (r as? HTTPURLResponse)?.statusCode ?? 0
            guard c == 200 else { if c != 404, c != 405 { last = explain(c) }; continue }
            let j = try? JSONSerialization.jsonObject(with: d), l = (j as? [String: Any]).flatMap { $0["voices"] ?? $0["data"] } ?? j
            let names = (l as? [Any] ?? []).compactMap { v -> String? in v as? String ?? (v as? [String: Any]).flatMap { ($0["voice_id"] ?? $0["id"] ?? $0["name"]) as? String } }
            if !names.isEmpty { return Array(names.prefix(500)) }
        }
        throw Problem(text: last)
    }
    /// WAV and other sound files by way of the Mac's own reader; bare numbers when the server says it is PCM.
    static func decode(_ d: Data, _ kind: String, _ rate: Double?) -> Sound? {
        guard d.count > 44, d.count < 100_000_000 else { return nil }
        if kind.lowercased().contains("pcm") || kind.lowercased().contains("l16"), !d.starts(with: Data("RIFF".utf8)) {
            let n = d.count / 2; return Sound(samples: d.withUnsafeBytes { b in (0..<n).map { Float(Int16(littleEndian: b.loadUnaligned(fromByteOffset: $0 * 2, as: Int16.self))) / 32768 } }, rate: rate.flatMap { (8000...96_000).contains($0) ? $0 : nil } ?? 24_000)
        }
        let u = FileManager.default.temporaryDirectory.appending(path: "ronin-voice-\(UUID().uuidString)"); defer { try? FileManager.default.removeItem(at: u) }
        guard (try? whole(d).write(to: u)) != nil, let f = try? AVAudioFile(forReading: u), f.length > 0, Double(f.length) / f.processingFormat.sampleRate < longest,
              let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: AVAudioFrameCount(f.length)), (try? f.read(into: b)) != nil, b.frameLength > 0 else { return nil }
        return Sound(samples: mono(b), rate: f.processingFormat.sampleRate)
    }
    /// Servers that make sound while they send it don't know its length yet and write a made-up one. It is put right here.
    private static func whole(_ d: Data) -> Data {
        var d = Data(d); guard d.starts(with: Data("RIFF".utf8)) else { return d }
        func put(_ n: Int, _ at: Int) { withUnsafeBytes(of: UInt32(clamping: n).littleEndian) { d.replaceSubrange(at..<at + 4, with: $0) } }
        var at = 12
        while at + 8 <= d.count { let n = Int(d.withUnsafeBytes { UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: at + 4, as: UInt32.self)) })
            if d[at..<at + 4] == Data("data".utf8) { if n == 0 || at + 8 + n > d.count { put(d.count - at - 8, at + 4) }; put(d.count - 8, 4); break }
            at += 8 + n + n % 2 }
        return d
    }
}

/// The key of a voice server, kept in the Keychain of the Mac under the server's address, never in a file.
enum VoiceKey {
    private static func find(_ u: URL) -> [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: "Ronin voice server", kSecAttrAccount: "\(u.scheme ?? "")://\(u.host() ?? ""):\(u.port ?? 0)"] }
    static func get(_ u: URL) -> String? { var q = find(u), r: CFTypeRef?; q[kSecReturnData] = true; return SecItemCopyMatching(q as CFDictionary, &r) == errSecSuccess ? (r as? Data).map { String(decoding: $0, as: UTF8.self) } : nil }
    @discardableResult static func set(_ k: String, _ u: URL) -> Bool {
        SecItemDelete(find(u) as CFDictionary); guard !k.trimmed.isEmpty else { return true }
        var q = find(u); q[kSecValueData] = Data(k.trimmed.utf8); q[kSecAttrAccessible] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly; return SecItemAdd(q as CFDictionary, nil) == errSecSuccess
    }
}
