//! Reads a calendar in the form that Google, Outlook.com, iCloud and nearly all others give out: events, their repeats, and the clocks of other places.
use crate::plan::{date, days, moment};
use crate::text::{groups, has};
use std::collections::{HashMap, HashSet};

const DAY: i64 = 86_400;
type Zone<'a> = &'a dyn Fn(i64) -> i64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub id: String,
    pub title: String,
    /// Seconds since 1970.
    pub start: i64,
    pub end: i64,
    pub whole: bool,
    pub place: String,
    pub notes: String,
    pub guests: Vec<String>,
    /// Who made it, when that is somebody else.
    pub by: String,
    pub repeats: bool,
    /// It takes the user's time.
    pub busy: bool,
    pub cancelled: bool,
    pub declined: bool,
    pub pending: bool,
}
/// One line: its name, what stands behind the name, its value.
struct Line {
    name: String,
    more: HashMap<String, String>,
    value: String,
}
fn line(l: &str) -> Option<Line> {
    // The value begins at the first ":" that is not in quotes.
    let (mut quoted, mut cut, mut parts) = (false, None, vec![0]);
    for (i, c) in l.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => parts.push(i + 1),
            ':' if !quoted => {
                cut = Some(i);
                break;
            }
            _ => {}
        }
    }
    let cut = cut?;
    let pieces: Vec<&str> = parts.iter().enumerate().map(|(k, &a)| &l[a..parts.get(k + 1).map_or(cut, |b| b - 1)]).collect();
    let more = pieces[1..].iter().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_uppercase(), v.trim_matches('"').to_string())).collect();
    Some(Line { name: pieces[0].to_uppercase(), more, value: l[cut + 1..].to_string() })
}
fn plain(s: &str) -> String {
    let (mut o, mut c) = (String::new(), s.chars());
    while let Some(x) = c.next() {
        match x {
            '\\' => match c.next() {
                Some('n' | 'N') => o.push('\n'),
                Some(y) => o.push(y),
                None => {}
            },
            _ => o.push(x),
        }
    }
    o.trim().to_string()
}
/// By which clock a time was written.
#[derive(Clone, Debug, PartialEq)]
enum By {
    World,
    Here,
    Place(String),
    /// A whole day, the same on every clock.
    Whole,
}
/// "20261228T100000Z": what the clock on the wall shows there, in seconds, and whose clock.
fn time(l: &Line, v: &str) -> Option<(i64, By)> {
    let g = groups(v.trim(), r"^(\d{4})(\d\d)(\d\d)(?:T(\d\d)(\d\d)(\d\d)?(Z)?)?$")?;
    let n = |i: usize| g[i].parse::<i64>().unwrap_or(0);
    if !(1..=12).contains(&n(2)) || !(1..=31).contains(&n(3)) {
        return None;
    }
    let wall = days(n(1), n(2), n(3)) * DAY + n(4) * 3600 + n(5) * 60 + n(6);
    Some((wall, if g[4].is_empty() { By::Whole } else if !g[7].is_empty() { By::World } else { l.more.get("TZID").map_or(By::Here, |z| By::Place(z.clone())) }))
}
fn length(v: &str) -> Option<i64> {
    let g = groups(v.trim(), r"^\+?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$")?;
    let n = |i: usize| g[i].parse::<i64>().unwrap_or(0);
    Some(n(1) * 7 * DAY + n(2) * DAY + n(3) * 3600 + n(4) * 60 + n(5))
}

