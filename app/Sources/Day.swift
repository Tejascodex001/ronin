import AppKit
import Contacts
import EventKit

/// The user's day: events with their end, place, guests and link, the free time between them, changing and cancelling, reminders, and people's addresses.
@MainActor enum Day {
    private static var shown: [EKEvent] = [], open: [EKReminder] = []
    private static var store: EKEventStore { Mac.store }
    private static let locked = "This tool has no permission yet; the user can allow it in System Settings, Privacy & Security. To read what they asked for now, use the Calendar or Reminders app itself with look_at_screen: that works without it. If neither works, say so."

    static let tools: [Tool] = [
        Tool("calendar_events", "Read the user's calendar: each event with its number, start, end, place, guests and meeting link, and what is still free each day. Look here before you say when the user has time.", [Tools.need("start", "First day, YYYY-MM-DD"), Tools.need("days", "Number of days, 1 to 31", "integer"), Tools.need("find", "Only events with these words, such as a name", optional: true)]) { a, b in await read(a, b) },
        Tool("add_event", "Put an event on the user's calendar. Invites nobody. Tells you when something else is at that time already.", [Tools.need("title", "Event name"), Tools.need("start", "YYYY-MM-DD HH:MM, local time. Only the day for a whole day"), Tools.need("minutes", "Length in minutes. Leave out for one hour", "integer", optional: true), Tools.need("place", "Where", optional: true), Tools.need("notes", "What belongs to it, such as a link", optional: true), Tools.need("repeats", "daily, weekly, monthly or yearly. Leave out for once", optional: true)]) { a, b in await add(a, b) },
        Tool("change_event", "Move, rename or cancel an event that is on the calendar. Call calendar_events first. Give only what changes.", [Tools.need("number", "Its number in the last calendar_events", "integer"), Tools.need("title", "Its title, copied from there"), Tools.need("start", "New start, YYYY-MM-DD HH:MM", optional: true), Tools.need("minutes", "New length", "integer", optional: true), Tools.need("name", "New title", optional: true), Tools.need("place", "New place", optional: true), Tools.need("cancel", "true to take it off the calendar", "boolean", optional: true), Tools.need("all", "true for a repeating event when all from this one on are meant", "boolean", optional: true)]) { a, b in await change(a, b) },
        Tool("reminders", "Read the user's open reminders, with when they are due, or tick some off.", [.init(name: "done", type: "array", about: "To tick off, after you have read them", optional: true, items: [Tools.need("number", "Its number in the last list", "integer"), Tools.need("text", "Its first words, copied from there")])]) { a, b in await reminders(a, b) },
        Tool("add_reminder", "Add a reminder to the Reminders app.", [Tools.need("text", "What"), Tools.need("at", "When, YYYY-MM-DD HH:MM in local time; leave out for none", optional: true)]) { a, b in
            if !a.text("at").isEmpty, a.date("at") == nil { return "I need a time like 2026-12-26 10:00." }
            b.ronin.step("Adding a reminder"); return await Mac.remind(a.text("text"), at: a.date("at")) },
        Tool("find_contact", "Look up a person in the user's contacts: mail addresses, phone numbers, company. Use it before you write to somebody, and never guess an address.", [Tools.need("name", "The name, or part of it")]) { a, b in await contact(a, b) }]

