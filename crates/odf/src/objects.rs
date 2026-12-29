//! Documents inside others. In ODF an object is a folder of the package with the parts of its own
//! document; in OOXML it is a whole file in one part. An ODF one travels as a file of its own, so
//! that going to OOXML and back leaves it as it was; those of Office are translated on their way
//! to ODF, which only takes its own documents, and what is of neither goes byte by byte.
use ooxml::light_sort::LightSort as _;
use ooxml::embedded::{by_ext, format, Kind, MAX_BYTES, MAX_OBJECTS};
use ooxml::stand_in;
use ooxml::xml::Node;
use ooxml::Package;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::sync::{Arc, OnceLock};

/// Said when an object has no picture that is seen.
pub const UNSEEN: &str = "Algunos objetos incrustados no se ven.";
/// Said when one of ours goes in the format it had, and not in the one of the document.
pub const AS_IT_WAS: &str = "Algunos objetos incrustados se guardan tal cual, sin cambiar de formato: puede que otros programas no los abran.";
/// Said when what changes format had macros inside.
pub const MACROS: &str = "Las macros de los objetos incrustados no se guardan.";

/// Documents one inside another that are translated. Deeper, they are left as they come.
const MAX_DEPTH: usize = 3;
/// More parts than these in an object are not gathered.
const MAX_PARTS: usize = 5000;
/// Entries of the manifest that are looked at to gather all the objects of a file.
const MAX_ENTRIES: usize = 200_000;
/// What the objects of one file may take, all together.
const MAX_ALL: usize = 256 << 20;
/// What the preview LibreOffice paints of an object (StarView metafile) is called.
pub(crate) const METAFILE_EXT: &str = "svm";
pub(crate) const METAFILE_KIND: &str = "application/x-openoffice-gdimetafile;windows_formatname=&quot;GDIMetaFile&quot;";
pub(crate) fn is_metafile(b: &[u8]) -> bool {
    b.starts_with(stand_in::METAFILE)
}

/// What an object has inside, as a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Object {
    pub data: Arc<Vec<u8>>,
    pub ext: &'static str,
    /// The program it is of.
    pub prog: String,
    /// What tells it apart, once it has been needed.
    content: Arc<OnceLock<u128>>,
}
impl Object {
    pub fn new(data: Vec<u8>, prog: &str) -> Option<Object> {
        if data.is_empty() || data.len() > MAX_BYTES {
            return None;
        }
        Some(match format(&data) {
            Some(f) => Object { data: Arc::new(data), ext: f.ext, prog: f.prog.into(), content: Default::default() },
            None => Object { data: Arc::new(data), ext: "bin", prog: if prog.is_empty() { "Package".into() } else { prog.into() }, content: Default::default() },
        })
    }
    /// What goes behind the picture of a frame of that size in points where it is shown, when the
    /// one that comes says nothing here, to paint it when it is shown.
    pub fn key(&self, size: (f32, f32)) -> stand_in::Key {
        stand_in::Key::new(self.content(), size)
    }
    /// What tells it apart: two that are the same byte by byte say the same.
    pub fn content(&self) -> u128 {
        *self.content.get_or_init(|| stand_in::content(&self.data))
    }
    /// The kind of the relationship to it, and the type of its content.
    pub fn relationship(&self) -> &'static str {
        ooxml::embedded::relationship(&self.data)
    }
    pub fn content_type(&self) -> &'static str {
        by_ext(self.ext).map_or("application/vnd.openxmlformats-officedocument.oleObject", |f| f.content)
    }
    /// Its part in a package of Office, in the folder of embedded files.
    pub fn part(&self, n: usize) -> String {
        format!("oleObject{}.{}", n + 1, self.ext)
    }
}

/// What the pictures of objects may take that are the same one with something else behind.
pub(crate) const MAX_COPIES: usize = 64 << 20;

/// The objects of a file as they are found, with what is left to read of them.
pub(crate) struct Objects {
    count: usize,
    bytes: usize,
    /// Entries of the manifest left to look at.
    entries: usize,
    /// Type of each part, as the manifest of the package says.
    manifest: Option<BTreeMap<String, String>>,
    /// Those already read, by where they were, and those that could not be: the uses of one are one.
    seen: HashMap<String, Option<Object>>,
}
impl Default for Objects {
    fn default() -> Self {
        Objects { count: MAX_OBJECTS, bytes: MAX_ALL, entries: MAX_ENTRIES, manifest: None, seen: HashMap::new() }
    }
}
type Read<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

