//! Your calendar and contacts in the Outlook that is installed on this PC, asked through its own interface. The new Outlook from the Store has none; there the link of the calendar does it.
use crate::ics::Event;
use crate::plan::{date, moment};
use crate::text::groups;
use serde_json::{json, Value};

/// Only an Outlook with an account in it is started. An empty one would open its set-up instead.
const OPEN: &str = r#"
$here = Test-Path 'Registry::HKEY_CLASSES_ROOT\Outlook.Application'
$who = Get-ChildItem 'HKCU:\Software\Microsoft\Office' -EA 0 | ForEach-Object { Get-ChildItem "$($_.PSPath)\Outlook\Profiles" -EA 0 }
if (-not $here -or -not $who) { '{"none":true}'; exit 0 }
$o = New-Object -ComObject Outlook.Application
$n = $o.GetNamespace('MAPI')
"#;
const COMMON: &str = r#"
function At($s) { [datetime]::ParseExact($s, 'yyyy-MM-dd HH:mm', [Globalization.CultureInfo]::InvariantCulture) }
function Line($i) {
  $b = [string]$i.Body; if ($b.Length -gt 3000) { $b = $b.Substring(0, 3000) }
  [pscustomobject]@{ id = [string]$i.EntryID; title = [string]$i.Subject; start = $i.Start.ToString('yyyy-MM-dd HH:mm', [Globalization.CultureInfo]::InvariantCulture); end = $i.End.ToString('yyyy-MM-dd HH:mm', [Globalization.CultureInfo]::InvariantCulture)
    whole = [bool]$i.AllDayEvent; place = [string]$i.Location; notes = $b; guests = "$($i.RequiredAttendees); $($i.OptionalAttendees)"; by = [string]$i.Organizer; repeats = [bool]$i.IsRecurring; free = $i.BusyStatus -eq 0; meeting = [int]$i.MeetingStatus; answer = [int]$i.ResponseStatus } | ConvertTo-Json -Compress
}
"#;
const READ: &str = r#"
$l = $n.GetDefaultFolder(9).Items
$l.Sort('[Start]')
$l.IncludeRecurrences = $true
$k = 0
foreach ($i in $l.Restrict("[Start] < '" + (At $a.to).ToString('g') + "' AND [End] > '" + (At $a.from).ToString('g') + "'")) { Line $i; $k++; if ($k -ge 400) { break } }
"#;
const ADD: &str = r#"
$i = $o.CreateItem(1)
$i.Subject = $a.title; $i.Start = At $a.start; $i.AllDayEvent = [bool]$a.whole
if (-not $a.whole) { $i.Duration = [int]$a.minutes }
if ($a.place) { $i.Location = $a.place }
if ($a.notes) { $i.Body = $a.notes }
if ($a.repeats) { $r = $i.GetRecurrencePattern(); $r.RecurrenceType = @{ daily = 0; weekly = 1; monthly = 2; yearly = 5 }[[string]$a.repeats]; $r.NoEndDate = $true }
$i.Save()
Line $i
"#;
const CHANGE: &str = r#"
$i = $n.GetItemFromID($a.id)
if ($i.IsRecurring -and -not $a.all) { $i = $i.GetRecurrencePattern().GetOccurrence((At $a.was)) }
$sent = $i.MeetingStatus -eq 1
if ($a.cancel) {
  if ($sent) { $i.MeetingStatus = 5; $i.Save(); $i.Send() }
  $i.Delete()
  '{"done":true}'
} else {
  if ($a.start) { $long = $i.Duration; $i.Start = At $a.start; $i.Duration = $long }
  if ($a.minutes) { $i.Duration = [int]$a.minutes }
  if ($a.name) { $i.Subject = $a.name }
  if ($a.place) { $i.Location = $a.place }
  $i.Save()
  if ($sent) { $i.Send() }
  Line $i
}
"#;
const PEOPLE: &str = r#"
$w = ([string]$a.name).ToLower(); $k = 0
foreach ($i in $n.GetDefaultFolder(10).Items) {
  if ("$($i.FullName) $($i.CompanyName) $($i.Email1Address)".ToLower().Contains($w)) {
    [pscustomobject]@{ name = [string]$i.FullName; work = (@([string]$i.JobTitle, [string]$i.CompanyName) | Where-Object { $_ }) -join ', '; mail = @([string]$i.Email1Address, [string]$i.Email2Address) | Where-Object { $_ }; phone = @([string]$i.MobileTelephoneNumber, [string]$i.BusinessTelephoneNumber) | Where-Object { $_ } } | ConvertTo-Json -Compress
    $k++; if ($k -ge 15) { break }
  }
}
if ($k -eq 0) {
  $r = $n.CreateRecipient([string]$a.name)
  if ($r.Resolve()) { $u = $r.AddressEntry.GetExchangeUser(); if ($u) { [pscustomobject]@{ name = [string]$u.Name; work = (@([string]$u.JobTitle, [string]$u.Department) | Where-Object { $_ }) -join ', '; mail = @([string]$u.PrimarySmtpAddress); phone = @([string]$u.MobileTelephoneNumber, [string]$u.BusinessTelephoneNumber) | Where-Object { $_ } } | ConvertTo-Json -Compress } }
}
"#;
/// What came back, or none when there is no such Outlook.
fn ask(open: &str, what: &str, a: Value) -> Result<Option<Vec<Value>>, String> {
    if !cfg!(windows) || crate::config::trial().is_some() {
        return Ok(None);
    }
    // What you typed never stands in the command itself.
    let mut c = crate::commands::shell(&format!("$ErrorActionPreference = 'Stop'\ntry {{\n$a = $env:CALENDAR_ASK | ConvertFrom-Json\n{COMMON}{open}{what}\n}} catch {{ @{{ error = $_.Exception.Message }} | ConvertTo-Json -Compress }}"));
    c.env("CALENDAR_ASK", a.to_string());
    let t = crate::commands::answer(c, 60).ok_or("Outlook did not answer.")?;
    let l: Vec<Value> = t.lines().filter_map(|l| serde_json::from_str(l.trim()).ok()).collect();
    if let Some(e) = l.iter().find_map(|v| v["error"].as_str()) {
        return Err(format!("Outlook says: {}", crate::text::first(e.trim(), 300)));
    }
    Ok(if l.iter().any(|v| v["none"] == true) { None } else { Some(l) })
}
/// The moment as Outlook writes it, by the clock here.
pub fn stamp(t: i64) -> String {
    let w = t + crate::pc::zone(t);
    let ((y, m, d), s) = (date(w.div_euclid(86_400)), w.rem_euclid(86_400));
    format!("{y}-{m:02}-{d:02} {:02}:{:02}", s / 3600, s / 60 % 60)
}
fn event(v: &Value) -> Option<Event> {
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let at = |k: &str| {
        let g = groups(&s(k), r"^(\d{4})-(\d\d)-(\d\d) (\d\d):(\d\d)$")?;
        let n = |i: usize| g[i].parse::<i64>().unwrap_or(0);
        Some(moment(crate::plan::days(n(1), n(2), n(3)) * 86_400 + n(4) * 3600 + n(5) * 60, &crate::pc::zone))
    };
    let (meeting, answer) = (v["meeting"].as_i64().unwrap_or(0), v["answer"].as_i64().unwrap_or(0));
    let by = s("by");
    // 3 and 7 are those that somebody else sent.
    let theirs = [3, 7].contains(&meeting);
    Some(Event {
        id: s("id"),
        title: s("title"),
        start: at("start")?,
        end: at("end")?,
        whole: v["whole"] == true,
        place: s("place"),
        notes: s("notes"),
        guests: s("guests").split(';').map(str::trim).filter(|g| !g.is_empty() && *g != by).map(String::from).collect(),
        by: if theirs { by } else { String::new() },
        repeats: v["repeats"] == true,
        busy: v["free"] != true,
        cancelled: [5, 7].contains(&meeting),
        declined: answer == 4,
        pending: answer == 5 && theirs,
    })
}
pub fn read(from: i64, to: i64) -> Result<Option<Vec<Event>>, String> {
    Ok(ask(OPEN, READ, json!({"from": stamp(from), "to": stamp(to)}))?.map(|l| l.iter().filter_map(event).collect()))
}
pub fn add(a: Value) -> Result<Option<Event>, String> {
    Ok(ask(OPEN, ADD, a)?.and_then(|l| l.iter().find_map(event)))
}
/// Changes or cancels one. None: it is off the calendar now.
pub fn change(a: Value) -> Result<Option<Event>, String> {
    let l = ask(OPEN, CHANGE, a)?.ok_or("Outlook is not there any more.")?;
    Ok(l.iter().find_map(event))
}
/// Whether there is one to work with.
pub fn here() -> bool {
    matches!(ask(OPEN, "", json!({})), Ok(Some(_)) | Err(_))
}
pub struct Person {
    pub name: String,
    pub work: String,
    pub mail: Vec<String>,
    pub phone: Vec<String>,
}
pub fn people(name: &str) -> Result<Option<Vec<Person>>, String> {
    // One of something comes without a list around it.
    let list = |v: &Value| match v {
        Value::Array(l) => l.iter().filter_map(|x| x.as_str()).map(String::from).collect(),
        Value::String(s) => vec![s.clone()],
        _ => vec![],
    };
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    Ok(ask(OPEN, PEOPLE, json!({ "name": name }))?.map(|l| l.iter().map(|v| Person { name: s(&v["name"]), work: s(&v["work"]), mail: list(&v["mail"]), phone: list(&v["phone"]) }).collect()))
}
/// The scripts against an Outlook of cardboard, for no test PC has a real one.
#[cfg(windows)]
pub fn proof() -> Result<(), String> {
    const PLAY: &str = r#"
function Item($s, $t) {
  $i = [pscustomobject]@{ EntryID = $s; Subject = $s; Start = $t; End = $t.AddMinutes(30); Duration = 30; AllDayEvent = $false; Location = 'Room 2'; Body = "Über`nhttps://meet.google.com/x"; RequiredAttendees = 'Me; Ann'; OptionalAttendees = ''; Organizer = 'Me'; IsRecurring = $false; BusyStatus = 2; MeetingStatus = 1; ResponseStatus = 1 }
  foreach ($m in 'Save', 'Send', 'Delete') { Add-Member -InputObject $i ScriptMethod $m { } }
  $i
}
$items = New-Object Collections.ArrayList
[void]$items.Add((Item 'Demo' (At '2031-03-03 11:00')))
Add-Member -InputObject $items ScriptMethod Sort { param($x) } -Force
Add-Member -InputObject $items ScriptMethod Restrict { param($x) if ($x -notmatch "^\[Start\] < '.*2031.*' AND \[End\] > '.*2031.*'$") { throw "Asked in a wrong way: $x" }; , $this }
Add-Member -InputObject $items NoteProperty IncludeRecurrences $false
$people = @([pscustomobject]@{ FullName = 'Ann Lee'; CompanyName = 'Shop'; Email1Address = 'ann@example.com'; Email2Address = ''; JobTitle = 'Boss'; MobileTelephoneNumber = '123'; BusinessTelephoneNumber = '' })
$n = New-Object psobject
Add-Member -InputObject $n ScriptMethod GetDefaultFolder { param($k) if ($k -eq 9) { [pscustomobject]@{ Items = $items } } else { [pscustomobject]@{ Items = $people } } }
Add-Member -InputObject $n ScriptMethod GetItemFromID { param($k) $items[0] }
$o = New-Object psobject
Add-Member -InputObject $o ScriptMethod CreateItem { param($k) Item '' (At '2031-01-01 00:00') }
"#;
    let one = |what: &str, a: Value| -> Result<Vec<Value>, String> { ask(PLAY, what, a)?.ok_or("Nothing came back.".into()) };
    let need = |ok: bool, l: &[Value]| if ok { Ok(()) } else { Err(format!("{l:?}")) };
    let l = one(READ, json!({"from": "2031-03-03 00:00", "to": "2031-03-04 00:00"}))?;
    let e = l.iter().find_map(event).ok_or(format!("{l:?}"))?;
    need(e.title == "Demo" && stamp(e.start) == "2031-03-03 11:00" && e.end - e.start == 1800 && e.guests == ["Ann"] && e.by.is_empty() && e.busy && e.notes.starts_with("Über\n"), &l)?;
    let l = one(ADD, json!({"title": "It's \"big\"; $x", "start": "2031-03-05 09:00", "minutes": 45, "place": "Büro"}))?;
    need(l[0]["title"] == "It's \"big\"; $x" && l[0]["place"] == "Büro" && l[0]["start"] == "2031-03-05 09:00", &l)?;
    let l = one(CHANGE, json!({"id": "Demo", "start": "2031-03-03 15:00", "name": "Demo 2"}))?;
    need(l[0]["title"] == "Demo 2" && l[0]["start"] == "2031-03-03 15:00", &l)?;
    let l = one(CHANGE, json!({"id": "Demo", "cancel": true}))?;
    need(l[0]["done"] == true, &l)?;
    let l = one(PEOPLE, json!({"name": "ann"}))?;
    need(l[0]["name"] == "Ann Lee" && l[0]["work"] == "Boss, Shop" && l[0]["phone"] == "123", &l)?;
    // The real one: there, or plainly not.
    println!("Outlook here: {}", match read(0, 86_400) { Ok(None) => "none".into(), Ok(Some(l)) => format!("{} events", l.len()), Err(e) => e });
    Ok(())
}