    // MARK: reading
    private static func clock(_ d: Date) -> String { let f = DateFormatter(); f.dateFormat = "h:mm a"; return f.string(from: d) }
    private static func dayName(_ d: Date) -> String { let f = DateFormatter(); f.dateFormat = "EEEE d MMMM"; return f.string(from: d) }
    static func link(_ e: EKEvent) -> String? {
        let t = [e.url?.absoluteString, e.location, e.notes].compactMap { $0 }.joined(separator: " ")
        return t.groups("(https://[^\\s<>\"')]*(?:meet\\.google\\.com|zoom\\.us|teams\\.(?:microsoft|live)\\.com|webex\\.com|whereby\\.com|meet\\.jit\\.si|slack\\.com/huddle)[^\\s<>\"')]*)")?[1]
    }
    /// Guests besides the user. Changing such an event may tell them.
    private static func guests(_ e: EKEvent) -> [String] { (e.attendees ?? []).filter { !$0.isCurrentUser && $0.participantType != .room }.map { $0.name ?? $0.url.absoluteString.replacingOccurrences(of: "mailto:", with: "") } }
    private static func line(_ e: EKEvent, most: Int) -> String {
        let c = Calendar.current, several = !e.isAllDay && !c.isDate(e.startDate, inSameDayAs: e.endDate), g = guests(e)
        var s = e.isAllDay ? "All day" : several ? "\(dayName(e.startDate)) \(clock(e.startDate)) to \(dayName(e.endDate)) \(clock(e.endDate))" : "\(clock(e.startDate)) to \(clock(e.endDate))"; s += ": \(e.title ?? "Untitled")"
        if let p = e.location?.trimmed, !p.isEmpty, !p.hasPrefix("http") { s += " | at \(p.replacingOccurrences(of: "\n", with: ", ").prefix(120))" }; if let l = link(e) { s += " | link \(l)" }
        if !g.isEmpty { s += " | with \(g.prefix(most).joined(separator: ", "))\(g.count > most ? " and \(g.count - most) more" : "")" }
        if let me = e.attendees?.first(where: \.isCurrentUser)?.participantStatus { if me == .pending { s += " | not answered yet" } else if me == .declined { s += " | declined" } }
        if e.hasRecurrenceRules { s += " | repeats" }; if e.status == .canceled { s += " | cancelled by its host" }; return s
    }
    /// Only what takes the user's time: not whole days, not what is declined, cancelled or marked as free.
    private static func busy(_ e: EKEvent) -> Bool { !e.isAllDay && e.availability != .free && e.status != .canceled && e.attendees?.first(where: \.isCurrentUser)?.participantStatus != .declined }
    /// The gaps of half an hour or more between nine and six.
    static func free(_ day: Date, _ l: [(Date, Date)], now: Date = Date()) -> [(Date, Date)] {
        let c = Calendar.current; guard var at = c.date(bySettingHour: 9, minute: 0, second: 0, of: day), let end = c.date(bySettingHour: 18, minute: 0, second: 0, of: day) else { return [] }
        if c.isDate(day, inSameDayAs: now) { at = max(at, now) }; var out: [(Date, Date)] = []
        for (a, b) in l.sorted(by: { $0.0 < $1.0 }) where b > at && a < end { if a.timeIntervalSince(at) >= 1800 { out.append((at, a)) }; at = max(at, b) }
        if end.timeIntervalSince(at) >= 1800 { out.append((at, end)) }; return out
    }
    private static func read(_ a: Args, _ b: Brain) async -> String {
        b.ronin.step("Checking your calendar"); b.sawPrivate = true; b.sawOutside = true
        guard await within(60, { try? await store.requestFullAccessToEvents() }) == true else { return locked }
        let c = Calendar.current, from = c.startOfDay(for: a.date("start") ?? Date()), days = max(1, min(31, a.int("days") ?? 1)), end = c.date(byAdding: .day, value: days, to: from)!, find = a.text("find").lowercased()
        store.refreshSourcesIfNecessary(); let all = store.events(matching: store.predicateForEvents(withStart: from, end: end, calendars: trial.map { [$0] })).sorted { ($0.startDate, $0.title ?? "") < ($1.startDate, $1.title ?? "") }
        shown = Array((find.isEmpty ? all : all.filter { e in (([e.title, e.location, e.notes].compactMap { $0 }) + guests(e)).joined(separator: " ").lowercased().contains(find) }).prefix(80)); var out: [String] = []
        for i in 0..<days {
            let d = c.date(byAdding: .day, value: i, to: from)!, next = c.date(byAdding: .day, value: 1, to: d)!, l = shown.enumerated().filter { $0.element.startDate < next && ($0.element.endDate > d || $0.element.startDate >= d) }
            if l.isEmpty, !find.isEmpty { continue }; if l.isEmpty, days > 7 { continue }
            var s = dayName(d) + (c.isDateInToday(d) ? " (today)" : c.isDateInTomorrow(d) ? " (tomorrow)" : "") + (l.isEmpty ? ": nothing" : ""); for (n, e) in l { s += "\n  [\(n + 1)] " + line(e, most: days > 1 ? 4 : 10) }
            let hot = all.filter { busy($0) && $0.startDate < next && $0.endDate > d }.map { ($0.startDate!, $0.endDate!) }
            for (n, e) in l where busy(e) { for (m, f) in l where m > n && busy(f) && f.startDate < e.endDate && f.endDate > e.startDate { s += "\n  [\(n + 1)] and [\(m + 1)] are at the same time" } }
            if find.isEmpty, days <= 14, !l.isEmpty, next > Date() { let g = free(d, hot); s += "\n  Free between 9 and 6: " + (g.isEmpty ? "nothing" : g.map { "\(clock($0.0)) to \(clock($0.1))" }.joined(separator: ", ")) }
            out.append(s)
        }
        return shown.isEmpty ? (find.isEmpty ? "Nothing on the calendar in these \(days) days." : "No event with \"\(find)\" in these \(days) days.") : out.joined(separator: "\n") + (days > 7 ? "\nDays that are not listed have nothing." : "")
    }

