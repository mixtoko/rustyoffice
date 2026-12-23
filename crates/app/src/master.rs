//! Opens a master document (`.odm`) with its chapters in their places. They are other files, and
//! the master comes from outside: only those next to it, or in the folders below, are opened, and
//! never an address of the network. It is read only: the result is saved as another document.
use odf::text::{chapter_mark, Chapter};
use std::path::{Component, Path, PathBuf};

const MAX_CHAPTERS: usize = 300;
/// Of all the chapters together, as they are and turned into DOCX: a small file may give a big one,
/// and a master may name it many times.
const MAX_BYTES: u64 = 500 << 20;
/// Named in a warning.
const NAMED: usize = 8;

/// Whether a file is a master document, by its content or by its name.
pub fn is_master(p: &Path) -> bool {
    use std::io::Read;
    let mut begin = vec![];
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("odm")) || std::fs::File::open(p).and_then(|f| f.take(512).read_to_end(&mut begin)).is_ok() && odf::text::is_master(&begin)
}

fn decoded(s: &str) -> Option<String> {
    let mut o = vec![];
    let mut b = s.bytes();
    while let Some(c) = b.next() {
        if c == b'%' {
            let n = [b.next()?, b.next()?];
            o.push(u8::from_str_radix(std::str::from_utf8(&n).ok()?, 16).ok()?);
        } else {
            o.push(c);
        }
    }
    String::from_utf8(o).ok()
}
/// The place of a chapter from the folder of the master, if it does not leave it. Nothing on the
/// disk is looked at: an address of the network must not even be asked for.
fn inside(folder: &Path, href: &str) -> Option<PathBuf> {
    let s = decoded(href)?;
    if s.contains(['\\', '\0']) || s.chars().any(char::is_control) {
        return None;
    }
    let s = match s.strip_prefix("file://") {
        // Written whole: it has to begin as the folder does.
        Some(whole) => {
            let whole = if cfg!(windows) { whole.strip_prefix('/')? } else { whole };
            let folder = folder.to_str()?.trim_start_matches(r"\\?\").replace('\\', "/");
            whole.strip_prefix(folder.trim_end_matches('/'))?.strip_prefix('/')?.to_string()
        }
        // From inside the package, what is next to it is one folder up.
        None => s.strip_prefix("../").unwrap_or(&s).to_string(),
    };
    if s.starts_with('/') || s.contains(':') {
        return None;
    }
    let p: PathBuf = s.split('/').filter(|c| !matches!(*c, "" | ".")).collect();
    (p.components().next().is_some() && p.components().all(|c| matches!(c, Component::Normal(_)))).then_some(p)
}

/// The chapter as DOCX. A master inside another is not followed.
fn chapter(b: Vec<u8>) -> Result<Vec<u8>, String> {
    let c = if odf::text::is_master(&b) {
        return Err(crate::lang::tr("es otro documento maestro").into());
    } else if binary::rtf::is_rtf(&b) {
        binary::rtf::to_docx(&b)?
    } else if b.starts_with(&binary::CFB_MAGIC) {
        match binary::kind(&b) {
            Some(binary::Kind::Text) => binary::doc::to_docx(&b)?,
            Some(binary::Kind::Encrypted) => return Err(crate::lang::tr("tiene contraseña").into()),
            _ => return Err(crate::lang::tr("no es un documento de texto").into()),
        }
    } else if b.starts_with(b"PK") {
        match odf::kind(&b) {
            Some(odf::Kind::Text) => odf::text::to_docx(&b)?,
            None => return Ok(b),
            _ => return Err(crate::lang::tr("no es un documento de texto").into()),
        }
    } else {
        return Err(crate::lang::tr("no es un documento de texto").into());
    };
    Ok(c.bytes)
}

/// What a package takes without compressing.
fn unpacked(b: &[u8]) -> u64 {
    let Ok(mut z) = ooxml::archive(b) else { return b.len() as u64 };
    (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().map(|e| e.size())).fold(0, u64::saturating_add)
}

enum Found {
    Read(Vec<u8>),
    Missing,
    Outside,
    Bad(String),
}
/// `left`: bytes that can still be read, and those that they can still take as DOCX.
fn find(folder: &Path, c: &Chapter, left: &mut [u64; 2]) -> Found {
    let Some(path) = inside(folder, &c.href) else { return Found::Outside };
    // Links of the file system may lead out of the folder.
    let Ok(path) = folder.join(path).canonicalize() else { return Found::Missing };
    if !path.starts_with(folder) {
        return Found::Outside;
    }
    if c.part {
        return Found::Bad(crate::lang::tr("solo se pide una sección de ese archivo").into());
    }
    let size = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m.len(),
        _ => return Found::Missing,
    };
    let mut take = |k: usize, n: u64| left[k].checked_sub(n).map(|rest| left[k] = rest).is_some();
    if !take(0, size) {
        return Found::Bad(crate::lang::tr("los capítulos son demasiado grandes").into());
    }
    match std::fs::read(&path).map_err(|e| e.to_string()).and_then(chapter) {
        Ok(b) if !take(1, unpacked(&b)) => Found::Bad(crate::lang::tr("los capítulos son demasiado grandes").into()),
        Ok(b) => Found::Read(b),
        Err(e) => Found::Bad(crate::lang::message(&e).to_string()),
    }
}
/// Some names in a warning, without what would break its line.
fn list(v: &[String]) -> String {
    let mut s = v.iter().take(NAMED).map(|n| n.chars().filter(|c| !c.is_control()).take(80).collect::<String>()).collect::<Vec<_>>().join(", ");
    if v.len() > NAMED {
        s.push('…');
    }
    s
}

