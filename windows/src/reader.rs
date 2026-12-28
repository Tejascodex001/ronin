//! A private pair of pipes to a program we started. A late answer must never go to the next question.
use crate::wire::Stop;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{atomic::Ordering::SeqCst, mpsc},
    time::{Duration, Instant},
};

pub struct Reader {
    pub child: Child,
    lines: mpsc::Receiver<Value>,
    keep: bool,
    lost: bool,
}
impl Drop for Reader {
    fn drop(&mut self) {
        if !self.keep {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
impl Reader {
    pub fn start(c: &mut Command, keep: bool) -> Result<Self, String> {
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(c, 0x08000000);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let out = child.stdout.take().unwrap();
        let (send, lines) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let s = if keep { line.strip_prefix("RONIN ") } else { Some(line.as_str()) };
                if let Some(v) = s.and_then(|s| serde_json::from_str::<Value>(s).ok()).filter(Value::is_object) {
                    if send.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self { child, lines, keep, lost: false })
    }
    pub fn ask(&mut self, s: &str, seconds: u64, stop: &Stop) -> Result<Value, String> {
        let end = Instant::now() + Duration::from_secs(seconds);
        // A cancelled render may have finished since. Discard its answer before looking again.
        if self.lost && self.keep && self.lines.try_recv().is_ok() {
            self.lost = false
        }
        if !self.lost && !stop.load(SeqCst) {
            self.lost = true;
            if s.is_empty() || writeln!(self.child.stdin.as_mut().unwrap(), "{s}").is_ok() {
                while Instant::now() < end && !stop.load(SeqCst) {
                    match self.lines.recv_timeout(Duration::from_millis(100)) {
                        Ok(v) => {
                            self.lost = false;
                            return Ok(v);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                        Err(_) => break,
                    }
                }
            }
        }
        if !self.keep {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        Err(if stop.load(SeqCst) {
            "Stopped by the user."
        } else if self.keep {
            "Blender stopped answering, so I can't say whether that worked. Look again with this tool and no code."
        } else {
            "The phone stopped answering. Give app again."
        }
        .into())
    }
}

pub fn temp() -> Result<std::path::PathBuf, String> {
    let bytes = crate::phone::auth::random::<16>().map_err(|e| e.to_string())?;
    let p = std::env::temp_dir().join(format!("ronin-{}", crate::phone::auth::hex(&bytes)));
    std::fs::create_dir(&p).map_err(|e| e.to_string())?;
    Ok(p)
}

#[cfg(test)]
pub mod tests {
    #[cfg(unix)]
    use super::*;
    use crate::{
        fake::{TestDesk, TestShell},
        tools::{Front, Hands},
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    pub struct Questions(pub Mutex<Vec<String>>, pub bool);
    impl Front for Questions {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn command(&self, _: &str) -> bool {
            false
        }
        fn confirm(&self, title: &str, _: &str, _: bool) -> bool {
            self.0.lock().unwrap().push(title.into());
            self.1
        }
    }
    pub fn hands(yes: bool) -> (Hands, Arc<Questions>) {
        let q = Arc::new(Questions(Default::default(), yes));
        (Hands::new(Default::default(), Arc::new(TestShell::default()), q.clone(), Default::default(), Arc::new(|_| Ok(Box::new(TestDesk::default())))), q)
    }
    #[cfg(unix)]
    pub fn program(path: &std::path::Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn only_answers_from_the_bridge() {
        let mut r = Reader::start(Command::new("/bin/sh").args(["-c", r#"read line; echo '{}'; echo 'RONIN {"scene":1}'"#]), true).unwrap();
        assert_eq!(r.ask("{}", 2, &Default::default()).unwrap()["scene"], 1);
        let _ = r.child.wait();
    }
}
