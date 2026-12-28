//! What is inside the .tar.gz of Linux. Only plain files and folders are taken, with names that stay
//! where they are put. Links are left out: its `install.sh` makes the ones it needs.
use std::io::Read;

/// Unpacked, no version comes near this.
const MOST: u64 = 600 << 20;
const FILES: usize = 2000;

#[derive(Debug, PartialEq)]
pub struct File<'a> {
    /// Under the folder that has everything.
    pub path: &'a str,
    pub runs: bool,
    pub content: &'a [u8],
}

pub fn inflate(b: &[u8]) -> Option<Vec<u8>> {
    let mut v = vec![];
    flate2::read::GzDecoder::new(b).take(MOST + 1).read_to_end(&mut v).ok()?;
    (v.len() as u64 <= MOST).then_some(v)
}
/// The files of a .tar that are in the folder `top`: all have to be.
pub fn files<'a>(mut tar: &'a [u8], top: &str) -> Option<Vec<File<'a>>> {
    let mut v: Vec<File> = vec![];
    loop {
        let (head, rest) = tar.split_at_checked(512)?;
        if head.iter().all(|b| *b == 0) {
            return Some(v);
        }
        let sum: u64 = head.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { u64::from(*b) }).sum();
        if octal(&head[148..156])? != sum {
            return None;
        }
        let size = usize::try_from(octal(&head[124..136])?).ok()?;
        let content = rest.get(..size)?;
        tar = rest.get(size.checked_next_multiple_of(512)?..)?;
        let name = text(&head[..100])?;
        match head[156] {
            b'0' | 0 => {
                // The names of the packages are short: one that goes on in another place is not ours.
                if head[345] != 0 || v.len() == FILES {
                    return None;
                }
                let path = name.strip_prefix(top)?.strip_prefix('/').filter(|p| plain(p))?;
                if v.iter().any(|f| f.path == path) {
                    return None;
                }
                v.push(File { path, runs: octal(&head[100..108])? & 0o100 != 0, content });
            }
            // Folders are made for their files.
            b'5' | b'2' => {}
            _ => return None,
        }
    }
}
fn text(b: &[u8]) -> Option<&str> {
    std::str::from_utf8(b.split(|c| *c == 0).next()?).ok()
}
fn octal(b: &[u8]) -> Option<u64> {
    let s = text(b)?.trim_matches(' ');
    if s.is_empty() || !s.bytes().all(|c| (b'0'..=b'7').contains(&c)) {
        return None;
    }
    u64::from_str_radix(s, 8).ok()
}
fn plain(p: &str) -> bool {
    p.split('/').all(|n| !n.is_empty() && !n.starts_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+')))
}

#[cfg(test)]
pub mod testing {
    /// An entry as `tar` writes it.
    pub fn entry(name: &str, kind: u8, mode: u32, b: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..107].copy_from_slice(format!("{mode:07o}").as_bytes());
        h[124..135].copy_from_slice(format!("{:011o}", b.len()).as_bytes());
        h[148..156].fill(b' ');
        h[156] = kind;
        h[257..265].copy_from_slice(b"ustar  \0");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        h.extend_from_slice(b);
        h.resize(h.len().next_multiple_of(512), 0);
        h
    }
    pub fn gzip(tar: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::new(1));
        z.write_all(tar).unwrap();
        z.write_all(&[0; 1024]).unwrap();
        z.finish().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    fn read(t: &[Vec<u8>]) -> Option<Vec<(String, bool, Vec<u8>)>> {
        let b = inflate(&gzip(&t.concat())).unwrap();
        Some(files(&b, "ro-1")?.iter().map(|f| (f.path.into(), f.runs, f.content.into())).collect())
    }
    #[test]
    fn files_and_folders() {
        let v = read(&[entry("ro-1/", b'5', 0o755, b""), entry("ro-1/bin/a", b'0', 0o755, &[7; 700]), entry("ro-1/bin/b", b'2', 0o777, b""), entry("ro-1/LICENSE-x.txt", b'0', 0o644, b"")]).unwrap();
        assert_eq!(v, [("bin/a".into(), true, vec![7; 700]), ("LICENSE-x.txt".into(), false, vec![])]);
    }
    #[test]
    fn what_is_not_ours() {
        for n in ["ro-1/../x", "/ro-1/x", "../x", "ro-1/a/../../x", "ro-1//x", "ro-1/.x", "ro-1", "ro-1/", "ro-10/x", "x", "ro-1/a\\b", "ro-1/a\nb"] {
            assert_eq!(read(&[entry(n, b'0', 0o644, b"x")]), None, "{n}");
        }
        // Hard links, devices, long names: none is made.
        for k in [b'1', b'3', b'4', b'6', b'L', b'x', b'g'] {
            assert_eq!(read(&[entry("ro-1/x", k, 0o644, b"")]), None);
        }
        assert_eq!(read(&[entry("ro-1/x", b'0', 0o644, b"a"), entry("ro-1/x", b'0', 0o644, b"b")]), None, "twice");
        let whole = entry("ro-1/x", b'0', 0o644, &[1; 600]);
        for n in [0, 100, 512, 1000, 1536] {
            assert_eq!(files(&whole[..n], "ro-1"), None, "cut at {n}");
        }
        let mut wrong = whole;
        wrong[0] = b'q';
        assert_eq!(read(&[wrong]), None);
        assert_eq!(inflate(b"no"), None);
    }
}
