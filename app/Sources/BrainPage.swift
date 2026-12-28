import SwiftUI

/// Settings, Brain: who answers, in which order, and adding another one. Written for somebody who has never heard of a server.
struct BrainPage: View {
    enum Step { case list, pick, edit }
    struct Light { var ok: Bool?; var text: String }
    @ObservedObject var r: Ronin
    @State private var step: Step
    /// The one being changed, before it is saved. The key is only here until then.
    @State private var m: Mind
    @State private var key = ""
    @State private var models: [Wire.Model]
    @State private var word: Light?
    @State private var busy = false
    @State private var lights: [String: Light] = [:]
    @State private var found: [Near.Found]?
    @State private var looking = false
    @State private var more = false

    init(r: Ronin, step: Step = .list, m: Mind = Mind(), models: [Wire.Model] = [], word: Light? = nil, found: [Near.Found]? = nil) {
        _r = ObservedObject(wrappedValue: r); _step = State(initialValue: step); _m = State(initialValue: m); _models = State(initialValue: models); _word = State(initialValue: word); _found = State(initialValue: found)
    }

    var body: some View {
        Group { switch step { case .list: list; case .pick: pick; case .edit: edit } }
            .task { for x in r.cfg.minds where x.on { await knock(x) } }
    }

    // MARK: the list
    @ViewBuilder private var list: some View {
        Section {
            if r.cfg.minds.isEmpty { VStack(alignment: .leading, spacing: 4) { Text("Ronin has no brain yet."); Text("A brain is the AI that understands you and decides what to do. One is enough: a login you already have, a key from an AI company, or a model on your own computer.").font(.callout).foregroundStyle(.secondary) } }
            ForEach(Array(r.cfg.minds.enumerated()), id: \.element.id) { i, x in row(i, x) }
            HStack { Button("Add a brain…") { word = nil; step = .pick }; Spacer(); Button(looking ? "Looking…" : "Look for models near me") { Task { await look() } }.disabled(looking) }
        } header: { Text("Who answers") } footer: { if !r.cfg.minds.isEmpty { foot("He asks the first one. If it can't be reached, the next one takes over, but only when nothing was done yet, so nothing happens twice.") } }
        LoginsView(r: r)
        near
    }
    private func row(_ i: Int, _ x: Mind) -> some View {
        let l = lights[x.id]
        return HStack(spacing: 10) {
            Circle().fill(!x.on ? Color.secondary.opacity(0.3) : l?.ok == true ? .green : l?.ok == false ? .red : .secondary.opacity(0.5)).frame(width: 9, height: 9).accessibilityLabel(l?.ok == true ? "Ready" : l?.ok == false ? "Not ready" : "Not checked")
            VStack(alignment: .leading, spacing: 2) {
                Text("\(i + 1). \(x.by)").lineLimit(1); Text(about(x)).font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                if let l, x.on { Text(here(l.text)).font(.callout).foregroundStyle(l.ok == false ? .red : .secondary).fixedSize(horizontal: false, vertical: true) }
            }
            Spacer(minLength: 4)
            Button { move(i, -1) } label: { Image(systemName: "arrow.up") }.buttonStyle(.borderless).disabled(i == 0).help("Ask this one earlier").accessibilityLabel("Move \(x.name) up")
            Button("Check") { Task { await test(x) } }.disabled(!x.on || l?.text == "Checking…")
            Menu { Button("Change…") { open(x) }; Button("Move down") { move(i, 1) }.disabled(i + 1 == r.cfg.minds.count); Divider(); Button("Remove", role: .destructive) { remove(x) } } label: { Image(systemName: "ellipsis.circle") }.menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize().accessibilityLabel("More for \(x.name)")
            Toggle("", isOn: Binding { r.cfg.minds.first { $0.id == x.id }?.on ?? false } set: { v in if let k = r.cfg.minds.firstIndex(where: { $0.id == x.id }) { r.cfg.minds[k].on = v; if v { Task { await knock(r.cfg.minds[k]) } } } }).labelsHidden().accessibilityLabel("Use \(x.name)")
        }
    }
    private func about(_ x: Mind) -> String { [x.model.isEmpty ? "The usual model" : x.kind == .claude ? Claude.modelName(x.model) : x.model, x.isLogin ? "your login" : x.mine ? (Address.place(x.url) == .mac ? "on this Mac" : "your own server") : "with a key"].joined(separator: " · ") }
    @ViewBuilder private var near: some View {
        if let found {
            Section {
                if found.isEmpty { Text("Nothing found. Start Ollama or LM Studio, load a model, and look again.").foregroundStyle(.secondary) }
                ForEach(found) { f in ForEach(f.models.prefix(12), id: \.self) { n in
                    HStack { VStack(alignment: .leading, spacing: 2) { Text(n).lineLimit(1).truncationMode(.middle); Text("\(f.name), \(f.place == "This Mac" ? "on this Mac" : "on \(f.place)")").font(.callout).foregroundStyle(.secondary) }; Spacer()
                        if r.cfg.minds.contains(where: { $0.url == f.url && $0.model == n }) { Label("Added", systemImage: "checkmark").foregroundStyle(.secondary) } else { Button("Add") { add(f, n) } } }
                } }
            } header: { Text("Found near you") } footer: { foot("He looked on this Mac and on your own computers in Tailscale, if you use it. Nowhere else, and only when you click.") }
        }
    }

