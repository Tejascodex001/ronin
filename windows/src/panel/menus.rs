//! The menu at his icon, with the same lines as on the Mac, and what only Windows can do for the settings.
use super::*;
use crate::trail;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
use windows::Win32::UI::Controls::*;

/// Text as a menu shows it.
fn shown(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 90 { s.chars().take(89).chain(['…']).collect() } else { s }
}
#[derive(Clone, Debug, PartialEq)]
enum Do {
    Nothing,
    Stop,
    Type,
    Mic,
    Icon,
    Settings,
    New,
    Brain(usize),
    Speak,
    Steps,
    Voice(i32),
    Metal,
    Folder,
    Log,
    /// Ends Overdrive.
    Calm,
    Quit,
}
impl Panel {
    /// False: you want him to quit.
    pub(super) fn menu(&mut self) -> bool {
        let c = &self.pages.config;
        let mut l: Vec<(String, bool, Do)> = vec![];
        let mut add = |t: &str, on: bool, d: Do| l.push((shown(t), on, d));
        let line = |add: &mut dyn FnMut(&str, bool, Do)| add("", false, Do::Nothing);
        add(&format!("{}: tap to open or stop, hold to talk", crate::pages::keys(&c.hotkey)), false, Do::Nothing);
        line(&mut add);
        if let Some(n) = &self.pages.rest.new {
            add(&format!("Update to Ronin {}…", n.version), false, Do::New);
            line(&mut add);
        }
        add("Stop", false, Do::Stop);
        add("Type to Ronin…", false, Do::Type);
        add(if self.ears.live { "Turn microphone off" } else { "Turn microphone on" }, false, Do::Mic);
        add(if self.icon.on { "Hide Ronin" } else { "Show Ronin" }, false, Do::Icon);
        line(&mut add);
        add("Settings…", false, Do::Settings);
        for (i, m) in c.minds.iter().enumerate() {
            add(&format!("Use {}", m.name), !m.off, Do::Brain(i));
        }
        add("Speak out loud", c.speak, Do::Speak);
        add("Show the steps", c.steps, Do::Steps);
        if c.overdrive {
            add("Turn Overdrive off", true, Do::Calm);
        }
        add("Voice >", false, Do::Nothing);
        for (n, t) in crate::voice::VOICES {
            add(t, c.voice == n, Do::Voice(n));
        }
        line(&mut add);
        add("Metallic edge", c.metallic, Do::Metal);
        add("<", false, Do::Nothing);
        line(&mut add);
        add("Open settings folder", false, Do::Folder);
        add("Show what he did", false, Do::Log);
        add("Quit Ronin", false, Do::Quit);
        let lines: Vec<(String, bool)> = l.iter().map(|x| (x.0.clone(), x.2 != Do::Nothing)).collect();
        let Some(n) = kit::choose(self.h, None, &lines, &|i| l[i].1) else { return true };
        match l[n].2.clone() {
            Do::Nothing => {}
            Do::Stop => self.stop(true),
            Do::Type => self.write(),
            Do::Mic => self.live(!self.ears.live),
            Do::Icon if self.icon.on => {
                self.close();
                self.icon.show(false)
            }
            Do::Icon => {
                self.icon.show(true);
                self.icon.draw(&self.look)
            }
            Do::Settings => self.settings(None),
            Do::New => self.settings(Some(Page::General)),
            Do::Brain(i) => {
                if let Some(m) = self.pages.config.minds.get_mut(i) {
                    m.off = !m.off
                }
                self.kept();
                self.leaf(false)
            }
            Do::Speak => {
                self.pages.config.speak ^= true;
                self.kept();
                self.leaf(false)
            }
            Do::Steps => {
                self.pages.config.steps ^= true;
                self.kept();
                self.leaf(false)
            }
            d @ (Do::Voice(_) | Do::Metal) => {
                let c = &mut self.pages.config;
                if let Do::Voice(n) = d { c.voice = n } else { c.metallic ^= true }
                self.kept();
                self.leaf(false);
                win::voice::say(crate::voice::TRY, &self.pages.config)
            }
            Do::Calm => {
                self.pages.config.overdrive = false;
                self.kept();
                self.leaf(false)
            }
            Do::Folder => {
                let d = crate::config::dir();
                let _ = std::fs::create_dir_all(&d);
                let _ = WinShell::new().open_file(&d);
            }
            Do::Log => self.log(),
            Do::Quit => return false,
        }
        self.feel();
        true
    }
    /// The phone's line, as the settings say. While it is on and you want so, the PC doesn't go to sleep by itself.
    pub(super) fn phone(&mut self) {
        let c = &self.pages.config;
        self.pages.rest.trouble = self.phones.turn(c.phone, &crate::config::dir()).err().map(|e| ("phone", format!("I can't listen for your phone: {e}")));
        unsafe {
            SetThreadExecutionState(if c.phone && c.awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
        }
    }
    /// A question with the word for it on the button, as on the Mac.
    pub(super) fn sure(&self, title: &str, more: &str, yes: &str) -> bool {
        let (title, more, yes) = (HSTRING::from(title), HSTRING::from(more), HSTRING::from(yes));
        let l = [TASKDIALOG_BUTTON { nButtonID: 100, pszButtonText: PCWSTR(yes.as_ptr()) }];
        let mut c = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as _,
            hwndParent: self.book.as_ref().map_or(self.h, |b| b.h),
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
            dwCommonButtons: TDCBF_CANCEL_BUTTON,
            pszWindowTitle: w!("Ronin"),
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(more.as_ptr()),
            cButtons: 1,
            pButtons: l.as_ptr(),
            ..Default::default()
        };
        c.nDefaultButton = IDCANCEL.0;
        let mut n = 0;
        unsafe { TaskDialogIndirect(&c, Some(&mut n), None, None).is_ok() && n == 100 }
    }
    /// What he did, in the editor every Windows has.
    pub(super) fn log(&self) {
        if !trail::file().exists() {
            trail::add("The log begins here.");
        }
        thread::spawn(|| {
            let _ = win::run("notepad.exe", &format!("\"{}\"", trail::file().display()));
        });
    }
}
#[test]
fn a_menu_shows_a_name_as_it_is() {
    assert_eq!(shown("salt & pepper\tnow"), "salt & pepper now");
    assert_eq!(shown(&"é".repeat(200)).chars().count(), 90);
}
