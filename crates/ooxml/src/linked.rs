//! Saving only what the document still has. What is deleted stays in the package while it is being
//! edited, because undoing may ask for it, but whoever is sent the file must not find it there: a
//! part that no relationship leads to any more is not written, as Word, Excel and LibreOffice do.
//!
//! A relationship that is still there leads to its part even if nobody knows what it is. Only those
//! that a part has to name (`r:embed="rId4"`) are taken away, when the part has been written by the
//! editor and does not name them.
use crate::parts::rels_path;
use crate::tree::{Child, Tree};
use crate::{normal, resolve, Error, Package};
use memchr::memmem;
use std::collections::{HashMap, HashSet};

const TYPES: &str = "[Content_Types].xml";

/// The relationships that mean nothing unless their part names them. The others (styles, notes, the
/// layout of a slide...) are found by their type.
const NAMED: [&str; 28] = [
    "aFChunk", "audio", "chart", "chartEx", "chartUserShapes", "control", "ctrlProp", "diagramColors", "diagramData", "diagramLayout", "diagramQuickStyle", "drawing", "externalLink", "font", "footer",
    "header", "hyperlink", "image", "media", "oleObject", "package", "slicer", "slicerCache", "table", "tags", "timeline", "track", "video",
];

/// How two names of the same part are compared: capitals and `%20` make no difference.
fn same(name: &str) -> String {
    let n = normal(name);
    if !n.contains('%') {
        return n;
    }
    let b = n.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = n.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.bytes().all(|c| c.is_ascii_hexdigit())).and_then(|h| u8::from_str_radix(h, 16).ok());
        o.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    normal(&String::from_utf8_lossy(&o))
}

/// Takes from `ids` those that some attribute of the part is. When in doubt, it is. The part is gone over
/// once, whatever they are: a sheet may have a link in each row.
pub(crate) fn take_named(part: &[u8], ids: &mut HashSet<String>) {
    // What would have to be read to know.
    if part.starts_with(&[0xFE, 0xFF]) || part.starts_with(&[0xFF, 0xFE]) || part.iter().take(4).any(|c| *c == 0) {
        return ids.clear();
    }
    ids.retain(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c)));
    // For a few it is faster to look for each.
    if ids.len() < 8 {
        ids.retain(|id| !['"', '\''].iter().any(|q| memmem::find(part, format!("{q}{id}{q}").as_bytes()).is_some()));
    } else {
        let longest = ids.iter().map(String::len).max().unwrap_or(0);
        let mut last = 0;
        for i in memchr::memchr2_iter(b'"', b'\'', part) {
            // None has a quote inside.
            if i > last && i - last - 1 <= longest && part[i] == part[last] {
                if let Ok(x) = std::str::from_utf8(&part[last + 1..i]) {
                    ids.remove(x);
                }
            }
            last = i;
        }
    }
    // `&#114;Id4` is `rId4` too.
    let quote = |c: &u8| matches!(c, b'"' | b'\'');
    let mut done = 0;
    for i in memmem::find_iter(part, b"&#") {
        if ids.is_empty() {
            return;
        }
        // Several in the same text.
        if i < done {
            continue;
        }
        let (before, after) = (&part[i.saturating_sub(200)..i], &part[i..part.len().min(i + 200)]);
        done = i + after.iter().position(|c| quote(c) || *c == b'<').unwrap_or(after.len());
        let (Some(a), Some(b)) = (before.iter().rposition(quote), after.iter().position(quote)) else { continue };
        ids.remove(&*xml::unescape(&[&before[a + 1..], &after[..b]].concat()));
    }
}

impl Package {
    /// The package without what is no longer in the document. `changes` stays as it was. If its
    /// relationships cannot be followed, everything is written.
    pub fn write_linked(&mut self) -> Result<Vec<u8>, Error> {
        self.write_linked_filling(&mut |_, _| None)
    }
    /// The same, with what [`Package::write_filling`] does.
    pub fn write_linked_filling(&mut self, fill: crate::Fill) -> Result<Vec<u8>, Error> {
        let before = self.changes.clone();
        self.refresh();
        if self.take_out_unlinked().is_err() {
            self.changes.clone_from(&before);
        }
        let b = self.write_filling(fill);
        self.changes = before;
        b
    }

