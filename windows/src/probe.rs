//! Use the same desk and shell as the core. Only the test windows know Win32 controls.
use crate::{
    desk::*,
    win::{self, WinDesk, WinShell},
};
use std::{
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING},
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

fn pause(ms: u64) {
    sleep(Duration::from_millis(ms))
}
fn ensure(ok: bool, why: &str) -> Res<()> {
    if ok {
        Ok(())
    } else {
        Err(why.into())
    }
}
fn find(d: &mut WinDesk, name: &str) -> Res<u64> {
    let start = Instant::now();
    while start.elapsed().as_secs() < 12 {
        if let Some(w) = d
            .windows()?
            .iter()
            .find(|w| w.title.to_lowercase().contains(&name.to_lowercase()))
        {
            return Ok(w.id);
        }
        pause(120)
    }
    Err(format!("Could not find {name}."))
}
fn look(d: &mut WinDesk, h: u64, label: &str) -> Res<Look> {
    let start = Instant::now();
    // As patient as the core is with a window that is still starting.
    let l = loop {
        match d.look(h) {
            Err(e) if start.elapsed().as_secs() < 6 => {
                println!("look {label}  {:.2?}  {e}", start.elapsed());
                pause(250)
            }
            r => break r.map_err(|e| format!("look {label}  {:.2?}  {e}", start.elapsed()))?,
        }
    };
    println!(
        "look {label}  {:.2?}  {} items  cut={}",
        start.elapsed(),
        l.items.len(),
        l.cut
    );
    ensure(
        !l.items.is_empty() && l.items.len() <= 400,
        "Unexpected item count.",
    )?;
    Ok(l)
}
fn item(l: &Look, f: impl Fn(&Item) -> bool) -> Res<u32> {
    l.items
        .iter()
        .find(|i| f(i))
        .map(|i| i.id)
        .ok_or("Missing control.".into())
}
struct Program(Child);
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn launch(name: &str, args: &[&str]) -> Res<Program> {
    Command::new(name)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(Program)
        .map_err(|_| "Could not start the test program.".into())
}
fn own(arg: &str) -> Res<Program> {
    launch(
        std::env::current_exe()
            .map_err(|_| "No program.")?
            .to_str()
            .ok_or("Bad name.")?,
        &[arg],
    )
}
/// The way he opens it himself: what he gets to see first already has the place to write in.
fn opened(d: &mut WinDesk) -> Res<()> {
    let w = d.open_app("Notepad")?;
    let l = d.look(w.id)?;
    let r = item(&l, |i| matches!(i.kind.as_str(), "field" | "document")).map(|_| ());
    let _ = d.close(w.id);
    r
}
/// Watch throughout the action, so even a brief trip to the front counts.
fn stayed(f: impl FnOnce() -> Res<()>) -> Res<()> {
    let mut p = POINT::default();
    let front = unsafe { GetCursorPos(&mut p).map_err(|_| "No pointer.")?; GetForegroundWindow().0 as usize };
    let (tx, rx) = std::sync::mpsc::channel();
    let watch = std::thread::spawn(move || -> Res<()> {
        loop {
            let mut now = POINT::default();
            unsafe {
                GetCursorPos(&mut now).map_err(|_| "No pointer.")?;
                ensure(p == now, "The pointer moved during background input.")?;
                ensure(GetForegroundWindow().0 as usize == front, "Background input took the focus.")?;
            }
            if rx.recv_timeout(Duration::from_millis(5)).is_ok() { return Ok(()) }
        }
    });
    let result = f();
    pause(120);
    let _ = tx.send(());
    watch.join().map_err(|_| "Could not watch the pointer.")??;
    result
}
/// A command in an open terminal, typed, seen there and run; then one that goes on is cut off.
fn terminal(d: &mut WinDesk) -> Res<()> {
    // Who starts this test may have told his programs to ignore Ctrl+C, and that is handed down.
    unsafe { let _ = windows::Win32::System::Console::SetConsoleCtrlHandler(None, false); }
    // One of its own, whose words don't go to this log.
    Command::new("cmd.exe").args(["/d", "/c", "start", "Ronin prompt", "cmd.exe", "/d", "/k", "title Ronin prompt"]).status().map_err(|_| "Cannot start a terminal.")?;
    let id = find(d, "Ronin prompt").map_err(|e| format!("{e} There are: {}", d.windows().unwrap_or_default().iter().map(|w| format!("{} \"{}\"", w.exe, w.title)).collect::<Vec<_>>().join(" | ")))?;
    let r = typed_into(d, id);
    let _ = d.close(id);
    r
}
fn typed_into(d: &mut WinDesk, id: u64) -> Res<()> {
    let make: crate::tools::Maker = std::sync::Arc::new(|s| Ok(Box::new(WinDesk::new(s.clone()))));
    let mut hands = crate::tools::Hands::new(Default::default(), std::sync::Arc::new(WinShell::new()), std::sync::Arc::new(crate::cli::Lines { yes: true }), Default::default(), make);
    pause(400);
    d.type_text(id, "half a line")?;
    let mut run = |a: serde_json::Value| {
        let t = Instant::now();
        let r = crate::tools::call(&mut hands, "terminal_command", &crate::text::Args(a));
        println!("terminal {:.1?}: {}", t.elapsed(), r.replace('\n', " | "));
        r
    };
    let r = run(serde_json::json!({"app": "Ronin prompt", "command": "echo ronin-result"}));
    ensure(r.lines().any(|l| l.trim() == "ronin-result") && !r.contains("half a lineecho"), "The result of the command is not there.")?;
    run(serde_json::json!({"app": "Ronin prompt", "command": "ping -n 40 127.0.0.1"}));
    let r = run(serde_json::json!({"app": "Ronin prompt", "stop": true}));
    ensure(r.contains("Pressed ctrl+c") && has_prompt(&r), "It was not cut off.")
}
fn has_prompt(r: &str) -> bool {
    r.lines().rev().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('[')).is_some_and(|l| l.ends_with('>'))
}
fn behind(d: &mut WinDesk) -> Res<()> {
    let _pad = launch("notepad.exe", &[])?;
    let h = find(d, "Notepad")?;
    pause(700);
    let _cover = own("--fixture")?;
    let cover = find(d, "Probe controls")?;
    d.front(cover)?;
    pause(300);
    stayed(|| {
        for small in [false, true] {
            if small { d.place(h, Spot::Hidden)?; pause(200) }
            let before = d.look(h)?;
            ensure(!before.win.front && before.win.minimised == small, "Notepad was not behind the fixture.")?;
            d.keys(h, if small { "y" } else { "x" })?;
            pause(150);
            let now = d.look(h)?;
            ensure(now.win.minimised == small, "A key brought Notepad out of the taskbar.")?;
            let want = if small { "xy" } else { "x" };
            ensure(now.items.iter().any(|i| i.value.trim_end() == want), &format!("Notepad did not show {want} after the background key."))?;
        }
        Ok(())
    })?;
    d.place(h, Spot::Before)?;
    d.front(h)?;
    pause(250);
    stayed(|| {
        let l = d.look(cover)?;
        let i = l.items.iter().find(|i| i.kind == "checkbox").ok_or("No checkbox behind Notepad.")?;
        d.press_at(cover, i.at.0 + 5, i.at.1 + 5, Press::Once)?;
        pause(150);
        ensure(d.look(cover)?.items.iter().any(|i| i.kind == "checkbox" && i.state == "on"), "The checkbox behind Notepad did not change.")
    })
}
fn pad(d: &mut WinDesk) -> Res<()> {
    let _pad = launch("notepad.exe", &[])?;
    let h = find(d, "Notepad")?;
    pause(700);
    let l = look(d, h, "Notepad")?;
    let field = item(&l, |i| matches!(i.kind.as_str(), "field" | "document"))?;
    ensure(
        d.write(h, field, "Hello", true)?.trim_end() == "Hello",
        "Cannot write.",
    )?;
    ensure(
        d.write(h, field, " Ronin", false)?.trim_end() == "Hello Ronin",
        "Cannot append.",
    )
}
/// Esc in the middle of a long text.
fn stopped(_: &mut WinDesk) -> Res<()> {
    let stop = crate::wire::Stop::default();
    let mut d = WinDesk::new(stop.clone());
    let _pad = launch("notepad.exe", &[])?;
    let h = find(&mut d, "Notepad")?;
    pause(700);
    let l = look(&mut d, h, "Notepad")?;
    let field = item(&l, |i| matches!(i.kind.as_str(), "field" | "document"))?;
    d.press(h, field, Press::Once)?;
    let s = stop.clone();
    std::thread::spawn(move || {
        pause(400);
        s.store(true, std::sync::atomic::Ordering::SeqCst)
    });
    let start = Instant::now();
    let r = d.type_text(h, &"a".repeat(40_000));
    let took = start.elapsed();
    ensure(r.as_ref().is_err_and(|e| e == "Stopped."), &format!("Typing went on: {r:?}"))?;
    ensure(took.as_millis() < 1500, &format!("Stopped late: {took:?}"))
}
fn calculator(d: &mut WinDesk) -> Res<()> {
    let _calc = launch("calc.exe", &[])?;
    let h = find(d, "Calculator")?;
    pause(1500);
    let l = look(d, h, "Calculator")?;
    for (a, b) in [
        ("Seven", "7"),
        ("Plus", "Add"),
        ("Five", "5"),
        ("Equals", "="),
    ] {
        d.press(h, item(&l, |i| i.name == a || i.name == b)?, Press::Once)?;
    }
    pause(500);
    let answer = d
        .look(h)?
        .items
        .iter()
        .any(|i| i.name.trim() == "12" || i.name.contains("is 12"));
    d.close(h)?;
    ensure(answer, "Calculator did not show 12.")
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND if w.0 == 42 => {
            MessageBoxW(Some(h), w!("Ready"), w!("Probe dialog"), MB_OK);
            LRESULT(0)
        }
        WM_APP => {
            pause(15000);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
/// Like a game: it paints its words, and Windows knows of none of them.
unsafe extern "system" fn paint(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    use windows::Win32::Graphics::Gdi::*;
    static LEVEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    match m {
        WM_LBUTTONDOWN => {
            let (x, y) = ((l.0 & 0xffff) as i32, (l.0 >> 16 & 0xffff) as i32);
            if (60..260).contains(&x) && (80..120).contains(&y) {
                LEVEL.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = InvalidateRect(Some(h), None, true);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            FillRect(dc, &p.rcPaint, CreateSolidBrush(COLORREF(0x402810)));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xf0f0f0));
            let level = format!("Level {}", 7 + LEVEL.load(std::sync::atomic::Ordering::SeqCst));
            for (t, y, size) in [("Start game", 80, 28), ("Options and sound", 180, 18), (level.as_str(), 280, 22)] {
                let f = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
                let old = SelectObject(dc, f.into());
                let _ = TextOutW(dc, 60, y, &t.encode_utf16().collect::<Vec<_>>());
                SelectObject(dc, old);
                let _ = DeleteObject(f.into());
            }
            let _ = EndPaint(h, &p);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
pub unsafe fn painted() -> windows::core::Result<()> {
    let i = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: w!("RoninPainted"), lpfnWndProc: Some(paint), ..Default::default() });
    CreateWindowExW(Default::default(), w!("RoninPainted"), w!("Painted words"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 60, 60, 760, 480, None, None, Some(i), None)?;
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        DispatchMessageW(&msg);
    }
    Ok(())
}
fn read_painted(d: &mut WinDesk) -> Res<()> {
    let _host = own("--painted")?;
    let h = find(d, "Painted words")?;
    pause(400);
    d.front(h)?;
    let names = look(d, h, "painted")?;
    ensure(!names.items.iter().any(|i| i.name.contains("Start")), "Windows knows those words by itself.")?;
    let t = Instant::now();
    let l = d.words(h)?;
    println!("words of a painted window  {:.2?}  {l:?}", t.elapsed());
    let at = |l: &[(String, Rect)], w: &str| l.iter().find(|x| x.0.contains(w)).map(|x| x.1).ok_or(format!("{w} was not read in {l:?}"));
    at(&l, "Options and sound")?;
    at(&l, "Level 7")?;
    let r = at(&l, "Start game")?;
    d.press_at(h, r.0 + r.2 / 2, r.1 + r.3 / 2, Press::Once)?;
    pause(200);
    at(&d.words(h)?, "Level 8").map(|_| ())
}
pub unsafe fn fixture() -> windows::core::Result<()> {
    let class = w!("RoninFixture");
    let instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW {
        hInstance: instance,
        lpszClassName: class,
        lpfnWndProc: Some(proc),
        ..Default::default()
    });
    let menu = CreateMenu()?;
    let file = CreatePopupMenu()?;
    AppendMenuW(file, MF_STRING, 42, w!("Open dialog"))?;
    AppendMenuW(menu, MF_POPUP, file.0 as _, w!("&File"))?;
    let h = CreateWindowExW(
        Default::default(),
        class,
        w!("Probe controls"),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        50,
        50,
        520,
        470,
        None,
        Some(menu),
        Some(instance),
        None,
    )?;
    let child = |c, t, style, y, height| {
        CreateWindowExW(
            Default::default(),
            c,
            t,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style),
            20,
            y,
            310,
            height,
            Some(h),
            None,
            Some(instance),
            None,
        )
    };
    child(w!("BUTTON"), w!("Remember"), BS_AUTOCHECKBOX as _, 10, 32)?;
    child(w!("EDIT"), w!(""), ES_PASSWORD as _, 55, 32)?;
    let combo = child(w!("COMBOBOX"), w!(""), CBS_DROPDOWNLIST as _, 105, 150)?;
    let list = child(
        w!("LISTBOX"),
        w!(""),
        WS_VSCROLL.0 | LBS_NOTIFY as u32,
        165,
        180,
    )?;
    for i in 0..60 {
        let name = HSTRING::from(format!("Choice {i}"));
        let p = Some(LPARAM(name.as_ptr() as _));
        if i < 3 {
            SendMessageW(combo, CB_ADDSTRING, None, p);
        }
        SendMessageW(list, LB_ADDSTRING, None, p);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    Ok(())
}
/// The whole screen as it is seen, also what is drawn over it.
fn snap(file: &str) -> Res<()> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let b = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, b.into());
        let went = BitBlt(dc, 0, 0, w, h, Some(screen), 0, 0, SRCCOPY | CAPTUREBLT);
        let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        SelectObject(dc, old);
        GetDIBits(dc, b, 0, h as _, Some(px.as_mut_ptr().cast()), &mut head, DIB_RGB_COLORS);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        went.map_err(|_| "No picture of the screen.")?;
        let rgb: Vec<u8> = px.chunks(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        image::save_buffer(file, &rgb, w as _, h as _, image::ColorType::Rgb8).map_err(|_| "Cannot save the picture.".into())
    }
}
fn controls(d: &mut WinDesk, test: &str) -> Res<()> {
    let _host = own("--fixture")?;
    let h = find(d, "Probe controls")?;
    pause(250);
    let l = d.look(h)?;
    match test {
        "checkbox" => {
            let i = item(&l, |i| i.kind == "checkbox")?;
            d.press(h, i, Press::Once)?;
            pause(120);
            item(&d.look(h)?, |i| i.kind == "checkbox" && i.state == "on")?;
        }
        "combo" => {
            let i = item(&l, |i| i.kind == "combo")?;
            d.press(h, i, Press::Once)?;
            pause(150);
            item(&d.look(h)?, |i| i.kind == "combo" && i.state == "open")?;
        }
        "scroll" => {
            item(&l, |i| i.name == "Choice 0")?;
            d.scroll(h, None, Way::Bottom, 1)?;
            pause(160);
            item(&d.look(h)?, |i| i.name == "Choice 59")?;
        }
        "numbers, rings and his pointer" => {
            let l: Vec<Item> = l.items.into_iter().filter(|i| i.works && i.at.2 > 4).take(12).collect();
            let spot = |i: &Item| (i.at.0 + i.at.2 / 2, i.at.1 + i.at.3 / 2);
            let box_ = l.iter().find(|i| i.kind == "checkbox").ok_or("No box to tick.")?;
            ensure(d.clear_at(h, spot(box_).0, spot(box_).1), "The box counts as covered.")?;
            d.sign(h, Sign::Numbers(l.iter().map(|i| i.at).collect()));
            pause(150);
            ensure(d.numbered(), "No numbers.")?;
            snap("panel-numbers.png")?;
            // They lie over it and still let everything through.
            ensure(d.clear_at(h, spot(box_).0, spot(box_).1), "The numbers cover what they stand on.")?;
            d.place(h, Spot::Right)?;
            pause(900);
            ensure(!d.numbered(), "The window moved and the numbers stayed.")?;
            let l = d.look(h)?;
            let i = l.items.iter().find(|i| i.kind == "checkbox").ok_or("No box to tick.")?;
            d.sign(h, Sign::Rings(vec![(i.at, "Tick this one".into())]));
            pause(150);
            snap("panel-ring.png")?;
            crate::win::glass::ON.store(true, std::sync::atomic::Ordering::SeqCst);
            for _ in 0..3 {
                let t = Instant::now();
                d.sign(h, Sign::Go(i.at, "Choice".into()));
                ensure(t.elapsed().as_millis() < 550, &format!("The pointer took {:?}.", t.elapsed()))?;
            }
            snap("panel-pointer.png")?;
            d.press_at(h, spot(i).0, spot(i).1, Press::Once)?;
            pause(120);
            item(&d.look(h)?, |i| i.kind == "checkbox" && i.state == "on")?;
            d.sign(0, Sign::Clear);
        }
        "to words in a list" => {
            ensure(d.reveal(h, "choice 41")? == "Choice 41", "Another line was taken.")?;
            item(&d.look(h)?, |i| i.name == "Choice 41")?;
            ensure(d.reveal(h, "no such words").is_err(), "It found what isn't there.")?;
        }
        "wheel" => {
            // Another window in front of it: the wheel must reach this one all the same.
            let has = |d: &mut WinDesk, n: &str| Ok::<_, String>(d.look(h)?.items.iter().any(|i| i.name == n && i.at.3 > 0));
            ensure(has(d, "Choice 0")?, "The list is not at its top.")?;
            let (mut a, mut b) = (POINT::default(), POINT::default());
            unsafe { GetCursorPos(&mut a).map_err(|_| "No pointer.")? }
            d.wheel(h, Way::Down, Far::Bit)?;
            pause(200);
            ensure(!has(d, "Choice 0")?, "The wheel did nothing.")?;
            unsafe { GetCursorPos(&mut b).map_err(|_| "No pointer.")? }
            ensure(a == b, "The pointer did not go back.")?;
            d.wheel(h, Way::Down, Far::End)?;
            pause(300);
            ensure(has(d, "Choice 59")?, "Not at the end.")?;
            d.wheel(h, Way::Up, Far::End)?;
            pause(300);
            ensure(has(d, "Choice 0")?, "Not at the top again.")?;
        }
        "menu" | "dialog" => {
            d.keys(h, "alt+f")?;
            pause(240);
            let menu=d.windows()?.into_iter().find(|w|unsafe{GetWindowThreadProcessId(HWND(w.id as _),None)==GetWindowThreadProcessId(HWND(h as _),None)}&&w.id!=h&&w.title.is_empty());
            let m = menu.map_or(h, |w| w.id);
            let cmd = item(&d.look(m)?, |i| i.name.contains("Open dialog"))?;
            if test == "dialog" {
                d.press(m, cmd, Press::Once)?;
                let dialog = find(d, "Probe dialog")?;
                let ok = item(&d.look(dialog)?, |i| i.name == "OK")?;
                d.press(dialog, ok, Press::Once)?;
                pause(200);
                ensure(
                    !d.windows()?.iter().any(|w| w.id == dialog),
                    "Dialog is still open.",
                )?;
            }
        }
        "password and picture" => {
            let i = item(&l, |i| i.password)?;
            let secret = "test-only-marker";
            ensure(
                d.write(h, i, secret, true)?.is_empty(),
                "Password returned.",
            )?;
            let l = d.look(h)?;
            ensure(
                !l.items
                    .iter()
                    .any(|i| i.name.contains(secret) || i.value.contains(secret)),
                "Password visible.",
            )?;
            let (x, y, w, hgt) = l
                .items
                .iter()
                .find(|i| i.password)
                .ok_or("Password missing.")?
                .at;
            let mut r = RECT::default();
            unsafe { GetWindowRect(HWND(h as _), &mut r).map_err(|_| "No bounds.")? }
            let image = image::load_from_memory(&d.picture(h, 2000)?)
                .map_err(|_| "No PNG.")?
                .to_rgb8();
            ensure(
                w > 0
                    && hgt > 0
                    && (0..w).all(|a| {
                        (0..hgt).all(|b| {
                            image
                                .get_pixel_checked((x - r.left + a) as _, (y - r.top + b) as _)
                                .is_some_and(|p| p.0 == [0; 3])
                        })
                    }),
                "Password not covered.",
            )?;
            let small =
                image::load_from_memory(&d.picture(h, 200)?).map_err(|_| "No thumbnail.")?;
            ensure(small.width().max(small.height()) == 200, "Wrong size.")?;
        }
        "hung window" => {
            unsafe {
                PostMessageW(Some(HWND(h as _)), WM_APP, WPARAM(0), LPARAM(0))
                    .map_err(|_| "Cannot stall the window.")?
            }
            pause(100);
            let start = Instant::now();
            ensure(
                d.look(h).is_err() && start.elapsed().as_secs() < 3,
                "Hung window blocked the desk.",
            )?;
        }
        _ => return Err("Unknown check.".into()),
    }
    Ok(())
}
/// A Word file is found by words inside it. Where Windows keeps no index, that is said and nothing else.
fn indexed(s: &WinShell) -> Res<()> {
    let d = crate::paths::home().join("Documents").join(format!("ronin-index-{}", std::process::id()));
    // A PC at home has it running. On the server that runs these checks it takes minutes to switch on, so there only a change that says [index] asks for it.
    let wanted = std::env::var("GITHUB_EVENT_PATH").ok().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| serde_json::from_str::<serde_json::Value>(&t).is_ok_and(|v| v["head_commit"]["message"].as_str().is_some_and(|m| m.contains("[index]"))));
    let hand = std::env::var("GITHUB_ACTIONS").is_ok();
    if hand && !wanted {
        println!("The index is left alone this time.");
        return Ok(());
    }
    std::fs::create_dir_all(&d).map_err(|_| "Cannot make a folder.")?;
    let r = crate::making::letter(&d.join("Garden plan.docx"), &serde_json::json!({"text": "# Garden\nPlant the golden parsnips in May."})).and_then(|_| {
        std::fs::write(d.join("Garden note.txt"), "The silver radishes come in June.").map_err(|_| "Cannot write a text.")?;
        if hand {
            let t = Instant::now();
            // Without the policy it goes slowly for as long as anybody uses the PC.
            let r = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", "$k='HKLM:\\SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Search'; New-Item $k -Force | Out-Null; Set-ItemProperty $k DisableBackoff 1; Install-WindowsFeature Search-Service | Out-Null; Set-Service WSearch -StartupType Automatic; Start-Service WSearch; (Get-Service WSearch).Status"]).output();
            println!("index switched on in {:.0?}: {}", t.elapsed(), r.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
        }
        let name = crate::index::named(&["Garden plan".into()], &d);
        if let Err(e) = s.index(&name) {
            println!("There is no index on this PC: {e}");
            return Ok(());
        }
        let (t, most) = (Instant::now(), if hand { 240 } else { 60 });
        let mut r = String::new();
        let mut plain = false;
        while t.elapsed().as_secs() < most {
            let one = Instant::now();
            if !plain && s.index(&crate::index::inside("silver radishes", &d, "").unwrap_or_default()).is_ok_and(|r| r.contains("Garden note.txt")) {
                println!("the index knew the words of a new text file after {:.1?}", t.elapsed());
                plain = true;
            }
            r = crate::files::search("golden parsnips", &d, "", s);
            if r.contains("Garden plan.docx") {
                println!("the index knew the new file after {:.1?}, and answered in {:.0?}", t.elapsed(), one.elapsed());
                return Ok(());
            }
            // A Windows for servers may have no reader for Word files. Then the text file shows that he asks the right way.
            if hand && plain && t.elapsed().as_secs() > 90 {
                println!("this index knows only the name of the Word file, not its words");
                return Ok(());
            }
            pause(1500);
        }
        // Whose fault it is: the file is not in there yet, or it is and the question is wrong.
        let count = s.index("SELECT TOP 200 System.ItemUrl FROM SystemIndex WHERE SCOPE='file:'").map_or_else(|e| e, |t| format!("{} files, such as {}", t.lines().count(), t.lines().take(3).collect::<Vec<_>>().join(", ")));
        Err(format!("The index did not find it: {r}\n  By its name: {:?}\n  In all: {count}", s.index(&name)))
    });
    let _ = std::fs::remove_dir_all(&d);
    r
}
fn recycle(s: &WinShell) -> Res<()> {
    let name = format!("ronin-recycle-{}.txt", std::process::id());
    let file = std::env::temp_dir().join(&name);
    std::fs::write(&file, "restore this").map_err(|_| "Cannot make a file.")?;
    s.trash(&file)?;
    ensure(!file.exists(), "File still present.")?;
    let result=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",
        "$bin=(New-Object -ComObject Shell.Application).Namespace(10);$file=$bin.Items()|Where-Object {$_.Name -eq $env:TEST_FILE -or $_.Name -eq [IO.Path]::GetFileNameWithoutExtension($env:TEST_FILE)}|Select-Object -First 1;if(!$file){exit 2};$file.InvokeVerb('undelete')"])
        .env("TEST_FILE",name).output().map_err(|_|"Cannot open the bin.")?;
    ensure(result.status.success(), "Not in the Recycle Bin.")?;
    for _ in 0..40 {
        if std::fs::read_to_string(&file).is_ok_and(|s| s == "restore this") {
            let _ = std::fs::remove_file(file);
            return Ok(());
        }
        pause(100)
    }
    Err("Could not restore the file.".into())
}
fn edge(d: &mut WinDesk) -> Res<()> {
    let path = std::env::temp_dir().join("ronin-proof.html");
    std::fs::write(
        &path,
        "<title>Probe page</title><button>Read this page</button><p style='margin-top:4000px'>Far below</p><a href='https://example.com/far'>A link that is far below</a>",
    )
    .map_err(|_| "Cannot make a page.")?;
    let exe = std::env::var("ProgramFiles(x86)").map_err(|_| "No Edge.")?
        + "\\Microsoft\\Edge\\Application\\msedge.exe";
    let _edge = launch(
        &exe,
        &[
            "--no-first-run",
            "--no-default-browser-check",
            "--force-renderer-accessibility",
            "--new-window",
            path.to_str().ok_or("Bad path.")?,
        ],
    )?;
    let h = find(d, "Probe page")?;
    pause(900);
    let l = look(d, h, "Edge")?;
    item(&l, |i| i.kind == "button" && i.name == "Read this page")?;
    let t = Instant::now();
    let p = d.page(h)?;
    println!("page {:.0?}: {p:?}", t.elapsed());
    ensure(p.url.starts_with("file:") && p.title == "Probe page" && p.text.contains("Far below") && p.links.iter().any(|l| l.0.contains("far below") && l.1 == "https://example.com/far"), "The whole page was not read.")?;
    // The keys behind "new tab", "next tab" and the others, told by the title of the window.
    let shows = |on: bool, what: &str| -> Res<()> {
        for _ in 0..40 {
            if win::title_of(h).contains("Probe page") == on {
                return Ok(());
            }
            pause(100)
        }
        Err(format!("{what}: the window is called \"{}\".", win::title_of(h)))
    };
    let mut press = |said: &str| -> Res<()> {
        let (keys, _) = crate::everyday::browser_key(said).ok_or(said)?;
        d.keys(h, keys).map_err(|e| format!("{said}: {e}"))
    };
    press("new tab")?;
    shows(false, "new tab")?;
    press("next tab")?;
    shows(true, "next tab")?;
    press("previous tab")?;
    shows(false, "previous tab")?;
    press("go to the next tab")?;
    shows(true, "next tab again")?;
    for said in ["zoom in", "zoom out", "reset zoom", "refresh"] {
        press(said)?;
    }
    shows(true, "refresh")?;
    tabs(d, h, &exe, &path)?;
    d.close(h)?;
    let _ = std::fs::remove_file(path);
    Ok(())
}
/// The tabs of a real browser through the tool itself, and pages that open behind the window in front.
fn tabs(d: &mut WinDesk, h: u64, exe: &str, page: &std::path::Path) -> Res<()> {
    use crate::{tabs, text::Args, tools};
    use serde_json::json;
    let make: tools::Maker = std::sync::Arc::new(|s| Ok(Box::new(WinDesk::new(s.clone()))));
    let mut hands = tools::Hands::new(Default::default(), std::sync::Arc::new(WinShell::new()), std::sync::Arc::new(crate::cli::Lines { yes: true }), Default::default(), make);
    let mut tab = |a: serde_json::Value| {
        let t = Instant::now();
        let r = tools::call(&mut hands, "tabs", &Args(a));
        println!("tabs {:.0?}: {}", t.elapsed(), r.replace('\n', " | "));
        r
    };
    let first = tab(json!({"action": "list"}));
    ensure(first.contains("Probe page, in front"), "The page's tab is not in the list.")?;
    let other = first.lines().find(|l| l.starts_with(|c: char| c.is_ascii_digit()) && !l.contains("Probe page")).and_then(|l| l.split('.').next()).ok_or("The empty tab is not in the list.")?.to_string();
    ensure(tab(json!({"action": "go", "which": other})).starts_with("Now in front"), "It did not go to the other tab.")?;
    pause(300);
    ensure(!win::title_of(h).contains("Probe page"), "The other tab is not in front.")?;
    tab(json!({"action": "go", "which": "the probe tab"}));
    pause(300);
    ensure(win::title_of(h).contains("Probe page"), "The page is not in front again.")?;
    let front = |d: &mut WinDesk| d.windows().ok().and_then(|l| l.into_iter().find(|w| w.front)).map_or(0, |w| w.id);
    let fixture = own("--fixture")?;
    let f = find(d, "Probe controls")?;
    let make: tools::Maker = std::sync::Arc::new(|s| Ok(Box::new(WinDesk::new(s.clone()))));
    let mut hands = tools::Hands::new(Default::default(), std::sync::Arc::new(WinShell::new()), std::sync::Arc::new(crate::cli::Lines { yes: true }), Default::default(), make);
    for (n, before) in [(1, h), (2, f)] {
        d.front(before)?;
        pause(300);
        let p = page.with_file_name(format!("ronin-behind-{n}.html"));
        std::fs::write(&p, format!("<title>Behind {n}</title>Later")).map_err(|_| "Cannot make a page.")?;
        let t = Instant::now();
        let r = tabs::behind(&mut hands, &|| launch(exe, &[p.to_str().unwrap_or_default()]).map(std::mem::forget))?;
        println!("behind {n} {:.1?}: {r}", t.elapsed());
        let there = d.tabs(h)?;
        ensure(front(d) == before && there.iter().any(|t| t.name.contains(&format!("Behind {n}"))), &format!("In front is another window, or the page is missing: {there:?}"))?;
        ensure(n == 2 || win::title_of(h).contains("Probe page"), &format!("The page came to the front: {}", win::title_of(h)))?;
        let _ = std::fs::remove_file(p);
    }
    drop(fixture);
    d.front(h)?;
    let r = tools::call(&mut hands, "tabs", &Args(json!({"action": "close", "which": "behind", "all": true})));
    println!("tabs: {}", r.replace('\n', " | "));
    ensure(r.starts_with("Closed: Behind 2, Behind 1.") && !d.tabs(h)?.iter().any(|t| t.name.contains("Behind")), "The tabs were not closed.")?;
    tools::call(&mut hands, "tabs", &Args(json!({"action": "go", "which": "probe"})));
    ensure(win::title_of(h).contains("Probe page") || { pause(500); win::title_of(h).contains("Probe page") }, "The page is gone.")
}
fn shortcut() -> Res<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _key = win::hotkey("ctrl+alt+f8", move |k| {
        let _ = tx.send(k);
    })?;
    ensure(
        win::hotkey("ctrl+alt+f8", |_| {}).is_err(),
        "Duplicate shortcut accepted.",
    )?;
    let _host = own("--fixture")?;
    let mut d = WinDesk::new(Default::default());
    let h = find(&mut d, "Probe controls")?;
    d.keys(h, "ctrl+alt+f8")?;
    let k = rx.recv_timeout(Duration::from_secs(2)).map_err(|_| "Shortcut never fired.")?;
    ensure(k == win::Key::Tap, &format!("A short press was {k:?}."))
}
pub fn run() -> Res<()> {
    let mut d = WinDesk::new(Default::default());
    let s = WinShell::new();
    let mut failed = 0;
    let mut test = |label: &str, f: &mut dyn FnMut() -> Res<()>| {
        let start = Instant::now();
        let r = f();
        if r.is_err() {
            failed += 1
        }
        println!(
            "{label}  {:.2?}  {}",
            start.elapsed(),
            r.err().unwrap_or("ok".into())
        );
    };
    test("Notepad", &mut || pad(&mut d));
    test("Keys and clicks behind another window and minimised", &mut || behind(&mut d));
    test("a command in a terminal", &mut || terminal(&mut d));
    test("Notepad opened by name", &mut || opened(&mut d));
    test("typing stopped", &mut || stopped(&mut d));
    test("Calculator", &mut || calculator(&mut d));
    for name in [
        "checkbox",
        "combo",
        "scroll",
        "password and picture",
        "menu",
        "dialog",
        "hung window",
    ] {
        test(name, &mut || controls(&mut d, name))
    }
    test("wheel", &mut || controls(&mut d, "wheel"));
    test("numbers, rings and his pointer", &mut || controls(&mut d, "numbers, rings and his pointer"));
    test("words that are only painted", &mut || read_painted(&mut d));
    test("to words in a list", &mut || controls(&mut d, "to words in a list"));
    test("to words in a long text", &mut || {
        let f = std::env::temp_dir().join(format!("ronin-long-{}.txt", std::process::id()));
        std::fs::write(&f, (0..900).map(|i| if i == 700 { "Here are the golden carrots.\r\n".into() } else { format!("line {i}\r\n") }).collect::<String>()).map_err(|_| "Cannot write the text.")?;
        let _app = launch("notepad.exe", &[f.to_str().ok_or("Bad name.")?])?;
        let id = find(&mut d, "ronin-long")?;
        pause(600);
        let r = d.reveal(id, "golden carrots");
        let _ = d.close(id);
        pause(200);
        let _ = std::fs::remove_file(f);
        ensure(r?.contains("golden carrots"), "Another place was shown.")
    });
    test("windows put in place", &mut || places(&mut d));
    test("desktops", &mut || {
        // There and back: a new desktop is empty, on the old one the window is there again.
        let _app = launch("notepad.exe", &[])?;
        let id = find(&mut d, "Notepad")?;
        d.system("win+ctrl+d")?;
        pause(900);
        let gone = !d.windows()?.iter().any(|w| w.id == id);
        d.system("win+ctrl+f4")?;
        pause(900);
        let back = d.windows()?.iter().any(|w| w.id == id);
        let _ = d.close(id);
        ensure(gone && back, &format!("New desktop empty: {gone}, back again: {back}."))
    });
    println!("brightness  {:?}", s.light());
    test("the index of Windows", &mut || indexed(&s));
    test("recycle and restore", &mut || recycle(&s));
    test("clipboard", &mut || {
        s.set_clipboard("Ronin 🍃")?;
        ensure(s.clipboard()? == "Ronin 🍃", "Wrong text.")
    });
    test("Credential Manager", &mut || {
        let name = format!("probe-{}", std::process::id());
        let v = "temporary test value";
        s.set_key(&name, Some(v))?;
        let ok = s.key(&name).as_deref() == Some(v);
        s.set_key(&name, None)?;
        ensure(ok && s.key(&name).is_none(), "Key round trip failed.")
    });
    test("hotkey", &mut shortcut);
    test("a note with buttons", &mut || {
        win::note::show("Tea is ready", "3 minutes are over", &["5 more minutes", "Done"], true, |_| {})?;
        let start = Instant::now();
        while !win::note::held()?.iter().any(|n| n.contains("Tea is ready") && n.contains("5 more minutes")) {
            ensure(start.elapsed().as_secs() < 5, &format!("Windows doesn't hold the note: {:?}", win::note::held()?))?;
            pause(50)
        }
        println!("the note was there after {:.0?}", start.elapsed());
        win::note::clear();
        Ok(())
    });
    test("Outlook's calendar and contacts", &mut crate::outlook::proof);
    test("a long sign-in in the Credential Manager", &mut || crate::links::proof(&WinShell::new()));
    test("connected services", &mut services);
    test("files opened lately", &mut || {
        use windows::{core::HSTRING, Win32::UI::Shell::{SHAddToRecentDocs, SHARD_PATHW}};
        let f = crate::paths::known("Documents").join(format!("Miete über {}.txt", std::process::id()));
        std::fs::write(&f, "x").map_err(|_| "Cannot write the file.")?;
        let name = HSTRING::from(f.as_os_str());
        unsafe { SHAddToRecentDocs(SHARD_PATHW.0 as _, Some(name.as_ptr().cast())) };
        let (start, shell) = (Instant::now(), WinShell::new());
        let found = loop {
            let l = crate::desk::Shell::recent(&shell);
            if l.iter().any(|x| crate::paths::key(&x.0) == crate::paths::key(&f) && (crate::pc::unix() - x.1).abs() < 120) {
                break Ok(println!("{} files, the new one among them after {:.0?}", l.len(), start.elapsed()));
            }
            if start.elapsed().as_secs() > 10 {
                break Err(format!("The file is not among those opened lately: {l:?}"));
            }
            pause(100)
        };
        let _ = std::fs::remove_file(f);
        found
    });
    test("programs from winget", &mut || {
        let run = |c: &str| crate::programs::clean(&crate::commands::run(c, &crate::paths::home(), 90, &Default::default(), &|_| {}));
        let t = run(&crate::programs::command("show", "VideoLAN.VLC"));
        if t.contains("not recognized") {
            println!("winget is not on this PC, so it is left out.");
            return Ok(());
        }
        let c = crate::programs::card(&t).ok_or(format!("Nothing to show of the program: {t}"))?;
        println!("{c}");
        ensure(c.contains("VLC") && c.contains("Publisher: VideoLAN"), "Its maker is missing.")
    });
    test("Edge", &mut || edge(&mut d));
    test("panel demo", &mut || panel(&mut d));
    test("updates", &mut updates);
    test("hearing", &mut hears);
    test("his voice", &mut speaks);
    test("talking to the panel", &mut || talks(&mut d));
    test("videos", &mut films);
    test("recording the screen", &mut records);
    ensure(failed == 0, &format!("{failed} checks failed."))
}

