import SwiftUI

/// More than one account with the same company. Each has a folder of its own in which the company's own program keeps its login; Ronin only knows the folder and a name.
/// Nothing about anybody's accounts is in the code: they come from T3 Code's settings, from the programs' normal logins, and from this list on this Mac.
struct Login: Codable, Identifiable, Hashable, Sendable {
    var id: String, kind: Mind.Kind, name: String, home: String
    /// Ronin made the folder, so he may also throw it away.
    var made = true
}

@MainActor final class Logins: ObservableObject {
    static let shared = Logins()
    #if RONIN_TEST
    private static let base = ProcessInfo.processInfo.environment["RONIN_LOGINS"].map { URL(filePath: $0) } ?? Config.dir
    #else
    private static let base = Config.dir
    #endif
    private static var file: URL { base.appending(path: "logins.json") }
    static var folder: URL { base.appending(path: "logins") }
    @Published private(set) var own: [Login] = (try? JSONDecoder().decode([Login].self, from: Data(contentsOf: Logins.file))) ?? []
    @Published var signing: SignIn?
    private func keep() { Config.lock(); try? JSONEncoder().encode(own).write(to: Logins.file, options: .atomic); try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: Logins.file.path) }

    /// The Claudes on this Mac. The first one has no name of its own.
    static func claudes() -> [Account] { pretend ?? more(.claude, T3.accounts("claudeAgent", "Claude 1")) }
    nonisolated(unsafe) static var pretend: [Account]?   // the test mode puts made-up ones here
    static func accounts(_ k: Mind.Kind) -> [Account] { k == .codex ? Codex.accounts() : Logins.claudes() }
    /// Those of this list that the others don't know yet.
    static func more(_ k: Mind.Kind, _ l: [Account]) -> [Account] { let have = Set(l.compactMap(\.home)); return l + shared.own.filter { $0.kind == k && !have.contains($0.home) }.map { Account(id: $0.id, name: $0.name, home: $0.home) } }
    static func word(_ k: Mind.Kind) -> String { k == .codex ? "ChatGPT" : "Claude" }
    /// "Claude 4", when there are three already.
    static func next(_ k: Mind.Kind) -> String { let l = Set(accounts(k).map { $0.name.lowercased() }); var n = accounts(k).count + 1; while l.contains("\(word(k)) \(n)".lowercased()) { n += 1 }; return "\(word(k)) \(n)" }

    /// Folders of further logins that are on this Mac already, such as ~/.claude-work, but not in the list.
    static func found() -> [Login] {
        let m = FileManager.default, home = Agents.home, all = ((try? m.contentsOfDirectory(atPath: home)) ?? []).sorted(), have = Set((accounts(.claude) + accounts(.codex)).compactMap(\.home))
        return all.compactMap { n -> Login? in
            let p = "\(home)/\(n)"; guard !have.contains(p) else { return nil }
            if n.hasPrefix(".claude-"), m.fileExists(atPath: p + "/.claude.json") { return Login(id: "own-" + n.dropFirst(), kind: .claude, name: n, home: p, made: false) }
            if n.hasPrefix(".codex-"), m.fileExists(atPath: p + "/auth.json") { return Login(id: "own-" + n.dropFirst(), kind: .codex, name: n, home: p, made: false) }; return nil
        }
    }
    func add(_ l: Login) { own.removeAll { $0.id == l.id }; own.append(l); keep() }
    func rename(_ l: Login, _ n: String) { guard let i = own.firstIndex(where: { $0.id == l.id }), !n.trimmed.isEmpty else { return }; own[i].name = n.trimmed; keep() }
    /// Signs out and throws the folder away, when it is one Ronin made. A folder of yours is only taken off the list.
    func remove(_ l: Login) async {
        own.removeAll { $0.id == l.id }; keep(); guard l.made, inside(l.home) else { return }
        if let exe = Logins.exe(l.kind) { _ = await run(exe, l.kind == .codex ? ["logout"] : ["auth", "logout"], timeout: 15, clean: true, env: Logins.env(l.kind, l.home)) }
        try? FileManager.default.removeItem(atPath: l.home)
    }
    fileprivate func inside(_ p: String) -> Bool { let u = URL(filePath: p).standardizedFileURL; return u.deletingLastPathComponent().path == Logins.folder.standardizedFileURL.path }

    static func exe(_ k: Mind.Kind) -> String? { k == .codex ? Codex.exe : Claude.here ? Claude.exe : nil }
    static func env(_ k: Mind.Kind, _ home: String?) -> [String: String] { home.map { [k == .codex ? "CODEX_HOME" : "CLAUDE_CONFIG_DIR": $0] } ?? [:] }
    /// Whether an account is signed in, asked from its own program. Costs nothing.
    static func signedIn(_ k: Mind.Kind, _ home: String?) async -> (ok: Bool, who: String) {
        guard let exe = exe(k) else { return (false, "") }
        if k == .codex { return ((await run(exe, ["login", "status"], timeout: 15, clean: true, env: env(k, home))).code == 0, "") }
        let r = await run(exe, ["auth", "status"], timeout: 15, clean: true, env: env(k, home)), j = (try? JSONSerialization.jsonObject(with: Data(r.out.utf8))) as? [String: Any]
        return (j?["loggedIn"] as? Bool ?? false, [j?["email"] as? String, j?["subscriptionType"] as? String].compactMap { $0 }.joined(separator: ", "))
    }
    /// Adds one: the company's own program opens its page in your browser, and you sign in there.
    func signIn(_ k: Mind.Kind, name: String, again: Login? = nil, done: @escaping (Login) -> Void = { _ in }) {
        signing?.stop(); let id = "own-" + UUID().uuidString.prefix(8).lowercased()
        let l = again ?? Login(id: id, kind: k, name: name.trimmed.isEmpty ? Logins.next(k) : name.trimmed, home: Logins.folder.appending(path: id).path)
        let s = SignIn(l, fresh: again == nil) { [weak self] ok in guard let self else { return }; if ok { self.add(l); self.signing = nil; done(l) } }; signing = s; s.start()
    }
}

