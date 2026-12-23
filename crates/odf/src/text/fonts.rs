//! The fonts a text says something of: their kind, and the ones it carries inside, which are
//! `style:font-face` in ODT and `word/fontTable.xml` in DOCX. Their files are copied as they are.
use super::dom::{xml_escape, E};
use crate::slides::embedded::Class;
use ooxml::font_table::{obfuscated, FontTable, Kind};
use ooxml::Package;
use std::fmt::Write as _;
use std::sync::Arc;

/// More fonts than this in one file are not read.
const MAX_FONTS: usize = 512;
/// Most bytes of fonts taken from one file.
const MAX_BYTES: usize = 64 << 20;
const TAGS: [&str; 4] = ["w:embedRegular", "w:embedBold", "w:embedItalic", "w:embedBoldItalic"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    pub family: String,
    pub class: Class,
    /// Its characters are drawings, in places of their own.
    pub symbols: bool,
    /// The files of the regular, bold, italic and bold italic.
    pub files: [Option<Arc<Vec<u8>>>; 4],
}
impl Font {
    fn says_something(&self) -> bool {
        self.class != Class::Unknown || self.symbols || self.carried()
    }
    fn carried(&self) -> bool {
        self.files.iter().any(Option::is_some)
    }
}
/// Whether some font goes with its file.
pub fn carried(v: &[Font]) -> bool {
    v.iter().any(Font::carried)
}

/// One that could not be read.
const BROKEN: &str = "Alguna letra que el documento lleva dentro está dañada o es demasiado grande: no se guarda con él.";
/// One whose owner does not let it go inside documents.
const RESTRICTED: &str = "Alguna letra que el documento lleva dentro no permite ir incrustada: no se guarda con él.";

/// A TrueType or OpenType font, not wrapped for the web, that may go in another document.
fn usable(b: &[u8]) -> Result<(), &'static str> {
    match b.get(..4) {
        Some([0, 1, 0, 0] | b"true" | b"OTTO") if fontfile::may_be_carried(b) => Ok(()),
        Some([0, 1, 0, 0] | b"true" | b"OTTO") => Err(RESTRICTED),
        _ => Err(BROKEN),
    }
}

