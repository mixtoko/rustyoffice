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

// ---------- Making and changing one ----------

/// What a chapter is called in a list: its place from the folder of the master.
pub fn shown(href: &str) -> String {
    let s = decoded(href).unwrap_or_else(|| href.to_string());
    s.strip_prefix("../").unwrap_or(&s).chars().filter(|c| !c.is_control()).take(120).collect()
}
/// The file of a chapter, if it is where one may be opened from.
pub fn file_of(master: &Path, href: &str) -> Option<PathBuf> {
    let folder = master.canonicalize().ok()?.parent()?.to_path_buf();
    let f = folder.join(inside(&folder, href)?).canonicalize().ok()?;
    (f.starts_with(&folder) && f.is_file()).then_some(f)
}
/// The address of a file from inside the package of a master, one folder down.
fn address(from_folder: &Path) -> Result<String, String> {
    let mut o = String::from("..");
    for c in from_folder.components() {
        let Component::Normal(c) = c else { return Err("El capítulo tiene que estar en la carpeta del documento maestro".into()) };
        o.push('/');
        for b in c.to_str().ok_or("El nombre de ese archivo no se puede escribir en un documento maestro")?.bytes() {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
                _ => o += &format!("%{b:02X}"),
            }
        }
    }
    Ok(o)
}
/// The same, of a file chosen to be a chapter.
pub fn href_of(master: &Path, file: &Path) -> Result<String, String> {
    let bad = || "No se encuentra ese archivo".to_string();
    let master = master.canonicalize().map_err(|_| bad())?;
    let file = file.canonicalize().map_err(|_| bad())?;
    let rest = file.strip_prefix(master.parent().ok_or_else(bad)?).map_err(|_| "El capítulo tiene que estar en la carpeta del documento maestro")?;
    if file == master || is_master(&file) {
        return Err("Un documento maestro no puede ser un capítulo".into());
    }
    if crate::formats::plain(&file).is_some() || !matches!(crate::ui::class(&file), crate::ui::Class::Word) {
        return Err("Ese archivo no es un documento de texto".into());
    }
    address(rest)
}

