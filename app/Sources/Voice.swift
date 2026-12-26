import AVFoundation
import Sherpa

/// Ronin's voice: Supertonic 3 on this Mac, then the deep, slightly metallic treatment.
/// The model runs in a helper process that starts on first use and quits after a quiet minute: freeing the model inside the app
/// does not give its 400 MB back to the Mac, ending a process does.
final class Voice: @unchecked Sendable {
    var onLevel: (@Sendable (Float) -> Void)?, onStart: (@Sendable () -> Void)?, onDone: (@Sendable () -> Void)?
    private let q = DispatchQueue(label: "ronin.voice", qos: .userInitiated)
    private let lock = NSLock()
    private var host: VoiceHost?, engine: AVAudioEngine?, player: AVAudioPlayerNode?
    private var turn = 0, waiting = 0, used = Date(), playing = 24_000.0
    private let folder: URL
    private final class Answer: @unchecked Sendable { var sound: Speech.Sound?, trouble = "" }   // written before the signal, read after it
    private var fetch: Task<Void, Never>?
    /// Why the voice server did not answer the last time, or empty.
    private(set) var trouble = ""
    private var failed = Date.distantPast
    /// Another server was picked, or the user wants to try again.
    func retry() { q.async { [self] in failed = .distantPast; lock.withLock { trouble = "" } } }
    var silent = false   // test runs: everything happens, nothing is heard
    init(folder: URL) { self.folder = folder }

    /// Makes the finished sound for one sentence. Only called on `q`.
    private func make(_ text: String, _ cfg: Config, _ mine: Int? = nil) -> (samples: [Float], rate: Double)? {
        if cfg.voiceFrom == "mac", let a = Speech.mac(text, cfg.macVoice) { return (a.samples, a.rate) }
        if cfg.voiceFrom == "server", Date().timeIntervalSince(failed) > 60 {   // one that just failed is left alone for a minute, so he is not slow each time
            let box = Answer(), wait = DispatchSemaphore(value: 0)
            let t = Task.detached { do { box.sound = try await Speech.server(text, cfg) } catch { box.trouble = error.localizedDescription }; wait.signal() }
            lock.withLock { fetch = t; if let mine, mine != turn { t.cancel() } }; wait.wait(); lock.withLock { fetch = nil; if !t.isCancelled { trouble = box.trouble; if box.sound == nil { failed = Date() } } }
            if let a = box.sound { return (a.samples, a.rate) }; if t.isCancelled { return nil }   // else his own voice steps in, so he never falls silent
        }
        if host == nil { host = VoiceHost(folder: folder) }
        defer { used = Date() }
        guard let a = host?.ask(text, cfg.voice) else { host?.quit(); host = nil; return nil }
        return (Voice.treat(a.samples, a.rate, pitch: cfg.pitch, metallic: cfg.metallic), a.rate)
    }

    /// Lower the pitch a little, lift the bass, add two very short echoes for the metal, then even out the loudness.
    static func treat(_ x: [Float], _ rate: Double, pitch: Double, metallic: Bool) -> [Float] {
        let n = Int(Double(x.count) / pitch); guard n > 2 else { return x }
        var y = [Float](repeating: 0, count: n + Int(rate * 0.03))
        for i in 0..<n { let p = Double(i) * pitch, k = Int(p), f = Float(p - Double(k)); y[i] = k + 1 < x.count ? x[k] * (1 - f) + x[k + 1] * f : 0 }
        // Low shelf: +4 dB below 120 Hz.
        let A = pow(10.0, 4.0 / 40), w = 2 * Double.pi * 120 / rate, cs = cos(w), al = sin(w) / 2 * 2.0.squareRoot(), sq = 2 * A.squareRoot() * al
        let a0 = (A + 1) + (A - 1) * cs + sq
        let b0 = A * ((A + 1) - (A - 1) * cs + sq) / a0, b1 = 2 * A * ((A - 1) - (A + 1) * cs) / a0, b2 = A * ((A + 1) - (A - 1) * cs - sq) / a0
        let a1 = -2 * ((A - 1) + (A + 1) * cs) / a0, a2 = ((A + 1) + (A - 1) * cs - sq) / a0
        var x1 = 0.0, x2 = 0.0, y1 = 0.0, y2 = 0.0
        for i in y.indices { let v = Double(y[i]), o = b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = v; y2 = y1; y1 = o; y[i] = Float(o) }
        if metallic {
            let d1 = Int(rate * 0.011), d2 = Int(rate * 0.023), dry = y, hp = Float(exp(-2 * Double.pi * 900 / rate)); var low: Float = 0
            for i in y.indices {
                if i >= d1 { y[i] += dry[i - d1] * 0.38 }
                if i >= d2 { let v = dry[i - d2]; low = v * (1 - hp) + low * hp; y[i] += (v - low) * 0.2 }
            }
        }
        // Compressor (3:1 above -18 dB), then a steady speaking level.
        let at = Float(exp(-1 / (rate * 0.005))), re = Float(exp(-1 / (rate * 0.08))), th: Float = 0.126; var env: Float = 0
        for i in y.indices { let v = abs(y[i]); env = v > env ? at * env + (1 - at) * v : re * env + (1 - re) * v; if env > th { y[i] *= pow(env / th, -2.0 / 3) } }
        var sum: Float = 0, cnt: Float = 0; for v in y where abs(v) > 0.01 { sum += v * v; cnt += 1 }
        let gain = 0.16 / max(0.02, (sum / max(1, cnt)).squareRoot())
        for i in y.indices { y[i] = tanh(y[i] * gain) * 0.92 }
        return y
    }

