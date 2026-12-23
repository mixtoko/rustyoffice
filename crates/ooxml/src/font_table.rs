//! What a text document says of its fonts (`word/fontTable.xml`): the ones it carries, and for
//! those that are not installed, another name or the kind of letter they are.
use crate::xml::Node;
use crate::{normal, Archive, Error, Package, Relationships};
use std::any::Any;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock};

/// More fonts than this are not looked at.
const MAX_FONTS: usize = 512;
/// Most bytes of fonts kept from one document, packed as they are in the file.
const MAX_PACKED: usize = 64 << 20;
/// Most bytes of fonts unpacked from one document.
const MAX_BYTES: usize = 64 << 20;

/// What whoever draws made of a font: here nothing is known of drawing.
pub type Made = Arc<dyn Any + Send + Sync>;

#[derive(Default)]
pub struct FontTable {
    pub fonts: Vec<Described>,
    /// Left to spend on opening those it carries: bytes and work.
    pub left: Mutex<Left>,
}
#[derive(Debug, Default)]
pub struct Left {
    pub bytes: usize,
    /// In the units of `fontfile`; `None` until something is spent.
    pub work: Option<usize>,
}
#[derive(Default)]
pub struct Described {
    pub family: String,
    /// The same in lower case.
    pub name: String,
    /// Its characters are drawings, in places of their own.
    pub symbols: bool,
    /// Other names to look for it by, or the font to use in its place.
    pub others: Vec<String>,
    pub kind: Option<Kind>,
    /// Regular, bold, italic and both.
    pub carried: [Option<Carried>; 4],
    /// The font once opened, as asked for: one may be made from the part of another.
    pub made: [OnceLock<Option<Made>>; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Serif,
    Sans,
    Fixed,
}
/// The part of a font. It is unpacked if something is written with it.
pub struct Carried {
    part: Arc<Part>,
    /// What its first bytes are mixed with; zeros if they are not.
    key: [u8; 16],
}
enum Part {
    /// A ZIP file with it alone.
    Packed(Vec<u8>),
    Plain(Arc<Vec<u8>>),
}

impl std::fmt::Debug for FontTable {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "FontTable({})", self.fonts.len())
    }
}

impl FontTable {
    /// `n` is the `w:fonts` element and `rels` the relationships of its part.
    pub fn read(q: &mut Package, n: &Node, rels: &Relationships) -> FontTable {
        let mut parts: HashMap<String, Option<Arc<Part>>> = HashMap::new();
        let mut room = MAX_PACKED;
        let mut carried = |f: &Node, k: &str| {
            let e = f.child(k)?;
            let r = e.rel("id").and_then(|i| rels.get(i)).filter(|r| !r.external && r.kind == "font")?;
            let part = parts.entry(normal(&r.target)).or_insert_with(|| {
                let p = q.alone(&r.target, room)?;
                room -= p.len();
                Some(Arc::new(p))
            });
            Some(Carried { part: part.clone()?, key: key(e.attr("fontKey").unwrap_or_default())? })
        };
        let of = |f: &Node, k: &str| f.child(k).and_then(|x| x.attr("val")).map(String::from);
        let mut fonts: Vec<Described> = vec![];
        for f in n.all_items("font").take(MAX_FONTS) {
            let Some(family) = f.attr("name").map(str::trim).filter(|n| !n.is_empty()) else { continue };
            // No other font is like one of symbols.
            let symbols = f.child("charset").and_then(|x| x.attr("val")).is_some_and(|v| v == "02");
            let kind = match (of(f, "family").as_deref(), of(f, "pitch").as_deref()) {
                _ if symbols => None,
                (Some("modern"), _) | (_, Some("fixed")) => Some(Kind::Fixed),
                (Some("roman"), _) => Some(Kind::Serif),
                (Some("swiss"), _) => Some(Kind::Sans),
                _ => None,
            };
            let others = of(f, "altName").filter(|_| !symbols).map(|a| a.split([',', ';']).map(str::trim).filter(|x| !x.is_empty()).take(8).map(String::from).collect()).unwrap_or_default();
            let carried = ["embedRegular", "embedBold", "embedItalic", "embedBoldItalic"].map(|k| carried(f, k));
            fonts.push(Described { family: family.into(), name: family.to_lowercase(), symbols, others, kind, carried, made: Default::default() });
        }
        FontTable { fonts, left: Mutex::new(Left { bytes: MAX_BYTES, work: None }) }
    }
    /// What it says of the font called `name`, in lower case.
    pub fn of(&self, name: &str) -> Option<&Described> {
        self.fonts.iter().find(|f| f.name == name)
    }
}

