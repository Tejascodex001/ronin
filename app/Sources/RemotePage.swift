import CoreImage.CIFilterBuiltins
import SwiftUI

/// Settings, Phone: the switch, connecting a phone, and the phones that may give commands.
struct RemotePage: View {
    @ObservedObject var m = Remote.shared
    var body: some View {
        Section {
            Toggle(isOn: Binding { m.kept.on } set: { m.turn($0) }) { Text("Give commands from my phone"); Text("Straight from the phone to this Mac over Tailscale, with no server in between.") }
            if m.kept.on { if let p = m.place { LabeledContent("Listening") { Label(p, systemImage: "checkmark.circle.fill").foregroundStyle(.green).textSelection(.enabled) } } else { Text(m.trouble.isEmpty ? "Starting…" : m.trouble).font(.callout).foregroundStyle(.orange) }
                Toggle(isOn: Binding { m.kept.awake } set: { m.keepAwake($0) }) { Text("Keep this Mac awake for it"); Text("A sleeping Mac can't be reached. The screen may still go dark. Closing the lid still puts it to sleep.") } }
        } footer: { foot("Phone and Mac need Tailscale, signed in to the same network. If macOS asks whether Ronin may accept incoming connections, allow it.") }
        if m.kept.on, m.place != nil {
            Section {
                if let c = m.code, let l = m.link { TimelineView(.periodic(from: .now, by: 1)) { t in let left = Int(c.until.timeIntervalSince(t.date))
                    HStack(alignment: .top, spacing: 16) {
                        if let q = RemotePage.square(l) { Image(nsImage: q).interpolation(.none).resizable().frame(width: 168, height: 168).padding(8).background(.white, in: RoundedRectangle(cornerRadius: 10)).accessibilityLabel("Code to scan with the phone") }
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Point the phone's camera at this and open the link.")
                            Text("Or open \(m.place ?? "") in the phone's browser and type:").foregroundStyle(.secondary)
                            Text(RemotePage.spaced(c.text)).font(.system(.title3, design: .monospaced).weight(.semibold)).textSelection(.enabled)
                            Text(left > 0 ? "Works once, for \(left / 60):\(String(format: "%02d", left % 60)) more" : "Run out. Make a new one.").font(.callout).foregroundStyle(.secondary).monospacedDigit()
                            Button("Cancel") { m.endCode() }
                        }
                    }
                } } else { LabeledContent { Button("Connect a phone…") { m.newCode() } } label: { if let f = m.fresh { Label("\(f) is connected", systemImage: "checkmark.circle.fill").foregroundStyle(.green) } else { Text("Any phone with a browser") } } }
            } header: { Text("Connect a phone") } footer: { foot("Whoever has this code can give commands to this Mac, so don't send it to anybody.") }
        }
        if !m.kept.devices.isEmpty { Section { ForEach(m.kept.devices) { d in HStack { VStack(alignment: .leading, spacing: 2) { Text(d.name); Text("Used \(d.seen.formatted(.relative(presentation: .named)))").font(.callout).foregroundStyle(.secondary) }; Spacer(); Button("Remove") { m.remove(d.id) } } }
        } header: { Text("Connected phones") } footer: { foot("They can say what you can say at the panel, and answer Yes or No. Lost a phone? Remove it here. One that isn't used for 30 days has to be connected again.") } }
    }
    private func foot(_ t: String) -> some View { Text(t).font(.callout).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading) }
    static func spaced(_ c: String) -> String { stride(from: 0, to: c.count, by: 4).map { String(c.dropFirst($0).prefix(4)) }.joined(separator: "-") }
    static func square(_ t: String) -> NSImage? {
        let f = CIFilter.qrCodeGenerator(); f.message = Data(t.utf8); f.correctionLevel = "M"; guard let o = f.outputImage, let c = CIContext().createCGImage(o, from: o.extent) else { return nil }
        return NSImage(cgImage: c, size: o.extent.size)
    }
}
