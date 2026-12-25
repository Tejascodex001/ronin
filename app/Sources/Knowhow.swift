import AppKit

/// Know-how that grows: when a job took failed routes before one worked, the next job of that kind, or in that app, starts with the one that worked.
/// The app writes these notes itself, from what it saw the tools do. No brain can write one, and there is no tool for it.
/// A learned note is put together only from the word lists below, key names, and names of buttons that the app itself was shipped with.
/// So nothing from a page, file or window, no path and nothing that was typed can end up in one. Only `teach` keeps free text: the user's own.
/// Notes ride along with a question or a tool result, never in the instructions: those must stay the same (see Brain.swift).
@MainActor enum Knowhow {
    /// Plain text files the user can read and delete. Nil switches it all off. The test mode uses the folder in RONIN_KNOWHOW, never this one.
    static var folder: URL? = Config.dir.appending(path: "knowhow")
    struct Note { var route: String, worked = 1, day = "", failed = 0, bad: [String] = [], lacks: [String] = [] }
    private static let most = 6

    // MARK: the only words a learned note can have
    /// Kinds of files, and how people say them. The kind of a job is made of these and the actions.
    private static let formats: [(String, String)] = [("docx", "docx?|word (?:file|doc|document)s?"), ("xlsx", "xlsx?|excel|spreadsheets?"), ("pptx", "pptx?|powerpoint"), ("pdf", "pdfs?"), ("csv", "csvs?"), ("json", "json"), ("md", "md|markdown"), ("html", "html?"), ("txt", "txt"), ("rtf", "rtf"), ("epub", "epub"),
        ("png", "png"), ("jpg", "jpe?gs?"), ("heic", "heic"), ("webp", "webp"), ("svg", "svg"), ("gif", "gifs?"), ("tiff", "tiff?"), ("icns", "icns"), ("mp4", "mp4"), ("mov", "mov"), ("mkv", "mkv"), ("mp3", "mp3"), ("wav", "wav"), ("m4a", "m4a"), ("sqlite", "sqlite3?"), ("zip", "zip")]
    private static let actions: [(String, String)] = [("merge", "merge|combine|join|put together"), ("split", "split"), ("resize", "resize|smaller|bigger|scale"), ("compress", "compress|shrink"), ("rotate", "rotate|turn around"), ("crop", "crop"), ("trim", "trim|cut out"), ("qr", "qr"), ("ocr", "ocr|scanned"), ("transcribe", "transcribe|transcript"), ("chart", "chart|graph|plot"), ("watermark", "watermark")]
    /// Programs that turn one kind of file into another. Nothing that sends, deletes, or controls an app.
    private static let programs: Set<String> = ["textutil", "sips", "cupsfilter", "qlmanage", "afconvert", "avconvert", "afinfo", "plutil", "sqlite3", "xmllint", "xsltproc", "zip", "unzip", "ditto", "iconutil", "tiffutil", "iconv", "swift", "python3", "say", "soffice", "libreoffice", "pandoc", "convert", "magick", "pdftotext", "pdftoppm", "pdfunite", "pdfseparate", "pdftk", "qpdf", "gs", "mutool", "cpdf", "ffmpeg", "ffprobe", "sox", "exiftool", "heif-convert", "cwebp", "dwebp", "tesseract", "timeout", "gtimeout", "gsed", "xlsx2csv", "in2csv", "csvsql", "wkhtmltopdf", "weasyprint", "typst", "pdflatex", "xelatex", "lualatex", "tectonic", "jq", "yq", "7z", "7zz", "unrar", "duckdb", "qrencode", "zbarimg", "gnuplot", "optipng", "pngquant", "jpegoptim", "gifsicle", "inkscape", "rsvg-convert", "unoconv", "antiword", "docx2txt", "ebook-convert", "whisper", "whisper-cli"]
    /// Python packages everybody knows: the name in a script, and the name to install.
    private static let packages: [String: String] = ["openpyxl": "openpyxl", "docx": "python-docx", "pptx": "python-pptx", "pandas": "pandas", "numpy": "numpy", "PIL": "pillow", "fitz": "pymupdf", "pymupdf": "pymupdf", "pypdf": "pypdf", "PyPDF2": "pypdf2", "pikepdf": "pikepdf", "pdfplumber": "pdfplumber", "reportlab": "reportlab", "fpdf": "fpdf2", "matplotlib": "matplotlib", "bs4": "beautifulsoup4", "lxml": "lxml", "yaml": "pyyaml", "markdown": "markdown", "xlrd": "xlrd", "xlsxwriter": "xlsxwriter", "qrcode": "qrcode", "segno": "segno", "cv2": "opencv-python-headless", "docx2pdf": "docx2pdf", "pytesseract": "pytesseract", "pillow_heif": "pillow-heif", "cairosvg": "cairosvg", "Quartz": "pyobjc-framework-quartz", "polars": "polars"]
    private static let builtin: Set<String> = ["zipfile", "xml", "csv", "sqlite3", "wave", "plistlib"]   // what Python itself has and is worth naming
    private static let options: Set<String> = ["--convert-to", "--pdf-engine", "--headless", "text/plain", "text/html", "application/pdf", "format"]
    private static let joiner = "/System/Library/Automator/Combine PDF Pages.action/Contents/MacOS/join"
    /// One place for Python packages that the Mac itself doesn't have, so they are installed once and never into the user's folders.
    private static let venv = "~/Library/Caches/Ronin/python"
    private static func installed(_ module: String) -> Bool { let d = (venv as NSString).expandingTildeInPath + "/lib"; return ((try? FileManager.default.contentsOfDirectory(atPath: d)) ?? []).contains { FileManager.default.fileExists(atPath: "\(d)/\($0)/site-packages/\(module)") } }
    /// Know-how he starts with: only what tests showed to save steps.
    private static let shipped: [String: Note] = ["pdf merge": Note(route: "\"\(joiner)\" -o FILE.pdf FILE.pdf FILE.pdf", worked: 0)]

