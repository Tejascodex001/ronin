import SwiftUI

struct SettingsView: View {
    @ObservedObject var r: Ronin
    let accounts = T3.accounts()
    private func who(_ t: String, _ b: Binding<String>) -> some View { Picker(t, selection: b) { ForEach(accounts) { Text($0.name).tag($0.id) }; if !accounts.contains(where: { $0.id == b.wrappedValue }) { Text("Missing: \(b.wrappedValue)").tag(b.wrappedValue) } } }
    private func model(_ b: Binding<String>) -> some View { Picker("Model", selection: b) { ForEach(Claude.models, id: \.0) { Text($0.1).tag($0.0) }; if !Claude.models.contains(where: { $0.0 == b.wrappedValue }) { Text(b.wrappedValue).tag(b.wrappedValue) } } }
    private func ask(_ t: String, _ b: Binding<String>) -> some View { Picker(t, selection: b) { Text("Never").tag("never"); Text("Only for serious things").tag("serious"); Text("Always").tag("always") } }
    var body: some View {
        Form {
            Section { Toggle("Use DeepSeek on the DGX", isOn: $r.cfg.brainOn); Toggle("Use Claude when DeepSeek is off or unreachable", isOn: $r.cfg.claudeBackup)
                who("Which Claude", $r.cfg.claude).disabled(!r.cfg.claudeBackup); model($r.cfg.claudeModel).disabled(!r.cfg.claudeBackup)
            } header: { Text("Brain") } footer: { Text("When Claude answers, what you say and what Ronin reads for you goes to Anthropic under that account.").font(.caption).foregroundStyle(.secondary) }
            Section { ask("DeepSeek", $r.cfg.askDeep); ask("Claude", $r.cfg.askClaude)
            } header: { Text("Ask me for a Yes") } footer: { Text("Serious things are deleting, sending, buying, replacing files and running commands that change something. Whatever you pick, he always asks before opening a port, sending files away or running a script straight from the internet, and never runs commands that could damage macOS, weaken its security or read your passwords.").font(.caption).foregroundStyle(.secondary) }
            Section { who("Which Claude", $r.cfg.coder); model($r.cfg.coderModel)
            } header: { Text("Coding jobs in T3 Code") } footer: { Text("Used for new threads. An existing thread keeps its own Claude. Ronin always asks which project and thread.").font(.caption).foregroundStyle(.secondary) }
            Section("Voice") { Toggle("Speak out loud", isOn: $r.cfg.speak); Picker("Voice", selection: $r.cfg.voice) { Text("A: deepest").tag(6); Text("B: deep").tag(9); Text("C: higher, faster").tag(7) }; Toggle("Metallic edge", isOn: $r.cfg.metallic)
                Button("Hear it") { r.voice.stop(); r.voice.say("This is how I sound now.", r.cfg) } }
            Section { Toggle("Microphone on when I open him", isOn: $r.cfg.listen)
                ForEach(Screen.permissions(), id: \.name) { p in HStack { Text(p.name); Spacer(); if p.ok { Text("Allowed").foregroundStyle(.secondary) } else { Button("Allow…") { p.ask() } } } }
            } header: { Text("Hands-free and screen") } footer: { Text("Hands-free: he hears everything said near the Mac until you close him, and shows answers instead of speaking. Accessibility lets him read, click and type in any open app, also behind the one you are using. Screen Recording lets him see pictures. He never opens password apps, and only reads Terminal and T3 Code.").font(.caption).foregroundStyle(.secondary) }
        }.formStyle(.grouped).frame(width: 440, height: 760)
    }
}
