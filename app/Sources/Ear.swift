import AVFoundation
import Speech

/// Hearing: Apple's on-device recogniser. Sound never leaves the Mac.
final class Ear: @unchecked Sendable {
    enum Problem: Error { case noMic, noSpeech }
    private var engine: AVAudioEngine?, feed: AsyncStream<AnalyzerInput>.Continuation?, analyzer: SpeechAnalyzer?, words: Task<String, Error>?

    /// Starts listening. `hints` are names he should recognise, such as your apps.
    func start(hints: [String], partial: @escaping @Sendable (String) -> Void) async throws {
        guard await within(60, { await AVCaptureDevice.requestAccess(for: .audio) }) == true else { throw Problem.noMic }
        let (fmt, push) = try await open(hints: hints, partial: partial)
        let e = AVAudioEngine(), input = e.inputNode, from = input.outputFormat(forBus: 0)
        guard from.sampleRate > 0, let conv = AVAudioConverter(from: from, to: fmt) else { throw Problem.noMic }
        input.installTap(onBus: 0, bufferSize: 2048, format: from) { b, _ in if let o = Ear.convert(b, conv, fmt) { push.yield(AnalyzerInput(buffer: o)) } }
        e.prepare(); try e.start(); engine = e
    }

    /// Stops and returns everything that was said.
    func stop() async -> String {
        engine?.inputNode.removeTap(onBus: 0); engine?.stop(); engine = nil
        feed?.finish(); feed = nil
        try? await analyzer?.finalizeAndFinishThroughEndOfInput(); analyzer = nil
        defer { words = nil }
        return ((try? await words?.value) ?? "").trimmed
    }

    /// The same path as the microphone, fed from a sound file (used by `--hear`).
    func hear(file: URL, hints: [String]) async throws -> String {
        let f = try AVAudioFile(forReading: file), (fmt, push) = try await open(hints: hints) { _ in }
        guard let conv = AVAudioConverter(from: f.processingFormat, to: fmt) else { throw Problem.noSpeech }
        while f.framePosition < f.length {
            let b = AVAudioPCMBuffer(pcmFormat: f.processingFormat, frameCapacity: 2048)!; try f.read(into: b); if b.frameLength == 0 { break }
            if let o = Ear.convert(b, conv, fmt) { push.yield(AnalyzerInput(buffer: o)) }
        }
        return await stop()
    }

    private func open(hints: [String], partial: @escaping @Sendable (String) -> Void) async throws -> (AVAudioFormat, AsyncStream<AnalyzerInput>.Continuation) {
        let t = SpeechTranscriber(locale: Locale(identifier: "en-IN"), preset: .progressiveTranscription)
        if let r = try await AssetInventory.assetInstallationRequest(supporting: [t]) { try await r.downloadAndInstall() }
        guard let fmt = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [t]) else { throw Problem.noSpeech }
        let a = SpeechAnalyzer(modules: [t]), ctx = AnalysisContext(); ctx.contextualStrings[.general] = hints; try await a.setContext(ctx)
        words = Task {
            var done = ""
            for try await r in t.results { let s = String(r.text.characters); if r.isFinal { done += s; partial(done) } else { partial(done + s) } }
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
