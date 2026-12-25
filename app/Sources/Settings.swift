import ServiceManagement
import SwiftUI

/// The settings window: a list of pages on the left, one short page at a time on the right.
struct SettingsView: View {
    enum Page: String, CaseIterable, Identifiable {
        case general = "General", brain = "Brain", safety = "Safety", voice = "Voice", words = "Words", coding = "Coding", memory = "Memory"
        var id: String { rawValue }
        var icon: String { switch self { case .general: "gearshape"; case .brain: "brain"; case .safety: "hand.raised"; case .voice: "waveform"; case .words: "character.book.closed"; case .coding: "chevron.left.forwardslash.chevron.right"; case .memory: "book.closed" } }
    }
    @ObservedObject var r: Ronin
    @State var page: Page? = .general
    @State private var login = SMAppService.mainApp.status == .enabled
    @State private var trouble = ""
    @State private var link = ""
    @State private var checking = false
    @State private var facts: [String] = []
    @State private var known: [Words.Word] = Words.all
    @State private var write = ""
    @State private var heard = ""
    @State private var wrong = ""
    @State private var voices: [String] = []
    @State private var voiceNote = ""
    @State private var key = ""
    @State private var hasKey = false
    private let macVoices = Speech.macVoices
    @State private var allowed: [Screen.Permission] = Screen.permissions()
    let accounts = T3.accounts()

