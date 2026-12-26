import AVFoundation
import CoreMedia
import Speech

/// Hearing: Apple's on-device recogniser. Sound never leaves the Mac.
/// The main one is the best at plain sentences, also in a noisy room, but it can't be told which names to expect. The dictation one can,
/// so when you have words of your own it listens along, and only those names are taken from it.
final class Ear: @unchecked Sendable {
    enum Problem: Error { case noMic, noSpeech }
    private var engine: AVAudioEngine?, feed: AsyncStream<AnalyzerInput>.Continuation?, analyzer: SpeechAnalyzer?, words: Task<String, Error>?, clock: Task<Void, Never>?, side: Task<Void, Never>?, names = Names(), tape: Tape?
    var onLevel: (@Sendable (Float) -> Void)?

    /// Starts listening. `hints` are names he should recognise, such as your apps.
    func start(hints: [String], partial: @escaping @Sendable (String) -> Void) async throws {
        guard await within(60, { await AVCaptureDevice.requestAccess(for: .audio) }) == true else { throw Problem.noMic }
        let talk = Talk()
        let (fmt, push) = try await open(hints: hints) { s, final, at in partial(talk.add(s, final: final, at)) }
        try mic(fmt, push, talk)
    }
    private func mic(_ fmt: AVAudioFormat, _ push: AsyncStream<AnalyzerInput>.Continuation, _ talk: Talk) throws {
        let e = AVAudioEngine(), input = e.inputNode, from = input.outputFormat(forBus: 0)
        guard from.sampleRate > 0, let conv = AVAudioConverter(from: from, to: fmt) else { throw Problem.noMic }
        input.installTap(onBus: 0, bufferSize: 2048, format: from) { [onLevel, tape] b, _ in onLevel?(talk.level(b)); if let o = Ear.convert(b, conv, fmt) { tape?.add(o); push.yield(AnalyzerInput(buffer: o)) } }
        e.prepare(); try e.start(); engine = e
    }

    /// What the dictation recogniser heard since the last finished sentence.
    private final class Names: @unchecked Sendable {
        private let lock = NSLock(); private var done = "", soft = ""
        func add(_ s: String, final: Bool) { lock.withLock { if final { done += s + " "; soft = "" } else { soft = s } } }
        func take() -> String { lock.withLock { defer { done = ""; soft = "" }; return (done + soft).trimmed } }
    }

    /// What has been said since the last finished sentence, and how loud the room is.
    private final class Talk: @unchecked Sendable {
        private let lock = NSLock(); private var done = "", soft = "", changed = Date(), loud = Date(), floor: Float = 0.01, heard = 0.0, given = -1.0, began = -1.0
        func level(_ b: AVAudioPCMBuffer) -> Float {
            guard let d = b.floatChannelData?[0], b.frameLength > 0 else { return 0 }
            var t: Float = 0; for i in 0..<Int(b.frameLength) { t += d[i] * d[i] }; let v = (t / Float(b.frameLength)).squareRoot()
            lock.withLock { floor = v < floor ? max(0.0005, v) : min(0.05, floor * 1.004); if v > max(0.004, floor * 3) { loud = Date() } }
            return min(1, v * 9)
        }
        /// The recogniser says the end of a sentence once more after it was handed over. By its place in the sound that is known, and left out: else it would stick to the next sentence.
        func add(_ s: String, final: Bool, _ at: CMTimeRange) -> String {
            lock.withLock {
                if at.isValid, at.start.seconds < given - 0.05 { return (done + soft).trimmed }
                if at.isValid, at.end.seconds.isFinite { heard = max(heard, at.end.seconds); if began < 0, !s.trimmed.isEmpty { began = max(given, at.start.seconds) } }
                // Now and then the final version of a sentence is only dots, though it was heard well before. Then what was heard counts.
                // A final version that starts with a dot has lost its first word, so there the longer one counts.
                let hurt = s.groups("^\\s*[.,]") != nil, s = s.replacing(regex: "^\\s*[.,]+\\s*", with: done.isEmpty ? "" : " "), n = s.filter(\.isLetter).count, m = soft.filter(\.isLetter).count
                if final { done += hurt && n < m || n * 2 < m ? soft : s; soft = "" } else { soft = s }; changed = Date(); return Words.tidy(done + soft)
            }
        }
        /// About a second of silence ends a sentence, and longer when it sounds as if more is coming ("open my mail and…"). In a loud room, words that stop coming do.
        var over: Bool { lock.withLock {
            let t = Words.tidy(done + soft); if t.isEmpty { return false }; let still = Date().timeIntervalSince(changed), more = Words.unfinished(t)
            return Date().timeIntervalSince(loud) > (more ? 2 : 1) && still > (more ? 1.2 : 0.4) || still > (more ? 3.2 : 2)
        } }
        var still: Double { lock.withLock { Date().timeIntervalSince(changed) } }
        func take() -> String { lock.withLock { defer { done = ""; soft = ""; given = heard; began = -1 }; return Words.tidy(done + soft) } }
        /// Where in the sound the sentence is.
        var place: ClosedRange<Double>? { lock.withLock { began >= 0 && heard > began ? began...heard : nil } }
    }

