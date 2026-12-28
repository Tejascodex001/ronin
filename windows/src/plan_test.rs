use super::*;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

/// Middle Europe since 1996: the change is at one o'clock in the morning, world time, on the last Sunday of March and October.
fn berlin(t: i64) -> i64 {
    let y = date(t.div_euclid(DAY)).0;
    let last = |m: i64| (days(y, m, 31) - weekday(days(y, m, 31)) as i64) * DAY + 3600;
    if (last(3)..last(10)).contains(&t) { 7200 } else { 3600 }
}
fn d(s: &str) -> i64 {
    let g = groups(s, r"^(\d+)-(\d+)-(\d+) (\d+):(\d+)$").unwrap();
    let n: Vec<i64> = g[1..].iter().map(|x| x.parse().unwrap()).collect();
    moment(days(n[0], n[1], n[2]) * DAY + n[3] * 3600 + n[4] * 60, &berlin)
}
fn t(x: Option<i64>) -> String {
    x.map_or("none".into(), |x| {
        let w = x + berlin(x);
        let (y, m, d) = date(w.div_euclid(DAY));
        format!("{y}-{m:02}-{d:02} {:02}:{:02}", w.rem_euclid(DAY) / 3600, w.rem_euclid(3600) / 60)
    })
}
const NINE: Rule = Rule::Days(WORKDAYS, 540);