fn manifest(b: &[u8]) -> Vec<(String, String)> {
    let Ok(n) = Node::read(b) else { return vec![] };
    n.all_items("file-entry").filter_map(|e| Some((e.attr("full-path")?.to_string(), e.attr("media-type").unwrap_or("").to_string()))).collect()
}
/// The same to look for one: what is said twice is said once.
fn by_path(b: Option<Vec<u8>>) -> BTreeMap<String, String> {
    let mut o = BTreeMap::new();
    for (p, m) in b.map(|b| manifest(&b)).unwrap_or_default() {
        o.entry(p).or_insert(m);
    }
    o
}
/// A path of a package that stays in it.
fn safe(p: &str) -> bool {
    !p.is_empty() && p.len() < 1000 && !p.starts_with('/') && !p.contains(['\\', '\0']) && p.split('/').all(|x| !matches!(x, "." | ".."))
}

impl Objects {
    /// The one of Office that is in the part `path`.
    pub fn part(&mut self, path: &str, read: impl FnOnce() -> Option<Vec<u8>>, prog: &str) -> Option<Object> {
        if let Some(o) = self.seen.get(path) {
            return o.clone();
        }
        let o = self.file(read(), prog);
        self.seen.insert(path.into(), o.clone());
        o
    }
    fn file(&mut self, b: Option<Vec<u8>>, prog: &str) -> Option<Object> {
        let b = b.filter(|b| self.count > 0 && b.len() <= self.bytes)?;
        let o = Object::new(b, prog)?;
        self.count -= 1;
        self.bytes -= o.data.len();
        Some(o)
    }
    /// Whether what an `xlink:href` points to is said to be a text, a sheet, slides or a drawing:
    /// there is no need to see whether it is a formula or a chart.
    pub fn is_document(&mut self, href: &str, read: Read) -> bool {
        let h = href.trim().trim_start_matches("./").trim_end_matches('/');
        if let Some(o) = self.seen.get(h) {
            return o.is_some();
        }
        let all = self.manifest.get_or_insert_with(|| by_path(read("META-INF/manifest.xml")));
        let kind = all.get(&format!("{h}/")).and_then(|m| m.strip_prefix("application/vnd.oasis.opendocument."));
        kind.is_some_and(|k| ["text", "spreadsheet", "presentation", "graphics"].contains(&k))
    }
    /// The one an `xlink:href` of an ODF points to: a folder, or a part with anything.
    pub fn at(&mut self, href: &str, read: Read) -> Option<Object> {
        let h = href.trim().trim_start_matches("./").trim_end_matches('/');
        if let Some(o) = self.seen.get(h) {
            return o.clone();
        }
        if self.count == 0 || h.contains("://") || !safe(h) {
            return None;
        }
        let o = self.folder(h, read);
        self.seen.insert(h.into(), o.clone());
        o
    }
    fn folder(&mut self, h: &str, read: Read) -> Option<Object> {
        let all = self.manifest.get_or_insert_with(|| by_path(read("META-INF/manifest.xml")));
        let folder = format!("{h}/");
        let Some(content) = read(&format!("{folder}content.xml")) else {
            let b = read(h);
            return self.file(b, "");
        };
        let mime = all.get(&folder).cloned().filter(|m| m.starts_with("application/vnd.oasis.opendocument.")).or_else(|| mime_of(&content))?;
        let mut size = content.len();
        let own = version(&content);
        let mut entries = String::new();
        let mut parts = vec![("mimetype".to_string(), mime.clone().into_bytes()), ("content.xml".to_string(), content)];
        // In order, those of a folder are together.
        let named: Vec<(&str, &str)> = all.range(folder.clone()..).map_while(|(p, m)| Some((p.strip_prefix(&folder)?, m.as_str()))).take(MAX_PARTS.min(self.entries)).collect();
        self.entries -= named.len();
        let unsaid = ["content.xml", "styles.xml"].into_iter().filter(|p| !all.contains_key(&format!("{folder}{p}"))).map(|p| (p, "text/xml"));
        for (p, m) in named.iter().copied().chain(unsaid) {
            if p.is_empty() || !safe(p.trim_end_matches('/')) || p == "mimetype" || p.starts_with("META-INF/") {
                continue;
            }
            // An object inside this one says of what it is in the entry of its folder.
            if p.ends_with('/') {
                let v = read(&format!("{folder}{p}content.xml")).map(|b| version(&b)).unwrap_or_default();
                let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{0}\"{v} manifest:media-type=\"{1}\"/>", ooxml::tree::escape(p), ooxml::tree::escape(m));
                continue;
            }
            if p != "content.xml" {
                let Some(b) = read(&format!("{folder}{p}")) else { continue };
                size += b.len();
                if size > MAX_BYTES.min(self.bytes) {
                    return None;
                }
                parts.push((p.to_string(), b));
            }
            let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{0}\" manifest:media-type=\"{1}\"/>", ooxml::tree::escape(p), ooxml::tree::escape(m));
        }
        // What it uses and the manifest does not say: without it, an object inside this one is lost.
        let mut known: HashSet<String> = parts.iter().map(|p| p.0.clone()).collect();
        let mut at = 0;
        while at < parts.len() && parts.len() < MAX_PARTS {
            let (name, b) = &parts[at];
            at += 1;
            let Some(dir) = name.strip_suffix("content.xml").or_else(|| name.strip_suffix("styles.xml")).filter(|d| d.is_empty() || d.ends_with('/')) else { continue };
            let (dir, uses) = (dir.to_string(), cited(b));
            for to in uses {
                let to = format!("{dir}{to}");
                let inside = format!("{to}/content.xml");
                if self.entries == 0 || !safe(&to) || known.contains(&to) || known.contains(&inside) {
                    continue;
                }
                self.entries -= 1;
                let mut found = vec![];
                if let Some(b) = read(&format!("{folder}{inside}")) {
                    let kind = all.get(&format!("{folder}{to}/")).cloned().or_else(|| mime_of(&b)).unwrap_or_default();
                    if !all.contains_key(&format!("{folder}{to}/")) {
                        let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{}/\"{} manifest:media-type=\"{kind}\"/>", ooxml::tree::escape(&to), version(&b));
                    }
                    found.push((inside, b));
                    let styles = format!("{to}/styles.xml");
                    found.extend(read(&format!("{folder}{styles}")).map(|b| (styles, b)));
                } else if let Some(b) = read(&format!("{folder}{to}")) {
                    found.push((to, b));
                }
                for (n, b) in found.into_iter().filter(|x| !x.0.starts_with("META-INF/")) {
                    if !known.insert(n.clone()) {
                        continue;
                    }
                    size += b.len();
                    if size > MAX_BYTES.min(self.bytes) {
                        return None;
                    }
                    let kind = if n.ends_with(".xml") { "text/xml" } else { "" };
                    let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{kind}\"/>", ooxml::tree::escape(&n));
                    parts.push((n, b));
                }
            }
        }
        let m = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\"{own} manifest:media-type=\"{}\"/>{entries}</manifest:manifest>", ooxml::tree::escape(&mime));
        parts.push(("META-INF/manifest.xml".into(), m.into_bytes()));
        let b = crate::text::zip(parts, true).ok();
        self.file(b, "")
    }
}
/// The parts of its own package that the XML of a document says it uses, each once.
fn cited(b: &[u8]) -> Vec<String> {
    let (s, mut seen, mut v) = (String::from_utf8_lossy(b), HashSet::new(), vec![]);
    for t in s.split("href=").skip(1).take(MAX_ENTRIES) {
        let Some(q) = t.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        let Some(t) = t[1..].split(q).next().filter(|t| t.len() < 1000) else { continue };
        let t = ooxml::xml::unescape(t.as_bytes());
        let t = t.trim_start_matches("./").trim_end_matches('/');
        if !t.is_empty() && !t.contains([':', '#', '?']) && !t.starts_with("../") && v.len() < MAX_PARTS && seen.insert(t.to_string()) {
            v.push(t.to_string());
        }
    }
    v
}
/// The version a `content.xml` says, as its entry of the manifest has to repeat it: LibreOffice does
/// not open an object whose two versions are not the same.
fn version(content: &[u8]) -> String {
    let head = String::from_utf8_lossy(&content[..content.len().min(32 << 10)]);
    let v = head.split_once("office:version=").and_then(|(_, v)| v.get(1..)).and_then(|v| v.split(['"', '\'']).next()).unwrap_or("");
    if v.is_empty() || v.len() > 8 || !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return String::new();
    }
    format!(" manifest:version=\"{v}\"")
}
/// What a `content.xml` is of, when the manifest does not say it.
fn mime_of(b: &[u8]) -> Option<String> {
    let n = Node::read(b).ok()?;
    let k = n.child("body")?.children.first()?.name.to_string();
    let k = match k.as_str() {
        "text" | "spreadsheet" | "presentation" | "chart" => k.as_str(),
        "drawing" => "graphics",
        _ => return None,
    };
    Some(format!("application/vnd.oasis.opendocument.{k}"))
}

