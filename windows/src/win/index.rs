//! Asks the index Windows keeps of your files. The way there is an old one, but it is on every Windows and needs nothing installed.
use super::*;
use windows::{
    core::PCWSTR,
    Win32::System::Variant::*,
};

fn call(d: &IDispatch, name: &str, how: DISPATCH_FLAGS, args: &[VARIANT]) -> windows::core::Result<VARIANT> {
    unsafe {
        let name = HSTRING::from(name);
        let mut id = 0;
        d.GetIDsOfNames(&Default::default(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)?;
        // The last one comes first.
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let p = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as _, ..Default::default() };
        let mut r = VARIANT::default();
        d.Invoke(id, &Default::default(), 0, how, &p, Some(&mut r), None, None)?;
        Ok(r)
    }
}
fn rows(sql: &str) -> windows::core::Result<String> {
    let _com = Apartment::enter(COINIT_APARTMENTTHREADED)?;
    unsafe {
        let db: IDispatch = CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Connection"))?, None, CLSCTX_INPROC_SERVER)?;
        call(&db, "Open", DISPATCH_METHOD, &["Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into()])?;
        let set = IDispatch::try_from(&call(&db, "Execute", DISPATCH_METHOD, &[sql.into()])?)?;
        let none = bool::try_from(&call(&set, "EOF", DISPATCH_PROPERTYGET, &[])?)?;
        let out = if none { String::new() } else { BSTR::try_from(&call(&set, "GetString", DISPATCH_METHOD, &[2i32.into(), 200i32.into(), "\t".into(), "\n".into(), "".into()])?)?.display().to_string() };
        let _ = call(&db, "Close", DISPATCH_METHOD, &[]);
        Ok(out)
    }
}
/// Lines such as "file:C:/Users/me/a.txt". An index that is off, or busy for long, is an error and nothing more.
pub(super) fn ask(sql: &str) -> Res<String> {
    let (sql, (tx, rx)) = (sql.to_string(), std::sync::mpsc::channel());
    thread::spawn(move || tx.send(rows(&sql)));
    match rx.recv_timeout(Duration::from_secs(4)) {
        Ok(Ok(t)) => Ok(t),
        Ok(Err(e)) => Err(err(e)),
        Err(_) => Err("The index of Windows took too long.".into()),
    }
}