    fn take_out_unlinked(&mut self) -> Result<(), Error> {
        self.forget_unnamed()?;
        // The picture of the first page as it was before.
        self.forget_relationships("", |_, kind| kind == "thumbnail")?;
        self.forget_titles();
        let mut linked = HashSet::from([same(TYPES)]);
        self.follow(vec![String::new()], &mut linked)?;
        let main = same(&self.primary()?);
        // Without the document there is nothing to be sure of.
        if !linked.contains(&main) {
            return Err(Error::Corrupt(String::new()));
        }
        // What nothing led to when the file was opened stays: nobody has deleted it here, and there
        // may be who finds it by its name.
        let apart: Vec<String> = self.names().map(same).filter(|n| !linked.contains(n)).collect();
        if !apart.is_empty() {
            let now = std::mem::take(&mut self.changes);
            let mut before = HashSet::new();
            let r = self.follow(vec![String::new()], &mut before);
            let there: HashSet<String> = self.names().map(same).collect();
            self.changes = now;
            r?;
            let apart: Vec<String> = apart.into_iter().filter(|n| there.contains(n) && !before.contains(n)).collect();
            linked.extend(apart.iter().cloned());
            self.follow(apart, &mut linked)?;
        }
        let gone: Vec<String> = self.names().filter(|n| !linked.contains(&same(n))).map(String::from).collect();
        if gone.is_empty() {
            return Ok(());
        }
        let types: HashSet<String> = gone.iter().map(|n| same(n)).collect();
        let mut t = Tree::read(&self.part(TYPES)?)?;
        t.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("Override") && e.attr("PartName").is_some_and(|n| types.contains(&same(&n)))));
        self.set(TYPES, t.write());
        gone.iter().for_each(|n| self.delete(n));
        Ok(())
    }
    /// Adds to `linked` the parts that the relationships of those of `left` lead to, and the
    /// relationships themselves. `""` is the package.
    fn follow(&mut self, mut left: Vec<String>, linked: &mut HashSet<String>) -> Result<(), Error> {
        let mut parts: HashMap<String, Vec<String>> = HashMap::new();
        for n in self.names() {
            parts.entry(same(n)).or_default().push(n.to_string());
        }
        while let Some(p) = left.pop() {
            let rels = same(&rels_path(&p));
            for n in parts.get(&rels).into_iter().flatten() {
                // The folder the targets start from, as this file spells it.
                let dir = n.rsplit_once("_rels/").map_or("", |d| d.0).trim_end_matches('/');
                for x in self.xml(n)?.all_items("Relationship").filter(|x| x.attr("TargetMode") != Some("External")) {
                    let to = same(&resolve(dir, x.attr("Target").unwrap_or_default().trim()));
                    if parts.contains_key(&to) && linked.insert(to.clone()) {
                        left.push(to);
                    }
                }
            }
            linked.insert(rels);
        }
        Ok(())
    }

    /// The parts that the editor has written lose the relationships that they no longer name.
    fn forget_unnamed(&mut self) -> Result<(), Error> {
        let written: Vec<_> = self.changes.iter().filter(|(n, _)| !n.ends_with(".rels")).filter_map(|(n, c)| Some((n.clone(), c.1.clone()?))).collect();
        for (n, b) in written {
            if !self.exists(&rels_path(&n)) {
                continue;
            }
            let mut out = self.unnamed(&n, &b);
            if !out.is_empty() {
                // Those it did not name when it was opened are not of the ones deleted here.
                let now = std::mem::take(&mut self.changes);
                let before = if self.exists(&n) { self.part(&n).map(|b| self.unnamed(&n, &b)) } else { Ok(HashSet::new()) };
                self.changes = now;
                let before = before?;
                out.retain(|x| !before.contains(x));
                let out: HashSet<String> = out.into_iter().map(|x| x.0).collect();
                self.forget_relationships(&n, |id, _| out.contains(id))?;
            }
        }
        Ok(())
    }
    /// The relationships of the part that it has to name, and does not: identifier and target.
    fn unnamed(&mut self, part: &str, b: &[u8]) -> HashSet<(String, String)> {
        let rels = self.relationships(part);
        let of = |kinds: &[&str]| -> HashSet<String> { rels.iter().filter(|(_, r)| kinds.contains(&r.kind.as_str())).map(|(id, _)| id.clone()).collect() };
        let mut out = of(&NAMED);
        take_named(b, &mut out);
        // The drawing that Office keeps of a diagram is named by the data of the diagram.
        let mut drawings = of(&["diagramDrawing"]);
        if !drawings.is_empty() {
            let data: HashSet<&String> = rels.iter().filter(|(id, r)| r.kind == "diagramData" && !r.external && !out.contains(*id)).map(|(_, r)| &r.target).collect();
            for d in data {
                match self.part(d) {
                    Ok(b) => take_named(&b, &mut drawings),
                    Err(_) => drawings.clear(),
                }
            }
            out.extend(drawings);
        }
        out.into_iter().filter_map(|id| rels.get(&id).map(|r| r.target.clone()).map(|t| (id, t))).collect()
    }
    /// The properties of Office repeat the names of the sheets, the titles of the slides and the
    /// addresses of the links as they were when it saved them. It makes them again.
    fn forget_titles(&mut self) {
        const OLD: [&str; 3] = ["HeadingPairs", "TitlesOfParts", "HLinks"];
        let Some(part) = self.relationships("").into_values().find(|r| r.kind == "extended-properties" && !r.external).map(|r| r.target) else { return };
        let Some(mut t) = self.part(&part).ok().and_then(|b| Tree::read(&b).ok()) else { return };
        let had = t.root.children.len();
        t.root.children.retain(|h| !matches!(h, Child::E(e) if OLD.contains(&e.local())));
        if t.root.children.len() < had {
            self.set(&part, t.write());
        }
    }
    /// Takes away the relationships of a part that `gone` says, by their identifier and their kind.
    fn forget_relationships(&mut self, part: &str, gone: impl Fn(&str, &str) -> bool) -> Result<(), Error> {
        let path = rels_path(part);
        let mut t = Tree::read(&self.part(&path)?)?;
        let had = t.root.children.len();
        t.root.children.retain(|h| {
            let Child::E(e) = h else { return true };
            let (Some(id), Some(kind)) = (e.attr("Id"), e.attr("Type")) else { return true };
            !gone(&id, kind.rsplit('/').next().unwrap_or_default())
        });
        if t.root.children.len() < had {
            self.set(&path, t.write());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: (&str, &str) = ("_rels/.rels", "<Relationships><Relationship Id=\"a\" Type=\"t/officeDocument\" Target=\"w/doc.xml\"/><Relationship Id=\"b\" Type=\"t/thumbnail\" Target=\"docProps/thumbnail.jpeg\"/></Relationships>");
    const RELS: &str = "w/_rels/doc.xml.rels";
    fn rels(v: &[(&str, &str, &str)]) -> String {
        let v: String = v.iter().map(|(id, kind, to)| format!("<Relationship Id=\"{id}\" Type=\"t/{kind}\" Target=\"{to}\"/>")).collect();
        format!("<Relationships>{v}</Relationships>")
    }
    /// The parts of what is written, without those that are always there, and the list of types.
    fn left(q: &mut Package) -> (Vec<String>, String) {
        let mut q = Package::from_bytes(q.write_linked().unwrap()).unwrap();
        let mut v: Vec<String> = q.names().filter(|n| ![TYPES.to_lowercase().as_str(), "_rels/.rels", "w/doc.xml", RELS].contains(n)).map(String::from).collect();
        v.sort();
        (v, String::from_utf8(q.part(TYPES).unwrap()).unwrap())
    }
    fn package(doc: &str, r: &str, more: &[(&str, &str)]) -> Package {
        let types: String = more.iter().map(|(n, _)| format!("<Override PartName=\"/{n}\" ContentType=\"x\"/>")).collect();
        let types = format!("<Types>{types}</Types>");
        let v: Vec<(&str, &str)> = [(TYPES, &*types), ROOT, ("w/doc.xml", doc), (RELS, r)].into_iter().chain(more.iter().copied()).collect();
        // As opened from a file.
        Package::from_bytes(Package::new(&v).write().unwrap()).unwrap()
    }

    #[test]
    fn what_nothing_leads_to_is_not_written() {
        let r = rels(&[("r1", "image", "m/1.png"), ("r2", "image", "m/2.png"), ("r3", "odd", "o.bin"), ("r4", "chart", "c.xml"), ("r5", "header", "H%20e.xml"), ("r6", "styles", "/W/S.xml")]);
        let more = [("w/m/1.png", "1"), ("w/m/2.png", "2"), ("w/o.bin", "o"), ("w/c.xml", "<c id='in'/>"), ("w/_rels/c.xml.rels", &*rels(&[("in", "package", "m/book.xlsx")])), ("w/m/book.xlsx", "b"), ("w/h e.xml", "<h/>"), ("w/s.xml", "<s/>"), ("w/loose.png", "l"), ("docProps/thumbnail.jpeg", "t"), ("tool/data.bin", "d")];
        let doc = "<d><i e=\"r1\"/><i e='r2'/><g c=\"r4\"/><h i=\"&#114;5\"/></d>";
        let mut q = package(doc, &r, &more);
        // Nothing has changed: only the picture of the page goes.
        let all = ["tool/data.bin", "w/_rels/c.xml.rels", "w/c.xml", "w/h e.xml", "w/loose.png", "w/m/1.png", "w/m/2.png", "w/m/book.xlsx", "w/o.bin", "w/s.xml"];
        assert_eq!(left(&mut q).0, all);
        q.set("w/doc.xml", doc.into());
        assert_eq!(left(&mut q).0, all);
        // Without a picture and the chart, that takes its workbook with it. What is not understood stays.
        q.set("w/doc.xml", b"<d><i e=\"r1\"/>r2 r4</d>".to_vec());
        let (v, types) = left(&mut q);
        assert_eq!(v, ["tool/data.bin", "w/loose.png", "w/m/1.png", "w/o.bin", "w/s.xml"]);
        assert!(["1.png", "o.bin", "s.xml", "data.bin", "loose"].iter().all(|n| types.contains(n)) && ["2.png", "c.xml", "book", "h e", "thumb"].iter().all(|n| !types.contains(n)), "{types}");
        // Here everything is as it was, and it can come back.
        assert!(q.exists("w/m/2.png") && q.changes.len() == 1);
        q.set("w/doc.xml", doc.into());
        assert_eq!(left(&mut q).0, all);
        // Not a text that can be looked into without reading it.
        q.set("w/doc.xml", [&[0xFF, 0xFE][..], &"<d/>".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()].concat());
        assert_eq!(left(&mut q).0, all);
    }
    /// A picture whose part never named it stays, whatever is done next to it.
    #[test]
    fn what_was_not_named_at_the_start() {
        let mut q = package("<d e=\"r1\"/>", &rels(&[("r1", "image", "1.png"), ("r2", "image", "2.png")]), &[("w/1.png", "1"), ("w/2.png", "2"), ("w/3.png", "3")]);
        q.set("w/doc.xml", b"<d/>".to_vec());
        assert_eq!(left(&mut q).0, ["w/2.png", "w/3.png"]);
        // The same identifier for another one that has been put here.
        q.set(RELS, rels(&[("r2", "image", "3.png")]).into_bytes());
        assert_eq!(left(&mut q).0, ["w/3.png"]);
    }
    #[test]
    fn a_part_that_was_outside_and_is_deleted() {
        let mut q = package("<d e=\"r1\"/>", &rels(&[("r1", "image", "/media/1.png")]), &[("media/1.png", "1"), ("tool/a.xml", "a"), ("tool/_rels/a.xml.rels", &rels(&[("x", "y", "/w/b.xml")])), ("w/b.xml", "b")]);
        let tool = ["tool/_rels/a.xml.rels", "tool/a.xml", "w/b.xml"];
        assert_eq!(left(&mut q).0, [&["media/1.png"][..], &tool].concat());
        q.set("w/doc.xml", b"<d/>".to_vec());
        assert_eq!(left(&mut q).0, tool);
    }
    #[test]
    fn the_drawing_of_a_diagram_goes_with_it() {
        let r = rels(&[("r1", "diagramData", "d1.xml"), ("r2", "diagramDrawing", "g1.xml"), ("r3", "diagramData", "d2.xml"), ("r4", "diagramDrawing", "g2.xml")]);
        let mut q = package("<d a=\"r1\" b=\"r3\"/>", &r, &[("w/d1.xml", "<x relId=\"r2\"/>"), ("w/g1.xml", "1"), ("w/d2.xml", "<x relId=\"r4\"/>"), ("w/g2.xml", "2")]);
        q.set("w/doc.xml", b"<d b=\"r3\"/>".to_vec());
        assert_eq!(left(&mut q).0, ["w/d2.xml", "w/g2.xml"]);
    }
    /// The same, one by one or many at a time.
    #[test]
    fn named_in_one_pass() {
        let part = b"<a x='r1' y=\"r2\">it's \"r3\" 'r4\" r5 <b z=\"&#x72;6\" t=\"a&#10;b&#10;c\" w='r7&#8;'/></a>";
        for more in [0, 50] {
            let mut ids: HashSet<String> = (1..=8).map(|i| format!("r{i}")).chain((0..more).map(|i| format!("no{i}"))).chain(["\u{f1}".into(), String::new()]).collect();
            take_named(part, &mut ids);
            let mut left: Vec<String> = ids.into_iter().filter(|x| !x.starts_with("no")).collect();
            left.sort();
            assert_eq!(left, ["r4", "r5", "r7", "r8"], "{more}");
        }
    }
    /// A link in each row, and then none: what has to be gone over does not grow with them.
    #[test]
    fn links_by_thousands() {
        const N: usize = 60_000;
        let doc: String = (0..N).map(|i| format!("<c r=\"A{i}\" s=\"1\"><v>{i}</v></c>")).chain((0..N).map(|i| format!("<h r:id=\"rId{i}\"/>"))).collect();
        let r: String = (0..N).map(|i| format!("<Relationship Id=\"rId{i}\" Type=\"t/hyperlink\" Target=\"http://x/{i}\" TargetMode=\"External\"/>")).collect();
        let mut q = package(&format!("<d>{doc}</d>"), &format!("<Relationships>{r}</Relationships>"), &[]);
        let count = |q: &mut Package| Package::from_bytes(q.write_linked().unwrap()).unwrap().relationships("w/doc.xml").len();
        let t = std::time::Instant::now();
        q.set("w/doc.xml", format!("<d>{doc} </d>").into_bytes());
        assert_eq!(count(&mut q), N);
        q.set("w/doc.xml", b"<d r:id=\"rId7\"/>".to_vec());
        assert_eq!(count(&mut q), 1);
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }
    /// A drawing that the data did not name when it was opened is not of what is deleted here.
    #[test]
    fn a_diagram_without_the_name_of_its_drawing() {
        let r = rels(&[("r1", "diagramData", "d1.xml"), ("r2", "diagramDrawing", "g1.xml")]);
        let mut q = package("<d a=\"r1\"/>", &r, &[("w/d1.xml", "<x/>"), ("w/g1.xml", "1")]);
        q.set("w/doc.xml", b"<d a=\"r1\">more</d>".to_vec());
        assert_eq!(left(&mut q).0, ["w/d1.xml", "w/g1.xml"]);
    }
    /// Relationships in a circle, by thousands, repeated or that cannot be read.
    #[test]
    fn damaged_files() {
        let circle = rels(&[("a", "x", "doc.xml"), ("b", "x", "1.xml"), ("b", "image", "../../w/./1.xml"), ("c", "x", "GONE")]);
        let mut q = package("<d/>", &circle, &[("w/1.xml", "<a/>"), ("w/_rels/1.xml.rels", &circle)]);
        q.set("w/doc.xml", b"<d/>".to_vec());
        assert_eq!(left(&mut q).0, ["w/1.xml", "w/_rels/1.xml.rels"]);

        let names: Vec<String> = (0..5000).map(|i| format!("w/{i}.xml")).collect();
        let next: Vec<(String, String)> = (0..5000).map(|i| (format!("w/_rels/{i}.xml.rels"), rels(&[("a", "x", &format!("{}.xml", i + 1)), ("b", "x", "doc.xml")]))).collect();
        let more: Vec<(&str, &str)> = names.iter().map(|n| (&**n, "<a/>")).chain(next.iter().map(|n| (&*n.0, &*n.1))).collect();
        assert_eq!(left(&mut package("<d/>", &rels(&[("a", "x", "0.xml")]), &more)).0.len(), 10_000);

        // Relationships that cannot be followed: everything stays.
        for (broken, r) in [("<Relationships><Relati", ROOT.1), ("<Relationships/>", "<Relationships/>"), ("<Relationships/>", &rels(&[("a", "officeDocument", "w/none.xml")]))] {
            let mut q = package("<d/>", broken, &[("w/a.png", "1")]);
            q.set("_rels/.rels", r.into());
            q.set("w/doc.xml", b"<d/>".to_vec());
            assert_eq!(left(&mut q).0, ["w/a.png"], "{broken} {r}");
        }
        // Another kind of package is not touched.
        let mut q = Package::new(&[("mimetype", "m"), ("content.xml", "<c/>")]);
        assert_eq!(Package::from_bytes(q.write_linked().unwrap()).unwrap().names().count(), 2);
    }
}
