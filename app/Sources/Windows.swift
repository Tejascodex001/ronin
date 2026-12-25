import AppKit
import SwiftUI
import WebKit

/// Serves the character's page and model from inside the app.
final class Files: NSObject, WKURLSchemeHandler {
    let root: URL; init(_ r: URL) { root = r }
    func webView(_ w: WKWebView, start t: WKURLSchemeTask) {
        guard let u = t.request.url, let d = try? Data(contentsOf: root.appending(path: u.lastPathComponent), options: .mappedIfSafe) else { t.didFailWithError(URLError(.fileDoesNotExist)); return }
        let type = ["html": "text/html; charset=utf-8", "js": "text/javascript", "glb": "model/gltf-binary"][u.pathExtension] ?? "application/octet-stream"
        t.didReceive(HTTPURLResponse(url: u, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": type, "Content-Length": "\(d.count)"])!); t.didReceive(d); t.didFinish()
    }
    func webView(_ w: WKWebView, stop t: WKURLSchemeTask) {}
}

/// Ronin himself: a see-through window in the corner that lets clicks pass.
@MainActor final class Avatar: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    let panel: NSPanel, web: WKWebView
    private(set) var status = "loading"; private var look: Timer?, last = CGPoint.zero, mood = "idle"
    init(root: URL) {
        let c = WKWebViewConfiguration(); c.setURLSchemeHandler(Files(root), forURLScheme: "ronin"); c.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 340, height: 460), configuration: c); web.setValue(false, forKey: "drawsBackground"); web.underPageBackgroundColor = .clear
        panel = NSPanel(contentRect: web.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        super.init()
        panel.isOpaque = false; panel.backgroundColor = .clear; panel.hasShadow = false; panel.level = .statusBar; panel.ignoresMouseEvents = true; panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]; panel.contentView = web
        c.userContentController.add(self, name: "ronin"); web.navigationDelegate = self; load(); place()
        look = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.watch() } }; look?.tolerance = 0.1
    }
    private func load() { web.load(URLRequest(url: URL(string: "ronin://app/index.html")!)) }
    func place() { guard let s = NSScreen.main?.visibleFrame else { return }; panel.setFrameOrigin(NSPoint(x: s.maxX - 340, y: s.minY)) }
    func show(_ v: Bool) { v ? panel.orderFrontRegardless() : panel.orderOut(nil); js("visible(\(v))") }
    func js(_ s: String) { web.evaluateJavaScript("window.ronin&&window.ronin.\(s);0", completionHandler: nil) }
    func state(_ m: String) { mood = m; js("state('\(m)')") }
    /// He follows the pointer with his head.
    private func watch() {
        let m = NSEvent.mouseLocation; guard panel.isVisible, hypot(m.x - last.x, m.y - last.y) > 12 else { return }; last = m
        let f = panel.frame, w = NSScreen.main?.frame.width ?? 1500; js("look(\((m.x - f.midX) / (w * 0.5)),\((m.y - f.midY) / 500))")
    }
    func userContentController(_ u: WKUserContentController, didReceive m: WKScriptMessage) { status = "\(m.body)"; js("state('\(mood)')") }
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { load() }
}

final class KeyPanel: NSPanel { override var canBecomeKey: Bool { true }; var onEscape: (() -> Void)?; override func cancelOperation(_ s: Any?) { onEscape?() } }

/// The card beside him: your words, his answer, results, Yes/No and the typing box.
struct Card: View {
    @ObservedObject var r: Ronin; @FocusState private var focus: Bool
    private let red = Color(red: 1, green: 0.27, blue: 0.2)
    private var status: String { switch r.mood { case .listening: "Listening"; case .thinking: "Thinking"; case .working: "Working"; case .speaking: "Speaking"; case .asking: "Needs your OK"; case .idle: "Ronin" } }
    var body: some View {
        VStack { Spacer(minLength: 0)
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 7) { Circle().fill(r.mood == .idle ? .white.opacity(0.35) : red).frame(width: 7, height: 7); Text(status).font(.system(size: 11, weight: .semibold)).foregroundStyle(.white.opacity(0.6)); Spacer()
                    Button { r.close() } label: { Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).foregroundStyle(.white.opacity(0.5)).frame(width: 22, height: 22).contentShape(Rectangle()) }.buttonStyle(.plain).accessibilityLabel("Close") }
                if !r.you.isEmpty { Text(r.you).font(.system(size: 13)).foregroundStyle(.white.opacity(0.6)).fixedSize(horizontal: false, vertical: true) }
                ForEach(Array(r.steps.suffix(4).enumerated()), id: \.offset) { _, s in Label(s, systemImage: "chevron.right").font(.system(size: 11, design: .monospaced)).foregroundStyle(red.opacity(0.9)).lineLimit(1) }
                if !r.reply.isEmpty { ScrollView { Text(r.reply).font(.system(size: 15, weight: .medium)).foregroundStyle(.white).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 170).fixedSize(horizontal: false, vertical: true) }
                if !r.hits.isEmpty { VStack(alignment: .leading, spacing: 2) { ForEach(r.hits.prefix(5)) { h in
                    Button { r.pick(h) } label: { VStack(alignment: .leading, spacing: 1) { Text(h.title).font(.system(size: 12, weight: .semibold)).foregroundStyle(.white).lineLimit(1)
                        Text(h.isFile ? h.note : URL(string: h.target)?.host() ?? h.target).font(.system(size: 10.5)).foregroundStyle(.white.opacity(0.5)).lineLimit(1).truncationMode(.middle) }.padding(.vertical, 4).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()) }.buttonStyle(.plain) } } }
                if let a = r.ask { VStack(alignment: .leading, spacing: 8) { Text(a.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(.white)
                    ScrollView { Text(a.detail).font(.system(size: 11.5, design: .monospaced)).foregroundStyle(.white.opacity(0.85)).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 120).fixedSize(horizontal: false, vertical: true)
                    HStack { Button("Yes") { r.decide(true) }.buttonStyle(.borderedProminent).tint(red); Button("No") { r.decide(false) }.buttonStyle(.bordered) } }.padding(10).background(red.opacity(0.14), in: RoundedRectangle(cornerRadius: 10)) }
                if r.typing { TextField("", text: $r.draft, prompt: Text("Tell Ronin what to do").foregroundStyle(.white.opacity(0.45))).textFieldStyle(.plain).font(.system(size: 14)).foregroundStyle(.white).focused($focus)
                    .padding(.horizontal, 10).padding(.vertical, 8).background(.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 8)).onSubmit { let t = r.draft; r.draft = ""; r.handle(t) }.onAppear { focus = true } }
            }.padding(14).frame(width: 320, alignment: .leading).background(Color(red: 0.06, green: 0.06, blue: 0.075).opacity(0.94), in: RoundedRectangle(cornerRadius: 16)).environment(\.colorScheme, .dark)
        }.padding(10).frame(width: 340, height: 560)
    }
}