/// Every place a window can be put, checked against what Windows says of it afterwards.
fn places(d: &mut WinDesk) -> Res<()> {
    use windows::Win32::Graphics::Gdi::*;
    let _app = launch("notepad.exe", &[])?;
    let id = find(d, "Notepad")?;
    let h = HWND(id as _);
    let f = win::place::free(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })?;
    let (mx, my) = ((f.left + f.right) / 2, (f.top + f.bottom) / 2);
    let r = (|| {
        for (spot, want) in [
            (Spot::Left, RECT { right: mx, ..f }), (Spot::Right, RECT { left: mx, ..f }), (Spot::Top, RECT { bottom: my, ..f }), (Spot::Bottom, RECT { top: my, ..f }),
            // The same from a window that fills the screen and from one in the taskbar.
            (Spot::Whole, f), (Spot::Left, RECT { right: mx, ..f }), (Spot::Hidden, f), (Spot::Right, RECT { left: mx, ..f }),
        ] {
            let start = Instant::now();
            d.place(id, spot).map_err(|e| format!("{spot:?}: {e}"))?;
            let r = win::place::seen(h)?;
            println!("  {spot:?}  {:.0?}  {r:?}", start.elapsed());
            match spot {
                Spot::Whole => ensure(unsafe { IsZoomed(h).as_bool() }, "Not maximised.")?,
                Spot::Hidden => ensure(unsafe { IsIconic(h).as_bool() }, "Not minimised.")?,
                _ => ensure([r.left - want.left, r.top - want.top, r.right - want.right, r.bottom - want.bottom].iter().all(|x| x.abs() <= 3), &format!("{spot:?} is at {r:?}, not at {want:?}."))?,
            }
        }
        d.place(id, Spot::Whole)?;
        d.place(id, Spot::Before)?;
        ensure(unsafe { !IsZoomed(h).as_bool() }, "Not restored.")?;
        // The runner has one screen: that must be said, not claimed done.
        if unsafe { GetSystemMetrics(SM_CMONITORS) } == 1 {
            ensure(d.place(id, Spot::Other).is_err(), "Moved to a screen that isn't there.")?;
        }
        Ok(())
    })();
    let _ = d.close(id);
    r
}

