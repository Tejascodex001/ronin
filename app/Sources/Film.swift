import AppKit
@preconcurrency import AVFoundation
import CoreImage
import Speech

/// Cutting videos, with what macOS itself has. He says what goes where in one plan, the film is made in one go, and then the finished file is opened again and measured: how long, how big, how loud, what is said in it.
/// The videos he starts from are never touched.
enum Film {
    @MainActor static let look = Tool("watch_video", "Look into video or sound files before editing them, or check one you made: length, size, sound, what is said and when, pauses, where the picture cuts, and pictures from all through it. Give all files of a job at once.", [Tools.need("paths", "Full paths, separated by |"), Tools.need("from", "Only from this second on", "number", optional: true), Tools.need("to", "Only up to this second", "number", optional: true)]) { a, b in await watch(a, b) }
    @MainActor static let tool = Tool("edit_video", """
        Make an edited video from one or more video files, pictures and music: cut, put together, tidy the speech, captions, titles, shape for a phone, speed, colours, sound, music, fades. Always use this to edit a video, not ffmpeg and not a video app, unless the user wants it done in that app. Call watch_video first to know what is in the files and when. The whole edit goes in one call; to change something later, send the whole plan again with the change. The originals stay as they are.
        The answer is measured in the finished file. Compare it with what was asked, word for word, before you say it is done. Don't measure it once more with commands.
        A slideshow is clips of pictures only, with music, dissolve and drift.
        """, [
        Tools.need("save", "Full path of the new video, ending in .mp4 or .mov. A new name, beside the original unless the user says otherwise"),
        .init(name: "clips", type: "array", about: "The pieces in their order. One file can be used many times with other times", items: [Tools.need("file", "Full path of a video or picture"), Tools.need("from", "Start in that file, in seconds", "number", optional: true), Tools.need("to", "End in that file, in seconds. For a picture: how many seconds it stays", "number", optional: true), Tools.need("speed", "2 is twice as fast, 0.5 half", "number", optional: true), Tools.need("volume", "0 is silent, 1 as it is, 2 twice", "number", optional: true)]),
        Tools.need("tidy", "pauses: cut out silence between words. speech: also um, uh and words said twice", optional: true), Tools.need("shape", "Such as 9:16 for phones, 1:1, 16:9. Leave out to keep it", optional: true), Tools.need("fit", "When the shape is another one: crop (fills it, the default for video), blur (all of the picture on a blurred background, the default for photos and where upright and wide clips come together) or bars", optional: true),
        .init(name: "texts", type: "array", about: "Words on the picture", optional: true, items: [Tools.need("text", "The words"), Tools.need("from", "Second in the NEW video", "number"), Tools.need("to", "Second in the NEW video", "number"), Tools.need("where", "top, middle or bottom", optional: true), Tools.need("big", "true for a title", "boolean", optional: true)]),
        Tools.need("captions", "true writes what is said on the picture, and into an .srt file beside it", "boolean", optional: true), Tools.need("music", "Full path of music to put under it", optional: true), Tools.need("music_volume", "0 to 1, normally 0.15 under speech", "number", optional: true), Tools.need("drift", "true lets still pictures move closer slowly, for slideshows", "boolean", optional: true), Tools.need("even_sound", "true brings quiet speech up to a good loudness", "boolean", optional: true),
        Tools.need("dissolve", "Seconds in which one clip melts into the next, such as 0.5", "number", optional: true), Tools.need("fade", "true fades in from black at the start and out at the end", "boolean", optional: true),
        Tools.need("brightness", "-1 to 1, 0 as it is; 0.1 is a clear change", "number", optional: true), Tools.need("contrast", "1 as it is", "number", optional: true), Tools.need("colour", "Strength of the colours: 1 as it is, 0 black and white", "number", optional: true), Tools.need("warmth", "-1 cold to 1 warm", "number", optional: true)]) { a, b in await edit(a, b) }

    // MARK: what is in a file
    struct Word: Sendable { var text: String, from: Double, to: Double }
    struct Sound: Sendable { var level: [Float] = [], loud: Float = -90, peak: Float = 0 }   // `level` every 20 ms
    @MainActor private static var heard: [String: (Date, [Word], Sound)] = [:]
    private static let pictures = ["png", "jpg", "jpeg", "heic", "webp", "tiff", "gif"], tick = 0.02
    static func num(_ a: Args, _ k: String) -> Double? { Double(a.text(k)) }
    private static func clock(_ s: Double) -> String { s >= 60 ? String(format: "%d:%04.1f", Int(s) / 60, s.truncatingRemainder(dividingBy: 60)) : String(format: "%.1f", s) }

