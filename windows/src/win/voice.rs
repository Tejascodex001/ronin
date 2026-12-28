//! Only the final answer is spoken. Never pass markup to the speech engine.
fn plain(text: &str) -> String {
    use crate::text::{first, swap};
    let t = first(text, 12000);
    let t = swap(
        t,
        r"(?s)(?:```.*?(?:```|$)|~~~.*?(?:~~~|$)|`[^`]*(?:`|$))",
        " ",
    );
    let t = swap(&t, r"!?\[([^\]]*)\]\([^)]*\)", "$1");
    let t = swap(
        &t,
        r"(?m)^(?:    |\t).*|(?:https?://|www\.)\S+|<[^>]*>|^\s*[-+>] |[*_#~|\[\]]",
        " ",
    );
    let mut out = String::new();
    let mut count = 0;
    let mut sentence = 0;
    for word in t.split_whitespace() {
        let n = word.chars().count() + usize::from(count != 0);
        if count + n > 600 {
            if sentence != 0 {
                out.truncate(sentence)
            } else if !out.is_empty() {
                out.push('.')
            } else {
                // Chinese, Japanese and Thai have no spaces, so a whole answer can be one "word".
                out = word.chars().take(600).collect();
                if let Some((i, c)) = out.char_indices().rfind(|(_, c)| "。！？.!?".contains(*c)) {
                    out.truncate(i + c.len_utf8())
                }
            }
            break;
        }
        if count != 0 {
            out.push(' ')
        }
        out.push_str(word);
        count += n;
        if word.ends_with(['.', '?', '!', '。', '！', '？']) {
            sentence = out.len()
        }
    }
    out
}
#[cfg(windows)]
mod worker {
    use super::plain;
    use std::{
        sync::{
            mpsc::{self, Receiver, Sender},
            OnceLock,
        },
        time::Duration,
    };
    use windows::{
        core::HSTRING,
        Win32::{Media::Speech::*, System::Com::*},
    };
    static LINE: OnceLock<Sender<String>> = OnceLock::new();
    pub fn say(text: &str) {
        let tx = LINE.get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            let _ = std::thread::Builder::new().spawn(move || run(rx));
            tx
        });
        let _ = tx.send(text.to_owned());
    }
    pub fn hush() {
        if let Some(tx) = LINE.get() {
            let _ = tx.send(String::new());
        }
    }
    fn run(rx: Receiver<String>) {
        while let Ok(mut next) = rx.recv() {
            if next.is_empty() {
                continue;
            }
            let Ok(_com) = super::super::Apartment::enter(COINIT_MULTITHREADED) else {
                continue;
            };
            let Ok(voice) =
                (unsafe { CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_INPROC_SERVER) })
            else {
                continue;
            };
            loop {
                while let Ok(new) = rx.try_recv() {
                    next = new
                }
                let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32;
                unsafe {
                    let _ = voice.Speak(&HSTRING::from(plain(&next)), flags, None);
                }
                loop {
                    match rx.recv_timeout(Duration::from_secs(30)) {
                        Ok(s) => {
                            next = s;
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(_) => {
                            let mut status = SPVOICESTATUS::default();
                            if unsafe { voice.GetStatus(&mut status, std::ptr::null_mut()) }
                                .is_err()
                                || status.dwRunningState != SPRS_IS_SPEAKING.0 as u32
                            {
                                next.clear();
                                break;
                            }
                        }
                    }
                }
                if next.is_empty() {
                    unsafe {
                        let _ = voice.Speak(None, flags, None);
                    }
                    break;
                }
            }
        }
    }
}
#[cfg(windows)]
pub use worker::{hush, say};
#[cfg(not(windows))]
pub fn say(_: &str) {}
#[cfg(not(windows))]
pub fn hush() {}
#[test]
fn spoken_words() {
    assert_eq!(
        plain("**Hello** [there](https://example.org) `skip`\n```\nx\n```\n- last"),
        "Hello there last"
    );
    assert_eq!(plain(&format!("Done. {}", "word ".repeat(200))), "Done.");
    // Japanese has no spaces: it is cut after the last whole sentence, and never left out.
    assert_eq!(plain(&"終わりました。".repeat(100)), "終わりました。".repeat(85));
    assert_eq!(plain(&"x".repeat(700)), "x".repeat(600));
}
