//! Questions to the index that Windows keeps of your files. It knows the words inside Word, Excel and PDF files, and answers at once.
use std::path::{Path, PathBuf};

fn quoted(t: &str) -> String {
    t.replace('\'', "''")
}
fn ask(root: &Path, rest: &str) -> String {
    let at = root.to_string_lossy().replace('\\', "/");
    format!("SELECT TOP 80 System.ItemUrl FROM SystemIndex WHERE SCOPE='file:{}' AND {rest} ORDER BY System.DateModified DESC", quoted(at.trim_end_matches('/')))
}
/// Files and folders with all these pieces in their name.
pub fn named(pieces: &[String], root: &Path) -> String {
    let l: Vec<String> = pieces
        .iter()
        .map(|p| {
            // These three stand for other letters there.
            let p: String = p.chars().map(|c| if "%_[".contains(c) { format!("[{c}]") } else { c.to_string() }).collect();
            format!("System.FileName LIKE '%{}%'", quoted(&p))
        })
        .collect();
    ask(root, &l.join(" AND "))
}
/// Files with these words in them, one behind the other. None when nothing is left to look for.
pub fn inside(what: &str, root: &Path, kind: &str) -> Option<String> {
    let words = what.chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }
    let only = if kind.is_empty() { String::new() } else { format!(" AND System.FileExtension = '.{}'", quoted(kind)) };
    Some(ask(root, &format!("CONTAINS(System.Search.Contents, '\"{}\"'){only}", quoted(&words))))
}
/// "file:C:/Users/me/a.txt", line by line, as paths. Only what lies under `root`, is there, and is not off limits.
pub fn paths(t: &str, root: &Path) -> Vec<PathBuf> {
    let under = crate::paths::key(root);
    let under = under.trim_end_matches('/');
    t.lines()
        .filter_map(|l| {
            let p = l.trim().strip_prefix("file:")?;
            let p = PathBuf::from(if cfg!(windows) { p.trim_start_matches("///").replace('/', "\\") } else { p.into() });
            let k = crate::paths::key(&p);
            (k.strip_prefix(under).is_some_and(|r| r.starts_with('/')) && p.exists() && !crate::files::closed(&p)).then_some(p)
        })
        .collect()
}
#[test]
fn questions_to_the_index() {
    let r = Path::new("C:\\Users\\O'Neil\\");
    assert_eq!(named(&["tax".into(), "50%".into()], r), "SELECT TOP 80 System.ItemUrl FROM SystemIndex WHERE SCOPE='file:C:/Users/O''Neil' AND System.FileName LIKE '%tax%' AND System.FileName LIKE '%50[%]%' ORDER BY System.DateModified DESC");
    let q = inside("rent') OR (\"x\"", r, "pdf").unwrap();
    assert!(q.contains("CONTAINS(System.Search.Contents, '\"rent'' OR x\"') AND System.FileExtension = '.pdf'"), "{q}");
    assert!(inside("?!", r, "").is_none() && inside("a", r, "").is_none());
}
