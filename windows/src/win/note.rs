//! A note of Windows with buttons. A timer's note stays until you have seen it, and can ring once more.
use super::*;
use std::sync::Mutex;
use windows::{
    core::{w, Interface, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    Win32::System::{Com::COINIT_MULTITHREADED, Registry::*},
    UI::Notifications::*,
};
const NAME: &str = "Ronin.Assistant";
/// What is still on the screen or in the list beside the clock. Let go of one, and nobody hears its buttons.
static SHOWN: Mutex<Vec<ToastNotification>> = Mutex::new(vec![]);

fn safe(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c == '\n' || !c.is_control()).take(600).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn xml(title: &str, text: &str, buttons: &[&str], stay: bool) -> String {
    let l: String = buttons.iter().enumerate().map(|(i, b)| format!("<action content=\"{}\" arguments=\"{i}\"/>", safe(b))).collect();
    let stay = if stay && !buttons.is_empty() { " scenario=\"reminder\"" } else { "" };
    format!("<toast{stay} launch=\"open\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual><actions>{l}</actions></toast>", safe(title), safe(text))
}
/// Windows shows notes only for a program it knows by name.
fn known() -> Res<()> {
    static ONCE: std::sync::OnceLock<Res<()>> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| unsafe {
        let name = HSTRING::from("Ronin");
        RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{NAME}")), w!("DisplayName"), REG_SZ.0, Some(name.as_ptr().cast()), (name.len() as u32 + 1) * 2).ok().map_err(err)
    })
    .clone()
}
/// `on` gets the number of the button, or none when the note itself was clicked.
pub fn show(title: &str, text: &str, buttons: &[&str], stay: bool, on: impl Fn(Option<usize>) + Send + 'static) -> Res<()> {
    known()?;
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    let make = || -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(title, text, buttons, stay)))?;
        let t = ToastNotification::CreateToastNotification(&doc)?;
        let on = Mutex::new(on);
        t.Activated(&TypedEventHandler::new(move |_, a: windows::core::Ref<windows::core::IInspectable>| {
            let n = a.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).and_then(|s| s.to_string_lossy().parse().ok());
            (on.lock().unwrap_or_else(|e| e.into_inner()))(n);
            Ok(())
        }))?;
        let by = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAME))?;
        by.Show(&t)?;
        let mut l = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        l.push(t);
        if l.len() > 20 {
            l.remove(0);
        }
        Ok(())
    };
    make().map_err(err)
}
/// The notes that Windows still holds of him, by their words.
pub fn held() -> Res<Vec<String>> {
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    let l = ToastNotificationManager::History().and_then(|h| h.GetHistoryWithId(&HSTRING::from(NAME))).map_err(err)?;
    Ok(l.into_iter().filter_map(|t| t.Content().ok()?.GetXml().ok()).map(|x| x.to_string_lossy()).collect())
}
/// Takes all his notes away.
pub fn clear() {
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(NAME)));
}
#[test]
fn a_note_as_windows_wants_it() {
    assert_eq!(xml("Tea <3", "a & \"b\"\u{7}", &["5 more"], true), "<toast scenario=\"reminder\" launch=\"open\"><visual><binding template=\"ToastGeneric\"><text>Tea &lt;3</text><text>a &amp; &quot;b&quot;</text></binding></visual><actions><action content=\"5 more\" arguments=\"0\"/></actions></toast>");
    assert!(xml("a", "b", &[], true).starts_with("<toast launch"));
}
