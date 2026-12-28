//! The smallest proof that Ronin can work a real window: read its controls, type into one, press another.
use std::time::{Duration, Instant};
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type R<T> = Result<T, Box<dyn std::error::Error>>;

struct Item {
    kind: i32,
    name: String,
    el: IUIAutomationElement,
}

unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
    let list = &mut *(l.0 as *mut Vec<(isize, String)>);
    if IsWindowVisible(h).as_bool() {
        let mut b = [0u16; 512];
        let n = GetWindowTextW(h, &mut b);
        if n > 0 {
            list.push((h.0 as isize, String::from_utf16_lossy(&b[..n as usize])));
        }
    }
    true.into()
}

fn windows_open() -> Vec<(isize, String)> {
    let mut v: Vec<(isize, String)> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}

fn find(word: &str) -> R<HWND> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(w) = windows_open().into_iter().find(|w| w.1.to_lowercase().contains(word)) {
            println!("window: {}", w.1);
            return Ok(HWND(w.0 as *mut _));
        }
        if Instant::now() > end {
            return Err(format!("no window with '{word}'. Open: {:?}", windows_open()).into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

unsafe fn read(ui: &IUIAutomation, h: HWND) -> R<Vec<Item>> {
    let c = ui.CreateCacheRequest()?;
    c.AddProperty(UIA_ControlTypePropertyId)?;
    c.AddProperty(UIA_NamePropertyId)?;
    let all = ui.ElementFromHandle(h)?.FindAllBuildCache(TreeScope_Descendants, &ui.ControlViewCondition()?, &c)?;
    let mut v = vec![];
    for i in 0..all.Length()? {
        let el = all.GetElement(i)?;
        v.push(Item { kind: el.CachedControlType()?.0, name: String::from_utf16_lossy(&el.CachedName()?), el });
    }
    Ok(v)
}

pub fn run() -> R<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        println!("windows open at start: {:?}", windows_open());
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;

        let mut pad = std::process::Command::new("notepad.exe").spawn()?;
        let h = find("notepad")?;
        std::thread::sleep(Duration::from_millis(800));
        let t = Instant::now();
        let l = read(&ui, h)?;
        println!("notepad: {} controls in {:?}", l.len(), t.elapsed());
        for i in &l { println!("  {} {:?}", i.kind, i.name); }
        let page = l.iter().find(|i| i.kind == UIA_DocumentControlTypeId.0 || i.kind == UIA_EditControlTypeId.0).ok_or("no text field")?;
        let v: IUIAutomationValuePattern = page.el.GetCurrentPattern(UIA_ValuePatternId)?.cast()?;
        v.SetValue(&BSTR::from("Hello from Ronin"))?;
        let got = String::from_utf16_lossy(&v.CurrentValue()?);
        println!("typed: {got:?}");
        if got.trim_end() != "Hello from Ronin" { return Err("the text did not arrive".into()); }
        let _ = pad.kill();

        let _calc = std::process::Command::new("calc.exe").spawn()?;
        let h = find("calculator")?;
        std::thread::sleep(Duration::from_millis(1500));
        let t = Instant::now();
        let l = read(&ui, h)?;
        println!("calculator: {} controls in {:?}", l.len(), t.elapsed());
        for name in ["Seven", "Plus", "Five", "Equals"] {
            let b = l.iter().find(|i| i.name == name || i.name == match name { "Seven" => "7", "Plus" => "Add", "Five" => "5", x => x });
            let b = b.ok_or_else(|| format!("no button {name}: {:?}", l.iter().map(|i| &i.name).collect::<Vec<_>>()))?;
            let p: IUIAutomationInvokePattern = b.el.GetCurrentPattern(UIA_InvokePatternId)?.cast()?;
            p.Invoke()?;
        }
        std::thread::sleep(Duration::from_millis(500));
        let l = read(&ui, h)?;
        let shown = l.iter().any(|i| i.name.trim() == "12" || i.name.contains("is 12"));
        println!("7 + 5 = 12 on the display: {shown}");
        let _ = PostMessageW(Some(h), WM_CLOSE, Default::default(), Default::default());
        if !shown { return Err(format!("calculator does not show 12: {:?}", l.iter().map(|i| &i.name).collect::<Vec<_>>()).into()); }
    }
    println!("probe passed");
    Ok(())
}
