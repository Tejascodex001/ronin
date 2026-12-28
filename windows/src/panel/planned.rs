//! The jobs at set times, as a menu. It costs nothing until it is opened, and a screen reader knows menus.
use super::*;
use crate::plan::Line;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Run,
    Stop,
    Pause,
    Resume,
    Delete,
}
/// What can be done with a job.
fn acts(l: &Line) -> [(Act, &'static str); 3] {
    [
        if l.running { (Act::Stop, "Stop") } else { (Act::Run, "Run now") },
        if l.paused { (Act::Resume, "Resume") } else { (Act::Pause, "Pause") },
        (Act::Delete, "Delete…"),
    ]
}
/// Text as a menu shows it: there an & underlines the next letter, and a tab begins the column of shortcuts.
fn shown(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = if s.chars().count() > 90 { s.chars().take(89).chain(['…']).collect() } else { s };
    short.replace('&', "&&")
}
unsafe fn add(m: HMENU, flags: MENU_ITEM_FLAGS, id: usize, s: &str) {
    let _ = AppendMenuW(m, flags, id, &HSTRING::from(s));
}
impl Panel {
    pub(super) fn planned(&mut self, from: HWND) {
        let Some(plans) = self.plans.clone() else { return };
        let list = plans.list();
        let picked = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            if list.is_empty() {
                add(menu, MF_STRING | MF_GRAYED, 0, "Nothing yet. Say \"every weekday at 9, check the weather and tell me\" and it shows up here.");
            }
            for (i, l) in list.iter().enumerate() {
                let Ok(sub) = CreatePopupMenu() else { break };
                for s in [Some(&l.when), Some(&l.state), l.note.as_ref()].into_iter().flatten() {
                    add(sub, MF_STRING | MF_GRAYED, 0, &shown(s));
                }
                add(sub, MF_SEPARATOR, 0, "");
                for (k, (_, name)) in acts(l).iter().enumerate() {
                    add(sub, MF_STRING, 1 + i * 3 + k, name);
                }
                add(menu, MF_STRING | MF_POPUP, sub.0 as _, &shown(&l.title));
            }
            let trouble = plans.trouble();
            if !trouble.is_empty() {
                add(menu, MF_SEPARATOR, 0, "");
                add(menu, MF_STRING | MF_GRAYED, 0, &shown(&trouble));
            }
            let mut r = RECT::default();
            let _ = GetWindowRect(from, &mut r);
            let n = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN, r.left, r.top, None, self.h, None).0;
            let _ = DestroyMenu(menu);
            n as usize
        };
        let Some(n) = picked.checked_sub(1) else { return };
        let Some(l) = list.get(n / 3) else { return };
        match acts(l)[n % 3].0 {
            Act::Run => plans.run_now(l.id),
            Act::Stop => plans.halt(),
            Act::Pause => plans.pause(l.id, true),
            Act::Resume => plans.pause(l.id, false),
            Act::Delete => {
                let ask = HSTRING::from(format!("Delete this job?\n\n{}", l.title));
                if unsafe { MessageBoxW(Some(self.h), &ask, w!("Ronin"), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) } == IDYES {
                    plans.delete(l.id)
                }
            }
        }
    }
}
#[test]
fn a_menu_shows_a_job_as_it_is() {
    let l = |running, paused| Line { id: 1, title: String::new(), when: String::new(), state: String::new(), note: None, paused, running };
    assert_eq!(acts(&l(true, false)).map(|a| a.0), [Act::Stop, Act::Pause, Act::Delete]);
    assert_eq!(acts(&l(false, true)).map(|a| a.0), [Act::Run, Act::Resume, Act::Delete]);
    assert_eq!(shown("salt & pepper\tnow"), "salt && pepper now");
    assert_eq!(shown(&"é".repeat(200)).chars().count(), 90);
}
