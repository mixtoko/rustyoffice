//! What `catalog.rs` found in each font file, kept between sessions: reading the names of all of
//! them takes seconds the first time after the computer starts. It only saves reading: which
//! files there are is always looked up in the folders, and a path that is only here is never used.
//! With anything unexpected the whole file is ignored and written again.
use crate::catalog::{Entry, MAX};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The version of the program too: another one may read the fonts in another way.
/// 1.0.0-rc.1 is not 1.0.0, which Cargo's version does not tell.
const VERSION: &str = match option_env!("RUSTYOFFICE_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
fn header() -> Vec<u8> {
    format!("RustyOffice fonts 1 {VERSION}\n").into_bytes()
}
/// Of the whole file, in bytes.
const MAX_SIZE: usize = 4 << 20;
/// Of a path or a name, in bytes.
const MAX_TEXT: usize = 4096;
/// Of fonts in one file.
pub const MAX_FONTS: usize = 256;

/// Size and date (seconds and nanoseconds) of a file: with others, it is read again.
pub type Stamp = (u64, u64, u32);
pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((m.len(), t.as_secs(), t.subsec_nanos()))
}

/// By path. Without fonts, for the files that have none that can be used.
pub type Known = HashMap<String, (Stamp, Vec<Entry>)>;

/// The bytes of the file, if there is one of a reasonable size.
pub fn load(p: &Path) -> Option<Vec<u8>> {
    if !std::fs::metadata(p).ok()?.is_file() {
        return None;
    }
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(MAX_SIZE as u64 + 1).read_to_end(&mut b).ok()?;
    (b.len() <= MAX_SIZE).then_some(b)
}

fn sum(b: &[u8]) -> [u8; 4] {
    let mut c = flate2::Crc::new();
    c.update(b);
    c.sum().to_le_bytes()
}

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn number(&mut self, n: usize) -> Option<u64> {
        Some(self.take(n)?.iter().rev().fold(0, |v, b| v << 8 | *b as u64))
    }
    fn text(&mut self) -> Option<String> {
        let n = self.number(2)? as usize;
        (n <= MAX_TEXT).then(|| self.take(n))?.and_then(|b| std::str::from_utf8(b).ok()).map(String::from)
    }
}

/// `None` if there is anything odd.
pub fn parse(b: &[u8]) -> Option<Known> {
    let (b, end) = b.split_at_checked(b.len().checked_sub(4)?)?;
    let mut b = Bytes(b.strip_prefix(&header()[..]).filter(|_| sum(b) == end)?);
    let mut known = Known::new();
    let mut total = 0;
    while !b.0.is_empty() {
        let path = b.text().filter(|p| !p.is_empty())?;
        let stamp = (b.number(8)?, b.number(8)?, b.number(4)? as u32);
        let n = b.number(2)? as usize;
        total += n;
        if n > MAX_FONTS || total > MAX || known.len() >= MAX {
            return None;
        }
        let mut list = vec![];
        for _ in 0..n {
            let (family, alias) = (b.text()?, b.text()?);
            let (index, weight, italic) = (b.number(1)? as u32, b.number(2)? as i32, b.number(1)?);
            let e = Entry { family, alias: Some(alias).filter(|a| !a.is_empty()), path: path.clone(), index, weight, italic: italic == 1 };
            if italic > 1 || !fits(&e) {
                return None;
            }
            list.push(e);
        }
        if known.insert(path, (stamp, list)).is_some() {
            return None;
        }
    }
    Some(known)
}

fn fits(e: &Entry) -> bool {
    let name = |n: &str| !n.trim().is_empty() && n.len() <= MAX_TEXT;
    name(&e.family) && e.alias.as_deref().is_none_or(name) && e.index < MAX_FONTS as u32 && (0..=1000).contains(&e.weight)
}