    // MARK: picking a kind
    @ViewBuilder private var pick: some View {
        Section { HStack { Button { step = .list } label: { Label("Back", systemImage: "chevron.left") }; Spacer() } }
        Section {
            offer("Claude", Claude.here ? "Your own Claude login, through the Claude Code program." : "Needs Anthropic's Claude Code program, signed in once.", Claude.here) { var x = Mind.claude(Logins.claudes()[0].id); x.id = UUID().uuidString; x.ask = "serious"; return x }
            offer("ChatGPT", Codex.exe != nil ? "Your own ChatGPT login, through OpenAI's Codex program." : "Needs OpenAI's Codex program, signed in once.", Codex.exe != nil) { var x = Mind(); x.kind = .codex; x.name = "ChatGPT"; x.account = Codex.accounts()[0].id; x.ask = "serious"; return x }
        } header: { Text("A login you already have") } footer: { foot("Ronin never sees your password or login. Gemini and Antigravity logins can't be his brain: Google doesn't let other apps think with them. Use a free Gemini key instead, below. For coding jobs Antigravity works, through T3 Code.") }
        Section {
            offer("This Mac, private", Eyes.shared.ready ? "Nothing leaves this Mac. A small model reads the window, answers questions about it and does short jobs in it. It never sends, deletes or pays: that click stays yours. It often fails at jobs with many steps; for those take a bigger brain." : "Needs the sharp eyes, a download of 3.4 GB in Settings. Then nothing leaves this Mac.", Eyes.shared.ready) { var x = Private.mind(); x.id = UUID().uuidString; return x }
            offer("Ollama, LM Studio or another server", "Private when it runs on a computer of yours.", true) { var x = Mind(); x.name = "My server"; x.url = "http://localhost:11434/v1"; return x }
        } header: { Text("Your own model") }
        Section { ForEach(Service.all) { s in offer(s.name, s.about.isEmpty ? "You pay \(s.maker) for what you use." : s.about, true) { s.mind() } }
        } header: { Text("A key from an AI company") }
    }
    private func offer(_ t: String, _ about: String, _ ok: Bool, _ make: @escaping () -> Mind) -> some View {
        HStack { VStack(alignment: .leading, spacing: 2) { Text(t); Text(about).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }; Spacer(); Button("Choose") { open(make()) }.disabled(!ok) }
    }