/// The fonts of the declarations in `roots`, and what there is to tell about the ones left out.
pub fn from_odt<'a>(roots: impl Iterator<Item = &'a E>, mut q: Option<&mut Package>) -> (Vec<Font>, Vec<&'static str>) {
    let (mut v, mut told): (Vec<Font>, Vec<&str>) = (vec![], vec![]);
    let mut seen: std::collections::HashMap<String, Option<Arc<Vec<u8>>>> = Default::default();
    let mut left = MAX_BYTES;
    for f in roots.flat_map(|r| r.child("office:font-face-decls")).flat_map(|d| d.children("style:font-face")).take(4 * MAX_FONTS) {
        let Some(family) = f.attr("svg:font-family").map(|n| n.trim_matches(['\'', '"'])).filter(|n| !n.is_empty() && n.len() <= 256) else { continue };
        let i = v.iter().position(|x| x.family == family).unwrap_or_else(|| {
            let class = match (f.attr("style:font-family-generic"), f.attr("style:font-pitch")) {
                (Some("modern"), _) | (_, Some("fixed")) => Class::Fixed,
                (Some("roman"), _) => Class::Serif,
                (Some("swiss"), _) => Class::Sans,
                _ => Class::Unknown,
            };
            v.push(Font { family: family.into(), class, symbols: f.attr("style:font-charset") == Some("x-symbol"), files: Default::default() });
            v.len() - 1
        });
        for u in f.children("svg:font-face-src").flat_map(|s| s.children("svg:font-face-uri")) {
            let (Some(h), Some(q)) = (u.attr("xlink:href"), q.as_mut()) else { continue };
            let bold = u.attr("loext:font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600));
            let italic = u.attr("loext:font-style").is_some_and(|s| s != "normal");
            let place = &mut v[i].files[bold as usize + 2 * italic as usize];
            if place.is_none() && seen.len() < MAX_FONTS {
                let read = || {
                    let b = q.small_part(h.trim_start_matches("./"), fontfile::MAX_FONT, &mut left).ok_or(BROKEN);
                    match b.and_then(|b| usable(&b).map(|_| b)) {
                        Ok(b) => Some(Arc::new(b)),
                        Err(e) => {
                            told.push(e);
                            None
                        }
                    }
                };
                *place = seen.entry(h.to_string()).or_insert_with(read).clone();
            }
        }
        if v.len() >= MAX_FONTS {
            break;
        }
    }
    v.retain(Font::says_something);
    (v, told)
}

/// The fonts of the table of a DOCX, and what there is to tell about the ones left out.
pub fn from_docx(t: &FontTable) -> (Vec<Font>, Vec<&'static str>) {
    let (mut left, mut told) = (MAX_BYTES, vec![]);
    let one = |d: &ooxml::font_table::Described| {
        let files = [0, 1, 2, 3].map(|k| {
            let b = d.carried[k].as_ref()?.bytes(fontfile::MAX_FONT, &mut left).ok_or(BROKEN);
            match b.and_then(|b| usable(&b).map(|_| b)) {
                Ok(b) => Some(Arc::new(b)),
                Err(e) => {
                    told.push(e);
                    None
                }
            }
        });
        let class = match d.kind {
            Some(Kind::Serif) => Class::Serif,
            Some(Kind::Sans) => Class::Sans,
            Some(Kind::Fixed) => Class::Fixed,
            None => Class::Unknown,
        };
        Font { family: d.family.clone(), class, symbols: d.symbols, files }
    };
    let v = t.fonts.iter().map(one).filter(Font::says_something).collect();
    (v, told)
}

/// The declarations of an ODT, of the fonts `used`. With `files` also of the others that are
/// inside: their parts go there, with their lines of the manifest.
pub fn to_odt(used: &std::collections::BTreeSet<String>, fonts: &[Font], mut files: Option<(&mut String, &mut Vec<(String, Vec<u8>)>)>) -> String {
    let mut o = String::new();
    let more = fonts.iter().filter(|f| files.is_some() && f.carried() && !used.contains(&f.family)).map(|f| &f.family).collect::<Vec<_>>();
    let mut n = 0;
    for name in used.iter().chain(more) {
        let family = if name.contains(' ') { format!("'{name}'") } else { name.clone() };
        let _ = write!(o, "<style:font-face style:name=\"{}\" svg:font-family=\"{}\"", xml_escape(name), xml_escape(&family));
        let f = fonts.iter().find(|f| f.family.eq_ignore_ascii_case(name));
        o += match f.map(|f| f.class) {
            Some(Class::Serif) => " style:font-family-generic=\"roman\" style:font-pitch=\"variable\"",
            Some(Class::Sans) => " style:font-family-generic=\"swiss\" style:font-pitch=\"variable\"",
            Some(Class::Fixed) => " style:font-family-generic=\"modern\" style:font-pitch=\"fixed\"",
            _ => "",
        };
        if f.is_some_and(|f| f.symbols) {
            o += " style:font-charset=\"x-symbol\"";
        }
        let (Some(f), Some((manifest, parts))) = (f.filter(|f| f.carried()), files.as_mut()) else {
            o += "/>";
            continue;
        };
        o += "><svg:font-face-src>";
        for (k, b) in f.files.iter().enumerate() {
            let Some(b) = b else { continue };
            let path = crate::slides::embedded::path(n);
            n += 1;
            let (style, weight) = (if k & 2 != 0 { "italic" } else { "normal" }, if k & 1 != 0 { "bold" } else { "normal" });
            let _ = write!(o, "<svg:font-face-uri loext:font-style=\"{style}\" loext:font-weight=\"{weight}\" xlink:href=\"{path}\" xlink:type=\"simple\"><svg:font-face-format svg:string=\"truetype\"/></svg:font-face-uri>");
            let _ = write!(manifest, "<manifest:file-entry manifest:full-path=\"{path}\" manifest:media-type=\"application/x-font-ttf\"/>");
            parts.push((path, b.to_vec()));
        }
        o += "</svg:font-face-src></style:font-face>";
    }
    o
}

/// What a DOCX has of its fonts: the table, its relationships and the files, by the name of each
/// part inside `word`. Nothing if there is nothing to say.
pub fn to_docx(fonts: &[Font], namespaces: &str) -> Vec<(String, Vec<u8>)> {
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    if fonts.is_empty() {
        return vec![];
    }
    let (mut table, mut rels, mut parts) = (format!("{X}<w:fonts {namespaces}>"), String::new(), vec![]);
    for f in fonts {
        let (family, pitch) = match f.class {
            Class::Serif => ("roman", "variable"),
            Class::Sans => ("swiss", "variable"),
            Class::Fixed => ("modern", "fixed"),
            Class::Unknown => ("auto", "variable"),
        };
        let _ = write!(table, "<w:font w:name=\"{}\"><w:charset w:val=\"{}\"/><w:family w:val=\"{family}\"/><w:pitch w:val=\"{pitch}\"/>", xml_escape(&f.family), if f.symbols { "02" } else { "00" });
        for (tag, b) in TAGS.iter().zip(&f.files) {
            let Some(b) = b else { continue };
            let n = parts.len() + 1;
            let (key, b) = obfuscated(b);
            let _ = write!(table, "<{tag} r:id=\"rId{n}\" w:fontKey=\"{key}\"/>");
            let _ = write!(rels, "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/font\" Target=\"fonts/font{n}.odttf\"/>");
            parts.push((format!("fonts/font{n}.odttf"), b));
        }
        table += "</w:font>";
    }
    table += "</w:fonts>";
    if !rels.is_empty() {
        parts.insert(0, ("_rels/fontTable.xml.rels".into(), format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").into_bytes()));
    }
    parts.insert(0, ("fontTable.xml".into(), table.into_bytes()));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font that is only a header: nothing here opens it.
    fn font(n: u8) -> Vec<u8> {
        [&[0, 1, 0, 0][..], &[n; 60]].concat()
    }
    fn odt(files: bool) -> Vec<u8> {
        let uri = |p: &str, x: &str| format!("<svg:font-face-uri {x} xlink:href=\"{p}\" xlink:type=\"simple\"/>");
        let src = if files { format!("<svg:font-face-src>{}{}{}</svg:font-face-src>", uri("Fonts/a.ttf", ""), uri("Fonts/b.ttf", "loext:font-weight=\"bold\""), uri("Fonts/c.ttf", "loext:font-style=\"italic\"")) } else { String::new() };
        let faces = format!("<style:font-face style:name=\"F1\" svg:font-family=\"'Invented Letters'\" style:font-family-generic=\"roman\">{src}</style:font-face>\
            <style:font-face style:name=\"F2\" svg:font-family=\"Plain\"/><style:font-face style:name=\"F3\" svg:font-family=\"Typed\" style:font-pitch=\"fixed\"/>\
            <style:font-face style:name=\"F4\" svg:font-family=\"Signs\" style:font-charset=\"x-symbol\"/>");
        let content = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\">\
            <office:font-face-decls>{faces}</office:font-face-decls><office:automatic-styles><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:font-name=\"F1\"/></style:style></office:automatic-styles>\
            <office:body><office:text><text:p><text:span text:style-name=\"T1\">Text</text:span></text:p></office:text></office:body></office:document-content>");
        let mut parts: Vec<(String, Vec<u8>)> = vec![("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec()), ("content.xml".into(), content.into_bytes())];
        // The last one is not a font.
        parts.extend([("Fonts/a.ttf", font(1)), ("Fonts/b.ttf", font(2)), ("Fonts/c.ttf", b"wOFF".to_vec())].map(|(n, b)| (n.to_string(), b)));
        super::super::zip(parts, true).unwrap()
    }
    fn table(docx: &[u8]) -> Option<Arc<FontTable>> {
        let mut q = Package::from_bytes(docx.to_vec()).unwrap();
        let part = q.primary().unwrap();
        let rels = q.relationships(&part);
        q.font_table(&rels)
    }

    #[test]
    fn fonts_go_from_one_format_to_the_other() {
        let docx = super::super::to_docx(&odt(true)).unwrap().bytes;
        let told = |t: &FontTable| t.fonts.iter().map(|f| (f.family.clone(), f.kind, f.symbols, f.carried.each_ref().map(|c| c.as_ref().and_then(|c| c.bytes(1000, &mut 1000))))).collect::<Vec<_>>();
        let t = told(&table(&docx).unwrap());
        assert_eq!(t[0], ("Invented Letters".into(), Some(Kind::Serif), false, [Some(font(1)), Some(font(2)), None, None]));
        assert_eq!(t[1..], [("Typed".into(), Some(Kind::Fixed), false, [None, None, None, None]), ("Signs".into(), None, true, [None, None, None, None])]);
        // In the file they are mixed, as Word wants them, and it is told to keep them.
        let mut q = Package::from_bytes(docx.clone()).unwrap();
        assert!(q.part("word/fonts/font1.odttf").unwrap()[..32] != font(1)[..32]);
        assert!(String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap().contains("<w:embedTrueTypeFonts/>"));
        // To ODT and back. There, only the ones used and the ones inside are declared.
        let back = super::super::from_docx(&docx).unwrap().bytes;
        let mut q = Package::from_bytes(back.clone()).unwrap();
        assert_eq!(q.part("Fonts/Font_1.ttf").unwrap(), font(1));
        assert!(String::from_utf8(q.part("settings.xml").unwrap()).unwrap().contains("config:name=\"EmbedFonts\" config:type=\"boolean\">true<"));
        assert_eq!(told(&table(&super::super::to_docx(&back).unwrap().bytes).unwrap()), t[..1]);
    }

    /// One that says how it may be used.
    fn licensed(kind: u8) -> Vec<u8> {
        let mut b = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        b.extend(b"OS/2\0\0\0\0\0\0\0\x1C\0\0\0\x0A");
        b.extend([0, 4, 0, 0, 0, 0, 0, 0, 0, kind]);
        b
    }

    #[test]
    fn what_may_not_or_cannot_be_carried_is_told() {
        let font = |f: Vec<u8>| Font { family: "Invented Letters".into(), class: Class::Serif, symbols: false, files: [Some(Arc::new(f)), None, None, None] };
        let of = |parts: Vec<(String, Vec<u8>)>, most: usize| {
            let mut q = Package::new(&[]);
            parts.into_iter().for_each(|(n, b)| q.set(&format!("word/{n}"), b));
            let r = ooxml::Relationship { kind: "fontTable".into(), target: "word/fontTable.xml".into(), external: false };
            let t = q.font_table(&[("a".to_string(), r)].into()).unwrap();
            let (v, told) = from_docx(&t);
            assert!(v.len() == 1 && most == 0 || v[0].files[0].as_ref().is_some_and(|b| b.len() == most));
            told
        };
        const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
        for (b, told) in [(licensed(8), None), (licensed(4), None), (licensed(2), Some(RESTRICTED)), (b"wOFF".to_vec(), Some(BROKEN)), (vec![], Some(BROKEN)), ([&[0, 1, 0, 0][..], &vec![0; fontfile::MAX_FONT]].concat(), Some(BROKEN))] {
            let most = if told.is_none() { b.len() } else { 0 };
            assert_eq!(of(to_docx(&[font(b)], W), most), Vec::from_iter(told));
        }
        // The same from an ODT, and it reaches whoever converts it.
        let mut parts = std::collections::BTreeMap::new();
        let mut q = Package::from_bytes(odt(true)).unwrap();
        for n in ["mimetype", "content.xml", "Fonts/a.ttf", "Fonts/b.ttf"] {
            parts.insert(n.to_string(), q.part(n).unwrap());
        }
        parts.insert("Fonts/a.ttf".into(), licensed(2));
        let c = super::super::to_docx(&super::super::zip(parts.into_iter().rev().collect(), true).unwrap()).unwrap();
        assert!([BROKEN, RESTRICTED].iter().all(|m| c.warnings.iter().any(|w| w == m)), "{:?}", c.warnings);
        assert_eq!(table(&c.bytes).unwrap().fonts[0].carried.each_ref().map(|c| c.is_some()), [false, true, false, false]);
    }

    #[test]
    fn without_files_only_the_kind_is_said() {
        let docx = super::super::to_docx(&odt(false)).unwrap().bytes;
        assert_eq!(table(&docx).unwrap().fonts.len(), 3);
        let mut q = Package::from_bytes(docx).unwrap();
        assert!(!q.exists("word/_rels/fontTable.xml.rels") && !String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap().contains("embedTrueTypeFonts"));
    }
}
