//! What can still be read of a DOCX, XLSX, PPTX, ODT, ODS or ODP that is cut short: a download that
//! stopped, a memory stick that was taken out. The list of what a ZIP has is at its end, so without
//! the end nobody opens it, but each part says its own name before its content.
//!
//! The parts that came whole are never kept uncompressed: they are looked at and copied as they
//! are, so that this takes no more memory than the file.
use crate::{pack, resolve, MAX_PART, MAX_TOTAL};
use flate2::{Crc, Decompress, FlushDecompress, Status};
use std::collections::{BTreeMap, HashSet};

const MAIN: [&str; 4] = ["word/document.xml", "xl/workbook.xml", "ppt/presentation.xml", ODF];
const ODF: &str = "content.xml";
const TYPES: &str = "[content_types].xml";
const MANIFEST: &str = "meta-inf/manifest.xml";
/// Parts that are looked at, whether they are of use or not, and levels of an XML that are followed.
const MOST: usize = 20_000;
const DEEP: usize = 2_000;
/// Letters of the name of a part.
const LONG: usize = 512;
/// Bytes of all the relationships and types that are changed; beyond that they stay as they are.
const CHANGED: usize = 16 << 20;
/// Bytes of the parts that are cut, already uncompressed.
const CUT: usize = 256 << 20;

/// A part, as it goes in the new package.
struct Part<'a> {
    name: String,
    data: Data<'a>,
}
enum Data<'a> {
    /// As it came: its method, its checksum and its size.
    Whole(&'a [u8], u16, u32, u32),
    Made(Vec<u8>),
}
/// By their name in lower case, which is how they are told apart.
type Parts<'a> = BTreeMap<String, Part<'a>>;

fn made(parts: &mut Parts, name: &str, b: Vec<u8>) {
    parts.insert(name.to_ascii_lowercase(), Part { name: name.into(), data: Data::Made(b) });
}

/// The package with the whole parts, and with what there is of the last one. `None` if the main
/// one is not there: there is nothing to show without it.
pub fn salvage(b: &[u8]) -> Option<Vec<u8>> {
    let mut parts = read(b);
    let main = *MAIN.iter().find(|m| parts.contains_key(**m))?;
    // All of it came, and it may not be right: up to where it is.
    let whole = match &parts[main].data {
        Data::Whole(raw, method, _, size) if *size as usize <= CUT => Some(Inflater::new().run(raw, *method, &mut { MAX_PART }, CUT).kept),
        _ => None,
    };
    if let Some(x) = whole.filter(|b| !b.contains(&0)).and_then(|b| mended(b.clone()).filter(|x| *x != b)) {
        made(&mut parts, main, x);
    }
    if main == ODF {
        parts.contains_key("mimetype").then_some(())?;
        // Without the end nothing says whether it has a password, but then this is not an XML.
        let Data::Whole(raw, method, ..) = parts[ODF].data else { return written(with_manifest(parts)) };
        let first = Inflater::new().run(raw, method, &mut { MAX_PART }, 64).kept;
        let first = first.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&first).trim_ascii_start();
        first.starts_with(b"<").then_some(())?;
        return written(with_manifest(parts));
    }
    fill(&mut parts, main).then_some(())?;
    written(parts)
}
/// The manifest is the last one that is written.
fn with_manifest(mut parts: Parts) -> Parts {
    if !parts.contains_key(MANIFEST) {
        let mime = match &parts["mimetype"].data {
            Data::Whole(raw, method, ..) => Inflater::new().run(raw, *method, &mut { MAX_PART }, 128).kept,
            Data::Made(b) => b.clone(),
        };
        let mime = String::from_utf8_lossy(&mime);
        let m = format!("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{}\"/></manifest:manifest>", crate::tree::escape(mime.trim()));
        made(&mut parts, "META-INF/manifest.xml", m.into_bytes());
    }
    parts
}