impl Part {
    fn len(&self) -> usize {
        match self {
            Part::Packed(b) => b.len(),
            Part::Plain(b) => b.len(),
        }
    }
}
impl Carried {
    /// The font file, of at most `most` bytes. All that is read is taken from `left`, of use or not:
    /// many fonts may name the same part.
    pub fn bytes(&self, most: usize, left: &mut usize) -> Option<Vec<u8>> {
        let most = most.min(*left);
        let mut b = match &*self.part {
            Part::Plain(b) => (b.len() <= most).then(|| b.to_vec())?,
            Part::Packed(z) => {
                let mut z: Archive = crate::archive(z).ok()?;
                let mut v = vec![];
                let read = std::io::Read::read_to_end(&mut std::io::Read::take(z.by_index(0).ok()?, most as u64 + 1), &mut v);
                if read.is_err() || v.len() > most {
                    *left -= v.len().min(*left);
                    return None;
                }
                v
            }
        };
        *left -= b.len();
        b.iter_mut().take(32).zip(self.key.iter().cycle()).for_each(|(x, k)| *x ^= k);
        Some(b)
    }
}

/// The 16 bytes of a `{GUID}`, from its end: how the first 32 of a font are mixed.
fn key(guid: &str) -> Option<[u8; 16]> {
    let mut k = [0; 16];
    if guid.is_empty() {
        return Some(k);
    }
    let digits: Vec<u8> = guid.chars().filter(|c| !matches!(c, '{' | '}' | '-')).map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    if digits.len() != 32 {
        return None;
    }
    k.iter_mut().zip(digits.chunks(2).rev()).for_each(|(k, d)| *k = d[0] << 4 | d[1]);
    Some(k)
}

