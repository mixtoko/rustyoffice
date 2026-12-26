//! The line where someone is asked to sign: who, as what, and what they are told. The file has a
//! picture of it, and beside it what it says: in Office inside of an old drawing (VML), in ODF in
//! its frame. Signing in it is another matter: here it is only put, read and kept.
use crate::tree::{escape, Elem};
use crate::widths::exact as letter;
use std::fmt::Write;

/// Letters of each text that are kept.
pub const MAX_TEXT: usize = 1_000;
/// Its size in points, as Office makes them.
pub const SIZE: (f32, f32) = (192., 96.);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureLine {
    /// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`: a signature says the line it is for with it.
    pub id: String,
    pub name: String,
    pub title: String,
    pub email: String,
    pub instructions: String,
    /// The date is shown when it is signed.
    pub show_date: bool,
    /// Who signs may write a comment.
    pub comments: bool,
    /// Another program that signs instead of Office, as the file says it: attributes that are kept.
    pub provider: Vec<(&'static str, String)>,
}
/// Who signs, where that is found and what it wants to know. It is not understood here.
const PROVIDER: [&str; 3] = ["provid", "sigprovurl", "addlxml"];
const NOBODY: &str = "{00000000-0000-0000-0000-000000000000}";
/// Letters of what a provider keeps: cut, it would be of no use.
const MAX_PROVIDER: usize = 64 << 10;

fn cut(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MAX_TEXT).collect()
}
fn guid(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['{', '}']);
    let ok = s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() });
    ok.then(|| format!("{{{}}}", s.to_ascii_uppercase()))
}
/// A name that nothing else has, as `{8-4-4-4-12}`.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, RandomState};
    let [a, b] = [0u8, 1].map(|n| RandomState::new().hash_one(n));
    format!("{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFF, b >> 48 & 0x3FFF | 0x8000, b & 0xFFFF_FFFF_FFFF)
}
impl Default for SignatureLine {
    fn default() -> Self {
        SignatureLine { id: new_id(), name: String::new(), title: String::new(), email: String::new(), instructions: String::new(), show_date: true, comments: false, provider: vec![] }
    }
}
impl SignatureLine {
    /// What an `o:signatureline` says. `get` gives its attributes, without their prefix.
    pub fn from_vml(get: impl Fn(&str) -> Option<String>) -> Option<SignatureLine> {
        let on = |k: &str| matches!(get(k).as_deref(), Some("t" | "true" | "1"));
        if !on("issignatureline") {
            return None;
        }
        let text = |k: &str| cut(&get(k).unwrap_or_default());
        Some(SignatureLine {
            id: get("id").and_then(|i| guid(&i)).unwrap_or_else(new_id),
            name: text("suggestedsigner"),
            title: text("suggestedsigner2"),
            email: text("suggestedsigneremail"),
            instructions: text("signinginstructions"),
            // They are shown unless it is said that they are not.
            show_date: !matches!(get("showsigndate").as_deref(), Some("f" | "false" | "0")),
            comments: on("allowcomments"),
            provider: PROVIDER.iter().filter_map(|k| Some((*k, get(k).filter(|v| !v.is_empty() && v.len() <= MAX_PROVIDER && v != NOBODY)?))).collect(),
        })
    }
    /// The one of a shape of an old drawing.
    pub fn of_shape(shape: &Elem) -> Option<SignatureLine> {
        let e = shape.child("signatureline")?;
        SignatureLine::from_vml(|k| e.attr(k))
    }
    /// Its element for a shape of an old drawing.
    pub fn vml(&self) -> String {
        let mut o = format!("<o:signatureline xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:v=\"urn:schemas-microsoft-com:vml\" v:ext=\"edit\" id=\"{}\"", escape(&self.id));
        if !self.provider.iter().any(|p| p.0 == "provid") {
            let _ = write!(o, " provid=\"{NOBODY}\"");
        }
        for (k, v) in &self.provider {
            let _ = write!(o, " {k}=\"{}\"", in_attribute(v));
        }
        // The norm has the last one without a prefix.
        for (k, t) in [("o:suggestedsigner", &self.name), ("o:suggestedsigner2", &self.title), ("o:suggestedsigneremail", &self.email), ("signinginstructions", &self.instructions)] {
            if !t.is_empty() {
                let _ = write!(o, " {k}=\"{}\"", in_attribute(t));
            }
        }
        if self.comments {
            o.push_str(" allowcomments=\"t\"");
        }
        if !self.instructions.is_empty() {
            o.push_str(" signinginstructionsset=\"t\"");
        }
        if !self.show_date {
            o.push_str(" showsigndate=\"f\"");
        }
        o + " issignatureline=\"t\"/>"
    }
    /// The whole drawing for a Word document: `n` tells it from the others, `picture` is its
    /// relationship, with its size in points.
    pub fn word(&self, n: u32, picture: &str, (w, h): (f32, f32)) -> String {
        let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        format!(
            "<w:pict>{}<v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_i{}\" type=\"#_x0000_t75\" style=\"width:{w:.2}pt;height:{h:.2}pt\"><v:imagedata xmlns:r=\"{rel}\" r:id=\"{}\" o:title=\"\"/><o:lock v:ext=\"edit\" ungrouping=\"t\" rotation=\"t\" cropping=\"t\" verticies=\"t\" text=\"t\" grouping=\"t\"/>{}</v:shape></w:pict>",
            crate::sheet_objects::SHAPE_TYPE,
            1024 + n,
            escape(picture),
            self.vml()
        )
    }
    /// The `loext:signatureline` of an ODF. `get` gives its attributes, without their prefix.
    pub fn from_odf(get: impl Fn(&str) -> Option<String>) -> SignatureLine {
        let text = |k: &str| cut(&get(k).unwrap_or_default());
        SignatureLine {
            id: get("id").and_then(|i| guid(&i)).unwrap_or_else(new_id),
            name: text("suggested-signer-name"),
            title: text("suggested-signer-title"),
            email: text("suggested-signer-email"),
            instructions: text("signing-instructions"),
            show_date: get("show-sign-date").as_deref() == Some("true"),
            comments: get("can-add-comment").as_deref() == Some("true"),
            provider: vec![],
        }
    }
    pub fn odf(&self) -> String {
        format!(
            "<loext:signatureline loext:id=\"{}\" loext:suggested-signer-name=\"{}\" loext:suggested-signer-title=\"{}\" loext:suggested-signer-email=\"{}\" loext:signing-instructions=\"{}\" loext:show-sign-date=\"{}\" loext:can-add-comment=\"{}\"/>",
            escape(&self.id),
            in_attribute(&self.name),
            in_attribute(&self.title),
            in_attribute(&self.email),
            in_attribute(&self.instructions),
            self.show_date,
            self.comments
        )
    }
    /// How it is seen before it is signed, as an EMF: the picture that Word and Excel give theirs.
    pub fn picture(&self) -> Vec<u8> {
        // In tenths of a pixel of 96 per inch.
        let (w, h) = (2560, 1280);
        let mut m = Emf::default();
        m.record(17, &[8]);
        m.record(9, &[w, h]);
        m.record(11, &[w / 10, h / 10]);
        m.record(18, &[1]);
        // The letters stand where it is said.
        m.record(22, &[24]);
        m.record(24, &[0]);
        m.record(38, &[1, 0, 10, 10, 0]);
        m.record(37, &[1]);
        m.text("X", 110, 780, 320);
        for (k, to) in [(27, 80), (54, w - 80)] {
            m.record(k, &[to, 820]);
        }
        for (t, y) in [(&self.name, 970), (&self.title, 1130)] {
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            let (t, size) = fitted(&t, (w - 220) as f32);
            m.text(&t, 110, y, size);
        }
        m.end(w / 10, h / 10)
    }
}
/// Different pictures that are made for the lines of a file that come without theirs.
const MAX_MADE: usize = 2_000;
/// The pictures made for the lines of a file, by what is seen in them. `T` is how they are kept.
pub struct Pictures<T>(std::collections::HashMap<[String; 2], T>);
impl<T> Default for Pictures<T> {
    fn default() -> Self {
        Pictures(Default::default())
    }
}
impl<T: Clone> Pictures<T> {
    /// The one of a line: `keep` is only called with those that were not there. With too many
    /// different ones, the rest have no words.
    pub fn of(&mut self, l: &SignatureLine, keep: impl FnOnce(Vec<u8>) -> T) -> T {
        let bare = self.0.len() >= MAX_MADE;
        let k = if bare { Default::default() } else { [l.name.clone(), l.title.clone()] };
        if let Some(t) = self.0.get(&k) {
            return t.clone();
        }
        let t = keep(if bare { SignatureLine::default().picture() } else { l.picture() });
        self.0.insert(k, t.clone());
        t
    }
}
/// A text for an attribute, where a line break would be read as a space.
fn in_attribute(t: &str) -> String {
    escape(t).replace('\n', "&#10;").replace('\t', "&#9;")
}
/// A line made smaller, and then cut, to fit. With its size.
fn fitted(t: &str, room: f32) -> (String, i32) {
    let long = |t: &str| t.chars().map(letter).sum::<f32>();
    let size = (room / long(t).max(0.1)).clamp(90., 120.);
    if long(t) * size <= room + 0.5 {
        return (t.into(), size as i32);
    }
    let mut left = room / size - letter('…');
    let s: String = t.chars().take_while(|c| {
        left -= letter(*c);
        left >= 0.
    }).collect();
    (s + "…", size as i32)
}

