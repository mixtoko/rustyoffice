//! Fonts carried inside presentations and drawings: `style:font-face` with its file in ODF and
//! `p:embeddedFontLst` in PowerPoint. They are copied as they are, never opened here.
use super::dom::{xml_escape, El};
use super::Zip;
use ooxml::xml::Node;
use std::fmt::Write as _;

/// More fonts than this in one file are not read.
const MAX_FONTS: usize = 1024;
/// Most bytes of fonts taken from one file.
const MAX_BYTES: usize = 128 << 20;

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
    pub data: Vec<u8>,
}

fn add(v: &mut Vec<Font>, f: Font) {
    let total: usize = v.iter().map(|f| f.data.len()).sum();
    let known = v.iter().any(|x| (&x.family, x.bold, x.italic) == (&f.family, f.bold, f.italic));
    if !known && v.len() < MAX_FONTS && f.data.len() <= fontfile::MAX_FONT && total + f.data.len() <= MAX_BYTES && !f.family.is_empty() && f.family.len() <= 256 {
        v.push(f);
    }
}

/// The fonts of the declarations of an ODF tree that have a file.
pub fn from_odf(root: &El, z: &mut Zip, v: &mut Vec<Font>) {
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
            if v.len() >= MAX_FONTS {
                return;
            }
            let Some(data) = u.attr("xlink:href").and_then(|h| z.read(h.trim_start_matches("./"))) else { continue };
            // Only fonts as they are, not wrapped for the web.
            if !matches!(data.get(..4), Some([0, 1, 0, 0] | b"true" | b"OTTO")) {
                continue;
            }
            let bold = u.attr("loext:font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600));
            let italic = u.attr("loext:font-style").is_some_and(|s| s != "normal");
            add(v, Font { family: family.clone(), class, bold, italic, data });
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
pub fn from_pptx(pres: &Node, z: &mut Zip, path: impl Fn(&str) -> Option<String>) -> Vec<Font> {
    let mut v = vec![];
    for e in pres.child("embeddedFontLst").into_iter().flat_map(|l| l.all_items("embeddedFont")).take(MAX_FONTS) {
        let Some(f) = e.child("font") else { continue };
        let class = match f.num::<u8>("pitchFamily").unwrap_or(0) {
            p if p & 0xF0 == 0x30 || p & 3 == 1 => Class::Fixed,
            p if p & 0xF0 == 0x10 => Class::Serif,
            p if p & 0xF0 == 0x20 => Class::Sans,
            _ => Class::Unknown,
        };
        for (tag, bold, italic) in SLOTS {
            // The compressed ones PowerPoint writes are not read.
            let Some(data) = e.child(tag).and_then(|s| s.rel("id")).and_then(&path).and_then(|p| z.read(&p)).and_then(|b| fontfile::from_eot(&b)) else { continue };
            add(&mut v, Font { family: f.attr("typeface").unwrap_or_default().into(), class, bold, italic, data });
        }
    }
    v
}