/// A font mixed with a key made from it, which goes with it: how Word has them inside.
pub fn obfuscated(b: &[u8]) -> (String, Vec<u8>) {
    let f = crate::fingerprint(b);
    let (a, z) = (f ^ 0x9E37_79B9_7F4A_7C15, f.rotate_left(29) | 1);
    let guid = format!("{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFFF, z >> 48, z & 0xFFFF_FFFF_FFFF);
    let mut b = b.to_vec();
    let k = key(&guid).unwrap_or_default();
    b.iter_mut().take(32).zip(k.iter().cycle()).for_each(|(x, k)| *x ^= k);
    (guid, b)
}

impl Package {
    /// The table of fonts of the document in `rels`. It is read once: the parts of the fonts are
    /// copied as they are, without unpacking them.
    pub fn font_table(&mut self, rels: &Relationships) -> Option<Arc<FontTable>> {
        let part = &rels.values().find(|r| r.kind == "fontTable" && !r.external)?.target;
        let mark = self.fingerprint(part)?;
        if let Some((_, t)) = self.fonts.as_ref().filter(|f| f.0 == mark) {
            return Some(t.clone());
        }
        let n = self.xml(part).ok().filter(|n| n.is("fonts"))?;
        let rels = self.relationships(part);
        let t = Arc::new(FontTable::read(self, &n, &rels));
        self.fonts = Some((mark, t.clone()));
        Some(t)
    }
    /// A part as it is in the file, of at most `most` bytes.
    fn alone(&mut self, n: &str, most: usize) -> Option<Part> {
        if let Some((_, b)) = self.changes.get(&normal(n)) {
            return b.clone().filter(|b| b.len() <= most).map(Part::Plain);
        }
        let e = self.zip.as_mut()?.by_index_raw(*self.index.get(&normal(n))?).ok()?;
        if e.compressed_size() > most as u64 {
            return None;
        }
        let copy = |e| -> Result<Vec<u8>, Error> {
            let bad = |e: zip::result::ZipError| Error::Corrupt(e.to_string());
            let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
            z.raw_copy_file(e).map_err(bad)?;
            Ok(z.finish().map_err(bad)?.into_inner())
        };
        copy(e).ok().filter(|b| b.len() <= most).map(Part::Packed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELS: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"r1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/font\" Target=\"fonts/font1.odttf\"/>\
        <Relationship Id=\"r2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/font\" Target=\"http://example.com/x\" TargetMode=\"External\"/></Relationships>";
    fn package(fonts: &str, font: &[u8]) -> Package {
        let table = format!("<w:fonts xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{fonts}</w:fonts>");
        let mut q = Package::new(&[("word/fontTable.xml", &table), ("word/_rels/fontTable.xml.rels", RELS)]);
        q.set("word/fonts/font1.odttf", font.to_vec());
        q
    }
    fn table(q: &mut Package) -> Arc<FontTable> {
        let r = crate::Relationship { kind: "fontTable".into(), target: "word/fontTable.xml".into(), external: false };
        q.font_table(&[("a".to_string(), r)].into()).unwrap()
    }

    #[test]
    fn what_is_said_of_a_font() {
        let f = |name: &str, x: &str| format!("<w:font w:name=\"{name}\">{x}</w:font>");
        let all = [
            f("One", "<w:altName w:val=\"Uno, Un\"/><w:charset w:val=\"00\"/><w:family w:val=\"roman\"/><w:pitch w:val=\"variable\"/>"),
            f("Two", "<w:family w:val=\"swiss\"/>"),
            f("Three", "<w:family w:val=\"auto\"/><w:pitch w:val=\"fixed\"/>"),
            f("Four", "<w:altName w:val=\"Two\"/><w:charset w:val=\"02\"/><w:family w:val=\"roman\"/>"),
            f("", ""),
            "<w:font/>".into(),
            f("Five", "<w:family w:val=\"auto\"/>"),
        ];
        let t = table(&mut package(&all.concat(), b""));
        let v: Vec<_> = t.fonts.iter().map(|f| (&*f.name, f.others.len(), f.kind)).collect();
        assert_eq!(v, [("one", 2, Some(Kind::Serif)), ("two", 0, Some(Kind::Sans)), ("three", 0, Some(Kind::Fixed)), ("four", 0, None), ("five", 0, None)]);
        assert!(t.of("two").is_some() && t.of("Two").is_none());
    }

    #[test]
    fn the_font_is_unmixed() {
        let font: Vec<u8> = (0..100).collect();
        let guid = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
        let mixed: Vec<u8> = font.iter().enumerate().map(|(i, x)| if i < 32 { x ^ (0xFF - 0x11 * (i % 16) as u8) } else { *x }).collect();
        let e = |k: &str, id: &str| format!("<w:font w:name=\"X\"><w:embedBold w:fontKey=\"{k}\" r:id=\"{id}\"/></w:font>");
        // Packed in a file, and changed since it was opened.
        for saved in [false, true] {
            let open = |k: &str, id: &str, b: &[u8]| {
                let mut q = package(&e(k, id), b);
                if saved {
                    q = Package::from_bytes(q.write().unwrap()).unwrap();
                }
                let t = table(&mut q);
                assert!(t.fonts[0].carried[0].is_none());
                t.fonts[0].carried[1].as_ref().map(|c| (c.bytes(100, &mut 1000), c.bytes(99, &mut 1000)))
            };
            assert_eq!(open(guid, "r1", &mixed), Some((Some(font.clone()), None)));
            assert_eq!(open("{00000000-0000-0000-0000-000000000000}", "r1", &font), Some((Some(font.clone()), None)));
            let (own, b) = obfuscated(&font);
            assert!(b != font && b[32..] == font[32..]);
            assert_eq!(open(&own, "r1", &b), Some((Some(font.clone()), None)));
            // A key that is not one, a part that is elsewhere, and one that is not there.
            for (k, id) in [("{0}", "r1"), ("{zz112233-4455-6677-8899-AABBCCDDEEFF}", "r1"), (guid, "r2"), (guid, "r3")] {
                assert_eq!(open(k, id, &mixed), None, "{k} {id}");
            }
        }
    }

    #[test]
    fn it_is_read_once_and_each_part_kept_once() {
        let one = "<w:font w:name=\"X\"><w:embedRegular r:id=\"r1\"/><w:embedBold r:id=\"r1\"/></w:font>".repeat(MAX_FONTS + 5);
        let mut q = package(&one, &[7; 1000]);
        let t = table(&mut q);
        assert_eq!(t.fonts.len(), MAX_FONTS);
        assert!(Arc::ptr_eq(&t, &table(&mut q)));
        let part = |i: usize, k: usize| &t.fonts[i].carried[k].as_ref().unwrap().part;
        assert!(Arc::ptr_eq(part(0, 0), part(MAX_FONTS - 1, 1)));
        // What is read counts each time, also if it is too large to be of use.
        let of_file = table(&mut Package::from_bytes(q.write().unwrap()).unwrap());
        let mut left = 2500;
        let read = |left: &mut usize, most| of_file.fonts[0].carried[0].as_ref().unwrap().bytes(most, left).map(|b| b.len());
        assert_eq!((read(&mut left, 1000), left), (Some(1000), 1500));
        assert_eq!((read(&mut left, 999), left), (None, 500));
        assert_eq!((read(&mut left, 1000), left), (None, 0));
        // Until it changes.
        let other = String::from_utf8(q.part("word/fontTable.xml").unwrap()).unwrap().replacen("\"X\"", "\"Y\"", 1);
        q.set("word/fontTable.xml", other.into_bytes());
        assert_eq!(table(&mut q).fonts[0].name, "y");
    }
}