/// The element of an ODF that shows the object, which goes before its picture.
pub(crate) fn reference(o: &Written) -> String {
    format!("<draw:object{} xlink:href=\"./{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", if o.raw { "-ole" } else { "" }, o.name)
}
/// An object ready for a package of ODF.
pub(crate) struct Written {
    name: String,
    raw: bool,
    pub parts: Vec<(String, Vec<u8>)>,
    pub manifest: String,
}
/// The folders of the objects of a package of ODF that is being written.
#[derive(Default)]
pub(crate) struct Folders {
    made: Vec<(Arc<Vec<u8>>, Written)>,
}
impl Folders {
    /// The element that shows the object. One used several times has a single folder.
    pub fn set(&mut self, o: &Object) -> String {
        let k = self.made.iter().position(|x| Arc::ptr_eq(&x.0, &o.data) || x.0 == o.data).unwrap_or_else(|| {
            self.made.push((o.data.clone(), to_folder(o, self.made.len())));
            self.made.len() - 1
        });
        reference(&self.made[k].1)
    }
    pub fn all(&self) -> impl Iterator<Item = &Written> {
        self.made.iter().map(|x| &x.1)
    }
    pub fn into_all(self) -> impl Iterator<Item = Written> {
        self.made.into_iter().map(|x| x.1)
    }
}
/// The `n`-th object, as the parts of the folder where it goes.
pub(crate) fn to_folder(o: &Object, n: usize) -> Written {
    // The formulas and the charts have their own.
    let name = format!("Embedded {}", n + 1);
    let odf = match format(&o.data) {
        Some(f) if !f.is_odf() => translated(f.kind, &o.data, false),
        // Also what is only of LibreOffice, as a formula: in any other way it could not open it.
        _ => o.data.starts_with(b"PK").then(|| o.data.clone()),
    };
    let room = odf.as_ref().is_none_or(|b| fits(unpacked_size(b)));
    if let Some((parts, manifest)) = odf.filter(|_| room).and_then(|b| unpacked(&b, &name)) {
        return Written { name, raw: false, parts, manifest };
    }
    // What is of nobody is always so.
    if o.ext != "bin" || !room {
        say(AS_IT_WAS);
    }
    let manifest = format!("<manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"application/vnd.sun.star.oleobject\"/>");
    Written { raw: true, parts: vec![(name.clone(), o.data.to_vec())], manifest, name }
}
type Parts = Vec<(String, Vec<u8>)>;
/// Longest part that is looked at whole.
const MAX_LOOKED: usize = 16 << 20;
/// Whether what a part says can be read by anybody. Old formulas begin with a `DOCTYPE`.
fn closes_all(b: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(b) else { return false };
    let s: std::borrow::Cow<str> = match s.split_once("<!DOCTYPE") {
        // Only before the first element, which begins with a letter: inside of it nobody reads it.
        Some((a, _)) if a.split('<').skip(1).any(|t| !t.starts_with(['?', '!'])) => return false,
        Some((a, r)) => format!("{a}{}", r.split_once('>').map_or("", |r| r.1)).into(),
        // To look at a very big one takes too much memory.
        None if b.len() > MAX_LOOKED => return true,
        None => s.into(),
    };
    ooxml::tree::Tree::read(s.as_bytes()).is_ok_and(|t| t.is_well_formed())
}
fn unpacked(b: &[u8], folder: &str) -> Option<(Parts, String)> {
    let mut q = Package::from_bytes(b.to_vec()).ok()?;
    let mime = String::from_utf8(q.part("mimetype").ok()?).ok().filter(|m| m.starts_with("application/vnd.oasis.opendocument."))?;
    let own = q.part("META-INF/manifest.xml").ok()?;
    // With a password, its keys are in a manifest that a folder does not have.
    if own.windows(15).any(|w| w == b"encryption-data") {
        return None;
    }
    let content = q.part("content.xml").unwrap_or_default();
    let v = version(&content);
    let mut out = format!("<manifest:file-entry manifest:full-path=\"{folder}/\"{v} manifest:media-type=\"{}\"/>", ooxml::tree::escape(mime.trim()));
    let mut parts: Parts = vec![];
    let mut known = HashSet::new();
    let mut size = 0;
    for (p, m) in manifest(&own).into_iter().take(MAX_PARTS) {
        if p == "/" || p == "mimetype" || p.starts_with("META-INF/") || p.starts_with("Thumbnails/") || !safe(p.trim_end_matches('/')) {
            continue;
        }
        let path = format!("{folder}/{p}");
        let mut v = String::new();
        if !p.ends_with('/') {
            if !known.insert(p.clone()) {
                continue;
            }
            let Ok(b) = q.part(&p) else { continue };
            size += b.len();
            // One that does not even close what it opens would spoil the file: the object stays as it was.
            if size > 4 * MAX_BYTES || p.ends_with(".xml") && !closes_all(&b) {
                return None;
            }
            parts.push((path.clone(), b));
        } else if let Ok(b) = q.part(&format!("{p}content.xml")) {
            v = version(&b);
        }
        let _ = write!(out, "<manifest:file-entry manifest:full-path=\"{}\"{v} manifest:media-type=\"{}\"/>", ooxml::tree::escape(&path), ooxml::tree::escape(&m));
    }
    parts.iter().any(|p| p.0.ends_with("/content.xml")).then_some((parts, out))
}