    // MARK: one job
    private struct Try { var words: Set<String>, ok: Bool, route = "", files: [URL] = [], made: [URL] = [], installs: Set<String> = [] }
    private struct Move { var app: String, bundle: URL?, parts: [Part], front: Bool, ok: Bool }
    /// One thing done in a window. `label` is nil when it needs no name.
    private struct Part { var what: String, label: String? }
    private static var kind: Set<String> = [], named = false, tries: [Try] = [], moves: [Move] = [], lacked: Set<String> = [], bad: [String] = [], shown: Set<String> = [], places: [URL] = [], saving: Task<Void, Never>?
    /// The last thing the user asked, for "learn this".
    private static var asked = ""

    /// A new question. Gives back what to send with it: a how-to the user taught, or what worked for this kind of job.
    static func begin(_ text: String) -> String {
        asked = text; kind = tags(text); named = formats.contains { kind.contains($0.0) }; tries = []; moves = []; lacked = []; bad = []; shown = []; places = []
        let l = [taught(text), hint()].filter { !$0.isEmpty }; return l.isEmpty ? "" : "\n" + l.joined(separator: "\n")
    }
    private static func tags(_ t: String) -> Set<String> { Set((formats + actions).filter { t.groups("(?<![a-z])(?:\($0.1))(?![a-z])") != nil }.map(\.0)) }
    private static func file(_ k: Set<String>) -> String { (formats + actions).map(\.0).filter(k.contains).joined(separator: " ") }
    /// What is known for jobs like this one. The closest kind first; an action such as merging must be the same.
    private static func hint() -> String {
        guard let folder, !kind.isEmpty else { return "" }; let acts = Set(actions.map(\.0))
        let l = Set(((try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? []).filter { $0.hasSuffix(".txt") }.map { String($0.dropLast(4)) } + shipped.keys)
        let fit = l.filter { n in let k = Set(n.components(separatedBy: " ")); return !shown.contains(n) && file(k) == n && k.isSubset(of: kind) && k.intersection(acts) == kind.intersection(acts) }.sorted { ($0.count, $0) > ($1.count, $1) }
        return fit.prefix(2).compactMap { n in shown.insert(n); return say(load(n), n.contains("pdf")) }.joined(separator: "\n")
    }
    private static func say(_ all: [Note], _ pdf: Bool) -> String? {
        guard let n = all.first else { return nil }; var steps = n.route.components(separatedBy: ", then "), ready = ""
        if steps.count > 2, steps[1].contains("/bin/pip install "), words(n.route).filter({ packages[$0] != nil && !here($0) }).allSatisfy(installed) { steps.removeFirst(2); ready = " Its packages are already installed there." }
        let lacks = Set(all.flatMap(\.lacks)).filter { !here($0) }.sorted(), wrong = n.bad.prefix(4)
        return "(The app's own record of earlier jobs like this on this Mac. Start with the way that worked: \(steps.joined(separator: ", then ")).\(ready)" + (n.failed > 0 ? " Last time it failed, so be ready to take another." : "") + (wrong.isEmpty ? "" : " Did not work: \(wrong.joined(separator: "; ")).") + (lacks.isEmpty ? "" : " Not on this Mac, so don't look for them: \(lacks.prefix(10).joined(separator: ", ")).") + (pdf ? " read_file shows what a PDF says." : "") + ")"
    }

    /// For an app it only says what to do instead when something changes nothing, so it never puts an action in the brain's head that the user did not ask for.
    private static func tip(_ all: [Note]) -> String? {
        let l = all.filter { !$0.bad.isEmpty }.prefix(3).map { "when \($0.bad.joined(separator: " or ")) changes nothing here, \($0.route) does." }
        return l.isEmpty ? nil : "(The app's own record of earlier jobs in this app, only for when you need the same thing: " + l.joined(separator: " Also: ") + ")"
    }

    /// Called after every tool. Keeps what is worth knowing, and puts a note above the answer when this app or kind of job has one.
    static func saw(_ name: String, _ a: Args, _ r: String, _ was: Screen.Seen?, since: Date) -> String {
        guard folder != nil else { return r }
        switch name {
        case "run_command": command(a, r, since); if !named, let l = tries.last?.files { kind.formUnion(tags(l.map { "." + $0.pathExtension }.joined(separator: " "))); let h = hint(); if !h.isEmpty { return h + "\n" + r } }
        case "read_file": if r.groups("^(All|Lines|Pages) ") != nil { tries.append(Try(words: ["read_file"], ok: true, route: "read_file", files: [Mac.path(a.text("path"))].filter(known))) }
        case "look_at_screen": if let s = Screen.seen, r.contains("App: "), shown.insert(app(s.id)).inserted, let h = tip(load(app(s.id))) { return h + "\n" + r }
        case "click", "type_text", "press_key", "do_steps": if let s = was { act(name, a, r, s) }
        default: break
        }
        return r
    }
    /// The job is finished, and was not cut off: now it is clear what worked. Written down apart, so nobody waits for it.
    static func end() {
        guard folder != nil else { return }; finish(); let l = moves; moves = []; guard !l.isEmpty else { return }; let last = saving
        saving = Task { await last?.value; await windows(l) }
    }
    static func saved() async { await saving?.value }

    // MARK: commands and files
    private static func known(_ u: URL) -> Bool { !tags("." + u.pathExtension).isEmpty }
    /// Whether a program or Python package is on this Mac.
    private static func here(_ w: String) -> Bool {
        let m = FileManager.default; if programs.contains(w), searchPath.split(separator: ":").contains(where: { m.isExecutableFile(atPath: "\($0)/\(w)") }) { return true }
        guard packages[w] != nil else { return false }; let own = ProcessInfo.processInfo.environment["PYTHONUSERBASE"]
        func inside(_ d: String, _ end: String) -> [String] { ((try? m.contentsOfDirectory(atPath: d)) ?? []).map { "\(d)/\($0)/\(end)" } }
        let sites = inside("/opt/homebrew/lib", "site-packages") + inside("/usr/local/lib", "site-packages") + (own.map { ["\($0)/lib/python/site-packages"] } ?? inside(NSHomeDirectory() + "/Library/Python", "lib/python/site-packages"))
        return sites.contains { m.fileExists(atPath: "\($0)/\(w)") || m.fileExists(atPath: "\($0)/\(w).py") }
    }
    private static func command(_ a: Args, _ r: String, _ since: Date) {
        // Anything else was refused, blocked or never started.
        guard let code = r.groups("^Exit code (-?\\d+)")?[1] else { return }
        let text = a.body("command"), bare = text.replacing(regex: "<<-?\\s*['\"]?(\\w+)['\"]?[^\\n]*\\n[\\s\\S]*?\\n\\s*\\1(?=\\n|$)", with: " ")
        var parts = split(bare), scripts = text
        for p in parts where p.first == "cd" { if let d = p.dropFirst().first { places.append(place(d, Commands.folder(a.text("folder")))) } }
        if let d = Commands.folder(a.text("folder")), !a.text("folder").isEmpty { places.append(d) }
        let files = found(text, parts.flatMap { $0 })
        // A script that was written before and is run now: what it uses counts too.
        for w in parts.joined() where w.hasSuffix(".py") { let u = [place(w, nil)] + places.map { $0.appending(path: (w as NSString).lastPathComponent) }; if let t = u.lazy.compactMap({ try? String(contentsOf: $0, encoding: .utf8) }).first { scripts += "\n" + t.prefix(100_000) } }
        let made = (files + found(scripts)).reduce(into: [URL]()) { if !$0.contains($1) { $0.append($1) } }.filter { u in
            guard let v = try? FileManager.default.attributesOfItem(atPath: u.path), let d = v[.modificationDate] as? Date, (v[.size] as? Int ?? 0) > 0 else { return false }
            // Some converters put anything in a file called .pdf.
            return d >= since && (u.pathExtension.lowercased() != "pdf" || (try? FileHandle(forReadingFrom: u).read(upToCount: 5)).map { $0 == Data("%PDF-".utf8) } == true) }
        parts = parts.map { p in Array(p.drop { ["do", "then", "else", "{", "!", "time", "exec", "env"].contains($0) || $0.groups("^\\w+=") != nil }) }
        var words: Set<String> = [], steps: [String] = [], installs: Set<String> = [], looked: Set<String> = []
        let uses = modules(scripts)
        for p in parts {
            guard let first = p.first else { continue }; var prog = (first as NSString).lastPathComponent, args = Array(p.dropFirst())
            if prog.groups("^python[\\d.]*$") != nil { prog = "python3" }; if prog.groups("^pip[\\d.]*$") != nil { prog = "pip" }
            if prog == "python3", args.first == "-m", args.count > 1 { if args[1] == "pip" { prog = "pip"; args = Array(args.dropFirst(2)) } else { continue } }
            if ["which", "command", "type", "whence"].contains(prog) { looked.formUnion(args.filter(programs.contains)); continue }
            if prog == "pip" { if args.first == "install" { for (i, n) in packages where args.contains(where: { $0.lowercased() == n || $0 == i }) { installs.insert(i) } }; continue }
            if first == joiner { steps.append("\"\(joiner)\" " + shape(args)); words.insert(joiner); continue }
            guard programs.contains(prog) else { continue }; words.insert(prog)
            if prog == "python3" { let l = (uses.intersection(builtin).sorted() + uses.filter { packages[$0] != nil }.sorted()); steps.append("python3" + (l.isEmpty ? "" : " with " + l.joined(separator: ", "))) } else if here(prog) { steps.append((prog + " " + shape(args)).trimmed) }
        }
        let need = uses.filter { packages[$0] != nil }; words.formUnion(need)
        let gone = (words.union(looked)).filter { $0 != joiner && !here($0) }; lacked.formUnion(gone)
        let clean = r.groups("Traceback \\(most recent|No module named|No filter to convert|externally-managed") == nil && r.groups("\\bexit[ =:]+[1-9]") == nil, none = r.groups("command not found") != nil
        // A missing program that was only meant to check the new file doesn't make the file a failure.
        let ok = clean && (code == "0" && !none || none && !gone.isEmpty && !made.isEmpty)
        if !ok, !installs.isEmpty, r.groups("externally-managed|break-system-packages") != nil { note(bad: "pip install outside a venv") }
        // A script with a mistake in it is no wrong way; a converter that refuses is.
        if !ok, gone.isEmpty, r.groups("No such file|does ?n.t exist|not found") == nil, let s = steps.last(where: { !$0.hasPrefix("python3") }) { note(bad: s) }
        tries.append(Try(words: words, ok: ok, route: ok ? steps.reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }.joined(separator: ", then ") : "", files: files, made: ok ? made : [], installs: ok ? installs : []))
    }
    private static func note(bad s: String) { if !bad.contains(s) { bad.append(s) } }
    private static func place(_ s: String, _ base: URL?) -> URL {
        let p = s.replacingOccurrences(of: "$HOME", with: NSHomeDirectory()).replacingOccurrences(of: "${HOME}", with: NSHomeDirectory()); return p.hasPrefix("/") || p.hasPrefix("~") ? URL(filePath: (p as NSString).expandingTildeInPath) : (base ?? URL(filePath: NSHomeDirectory())).appending(path: p)
    }
    /// The files of a known kind that a command names and that are really there. Only for looking at their kind and whether they changed.
    private static func found(_ t: String, _ words: [String] = []) -> [URL] {
        var out: [URL] = []; let m = FileManager.default
        for w in all("[\"']([^\"'\\n]{1,300}\\.\\w{2,6})[\"']", t) + words {
            guard w.count < 400, known(URL(filePath: w)) else { continue }; let n = (w as NSString).lastPathComponent, full = place(w, nil)
            if w.hasPrefix("/") || w.hasPrefix("~") || w.hasPrefix("$HOME"), m.fileExists(atPath: full.path) { places.append(full.deletingLastPathComponent()); out.append(full) }
            else if let u = places.reversed().lazy.map({ $0.appending(path: n) }).first(where: { m.fileExists(atPath: $0.path) }) { out.append(u) }
            if out.count > 40 { break }
        }
        if places.count > 20 { places = Array(places.suffix(20)) }
        return out.reduce(into: []) { if !$0.contains($1) { $0.append($1) } }
    }
    private static func all(_ p: String, _ t: String) -> [String] {
        guard let r = try? NSRegularExpression(pattern: p, options: .caseInsensitive) else { return [] }; let t = String(t.prefix(60_000))
        return r.matches(in: t, range: NSRange(t.startIndex..., in: t)).prefix(200).compactMap { Range($0.range(at: 1), in: t).map { String(t[$0]) } }
    }
    private static func modules(_ t: String) -> Set<String> {
        Set((all("(?:^|[;\"'\\n])[ \\t]*import[ \\t]+([\\w., \\t]+)", t).flatMap { $0.components(separatedBy: ",") } + all("(?:^|[;\"'\\n])[ \\t]*from[ \\t]+([\\w.]+)[ \\t]+import", t)).map { String($0.trimmed.prefix { $0.isLetter || $0.isNumber || $0 == "_" }) }.filter { packages[$0] != nil || builtin.contains($0) })
    }
    /// The arguments without anything of the user's: options of one word, kinds of files, N for a number and FILE for every name. An option whose value is left out goes too.
    private static func shape(_ l: [String]) -> String {
        func kept(_ w: String) -> String? {
            if options.contains(w) || formats.contains(where: { $0.0 == w }) { return w }; if w.groups("^\\d{1,5}$") != nil { return "N" }
            let half = w.components(separatedBy: "="); if half.count == 2, options.contains(half[0]), programs.contains(half[1]) { return w }
            return w.contains(".") ? tags("." + (w as NSString).pathExtension).first.map { "FILE." + $0 } : nil
        }
        func option(_ w: String) -> Bool { w.groups("^--?[a-z][a-z0-9]{0,11}$") != nil }
        var out: [String] = []
        for (i, w) in l.enumerated() where out.count < 14 {
            let next = i + 1 < l.count ? l[i + 1] : nil
            if w == "2>" || i > 0 && l[i - 1] == "2>" { continue }   // where its complaints went
            if w == ">" { if let next, known(URL(filePath: next)) { out.append(w) } } else if let k = kept(w) { out.append(k) } else if option(w), next.map({ kept($0) != nil || option($0) || $0.hasSuffix(">") }) ?? true { out.append(w) }
        }
        return out.joined(separator: " ")
    }
    /// Cuts a command line into its single commands and their words.
    private static func split(_ t: String) -> [[String]] {
        var out: [[String]] = [[]], w = "", open = false, quote: Character?, skip = false
        func word() { if open { out[out.count - 1].append(w) }; w = ""; open = false }
        for c in t.prefix(20_000) {
            if skip { w.append(c); open = true; skip = false; continue }
            if let q = quote { if c == q { quote = nil } else if c == "\\", q == "\"" { skip = true } else { w.append(c) }; continue }
            switch c {
            case "'", "\"": quote = c; open = true
            case "\\": skip = true
            case " ", "\t": word()
            case "\n", ";", "|", "&", "(", ")", "`": word(); if out.last?.isEmpty == false { out.append([]) }
            case ">": if w == "2" { w = "2>"; word() } else { word(); out[out.count - 1].append(">") }
            case "<": word()
            default: w.append(c); open = true
            }
        }
        word(); return out.filter { !$0.isEmpty }
    }