    // MARK: adding and changing
    private static func clash(_ s: Date, _ e: Date, but own: EKEvent? = nil) -> String {
        let l = store.events(matching: store.predicateForEvents(withStart: s, end: e, calendars: trial.map { [$0] })).filter { busy($0) && $0.startDate < e && $0.endDate > s && $0.eventIdentifier != own?.eventIdentifier }
        return l.isEmpty ? "" : " At that time there is also: " + l.prefix(4).map { "\($0.title ?? "Untitled"), \(clock($0.startDate)) to \(clock($0.endDate))" }.joined(separator: "; ") + ". Tell the user."
    }
    private static func add(_ a: Args, _ b: Brain) async -> String {
        guard let d = a.date("start") else { return "I need a start like 2026-12-26 10:00." }; guard !a.text("title").isEmpty else { return "I need a title." }
        let whole = !a.text("start").contains(":"), m = max(5, min(20_160, a.int("minutes") ?? 60)), kinds: [String: EKRecurrenceFrequency] = ["daily": .daily, "weekly": .weekly, "monthly": .monthly, "yearly": .yearly], often = a.text("repeats").lowercased()
        guard often.isEmpty || kinds[often] != nil else { return "repeats has to be daily, weekly, monthly or yearly." }
        guard await within(60, { try? await store.requestFullAccessToEvents() }) == true, let c = trial ?? store.defaultCalendarForNewEvents else { return locked }
        guard await b.ronin.confirm("Add this to your calendar?", "\(a.text("title"))\n" + (whole ? "\(dayName(d)), the whole day" : "\(Tools.when(d)), \(m) minutes") + (often.isEmpty ? "" : ", \(often)") + (a.text("place").isEmpty ? "" : "\n\(a.text("place"))")) else { return Tools.no }
        b.ronin.step("Adding to your calendar"); let e = EKEvent(eventStore: store); e.title = a.text("title"); e.calendar = c; e.isAllDay = whole; e.startDate = d; e.endDate = whole ? d : d + Double(m) * 60
        if !a.text("place").isEmpty { e.location = a.text("place") }; if !a.body("notes").isEmpty { e.notes = a.body("notes") }; if let k = kinds[often] { e.addRecurrenceRule(EKRecurrenceRule(recurrenceWith: k, interval: 1, end: nil)) }
        do { try store.save(e, span: .thisEvent) } catch { return "Nothing was added: \(error.localizedDescription)" }
        return "Added to your calendar \(c.title): \(e.title!), \(dayName(d))" + (whole ? ", the whole day." : ", \(clock(d)) to \(clock(e.endDate)).") + (whole ? "" : clash(d, e.endDate, but: e))
    }
    private static func change(_ a: Args, _ b: Brain) async -> String {
        guard let n = a.int("number"), shown.indices.contains(n - 1) else { return "Nothing was changed: there is no such number. Call calendar_events first." }
        let e = shown[n - 1], was = e.title ?? "Untitled"; guard same(was, a.text("title")) else { return "Nothing was changed: number \(n) is \"\(was)\", not \"\(a.text("title"))\". Call calendar_events again." }
        guard e.refresh() else { return "Nothing was changed: that event is not there any more. Call calendar_events again." }; guard e.calendar.allowsContentModifications else { return "Nothing was changed: the calendar \(e.calendar.title) can only be read." }
        let g = guests(e), mine = e.organizer?.isCurrentUser ?? true, off = a.yes("cancel"), far = a.yes("all") && e.hasRecurrenceRules, long = e.endDate.timeIntervalSince(e.startDate), old = (e.startDate!, e.endDate!)
        if !mine, !off { return "Nothing was changed: \(e.organizer?.name ?? "somebody else") made this event, so only they can move it. The user can ask them, or decline it." }
        var start = e.startDate!, end = e.endDate!, says: [String] = []
        if !a.text("start").isEmpty { guard let d = a.date("start") else { return "I need a start like 2026-12-26 10:00." }; start = d; end = d + long; says.append("to \(Tools.when(d))") }
        if let m = a.int("minutes") { guard m >= 5, m <= 20_160 else { return "The length has to be between 5 and 20160 minutes." }; end = start + Double(m) * 60; says.append("\(m) minutes long") }
        if !a.text("name").isEmpty { says.append("called \(a.text("name"))") }; if !a.text("place").isEmpty { says.append("at \(a.text("place"))") }; guard off || !says.isEmpty else { return "Nothing was changed: say what should be different." }
        let who = g.isEmpty ? "" : "\n\nWith \(g.prefix(6).joined(separator: ", ")). They may get a message about it.", which = e.hasRecurrenceRules ? (far ? "\nThis one and all later ones" : "\nOnly this one") : ""
        guard await b.ronin.confirm(off ? "Cancel \(was)?" : "Change \(was)?", "\(Tools.when(e.startDate))\(off ? "" : "\n" + says.joined(separator: ", "))\(which)\(who)", serious: off || !g.isEmpty, always: !g.isEmpty) else { return Tools.no }
        b.ronin.step(off ? "Cancelling \(was)" : "Changing \(was)"); let span: EKSpan = far ? .futureEvents : .thisEvent
        do {
            if off { try store.remove(e, span: span); return "Taken off the calendar: \(was), \(Tools.when(old.0)).\(which.replacingOccurrences(of: "\n", with: " "))" }
            e.startDate = start; e.endDate = end; if !a.text("name").isEmpty { e.title = a.text("name") }; if !a.text("place").isEmpty { e.location = a.text("place") }; try store.save(e, span: span)
            return "Changed: \(e.title ?? was), \(dayName(e.startDate)), \(clock(e.startDate)) to \(clock(e.endDate)).\(which.replacingOccurrences(of: "\n", with: " "))" + (says.contains { $0.hasPrefix("to ") || $0.hasSuffix("long") } ? clash(start, end, but: e) : "") + (g.isEmpty ? "" : " Guests: \(g.prefix(6).joined(separator: ", ")).")
        } catch { store.reset(); shown = []; return "Nothing was changed: \(error.localizedDescription)" }
    }
    /// A number alone could be of an older list, so the words have to fit too.
    static func same(_ a: String, _ b: String) -> Bool { func f(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }; let x = f(a), y = f(b); return x == y || y.count >= 4 && x.hasPrefix(y) || x.isEmpty && y.isEmpty }

