//! Paths of other workbooks: as a file keeps them, as they are shown and as they are compared.
//! Only text: nothing here looks at the disk.
use std::path::{Component, Path, PathBuf};

fn is_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b.get(2), None | Some(b'/' | b'\\'))
}
fn is_url(s: &str) -> bool {
    s.get(..5).is_some_and(|h| h.eq_ignore_ascii_case("file:"))
}
/// `%20` and the like, once. What is not text afterwards stays as it was.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        if let (b'%', Some(h), Some(l)) = (b[i], hex(i + 1), hex(i + 2)) {
            o.push((h * 16 + l) as u8);
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(o).unwrap_or_else(|_| s.to_string())
}
fn encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b'(' | b')' | b'+' | b',' | b'=' | b'@' | b'!' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// The path of a target, with `/` between folders. A server or another scheme stays as written.
fn path_of(target: &str) -> String {
    let t = target.trim();
    // After it there is a place inside of the file.
    let t = t.split('#').next().unwrap_or(t);
    if !is_url(t) {
        let scheme = t.split(['/', '\\']).next().is_some_and(|h| h.contains(':')) && !is_drive(t);
        return if scheme { t.into() } else { decode(t).replace('\\', "/") };
    }
    let p = decode(&t[5..]).replace('\\', "/");
    // `file:///folder/x`, `file:/folder/x` and `file://localhost/folder/x`.
    let p = match p.strip_prefix("//") {
        Some(r) => match r.split_once('/') {
            Some((host, rest)) if host.is_empty() || host.eq_ignore_ascii_case("localhost") => format!("/{rest}"),
            _ => p,
        },
        None => p,
    };
    match p.strip_prefix('/') {
        Some(r) if is_drive(r) => r.into(),
        _ => p,
    }
}
/// Whether that target or path is of another computer, or of something that is not a file.
pub fn is_network(target: &str) -> bool {
    let p = path_of(target);
    p.starts_with("//") || p.split('/').any(|n| matches!(n, "gvfs" | ".gvfs")) || !is_drive(&p) && p.split('/').next().is_some_and(|h| h.contains(':'))
}
/// Whether it does not hang from another folder. `/folder/x`, as other systems write it, is not
/// absolute in Windows, that misses its drive, and it has to be kept as it came.
pub(super) fn from_root(p: &Path) -> bool {
    p.has_root() || is_drive(&p.to_string_lossy())
}
/// Folder, with its last bar, and name.
pub(super) fn shown(target: &str) -> (String, String) {
    let p = path_of(target);
    let k = p.rfind('/').map_or(0, |k| k + 1);
    (p[..k].into(), p[k..].into())
}

/// Without `.` nor `..`, as far as the text alone says.
fn plain(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(o.components().next_back(), Some(Component::Normal(_))) {
                    // Above the root there is nothing; above a relative one it is not known.
                    if !o.has_root() {
                        o.push("..");
                    }
                } else {
                    o.pop();
                }
            }
            c => o.push(c),
        }
    }
    o
}
/// What tells one workbook from another.
fn compared(p: &str, folder: Option<&Path>) -> String {
    let q = Path::new(p);
    let q = if from_root(q) { q.to_path_buf() } else { folder.map_or_else(|| q.to_path_buf(), |f| f.join(q)) };
    let s = plain(&q).to_string_lossy().replace('\\', "/");
    if cfg!(windows) { s.to_lowercase() } else { s }
}
pub(super) fn key(typed: &str, folder: Option<&Path>) -> String {
    if is_url(typed) { key_of_target(typed, folder) } else { compared(&typed.trim().replace('\\', "/"), folder) }
}
pub(super) fn key_of_target(target: &str, folder: Option<&Path>) -> String {
    compared(&path_of(target), folder)
}

/// The path that somebody typed or chose, as the file keeps it: relative if it hangs from the
/// folder of this workbook.
pub(super) fn to_target(typed: &str, folder: Option<&Path>) -> Result<String, String> {
    let t = typed.trim();
    let p = if is_url(t) { path_of(t) } else { t.replace('\\', "/") };
    if p.is_empty() || p.len() > 4096 || p.ends_with('/') || p.chars().any(char::is_control) {
        return Err("Ese no es el nombre de un libro".into());
    }
    if is_network(&encode(&p).replace("%3A", ":")) {
        return Err("Solo se leen libros de este equipo, no de la red".into());
    }
    let q = plain(Path::new(&p));
    if !from_root(&q) {
        return Ok(encode(&q.to_string_lossy().replace('\\', "/")));
    }
    if let Some(r) = folder.and_then(|f| q.strip_prefix(plain(f)).ok()) {
        return Ok(encode(&r.to_string_lossy().replace('\\', "/")));
    }
    let s = q.to_string_lossy().replace('\\', "/");
    Ok(if is_drive(&s) { format!("file:///{}{}", &s[..2], encode(&s[2..])) } else { format!("file://{}", encode(&s)) })
}
/// A relative target of a file in `from`, for the same file in `to`.
pub(super) fn rebase(target: &str, from: &Path, to: &Path) -> Option<String> {
    let p = path_of(target);
    if is_network(target) || p.starts_with('/') || is_drive(&p) || p.is_empty() {
        return None;
    }
    to_target(&from.join(&p).to_string_lossy(), Some(to)).ok()
}