/// What comes out of a compressed part. One for all of them: it is big.
struct Inflater {
    z: Decompress,
    piece: Vec<u8>,
}
struct Inflated {
    /// Bytes of the file that it takes.
    used: usize,
    size: usize,
    crc: u32,
    whole: bool,
    /// The first bytes of what comes out.
    kept: Vec<u8>,
}
impl Inflater {
    fn new() -> Self {
        Inflater { z: Decompress::new(false), piece: vec![0; 64 << 10] }
    }
    /// Takes what comes out from `left`, and stops when there is no more; `keep` bytes are kept.
    fn run(&mut self, b: &[u8], method: u16, left: &mut u64, keep: usize) -> Inflated {
        let most = MAX_PART.min(*left) as usize;
        let mut crc = Crc::new();
        if method == 0 {
            let whole = b.len() <= most;
            let x = &b[..b.len().min(most)];
            crc.update(x);
            *left -= x.len() as u64;
            return Inflated { used: x.len(), size: x.len(), crc: crc.sum(), whole, kept: x[..x.len().min(keep)].to_vec() };
        }
        self.z.reset(false);
        let (mut size, mut kept, mut whole) = (0, vec![], false);
        while size <= most {
            let (from, before) = (self.z.total_in() as usize, self.z.total_out());
            let r = self.z.decompress(&b[from..], &mut self.piece, FlushDecompress::None);
            let n = (self.z.total_out() - before) as usize;
            crc.update(&self.piece[..n]);
            kept.extend(&self.piece[..n.min(keep - kept.len())]);
            size += n;
            match r {
                Ok(Status::StreamEnd) => {
                    whole = size <= most;
                    break;
                }
                Ok(_) if n > 0 || self.z.total_in() as usize > from => {}
                _ => break,
            }
        }
        *left = left.saturating_sub(size as u64);
        Inflated { used: self.z.total_in() as usize, size, crc: crc.sum(), whole, kept }
    }
}

/// The parts, one after another, as their own headers say.
fn read(b: &[u8]) -> Parts<'_> {
    let mut parts = Parts::new();
    let (mut at, mut left, mut changed, mut cut) = (0, MAX_TOTAL / 2, CHANGED, CUT);
    let mut z = Inflater::new();
    let two = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let four = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    for _ in 0..MOST {
        let Some(i) = b.get(at..).and_then(|x| memchr::memmem::find(x, b"PK\x03\x04")) else { break };
        let i = at + i;
        at = i + 4;
        let Some((flags, method, packed, name, extra)) = (|| Some((two(i + 6)?, two(i + 8)?, four(i + 18)?, two(i + 26)? as usize, two(i + 28)? as usize)))() else { break };
        let start = i + 30 + name + extra;
        let (Some(name), Some(content)) = (b.get(i + 30..i + 30 + name), b.get(start..)) else { break };
        let Some(name) = Some(name).filter(|n| n.len() <= LONG).and_then(|n| std::str::from_utf8(n).ok()) else { continue };
        // The size may go after it, and then only what is compressed says where it ends.
        let told = flags & 8 == 0;
        let (content, all) = match method {
            _ if flags & 1 == 1 => continue,
            0 if told => (&content[..packed.min(content.len())], packed <= content.len()),
            8 => (content, true),
            _ => continue,
        };
        let name = name.replace('\\', "/");
        let name = name.trim_start_matches('/');
        let key = name.to_ascii_lowercase();
        let is_xml = [".xml", ".rels", ".vml"].iter().any(|e| key.ends_with(e));
        let is_changed = key.ends_with(".rels") || key == TYPES;
        let x = z.run(content, method, &mut left, if is_changed { changed } else { 0 });
        at = start + x.used;
        let wanted = !name.is_empty() && !name.ends_with('/') && !name.contains("..") && !parts.contains_key(&key);
        let data = if !wanted {
            None
        } else if x.whole && all {
            if is_changed && x.size <= changed {
                changed -= x.size;
                Some(Data::Made(x.kept))
            } else {
                Some(Data::Whole(&content[..x.used], method, x.crc, x.size as u32))
            }
        } else if is_xml {
            let again = z.run(content, method, &mut { MAX_PART }, cut).kept;
            cut -= again.len();
            mended(again).map(Data::Made)
        } else {
            None
        };
        if let Some(data) = data {
            parts.insert(key, Part { name: name.into(), data });
        }
        if left == 0 {
            break;
        }
    }
    parts
}