    /// What worked in the end: the command that made the file that was asked for, or else the last one that read it. Commands that prepared it come first.
    private static func finish() {
        guard !tries.isEmpty else { return }
        let want = kind.intersection(formats.map(\.0)), usable = tries.indices.filter { tries[$0].ok && !tries[$0].route.isEmpty }
        let maker = usable.last { i in tries[i].made.contains { want.isEmpty || !tags("." + $0.pathExtension).isDisjoint(with: want) } }
        let wrong = tries.lastIndex { !$0.ok } ?? -1
        // A job that should have made a file and didn't teaches nothing.
        let best = maker ?? (want.count < 2 && kind == want ? usable.last { $0 > wrong && !tries[$0].files.isEmpty } : nil)
        if kind.isEmpty, let best { kind = tags((tries[best].files + tries[best].made).map { "." + $0.pathExtension }.joined(separator: " ")) }
        let name = file(kind); guard !name.isEmpty else { return }; var notes = load(name), route = "", used: Set<String> = []
        if let best {
            var steps = tries[best].route.components(separatedBy: ", then "), need = tries[best].files.filter { !tries[best].made.contains($0) }; used = tries[best].words
            for i in (0..<best).reversed() where tries[i].ok && !tries[i].route.isEmpty && steps.count < 5 && tries[i].made.contains(where: need.contains) { if !steps.contains(tries[i].route) { steps.insert(tries[i].route, at: 0); used.formUnion(tries[i].words) }; need += tries[i].files }
            let got = tries.prefix(best + 1).reduce(into: Set<String>()) { $0.formUnion($1.installs) }, away = used.filter { packages[$0] != nil && !here($0) }
            if !away.isEmpty { steps = ["python3 -m venv \(venv)", "\(venv)/bin/pip install \(away.compactMap { packages[$0] }.sorted().joined(separator: " "))"] + steps.map { $0.hasPrefix("python3") ? "\(venv)/bin/" + $0 : $0 } }
            // Nothing to tell when it was only some script, or when it is not clear where a package came from.
            if steps != ["python3"], away.allSatisfy({ got.contains($0) || installed($0) }) { route = steps.joined(separator: ", then ") }
        }
        // A noted way that was tried and never worked in this job loses its place, and what did work comes instead.
        var fell = false
        for i in notes.indices.reversed() where !words(notes[i].route).isSubset(of: used) {
            let w = words(notes[i].route), l = tries.filter { w.isSubset(of: $0.words) }; if !w.isEmpty, !l.isEmpty, !l.contains(where: \.ok) { drop(&notes, i); fell = true }
        }
        let gone = lacked.filter { !here($0) && !used.contains($0) }.sorted()
        if !route.isEmpty {
            if let i = notes.firstIndex(where: { words($0.route) == words(route) }) { var n = notes.remove(at: i); n.worked += 1; n.failed = 0; n.day = today; n.bad = Array((bad + n.bad.filter { !bad.contains($0) }).prefix(4)); n.lacks = Array(Set(n.lacks + gone)).filter { !here($0) }.sorted(); notes.insert(n, at: 0) }
            else if fell || !lacked.isEmpty || bad.count > 1 { notes.insert(Note(route: route, day: today, bad: Array(bad.prefix(4)), lacks: gone), at: 0) }
        }
        save(name, notes)
    }
    /// The words that make one way different from another.
    private static func words(_ route: String) -> Set<String> {
        let l = Set(route.replacingOccurrences(of: joiner, with: "").components(separatedBy: CharacterSet(charactersIn: " ,/\""))), p = l.filter { programs.contains($0) || packages[$0] != nil || $0 == "read_file" }; return route.contains(joiner) ? p.union([joiner]) : p
    }
    /// First it goes behind the others; the second time in a row it goes away.
    private static func drop(_ l: inout [Note], _ i: Int) { var n = l.remove(at: i); n.failed += 1; if n.failed < 2 { l.append(n) } }

