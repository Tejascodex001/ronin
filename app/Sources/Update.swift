import AppKit
import Security
import SwiftUI

/// New versions, from Ronin's page on GitHub. He looks once a day and only tells you; nothing is fetched or changed before you click.
/// What comes must be signed with the same key as the Ronin that is running, so not even somebody who got into the GitHub page can slip in another program.
@MainActor final class Update: ObservableObject {
    static let shared = Update()
    struct New: Equatable, Sendable { var version = "", file = URL(filePath: "/"), page = URL(filePath: "/") }
    nonisolated static let mine = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    nonisolated private static let home = "https://github.com/Tejascodex001/ronin/releases/"
    nonisolated private static let list: URL = {
        #if RONIN_TEST
        if let u = ProcessInfo.processInfo.environment["RONIN_UPDATES"].flatMap(URL.init(string:)) { return u }
        #endif
        return URL(string: "https://api.github.com/repos/Tejascodex001/ronin/releases?per_page=50")!
    }()
    @Published private(set) var new: New?
    @Published private(set) var part: Double?
    @Published private(set) var note = ""
    @Published private(set) var trouble = ""
    @Published private(set) var looking = false
    private var told = "", load: Task<Void, Never>?, daily: Task<Void, Never>?

    /// A minute after the start, and then once a day.
    func start(_ on: @escaping @MainActor () -> Bool) {
        guard daily == nil, Update.signed else { return }
        daily = Task { [weak self] in try? await Task.sleep(for: .seconds(60)); while !Task.isCancelled { if on() { await self?.look(quiet: true) }; try? await Task.sleep(for: .seconds(86_400)) } }
    }
    func look(quiet: Bool = false) async {
        guard !looking, part == nil else { return }; looking = true; defer { looking = false }; if !quiet { trouble = ""; note = "" }
        var r = URLRequest(url: Update.list, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20); r.setValue("Ronin", forHTTPHeaderField: "User-Agent"); r.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        guard let (d, h) = try? await URLSession.shared.data(for: r), (h as? HTTPURLResponse)?.statusCode == 200 else { if !quiet { trouble = "I can't reach GitHub right now. Try again later." }; return }
        new = Update.pick(d, over: Update.mine); if new == nil, !quiet { note = "This is the newest version." }
    }
    /// The highest version above mine that has a file for the Mac. Early versions and those for Windows, "windows-v0.2.0", are left out.
    nonisolated static func pick(_ d: Data, over mine: String) -> New? {
        let l = ((try? JSONSerialization.jsonObject(with: d)) as? [[String: Any]] ?? []).compactMap { r -> New? in
            guard r["draft"] as? Bool != true, r["prerelease"] as? Bool != true, let v = (r["tag_name"] as? String)?.groups("^v(\\d+(?:\\.\\d+){1,3})$")?[1], let a = (r["assets"] as? [[String: Any]])?.first(where: { $0["name"] as? String == "Ronin.dmg" }),
                  let f = (a["browser_download_url"] as? String).flatMap(URL.init(string:)), ours(f), let p = URL(string: home + "tag/v" + v) else { return nil }
            return New(version: v, file: f, page: p)
        }
        return l.filter { later($0.version, mine) }.max { later($1.version, $0.version) }
    }
    nonisolated private static func ours(_ f: URL) -> Bool {
        #if RONIN_TEST
        if f.host() == "127.0.0.1" { return true }
        #endif
        return f.absoluteString.hasPrefix(home + "download/")
    }
    /// 1.10 comes after 1.9.
    nonisolated static func later(_ a: String, _ b: String) -> Bool {
        func n(_ s: String) -> [Int] { s.split(separator: ".").map { Int($0) ?? 0 } }; let x = n(a), y = n(b)
        for i in 0..<max(x.count, y.count) { let p = i < x.count ? x[i] : 0, q = i < y.count ? y[i] : 0; if p != q { return p > q } }; return false
    }
    /// Said once for each version, when you open him.
    func word() -> String? { guard let new, told != new.version, part == nil else { return nil }; told = new.version; return "Ronin \(new.version) is here. Get it in Settings, General." }