    // MARK: one brain
    private var known: Bool { r.cfg.minds.contains { $0.id == m.id } }
    private var service: Service? { Service.all.first { $0.host == m.host } }
    private var accounts: [Account] { m.kind == .codex ? Codex.accounts() : Logins.claudes() }
    /// Only the models that fit what is typed, so a service with hundreds stays usable.
    private var fitting: [Wire.Model] { let t = m.model.lowercased(), l = models.filter { $0.tools != false }; let f = l.filter { $0.id.lowercased().contains(t) || $0.name.lowercased().contains(t) }; return Array((t.isEmpty || f.isEmpty || l.contains { $0.id == m.model } ? l : f).prefix(60)) }
    @ViewBuilder private var edit: some View {
        Section { HStack { Button { step = known ? .list : .pick; key = "" } label: { Label("Back", systemImage: "chevron.left") }; Spacer(); Button(busy ? "Checking…" : "Check") { Task { _ = await tryOut() } }.disabled(busy); Button(word?.ok == false ? "Save anyway" : "Save") { Task { await save() } }.keyboardShortcut(.defaultAction).disabled(busy || word?.text == Wire.Trouble.noTools(m).localizedDescription) }
            if let word { Label(here(word.text), systemImage: word.ok == true ? "checkmark.circle.fill" : word.ok == false ? "exclamationmark.triangle.fill" : "info.circle").foregroundStyle(word.ok == true ? .green : word.ok == false ? .red : .secondary).fixedSize(horizontal: false, vertical: true) }
        }
        Section {
            TextField("Name", text: $m.name)
            if m.kind == .here { Text("Runs on this Mac. No address, no key.").foregroundStyle(.secondary) } else if m.isLogin { if accounts.count > 1 { Picker("Account", selection: $m.account) { ForEach(accounts) { Text($0.name).tag($0.id) }; if !accounts.contains(where: { $0.id == m.account }) { Text("Missing").tag(m.account) } } } }
            else {
                if service == nil || known { TextField("Address", text: $m.url, prompt: Text("http://localhost:11434/v1")).autocorrectionDisabled() }
                SecureField(m.locked ? "New key" : m.mine ? "Key, if it needs one" : "Key", text: $key, prompt: Text(m.locked ? "Kept in your Keychain" : "Paste it here"))
                if let s = service, !m.locked { LabeledContent("No key yet?") { Link("Get one from \(s.maker)", destination: URL(string: s.keys)!) } }
                if !Address.mayCarryKey(m.url), !m.url.isEmpty, !key.isEmpty || m.locked { Text(Address.refused).font(.callout).foregroundStyle(.red) }
            }
            if m.kind != .here { HStack { TextField("Model", text: $m.model, prompt: Text(m.kind == .codex ? "The usual one" : "Pick one, or type its name")).autocorrectionDisabled()
                Menu("Pick") { ForEach(fitting, id: \.id) { x in Button(x.name == x.id ? x.id : "\(x.name)  (\(x.id))") { m.model = x.id } } }.fixedSize().disabled(models.isEmpty)
                Button("Get the list") { Task { await fetch() } }.disabled(busy) } }
        } header: { Text(known ? "Change this brain" : "New brain") } footer: { foot(privacy) }
        Section {
            Picker("Ask me before he acts", selection: $m.ask) { Text("Never").tag("never"); Text("Only for serious things").tag("serious"); Text("Always").tag("always") }
            DisclosureGroup("More", isExpanded: $more) {
                Picker("Can it see pictures?", selection: $m.eyes) { Text("Find out").tag(Bool?.none); Text("Yes").tag(Bool?.some(true)); Text("No").tag(Bool?.some(false)) }
                Toggle(isOn: $m.aims) { Text("Let it click by pointing at a picture"); Text("Only for models that hit the right spot. Without it, he clicks by name and number, which always works.") }
                if m.kind == .server, service == nil { Toggle(isOn: Binding { m.own ?? (Address.place(m.url) != .outside) } set: { m.own = $0 }) { Text("This is my own server"); Text("Only changes how he tells you where your words go.") } }
            }
        }
    }
    private var privacy: String {
        var t = m.goes + (service.map { $0.about.contains("Google may") ? " " + $0.about : "" } ?? "")
        if m.kind == .claude { t += " This is for your own use on your own Mac: Anthropic doesn't allow an app to pass a Claude login on to other people. To give Ronin to others, use an Anthropic key." }
        if m.kind == .codex { t += " It counts towards the limits of your ChatGPT plan." }
        if !m.isLogin, Address.place(m.url) == .outside, m.url.lowercased().hasPrefix("http://") { t += " Careful: this address is not encrypted, so others on the way can read along." }
        return t + (m.isLogin ? "" : " Keys are kept in your Mac's Keychain. After an update of Ronin, macOS may ask once if he may still use them.")
    }
    /// The same words are used on his card, where they have to say where to go. Here you are there already.
    private func here(_ t: String) -> String { t.replacingOccurrences(of: " in Settings, Brain", with: "") }
    private func foot(_ t: String) -> some View { Text(t).font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }

