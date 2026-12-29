import ServiceManagement
import SwiftUI

/// The settings window: a list of pages on the left, one short page at a time on the right.
struct SettingsView: View {
    enum Page: String, CaseIterable, Identifiable {
        case start = "Set up", general = "General", brain = "Brain", phone = "Phone", safety = "Safety", voice = "Voice", words = "Words", coding = "Coding", schedules = "Schedules", connections = "Connections", memory = "Memory"
        var id: String { rawValue }
        var icon: String { switch self { case .start: "sparkles"; case .general: "gearshape"; case .brain: "brain"; case .phone: "iphone"; case .safety: "hand.raised"; case .voice: "waveform"; case .words: "character.book.closed"; case .coding: "chevron.left.forwardslash.chevron.right"; case .schedules: "calendar.badge.clock"; case .connections: "link"; case .memory: "book.closed" } }
    }
    @ObservedObject var r: Ronin
    @State var page: Page? = .general
    var tall = 500.0
    @State private var login = SMAppService.mainApp.status == .enabled
    @State private var trouble = ""
    @State private var sure = false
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
    private let workers = T3.workers()

    var body: some View {
        HStack(spacing: 0) {
            List(Page.allCases.filter { $0 != .start || !r.cfg.welcomed || page == .start }, selection: $page) { Label($0.rawValue, systemImage: $0.icon).tag($0) }.listStyle(.sidebar).frame(width: 170)
            Divider()
            Form { switch page ?? .general { case .start: StartPage(r: r, page: $page); case .general: general; case .brain: BrainPage(r: r); case .phone: RemotePage(); case .safety: safety; case .voice: voice; case .words: words; case .coding: coding; case .schedules: SchedulesPage(); case .connections: ConnectView(); case .memory: memory } }.formStyle(.grouped).frame(maxWidth: .infinity, maxHeight: .infinity)
        }.frame(width: 680, height: tall)
            // A permission is given in System Settings, so look again when the user comes back.
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in allowed = Screen.permissions(); login = SMAppService.mainApp.status == .enabled }
    }

    // MARK: pages
    @ViewBuilder private var general: some View {
        Section("On screen") {
            row("Show the steps while he works", "The small lines such as \"Running a command\". Questions and answers always show.", $r.cfg.showSteps)
            Picker(selection: $r.cfg.pointer) { Text("Quick").tag(0.5); Text("Normal").tag(1.0); Text("Slow").tag(2.0); Divider(); Text("Off").tag(0.0) } label: { Text("Ronin's own pointer"); Text("Shows where he goes before he taps. Your own pointer stays free.") }
            LabeledContent("His place on screen") { Button("Back to the corner") { r.cfg.spot = nil; r.onPlace?() }.disabled(r.cfg.spot == nil) }
        }
        Section {
            row("Open Ronin when I log in", "", Binding { login } set: { on in do { on ? try SMAppService.mainApp.register() : try SMAppService.mainApp.unregister(); trouble = "" } catch { trouble = "macOS didn't allow that: \(error.localizedDescription)" }; login = SMAppService.mainApp.status == .enabled })
            if !trouble.isEmpty { Text(trouble).font(.callout).foregroundStyle(.red) }
            LabeledContent("Open, stop or close him") { Text("Tap ⌃⌥Space").foregroundStyle(.secondary) }
            LabeledContent("Talk to him") { Text("Hold ⌃⌥Space").foregroundStyle(.secondary) }
        } header: { Text("Starting") }
        UpdateView(r: r)
        SmallModelView(r: r)
        EyesView()
        Section { row("Let other agents use my Mac through him", "Claude Code, Codex and others get his eyes and hands: see a window, click, type, point.", $r.cfg.lend)
            if r.cfg.lend { ForEach([("Claude Code", "claude mcp add --scope user ronin -- "), ("Codex", "codex mcp add ronin -- "), ("Others: this command", "")], id: \.0) { n, c in LabeledContent(n) { Button("Copy") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(c + Lend.command, forType: .string) } } } }
        } header: { Text("Other agents") } footer: { foot("Each one needs your Yes when it starts and for every app, and he asks before anything is sent, bought or deleted, in Overdrive too. Your own requests come first, and Esc twice stops them. What they see goes to the company behind that agent.") }
    }
    @ViewBuilder private var safety: some View {
        Section { Toggle(isOn: Binding { r.cfg.overdrive } set: { on in if on { sure = true } else { r.cfg.overdrive = false } }) { Text("Overdrive"); Text("He asks nothing and does everything you say.") }.tint(.orange)
        } footer: { foot(r.cfg.overdrive ? "On, at your own risk. The settings below don't count while it is on. He still never shuts down or restarts the Mac, erases a disk, or deletes macOS or a whole main folder such as Documents." : "For when his questions are in your way. Commands, files, apps, passwords, sending and buying: all without a question, at your own risk.") }
            .alert("Turn on Overdrive?", isPresented: $sure) { Button("Turn on", role: .destructive) { r.cfg.overdrive = true }; Button("Cancel", role: .cancel) {} } message: { Text("Ronin will run commands, change and delete files, send, buy and read anything on this Mac without asking you. A wrong answer from a brain, or a web page or mail that tricks it, can lose your work or give away your passwords.\n\nOnly shutting down, restarting, erasing disks and deleting macOS or your main folders stay blocked. Those blocks catch the known ways, not every possible one.\n\nWhat happens is at your own risk.") }
        Section { if r.cfg.minds.isEmpty { Text("Pick a brain first, on the Brain page.").foregroundStyle(.secondary) }; ForEach($r.cfg.minds) { $m in ask("While \(m.name) answers", $m.ask) }
        } header: { Text("Ask me before he acts") } footer: { foot("Each brain has its own setting. For one that belongs to a company, asking for serious things is a good start.\n\nSerious things: deleting, sending, buying, replacing files, and commands that change something.\n\nEven with Never, he asks before a serious thing you did not ask for, once he has read a page, mail or file.\n\nWhatever you pick, he always asks before opening a port, sending files away or running code straight from the internet. He never runs commands that could damage macOS, weaken its security or read your passwords.") }
        Section { ForEach(allowed, id: \.name) { p in LabeledContent(p.name) { if p.ok { Label("Allowed", systemImage: "checkmark.circle.fill").foregroundStyle(.green) } else { Button("Allow…") { p.ask() } } } }
        } header: { Text("What macOS lets him do") } footer: { foot("He never opens password apps, and only reads your terminal windows.") }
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
        #if RONIN_TEST
        LiveView(r: r)   // the trial with Gemini; an open model of his own takes its place
        #endif
        HearingView()
        OwnerView(r: r)
    }
    @ViewBuilder private var words: some View {
        Section { TextField("Word", text: $write, prompt: Text("Kubernetes")); TextField("Sounds like", text: $heard, prompt: Text("cooper netties (you can leave this empty)")).onSubmit(teach)
            HStack { if !wrong.isEmpty { Text(wrong).font(.callout).foregroundStyle(.red) }; Spacer(); Button("Add", action: teach).disabled(write.trimmed.isEmpty) }
        } header: { Text("Teach him a word") } footer: { foot("For names and terms he keeps mishearing. You can also just tell him: \"when I say cooper netties, write Kubernetes\".") }
        Section { if known.isEmpty { Text("No words yet.").foregroundStyle(.secondary) }
            ForEach(known, id: \.write) { w in HStack(alignment: .firstTextBaseline) { VStack(alignment: .leading, spacing: 2) { Text(w.write); if !w.heard.isEmpty { Text("Sounds like " + w.heard.joined(separator: ", ")).font(.callout).foregroundStyle(.secondary) } }
                Spacer(); Button { wrong = Words.remove(w.write) ?? ""; known = Words.all } label: { Image(systemName: "trash") }.buttonStyle(.borderless).accessibilityLabel("Remove \(w.write)") } }
        } header: { Text("Your words") }.onAppear { known = Words.all }
    }
    private func keepKey() {
        guard let u = Speech.base(r.cfg.voiceURL) else { hasKey = false; return }
        if !key.trimmed.isEmpty { if let no = VoiceKey.set(key, u) { voiceNote = no } else { key = "" } }; hasKey = VoiceKey.get(u) != nil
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
        Section { Picker("Coding is done by", selection: $r.cfg.coding) { Text("Ask me once").tag("ask"); ForEach(Switch.doors(r.cfg), id: \.mind.id) { Text($0.title).tag($0.mind.id) }; Text("The same brain as everything else").tag("same") }
            Picker("Long jobs are done by", selection: $r.cfg.long) { Text("Ask me once").tag("ask"); ForEach(Switch.doors(r.cfg), id: \.mind.id) { Text($0.title).tag($0.mind.id) }; Text("The same brain as everything else").tag("same") }
        } header: { Text("Programming and long jobs") } footer: { foot("Your first brain in the list does everything else. When a job is programming, is long or gets stuck, he recommends a stronger brain, asks you once and remembers it. You can always say \"switch to Claude 2\" or \"use DeepSeek for this\".") }
        if Packs.has("T3 Code") { Section {
            if workers.isEmpty { Text("Nothing is signed in in T3 Code yet.").foregroundStyle(.secondary) } else {
                Picker("Done by", selection: Binding { r.cfg.coder } set: { id in r.cfg.coder = id; if let w = workers.first(where: { $0.id == id }) { r.cfg.coderModel = w.claude ? (Claude.models.contains { $0.0 == r.cfg.coderModel } ? r.cfg.coderModel : Config().coderModel) : T3.model(w, r.cfg).id } }) { ForEach(workers) { Text($0.name).tag($0.id) }; if !workers.contains(where: { $0.id == r.cfg.coder }) { Text("Missing: \(r.cfg.coder)").tag(r.cfg.coder) } }
                if let w = workers.first(where: { $0.id == r.cfg.coder }), !w.claude { Picker("Model", selection: $r.cfg.coderModel) { ForEach(w.models, id: \.id) { Text($0.name).tag($0.id) } } } else { model($r.cfg.coderModel) }
            }
        } header: { Text("New threads in T3 Code") } footer: { foot("Big coding jobs go to T3 Code. Everything you set up there can do them: Claude, ChatGPT, Antigravity, Grok, OpenCode and more. An existing thread keeps its own. Ronin always asks which project and thread, and with \"Ask me\" also who does it; the one here is for when he doesn't ask.") } }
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
    private func model(_ b: Binding<String>) -> some View { Picker("Model", selection: b) { ForEach(Claude.models, id: \.0) { Text($0.1).tag($0.0) }; if !Claude.models.contains(where: { $0.0 == b.wrappedValue }) { Text(b.wrappedValue).tag(b.wrappedValue) } } }
    private func ask(_ t: String, _ b: Binding<String>) -> some View { Picker(t, selection: b) { Text("Never").tag("never"); Text("Only for serious things").tag("serious"); Text("Always").tag("always") } }
    private static func lines() -> [String] { ((try? String(contentsOf: Config.memory, encoding: .utf8)) ?? "").components(separatedBy: "\n") }
    static func remembered() -> [String] { lines().filter { !$0.trimmed.isEmpty }.map { $0.hasPrefix("- ") ? String($0.dropFirst(2)) : $0 } }
    /// Takes out one line. If the file changed meanwhile, only the list is read again.
    private func forget(_ i: Int, _ f: String) {
        var l = SettingsView.lines().filter { !$0.trimmed.isEmpty }
        if l.indices.contains(i), l[i] == f || l[i] == "- " + f { l.remove(at: i); try? (l.joined(separator: "\n") + (l.isEmpty ? "" : "\n")).write(to: Config.memory, atomically: true, encoding: .utf8) }
        facts = SettingsView.remembered()
    }
}

