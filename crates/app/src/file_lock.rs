//! The file that LibreOffice leaves beside a document while it has it open, `.~lock.NAME#`: whose it is.
//! Only read: none is written here.
use std::io::Read;
use std::path::Path;

/// More than any of them takes.
const MOST: u64 = 4096;

/// Who has the document open in LibreOffice: name and computer.
pub fn holder(path: &Path) -> Option<String> {
    let mut name = std::ffi::OsString::from(".~lock.");
    name.push(path.file_name()?);
    name.push("#");
    let lock = path.with_file_name(name);
    // Only a file: opening something else could wait forever.
    std::fs::symlink_metadata(&lock).ok().filter(|m| m.is_file())?;
    let mut b = vec![];
    std::fs::File::open(lock).ok()?.take(MOST).read_to_end(&mut b).ok()?;
    said(&String::from_utf8_lossy(&b))
}
/// The characters that change the direction of the text: they would turn the message around.
fn turns(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
/// `name,login,computer,date,profile;`, with a backslash before the commas of each.
fn said(s: &str) -> Option<String> {
    let mut v = vec![String::new()];
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match x {
            ',' => v.push(String::new()),
            ';' => break,
            _ => {
                let x = if x == '\\' { c.next().unwrap_or(' ') } else { x };
                if let Some(f) = v.last_mut().filter(|f| f.len() < 60) {
                    f.push(if x.is_control() || turns(x) { ' ' } else { x });
                }
            }
        }
    }
    let field = |i: usize| v.get(i).map(|s| s.trim()).filter(|s| !s.is_empty());
    match (field(0).or(field(1)), field(2)) {
        (Some(who), Some(at)) => Some(format!("{who}, {at}")),
        (one, other) => one.or(other).map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whose_it_is() {
        assert_eq!(said("Ana\\, Ruiz,ana,pc1,23.12.2026 10:00,file:///home/ana/x;").as_deref(), Some("Ana, Ruiz, pc1"));
        assert_eq!(said(",ana,pc1,,;").as_deref(), Some("ana, pc1"));
        assert_eq!(said(",,,;"), None);
        assert_eq!(said(""), None);
        assert!(said(&"\u{202e}x\n,\\".repeat(500)).is_some_and(|s| s.len() < 140 && !s.contains('\n') && !s.contains(turns)));
        assert_eq!(said("A\u{2067}na\u{2069},,p\u{202a}c;").as_deref(), Some("A na, p c"));
        let d = testdir::TempDir::new("file-lock");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("año 1.odt");
        assert_eq!(holder(&p), None);
        std::fs::write(d.join(".~lock.año 1.odt#"), "Ana,ana,pc1,,;").unwrap();
        assert_eq!(holder(&p).as_deref(), Some("Ana, pc1"));
        assert_eq!(holder(&d.join("otro.odt")), None);
    }
}