/// The same from a whole text (DOCX), cut at the headings of these first levels. Its personal data goes out before cutting
/// it, if it has to: everybody is the same one in all the chapters. Also what is to be said of them.
pub fn make_from(target: &Path, docx: Vec<u8>, levels: u8) -> Result<(usize, Vec<String>), String> {
    let (b, lost) = crate::ui::outgoing_or_none(docx)?;
    Ok((make(target, document::edit::Editor::new(b)?.cut_in_chapters(levels)?)?, lost))
}
/// Writes a master at `target` and, next to it, a file for each chapter. No file that was there is
/// touched, but the target. Returns how many chapters there are.
pub fn make(target: &Path, mut c: document::edit::Chapters) -> Result<usize, String> {
    let titles: Vec<String> = c.titles().map(String::from).collect();
    if titles.len() > MAX_CHAPTERS {
        return Err(trf!("saldrían {} capítulos, y como mucho puede haber {}", titles.len(), MAX_CHAPTERS));
    }
    if !target.extension().is_some_and(|e| e.eq_ignore_ascii_case("odm")) {
        return Err("el nombre tiene que acabar en .odm".into());
    }
    let folder = target.parent().ok_or("no hay carpeta")?;
    let base = target.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut written = vec![];
    let r = write_chapters(folder, &base, &titles, &mut c, &mut written).and_then(|new| {
        let own = odf::text::from_docx(&c.piece(0)?)?.bytes;
        // The text before the first heading, if there is any.
        let keep = odf::text::pieces(&own)?.iter().enumerate().filter(|(_, p)| new.is_empty() || !matches!(p, odf::text::Piece::Text(t) if t.is_empty()) || has_objects(&own)).map(|(i, _)| odf::text::Put::Old(i)).collect::<Vec<_>>();
        let b = odf::text::arranged(&odf::vector::with_png(own), &keep.into_iter().chain(new).collect::<Vec<_>>())?;
        ooxml::save_atomic(target, &b).map_err(|e| e.to_string())
    });
    if r.is_err() {
        // Only those made here, that nobody has seen yet.
        for f in written {
            let _ = std::fs::remove_file(f);
        }
    }
    r.map(|()| titles.len())
}
/// Whether a text has pictures or anything else that is not letters.
fn has_objects(odt: &[u8]) -> bool {
    ooxml::Package::from_bytes(odt.to_vec()).and_then(|mut q| q.part("content.xml")).is_ok_and(|b| [&b"<draw:"[..], b"<table:table"].iter().any(|m| memchr::memmem::find(&b, m).is_some()))
}
fn write_chapters(folder: &Path, base: &str, titles: &[String], c: &mut document::edit::Chapters, written: &mut Vec<PathBuf>) -> Result<Vec<odf::text::Put>, String> {
    use std::io::Write;
    let mut v = vec![];
    for (i, t) in titles.iter().enumerate() {
        let b = odf::vector::with_png(odf::text::from_docx(&c.piece(i + 1)?)?.bytes);
        let short: String = t.chars().take(40).collect();
        let title = format!("{base} {:02} {}", i + 1, short.trim());
        let mut n = 1;
        let (path, mut f) = loop {
            let name = if n == 1 { format!("{}.odt", title.trim_end()) } else { format!("{} ({n}).odt", title.trim_end()) };
            // The strictest rules, so that the folder can go to any other system.
            let path = folder.join(crate::platform::rules::file_name(&name, true));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(f) => break (path, f),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
                Err(e) => return Err(ooxml::why_not_written(&e)),
            }
        };
        written.push(path.clone());
        f.write_all(&b).and_then(|()| f.sync_all()).map_err(|e| ooxml::why_not_written(&e))?;
        let name = if t.trim().is_empty() { title.trim_end().to_string() } else { t.clone() };
        v.push(odf::text::Put::New { href: address(Path::new(path.file_name().unwrap_or_default()))?, name });
    }
    Ok(v)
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
    /// Everybody is the same one in all the chapters, also when it is the text itself that asks for nobody to be in it.
    #[test]
    fn the_same_people_in_all_the_chapters() {
        let d = testdir::TempDir::new("master-people");
        std::fs::create_dir_all(&d).unwrap();
        let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
        let title = |t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
        let by = |n: &str| format!("<w:p><w:ins w:id=\"1\" w:author=\"{n}\" w:date=\"2026-01-02T03:04:05Z\"><w:r><w:t>de {}</w:t></w:r></w:ins></w:p>", n.len());
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        q.set("word/document.xml", format!("<w:document {ns}><w:body>{}{}{}{}{}</w:body></w:document>", title("One"), by("Zutana"), title("Two"), by("Fulano G"), by("Zutana")).into_bytes());
        q.set("word/settings.xml", format!("<w:settings {ns}><w:removePersonalInformation/></w:settings>").into_bytes());
        let (n, told) = make_from(&d.join("book.odm"), q.write().unwrap(), 1).unwrap();
        assert!(n == 2 && told.len() == 1, "{told:?}");
        let who = |n: &str| {
            let x = String::from_utf8(ooxml::Package::open(&d.join(n)).unwrap().part("content.xml").unwrap()).unwrap();
            x.split("<dc:creator>").skip(1).map(|t| t.split('<').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(who("book 01 One.odt"), ["Author1"]);
        let mut two = who("book 02 Two.odt");
        two.sort();
        assert_eq!(two, ["Author1", "Author2"]);
    }
    #[test]
    fn made_from_a_text_and_opened() {
        let d = testdir::TempDir::new("master-made");
        std::fs::create_dir_all(&d).unwrap();
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for (i, (l, title)) in [("Cover", false), ("One: a/b?", true), ("text one", false), ("Two", true), ("text two", false)].into_iter().enumerate() {
            if i > 0 {
                s = e.split(s).unwrap();
            }
            s = e.write(s, l, &[]).unwrap();
            s = e.paragraph_format(s, &document::edit::ParaChange { outline: Some(title.then_some(0)), ..Default::default() }, None).unwrap();
        }
        let p = d.join("book.odm");
        // A file that was there is not touched.
        std::fs::write(d.join("book 02 Two.odt"), b"mine").unwrap();
        assert_eq!(make(&p, e.cut_in_chapters(1).unwrap()).unwrap(), 2);
        assert_eq!(std::fs::read(d.join("book 02 Two.odt")).unwrap(), b"mine");
        assert_eq!(testdir::package::problems(&std::fs::read(&p).unwrap()), Vec::<String>::new());
        let (b, warnings) = crate::formats::read(&p).unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let mut texts = vec![];
        Editor::new(b).unwrap().doc.sections.iter().for_each(|s| document::paragraphs(&s.blocks, &mut |p| texts.push(p.text())));
        texts.retain(|t| !t.is_empty());
        assert_eq!(texts, ["Cover", "One: a/b?", "text one", "Two", "text two"]);
        // Its chapters can be opened from it, and only they.
        let hrefs: Vec<String> = odf::text::chapters(&std::fs::read(&p).unwrap()).unwrap().into_iter().map(|c| c.href).collect();
        assert!(hrefs.iter().all(|h| file_of(&p, h).is_some()) && file_of(&p, "../../x.odt").is_none());
        assert_eq!(href_of(&p, &file_of(&p, &hrefs[0]).unwrap()).unwrap(), hrefs[0]);
        assert!(href_of(&p, &p).is_err());
        // With a name that cannot be, nothing is left behind.
        let n = std::fs::read_dir(&d).unwrap().count();
        assert!(make(&d.join("missing/x.odm"), e.cut_in_chapters(1).unwrap()).is_err() && make(&d.join("x.odt"), e.cut_in_chapters(1).unwrap()).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), n);
    }
}