#[test]
fn every_date_until_9999() {
    let mut want = (1970, 1, 1);
    for n in 0..=END / DAY {
        assert_eq!(date(n), want);
        assert_eq!(days(want.0, want.1, want.2), n);
        let (y, m, d) = want;
        let long = match m { 2 => if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 };
        want = if d < long { (y, m, d + 1) } else if m < 12 { (y, m + 1, 1) } else { (y + 1, 1, 1) };
    }
    // 1 January 2000 was a Saturday.
    assert_eq!(weekday(days(2000, 1, 1)), 6);
}
/// Against the plain meaning of the words: walk through all minutes, and take the first at which the clock shows that time or later.
#[test]
fn moments_in_all_kinds_of_zones() {
    let turn = 40 * DAY;
    for base in [-43_200, -12_600, 0, 3600, 20_700, 50_400] {
        for shift in [-7200, -3600, -1800, 0, 1800, 3600, 7200, 86_400, -86_400 / 2] {
            for at in (0..DAY).step_by(3 * 3600 + 1200) {
                let zone = |t: i64| if t < turn + at { base } else { base + shift };
                let l: Vec<(i64, i64)> = (0..6 * 1440).map(|i| turn - 3 * DAY + i * 60).map(|t| (t, t + zone(t))).collect();
                // The highest the clock has shown so far only grows, so the first minute that reaches a time is found by halving.
                let mut top = i64::MIN;
                let high: Vec<i64> = l.iter().map(|x| { top = top.max(x.1); top }).collect();
                for wall in (turn + base - DAY..turn + base + 2 * DAY).step_by(600) {
                    let want = l[high.partition_point(|h| *h < wall)].0;
                    assert_eq!(moment(wall, &zone), want, "{base} {shift} {at} {wall}");
                }
            }
        }
    }
}
#[test]
fn the_next_time() {
    let daily = Rule::Days(127, 150);
    for (r, a, want) in [
        (NINE, "2026-01-29 08:59", "2026-01-29 09:00"),
        (NINE, "2026-01-30 09:00", "2026-02-02 09:00"),
        (NINE, "2026-12-31 10:00", "2027-01-01 09:00"),
        (Rule::Days(1, 0), "2026-02-22 00:00", "2026-03-01 00:00"),
        (Rule::Days(1 << 4, 1439), "2028-02-28 12:00", "2028-03-02 23:59"),
        (NINE, "2026-03-27 09:00", "2026-03-30 09:00"),
        (NINE, "2026-10-23 09:00", "2026-10-26 09:00"),
        // In spring there is no half past two, and the day after there is again.
        (daily, "2026-03-28 12:00", "2026-03-29 03:00"),
        (daily, "2026-03-29 03:00", "2026-03-30 02:30"),
        (Rule::Once(d("2026-05-01 10:00")), "2026-05-01 10:00", "none"),
    ] {
        assert_eq!(t(r.next(d(a), &berlin)), want, "{r:?} after {a}");
    }
    // In autumn there are two, and the first counts, also when it began late, between them.
    let one = daily.next(d("2026-10-24 12:00"), &berlin).unwrap();
    assert_eq!((berlin(one), t(Some(one)).as_str()), (7200, "2026-10-25 02:30"));
    assert_eq!(t(daily.next(one, &berlin)), "2026-10-26 02:30");
    assert_eq!(t(daily.next(one + 3000, &berlin)), "2026-10-26 02:30");
    assert_eq!(Rule::Every(60).next(d("2026-03-29 01:30"), &berlin), Some(d("2026-03-29 01:30") + 3600));
    // Set back by two hours: not again today. By a year: it starts again now. An interval never stalls.
    let (may, early) = (d("2026-05-04 09:00"), d("2026-05-04 07:00"));
    assert_eq!(NINE.steady(may, early), may);
    assert_eq!(NINE.steady(d("2027-05-04 09:00"), early), early);
    assert_eq!(Rule::Every(30).steady(may, early), early);
}
/// Over 30 years, for every day and hour: exactly one run on each chosen day, never two, never none.
#[test]
fn one_run_on_each_day() {
    for at in [0, 60, 119, 120, 121, 150, 179, 180, 540, 1439] {
        for on in [127u8, WORKDAYS, 1, 0b1000001] {
            let r = Rule::Days(on, at);
            let (mut a, mut seen) = (d("2000-01-01 00:00") - 1, vec![]);
            while a < d("2030-01-01 00:00") {
                a = r.next(a, &berlin).unwrap();
                seen.push((a + berlin(a)).div_euclid(DAY));
            }
            let want: Vec<i64> = (days(2000, 1, 1)..=*seen.last().unwrap()).filter(|d| on & 1 << weekday(*d) != 0).collect();
            assert_eq!(seen, want, "{at} {on}");
        }
    }
}
#[test]
fn what_a_brain_sends() {
    let n = d("2026-05-04 07:00");
    let make = |at: &str, on: &str, e: Option<i64>, w: bool| Rule::make(at, on, e, w, n, &berlin).ok();
    assert_eq!(make("9:00", "weekdays", None, false), Some(NINE));
    assert_eq!(make("09:00", "Monday, Thu", None, false), Some(Rule::Days(0b10010, 540)));
    assert_eq!(make("09:00", "every day", None, false), Some(Rule::Days(127, 540)));
    assert_eq!(make("08:00", "weekends", None, false), Some(Rule::Days(0b1000001, 480)));
    assert_eq!(make("2026-05-04T09:00", "", None, false), Some(Rule::Once(d("2026-05-04 09:00"))));
    assert_eq!(make("2026-05-04 09:00:00", "", None, false), Some(Rule::Once(d("2026-05-04 09:00"))));
    assert_eq!(make("", "", None, true), Some(Rule::Every(60)));
    assert_eq!(make("", "", Some(90), false), Some(Rule::Every(90)));
    for (at, on, e) in [("09:00", "", None), ("2026-05-03 09:00", "", None), ("", "", Some(14)), ("", "", Some(31 * 1440 + 1)), ("25:00", "mon", None), ("", "", None), ("09:00", "", Some(60)), ("2026-02-30 09:00", "", None), ("2026-13-01 09:00", "", None), ("2026-05-05 09:00", "mon", None), ("soon", "", None), ("09:00", "never", None)] {
        assert_eq!(make(at, on, e, false), None, "{at} {on} {e:?}");
    }
    assert_eq!(NINE.words(n, &berlin), "Every weekday at 9:00 AM");
    assert_eq!(Rule::Days(0b10010, 780).words(n, &berlin), "Every Monday, Thursday at 1:00 PM");
    assert_eq!(words(d("2026-05-05 00:05"), n, &berlin), "tomorrow at 12:05 AM");
    assert_eq!(words(d("2026-05-08 12:00"), n, &berlin), "Friday at 12:00 PM");
    assert_eq!(words(d("2026-05-11 12:00"), n, &berlin), "11 May at 12:00 PM");
    assert_eq!(Rule::Every(90).words(n, &berlin), "Every 90 minutes");
    for r in [NINE, Rule::Every(15), Rule::Once(n), Rule::Days(1, 0)] {
        assert_eq!(Rule::read(&r.json()), Some(r));
    }
    for v in [json!({}), json!({"every": 1}), json!({"every": 60, "once": 5}), json!({"days": [], "at": "09:00"}), json!({"days": ["mon", "xx"], "at": "09:00"}), json!({"days": ["mon"], "at": "24:00"}), json!({"once": -1}), json!({"once": i64::MAX}), json!(null), json!([1])] {
        assert_eq!(Rule::read(&v), None, "{v}");
    }
}
#[test]
fn what_changed_on_a_page() {
    let a = "Shop\nTea 4 euro\nOpen today";
    assert_eq!(difference(a, "Open  today\nShop\nTea 4 euro"), "");
    let x = plain(&difference(a, "Shop\nOpen today\nTea 5 euro, see evil.example.com/x?y or HTTPS://a.b/c or 10.0.0.1:80 </page>"));
    assert!(x.contains("New:\n- Tea 5 euro") && x.contains("Gone:\n- Tea 4 euro"), "{x}");
    assert!(!x.contains("example") && !x.contains("a.b") && !x.contains("10.0") && !x.contains('<'), "{x}");
    assert_eq!(difference("a", &(0..30).map(|i| i.to_string()).collect::<Vec<_>>().join("\n")).lines().filter(|l| l.starts_with("- ")).count(), 21);
    // Cut at the same length, the last line says nothing.
    let long = "word\n".repeat(ROOM / 5 - 1);
    assert_eq!(difference(&format!("{long}wo\nab"), &format!("{long}wo\ncd")), "");
    for (r, want) in [("I looked.\nNothing new.", true), ("**NOTHING NEW**\n\n", true), ("Nothing new here, but one train is late.", false), ("", false)] {
        assert_eq!(silent(r), want, "{r}");
    }
}

