//! The versions an OpenDocument file keeps of itself, as LibreOffice does: each one a whole document in
//! `Versions/`, with its author, date and comment in `VersionList.xml`.
use ooxml::tree::{Child, Tree};
use ooxml::xml::escape;
use std::collections::HashSet;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

/// The ones a file has could not be copied to the new one.
pub const LOST: &str = "Las versiones que guarda el documento no se han podido conservar.";
/// They are left behind in another format.
pub const NOTICE: &str = "Las versiones anteriores que guarda el documento solo se conservan en su mismo formato de OpenDocument.";
const DAMAGED: &str = "La lista de versiones del documento está dañada.";

const LIST: &str = "VersionList.xml";
const FOLDER: &str = "Versions/";
const MANIFEST: &str = "META-INF/manifest.xml";
/// Of the list, and of one version once inflated.
const MAX_LIST: u64 = 4 << 20;
const MAX_VERSION: u64 = 512 << 20;
const MAX_MANIFEST: u64 = 16 << 20;
/// Versions that are shown. All of them stay in the file, whatever they are.
pub const MOST: usize = 1_000;
/// Letters of a comment.
const MAX_COMMENT: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Version {
    /// Its part in `Versions/`.
    pub name: String,
    pub comment: String,
    pub author: String,
    /// `2026-01-31T10:20:30`, local time.
    pub date: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The document as it is now. The name is given here.
    Add(Version),
    Remove(String),
}

fn is_version(n: &str) -> bool {
    n == LIST || n.starts_with(FOLDER)
}
fn names<'a>(z: &'a ooxml::Archive) -> impl Iterator<Item = (usize, String)> + 'a {
    (0..z.len()).filter_map(|i| Some((i, z.name_for_index(i)?.ok()?.to_string())))
}
fn part(z: &mut ooxml::Archive, n: &str, max: u64) -> Option<Vec<u8>> {
    let mut v = vec![];
    z.by_name(n).ok()?.take(max + 1).read_to_end(&mut v).ok()?;
    (v.len() as u64 <= max).then_some(v)
}

/// Whether a file has any.
pub fn any(file: impl Read + Seek + Send) -> bool {
    let file: Box<dyn ooxml::Font> = Box::new(file);
    ooxml::Archive::new(file).is_ok_and(|z| names(&z).any(|(_, n)| is_version(&n)))
}

/// Those of a document, as they were made; whether there are more than `MOST`.
pub fn list(b: &[u8]) -> Result<(Vec<Version>, bool), String> {
    let mut z = ooxml::archive(b).map_err(|e| e.to_string())?;
    let mut there: HashSet<String> = names(&z).map(|x| x.1).collect();
    if !there.contains(LIST) {
        return Ok((vec![], false));
    }
    let t = part(&mut z, LIST, MAX_LIST).and_then(|x| Tree::read(&x).ok()).ok_or(DAMAGED)?;
    // One that is not in the file, or said twice, is nothing.
    let mut v = t.root.elems().filter(|e| e.is("version-entry")).filter_map(|e| {
        let get = |k| e.attr(k).unwrap_or_default();
        let name = get("title");
        let short = |s: String| s.chars().take(MAX_COMMENT).collect::<String>();
        there.remove(&format!("{FOLDER}{name}")).then(|| Version { name, comment: short(get("comment")), author: short(get("creator")), date: short(get("date-time")) })
    });
    let first: Vec<Version> = v.by_ref().take(MOST).collect();
    let more = v.next().is_some();
    Ok((first, more))
}

/// The document one of them is.
pub fn open(b: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let mut z = ooxml::archive(b).map_err(|e| e.to_string())?;
    part(&mut z, &format!("{FOLDER}{name}"), MAX_VERSION).ok_or_else(|| "Esta versión no se puede leer.".into())
}

