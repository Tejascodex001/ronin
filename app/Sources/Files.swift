import AppKit
import PDFKit
import Vision

/// Reading, changing and searching the user's files, in pieces small enough for the brain.
@MainActor enum Files {
    /// How many characters one read gives.
    private nonisolated static let page = 22_500
    /// Files whose old version is already in the Trash, or that Ronin made himself, in this answer. They need no second copy.
    static var kept: Set<String> = []
    static func begin() { kept = [] }
    /// The file behind a path, or nil when it may hold keys, both as named and where a link leads.
    static func open(_ p: String) -> URL? { let u = Mac.path(p); return Mac.hiddenFromModel(URL(filePath: (p as NSString).expandingTildeInPath).standardizedFileURL.path) || Mac.hiddenFromModel(u.path) ? nil : u }

    /// Writes a file so that an app that has it open shows the new version at once. Without this TextEdit goes on with the old text, and saving there asks which of the two to keep.
    static func put(_ d: Data, _ u: URL) throws { try told(u) { try d.write(to: $0) } }
    /// Tells the other apps first. One that doesn't answer within two seconds is not waited for.
    static func told(_ u: URL, _ act: @escaping @Sendable (URL) throws -> Void) throws {
        final class Box: @unchecked Sendable { let lock = NSLock(); var taken = false, wrong: Error?; func take() -> Bool { lock.withLock { defer { taken = true }; return !taken } } }
        let box = Box(), c = NSFileCoordinator(), done = DispatchSemaphore(value: 0)
        DispatchQueue.global(qos: .userInitiated).async {
            var no: NSError?; c.coordinate(writingItemAt: u, options: [], error: &no) { v in if box.take() { do { try act(v) } catch { box.wrong = error } } }; done.signal(); done.signal()
        }
        _ = done.wait(timeout: .now() + 2)
        if box.take() { c.cancel(); try act(u) } else { done.wait(); done.signal() }   // whoever takes it first writes, and only that one
        if let e = box.wrong { throw e }
    }

