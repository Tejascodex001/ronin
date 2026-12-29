import AVFoundation
import CoreMedia
import Speech

/// Hearing: Apple's on-device recogniser. Sound never leaves the Mac.
/// The main one is the best at plain sentences, also in a noisy room, but it can't be told which names to expect. The dictation one can:
/// it listens along and knows your apps, your own words and what the window in front shows. Names are taken from it, see Sound.
/// When you have Parakeet, it hears each finished sentence again and its words take the place of the main one's.
final class Ear: @unchecked Sendable {
    enum Problem: Error { case noMic, noSpeech }
    private var engine: AVAudioEngine?, feed: AsyncStream<AnalyzerInput>.Continuation?, analyzer: SpeechAnalyzer?, words: Task<String, Error>?, clock: Task<Void, Never>?, side: Task<Void, Never>?, also = Names(), tape: Tape?, held: Talk?
    var onLevel: (@Sendable (Float) -> Void)?
    private let lock = NSLock(); private var there: [String] = [], apps: [String] = [], other = "", ms = [Int]()
    /// The names in the window you are talking about. They may change while you talk.
    func expect(_ l: [String]) {
        guard lock.withLock({ if l == there { return false }; there = l; return true }), let a = analyzer else { return }
        let c = AnalysisContext(); c.contextualStrings[.general] = expected; Task { try? await a.setContext(c) }
    }
    private var expected: [String] { lock.withLock { there.prefix(150) + apps } }
    /// What the second recogniser made of the last sentence, for the brain, and the names it could have meant.
    var names: [String] { lock.withLock { there } }
    var second: String { lock.withLock { other } }
    private func mend(_ t: String, _ n: String) -> String { let (w, a) = lock.withLock { other = n; return (there, apps) }; return Sound.mend(t, n, there: w, apps: a) }

