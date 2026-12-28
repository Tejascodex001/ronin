//! What Ronin needs from the computer. The core only knows these two traits; `win/` fills them in on Windows, `Fake` in the tests.
//! No rule about what is allowed lives behind them: the core decides and asks before it calls.
use std::path::Path;

/// One window. `id` is its HWND as a number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub id: u64,
    /// The program as people call it, such as "Notepad" or "Google Chrome".
    pub app: String,
    /// The file name of the program, in small letters, such as "chrome.exe".
    pub exe: String,
    pub title: String,
    pub front: bool,
    pub minimised: bool,
    /// Runs as administrator while Ronin doesn't: Windows lets nobody read or work it.
    pub locked: bool,
}

/// Left, top, width, height on the whole screen, in real pixels.
pub type Rect = (i32, i32, i32, i32);
/// A picture over the screen that lets every click through.
#[derive(Clone, Debug)]
pub enum Sign {
    /// 1, 2, 3 and so on, on these places. They go when the window moves or you use the mouse.
    Numbers(Vec<Rect>),
    /// A ring around each, with a few words, for eight seconds.
    Rings(Vec<(Rect, String)>),
    /// His own pointer goes there. Comes back once it has arrived.
    Go(Rect, String),
    Clear,
}

/// One control or piece of text in a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Stays the same as long as this look is the newest one of its window.
    pub id: u32,
    /// button, link, field, checkbox, radio, menu, tab, item, combo, slider, text, image, group, row, cell, document
    pub kind: String,
    pub name: String,
    /// What stands in it. Always empty for a password field.
    pub value: String,
    /// Such as "on", "off", "selected", "open", "closed".
    pub state: String,
    pub password: bool,
    pub enabled: bool,
    pub focused: bool,
    /// It can be used, not only read.
    pub works: bool,
    /// Can be written in.
    pub writes: bool,
    /// Left, top, width, height on the whole screen, in real pixels.
    pub at: Rect,
    /// The place among the parents, 0 for the top. Only for showing and for finding the group.
    pub depth: u16,
}

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub win: Win,
    /// The page's address, when it is a browser and shows it.
    pub url: Option<String>,
    /// In reading order, only what can be seen or scrolled to; nothing without a name or a use.
    pub items: Vec<Item>,
    /// More was there than fits, or the program was too slow to tell it all.
    pub cut: bool,
}

/// One tab of a browser or of another program that has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub name: String,
    pub front: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Once,
    Twice,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
    Top,
    Bottom,
}

/// How far one word of yours scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Far {
    Bit,
    Page,
    Lot,
    End,
}
/// Where a window can be put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Left,
    Right,
    Top,
    Bottom,
    /// Over the whole screen.
    Whole,
    /// Down into the taskbar.
    Hidden,
    /// As it was before.
    Before,
    /// Onto the next screen.
    Other,
}

/// A page as the browser shows it, with its longer links.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub text: String,
    pub links: Vec<(String, String)>,
}

/// Why something didn't work, in words the brain can use, such as "That control is gone. Look again."
pub type Res<T> = Result<T, String>;

/// Windows and what is in them. Lives on one thread.
/// Everything that can be done without bringing the window forward is done so; the answer says whether it had to come forward.
pub trait Desk {
    fn windows(&mut self) -> Res<Vec<Win>>;
    fn look(&mut self, win: u64) -> Res<Look>;
    /// A picture of the window as PNG, made small enough that no side is over `side` pixels. Password fields are painted over.
    fn picture(&mut self, win: u64, side: u32) -> Res<Vec<u8>>;
    /// Where the window stands, with everything that its picture shows.
    fn frame(&mut self, _win: u64) -> Res<Rect> {
        Err("That window is gone.".into())
    }
    /// The words that can be seen in a window that names nothing itself, such as a game or another computer's screen, and where each line stands.
    fn words(&mut self, _win: u64) -> Res<Vec<(String, Rect)>> {
        Ok(vec![])
    }
    /// Uses a control of the last look. True when the window had to come forward.
    fn press(&mut self, win: u64, item: u32, how: Press) -> Res<bool>;
    /// Presses on a spot of the screen, in real pixels, only if `win` is the window at that spot.
    fn press_at(&mut self, win: u64, x: i32, y: i32, how: Press) -> Res<bool>;
    /// Writes into a field, in place of what stands there or behind it, and answers with what stands there afterwards.
    fn write(&mut self, win: u64, item: u32, text: &str, replace: bool) -> Res<String>;
    /// Types where the cursor is in this window. Stops when another window comes in front.
    fn type_text(&mut self, win: u64, text: &str) -> Res<()>;
    /// Such as "ctrl+s", "enter", "alt+f4", "win+d", "shift+tab".
    fn keys(&mut self, win: u64, keys: &str) -> Res<()>;
    fn scroll(&mut self, win: u64, item: Option<u32>, way: Way, pages: u32) -> Res<()>;
    /// Turns the wheel over the window, without bringing it forward: where the pointer is, if that is in it, else in its middle.
    fn wheel(&mut self, _win: u64, _way: Way, _far: Far) -> Res<()> {
        Err("There is no wheel here.".into())
    }
    fn place(&mut self, _win: u64, _spot: Spot) -> Res<()> {
        Err("Windows can't be moved here.".into())
    }
    /// Keys for Windows itself, not for a program, such as "win+m".
    fn system(&mut self, _keys: &str) -> Res<()> {
        Err("There are no such keys here.".into())
    }
    /// Draws over this window. A picture that can't be shown is no reason to stop.
    fn sign(&mut self, _win: u64, _s: Sign) {}
    /// The numbers are still up.
    fn numbered(&mut self) -> bool {
        false
    }
    /// Nothing lies over the window at this spot.
    fn clear_at(&mut self, _win: u64, _x: i32, _y: i32) -> bool {
        true
    }
    /// Brings the place with these words into view, also one far out of sight, and answers with the text that stands there.
    fn reveal(&mut self, _win: u64, _words: &str) -> Res<String> {
        Err("There is no such place here.".into())
    }
    fn drag(&mut self, win: u64, from: (i32, i32), to: (i32, i32)) -> Res<()>;
    fn front(&mut self, win: u64) -> Res<()>;
    /// Brings a minimised window up without taking the front from yours.
    fn wake(&mut self, win: u64) -> Res<()> {
        self.front(win)
    }
    /// The job is over: a window that only had to come forward for it makes room for yours again.
    fn rest(&mut self) {}
    /// Ronin's own window, when that is in front. `windows` never names it.
    fn mine(&mut self) -> Option<u64> {
        None
    }
    /// Brings that one forward again.
    fn again(&mut self, _own: u64) -> bool {
        false
    }
    /// Its tabs from left to right, none when it has none.
    fn tabs(&mut self, _win: u64) -> Res<Vec<Tab>> {
        Ok(vec![])
    }
    /// The text a terminal shows, the newest at the end. Empty when it says nothing about itself.
    fn console(&mut self, _win: u64) -> Res<String> {
        Ok(String::new())
    }
    /// The web page in this browser window, all of it, also what is scrolled out of sight.
    fn page(&mut self, _win: u64) -> Res<Page> {
        Err("There is no page here.".into())
    }
    /// Goes to the tab in this place, or closes it, without bringing the window forward. Only when it still has this name.
    fn tab(&mut self, _win: u64, _n: usize, _name: &str, _close: bool) -> Res<()> {
        Err("That tab is gone.".into())
    }
    /// Asks the window to close, like the X does. The program may still ask whether to save.
    fn close(&mut self, win: u64) -> Res<()>;
    /// All programs in the Start menu, as people call them.
    fn apps(&mut self) -> Res<Vec<String>>;
    /// Starts it, or brings its window forward when it runs. Waits up to 10 s for its window.
    fn open_app(&mut self, name: &str) -> Res<Win>;
    /// The user is using mouse or keyboard right now (not Ronin himself).
    fn user_busy(&mut self) -> bool;
}

