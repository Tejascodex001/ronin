use super::*;
use std::{
    ptr::null,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    Security::Credentials::*,
    System::Registry::*,
    UI::Shell::*,
};

pub fn startup(on: bool) -> Res<()> {
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|_| "Cannot find Ronin.")?;
            let command = HSTRING::from(format!("\"{}\" --hidden", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path,
                w!("Ronin"),
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                ((command.len() + 1) * 2) as _,
            )
            .ok()
            .map_err(err)
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, path, w!("Ronin")) {
                ERROR_FILE_NOT_FOUND => Ok(()),
                v => v.ok().map_err(err),
            }
        }
    }
}
pub(super) fn open(s: &str) -> Res<()> {
    run(s, "")
}
/// The same with something behind the program's name.
pub fn run(s: &str, with: &str) -> Res<()> {
    let _com = Apartment::enter(COINIT_APARTMENTTHREADED).ok();
    let (what, with) = (HSTRING::from(s), HSTRING::from(with));
    // Waits until Windows has really handed it over: these threads end soon and have no message loop, and a handover left half done is lost without a word.
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as _,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: windows::core::PCWSTR(what.as_ptr()),
        lpParameters: if with.is_empty() { windows::core::PCWSTR::null() } else { windows::core::PCWSTR(with.as_ptr()) },
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.map_err(|_| "Windows could not open that.".into())
}
fn audio<T>(f: impl FnOnce(IAudioEndpointVolume) -> windows::core::Result<T>) -> Res<T> {
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(err)?;
        f(device.Activate(CLSCTX_ALL, None).map_err(err)?).map_err(err)
    }
}
pub(crate) static TRAY: AtomicU64 = AtomicU64::new(0);
pub struct WinShell;
impl WinShell {
    pub fn new() -> Self {
        Self
    }
}
impl Shell for WinShell {
    fn film(&self, file: &Path, view: Option<crate::film::View>, stop: &crate::wire::Stop) -> Res<crate::film::Facts> {
        media::open(file, view, stop)
    }
    fn sheet(&self, pics: &[crate::film::Picture]) -> Res<Vec<u8>> {
        media::sheet(pics)
    }
    fn render(&self, plan: &crate::film::Plan, file: &Path, stop: &crate::wire::Stop, front: &dyn crate::tools::Front) -> Res<()> {
        media::render(plan, file, stop, front)
    }
    fn record(&self, start: Option<(&Path, bool)>) -> Res<crate::recorder::State> {
        record::act(start)
    }
    fn programs(&self) -> Vec<(u32, u32, String, i64)> {
        let cmd = crate::commands::shell(r#"$session = (Get-Process -Id $PID).SessionId
Get-CimInstance Win32_Process -Filter "SessionId=$session" -Property ProcessId,ParentProcessId,Name,CreationDate | ForEach-Object {
    if ($_.CreationDate) { '{0}|{1}|{2}|{3}' -f $_.ProcessId,$_.ParentProcessId,$_.Name,([DateTimeOffset]$_.CreationDate).ToUnixTimeSeconds() }
}"#);
        crate::commands::answer(cmd, 6).unwrap_or_default().lines().filter_map(|line| {
            let mut l = line.split('|');
            Some((l.next()?.parse().ok()?, l.next()?.parse().ok()?, l.next()?.to_lowercase(), l.next()?.parse().ok()?))
        }).collect()
    }
    fn readers(&self, file: &Path) -> Vec<u32> {
        use windows::{core::PCWSTR, Win32::System::RestartManager::*};
        let path = HSTRING::from(file.as_os_str());
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        let (mut session, mut needed, mut count, mut reason) = (0, 0, 16, 0);
        let mut owners = [RM_PROCESS_INFO::default(); 16];
        unsafe {
            if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS { return vec![] }
            let ok = RmRegisterResources(session, Some(&[PCWSTR(path.as_ptr())]), None, None) == ERROR_SUCCESS
                && RmGetList(session, &mut needed, &mut count, Some(owners.as_mut_ptr()), &mut reason) == ERROR_SUCCESS;
            let _ = RmEndSession(session);
            if ok { return owners.iter().take(count as usize).map(|p| p.Process.dwProcessId).collect() }
        }
        vec![]
    }
    fn open_url(&self, url: &str) -> Res<()> {
        open(url)
    }
    fn open_url_in(&self, url: &str, exe: &str) -> Res<()> {
        // An address holds no space and no quote once it has been taken apart and put together again.
        if !url.starts_with("http") || url.contains(['"', ' ']) {
            return Err("That is no link to a web page.".into());
        }
        run(exe, &format!("\"{url}\""))
    }
    fn open_file(&self, p: &Path) -> Res<()> {
        open(p.to_str().ok_or("Cannot read that file name.")?)
    }
    fn recent(&self) -> Vec<(std::path::PathBuf, i64)> {
        let Some(d) = std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Microsoft\\Windows\\Recent")) else { return vec![] };
        let mut l: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "lnk")).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64, p))).collect();
        l.sort_by(|a, b| b.0.cmp(&a.0));
        l.truncate(300);
        // A thread of its own, for the one who asks may need the other kind of COM. The file itself is not touched: it may be on a server that is gone.
        let read = move || unsafe {
            let up = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let out = l.into_iter().filter_map(|(t, p)| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
                windows::core::Interface::cast::<IPersistFile>(&link).ok()?.Load(&HSTRING::from(p.as_os_str()), STGM_READ).ok()?;
                let (mut to, mut info) = ([0u16; 1024], windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW::default());
                link.GetPath(&mut to, &mut info, 0).ok()?;
                let to = String::from_utf16_lossy(&to[..to.iter().position(|c| *c == 0)?]);
                (!to.is_empty() && info.dwFileAttributes & 0x10 == 0).then(|| (to.into(), t))
            }).collect();
            if up {
                CoUninitialize();
            }
            out
        };
        std::thread::spawn(read).join().unwrap_or_default()
    }
    fn trash(&self, p: &Path) -> Res<()> {
        let p = std::path::absolute(p).map_err(|_| "Cannot find that file.")?;
        thread::spawn(move || unsafe {
            let _com = Apartment::enter(COINIT_APARTMENTTHREADED)?;
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None)?;
            op.SetOperationFlags(
                FOF_ALLOWUNDO
                    | FOFX_ADDUNDORECORD
                    | FOFX_RECYCLEONDELETE
                    | FOFX_EARLYFAILURE
                    | FOF_SILENT
                    | FOF_NOERRORUI
                    | FOF_WANTNUKEWARNING,
            )?;
            let guard: IFileOperationProgressSink = Recycle.into();
            op.DeleteItem(&item, &guard)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() || p.exists() {
                return Err(windows::core::Error::from_hresult(E_ABORT));
            }
            windows::core::Result::Ok(())
        })
        .join()
        .map_err(|_| "Cannot reach the Recycle Bin.")?
        .map_err(|_| "Cannot move that to the Recycle Bin.".into())
    }
    fn clipboard(&self) -> Res<String> {
        arboard::Clipboard::new()
            .and_then(|mut c| c.get_text())
            .map_err(|_| "Cannot read text from the clipboard.".into())
    }
    fn set_clipboard(&self, t: &str) -> Res<()> {
        arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(t))
            .map_err(|_| "Cannot put text on the clipboard.".into())
    }
    fn volume(&self) -> Res<(u32, bool)> {
        audio(|v| unsafe {
            Ok((
                (100. * v.GetMasterVolumeLevelScalar()?).round() as _,
                v.GetMute()?.as_bool(),
            ))
        })
    }
    fn set_volume(&self, percent: Option<u32>, mute: Option<bool>) -> Res<()> {
        audio(|v| unsafe {
            if let Some(p) = percent {
                v.SetMasterVolumeLevelScalar(p.min(100) as f32 / 100., null())?
            }
            if let Some(m) = mute {
                v.SetMute(m, null())?
            }
            Ok(())
        })
    }
    fn index(&self, sql: &str) -> Res<String> {
        index::ask(sql)
    }
    fn light(&self) -> Res<u32> {
        place::light()
    }
    fn set_light(&self, percent: u32) -> Res<()> {
        place::set_light(percent)
    }
    fn lock(&self) -> Res<()> {
        unsafe { windows::Win32::System::Shutdown::LockWorkStation() }.map_err(err)
    }
    fn media(&self, key: &str) -> Res<()> {
        match key {
            "playpause" | "next" | "previous" | "stop" => input::keys(None, key),
            _ => Err("Unknown media key.".into()),
        }
    }
    fn note(&self, title: &str, text: &str, buttons: &[&str], stay: bool, on: Box<dyn Fn(Option<usize>) + Send>) {
        // An old or a pared-down Windows has none with buttons.
        if note::show(title, text, buttons, stay, on).is_err() {
            self.notify(title, text)
        }
    }
    fn panel(&self) {
        let h = TRAY.load(Ordering::Relaxed);
        if h != 0 {
            let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_APP + 5, WPARAM(0), LPARAM(0)) };
        }
    }
    fn notify(&self, title: &str, text: &str) {
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: hwnd(TRAY.load(Ordering::Relaxed)),
            uID: 1,
            uFlags: NIF_INFO,
            ..Default::default()
        };
        for (d, s) in icon
            .szInfoTitle
            .iter_mut()
            .take(63)
            .zip(title.encode_utf16())
        {
            *d = s
        }
        for (d, s) in icon.szInfo.iter_mut().take(255).zip(text.encode_utf16()) {
            *d = s
        }
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &icon);
        }
    }
    fn key(&self, name: &str) -> Option<String> {
        unsafe {
            let mut c = std::ptr::null_mut();
            CredReadW(
                &HSTRING::from(format!("Ronin/{name}")),
                CRED_TYPE_GENERIC,
                None,
                &mut c,
            )
            .ok()?;
            let key = if (*c).CredentialBlobSize == 0 {
                None
            } else {
                std::str::from_utf8(std::slice::from_raw_parts(
                    (*c).CredentialBlob,
                    (*c).CredentialBlobSize as usize,
                ))
                .ok()
                .map(str::to_owned)
            };
            CredFree(c.cast());
            key
        }
    }
    fn set_key(&self, name: &str, key: Option<&str>) -> Res<()> {
        let target = HSTRING::from(format!("Ronin/{name}"));
        if name.contains('\0') || name.is_empty() {
            return Err("Choose another name.".into());
        }
        unsafe {
            if let Some(key) = key {
                let c = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: PWSTR(target.as_ptr().cast_mut()),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    CredentialBlobSize: key.len().try_into().map_err(|_| "Key too long.")?,
                    CredentialBlob: key.as_ptr().cast_mut(),
                    ..Default::default()
                };
                CredWriteW(&c, 0)
            } else {
                match CredDeleteW(&target, CRED_TYPE_GENERIC, None) {
                    Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
                    r => r,
                }
            }
            .map_err(|_| "Could not change the key in Credential Manager.".into())
        }
    }
}

// The shell can propose a permanent delete when a volume has no bin. Veto it.
#[windows_core::implement(IFileOperationProgressSink)]
struct Recycle;
impl IFileOperationProgressSink_Impl for Recycle_Impl {
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hrresult: windows_core::HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrrename: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrmove: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrcopy: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreDeleteItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        if _dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(windows_core::Error::from_hresult(E_ABORT));
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<IShellItem>,
        _hrdelete: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        _hrdelete.ok()
    }
    fn PreNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: windows_core::Ref<IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _psztemplatename: &windows_core::PCWSTR,
        _dwfileattributes: u32,
        _hrnew: windows_core::HRESULT,
        _psinewitem: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _iworktotal: u32, _iworksofar: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}