    // MARK: getting it
    struct Fault: Error { let text: String }
    func get() {
        guard load == nil, let new else { return }; trouble = ""; note = ""; part = 0
        load = Task {
            defer { load = nil; part = nil }
            do {
                let app = Bundle.main.bundleURL.resolvingSymlinksInPath(); try Update.place(app)
                let w = Sense.Watch { x in Task { @MainActor in if Update.shared.part != nil { Update.shared.part = x * 0.9 } } }, (tmp, h) = try await URLSession.shared.download(from: new.file, delegate: w); defer { try? FileManager.default.removeItem(at: tmp) }
                guard (h as? HTTPURLResponse)?.statusCode == 200 else { throw Fault(text: "The download didn't work. Try again later.") }
                let ready = try await Task.detached { try Update.unpack(tmp, new.version) }.value; part = 1; try Task.checkCancellation()
                try Update.swap(app, ready); Trail.add("UPDATE from \(Update.mine) to \(new.version)"); again(app)
            } catch { if !Task.isCancelled { trouble = (error as? Fault)?.text ?? "The update broke off: \(error.localizedDescription)" }; try? FileManager.default.removeItem(at: Update.desk) }
        }
    }
    func stopGetting() { load?.cancel() }
    nonisolated private static let desk = Config.dir.appending(path: "update")
    nonisolated private static let before = Config.dir.appending(path: "previous-app/Ronin.app")
    nonisolated private static func place(_ app: URL) throws {
        guard signed else { throw Fault(text: "You built this Ronin yourself, so build the new one too.") }
        // macOS runs a program that was never moved out of Downloads from a place that can't be written to.
        guard !app.path.contains("/AppTranslocation/"), FileManager.default.isWritableFile(atPath: app.deletingLastPathComponent().path), FileManager.default.isWritableFile(atPath: app.path) else { throw Fault(text: "I can't replace myself here. Quit Ronin, drag him into Applications and open him there.") }
    }
    nonisolated private static func unpack(_ dmg: URL, _ version: String) throws -> URL {
        let m = FileManager.default, disk = desk.appending(path: "disk"), new = desk.appending(path: "Ronin.app"), bad = Fault(text: "The new version could not be unpacked. Is there enough room on the disk?")
        Config.lock(); try? m.removeItem(at: desk); try m.createDirectory(at: disk, withIntermediateDirectories: true); let image = desk.appending(path: "Ronin.dmg"); try m.copyItem(at: dmg, to: image)
        guard run("/usr/bin/hdiutil", ["attach", image.path, "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", disk.path]) else { throw bad }
        let ok = run("/usr/bin/ditto", ["--noqtn", disk.appending(path: "Ronin.app").path, new.path]); if !run("/usr/bin/hdiutil", ["detach", disk.path]) { _ = run("/usr/bin/hdiutil", ["detach", disk.path, "-force"]) }; try? m.removeItem(at: image)
        guard ok else { throw bad }
        guard genuine(new) else { throw Fault(text: "The new version isn't signed by the maker of Ronin, so it was thrown away.") }
        guard let i = NSDictionary(contentsOf: new.appending(path: "Contents/Info.plist")), i["CFBundleShortVersionString"] as? String == version, later(version, mine) else { throw Fault(text: "The file is another version than it says, so it was thrown away.") }
        if let need = i["LSMinimumSystemVersion"] as? String { let v = ProcessInfo.processInfo.operatingSystemVersion; if later(need, "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)") { throw Fault(text: "Ronin \(version) needs macOS \(need). Update your Mac first.") } }
        return new
    }
    nonisolated private static func run(_ exe: String, _ a: [String]) -> Bool { let p = Process(); p.executableURL = URL(filePath: exe); p.arguments = a; p.standardInput = FileHandle.nullDevice; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice; guard (try? p.run()) != nil else { return false }; p.waitUntilExit(); return p.terminationStatus == 0 }
    /// The rule macOS knows Ronin by, which also keeps his permissions. A build without a key of its own has none that another build could meet.
    nonisolated private static let rule: SecRequirement? = {
        var me: SecCode?, still: SecStaticCode?, r: SecRequirement?, t: CFString?; guard SecCodeCopySelf([], &me) == errSecSuccess, let me, SecCodeCopyStaticCode(me, [], &still) == errSecSuccess, let still, SecCodeCopyDesignatedRequirement(still, [], &r) == errSecSuccess, let r,
              SecRequirementCopyString(r, [], &t) == errSecSuccess, let t = t as String?, t.contains("certificate") else { return nil }; return r
    }()
    nonisolated static let signed = rule != nil
    nonisolated static func genuine(_ u: URL) -> Bool {
        var c: SecStaticCode?; guard let rule, SecStaticCodeCreateWithPath(u as CFURL, [], &c) == errSecSuccess, let c else { return false }
        return SecStaticCodeCheckValidity(c, SecCSFlags(rawValue: kSecCSCheckAllArchitectures | kSecCSStrictValidate | kSecCSCheckNestedCode), rule) == errSecSuccess
    }
    /// The old one goes to the settings folder, so there is a way back. If the new one can't take its place, the old one returns.
    nonisolated private static func swap(_ app: URL, _ new: URL) throws {
        let m = FileManager.default; try m.createDirectory(at: before.deletingLastPathComponent(), withIntermediateDirectories: true); try? m.removeItem(at: before)
        do { try m.moveItem(at: app, to: before) } catch { throw Fault(text: "macOS didn't let me replace myself: \(error.localizedDescription)") }
        do { try m.moveItem(at: new, to: app) } catch { try? m.removeItem(at: app); try? m.moveItem(at: before, to: app); throw Fault(text: "The new version could not take its place, so the old one stays: \(error.localizedDescription)") }
        try? m.removeItem(at: desk)
    }
    /// Ends, and the new one opens as soon as this one is gone.
    private func again(_ app: URL) {
        let p = Process(); p.executableURL = URL(filePath: "/bin/sh"); var open = "/usr/bin/open \"$1\""
        #if RONIN_TEST
        if let o = ProcessInfo.processInfo.environment["RONIN_REOPEN"] { open = o }
        #endif
        p.arguments = ["-c", "while /bin/kill -0 \"$0\" 2>/dev/null; do /bin/sleep 0.2; done; " + open, String(getpid()), app.path]; p.standardInput = FileHandle.nullDevice; p.standardOutput = FileHandle.nullDevice; p.standardError = FileHandle.nullDevice
        guard (try? p.run()) != nil else { trouble = "The new version is in its place. Quit Ronin and open him again."; return }; NSApp.terminate(nil)
    }
}

