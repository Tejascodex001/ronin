//! Follows what the panel shows, so that the phone shows the same.
use super::*;
use crate::engine::{Event, State as Side};
use std::sync::mpsc::Sender;

pub struct Mirror {
    view: Mutex<Snapshot>,
    orders: Mutex<Sender<Order>>,
    phone: Mutex<Option<Arc<Phone>>>,
    /// Whether somebody has locked the PC.
    locked: fn() -> bool,
}
impl Mirror {
    pub fn new(orders: Sender<Order>, locked: fn() -> bool) -> Arc<Mirror> {
        Arc::new(Mirror { view: Mutex::default(), orders: Mutex::new(orders), phone: Mutex::default(), locked })
    }
    /// Switches it on or off. On while it is on already changes nothing.
    pub fn turn(self: &Arc<Self>, on: bool, folder: &Path) -> Result<(), String> {
        let mut p = lock(&self.phone);
        if !on {
            if let Some(p) = p.take() {
                p.stop();
            }
        } else if p.is_none() {
            *p = Some(Phone::start(self.clone(), folder)?);
        }
        Ok(())
    }
    pub fn phone(&self) -> Option<Arc<Phone>> {
        lock(&self.phone).clone()
    }
    /// A new talk: the phones forget the old one too.
    pub fn clear(&self) {
        let mut v = lock(&self.view);
        *v = Snapshot { turn: v.turn, ..Default::default() };
        drop(v);
        if let Some(p) = self.phone() {
            p.clear()
        }
    }
    pub fn hear(&self, e: &Event) {
        let mut v = lock(&self.view);
        match e {
            Event::Begun(t) => {
                *v = Snapshot { turn: v.turn + 1, you: t.clone(), busy: true, ask: v.ask.take(), choice: v.choice.take(), ..Default::default() };
            }
            Event::Step(t) => v.steps.push(t.clone()),
            Event::Words(t) => v.reply = t.clone(),
            Event::Answer { text, by, .. } => (v.reply, v.by) = (text.clone(), by.clone()),
            Event::Question { id, title, detail, .. } => v.ask = Some((*id, title.clone(), detail.clone())),
            Event::Choice { id, title, detail, options } => {
                let options = options.iter().enumerate().map(|(i, o)| ((i + 1).to_string(), o.0.clone(), o.1.clone())).collect();
                v.choice = Some(Choice { id: *id, title: title.clone(), detail: detail.clone(), options });
            }
            Event::Over(id) => {
                if v.choice.as_ref().is_some_and(|a| a.id == *id) {
                    v.choice = None
                }
                if v.ask.as_ref().is_some_and(|a| a.0 == *id) {
                    v.ask = None
                }
            }
            Event::Thing(p) => {
                let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
                v.hits.retain(|h| *h != n);
                v.hits.insert(0, n);
            }
            Event::Hits(l) => v.hits = l.iter().map(|h| h.title.clone()).collect(),
            Event::Idle => v.busy = false,
            Event::Side { title, state: state @ (Side::Done | Side::Failed), text, .. } => {
                let t = format!("{title}: {}{text}", if *state == Side::Done { "" } else { "it didn't work. " });
                // With nothing else going on it is the news, else it stands among the steps.
                if v.busy {
                    v.steps.push(t);
                } else {
                    v.reply = [std::mem::take(&mut v.reply), t].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n\n");
                    v.turn = v.turn.max(1);
                }
            }
            _ => return,
        }
        let n = v.steps.len();
        if n > 60 {
            v.steps.drain(..n - 30);
        }
        v.hits.truncate(8);
        drop(v);
        if let Some(p) = self.phone() {
            p.changed()
        }
    }
}
impl Mirror {
    /// The phone shows whether he asks at all.
    pub fn free(&self, on: bool) {
        lock(&self.view).overdrive = on;
        if let Some(p) = self.phone() {
            p.changed()
        }
    }
}
impl Host for Mirror {
    fn snapshot(&self) -> Snapshot {
        let mut v = lock(&self.view).clone();
        v.mood = match () {
            _ if v.ask.is_some() || v.choice.is_some() => "asking",
            _ if v.busy && v.steps.is_empty() => "thinking",
            _ if v.busy => "working",
            _ => "idle",
        }
        .into();
        v.locked = (self.locked)();
        v
    }
    fn send(&self, order: Order) {
        let _ = lock(&self.orders).send(order);
    }
    fn pick(&self, id: u64, option: Option<String>) {
        self.send(Order::Pick { id, n: option.and_then(|n| n.parse().ok()).unwrap_or(0) });
    }
}
/// What the picture says. The code stands behind the #, so no browser sends it anywhere by itself.
pub fn link(at: SocketAddr, code: &str) -> String {
    format!("http://{at}/#{code}")
}
/// The address a phone can reach. None: Tailscale is off, or not here.
pub fn reach(p: &Phone) -> Option<SocketAddr> {
    p.addresses().into_iter().find(|a| !a.ip().is_loopback() && a.is_ipv4())
}
/// "ABCD-EFGH-JKLM", easier to read and type.
pub fn spaced(code: &str) -> String {
    code.as_bytes().chunks(4).map(String::from_utf8_lossy).collect::<Vec<_>>().join("-")
}
#[test]
fn follows_the_panel() {
    let (tx, rx) = std::sync::mpsc::channel();
    let m = Mirror::new(tx, || true);
    for e in [
        Event::Begun("tidy my desk".into()), Event::Step("Looking".into()), Event::Thing("a/b.txt".into()), Event::Words("Nea".into()),
        Event::Question { id: 4, title: "Sure?".into(), detail: "All of it.".into(), serious: true },
    ] {
        m.hear(&e);
    }
    let v = m.snapshot();
    assert_eq!((v.turn, v.you.as_str(), v.reply.as_str(), v.mood.as_str(), v.busy, v.locked), (1, "tidy my desk", "Nea", "asking", true, true));
    assert_eq!((v.hits.as_slice(), v.ask.unwrap().0), (["b.txt".to_string()].as_slice(), 4));
    m.hear(&Event::Over(3));
    assert!(m.snapshot().ask.is_some());
    m.hear(&Event::Over(4));
    assert_eq!(m.snapshot().mood, "working");
    m.hear(&Event::Answer { text: "Done.".into(), by: "Claude".into(), ok: true });
    m.hear(&Event::Idle);
    m.hear(&Event::Side { id: 1, title: "News".into(), state: Side::Done, text: "Nothing new.".into() });
    let v = m.snapshot();
    assert_eq!((v.mood.as_str(), v.reply.as_str(), v.by.as_str()), ("idle", "Done.\n\nNews: Nothing new.", "Claude"));
    m.hear(&Event::Choice { id: 5, title: "Which one?".into(), detail: String::new(), options: vec![("A".into(), String::new()), ("B".into(), "the other".into())] });
    assert_eq!((m.snapshot().mood.as_str(), m.snapshot().choice.unwrap().options[1].clone()), ("asking", ("2".into(), "B".into(), "the other".into())));
    m.pick(5, Some("2".into()));
    m.pick(5, None);
    assert!(matches!((rx.recv(), rx.recv()), (Ok(Order::Pick { id: 5, n: 2 }), Ok(Order::Pick { id: 5, n: 0 }))));
    m.hear(&Event::Over(5));
    assert!(m.snapshot().choice.is_none());
    m.clear();
    assert_eq!((m.snapshot().turn, m.snapshot().reply), (1, String::new()));
    m.send(Order::Stop);
    assert!(matches!(rx.recv(), Ok(Order::Stop)));
    assert_eq!(spaced("ABCDEFGHJKLM"), "ABCD-EFGH-JKLM");
}