    /// Starts listening. `hints` are names he should recognise, such as your apps.
    func start(hints: [String], partial: @escaping @Sendable (String) -> Void) async throws {
        guard await within(60, { await AVCaptureDevice.requestAccess(for: .audio) }) == true else { throw Problem.noMic }
        let talk = Talk(); held = talk; if Parakeet.there { EarHost.shared.wake(); tape = Tape(600) }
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
        /// Most of a second of silence ends a sentence, and longer when it sounds as if more is coming ("open my mail and…"). In a loud room, words that stop coming do.
        var over: Bool { lock.withLock {
            let t = Words.tidy(done + soft); if t.isEmpty { return false }; let still = Date().timeIntervalSince(changed), more = Words.unfinished(t)
            // "Scroll down" is complete as it stands. What was cut too early is put together again, see Ronin.sentence.
            if Words.whole(t) { return Date().timeIntervalSince(loud) > 0.4 && still > 0.25 || still > 1.2 }
            // Half a second is a short breath for some. That does no harm: he only starts to think, touches nothing while you talk on, and takes both parts as one.
            return Date().timeIntervalSince(loud) > (more ? 1.8 : t.split(separator: " ").count > 3 ? 0.5 : 0.7) && still > (more ? 1.2 : 0.3) || still > (more ? 3 : 1.6)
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
        let talk = Talk(); let mine = mine && Print.mine != nil, again = Parakeet.there; if again { EarHost.shared.wake() }; tape = mine || again ? Tape() : nil; let tape = tape
        let (fmt, push) = try await open(hints: hints) { s, final, at in partial(talk.add(s, final: final, at)) }
        if let file { play(file, fmt, push, talk) } else { try mic(fmt, push, talk) }
        clock = Task { [weak self] in
            var past = 0.0
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(80)); if Task.isCancelled { return }
                if talk.over { try? await self?.analyzer?.finalize(through: nil); try? await Task.sleep(for: .milliseconds(60)); if Task.isCancelled { return }; let at = talk.place, t = talk.take(), n = self?.also.take() ?? ""; if t.isEmpty { continue }
                    // A little before the first word he noticed, for in a noisy room Apple's misses the beginning, but nothing of the sentence before.
                    let from = at.map { max(past, $0.lowerBound - 0.8) }; if let tape { past = tape.end }
                    if mine, let tape, let at, let v = Print.same(tape.voiced(at)), !v.yes { other(t, v.how); continue }
                    let b = again ? await Ear.again(tape, from) : nil; if Task.isCancelled { return }; if let self { sentence(self.mend(Ear.better(b, t), n)) } }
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
        let whole = clock == nil ? tape : nil; clock?.cancel(); clock = nil
        engine?.inputNode.removeTap(onBus: 0); engine?.stop(); engine = nil
        feed?.finish(); feed = nil
        async let again = Ear.again(whole, 0)
        try? await analyzer?.finalizeAndFinishThroughEndOfInput(); analyzer = nil; tape = nil
        defer { words = nil; side = nil }
        let t = ((try? await words?.value) ?? "").trimmed; await side?.value; let n = also.take(), along = held?.take() ?? ""; held = nil
        return await mend(Ear.better(again, Ear.best(t, along, n)), n)
    }
    /// What Parakeet makes of the same sound. Nil when it isn't here or fails.
    private static func again(_ t: Tape?, _ from: Double?) async -> String? { guard let t, let from else { return nil }; return (await EarHost.shared.words(t.since(from))).map(Words.tidy) }
    /// Its words count, unless it heard hardly anything of what Apple's heard.
    static func better(_ b: String?, _ apple: String) -> String { func n(_ s: String) -> Int { s.filter(\.isLetter).count }; guard let b, b.contains(where: { $0.isLetter || $0.isNumber }), n(b) * 3 >= n(apple) else { return apple }; return b }
    /// The final version is now and then empty or only dots, though the words stood there while you spoke. Then those count, and at last what the second recogniser heard: "I didn't catch that" is only for silence.
    static func best(_ final: String, _ along: String, _ second: String) -> String {
        func n(_ s: String) -> Int { s.filter(\.isLetter).count }
        if n(final) > 0, n(final) * 2 >= n(along) { return final }; return n(along) > 0 ? along : n(second) > 0 ? second : final
    }

    /// The same path as the microphone, fed from a sound file (used by `--hear`).
    func hear(file: URL, hints: [String]) async throws -> String { let t = Tape(600), b = try await both(file: file, hints: hints, tape: t); return mend(Ear.better(await Ear.again(t, 0), Ear.best(b.0, "", b.1)), b.1) }
    /// What each of the two recognisers heard.
    func both(file: URL, hints: [String], tape: Tape? = nil) async throws -> (String, String) {
        let f = try AVAudioFile(forReading: file), (fmt, push) = try await open(hints: hints) { _, _, _ in }
        guard let conv = AVAudioConverter(from: f.processingFormat, to: fmt) else { throw Problem.noSpeech }
        while f.framePosition < f.length {
            let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: 2048)!; try f.read(into: b); if b.frameLength == 0 { break }
            if let o = Ear.convert(b, conv, fmt) { tape?.add(o); push.yield(AnalyzerInput(buffer: o)) }
        }
        feed?.finish(); feed = nil; try? await analyzer?.finalizeAndFinishThroughEndOfInput(); analyzer = nil; let t = ((try? await words?.value) ?? "").trimmed; await side?.value; words = nil; side = nil
        return (t, also.take())
    }

    /// `news` gets the new words and whether they are final.
    private func open(hints: [String], news: @escaping @Sendable (String, Bool, CMTimeRange) -> Void) async throws -> (AVAudioFormat, AsyncStream<AnalyzerInput>.Continuation) {
        let t = SpeechTranscriber(locale: Locale(identifier: "en-IN"), preset: .progressiveTranscription)
        if let r = try await AssetInventory.assetInstallationRequest(supporting: [t]) { try await r.downloadAndInstall() }
        also = Names(); let also = also; var parts: [any SpeechModule] = [t]; side = nil
        lock.withLock { apps = Sound.names(hints) }
        do {
            let d = DictationTranscriber(locale: Locale(identifier: "en-IN"), contentHints: [], transcriptionOptions: [], reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: [])
            // Not on this Mac yet: it is fetched for the next time, and nobody waits for it now.
            if await AssetInventory.status(forModules: [d]) == .installed {
                parts.append(d); side = Task { do { for try await r in d.results { also.add(String(r.text.characters), final: r.isFinal) } } catch {} }
            } else { Task.detached { try? await AssetInventory.assetInstallationRequest(supporting: [d])?.downloadAndInstall() } }
        }
        guard let fmt = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: parts) else { throw Problem.noSpeech }
        let a = SpeechAnalyzer(modules: parts), ctx = AnalysisContext(); ctx.contextualStrings[.general] = expected; try await a.setContext(ctx)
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
