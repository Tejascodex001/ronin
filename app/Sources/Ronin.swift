import AppKit
import SwiftUI

/// The conversation: takes what you say, does the quick things itself and sends the rest to the brain.
@MainActor final class Ronin: ObservableObject {
    enum Mood: String { case idle, listening, thinking, working, speaking, asking }   // listening: the microphone is live and he is waiting for you
    struct Ask { let id = UUID(); var title: String, detail: String }
    struct Option: Identifiable, Sendable { var id: String, title: String, note = "" }
    struct Choice { let id = UUID(); var title: String, options: [Option], detail = "" }

    @Published var you = "" { didSet { if !you.isEmpty { turn += 1 } } }
    /// Counts what was asked. `begun` is the last one he has really started on; before that the panel still shows the old answer.
    private(set) var turn = 0, begun = 0
    /// The job at hand came from your phone, see Remote. He doesn't talk to an empty room then.
    private(set) var far = false
    @Published var reply = ""
    /// The steps the panel shows. `log` also holds the silent ones, so he knows how far he got when cut off.
    @Published var steps: [String] = [] { didSet { if steps.isEmpty { log = [] } } }
    private var log: [String] = []
    var did: [String] { log.isEmpty ? lastSteps : log }
    @Published var hits: [Hit] = []
    @Published var ask: Ask?
    @Published var choice: Choice?
    @Published var filter = ""
    /// Which brain is answering, shown on the card.
    @Published var by = ""
    @Published var draft = ""
    @Published var open = false
    /// A job was just finished: he looks pleased for a moment.
    @Published private(set) var glad = false
    private var smile: Task<Void, Never>?
    private func pleased() { glad = true; smile?.cancel(); smile = Task { try? await Task.sleep(for: .seconds(3)); if !Task.isCancelled { glad = false } } }
    @Published var typing = false
    /// Hands-free: the microphone stays on and a short silence ends each sentence.
    @Published private(set) var live = false
    /// What he hears right now, before the sentence is finished.
    @Published var heard = ""
    @Published var hint = ""   // why nothing was done with what he heard
    let pulse = Pulse()
    @Published private(set) var busy = false
    @Published private(set) var mood: Mood = .idle
    @Published var cfg = Config.load() { didSet { Hand.pace = cfg.pointer; if oldValue.lend != cfg.lend { Lend.shared.set(self) }; if guest == nil, Overdrive.on != cfg.overdrive { Overdrive.on = cfg.overdrive; Trail.add(cfg.overdrive ? "OVERDRIVE ON" : "OVERDRIVE OFF"); if !headless, job == nil { brain.quitLogins() } }; if !headless, !Config.frozen { cfg.save() } } }
    let voice: Voice, ear = Ear()
    var onOpen: ((Bool) -> Void)?, onHide: (() -> Void)?
    var onPlace: (() -> Void)?, onLog: (() -> Void)?
    /// Answers for the test mode, used in order.
    var picks: [String] = []
    var headless = false, agree = false, waits = false   // waits: in the test mode too, questions wait for an answer
    lazy var brain = Brain(self)
    private var job: Task<Void, Never>? { didSet { busy = job != nil } }
    /// A scheduled job at work, with a brain of its own, so your talk and the panel stay as they are.
    /// Another agent is using his hands right now, see Lend. Questions name it, and are always asked.
    var guest: Brain?, guestName = ""
    private(set) var quietBrain: Brain?, quietTask: Task<Void, Never>?
    /// Jobs that run beside the one at hand, see Side. Finished ones stay in the panel for a while.
    @Published private(set) var sides: [Side] = []
    var working: Bool { busy || sides.contains(where: \.running) }
    /// The side job whose question is on the card. Nil when it belongs to the job at hand.
    private var asker: Side?, later: String?
    private var latest: Task<Void, Never>?, answer: CheckedContinuation<Bool, Never>?, picked: CheckedContinuation<String?, Never>?, bare = false, hide: Task<Void, Never>?, unsaid = "", hearing = false
    private var appNames: [String] = []

    init(resources: URL) {
        voice = Voice(folder: resources.appending(path: "voice"))
        voice.onLevel = { v in Task { @MainActor [weak self] in self?.pulse.level = v } }
        ear.onLevel = { v in Task { @MainActor [weak self] in self?.pulse.level = v } }
        voice.onStart = { Task { @MainActor [weak self] in guard let self, self.mood != .asking, self.mood != .listening else { return }; self.set(.speaking) } }
        voice.onDone = { Task { @MainActor [weak self] in self?.settle() } }
        appNames = Mac.apps().map(\.name)
    }

    func set(_ m: Mood) { guard m != mood else { return }; mood = m }
    /// What he had done when he was last cut off.
    private(set) var lastSteps: [String] = []
    /// Results to show, unless the answer they belong to was cut off.
    func found(_ h: [Hit]) { if Side.now != nil { return }; if !Task.isCancelled, quietBrain == nil { hits = h } }
    var userTalking: Bool { live && !heard.isEmpty }
    func show(_ v: Bool) { hide?.cancel(); if v, !open, hint.isEmpty, let w = Update.shared.word() { hint = w; Task { try? await Task.sleep(for: .seconds(10)); if hint == w { hint = "" } } }; if v, !headless { brain.wake(cfg); Sense.shared.wake(cfg.small); if !open { Task { await Sense.shared.ahead(brain, cfg.small) } } }; if open != v { open = v; onOpen?(v) } }
    /// The names in the window in front go to the recogniser, again and again while you talk, for the window may change.
    private func listenFor() { guard !headless || Config.only != nil else { return }; Task { let l = await Screen.glance(); ear.expect(l) } }
    private func settle() {
        guard job == nil, ask == nil, choice == nil, !hearing, !voice.busy else { return }
        if live { return set(.listening) }
        set(.idle); hide?.cancel()
        hide = Task { repeat { try? await Task.sleep(for: .seconds(hits.isEmpty ? 14 : 40)) } while !Task.isCancelled && sides.contains(where: \.running); if !Task.isCancelled, !typing, draft.isEmpty, mood == .idle { show(false) } }
    }

    // MARK: talking to him
    /// The job he was cut off in, so "no, the green one" finishes it the other way.
    private var middle: (note: String, at: Date)?
    /// Ends whatever he is saying or doing, at once. The talk so far is kept.
    private func cut() {
        if job != nil, brain.acted, !log.isEmpty { middle = ("\n(The app: you were in the middle of \"\(you.prefix(300))\" and were cut off by these words. Done so far: \(log.suffix(12).joined(separator: "; ").prefix(600)).)", Date()) }
        Lend.shared.halt(); lastSteps = Array(log.suffix(40)); voice.stop(); unsaid = ""; job?.cancel(); quietTask?.cancel(); if asker == nil { decide(false); pick(nil as String?) } }
    private var names: [String] { ["Ronin"] + Words.hints + (choice?.options.prefix(40).map(\.title) ?? []) + appNames }
    private func noMic() { hearing = false; live = false; reply = "I can't hear you yet. Allow the microphone for Ronin in System Settings, Privacy & Security."; set(.idle); settle() }

    /// Hold to talk. Pressing also cuts him off, unless he is waiting for your Yes, No or choice.
    func beginListening() {
        if live { endLive() }
        voice.stop(); hearing = true; heard = ""; show(true); if !waiting { cut(); job = nil; by = ""; you = ""; reply = ""; steps = []; hits = [] }
        set(.listening)
        Task {
            do { try await ear.start(hints: names) { t in Task { @MainActor [weak self] in if self?.hearing == true { self?.heard = t } } }
                if !hearing { _ = await ear.stop() }; listenFor()
            } catch { noMic() }
        }
    }
    func endListening() {
        guard hearing else { return }; hearing = false; set(.thinking)
        Task { let t = clear(Words.fix(await ear.stop())); heard = ""; if t.isEmpty { if waiting { set(.asking) } else { reply = "I didn't catch that."; settle() } } else { handle(t) } }
    }
    func cancelListening() { hearing = false; heard = ""; Task { _ = await ear.stop() }; set(waiting ? .asking : .idle) }