    // MARK: doing it
    private func open(_ x: Mind) { m = x; key = ""; models = []; word = nil; more = false; step = .edit; if x.kind != .here, x.isLogin || x.locked || x.mine { Task { await fetch(quiet: true) } } }
    private func move(_ i: Int, _ d: Int) { guard r.cfg.minds.indices.contains(i + d) else { return }; r.cfg.minds.swapAt(i, i + d) }
    private func remove(_ x: Mind) { if x.locked { Keys.forget(x) }; r.cfg.minds.removeAll { $0.id == x.id }; lights[x.id] = nil }
    private func add(_ f: Near.Found, _ model: String) {
        var x = Mind(); x.name = f.place == "This Mac" ? f.name : "\(f.name) on \(f.place)"; x.url = f.url; x.model = model; r.cfg.minds.append(x); Task { await test(x) }
    }
    private func look() async { looking = true; found = await Near.look(); looking = false }
    /// A quick look whether it is there. Asks nothing of the model, so it costs nothing.
    private func knock(_ x: Mind) async {
        guard lights[x.id] == nil else { return }
        if x.kind == .here { lights[x.id] = .init(ok: Private.ready, text: Private.ready ? "Ready on this Mac" : "The sharp eyes aren't downloaded yet"); return }
        if x.isLogin { lights[x.id] = x.kind == .claude ? (Claude.here ? .init(ok: true, text: "Claude Code is installed") : .init(ok: false, text: "Claude Code isn't installed")) : Codex.exe != nil ? .init(ok: true, text: "Codex is installed") : .init(ok: false, text: "Codex isn't installed"); return }
        do { _ = try await Wire.models(x); lights[x.id] = .init(ok: true, text: "Connected") } catch let e as Wire.Trouble { if case .status(let c, _, _) = e, [404, 405, 501].contains(c) { lights[x.id] = .init(ok: true, text: "Connected") } else { lights[x.id] = .init(ok: false, text: e.localizedDescription) } } catch { if !Task.isCancelled { lights[x.id] = .init(ok: false, text: "Can't be reached") } }
    }
    private func test(_ x: Mind) async {
        lights[x.id] = .init(ok: nil, text: "Checking…"); let c = await BrainPage.check(x, key: nil); r.brain.knockAgain()
        lights[x.id] = .init(ok: c.ok, text: ([c.text] + c.notes).joined(separator: " "))
    }
    /// A login is asked whether it is signed in; a server has to use a real tool once.
    static func check(_ x: Mind, key: String?) async -> Wire.Checkup {
        if x.kind == .here { var c = Wire.Checkup(); c.ok = Private.ready; c.text = c.ok ? "It is ready on this Mac." : "Download the sharp eyes first, in Settings."; return c }
        guard x.isLogin else { return await Wire.check(x, key: key) }
        let l = x.kind == .codex ? Codex.accounts() : Logins.claudes(); guard let a = l.first(where: { $0.id == x.account }) ?? (x.account.isEmpty ? l.first : nil) else { return .init(text: "This account isn't set up any more. Pick another one.") }
        let s = x.kind == .codex ? await Codex.look(a) : await Claude.look(a); var c = Wire.Checkup(); c.models = s.models
        if let t = s.trouble { c.text = t } else if !x.model.isEmpty, !s.models.isEmpty, !s.models.contains(where: { $0.id == x.model }) { c.text = "\(a.name) is signed in, but doesn't offer the model \(x.model). Pick another one." } else { c.ok = true; c.text = "\(a.name) is ready." }
        return c
    }
    private func fetch(quiet: Bool = false) async {
        busy = true; defer { busy = false }; guard tidied(quiet: quiet) else { return }
        if m.isLogin { let c = await BrainPage.check(m, key: nil); models = c.models; if !quiet || !c.ok { word = .init(ok: c.ok ? nil : false, text: c.ok ? "\(models.count) models. Click Pick to choose one." : c.text) }; return }
        do { models = try await Wire.models(m, key: key.trimmed.isEmpty ? nil : key.trimmed); if models.count == 1, m.model.isEmpty { m.model = models[0].id }; if !quiet { word = .init(ok: nil, text: models.isEmpty ? "It has no list. Type the name of the model." : "\(models.count) model\(models.count == 1 ? "" : "s"). Click Pick to choose one.") } }
        catch { if !quiet { word = .init(ok: false, text: (error as? Wire.Trouble)?.localizedDescription ?? "Can't be reached. Is the address right, and is the server running?") } }
    }
    private func tidied(quiet: Bool = false) -> Bool {
        if m.isLogin || m.kind == .here { return true }; guard let u = Address.tidy(m.url) else { if !quiet { word = .init(ok: false, text: "That address is not valid. It looks like this: http://localhost:11434/v1") }; return false }; if u != m.url { m.url = u }
        // The old key belongs to the old address, so it is not sent to the new one.
        if let old = r.cfg.minds.first(where: { $0.id == m.id }), old.locked, old.host != m.host { m.locked = false }; return true
    }
    private func tryOut() async -> Bool {
        guard tidied() else { return false }; busy = true; defer { busy = false }; word = .init(ok: nil, text: m.isLogin ? "Checking…" : "Trying it out. A model that was not in use yet can take a minute.")
        let c = await BrainPage.check(m, key: key.trimmed.isEmpty ? nil : key.trimmed); if !c.models.isEmpty { models = c.models }; word = .init(ok: c.ok, text: ([c.text] + c.notes).joined(separator: " ")); return c.ok
    }
    private func save() async {
        guard tidied() else { return }; if m.name.trimmed.isEmpty { m.name = service?.name ?? "My brain" }
        if m.model.trimmed.isEmpty, m.kind != .codex, m.kind != .here { word = .init(ok: nil, text: "Pick a model first."); return }
        // Tried out once before it is saved, unless you already saw what is wrong and want it anyway.
        if word?.ok != true, word?.ok != false { guard await tryOut() else { return } }
        if !m.isLogin, m.kind != .here, Quirks.of(m).tools == false { word = .init(ok: false, text: Wire.Trouble.noTools(m).localizedDescription); return }
        if !key.trimmed.isEmpty { guard Address.mayCarryKey(m.url) else { word = .init(ok: false, text: Address.refused); return }; if let t = Keys.save(key, m) { word = .init(ok: false, text: t); return }; m.locked = true }
        key = ""; let i = r.cfg.minds.firstIndex { $0.id == m.id }; if let i { let old = r.cfg.minds[i]; if old.locked, old.host != m.host { Keys.forget(old) }; r.cfg.minds[i] = m } else { r.cfg.minds.append(m) }
        r.brain.knockAgain(); lights[m.id] = word.map { .init(ok: $0.ok, text: $0.text) }; step = .list
    }
}