/// `b` without the parts that are not wanted and with some more, which take the place of those with their name.
/// The others go as they are, byte by byte. The signatures were of what it was before.
fn rewrite(b: &[u8], stays: impl Fn(&str) -> bool, new: &[(String, Vec<u8>)], from: Option<(&mut ooxml::Archive, &[(usize, String)])>) -> Result<Vec<u8>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = ooxml::archive(b).map_err(|e| bad(&e))?;
    let taken = from.as_ref().map_or(&[][..], |f| f.1);
    let come: HashSet<&str> = new.iter().map(|n| &*n.0).chain(taken.iter().map(|n| &*n.1)).collect();
    let goes = |n: &str| !stays(n) || come.contains(n);
    let old = part(&mut z, MANIFEST, MAX_MANIFEST).ok_or(DAMAGED)?;
    let mut manifest = Tree::read(&old).map_err(|e| bad(&e))?;
    manifest.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("file-entry") && e.attr("full-path").is_some_and(|n| goes(&n))));
    let mut said: Vec<&&str> = come.iter().filter(|n| !n.ends_with('/')).collect();
    said.sort();
    for n in said {
        let mut e = manifest.new("manifest:file-entry");
        e.set_attr("manifest:full-path", n);
        e.set_attr("manifest:media-type", "");
        manifest.root.children.push(Child::E(e));
    }
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(b.len() + (1 << 16))));
    let op = zip::write::SimpleFileOptions::default();
    let put = |w: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8], how| w.start_file(n, op.compression_method(how)).and_then(|()| Ok(w.write_all(b)?)).map_err(|e| bad(&e));
    let all: Vec<(usize, String)> = names(&z).collect();
    for (i, n) in all {
        if n == MANIFEST {
            put(&mut w, MANIFEST, &manifest.write(), zip::CompressionMethod::Deflated)?;
        } else if !goes(&n) && !(n.starts_with("META-INF/") && n.ends_with("signatures.xml")) {
            w.raw_copy_file(z.by_index_raw(i).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
        }
    }
    if let Some((a, which)) = from {
        for (i, _) in which {
            w.raw_copy_file(a.by_index_raw(*i).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
        }
    }
    for (n, b) in new {
        // A version is a package, already deflated.
        put(&mut w, n, b, if n == LIST { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored })?;
    }
    Ok(w.finish().map_err(|e| bad(&e))?.into_inner())
}

/// `to`, just written, with the versions of `from`, the file it comes from: all of them, listed or not.
pub fn carry(from: impl Read + Seek + Send, to: &[u8]) -> Result<Vec<u8>, String> {
    let mut from: Box<dyn ooxml::Font> = Box::new(from);
    let size = from.seek(SeekFrom::End(0)).map_err(|_| LOST)?;
    let mut a = ooxml::Archive::new(from).map_err(|_| LOST)?;
    let which: Vec<(usize, String)> = names(&a).filter(|(_, n)| is_version(n)).collect();
    let (mut seen, mut total) = (HashSet::new(), 0u64);
    for (i, n) in &which {
        // Parts that share their bytes would make a big file of a small one.
        total = total.saturating_add(a.by_index_raw(*i).map_err(|_| LOST)?.compressed_size());
        if total > size || !seen.insert(n) {
            return Err(LOST.into());
        }
    }
    rewrite(to, |n| !is_version(n), &[], Some((&mut a, &which))).map_err(|_| LOST.into())
}

/// The document with one version more or less.
pub fn change(b: &[u8], c: &Change) -> Result<Vec<u8>, String> {
    let mut z = ooxml::archive(b).map_err(|e| e.to_string())?;
    let there: HashSet<String> = names(&z).map(|x| x.1).collect();
    let mut t = match there.contains(LIST) {
        true => part(&mut z, LIST, MAX_LIST).and_then(|x| Tree::read(&x).ok()).ok_or(DAMAGED)?,
        false => Tree::read(EMPTY.as_bytes()).map_err(|e| e.to_string())?,
    };
    match c {
        Change::Add(v) => {
            let name = (1..).map(|n| format!("Version{n}")).find(|n| !there.contains(&format!("{FOLDER}{n}"))).unwrap_or_default();
            let short = |s: &str| escape(&s.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_COMMENT).collect::<String>()).replace('\n', "&#10;");
            // With its own namespaces: those of the list may have other prefixes.
            let line = format!(
                "<VL:version-list {SPACES}><VL:version-entry {SPACES} VL:title=\"{name}\" VL:comment=\"{}\" VL:creator=\"{}\" dc:date-time=\"{}\"/></VL:version-list>",
                short(&v.comment),
                short(&v.author),
                short(&v.date)
            );
            let one = Tree::read(line.as_bytes()).map_err(|e| e.to_string())?;
            t.root.children.extend(one.root.children);
            let now = rewrite(b, |n| !is_version(n), &[], None)?;
            rewrite(b, |_| true, &[(LIST.into(), t.write()), (format!("{FOLDER}{name}"), now)], None)
        }
        Change::Remove(name) => {
            let n = format!("{FOLDER}{name}");
            t.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("version-entry") && e.attr("title").as_deref() == Some(name)));
            // Without any left, the file is one that never had them.
            if t.root.elems().next().is_none() && !there.iter().any(|x| x.starts_with(FOLDER) && *x != n && x != FOLDER) {
                return rewrite(b, |n| !is_version(n), &[], None);
            }
            rewrite(b, |x| x != n, &[(LIST.into(), t.write())], None)
        }
    }
}
const SPACES: &str = "xmlns:VL=\"http://openoffice.org/2001/versions-list\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";
const EMPTY: &str = "<VL:version-list xmlns:VL=\"http://openoffice.org/2001/versions-list\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"/>";