    // MARK: apps
    private static func app(_ id: String) -> String { "app " + id.replacing(regex: "[^\\w.-]", with: "").prefix(80) }
    private static let roles = ["AXButton": "button", "AXMenuItem": "menu item", "AXMenuBarItem": "menu", "AXPopUpButton": "menu button", "AXMenuButton": "menu button", "AXCheckBox": "checkbox", "AXRadioButton": "option", "AXTextField": "text box", "AXTextArea": "text box", "AXSearchField": "text box", "AXComboBox": "text box"]
    /// One action in a window, told by Ronin's own first words in the answer. What was typed is never looked at.
    private static func act(_ name: String, _ a: Args, _ r: String, _ s: Screen.Seen) {
        let own = r.components(separatedBy: "\nApp: ")[0], fail = own.groups("same as before|did NOT arrive|didn.t go into that box|another window is on top|no text box has the cursor") != nil
        // A no from the user, a password, a wrong number or a window that moved says nothing about the way.
        if own.groups("user said no|Stopped|password|There is n|is not a text box|window changed|look_at_screen|off limits|I may read|Missing|don.t know the key|now reads") != nil { return }
        guard fail || own.groups("^(Clicked|Pressed|Typed it|The cursor is in|Selected|\\d+ of \\d+ steps done)") != nil else { return }
        let l = name == "do_steps" ? a.list("steps") : [a]; guard !l.isEmpty, l.count <= 6 else { return }
        if name == "do_steps" { guard let g = own.groups("^(\\d+) of (\\d+)"), g[1] == g[2] else { return } }
        let parts = l.map { part(name == "do_steps" ? $0.text("do").lowercased() : name, $0, s) }; guard !parts.contains(where: { $0 == nil }) else { return }
        moves.append(Move(app: s.id, bundle: NSWorkspace.shared.urlForApplication(withBundleIdentifier: s.id), parts: parts.compactMap { $0 }, front: a.yes("front"), ok: !fail))
    }
    private static func part(_ what: String, _ a: Args, _ s: Screen.Seen) -> Part? {
        if what.hasPrefix("press") {
            let short = ["command": "cmd", "control": "ctrl", "option": "alt", "opt": "alt", "enter": "return", "esc": "escape", "backspace": "delete"], k = (a.text("keys").isEmpty ? a.text("key") : a.text("keys")).lowercased().replacingOccurrences(of: " ", with: "").components(separatedBy: "+").map { short[$0] ?? $0 }.joined(separator: "+")
            return k.groups("^(?:(?:cmd|ctrl|alt|shift)\\+){0,4}(?:[a-z0-9\\[\\],=-]|return|escape|tab|space|delete|up|down|left|right|pageup|pagedown|home|end)$") == nil ? nil : Part(what: "press " + k, label: nil)
        }
        guard what == "click" || what.hasPrefix("type") else { return nil }; let q = a.text("name").lowercased()
        let i = a.int("number").flatMap { $0 > 0 && $0 <= s.items.count ? s.items[$0 - 1] : nil } ?? s.items.first { !q.isEmpty && $0.label.lowercased().trimmed == q }
        guard let i, let role = roles[i.role], !i.secure else { return Part(what: what == "click" ? "click" : "type", label: "") }
        return Part(what: what == "click" ? (a.yes("double") ? "double click " : a.yes("right") ? "right click " : "click ") + role : "type in " + role, label: i.label)
    }
    /// After several ways that changed nothing, the first that did. One is enough when only `front` made the difference.
    private static func windows(_ l: [Move]) async {
        for id in Set(l.map(\.app)) {
            let mine = l.filter { $0.app == id }, labels = Set(mine.flatMap { $0.parts.compactMap(\.label) }.filter { !$0.isEmpty }), at = mine.first?.bundle
            let own = labels.isEmpty ? [] : await Task.detached(priority: .utility) { shippedWith(at, labels) }.value
            func tell(_ m: Move) -> String? {
                let p = m.parts.map { p in p.label == nil ? p.what : own.contains(p.label!) ? "\(p.what) \"\(p.label!)\"" : nil }; return p.contains { $0 == nil } ? nil : p.compactMap { $0 }.joined(separator: ", then ") + (m.front ? " with front true" : "")
            }
            var notes = load(app(id)), failed: [Move] = []; let old = notes.map(\.route)
            for m in mine {
                let t = tell(m)
                if let t, let i = notes.firstIndex(where: { $0.route == t }) { if m.ok { var n = notes.remove(at: i); n.worked += old.contains(t) ? 1 : 0; n.failed = 0; n.day = today; notes.insert(n, at: 0) } else { drop(&notes, i) } }
                guard m.ok else { if !failed.contains(where: { same($0, m) && $0.front == m.front }) { failed.append(m) }; continue }
                let forward = m.front && failed.contains { same($0, m) && !$0.front }
                if let t, forward || failed.count > 1 && !m.parts.allSatisfy({ $0.what.hasPrefix("type") }) && !m.parts.contains(where: final), failed.contains(where: { tell($0) != nil }), !failed.contains(where: { same($0, m) && $0.front == m.front }) {
                    let wrong = failed.compactMap(tell); if let i = notes.firstIndex(where: { $0.route == t }) { notes[i].bad = Array((wrong + notes[i].bad.filter { !wrong.contains($0) }).prefix(4)) } else { notes.insert(Note(route: t, day: today, bad: Array(wrong.prefix(4))), at: 0) }
                }
                failed = []
            }
            save(app(id), notes)
        }
    }
    /// Sending, deleting, closing and the like is never suggested in place of something else.
    private static func final(_ p: Part) -> Bool { p.label.map(Screen.serious) == true || p.what.groups("^press (.*delete|cmd\\+(q|w|shift\\+d|shift\\+w|alt\\+w)|.*cmd.*shift.*q)$") != nil }
    private static func same(_ a: Move, _ b: Move) -> Bool { a.parts.count == b.parts.count && zip(a.parts, b.parts).allSatisfy { $0.what == $1.what && $0.label == $1.label } }
    /// Words every Mac app gets from macOS itself.
    nonisolated private static let common: Set<String> = ["File", "Edit", "View", "Window", "Help", "Format", "Go", "New", "Open…", "Close", "Save", "Save…", "Cancel", "Done", "OK", "Undo", "Redo", "Copy", "Paste", "Find", "Find…", "Search", "Select All", "Back", "Forward", "Close window", "Minimise window", "Zoom window", "Full screen"]
    /// The labels that are written in the app's own files. The name of a chat, a file or a page title is not, nor is anything on a web page.
    nonisolated private static func shippedWith(_ bundle: URL?, _ labels: Set<String>) -> Set<String> {
        var left = labels.filter { $0.groups("^[A-Z][\\p{L} &/-]{1,30}…?$") != nil && $0.split(separator: " ").count <= 4 }, out = left.intersection(common); left.subtract(out)
        guard let bundle, !left.isEmpty, let e = FileManager.default.enumerator(at: bundle.appending(path: "Contents/Resources"), includingPropertiesForKeys: [.fileSizeKey]) else { return out }
        let here = ["Base", "en", Locale.current.language.languageCode?.identifier ?? "en"].map { $0 + ".lproj" }; var room = 60_000_000
        for case let u as URL in e {
            if u.pathExtension == "lproj", !here.contains(u.lastPathComponent) { e.skipDescendants(); continue }
            guard ["strings", "loctable", "nib"].contains(u.pathExtension), let n = (try? u.resourceValues(forKeys: [.fileSizeKey]))?.fileSize, n < 4_000_000, room > n, let d = try? Data(contentsOf: u) else { continue }; room -= n
            for w in left where [String.Encoding.utf8, .utf16LittleEndian, .utf16BigEndian].contains(where: { alone(w, $0, d) }) { out.insert(w); left.remove(w) }
            if left.isEmpty { break }
        }
        return out
    }
    /// Whether the word is there by itself, not as a part of a longer one or of a sentence.
    nonisolated private static func alone(_ w: String, _ c: String.Encoding, _ d: Data) -> Bool {
        guard let k = w.data(using: c), !k.isEmpty else { return false }; let step = c == .utf8 ? 1 : 2; var from = d.startIndex
        func letter(_ i: Int) -> Bool { guard i >= d.startIndex, i < d.endIndex else { return false }; let b = d[i]; return b == 32 || b == 45 || b == 39 || (48...57).contains(b) || (65...90).contains(b) || (97...122).contains(b) }
        while let r = d.range(of: k, in: from..<d.endIndex) { let off = c == .utf16BigEndian ? 1 : 0; if !letter(r.upperBound + off), !letter(r.lowerBound - step + off) || c == .utf8 && r.lowerBound > d.startIndex && Int(d[r.lowerBound - 1]) == k.count { return true }; from = r.lowerBound + 1 }
        return false
    }