/// How something repeats.
#[derive(Clone, Debug, Default)]
struct Rule {
    often: char,
    step: i64,
    count: Option<usize>,
    until: Option<(i64, By)>,
    /// Which one of its kind (0: every), and the weekday from Monday on.
    weekdays: Vec<(i64, i64)>,
    monthdays: Vec<i64>,
    months: Vec<i64>,
    pick: Vec<i64>,
    begins: i64,
}
fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}
fn rule(s: &str) -> Option<Rule> {
    const NAMES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let l: HashMap<String, String> = s.to_uppercase().split(';').filter_map(|p| p.split_once('=').map(|(a, b)| (a.trim().into(), b.trim().into()))).collect();
    let list = |k: &str| l.get(k).map_or(vec![], |v| v.split(',').filter_map(|n| n.parse::<i64>().ok()).collect());
    let name = |n: &str| NAMES.iter().position(|x| *x == n).map(|i| i as i64);
    Some(Rule {
        often: match l.get("FREQ")?.as_str() { "DAILY" => 'd', "WEEKLY" => 'w', "MONTHLY" => 'm', "YEARLY" => 'y', _ => return None },
        step: l.get("INTERVAL").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 1000),
        count: l.get("COUNT").and_then(|n| n.parse().ok()),
        until: l.get("UNTIL").and_then(|v| time(&Line { name: String::new(), more: HashMap::new(), value: String::new() }, v)),
        weekdays: l.get("BYDAY").map_or(vec![], |v| v.split(',').filter_map(|d| groups(d, r"^([+-]?\d{0,2})([A-Z]{2})$").and_then(|g| Some((g[1].parse().unwrap_or(0), name(&g[2])?)))).collect()),
        monthdays: list("BYMONTHDAY"),
        months: list("BYMONTH"),
        pick: list("BYSETPOS"),
        begins: l.get("WKST").and_then(|d| name(d)).unwrap_or(0),
    })
}
/// The days of one month that fit, as days since 1970.
fn month(r: &Rule, y: i64, m: i64, first: i64) -> Vec<i64> {
    let (a, b) = (days(y, m, 1), if m == 12 { days(y + 1, 1, 1) } else { days(y, m + 1, 1) });
    let n = b - a;
    let by_number = |l: &[i64]| -> Vec<i64> { l.iter().map(|&d| if d < 0 { n + d } else { d - 1 }).filter(|d| (0..n).contains(d)).map(|d| a + d).collect() };
    let mut out = if r.weekdays.is_empty() {
        by_number(if r.monthdays.is_empty() { std::slice::from_ref(&first) } else { &r.monthdays })
    } else {
        let some = |&(k, w): &(i64, i64)| {
            let l: Vec<i64> = (a..b).filter(|d| weekday(*d) == w).collect();
            match k {
                0 => l,
                k if k > 0 => l.get(k as usize - 1).copied().into_iter().collect(),
                k => (l.len() as i64 + k).try_into().ok().and_then(|i: usize| l.get(i).copied()).into_iter().collect(),
            }
        };
        let l: Vec<i64> = r.weekdays.iter().flat_map(some).collect();
        if r.monthdays.is_empty() { l } else { let n = by_number(&r.monthdays); l.into_iter().filter(|d| n.contains(d)).collect() }
    };
    out.sort();
    out.dedup();
    out
}
/// When it takes place, by the clock on the wall there, from `from` on and before `to`.
fn repeat(r: &Rule, start: i64, from: i64, to: i64, over: &dyn Fn(i64) -> bool) -> Vec<i64> {
    let (day, clock) = (start.div_euclid(DAY), start.rem_euclid(DAY));
    let (y, m, d) = date(day);
    let week = day - (weekday(day) - r.begins).rem_euclid(7);
    // Without a number of times there is no need to count from the beginning.
    let skip = if r.count.is_some() { 0 } else {
        let far = (from.div_euclid(DAY) - day).max(0);
        (far / (match r.often { 'd' => 1, 'w' => 7, 'm' => 31, _ => 366 } * r.step) - 1).max(0)
    };
    let (mut out, mut had) = (vec![], 0);
    for k in skip..skip + 40_000 {
        let (mut l, first) = match r.often {
            'd' => {
                let x = day + k * r.step;
                let (_, xm, xd) = date(x);
                let ok = (r.months.is_empty() || r.months.contains(&xm)) && (r.weekdays.is_empty() || r.weekdays.iter().any(|w| w.1 == weekday(x))) && (r.monthdays.is_empty() || r.monthdays.contains(&xd));
                (if ok { vec![x] } else { vec![] }, x)
            }
            'w' => {
                let a = week + k * 7 * r.step;
                let l = (a..a + 7).filter(|x| if r.weekdays.is_empty() { weekday(*x) == weekday(day) } else { r.weekdays.iter().any(|w| w.1 == weekday(*x)) }).filter(|x| r.months.is_empty() || r.months.contains(&date(*x).1)).collect();
                (l, a)
            }
            'm' => {
                let n = y * 12 + m - 1 + k * r.step;
                let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
                (if r.months.is_empty() || r.months.contains(&m) { month(r, y, m, d) } else { vec![] }, days(y, m, 1))
            }
            _ => {
                let y = y + k * r.step;
                let own = [m];
                let mut l: Vec<i64> = if r.months.is_empty() { &own[..] } else { &r.months }.iter().filter(|m| (1..=12).contains(*m)).flat_map(|m| month(r, y, *m, d)).collect();
                l.sort();
                (l, days(y, 1, 1))
            }
        };
        if !r.pick.is_empty() {
            l = r.pick.iter().filter_map(|p| l.get(if *p > 0 { *p as usize - 1 } else { usize::try_from(l.len() as i64 + p).ok()? }).copied()).collect();
            l.sort();
        }
        for x in l.into_iter().map(|x| x * DAY + clock).filter(|x| *x >= start) {
            had += 1;
            if x >= to || r.count.is_some_and(|c| had > c) || over(x) {
                return out;
            }
            if x >= from {
                out.push(x);
            }
        }
        if first * DAY >= to || out.len() > 2000 {
            break;
        }
    }
    out
}