/// The master document at `p`, whose content is `b`, as DOCX with its chapters, and what to tell.
pub fn read(p: &Path, b: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    // The document itself may be gone since it was opened: its chapters are where it was.
    let folder = p.canonicalize().ok().and_then(|p| p.parent().map(Path::to_path_buf)).or_else(|| p.parent()?.canonicalize().ok()).ok_or("No se encuentra la carpeta del documento maestro.")?;
    let all = odf::text::chapters(b)?;
    let (mut missing, mut outside, mut bad) = (vec![], vec![], vec![]);
    let mut left = [MAX_BYTES; 2];
    let mut found: Vec<Option<Vec<u8>>> = vec![];
    for c in all.iter().take(MAX_CHAPTERS) {
        let name = decoded(&c.href).unwrap_or_default().rsplit('/').next().unwrap_or("").to_string();
        found.push(match find(&folder, c, &mut left) {
            Found::Read(b) => Some(b),
            Found::Missing => {
                missing.push(name);
                None
            }
            Found::Outside => {
                outside.push(name);
                None
            }
            Found::Bad(e) => {
                bad.push(format!("{name} ({e})"));
                None
            }
        });
    }
    let r = odf::text::master_to_docx(b, &found.iter().map(Option::is_some).collect::<Vec<_>>())?;
    let mut warnings = vec![];
    if !missing.is_empty() {
        warnings.push(trf!("Faltan capítulos: {}", list(&missing)));
    }
    if !outside.is_empty() {
        warnings.push(trf!("Capítulos que no se abren porque no están en la carpeta del documento maestro: {}", list(&outside)));
    }
    if all.len() > MAX_CHAPTERS {
        warnings.push(trf!("Solo se abren los primeros {} capítulos", MAX_CHAPTERS));
    }
    let mut e = document::edit::Editor::new(r.bytes)?;
    let mut chapters = vec![];
    for (k, b) in found.into_iter().enumerate() {
        let Some(b) = b else { continue };
        match ooxml::Package::from_bytes(b) {
            Ok(q) => chapters.push((k, q)),
            Err(x) => bad.push(format!("{} ({x})", all[k].href)),
        }
    }
    let ks: Vec<usize> = chapters.iter().map(|c| c.0).collect();
    let whole = e.join_documents(chapters.into_iter().map(|(k, q)| (chapter_mark(k), q)).collect())?;
    bad.extend(ks.iter().zip(whole).filter(|x| !x.1).map(|(k, _)| format!("{} ({})", decoded(&all[*k].href).unwrap_or_default().rsplit('/').next().unwrap_or(""), crate::lang::tr("no se ha podido traer todo"))));
    if !bad.is_empty() {
        warnings.push(trf!("Capítulos con problemas: {}", list(&bad)));
    }
    warnings.push(crate::lang::tr("El documento maestro no se cambia: al guardar se hace otro documento, con todos los capítulos dentro").into());
    warnings.extend(r.warnings);
    Ok((e.bytes()?, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use document::edit::Editor;

    #[test]
    fn only_from_its_folder() {
        let f = Path::new("/home/ann/book");
        let ok = |h: &str| inside(f, h).map(|p| p.to_string_lossy().replace('\\', "/"));
        assert_eq!(ok("../ch%201.odt").as_deref(), Some("ch 1.odt"));
        assert_eq!(ok("../parts/./b.odt").as_deref(), Some("parts/b.odt"));
        assert_eq!(ok("a.odt").as_deref(), Some("a.odt"));
        #[cfg(unix)]
        assert_eq!(ok("file:///home/ann/book/a.odt").as_deref(), Some("a.odt"));
        for bad in ["../../secret.odt", "../a/../../b.odt", "../%2e%2e/b.odt", "/etc/passwd", "..//../x", "file:///etc/passwd", "file:///home/ann/book/../x.odt", "file:///home/ann/bookish/x.odt", "file://server/share/x.odt", "http://example.org/x.odt", "//server/x.odt", "..\\..\\x.odt", "../%5C%5Cserver%5Cx", "../C:/x.odt", "", "..", "../", ".", "../a%00.odt", "%zz", "../%ff"] {
            assert_eq!(ok(bad), None, "{bad}");
        }
    }

    fn odt(lines: &[&str]) -> Vec<u8> {
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                s = e.split(s).unwrap();
            }
            s = e.write(s, l, &[]).unwrap();
        }
        odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
    }
    /// A master with a title and these chapters.
    fn master(hrefs: &[&str]) -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(odt(&["Title"])).unwrap();
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let more: String = hrefs.iter().map(|h| format!("<text:section text:name=\"{h}\"><text:section-source xlink:href=\"{h}\"/></text:section>")).collect();
        let more = more.replace("<text:section-source", "<text:section-source xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
        q.set("content.xml", x.replace("</office:text>", &format!("{more}</office:text>")).into_bytes());
        q.set("mimetype", b"application/vnd.oasis.opendocument.text-master".to_vec());
        q.write().unwrap()
    }
    #[test]
    #[cfg(unix)]
    fn one_that_goes_away_is_edited_with_its_chapters_or_not_at_all() {
        let d = testdir::TempDir::new("master-gone");
        std::fs::create_dir_all(&d).unwrap();
        for chapter_too in [false, true] {
            let (p, one) = (d.join("book.odm"), d.join("one.odt"));
            std::fs::write(&one, odt(&["first"])).unwrap();
            // One is missing from the beginning, and that was said.
            std::fs::write(&p, master(&["../one.odt", "../gone.odt"])).unwrap();
            crate::kept::hold(&p, &Default::default());
            let was = crate::kept::stamp(&p);
            assert!(crate::formats::package(&p).unwrap().1.iter().any(|w| w.contains("gone.odt")));
            std::fs::remove_file(&p).unwrap();
            if chapter_too {
                std::fs::remove_file(&one).unwrap();
            }
            let r = crate::formats::read_unchanged(&p, was).unwrap();
            if chapter_too {
                assert!(r.is_err_and(|e| e.contains("one.odt")));
            } else {
                let e = Editor::new(r.unwrap()).unwrap();
                assert!(e.doc.sections.iter().any(|s| format!("{:?}", s.blocks).contains("first")));
            }
            crate::kept::forget(&p);
        }
    }
    #[test]
    fn chapters_joined_and_the_master_untouched() {
        let d = testdir::TempDir::new("master");
        let book = d.join("book");
        std::fs::create_dir_all(book.join("parts")).unwrap();
        std::fs::write(d.join("secret.odt"), odt(&["secret"])).unwrap();
        std::fs::write(book.join("one.odt"), odt(&["first", "second"])).unwrap();
        std::fs::write(book.join("parts/two.odt"), odt(&["third"])).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("secret.odt"), book.join("link.odt")).unwrap();
        let p = book.join("book.odm");
        let m = master(&["../one.odt", "../parts/two.odt", "../gone.odt", "../../secret.odt", "../link.odt", "../book.odm"]);
        std::fs::write(&p, &m).unwrap();
        assert!(crate::formats::read_only(&p) && crate::formats::odf(&p) == Some(odf::Kind::Text));
        let (b, warnings) = crate::formats::read(&p).unwrap();
        let mut texts = vec![];
        let e = Editor::new(b.clone()).unwrap();
        e.doc.sections.iter().for_each(|s| document::paragraphs(&s.blocks, &mut |p| texts.push(p.text())));
        texts.retain(|t| !t.is_empty());
        assert_eq!(texts, ["Title", "first", "second", "third"]);
        assert!(warnings.iter().any(|w| w.contains("gone.odt")) && warnings.iter().any(|w| w.contains("secret.odt") && !w.contains("gone")) && warnings.iter().any(|w| w.contains("book.odm")), "{warnings:?}");
        // It is never written, whatever its name.
        assert!(crate::formats::for_saving(&p, &p, b.clone()).is_err());
        let new = book.join("new.odt");
        assert_eq!(odf::kind(&crate::formats::for_saving(&new, &p, b).unwrap().0), Some(odf::Kind::Text));
        assert_eq!(std::fs::read(&p).unwrap(), m);
    }
    /// The same small file many times: what counts is what it takes once open.
    #[test]
    fn a_chapter_that_takes_more_than_it_says() {
        let d = testdir::TempDir::new("master-heavy");
        let line = "again ".repeat(20_000);
        let b = odt(&[&line]);
        std::fs::write(d.join("a.odt"), &b).unwrap();
        let folder = d.join(".").canonicalize().unwrap();
        let c = Chapter { href: "../a.odt".into(), part: false };
        let mut left = [MAX_BYTES, 300_000];
        let mut read = || matches!(find(&folder, &c, &mut left), Found::Read(_));
        assert_eq!([read(), read(), read()], [true, true, false]);
        assert!((b.len() as u64) < 60_000 && left[0] == MAX_BYTES - 3 * b.len() as u64, "{}", b.len());
    }
}