/// One sign-in that is going on.
@MainActor final class SignIn: ObservableObject {
    let login: Login; private let fresh: Bool, over: (Bool) -> Void
    @Published private(set) var link: URL?
    @Published private(set) var trouble = ""
    @Published var code = ""
    private var p: Process?, input: FileHandle?, ended = false, late: Task<Void, Never>?
    init(_ l: Login, fresh f: Bool, _ o: @escaping (Bool) -> Void) { login = l; fresh = f; over = o }

    func start() {
        guard let exe = Logins.exe(login.kind) else { trouble = login.kind == .codex ? "OpenAI's Codex program isn't installed on this Mac." : "Anthropic's Claude Code program isn't installed on this Mac."; ended = true; return }
        do {
            if fresh { Config.lock(); try FileManager.default.createDirectory(atPath: login.home, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700]) }
            let q = Process(), i = Pipe(), o = Pipe(), said = Buffer(); q.executableURL = URL(filePath: exe); q.arguments = login.kind == .codex ? ["login"] : ["auth", "login"]
            q.environment = cleanEnvironment().merging(Logins.env(login.kind, login.home)) { $1 }; q.currentDirectoryURL = URL(filePath: login.home); q.standardInput = i; q.standardOutput = o; q.standardError = o
            _ = fcntl(i.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
            o.fileHandleForReading.readabilityHandler = { h in
                let d = h.availableData; if d.isEmpty { h.readabilityHandler = nil; return }; said.add(d, cap: 20_000)
                if let g = said.text.groups("(https://(?:claude\\.ai|claude\\.com|platform\\.claude\\.com|console\\.anthropic\\.com|auth\\.openai\\.com)/\\S+)\\s"), let u = URL(string: g[1]) { Task { @MainActor [weak self] in if let self, self.link == nil { self.link = u } } }
            }
            q.terminationHandler = { _ in Task { @MainActor [weak self] in await self?.finish() } }
            try q.run(); p = q; input = i.fileHandleForWriting
            late = Task { try? await Task.sleep(for: .seconds(900)); if !Task.isCancelled { fail("Nobody signed in for a quarter of an hour, so I stopped waiting.") } }
        } catch { fail("It didn't start: \(error.localizedDescription)") }
    }
    /// The page shows a code when it can't hand it over by itself.
    func send() { let c = code.trimmed; guard !c.isEmpty, !c.contains("\n") else { return }; try? input?.write(contentsOf: Data((c + "\n").utf8)); code = "" }
    private func finish() async {
        guard !ended else { return }; let ok = await Logins.signedIn(login.kind, login.home).ok; guard !ended else { return }
        if ok { ended = true; late?.cancel(); over(true) } else { fail("That didn't work: \(login.name) isn't signed in. Try again.") }
    }
    private func fail(_ s: String) { trouble = s; close() }
    private func close() {
        ended = true; late?.cancel(); if let p, p.isRunning { p.terminate() }; try? input?.close(); input = nil
        if fresh, Logins.shared.inside(login.home) { try? FileManager.default.removeItem(atPath: login.home) }
    }
    /// You changed your mind.
    func stop() { if !ended { close() }; if Logins.shared.signing === self { Logins.shared.signing = nil } }
}

/// The list of accounts on the Brain page.
struct LoginsView: View {
    @ObservedObject var r: Ronin
    @ObservedObject private var all = Logins.shared
    @State private var name = ""
    @State private var state: [String: (ok: Bool, who: String)] = [:]
    @State private var found: [Login] = []
    @State private var gone: Login?

