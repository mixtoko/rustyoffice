//! What an object embedded in a document has inside: another document, a file someone dropped
//! there, or something only its own program understands. Nothing here is ever run: it is read,
//! or handed over as it is to be saved somewhere.
use crate::cfb::Cfb;
use crate::reading::cp1252;
use ooxml::embedded::{by_ext, clean_name, format, Format, MAX_BYTES};

#[derive(Debug)]
pub enum Inside {
    /// A document that can be opened, translated if it was in an old format.
    Document(Vec<u8>, Format),
    /// A file, with the name to save it as.
    File { name: String, bytes: Vec<u8> },
}

fn file(name: &str, bytes: Vec<u8>) -> Inside {
    Inside::File { name: name.into(), bytes }
}

/// What is inside an object, by its content.
pub fn inside(b: Vec<u8>) -> Inside {
    if b.len() > MAX_BYTES {
        return file("objeto.bin", b);
    }
    if let Some(f) = format(&b) {
        return Inside::Document(b, f);
    }
    if b.starts_with(b"%PDF-") {
        return file("objeto.pdf", b);
    }
    if !b.starts_with(&crate::CFB_MAGIC) {
        return file(if b.starts_with(b"PK") { "objeto.zip" } else { "objeto.bin" }, b);
    }
    let Ok(c) = Cfb::open(&b) else { return file("objeto.bin", b) };
    for name in ["Package", "EmbeddedOdf"] {
        // Streams may be a little longer than what they hold; a ZIP does not mind.
        if let Some(d) = c.stream(name).filter(|d| d.len() <= MAX_BYTES) {
            if let Some(f) = format(&d) {
                return Inside::Document(d.into_owned(), f);
            }
        }
    }
    let old = |ext: &str, r: crate::ConvResult| match r {
        Ok(d) => by_ext(ext).map(|f| Inside::Document(d.bytes, f)),
        Err(_) => None,
    };
    let kind = crate::kind(&b);
    let (read, ext) = match kind {
        Some(crate::Kind::Text) => (old("docx", crate::doc::to_docx(&b)), "doc"),
        Some(crate::Kind::Sheet) => (old("xlsx", crate::xls::to_xlsx(&b)), "xls"),
        Some(crate::Kind::Presentation) => (old("pptx", crate::ppt::to_pptx(&b)), "ppt"),
        Some(crate::Kind::Encrypted) => {
            let has = |n: &str| c.find(n).is_some();
            (None, if has("WordDocument") { "doc" } else if has("Workbook") || has("Book") { "xls" } else if has("PowerPoint Document") { "ppt" } else { "bin" })
        }
        None => (None, "bin"),
    };
    if let Some(d) = read {
        return d;
    }
    if kind.is_none() {
        if let Some((name, d)) = c.stream("\u{1}Ole10Native").and_then(|n| native(&n)) {
            // A document someone dropped as a file is a document too.
            return match format(&d) {
                Some(f) => Inside::Document(d, f),
                None => file(&name, d),
            };
        }
        if let Some(d) = c.stream("CONTENTS").filter(|d| d.starts_with(b"%PDF-")) {
            return file("objeto.pdf", d.into_owned());
        }
    }
    file(&format!("objeto.{ext}"), b)
}

/// The file kept by the Windows «Package»: its name and what it has.
fn native(b: &[u8]) -> Option<(String, Vec<u8>)> {
    let n = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let all = &b[4..b.len().min(4 + n)];
    // Without its own wrapping, it is the data of the program as it is.
    let wrapped = || {
        let mut r = all.strip_prefix(&[2, 0])?;
        let mut text = || {
            let k = r.iter().take(4096).position(|c| *c == 0)?;
            let s = cp1252(&r[..k]);
            r = &r[k + 1..];
            Some(s)
        };
        let (label, path) = (text()?, text()?);
        let number = |r: &mut &[u8]| {
            let v = u32::from_le_bytes(r.get(..4)?.try_into().ok()?) as usize;
            *r = &r[4..];
            Some(v)
        };
        let mut r = r.get(4..)?;
        let k = number(&mut r)?;
        r = r.get(k..)?;
        let k = number(&mut r)?;
        let name = [label, path].iter().map(|s| clean_name(s)).find(|s| !s.is_empty()).unwrap_or_else(|| "objeto.bin".into());
        Some((name, r.get(..k)?.to_vec()))
    };
    wrapped().or_else(|| Some(("objeto.bin".into(), all.to_vec())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfb::tests::create;

    fn odt() -> Vec<u8> {
        ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", "<x/>")]).write().unwrap()
    }
    fn dropped(label: &str, data: &[u8]) -> Vec<u8> {
        let mut r = vec![2, 0];
        for s in [label, "C:\\dir\\otro.txt"] {
            r.extend(s.as_bytes());
            r.push(0);
        }
        r.extend([0, 0, 3, 0, 3, 0, 0, 0]);
        r.extend(b"C:\0");
        r.extend((data.len() as u32).to_le_bytes());
        r.extend(data);
        let mut b = (r.len() as u32).to_le_bytes().to_vec();
        b.extend(r);
        b
    }

    #[test]
    fn documents_in_any_wrapping() {
        let is_text = |b: Vec<u8>| matches!(inside(b), Inside::Document(d, f) if f.ext == "odt" && d.starts_with(b"PK"));
        assert!(is_text(odt()));
        assert!(is_text(create(&[("Package", &odt())])));
        assert!(is_text(create(&[("EmbeddedOdf", &odt())])));
        assert!(is_text(create(&[("\u{1}Ole10Native", &dropped("nota.odt", &odt()))])));
    }

    #[test]
    fn a_dropped_file_keeps_only_its_name() {
        let b = create(&[("\u{1}Ole10Native", &dropped("..\\..\\virus.exe", b"MZ..."))]);
        let Inside::File { name, bytes } = inside(b) else { panic!() };
        assert_eq!((name.as_str(), &bytes[..]), ("virus.exe", &b"MZ..."[..]));
        // A name that says nothing: that of the path.
        let b = create(&[("\u{1}Ole10Native", &dropped("..", b"x"))]);
        assert!(matches!(inside(b), Inside::File { name, .. } if name == "otro.txt"));
    }

    #[test]
    fn broken_ones_are_handed_over_as_they_are() {
        let whole = create(&[("Algo", b"x")]);
        assert!(matches!(inside(whole.clone()), Inside::File { name, bytes } if name == "objeto.bin" && bytes == whole));
        let cut = dropped("a.txt", b"hola");
        for n in 0..cut.len() {
            let _ = native(&cut[..n]);
        }
        for n in [0, 7, 9, 600, 1024] {
            let _ = inside(whole[..n].to_vec());
        }
        assert!(matches!(inside(create(&[("WordDocument", b"nada")])), Inside::File { name, .. } if name == "objeto.doc"));
    }
}