    var body: some View {
        HStack(spacing: 0) {
            List(Page.allCases, selection: $page) { Label($0.rawValue, systemImage: $0.icon).tag($0) }.listStyle(.sidebar).frame(width: 170)
            Divider()
            Form { switch page ?? .general { case .general: general; case .brain: brain; case .safety: safety; case .voice: voice; case .words: words; case .coding: coding; case .memory: memory } }.formStyle(.grouped).frame(maxWidth: .infinity, maxHeight: .infinity)
        }.frame(width: 680, height: 500)
            // A permission is given in System Settings, so look again when the user comes back.
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in allowed = Screen.permissions(); login = SMAppService.mainApp.status == .enabled }
    }

    // MARK: pages
    @ViewBuilder private var general: some View {
        Section("On screen") {
            row("Show the steps while he works", "The small lines such as \"Running a command\". Questions and answers always show.", $r.cfg.showSteps)
            row("Show where he clicks", "A short blue ring, when he works in the window in front.", $r.cfg.showRing)
            LabeledContent("His place on screen") { Button("Back to the corner") { r.cfg.spot = nil; r.onPlace?() }.disabled(r.cfg.spot == nil) }
        }
        Section {
            row("Open Ronin when I log in", "", Binding { login } set: { on in do { on ? try SMAppService.mainApp.register() : try SMAppService.mainApp.unregister(); trouble = "" } catch { trouble = "macOS didn't allow that: \(error.localizedDescription)" }; login = SMAppService.mainApp.status == .enabled })
            if !trouble.isEmpty { Text(trouble).font(.callout).foregroundStyle(.red) }
            LabeledContent("Open, stop or close him") { Text("Tap ⌃⌥Space").foregroundStyle(.secondary) }
            LabeledContent("Talk to him") { Text("Hold ⌃⌥Space").foregroundStyle(.secondary) }
        } header: { Text("Starting") }
    }
    @ViewBuilder private var brain: some View {
        Section { row("Use DeepSeek", "Runs on your own server.", $r.cfg.brainOn)
            LabeledContent("Server") { HStack { Text(link.isEmpty ? "Not checked yet" : link).foregroundStyle(.secondary); Button(checking ? "Checking…" : "Check") { Task { await check() } }.disabled(checking || !r.cfg.brainOn) } }
        } header: { Text("First choice") }
        Section { row("Use Claude when DeepSeek can't be reached", "", $r.cfg.claudeBackup)
            who("Account", $r.cfg.claude).disabled(!r.cfg.claudeBackup); model($r.cfg.claudeModel).disabled(!r.cfg.claudeBackup)
        } header: { Text("Backup") } footer: { foot("When Claude answers, what you say and what Ronin reads for you goes to Anthropic under that account.") }
    }
    @ViewBuilder private var safety: some View {
        Section { ask("While DeepSeek answers", $r.cfg.askDeep); ask("While Claude answers", $r.cfg.askClaude)
        } header: { Text("Ask me before he acts") } footer: { foot("Serious things: deleting, sending, buying, replacing files, and commands that change something.\n\nWhatever you pick, he always asks before opening a port, sending files away or running code straight from the internet. He never runs commands that could damage macOS, weaken its security or read your passwords.") }
        Section { ForEach(allowed, id: \.name) { p in LabeledContent(p.name) { if p.ok { Label("Allowed", systemImage: "checkmark.circle.fill").foregroundStyle(.green) } else { Button("Allow…") { p.ask() } } } }
        } header: { Text("What macOS lets him do") } footer: { foot("He never opens password apps, and only reads Terminal and T3 Code.") }
    }
    @ViewBuilder private var voice: some View {
        Section("Speaking") { row("Speak answers out loud", "Off: he only writes, and the voice takes up no memory.", $r.cfg.speak)
            Picker("What he says", selection: $r.cfg.speakAll) { Text("Only the short result").tag(false); Text("Everything he writes").tag(true) }.disabled(!r.cfg.speak)
        }
        Section { Picker("Voice from", selection: $r.cfg.voiceFrom) { Text("Ronin (built in)").tag("ronin"); Text("This Mac").tag("mac"); Text("My own voice server").tag("server") }
            switch r.cfg.voiceFrom {
            case "mac": Picker("Voice", selection: $r.cfg.macVoice) { Text("The usual one").tag(""); ForEach(macVoices, id: \.id) { Text($0.name).tag($0.id) } }
            case "server":
                TextField("Address", text: $r.cfg.voiceURL, prompt: Text("https://… or 192.168.1.20:8080"))
                if voices.isEmpty { TextField("Voice name", text: $r.cfg.voiceName, prompt: Text("en_female")) } else { Picker("Voice", selection: $r.cfg.voiceName) { if !voices.contains(r.cfg.voiceName) { Text(r.cfg.voiceName.isEmpty ? "Pick one" : r.cfg.voiceName).tag(r.cfg.voiceName) }; ForEach(voices, id: \.self) { Text($0).tag($0) } } }
                TextField("Model", text: $r.cfg.voiceModel, prompt: Text("Only if your server needs it"))
                SecureField("Key", text: $key, prompt: Text(hasKey ? "Saved in your Keychain" : "Only if your server needs it")).onSubmit(keepKey)
                HStack { Text(voiceNote).font(.callout).foregroundStyle(.secondary); Spacer(); if hasKey { Button("Remove key") { if let u = Speech.base(r.cfg.voiceURL) { VoiceKey.set("", u) }; hasKey = false } }; Button("Check") { keepKey(); Task { await findVoices() } } }
            default: Picker("Voice", selection: $r.cfg.voice) { Text("A: deepest").tag(6); Text("B: deep").tag(9); Text("C: higher, faster").tag(7) }; row("Metallic edge", "", $r.cfg.metallic) }
            LabeledContent("Try it") { Button("Hear it") { keepKey(); r.voice.stop(); r.voice.retry(); r.voice.say("This is how I sound now.", r.cfg); Task { try? await Task.sleep(for: .seconds(4)); if r.cfg.voiceFrom == "server", !r.voice.trouble.isEmpty { voiceNote = r.voice.trouble + " You heard the built-in voice." } } } }
        } header: { Text("His voice") } footer: { if r.cfg.voiceFrom == "server" { foot("Any server that works like OpenAI's speech service will do, such as Svara. What he says is sent to it. If it doesn't answer, he uses the built-in voice.") } }
        Section { row("Microphone on when I open him", "", $r.cfg.listen) } header: { Text("Listening") } footer: { foot("Hands-free, he hears everything said near the Mac until you close him, and shows answers instead of speaking. Speech is turned into text on this Mac.") }
    }
    @ViewBuilder private var words: some View {
        Section { TextField("Word", text: $write, prompt: Text("NOCA")); TextField("Sounds like", text: $heard, prompt: Text("noka, nokia (you can leave this empty)")).onSubmit(teach)
            HStack { if !wrong.isEmpty { Text(wrong).font(.callout).foregroundStyle(.red) }; Spacer(); Button("Add", action: teach).disabled(write.trimmed.isEmpty) }
        } header: { Text("Teach him a word") } footer: { foot("For names and terms he keeps mishearing. You can also just tell him: \"when I say noka, write NOCA\".") }
        Section { if known.isEmpty { Text("No words yet.").foregroundStyle(.secondary) }
            ForEach(known, id: \.write) { w in HStack(alignment: .firstTextBaseline) { VStack(alignment: .leading, spacing: 2) { Text(w.write); if !w.heard.isEmpty { Text("Sounds like " + w.heard.joined(separator: ", ")).font(.callout).foregroundStyle(.secondary) } }
                Spacer(); Button { wrong = Words.remove(w.write) ?? ""; known = Words.all } label: { Image(systemName: "trash") }.buttonStyle(.borderless).accessibilityLabel("Remove \(w.write)") } }
        } header: { Text("Your words") }.onAppear { known = Words.all }
    }
    private func keepKey() {
        guard let u = Speech.base(r.cfg.voiceURL) else { hasKey = false; return }
        if !key.trimmed.isEmpty { if VoiceKey.set(key, u) { key = "" } else { voiceNote = "The key could not be saved in your Keychain." } }; hasKey = VoiceKey.get(u) != nil
    }
    private func findVoices() async {
        voiceNote = "Checking…"; r.voice.retry()
        do { voices = try await Speech.voices(r.cfg); voiceNote = "Connected, \(voices.count) voices"; if !voices.contains(r.cfg.voiceName), let f = voices.first(where: { $0.hasPrefix("en") }) ?? voices.first { r.cfg.voiceName = f } } catch { voices = []; voiceNote = error.localizedDescription }
    }
    private func teach() {
        guard !write.trimmed.isEmpty else { return }
        wrong = Words.add(write, heard: heard.components(separatedBy: ",")) ?? ""; if wrong.isEmpty { write = ""; heard = "" }; known = Words.all
    }
    @ViewBuilder private var coding: some View {
        Section { who("Account", $r.cfg.coder); model($r.cfg.coderModel) } header: { Text("New threads in T3 Code") } footer: { foot("Big coding jobs go to T3 Code. An existing thread keeps its own account. Ronin always asks which project and thread.") }
    }
    @ViewBuilder private var memory: some View {
        Section { if facts.isEmpty { Text("Nothing yet. Say \"remember that…\" and it shows up here.").foregroundStyle(.secondary) }
            ForEach(Array(facts.enumerated()), id: \.offset) { i, f in HStack(alignment: .firstTextBaseline) { Text(f).textSelection(.enabled); Spacer(); Button { forget(i, f) } label: { Image(systemName: "trash") }.buttonStyle(.borderless).accessibilityLabel("Forget: \(f)") } }
        } header: { Text("What he remembers about you") }.onAppear { facts = SettingsView.remembered() }
        Section { LabeledContent("What he did") { Button("Open the log") { r.onLog?() } }; LabeledContent("Research reports") { Button("Open the folder") { let u = FileManager.default.homeDirectoryForCurrentUser.appending(path: "Documents/Ronin Research"); try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true); NSWorkspace.shared.open(u) } }
        } header: { Text("Files") } footer: { foot("The log stays on this Mac. It lists what you asked and which steps he took.") }
    }

    // MARK: parts
    private func row(_ t: String, _ about: String, _ b: Binding<Bool>) -> some View { Toggle(isOn: b) { Text(t); if !about.isEmpty { Text(about) } } }
    private func foot(_ t: String) -> some View { Text(t).font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    private func who(_ t: String, _ b: Binding<String>) -> some View { Picker(t, selection: b) { ForEach(accounts) { Text($0.name).tag($0.id) }; if !accounts.contains(where: { $0.id == b.wrappedValue }) { Text("Missing: \(b.wrappedValue)").tag(b.wrappedValue) } } }
    private func model(_ b: Binding<String>) -> some View { Picker("Model", selection: b) { ForEach(Claude.models, id: \.0) { Text($0.1).tag($0.0) }; if !Claude.models.contains(where: { $0.0 == b.wrappedValue }) { Text(b.wrappedValue).tag(b.wrappedValue) } } }
    private func ask(_ t: String, _ b: Binding<String>) -> some View { Picker(t, selection: b) { Text("Never").tag("never"); Text("Only for serious things").tag("serious"); Text("Always").tag("always") } }
    private func check() async {
        guard let u = URL(string: r.cfg.brainURL + "/models") else { link = "The address is not valid"; return }; checking = true; defer { checking = false }
        let t = Date(); var q = URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 5); q.httpMethod = "GET"
        let ok = ((try? await URLSession.shared.data(for: q))?.1 as? HTTPURLResponse)?.statusCode == 200
        link = ok ? "Connected, answers in \(Int(Date().timeIntervalSince(t) * 1000)) ms" : "Can't be reached"
    }
    private static func lines() -> [String] { ((try? String(contentsOf: Config.memory, encoding: .utf8)) ?? "").components(separatedBy: "\n") }
    static func remembered() -> [String] { lines().filter { !$0.trimmed.isEmpty }.map { $0.hasPrefix("- ") ? String($0.dropFirst(2)) : $0 } }
    /// Takes out one line. If the file changed meanwhile, only the list is read again.
    private func forget(_ i: Int, _ f: String) {
        var l = SettingsView.lines().filter { !$0.trimmed.isEmpty }
        if l.indices.contains(i), l[i] == f || l[i] == "- " + f { l.remove(at: i); try? (l.joined(separator: "\n") + (l.isEmpty ? "" : "\n")).write(to: Config.memory, atomically: true, encoding: .utf8) }
        facts = SettingsView.remembered()
    }
}