    /// The sound as 16,000 numbers a second.
    private static func pcm(_ u: URL) async -> [Float] {
        let a = AVURLAsset(url: u); guard let t = try? await a.loadTracks(withMediaType: .audio), !t.isEmpty, let r = try? AVAssetReader(asset: a) else { return [] }
        return await Task.detached {
            let o = AVAssetReaderAudioMixOutput(audioTracks: t, audioSettings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16000, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false]); r.add(o); guard r.startReading() else { return [] }; var x: [Float] = []
            while let s = o.copyNextSampleBuffer(), let d = CMSampleBufferGetDataBuffer(s) { let n = CMBlockBufferGetDataLength(d) / 4; let at = x.count; x += [Float](repeating: 0, count: n); x.withUnsafeMutableBytes { _ = CMBlockBufferCopyDataBytes(d, atOffset: 0, dataLength: n * 4, destination: $0.baseAddress! + at * 4) } }
            return x
        }.value
    }
    private static func measure(_ x: [Float]) -> Sound {
        let n = Int(16000 * tick); guard x.count > n else { return Sound() }
        let l = stride(from: 0, to: x.count - n, by: n).map { i in var t: Float = 0; for k in i..<(i + n) { t += x[k] * x[k] }; return (t / Float(n)).squareRoot() }, top = l.max() ?? 0, said = l.filter { $0 > top * 0.1 }
        return Sound(level: l, loud: said.isEmpty ? -90 : 20 * log10(max(1e-5, (said.reduce(0) { $0 + $1 * $1 } / Float(said.count)).squareRoot())), peak: x.reduce(0) { max($0, abs($1)) })
    }
    /// What is said, word by word, on this Mac.
    @MainActor static func listen(_ u: URL) async -> ([Word], Sound) {
        let when = (try? FileManager.default.attributesOfItem(atPath: u.path))?[.modificationDate] as? Date ?? .distantPast; if let h = heard[u.path], h.0 == when { return (h.1, h.2) }
        let x = await pcm(u), s = await Task.detached { measure(x) }.value; var w: [Word] = []
        if s.peak > 0.005, let l = try? await words(x) { w = l }; heard[u.path] = (when, w, s); return (w, s)
    }
    private static func words(_ x: [Float]) async throws -> [Word] {
        let t = SpeechTranscriber(locale: Locale(identifier: "en-IN"), transcriptionOptions: [], reportingOptions: [], attributeOptions: [.audioTimeRange]); if let r = try await AssetInventory.assetInstallationRequest(supporting: [t]) { try await r.downloadAndInstall() }
        guard let to = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [t]), let from = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false), let conv = AVAudioConverter(from: from, to: to) else { return [] }
        let a = SpeechAnalyzer(modules: [t]), (stream, push) = AsyncStream<AnalyzerInput>.makeStream()
        let got = Task { var l: [Word] = []; for try await r in t.results { for run in r.text.runs { if let q = run.audioTimeRange { let s = String(r.text[run.range].characters).trimmed; if !s.isEmpty { l.append(Word(text: s, from: q.start.seconds, to: q.end.seconds)) } } } }; return l }
        try await a.start(inputSequence: stream)
        for i in stride(from: 0, to: x.count, by: 8000) { let n = min(8000, x.count - i); guard let b = AVAudioPCMBuffer(pcmFormat: from, frameCapacity: 8000) else { break }; b.frameLength = AVAudioFrameCount(n); for k in 0..<n { b.floatChannelData![0][k] = x[i + k] }
            guard let o = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: AVAudioFrameCount(Double(n) * to.sampleRate / 16000) + 32) else { break }; var given = false, e: NSError?; conv.convert(to: o, error: &e) { _, s in if given { s.pointee = .noDataNow; return nil }; given = true; s.pointee = .haveData; return b }; if e == nil, o.frameLength > 0 { push.yield(AnalyzerInput(buffer: o)) } }
        push.finish(); try await a.finalizeAndFinishThroughEndOfInput(); return try await got.value
    }
    struct Facts { var seconds = 0.0, size = CGSize.zero, rate: Float = 0, sound = false, video = false }
    static func facts(_ u: URL) async -> Facts? {
        if pictures.contains(u.pathExtension.lowercased()) { guard let i = CIImage(contentsOf: u, options: [.applyOrientationProperty: true]) else { return nil }; return Facts(seconds: 0, size: i.extent.size, video: true) }
        let a = AVURLAsset(url: u); guard let d = try? await a.load(.duration), d.seconds.isFinite, d.seconds > 0 else { return nil }; var f = Facts(seconds: d.seconds)
        if let v = try? await a.loadTracks(withMediaType: .video).first, let (n, t, r) = try? await v.load(.naturalSize, .preferredTransform, .nominalFrameRate) { let s = n.applying(t); f.size = CGSize(width: abs(s.width), height: abs(s.height)); f.rate = r; f.video = true }
        f.sound = ((try? await a.loadTracks(withMediaType: .audio))?.isEmpty == false); return f
    }
    /// Small pictures from all through it, with their times, and where the picture changes at once.
    private static func frames(_ u: URL, _ from: Double, _ to: Double, _ n: Int) async -> [(Double, CGImage)] {
        let g = AVAssetImageGenerator(asset: AVURLAsset(url: u)); g.appliesPreferredTrackTransform = true; g.maximumSize = CGSize(width: 366, height: 366); g.requestedTimeToleranceBefore = CMTime(seconds: 0.1, preferredTimescale: 600); g.requestedTimeToleranceAfter = g.requestedTimeToleranceBefore; var out: [(Double, CGImage)] = []
        for i in 0..<n { let t = from + (to - from) * (Double(i) + 0.5) / Double(n); if let p = try? await g.image(at: CMTime(seconds: t, preferredTimescale: 600)).image { out.append((t, p)) } }; return out
    }
    static func cuts(_ u: URL) async -> [Double] {
        let a = AVURLAsset(url: u); guard let v = try? await a.loadTracks(withMediaType: .video).first, let r = try? AVAssetReader(asset: a) else { return [] }
        return await Task.detached {
            let o = AVAssetReaderTrackOutput(track: v, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA, kCVPixelBufferWidthKey as String: 48, kCVPixelBufferHeightKey as String: 48]); o.alwaysCopiesSampleData = false; r.add(o); guard r.startReading() else { return [] }; var last: [UInt8] = [], out: [Double] = [], calm: Float = 2
            while let s = o.copyNextSampleBuffer() { guard let p = CMSampleBufferGetImageBuffer(s) else { continue }; CVPixelBufferLockBaseAddress(p, .readOnly); let q = CVPixelBufferGetBaseAddress(p)!.assumingMemoryBound(to: UInt8.self), row = CVPixelBufferGetBytesPerRow(p); var now = [UInt8](); now.reserveCapacity(48 * 48 * 3); for y in 0..<48 { for x in 0..<48 { for c in 0..<3 { now.append(q[y * row + x * 4 + c]) } } }; CVPixelBufferUnlockBaseAddress(p, .readOnly)
                if !last.isEmpty { var d = 0; for i in now.indices { d += abs(Int(now[i]) - Int(last[i])) }; let m = Float(d) / Float(now.count); if m > 18, m > calm * 5 { out.append(CMSampleBufferGetPresentationTimeStamp(s).seconds) } else { calm = calm * 0.9 + max(1, m) * 0.1 } }; last = now }
            return out
        }.value
    }
    private static func sheet(_ l: [(String, CGImage)]) -> Data? {
        let wide = 4, w = 280, h = l.map { Int(Double($0.1.height) / Double($0.1.width) * 272) }.max() ?? 160, rows = (l.count + wide - 1) / wide; guard rows > 0, let c = CGContext(data: nil, width: wide * w, height: rows * (h + 30), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        c.setFillColor(gray: 0.1, alpha: 1); c.fill(CGRect(x: 0, y: 0, width: wide * w, height: rows * (h + 30))); let g = NSGraphicsContext(cgContext: c, flipped: false); NSGraphicsContext.saveGraphicsState(); NSGraphicsContext.current = g
        for (i, x) in l.enumerated() { let r = CGRect(x: i % wide * w + 4, y: (rows - 1 - i / wide) * (h + 30) + 4, width: 272, height: Int(Double(x.1.height) / Double(x.1.width) * 272)); c.draw(x.1, in: r); (x.0 as NSString).draw(at: NSPoint(x: r.minX, y: CGFloat((rows - 1 - i / wide) * (h + 30) + h + 6)), withAttributes: [.font: NSFont.systemFont(ofSize: 16, weight: .semibold), .foregroundColor: NSColor.white]) }
        NSGraphicsContext.restoreGraphicsState(); return c.makeImage().flatMap { NSBitmapImageRep(cgImage: $0).representation(using: .jpeg, properties: [.compressionFactor: 0.75]) }
    }
    @MainActor private static func tell(_ u: URL, _ f: Facts, _ from: Double, _ to: Double) async -> String {
        var t = "\(u.path)\n\(clock(f.seconds)) s" + (f.video ? ", \(Int(f.size.width)) x \(Int(f.size.height)), \(Int(f.rate.rounded())) pictures a second" : ", only sound"); guard f.seconds > 0 else { return "\(u.path)\na picture, \(Int(f.size.width)) x \(Int(f.size.height))" }
        if let r = recipe(u) { t += "\nI made it with this plan; to change it, send the plan again with the change, from the originals: \(r)\nIts numbers" }
        if !f.sound { t += ", no sound" } else {
            let (w, s) = await listen(u), l = w.filter { $0.to > from && $0.from < to }; t += s.peak < 0.003 ? ", the sound track is silent" : String(format: ", %@ about %.0f dB loud%@", w.isEmpty ? "sound" : "speech", s.loud, s.peak > 0.998 ? ", so loud that it cracks" : s.loud < -26 ? ", which is quiet" : "")
            if !l.isEmpty { var line = "", all: [String] = [], began = l[0].from; for (i, x) in l.enumerated() { line += (line.isEmpty ? "" : " ") + x.text; if i == l.count - 1 || l[i + 1].from - x.to > 0.6 || line.count > 110 { all.append("[\(clock(began))-\(clock(x.to))] \(line)"); line = ""; if i < l.count - 1 { began = l[i + 1].from } } }; t += "\nSaid:\n" + String(all.joined(separator: "\n").prefix(9000)) }
            let p = gaps(l, s, from, min(to, f.seconds)); if !p.isEmpty { t += "\nPauses: " + p.prefix(40).map { "\(clock($0.0))-\(clock($0.1))" }.joined(separator: ", ") }
        }
        if f.video { let c = (await cuts(u)).filter { $0 >= from && $0 <= to }; if !c.isEmpty { t += "\nThe picture cuts at: " + c.prefix(60).map(clock).joined(separator: ", ") } }; return t
    }
    /// Stretches of more than 0.6 seconds with no word and no loud sound.
    private static func gaps(_ w: [Word], _ s: Sound, _ from: Double, _ to: Double) -> [(Double, Double)] {
        let least = max(0.004, (s.level.max() ?? 0) * 0.06); var out: [(Double, Double)] = [], a: Double?
        for i in Int(from / tick)..<max(Int(from / tick), min(s.level.count, Int(to / tick))) { let t = Double(i) * tick; if s.level[i] < least { if a == nil { a = t } } else { if let b = a, t - b > 0.6 { out.append((b, t)) }; a = nil } }
        if let b = a, to - b > 0.6 { out.append((b, to)) }; return out
    }
    @MainActor static func watch(_ a: Args, _ b: Brain) async -> String {
        let l = a.text("paths").components(separatedBy: "|").map(\.trimmed).filter { !$0.isEmpty }.map(Mac.path); guard !l.isEmpty, l.count <= 20 else { return "Give 1 to 20 paths." }; var out: [String] = [], pics: [(String, CGImage)] = []
        for u in l {
            guard Files.open(u.path) != nil else { return Tools.settings }; guard let f = await facts(u) else { out.append("\(u.path): not there, or no video or sound that this Mac can open."); continue }; if Task.isCancelled { return "Stopped by the user." }
            b.ronin.step("Watching \(u.lastPathComponent)"); let from = max(0, num(a, "from") ?? 0), to = min(num(a, "to") ?? .infinity, max(f.seconds, 0.1)); out.append(await tell(u, f, from, to))
            if b.sees, f.video { let n = max(1, 12 / l.count); if f.seconds == 0 { if let i = NSImage(contentsOf: u)?.cgImage(forProposedRect: nil, context: nil, hints: nil) { pics.append((String(u.lastPathComponent.prefix(24)), i)) } } else { pics += await frames(u, from, to, n).map { ((l.count > 1 ? u.lastPathComponent.prefix(14) + " " : "") + clock($0.0) + " s", $0.1) } } }
        }
        if !pics.isEmpty, let d = sheet(pics) { b.picture = d; out.append("The picture with this shows moments from it, with their times.") }; b.sawPrivate = true; return out.joined(separator: "\n\n")
    }

    // MARK: the edit
    struct Piece: Sendable { var url: URL, from: Double, to: Double, speed: Double, volume: Float, still: Bool, turn: CGAffineTransform = .identity, size: CGSize = .zero, at = 0.0, track: CMPersistentTrackID = 0; var long: Double { (to - from) / speed } }
    struct Label: Sendable { var text: String, from: Double, to: Double, place: String, big: Bool, caption = false }
    private static let um = "^[\"'(]*(u+[hm]+|e+r+m*|a+h+m*|h+m+|mm+)[,.!?…\"')]*$"
    /// What of a piece stays when the speech is tidied.
    private static func keep(_ p: Piece, _ w: [Word], _ s: Sound, _ all: Bool) -> [Piece] {
        let l = w.filter { $0.to > p.from && $0.from < p.to }; var stay: [(Double, Double)] = []
        let bare = { (t: String) in t.lowercased().filter { $0.isLetter || $0.isNumber } }
        if all, !l.isEmpty { for (i, x) in l.enumerated() { if x.text.groups("(?i)" + um) != nil || i < l.count - 1 && bare(x.text) == bare(l[i + 1].text) && bare(x.text).count > 0 && l[i + 1].from - x.to < 0.8 { continue }; stay.append((x.from, x.to)) } }
        else { var at = p.from; for g in gaps(l, s, p.from, p.to) { stay.append((at, g.0)); at = g.1 }; stay.append((at, p.to)) }
        // A little air on both sides, and pieces that nearly touch stay one.
        var out: [(Double, Double)] = []; for x in stay where x.1 - x.0 > 0.04 { let a = max(p.from, x.0 - 0.12), z = min(p.to, x.1 + 0.16); if let o = out.last, a - o.1 < 0.1 { out[out.count - 1].1 = max(o.1, z) } else { out.append((max(a, out.last?.1 ?? 0), z)) } }
        return out.isEmpty ? [p] : out.map { var q = p; q.from = $0.0; q.to = $0.1; return q }
    }
    @MainActor static func edit(_ a: Args, _ b: Brain) async -> String {
        let out = Mac.path(a.text("save")); guard Mac.mayChange(out) else { return Tools.settings }; guard ["mp4", "mov"].contains(out.pathExtension.lowercased()) else { return "Nothing was done: `save` has to end in .mp4 or .mov." }
        var l: [Piece] = [], notes: [String] = [], words: [String: [Word]] = [:]
        for c in a.list("clips") {
            let u = Mac.path(c.text("file")); guard Files.open(u.path) != nil else { return Tools.settings }; guard u != out else { return "Nothing was done: `save` is one of the originals. Give the new video another name." }
            guard let f = await facts(u), f.video else { return "Nothing was done: \(u.path) is not there, or is no video or picture this Mac can open." }
            // Words that are part of the picture can't be taken off again, and cutting to another shape cuts through them.
            if let r = recipe(u), r.contains("\"captions\"") || r.contains("\"texts\""), a.yes("captions") || !a.list("texts").isEmpty || !a.text("shape").isEmpty || !a.text("tidy").isEmpty { return "Nothing was done: \(u.lastPathComponent) has captions or titles in its picture already, so they would be there twice or cut through. Begin with the original again and put everything into one plan. This is the plan it was made with; send it with your changes and the new `save`:\n\(r)" }
            let still = f.seconds == 0, from = still ? 0 : max(0, num(c, "from") ?? 0), to = still ? (num(c, "to") ?? 3) - (num(c, "from") ?? 0) : min(f.seconds, num(c, "to") ?? f.seconds); guard to - from > 0.05 else { return "Nothing was done: a clip of \(u.lastPathComponent) would be empty. The file is \(clock(f.seconds)) s long." }
            if let t = num(c, "to"), !still, t > f.seconds + 0.2 { notes.append("\(u.lastPathComponent) ends at \(clock(f.seconds)) s, so the clip ends there.") }
            var p = Piece(url: u, from: from, to: to, speed: min(20, max(0.1, num(c, "speed") ?? 1)), volume: Float(min(6, max(0, num(c, "volume") ?? 1))), still: still); p.size = f.size
            if !still, let v = try? await AVURLAsset(url: u).loadTracks(withMediaType: .video).first, let t = try? await v.load(.preferredTransform) { p.turn = t }; l.append(p)
        }
        guard !l.isEmpty else { return "Nothing was done: there are no clips." }; let whole = l.reduce(0) { $0 + $1.long }; let old = Tools.exists(out), tidy = a.text("tidy").lowercased(), caps = a.yes("captions"); var loud: Float = -90, peak: Float = 0
        guard await b.ronin.confirm(old ? "Replace \(out.lastPathComponent)?" : "Make the video \(out.lastPathComponent)?", out.path, serious: old && !mine.contains(out.path)) else { return Tools.no }
        if old, !mine.contains(out.path) { do { try FileManager.default.trashItem(at: out, resultingItemURL: nil) } catch { return "Nothing was done: the old \(out.lastPathComponent) could not be put in the Trash." } }
        b.ronin.step("Editing the video")
        if !tidy.isEmpty || caps || a.yes("even_sound") || l.contains(where: { $0.volume > 1 }) { for u in Set(l.filter { !$0.still && $0.volume > 0 }.map(\.url)) { let (w, s) = await listen(u); words[u.path] = w; loud = max(loud, s.loud); peak = max(peak, s.peak)
            if !tidy.isEmpty { l = l.flatMap { $0.url == u && !$0.still ? keep($0, w, s, tidy.contains("speech") || tidy.contains("um") || tidy.contains("filler")) : [$0] } } } }
        if Task.isCancelled { return "Stopped by the user." }
        // Pieces of one tidied sentence are cut hard; and so is a clip that only goes on, faster or louder; where two different pieces meet, they melt.
        let melt = min(num(a, "dissolve") ?? 0, l.map(\.long).min()! / 2.2), joins = l.indices.map { $0 > 0 && melt > 0.04 && !(l[$0].url == l[$0 - 1].url && (!tidy.isEmpty || abs(l[$0].from - l[$0 - 1].to) < 0.05)) }
        let film = AVMutableComposition(); guard let v = [film.addMutableTrack(withMediaType: .video, preferredTrackID: 1), film.addMutableTrack(withMediaType: .video, preferredTrackID: 2)] as? [AVMutableCompositionTrack], let s = [film.addMutableTrack(withMediaType: .audio, preferredTrackID: 3), film.addMutableTrack(withMediaType: .audio, preferredTrackID: 4)] as? [AVMutableCompositionTrack] else { return "Nothing was done: macOS could not start the edit." }
        let mix = AVMutableAudioMix(), knobs = s.map { AVMutableAudioMixInputParameters(track: $0) }; func at(_ x: Double) -> CMTime { CMTime(seconds: x, preferredTimescale: 90000) }
        // Up to a good loudness for speech, but never so far that it would crack.
        let gain: Float = a.yes("even_sound") && loud > -80 ? min(pow(10, (-17 - loud) / 20), peak > 0 ? max(1, 0.95 / peak) : 1) : 1
        var now = 0.0, sound = false, loudest: Float = -90; if !a.text("music").isEmpty { for u in Set(l.filter { !$0.still && $0.volume > 0 }.map(\.url)) { loudest = max(loudest, await listen(u).1.loud) } }; if gain > 1 { loudest += 20 * log10(gain) }
        do {
            for i in l.indices {
                if joins[i] { now -= melt }; let n = i % 2; l[i].at = now; l[i].track = v[n].trackID; let p = l[i], end = now + p.long
                if !p.still {
                    let asset = AVURLAsset(url: p.url), r = CMTimeRange(start: at(p.from), end: at(p.to)); guard let t = try await asset.loadTracks(withMediaType: .video).first else { continue }
                    if v[n].timeRange.end < at(now) { v[n].insertEmptyTimeRange(CMTimeRange(start: v[n].timeRange.end, end: at(now))) }
                    try v[n].insertTimeRange(r, of: t, at: at(now)); if p.speed != 1 { v[n].scaleTimeRange(CMTimeRange(start: at(now), duration: r.duration), toDuration: at(p.long)) }
                    if p.volume > 0, let t = try await asset.loadTracks(withMediaType: .audio).first { sound = true
                        try s[n].insertTimeRange(r, of: t, at: at(now)); if p.speed != 1 { s[n].scaleTimeRange(CMTimeRange(start: at(now), duration: r.duration), toDuration: at(p.long)) }
                        let g = gain > 1 ? min(p.volume, 1) * gain : peak > 0 ? min(p.volume, max(1, 0.95 / peak)) : p.volume, soft = joins[i] ? melt : 0.012, out = i + 1 < l.count && joins[i + 1] ? melt : 0.012
                        knobs[n].setVolumeRamp(fromStartVolume: 0, toEndVolume: g, timeRange: CMTimeRange(start: at(now), duration: at(soft))); knobs[n].setVolumeRamp(fromStartVolume: g, toEndVolume: 0, timeRange: CMTimeRange(start: at(end - out), end: at(end))) }
                }
                now = end
            }
            var params = knobs; for k in params { k.audioTimePitchAlgorithm = .spectral }
            if !a.text("music").isEmpty {
                let u = Mac.path(a.text("music")); guard Files.open(u.path) != nil else { return Tools.settings }; let m = AVURLAsset(url: u); guard let t = try await m.loadTracks(withMediaType: .audio).first, let k = film.addMutableTrack(withMediaType: .audio, preferredTrackID: 5) else { return "Nothing was done: \(u.path) is no music this Mac can open." }; let long = try await m.load(.duration).seconds; var x = 0.0
                while x < now - 0.01 { let n = min(long, now - x); try k.insertTimeRange(CMTimeRange(start: .zero, duration: at(n)), of: t, at: at(x)); x += n }
                let q = AVMutableAudioMixInputParameters(track: k), g = Float(num(a, "music_volume") ?? (sound ? 0.15 : 0.8)); q.setVolumeRamp(fromStartVolume: 0, toEndVolume: g, timeRange: CMTimeRange(start: .zero, duration: at(min(0.8, now / 4)))); q.setVolumeRamp(fromStartVolume: g, toEndVolume: 0, timeRange: CMTimeRange(start: at(max(0, now - min(2, now / 3))), end: at(now))); params.append(q); sound = true
                let song = await listen(u).1.loud + 20 * log10(max(0.001, g)); notes.append("The music \(u.lastPathComponent) runs from the first second to the last\(long < now - 0.01 ? ", and begins again each time its \(clock(long)) s are over" : ""). It comes in softly and fades out at the end. It plays at about \(Int(song)) dB\(loudest > -80 ? ", the sound of the clips at about \(Int(loudest)) dB" : "").")
            }
            mix.inputParameters = params
        } catch { return "Nothing was done: \(error.localizedDescription)" }
        if v.allSatisfy(\.segments.isEmpty) { // only pictures: macOS wants something that runs underneath, and never shows it
            let under = await empty().map { AVURLAsset(url: $0) }; guard let t = try? await under?.loadTracks(withMediaType: .video).first, (try? v[0].insertTimeRange(CMTimeRange(start: .zero, duration: at(1)), of: t, at: .zero)) != nil else { return "Nothing was done: macOS could not start the edit." }; v[0].scaleTimeRange(CMTimeRange(start: .zero, duration: at(1)), toDuration: at(now))
        }
        for t in v + s where t.segments.isEmpty { film.removeTrack(t) }
        // The size: as the first clip, or the shape that was asked for, with even numbers, and no bigger than 4K.
        var size = l[0].size; if let g = a.text("shape").groups("^\\s*(\\d+(?:\\.\\d+)?)\\s*[:x/]\\s*(\\d+(?:\\.\\d+)?)"), let x = Double(g[1]), let y = Double(g[2]), y > 0 { let k = x / y, short = min(size.width, size.height); size = k >= 1 ? CGSize(width: short * k, height: short) : CGSize(width: short, height: short / k) }
        let down = min(1, 3840 / max(size.width, size.height)); size = CGSize(width: (size.width * down / 2).rounded() * 2, height: (size.height * down / 2).rounded() * 2)
        var labels = a.list("texts").map { Label(text: $0.text("text"), from: num($0, "from") ?? 0, to: num($0, "to") ?? now, place: $0.text("where").lowercased(), big: $0.yes("big")) }; for x in labels where x.from >= now { notes.append("The text \"\(x.text.prefix(30))\" starts at \(clock(x.from)) s, but the video ends at \(clock(now)) s, so it never shows.") }
        if caps { let c = captions(l, words); if c.isEmpty { notes.append("No speech was found, so there are no captions.") } else { labels += c; let srt = out.deletingPathExtension().appendingPathExtension("srt"); func t(_ s: Double) -> String { String(format: "%02d:%02d:%02d,%03d", Int(s) / 3600, Int(s) / 60 % 60, Int(s) % 60, Int((s * 1000).rounded()) % 1000) }
            if !Tools.exists(srt) || mine.contains(srt.path) { try? c.enumerated().map { "\($0 + 1)\n\(t($1.from)) --> \(t($1.to))\n\($1.text)\n" }.joined(separator: "\n").write(to: srt, atomically: true, encoding: .utf8); mine.insert(srt.path) } } }
        let paint = AVMutableVideoComposition(); paint.customVideoCompositorClass = Painter.self; paint.renderSize = size; var rate: Float = 30; for p in l where !p.still { if let f = await facts(p.url), f.rate > 1 { rate = min(60, f.rate); break } }; paint.frameDuration = CMTime(value: 1000, timescale: CMTimeScale((rate * 1000).rounded()))
        paint.colorPrimaries = AVVideoColorPrimaries_ITU_R_709_2; paint.colorTransferFunction = AVVideoTransferFunction_ITU_R_709_2; paint.colorYCbCrMatrix = AVVideoYCbCrMatrix_ITU_R_709_2
        paint.instructions = [Plan(range: CMTimeRange(start: .zero, duration: at(now)), pieces: l, labels: labels, size: size, fit: a.text("fit").isEmpty && Set(l.map { $0.size.width > $0.size.height }).count > 1 ? "blur" : a.text("fit").lowercased(), melt: joins.contains(true) ? melt : 0, fade: a.yes("fade") ? min(0.8, now / 4) : 0, drift: a.yes("drift"), long: now, light: num(a, "brightness") ?? 0, contrast: num(a, "contrast") ?? 1, colour: num(a, "colour") ?? 1, warmth: num(a, "warmth") ?? 0)]
        let half = out.deletingLastPathComponent().appending(path: ".ronin-\(UUID().uuidString.prefix(8)).\(out.pathExtension)"); try? FileManager.default.createDirectory(at: out.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let x = AVAssetExportSession(asset: film, presetName: AVAssetExportPresetHighestQuality) else { return "Nothing was done: macOS can't write this video." }; x.videoComposition = paint; x.audioMix = mix; x.shouldOptimizeForNetworkUse = true
        let t0 = Date(), show = Task { @MainActor in for await s in x.states(updateInterval: 2) { if case .exporting(let p) = s { b.ronin.step("Making the video, \(Int(p.fractionCompleted * 100)) %") } } }; defer { show.cancel() }
        do { try await x.export(to: half, as: out.pathExtension.lowercased() == "mov" ? .mov : .mp4) } catch { try? FileManager.default.removeItem(at: half); return Task.isCancelled ? "Stopped by the user. No video was made." : "Nothing was made: \(error.localizedDescription)" }
        do { if Tools.exists(out) { try FileManager.default.removeItem(at: out) }; try FileManager.default.moveItem(at: half, to: out); mine.insert(out.path); if let d = try? JSONSerialization.data(withJSONObject: a.raw, options: [.sortedKeys, .withoutEscapingSlashes]), d.count < 60_000 { _ = d.withUnsafeBytes { setxattr(out.path, mark, $0.baseAddress, d.count, 0, 0) } } } catch { return "The video was made but could not be put in its place: \(error.localizedDescription)" }
        // Now the finished file, as if it were somebody else's.
        guard let f = await facts(out) else { return "A file was written, but it can't be opened. It did NOT work." }; b.ronin.step("Checking the video", quiet: true)
        var r = ["Made in \(Int(Date().timeIntervalSince(t0))) s. MEASURED in the finished file:", await tell(out, f, 0, f.seconds)]; if abs(f.seconds - now) > 0.3 { r.append("It should be \(clock(now)) s long and is \(clock(f.seconds)) s. Look into that.") }
        if !tidy.isEmpty { r.append("Tidied: \(l.count) pieces were kept, \(clock(max(0, whole - now))) s were cut out.") }; if caps, labels.contains(where: \.caption) { r.append("\(labels.filter(\.caption).count) captions are on the picture.") }
        r += notes; if b.sees, let d = sheet(await frames(out, 0, f.seconds, 12).map { (clock($0.0) + " s", $0.1) }) { b.picture = d; r.append("The picture with this shows moments from the finished video, with their times.") }; return r.joined(separator: "\n")
    }
    @MainActor private static var mine: Set<String> = []
    /// One second of nothing, for a video made of pictures only.
    private static func empty() async -> URL? {
        let u = FileManager.default.temporaryDirectory.appending(path: "ronin-empty.mp4"); if FileManager.default.fileExists(atPath: u.path), await facts(u) != nil { return u }; try? FileManager.default.removeItem(at: u)
        guard let w = try? AVAssetWriter(outputURL: u, fileType: .mp4) else { return nil }; let i = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: 320, AVVideoHeightKey: 180]), d = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: i, sourcePixelBufferAttributes: nil); w.add(i); guard w.startWriting() else { return nil }; w.startSession(atSourceTime: .zero)
        var p: CVPixelBuffer?; CVPixelBufferCreate(nil, 320, 180, kCVPixelFormatType_32BGRA, nil, &p); guard let p else { return nil }; CVPixelBufferLockBaseAddress(p, []); memset(CVPixelBufferGetBaseAddress(p), 0, CVPixelBufferGetDataSize(p)); CVPixelBufferUnlockBaseAddress(p, [])
        for n in 0..<30 { while !i.isReadyForMoreMediaData { try? await Task.sleep(for: .milliseconds(5)) }; d.append(p, withPresentationTime: CMTime(value: CMTimeValue(n), timescale: 30)) }
        i.markAsFinished(); w.endSession(atSourceTime: CMTime(value: 1, timescale: 1)); await w.finishWriting(); return w.status == .completed ? u : nil
    }
    /// The plan a video was made with travels with the file, so that a later change starts from the originals.
    private static let mark = "local.ronin.plan"
    private static func recipe(_ u: URL) -> String? { let n = getxattr(u.path, mark, nil, 0, 0, 0); guard n > 0, n < 60_000 else { return nil }; var d = Data(count: n); let got = d.withUnsafeMutableBytes { getxattr(u.path, mark, $0.baseAddress, n, 0, 0) }; return got == n ? String(decoding: d, as: UTF8.self) : nil }
    /// Words with their place in the new video, a few at a time.
    private static func captions(_ l: [Piece], _ w: [String: [Word]]) -> [Label] {
        var out: [Label] = [], line: [Word] = []
        func put() { if let a = line.first, let z = line.last { out.append(Label(text: line.map(\.text).joined(separator: " "), from: a.from, to: max(z.to + 0.15, a.from + 0.5), place: "bottom", big: false, caption: true)) }; line = [] }
        let all = l.flatMap { p in p.still || p.volume == 0 ? [] : (w[p.url.path] ?? []).filter { ($0.from + $0.to) / 2 >= p.from && ($0.from + $0.to) / 2 < p.to && $0.text.groups("(?i)" + um) == nil }.map { Word(text: $0.text, from: p.at + (max($0.from, p.from) - p.from) / p.speed, to: p.at + (min($0.to, p.to) - p.from) / p.speed) } }.sorted { $0.from < $1.from }
        for x in all { if let a = line.first, let z = line.last, line.count >= 6 || x.from - z.to > 0.5 || x.to - a.from > 2.8 || z.text.last.map({ ".!?".contains($0) }) == true { put() }; line.append(x) }; put()
        for i in out.indices.dropLast() where out[i].to > out[i + 1].from { out[i].to = out[i + 1].from }; return out
    }
    final class Plan: NSObject, AVVideoCompositionInstructionProtocol, @unchecked Sendable {
        let timeRange: CMTimeRange, enablePostProcessing = false, containsTweening = true, passthroughTrackID = kCMPersistentTrackID_Invalid; var requiredSourceTrackIDs: [NSValue]? { Set(pieces.filter { !$0.still }.map(\.track)).map { NSNumber(value: $0) } }
        let pieces: [Piece], labels: [Label], size: CGSize, fit: String, melt: Double, fade: Double, drift: Bool, long: Double, light: Double, contrast: Double, colour: Double, warmth: Double
        init(range: CMTimeRange, pieces: [Piece], labels: [Label], size: CGSize, fit: String, melt: Double, fade: Double, drift: Bool, long: Double, light: Double, contrast: Double, colour: Double, warmth: Double) { timeRange = range; self.pieces = pieces; self.labels = labels; self.size = size; self.fit = fit; self.melt = melt; self.fade = fade; self.drift = drift; self.long = long; self.light = light; self.contrast = contrast; self.colour = colour; self.warmth = warmth }
    }
    /// Paints one picture of the new video after the other.
    final class Painter: NSObject, AVVideoCompositing, @unchecked Sendable {
        let sourcePixelBufferAttributes: [String: any Sendable]? = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA], requiredPixelBufferAttributesForRenderContext: [String: any Sendable] = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
        private let ci = CIContext(options: [.cacheIntermediates: false]), lock = NSLock(); private var stills: [URL: CIImage] = [:], drawn: [String: CIImage] = [:]
        func renderContextChanged(_ c: AVVideoCompositionRenderContext) {}
        func startRequest(_ q: AVAsynchronousVideoCompositionRequest) {
            guard let p = q.videoCompositionInstruction as? Plan, let out = q.renderContext.newPixelBuffer() else { return q.finish(with: NSError(domain: "Ronin", code: 1)) }
            autoreleasepool {
                let t = q.compositionTime.seconds, box = CGRect(origin: .zero, size: p.size); var pic = CIImage(color: .black).cropped(to: box)
                for x in p.pieces where t >= x.at - 0.0005 && t < x.at + x.long + 0.0005 {
                    guard var i = x.still ? still(x.url) : q.sourceFrame(byTrackID: x.track).map({ CIImage(cvPixelBuffer: $0) }) else { continue }
                    if !x.still { // turned the way the camera was held; macOS counts from the top, this from the bottom
                        let h = i.extent.height; i = i.transformed(by: CGAffineTransform(scaleX: 1, y: -1).translatedBy(x: 0, y: -h)).transformed(by: x.turn); i = i.transformed(by: CGAffineTransform(scaleX: 1, y: -1)) }
                    i = i.transformed(by: CGAffineTransform(translationX: -i.extent.minX, y: -i.extent.minY)); let e = i.extent.size; guard e.width > 0 else { continue }
                    let fill = max(box.width / e.width, box.height / e.height), fits = min(box.width / e.width, box.height / e.height), whole = p.fit.isEmpty && x.still && fill > fits * 1.25, soft = p.fit.hasPrefix("bl") || whole, k = soft || p.fit.hasPrefix("ba") ? fits : fill
                    func put(_ k: Double) -> CIImage { i.transformed(by: CGAffineTransform(scaleX: k, y: k)).transformed(by: CGAffineTransform(translationX: (box.width - e.width * k) / 2, y: (box.height - e.height * k) / 2)) }
                    let near = p.drift && x.still ? 1 + 0.08 * max(0, min(1, (t - x.at) / x.long)) : 1; var one = put(k * near).cropped(to: box); if soft, fill > fits * 1.01 { one = one.composited(over: put(fill).cropped(to: box).clampedToExtent().applyingGaussianBlur(sigma: box.width / 28).applyingFilter("CIColorControls", parameters: ["inputBrightness": -0.12]).cropped(to: box)) }
                    let a = p.melt > 0 && x.at > 0 ? min(1, max(0, (t - x.at) / p.melt)) : 1; let under = p.pieces.contains { $0.at < x.at && t < $0.at + $0.long }
                    pic = under && a < 1 ? one.applyingFilter("CIColorMatrix", parameters: ["inputAVector": CIVector(x: 0, y: 0, z: 0, w: a)]).composited(over: pic) : one.composited(over: pic)
                }
                if p.light != 0 || p.contrast != 1 || p.colour != 1 { pic = pic.applyingFilter("CIColorControls", parameters: ["inputBrightness": p.light, "inputContrast": p.contrast, "inputSaturation": p.colour]) }
                if p.warmth != 0 { pic = pic.applyingFilter("CITemperatureAndTint", parameters: ["inputNeutral": CIVector(x: 6500 + p.warmth * 1800, y: 0), "inputTargetNeutral": CIVector(x: 6500, y: 0)]) }
                for l in p.labels where t >= l.from && t < l.to { if let w = words(l, p.size) { pic = w.composited(over: pic) } }
                if p.fade > 0 { let f = max(0, min(1, t / p.fade, (p.long - t) / p.fade)); if f < 1 { pic = pic.applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: f, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: f, z: 0, w: 0), "inputBVector": CIVector(x: 0, y: 0, z: f, w: 0)]) } }
                ci.render(pic.cropped(to: box), to: out, bounds: box, colorSpace: CGColorSpace(name: CGColorSpace.itur_709))
            }
            q.finish(withComposedVideoFrame: out)
        }
        private func still(_ u: URL) -> CIImage? { lock.withLock { if let i = stills[u] { return i }; let i = CIImage(contentsOf: u, options: [.applyOrientationProperty: true]); stills[u] = i; return i } }
        /// White letters with a dark edge, readable on anything; captions stand above the lower edge.
        private func words(_ l: Label, _ s: CGSize) -> CIImage? {
            let key = "\(l.text)|\(l.place)|\(l.big)|\(l.caption)"; if let i = lock.withLock({ drawn[key] }) { return i }
            let h = min(s.width, s.height) * (l.big ? 0.105 : 0.058), style = NSMutableParagraphStyle(); style.alignment = .center; let f = NSFont.systemFont(ofSize: h, weight: l.big ? .heavy : .bold)
            let base: [NSAttributedString.Key: Any] = [.font: f, .paragraphStyle: style], room = CGSize(width: s.width * 0.86, height: s.height * 0.9), r = (l.text as NSString).boundingRect(with: room, options: [.usesLineFragmentOrigin], attributes: base), box = CGSize(width: s.width, height: ceil(r.height + h * 0.6))
            guard let c = CGContext(data: nil, width: Int(box.width), height: Int(box.height), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.itur_709)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
            NSGraphicsContext.saveGraphicsState(); NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: false); c.setLineJoin(.round); let place = CGRect(x: s.width * 0.07, y: h * 0.3, width: room.width, height: ceil(r.height))
            for (w, col) in [(14.0, NSColor.black.withAlphaComponent(0.85)), (0, NSColor.white)] { var d = base; d[.foregroundColor] = col; if w > 0 { d[.strokeWidth] = w; d[.strokeColor] = col }; (l.text as NSString).draw(with: place, options: [.usesLineFragmentOrigin], attributes: d) }
            NSGraphicsContext.restoreGraphicsState(); guard let g = c.makeImage() else { return nil }; let y = l.place.hasPrefix("t") ? s.height * 0.92 - box.height : l.place.hasPrefix("m") || l.place.isEmpty && l.big ? (s.height - box.height) / 2 : s.height * (s.height > s.width ? 0.16 : 0.06)
            let i = CIImage(cgImage: g).transformed(by: CGAffineTransform(translationX: 0, y: y)); lock.withLock { if drawn.count > 60 { drawn = [:] }; drawn[key] = i }; return i
        }
    }
}