/// The file being made.
pub struct Fresh {
    b: Vec<u8>,
    total: usize,
}
impl Fresh {
    pub fn new() -> Self {
        Fresh { b: header(), total: 0 }
    }
    /// What `parse` would not take is left out, and read again every time.
    pub fn add(&mut self, path: &str, s: Stamp, list: &[Entry]) {
        if path.is_empty() || path.len() > MAX_TEXT || list.len() > MAX_FONTS || self.total + list.len() > MAX || !list.iter().all(fits) {
            return;
        }
        self.total += list.len();
        self.text(path);
        self.b.extend(s.0.to_le_bytes());
        self.b.extend(s.1.to_le_bytes());
        self.b.extend(s.2.to_le_bytes());
        self.b.extend((list.len() as u16).to_le_bytes());
        for e in list {
            self.text(&e.family);
            self.text(e.alias.as_deref().unwrap_or(""));
            self.b.push(e.index as u8);
            self.b.extend((e.weight as u16).to_le_bytes());
            self.b.push(e.italic as u8);
        }
    }
    fn text(&mut self, s: &str) {
        self.b.extend((s.len() as u16).to_le_bytes());
        self.b.extend(s.as_bytes());
    }
    /// `None` if it is the same as before, or too large.
    pub fn end(mut self, old: &[u8]) -> Option<Vec<u8>> {
        self.b.extend(sum(&self.b));
        (self.b != old && self.b.len() <= MAX_SIZE).then_some(self.b)
    }
}

/// Removes what was left by programs that ended while writing. A recent one may be in use.
fn clear(dir: &Path) {
    let Ok(l) = std::fs::read_dir(dir) else { return };
    for e in l.take(1000).flatten() {
        let ours = e.file_name().to_str().is_some_and(|n| n.starts_with(".fonts.") && n.ends_with(".tmp"));
        if ours && e.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 3600))) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// With a file of its own that then takes the place of the other, as another window may be