    // MARK: reading
    static func read(_ a: Args, _ b: Brain) async -> String {
        guard let u = open(a.text("path")) else { return Tools.locked }
        guard Tools.exists(u) else { return "That file isn't there." }; if Mac.isFolder(u), u.pathExtension.lowercased() != "key" { return "That is a folder. Use list_folder." }
        guard await b.ronin.confirm("Read this file? Its text goes to \(b.who).", u.path) else { return Tools.no }
        b.ronin.step("Reading \(u.lastPathComponent)"); b.sawPrivate = true; b.sawOutside = true
        let from = max(1, a.int("from") ?? 1), ext = u.pathExtension.lowercased()
        switch ext {
        case "pdf": return await pdf(u, from)
        case "png", "jpg", "jpeg", "gif", "webp", "heic", "tif", "tiff", "bmp":
            guard let (small, words, w, h) = await Task.detached(operation: { image(u) }).value else { return "I can't open that picture." }
            if b.sees { b.picture = small }
            return "A picture, \(w) by \(h).\(b.sees ? " You can see it below." : "")\n" + (words.isEmpty ? "No words in it." : "Words in it:\n" + words.prefix(page))
        case "doc", "docx", "rtf", "odt":
            let r = await run("/usr/bin/textutil", ["-convert", "txt", "-stdout", u.path], timeout: 30, cap: 5_000_000, clean: true)
            return r.code == 0 ? lines(r.out, from, a.int("lines")) : "I can't open that document."
        case "xlsx", "xlsm", "xltx": return await Sheet.excel(u).map { lines($0, from, a.int("lines")) } ?? "I can't open that sheet. It may be damaged or have a password."
        case "pptx", "ppsx", "potx": return await Sheet.slides(u).map { lines($0, from, a.int("lines")) } ?? "I can't open those slides. They may be damaged or have a password."
        case "key":
            switch await Slides.read(u) { case .success(let t): return lines(t, from, a.int("lines")); case .failure(let e): return e.text }
        default:
            guard let t = await Task.detached(operation: { text(u) }).value else { return "It is not a text file. For other kinds, look into it with python3 through run_command." }
            return lines(t, from, a.int("lines"))
        }
    }
    /// Plain text in any usual encoding, or nil for anything else.
    nonisolated static func text(_ u: URL) -> String? {
        guard let d = try? Data(contentsOf: u, options: .mappedIfSafe), d.count <= 20_000_000 else { return nil }
        if d.starts(with: [0xFF, 0xFE]) || d.starts(with: [0xFE, 0xFF]) { return String(data: d, encoding: .utf16) }
        if d.contains(0) { return nil }
        guard let t = String(data: d, encoding: .utf8) ?? String(data: d, encoding: .windowsCP1252) else { return nil }
        return t.hasPrefix("\u{FEFF}") ? String(t.dropFirst()) : t
    }
    /// Some lines of a text, with where they are and how to go on.
    private static func lines(_ t: String, _ from: Int, _ want: Int?) -> String {
        let l = split(t); if t.isEmpty { return "The file is empty." }; guard from <= l.count else { return "The file has only \(l.count) lines." }
        var out: [String] = [], size = 0, cut = false
        for x in l[(from - 1)...] {
            if let want, out.count >= max(1, want) { break }
            let n = x.utf16.count, s = n > 2000 ? String(x.prefix(2000)) + " […this line goes on, \(n) characters in all]" : x; if n > 2000 { cut = true }
            if size + s.count > page, !out.isEmpty { break }; out.append(s); size += s.count + 1
        }
        let end = from + out.count - 1
        return (from == 1 && end == l.count ? "All \(l.count) lines:" : "Lines \(from) to \(end) of \(l.count):") + "\n" + out.joined(separator: "\n") + (end < l.count && want == nil ? "\n[Read on with from \(end + 1).]" : "") + (cut ? "\n[Very long lines are cut. Use run_command to see more of one.]" : "")
    }
    nonisolated static func split(_ t: String) -> [String] {
        var l = (t as NSString).replacingOccurrences(of: "\r\n", with: "\n", options: .literal, range: NSRange(location: 0, length: (t as NSString).length)).components(separatedBy: "\n"); if l.count > 1, l.last == "" { l.removeLast() }; return l
    }
    private static func pdf(_ u: URL, _ from: Int) async -> String {
        await Task.detached {
            guard let d = PDFDocument(url: u) else { return "I can't open that PDF." }; if d.isLocked { return "That PDF has a password." }
            return paper(d, from, page)
        }.value
    }
    /// The text of a PDF from a page on. Pages that are only a picture are read with the Mac's own text recognition, a few at a time.
    nonisolated static func paper(_ d: PDFDocument, _ from: Int, _ room: Int) -> String {
        guard d.pageCount > 0, from <= d.pageCount else { return "The PDF has only \(d.pageCount) pages." }
        var out = "", n = from - 1, scans = 0
        while n < d.pageCount, !Task.isCancelled, let p = d.page(at: n) {
            var t = (p.string ?? "").trimmed
            if t.count < 20 { if scans >= 5 { break }; scans += 1; let r = p.bounds(for: .mediaBox), k = 2000 / max(r.width, r.height, 1); if let i = p.thumbnail(of: NSSize(width: r.width * k, height: r.height * k), for: .mediaBox).cgImage(forProposedRect: nil, context: nil, hints: nil) { let w = words(i); if w.count > t.count { t = w } } }
            if out.count + t.count > room, !out.isEmpty { break }
            out += "\n[Page \(n + 1)]\n" + (t.count > room ? String(t.prefix(room)) + "\n[This page goes on.]" : t); n += 1
        }
        return "Pages \(from) to \(n) of \(d.pageCount):" + out + (n < d.pageCount ? "\n[Read on with from \(n + 1).]" : "")
    }
    nonisolated static func words(_ i: CGImage) -> String {
        let q = VNRecognizeTextRequest(); q.recognitionLevel = .accurate; q.automaticallyDetectsLanguage = true; try? VNImageRequestHandler(cgImage: i).perform([q])
        return (q.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
    }
    private nonisolated static func image(_ u: URL) -> (Data, String, Int, Int)? {
        guard let s = CGImageSourceCreateWithURL(u as CFURL, nil), let p = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any],
              let i = CGImageSourceCreateThumbnailAtIndex(s, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 1600] as CFDictionary),
              let j = NSBitmapImageRep(cgImage: i).representation(using: .jpeg, properties: [.compressionFactor: 0.75]) else { return nil }
        return (j, words(i), p[kCGImagePropertyPixelWidth] as? Int ?? i.width, p[kCGImagePropertyPixelHeight] as? Int ?? i.height)
    }

    // MARK: writing
    /// Puts a copy of the file as it was in the Trash, once in each answer. The file itself stays, with its rights and links.
    static func keep(_ u: URL) throws -> Bool {
        if kept.contains(u.path) { return false }; let m = FileManager.default, d = m.temporaryDirectory.appending(path: "ronin-" + UUID().uuidString)
        try m.createDirectory(at: d, withIntermediateDirectories: true); let c = d.appending(path: u.lastPathComponent); try m.copyItem(at: u, to: c); try Mac.trash(c); try? m.removeItem(at: d); kept.insert(u.path); return true
    }
    /// Text put in a file with one of these names would only look like one.
    private static func fake(_ u: URL) -> String? {
        switch u.pathExtension.lowercased() {
        case "doc", "docx", "rtf", "odt": return u.pathExtension.lowercased() == "docx" ? "Use write_document for a Word file." : "Text alone is not a real document of that kind. Write an .html file, then turn it into one with run_command: textutil -convert \(u.pathExtension.lowercased()) file.html"
        case "pdf": return "Use write_document for a PDF."
        case "xlsx", "xlsm": return "Use write_sheet for an Excel file."
        case "pptx", "key": return "Text alone is not a real presentation. Make it with write_slides."
        case "xls", "ppt", "pages", "numbers", "png", "jpg", "jpeg", "gif", "webp", "heic", "zip", "mp3", "m4a", "mp4", "mov": return "Text alone is not a real file of that kind. Make it with a program through run_command, or write .csv, .html or .md instead."
        default: return nil
        }
    }
    static func write(_ a: Args, _ b: Brain) async -> String {
        let u = Mac.path(a.text("path")), old = Tools.exists(u), text = a.body("text"), add = a.yes("add"); if !Mac.mayChange(u) || open(a.text("path")) == nil { return Tools.settings }
        if old, Mac.isFolder(u) { return "That is a folder." }; if let f = fake(u) { return f }
        let mine = kept.contains(u.path)
        guard await b.ronin.confirm(!old ? "Create \(u.lastPathComponent)?" : add ? "Add to \(u.lastPathComponent)?" : "Replace \(u.lastPathComponent)?", "\(u.path)\n\n\(text)", serious: old && !mine) else { return Tools.no }
        b.ronin.step(old && add ? "Adding to \(u.lastPathComponent)" : "Writing \(u.lastPathComponent)")
        do {
            try FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
            let saved = old ? try keep(u) : false; if !old { kept.insert(u.path) }
            if old, add { try told(u) { u in let h = try FileHandle(forWritingTo: u); defer { try? h.close() }; try h.seekToEnd(); try h.write(contentsOf: Data(text.utf8)) } } else { try put(Data(text.utf8), u) }
            let n = self.text(u).map { split($0).count } ?? 0
            return "\(old && add ? "Added to" : "Saved") \(u.path), \(n) lines now." + (saved ? " The old version is in the Trash." : "")
        } catch { return "Could not write it: \(error.localizedDescription)" }
    }
    static func edit(_ a: Args, _ b: Brain) async -> String {
        let u = Mac.path(a.text("path")); if !Mac.mayChange(u) || open(a.text("path")) == nil { return Tools.settings }
        guard Tools.exists(u), !Mac.isFolder(u) else { return "That file isn't there. Make a new one with write_file." }
        guard let d = try? Data(contentsOf: u), d.count <= 20_000_000, !d.contains(0), let was = String(data: d, encoding: .utf8) else { return u.pathExtension.lowercased() == "docx" ? "For a Word file use write_document with changes." : "That is not a plain text file I can edit." }
        // Files from Windows end each line with two signs. They are put back afterwards.
        func swap(_ s: String, _ x: String, _ y: String) -> String { (s as NSString).replacingOccurrences(of: x, with: y, options: .literal, range: NSRange(location: 0, length: (s as NSString).length)) }
        let bytes = [UInt8](d), feeds = bytes.reduce(0) { $0 + ($1 == 10 ? 1 : 0) }, pairs = zip(bytes, bytes.dropFirst()).reduce(0) { $0 + ($1.0 == 13 && $1.1 == 10 ? 1 : 0) }, win = pairs > 0 && pairs == feeds
        let t = win ? swap(was, "\r\n", "\n") : was, old = win ? swap(a.body("old"), "\r\n", "\n") : a.body("old"), new = win ? swap(a.body("new"), "\r\n", "\n") : a.body("new"), n = t as NSString
        guard !old.isEmpty else { return "Give the old text to replace. To add to the end of a file, use write_file with add true." }; if old == new { return "The old and new text are the same, so nothing changed." }
        var spots: [Int] = [], at = 0
        while at < n.length { let r = n.range(of: old, options: .literal, range: NSRange(location: at, length: n.length - at)); if r.location == NSNotFound { break }; spots.append(r.location); at = r.location + r.length }
        func line(_ p: Int, _ s: NSString) -> Int { s.substring(to: p).utf8.reduce(1) { $0 + ($1 == 10 ? 1 : 0) } }
        if spots.isEmpty { return "Nothing changed: that old text is not in \(u.lastPathComponent)." + near(old, t) }
        if spots.count > 1, !a.yes("all") { return "Nothing changed: that text is there \(spots.count) times, at lines \(spots.prefix(12).map { String(line($0, n)) }.joined(separator: ", ")). Give more of the lines around it, or all true to change every one." }
        guard await b.ronin.confirm("Change \(u.lastPathComponent)?", "\(u.path)\n\n− \(old)\n\n+ \(new)", serious: !kept.contains(u.path)) else { return Tools.no }
        b.ronin.step("Editing \(u.lastPathComponent)")
        let done = n.replacingOccurrences(of: old, with: new, options: .literal, range: NSRange(location: 0, length: n.length))
        do { let saved = try keep(u); try put(Data((win ? swap(done, "\n", "\r\n") : done).utf8), u)
            let l = split(done), first = line(spots[0], done as NSString), lo = max(1, first - 2), hi = min(l.count, first + new.components(separatedBy: "\n").count + 1, lo + 40)
            return "Changed \(spots.count == 1 ? "line \(first)" : "\(spots.count) places") of \(u.lastPathComponent).\(saved ? " The old version is in the Trash." : "") Lines \(lo) to \(hi) now:\n" + (lo <= hi ? l[(lo - 1)..<hi].map { String($0.prefix(300)) }.joined(separator: "\n") : "")
        } catch { return "Could not write it: \(error.localizedDescription)" }
    }
    /// The part of the file that looks most like what was asked for, so the next try fits.
    private static func near(_ old: String, _ t: String) -> String {
        let l = split(t); guard let want = split(old).map(\.trimmed).filter({ $0.count > 2 }).max(by: { $0.count < $1.count }) else { return " Read the file first." }
        func bits(_ s: String) -> Set<String> { Set(s.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { $0.count > 1 }) }
        let w = bits(want); var best = (0.0, 0)
        for (i, x) in l.enumerated().prefix(20_000) { let y = x.trimmed; if y.isEmpty { continue }; if y == want { best = (2, i); break }; let z = bits(String(y.prefix(400))), s = w.isEmpty ? 0 : Double(w.intersection(z).count) / Double(max(1, w.union(z).count)); if s > best.0 { best = (s, i) } }
        guard best.0 > 0.3 else { return " Read the file first." }; let lo = max(0, best.1 - 6), hi = min(l.count - 1, best.1 + 6)
        return (best.0 == 2 ? " The line is there, but the spaces or the lines around it are different." : " The nearest part") + " Lines \(lo + 1) to \(hi + 1) are:\n" + l[lo...hi].map { String($0.prefix(300)) }.joined(separator: "\n")
    }

    // MARK: searching
    static func search(_ a: Args, _ b: Brain) async -> String {
        guard let u = open(a.text("folder")) else { return Tools.locked }; guard Tools.exists(u) else { return "That folder isn't there." }
        let one = !Mac.isFolder(u), dir = one ? u.deletingLastPathComponent() : u, words = a.body("words"), glob = a.text("files")
        b.ronin.step(words.trimmed.isEmpty ? "Listing files in \(u.lastPathComponent)" : "Searching for \(words.prefix(40)) in \(u.lastPathComponent)"); b.sawPrivate = true; b.sawOutside = true
        var skip = ["node_modules", ".git", "*.app", "*.photoslibrary", "*.min.js", "*.map"]; if u.path == NSHomeDirectory() { skip += ["Library", "Pictures", "Music", "Movies"] }
        let common = ["--no-config", "--color", "never", "--null", "--max-filesize", "2M"] + (glob.isEmpty ? [] : ["--iglob", glob]) + skip.flatMap { ["-g", "!" + $0] }, place = one ? u.lastPathComponent : "."
        func go(_ more: [String]) async -> Ran { await run("/usr/bin/env", ["rg"] + common + more, cwd: dir, timeout: 30, cap: 400_000, clean: true) }
        func shown(_ p: String) -> String? { let p = p.hasPrefix("./") ? String(p.dropFirst(2)) : p; return Mac.hiddenFromModel(dir.path + "/" + p) ? nil : p }
        // Most Macs don't have rg. The Mac's own grep and find do the same, only slower.
        let off = skip.filter { !$0.contains("*") }
        func slow(_ more: [String]) async -> Ran { await run("/usr/bin/grep", ["-rnIH", "--null", "-m", "20"] + (words == words.lowercased() ? ["-i"] : []) + (glob.isEmpty ? [] : ["--include", glob]) + skip.flatMap { off.contains($0) ? ["--exclude-dir", $0] : ["--exclude", $0, "--exclude-dir", $0] } + ["--exclude-dir", ".?*"] + more + ["-e", words, place], cwd: dir, timeout: 30, cap: 400_000, clean: true) }
        if words.trimmed.isEmpty {
            var r = await go(["--files", "--sortr", "modified", place])
            if r.code == 127 { r = await run("/bin/sh", ["-c", "find \"$1\" \\( -name node_modules -o -name '.?*' -o -name '*.app' -o -name '*.photoslibrary' -o -path ./Library \\) -prune -o -type f -iname \"$2\" -print0 | xargs -0 ls -t 2>/dev/null | tr '\\n' '\\0'", "sh", place, glob.isEmpty ? "*" : glob], cwd: dir, timeout: 30, cap: 400_000, clean: true) }
            let l = r.out.components(separatedBy: "\0").filter { !$0.isEmpty }.compactMap(shown)
            return l.isEmpty ? "No files like that in \(u.path)." : "\(l.count)\(r.out.utf8.count >= 400_000 ? " or more" : "") files in \(u.path), newest first:\n" + l.prefix(300).joined(separator: "\n") + (l.count > 300 ? "\n[and \(l.count - 300) more]" : "")
        }
        let how = ["-n", "--no-heading", "-S", "--max-columns", "240", "--max-columns-preview", "-m", "20"]; var r = await go(how + ["-e", words, place]), plain = false
        if r.code == 2, r.err.contains("regex") { plain = true; r = await go(how + ["-F", "-e", words, place]) }
        if r.code == 127 { r = await slow(["-E"]); if r.code == 2, !r.err.contains("denied") { plain = true; r = await slow(["-F"]) } }
        var out = "", file = "", n = 0, files = 0, known: [String: String?] = [:]
        for x in r.out.components(separatedBy: "\n") {
            let x = x.count > 500 ? x.prefix(300) + " […]" : x, c = x.components(separatedBy: "\0"); guard c.count > 1 else { continue }; if known[c[0]] == nil { known[c[0]] = .some(shown(c[0])) }; guard let p = known[c[0]] ?? nil else { continue }
            if n >= 200 || out.count > 20_000 { out += "\n[There is more. Search a smaller folder or for something rarer.]"; break }
            if p != file { file = p; files += 1; out += "\n" + p }; n += 1; out += "\n  " + c.dropFirst().joined(separator: " ")
        }
        return n == 0 ? "Nothing found for \(words) in \(u.path)." + (r.timedOut ? " The search took too long and was stopped." : "") : "\(n) lines in \(files) files under \(dir.path)\(plain ? ", searched as plain text" : ""):" + out + (r.timedOut ? "\n[The search took too long and was stopped here.]" : "")
    }
}