/// The voice of Windows says this into a file, with a little silence around it.
fn spoken(text: &str) -> Res<Vec<i16>> {
    spoken_by("", text)
}
fn spoken_by(who: &str, text: &str) -> Res<Vec<i16>> {
    let who = if who.is_empty() { String::new() } else { format!("$s.SelectVoiceByHints('{who}');") };
    let f = std::env::temp_dir().join(format!("ronin-voice-{}.wav", std::process::id()));
    let s = format!("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; {who} $s.SetOutputToWaveFile('{}',(New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000,'Sixteen','Mono'))); $s.Speak('{}'); $s.Dispose()", f.display(), text.replace('\'', "''"));
    let o = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &s]).output().map_err(|e| e.to_string())?;
    let b = std::fs::read(&f).map_err(|_| format!("Windows said nothing: {}", String::from_utf8_lossy(&o.stderr)))?;
    let _ = std::fs::remove_file(f);
    let quiet = |s: f32| vec![0i16; (s * crate::ear::RATE as f32) as usize];
    Ok([quiet(0.5), crate::ear::unwav(&b)?, quiet(2.5)].concat())
}
/// His own voice, the one of Windows, and whether he knows one speaker from another.
fn speaks() -> Res<()> {
    use crate::{config::Config, owner, voice::Pack, win::{sherpa, voice}};
    if !(Pack::Ronin.here() && Pack::Owner.here()) && std::env::var("GITHUB_ACTIONS").is_err() {
        println!("His voice is not on this PC, so it is left out.");
        return Ok(());
    }
    let stop = Default::default();
    let mut c = Config { voice_from: "windows".into(), ..Default::default() };
    let l = voice::voices();
    println!("voices of Windows: {}", l.iter().map(|v| &v.1[..]).collect::<Vec<_>>().join(", "));
    for (id, _) in &l {
        c.windows_voice = id.clone();
        let s = voice::make("This is how I sound now.", &c, &stop).ok_or("The voice of Windows said nothing.")?;
        println!("  {:.1} s of sound at {} a second", s.samples.len() as f32 / s.rate as f32, s.rate);
        ensure(s.samples.len() as f32 / s.rate as f32 > 0.8, "That was too short.")?;
    }
    for p in [Pack::Ronin, Pack::Owner] {
        let (t, size) = (Instant::now(), p.size());
        p.get(&stop, &mut |_| {})?;
        println!("{p:?}, {size}, was here after {:.1?}", t.elapsed());
    }
    crate::ear::get(&Default::default(), &mut |_| {})?;
    let say = "The report is ready, and your train leaves at nine.";
    c = Config::default();
    for (id, name) in crate::voice::VOICES {
        c.voice = id;
        let t = Instant::now();
        let s = voice::make(say, &c, &stop).ok_or("He said nothing.")?;
        ensure(s.rate == 24000 || s.rate == 44100, &format!("A strange rate: {}", s.rate))?;
        let took = t.elapsed();
        std::fs::write(format!("panel-voice-{id}.wav.png"), s.wav()).map_err(|e| e.to_string())?;
        let sound: Vec<i16> = crate::voice::fit(&s.samples, s.rate, crate::ear::RATE as u32).iter().map(|v| (v * 32767.0) as i16).chain(vec![0; crate::ear::RATE]).collect();
        let heard = crate::ear::hear(&sound, &[], &Default::default())?;
        println!("{name}: {:.1} s of sound in {took:.1?}, heard as: {heard}", s.samples.len() as f32 / s.rate as f32);
        ensure(crate::text::has(&heard, "report is ready.*train"), "His words can't be understood.")?;
    }
    crate::ear::end();
    // Somebody reads the text out loud. After that he knows this voice from another one.
    let (tx, rx) = std::sync::mpsc::channel();
    for b in spoken_by("Male", owner::READ)?.chunks(800) {
        let _ = tx.send(b.to_vec());
    }
    drop(tx);
    let sound = owner::listen(&rx, &stop, &mut |_| {})?;
    let t = Instant::now();
    let mine = owner::learn(&sound, |x| sherpa::of(x, &stop))?;
    println!("learned a voice from {:.1} s in {:.1?}", sound.len() as f32 / crate::ear::RATE as f32, t.elapsed());
    for (who, yes) in [("Male", true), ("Female", false)] {
        for text in ["What is the weather in London tomorrow?", "Close this window and open my mail.", "Stop the music please."] {
            let t = Instant::now();
            let r = owner::same(&mine, &owner::voiced(&spoken_by(who, text)?), |x| sherpa::of(x, &stop)).ok_or("There was nothing to compare.")?;
            println!("{who}: {:.2} in {:.0?}: {text}", r.1, t.elapsed());
            ensure(r.0 == yes, "He took one voice for the other.")?;
        }
    }
    sherpa::end();
    // The line itself: this machine may have no loudspeaker, and he must not wait for one that isn't there.
    voice::say("One.", &c);
    voice::say("Two.", &c);
    let t = Instant::now();
    let mut loud = 0.0f32;
    while voice::busy() && t.elapsed().as_secs() < 30 {
        loud = loud.max(voice::level());
        pause(30);
    }
    println!("two sentences were over after {:.1?}, loudest {loud:.2}, he said: {:?}", t.elapsed(), voice::now());
    ensure(!voice::busy(), "He never ended.")?;
    voice::say("This is cut off before it is over, whatever comes after it.", &c);
    voice::hush();
    ensure(!voice::busy() && !voice::sounds(), "He didn't fall silent.")
}
/// A copy of this program is replaced while it runs, and the old one goes as soon as it has ended.
fn updates() -> Res<()> {
    use crate::update;
    let new = update::look(&Default::default())?;
    println!("Newer than {} on GitHub: {:?}", update::MINE, new.map(|n| n.version));
    let bad = |e: std::io::Error| e.to_string();
    let dir = std::env::temp_dir().join(format!("ronin-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(bad)?;
    let exe = dir.join("ronin.exe");
    let (fresh, old) = (update::beside(&exe, ".new"), update::beside(&exe, ".old"));
    std::fs::copy(std::env::current_exe().map_err(bad)?, &exe).map_err(bad)?;
    std::fs::write(&fresh, "the new one").map_err(bad)?;
    let mut run = std::process::Command::new(&exe).arg("--fixture").spawn().map_err(bad)?;
    pause(1000);
    let went = (|| {
        ensure(run.try_wait().map_err(bad)?.is_none(), "The copy didn't stay open.")?;
        update::swap(&exe, &fresh)?;
        ensure(std::fs::read(&exe).map_err(bad)? == b"the new one" && old.exists() && !fresh.exists(), "The new one isn't in the old one's place.")?;
        ensure(run.try_wait().map_err(bad)?.is_none(), "The running one ended when it was replaced.")?;
        let (at, pid) = (Instant::now(), run.id());
        std::thread::scope(|s| {
            let w = s.spawn(|| update::after(&exe, pid));
            pause(1000);
            let waited = !w.is_finished() && old.exists();
            let _ = run.kill();
            let _ = w.join();
            ensure(waited, "It didn't wait for the old one.")
        })?;
        println!("Replaced while running; the old one was gone after {} ms", at.elapsed().as_millis());
        ensure(!old.exists(), "The old one is still there.")
    })();
    let _ = run.kill();
    let _ = run.wait();
    let _ = std::fs::remove_dir_all(&dir);
    went
}
fn hears() -> Res<()> {
    use crate::ear;
    if !ear::here() && std::env::var("GITHUB_ACTIONS").is_err() {
        println!("His hearing is not on this PC, so it is left out.");
        return Ok(());
    }
    // First as on a PC with little memory, then with the good one, which takes the place of the small one.
    let github = std::env::var("GITHUB_ACTIONS").is_ok();
    for weak in [true, false] {
        if weak && !github {
            continue;
        }
        ear::AS.store(if !github { 0 } else if weak { 1 } else { 2 }, std::sync::atomic::Ordering::SeqCst);
        let (t, size) = (Instant::now(), ear::size());
        let mut last = String::new();
        ear::get(&Default::default(), &mut |t| last = t)?;
        println!("{} ({size}) was here and ready after {:.1?}, last step: {last}", ear::name(), t.elapsed());
        ensure(!github || ear::best() != weak, "That is not the one this PC should have.")?;
        let names = ["Zerodha".to_string(), "Design sync".into()];
        for (say, want) in [("Open the settings and scroll down.", "open the settings and scroll down"), ("What is the weather in London tomorrow?", "what is the weather in london tomorrow"), ("Click on design sync.", "design sync"), ("Close this window.", "close this window")] {
            let sound = spoken(say)?;
            let t = Instant::now();
            let got = ear::hear(&sound, &names, &Default::default())?;
            println!("heard in {:.0?} of {:.1} s: {got}", t.elapsed(), sound.len() as f32 / ear::RATE as f32);
            ensure(got.to_lowercase().contains(want), &format!("He heard \"{got}\" for \"{say}\"."))?;
        }
        ensure(ear::hear(&vec![0; ear::RATE * 2], &names, &Default::default())?.is_empty(), "He heard words in silence.")?;
        // A room with a hiss and nobody in it, and half a word.
        let mut n = 1u32;
        let hiss: Vec<i16> = (0..ear::RATE * 3).map(|_| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (n >> 24) as i16 - 128 }).collect();
        ensure(ear::hear(&hiss, &names, &Default::default())?.is_empty(), "He heard words in a hiss.")?;
        ear::hear(&spoken("Stop.")?[..ear::RATE * 6 / 10], &names, &Default::default())?;
    }
    if ear::best() {
        // Longer than it takes in one go.
        let one = spoken("The report is ready, and your train leaves at nine.")?;
        let long = one.repeat(8);
        let t = Instant::now();
        let got = ear::hear(&long, &[], &Default::default())?;
        println!("{:.0} s in one go, heard in {:.1?}", long.len() as f32 / ear::RATE as f32, t.elapsed());
        ensure(got.to_lowercase().matches("report").count() == 8 && got.to_lowercase().matches("train").count() == 8, &format!("Of eight sentences he heard: {got}"))?;
    }
    // The microphone itself. A server has none, and must say so in plain words.
    let ((tx, rx), (why, reason)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let mic = win::mic::Mic::open(tx, move |e| {
        let _ = why.send(e);
    })?;
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(b) => println!("the microphone gives {} samples at a time", b.len()),
        Err(_) => println!("the microphone: {}", reason.try_recv().unwrap_or("nothing, and no reason".into())),
    }
    drop(mic);
    ear::end();
    Ok(())
}
fn worker() -> crate::tools::Hands {
    let make: crate::tools::Maker = std::sync::Arc::new(|s| Ok(Box::new(WinDesk::new(s.clone()))));
    let mut h = crate::tools::Hands::new(Default::default(), std::sync::Arc::new(WinShell::new()), std::sync::Arc::new(crate::cli::Lines { yes: true }), Default::default(), make);
    h.eyes = true;
    h
}
/// The colours in the middle of a film, as many times as asked, and in the upper part.
fn colours(p: &std::path::Path, count: usize, high: f32) -> Res<Vec<[u8; 3]>> {
    let f = win::media::open(p, Some(crate::film::View { from: 0., to: f64::INFINITY, count, many: false }), &Default::default())?;
    Ok(f.pictures.iter().map(|p| {
        let i = ((p.size.1 as f32 * high) as usize * p.size.0 as usize + p.size.0 as usize / 2) * 4;
        [p.pixels[i + 2], p.pixels[i + 1], p.pixels[i]]
    }).collect())
}
fn near(got: &[[u8; 3]], want: &[[u8; 3]]) -> Res<()> {
    ensure(got.len() == want.len() && got.iter().zip(want).all(|(a, b)| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) < 14)), &format!("The colours are {got:?} and not {want:?}."))
}
/// Real films are looked at, cut and put together, and the finished files are measured.
fn films() -> Res<()> {
    use serde_json::json;
    let src = std::path::Path::new("bench/film");
    if !src.exists() {
        println!("the films are not here");
        return Ok(());
    }
    let dir = crate::paths::known("Documents").join(format!("Ronin films {}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let at = |n: &str| dir.join(n).to_string_lossy().into_owned();
    for n in ["scenes.mp4", "phone.mp4", "um.mp4"] {
        std::fs::copy(src.join(n), at(n)).map_err(|e| e.to_string())?;
    }
    let mut h = worker();
    let mut bad = vec![];
    let mut run = |tool: &str, name: &str, a: serde_json::Value, wants: &[&str]| -> String {
        let t = Instant::now();
        let r = crate::tools::call(&mut h, tool, &crate::text::Args(a));
        println!("{tool} {name}, {:.1?}: {}", t.elapsed(), r.replace('\n', " | "));
        if let Some(p) = h.picture.take() {
            let _ = std::fs::write(format!("panel-film-{name}.png"), p);
        }
        wants.iter().filter(|w| !r.contains(**w)).for_each(|w| bad.push(format!("{name}: \"{w}\" is missing")));
        r
    };
    run("watch_video", "scenes", json!({"paths": at("scenes.mp4")}), &["12.0 s, 640 x 360, 15 pictures a second", "The picture cuts at: 3.0, 6.0, 9.0", "sound about"]);
    run("watch_video", "phone", json!({"paths": at("phone.mp4")}), &["360 x 640", "no sound"]);
    // The green part out, the yellow one first.
    let red = [json!({"file": at("scenes.mp4"), "from": 9, "to": 12}), json!({"file": at("scenes.mp4"), "from": 0, "to": 3}), json!({"file": at("scenes.mp4"), "from": 6, "to": 9})];
    run("edit_video", "order", json!({"save": at("order.mp4"), "clips": red}), &["Made in ", "9.0 s, 640 x 360", "The picture cuts at: 3.0, 6.0"]);
    // Upright, melting, with a title, music, and one part three times as fast.
    run("edit_video", "trip", json!({"save": at("trip.mp4"), "clips": [{"file": at("phone.mp4")}, {"file": at("scenes.mp4"), "to": 6}, {"file": at("scenes.mp4"), "from": 6, "to": 9, "speed": 3}], "shape": "9:16", "dissolve": 0.4, "fade": true, "music": at("um.mp4"), "texts": [{"text": "Our Trip to the red mountains", "from": 0, "to": 3, "big": true}, {"text": "The end", "from": 5, "to": 9}]}), &["Made in ", "360 x 640", "The music um.mp4 runs from the first second to the last"]);
    run("edit_video", "again", json!({"save": at("again.mp4"), "clips": [{"file": at("trip.mp4")}], "shape": "1:1"}), &["Nothing was done: trip.mp4 has captions or titles in its picture already", "\"dissolve\":0.4"]);
    let quiet = run("edit_video", "quiet", json!({"save": at("quiet.mp4"), "clips": [{"file": at("um.mp4")}], "tidy": "pauses", "even_sound": true}), &["Made in ", "Tidied: "]);
    if crate::ear::here() {
        run("edit_video", "speech", json!({"save": at("speech.mp4"), "clips": [{"file": at("um.mp4")}], "tidy": "speech", "captions": true}), &["Made in ", "captions are on the picture", "Monday"]);
        let srt = std::fs::read_to_string(at("speech.srt")).unwrap_or_default();
        println!("the .srt: {}", srt.replace('\n', " | "));
        if !srt.contains("Monday") || srt.contains("um,") {
            bad.push("the .srt is wrong".into())
        }
    }
    println!("the quiet one: {}", crate::text::first(&quiet, 80));
    let p = |n: &str| dir.join(n);
    // In the file itself they are these, says ffmpeg.
    let seen = colours(&p("scenes.mp4"), 4, 0.5).and_then(|c| near(&c, &[[250, 0, 0], [0, 127, 0], [0, 0, 253], [252, 254, 1]]))
        .and_then(|_| near(&colours(&p("order.mp4"), 3, 0.5)?, &[[252, 254, 1], [250, 0, 0], [0, 0, 253]]))
        .and_then(|_| near(&colours(&p("phone.mp4"), 1, 0.1)?, &[[255, 255, 255]]))
        .and_then(|_| near(&colours(&p("phone.mp4"), 1, 0.9)?, &[[128, 128, 128]]));
    if let Err(e) = seen {
        bad.push(e)
    }
    // Kept with the pictures, to be measured by others too.
    for n in ["order", "speech"] {
        let _ = std::fs::copy(at(&format!("{n}.mp4")), format!("panel-film-{n}.mp4.png"));
    }
    let _ = std::fs::remove_dir_all(dir);
    ensure(bad.is_empty(), &bad.join("; "))
}
/// Two seconds of this screen, and then the film is opened again.
fn records() -> Res<()> {
    let mut h = worker();
    let mut say = |t: &str| {
        let r = crate::quick::act(&mut h, t).unwrap_or("not a quick one".into());
        println!("{t}: {r}");
        r
    };
    let first = say("record my screen");
    pause(2500);
    let again = say("start recording");
    let end = say("stop the recording");
    let p = crate::recorder::noted(&end);
    let p = std::path::Path::new(p.rsplit("The file: ").next().unwrap_or(""));
    ensure(first.starts_with("Recording the whole screen, without sound") && again.starts_with("I'm already") && end.starts_with("Stopped. "), "It was not recorded.")?;
    let f = win::media::open(p, Some(crate::film::View { from: 0., to: 99., count: 8, many: false }), &Default::default())?;
    println!("recorded: {:.1} s, {:?}, {:.0} pictures a second, {} bytes", f.seconds, f.size, f.rate, std::fs::metadata(p).map_or(0, |m| m.len()));
    std::fs::write("panel-film-record.png", win::media::sheet(&f.pictures)?).map_err(|e| e.to_string())?;
    ensure((2.0..4.5).contains(&f.seconds), "It is not as long as it took.")?;
    ensure(f.pictures.iter().all(|p| p.pixels.iter().any(|v| *v > 60 && *v < 255)), "It is black.")?;
    std::fs::remove_file(p).map_err(|e| e.to_string())
}
/// A request by voice: first with the microphone left on, then for as long as the keys are held.
fn talks(d: &mut WinDesk) -> Res<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if !crate::ear::here() {
        return Ok(());
    }
    let f = std::env::temp_dir().join(format!("ronin-mic-{}.wav", std::process::id()));
    std::fs::write(&f, crate::ear::wav(&spoken("Look into the red folder.")?)).map_err(|e| e.to_string())?;
    std::env::set_var("RONIN_MIC", &f);
    let r = shown(d).and_then(|(_app, id)| {
        ask(d, id, "keep listening")?;
        for held in [false, true] {
            let keys = |up: bool| {
                for k in [VK_CONTROL, VK_MENU, VK_SPACE] {
                    unsafe { keybd_event(k.0 as _, 0, if up { KEYEVENTF_KEYUP } else { Default::default() }, 0) }
                }
            };
            let t = Instant::now();
            if held {
                keys(false);
                pause(4500);
                keys(true);
            }
            while !part(id, DETAIL)?.to_lowercase().contains("red folder") {
                ensure(t.elapsed().as_secs() < 15, &format!("What was said never arrived (key held: {held}). The panel shows: {}", d.look(id)?.items.iter().map(|i| &i.name[..]).collect::<Vec<_>>().join(" | ")))?;
                pause(50)
            }
            println!("a spoken request arrived after {:.1?} (key held: {held})", t.elapsed());
            snap(if held { "panel-held.png" } else { "panel-talk.png" })?;
            pause(700);
            tap(d, id, "No")?;
            pause(3000);
            ensure(part(id, ANSWER)?.trim() == "No", "The question stayed open.")?;
        }
        Ok(())
    });
    std::env::remove_var("RONIN_MIC");
    let _ = std::fs::remove_file(f);
    r
}
/// What a part of the card says. Nothing when it doesn't show.
fn part(id: u64, n: i32) -> Res<String> {
    let mut buffer = [0u16; 4096];
    let mut len = 0;
    unsafe {
        let Ok(h) = GetDlgItem(Some(HWND(id as _)), n) else { return Ok(String::new()) };
        if !IsWindowVisible(h).as_bool() {
            return Ok(String::new());
        }
        if SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(buffer.len()), LPARAM(buffer.as_mut_ptr() as _), SMTO_ABORTIFHUNG, 500, Some(&mut len)).0 == 0 {
            return Err("Cannot read the card.".into());
        }
    }
    Ok(String::from_utf16_lossy(&buffer[..len.min(buffer.len())]))
}
// The numbers of its parts, as in src/panel/mod.rs.
const ANSWER: i32 = 18;
const TITLE: i32 = 23;
const DETAIL: i32 = 24;
fn wait(id: u64, n: i32, has: &str) -> Res<()> {
    let start = Instant::now();
    loop {
        let t = part(id, n)?;
        if t.contains(has) {
            return Ok(());
        }
        ensure(start.elapsed().as_secs() < 4, &format!("The card never showed \"{has}\" but \"{t}\"."))?;
        pause(20)
    }
}
fn shows(h: u64) -> bool {
    unsafe { IsWindowVisible(HWND(h as _)) }.as_bool()
}
fn tell(id: u64, m: u32, l: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(id as _)), m, WPARAM(0), LPARAM(l as _));
    }
}
fn save(d: &mut WinDesk, id: u64, name: &str) -> Res<()> {
    std::fs::write(format!("panel-{name}.png"), d.picture(id, 1400)?).map_err(|_| "Cannot save the picture.".into())
}
fn field(i: &Item) -> bool {
    i.kind == "field" && !i.password && i.writes
}
/// Presses what has this name.
fn tap(d: &mut WinDesk, w: u64, name: &str) -> Res<()> {
    let start = Instant::now();
    loop {
        let l = d.look(w)?;
        if let Some(i) = l.items.iter().find(|i| i.name == name && i.works && i.enabled) {
            return d.press(w, i.id, Press::Once).map(|_| pause(200));
        }
        ensure(start.elapsed().as_secs() < 3, &format!("\"{name}\" is not there, only: {}", l.items.iter().map(|i| &i.name[..]).collect::<Vec<_>>().join(" | ")))?;
        pause(100)
    }
}
/// Writes to him on the card and presses Enter, as you do.
fn ask(d: &mut WinDesk, id: u64, text: &str) -> Res<()> {
    let l = d.look(id)?;
    d.write(id, item(&l, field).map_err(|_| "The card has no field to type into.")?, text, true)?;
    d.keys(id, "enter")
}
/// Its demo, with the card open and its window, as a click on the icon does it.
fn shown(d: &mut WinDesk) -> Res<(Program, u64)> {
    let app = own("--panel-demo")?;
    let start = Instant::now();
    let find = |class: windows::core::PCWSTR| unsafe {
        FindWindowW(class, None).ok().filter(|h| {
            let mut pid = 0;
            GetWindowThreadProcessId(*h, Some(&mut pid));
            pid == app.0.id()
        })
    };
    let icon = loop {
        if let Some(h) = find(w!("RoninIcon")).filter(|h| shows(h.0 as _)) {
            break h.0 as u64;
        }
        ensure(start.elapsed().as_secs() < 6, "His icon never showed.")?;
        pause(60)
    };
    let id = find(w!("RoninPanel")).ok_or("He has no card.")?.0 as u64;
    pause(400);
    ensure(!shows(id), "The card is open although nobody asked for it.")?;
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(HWND(icon as _), &mut r);
    }
    d.press_at(icon, (r.left + r.right) / 2, (r.top + r.bottom) / 2, Press::Once)?;
    let start = Instant::now();
    while !shows(id) {
        ensure(start.elapsed().as_secs() < 3, "A click on the icon did not open the card.")?;
        pause(30)
    }
    pause(400);
    Ok((app, id))
}
/// Opens the menu at his icon and picks this line.
fn menu(d: &mut WinDesk, id: u64, line: &str) -> Res<()> {
    tell(id, WM_APP + 2, WM_CONTEXTMENU);
    let m = popup(d, id)?;
    tap(d, m, line)
}
fn settings(d: &mut WinDesk, id: u64) -> Res<u64> {
    menu(d, id, "Settings…")?;
    let w = find(d, "Ronin Settings")?;
    pause(300);
    Ok(w)
}
/// Clicks a page in the list at the left.
fn page(d: &mut WinDesk, w: u64, name: &str) -> Res<()> {
    let l = d.look(w)?;
    let at = l.items.iter().filter(|i| i.name == name).min_by_key(|i| i.at.0).ok_or(format!("The settings lack the page {name}."))?.at;
    d.press_at(w, at.0 + at.2 / 2, at.1 + at.3 / 2, Press::Once)?;
    pause(300);
    Ok(())
}
/// All that stands on a window, as one text.
fn all(d: &mut WinDesk, w: u64) -> Res<String> {
    Ok(d.look(w)?.items.iter().map(|i| format!("{} {}", i.name, i.value)).collect::<Vec<_>>().join(" "))
}
/// The connections against pretend services, with a sign-in, a program and all that can go wrong.
fn services() -> Res<()> {
    let f = std::path::Path::new("bench/links.py");
    if !f.exists() {
        println!("the pretend services are not here");
        return Ok(());
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let o = std::process::Command::new("python").arg(f).arg(me).output().map_err(|e| format!("No Python here: {e}"))?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    t.lines().filter(|l| !l.starts_with("ok ")).for_each(|l| println!("services: {l}"));
    ensure(o.status.success(), &format!("Some failed. {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")))
}
/// Light or dark, on a machine that is only there for tests.
fn shade(id: u64, light: bool) {
    let _ = Command::new("reg.exe").args(["add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme", "/t", "REG_DWORD", "/d", if light { "1" } else { "0" }, "/f"]).output();
    tell(id, WM_APP + 7, 0);
    pause(400)
}
/// Every step on its own, so one run tells all that is wrong.
fn panel(d: &mut WinDesk) -> Res<()> {
    let (_app, id) = shown(d)?;
    let mut bad = vec![];
    let mut step = |name: &str, r: Res<()>| {
        if let Err(e) = r {
            println!("panel demo, {name}: {e}");
            let _ = snap(&format!("panel-failed-{}.png", name.replace(' ', "-")));
            bad.push(name.to_string());
        }
    };
    for (name, f) in [("card", card as fn(&mut WinDesk, u64) -> Res<()>), ("list", list), ("side jobs", beside), ("file menu", about), ("pages", pages), ("brains", brains), ("quick model", quick_model), ("voice", voice), ("overdrive", overdrive), ("service", service), ("phone", phone), ("links", links), ("closing", closing)] {
        let r = f(d, id);
        step(name, r);
        // The next one finds the card open and nothing else in the way.
        if let Some(w) = d.windows()?.into_iter().find(|w| w.title == "Ronin Settings") {
            let _ = d.close(w.id);
        }
        if name != "closing" {
            tell(id, WM_APP + 5, 0);
        }
        pause(300);
    }
    ensure(bad.is_empty(), &format!("Not right: {}.", bad.join(", ")))
}
/// The card itself: what he says, what he asks, and the keys.
fn card(d: &mut WinDesk, id: u64) -> Res<()> {
    let l = look(d, id, "panel")?;
    snap("panel.png")?;
    let image = image::load_from_memory(&d.picture(id, 1400)?).map_err(|_| "No panel PNG.")?.to_rgb8();
    ensure(image.pixels().any(|p| p.0[0] < 90) && image.pixels().any(|p| p.0[0] > 180), "Blank panel.")?;
    wait(id, ANSWER, "Ready to help")?;
    ensure(l.items.iter().any(|i| field(i) && i.focused), "The field doesn't have the keyboard.")?;
    let detail = "Keep **these** marks";
    ask(d, id, detail)?;
    wait(id, DETAIL, detail)?;
    d.keys(id, "enter")?;
    pause(200);
    ensure(part(id, DETAIL)?.contains(detail), "Early Enter answered the question.")?;
    ensure(part(id, TITLE)? == "Continue?", "The question has no title.")?;
    pause(500);
    snap("panel-question.png")?;
    d.keys(id, "enter")?;
    pause(200);
    ensure(part(id, DETAIL)?.contains(detail), "Enter in the empty field answered the question.")?;
    tap(d, id, "No")?;
    ensure(part(id, ANSWER)?.trim() == "No" && part(id, TITLE)?.is_empty(), "The button did not say No.")?;
    // Typed instead of clicked.
    ask(d, id, "and now")?;
    wait(id, DETAIL, "and now")?;
    pause(700);
    ask(d, id, "yes")?;
    pause(200);
    ensure(part(id, ANSWER)?.trim() == "Yes", "A typed yes did not count.")
}
/// A list to pick from: one click is enough.
fn list(d: &mut WinDesk, id: u64) -> Res<()> {
    ask(d, id, "which one")?;
    wait(id, TITLE, "Which one?")?;
    pause(800);
    snap("panel-list.png")?;
    let l = d.look(id)?;
    let at = l.items.iter().find(|i| i.name.contains("Visual Studio Code")).ok_or("The list is empty.")?.at;
    d.press_at(id, at.0 + at.2 / 2, at.1 + at.3 / 2, Press::Once)?;
    wait(id, ANSWER, "Number 2 it is.")
}
/// Two jobs at once: he can still be told things, and each can be stopped by itself.
fn beside(d: &mut WinDesk, id: u64) -> Res<()> {
    ask(d, id, "two at once")?;
    wait(id, 60, "Slow one")?;
    ask(d, id, "one more thing")?;
    wait(id, ANSWER, "That came through.")?;
    ensure(part(id, 60)?.contains("Slow one"), "The side job left the card.")?;
    // An answer that comes while a menu is open.
    ask(d, id, "in a moment")?;
    tell(id, WM_APP + 2, WM_CONTEXTMENU);
    let m = popup(d, id)?;
    snap("panel-menu.png")?;
    let l = d.look(m)?;
    for x in ["Stop", "Type to Ronin…", "Turn microphone on", "Hide Ronin", "Settings…", "Speak out loud", "Show the steps", "Voice", "Open settings folder", "Show what he did", "Quit Ronin"] {
        item(&l, |i| i.name == x).map_err(|_| format!("The menu at the icon lacks: {x}"))?;
    }
    pause(1300);
    d.system("esc")?;
    wait(id, ANSWER, "It came.")?;
    snap("panel-side.png")?;
    pause(200);
    snap("panel-side-after.png")?;
    tap(d, id, "Stop Slow one")?;
    wait(id, 62, "Stopped")?;
    ensure(!d.look(id)?.items.iter().any(|i| i.name.starts_with("Stop") && i.kind == "button"), "Stop stayed with nothing to stop.")
}
/// Every page of the settings, light and dark, and the start for a new user.
fn pages(d: &mut WinDesk, id: u64) -> Res<()> {
    let w = settings(d, id)?;
    let names = ["Set up", "General", "Brain", "Phone", "Safety", "Voice", "Words", "Coding", "Schedules", "Connections", "Memory"];
    let test = std::env::var("GITHUB_ACTIONS").is_ok();
    for light in if test { &[true, false][..] } else { &[true] } {
        if test {
            shade(id, *light)
        }
        for n in names {
            // "Set up" is only there for as long as it is needed.
            if n == "Set up" && !d.look(w)?.items.iter().any(|i| i.name == n) {
                continue;
            }
            page(d, w, n)?;
            let file = n.to_lowercase().replace(' ', "-");
            save(d, w, &if *light { file } else { format!("dark-{file}") })?;
        }
        if !light {
            snap("panel-dark.png")?;
        }
    }
    if test {
        shade(id, true)
    }
    page(d, w, "Schedules")?;
    ensure(all(d, w)?.contains("water the plants"), "The job at its time is not on its page.")?;
    // The mouse rests on a sign, and a word about it comes up. Only on a test machine: here the mouse is yours.
    if test {
        let i = d.look(w)?.items.into_iter().find(|i| i.name == "Pause water the plants").ok_or("The sign to pause has no name.")?;
        for n in 0..3 {
            let _ = unsafe { SetCursorPos(i.at.0 + i.at.2 / 2 + n, i.at.1 + i.at.3 / 2) };
            pause(100);
        }
        pause(1200);
        snap("panel-tip.png")?;
        let mut t = None;
        let up = std::iter::from_fn(|| unsafe {
            t = FindWindowExW(None, t, w!("tooltips_class32"), None).ok();
            t
        })
        .any(|h| unsafe { IsWindowVisible(h) }.as_bool());
        ensure(up, "Nothing came up while the mouse rested on the sign to pause.")?;
    }
    // A switch does what it says, and the menu knows it.
    page(d, w, "General")?;
    let l = d.look(w)?;
    let s = l.items.iter().find(|i| i.name == "Show the steps while he works" && i.works).ok_or("The switch for the steps has no name.")?.clone();
    d.press(w, s.id, Press::Once)?;
    pause(200);
    let l = d.look(w)?;
    let now = l.items.iter().find(|i| i.name == s.name && i.works).ok_or("The switch is gone.")?.state.clone();
    ensure(now != s.state, &format!("The switch stayed as it was: {now}"))?;
    tap(d, w, &s.name)?;
    d.keys(w, "esc")?;
    pause(200);
    ensure(!d.windows()?.iter().any(|x| x.id == w), "Esc did not close the settings.")
}
/// What a new user does: a company with its key, a login, and a model near by.
fn brains(d: &mut WinDesk, id: u64) -> Res<()> {
    let w = settings(d, id)?;
    page(d, w, "Brain")?;
    tap(d, w, "Add a brain…")?;
    save(d, w, "brain-pick")?;
    let l = d.look(w)?;
    let row = l.items.iter().find(|i| i.name == "DeepSeek").ok_or("DeepSeek is not offered.")?.at;
    // "Choose" in the same row. It may lie further down than what shows.
    let b = l.items.iter().filter(|i| i.name == "Choose").min_by_key(|i| (i.at.1 - row.1).abs()).ok_or("Nothing to choose.")?.id;
    d.press(w, b, Press::Once)?;
    pause(300);
    save(d, w, "brain-new")?;
    let l = d.look(w)?;
    let text = l.items.iter().map(|i| format!("{} {}", i.name, i.value)).collect::<Vec<_>>().join(" ");
    ensure(text.contains("Get one from DeepSeek") && text.contains("New brain"), &format!("The company was not taken: {text}"))?;
    ensure(l.items.iter().any(|i| i.password), "There is no field for the key.")?;
    tap(d, w, "Back")?;
    tap(d, w, "Back")?;
    tap(d, w, "Look for models near me")?;
    pause(300);
    save(d, w, "brain-found")?;
    let l = d.look(w)?;
    let row = l.items.iter().find(|i| i.name.contains("demo:9b")).ok_or("The models near by are missing.")?.at;
    let b = l.items.iter().filter(|i| i.name == "Add").min_by_key(|i| (i.at.1 - row.1).abs()).ok_or("Nothing to add.")?.id;
    d.press(w, b, Press::Once)?;
    pause(500);
    save(d, w, "brain-one")?;
    let t = all(d, w)?;
    ensure(t.contains("demo:9b") && !t.contains("Ronin has no brain yet"), &format!("The model near by was not taken: {t}"))?;
    // It is a line in the menu now.
    d.keys(w, "esc")?;
    tell(id, WM_APP + 2, WM_CONTEXTMENU);
    let m = popup(d, id)?;
    let l = d.look(m)?;
    d.system("esc")?;
    ensure(l.items.iter().any(|i| i.name.starts_with("Use ")), "The menu doesn't offer the new brain.")
}
/// Each way to get one shows what belongs to it.
fn quick_model(d: &mut WinDesk, id: u64) -> Res<()> {
    let w = settings(d, id)?;
    page(d, w, "General")?;
    d.wheel(w, crate::desk::Way::Down, crate::desk::Far::Page)?;
    for (name, file, what) in [("A server, mine or online", "server", "Not in use yet."), ("A model file of my own", "file", "No file yet"), ("Recommended: Ronin Quick, 640 MB, on this PC", "ours", "Trained for Ronin"), ("None", "none", "Nothing comes with Ronin")] {
        tap(d, w, name)?;
        pause(300);
        save(d, w, &format!("quick-{file}"))?;
        let l = d.look(w)?;
        ensure(l.items.iter().any(|i| i.name == name && matches!(i.state.as_str(), "on" | "selected")), &format!("{name} was not taken."))?;
        ensure(all(d, w)?.contains(what), &format!("{name} does not show: {what}"))?;
    }
    Ok(())
}
/// The Voice page, for each place his voice can come from.
fn voice(d: &mut WinDesk, id: u64) -> Res<()> {
    let w = settings(d, id)?;
    page(d, w, "Voice")?;
    for (was, name, file, what) in [("Ronin (built in)", "This PC", "pc", "The usual one"), ("This PC", "My own voice server", "server", "Address"), ("My own voice server", "Ronin (built in)", "ronin", "Metallic edge")] {
        tap(d, w, &format!("Voice from: {was}"))?;
        let m = popup(d, id)?;
        tap(d, m, name)?;
        pause(300);
        save(d, w, &format!("voice-{file}"))?;
        let l = all(d, w)?;
        ensure(l.contains(what), &format!("{name} does not show: {what}, only: {l}"))?;
    }
    d.wheel(w, crate::desk::Way::Down, crate::desk::Far::End)?;
    pause(300);
    save(d, w, "voice-end")?;
    let l = all(d, w)?;
    ensure(l.contains("Your voice"), &format!("Only my voice is not there: {l}"))
}
/// It goes on only after a question, shows on the card, and the menu ends it.
fn overdrive(d: &mut WinDesk, id: u64) -> Res<()> {
    const FREE: i32 = 34;
    let w = settings(d, id)?;
    page(d, w, "General")?;
    ensure(all(d, w)?.contains("Let other agents use my PC through him"), "Other agents have no switch.")?;
    page(d, w, "Safety")?;
    let had: Vec<u64> = d.windows()?.iter().map(|x| x.id).collect();
    let at = d.look(w)?.items.iter().find(|i| i.name == "Overdrive" && i.works).ok_or("Overdrive has no switch.")?.at;
    d.press_at(w, at.0 + at.2 / 2, at.1 + at.3 / 2, Press::Once)?;
    let start = Instant::now();
    let q = loop {
        if let Some(x) = d.windows()?.iter().find(|x| !had.contains(&x.id)) {
            break x.id;
        }
        ensure(start.elapsed().as_secs() < 4, "Overdrive went on without a question.")?;
        pause(60)
    };
    pause(300);
    save(d, q, "overdrive-ask")?;
    ensure(part(id, FREE)?.is_empty(), "It counted before the Yes.")?;
    tap(d, q, "Turn on")?;
    pause(300);
    save(d, w, "overdrive")?;
    d.keys(w, "esc")?;
    wait(id, FREE, "Overdrive")?;
    save(d, id, "overdrive-card")?;
    menu(d, id, "Turn Overdrive off")?;
    pause(300);
    ensure(part(id, FREE)?.is_empty(), "The menu did not end it.")
}
/// A service that needs a little setup: its lines are open, and the first field waits.
fn service(d: &mut WinDesk, id: u64) -> Res<()> {
    ask(d, id, "connect my Slack")?;
    let w = find(d, "Ronin Settings")?;
    pause(400);
    let t = Instant::now();
    let l = loop {
        let l = d.look(w)?;
        if l.items.iter().any(|i| i.password) || t.elapsed().as_secs() > 8 {
            break l;
        }
        pause(200)
    };
    println!("the lines of the service were read after {:.1?}, cut: {}", t.elapsed(), l.cut);
    save(d, w, "service")?;
    let names = || l.items.iter().map(|i| format!("{} {}{}", i.kind, i.name, if i.focused { " (here)" } else { "" })).collect::<Vec<_>>().join(" | ");
    ensure(l.items.iter().any(|i| i.password) && l.items.iter().any(|i| i.name == "Client secret"), &format!("The field for the secret is not there: {}", names()))?;
    ensure(l.items.iter().any(|i| i.focused && i.name == "Client ID"), &format!("The first field doesn't have the keyboard: {}", names()))?;
    item(&l, |i| i.name == "Copy the text").map(|_| ()).map_err(|_| "The text for Slack can't be copied.".into())
}
/// A file he had in hand is clicked by its name, and opens.
fn links(d: &mut WinDesk, id: u64) -> Res<()> {
    ask(d, id, "something to click")?;
    wait(id, ANSWER, "their page (example.com)")?;
    pause(200);
    snap("panel-links.png")?;
    let l = d.look(id)?;
    let at = l.items.iter().find(|i| i.name == "Answer").ok_or("The answer has no name.")?.at;
    d.press_at(id, at.0 + 24, at.1 + 10, Press::Once)?;
    let pad = find(d, "Ronin demo")?;
    d.close(pad)?;
    pause(300);
    // The same from the list of what he found.
    let l = d.look(id)?;
    ensure(l.items.iter().any(|i| i.name == "Their page, example.com"), "The page he found is not on the card.")?;
    d.press(id, item(&l, |i| i.name.starts_with("Ronin demo.txt, ")).map_err(|_| "The file he found is not on the card.")?, Press::Once)?;
    let pad = find(d, "Ronin demo")?;
    d.close(pad)
}
/// Esc closes it, and starting him a second time opens the same card again.
fn closing(d: &mut WinDesk, id: u64) -> Res<()> {
    d.keys(id, "esc")?;
    pause(200);
    ensure(!shows(id), "Esc did not hide the card.")?;
    let mut second = own("--panel-demo")?;
    for _ in 0..40 {
        if second.0.try_wait().ok().flatten().is_some_and(|s| s.success()) && shows(id) {
            // Esc in another window: once leaves the card alone, twice closes it.
            let far = |twice: usize| {
                let _ = unsafe { PostMessageW(Some(HWND(id as _)), WM_APP + 18, WPARAM(twice), LPARAM(0)) };
                pause(300);
            };
            far(0);
            ensure(shows(id), "One Esc elsewhere closed the card.")?;
            far(1);
            return ensure(!shows(id), "Esc twice elsewhere did not close the card.");
        }
        pause(60)
    }
    Err("Second start did not show the first card.".into())
}
/// "Ask Ronin" in the right-click menu of a file, chosen through Windows itself.
fn about(d: &mut WinDesk, id: u64) -> Res<()> {
    let name = format!("ronin über {}.txt", std::process::id());
    let f = std::env::temp_dir().join(&name);
    std::fs::write(&f, "Nothing much.").map_err(|_| "Cannot write the file.")?;
    let had = win::menu::on();
    let r = (|| {
        win::menu::set(true)?;
        ensure(win::menu::on(), "The line is not in the menu.")?;
        let c = format!("$i = (New-Object -ComObject Shell.Application).NameSpace('{}').ParseName('{name}'); $i.Verbs() | % {{ $_.Name }}; $i.InvokeVerb('Ronin'); Start-Sleep 3", std::env::temp_dir().display());
        let l = crate::commands::run(&c, &crate::paths::home(), 30, &Default::default(), &|_| {});
        println!("the menu of a file: {}", l.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" | "));
        ensure(l.contains("Ask Ronin"), "The menu of the file lacks \"Ask Ronin\".")?;
        snap("panel-about.png")?;
        ask(d, id, "")?;
        wait(id, DETAIL, "What is this?")?;
        ensure(part(id, DETAIL)?.contains(&name), &format!("The file never came along: {}", part(id, DETAIL)?))?;
        pause(700);
        tap(d, id, "No")?;
        win::menu::set(false)?;
        ensure(!win::menu::on(), "The line stayed in the menu.")
    })();
    let _ = win::menu::set(had);
    let _ = std::fs::remove_file(f);
    r
}
/// Lets a phone in as you would, and says something from there.
fn phone(d: &mut WinDesk, id: u64) -> Res<()> {
    let w = settings(d, id)?;
    page(d, w, "Phone")?;
    tap(d, w, "Connect a phone…")?;
    pause(300);
    save(d, w, "phone-code")?;
    let t = all(d, w)?;
    let g = crate::text::groups(&t, r"open (127\.0\.0\.1:\d+) in[\s\S]*?\b((?:[2-9A-Z]{4}-){2}[2-9A-Z]{4})\b").ok_or(format!("No code to type: {t}"))?;
    let ask = |path: &str, key: &str, j: serde_json::Value| -> Res<serde_json::Value> {
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(&g[1]).map_err(|e| e.to_string())?;
        let b = j.to_string();
        write!(c, "POST {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{b}", g[1], b.len()).map_err(|e| e.to_string())?;
        let mut r = String::new();
        c.read_to_string(&mut r).map_err(|e| e.to_string())?;
        ensure(r.starts_with("HTTP/1.1 200"), &r)?;
        serde_json::from_str(r.split("\r\n\r\n").nth(1).unwrap_or("")).map_err(|e| e.to_string())
    };
    let r = ask("/pair", "", serde_json::json!({"code": g[2], "name": "Test phone"}))?;
    pause(1200);
    let t = all(d, w)?;
    ensure(t.contains("Test phone is connected"), &format!("The page doesn't say that the phone is connected: {t}"))?;
    save(d, w, "phone-connected")?;
    ask("/do", r["key"].as_str().unwrap_or(""), serde_json::json!({"key": "0123456789abcdef", "do": "say", "text": "one more thing", "about": ""}))?;
    wait(id, ANSWER, "That came through.")
}
/// The menu that a program has open.
fn popup(d: &mut WinDesk, id: u64) -> Res<u64> {
    let start = Instant::now();
    loop {
        let of = |w: u64| unsafe { GetWindowThreadProcessId(HWND(w as _), None) };
        if let Some(w) = d.windows()?.into_iter().find(|w| w.id != id && w.title.is_empty() && of(w.id) == of(id)) {
            return Ok(w.id);
        }
        ensure(start.elapsed().as_secs() < 3, "The menu never opened.")?;
        pause(60)
    }
}
fn cpu(h: HANDLE) -> Res<u64> {
    use windows::Win32::System::Threading::GetProcessTimes;
    let [mut c, mut e, mut k, mut u] = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).map_err(|_| "Cannot read CPU time.")?
    }
    let ticks = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) + v.dwLowDateTime as u64;
    Ok(ticks(k) + ticks(u))
}
pub fn bench() -> Res<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::System::ProcessStatus::*;
    let exe = std::env::current_exe().map_err(|_| "No executable.")?;
    let size = exe.metadata().map_err(|_| "Cannot read size.")?.len();
    let budget = |label: &str, n: u64, max: u64| {
        println!(
            "{label}  {n}  {}",
            if n < max { "ok" } else { "over budget" }
        )
    };
    budget("exe bytes (< 8 MiB)", size, 8 * 1024 * 1024);
    let start = Instant::now();
    let app = launch(
        exe.to_str().ok_or("No executable.")?,
        &["--hidden"],
    )?;
    loop {
        if unsafe {
            FindWindowW(w!("RoninPanel"), None)
                .is_ok_and(|h| !GetPropW(h, w!("RoninReady")).is_invalid())
        } {
            break;
        }
        ensure(start.elapsed().as_secs() < 5, "Shortcut not ready.")?;
        pause(1)
    }
    budget(
        "startup microseconds (< 150 ms)",
        start.elapsed().as_micros() as _,
        150000,
    );
    pause(1500);
    let h = HANDLE(app.0.as_raw_handle());
    let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
    mem.cb = size_of_val(&mem) as _;
    unsafe {
        GetProcessMemoryInfo(h, &mut mem as *mut _ as _, mem.cb)
            .map_err(|_| "Cannot read memory.")?
    }
    budget(
        "idle private bytes (< 15 MiB)",
        mem.PrivateUsage as _,
        15 * 1024 * 1024,
    );
    let before = cpu(h)?;
    pause(10000);
    let used = cpu(h)? - before;
    budget(
        "idle CPU ticks in 10 seconds (100 ns each, goal 0)",
        used,
        1,
    );
    drop(app);
    let mut d = WinDesk::new(Default::default());
    let _pad = launch("notepad.exe", &[])?;
    let h = find(&mut d, "Notepad")?;
    pause(450);
    look(&mut d, h, "Notepad cold")?;
    look(&mut d, h, "Notepad warm")?;
    let name = format!("RoninBench-{}", std::process::id());
    let dir = std::env::temp_dir().join(&name);
    std::fs::create_dir(&dir).map_err(|_| "Cannot make a test folder.")?;
    for i in 0..600 {
        std::fs::write(dir.join(format!("Sample {i}.txt")), "")
            .map_err(|_| "Cannot fill the test folder.")?
    }
    let opened = Instant::now();
    let _explorer = launch("explorer.exe", &[dir.to_str().ok_or("Bad folder name.")?])?;
    let h = find(&mut d, &name)?;
    // Explorer can expand short paths in the title and shell view. Open the
    // folder by name and check the live HWND separately, without warming UIA.
    let script = r#"
        $shell=New-Object -ComObject Shell.Application
        for ($i=0; $i -lt 80; $i++) {
            $folder=$shell.NameSpace($env:PROBE_FOLDER)
            if ($folder -and $folder.Items().Count -eq 600) {exit 0}
            Start-Sleep -Milliseconds 100
        }
        exit 1
    "#;
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("PROBE_FOLDER", &dir)
        .output()
        .map_err(|_| "Cannot check the folder.")?;
    ensure(
        status.status.success(),
        "Explorer did not load all 600 files.",
    )?;
    let mut ready = 0;
    while ready < 16 {
        ensure(opened.elapsed().as_secs() < 20, "Explorer did not settle.")?;
        pause(150);
        let ok = unsafe {
            SendMessageTimeoutW(
                HWND(h as _),
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                150,
                None,
            )
            .0 != 0
        };
        ready = if ok { ready + 1 } else { 0 };
    }
    println!("Explorer folder ready  {:.2?}", opened.elapsed());
    let l = look(&mut d, h, "Explorer (600 files)")?;
    look(&mut d, h, "Explorer warm")?;
    d.close(h)?;
    pause(250);
    let _ = std::fs::remove_dir_all(dir);
    ensure(
        l.items.iter().any(|i| i.name.contains("Sample")),
        "Explorer files missing.",
    )
}