    var body: some View {
        Section {
            ForEach([Mind.Kind.claude, .codex], id: \.self) { k in if Logins.exe(k) != nil { ForEach(Logins.accounts(k)) { a in row(k, a) } } }
            if let s = all.signing { Going(s: s) } else {
                HStack { TextField("Name", text: $name, prompt: Text("A name, if you like: Work")).labelsHidden(); add(.claude); add(.codex) }
            }
            ForEach(found) { f in HStack { VStack(alignment: .leading, spacing: 2) { Text("~/" + f.name); Text("A \(Logins.word(f.kind)) login that is on this Mac already").font(.callout).foregroundStyle(.secondary) }; Spacer(); Button("Add") { var l = f; l.name = Logins.next(f.kind); all.add(l); use(l); look() } } }
        } header: { Text("Your accounts") } footer: { Text("Add as many as you like, also several with the same company. You sign in on the company's own page; Ronin never sees the password. Each account has its own limit, and you can say \"switch to Claude 2\".").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
            .task { look() }
            .alert("Remove \(gone?.name ?? "")?", isPresented: Binding { gone != nil } set: { if !$0 { gone = nil } }) { Button("Remove", role: .destructive) { if let g = gone { drop(g) } }; Button("Cancel", role: .cancel) {} } message: { Text(gone?.made == true ? "This Mac is signed out of it. The account itself stays as it is." : "It is only taken off this list. Its folder stays where it is.") }
    }
    private func add(_ k: Mind.Kind) -> some View { Button("Add \(Logins.word(k))…") { let n = name; name = ""; all.signIn(k, name: n) { use($0); look() } }.disabled(Logins.exe(k) == nil).help(Logins.exe(k) == nil ? (k == .codex ? "Needs OpenAI's Codex program" : "Needs Anthropic's Claude Code program") : "Opens the sign-in page in your browser") }
    private func row(_ k: Mind.Kind, _ a: Account) -> some View {
        let s = state[a.id], mine = all.own.first { $0.id == a.id }
        return HStack(spacing: 10) {
            Circle().fill(s == nil ? Color.secondary.opacity(0.4) : s!.ok ? .green : .red).frame(width: 9, height: 9).accessibilityLabel(s == nil ? "Not checked" : s!.ok ? "Signed in" : "Signed out")
            VStack(alignment: .leading, spacing: 2) { Text(a.name); Text([s.map { $0.ok ? "Signed in" : "Signed out" }, s?.who.isEmpty == false ? s!.who : nil, mine == nil ? (a.home == nil ? "the normal login" : "from T3 Code") : nil].compactMap { $0 }.joined(separator: " · ")).font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle) }
            Spacer()
            if let mine { if s?.ok == false { Button("Sign in again") { all.signIn(k, name: mine.name, again: mine) { _ in look() } }.disabled(all.signing != nil) }; Button("Remove") { gone = mine } }
        }
    }
    /// A new account can be used at once: Claude by switching to it, ChatGPT as a brain of its own.
    private func use(_ l: Login) { Logins.use(l, r) }
    private func drop(_ l: Login) { r.cfg.minds.removeAll { $0.isLogin && $0.account == l.id }; state[l.id] = nil; Task { await all.remove(l); look() } }
    private func look() {
        found = Logins.found()
        for k in [Mind.Kind.claude, .codex] where Logins.exe(k) != nil { for a in Logins.accounts(k) { Task { state[a.id] = await Logins.signedIn(k, a.home) } } }
    }
    private struct Going: View {
        @ObservedObject var s: SignIn
        var body: some View {
            if s.trouble.isEmpty {
                HStack { ProgressView().controlSize(.small); Text("Sign in to \(s.login.name) in your browser"); Spacer(); if let u = s.link { Button("Copy the link") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(u.absoluteString, forType: .string) } }; Button("Cancel") { s.stop() } }
                Text("Your browser uses the account it is signed in to now. For another one, copy the link and open it in a private window.").font(.callout).foregroundStyle(.secondary)
                if s.login.kind == .claude { HStack { TextField("Code", text: $s.code, prompt: Text("Only if the page shows a code: paste it here")).labelsHidden().onSubmit { s.send() }; Button("Send") { s.send() }.disabled(s.code.trimmed.isEmpty) } }
            } else { HStack { Label(s.trouble, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red); Spacer(); Button("OK") { s.stop() } } }
        }
    }
}
extension Logins {
    static func use(_ l: Login, _ r: Ronin) {
        if l.kind == .claude, r.cfg.minds.contains(where: { $0.kind == .claude }) { return }
        var m = l.kind == .claude ? Mind.claude(l.id) : Mind(); m.id = UUID().uuidString; m.kind = l.kind; m.account = l.id; m.name = l.name; m.ask = "serious"; r.cfg.minds.append(m)
    }
}
