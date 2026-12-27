//! The files that somebody else put inside an OpenDocument package and that nothing in the document
//! refers to. They are not opened, nor is anything told from what they have: when a file is saved in
//! its own kind they are copied as they were, byte by byte.
use crate::macros::{entries, is_macro, is_safe, part, MAX_MANIFEST, MAX_XML};
use ooxml::xml::unescape;
use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, Write};

/// What is said when they do not go in the file that is saved.
pub const LOST: &str = "Dentro del archivo había otros que este programa no conoce, y no se han conservado.";

const MAX_ENTRIES: usize = 2_000;
/// Of all of them, without compression.
const MAX_BYTES: u64 = 256 << 20;
/// Of what the document names.
const MAX_NAMED: usize = 200_000;
/// What a document has, in any case: it is read and written again, or belongs to the program that saved it.
/// What signs or encrypts a package is of that one alone, and the buttons and keys of LibreOffice call macros.
const KNOWN: [&str; 18] = ["mimetype", "content.xml", "styles.xml", "meta.xml", "settings.xml", "manifest.rdf", "layout-cache", "versionlist.xml", "encrypted-package", "meta-inf/", "pictures/", "thumbnails/", "objectreplacements/", "configurations2/", "versions/", "fonts/", "media/", "dialogs/"];

/// Whether a name is of none of the parts that a document has.
fn is_strange(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    let of = |k: &str| if k.ends_with('/') { l.starts_with(k) } else { l == *k };
    !l.ends_with('/') && !KNOWN.iter().any(|k| of(k)) && !l.starts_with("basic/") && !l.starts_with("scripts/") && !is_macro(n)
}
fn names(z: &ooxml::Archive) -> Vec<String> {
    (0..z.len()).filter_map(|i| Some(z.name_for_index(i)?.ok()?.to_string())).collect()
}
/// Whether a package may have some, by its names alone. A document may use a file wherever it is, and then
/// it is known: that is seen in `carry`.
pub fn any(file: impl Read + Seek + Send) -> bool {
    let file: Box<dyn ooxml::Font> = Box::new(file);
    ooxml::Archive::new(file).is_ok_and(|z| names(&z).iter().any(|n| is_strange(n)))
}

/// A name as it may be written in a link: with its `%20`.
fn plain(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                o.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, ..) => {
                o.push(c);
                i += 1;
            }
        }
    }
    o
}
/// What an XML refers to, whatever for, without the `./` in front. `None` if it is too much.
fn named(x: &[u8], o: &mut HashSet<Vec<u8>>) -> Option<()> {
    for i in memchr::memmem::find_iter(x, b":href") {
        let rest = x[i + 5..].trim_ascii_start();
        let Some(rest) = rest.strip_prefix(b"=").map(<[u8]>::trim_ascii_start) else { continue };
        let Some(q @ (b'"' | b'\'')) = rest.first() else { continue };
        let Some(end) = memchr::memchr(*q, &rest[1..]) else { continue };
        // Of the web, or of the document itself.
        let v = unescape(&rest[1..1 + end]);
        let v = v.trim_start_matches("./").trim_end_matches('/');
        if v.is_empty() || v.starts_with('#') || v.contains("://") {
            continue;
        }
        if o.len() >= MAX_NAMED {
            return None;
        }
        o.insert(plain(v));
        o.insert(v.as_bytes().to_vec());
    }
    Some(())
}
/// Whether that part, or a folder where it is, is one of those.
fn is_named(n: &str, by: &HashSet<Vec<u8>>) -> bool {
    by.contains(n.as_bytes()) || n.match_indices('/').any(|(i, _)| by.contains(&n.as_bytes()[..i]))
}