/// What is left to translate while a document is written, with all it has inside.
struct Left {
    depth: usize,
    count: usize,
    /// Unpacked.
    bytes: u64,
    done: HashMap<(u128, bool), Option<Arc<Vec<u8>>>>,
    /// What is lost of them, to say it of the document.
    lost: Vec<String>,
}
thread_local! {
    static LEFT: RefCell<Option<Left>> = const { RefCell::new(None) };
}
/// While it lives, what is translated counts together, and each content is translated once.
pub(crate) struct Work(bool);
impl Work {
    pub fn begin() -> Work {
        Work(LEFT.with_borrow_mut(|l| {
            let first = l.is_none();
            l.get_or_insert_with(|| Left { depth: 0, count: MAX_OBJECTS, bytes: MAX_ALL as u64, done: HashMap::new(), lost: vec![] });
            first
        }))
    }
    /// What was lost of what is inside, for who began it all.
    pub fn lost(&self) -> Vec<String> {
        LEFT.with_borrow_mut(|l| l.as_mut().filter(|_| self.0).map(|l| std::mem::take(&mut l.lost)).unwrap_or_default())
    }
    /// The same with those of the document, each once.
    pub fn with_lost(&self, mut warnings: Vec<String>) -> Vec<String> {
        for w in self.lost() {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        warnings
    }
}
/// Something is lost of an object.
fn say(w: &str) {
    LEFT.with_borrow_mut(|l| {
        if let Some(l) = l.as_mut().filter(|l| l.lost.len() < 100 && !l.lost.iter().any(|x| x == w)) {
            l.lost.push(w.into());
        }
    });
}
/// Whether there is room left for something that takes that once unpacked, which is taken.
fn fits(size: u64) -> bool {
    LEFT.with_borrow_mut(|l| {
        let Some(l) = l else { return size <= MAX_ALL as u64 };
        let left = l.bytes.checked_sub(size);
        l.bytes = left.unwrap_or(l.bytes);
        left.is_some()
    })
}
impl Drop for Work {
    fn drop(&mut self) {
        if self.0 {
            LEFT.set(None);
        }
    }
}
/// What a package says it takes once it is unpacked.
fn unpacked_size(b: &[u8]) -> u64 {
    let Ok(mut z) = ooxml::archive(b) else { return b.len() as u64 };
    (0..z.len()).map(|i| z.by_index_raw(i).map_or(0, |e| e.size().min(e.compressed_size().saturating_mul(1032)))).fold(b.len() as u64, u64::saturating_add)
}
/// A document of a kind in the other family of formats, with what it has inside too.
fn translated(kind: Kind, b: &[u8], office: bool) -> Option<Arc<Vec<u8>>> {
    let _all = Work::begin();
    let k = (stand_in::content(b), office);
    let size = unpacked_size(b);
    let known = LEFT.with_borrow_mut(|l| {
        let l = l.as_mut()?;
        if let Some(r) = l.done.get(&k) {
            return Some(r.clone());
        }
        if l.depth >= MAX_DEPTH || l.count == 0 || size > l.bytes {
            return Some(None);
        }
        (l.depth, l.count, l.bytes) = (l.depth + 1, l.count - 1, l.bytes - size);
        None
    });
    if let Some(r) = known {
        return r;
    }
    let r = match (kind, office) {
        (Kind::Text, true) => crate::text::to_docx_for_others(b),
        (Kind::Sheet, true) => crate::sheets::to_xlsx(b),
        (Kind::Slides, true) => crate::slides::to_pptx(b),
        // Office has nothing like a drawing.
        (Kind::Drawing, true) => Err(String::new()),
        (Kind::Text, false) => crate::text::from_docx(b),
        (Kind::Sheet, false) => crate::sheets::from_xlsx(b),
        (Kind::Slides, false) => crate::slides::from_pptx(b),
        (Kind::Drawing, false) => crate::slides::from_pptx_drawing(b),
    };
    let r = r.ok().map(|c| {
        // Those of OpenDocument speak of keeping them in the same format.
        c.warnings.iter().filter(|w| !w.starts_with(crate::macros::NOTICE.trim_end_matches('.'))).for_each(|w| say(w));
        if has_macros(b) {
            say(MACROS);
        }
        Arc::new(c.bytes)
    });
    let r = r.map(|b| if office { for_office(&b).map_or(b, |c| Arc::new(c.bytes)) } else { b });
    LEFT.with_borrow_mut(|l| {
        if let Some(l) = l {
            l.depth -= 1;
            // One that did not fit at this depth may fit in another place.
            l.done.insert(k, r.clone());
        }
    });
    r
}

fn has_macros(b: &[u8]) -> bool {
    let Ok(z) = ooxml::archive(b) else { return false };
    let any = z.file_names().any(|n| n.is_ok_and(|n| crate::macros::is_macro(&n) || n.to_ascii_lowercase().ends_with("vbaproject.bin")));
    any
}

/// A document of Office as other programs get it, if that is not as it is: its objects in ODF are
/// translated, so that Office opens them (they come so from a file that was ODF), its validations are
/// those that Excel takes, and its charts do not have inside the ones they were. With what is lost of them.
pub fn for_office(b: &Arc<Vec<u8>>) -> Option<crate::Converted> {
    let Some(c) = crate::sheets::long_validations::for_office(b) else { return parts_for_office(b) };
    let mut warnings = c.warnings;
    let b = Arc::new(c.bytes);
    let bytes = match parts_for_office(&b) {
        Some(more) => {
            warnings.extend(more.warnings);
            more.bytes
        }
        None => Arc::unwrap_or_clone(b),
    };
    Some(crate::Converted { bytes, warnings })
}
fn parts_for_office(b: &Arc<Vec<u8>>) -> Option<crate::Converted> {
    let r = objects_for_office(b);
    match crate::chart::without_originals(r.as_ref().map_or(b, |c| &c.bytes)) {
        Some(bytes) => Some(crate::Converted { bytes, warnings: r.map(|c| c.warnings).unwrap_or_default() }),
        None => r,
    }
}
fn objects_for_office(b: &Arc<Vec<u8>>) -> Option<crate::Converted> {
    let mut q = Package::from_shared(b.clone()).ok()?;
    // As they are called when they come from ODF: those that Office put there, it does open.
    let odf = |n: &str| n.contains("embeddings/oleobject") && [".odt", ".ods", ".odp"].iter().any(|e| n.ends_with(e));
    let mut old: Vec<String> = q.names().filter(|n| n.contains("embeddings/") && odf(n)).map(String::from).collect();
    if old.is_empty() {
        return None;
    }
    let all = Work::begin();
    old.light_sort();
    // The names of the parts come in small letters: as they are written, they are in the relationships.
    let rels: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    let mut as_written: HashMap<String, String> = HashMap::new();
    for t in rels.iter().filter_map(|n| String::from_utf8(q.part(n).ok()?).ok()) {
        for x in t.split("mbeddings/").skip(1).filter_map(|x| x.split('"').next()) {
            as_written.entry(x.to_ascii_lowercase()).or_insert_with(|| x.into());
        }
    }
    let name = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
    let spelled = |n: &str| as_written.get(n).cloned();
    let mut new = vec![];
    for n in old.into_iter().take(MAX_OBJECTS) {
        let (Ok(b), Some(s)) = (q.part(&n), spelled(&name(&n))) else { continue };
        let Some(f) = format(&b).filter(|f| f.is_odf() && n.ends_with(&format!(".{}", f.ext))) else { continue };
        let Some(b) = translated(f.kind, &b, true) else {
            say(AS_IT_WAS);
            continue;
        };
        let Some(g) = format(&b) else { continue };
        let to = format!("{}{}", &s[..s.len() - f.ext.len()], g.ext);
        let path = format!("{}{to}", &n[..n.len() - s.len()]);
        if !q.exists(&path) {
            q.set(&path, b.to_vec());
            q.delete(&n);
            new.push((s, to, f, g));
        }
    }
    if new.is_empty() {
        // Nothing changes, but there may be something to say.
        let warnings = all.lost();
        return (!warnings.is_empty()).then(|| crate::Converted { bytes: b.to_vec(), warnings });
    }
    let renamed: HashMap<&str, &str> = new.iter().map(|(a, b, ..)| (a.as_str(), b.as_str())).collect();
    // What changes in the text is the same for all those of a kind.
    let mut kinds: Vec<(ooxml::embedded::Format, ooxml::embedded::Format)> = vec![];
    for (_, _, f, g) in &new {
        if !kinds.iter().any(|k| k.0.ext == f.ext && k.1.ext == g.ext) {
            kinds.push((*f, *g));
        }
    }
    let xml: Vec<String> = q.names().filter(|n| n.ends_with(".rels") || n.ends_with(".xml")).map(String::from).collect();
    for n in xml {
        let relations = n.ends_with(".rels");
        let content = n == "[content_types].xml";
        if !(relations || content || n.starts_with("word/") || n.starts_with("ppt/slide") || n.starts_with("xl/worksheets/")) {
            continue;
        }
        let Some(s) = q.part(&n).ok().and_then(|b| String::from_utf8(b).ok()) else { continue };
        let mut t = s.clone();
        if relations || content {
            t = stand_in::renamed(&s, "embeddings/", &|n| renamed.get(n).map(|n| n.to_string()));
        }
        if content {
            for (f, g) in &kinds {
                t = t.replace(&format!("ContentType=\"{}\"", f.content), &format!("ContentType=\"{}\"", g.content)).replace(&format!("Extension=\"{}\"", f.ext), &format!("Extension=\"{}\"", g.ext));
            }
            t = one_default(&t);
        } else if !relations {
            for (f, g) in &kinds {
                t = t.replace(&format!("\"{}\"", f.prog), &format!("\"{}\"", g.prog));
            }
        }
        if t != s {
            q.set(&n, t.into_bytes());
        }
    }
    Some(crate::Converted { bytes: q.write().ok()?, warnings: all.lost() })
}
/// The types without an extension said twice, which Office takes for a broken file.
fn one_default(s: &str) -> String {
    let mut seen: Vec<String> = vec![];
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<Default ") {
        let Some(end) = rest[i..].find("/>").map(|k| i + k + 2) else { break };
        o.push_str(&rest[..i]);
        let ext = rest[i..end].split("Extension=\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or("").to_lowercase();
        if !seen.contains(&ext) {
            o.push_str(&rest[i..end]);
            seen.push(ext);
        }
        rest = &rest[end..];
    }
    o + rest
}

#[cfg(test)]
#[path = "objects_tests.rs"]
mod tests;