/// The rest of the computer. Can be used from any thread.
pub trait Shell: Send + Sync {
    /// Read the tracks. With a range, look for cuts and take pictures as well.
    fn film(&self, _file: &Path, _view: Option<crate::film::View>, _stop: &crate::wire::Stop) -> Res<crate::film::Facts> {
        Err("I can't open videos here.".into())
    }
    fn sheet(&self, _pics: &[crate::film::Picture]) -> Res<Vec<u8>> {
        Err("I can't show the pictures here.".into())
    }
    fn render(&self, _plan: &crate::film::Plan, _file: &Path, _stop: &crate::wire::Stop, _front: &dyn crate::tools::Front) -> Res<()> {
        Err("I can't make videos here.".into())
    }
    fn record(&self, _start: Option<(&Path, bool)>) -> Res<crate::recorder::State> {
        Err("I can't record the screen here.".into())
    }
    /// Programs in this desktop session, with parent and start time. Never their arguments.
    fn programs(&self) -> Vec<(u32, u32, String, i64)> { vec![] }
    /// Which programs have this local session file open.
    fn readers(&self, _file: &Path) -> Vec<u32> { vec![] }
    fn open_url(&self, url: &str) -> Res<()>;
    /// The same in a browser that was named, by the name of its program, such as "firefox.exe".
    fn open_url_in(&self, _url: &str, _exe: &str) -> Res<()> {
        Err("That browser is not here.".into())
    }
    fn open_file(&self, p: &Path) -> Res<()>;
    /// What the index of Windows answers, a file a line.
    fn index(&self, _sql: &str) -> Res<String> {
        Err("There is no index here.".into())
    }
    /// Into the Recycle Bin, never past it: an error when the drive has none or the file is too big for it.
    /// The files opened last, with the time in seconds since 1970, as Windows remembers them.
    fn recent(&self) -> Vec<(std::path::PathBuf, i64)> {
        vec![]
    }
    fn trash(&self, p: &Path) -> Res<()>;
    fn clipboard(&self) -> Res<String>;
    fn set_clipboard(&self, t: &str) -> Res<()>;
    /// 0 to 100, and whether it is muted.
    fn volume(&self) -> Res<(u32, bool)>;
    fn set_volume(&self, percent: Option<u32>, mute: Option<bool>) -> Res<()>;
    /// How bright the screen is, 0 to 100.
    fn light(&self) -> Res<u32> {
        Err("This screen doesn't tell how bright it is.".into())
    }
    fn set_light(&self, _percent: u32) -> Res<()> {
        Err("This screen doesn't let programs change its brightness.".into())
    }
    fn lock(&self) -> Res<()> {
        Err("The screen can't be locked here.".into())
    }
    /// playpause, next, previous, stop
    fn media(&self, key: &str) -> Res<()>;
    /// A note of Windows in the corner of the screen.
    fn notify(&self, title: &str, text: &str);
    /// The same with buttons under it. `on` gets the number of the one you pressed, or none when you clicked the note itself. `stay`: until you have seen it.
    fn note(&self, title: &str, text: &str, _buttons: &[&str], _stay: bool, _on: Box<dyn Fn(Option<usize>) + Send>) {
        self.notify(title, text)
    }
    /// Brings the panel up.
    fn panel(&self) {}
    /// Keys to the brains, in the Windows Credential Manager under "Ronin/<name>".
    fn key(&self, name: &str) -> Option<String>;
    fn set_key(&self, name: &str, key: Option<&str>) -> Res<()>;
}