/// reading or writing it. If it cannot be written nothing happens: it is only slower next time.
pub fn save(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let dir = p.parent().unwrap_or(p);
    let mut d = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut d, 0o700);
    d.recursive(true).create(dir)?;
    clear(dir);
    let own = dir.join(format!(".fonts.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&own);
    let r = std::fs::File::create_new(&own).and_then(|mut f| f.write_all(b)).and_then(|_| std::fs::rename(&own, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&own);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, family: &str, index: u32) -> Entry {
        Entry { family: family.into(), alias: (index == 1).then(|| "alias ñ".into()), path: path.into(), index, weight: 700, italic: index == 1 }
    }
    fn sample() -> Vec<u8> {
        let mut f = Fresh::new();
        f.add("/a/one.ttc", (5, 1_700_000_000, 123_456_789), &[entry("/a/one.ttc", "One", 0), entry("/a/one.ttc", "Óne", 1)]);
        f.add("/a/broken.ttf", (0, 0, 0), &[]);
        f.end(&[]).unwrap()
    }
    /// The same bytes with their sum put right.
    fn signed(mut b: Vec<u8>) -> Vec<u8> {
        let n = b.len() - 4;
        let s = sum(&b[..n]);
        b[n..].copy_from_slice(&s);
        b
    }
    #[test]
    fn there_and_back() {
        let k = parse(&sample()).unwrap();
        assert_eq!(k.len(), 2);
        assert_eq!(k["/a/one.ttc"], ((5, 1_700_000_000, 123_456_789), vec![entry("/a/one.ttc", "One", 0), entry("/a/one.ttc", "Óne", 1)]));
        assert_eq!(k["/a/broken.ttf"], ((0, 0, 0), vec![]));
        let mut f = Fresh::new();
        f.add("/a/one.ttc", k["/a/one.ttc"].0, &k["/a/one.ttc"].1);
        f.add("/a/broken.ttf", (0, 0, 0), &[]);
        assert!(f.end(&sample()).is_none(), "nothing changed: nothing to write");
    }
    #[test]
    fn cut_or_changed_it_is_ignored() {
        let b = sample();
        for n in 0..b.len() {
            assert!(parse(&b[..n]).is_none(), "cut at {n}");
            if n >= 4 {
                // Cut where an entry ends, and signed, it is a good one.
                let _ = parse(&signed(b[..n].to_vec()));
            }
            for x in [1, 0x7F, 0x80, 0xFF] {
                let mut c = b.clone();
                c[n] ^= x;
                assert!(parse(&c).is_none(), "byte {n} with {x:#x}");
                // Even with the right sum there is nothing out of range.
                for (path, (_, l)) in parse(&signed(c)).unwrap_or_default() {
                    assert!(l.iter().all(|e| fits(e) && e.path == path));
                }
            }
        }
        let mut long = b.clone();
        long.push(0);
        assert!(parse(&long).is_none() && parse(&signed(long)).is_none());
    }
    #[test]
    fn out_of_range() {
        let one = |path: &str, e: Entry| {
            let mut f = Fresh::new();
            f.add(path, (1, 1, 1), &[e]);
            parse(&f.end(&[]).unwrap()).unwrap().len()
        };
        assert_eq!(one("/a", entry("/a", "A", 255)), 1);
        assert_eq!(one("/a", entry("/a", "A", 256)), 0);
        assert_eq!(one("/a", Entry { weight: 1001, ..entry("/a", "A", 0) }), 0);
        assert_eq!(one("/a", Entry { weight: -1, ..entry("/a", "A", 0) }), 0);
        assert_eq!(one("/a", entry("/a", " ", 0)), 0);
        assert_eq!(one("/a", entry("/a", &"A".repeat(MAX_TEXT + 1), 0)), 0);
        assert_eq!(one(&"a".repeat(MAX_TEXT + 1), entry("/a", "A", 0)), 0);
        // Twice the same path, too many fonts in one, too many in all.
        let mut f = Fresh::new();
        f.add("/a", (1, 1, 1), &[]);
        f.add("/a", (1, 1, 1), &[]);
        assert!(parse(&f.end(&[]).unwrap()).is_none());
        let many: Vec<_> = (0..MAX_FONTS + 1).map(|_| entry("/a", "A", 0)).collect();
        let mut f = Fresh::new();
        f.add("/a", (1, 1, 1), &many);
        assert_eq!(f.b, header());
        for i in 0..MAX / MAX_FONTS + 5 {
            f.add(&format!("/{i}"), (1, 1, 1), &many[1..]);
        }
        assert_eq!(parse(&f.end(&[]).unwrap()).unwrap().len(), MAX / MAX_FONTS);
        // Past the limit of size it is neither written nor read.
        let mut f = Fresh::new();
        f.b.resize(MAX_SIZE, 0);
        assert!(f.end(&[]).is_none());
        let d = testdir::TempDir::new("font-cache-size");
        std::fs::write(d.join("fonts"), vec![0; MAX_SIZE + 1]).unwrap();
        assert!(load(&d.join("fonts")).is_none() && load(&d).is_none() && load(&d.join("none")).is_none());
    }
    #[test]
    fn what_others_left_is_removed() {
        let d = testdir::TempDir::new("font-cache-left");
        let hours = |n: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(n * 3600);
        for (name, age) in [(".fonts.1.tmp", 2), (".fonts.2.tmp", 0), (".fonts.3", 2), ("fonts.4.tmp", 2), (".other.5.tmp", 2)] {
            std::fs::File::create(d.join(name)).unwrap().set_modified(hours(age)).unwrap();
        }
        std::fs::create_dir(d.join(".fonts.6.tmp")).unwrap();
        save(&d.join("fonts"), b"x").unwrap();
        let mut v: Vec<_> = std::fs::read_dir(&*d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        v.sort();
        assert_eq!(v, [".fonts.2.tmp", ".fonts.3", ".fonts.6.tmp", ".other.5.tmp", "fonts", "fonts.4.tmp"]);
    }
    #[test]
    fn it_is_replaced_whole() {
        let d = testdir::TempDir::new("font-cache-save");
        let p = d.join("new/folder/fonts");
        save(&p, b"one").unwrap();
        save(&p, b"two").unwrap();
        assert_eq!(load(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        // Where it cannot be written, an error and nothing left behind.
        std::fs::create_dir_all(d.join("busy/fonts/x")).unwrap();
        assert!(save(&d.join("busy/fonts"), b"x").is_err());
        assert_eq!(std::fs::read_dir(d.join("busy")).unwrap().count(), 1);
        assert!(save(&p.join("under-a-file"), b"x").is_err());
    }
}