#[cfg(test)]
mod tests {
    use super::*;

    fn package(text: &str) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        let manifest = "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/></manifest:manifest>";
        for (n, s) in [("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", text), (MANIFEST, manifest), ("META-INF/documentsignatures.xml", "<x/>")] {
            w.start_file(n, o.compression_method(zip::CompressionMethod::Stored)).unwrap();
            w.write_all(s.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
    fn text(b: &[u8]) -> String {
        String::from_utf8(part(&mut ooxml::archive(b).unwrap(), "content.xml", 100).unwrap()).unwrap()
    }
    fn add(b: &[u8], comment: &str) -> Vec<u8> {
        change(b, &Change::Add(Version { comment: comment.into(), author: "Ann".into(), date: "2026-01-31T10:20:30".into(), ..Default::default() })).unwrap()
    }

    #[test]
    fn added_opened_carried_and_removed() {
        assert!(!any(Cursor::new(package("a"))));
        let one = add(&package("one"), "A <b> & \"c\"");
        let two = add(&carry(Cursor::new(&one), &package("two")).unwrap(), "second");
        let (v, more) = list(&two).unwrap();
        assert!(!more && any(Cursor::new(&two)));
        assert_eq!(v.iter().map(|v| (&*v.name, &*v.comment)).collect::<Vec<_>>(), [("Version1", "A <b> & \"c\""), ("Version2", "second")]);
        assert_eq!((&*v[0].author, &*v[0].date), ("Ann", "2026-01-31T10:20:30"));
        // Each one is a whole document that has no others inside.
        let first = open(&two, "Version1").unwrap();
        assert_eq!((text(&first), text(&open(&two, "Version2").unwrap()), any(Cursor::new(&first))), ("one".into(), "two".into(), false));
        assert!(open(&two, "../content.xml").is_err());
        // The name of one that is gone is used again, and never that of one that is there.
        let less = change(&two, &Change::Remove("Version1".into())).unwrap();
        assert_eq!(list(&less).unwrap().0.len(), 1);
        let back = add(&less, "third");
        assert_eq!(list(&back).unwrap().0.iter().map(|v| v.name.clone()).collect::<Vec<_>>(), ["Version2", "Version1"]);
        let manifest = part(&mut ooxml::archive(&back).unwrap(), MANIFEST, 9999).unwrap();
        let manifest = String::from_utf8(manifest).unwrap();
        for n in [LIST, "Versions/Version1", "Versions/Version2"] {
            assert_eq!(manifest.matches(&format!("\"{n}\"")).count(), 1, "{n} in {manifest}");
        }
        let none = change(&less, &Change::Remove("Version2".into())).unwrap();
        assert!(!any(Cursor::new(&none)));
    }

    #[test]
    fn a_damaged_list_is_kept_and_not_changed() {
        let b = add(&package("one"), "first");
        let broken = rewrite(&b, |_| true, &[(LIST.into(), b"<no".to_vec())], None).unwrap();
        assert!(list(&broken).is_err() && change(&broken, &Change::Remove("Version1".into())).is_err());
        let kept = carry(Cursor::new(&broken), &package("two")).unwrap();
        assert_eq!(text(&open(&kept, "Version1").unwrap()), "one");
        assert_eq!(part(&mut ooxml::archive(&kept).unwrap(), LIST, 99).unwrap(), b"<no");
    }
}
