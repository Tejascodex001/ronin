import AppKit
import WebKit

/// Tries out a web page the way a person does: opens it, clicks, types, and notes every error the page itself reports.
/// Its browser is Ronin's own, out of sight, and holds none of the user's sign-ins.
@MainActor final class Tester: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
    static let shared = Tester()
    private(set) var web: WKWebView?; private var window: NSWindow?, drop: Task<Void, Never>?
    var phone = false, status = 0, failed = "", notes: [(String, Int)] = [], open = 0, root: URL?
    /// Addresses inside the user's own network that they said Yes to.
    var agreed: Set<String> = []

    static func use(_ a: Args, _ b: Brain) async -> String { await shared.go(a, b) }
    func close() { drop?.cancel(); web?.stopLoading(); web?.configuration.userContentController.removeAllScriptMessageHandlers(); web = nil; window?.close(); window = nil; notes = []; agreed = []; root = nil }

    // MARK: the job
    private func go(_ a: Args, _ b: Brain) async -> String {
        drop?.cancel(); defer { drop = Task { try? await Task.sleep(for: .seconds(900)); if !Task.isCancelled { close() } } }
        let size = a.text("size").lowercased(), small = size.isEmpty ? phone : size.hasPrefix("ph") || size.hasPrefix("mob"), turn = small != phone; phone = small
        var said = "", steps = a.list("steps")
        if !a.text("url").isEmpty {
            guard let u = address(a.text("url")) else { return "That is not a web address or a page file." }
            if let no = await refuse(u, b) { return no }
            b.ronin.step("Testing \(u.isFileURL ? u.lastPathComponent : u.host().map { $0 + (u.port.map { ":\($0)" } ?? "") } ?? "the page")\(small ? ", phone size" : "")")
            notes = []; await visit(u)
            if !failed.isEmpty { return "The page did not open: \(failed)" + (Servers.all.isEmpty && ["localhost", "127.0.0.1"].contains(u.host() ?? "") ? " No server that I started is running." : "") }
        } else {
            guard let w = web, w.url != nil else { return "Give the url of the page to test." }
            if turn { b.ronin.step("Switching to \(small ? "phone" : "computer") size"); shape(w); notes = []; w.reload(); await settle(20) } else { b.ronin.step(steps.isEmpty ? "Looking at the page" : "Trying the page") }
        }
        guard let w = web else { return "Stopped." }
        b.sawOutside = true; let home = local(w.url); if home { b.sawPrivate = true }
        if !home, b.sawPrivate, steps.contains(where: { s in let d = s.text("do").lowercased(); return d == "type" || d == "select" || d == "press" && (s.text("keys") + s.text("text")).count == 1 }) {
            guard await b.ronin.confirm("Fill in this page?", "On \(w.url?.host() ?? "the page"):\n" + steps.filter { !$0.body("text").isEmpty }.map { "\($0.text("name").isEmpty ? $0.text("number") : $0.text("name")): \($0.body("text").prefix(200))" }.joined(separator: "\n"), always: true) else { return Tools.no }
        }
        if steps.count > 25 { steps = Array(steps.prefix(25)); said += "(Only the first 25 steps.)\n" }
        for (i, s) in steps.enumerated() {
            if Task.isCancelled { return "Stopped by the user." }
            let (ok, r) = await step(s, w); said += "\(i + 1). \(r)\n"
            if !ok { if i + 1 < steps.count { said += "Stopped there; \(steps.count - i - 1) steps not done.\n" }; break }
        }
        if Task.isCancelled { return "Stopped by the user." }
        guard let d = await ask(w, "return JSON.stringify(__ronin.report(small,fresh))", ["small": phone, "fresh": !a.text("url").isEmpty || turn]), let j = (try? JSONSerialization.jsonObject(with: Data(d.utf8))) as? [String: Any] else { return said + "The page can't be read right now." }
        if a.yes("picture") { if b.sees { b.picture = await shot(w) } else { said += "(No picture: you can't see pictures.)\n" } }
        var bad = notes.map { $0.0 + ($0.1 > 1 ? " (\($0.1) times)" : "") }; notes = []; bad += j["problems"] as? [String] ?? []
        if !failed.isEmpty { bad.insert("A page did not open: \(failed)", at: 0); failed = "" }; if status >= 400 { bad.insert("The server answered with error \(status).", at: 0) }
        if open > 0 { bad.append("\(open) request\(open == 1 ? " is" : "s are") still waiting for an answer.") }
        let list = j["items"] as? [String] ?? [], text = j["text"] as? String ?? ""
        return (said.isEmpty ? "" : "Steps:\n\(said)\n") + "Page: \(w.title ?? "") \(w.url?.absoluteString ?? "") (\(phone ? "phone, 390 by 844" : "computer, 1280 by 800"))\n"
            + (bad.isEmpty ? "The page reported no errors" + (steps.isEmpty ? "" : " during these steps") + ", and nothing sticks out sideways. That says nothing about whether it does the right thing: compare what it shows with what it should show.\n" : "Problems seen:\n" + bad.prefix(25).map { "- \($0)" }.joined(separator: "\n") + "\n")
            + "\nControls:\n" + (list.isEmpty ? "(none)" : list.joined(separator: "\n")) + "\n\nText:\n" + (text.isEmpty ? "(The page shows no text.)" : text)
    }

    /// Opens an address that is allowed already. `failed` says why it did not come.
    func visit(_ u: URL) async {
        let w = view(); shape(w); await Web.wall(w, up: !local(u)); failed = ""; status = 0; open = 0
        if u.isFileURL { root = Mac.project(u) ?? u.deletingLastPathComponent(); w.loadFileURL(u, allowingReadAccessTo: root!) } else { root = nil; w.load(URLRequest(url: u, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 25)) }
        await settle(30); if failed.isEmpty, w.url == nil || w.url?.scheme == "about" { failed = "no answer from that address." }
    }
    func step(_ s: Args, _ w: WKWebView) async -> (Bool, String) {
        let what = s.text("do").lowercased(), name = s.text("name"), text = s.body("text"), n = s.int("number") ?? 0
        if what == "wait" {
            let t0 = Date(), most = Double(min(20, max(1, s.int("seconds") ?? (text.isEmpty ? 2 : 10))))
            while Date().timeIntervalSince(t0) < most, !Task.isCancelled {
                if !text.isEmpty, await ask(w, "return String(document.body.innerText.toLowerCase().includes(t.toLowerCase()))", ["t": text]) == "true" { return (true, "\"\(text)\" is on the page.") }
                try? await Task.sleep(for: .milliseconds(250))
            }
            return text.isEmpty ? (true, "Waited \(Int(most)) seconds.") : (false, "\"\(text)\" did not come up within \(Int(most)) seconds.")
        }
        if what == "back" { guard w.canGoBack else { return (false, "There is no page to go back to.") }; w.goBack(); await settle(15); return (true, "Went back.") }
        guard ["click", "type", "select", "press", "scroll"].contains(what) else { return (false, "\"\(what)\" is not a step. Use click, type, select, press, scroll, wait or back.") }
        let before = await ask(w, "return __ronin.mark()[0]"), count = notes.reduce(0) { $0 + $1.1 }
        guard let r = await ask(w, "return JSON.stringify(__ronin.act(what,number,name,text))", ["what": what, "number": n, "name": name, "text": what == "press" ? (s.text("keys").isEmpty ? text : s.text("keys")) : what == "scroll" ? (s.text("direction").isEmpty ? text : s.text("direction")) : text]), let j = (try? JSONSerialization.jsonObject(with: Data(r.utf8))) as? [String: Any], let words = j["said"] as? String else {
            await settle(8); return (true, "Did \(what)\(name.isEmpty ? "" : " \"\(name)\""); the page went on to \(w.url?.absoluteString ?? "another page").") }
        guard j["ok"] as? Bool == true else { return (false, words) }
        await settle(8)
        guard ["click", "press", "select"].contains(what) else { return (true, words) }
        let after = await ask(w, "return __ronin.mark()[0]"), box = what == "click" ? await ask(w, "return __ronin.mark()[1]") ?? "" : ""
        return (true, words + (before == after && box.isEmpty && notes.reduce(0, { $0 + $1.1 }) == count ? " NOTHING on the page changed after it." : ""))
    }
    /// Waits until the page is loaded and stops changing.
    func settle(_ most: Double) async {
        let t0 = Date(); try? await Task.sleep(for: .milliseconds(150))
        var ready: Date?   // a clock or an animation never stops changing: then two seconds are enough
        while Date().timeIntervalSince(t0) < most, !Task.isCancelled, failed.isEmpty {
            if let w = web, !w.isLoading { if ready == nil { ready = Date() }; if Date().timeIntervalSince(ready!) > (open > 0 ? 5 : 2) { return } } else { ready = nil }
            if let w = web, !w.isLoading, let q = await ask(w, "return String(__ronin.quiet())").flatMap(Double.init), q > (open > 0 ? 2500 : 300) { return }
            try? await Task.sleep(for: .milliseconds(80))
        }
    }
    func ask(_ w: WKWebView, _ js: String, _ a: [String: Any] = [:]) async -> String? { (try? await w.callAsyncJavaScript(js, arguments: a, in: nil, contentWorld: .defaultClient)) as? String }
    private func shot(_ w: WKWebView) async -> Data? {
        guard let i = try? await w.takeSnapshot(configuration: nil), let t = i.tiffRepresentation, let r = NSBitmapImageRep(data: t) else { return nil }; return r.representation(using: .jpeg, properties: [.compressionFactor: 0.75])
    }

    // MARK: which pages
    func address(_ s: String) -> URL? {
        if s.hasPrefix("/") || s.hasPrefix("~") { return Mac.path(s) }; if s.lowercased().hasPrefix("file:") { return URL(string: s).map { Mac.path($0.path(percentEncoded: false)) } }
        if s.groups("^https?://") != nil { return URL(string: s) }
        if s.groups("^(localhost|127\\.0\\.0\\.1|\\[::1\\])(:\\d+)?(/|$)") != nil { return URL(string: "http://" + s) }
        return s.contains(".") && !s.contains(" ") ? URL(string: "https://" + s) : nil
    }
    func local(_ u: URL?) -> Bool { guard let u else { return false }; return u.isFileURL || Servers.mine(u) || agreed.contains(key(u)) }
    private func key(_ u: URL) -> String { (u.host() ?? "") + ":\(u.port ?? (u.scheme == "https" ? 443 : 80))" }
    private func inside(_ u: URL) async -> Bool { let h = u.host() ?? ""; return await Task.detached { Web.isPrivate(h) }.value }
    func refuse(_ u: URL, _ b: Brain) async -> String? {
        if u.isFileURL { return !Overdrive.on && !u.path.hasPrefix(NSHomeDirectory() + "/") || Mac.hiddenFromModel(u.path) ? "I can only open page files in the user's own folders." : FileManager.default.fileExists(atPath: u.path) ? nil : "That file isn't there." }
        guard Web.allowed(u) else { return "I can only open http, https and page files." }
        if local(u) { return nil }
        if await inside(u) {
            guard await b.ronin.confirm("Test a page inside your network?", "\(u.absoluteString)\n\nI didn't start this server myself.", always: true) else { return Tools.no }
            agreed.insert(key(u)); return nil
        }
        return await b.mayOpen(u) ? nil : Tools.no
    }
    func webView(_ w: WKWebView, decidePolicyFor a: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let u = a.request.url else { return .cancel }; let s = u.scheme ?? ""
        if ["about", "blob", "data"].contains(s) { return .allow }
        if u.isFileURL { return root.map { Mac.path(u.path(percentEncoded: false)).path.hasPrefix($0.path + "/") } == true && !Mac.hiddenFromModel(Mac.path(u.path(percentEncoded: false)).path) ? .allow : .cancel }
        guard Web.allowed(u) else { note("A link opens another app (\(u.absoluteString.prefix(80))). Not followed here."); return .cancel }
        if local(u) { return .allow }; if a.navigationType == .formSubmitted, w.url?.isFileURL == true { note("The form sends what was typed to \(u.host() ?? "another computer"). Not sent from a page file."); return .cancel }
        if await inside(u) { note("The page wanted to go to \(u.absoluteString.prefix(120)), inside the network. Not followed."); return .cancel }
        return .allow
    }
    func webView(_ w: WKWebView, decidePolicyFor r: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        if r.isForMainFrame { status = (r.response as? HTTPURLResponse)?.statusCode ?? 0 }
        if r.canShowMIMEType, (r.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition")?.lowercased().hasPrefix("attachment") != true { return .allow }
        note("The page started a download: \(r.response.suggestedFilename ?? "a file"). Not saved here."); return .cancel
    }
    func webView(_ w: WKWebView, didStartProvisionalNavigation n: WKNavigation!) { open = 0 }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { fail(e) }
    func webView(_ w: WKWebView, didFail n: WKNavigation!, withError e: Error) { fail(e) }
    private func fail(_ e: Error) { let c = (e as NSError).code; if c != NSURLErrorCancelled, c != 102, c != 204 { failed = e.localizedDescription } }
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { failed = "the page crashed or used too much memory." }
    func webView(_ w: WKWebView, respondTo c: URLAuthenticationChallenge) async -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        if ["localhost", "127.0.0.1"].contains(c.protectionSpace.host), let t = c.protectionSpace.serverTrust { return (.useCredential, URLCredential(trust: t)) }; return (.performDefaultHandling, nil)
    }

    // MARK: what the page does
    func note(_ s: String) { if let i = notes.firstIndex(where: { $0.0 == s }) { notes[i].1 += 1 } else if notes.count < 60 { notes.append((s, 1)) } }
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        guard let l = m.body as? [String], l.count == 2 else { return }
        if l[0] == "+" { open += 1 } else if l[0] == "-" { open = max(0, open - 1) } else { note("\(l[0]): \(l[1])") }
    }
    func webView(_ w: WKWebView, runJavaScriptAlertPanelWithMessage m: String, initiatedByFrame f: WKFrameInfo) async { note("The page showed a message: \"\(m.prefix(300))\" (OK pressed)") }
    func webView(_ w: WKWebView, runJavaScriptConfirmPanelWithMessage m: String, initiatedByFrame f: WKFrameInfo) async -> Bool { note("The page asked: \"\(m.prefix(300))\" (OK pressed)"); return true }
    func webView(_ w: WKWebView, runJavaScriptTextInputPanelWithPrompt p: String, defaultText t: String?, initiatedByFrame f: WKFrameInfo) async -> String? { let s = t?.isEmpty == false ? t! : "test"; note("The page asked: \"\(p.prefix(300))\" (answered \"\(s)\")"); return s }
    func webView(_ w: WKWebView, runOpenPanelWith p: WKOpenPanelParameters, initiatedByFrame f: WKFrameInfo) async -> [URL]? { note("The page asked for a file to upload. Not given here."); return nil }
    func webView(_ w: WKWebView, decideMediaCapturePermissionsFor o: WKSecurityOrigin, initiatedBy f: WKFrameInfo, type: WKMediaCaptureType) async -> WKPermissionDecision { note("The page asked for the camera or microphone. Refused here."); return .deny }
    func webView(_ w: WKWebView, createWebViewWith c: WKWebViewConfiguration, for a: WKNavigationAction, windowFeatures f: WKWindowFeatures) -> WKWebView? {
        note("The page opened a new window: \(a.request.url?.absoluteString.prefix(160) ?? "")"); if a.request.url != nil { w.load(a.request) }; return nil
    }

    // MARK: the browser
    func shape(_ w: WKWebView) {
        let s = phone ? NSSize(width: 390, height: 844) : NSSize(width: 1280, height: 800); window?.setContentSize(s); w.setFrameSize(s)
        w.customUserAgent = phone ? "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1" : Web.agent
    }
    private func view() -> WKWebView {
        if let web { return web }
        let c = WKWebViewConfiguration(); c.websiteDataStore = .nonPersistent(); c.mediaTypesRequiringUserActionForPlayback = .all
        c.userContentController.addUserScript(WKUserScript(source: Tester.recorder, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
        c.userContentController.addUserScript(WKUserScript(source: Tester.hands, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .defaultClient))
        c.userContentController.add(self, contentWorld: .page, name: "ronin")
        let r = NSRect(x: 0, y: 0, width: 1280, height: 800), w = WKWebView(frame: r, configuration: c), n = NSWindow(contentRect: r.offsetBy(dx: -30_000, dy: -30_000), styleMask: .borderless, backing: .buffered, defer: false)
        w.navigationDelegate = self; w.uiDelegate = self
        // Out of sight a page counts as hidden and its timers and drawing stop. This keeps it awake.
        let off = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
        if w.responds(to: off), let m = class_getInstanceMethod(WKWebView.self, off) { typealias F = @convention(c) (AnyObject, Selector, Bool) -> Void; unsafeBitCast(method_getImplementation(m), to: F.self)(w, off, false) }
        n.isReleasedWhenClosed = false; n.ignoresMouseEvents = true; n.isExcludedFromWindowsMenu = true; n.collectionBehavior = [.stationary, .ignoresCycle, .transient, .canJoinAllSpaces]; n.contentView = w; n.orderBack(nil)
        web = w; window = n; return w
    }

    /// Runs inside the page before its own code, and passes on what goes wrong.
    private static let recorder = #"""
    (()=>{const h=webkit.messageHandlers.ronin,say=(k,t)=>{try{h.postMessage([k,String(t).slice(0,400)])}catch(e){}},
    words=v=>{try{return v instanceof Error?(v.name+': '+v.message):typeof v==='object'&&v?JSON.stringify(v):String(v)}catch(e){return String(v)}},
    short=u=>{try{const x=new URL(u,location.href);return x.origin===location.origin?x.pathname+x.search:x.href}catch(e){return String(u)}};
    addEventListener('error',e=>{const t=e.target;if(t&&t!==window&&t.tagName)say('File not loaded',t.tagName.toLowerCase()+' '+short(t.src||t.href||''));
      else say('JavaScript error',e.message+(e.filename?' ('+short(e.filename)+':'+e.lineno+')':''))},true);
    addEventListener('unhandledrejection',e=>say('JavaScript error, not caught in a promise',words(e.reason)));
    addEventListener('invalid',e=>{const t=e.target,l=t.labels&&t.labels[0];say('The browser held the form back',(l?l.innerText.trim():t.name||t.placeholder||t.id||t.type)+': '+t.validationMessage)},true);
    const ce=console.error;console.error=function(...a){say('Console error',a.map(words).join(' '));return ce.apply(this,a)};
    const f=window.fetch;if(f)window.fetch=function(i,o){const m=((o&&o.method)||(i&&i.method)||'GET').toUpperCase(),u=short(i&&i.url||i);say('+','');
      return f.apply(this,arguments).then(r=>{say('-','');if(!r.ok&&r.type!=='opaque')say('Failed request',m+' '+u+' answered '+r.status);return r},e=>{say('-','');if(!e||e.name!=='AbortError')say('Failed request',m+' '+u+': '+words(e));throw e})};
    const X=XMLHttpRequest.prototype,o=X.open,s=X.send;X.open=function(m,u){this.__r=m+' '+short(u);return o.apply(this,arguments)};
    X.send=function(){say('+','');let gone=false;this.addEventListener('abort',()=>gone=true);this.addEventListener('loadend',()=>{say('-','');if(!gone&&(this.status===0||this.status>=400))say('Failed request',this.__r+(this.status?' answered '+this.status:' got no answer'))});return s.apply(this,arguments)};
    })()
    """#
    /// Finds, clicks and types, in a world of its own next to the page's code.
    private static let hands = #"""
    (()=>{if(window.__ronin)return;let shown=[],n=0,last=performance.now();const born=Math.random(),seen=new WeakSet(),see=new MutationObserver(l=>{n+=l.length;last=performance.now()}),
    watch=r=>{if(!seen.has(r)){seen.add(r);see.observe(r,{subtree:true,childList:true,attributes:true,characterData:true})}};watch(document);
    const all=()=>{const out=[],go=r=>{for(const e of r.querySelectorAll('*')){out.push(e);if(e.shadowRoot){watch(e.shadowRoot);go(e.shadowRoot)}}};go(document);return out};
    const sel='a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=tab],[role=checkbox],[role=radio],[role=switch],[role=menuitem],[role=option],[role=combobox],[role=slider],[contenteditable=""],[contenteditable=true],[onclick]';
    const tidy=s=>(s||'').replace(/\s+/g,' ').trim(),txt=e=>e.matches('textarea,[contenteditable=""],[contenteditable=true]')||e.tagName==='INPUT'&&!/^(button|submit|reset|checkbox|radio|file|image|range|color)$/.test(e.type);
    const vis=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&e.checkVisibility({visibilityProperty:true,opacityProperty:false})};
    const box=e=>vis(e)?e:(e.labels&&[...e.labels].find(vis))||null;
    const items=()=>{const l=[];for(const e of all()){let k=e.matches(sel);
      if(!k&&e.children.length<6&&getComputedStyle(e).cursor==='pointer'&&!e.closest('a,button,label,summary,[role]')&&!(e.parentElement&&getComputedStyle(e.parentElement).cursor==='pointer')&&tidy(e.innerText).length<90)k=true;
      if(k&&box(e))l.push(e)}return l};
    const name=e=>{const by=e.getAttribute('aria-labelledby');return tidy(e.getAttribute('aria-label')||(by&&by.split(/\s+/).map(i=>{const x=e.getRootNode().getElementById(i);return x?x.innerText:''}).join(' '))
      ||(e.labels&&e.labels.length&&[...e.labels].map(l=>{const c=l.cloneNode(true);c.querySelectorAll('select,textarea,input,button').forEach(x=>x.remove());return c.textContent}).join(' '))||(/^(submit|button|reset)$/.test(e.type)&&e.tagName==='INPUT'&&e.value)||(!txt(e)&&e.tagName!=='SELECT'&&e.innerText)
      ||e.placeholder||e.title||(e.querySelector&&e.querySelector('img[alt],svg title')&&(e.querySelector('img[alt]')||{}).alt||tidy(e.querySelector&&e.querySelector('svg title')?e.querySelector('svg title').textContent:''))||e.name||e.id||'').slice(0,90)};
    const kind=e=>{const r=e.getAttribute('role');if(r)return r;if(txt(e))return e.type&&!/^(text|textarea)$/.test(e.type)?e.type+' box':'text box';if(e.tagName==='A')return'link';if(e.tagName==='SELECT')return'list';if(/^(checkbox|radio|range|file|color)$/.test(e.type))return e.type;if(e.tagName==='BUTTON'||e.tagName==='INPUT'||e.tagName==='SUMMARY')return'button';return'clickable'};
    const off=e=>e.matches(':disabled')||e.getAttribute('aria-disabled')==='true';
    const state=e=>{let s='';if(txt(e)){const v=e.value!==undefined?e.value:e.innerText;s=e.type==='password'?(v?' = (filled in)':' (empty)'):v?' = "'+tidy(v).slice(0,80)+'"':' (empty)'}
      else if(e.tagName==='SELECT')s=' = "'+tidy(e.selectedOptions[0]&&e.selectedOptions[0].text)+'", choices: '+[...e.options].slice(0,12).map(o=>tidy(o.text)).join(' / ')+(e.options.length>12?' / …':'');
      else if(/^(checkbox|radio)$/.test(e.type))s=e.checked?' (on)':' (off)';else if(e.type==='range')s=' = '+e.value;else for(const k of['checked','selected','expanded','pressed']){const v=e.getAttribute('aria-'+k);if(v)s+=' ('+k+': '+v+')'}
      return s+(off(e)?' (disabled)':'')};
    const tag=e=>e.tagName.toLowerCase()+(e.id?'#'+e.id:'')+(typeof e.className==='string'&&e.className.trim()?'.'+e.className.trim().split(/\s+/).slice(0,2).join('.'):'');
    const deep=(x,y)=>{let e=document.elementFromPoint(x,y);while(e&&e.shadowRoot){const i=e.shadowRoot.elementFromPoint(x,y);if(!i||i===e)break;e=i}return e};
    const up=(e,p)=>{for(;e;e=e.parentNode||e.host)if(e===p)return true;return false};
    const focused=()=>{let e=document.activeElement;while(e&&e.shadowRoot&&e.shadowRoot.activeElement)e=e.shadowRoot.activeElement;return e};
    const fire=(e,t,C,o)=>e.dispatchEvent(new C(t,Object.assign({bubbles:true,cancelable:true,composed:true,view:window},o)));
    const change=e=>{fire(e,'input',Event,{});fire(e,'change',Event,{})};
    // a box says it was changed when the user leaves it
    let typed=null;const leave=to=>{const a=focused();if(typed&&typed.e!==to){const t=typed;typed=null;if(t.e.isConnected&&!t.told)fire(t.e,'change',Event,{})}if(a&&a!==document.body&&a!==to&&!up(to,a))a.blur()};
    const find=(num,nm,want,what)=>{if(num){const e=shown[num-1];return e?e.isConnected?[e]:'Number '+num+' is no longer on the page.':'There is no number '+num+' in the last list.'}
      if(!nm)return'Give a name or a number.';const q=tidy(nm).toLowerCase(),l=items().filter(want||(()=>true)),t=l.map(e=>[e,name(e).toLowerCase().replace(/[*:]+$/,'').trim()]);const qq=q.replace(/[*:]+$/,'').trim();
      let r=t.filter(x=>x[1]===qq);if(!r.length)r=t.filter(x=>x[1].startsWith(qq));if(!r.length)r=t.filter(x=>x[1].includes(qq));
      if(!r.length){const m=all().filter(e=>!e.children.length&&tidy(e.innerText).toLowerCase()===q&&vis(e));if(m.length&&!want)return[m[0]];return'There is no '+(what==='type'?'text box':want?'list':'control')+' named "'+nm+'" on the page now.'}
      if(r.length>1&&new Set(r.map(x=>x[1])).size===1&&r[0][1]===qq)return[r[0][0],r.length];return r.length>1&&r[0][1]!==qq?'"'+nm+'" fits several: '+r.slice(0,6).map(x=>name(x[0])).join(' / ')+'. Give the full name.':[r[0][0]]};
    const act=(what,num,nm,text)=>{const no=s=>({ok:false,said:s}),yes=s=>({ok:true,said:s});
      if(what==='press'){const k=text.trim();if(!k)return no('Which key?');const parts=k.toLowerCase().split('+'),raw=parts.pop()||'+',mods={metaKey:parts.includes('cmd')||parts.includes('meta'),ctrlKey:parts.includes('ctrl')||parts.includes('control'),altKey:parts.includes('alt')||parts.includes('option'),shiftKey:parts.includes('shift')};
        const K={enter:'Enter',return:'Enter',escape:'Escape',esc:'Escape',tab:'Tab',space:' ',up:'ArrowUp',down:'ArrowDown',left:'ArrowLeft',right:'ArrowRight',delete:'Backspace',backspace:'Backspace',home:'Home',end:'End',pageup:'PageUp',pagedown:'PageDown'}[raw]||(raw.length===1?raw:raw[0].toUpperCase()+raw.slice(1));
        if(nm||num){const f=find(num,nm);if(typeof f==='string')return no(f);leave(f[0]);f[0].focus()}
        const e=focused()||document.body,code={Enter:13,Escape:27,Tab:9,' ':32,ArrowUp:38,ArrowDown:40,ArrowLeft:37,ArrowRight:39,Backspace:8}[K]||K.toUpperCase().charCodeAt(0),o=Object.assign({key:K,code:K===' '?'Space':K.length===1?(/\d/.test(K)?'Digit'+K:'Key'+K.toUpperCase()):K,keyCode:code,which:code},mods);
        const go=fire(e,'keydown',KeyboardEvent,o),m=mods.metaKey||mods.ctrlKey||mods.altKey;
        if(go&&!m){if(K==='Enter'){fire(e,'keypress',KeyboardEvent,o);if(e.tagName==='TEXTAREA'||e.isContentEditable)document.execCommand('insertText',false,'\n');else if(e.tagName==='INPUT'&&e.form&&!/^(button|submit|reset)$/.test(e.type)){leave(document.body);const b=e.form.querySelector('button:not([type=button]):not([type=reset]),input[type=submit]');if(!b||!off(b))b?b.click():e.form.requestSubmit()}else if(e.matches('a,button,summary,input'))e.click()}
          else if(K===' '&&e.matches('button,summary,input[type=checkbox],input[type=radio]'))e.click();
          else if(K==='Tab'){const l=all().filter(x=>x.tabIndex>=0&&vis(x)&&!off(x)&&x.matches(sel+',[tabindex]')),i=l.indexOf(e),t=l[(i+(mods.shiftKey?-1:1)+l.length)%l.length];if(t){leave(t);t.focus()}}
          else if(K==='Backspace'&&(txt(e)))document.execCommand('delete');else if(K.length===1&&txt(e))document.execCommand('insertText',false,mods.shiftKey?K.toUpperCase():K)}
        fire(e,'keyup',KeyboardEvent,o);const a=focused();return yes('Pressed '+text+(K==='Tab'&&a?', now on "'+name(a)+'"':'')+'.')}
      if(what==='scroll'&&!nm&&!num){const s=document.scrollingElement,h=innerHeight*.85,d=(text||'down').toLowerCase(),y=scrollY;if(d.includes('bottom')||d==='end')scrollTo(0,s.scrollHeight);else if(d==='top')scrollTo(0,0);else if(d==='left'||d==='right')scrollBy(d==='left'?-300:300,0);else scrollBy(0,d==='up'?-h:h);return yes('Scrolled '+d+', now at '+Math.round(scrollY)+' of '+Math.max(0,s.scrollHeight-innerHeight)+'.')}
      const f=find(num,nm,what==='type'?(e=>txt(e)||/^(range|color)$/.test(e.type)):what==='select'?(e=>e.tagName==='SELECT'):null,what);if(typeof f==='string')return no(f);const e=f[0],who='"'+(name(e)||tag(e))+'"',b=box(e)||e,more=f[1]>1?' ('+f[1]+' have that name; this was the first)':'';
      b.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'});if(what==='scroll')return yes('Scrolled to '+who+'.');
      if(off(e))return no(who+' is disabled, so a person can\'t use it now.');
      if(what==='select'){if(e.tagName!=='SELECT')return no(who+' is not a list; click it and then its choice.');const q=tidy(text).toLowerCase(),o=[...e.options].find(o=>tidy(o.text).toLowerCase()===q||o.value.toLowerCase()===q)||[...e.options].find(o=>tidy(o.text).toLowerCase().includes(q)&&q);if(!o)return no(who+' has no choice "'+text+'". It has: '+[...e.options].slice(0,30).map(o=>tidy(o.text)).join(' / '));leave(e);e.focus();e.value=o.value;o.selected=true;change(e);return yes('Chose "'+tidy(o.text)+'" in '+who+'.')}
      const r=b.getClientRects()[0]||b.getBoundingClientRect(),x=Math.min(innerWidth-1,Math.max(0,r.left+r.width/2)),y=Math.min(innerHeight-1,Math.max(0,r.top+r.height/2)),hit=deep(x,y);
      if(r.right<=0||r.left>=innerWidth||r.bottom<=0||r.top>=innerHeight)return no(who+' lies outside the visible page, so a person can\'t reach it.');
      if(hit&&!up(hit,b)&&!up(b,hit)&&!(hit.closest('label')&&hit.closest('label').control===e))return no(who+' is covered by '+tag(hit)+(tidy(hit.innerText)?' ("'+tidy(hit.innerText).slice(0,50)+'")':'')+', so a person can\'t click it.');
      if(what==='type'){if(!txt(e)&&!/^(range|color)$/.test(e.type))return no(who+' is not a text box.');if(e.readOnly)return no(who+' can only be read.');leave(e);e.focus();const kind=e.type||'';
        if(e.isContentEditable&&e.value===undefined){getSelection().selectAllChildren(e);document.execCommand(text?'insertText':'delete',false,text);return yes('Typed into '+who+'. It holds "'+tidy(e.innerText).slice(0,80)+'".')}
        typed={e:e,told:false};e.addEventListener('change',()=>{if(typed&&typed.e===e)typed.told=true},{once:true});
        if(/^(date|time|datetime-local|month|week|range|color)$/.test(kind)){Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,text);change(e);typed=null}
        else{e.select();const old=e.value;if(old!==text){document.execCommand(text?'insertText':'delete',false,text);
          if(e.value===old&&!(kind==='number'&&text&&isNaN(text))){Object.getOwnPropertyDescriptor(e.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:HTMLInputElement.prototype,'value').set.call(e,text);fire(e,'input',Event,{})}}}
        const v=e.value;return yes('Typed into '+who+more+'.'+(v!==text&&kind!=='password'?' It now holds "'+v.slice(0,80)+'", not what was typed.':''))}
      const t=hit&&up(hit,b)?hit:b,o={clientX:x,clientY:y,button:0,detail:1};fire(t,'pointerover',PointerEvent,o);fire(t,'mouseover',MouseEvent,o);fire(t,'pointerdown',PointerEvent,Object.assign({buttons:1,pointerId:1,isPrimary:true},o));const d=fire(t,'mousedown',MouseEvent,Object.assign({buttons:1},o));
      if(d){leave(e);if(e.focus)e.focus({preventScroll:true})}fire(t,'pointerup',PointerEvent,Object.assign({pointerId:1,isPrimary:true},o));fire(t,'mouseup',MouseEvent,o);if(t.isConnected)fire(t,'click',MouseEvent,o);return yes('Clicked '+who+more+'.')};
    const mark=()=>{const a=focused();return [JSON.stringify([born,n,location.href,scrollX,scrollY,all().filter(e=>e.matches('input,textarea,select')).map(e=>e.type==='password'?e.value.length:(e.checked?'x':'')+e.value).join('|'),]),a&&txt(a)?tag(a):'']};
    const report=(small,fresh)=>{shown=items();const p=[],s=document.scrollingElement||document.documentElement,w=document.documentElement.clientWidth;
      if(s.scrollWidth>w+1){let worst=null,far=w+1;const cut=e=>{for(let q=e.parentElement;q&&q!==document.body;q=q.parentElement)if(getComputedStyle(q).overflowX!=='visible')return true;return false};
        for(const e of document.body.querySelectorAll('*')){const r=e.getBoundingClientRect().right+scrollX;if(r>far&&vis(e)&&!cut(e)){far=r;worst=e}}
        p.push('The page is wider than the '+(small?'phone screen':'window')+': it scrolls sideways to '+s.scrollWidth+' of '+w+' points'+(worst?', because of '+tag(worst)+(tidy(worst.innerText)?' ("'+tidy(worst.innerText).slice(0,40)+'")':''):'')+'.')}
      if(fresh&&small&&!document.querySelector('meta[name=viewport]'))p.push('There is no viewport tag, so real phones show the whole page tiny and zoomed out.');
      if(fresh)for(const i of document.images)if(i.complete&&!i.naturalWidth&&i.getAttribute('src')&&vis(i))p.push('A picture does not show: '+(i.alt||i.getAttribute('src')).slice(0,100));
      const l=shown.slice(0,90).map((e,i)=>(i+1)+' '+kind(e)+' "'+name(e)+'"'+state(e));if(shown.length>90)l.push('… and '+(shown.length-90)+' more');
      const t=(document.body?document.body.innerText:'').replace(/[ \t]+/g,' ').replace(/\n\s*\n+/g,'\n').trim();return{items:l,problems:p,text:t.length>5000?t.slice(0,5000)+'\n… ('+(t.length-5000)+' more characters)':t}};
    // what a control holds, for a check; also a part of the page by its id
    const get=nm=>{let f=find(0,nm);if(typeof f==='string'){const i=document.getElementById(nm);if(!i)return{ok:false,said:f};f=[i]}const e=f[0],a=['checked','selected','pressed','expanded'].map(k=>e.getAttribute('aria-'+k)).find(v=>v);
      return{ok:true,off:off(e),on:/^(checkbox|radio)$/.test(e.type)?String(e.checked):a||'',val:e.tagName==='SELECT'?tidy(e.selectedOptions[0]&&e.selectedOptions[0].text):e.type==='password'?(e.value?'(filled in)':''):txt(e)||e.tagName==='OUTPUT'||e.type==='range'?String(e.value!==undefined?e.value:e.innerText):tidy(e.innerText)}};
    const links=()=>all().filter(e=>e.matches('a[href]')).map(e=>e.href).filter(h=>typeof h==='string');
    window.__ronin={act,mark,report,get,links,quiet:()=>document.readyState==='loading'?0:performance.now()-last}})()
    """#
}
