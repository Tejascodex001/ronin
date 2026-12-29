import AVFoundation
import Sherpa

/// Whose voice it is. He learns yours once, and in hands-free mode leaves alone what other people, the TV or a video say.
/// It keeps others out of the way; it is no lock. A recording of you, or somebody who sounds much like you, can get through.
/// What he keeps is a row of numbers made from your voice, no sound, in a file only you can read. It never leaves this Mac.
@MainActor final class Owner: ObservableObject {
    static let shared = Owner()
    nonisolated static let file = Config.dir.appending(path: "voice.json")
    static let toRead = "Ronin, open my mail and tell me what is new since this morning. Then find the big spreadsheet from last week, and put the total at the top. Play something quiet, close the windows I don't need, and remind me at half past six to call home."
    @Published private(set) var known = FileManager.default.fileExists(atPath: Owner.file.path)
    @Published private(set) var part: Double?
    @Published private(set) var trouble = ""
    private var engine: AVAudioEngine?, work: Task<Void, Never>?

    /// Listens until there are twelve seconds of voice, at most forty in all.
    func learn() {
        guard work == nil else { return }; trouble = ""; part = 0
        work = Task {
            defer { engine?.inputNode.removeTap(onBus: 0); engine?.stop(); engine = nil; part = nil; work = nil }
            guard await AVCaptureDevice.requestAccess(for: .audio) else { trouble = "He may not use the microphone. Allow it in System Settings, Privacy."; return }
            let e = AVAudioEngine(), f = e.inputNode.outputFormat(forBus: 0), tape = Tape(); guard f.sampleRate > 0 else { trouble = "There is no microphone."; return }
            e.inputNode.installTap(onBus: 0, bufferSize: 2048, format: f) { b, _ in tape.add(b) }
            e.prepare(); do { try e.start() } catch { trouble = "The microphone didn't start."; return }; engine = e
            let end = Date() + 40
            while Date() < end, !Task.isCancelled { try? await Task.sleep(for: .milliseconds(200)); let have = tape.voiced(nil).seconds; part = min(1, have / 12); if have >= 12 { break } }
            if Task.isCancelled { return }; let v = tape.voiced(nil)
            if let n = await Task.detached(operation: { Print.learn(v) }).value { trouble = Owner.keep(n) ? "" : "It could not be saved."; known = trouble.isEmpty; Print.mine = nil } else { trouble = "That was too short or too noisy. Try again in a quiet place, and read the whole text." }
        }
    }
    func stop() { work?.cancel() }
    func forget() { stop(); try? FileManager.default.removeItem(at: Owner.file); known = false; Print.mine = nil }
    private static func keep(_ v: [Float]) -> Bool {
        Config.lock(); guard let d = try? JSONEncoder().encode(v) else { return false }
        return FileManager.default.createFile(atPath: file.path, contents: d, attributes: [.posixPermissions: 0o600])
    }
}

/// Some seconds of sound with the silence taken out.
struct Spoken: Sendable { var sound: [Float] = [], rate = 16000.0; var seconds: Double { Double(sound.count) / rate } }

/// The last part of what the microphone heard, by its place in the sound, so that a sentence can be looked up in it.
final class Tape: @unchecked Sendable {
    private let lock = NSLock(); private var sound: [Float] = [], gone = 0, rate = 16000.0, keep: Double
    init(_ seconds: Double = 40) { keep = seconds }
    func add(_ b: AVAudioPCMBuffer) {
        let n = Int(b.frameLength); guard n > 0 else { return }; var x: [Float]
        if let d = b.floatChannelData?[0] { x = Array(UnsafeBufferPointer(start: d, count: n)) } else if let d = b.int16ChannelData?[0] { x = (0..<n).map { Float(d[$0]) / 32768 } } else { return }
        lock.withLock { rate = b.format.sampleRate; sound += x; x = []; let most = Int(rate * keep); if sound.count > most + Int(rate * 5) { gone += sound.count - most; sound.removeFirst(sound.count - most) } }
    }
    var end: Double { lock.withLock { Double(gone + sound.count) / rate } }
    /// Everything since a moment, silence and all.
    func since(_ t: Double) -> Spoken { lock.withLock { Spoken(sound: Array(sound[min(sound.count, max(0, Int(t * rate) - gone))...]), rate: rate) } }
    /// The loud parts between two moments, in seconds since the start. A quiet part is far below the loudest speech in the same stretch.
    func voiced(_ r: ClosedRange<Double>?) -> Spoken {
        let (x, hz): ([Float], Double) = lock.withLock {
            guard let r else { return (sound, rate) }
            let a = max(0, Int((r.lowerBound - 0.15) * rate) - gone), z = min(sound.count, Int((r.upperBound + 0.15) * rate) - gone); return (a < z ? Array(sound[a..<z]) : [], rate)
        }
        let n = Int(hz / 50); guard n > 0, x.count >= n else { return Spoken(sound: [], rate: hz) }
        let loud = stride(from: 0, through: x.count - n, by: n).map { i in var t: Float = 0; for k in i..<(i + n) { t += x[k] * x[k] }; return (t / Float(n)).squareRoot() }
        let top = loud.sorted()[Int(Double(loud.count - 1) * 0.95)], least = max(0.0015, top * 0.1); var out: [Float] = []; out.reserveCapacity(x.count)
        // A little on both sides of a loud part belongs to it: soft ends of words.
        for i in loud.indices where loud[max(0, i - 3)...min(loud.count - 1, i + 3)].contains(where: { $0 >= least }) { out += x[(i * n)..<((i + 1) * n)] }
        return Spoken(sound: out, rate: hz)
    }
}

