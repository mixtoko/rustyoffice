//! Fonts carried inside presentations and drawings: `style:font-face` with its file in ODF and
//! `p:embeddedFontLst` in PowerPoint. They are copied as they are, if their owner lets them, and
//! never opened here.
use super::dom::{xml_escape, El};
use super::Zip;
use ooxml::xml::Node;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

/// More fonts than this in one file are not read.
const MAX_FONTS: usize = 1024;
/// Most bytes of fonts taken from one file.
const MAX_BYTES: usize = 64 << 20;

/// One that could not be read.
pub(crate) const BROKEN: &str = "Alguna letra que el documento lleva dentro está dañada o es demasiado grande: no se guarda con él.";
/// One whose owner does not let it go inside documents.
pub(crate) const RESTRICTED: &str = "Alguna letra que el documento lleva dentro no permite ir incrustada: no se guarda con él.";
/// One compressed as PowerPoint does.
const COMPRESSED: &str = "Alguna letra que el documento lleva dentro está comprimida de una forma que no se lee: no se guarda con él.";

/// A TrueType or OpenType font, not wrapped for the web, that may go in another document. If not,
/// what there is to tell.
pub(crate) fn usable(b: Vec<u8>) -> Result<Vec<u8>, &'static str> {
    match b.get(..4) {
        _ if b.len() > fontfile::MAX_FONT => Err(BROKEN),
        Some([0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf") if fontfile::may_be_carried(&b) => Ok(b),
        Some([0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf") => Err(RESTRICTED),
        _ => Err(BROKEN),
    }
}

/// What kind of letter a font has, for choosing another when it lacks one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Class {
    #[default]
    Unknown,
    Serif,
    Sans,
    Fixed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub class: Class,
    pub bold: bool,
    pub italic: bool,
    /// The TrueType or OpenType file.
    pub data: Arc<Vec<u8>>,
}

/// The fonts of a file as they are found. Parts read count, of use or not.
#[derive(Default)]
pub struct Fonts {
    pub list: Vec<Font>,
    /// What there is to tell of the ones left out.
    pub told: BTreeSet<&'static str>,
    /// Those of the parts read before, for the styles and families that share one.
    seen: HashMap<String, Option<Arc<Vec<u8>>>>,
    parts: usize,
    bytes: usize,
    written: usize,
}

impl Fonts {
    /// Adds a font, reading its part only if it is not there and there is room.
    fn add(&mut self, z: &mut Zip, part: &str, open: impl FnOnce(Vec<u8>) -> Result<Vec<u8>, &'static str>, family: &str, class: Class, bold: bool, italic: bool) {
        let known = self.list.iter().any(|x| (&*x.family, x.bold, x.italic) == (family, bold, italic));
        if known || family.is_empty() || family.len() > 256 {
            return;
        }
        if self.parts >= MAX_FONTS || self.bytes >= MAX_BYTES {
            self.told.insert(BROKEN);
            return;
        }
        self.parts += 1;
        let data = match self.seen.get(part) {
            Some(x) => x.clone(),
            None => {
                let b = z.read(part);
                self.bytes += b.as_ref().map_or(0, |b| b.len());
                let x = b.ok_or(BROKEN).and_then(open).and_then(usable).map_err(|e| self.told.insert(e)).ok().map(Arc::new);
                self.seen.insert(part.into(), x.clone());
                x
            }
        };
        // Each one is written on its own.
        let Some(data) = data else { return };
        self.written += data.len();
        if self.written > MAX_BYTES {
            self.told.insert(BROKEN);
            return;
        }
        self.list.push(Font { family: family.into(), class, bold, italic, data });
    }
}

/// The fonts of the declarations of an ODF tree that have a file.
pub fn from_odf(root: &El, z: &mut Zip, v: &mut Fonts) {
    for f in root.all_items("office:font-face-decls").flat_map(|d| d.all_items("style:font-face")) {
        let Some(family) = f.attr("svg:font-family").map(super::read_odp::unquote) else { continue };
        let fixed = f.attr("style:font-pitch") == Some("fixed");
        let class = match f.attr("style:font-family-generic") {
            Some("modern") => Class::Fixed,
            _ if fixed => Class::Fixed,
            Some("roman") => Class::Serif,
            Some("swiss") => Class::Sans,
            _ => Class::Unknown,
        };
        for u in f.all_items("svg:font-face-src").flat_map(|s| s.all_items("svg:font-face-uri")) {
            let Some(h) = u.attr("xlink:href") else { continue };
            let bold = u.attr("loext:font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600));
            let italic = u.attr("loext:font-style").is_some_and(|s| s != "normal");
            v.add(z, h.trim_start_matches("./"), Ok, &family, class, bold, italic);
        }
    }
}

/// The path of a font in an ODF package.
pub fn path(i: usize) -> String {
    format!("Fonts/Font_{}.ttf", i + 1)
}

/// The declarations of the families used, with the files of the embedded ones if `files`.
pub fn declarations(used: &[String], fonts: &[Font], files: bool) -> String {
    let mut o = String::new();
    let mut names: Vec<&str> = used.iter().map(|s| s.as_str()).collect();
    if files {
        for f in fonts {
            if !names.contains(&f.family.as_str()) {
                names.push(&f.family);
            }
        }
    }
    for n in names {
        let _ = write!(o, "<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"", xml_escape(n), xml_escape(&super::write_odp::quotes(n)));
        let own = || fonts.iter().enumerate().filter(|f| f.1.family == n);
        o += match own().next().map(|f| f.1.class) {
            Some(Class::Serif) => " style:font-family-generic=\"roman\"",
            Some(Class::Sans) => " style:font-family-generic=\"swiss\"",
            Some(Class::Fixed) => " style:font-family-generic=\"modern\" style:font-pitch=\"fixed\"",
            _ => "",
        };
        if !files || own().next().is_none() {
            o += "/>";
            continue;
        }
        o += "><svg:font-face-src>";
        for (i, f) in own() {
            let _ = write!(o, "<svg:font-face-uri loext:font-style=\"{}\" loext:font-weight=\"{}\" xlink:href=\"{}\" xlink:type=\"simple\"><svg:font-face-format svg:string=\"truetype\"/></svg:font-face-uri>", if f.italic { "italic" } else { "normal" }, if f.bold { "bold" } else { "normal" }, path(i));
        }
        o += "</svg:font-face-src></style:font-face>";
    }
    o
}

const SLOTS: [(&str, bool, bool); 4] = [("regular", false, false), ("bold", true, false), ("italic", false, true), ("boldItalic", true, true)];

/// `p:embeddedFontLst`, asking `rel` for the relationship of the file of each font.
pub fn to_pptx(fonts: &[Font], mut rel: impl FnMut(usize) -> String) -> String {
    let mut families: Vec<&str> = vec![];
    for f in fonts {
        if !families.contains(&f.family.as_str()) {
            families.push(&f.family);
        }
    }
    if families.is_empty() {
        return String::new();
    }
    let mut o = String::from("<p:embeddedFontLst>");
    for n in families {
        let own = || fonts.iter().enumerate().filter(|f| f.1.family == n);
        let pitch = match own().next().map(|f| f.1.class) {
            Some(Class::Serif) => " pitchFamily=\"18\"",
            Some(Class::Sans) => " pitchFamily=\"34\"",
            Some(Class::Fixed) => " pitchFamily=\"49\"",
            _ => "",
        };
        let _ = write!(o, "<p:embeddedFont><p:font typeface=\"{}\"{pitch}/>", xml_escape(n));
        for (tag, b, c) in SLOTS {
            if let Some((i, _)) = own().find(|f| (f.1.bold, f.1.italic) == (b, c)) {
                let _ = write!(o, "<p:{tag} r:id=\"{}\"/>", rel(i));
            }
        }
        o += "</p:embeddedFont>";
    }
    o + "</p:embeddedFontLst>"
}

/// The fonts of a presentation part; `path` gives the part a relationship leads to.
pub fn from_pptx(pres: &Node, z: &mut Zip, path: impl Fn(&str) -> Option<String>) -> Fonts {
    let mut v = Fonts::default();
    // The compressed ones PowerPoint writes are not read.
    let open = |b: Vec<u8>| fontfile::from_eot(&b).ok_or(if fontfile::is_compressed_eot(&b) { COMPRESSED } else { BROKEN });
    for e in pres.child("embeddedFontLst").into_iter().flat_map(|l| l.all_items("embeddedFont")).take(MAX_FONTS) {
        let Some(f) = e.child("font") else { continue };
        let class = match f.num::<u8>("pitchFamily").unwrap_or(0) {
            p if p & 0xF0 == 0x30 || p & 3 == 1 => Class::Fixed,
            p if p & 0xF0 == 0x10 => Class::Serif,
            p if p & 0xF0 == 0x20 => Class::Sans,
            _ => Class::Unknown,
        };
        for (tag, bold, italic) in SLOTS {
            let Some(part) = e.child(tag).and_then(|s| s.rel("id")).and_then(&path) else { continue };
            v.add(z, &part, open, f.attr("typeface").unwrap_or_default(), class, bold, italic);
        }
    }
    v
}