/// `to`, just written, with those of `from`, the file it comes from; nothing if there are none. An error if they
/// are too many or something in them is not as it should be: then `to` goes without any.
pub fn carry(from: impl Read + Seek + Send, to: &[u8]) -> Result<Option<Vec<u8>>, String> {
    add(from, to).ok_or_else(|| LOST.into())
}
fn add(from: impl Read + Seek + Send, to: &[u8]) -> Option<Option<Vec<u8>>> {
    let from: Box<dyn ooxml::Font> = Box::new(from);
    let mut a = ooxml::Archive::new(from).ok()?;
    if !names(&a).iter().any(|n| is_strange(n)) {
        return Some(None);
    }
    let mut known = HashSet::new();
    for n in ["content.xml", "styles.xml"] {
        // One without styles is a document too.
        if let Some(x) = part(&mut a, n, MAX_XML) {
            named(&x, &mut known)?;
        }
    }
    let old = String::from_utf8(part(&mut a, "META-INF/manifest.xml", MAX_MANIFEST)?).ok()?;
    // The documents that are inside it, with all they have: one that nobody shows any more is not wanted.
    for (path, kind) in crate::macros::listed(&old) {
        if let Some(p) = path.strip_suffix('/').filter(|p| !p.is_empty() && kind.starts_with("application/vnd.")) {
            known.insert(p.as_bytes().to_vec());
        }
    }
    let mut z = ooxml::archive(to).ok()?;
    let there: HashSet<String> = names(&z).into_iter().map(|n| n.to_lowercase()).collect();
    let (mut which, mut taken, mut total) = (vec![], HashSet::new(), 0u64);
    for i in 0..a.len() {
        let Some(n) = a.name_for_index(i).and_then(|n| Some(n.ok()?.to_string())).filter(|n| is_strange(n) && !is_named(n, &known)) else { continue };
        let e = a.by_index_raw(i).ok()?;
        total = total.saturating_add(e.size().max(e.compressed_size()));
        let usual = matches!(e.compression(), zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated);
        if !usual || e.encrypted() || !is_safe(&n) || there.contains(&n.to_lowercase()) || !taken.insert(n) || taken.len() > MAX_ENTRIES || total > MAX_BYTES {
            return None;
        }
        which.push(i);
    }
    if which.is_empty() {
        return Some(None);
    }
    let manifest = String::from_utf8(part(&mut z, "META-INF/manifest.xml", MAX_MANIFEST)?).ok()?;
    let end = manifest.rfind("</manifest:manifest>")?;
    let manifest = format!("{}{}{}", &manifest[..end], entries(&old, &taken, &[]), &manifest[end..]);
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(to.len() + (1 << 16))));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..z.len() {
        if z.name_for_index(i)?.ok()? == "META-INF/manifest.xml" {
            w.start_file("META-INF/manifest.xml", o).ok()?;
            w.write_all(manifest.as_bytes()).ok()?;
        } else {
            w.raw_copy_file(z.by_index_raw(i).ok()?).ok()?;
        }
    }
    for i in which {
        w.raw_copy_file(a.by_index_raw(i).ok()?).ok()?;
    }
    Some(Some(w.finish().ok()?.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\">";
    fn package(parts: &[(&str, &str, &[u8])]) -> Vec<u8> {
        let lines: String = parts.iter().filter(|p| !p.1.is_empty()).map(|p| format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>", ooxml::xml::escape(p.0), p.1)).collect();
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        for (n, b) in parts.iter().filter(|p| !p.0.ends_with('/')).map(|p| (p.0, p.2)).chain([("META-INF/manifest.xml", format!("{HEAD}{lines}</manifest:manifest>").as_bytes())]) {
            w.start_file(n, o).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
    fn all(b: &[u8]) -> Vec<String> {
        let mut v = names(&ooxml::archive(b).unwrap());
        v.sort();
        v
    }
    const NEW: &[(&str, &str, &[u8])] = &[("mimetype", "", b"x"), ("content.xml", "text/xml", b"<a/>"), ("Pictures/1.png", "image/png", b"new")];

    #[test]
    fn only_what_nobody_knows_goes_on() {
        let content = b"<a xmlns:xlink=\"l\"><b xlink:href=\"./Object 1\"/><b xlink:href='ppt/media/a%20film &amp; more.mp4'/><b xlink:href=\"https://x/Things/odd.bin\"/></a>";
        let old = package(&[
            ("mimetype", "", b"x"),
            ("content.xml", "text/xml", content),
            ("styles.xml", "text/xml", b"<a xmlns:xlink=\"l\"><b xlink:href=\"back/ground.png\"/></a>"),
            ("Things/odd.bin", "application/x-odd", b"\0one\xFF"),
            ("Things/it & that.txt", "", b"two"),
            ("alone.dat", "text/plain", b"three"),
            ("ppt/media/a film & more.mp4", "video/mp4", b"film"),
            ("back/ground.png", "image/png", b"-"),
            ("Object 1/content.xml", "text/xml", b"-"),
            ("Object 2/", "application/vnd.oasis.opendocument.chart", b""),
            ("Object 2/content.xml", "text/xml", b"-"),
            ("Pictures/old.png", "image/png", b"-"),
            ("Thumbnails/thumbnail.png", "image/png", b"-"),
            ("Configurations2/toolbar/x.xml", "", b"-"),
            ("Basic/Standard/M.xml", "text/xml", b"-"),
            ("basic/M.xml", "text/xml", b"-"),
            ("META-INF/documentsignatures.xml", "", b"-"),
            ("META-INF/odd.xml", "", b"-"),
        ]);
        assert!(any(Cursor::new(&old)));
        let b = carry(Cursor::new(&old), &package(NEW)).unwrap().unwrap();
        assert_eq!(all(&b), ["META-INF/manifest.xml", "Pictures/1.png", "Things/it & that.txt", "Things/odd.bin", "alone.dat", "content.xml", "mimetype"]);
        let mut z = ooxml::archive(&b).unwrap();
        assert_eq!(z.name_for_index(0).unwrap().unwrap(), "mimetype");
        assert_eq!(part(&mut z, "Things/odd.bin", 100).unwrap(), b"\0one\xFF");
        let m = String::from_utf8(part(&mut z, "META-INF/manifest.xml", 10_000).unwrap()).unwrap();
        assert!(ooxml::tree::Tree::read(m.as_bytes()).unwrap().is_well_formed(), "{m}");
        for line in ["full-path=\"Things/odd.bin\" manifest:media-type=\"application/x-odd\"", "full-path=\"Things/it &amp; that.txt\" manifest:media-type=\"\"", "full-path=\"Pictures/1.png\""] {
            assert_eq!(m.matches(line).count(), 1, "{line}: {m}");
        }
        // Saved again and again, there is one of each.
        assert_eq!(all(&carry(Cursor::new(&b), &package(NEW)).unwrap().unwrap()), all(&b));
        // With none, nothing is written again.
        assert_eq!(carry(Cursor::new(package(NEW)), &package(NEW)), Ok(None));
    }
    #[test]
    fn what_is_not_as_it_should_be_does_not_go() {
        for bad in ["../out", "a/../b", "/etc/x", "C:\\x", "a//b", "pictures.x\n"] {
            let old = package(&[NEW[0], NEW[1], (bad, "", b"-")]);
            assert_eq!(carry(Cursor::new(old), &package(NEW)), Err(LOST.into()), "{bad}");
        }
        // One that the new file has too: it is not known which one is good.
        let new = package(&[NEW[0], NEW[1], ("Alone.dat", "", b"-")]);
        assert!(carry(Cursor::new(package(&[NEW[0], NEW[1], ("alone.dat", "", b"-")])), &new).is_err());
        let many: Vec<(String, Vec<u8>)> = (0..=MAX_ENTRIES).map(|i| (format!("x/{i}"), vec![])).collect();
        let many: Vec<_> = NEW.iter().copied().chain(many.iter().map(|(n, b)| (&**n, "", &**b))).collect();
        assert!(carry(Cursor::new(package(&many)), &package(NEW)).is_err());
        assert!(!any(Cursor::new(b"no package")) && carry(Cursor::new(b"no package"), &package(NEW)).is_err());
    }
}