    // MARK: the files
    private static var today: String { let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd"; return f.string(from: Date()) }
    private static func load(_ name: String) -> [Note] {
        guard let folder else { return [] }; guard let t = try? String(contentsOf: folder.appending(path: name + ".txt"), encoding: .utf8) else { return shipped[name].map { [$0] } ?? [] }
        return t.components(separatedBy: "\n").compactMap { l in
            guard let g = l.groups("^- (.{3,400}?) \\| worked (\\d+)x(?:, last (\\S+))?(?: \\| failed (\\d+)x since)?(?: \\| did not work: (.*?))?(?: \\| not on this Mac: (.*))?$") else { return nil }
            func list(_ s: String, _ by: String) -> [String] { s.isEmpty ? [] : s.components(separatedBy: by) }
            return Note(route: g[1], worked: Int(g[2]) ?? 1, day: g[3], failed: Int(g[4]) ?? 0, bad: list(g[5], "; "), lacks: list(g[6], ", "))
        }
    }
    private static func save(_ name: String, _ notes: [Note]) {
        guard let folder else { return }; let u = folder.appending(path: name + ".txt"), old = try? String(contentsOf: u, encoding: .utf8); if notes.isEmpty, old == nil { return }
        let t = "# What worked in earlier jobs: \(name). Ronin writes this himself. Delete a line or this file and he forgets it.\n" + notes.prefix(most).map { "- \($0.route) | worked \($0.worked)x" + ($0.day.isEmpty ? "" : ", last \($0.day)") + ($0.failed > 0 ? " | failed \($0.failed)x since" : "") + ($0.bad.isEmpty ? "" : " | did not work: " + $0.bad.joined(separator: "; ")) + ($0.lacks.isEmpty ? "" : " | not on this Mac: " + $0.lacks.joined(separator: ", ")) }.joined(separator: "\n") + "\n"
        if t != old, old != nil || notes.contains(where: { $0.worked > 0 || $0.failed > 0 }) { write(t, u) }
    }
    @discardableResult private static func write(_ t: String, _ u: URL) -> Bool {
        let m = FileManager.default; try? m.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true); guard (try? Data(t.utf8).write(to: u, options: .atomic)) != nil else { return false }
        try? m.setAttributes([.posixPermissions: 0o600], ofItemAtPath: u.path); return true
    }