    /// What should be said aloud: no markdown, links or code.
    static func clean(_ s: String) -> String {
        s.replacing(regex: "```[\\s\\S]*?```", with: " ").replacing(regex: "\\[([^\\]]+)\\]\\([^)]*\\)", with: "$1").replacing(regex: "https?://\\S+", with: "")
            .replacing(regex: "(?m)^\\s*(?:[-*•]|#{1,6})\\s+", with: "").replacing(regex: "[*_`#>|]", with: "").replacing(regex: "\\s+", with: " ").trimmed
    }

    func say(_ sentence: String, _ cfg: Config) {
        let text = Voice.clean(sentence); guard text.contains(where: { $0.isLetter || $0.isNumber }) else { return }
        let mine = lock.withLock { waiting += 1; return turn }
        q.async { [self] in
            guard lock.withLock({ mine == turn }) else { return }
            guard let a = make(text, cfg, mine), lock.withLock({ mine == turn }) else { finished(mine); return }
            play(a.samples, a.rate, mine)
        }
    }
    /// When he last stopped talking.
    var ended: Date { lock.withLock { over } }
    private var over = Date.distantPast
    var busy: Bool { lock.withLock { waiting > 0 } }

    /// The next sentence may come from another voice with another sample rate, while the player keeps the one it started with.
    private static func fit(_ s: [Float], _ from: Double, _ to: Double) -> [Float] {
        guard from != to, s.count > 1 else { return s }; let k = from / to
        return (0..<Int(Double(s.count) / k)).map { let p = Double($0) * k, i = min(Int(p), s.count - 2), f = Float(min(1, p - Double(i))); return s[i] * (1 - f) + s[i + 1] * f }
    }
    private func play(_ raw: [Float], _ own: Double, _ mine: Int) {
        let rate = engine == nil ? own : playing, s = Voice.fit(raw, own, rate); playing = rate
        let fmt = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1)!
        guard let buf = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: AVAudioFrameCount(s.count)) else { return finished(mine) }
        buf.frameLength = buf.frameCapacity; s.withUnsafeBufferPointer { buf.floatChannelData![0].update(from: $0.baseAddress!, count: s.count) }
        if engine == nil {
            let e = AVAudioEngine(), p = AVAudioPlayerNode(); e.attach(p); e.connect(p, to: e.mainMixerNode, format: fmt)
            p.installTap(onBus: 0, bufferSize: 1024, format: fmt) { [weak self] b, _ in
                guard let d = b.floatChannelData?[0] else { return }; var t: Float = 0; let n = Int(b.frameLength); for i in 0..<n { t += d[i] * d[i] }
                self?.onLevel?(min(1, (t / Float(max(1, n))).squareRoot() * 4.5))
            }
            if silent { e.mainMixerNode.outputVolume = 0 }
            do { try e.start() } catch { finished(mine); return }
            engine = e; player = p
        }
        onStart?()
        player?.scheduleBuffer(buf, completionCallbackType: .dataPlayedBack) { [weak self] _ in self?.finished(mine) }
        if player?.isPlaying == false { player?.play() }
    }

    private func finished(_ mine: Int) {
        let last = lock.withLock { () -> Bool in guard mine == turn, waiting > 0 else { return false }; waiting -= 1; over = Date(); return waiting == 0 }
        if last { onLevel?(0); onDone?(); rest() }
    }
    private func rest() {
        q.asyncAfter(deadline: .now() + 3) { [self] in if !busy { closeAudio() } }
        q.asyncAfter(deadline: .now() + 60) { [self] in if !busy, Date().timeIntervalSince(used) > 55 { unload() } }
    }
    private func unload() { host?.quit(); host = nil }
    var hostMB: Int { q.sync { host.map { memoryMB($0.pid) } ?? 0 } }
    func dropNow() { q.sync { unload() } }
    private func closeAudio() { player?.removeTap(onBus: 0); player?.stop(); engine?.stop(); engine = nil; player = nil }
    func stop() { lock.withLock { turn += 1; if waiting > 0 { over = Date() }; waiting = 0; fetch?.cancel() }; q.async { [self] in closeAudio(); onLevel?(0) }; rest() }

    /// Writes one line to a sound file (used by `--say`).
    func render(_ text: String, _ cfg: Config, to url: URL) -> Double? {
        q.sync {
            let t = Date(); guard let a = make(Voice.clean(text), cfg) else { return nil }
            let took = Date().timeIntervalSince(t), fmt = AVAudioFormat(standardFormatWithSampleRate: a.rate, channels: 1)!
            guard let b = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: AVAudioFrameCount(a.samples.count)), let f = try? AVAudioFile(forWriting: url, settings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: a.rate, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16]) else { return nil }
            b.frameLength = b.frameCapacity; for i in a.samples.indices { b.floatChannelData![0][i] = a.samples[i] }
            try? f.write(from: b); return took
        }
    }
}