/// A ZIP with those parts.
fn written(parts: Parts) -> Option<Vec<u8>> {
    let (mut o, mut list, mut count) = (vec![], vec![], 0u16);
    // An ODF says what it is in the first one.
    let first = |k: &str| k == "mimetype";
    let (begin, rest): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| first(&p.0));
    for (_, p) in begin.into_iter().chain(rest) {
        let made;
        let (raw, method, crc, size): (Vec<&[u8]>, u16, u32, u32) = match p.data {
            Data::Whole(raw, method, crc, size) => (vec![raw], method, crc, size),
            Data::Made(b) => {
                let size = b.len() as u32;
                if b.is_empty() {
                    (vec![], 0, 0, 0)
                } else {
                    made = pack::pieces(&b)?;
                    (made.0.iter().map(|x| &x[..]).collect(), 8, made.1, size)
                }
            }
        };
        let packed: usize = raw.iter().map(|x| x.len()).sum();
        let at = u32::try_from(o.len()).ok()?;
        let mut head = vec![];
        // The names are in UTF-8.
        for x in [20, 0x800, method, 0, 0x21] {
            head.extend(u16::to_le_bytes(x));
        }
        for x in [crc, u32::try_from(packed).ok()?, size] {
            head.extend(x.to_le_bytes());
        }
        head.extend(u16::try_from(p.name.len()).ok()?.to_le_bytes());
        head.extend([0, 0]);
        o.extend(b"PK\x03\x04");
        o.extend(&head);
        o.extend(p.name.as_bytes());
        raw.iter().for_each(|x| o.extend(*x));
        list.extend(b"PK\x01\x02\x14\0");
        list.extend(&head);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(p.name.as_bytes());
        count = count.checked_add(1)?;
    }
    let at = u32::try_from(o.len()).ok()?;
    o.extend(&list);
    o.extend(b"PK\x05\x06\0\0\0\0");
    o.extend(count.to_le_bytes());
    o.extend(count.to_le_bytes());
    o.extend(u32::try_from(list.len()).ok()?.to_le_bytes());
    o.extend(at.to_le_bytes());
    o.extend([0, 0]);
    Some(o)
}

/// An XML that is cut or damaged, up to its last whole tag that is right and with everything closed.
fn mended(mut b: Vec<u8>) -> Option<Vec<u8>> {
    // What is not text is damage. In UTF-16 it is all like that, and it is only cut.
    if !b.contains(&0) {
        let good = std::str::from_utf8(&b).map_or_else(|e| e.valid_up_to(), str::len);
        let odd = b[..good].iter().position(|c| *c < 32 && !matches!(c, b'\t' | b'\n' | b'\r'));
        b.truncate(odd.unwrap_or(good));
    }
    let mut open: Vec<std::ops::Range<usize>> = vec![];
    let (mut at, mut end, mut any) = (0, 0, false);
    while let Some(i) = memchr::memchr(b'<', b.get(at..)?) {
        let i = at + i;
        let rest = &b[i..];
        let until = |s: &[u8]| memchr::memmem::find(rest, s).map(|n| n + s.len());
        let long = if rest.starts_with(b"<!--") {
            until(b"-->")
        } else if rest.starts_with(b"<![CDATA[") {
            until(b"]]>")
        } else if rest.starts_with(b"<?") {
            until(b"?>")
        } else {
            tag_end(rest)
        };
        let Some(long) = long else { break };
        let tag = &rest[..long];
        match tag.get(1) {
            Some(b'!' | b'?') => {}
            Some(b'/') => {
                // It closes something else: from here on nobody knows what goes where.
                if open.last().is_none_or(|n| b[n.clone()] != *tag[2..long - 1].trim_ascii_end()) {
                    break;
                }
                open.pop();
            }
            _ => {
                any = true;
                if !tag.ends_with(b"/>") {
                    let name = &tag[1..];
                    let n = name.iter().position(|c| c.is_ascii_whitespace() || *c == b'>').unwrap_or(name.len());
                    open.push(i + 1..i + 1 + n);
                    if open.len() > DEEP {
                        return None;
                    }
                }
            }
        }
        at = i + long;
        end = at;
        // The root is closed: what follows is of no use.
        if any && open.is_empty() {
            break;
        }
    }
    if !any {
        return None;
    }
    let mut ends = vec![];
    for n in open.into_iter().rev() {
        ends.extend(b"</");
        ends.extend(&b[n]);
        ends.push(b'>');
    }
    b.truncate(end);
    b.extend(ends);
    Some(b)
}
/// Where a tag ends, whatever its attributes say.
fn tag_end(b: &[u8]) -> Option<usize> {
    let mut quote = None;
    for (i, c) in b.iter().enumerate() {
        match (quote, c) {
            (None, b'>') => return Some(i + 1),
            (None, b'"' | b'\'') => quote = Some(*c),
            (Some(q), c) if q == *c => quote = None,
            _ => {}
        }
    }
    None
}