/// A metafile being written: its records, and how many there are.
#[derive(Default)]
struct Emf {
    b: Vec<u8>,
    n: u32,
    font: bool,
}
impl Emf {
    fn raw(&mut self, kind: u32, d: &[u8]) {
        self.b.extend(kind.to_le_bytes());
        self.b.extend((d.len() as u32 + 8).to_le_bytes());
        self.b.extend(d);
        self.n += 1;
    }
    fn record(&mut self, kind: u32, v: &[i32]) {
        self.raw(kind, &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
    }
    /// A line of text over `y`, with letters of that size.
    fn text(&mut self, t: &str, x: i32, y: i32, size: i32) {
        if t.is_empty() {
            return;
        }
        // LOGFONTW, and nothing in what an EXTLOGFONTW has after it.
        let mut f = vec![];
        [2, -size, 0, 0, 0, 400, 0, 0].iter().for_each(|v: &i32| f.extend(v.to_le_bytes()));
        let name: Vec<u16> = "Arial".encode_utf16().collect();
        (0..32).for_each(|i| f.extend(name.get(i).copied().unwrap_or(0).to_le_bytes()));
        f.resize(4 + 320, 0);
        if self.font {
            self.record(37, &[0x8000_000Du32 as i32]);
            self.record(40, &[2]);
        }
        self.font = true;
        self.raw(82, &f);
        self.record(37, &[2]);
        let units: Vec<u16> = t.encode_utf16().collect();
        let mut chars = units.iter().flat_map(|u| u.to_le_bytes()).collect::<Vec<_>>();
        chars.resize(chars.len().next_multiple_of(4), 0);
        let (at, one) = (76, 1f32);
        let mut d = vec![];
        [0, 0, -1, -1, 2].iter().for_each(|v: &i32| d.extend(v.to_le_bytes()));
        [one, one].iter().for_each(|v| d.extend(v.to_le_bytes()));
        [x, y, units.len() as i32, at, 0, 0, 0, -1, -1, at + chars.len() as i32].iter().for_each(|v| d.extend(v.to_le_bytes()));
        d.extend(&chars);
        // How far each letter is from the next, by where it ends so that nothing adds up.
        let (mut end, mut was) = (0f32, 0);
        for c in t.chars() {
            end += letter(c) * size as f32;
            let now = end.round() as i32;
            d.extend((now - was).to_le_bytes());
            if c.len_utf16() == 2 {
                d.extend(0i32.to_le_bytes());
            }
            was = now;
        }
        self.raw(84, &d);
    }
    /// The whole file, of that size in pixels.
    fn end(mut self, w: i32, h: i32) -> Vec<u8> {
        self.record(14, &[0, 16, 20]);
        let mut o = vec![];
        let mut put = |v: &[i32]| v.iter().for_each(|x| o.extend(x.to_le_bytes()));
        // Hundredths of a millimetre.
        let mm = |px: i32| (px as f32 * 2540. / 96.).round() as i32;
        put(&[1, 88, 0, 0, w - 1, h - 1, 0, 0, mm(w), mm(h), 0x464D_4520, 0x1_0000, 88 + self.b.len() as i32, self.n as i32 + 1, 3, 0, 0, 0, 1920, 1080, 508, 286]);
        o.extend(self.b);
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Tree;

    #[test]
    fn there_and_back() {
        let l = SignatureLine { name: "Ann \"A\" <Example>".into(), title: "Director & co".into(), email: "ann@example.org".into(), instructions: "Read it\nand sign".into(), show_date: false, comments: true, ..Default::default() };
        let back = |l: &SignatureLine| SignatureLine::of_shape(&Tree::read(format!("<v:shape xmlns:v=\"v\">{}</v:shape>", l.vml()).as_bytes()).unwrap().root).unwrap();
        assert_eq!(back(&l), l);
        assert!(l.vml().contains(NOBODY));
        // The one of another program stays its own.
        let own = SignatureLine { provider: vec![("provid", "{0123ABCD-0000-0000-0000-000000000001}".into()), ("sigprovurl", "https://example.org/?a&b".into()), ("addlxml", "<a b=\"1\"/>".into())], ..l.clone() };
        assert_eq!(back(&own), own);
        assert!(!own.vml().contains(NOBODY));
        let x = l.odf().replace("<loext:signatureline", "<loext:signatureline xmlns:loext=\"l\"");
        let n = crate::xml::Node::read(x.as_bytes()).unwrap();
        assert_eq!(SignatureLine::from_odf(|k| n.attr(k).map(String::from)), l);
        assert_ne!(SignatureLine::default().id, SignatureLine::default().id);
        let new = SignatureLine::default().id;
        assert_eq!(guid(&new), Some(new));
    }
    #[test]
    fn the_worst_that_may_come() {
        let long = "o".repeat(100_000);
        let l = SignatureLine::from_vml(|k| Some(match k {
            "issignatureline" => "t".into(),
            "id" => "no".into(),
            _ => long.clone(),
        })).unwrap();
        assert!(l.name.len() == MAX_TEXT && l.provider.is_empty() && guid(&l.id).is_some());
        assert_eq!(SignatureLine::from_vml(|_| None), None);
        assert!(l.picture().len() < 20_000);
        let (t, size) = fitted(&l.name, 2340.);
        assert!(t.ends_with('…') && size == 90 && t.chars().map(letter).sum::<f32>() * 90. <= 2341.);
        assert_eq!(fitted("Ann", 2340.), ("Ann".into(), 120));
        // Many without their picture share it, and there is an end to the different ones.
        let (mut p, mut n) = (Pictures::default(), 0);
        for i in 0..3 * MAX_MADE {
            let l = SignatureLine { name: (i / 2).to_string(), ..Default::default() };
            p.of(&l, |b| {
                n += 1;
                b.len()
            });
        }
        assert_eq!(n, MAX_MADE + 1);
    }
}