    /// Hands-free. He listens until you end it, or after three quiet minutes. When he speaks, he knows his own words again if they come back through the microphone, and is quiet as soon as you talk.
    func beginLive(file: URL? = nil) {
        guard !live else { return }; voice.stop(); live = true; heard = ""; show(true); if job == nil, !waiting { set(.listening) }
        Task {
            if !cfg.talk.isEmpty {
                let t = Live(self); talk = t; let no = await t.start(file: file); if !live { t.stop(); talk = nil; return }
                guard let no else { by = "Live · Google"; Trail.add("LIVE TALK"); return }; liveLost(no, file: file); return
            }
            await listen(file)
        }
    }
    /// Live talk, see Live. Nil while he listens the usual way.
    private(set) var talk: Live?
    /// The line to it is gone: he goes on hearing you the usual way, on this Mac.
    func liveLost(_ why: String, file: URL? = nil) {
        talk?.stop(); talk = nil; guard live else { return }; Trail.add("  live talk ended: \(why)"); if headless { print("  live talk ended: \(why)") }; hint = why + " I'm listening the usual way."
        Task { try? await Task.sleep(for: .seconds(8)); hint = "" }; Task { await listen(file) }
    }
    /// A job from the live talk. It gets your own words, and what was said before them, and the answer goes back to be told.
    func liveJob(_ asked: String, _ job: String, _ before: String, _ picture: Data?) async -> String {
        let t = asked.isEmpty ? job : asked; brain.glance = picture
        brain.doubt = "\n(The app: this came up in a live talk with the user, who looks at the screen now. The talk before it:\n\(before.suffix(1500))\nThe quick voice they talk to understood the request as: \"\(job.prefix(800))\". The user's own words count. The voice tells the user what you answer, so give the result in one or two plain sentences, with every number and name they need.)"
        handle(t); var l = latest; await l?.value; while l != latest { l = latest; await l?.value }; return reply.trimmed.isEmpty ? "It ended without an answer, so say that you don't know whether it worked." : reply.trimmed
    }
    func changeJob(_ asked: String, _ change: String) -> String {
        guard job != nil else { return "" }; let t = asked.isEmpty ? change : asked
        if brain.acted { brain.nudge(t + (change.isEmpty || change == t ? "" : " (that is: \(change))")); you += "\n" + t; Trail.add("ALSO \(t)"); return "The job knows. Say only that you change it." }
        handle(you + " " + t); return "The job starts over with it. Say only that you change it."
    }
    func haltJob() { guard job != nil || waiting else { return }; Lend.shared.halt(true); cut(); middle = nil; job = nil; reply = "Stopped."; set(.listening) }
    /// The answer to a question of the app, out of your mouth. False when it was none.
    func settle(by t: String) -> Bool {
        let t = Words.tidy(t); if let c = choice { if t.groups("(?i)^(no|nope|cancel|stop|never ?mind)\\b[^a-z]*$") != nil { pick(nil as String?); return true }; guard let o = Ronin.match(t, c.options) else { return false }; pick(o.id); return true }
        guard ask != nil else { return false }
        if t.groups("(?i)^(?:(?:yes|yeah|yep|sure|ok|okay|do it|go ahead|please|ronin)[,. ]*)+[!.]*$") != nil { decide(true); return true }
        if t.groups("(?i)^(?:(?:no|nope|don'?t|do not|cancel|stop|please|ronin|do it|send it)[,. ]*)+[!.]*$") != nil { decide(false); return true }; return false
    }
    func strange() { hint = "I only listen to you. If that was you, say it once more, a bit longer."; Task { try? await Task.sleep(for: .seconds(5)); hint = "" } }
    private func listen(_ file: URL?) async {
            do {
                try await ear.live(hints: names, file: file, mine: cfg.onlyMe, partial: { t in Task { @MainActor [weak self] in self?.overhear(t) } }, sentence: { t in Task { @MainActor [weak self] in self?.sentence(t) } }, other: { t, how in Task { @MainActor [weak self] in self?.stranger(t, how) } }, quiet: { Task { @MainActor [weak self] in self?.endLive() } })
                if !live { _ = await ear.stop() }
            } catch { noMic() }
    }
    func endLive() { guard live else { return }; talk?.stop(); talk = nil; live = false; heard = ""; pulse.level = 0; Task { _ = await ear.stop() }; if mood == .listening { set(.idle); settle() } }
    private func overhear(_ t: String) {
        guard live else { return }
        // You speak into his words, so both are in there: a "stop" that he didn't say is yours.
        if voice.busy, let w = t.lowercased().groups("\\b(stop|wait|quiet|enough|hold on)\\b"), !aloudNow.contains(where: { $0.text.lowercased().contains(w[1]) }) { voice.stop(); unsaid = ""; if job != nil { stop(all: false) }; heard = ""; hushed = Date(); if headless { print("  told to be quiet") }; return }
        // His own voice out of the speakers is not you.
        if echo(t) { return }
        if heard.isEmpty { listenFor(); if job == nil { brain.wake(cfg) } }; heard = t
        if voice.busy, Sound.strange(t, aloudNow.map(\.text).joined(separator: " ")) >= 2 { voice.stop(); unsaid = "" }   // you talk, so he is quiet
        // "Stop" works at once, without waiting for the silence after it.
        if job != nil, Ronin.halts(t, whole: sides.contains(where: \.running)) { cut(); middle = nil; job = nil; set(.listening) }
    }
    /// Somebody else said it, or the TV did. Nothing is done with it, and what he is doing goes on. The words themselves are not kept.
    private func stranger(_ t: String, _ how: Float) {
        guard live else { return }; heard = ""; if headless { print("  not you (\(String(format: "%.2f", how))):", t) }; Trail.add("  a voice that isn't yours (\(String(format: "%.2f", how))), so nothing was done")
        if waiting { hint = "That didn't sound like you. Click Yes or No, or say it once more." } else if job == nil { hint = "I only listen to you. If that was you, say it once more, a bit longer." }
        Task { try? await Task.sleep(for: .seconds(5)); hint = "" }
    }
    private func sentence(_ t: String) {
        guard live else { return }; spoken(t)
    }
    /// One whole sentence, as heard while the microphone stays on.
    func spoken(_ t: String) {
        heard = ""; let his = aloudNow.map(\.text).joined(separator: " "), mixed = !his.isEmpty && (voice.busy || Date().timeIntervalSince(voice.ended) < 12) && Sound.strange(t, his) < t.split(separator: " ").count - 3 ? Sound.after(t, his) : nil
        if mixed == nil, echo(t) { if headless { print("  own voice:", t) }; return }; let plain = mixed ?? t, t = clear(Words.fix(mixed ?? t))
        if headless { print("  heard:", t) }
        // While numbers show, "7" alone is a whole request, and "to" is number 2.
        if draft.trimmed.isEmpty, job == nil, Numbers.shared.up || Numbers.shared.late, let w = Numbers.meant(plain, up: true) { heard = ""; if headless { print("  a number: \(w)") }; return handle(plain) }
        guard draft.trimmed.isEmpty, t.contains(where: \.isLetter) else { return }   // you are typing, or it was only noise
        if t.groups("^(?:(?:h+m+|u[hm]+|a+h+|o+h+|e+r+m*)[,.!? ]*)+$") != nil { return }
        // A side job has asked something: yes, no or one of the list goes there. Anything else is for the job at hand.
        if asker != nil, settle(by: t) { return }; let waiting = waiting && asker == nil
        // One small word left over from a breath or from the room is no request, and must not end what he is doing.
        if !waiting, t.groups("^(?:i|a|an|it|is|to|the|and|or|so|but|of|in|on|at|for|with|you|he|she|we|they|my|that|this|if|as|be|was)[,.!? ]*$") != nil { Trail.add("  heard only \"\(t.prefix(20))\", so nothing was done"); return }
        if !waiting, let old = job {
            if Ronin.halts(t, whole: true) { return stop() }
            // "Can you hear me?" and a lone "hmm" or "okay" are no new job, so what he is doing goes on.
            if Ronin.calls(t) { reply = "Yes, I hear you. I'm still on it."; return }
            if t.groups("^(?:(?:h+m+|u[hm]+|ah|oh|ok|okay|yeah|yes|yep|right|so|and|in|to|the|or|no|well|like|good|nice|great|cool|thanks|thank you)[,.!? ]*){1,3}$") != nil { return }
            // A request that has nothing to do with this job runs beside it, so neither waits for the other.
            if !old.isCancelled, !Words.unfinished(you.lowercased().trimmed), Switch.hear(t, names: []) == nil, Side.apart(t, beside: you), beside(t) != nil { return }
            // Nothing was done or said yet, so this belongs to what you said just before: people stop for breath in the middle of a request.
            if !old.isCancelled, !brain.acted, log.isEmpty, reply.trimmed.isEmpty, Date().timeIntervalSince(asked) < 15, Switch.hear(t, names: []) == nil { return handle(you + " " + t) }
            // He is in the middle of it. "No, the green one" stops the wrong thing at once; anything else goes along with the job, which carries on.
            if !old.isCancelled, brain.acted, Switch.hear(t, names: []) == nil, !Screen.known(Words.tidy(t).lowercased().replacing(regex: "[.!?]+$", with: "")), t.groups("^(?:(?:oh|hey|ronin|sorry|um|uh)[,. ]+)*(?:no|not|don.?t|wrong|actually|instead|forget|never ?mind|undo|leave it|start over|new (?:task|job))\\b") == nil {
                brain.nudge(t); you += "\n" + t; if headless { print("  goes along with the job:", t) }; Trail.add("ALSO \(t)"); return
            }
        }
        handle(t)
    }
    private var asked = Date.distantPast
    /// "New time" where a tab can be opened is "new tab". And how else it may have been heard goes to the brain.
    private func clear(_ t: String) -> String {
        let bare = Words.tidy(t).lowercased().replacing(regex: "[.!?]+$", with: "")
        if let c = Sound.command(bare, Screen.known), Screen.inBrowser { Trail.add("  heard \"\(bare)\", taken for \"\(c)\""); return c }
        let o = ear.second, maybe = Sound.maybe(t, ear.names), other = Sound.differs(t, o) ? o : ""
        brain.doubt = other.isEmpty && maybe.isEmpty ? "" : "\n(The app, about the hearing: " + (other.isEmpty ? "" : "a second recogniser heard \"\(other.prefix(300))\". ") + (maybe.isEmpty ? "" : "Names in the window that sound like something they said: \(maybe.map { "\"\($0)\"" }.joined(separator: ", ")). ") + "Take what makes sense there.)"
        return t
    }
    /// What he said himself in the last seconds.
    private var hushed = Date.distantPast
    private var aloudNow: [(text: String, at: Date)] = []
    private func speak(_ s: String) { aloudNow = aloudNow.filter { Date().timeIntervalSince($0.at) < 40 } + [(s, Date())]; voice.say(s, cfg) }
    private func echo(_ t: String) -> Bool {
        // The end of what he said may come a while after it, as one long sentence.
        let long = t.split(separator: " ").count > 5; guard !aloudNow.isEmpty, voice.busy || Date().timeIntervalSince(voice.ended) < (long ? 12 : 1.5) else { return false }
        if long, Date().timeIntervalSince(hushed) < 12, Sound.within(t.replacing(regex: "(?i)\\b(?:stop|wait|quiet|enough|hold on)\\b", with: ""), aloudNow.map(\.text).joined(separator: " ")) { return true }
        return Sound.within(t, aloudNow.map(\.text).joined(separator: " "))
    }
    /// When the small model last did something, see Sense.
    var guessed = Date.distantPast
    /// "Stop", also as "okay, can you stop". `whole`: nothing else was said.
    static func halts(_ t: String, whole: Bool) -> Bool { t.groups("^(?:(?:no|hey|ronin|ok|okay|please|just|can|could|you|now)[,. ]+)*(?:stop|wait|hold on|cancel)\\b" + (whole ? "(?:[,. ]+(?:it|that|this|now|please|there|a (?:second|moment|minute)))*[.!? ]*$" : "")) != nil }
    /// "Hello?", "can you hear me?", "am I audible?"
    static func calls(_ t: String) -> Bool { t.groups("^(?:(?:hey|hi|hello|ok|okay|so|ronin|ronan|yo)[,.!? ]*)*(?:(?:can |do |did |are )?you (?:hear|hearing|listening to|there)(?: (?:me|now))?(?: now)?|(?:am i|so i'?m a?|i'?m|i am) (?:audible|loud and clear)|are you (?:there|listening|awake))[.!? ]*$") != nil }

    private var waiting: Bool { ask != nil || choice != nil }
    private var hasBrain: Bool { !bare && cfg.minds.contains(where: \.on) }
    private var aloud: Bool { !far && talk == nil && (headless ? voice.silent && ProcessInfo.processInfo.environment["RONIN_ALOUD"] != nil : cfg.speak) }
    func startTyping() { show(true); typing = true }
    /// Ends what he is doing. `all`: the side jobs too.
    func stop(all: Bool = true) { Numbers.shared.hide(); if all { sides.forEach(halt) }; Lend.shared.halt(true); cut(); middle = nil; job = nil; if hearing { cancelListening() }; set(live ? .listening : .idle); if !live { settle() } }
    /// The panel goes; side jobs go on, and it comes back with what they found.
    func close() { shut(all: false) }
    /// Esc twice: everything ends, and the panel goes.
    func end() { shut(all: true) }
    private func shut(all: Bool) { endLive(); stop(all: all); typing = false; draft = ""; show(false) }

    // MARK: side jobs
    /// Starts a job beside the one at hand. Nil when that can't be here.
    @discardableResult func beside(_ text: String, title: String = "") -> Side? {
        guard hasBrain, quietBrain == nil, Side.room(brain.chosen ?? cfg.minds.first(where: \.on)) > 0, sides.filter(\.running).count < 6 else { return nil }
        let s = Side(title.trimmed.isEmpty ? Side.name(text) : String(title.trimmed.prefix(60)), text); s.brain = brain.twin(for: s)
        sides = sides.filter { $0.running || Date().timeIntervalSince($0.over) < 600 }.suffix(7) + [s]; Trail.add("BESIDE \(s.title)"); if headless { print("  beside:", s.title) }; show(true); launch(); return s
    }
    #if RONIN_TEST
    func mockSides(_ on: Bool = true) {
        let a = Side("search GitHub for new Swift repos of this week", ""), b = Side("find new open models on Hugging Face", ""), c = Side("the weather in Bangalore", ""); a.state = .working; a.step = "Reading github.com"; b.state = .waiting; c.state = .done; c.reply = "Bangalore is partly cloudy today, about 28 degrees, and it stays dry."
        sides = on ? [a, b, c] : []
    }
    #endif
    /// As many as fit run at once, the others wait for their turn.
    private func launch() {
        let room = Side.room(brain.chosen ?? cfg.minds.first(where: \.on)) - sides.filter { $0.state == .working }.count; guard room > 0 else { return }
        for s in sides.filter({ $0.state == .waiting }).prefix(room) {
            s.state = .working; let main = job == nil ? "" : you
            s.task = Task { await Side.$now.withValue(s) {
                var out = "", steps = 0, wrong: Error?
                // What he says on the way is no result: only the words after the last step count.
                do { try await s.brain.answer(s.text + Side.note(main), cfg) { c in if s.log.count != steps, !c.trimmed.isEmpty { steps = s.log.count; out = "" }; out += c }; try Task.checkCancellation() } catch { wrong = error }
                s.brain.quitLogins(); if s.state != .stopped { s.state = wrong == nil ? .done : Task.isCancelled ? .stopped : .failed }
                s.reply = s.state == .stopped ? "Stopped." : wrong?.localizedDescription ?? (out.trimmed.isEmpty ? "It ended without an answer, so I can't say that it worked." : out.trimmed); s.over = Date(); s.step = ""
            }; ended(s) }
        }
    }
    private func ended(_ s: Side) {
        Trail.add("SIDE \(s.title): \(s.state.rawValue), SAID \(s.reply.prefix(300))"); if headless { print("  side job \(s.state.rawValue): \(s.title) | \(s.reply)") }
        objectWillChange.send(); launch(); guard s.state != .stopped else { return }
        brain.beside(s.text, "(in a side job) " + s.reply); show(true); if job == nil { settle() }; guard aloud else { return }
        // It is said in a quiet moment: not into your words, nor into his own.
        Task { for _ in 0..<600 where voice.busy || userTalking || hearing || waiting || job != nil && !reply.trimmed.isEmpty { try? await Task.sleep(for: .milliseconds(200)) }; if s.state != .stopped, aloud { speak(s.title.replacingOccurrences(of: "…", with: "") + ". " + Ronin.gist(s.reply)) } }
    }
    func halt(_ s: Side) { guard s.running else { return }; let was = s.state; s.state = .stopped; s.over = Date(); s.task?.cancel(); if asker === s { decide(false); pick(nil as String?) }; if was == .waiting { s.reply = "Stopped." }; objectWillChange.send() }
    /// "Stop the GitHub one", "cancel the other job".
    private func halted(_ t: String) -> Bool {
        let on = sides.filter(\.running); guard !on.isEmpty, let g = t.lowercased().groups("^(?:(?:ok|okay|please|hey|ronin|can you|and|just)[, ]+)*(?:stop|cancel|end|forget) (?:the |that |my |this )?(.+?)[.!? ]*$") else { return false }
        if g[1].groups("^(?:other|second|side|background)(?: (?:job|one|task|thing))?s?$") != nil { on.forEach(halt); return true }
        let w = g[1].components(separatedBy: CharacterSet.alphanumerics.inverted).filter { $0.count > 2 && !["the", "job", "one", "task", "search", "about", "for"].contains($0) }; guard !w.isEmpty else { return false }
        guard let s = on.first(where: { s in w.allSatisfy { (s.title + " " + s.text).lowercased().contains($0) } }) else { return false }; halt(s); return true
    }
    /// For the brain at hand: what runs beside it.
    var besides: String { let l = sides.filter(\.running); return l.isEmpty ? "" : "\n(The app: running beside this, each with its own brain: " + l.map { "\"\($0.title)\"" }.joined(separator: ", ") + ". They tell their results by themselves.)" }
    /// Typed while he is at work: a job of its own runs beside, anything else is as if said.
    func typed(_ t: String) { if job != nil, !waiting, brain.acted, Side.apart(t, beside: you), beside(t) != nil { return }; handle(t) }

    func handle(_ raw: String, far: Bool = false) {
        let text = Words.tidy(raw); guard !text.isEmpty else { return }
        if choice == nil, ask == nil, halted(text) { reply = "Stopped that one."; if job == nil { show(true); settle() }; return }
        if let c = choice {   // say a name, a number or "new thread"
            if text.groups("^(no|nope|cancel|stop|never ?mind)\\b[^a-z]*$") != nil { return pick(nil as String?) }
            if let o = Ronin.match(text, c.options) { return pick(o.id) }
            set(.asking); reply = "I don't see that one. Say its name or number."; if aloud { speak(reply) }; return
        }
        if ask != nil {   // you can answer a Yes/No card by voice too
            if text.groups("^(yes|yeah|yep|sure|ok|okay|do it|go ahead)\\b[^a-z]*$") != nil { return decide(true) }
            if text.groups("^(no|nope|don't|cancel|stop)\\b[^a-z]*$") != nil { return decide(false) }
            if asker != nil, job != nil { return set(.asking) }
            // Anything longer is a new instruction, so it counts as a no and he does the new thing.
            guard text.split(separator: " ").count > 2 else { return set(.asking) }
        }
        if text.groups("^(?:no|wrong|undo|not that|that.?s (?:not|wrong)|that is (?:not|wrong))\\b") != nil { Learn.wrong(); Brains.wrong() }
        if Date().timeIntervalSince(guessed) < 20, text.groups("^(?:no|not|wrong|undo|i (?:said|did ?n.?t|meant?)|that.?s not|why did)\\b") != nil { Trail.add("  the small model may have guessed wrong: \(text.prefix(100))"); guessed = .distantPast }
        if Numbers.meant(text, up: true) == nil { Numbers.shared.hide() }   // you went on to something else
        let old = latest; cut(); if let m = middle, Date().timeIntervalSince(m.at) < 60 { brain.doubt += m.note }; middle = nil; log = []; asked = Date(); self.far = far; show(true); you = text; by = ""; set(.thinking)
        job = Task {
            await old?.value; await Lend.shared.settled()   // it leaves at once when cut off, and first writes down how far it got
            if Task.isCancelled { return }
            reply = ""; steps = []; hits = []; unsaid = ""; spoke = 0; aside = false; begun = turn
            // Nothing from him for a while: say what he is waiting for, so it doesn't look as if he hadn't heard.
            let dog = Task { try? await Task.sleep(for: .seconds(7)); if !Task.isCancelled, reply.trimmed.isEmpty, log.isEmpty { step("Waiting for \(brain.mind?.name ?? "an answer")", quiet: true) } }; defer { dog.cancel() }
            await work(text); if !Task.isCancelled { job = nil; let left = brain.nudged() + (later.map { [$0] } ?? []); later = nil; if !left.isEmpty { return handle(left.joined(separator: " ")) }; if voice.busy, mood == .working || mood == .thinking { set(.speaking) }; settle() }
        }
        latest = job
    }
    /// Waits until he is done; used by the test mode.
    func finished() async { while job != nil || voice.busy || sides.contains(where: \.running) { try? await Task.sleep(for: .milliseconds(50)) } }
    /// Does the whole job; also used by the headless test mode.
    func work(_ text: String) async {
        smile?.cancel(); glad = false; defer { brain.doubt = "" }
        if !far, let done = await numbered(text) { if Task.isCancelled { return }; Trail.add("ASKED \(text)"); Trail.add("  \(done.prefix(160))"); if Numbers.meant(text, up: true) != .show, !done.isEmpty { brain.beside(text, done) }; tell(done); return }
        var text = text; let (said, job) = await brain.turn(text, cfg); if Task.isCancelled { return }; if let said { Trail.add("ASKED \(text)"); Trail.add("  \(said)"); brain.beside(text, said); tell(said); return }; text = job
        if let s = Knowhow.teach(text) ?? Learn.told(text) { tell(s); return }
        if Config.only == nil, let done = await quick(text) { Trail.add("ASKED \(text)"); Trail.add("  \(done.prefix(160))"); brain.beside(text, done); tell(done); return }
        if Config.only == nil, let done = await sensed(text) { Trail.add("ASKED \(text)"); Trail.add("  \(done.prefix(160))"); brain.beside(text, done); tell(done); return }; if Task.isCancelled { return }
        if Config.only == nil, let done = await handy(text) { Trail.add("ASKED \(text)"); Trail.add("  \(done.prefix(160))"); brain.beside(text, done); tell(done); return }; if Task.isCancelled { return }
        guard hasBrain else {
            tell((cfg.minds.isEmpty ? "I don't have a brain to think with yet. Pick one in Settings, Brain." : "All my brains are switched off in Settings.") + " I can still open apps and sites, search the web, find files, set reminders, take notes, and control sound."); return
        }
        do {
            try await brain.answer(text + Knowhow.begin(text) + Learn.begin(text), cfg) { [weak self] c in self?.stream(c) }
            try Task.checkCancellation(); Knowhow.end(); Learn.end(reply); Brains.did(brain.mind, brain.job, good: !Learn.failed(reply), secs: Int(Date().timeIntervalSince(brain.began))); later = brain.overheard(reply); if let l = later { Trail.add("  this was left out, so it comes next: \(l.prefix(200))"); if headless { print("  left out, so it comes next:", l) } }; flush(); Trail.add("  SAID \(reply.prefix(300))"); if reply.trimmed.isEmpty { tell(brain.acted ? "I stopped without an answer, so I can't say that it worked. Please have a look, or ask me to check." : "I have no answer to that. Say it once more, please.") }; if brain.acted { pleased() }
        } catch is CancellationError {} catch {
            if Task.isCancelled { return }
            unsaid = ""
            // No brain answered and nothing was done yet: the simple version of search, open and find still works.
            if !brain.acted, reply.trimmed.isEmpty { bare = true; let s = await quick(text); bare = false; if let s { by = "No brain"; tell(s); return } }
            tell(error.localizedDescription)
        }
    }
    // MARK: scheduled jobs
    /// Nothing is going on that a scheduled job could disturb.
    var free: Bool { !sides.contains(where: \.running) && job == nil && quietTask == nil && mood == .idle && !live && !hearing && !waiting && draft.trimmed.isEmpty && !voice.busy }
    /// Does a scheduled job without touching the panel, and gives back the answer. Your next request ends it first.
    func quietly(_ text: String) async throws -> String {
        guard free else { throw Schedules.Cut(acted: false) }
        guard hasBrain else { throw Schedules.Bad(text: "I have no brain switched on. Pick one in Settings, Brain.") }
        let b = Brain(self), start = Date(), old = latest, name = by; b.sawOutside = true   // the job may carry page text, so what it does is checked as after reading
        quietBrain = b; var out = "", wrong: Error?
        let t = Task {
            // Tidied up in here, before your next request can begin: it waits for this task.
            defer { b.quitLogins(); quietBrain = nil; quietTask = nil; if !Task.isCancelled { by = name } }
            await old?.value; await Lend.shared.settled(); do { try Task.checkCancellation(); try await b.answer(text, cfg) { out += $0 }; try Task.checkCancellation() } catch { wrong = error }
        }
        quietTask = t; latest = t
        let dog = Task { try? await Task.sleep(for: .seconds(1200)); if !Task.isCancelled { t.cancel() } }
        await t.value; dog.cancel()
        if t.isCancelled { if Date().timeIntervalSince(start) >= 1200 { throw Schedules.Bad(text: "It took longer than 20 minutes.", acted: b.acted) }; throw Schedules.Cut(acted: b.acted) }
        if let wrong { throw b.acted ? Schedules.Bad(text: wrong.localizedDescription, acted: true) : wrong }
        return out
    }
    /// Shows what a scheduled job found, unless you are in the middle of something. The notification is there either way.
    func report(_ title: String, _ text: String) { guard free else { return }; show(true); you = title; by = ""; steps = []; hits = []; reply = text; settle() }

    private func tell(_ s: String) { if Task.isCancelled { return }; reply = s; if aloud { speak(s) } }
    /// Speaks sentence by sentence, so he starts before the whole answer has arrived.
    private func stream(_ c: String) {
        if Task.isCancelled { return }
        // "I'm looking it up now" and then the answer: the first was only about the way there, so it moves up to the steps.
        if aside, !c.trimmed.isEmpty { aside = false; spoke = 0; let was = reply.trimmed; if was.count < 260 { steps.append(was); reply = "" } else { reply = was + "\n\n" } }
        if !(reply.isEmpty && c.trimmed.isEmpty) { reply += c }; unsaid += c
        while let r = unsaid.range(of: "[.!?…][\"”']?\\s+|\\n+", options: .regularExpression) {
            let s = String(unsaid[..<r.upperBound]); unsaid.removeSubrange(..<r.upperBound); guard aloud else { continue }
            // The first sentence is said as soon as it is there, so nobody waits for the rest. Unless you want to hear everything, two of them are enough.
            if cfg.speakAll { speak(s) } else if spoke < 2, s.contains(where: \.isLetter) { spoke += 1; speak(s) }
        }
    }
    /// He has said something and then went on working.
    private var aside = false
    private var spoke = 0
    private func flush() { reply = reply.trimmed; if aloud, cfg.speakAll || spoke < 2, unsaid.contains(where: \.isLetter) { speak(cfg.speakAll ? unsaid : Ronin.gist(unsaid)) }; unsaid = ""; spoke = 0 }
    /// What is worth saying out loud: the first two sentences of the last part, which is where the result stands.
    static func gist(_ s: String) -> String {
        let part = s.components(separatedBy: "\n").map(\.trimmed).last { $0.contains(where: \.isLetter) } ?? ""; var out = "", n = 0
        part.enumerateSubstrings(in: part.startIndex..., options: .bySentences) { x, _, _, stop in out += x ?? ""; n += 1; if n == 2 || out.count > 200 { stop = true } }
        return out.trimmed
    }

    // MARK: used by the tools
    /// `quiet` is for hands-on work (clicks, typing, scrolling): it happens on your screen, so the panel says nothing.
    func step(_ s: String, quiet: Bool = false) {
        if let j = Side.now { if !Task.isCancelled { j.step = s; j.log.append(s); if headless { print("  [\(j.title)]", s) } }; return }
        if Task.isCancelled || quietBrain != nil { return }; if !quiet { steps.append(s) }; log.append(s); if !reply.trimmed.isEmpty { aside = true }; set(.working); if headless { print(quiet ? "  silent:" : "  step:", s) } }
    /// `serious` is for what can't easily be undone. Whether he asks at all is set in Settings, for each brain.
    /// Test mode: what fits this pattern is refused, also when nobody would have been asked.
    var never = ""
    private func refuses(_ t: String) -> Bool { !never.isEmpty && t.groups(never) != nil }
    /// Whether an everyday step goes ahead without a question.
    var trusted: Bool { guest == nil && (Overdrive.on || ((Side.now?.brain ?? quietBrain ?? brain).mind.map { m in cfg.minds.first { $0.id == m.id }?.ask ?? m.ask } ?? "serious") != "always") }
    func confirm(_ title: String, _ detail: String, serious: Bool = false, always: Bool = false, yours: Bool = false) async -> Bool {
        if headless, !waits, refuses(title.groups("^(?:Run|Press|Did you want)\\b") == nil ? title : title + "\n" + detail) { print("  asks:", title, "|", detail.replacingOccurrences(of: "\n", with: " / "), "-> refused in test mode"); return false }
        // `yours`: a question only the user can answer, or a step only they can do. Everything else is a permission, and Overdrive gives them all.
        if Overdrive.on, !yours { if headless { print("  overdrive, not asked:", title) }; Trail.add("  overdrive, not asked: \(title)"); return !Task.isCancelled }
        let side = Side.now, brain = guest ?? side?.brain ?? quietBrain ?? brain, level = guest != nil ? "all" : brain.mind.map { m in cfg.minds.first { $0.id == m.id }?.ask ?? m.ask } ?? (Config.trial == nil ? "serious" : "never")
        // Set to never ask? Then he still asks before something serious that you didn't speak of yourself, once he has read text from elsewhere: that text may have put him up to it.
        // Files, commands and links were weighed one by one already, see Outside.
        let planted = serious && level == "never" && brain.sawOutside && !brain.weighed && !brain.told
        if !always, !planted, level == "never" || (level == "serious" && !serious) { if headless { print("  no need to ask:", title) }; return !Task.isCancelled }
        if headless, !waits { print("  asks:", title, "|", detail.replacingOccurrences(of: "\n", with: " / "), agree ? "-> yes" : "-> refused in test mode"); return agree }
        if Task.isCancelled || side == nil && quietBrain != nil { return false }   // nobody is there to press Yes for a scheduled job
        // One question at a time, whoever asks.
        while waiting, !Task.isCancelled { try? await Task.sleep(for: .milliseconds(150)) }; if Task.isCancelled { return false }; asker = side
        let detail = side.map { "For the side job \"\($0.title)\".\n\n" + detail } ?? detail
        ask = Ask(title: title, detail: guest == nil || title.contains(guestName) ? detail : "\(guestName) wants this. " + detail); if headless { print("  asks and waits:", title, "|", detail.replacingOccurrences(of: "\n", with: " / ")) }; show(true); set(.asking); if aloud { speak(title) }; talk?.asks(title)
        let ok = await withCheckedContinuation { answer = $0 }
        if Task.isCancelled { return false }; set(job == nil ? .idle : .thinking); if job == nil { settle() }; return ok
    }
    /// Shows a list and waits for a click or a spoken choice. Nil means cancelled.
    func choose(_ title: String, _ options: [Option], detail: String = "") async -> String? {
        if headless, !waits {
            print("  choose:", title, detail); for (i, o) in options.prefix(8).enumerated() { print("    \(i + 1). \(o.title) | \(o.note)") }
            guard !picks.isEmpty else { print("    -> cancelled in test mode"); return nil }
            let s = picks.removeFirst(), o = Ronin.match(s, options); print("    said \(s) -> \(o?.title ?? "no match")"); return o?.id
        }
        let side = Side.now; if Task.isCancelled || side == nil && quietBrain != nil { return nil }
        while waiting, !Task.isCancelled { try? await Task.sleep(for: .milliseconds(150)) }; if Task.isCancelled { return nil }; asker = side
        filter = ""; choice = Choice(title: title, options: options, detail: detail); show(true); set(.asking); if aloud { speak(title) }; talk?.asks(title + " " + options.prefix(6).map(\.title).joined(separator: ", "))
        let id = await withCheckedContinuation { picked = $0 }
        if Task.isCancelled { return nil }; set(job == nil ? .idle : .thinking); if job == nil { settle() }; return id
    }
    func pick(_ id: String?) { choice = nil; if reply.hasPrefix("I don't see that one.") { reply = "" }; asker = nil; filter = ""; picked?.resume(returning: id); picked = nil }
    static func match(_ said: String, _ all: [Option]) -> Option? {
        let t = said.lowercased().replacing(regex: "[.!?]+$", with: "").replacing(regex: "^(?:(?:please|use|pick|choose|open|take|in|on|the|project|thread|option|number) )+|(?: (?:one|project|thread|please))+$", with: "").trimmed
        // "Shall I use it?" with a way to stay as it is.
        if all.last?.id == "" { if said.groups("(?i)^(?:yes|yeah|yep|sure|ok(?:ay)?|please do|go ahead|do it|do that|use it|fine)\\b") != nil { return all[0] }; if said.groups("(?i)^(?:no|nope|don.?t|stay|leave it|keep)\\b") != nil { return all.last } }
        if all.first?.id == "new", said.groups("\\bnew\\b") != nil { return all[0] }
        let words = ["one": 1, "first": 1, "two": 2, "to": 2, "second": 2, "three": 3, "third": 3, "four": 4, "for": 4, "fourth": 4, "five": 5, "fifth": 5, "six": 6, "sixth": 6, "seven": 7, "seventh": 7, "eight": 8, "eighth": 8, "nine": 9, "ninth": 9, "ten": 10, "tenth": 10]
        let k = Mac.key(t.isEmpty ? said : t), names = all.map { Mac.key($0.title) }
        if let i = names.firstIndex(of: k) { return all[i] }
        if let n = Int(k) ?? words[k], n > 0, n <= all.count { return all[n - 1] }
        guard k.count > 2 else { return nil }
        if let i = names.firstIndex(where: { $0.hasPrefix(k) }) ?? names.firstIndex(where: { $0.contains(k) }) { return all[i] }
        let near = names.enumerated().map { ($0.offset, Mac.distance($0.element, k)) }.min { $0.1 < $1.1 }
        return near.flatMap { $0.1 <= max(1, k.count / 4) ? all[$0.0] : nil }
    }
    func decide(_ yes: Bool) { ask = nil; asker = nil; answer?.resume(returning: yes); answer = nil }
    /// `resume`: go on with what was paused, and nothing else. With nothing there, macOS starts its Music app for the play key; that is closed again.
    func media(_ a: String, resume: Bool = false) async -> String {
        let c: [String: Int32] = ["play": 0, "pause": 1, "next": 4, "previous": 5]; guard let v = c[a.lowercased()] else { return "I can play, pause, or skip." }
        func music() -> NSRunningApplication? { NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.Music").first { !$0.isTerminated } }
        let was = music() != nil; step(a.capitalized); let ok = Mac.media(v)
        if ok, v == 0, !was { for _ in 0..<10 { try? await Task.sleep(for: .milliseconds(120)); if let m = music() { if resume { m.terminate(); return "Nothing was paused. What should I play?" }; return "Nothing was paused, so Music has opened." } } }
        return ok ? ["play": "Playing.", "pause": "Paused.", "next": "Next one.", "previous": "Going back."][a.lowercased()]! : "Nothing answered the music controls."
    }
    func timer(_ minutes: Double, _ label: String) -> String {
        let n = minutes < 1 ? { "\($0) second\($0 == 1 ? "" : "s")" }(Int((minutes * 60).rounded())) : minutes == 1 ? "1 minute" : "\(minutes.formatted(.number.precision(.fractionLength(0...1)))) minutes"
        step("Timer: \(n)")
        Task { try? await Task.sleep(for: .seconds(minutes * 60)); show(true); if !headless { NSSound(named: "Glass")?.play() }; let s = label.isEmpty ? "Your \(n) are up." : "Time's up: \(label)."; if job == nil { you = "Timer"; steps = []; hits = []; tell(s) } else if aloud { speak(s) }; if headless { print("  timer:", s) } }
        return "Timer set for \(n)."
    }
    func pick(_ h: Hit) {
        if h.target.hasPrefix("t3app:") { Task { let r = await T3.show(String(h.target.dropFirst(6))); if r.code != 0 { reply = T3.problem(r) } }; return }
        if !h.isFile { if let u = URL(string: h.target) { Task { _ = await Tabs.show(u) } }; return }
        let u = URL(filePath: h.target); if Mac.isSafe(u) { _ = Mac.openFile(u) } else { NSWorkspace.shared.activateFileViewerSelecting([u]) }
    }

    // MARK: quick commands: instant, and they work with no brain at all
    private func quick(_ raw: String) async -> String? {
        let t = Words.tidy(raw).replacing(regex: "^(?:(?:hey|hi|ok|okay|so|um|uh|well|now|alright|all right|like|hmm|yeah|then|ron[iae]n|ronnie|just|please|can you|could you|will you|would you|i want you to|go ahead and)[,.]* +)+", with: "").replacing(regex: "[.!?]+$", with: "").replacing(regex: "(?:,? (?:please|for me|right now|now))+$", with: "").trimmed
        // "open Hum and set the volume to 30": every part must be a quick command, otherwise the brain takes all of it.
        var parts = t.replacing(regex: ",? (?:and then|then|and) ", with: "\u{1}").split(separator: "\u{1}").map(String.init)
        // "open WhatsApp and Notes": the second name is an app too.
        if parts.count > 1, parts[0].groups("^(?:open|launch|start) ") != nil { parts = parts.map { !simple($0) && Mac.app($0) != nil ? "open " + $0 : $0 } }
        guard parts.count > 1, parts.count < 5, parts.allSatisfy({ simple($0) }) else { return await one(t, Words.tidy(raw)) }
        var said: [String] = []; for p in parts { if let r = await one(p) { said.append(r) } }
        return said.joined(separator: " ")
    }
    private func browser(_ s: String) -> Bool { s.groups("^(?:the |my |a )?(?:web |internet |default )?browser$") != nil }
    private func simple(_ t: String) -> Bool {
        if !hasBrain, t.groups("^(?:search|google|look up)\\b .+$") != nil { return true }
        if let g = t.groups("^(?:open up|bring up|pull up|fire up|start up|open|launch|start) (.+)$") { return browser(g[1]) || Mac.app(g[1]) != nil || Mac.site(g[1]) != nil }
        if t.groups(Ronin.levels) != nil { return true }
        return t.groups("^(?:(?:set |turn |put )?(?:the )?(?:volume|sound)\\b.*\\d+|(?:turn |the |volume )*(?:volume )?(?:up|down)|mute|unmute|play|pause|next(?: song| track)?|previous(?: song| track)?)$") != nil
    }
    /// "reduce the brightness by 20%", "brightness 50", "turn the volume down 10", "dim the screen".
    private static let levels = "^(?:(reduce|lower|decrease|dim|drop|increase|raise|boost|brighten|set|change|turn|put|make) )?(?:(up|down) )?(?:the |my )?(?:(?:screen|display|mac)(?:'s)? )?(volume|sound|brightness|screen|display)(?: (up|down))?(?: (to|at|by))?(?: (\\d{1,3}) ?(?:%|percent)?)?$"
    private func level(_ t: String) async -> String? {
        guard let g = t.groups(Ronin.levels) else { return nil }
        let verb = g[1].lowercased(), dir = (g[2] + g[4]).lowercased(), noun = g[3].lowercased(), light = !["volume", "sound"].contains(noun), n = Int(g[6])
        if ["screen", "display"].contains(noun), !["dim", "brighten"].contains(verb) { return nil }
        let sign = dir == "down" || ["reduce", "lower", "decrease", "dim", "drop"].contains(verb) ? -1 : dir == "up" || ["increase", "raise", "boost", "brighten"].contains(verb) ? 1 : 0
        guard n != nil || sign != 0, !(g[5].lowercased() == "by" && sign == 0) else { return nil }
        let to = g[5].lowercased() == "to" || g[5].lowercased() == "at" || sign == 0
        guard !(to && n == nil) else { return nil }
        if light { return Mac.brightness(to ? n : nil, change: to ? nil : sign * (n ?? 15)) }
        return to ? await Mac.volume(n!) : await Mac.volume(by: sign * (n ?? 15))
    }
    private func one(_ t: String, _ raw: String = "") async -> String? {
        if t.groups("^stop$") != nil { sides.forEach(halt) }
        if t.groups("^(stop|quiet|shut up|be quiet|never ?mind)$") != nil { return "" }
        if Ronin.calls(t) || Ronin.calls(raw) { return "Yes, I hear you." }
        if raw.groups("^(?:(?:hey|hi|hello)[,. ]*)+(?:ronin|ronan)?[.!? ]*$") != nil { return "Hello. What can I do?" }
        if let on = Recorder.meant(t) { step(on ? "Recording the screen" : "Ending the recording"); return on ? await Recorder.start() : await Recorder.stop() }
        if t.groups("^(?:clear|delete|erase|wipe|empty|reset|forget)(?: (?:all|everything|of|the|this|that|my|our|your|whole|old))*(?: (?:chats?|conversations?|talk|history|messages))+(?: (?:in|on|of|from|with) (?:the |this |your |my )*(?:ronin(?:'s)?|you)?(?: ?(?:menu|panel|window|app))?)?$") != nil { brain.forget(); sides.removeAll { !$0.running }; Remote.shared.forget(); lastSteps = []; return "Cleared. We start fresh." }
        if t.groups("^(hide|go away|disappear|hide yourself)$") != nil { onHide?(); return "" }
        if t.groups("^(?:(?:quit|exit|close|shut ?down)(?: ronin| yourself)|quit|exit|goodbye|bye|go to sleep)$") != nil { if far { return "Then you couldn't reach me from your phone any more. Quit me at the Mac." }; if headless { return "(would quit)" }; NSApp.terminate(nil); return "" }
        if let g = t.groups("^(?:set |start )?(?:a |an )?(?:timer (?:for|of) )?(\\d+(?:\\.\\d+)?|an?) ?-?(second|minute|min|hour)s?(?: timer)?(?: for (.+))?$"), t.groups("timer") != nil {
            let n = Double(g[1]) ?? 1; return timer(g[2].hasPrefix("s") ? n / 60 : g[2].hasPrefix("h") ? n * 60 : n, g[3])
        }
        if !far, let s = await Screen.atOnce(t, self) { return s }
        // "Go to my browser", "go to YouTube", "open a new tab and go to Wikipedia". Words that are also parts of a page or of the settings stay with the brain, which knows what is open.
        if let g = t.groups("^(?:open|make|get)(?: me)?(?: an?| one)? new tab,?(?: and)?(?: then)? (?:go to|goto|open) (.+)$"), let u = Mac.site(g[1]) { step("Opening \(u.host() ?? "")"); return await Tabs.show(u) }
        // "My RDR browser": a name that was heard wrong. When no app is called that, it is the one browser that is yours.
        if let g = t.groups("^(?:open|launch|start|go(?: back)? to|switch to|bring up|take me to) ((?:the |my )?((?:[a-z.]+ ){1,2})browser)$"), let a = [g[1], g[2].trimmed].lazy.compactMap({ Mac.app($0) }).first(where: { Mac.surfs($0.url) }) { step("Opening \(a.name)"); return await Mac.openApp(a.name) }
        if let g = t.groups("^(?:open|launch|start|go(?: back)? to|switch to|bring up|take me to) ((?:the |my )?((?:[a-z.]+ ){1,2})browser)$"), g[2].groups("\\b(?:tor|private|new|other|another|different|second|phone|file|test)\\b") == nil, let id = Mac.browser(mine: true), let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) { let n = u.deletingPathExtension().lastPathComponent; step("Opening \(n)"); return await Mac.openApp(n) }
        if let g = t.groups("^(?:go|switch|jump|take me|get me|bring me)(?: back)?(?: over)? to (.+)$"), g[1].groups("^(?:the |my )?(?:settings?|system settings|calendar|mail|messages|notes|photos|music|contacts|maps|reminders|home|news|files|store|x)$") == nil {
            if browser(g[1]), let id = Mac.browser(mine: true), let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) { let n = u.deletingPathExtension().lastPathComponent; step("Opening \(n)"); return await Mac.openApp(n) }
            let n = g[1].replacing(regex: "^(?:the|my) | app$", with: ""); if Mac.exact(n), let a = Mac.app(n) { step("Opening \(a.name)"); return await Mac.openApp(a.name) }
            if let u = Mac.site(g[1]) { step("Opening \(u.host() ?? "")"); return await Tabs.visit(u) }
        }
        // Two jobs in one sentence: the brain does both.
        if hasBrain, t.groups("\\bthen\\b|(?:,| and| &) (?:also |please )?(?:tell|show|find|search|look|open|play|click|type|write|send|make|read|check|go|remind|set|ask)\\b") != nil { return nil }
        if t.groups("^(what(?:'s| is) the time|what time is it|time)$") != nil { let f = DateFormatter(); f.dateFormat = "h:mm a"; return "It's \(f.string(from: Date()))." }
        if t.groups("^(what(?:'s| is) (?:the date|today's date)|what day is it(?: today)?)$") != nil { let f = DateFormatter(); f.dateFormat = "EEEE, d MMMM"; return "It's \(f.string(from: Date()))." }
        if t.groups("\\b(?:and|then|which|cheapest|best) ?(?:then )?(?:buy|order|add|compare|choose|pick|sort|filter|give|say|read|put|save|is|are|one)?\\b.*\\b(?:it|them|me|one|first|results?|cheapest|best)\\b") == nil, let u = Web.onSite(t) { step("Searching on \(u.host()?.replacing(regex: "^www\\.", with: "") ?? "the site")"); let r = await Tabs.show(u); return r.hasPrefix("Opened") || r.hasPrefix("Changed") || r.hasPrefix("Opening") ? "Here are the results on \(u.host()?.replacing(regex: "^www\\.", with: "") ?? "the site")." : r }
        // "Open the wifi settings": macOS has an address for each page. "The settings of this video" is none of them and stays with the brain.
        if let g = t.groups("^(?:open|show me|show|go to|take me to|bring up)(?: up)? (?:the |my )?(.+?) (?:settings|preferences)(?: page)?(?: (?:in|on|of) (?:the |my |this )?(?:mac|computer|system settings))?$"), let u = Mac.page(g[1]) { step("Opening the \(g[1]) settings"); return await Mac.openPage(u, g[1]) }
        // "Skip to 2 minutes", "go back ten seconds": the video in front, at once. With no video there the brain looks what is meant.
        if !far, Config.only == nil, let to = Screen.moment(t), Mac.browser(mine: true) != nil { let r = await Screen.player(brain, to: to, speed: nil, subtitles: ""); if r.groups("shows no YouTube|is no YouTube|is no time|No browser|shows no window") == nil { return r.replacing(regex: "^The player is at (\\S+) of .*$", with: "It's at $1 now.") } }
        if let g = t.groups("^(?:open|show me|show) (?:me )?(?:a |the )?(?:(?:web|google|internet) )?search(?: results)? (?:for|on|about) (.+)$") { step("Opening a search"); return await Tabs.show(Web.searchPage(g[1])) }
        if let g = t.groups("^(?:open up|bring up|pull up|fire up|start up|open|launch|start) (.+)$") ?? (Mac.exact(t) ? ["", t] : nil) {
            let named = g[1].groups(" app$") != nil
            if browser(g[1]), let id = Mac.browser(mine: true), let u = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) { let n = u.deletingPathExtension().lastPathComponent; step("Opening \(n)"); return await Mac.openApp(n) }
            // "Open Bluetooth" is the page of the settings, not "Bluetooth File Exchange".
            if !Mac.exact(g[1]), Mac.app(g[1]) != nil, let u = Mac.page(g[1]) { step("Opening the \(g[1]) settings"); return await Mac.openPage(u, g[1]) }
            if let a = Mac.app(g[1]) { step("Opening \(a.name)"); return await Mac.openApp(a.name) }
            // More than one fits: you say which, he never guesses.
            if case .several(let l) = Mac.named(g[1]), let id = await choose("Which one?", l.prefix(9).map { .init(id: $0.name, title: $0.name) }) { step("Opening \(id)"); return await Mac.openApp(id) } else if case .several = Mac.named(g[1]) { return "All right, nothing opened." }
            if !named, let u = Mac.site(g[1]) { step("Opening \(u.host() ?? "")"); return await Tabs.show(u) }
            if hasBrain { return nil }
            let w = g[1].replacing(regex: "^(the|my) | (file|document|folder)$", with: ""); step("Finding \(w)"); found(await Mac.findFiles(w))
            return hits.isEmpty ? "I can't find an app, site or file called \(w)." : "No app by that name, but these files match. Pick one."
        }
        if let g = t.groups("^(?:quit|close) (.+)$"), let a = Mac.app(g[1]) { step("Closing \(a.name)"); let r = await Mac.quitApp(a.name)
            // Not running: then "the settings" are the ones on the page or in the window in front of the user, and the brain can see those.
            if r.hasSuffix("isn't running.") { return hasBrain ? nil : r }
            return !r.contains("still open") ? r : hasBrain ? nil : "\(a.name) is still open. It may be asking whether to save something." }
        if let s = await level(t) { return s }
        if let g = t.groups("^(?:set |turn |put )?(?:the )?(?:volume|sound)(?: up| down)?(?: to| at)? (\\d{1,3}) ?(?:%|percent)?$") { step("Volume \(g[1])"); return await Mac.volume(Int(g[1]) ?? 50) }
        if let g = t.groups("^(?:turn (?:the )?(?:volume|sound) (up|down)|(?:turn |volume )(up|down)(?: the (?:volume|sound))?|(louder|quieter))$") {
            let up = ["up", "louder"].contains((g[1] + g[2] + g[3]).lowercased()); step(up ? "Louder" : "Quieter"); return await Mac.volume(by: up ? 15 : -15)
        }
        if t.groups("^mute(?: the)?(?: sound| volume)?$") != nil { step("Muting"); return await Mac.mute(true) }
        if t.groups("^unmute(?: the)?(?: sound| volume)?$") != nil { step("Unmuting"); return await Mac.mute(false) }
        if t.groups("^(?:play|resume)(?: (?:the )?(?:music|song))?$") != nil { return await media("play") }
        if t.groups("^pause(?: (?:the )?(?:music|song))?$") != nil { return await media("pause") }
        // "pause it", "play it again": the music or video that is on.
        if !Recorder.on, let g = t.groups("^(?:(pause)|(?:resume|unpause|continue|play))(?: (?:it|this|that)| (?:the |this |that )(?:music|song|video|track|stream))( again)?$"), !g[1].isEmpty || !g[2].isEmpty || t.groups("^(?:resume|unpause) ") != nil { return await media(g[1].isEmpty ? "play" : "pause", resume: true) }
        if t.groups("^(?:next|skip)(?: (?:the |this )?(?:song|track))?$") != nil { return await media("next") }
        if t.groups("^previous(?: (?:song|track))?$") != nil { return await media("previous") }
        if let g = t.groups("^(?:search|google|look up)(?: the web| online| google)?(?: for)? (.+?)( (?:in|on) (?:my |the )?browser)?$") {
            if !g[2].isEmpty { step("Searching in your browser"); return await Tabs.show(Web.searchPage(g[1])) }
            if hasBrain { return nil }   // the brain searches, reads and answers
            step("Searching: \(g[1])"); found(await Web.search(g[1]))
            guard let h = hits.first else { return "The search came back empty." }
            return "Here's what I found. The top result is \(h.title.components(separatedBy: " | ")[0].components(separatedBy: " - ")[0])."
        }
        if let g = t.groups("^(?:find|where is|where's|locate) (?:the |my |a )?(?:(?:file|files|document|folder)s? (?:called |named |about )?)?(.+?)(?: files?| documents?| folder)?$"), !hasBrain || t.groups("\\b(file|files|document|folder|pdf)\\b") != nil && g[1].groups("\\b(?:newest|latest|last|recent|oldest|biggest|largest|smallest|every|all|in|from|with|that|which|where|on|inside|bigger|older|newer)\\b") == nil {
            step("Finding files: \(g[1])"); found(await Mac.findFiles(g[1])); return hits.isEmpty ? "I found no file for \(g[1])." : hits.count == 1 ? "Found one: \(hits[0].title)." : "Found \(hits.count). The newest is \(hits[0].title)."
        }
        if let g = t.groups("^(?:take a |make a |add a )?note(?: that| down)?[:,]? (.+)$") { step("Writing a note"); return Mac.note(g[1]) }
        if let g = t.groups("^remember(?: that)? (.+)$") { step("Remembering"); return Mac.append("- " + g[1], to: Config.memory) ? "I'll remember that." : "I couldn't save that." }
        if let g = t.groups("^remind me (?:to |about )?(.+)$") {
            var what = g[1], when: Date?
            if let d = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.date.rawValue), let m = d.firstMatch(in: what, range: NSRange(what.startIndex..., in: what)), let r = Range(m.range, in: what) { when = m.date; what.removeSubrange(r) }
            if when == nil, what.groups("\\bin (\\d+|a|an|half) (min|hour|day)") != nil || hasBrain {
                if let m = what.groups("^(.*?) ?\\bin (\\d+|an?) (minute|min|hour|day)s?\\b(.*)$") { let n = Double(m[2]) ?? 1; when = Date() + n * (m[3].hasPrefix("m") ? 60 : m[3].hasPrefix("h") ? 3600 : 86400); what = m[1] + m[4] } else { return nil }
            }
            what = what.replacing(regex: "\\s+", with: " ").replacing(regex: "^(to |at |on )+| (to|at|on|by)$", with: "").trimmed
            step("Adding a reminder"); return await Mac.remind(what, at: when)
        }
        if let g = t.groups("^what(?:'s| is| do i have)(?: there)? (?:on )?(?:my )?(?:calendar|schedule)(?: for)? ?(today|tomorrow)?$") ?? t.groups("^what do i have (today|tomorrow)$") {
            step("Checking your calendar"); let day = g[1].lowercased() == "tomorrow" ? 1 : 0, start = Calendar.current.date(byAdding: .day, value: day, to: Calendar.current.startOfDay(for: Date()))!
            guard let e = await Mac.events(from: start, days: 1) else { return "I don't have permission for your calendar yet. Allow it in System Settings, Privacy." }
            let d = day == 1 ? "tomorrow" : "today"; return e.isEmpty ? "Nothing on your calendar \(d)." : "\(e.count) thing\(e.count == 1 ? "" : "s") \(d). " + e.prefix(6).joined(separator: ". ") + "."
        }
        return nil
    }
}
