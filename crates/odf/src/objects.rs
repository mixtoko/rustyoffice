//! Documents inside others. In ODF an object is a folder of the package with the parts of its own
//! document; in OOXML it is a whole file in one part. An ODF one travels as a file of its own, so
//! that going to OOXML and back leaves it as it was; those of Office are translated on their way
//! to ODF, which only takes its own documents, and what is of neither goes byte by byte.
use ooxml::embedded::{by_ext, format, Kind, MAX_BYTES, MAX_OBJECTS};
use ooxml::xml::Node;
use ooxml::Package;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// Documents one inside another that are translated. Deeper, they are left as they come.
const MAX_DEPTH: usize = 3;
/// More parts than these in an object are not gathered.
const MAX_PARTS: usize = 5000;
/// What the objects of one file may take, all together.
const MAX_ALL: usize = 256 << 20;
/// Preview of the objects LibreOffice paints (StarView metafile), and what it is called.
const METAFILE: &[u8] = b"VCLMTF";
pub(crate) const METAFILE_EXT: &str = "svm";
pub(crate) const METAFILE_KIND: &str = "application/x-openoffice-gdimetafile;windows_formatname=&quot;GDIMetaFile&quot;";
/// A transparent dot, for an object that comes without a picture.
pub const NO_PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xff\xff?\0\x05\xfe\x02\xfe\xa75\x81\x84\0\0\0\0IEND\xaeB`\x82";

/// Whether a picture of an object says nothing here, and has to be painted from its content.
pub fn unpainted(picture: &[u8]) -> bool {
    is_metafile(picture) || picture == NO_PICTURE
}
pub(crate) fn is_metafile(b: &[u8]) -> bool {
    b.starts_with(METAFILE)
}

/// What an object has inside, as a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Object {
    pub data: Arc<Vec<u8>>,
    pub ext: &'static str,
    /// The program it is of.
    pub prog: String,
}
impl Object {
    pub fn new(data: Vec<u8>, prog: &str) -> Option<Object> {
        if data.is_empty() || data.len() > MAX_BYTES {
            return None;
        }
        Some(match format(&data) {
            Some(f) => Object { data: Arc::new(data), ext: f.ext, prog: f.prog.into() },
            None => Object { data: Arc::new(data), ext: "bin", prog: if prog.is_empty() { "Package".into() } else { prog.into() } },
        })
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

/// The objects of a file as they are found, with what is left to read of them.
pub(crate) struct Objects {
    count: usize,
    bytes: usize,
    /// Path and type of each part, as the manifest of the package says.
    manifest: Option<Vec<(String, String)>>,
    /// Those already read, by where they were: the uses of one are one.
    seen: HashMap<String, Object>,
}
impl Default for Objects {
    fn default() -> Self {
        Objects { count: MAX_OBJECTS, bytes: MAX_ALL, manifest: None, seen: HashMap::new() }
    }
}
type Read<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

fn manifest(b: &[u8]) -> Vec<(String, String)> {
    let Ok(n) = Node::read(b) else { return vec![] };
    n.all_items("file-entry").filter_map(|e| Some((e.attr("full-path")?.to_string(), e.attr("media-type").unwrap_or("").to_string()))).collect()
}
/// A path of a package that stays in it.
fn safe(p: &str) -> bool {
    !p.is_empty() && p.len() < 1000 && !p.starts_with('/') && !p.contains(['\\', '\0']) && p.split('/').all(|x| !matches!(x, "." | ".."))
}

impl Objects {
    /// The one of Office that is in the part `path`.
    pub fn part(&mut self, path: &str, read: impl FnOnce() -> Option<Vec<u8>>, prog: &str) -> Option<Object> {
        if let Some(o) = self.seen.get(path) {
            return Some(o.clone());
        }
        let o = self.file(read(), prog)?;
        self.seen.insert(path.into(), o.clone());
        Some(o)
    }
    fn file(&mut self, b: Option<Vec<u8>>, prog: &str) -> Option<Object> {
        let b = b.filter(|b| self.count > 0 && b.len() <= self.bytes)?;
        let o = Object::new(b, prog)?;
        self.count -= 1;
        self.bytes -= o.data.len();
        Some(o)
    }
    /// The one an `xlink:href` of an ODF points to: a folder, or a part with anything.
    pub fn at(&mut self, href: &str, read: Read) -> Option<Object> {
        let h = href.trim().trim_start_matches("./").trim_end_matches('/');
        if let Some(o) = self.seen.get(h) {
            return Some(o.clone());
        }
        if self.count == 0 || h.contains("://") || !safe(h) {
            return None;
        }
        let o = self.folder(h, read)?;
        self.seen.insert(h.into(), o.clone());
        Some(o)
    }
    fn folder(&mut self, h: &str, read: Read) -> Option<Object> {
        let all = self.manifest.get_or_insert_with(|| read("META-INF/manifest.xml").map(|b| manifest(&b)).unwrap_or_default());
        let folder = format!("{h}/");
        let Some(content) = read(&format!("{folder}content.xml")) else {
            let b = read(h);
            return self.file(b, "");
        };
        let mime = all.iter().find(|e| e.0 == folder).map(|e| e.1.clone()).filter(|m| m.starts_with("application/vnd.oasis.opendocument.")).or_else(|| mime_of(&content))?;
        let mut size = content.len();
        let own = version(&content);
        let mut entries = String::new();
        let mut parts = vec![("mimetype".to_string(), mime.clone().into_bytes()), ("content.xml".to_string(), content)];
        let named = all.iter().filter_map(|(p, m)| Some((p.strip_prefix(&folder)?, m.as_str())));
        for (p, m) in named.chain([("content.xml", "text/xml"), ("styles.xml", "text/xml")]) {
            if p.is_empty() || !safe(p.trim_end_matches('/')) || p == "mimetype" || p.starts_with("META-INF/") || parts.len() > MAX_PARTS {
                continue;
            }
            // An object inside this one says of what it is in the entry of its folder.
            if p.ends_with('/') {
                let v = read(&format!("{folder}{p}content.xml")).map(|b| version(&b)).unwrap_or_default();
                let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{0}\"{v} manifest:media-type=\"{1}\"/>", ooxml::tree::escape(p), ooxml::tree::escape(m));
                continue;
            }
            if p != "content.xml" {
                if parts.iter().any(|x| x.0 == p) {
                    continue;
                }
                let Some(b) = read(&format!("{folder}{p}")) else { continue };
                size += b.len();
                if size > MAX_BYTES.min(self.bytes) {
                    return None;
                }
                parts.push((p.to_string(), b));
            } else if entries.contains("\"content.xml\"") {
                continue;
            }
            let _ = write!(entries, "<manifest:file-entry manifest:full-path=\"{0}\" manifest:media-type=\"{1}\"/>", ooxml::tree::escape(p), ooxml::tree::escape(m));
        }
        let m = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\"{own} manifest:media-type=\"{}\"/>{entries}</manifest:manifest>", ooxml::tree::escape(&mime));
        parts.push(("META-INF/manifest.xml".into(), m.into_bytes()));
        let b = crate::text::zip(parts, true).ok();
        self.file(b, "")
    }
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
        "text" | "spreadsheet" | "presentation" => k.as_str(),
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
    /// How many times they have been shown.
    pub uses: usize,
}
impl Folders {
    /// The element that shows the object. One used several times has a single folder.
    pub fn set(&mut self, o: &Object) -> String {
        let k = self.made.iter().position(|x| Arc::ptr_eq(&x.0, &o.data)).unwrap_or_else(|| {
            self.made.push((o.data.clone(), to_folder(o, self.made.len())));
            self.made.len() - 1
        });
        self.uses += 1;
        reference(&self.made[k].1)
    }
    pub fn into_all(self) -> impl Iterator<Item = Written> {
        self.made.into_iter().map(|x| x.1)
    }
    pub fn all(&self) -> impl Iterator<Item = &Written> {
        self.made.iter().map(|x| &x.1)
    }
}
/// The `n`-th object, as the parts of the folder where it goes.
pub(crate) fn to_folder(o: &Object, n: usize) -> Written {
    let name = format!("Object {}", n + 1);
    let odf = match format(&o.data) {
        Some(f) if f.is_odf() => Some(o.data.clone()),
        Some(f) => translated(f.kind, &o.data, false).map(Arc::new),
        None => None,
    };
    if let Some((parts, manifest)) = odf.and_then(|b| unpacked(&b, &name)) {
        return Written { name, raw: false, parts, manifest };
    }
    let manifest = format!("<manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"application/vnd.sun.star.oleobject\"/>");
    Written { raw: true, parts: vec![(name.clone(), o.data.to_vec())], manifest, name }
}
type Parts = Vec<(String, Vec<u8>)>;
fn unpacked(b: &[u8], folder: &str) -> Option<(Parts, String)> {
    let mut q = Package::from_bytes(b.to_vec()).ok()?;
    let mime = String::from_utf8(q.part("mimetype").ok()?).ok()?;
    let own = q.part("META-INF/manifest.xml").ok()?;
    // With a password, its keys are in a manifest that a folder does not have.
    if own.windows(15).any(|w| w == b"encryption-data") {
        return None;
    }
    let v = q.part("content.xml").map(|b| version(&b)).unwrap_or_default();
    let mut out = format!("<manifest:file-entry manifest:full-path=\"{folder}/\"{v} manifest:media-type=\"{}\"/>", ooxml::tree::escape(mime.trim()));
    let mut parts: Parts = vec![];
    let mut size = 0;
    for (p, m) in manifest(&own).into_iter().take(MAX_PARTS) {
        if p == "/" || p == "mimetype" || p.starts_with("META-INF/") || p.starts_with("Thumbnails/") || !safe(p.trim_end_matches('/')) {
            continue;
        }
        let path = format!("{folder}/{p}");
        let mut v = String::new();
        if !p.ends_with('/') {
            if parts.iter().any(|x| x.0 == path) {
                continue;
            }
            let Ok(b) = q.part(&p) else { continue };
            size += b.len();
            if size > 4 * MAX_BYTES {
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

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}
/// A document of a kind in the other family of formats, with what it has inside too.
fn translated(kind: Kind, b: &[u8], office: bool) -> Option<Vec<u8>> {
    let depth = DEPTH.get();
    if depth >= MAX_DEPTH {
        return None;
    }
    DEPTH.set(depth + 1);
    let r = match (kind, office) {
        (Kind::Text, true) => crate::text::to_docx(b),
        (Kind::Sheet, true) => crate::sheets::to_xlsx(b),
        (Kind::Slides, true) => crate::slides::to_pptx(b),
        // Office has nothing like a drawing.
        (Kind::Drawing, true) => Err(String::new()),
        (Kind::Text, false) => crate::text::from_docx(b),
        (Kind::Sheet, false) => crate::sheets::from_xlsx(b),
        (Kind::Slides, false) => crate::slides::from_pptx(b),
        (Kind::Drawing, false) => crate::slides::from_pptx_drawing(b),
    };
    let r = r.ok().map(|c| c.bytes).and_then(|b| if office { for_office(&b).or(Some(b)) } else { Some(b) });
    DEPTH.set(depth);
    r
}

/// A document of Office whose objects in ODF are translated, so that Office opens them: they come so
/// from a file that was ODF. `None` if it has none.
pub fn for_office(b: &[u8]) -> Option<Vec<u8>> {
    let mut q = Package::from_bytes(b.to_vec()).ok()?;
    let odf = |n: &str| [".odt", ".ods", ".odp"].iter().any(|e| n.ends_with(e));
    let mut old: Vec<String> = q.names().filter(|n| n.contains("embeddings/") && odf(n)).map(String::from).collect();
    if old.is_empty() {
        return None;
    }
    old.sort();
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
        let Some(b) = translated(f.kind, &b, true) else { continue };
        let Some(g) = format(&b) else { continue };
        let to = format!("{}{}", &s[..s.len() - f.ext.len()], g.ext);
        let path = format!("{}{to}", &n[..n.len() - s.len()]);
        if !q.exists(&path) {
            q.set(&path, b);
            q.delete(&n);
            new.push((s, to, f, g));
        }
    }
    if new.is_empty() {
        return None;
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
            t = moved(&s, &renamed);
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
    q.write().ok()
}
/// The embedded files that a text names, with their new names.
fn moved(s: &str, names: &HashMap<&str, &str>) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("embeddings/") {
        let (before, after) = rest.split_at(i + 11);
        o.push_str(before);
        let end = after.find('"').unwrap_or(after.len());
        o.push_str(names.get(&after[..end]).filter(|_| end < after.len()).copied().unwrap_or(&after[..end]));
        rest = &after[end..];
    }
    o + rest
}
/// The objects of a document of Office whose picture says nothing here (`unpainted`) get the PNG
/// that `paint` makes of what they have inside, at that size in points. `None` if there is nothing
/// to change.
pub fn painted(b: &[u8], paint: &mut dyn FnMut(&[u8], (f32, f32)) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut q = Package::from_bytes(b.to_vec()).ok()?;
    if !q.names().any(|n| n.contains("/embeddings/")) {
        return None;
    }
    let mut from: Vec<String> = q.names().filter(|n| n.ends_with(".xml") && !n.contains("/_rels/") && (n.starts_with("word/") || n.starts_with("ppt/slide") || n.starts_with("xl/worksheets/"))).map(String::from).collect();
    from.sort();
    // Several may share one, as the dot of those that have none.
    let (mut done, mut n) = (0, 0);
    for part in from {
        if q.relationships(&part).values().all(|r| !matches!(r.kind.as_str(), "package" | "oleObject")) {
            continue;
        }
        // A sheet may be large: it is only read if there is something to paint in it.
        let rels = q.relationships(&part);
        let blank = |q: &mut Package, r: &ooxml::Relationship| r.kind == "image" && !r.external && q.head(&r.target, 100).is_ok_and(|b| unpainted(&b));
        if !rels.values().any(|r| blank(&mut q, r)) {
            continue;
        }
        let Ok(tree) = q.xml(&part) else { continue };
        let shapes = rels.values().find(|r| r.kind == "vmlDrawing" && !r.external).map(|r| r.target.clone()).filter(|_| part.starts_with("xl/"));
        let drawn = shapes.as_ref().and_then(|p| q.xml(p).ok()).map(|n| shapes_of(&n)).unwrap_or_default();
        let mut found = vec![];
        objects_in(&tree, &drawn, &mut found, 0);
        // The relationship of each picture painted, and its new part.
        let mut new: Vec<(String, String)> = vec![];
        let mut shown: Vec<(String, String)> = vec![];
        for o in found {
            let inside = |id: &str| rels.get(id).filter(|r| !r.external).map(|r| r.target.clone());
            let (Some(picture), Some(data)) = (inside(&o.picture), inside(&o.data)) else { continue };
            if done >= MAX_PAINTED || new.iter().any(|x| x.0 == o.picture) || !q.head(&picture, 100).is_ok_and(|b| unpainted(&b)) {
                continue;
            }
            let Some(png) = q.part(&data).ok().filter(|b| b.len() <= MAX_BYTES).and_then(|b| paint(&b, o.size)) else { continue };
            let dir = picture.rsplit_once('/').map_or("", |x| x.0);
            let path = loop {
                n += 1;
                let p = format!("{dir}/object{n}.png");
                if !q.exists(&p) {
                    break p;
                }
            };
            q.set(&path, png);
            done += 1;
            shown.extend(o.shape.map(|id| (id, format!("/{path}"))));
            new.push((o.picture, format!("/{path}")));
        }
        if new.is_empty() {
            continue;
        }
        retarget(&mut q, &part, new)?;
        if let Some(p) = shapes.filter(|_| !shown.is_empty()) {
            retarget(&mut q, &p, shown)?;
        }
    }
    if done == 0 {
        return None;
    }
    let types = String::from_utf8(q.part("[Content_Types].xml").ok()?).ok()?;
    if !types.to_ascii_lowercase().contains("extension=\"png\"") {
        let k = types.find("<Default").or_else(|| types.find("<Override"))?;
        q.set("[Content_Types].xml", format!("{}<Default Extension=\"png\" ContentType=\"image/png\"/>{}", &types[..k], &types[k..]).into_bytes());
    }
    q.write().ok()
}
/// Some relationships of a part go somewhere else.
fn retarget(q: &mut Package, part: &str, new: Vec<(String, String)>) -> Option<()> {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    let own = format!("{dir}/_rels/{name}.rels");
    let mut t = String::from_utf8(q.part(&own).ok()?).ok()?;
        for (id, path) in new {
            // The element of that relationship, with its attributes in any order.
            let k = t.find(&format!("Id=\"{id}\""))?;
            let (a, z) = (t[..k].rfind('<')?, k + t[k..].find('>')?);
            let i = a + t[a..z].find("Target=\"")? + 8;
            let end = i + t[i..z].find('"')?;
            t.replace_range(i..end, &path);
        }
    q.set(&own, t.into_bytes());
    Some(())
}
/// More than these are left without painting: opening would never end.
const MAX_PAINTED: usize = 100;
struct Seen {
    picture: String,
    data: String,
    size: (f32, f32),
    /// Its picture in the VML drawing of a sheet, which says it too.
    shape: Option<String>,
}
/// The size and the picture of the shapes of a VML drawing.
type Shapes = std::collections::HashMap<String, ((f32, f32), Option<String>)>;
fn style_size(style: &str) -> Option<(f32, f32)> {
    let pt = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k))?.1.trim().strip_suffix("pt")?.parse::<f32>().ok();
    Some((pt("width")?, pt("height")?))
}
fn shapes_of(n: &Node) -> Shapes {
    n.all_items("shape").take(10_000).filter_map(|e| Some((e.attr("id")?.to_string(), (style_size(e.attr("style")?)?, e.child("imagedata").and_then(|i| i.attr("relid")).map(String::from))))).collect()
}
fn objects_in(n: &Node, drawn: &Shapes, out: &mut Vec<Seen>, depth: usize) {
    if depth > 200 || out.len() >= MAX_OBJECTS {
        return;
    }
    let seen = match &*n.name {
        "object" => (|| {
            let style = n.children.iter().find(|h| matches!(&*h.name, "shape" | "rect"))?.attr("style")?;
            Some(Seen { picture: n.find("imagedata")?.rel("id")?.into(), data: n.find("OLEObject")?.rel("id")?.into(), size: style_size(style)?, shape: None })
        })(),
        "graphicFrame" => (|| {
            let e = n.path(&["xfrm", "ext"])?;
            Some(Seen { picture: n.find("oleObj")?.find("blip")?.rel("embed")?.into(), data: n.find("oleObj")?.rel("id")?.into(), size: (e.num::<f32>("cx")? / 12_700., e.num::<f32>("cy")? / 12_700.), shape: None })
        })(),
        "oleObject" => (|| {
            let (size, shape) = drawn.get(&format!("_x0000_s{}", n.attr("shapeId")?))?;
            Some(Seen { picture: n.child("objectPr")?.rel("id")?.into(), data: n.rel("id")?.into(), size: *size, shape: shape.clone() })
        })(),
        _ => None,
    };
    match seen {
        Some(s) if s.size.0 > 0. && s.size.1 > 0. && s.size.0.is_finite() && s.size.1.is_finite() => out.push(s),
        _ => n.children.iter().for_each(|h| objects_in(h, drawn, out, depth + 1)),
    }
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