/// Settings, General: which version this is, and the way to the next one.
struct UpdateView: View {
    @ObservedObject var r: Ronin
    @ObservedObject private var u = Update.shared
    var body: some View {
        Section {
            if !Update.signed { LabeledContent { EmptyView() } label: { Text("Ronin \(Update.mine)"); Text("You built this one yourself, so he can't update it.") } }
            else {
                if u.part != nil { LabeledContent("Getting Ronin \(u.new?.version ?? "")") { ProgressView(value: u.part).frame(width: 120); Button("Stop") { u.stopGetting() } } }
                else if let n = u.new { LabeledContent { Button("What's new") { NSWorkspace.shared.open(n.page) }; Button("Update now") { u.get() }.disabled(r.busy) } label: { Text("Ronin \(n.version) is here"); Text(r.busy ? "He is working. Update when he is done." : "You have \(Update.mine). He fetches it and starts again.") } }
                else { LabeledContent { Button("Look now") { Task { await u.look() } }.disabled(u.looking) } label: { Text("Ronin \(Update.mine)"); if !u.note.isEmpty { Text(u.note) } } }
                if !u.trouble.isEmpty { Text(u.trouble).font(.callout).foregroundStyle(.red) }
                Toggle(isOn: $r.cfg.updates) { Text("Look for new versions"); Text("Once a day. He asks GitHub for the list of versions and tells it nothing about you.") }
            }
        } header: { Text("Updates") } footer: { Text("Nothing is changed before you click. He makes sure that a new version comes from the maker of Ronin. Your settings and permissions stay.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    }
}