/// The helper: Ronin's own program started with `--voice-host`. One request per line in; sample count, rate and samples out.
final class VoiceHost {
    private let p = Process(), i = Pipe(), o = Pipe()
    init?(folder: URL) {
        signal(SIGPIPE, SIG_IGN)
        p.executableURL = Bundle.main.executableURL; p.arguments = ["--voice-host", folder.path]; p.standardInput = i; p.standardOutput = o; p.standardError = FileHandle.nullDevice
        do { try p.run() } catch { return nil }
    }
    var pid: Int32 { p.processIdentifier }
    func quit() { try? i.fileHandleForWriting.close(); if p.isRunning { p.terminate() } }
    private func read(_ n: Int) -> Data? {
        var d = Data(); while d.count < n { guard let c = try? o.fileHandleForReading.read(upToCount: n - d.count), !c.isEmpty else { return nil }; d.append(c) }; return d
    }
    func ask(_ text: String, _ voice: Int) -> (samples: [Float], rate: Double)? {
        guard var line = try? JSONSerialization.data(withJSONObject: ["text": text, "voice": voice] as [String: Any]) else { return nil }
        line.append(10); guard (try? i.fileHandleForWriting.write(contentsOf: line)) != nil, let h = read(8) else { return nil }
        let n = h.withUnsafeBytes { ($0.loadUnaligned(as: Int32.self), $0.loadUnaligned(fromByteOffset: 4, as: Int32.self)) }
        guard n.0 > 0, n.0 < 50_000_000, let d = read(Int(n.0) * 4) else { return nil }
        return (d.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }, Double(n.1))
    }

    static func serve(_ folder: URL) -> Never {
        let out = FileHandle(fileDescriptor: dup(1)); dup2(2, 1)   // so a message printed by the engine can't end up in the sound
        var c = SherpaOnnxOfflineTtsConfig()
        func s(_ f: String) -> UnsafePointer<CChar> { UnsafePointer(strdup(folder.appending(path: f).path)!) }
        c.model.supertonic.duration_predictor = s("duration_predictor.int8.onnx"); c.model.supertonic.text_encoder = s("text_encoder.int8.onnx")
        c.model.supertonic.vector_estimator = s("vector_estimator.int8.onnx"); c.model.supertonic.vocoder = s("vocoder.int8.onnx")
        c.model.supertonic.tts_json = s("tts.json"); c.model.supertonic.unicode_indexer = s("unicode_indexer.bin"); c.model.supertonic.voice_style = s("voice.bin")
        c.model.num_threads = 4; c.max_num_sentences = 1; c.silence_scale = 0.2
        guard let tts = SherpaOnnxCreateOfflineTts(&c) else { exit(1) }
        while let line = readLine() {   // ends by itself when Ronin quits
            guard let r = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any], let text = r["text"] as? String else { exit(1) }
            var g = SherpaOnnxGenerationConfig(); g.speed = 1.05; g.sid = Int32(r["voice"] as? Int ?? 6); g.num_steps = 6; g.silence_scale = 0.2
            let a = "{\"lang\":\"en\"}".withCString { x in g.extra = x; return text.withCString { SherpaOnnxOfflineTtsGenerateWithConfig(tts, $0, &g, nil, nil) } }
            var head = [a?.pointee.n ?? 0, a?.pointee.sample_rate ?? 0]; var d = Data(bytes: &head, count: 8)
            if let a { if a.pointee.n > 0 { d.append(Data(bytes: a.pointee.samples, count: Int(a.pointee.n) * 4)) }; SherpaOnnxDestroyOfflineTtsGeneratedAudio(a) }
            do { try out.write(contentsOf: d) } catch { exit(0) }
        }
        exit(0)
    }
}