/// "Only my voice": he learns it here, once.
struct LiveView: View {
    @ObservedObject var r: Ronin
    @State private var key = ""
    @State private var has = false
    @State private var note = ""
    var body: some View {
        Section {
            Toggle(isOn: Binding { !r.cfg.talk.isEmpty } set: { on in r.endLive(); r.cfg.talk = on ? Live.models[0].0 : "" }) { Text("Live talk"); Text("Hands-free, he sees your screen all the time and talks with you while he works.") }.disabled(!has)
            if !r.cfg.talk.isEmpty { Picker("Model", selection: $r.cfg.talk) { ForEach(Live.models, id: \.0) { Text($0.1).tag($0.0) } } }
            SecureField("Gemini key", text: $key, prompt: Text(has ? "Saved in your Keychain" : "Paste it here")).onSubmit(keep)
            HStack { if !note.isEmpty { Text(note).font(.callout).foregroundStyle(.secondary) }; Spacer(); Link("Get a key", destination: URL(string: "https://aistudio.google.com/apikey")!)
                if has { Button("Remove key") { r.endLive(); Keys.forget(Live.door); r.cfg.talk = ""; has = false; note = "" } }; Button("Save", action: keep).disabled(key.trimmed.isEmpty) }
        } header: { Text("Live") } footer: { Text("While it is on and the microphone is open, everything you say and everything on your screen goes to Google. On its free level Google may use that to improve its products; on the paid level it says it does not. Password apps are left out of the picture. Bigger jobs go to your brain in Settings, together with one picture of the screen. Without it, he listens on this Mac as before.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
        .onAppear { has = Live.key != nil }
    }
    private func keep() { guard !key.trimmed.isEmpty else { return }; if let no = Keys.save(key, Live.door) { note = no } else { key = ""; has = true; note = "Saved." } }
}

struct OwnerView: View {
    @ObservedObject var r: Ronin
    @ObservedObject private var o = Owner.shared
    var body: some View {
        Section {
            if o.known { Toggle(isOn: $r.cfg.onlyMe) { Text("Listen only to me"); Text("Hands-free, he leaves alone what others and the TV say.") } }
            if let x = o.part {
                LabeledContent("Read this out loud") { ProgressView(value: x).frame(width: 120); Button("Cancel") { o.stop() } }
                Text(Owner.toRead).font(.title3).fixedSize(horizontal: false, vertical: true)
            } else { LabeledContent { Button(o.known ? "Learn it again" : "Learn my voice") { r.endLive(); o.learn() }; if o.known { Button("Forget it") { o.forget(); r.cfg.onlyMe = false } } } label: { Text("Your voice"); Text(o.known ? "He knows it." : "Read a few lines out loud, about 15 seconds.") } }
            if !o.trouble.isEmpty { Text(o.trouble).font(.callout).foregroundStyle(.red) }
        } header: { Text("Only my voice") } footer: { Text("This keeps other people out of the way, but it is no lock: a recording of you can get through. \"Stop\" works for everybody. With the keys held down he listens to whoever speaks. What he learns are numbers, not sound, and they stay on this Mac.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    }
}
