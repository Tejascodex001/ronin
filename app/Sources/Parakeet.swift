import Foundation
import Sherpa
import SwiftUI

/// His better hearing, yours to get or leave. Apple's recogniser still shows the words while you speak and finds the end of a sentence; then this one hears the same sound again, and its words count.
/// In a noisy room it gets about one word in four wrong, Apple's two in three. Without it, or when it fails, he takes what Apple heard. Sound never leaves the Mac.
@MainActor final class Parakeet: ObservableObject {
    static let shared = Parakeet()
    /// Parakeet Ultra by Moondream, made from NVIDIA's Parakeet TDT 0.6B v3, CC-BY-4.0. Pinned: another file under this name is never used.
    nonisolated private static let from = URL(string: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8.tar.bz2")!, sha = "daf0c8a415d98707b4d0815387d9fce02449725710f7447062578a5dd823d50b"
    nonisolated static let files = ["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"], more = ["ort.config", "README.md"]
    nonisolated static let folder: URL = {
        #if RONIN_TEST
        if let f = ProcessInfo.processInfo.environment["RONIN_HEARING"] { return URL(filePath: f) }
        #endif
        return Config.dir.appending(path: "hearing")
    }()
    nonisolated static var there: Bool { files.allSatisfy { FileManager.default.fileExists(atPath: folder.appending(path: $0).path) } }
    @Published private(set) var here = Parakeet.there
    @Published private(set) var part: Double?
    @Published private(set) var trouble = ""
    private var load: Task<Void, Never>?

    func get() {
        guard load == nil else { return }; trouble = ""; part = 0
        load = Task {
            defer { load = nil; part = nil }
            do {
                let w = Sense.Watch { x in Task { @MainActor in if Parakeet.shared.part != nil { Parakeet.shared.part = x * 0.95 } } }, (tmp, h) = try await URLSession.shared.download(from: Parakeet.from, delegate: w); defer { try? FileManager.default.removeItem(at: tmp) }
                guard (h as? HTTPURLResponse)?.statusCode == 200 else { trouble = "The download didn't work. Try again later."; return }
                guard await Task.detached(operation: { Sense.right(tmp, Parakeet.sha) }).value else { trouble = "The file that came is not the right one, so it was thrown away."; return }
                Config.lock(); let ok = await Task.detached { Parakeet.unpack(tmp) }.value; if Task.isCancelled { try? FileManager.default.removeItem(at: Parakeet.folder); return }
                here = Parakeet.there; if !ok || !here { trouble = "The files could not be unpacked. Is there enough room on the disk?" }
            } catch { if !Task.isCancelled { trouble = "The download broke off: \(error.localizedDescription)" } }
        }
    }
    func stopGetting() { load?.cancel() }
    func remove() { EarHost.shared.quit(); try? FileManager.default.removeItem(at: Parakeet.folder); here = Parakeet.there }
    /// Only the files he needs, by their names, and all of them or none.
    nonisolated private static func unpack(_ f: URL) -> Bool {
        let m = FileManager.default, new = folder.deletingLastPathComponent().appending(path: "hearing.new"); try? m.removeItem(at: new); defer { try? m.removeItem(at: new) }
        guard (try? m.createDirectory(at: new, withIntermediateDirectories: true)) != nil else { return false }
        let p = Process(); p.executableURL = URL(filePath: "/usr/bin/tar"); p.arguments = ["-xjf", f.path, "-C", new.path, "--strip-components", "1"] + (files + more).flatMap { ["--include", "*/" + $0] }
        p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; guard (try? p.run()) != nil else { return false }; p.waitUntilExit()
        guard p.terminationStatus == 0, files.allSatisfy({ m.fileExists(atPath: new.appending(path: $0).path) }) else { return false }
        try? m.removeItem(at: folder); return (try? m.moveItem(at: new, to: folder)) != nil
    }
}

/// The helper with the model in it: Ronin's own program started with `--ear-host`. The number of samples, their rate and the samples in; the length and the words out.
/// After ten quiet minutes it ends and gives its memory back.
final class EarHost: @unchecked Sendable {
    static let shared = EarHost()
    private let q = DispatchQueue(label: "ronin.parakeet", qos: .userInitiated), lock = NSLock()
    private var p: Process?, i: FileHandle?, o: FileHandle?, used = Date()
    /// Starts it while you still speak.
    func wake() { guard Parakeet.there else { return }; q.async { [self] in start() } }
    func quit() { lock.withLock { try? i?.close(); if p?.isRunning == true { p?.terminate() }; p = nil; i = nil; o = nil } }
    var pid: Int32? { lock.withLock { p?.isRunning == true ? p?.processIdentifier : nil } }
    private func start() {
        used = Date(); if pid != nil { return }; quit(); signal(SIGPIPE, SIG_IGN)
        let n = Process(), a = Pipe(), b = Pipe(); n.executableURL = Bundle.main.executableURL; n.arguments = ["--ear-host", Parakeet.folder.path]; n.standardInput = a; n.standardOutput = b; n.standardError = FileHandle.nullDevice
        do { try n.run() } catch { return Trail.add("  the better hearing didn't start: \(error.localizedDescription)") }
        lock.withLock { p = n; i = a.fileHandleForWriting; o = b.fileHandleForReading }; rest()
    }
    private func rest() { q.asyncAfter(deadline: .now() + 60) { [self] in if pid == nil { return }; if Date().timeIntervalSince(used) > 600 { quit() } else { rest() } } }
    private func ask(_ s: Spoken) -> String? {
        start(); guard let (i, o) = lock.withLock({ i.flatMap { a in o.map { (a, $0) } } }) else { return nil }
        func read(_ n: Int) -> Data? { var d = Data(); while d.count < n { guard let c = try? o.read(upToCount: n - d.count), !c.isEmpty else { return nil }; d.append(c) }; return d }
        var head = [Int32(s.sound.count), Int32(s.rate)]; var d = Data(bytes: &head, count: 8); s.sound.withUnsafeBytes { d.append(contentsOf: $0) }
        guard (try? i.write(contentsOf: d)) != nil, let h = read(4) else { quit(); return nil }
        let n = Int(h.withUnsafeBytes { $0.loadUnaligned(as: Int32.self) }); guard n >= 0, n < 1_000_000, let t = n == 0 ? Data() : read(n) else { quit(); return nil }
        used = Date(); return String(data: t, encoding: .utf8)
    }
    /// The words in this sound. Nil when it isn't here, fails, or takes too long: you never wait for it more than a few seconds.
    func words(_ s: Spoken) async -> String? {
        guard Parakeet.there, s.seconds >= 0.1 else { return nil }; let once = Once(), late = 3 + s.seconds * 0.1
        return await withCheckedContinuation { c in
            q.async { [self] in let t = ask(s); if once.first() { c.resume(returning: t) } }
            DispatchQueue.global().asyncAfter(deadline: .now() + late) { if once.first() { Trail.add("  the better hearing took too long"); c.resume(returning: nil) } }
            // It hangs, and nothing after it would get through either.
            DispatchQueue.global().asyncAfter(deadline: .now() + late + 60) { [self] in if once.stuck { quit() } }
        }
    }
    private final class Once: @unchecked Sendable { private let l = NSLock(); private var done = 0; func first() -> Bool { l.withLock { done += 1; return done == 1 } }; var stuck: Bool { l.withLock { done < 2 } } }