    // MARK: reminders
    private static func reminders(_ a: Args, _ b: Brain) async -> String {
        guard await within(60, { try? await store.requestFullAccessToReminders() }) == true else { return locked }; b.sawPrivate = true; b.sawOutside = true; let l = a.list("done")
        if !l.isEmpty {
            var hit: [EKReminder] = [], bad: [String] = []; for x in l { if let n = x.int("number"), open.indices.contains(n - 1), same(open[n - 1].title ?? "", x.text("text")) { hit.append(open[n - 1]) } else { bad.append("\"\(x.text("text"))\"") } }
            guard bad.isEmpty else { return "Nothing was ticked: \(bad.joined(separator: ", ")) is not in the last list under that number. Read them first." }
            guard await b.ronin.confirm("Tick off \(hit.count == 1 ? "this reminder" : "these \(hit.count) reminders")?", hit.map { $0.title ?? "" }.joined(separator: "\n")) else { return Tools.no }
            b.ronin.step("Ticking off"); do { for r in hit { r.isCompleted = true; try store.save(r, commit: false) }; try store.commit() } catch { store.reset(); return "Nothing was ticked: \(error.localizedDescription)" }; return "Ticked off: \(hit.compactMap(\.title).joined(separator: "; "))."
        }
        b.ronin.step("Looking at your reminders"); let s = store
        open = await withCheckedContinuation { (k: CheckedContinuation<Sent, Never>) in s.fetchReminders(matching: s.predicateForIncompleteReminders(withDueDateStarting: nil, ending: nil, calendars: nil)) { k.resume(returning: Sent(l: $0 ?? [])) } }.l
        func due(_ r: EKReminder) -> Date? { r.dueDateComponents.flatMap { Calendar.current.date(from: $0) } }
        open = Array(open.sorted { (due($0) ?? .distantFuture, $0.title ?? "") < (due($1) ?? .distantFuture, $1.title ?? "") }.prefix(100)); let many = Set(open.map(\.calendar.calendarIdentifier)).count > 1
        return open.isEmpty ? "No open reminders." : open.enumerated().map { i, r in "[\(i + 1)] \(r.title ?? "")" + (due(r).map { " | due " + (r.dueDateComponents?.hour == nil ? dayName($0) : Tools.when($0)) + ($0 < Date() && !Calendar.current.isDateInToday($0) ? " (late)" : "") } ?? "") + (many ? " | \(r.calendar.title)" : "") }.joined(separator: "\n")
    }
    private struct Sent: @unchecked Sendable { let l: [EKReminder] }