/// The small model that turns a voice into numbers (CAM++ from 3D-Speaker, about 10 ms for a sentence), and the comparing.
enum Print {
    private static let lock = NSLock(); nonisolated(unsafe) private static var model: OpaquePointer?, kept: [Float]?
    static var mine: [Float]? {
        get { lock.withLock { if kept == nil { kept = (try? Data(contentsOf: Owner.file)).flatMap { try? JSONDecoder().decode([Float].self, from: $0) } }; return kept } }
        set { lock.withLock { kept = newValue } }
    }
    static func of(_ v: Spoken) -> [Float]? {
        lock.withLock {
            if model == nil {
                guard let f = Bundle.main.path(forResource: "owner", ofType: "onnx", inDirectory: "voice") else { return nil }
                var c = SherpaOnnxSpeakerEmbeddingExtractorConfig(); c.num_threads = 1
                model = f.withCString { m in "cpu".withCString { p in c.model = m; c.provider = p; return SherpaOnnxCreateSpeakerEmbeddingExtractor(&c) } }
            }
            guard let model, !v.sound.isEmpty, let s = SherpaOnnxSpeakerEmbeddingExtractorCreateStream(model) else { return nil }; defer { SherpaOnnxDestroyOnlineStream(s) }
            SherpaOnnxOnlineStreamAcceptWaveform(s, Int32(v.rate), v.sound, Int32(v.sound.count)); SherpaOnnxOnlineStreamInputFinished(s)
            guard SherpaOnnxSpeakerEmbeddingExtractorIsReady(model, s) != 0, let e = SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(model, s) else { return nil }
            defer { SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(e) }
            return even(Array(UnsafeBufferPointer(start: e, count: Int(SherpaOnnxSpeakerEmbeddingExtractorDim(model)))))
        }
    }
    private static func even(_ a: [Float]) -> [Float]? { let n = a.reduce(0) { $0 + $1 * $1 }.squareRoot(); return n > 0 && n.isFinite ? a.map { $0 / n } : nil }
    static func alike(_ a: [Float], _ b: [Float]) -> Float { a.count == b.count ? zip(a, b).reduce(0) { $0 + $1.0 * $1.1 } : 0 }
    /// Three seconds at a time, and the parts have to fit each other: else there was a second voice or too much noise in it.
    static func learn(_ v: Spoken) -> [Float]? {
        let n = Int(v.rate * 3); guard v.sound.count >= n * 3 else { return nil }
        let l = stride(from: 0, through: v.sound.count - n, by: n).compactMap { of(Spoken(sound: Array(v.sound[$0..<($0 + n)]), rate: v.rate)) }; guard l.count >= 3 else { return nil }
        var m = [Float](repeating: 0, count: l[0].count); for x in l { for i in m.indices { m[i] += x[i] } }
        guard let m = even(m), l.allSatisfy({ alike($0, m) > 0.55 }) else { return nil }; return m
    }
    /// How alike it has to be. Measured on clear readings by 26 people: from 1.5 seconds on, 0.4 lets in about 1 stranger's sentence in 100 and sends the right person away less than 1 time in 100; noise makes you score lower, so it is not set higher. A lone "yes" says little about a voice, so there it has to be lower.
    static func least(_ seconds: Double) -> Float { seconds >= 1.2 ? 0.4 : seconds >= 0.7 ? 0.36 : 0.3 }
    /// Nil when there is nothing to compare.
    static func same(_ v: Spoken) -> (yes: Bool, how: Float)? { guard let m = mine, v.seconds >= 0.2, let p = of(v) else { return nil }; let a = alike(p, m); return (a >= least(v.seconds), a) }
}