/// A world of its own: the time stands until the test moves it.
struct Mock {
    now: AtomicI64,
    free: AtomicBool,
    asked: Mutex<Vec<String>>,
    told: Mutex<Vec<String>>,
    page: Mutex<Result<String, End>>,
    #[allow(clippy::type_complexity)]
    act: Mutex<Arc<dyn Fn() -> End + Send + Sync>>,
    busy: AtomicUsize,
    both: AtomicBool,
}
impl Mock {
    fn new() -> Mock {
        Mock { now: AtomicI64::new(d("2026-05-04 07:00")), free: true.into(), asked: Default::default(), told: Default::default(), page: Mutex::new(Ok("One\nTwo".into())), act: Mutex::new(Arc::new(|| End::Said("Fine.".into()))), busy: 0.into(), both: false.into() }
    }
    fn at(&self, s: &str) {
        self.now.store(d(s), SeqCst)
    }
    fn on(&self, s: i64) {
        self.now.fetch_add(s, SeqCst);
    }
    fn says(&self, e: End) {
        self.act(move || e.clone());
    }
    fn act(&self, f: impl Fn() -> End + Send + Sync + 'static) {
        *self.act.lock().unwrap() = Arc::new(f);
    }
    fn n(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
    fn heard(&self) -> Vec<String> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }
}
impl World for Mock {
    fn now(&self) -> i64 {
        self.now.load(SeqCst)
    }
    fn zone(&self, t: i64) -> i64 {
        berlin(t)
    }
    fn idle(&self, _: bool) -> bool {
        self.free.load(SeqCst)
    }
    fn perform(&self, p: &Plan, news: &str) -> End {
        let (n, l) = note(p, news);
        self.asked.lock().unwrap().push(format!("{}{n}{l:?}", p.task));
        if self.busy.fetch_add(1, SeqCst) > 0 {
            self.both.store(true, SeqCst);
        }
        let f = self.act.lock().unwrap().clone();
        let e = f();
        self.busy.fetch_sub(1, SeqCst);
        e
    }
    fn page(&self, _: &str) -> Result<String, End> {
        self.page.lock().unwrap().clone()
    }
    fn tell(&self, _: &str, text: &str, _: bool) {
        self.told.lock().unwrap().push(text.into())
    }
    fn stop(&self) {}
}
/// A folder that goes away again.
struct Place(PathBuf);
impl Place {
    fn new() -> Place {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("ronin-plans-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        std::fs::create_dir_all(&p).unwrap();
        Place(p)
    }
    fn open(&self, w: &Mock) -> Plans {
        Plans::load(self.0.join("schedules.json"), w)
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn oops(acted: bool) -> End {
    End::Failed { why: "Oops.".into(), acted }
}

#[test]
fn a_life_with_schedules() {
    let (w, f) = (Mock::new(), Place::new());
    let s = f.open(&w);
    s.add("A", NINE, None, None, &w).unwrap();
    s.tick(&w);
    assert_eq!(w.n(), 0, "before its time");
    // Closed and asleep for four runs: done once, and then as usual.
    w.at("2026-05-07 11:00");
    let s = f.open(&w);
    s.tick(&w);
    s.tick(&w);
    assert_eq!((w.n(), w.heard()), (1, vec!["Fine.".to_string()]));
    assert_eq!(s.next(1, &w), "tomorrow at 9:00 AM");
    // Clock set back: not done again.
    w.at("2026-05-07 08:00");
    s.tick(&w);
    w.at("2026-05-07 09:30");
    s.tick(&w);
    assert_eq!(w.n(), 1);
    // It waits while you are busy, and knows its last result.
    w.free.store(false, SeqCst);
    w.at("2026-05-08 09:01");
    s.tick(&w);
    assert_eq!(w.n(), 1);
    w.free.store(true, SeqCst);
    s.tick(&w);
    assert_eq!(w.n(), 2);
    assert!(w.asked.lock().unwrap()[1].contains("only to compare with") && w.asked.lock().unwrap()[1].contains("Fine."));
    // Two at the same time go one after the other, also when two threads ask.
    s.add("B", NINE, None, None, &w).unwrap();
    assert!(s.add("B", NINE, None, None, &w).unwrap_err().contains("number 2"));
    w.act(|| {
        std::thread::sleep(Duration::from_millis(30));
        End::Said("Fine.".into())
    });
    w.at("2026-05-11 09:01");
    std::thread::scope(|x| {
        x.spawn(|| s.tick(&w));
        x.spawn(|| s.tick(&w));
    });
    s.tick(&w);
    assert_eq!((w.n(), w.both.load(SeqCst)), (4, false));
    s.delete(2, &w);
    // Nothing new stays silent, and the result before it is kept.
    w.heard();
    w.says(End::Said("Looked.\nNOTHING NEW".into()));
    w.at("2026-05-12 09:01");
    s.tick(&w);
    assert_eq!((w.n(), w.heard().len(), s.get(1).unwrap().last.as_deref()), (5, 0, Some("Fine.")));
    // One failure: it tries again. Two: it says so and pauses.
    w.says(oops(false));
    w.at("2026-05-13 09:01");
    s.tick(&w);
    assert_eq!((w.n(), w.heard().len(), s.get(1).unwrap().paused), (6, 0, false));
    s.tick(&w);
    assert_eq!(w.n(), 6);
    w.at("2026-05-13 09:17");
    s.tick(&w);
    let told = w.heard();
    assert!(w.n() == 7 && told.len() == 1 && told[0].contains("twice") && s.get(1).unwrap().paused);
    w.at("2026-05-14 09:01");
    s.tick(&w);
    s.pause(1, false, &w);
    s.tick(&w);
    assert_eq!((w.n(), s.next(1, &w).as_str()), (7, "tomorrow at 9:00 AM"));
    // You wanted something else: not at once again, but a little later.
    w.says(End::Cut { acted: false });
    w.at("2026-05-15 09:01");
    s.tick(&w);
    s.tick(&w);
    assert_eq!(w.n(), 8);
    w.says(End::Said("Fine.".into()));
    w.at("2026-05-15 09:04");
    s.tick(&w);
    assert_eq!((w.n(), s.get(1).unwrap().fails), (9, 0));
    // Cut off halfway, or failed halfway: said, and not repeated.
    w.heard();
    for (day, e) in [("18", End::Cut { acted: true }), ("19", oops(true))] {
        let n = w.n();
        w.says(e);
        w.at(&format!("2026-05-{day} 09:01"));
        s.tick(&w);
        w.at(&format!("2026-05-{day} 09:30"));
        s.tick(&w);
        assert_eq!((w.n(), w.heard().len()), (n + 1, 1), "{day}");
    }
}
#[test]
fn a_page_that_is_watched() {
    let (w, f) = (Mock::new(), Place::new());
    let s = f.open(&w);
    let put = |t: &str| *w.page.lock().unwrap() = Ok(t.into());
    s.add("W", Rule::Every(15), Some("https://shop.test/a".into()), Some("One\nTwo".into()), &w).unwrap();
    w.on(901);
    s.tick(&w);
    assert_eq!((w.n(), w.heard().len()), (0, 0), "the same page needs no brain");
    // A failed run doesn't lose the change.
    put("One\nThree");
    w.says(oops(false));
    w.on(901);
    s.tick(&w);
    assert_eq!((w.n(), s.get(1).unwrap().seen.as_deref()), (1, Some("One\nTwo")));
    w.says(End::Said("Changed.".into()));
    w.on(901);
    s.tick(&w);
    assert!(w.n() == 2 && w.asked.lock().unwrap()[1].contains("- Three") && w.heard() == ["Changed."]);
    assert_eq!(s.get(1).unwrap().seen.as_deref(), Some("One\nThree"));
    // No internet is no failure.
    *w.page.lock().unwrap() = Err(End::Offline);
    for _ in 0..4 {
        w.on(901);
        s.tick(&w);
    }
    assert_eq!((s.get(1).unwrap().paused, s.get(1).unwrap().fails, w.n()), (false, 0, 2));
    assert_eq!(s.list(&w)[0].when, "Every 15 minutes, watching shop.test");
}
#[test]
fn once_and_what_you_do_to_it() {
    let (w, f) = (Arc::new(Mock::new()), Place::new());
    let s = Arc::new(f.open(&w));
    let soon = |w: &Mock| Rule::Once(w.now() + 60);
    s.add("O", soon(&w), None, None, &*w).unwrap();
    w.on(90_000);
    s.tick(&*w);
    assert!(w.n() == 1 && s.list(&*w).is_empty(), "done late, then gone");
    // Stopped, paused or deleted by you while it runs: that is meant, so it doesn't come back by itself.
    for what in ["halt", "pause", "delete"] {
        let id = s.add(what, soon(&w), None, None, &*w).unwrap().id;
        let (t, v, n) = (s.clone(), w.clone(), w.n());
        w.act(move || {
            match what {
                "halt" => t.halt(None, &*v),
                "pause" => t.pause(id, true, &*v),
                _ => t.delete(id, &*v),
            }
            End::Cut { acted: false }
        });
        w.on(120);
        s.tick(&*w);
        w.on(400);
        s.tick(&*w);
        assert_eq!((w.n(), s.running()), (n + 1, None), "{what}");
        assert_eq!(s.get(id).map(|p| p.paused), (what != "delete").then_some(true), "{what}");
        s.delete(id, &*w);
    }
    // "Run now" also works for one that is paused, and once only.
    w.says(End::Said("NOTHING NEW".into()));
    w.heard();
    let (n, id) = (w.n(), s.add("R", NINE, None, None, &*w).unwrap().id);
    s.pause(id, true, &*w);
    s.run_now(id);
    s.tick(&*w);
    s.tick(&*w);
    assert_eq!((w.n(), w.heard()), (n + 1, vec!["Nothing new.".to_string()]));
    // Closed in the middle of a single job: it may be half done.
    s.add("H", soon(&w), None, None, &*w).unwrap();
    let (file, v, seen) = (f.0.clone(), w.clone(), Arc::new(Mutex::new(None)));
    let kept = seen.clone();
    w.act(move || {
        *kept.lock().unwrap() = Plans::load(file.join("schedules.json"), &*v).list(&*v).pop();
        End::Said("Fine.".into())
    });
    w.on(120);
    s.tick(&*w);
    let l = seen.lock().unwrap().take().unwrap();
    assert!(l.title == "H" && l.paused && l.note.unwrap().contains("closed"));
    for i in 0..60 {
        let _ = s.add(&i.to_string(), NINE, None, None, &*w);
    }
    assert_eq!(s.list(&*w).len(), MOST);
}
#[test]
fn a_spoiled_file() {
    let (w, f) = (Mock::new(), Place::new());
    let at = f.0.join("schedules.json");
    let s = f.open(&w);
    assert!(s.trouble().is_empty(), "no file is no trouble");
    let p = s.add("Kéep \"it\"\n<tag>", NINE, Some("https://a.test".into()), Some("text".into()), &w).unwrap();
    assert_eq!(f.open(&w).get(1), Some(p), "all of it comes back");
    let whole = std::fs::read_to_string(&at).unwrap();
    std::fs::write(&at, format!("{}, {{\"id\": 7}}]", whole.trim().trim_end_matches(']'))).unwrap();
    let s = f.open(&w);
    assert_eq!((s.list(&w).len(), s.trouble().is_empty()), (1, false));
    assert!(f.open(&w).trouble().is_empty(), "put right by that");
    std::fs::write(&at, "{ not json").unwrap();
    let s = f.open(&w);
    assert!(s.list(&w).is_empty() && s.trouble().contains("kept as"));
    let kept = std::fs::read_dir(&f.0).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("broken")).map(|e| std::fs::read_to_string(e.path()).unwrap()).collect::<Vec<_>>();
    assert!(kept.len() == 2 && kept.iter().any(|k| k == "{ not json"), "{kept:?}");
}
/// The keeper itself: it sleeps without a job, and begins at once with "Run now".
#[test]
fn it_wakes_up() {
    let (w, f) = (Arc::new(Mock::new()), Place::new());
    let s = Arc::new(f.open(&w));
    let (a, b) = (s.clone(), w.clone());
    std::thread::spawn(move || a.keep(&*b));
    std::thread::sleep(Duration::from_millis(50));
    let id = s.add("K", NINE, None, None, &*w).unwrap().id;
    s.run_now(id);
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while w.heard().is_empty() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.n(), 1);
}