/// What other programs need too: the types and where the main part is, no relationship to parts
/// that did not come, and an empty sheet for each one of those. False if it had sheets or slides
/// and none came: it would be seen empty, as if that was all there was.
fn fill(parts: &mut Parts, main: &str) -> bool {
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    if !parts.contains_key("_rels/.rels") {
        made(parts, "_rels/.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"{main}\"/></Relationships>").into_bytes());
    }
    let mut names: HashSet<String> = parts.keys().cloned().collect();
    let mut sheets = vec![];
    let (mut came, mut lost) = (false, false);
    for (n, p) in parts.iter_mut().filter(|p| p.0.ends_with(".rels")) {
        // `a/_rels/b.xml.rels` is of `a/b.xml`.
        let dir = n.split("_rels/").next().unwrap_or("").trim_end_matches('/');
        let Data::Made(b) = &mut p.data else { continue };
        let Ok(x) = std::str::from_utf8(b) else { continue };
        *b = without(x, "Relationship", |tag| {
            let target = attribute(tag, " Target=").unwrap_or("");
            if attribute(tag, " TargetMode=").is_some_and(|m| m.eq_ignore_ascii_case("External")) || target.starts_with('#') {
                return true;
            }
            let to = resolve(dir, target);
            if main.rsplit_once('/').is_some_and(|m| m.0 == dir) && attribute(tag, " Type=").is_some_and(|t| ["/worksheet", "/chartsheet", "/dialogsheet", "/slide"].iter().any(|e| t.ends_with(e))) {
                let there = names.contains(&to.to_ascii_lowercase());
                (came, lost) = (came || there, lost || !there);
            }
            if names.contains(&to.to_ascii_lowercase()) {
                return true;
            }
            let sheet = attribute(tag, " Type=").is_some_and(|t| t.ends_with("/worksheet")) && sheets.len() < 1000 && to.len() <= LONG;
            if sheet {
                names.insert(to.to_ascii_lowercase());
                sheets.push(to);
            }
            sheet
        })
        .into_bytes();
    }
    if lost && !came {
        return false;
    }
    for n in sheets {
        made(parts, &n, format!("<worksheet xmlns=\"{MAIN_NS}\"><sheetData/></worksheet>").into_bytes());
    }
    let types = match parts.get(TYPES).map(|p| &p.data) {
        // Too long to be true: it stays as it is.
        Some(Data::Whole(..)) => return true,
        Some(Data::Made(b)) => std::str::from_utf8(b).ok(),
        None => None,
    };
    let types = types.unwrap_or("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/><Default Extension=\"wmf\" ContentType=\"image/x-wmf\"/></Types>");
    let mut said = HashSet::new();
    let mut types = without(types, "Override", |tag| {
        let n = attribute(tag, " PartName=").unwrap_or("").trim_start_matches('/').to_ascii_lowercase();
        let there = names.contains(&n);
        if there {
            said.insert(n);
        }
        there
    });
    let mut more = String::new();
    for (k, p) in parts.iter().filter(|p| !said.contains(p.0)) {
        if let Some(t) = type_of(k) {
            more += &format!("<Override PartName=\"/{}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}+xml\"/>", p.name);
        }
    }
    if let Some(i) = types.rfind("</") {
        types.insert_str(i, &more);
    }
    made(parts, "[Content_Types].xml", types.into_bytes());
    true
}
/// The type of the parts that no document can do without, by their name in lower case.
fn type_of(n: &str) -> Option<&'static str> {
    let safe = n.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c));
    Some(match n {
        _ if !safe => return None,
        "word/document.xml" => "wordprocessingml.document.main",
        "word/styles.xml" => "wordprocessingml.styles",
        "word/numbering.xml" => "wordprocessingml.numbering",
        "word/settings.xml" => "wordprocessingml.settings",
        "word/footnotes.xml" => "wordprocessingml.footnotes",
        "word/comments.xml" => "wordprocessingml.comments",
        "xl/workbook.xml" => "spreadsheetml.sheet.main",
        "xl/styles.xml" => "spreadsheetml.styles",
        "xl/sharedstrings.xml" => "spreadsheetml.sharedStrings",
        "ppt/presentation.xml" => "presentationml.presentation.main",
        _ if n.contains("_rels/") => return None,
        _ if n.starts_with("word/header") => "wordprocessingml.header",
        _ if n.starts_with("word/footer") => "wordprocessingml.footer",
        _ if n.starts_with("xl/worksheets/") => "spreadsheetml.worksheet",
        _ if n.starts_with("ppt/slides/") => "presentationml.slide",
        _ if n.starts_with("ppt/slidelayouts/") => "presentationml.slideLayout",
        _ if n.starts_with("ppt/slidemasters/") => "presentationml.slideMaster",
        _ if n.contains("/theme/") => "theme",
        _ => return None,
    })
}
/// An XML without the elements of a name that `keep` does not want. They have nothing inside.
fn without(x: &str, name: &str, mut keep: impl FnMut(&str) -> bool) -> String {
    let (mut out, mut at) = (String::with_capacity(x.len()), 0);
    let begin = format!("<{name}");
    while let Some(i) = x[at..].find(&begin).map(|i| at + i) {
        let Some(long) = tag_end(&x.as_bytes()[i..]) else { break };
        let tag = &x[i..i + long];
        out += &x[at..i];
        at = i + long;
        // `<Relationships` begins the same.
        if !tag.as_bytes().get(begin.len()).is_some_and(|c| c.is_ascii_whitespace()) || !tag.ends_with("/>") || keep(tag) {
            out += tag;
        }
    }
    out + &x[at..]
}
/// `name` comes with the space before it and the `=`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let v = &tag[tag.find(name)? + name.len()..];
    let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    v[1..].split_once(quote).map(|x| x.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Package;

    fn text(q: &mut Package, n: &str) -> String {
        String::from_utf8(q.part(n).unwrap().to_vec()).unwrap()
    }
    const DOC: &str = "<w:document xmlns:w=\"w\"><w:body><!-- > --><w:p a=\"1>2\"><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:br/><w:t>two</w:t></w:r></w:p></w:body></w:document>";

    #[test]
    fn a_cut_xml_is_closed() {
        assert_eq!(mended(b"<a><b c='>'>x</b><d".to_vec()), Some(b"<a><b c='>'>x</b></a>".to_vec()));
        assert_eq!(mended(b"<?xml version=\"1.0\"?><a><b/><c>tex".to_vec()), Some(b"<?xml version=\"1.0\"?><a><b/><c></c></a>".to_vec()));
        assert_eq!(mended(b"<a/>more<b>".to_vec()), Some(b"<a/>".to_vec()));
        for bad in [&b""[..], b"text", b"<?xml", b"</a>", b"<"] {
            assert_eq!(mended(bad.to_vec()), None);
        }
        assert_eq!(mended("<a>".repeat(DEEP + 1).into_bytes()), None);
        // At any place, what comes out is an XML.
        for i in 0..DOC.len() {
            if let Some(b) = mended(DOC.as_bytes()[..i].to_vec()) {
                crate::xml::Node::read(&b).unwrap_or_else(|e| panic!("{i}: {e}"));
            }
        }
    }
    /// What is damaged in the middle of a text, and in the middle of its tags.
    #[test]
    fn a_damaged_xml_is_read_up_to_there() {
        for (bad, good) in [
            (&b"<a><b>one</b><b>t\xffwo</b></a>"[..], "<a><b>one</b><b></b></a>"),
            (b"<a><b>one</b><b>t\x01wo</b></a>", "<a><b>one</b><b></b></a>"),
            (b"<a><b>one</b><c>two</d></a>", "<a><b>one</b><c></c></a>"),
            (b"<a><b>one</b ></a>", "<a><b>one</b ></a>"),
        ] {
            assert_eq!(mended(bad.to_vec()).map(|b| String::from_utf8(b).unwrap()).as_deref(), Some(good));
        }
    }
    #[test]
    fn a_cut_package_is_read() {
        let rels = "<Relationships xmlns=\"r\"><Relationship Id=\"a\" Type=\"x/styles\" Target=\"styles.xml\"/><Relationship Id=\"b\" Type=\"x/image\" Target=\"/word/media/a.png\"/><Relationship Id=\"c\" Type=\"x/hyperlink\" Target=\"http://a.b/\" TargetMode=\"External\"/></Relationships>";
        let mut q = Package::new(&[("word/_rels/document.xml.rels", rels), ("word/document.xml", DOC), ("word/styles.xml", "<w:styles xmlns:w=\"w\"></w:styles>")]);
        let noise: Vec<u8> = (0..4000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        q.set("word/z.bin", noise);
        let b = q.write().unwrap();
        let cut = &b[..b.len() * 3 / 4];
        assert!(Package::from_bytes(cut.to_vec()).is_err());
        let mut p = Package::from_bytes(salvage(cut).unwrap()).unwrap();
        assert_eq!(text(&mut p, "word/document.xml"), DOC);
        assert!(p.exists("word/styles.xml") && !p.exists("word/z.bin"));
        let r = text(&mut p, "word/_rels/document.xml.rels");
        assert!(r.contains("styles.xml") && r.contains("http://a.b/") && !r.contains("a.png"), "{r}");
        let t = text(&mut p, "[Content_Types].xml");
        assert!(t.contains("\"/word/document.xml\"") && t.contains("\"/word/styles.xml\""), "{t}");
        assert!(text(&mut p, "_rels/.rels").contains("word/document.xml"));
        // Whatever the cut, and with things changed: it does not break.
        for i in 0..b.len() {
            if let Some(x) = salvage(&b[..i]) {
                Package::from_bytes(x).unwrap();
            }
            let mut c = b.clone();
            c[i] ^= 0x55;
            let _ = salvage(&c);
        }
        assert_eq!(salvage(b"PK\x03\x04"), None);
        assert_eq!(salvage(&[]), None);
    }
    #[test]
    fn a_sheet_that_did_not_come_is_empty() {
        let rels = "<Relationships xmlns=\"r\"><Relationship Id=\"a\" Type=\"x/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"b\" Type=\"x/worksheet\" Target=\"odd/two.xml\"/></Relationships>";
        let cut = |parts: &[(&str, &str)]| {
            let b = Package::new(parts).write().unwrap();
            b[..memchr::memmem::find(&b, b"PK\x01\x02").unwrap()].to_vec()
        };
        // With none of them there is nothing to show, and an empty one is not what it had.
        assert_eq!(salvage(&cut(&[("xl/_rels/workbook.xml.rels", rels), ("xl/workbook.xml", "<workbook/>")])), None);
        let slides = "<Relationships xmlns=\"r\"><Relationship Id=\"a\" Type=\"x/slide\" Target=\"slides/slide1.xml\"/></Relationships>";
        assert_eq!(salvage(&cut(&[("ppt/_rels/presentation.xml.rels", slides), ("ppt/presentation.xml", "<p:presentation xmlns:p=\"p\"/>")])), None);
        assert!(salvage(&cut(&[("ppt/_rels/presentation.xml.rels", "<Relationships xmlns=\"r\"/>"), ("ppt/presentation.xml", "<p:presentation xmlns:p=\"p\"/>")])).is_some());
        let b = cut(&[("xl/_rels/workbook.xml.rels", rels), ("xl/workbook.xml", "<workbook/>"), ("xl/odd/two.xml", "<worksheet><sheetData/></worksheet>")]);
        let end = b.len();
        let mut p = Package::from_bytes(salvage(&b[..end]).unwrap()).unwrap();
        assert!(text(&mut p, "xl/worksheets/sheet1.xml").contains("<sheetData/>"));
    }
    #[test]
    fn a_cut_odf_is_read() {
        let mut q = Package::new(&[("content.xml", "<office:document-content><office:body>one</office:body></office:document-content>"), ("mimetype", "application/vnd.oasis.opendocument.text")]);
        let b = q.write().unwrap();
        let end = memchr::memmem::find(&b, b"PK\x01\x02").unwrap();
        let x = salvage(&b[..end]).unwrap();
        assert!(x[30..].starts_with(b"mimetype"));
        let mut p = Package::from_bytes(x).unwrap();
        assert!(text(&mut p, "content.xml").contains("one") && text(&mut p, "META-INF/manifest.xml").contains("opendocument.text\""));
        // With a password it is not an XML, and it is not known which one it had.
        q.set("content.xml", vec![7; 90]);
        let b = q.write().unwrap();
        assert_eq!(salvage(&b[..b.len() - 30]), None);
    }
    /// One header after another with nothing behind, thousands of parts and of relationships to others: the
    /// time goes with the size of the file. Each one of these took from seconds to minutes.
    #[test]
    fn a_hostile_one_is_soon_read() {
        let part = |o: &mut Vec<u8>, n: &str, method: u8, b: &[u8]| {
            o.extend(b"PK\x03\x04\x14\0\0\0");
            o.extend([method, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            o.extend((b.len() as u32).to_le_bytes());
            o.extend((b.len() as u32).to_le_bytes());
            o.extend([n.len() as u8, 0, 0, 0]);
            o.extend(n.as_bytes());
            o.extend(b);
        };
        let start = std::time::Instant::now();
        let mut o = vec![];
        let rels: String = (0..30_000).map(|i| format!("<Relationship Type=\"x/image\" Target=\"no{i}.png\"/>")).collect();
        let types: String = (0..30_000).map(|i| format!("<Override PartName=\"/no{i}.xml\" ContentType=\"a\"/>")).collect();
        part(&mut o, "word/_rels/document.xml.rels", 0, format!("<Relationships>{rels}</Relationships>").as_bytes());
        part(&mut o, "[Content_Types].xml", 0, format!("<Types>{types}</Types>").as_bytes());
        part(&mut o, "word/document.xml", 0, DOC.as_bytes());
        (0..MOST).for_each(|i| part(&mut o, &format!("word/header{i}.xml"), 0, b"<a/>"));
        let mut p = Package::from_bytes(salvage(&o).unwrap()).unwrap();
        assert!(p.exists("word/header1000.xml") && !p.exists(&format!("word/header{MOST}.xml")));
        assert!(!text(&mut p, "word/_rels/document.xml.rels").contains("no1.png") && text(&mut p, "[Content_Types].xml").contains("header1000.xml"));
        let mut o = vec![];
        part(&mut o, "word/document.xml", 0, DOC.as_bytes());
        (0..500_000).for_each(|_| part(&mut o, "abc", 8, b"\xff"));
        assert!(salvage(&o).is_some());
        // It takes a tenth of it, but the machine may be busy.
        assert!(start.elapsed().as_secs() < 20);
    }
}