    // MARK: what the user teaches
    /// "Remember how to do the weekly report: …", or "learn this" right after explaining something. Nil when it is something else.
    static func teach(_ text: String) -> String? {
        let t = text.trimmed.replacing(regex: "^(?:(?:hey|ok|okay|ronin|please|now)[,.]* +)+", with: ""); var name = "", how = ""
        let start = "^(?:(?:please )?(?:remember|learn|save) (?:this: ?)?)how (?:to|i|you|we) (?:can )?", rest = "\\s*(?::|;|\\. | [-–—] |, first |\\n)\\s*"
        if let g = t.groups(start + "([\\s\\S]{2,80}?)" + rest + "([\\s\\S]{3,})$") { name = g[1]; how = g[2] }
        else if t.groups(start + ".{2,80}$") != nil { return "Tell me the steps too: say remember how to, the name, and then the steps." }
        else if let g = t.groups("^(?:learn|remember) this(?: as ([^:]{2,60}))?[.!]?$") { how = asked; name = g[1].isEmpty ? how.split(separator: " ").prefix(8).joined(separator: " ") : g[1]; if how.isEmpty { return "Tell me how it goes first, and then say learn this." } }
        else if let g = t.groups("^learn this(?: as ([^:]{2,60}))?\\s*[:,]\\s*([\\s\\S]{3,})$") { how = g[2]; name = g[1].isEmpty ? how.split(separator: " ").prefix(8).joined(separator: " ") : g[1] }
        else { return nil }
        guard folder != nil else { return "I can't keep how-tos right now." }
        if (name + " " + how).groups("\\b(?:pass(?:word|code|wd)|pin|secret|token|api key)\\b\\s*(?:is|=|:)\\s*\\S") != nil { return "That has a password or key in it, and I don't keep those. Say it again without it." }
        let n = name.replacing(regex: "[^\\p{L}\\p{N} -]", with: "").replacing(regex: "\\s+", with: " ").trimmed.prefix(60); guard n.count > 1, how.count <= 1500 else { return n.count > 1 ? "That is too long to keep. Give me a shorter version." : "I need a name for it." }
        return write("# How to \(n), in your own words. Delete this file and Ronin forgets it.\n\(how.trimmed)\n", folder!.appending(path: "how to \(n.lowercased()).txt")) ? "Learned: how to \(n). Just ask me for it." : "I couldn't save that."
    }
    /// The how-to whose name is in the question.
    private static func taught(_ text: String) -> String {
        guard let folder, let l = try? FileManager.default.contentsOfDirectory(atPath: folder.path) else { return "" }
        func key(_ s: String) -> Set<String> { Set(s.lowercased().components(separatedBy: CharacterSet.alphanumerics.inverted).filter { $0.count > 1 && !["do", "my", "the", "to", "an", "of", "for", "in", "on", "it", "make", "create", "write", "get", "and", "our", "with", "how", "txt"].contains($0) }.map { $0.count > 4 && $0.hasSuffix("s") ? String($0.dropLast()) : $0 }) }
        let q = key(text); var fit: (file: String, size: Int)?
        for n in l where n.hasPrefix("how to ") && n.hasSuffix(".txt") { let k = key(n); if !k.isEmpty, k.intersection(q).count * 4 >= k.count * 3, k.count > fit?.size ?? 0 { fit = (n, k.count) } }
        guard let f = fit?.file, let t = try? String(contentsOf: folder.appending(path: f), encoding: .utf8) else { return "" }
        return "(The user taught you \(f.dropLast(4)), in their own words. Do it this way: \(t.components(separatedBy: "\n").dropFirst().joined(separator: "\n").trimmed.prefix(1500)))"
    }

    #if RONIN_TEST
    /// Test mode: an action in a window that is only made up, so app notes can be tried without touching an app.
    static func pretend(_ json: String) -> String {
        guard let a = Args(json) else { return "not JSON" }; var s = Screen.Seen(); s.id = a.text("app"); s.app = s.id; s.items = a.list("items").map { Screen.Item(el: AXUIElementCreateSystemWide(), role: $0.text("role"), label: $0.text("label")) }
        if a.text("tool") == "look_at_screen" { Screen.seen = s; defer { Screen.seen = nil }; return saw("look_at_screen", a, "App: test", nil, since: Date()) }
        return saw(a.text("tool"), a.list("args").first ?? a, a.text("result"), s, since: Date())
    }
    #endif
}