/// The clocks a file brings along: from when on (by the wall), how it repeats, and how far it is ahead then.
type Clocks = HashMap<String, Vec<(i64, Option<Rule>, i64)>>;
/// How far a place is ahead when the wall there shows this.
fn ahead(c: &Clocks, place: &str, wall: i64) -> Option<i64> {
    let l = c.get(place)?;
    l.iter()
        .filter_map(|(on, r, off)| {
            let last = match r {
                Some(r) if wall > *on => repeat(r, *on, wall - 400 * DAY, wall + 1, &|_| false).last().copied().or_else(|| repeat(r, *on, *on, wall + 1, &|_| false).last().copied()).unwrap_or(*on),
                _ => *on,
            };
            (last <= wall).then_some((last, *off))
        })
        .max_by_key(|x| x.0)
        .or_else(|| l.iter().map(|x| (x.0, x.2)).min())
        .map(|x| x.1)
}
fn world(wall: i64, by: &By, c: &Clocks, zone: Zone) -> i64 {
    match by {
        By::World => wall,
        By::Place(p) => match ahead(c, p, wall) {
            Some(a) => wall - a,
            _ => moment(wall, zone),
        },
        _ => moment(wall, zone),
    }
}
#[derive(Default)]
struct Raw {
    e: Event,
    start: Option<(i64, By)>,
    end: Option<(i64, By)>,
    long: Option<i64>,
    rule: Option<Rule>,
    more: Vec<(i64, By)>,
    off: Vec<(i64, By)>,
    /// It stands for this one of a row.
    instead: Option<(i64, By)>,
    people: Vec<(String, String, String)>,
    host: (String, String),
}
/// All that takes place between these two moments.
pub fn read(t: &str, from: i64, to: i64, zone: Zone) -> Vec<Event> {
    let whole = t.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let (mut clocks, mut raw, mut owner) = (Clocks::new(), vec![], String::new());
    let (mut inside, mut place): (Vec<String>, String) = (vec![], String::new());
    let mut now = Raw::default();
    let mut shift: (Option<i64>, Option<Rule>, i64) = (None, None, 0);
    for l in whole.lines().filter_map(line) {
        let v = l.value.trim();
        match l.name.as_str() {
            "BEGIN" => {
                match v {
                    "VEVENT" => now = Raw::default(),
                    "STANDARD" | "DAYLIGHT" => shift = (None, None, 0),
                    _ => {}
                }
                inside.push(v.to_uppercase());
                continue;
            }
            "END" => {
                match v {
                    "VEVENT" => raw.push(std::mem::take(&mut now)),
                    "STANDARD" | "DAYLIGHT" => {
                        if let (Some(on), r, off) = std::mem::take(&mut shift) {
                            clocks.entry(place.clone()).or_default().push((on, r, off));
                        }
                    }
                    _ => {}
                }
                inside.pop();
                continue;
            }
            _ => {}
        }
        match inside.last().map(String::as_str) {
            Some("VCALENDAR") if l.name == "X-WR-CALNAME" && v.contains('@') => owner = v.to_lowercase(),
            Some("VTIMEZONE") if l.name == "TZID" => place = v.into(),
            Some("STANDARD" | "DAYLIGHT") => match l.name.as_str() {
                "DTSTART" => shift.0 = time(&l, v).map(|x| x.0),
                "RRULE" => shift.1 = rule(v),
                "TZOFFSETTO" => shift.2 = groups(v, r"^([+-])(\d\d)(\d\d)").map_or(0, |g| (g[2].parse::<i64>().unwrap_or(0) * 3600 + g[3].parse::<i64>().unwrap_or(0) * 60) * if &g[1] == "-" { -1 } else { 1 }),
                _ => {}
            },
            Some("VEVENT") => match l.name.as_str() {
                "UID" => now.e.id = v.into(),
                "SUMMARY" => now.e.title = plain(v),
                "LOCATION" => now.e.place = plain(v),
                "DESCRIPTION" => now.e.notes = plain(v),
                "URL" => now.e.notes += &format!("\n{v}"),
                "X-GOOGLE-CONFERENCE" => now.e.notes = format!("{v}\n{}", now.e.notes),
                "DTSTART" => now.start = time(&l, v),
                "DTEND" => now.end = time(&l, v),
                "DURATION" => now.long = length(v),
                "RRULE" => now.rule = rule(v),
                "RDATE" => now.more.extend(v.split(',').filter_map(|x| time(&l, x.split('/').next()?))),
                "EXDATE" => now.off.extend(v.split(',').filter_map(|x| time(&l, x))),
                "RECURRENCE-ID" => now.instead = time(&l, v),
                "STATUS" => now.e.cancelled = v.eq_ignore_ascii_case("CANCELLED"),
                "TRANSP" => now.e.busy = v.eq_ignore_ascii_case("TRANSPARENT"),
                "ATTENDEE" | "ORGANIZER" => {
                    let mail = v.to_lowercase().trim_start_matches("mailto:").to_string();
                    let name = l.more.get("CN").cloned().unwrap_or_else(|| mail.clone());
                    if l.name == "ORGANIZER" {
                        now.host = (name, mail);
                    } else if !l.more.get("CUTYPE").is_some_and(|k| has(k, "^(?:ROOM|RESOURCE)$")) {
                        now.people.push((name, mail, l.more.get("PARTSTAT").cloned().unwrap_or_default().to_uppercase()));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    // Those that were moved or cancelled alone stand by themselves, and their old place in the row is empty.
    let moved: HashSet<(String, i64)> = raw.iter().filter_map(|r| r.instead.as_ref().map(|(w, by)| (r.e.id.clone(), world(*w, by, &clocks, zone)))).collect();
    let mut out = vec![];
    for r in raw {
        let Some((start, by)) = r.start else { continue };
        let whole = by == By::Whole;
        // Without an end a day is a day, and a time is only a moment.
        let long = match (&r.end, r.long) {
            (Some((e, eb)), _) if *eb == by => e - start,
            (Some((e, eb)), _) => world(*e, eb, &clocks, zone) - world(start, &by, &clocks, zone),
            (_, Some(n)) => n,
            _ => if whole { DAY } else { 0 },
        }.max(0);
        let me = r.people.iter().find(|p| p.1 == owner).map(|p| p.2.clone()).unwrap_or_default();
        let mut e = r.e;
        e.busy = !e.busy;
        e.whole = whole;
        e.repeats = r.rule.is_some() || r.instead.is_some();
        e.declined = me == "DECLINED";
        e.pending = me == "NEEDS-ACTION";
        e.guests = r.people.iter().filter(|p| p.1 != owner).map(|p| p.0.clone()).collect();
        if !owner.is_empty() && !r.host.1.is_empty() && r.host.1 != owner {
            e.by = r.host.0;
        }
        let mut l = vec![start];
        if let (Some(x), None) = (&r.rule, &r.instead) {
            let over = |w: i64| x.until.as_ref().is_some_and(|(u, ub)| match ub {
                By::Whole => w >= u + DAY,
                By::World if !whole => world(w, &by, &clocks, zone) > *u,
                _ => w > *u,
            });
            l = repeat(x, start, from - long - 2 * DAY, to + 2 * DAY, &over);
            // The first one counts even when it does not fit its own rule.
            if start >= from - long - 2 * DAY && start < to + 2 * DAY && !l.contains(&start) {
                l.insert(0, start);
            }
        }
        let off: HashSet<i64> = r.off.iter().map(|(w, b)| world(*w, b, &clocks, zone)).collect();
        let more = r.more.iter().map(|(w, b)| world(*w, b, &clocks, zone));
        for (n, s) in l.iter().map(|w| (*w, world(*w, &by, &clocks, zone))).chain(more.map(|s| (start, s))) {
            if off.contains(&s) || r.instead.is_none() && moved.contains(&(e.id.clone(), s)) {
                continue;
            }
            // The clock may change while a whole day goes by.
            let end = if whole { world(n + long, &by, &clocks, zone) } else { s + long };
            if s < to && (end > from || end == s && s >= from) {
                out.push(Event { start: s, end, ..e.clone() });
            }
        }
    }
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        days(y, m, d) * DAY + h * 3600 + min * 60
    }
    fn starts(r: &str, start: i64, n: usize) -> Vec<String> {
        let r = rule(r).unwrap();
        let until = r.until.clone();
        repeat(&r, start, start, start + 4000 * DAY, &|w| until.as_ref().is_some_and(|u| w > u.0)).into_iter().take(n).map(|w| { let (y, m, d) = date(w.div_euclid(DAY)); format!("{y}-{m}-{d}") }).collect()
    }
    #[test]
    fn repeats_of_all_kinds() {
        // A Monday.
        let s = at(2026, 12, 28, 9, 30);
        assert_eq!(starts("FREQ=DAILY;INTERVAL=2;COUNT=3", s, 9), ["2026-12-28", "2026-12-30", "2027-1-1"]);
        assert_eq!(starts("FREQ=WEEKLY;BYDAY=MO,WE,FR;UNTIL=20270104T235959", s, 9), ["2026-12-28", "2026-12-30", "2027-1-1", "2027-1-4"]);
        assert_eq!(starts("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU", s, 3), ["2026-12-29", "2027-1-10", "2027-1-12"]);
        assert_eq!(starts("FREQ=MONTHLY;BYDAY=-1FR", s, 3), ["2027-1-29", "2027-2-26", "2027-3-26"]);
        assert_eq!(starts("FREQ=MONTHLY;BYDAY=2TU", s, 2), ["2027-1-12", "2027-2-9"]);
        assert_eq!(starts("FREQ=MONTHLY;BYMONTHDAY=-1", s, 3), ["2026-12-31", "2027-1-31", "2027-2-28"]);
        assert_eq!(starts("FREQ=MONTHLY", at(2027, 1, 31, 9, 0), 3), ["2027-1-31", "2027-3-31", "2027-5-31"]);
        assert_eq!(starts("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", s, 2), ["2026-12-31", "2027-1-29"]);
        assert_eq!(starts("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", s, 2), ["2027-11-25", "2028-11-23"]);
        assert_eq!(starts("FREQ=YEARLY", at(2028, 2, 29, 9, 0), 2), ["2028-2-29", "2032-2-29"]);
        assert!(rule("FREQ=HOURLY").is_none());
        // Far away from its beginning it is found without counting from there.
        let r = rule("FREQ=WEEKLY;BYDAY=MO").unwrap();
        assert_eq!(repeat(&r, at(1990, 1, 1, 9, 0), s - DAY, s + DAY, &|_| false), [at(2026, 12, 28, 9, 0)]);
    }
    const FILE: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:me@example.com\r\nBEGIN:VTIMEZONE\r\nTZID:America/New_York\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\nDTSTART:19700308T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nTZOFFSETFROM:-0400\r\nTZOFFSETTO:-0500\r\nDTSTART:19701101T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
BEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=America/New_York:20270310T090000\r\nDTEND;TZID=America/New_York:20270310T093000\r\nRRULE:FREQ=WEEKLY;BYDAY=WE\r\nEXDATE;TZID=America/New_York:20270324T090000\r\nSUMMARY:Stand up\\, all of us\r\nORGANIZER;CN=Ann:mailto:ann@example.com\r\nATTENDEE;CN=\"Ann; Lee\";PARTSTAT=ACCEPTED:mailto:ann@example.com\r\nATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:Me@example.com\r\nATTENDEE;CUTYPE=ROOM;CN=Room 2:mailto:r@x\r\nDESCRIPTION:Join https://meet.goo\r\n gle.com/abc\\nBring it\r\nBEGIN:VALARM\r\nDESCRIPTION:not this\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID;TZID=America/New_York:20270317T090000\r\nDTSTART;TZID=America/New_York:20270318T110000\r\nDURATION:PT1H\r\nSUMMARY:Stand up moved\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nDTSTART;VALUE=DATE:20270315\r\nDTEND;VALUE=DATE:20270317\r\nSUMMARY:Fair\r\nTRANSP:TRANSPARENT\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nDTSTART:20270316T080000Z\r\nDTEND:20270316T090000Z\r\nSTATUS:CANCELLED\r\nSUMMARY:Off\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    #[test]
    fn a_whole_file() {
        // The clock here is two hours ahead.
        let zone = |_| 7200;
        let l = read(FILE, at(2027, 3, 9, 22, 0), at(2027, 4, 1, 22, 0), &zone);
        let s: Vec<_> = l.iter().map(|e| (e.title.as_str(), e.start)).collect();
        // New York changes its clock on the 14th of March, between the first and the second.
        assert_eq!(s, [("Stand up, all of us", at(2027, 3, 10, 14, 0)), ("Fair", at(2027, 3, 14, 22, 0)), ("Off", at(2027, 3, 16, 8, 0)), ("Stand up moved", at(2027, 3, 18, 15, 0)), ("Stand up, all of us", at(2027, 3, 31, 13, 0))]);
        let a = &l[0];
        assert!(a.end - a.start == 1800 && a.guests == ["Ann; Lee"] && a.by == "Ann" && a.pending && !a.declined && a.repeats && a.busy && a.notes == "Join https://meet.google.com/abc\nBring it", "{a:?}");
        assert!(l[1].whole && !l[1].busy && l[1].end - l[1].start == 2 * DAY && l[2].cancelled && l[3].end - l[3].start == 3600);
        // What began before and still lasts is there too.
        assert_eq!(read(FILE, at(2027, 3, 16, 4, 0), at(2027, 3, 16, 5, 0), &zone).iter().map(|e| &e.title[..]).collect::<Vec<_>>(), ["Fair"]);
    }
    #[test]
    fn nonsense_does_no_harm() {
        for t in ["", "BEGIN:VEVENT\nDTSTART:99999999\nEND:VEVENT", "END:VEVENT\nEND:X", "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270101T100000\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;BYMONTH=2\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART;TZID=Mars:20270101T100000\nRRULE:FREQ=YEARLY;BYSETPOS=-9;INTERVAL=0\nEND:VEVENT"] {
            let _ = read(t, 0, at(2030, 1, 1, 0, 0), &|_| 0);
        }
    }
}