    /// Long speech is cut in quiet places: half a minute at a time is what it is good at.
    static func pieces(_ x: [Float], _ rate: Int) -> [Range<Int>] {
        var l: [Range<Int>] = [], a = 0; let most = rate * 25, bit = max(1, rate / 10)
        while x.count - a > most {
            let cut = stride(from: a + rate * 15, to: a + most - bit, by: bit / 2).min { p, q in func e(_ s: Int) -> Float { x[s..<s + bit].reduce(0) { $0 + $1 * $1 } }; return e(p) < e(q) }! + bit / 2
            l.append(a..<cut); a = cut
        }
        l.append(a..<x.count); return l
    }
    static func serve(_ folder: URL) -> Never {
        let out = FileHandle(fileDescriptor: dup(1)); dup2(2, 1)
        func s(_ f: String) -> UnsafePointer<CChar> { UnsafePointer(strdup(f)!) }; func f(_ n: String) -> UnsafePointer<CChar> { s(folder.appending(path: n).path) }
        var c = SherpaOnnxOfflineRecognizerConfig(); c.feat_config.sample_rate = 16000; c.feat_config.feature_dim = 80
        c.model_config.transducer.encoder = f("encoder.int8.onnx"); c.model_config.transducer.decoder = f("decoder.int8.onnx"); c.model_config.transducer.joiner = f("joiner.int8.onnx"); c.model_config.tokens = f("tokens.txt")
        c.model_config.num_threads = 4; c.model_config.provider = s("cpu"); c.model_config.model_type = s("nemo_transducer"); c.decoding_method = s("greedy_search")
        guard let r = SherpaOnnxCreateOfflineRecognizer(&c) else { exit(1) }
        func read(_ n: Int) -> Data? { var d = Data(); while d.count < n { guard let c = try? FileHandle.standardInput.read(upToCount: n - d.count), !c.isEmpty else { return nil }; d.append(c) }; return d }
        while let h = read(8) {   // ends by itself when Ronin quits
            let (n, rate) = h.withUnsafeBytes { (Int($0.loadUnaligned(as: Int32.self)), $0.loadUnaligned(fromByteOffset: 4, as: Int32.self)) }
            guard n > 0, n < 100_000_000, (8000...192_000).contains(rate), let d = read(n * 4) else { exit(1) }; let x = d.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }
            // Out of pure nothing, as from a microphone that is switched off, it makes a word. And less than half a second is too short for it, so there silence is put behind.
            let t = pieces(x, Int(rate)).map { g -> String in
                guard x[g].contains(where: { abs($0) > 0.0003 }), let st = SherpaOnnxCreateOfflineStream(r) else { return "" }; defer { SherpaOnnxDestroyOfflineStream(st) }
                let y = Array(x[g]) + [Float](repeating: 0, count: max(Int(rate) / 5, Int(rate) / 2 - g.count)); SherpaOnnxAcceptWaveformOffline(st, rate, y, Int32(y.count)); SherpaOnnxDecodeOfflineStream(r, st)
                guard let a = SherpaOnnxGetOfflineStreamResult(st) else { return "" }; defer { SherpaOnnxDestroyOfflineRecognizerResult(a) }; return a.pointee.text.map { String(cString: $0) } ?? ""
            }.map(\.trimmed).filter { !$0.isEmpty }.joined(separator: " ")
            let b = Data(t.utf8); var m = Int32(b.count); do { try out.write(contentsOf: Data(bytes: &m, count: 4) + b) } catch { exit(0) }
        }
        exit(0)
    }
}

/// Settings, Voice: the better hearing.
struct HearingView: View {
    @ObservedObject private var p = Parakeet.shared
    var body: some View {
        Section {
            if p.here { LabeledContent { Button("Delete the files") { p.remove() } } label: { Label("Ready", systemImage: "checkmark.circle.fill").foregroundStyle(.green); Text("Parakeet Ultra, runs on this Mac only.") } }
            else if let x = p.part { LabeledContent("Getting it") { ProgressView(value: x).frame(width: 120); Button("Stop") { p.stopGetting() } } }
            else { LabeledContent { Button("Get it, 490 MB") { p.get() } } label: { Text("Parakeet Ultra"); Text("Free. Your voice stays on this Mac.") } }
            if !p.trouble.isEmpty { Text(p.trouble).font(.callout).foregroundStyle(.red) }
        } header: { Text("His hearing") } footer: { Text("Hears you better than macOS does, above all in a noisy room. Without it he uses the hearing of macOS. Takes about 1.3 GB of memory while he listens, and gives it back after ten quiet minutes. Made by Moondream and NVIDIA.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    }
}