    // MARK: people
    private static func contact(_ a: Args, _ b: Brain) async -> String {
        let name = a.text("name"); guard name.count > 1 else { return "I need a name." }; b.ronin.step("Looking in your contacts"); let s = CNContactStore()
        guard await within(60, { try? await s.requestAccess(for: .contacts) }) == true else { return locked }; b.sawPrivate = true
        let keys = [CNContactFormatter.descriptorForRequiredKeys(for: .fullName), CNContactOrganizationNameKey, CNContactJobTitleKey, CNContactEmailAddressesKey, CNContactPhoneNumbersKey] as [Any] as! [CNKeyDescriptor]
        var l = (try? s.unifiedContacts(matching: CNContact.predicateForContacts(matchingName: name), keysToFetch: keys)) ?? []
        if l.isEmpty { let q = CNContactFetchRequest(keysToFetch: keys), w = name.lowercased(); try? s.enumerateContacts(with: q) { c, stop in if c.organizationName.lowercased().contains(w) || (CNContactFormatter.string(from: c, style: .fullName) ?? "").lowercased().contains(w) { l.append(c) }; if l.count > 15 { stop.pointee = true } } }
        guard !l.isEmpty else { return "Nobody called \"\(name)\" is in the contacts. Their address may be in the user's mail." }
        return l.prefix(15).map { c in
            func kind(_ s: String?) -> String { s.map { " (" + CNLabeledValue<NSString>.localizedString(forLabel: $0) + ")" } ?? "" }
            return ([CNContactFormatter.string(from: c, style: .fullName) ?? c.organizationName, [c.jobTitle, c.organizationName].filter { !$0.isEmpty }.joined(separator: ", ")] + c.emailAddresses.map { "\($0.value)\(kind($0.label))" } + c.phoneNumbers.map { "\($0.value.stringValue)\(kind($0.label))" }).filter { !$0.isEmpty }.joined(separator: " | ") }.joined(separator: "\n") + (l.count > 1 ? "\nMore than one fits. If it isn't clear who is meant, ask." : "")
    }