    /// Keeps listening and hands over one sentence at a time. A sound file can stand in for the microphone.
    /// With `mine`, a sentence in somebody else's voice goes to `other` instead.
    func live(hints: [String], file: URL?, mine: Bool = false, partial: @escaping @Sendable (String) -> Void, sentence: @escaping @Sendable (String) -> Void, other: @escaping @Sendable (String, Float) -> Void = { _, _ in }, quiet: @escaping @Sendable () -> Void) async throws {
        if file == nil { guard await within(60, { await AVCaptureDevice.requestAccess(for: .audio) }) == true else { throw Problem.noMic } }
        let talk = Talk(); tape = mine && Print.mine != nil ? Tape() : nil; let tape = tape
        let (fmt, push) = try await open(hints: hints) { s, final, at in partial(talk.add(s, final: final, at)) }
        if let file { play(file, fmt, push, talk) } else { try mic(fmt, push, talk) }
        clock = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(80)); if Task.isCancelled { return }
                if talk.over { try? await self?.analyzer?.finalize(through: nil); try? await Task.sleep(for: .milliseconds(60)); if Task.isCancelled { return }; let at = talk.place, t = talk.take(), n = self?.names.take() ?? ""; if t.isEmpty { continue }
                    if let tape, let at, let v = Print.same(tape.voiced(at)), !v.yes { other(t, v.how); continue }; sentence(Words.borrow(n, into: t, hints)) }
                if talk.still > 180 { return quiet() }
            }
        }
    }
    private func play(_ u: URL, _ fmt: AVAudioFormat, _ push: AsyncStream<AnalyzerInput>.Continuation, _ talk: Talk) {
        Task {
            guard let f = try? AVAudioFile(forReading: u), let conv = AVAudioConverter(from: f.processingFormat, to: fmt) else { return }
            while f.framePosition < f.length, let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: 2048) {
                guard (try? f.read(into: b)) != nil, b.frameLength > 0 else { return }
                _ = talk.level(b); if let o = Ear.convert(b, conv, fmt) { tape?.add(o); push.yield(AnalyzerInput(buffer: o)) }
                try? await Task.sleep(for: .seconds(Double(b.frameLength) / f.processingFormat.sampleRate))
            }
        }
    }

    /// Stops and returns everything that was said.
    func stop() async -> String {
        clock?.cancel(); clock = nil
        engine?.inputNode.removeTap(onBus: 0); engine?.stop(); engine = nil
        feed?.finish(); feed = nil
        try? await analyzer?.finalizeAndFinishThroughEndOfInput(); analyzer = nil; tape = nil
        defer { words = nil; side = nil }
        let t = ((try? await words?.value) ?? "").trimmed; await side?.value; return Words.borrow(names.take(), into: t, Words.hints)
    }

    /// The same path as the microphone, fed from a sound file (used by `--hear`).
    func hear(file: URL, hints: [String]) async throws -> String {
        let f = try AVAudioFile(forReading: file), (fmt, push) = try await open(hints: hints) { _, _, _ in }
        guard let conv = AVAudioConverter(from: f.processingFormat, to: fmt) else { throw Problem.noSpeech }
        while f.framePosition < f.length {
            let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: 2048)!; try f.read(into: b); if b.frameLength == 0 { break }
            if let o = Ear.convert(b, conv, fmt) { push.yield(AnalyzerInput(buffer: o)) }
        }
        return await stop()
    }

    /// `news` gets the new words and whether they are final.
    private func open(hints: [String], news: @escaping @Sendable (String, Bool, CMTimeRange) -> Void) async throws -> (AVAudioFormat, AsyncStream<AnalyzerInput>.Continuation) {
        let t = SpeechTranscriber(locale: Locale(identifier: "en-IN"), preset: .progressiveTranscription)
        if let r = try await AssetInventory.assetInstallationRequest(supporting: [t]) { try await r.downloadAndInstall() }
        names = Names(); let also = names; var parts: [any SpeechModule] = [t]; side = nil
        if !Words.hints.isEmpty {
            let d = DictationTranscriber(locale: Locale(identifier: "en-IN"), contentHints: [], transcriptionOptions: [], reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: [])
            // Not on this Mac yet: it is fetched for the next time, and nobody waits for it now.
            if await AssetInventory.status(forModules: [d]) == .installed {
                parts.append(d); side = Task { do { for try await r in d.results { also.add(String(r.text.characters), final: r.isFinal) } } catch {} }
            } else { Task.detached { try? await AssetInventory.assetInstallationRequest(supporting: [d])?.downloadAndInstall() } }
        }
        guard let fmt = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: parts) else { throw Problem.noSpeech }
        let a = SpeechAnalyzer(modules: parts), ctx = AnalysisContext(); ctx.contextualStrings[.general] = hints; try await a.setContext(ctx)
        words = Task {
            var done = ""
            for try await r in t.results { let s = String(r.text.characters); if r.isFinal { done += s }; news(s, r.isFinal, r.range) }
            return done
        }
        let (stream, push) = AsyncStream<AnalyzerInput>.makeStream(); feed = push; analyzer = a
        try await a.start(inputSequence: stream)
        return (fmt, push)
    }

    private static func convert(_ b: AVAudioPCMBuffer, _ c: AVAudioConverter, _ fmt: AVAudioFormat) -> AVAudioPCMBuffer? {
        guard let o = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: AVAudioFrameCount(Double(b.frameLength) * fmt.sampleRate / b.format.sampleRate) + 32) else { return nil }
        var given = false; var err: NSError?
        c.convert(to: o, error: &err) { _, st in if given { st.pointee = .noDataNow; return nil }; given = true; st.pointee = .haveData; return b }
        return err == nil && o.frameLength > 0 ? o : nil
    }
}
