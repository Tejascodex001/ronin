import SwiftUI
import UniformTypeIdentifiers

/// Settings, General: which small model understands everyday words. Ours, a file of yours, any server, or none.
struct SmallModelView: View {
    @ObservedObject var r: Ronin
    @ObservedObject private var s = Sense.shared
    @State private var picking = false
    @State private var key = ""
    @State private var hasKey = false
    private var p: SmallModel { r.cfg.small }

    var body: some View {
        Section {
            Picker(selection: Binding { p.from.isEmpty ? "off" : p.from } set: { n in s.stopTrying(); s.verdict = nil; r.cfg.small.from = n; r.cfg.small.sure = 0 }) {
                Text("Recommended: Ronin Quick, 640 MB, on this Mac").tag("ours"); Text("A model file of my own").tag("file"); Text("A server, mine or online").tag("server"); Text("None").tag("off")
            } label: { Text("Quick model"); Text("Understands \"the screen hurts my eyes\" or \"let the third Claude answer\" at once, instead of asking a brain.") }.pickerStyle(.radioGroup)
            switch p.from { case "ours": ours; case "file": file; case "server": server; default: EmptyView() }
        } header: { Text("Everyday words") } footer: { Text("Nothing comes with Ronin: you decide. It may change the sound, the music, the screen light and which brain answers, nothing else. Everything it isn't sure about goes to the brain.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
            .onAppear { hasKey = p.from == "server" && SmallKey.get(p.url) != nil }
    }
    @ViewBuilder private var ours: some View {
        if s.here { LabeledContent { Button("Delete the file") { s.remove(); r.cfg.small = SmallModel(from: "off") } } label: { Label("Ready", systemImage: "checkmark.circle.fill").foregroundStyle(.green); Text("Ronin Quick, runs on this Mac only. It knows English.") } }
        else if let x = s.part { LabeledContent("Getting it") { ProgressView(value: x).frame(width: 120); Button("Stop") { s.stopGetting() } } }
        else { LabeledContent { Button("Get it, 640 MB") { s.get() }.disabled(!s.fits) } label: { Text("Ronin Quick"); Text("Trained for Ronin, in English. Free, runs on this Mac only, and what you say stays here.") } }
        if !s.trouble.isEmpty { Text(s.trouble).font(.callout).foregroundStyle(.red) }
    }
    @ViewBuilder private var file: some View {
        LabeledContent { Button(p.file.isEmpty ? "Choose…" : "Choose another…") { picking = true }.disabled(s.trying != nil) } label: { Text(p.file.isEmpty ? "No file yet" : URL(filePath: p.file).lastPathComponent).lineLimit(1).truncationMode(.middle); Text("A GGUF file: a decision model, or a small chat model. It runs on this Mac, without internet.") }
            .fileImporter(isPresented: $picking, allowedContentTypes: [UTType(filenameExtension: "gguf") ?? .data, .data]) { if case .success(let u) = $0 { r.cfg.small = SmallModel(from: "file", file: u.path); go() } }
        if !p.file.isEmpty { outcome }
    }
    @ViewBuilder private var server: some View {
        let have = r.cfg.minds.filter { $0.kind == .server && !$0.url.isEmpty }
        if !have.isEmpty { LabeledContent("Same server as a brain") { Menu("Pick one") { ForEach(have) { m in Button(m.name) { r.cfg.small = SmallModel(from: "server", url: m.url, model: m.model); if let k = Keys.read(m), !k.isEmpty { SmallKey.set(k, m.url) }; hasKey = SmallKey.get(m.url) != nil; go() } } }.fixedSize() } }
        TextField("Address", text: Binding { p.url } set: { r.cfg.small.url = $0; r.cfg.small.sure = 0 }, prompt: Text("http://localhost:11434 or https://…"))
        if s.models.count > 1 { Picker("Model", selection: Binding { p.model } set: { r.cfg.small.model = $0; r.cfg.small.sure = 0 }) { if !s.models.contains(p.model) { Text(p.model.isEmpty ? "Pick one" : p.model).tag(p.model) }; ForEach(s.models, id: \.self) { Text($0).tag($0) } } }
        else { TextField("Model", text: Binding { p.model } set: { r.cfg.small.model = $0; r.cfg.small.sure = 0 }, prompt: Text("Empty: I look for it")) }
        SecureField("Key", text: $key, prompt: Text(hasKey ? "Saved in your Keychain" : "Only if the server needs one"))
        outcome
        if let a = Address.place(p.url), a == .outside { Text("This server is not yours, as far as I can see. Every short sentence goes there first.").font(.callout).foregroundStyle(.orange) }
    }
    /// Trying it, and what came out.
    @ViewBuilder private var outcome: some View {
        if let x = s.trying { LabeledContent("Trying it with sentences I know") { ProgressView(value: x).frame(width: 120); Button("Stop") { s.stopTrying() } } }
        else {
            HStack(alignment: .top) {
                if let v = s.verdict { Text(v.text).font(.callout).foregroundStyle(v.ok ? Color.secondary : .red).fixedSize(horizontal: false, vertical: true) }
                else if p.sure > 0 { Label("In use", systemImage: "checkmark.circle.fill").foregroundStyle(.green) }
                else { Text("Not in use yet. I try it first, with 94 sentences I know.").font(.callout).foregroundStyle(.secondary) }
                Spacer(); if hasKey, p.from == "server" { Button("Remove key") { SmallKey.set("", p.url); hasKey = false; r.cfg.small.sure = 0 } }
                Button("Try it") { go() }.disabled(p.from == "server" && p.url.trimmed.isEmpty)
            }
        }
    }
    private func go() {
        if p.from == "server", !key.trimmed.isEmpty { if let t = SmallKey.set(key, p.url) { s.verdict = (false, t); return }; key = ""; hasKey = true }
        let was = p; s.check(was) { if r.cfg.small == was { r.cfg.small = $0 } }
    }
}

/// Settings, General: the model that finds things by their looks. Yours to get or leave.
struct EyesView: View {
    @ObservedObject private var e = Eyes.shared
    var body: some View {
        Section {
            if e.here { LabeledContent { Button("Delete the files") { e.remove() } } label: { Label("Ready", systemImage: "checkmark.circle.fill").foregroundStyle(.green); Text("Holo 3.1 4B, runs on this Mac only.") } }
            else if let x = e.part { LabeledContent("Getting it") { ProgressView(value: x).frame(width: 120); Button("Stop") { e.stopGetting() } } }
            else { LabeledContent { Button("Get it, 3.4 GB") { e.get() } } label: { Text("Holo 3.1 4B"); Text("Free. Pictures of your windows stay on this Mac.") } }
            if !e.trouble.isEmpty { Text(e.trouble).font(.callout).foregroundStyle(.red) }
        } header: { Text("Sharp eyes") } footer: { Text("Finds buttons that have no name: tools in a photo app, clips in a video, spots in a drawing. Takes about 4 GB of memory while he uses it, and gives it back after two quiet minutes.").font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    }
}

/// The first page a new user sees: everything Ronin is made of, and that each part is your choice.
struct StartPage: View {
    @ObservedObject var r: Ronin
    @Binding var page: SettingsView.Page?
    @State private var allowed = Screen.permissions()
    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 4) { Text("Welcome. You choose what Ronin runs on.").font(.headline); Text("Each part can be changed at any time. Only a brain is needed.").foregroundStyle(.secondary) }
            part("1. Brain", r.cfg.minds.isEmpty ? "Understands you and does the work. A login you have, a key, or a model of your own." : r.cfg.minds.map(\.name).joined(separator: ", "), !r.cfg.minds.isEmpty, .brain)
            part("2. Voice and ears", r.cfg.speak ? "He speaks. The voice can be his, your Mac's or your own server's." : "He listens on this Mac and answers in writing. He can also speak, with the voice you like.", true, .voice)
            if Packs.has("T3 Code") { part("3. Coding", T3.workers().isEmpty ? "Not needed. With T3 Code he can hand big jobs to Claude, ChatGPT and others." : "Big jobs go to the programs you have in T3 Code.", !T3.workers().isEmpty, .coding) }
        }
        SmallModelView(r: r)
        EyesView()
        Section { ForEach(allowed, id: \.name) { p in LabeledContent(p.name) { if p.ok { Label("Allowed", systemImage: "checkmark.circle.fill").foregroundStyle(.green) } else { Button("Allow…") { p.ask() } } } }
        } header: { Text("What macOS lets him do") }
        Section { HStack { Text(r.cfg.minds.isEmpty ? "Without a brain he only does simple things." : "Tap ⌃⌥Space to open him.").foregroundStyle(.secondary); Spacer(); Button("Done") { r.cfg.welcomed = true; page = r.cfg.minds.isEmpty ? .brain : .general }.keyboardShortcut(.defaultAction) } }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in allowed = Screen.permissions() }
    }
    private func part(_ t: String, _ about: String, _ ok: Bool, _ to: SettingsView.Page) -> some View {
        LabeledContent { Button(ok ? "Change…" : "Choose…") { page = to } } label: { Label(t, systemImage: ok ? "checkmark.circle.fill" : "circle").foregroundStyle(ok ? Color.primary : .secondary); Text(about) }
    }
}