    // MARK: trying it out
    private static var trial: EKCalendar?
    /// Makes a calendar and a reminder list of its own on this Mac, tries everything in them, in a week of 2031, and takes them away again. Nothing of the user is touched.
    static func test(_ b: Brain) async -> String {
        guard EKEventStore.authorizationStatus(for: .event) == .fullAccess, EKEventStore.authorizationStatus(for: .reminder) == .fullAccess else { return "no permission" }
        var good = 0, bad: [String] = []; func ok(_ w: String, _ x: Bool, _ r: String = "") { if x { good += 1 } else { bad.append("WRONG: \(w) | \(r)") } }
        func at(_ h: Int, _ m: Int = 0) -> Date { Calendar.current.date(from: DateComponents(year: 2031, month: 3, day: 3, hour: h, minute: m))! }
        let g = free(at(0), [(at(10), at(11)), (at(10, 30), at(12)), (at(13), at(13, 15)), (at(17, 45), at(19))]).map { "\(clock($0.0))-\(clock($0.1))" }; ok("free time", g == ["9:00 AM-10:00 AM", "12:00 PM-1:00 PM", "1:15 PM-5:45 PM"], "\(g)"); ok("words have to fit", same("Call Meena", "call meena") && !same("Call Meena", "Call Ravi") && !same("Call Meena", "ca"))
        guard let place = store.sources.first(where: { $0.sourceType == .local }) ?? store.sources.first(where: { $0.title == "iCloud" }) ?? store.defaultCalendarForNewEvents?.source else { return "no place for a test calendar" }
        let c = EKCalendar(for: .event, eventStore: store); c.title = "Ronin Test"; c.source = place; do { try store.saveCalendar(c, commit: true) } catch { return "no test calendar could be made: \(error.localizedDescription)" }; trial = c
        defer { trial = nil; try? store.removeCalendar(c, commit: true) }
        func call(_ n: String, _ a: [String: Any]) async -> String { await tools.first { $0.name == n }!.run(Args(raw: a), b) }
        var r = await call("add_event", ["title": "Demo for Meena", "start": "2031-03-03 11:00", "minutes": 45, "place": "Room 2", "notes": "https://meet.google.com/abc-defg-hij"]); ok("added", r.hasPrefix("Added") && !r.contains("also"), r)
        r = await call("add_event", ["title": "Dentist", "start": "2031-03-03 11:30"]); ok("tells of the clash", r.contains("Demo for Meena"), r); r = await call("add_event", ["title": "Fair", "start": "2031-03-04"]); ok("a whole day", r.contains("whole day"), r); r = await call("add_event", ["title": "Stand up", "start": "2031-03-05 09:30", "minutes": 15, "repeats": "daily"]); ok("repeats", r.hasPrefix("Added"), r)
        let week: [String: Any] = ["start": "2031-03-03", "days": 5]; r = await call("calendar_events", week); ok("the week", r.contains("[1] 11:00 AM to 11:45 AM: Demo for Meena | at Room 2 | link https://meet.google.com/abc-defg-hij") && r.contains("[1] and [2] are at the same time") && r.contains("9:00 AM to 11:00 AM, 12:30 PM to 6:00 PM") && r.contains("All day: Fair") && r.components(separatedBy: "Stand up").count == 4, r)
        r = await call("change_event", ["number": 2, "title": "Demo for Meena", "start": "2031-03-03 15:00"]); ok("the wrong number is refused", r.hasPrefix("Nothing"), r); r = await call("change_event", ["number": 2, "title": "Dentist", "start": "2031-03-03 15:00"]); ok("moved, one hour long still", r.contains("3:00 PM to 4:00 PM") && !r.contains("also"), r)
        r = await call("change_event", ["number": 1, "title": "Demo for Meena", "name": "Demo for Orbit", "minutes": 30]); ok("renamed and shorter", r.contains("Demo for Orbit") && r.contains("11:00 AM to 11:30 AM"), r)
        r = await call("calendar_events", ["start": "2031-03-03", "days": 5, "find": "stand up"]); r = await call("change_event", ["number": 2, "title": "Stand up", "cancel": true]); ok("one of a row cancelled", r.contains("Only this one"), r); r = await call("calendar_events", week); ok("the others stay", r.components(separatedBy: "Stand up").count == 3 && r.contains("Demo for Orbit") && r.contains("3:00 PM to 4:00 PM: Dentist"), r)
        let l = EKCalendar(for: .reminder, eventStore: store); l.title = "Ronin Test"; l.source = store.defaultCalendarForNewReminders()?.source ?? place
        if (try? store.saveCalendar(l, commit: true)) != nil {
            defer { try? store.removeCalendar(l, commit: true) }; for (t, h) in [("Pay the ZEBRA bill", 9), ("Call the LION office", 10)] { let x = EKReminder(eventStore: store); x.title = t; x.calendar = l; x.dueDateComponents = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: at(h)); try? store.save(x, commit: true) }
            r = await call("reminders", [:]); let n = r.components(separatedBy: "\n").first { $0.contains("ZEBRA") }?.groups("\\[(\\d+)\\]")?[1] ?? ""; ok("both reminders are read", r.contains("LION") && !n.isEmpty, n); r = await call("reminders", ["done": [["number": Int(n) ?? 0, "text": "Pay the LION"]]]); ok("wrong words are refused", r.hasPrefix("Nothing"), r)
            r = await call("reminders", ["done": [["number": Int(n) ?? 0, "text": "Pay the ZEBRA bill"]]]); ok("ticked", r.hasPrefix("Ticked"), r); r = await call("reminders", [:]); ok("gone from the open ones", !r.contains("ZEBRA") && r.contains("LION"))
        } else { bad.append("no test list for reminders could be made") }
        return (["\(good) good, \(bad.count) wrong (in \(place.title))"] + bad).joined(separator: "\n")
    }
}
