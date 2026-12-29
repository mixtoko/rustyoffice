//! What hangs from a sheet when it is copied: its drawings with their charts and pictures,
//! and its notes. Each part gets a copy of its own; pictures are shared.
use ooxml::light_sort::LightSort as _;
use crate::structure::{fix, fix_tree, Op};
use ooxml::form_controls::{has_controls, well_formed};
use ooxml::parts::{add_types, rels_path};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::{Error, Package};
use std::collections::{HashMap, HashSet};

/// Parts that belong to a single one, by the kind of the relationship.
const OWN: &[&str] = &[
    "drawing", "vmlDrawing", "comments", "threadedComment", "chart", "chartEx", "chartStyle", "chartColorStyle", "themeOverride", "chartUserShapes", "package", "oleObject", "printerSettings",
    "diagramData", "diagramLayout", "diagramQuickStyle", "diagramColors", "diagramDrawing",
];
/// Relationships of the sheet that its copy keeps.
pub(crate) const OF_SHEET: &[&str] = &["drawing", "vmlDrawing", "comments", "threadedComment", "image", "package", "oleObject", "printerSettings"];
/// A chart hangs from a drawing, and its data from the chart: no more is needed.
const DEPTH: usize = 6;
/// What the copies of one operation may add to the file: a hundred sheets may show the same huge drawing.
const MOST_PARTS: usize = 50_000;
const MOST_BYTES: usize = 512 << 20;

/// What the copies of one operation may still take.
pub(crate) struct Room {
    parts: usize,
    bytes: usize,
}
impl Default for Room {
    fn default() -> Room {
        #[cfg(test)]
        if let Some((parts, bytes)) = knot_tests::ROOM.get() {
            return Room { parts, bytes };
        }
        Room { parts: MOST_PARTS, bytes: MOST_BYTES }
    }
}
impl Room {
    fn take(&mut self, parts: usize, bytes: usize) -> Result<(), Error> {
        match (self.parts.checked_sub(parts), self.bytes.checked_sub(bytes)) {
            (Some(p), Some(b)) => {
                (self.parts, self.bytes) = (p, b);
                Ok(())
            }
            _ => Err(Error::Write("Los dibujos de las hojas ocupan demasiado para copiarlos".into())),
        }
    }
}

/// `xl/charts/chart3.xml` → the first `xl/charts/chartN.xml` that is not there.
pub(crate) fn free_name(q: &Package, part: &str) -> String {
    free_name_after(q, part, &mut HashMap::new())
}
/// The same without looking again at the numbers that were taken or given, by the name without its own.
pub(crate) fn free_name_after(q: &Package, part: &str, seen: &mut HashMap<String, usize>) -> String {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    let (stem, ext) = name.split_once('.').unwrap_or((name, "xml"));
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = |k: usize| format!("{dir}/{stem}{k}.{ext}");
    let k = seen.entry(name(0)).or_insert(1);
    while q.exists(&name(*k)) {
        *k += 1;
    }
    let free = name(*k);
    // Whoever asks may put them all at the end: the same one is not given twice.
    *k += 1;
    free
}
/// A part has one name, whatever its letters are.
fn key(part: &str) -> String {
    part.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}
/// What the parts with an extension hold, unless they say something else.
fn by_extension(e: &str) -> String {
    format!("*.{}", e.to_ascii_lowercase())
}
/// What each part holds, by its name in small letters.
fn content_types(q: &mut Package) -> HashMap<String, String> {
    let mut v = HashMap::new();
    if let Ok(t) = q.xml("[Content_Types].xml") {
        for o in t.all_items("Default") {
            if let (Some(e), Some(c)) = (o.attr("Extension"), o.attr("ContentType")) {
                v.entry(by_extension(e)).or_insert_with(|| c.to_string());
            }
        }
        for o in t.all_items("Override") {
            if let (Some(p), Some(c)) = (o.attr("PartName"), o.attr("ContentType")) {
                v.entry(p.trim_start_matches('/').to_ascii_lowercase()).or_insert_with(|| c.to_string());
            }
        }
    }
    v
}
/// Slicers and timelines are of the original: their boxes do not go to the copy.
fn without_slicers(root: &mut Elem) -> bool {
    let before = root.children.len();
    root.children.retain(|c| {
        let Child::E(e) = c else { return true };
        let mut slicer = false;
        e.walk(&mut |x| slicer |= x.is("graphicData") && x.attr("uri").is_some_and(|u| u.contains("slicer") || u.contains("timeslicer")));
        !slicer
    });
    before != root.children.len()
}

/// What is looked up for each part, so that a sheet with thousands of them is not read as many times.
#[derive(Default)]
pub(crate) struct Known {
    types: Option<HashMap<String, String>>,
    /// Those of the workbook where the copies go, when it is another one.
    here: Option<HashMap<String, String>>,
    /// The types of the copies, that are written at the end.
    new: Vec<(String, String)>,
    /// What the remarks of the threads are called in the copy: their notes say it too.
    remarks: HashMap<String, String>,
    /// The first number that may be free for each kind of name.
    free: HashMap<String, usize>,
}
/// Another workbook, whose parts are brought to this one.
pub(crate) struct Abroad<'a> {
    pub q: &'a mut Package,
    pub trip: &'a crate::sheet_shell::Trip<'a>,
    /// The pictures that came already, and what they are called here.
    pub pictures: &'a mut HashMap<String, String>,
}
pub(crate) struct Copier<'a> {
    pub q: &'a mut Package,
    /// The sheet and its copy.
    pub names: (&'a str, &'a str),
    /// The cells of each hidden name of a chart, by the name in small letters.
    pub own: HashMap<String, String>,
    /// The parts that were copied, by their names in small letters, and what they are called; `None` if they do not
    /// go. They are here before what they point at is followed: it may point back at them.
    pub done: HashMap<String, Option<String>>,
    pub room: &'a mut Room,
    pub known: Known,
    /// The parts are of another workbook.
    pub from: Option<Abroad<'a>>,
    /// Something of the original does not go.
    pub lost: bool,
}
impl Copier<'_> {
    /// The relationships that `part` keeps from `from`, with copies of what is its own.
    /// Returns those that it has now.
    pub fn relationships(&mut self, from: &str, part: &str, keeps: &dyn Fn(&str) -> bool, depth: usize) -> Result<HashSet<String>, Error> {
        self.done.insert(key(from), Some(part.into()));
        let kept = self.follow(from, part, keeps, depth)?;
        add_types(self.q, &std::mem::take(&mut self.known.new))?;
        Ok(kept)
    }
    /// Where the originals are.
    fn source(&mut self) -> &mut Package {
        match &mut self.from {
            Some(f) => f.q,
            None => self.q,
        }
    }
    fn follow(&mut self, from: &str, part: &str, keeps: &dyn Fn(&str) -> bool, depth: usize) -> Result<HashSet<String>, Error> {
        let rels = self.source().relationships(from);
        let mut kept = HashSet::new();
        // Of another workbook only what is known to be of its own, and not what else it may name.
        let known = |r: &ooxml::Relationship, abroad: bool| !abroad || OWN.contains(&r.kind.as_str()) && r.kind != "printerSettings" || r.kind == "image" || r.target.starts_with('#');
        let abroad = self.from.is_some();
        let mut ids: Vec<&String> = rels.iter().filter(|r| r.1.external || keeps(&r.1.kind) && known(r.1, abroad)).map(|r| r.0).collect();
        if ids.is_empty() {
            // Those that cannot be read are not none: the copy would point at nothing.
            let path = rels_path(from);
            return if self.source().exists(&path) { self.source().xml(&path).map(|_| kept) } else { Ok(kept) };
        }
        ids.light_sort();
        // The full type of each one: its last segment is not enough to write it.
        let types: HashMap<String, String> =
            self.source().xml(&rels_path(from))?.all_items("Relationship").filter_map(|x| Some((x.attr("Id")?.to_string(), x.attr("Type")?.to_string()))).collect();
        let mut t = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for id in ids {
            let r = &rels[id];
            let target = if r.external {
                r.target.clone()
            } else if r.target.starts_with('#') {
                // A place of the workbook.
                let called = self.from.as_ref().and_then(|f| f.trip.formula(&r.target[1..]));
                called.map_or_else(|| r.target.clone(), |t| format!("#{t}"))
            } else if abroad || OWN.contains(&r.kind.as_str()) {
                match self.part(&r.target, &r.kind, depth + 1)? {
                    Some(p) => format!("/{p}"),
                    None => continue,
                }
            } else {
                format!("/{}", r.target)
            };
            let esc = ooxml::tree::escape;
            kept.insert(id.clone());
            let mode = if r.external { " TargetMode=\"External\"" } else { "" };
            t += &format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{mode}/>", esc(id), esc(types.get(id).map_or("", |t| t)), esc(&target));
        }
        t += "</Relationships>";
        self.room.take(0, t.len())?;
        self.q.set(&rels_path(part), t.into_bytes());
        Ok(kept)
    }
    pub fn of_sheet(&mut self, from: &str, part: &str) -> Result<HashSet<String>, Error> {
        self.relationships(from, part, &|k| OF_SHEET.contains(&k), 0)
    }
    fn part(&mut self, from: &str, kind: &str, depth: usize) -> Result<Option<String>, Error> {
        if let Some(p) = self.done.get(&key(from)) {
            return Ok(p.clone());
        }
        if depth > DEPTH || !self.source().exists(from) {
            self.lost = true;
            return Ok(None);
        }
        if self.from.is_some() {
            return self.foreign(from, kind, depth);
        }
        let mut b = self.q.part(from)?;
        let drawing = from.contains("/drawings/") && from.ends_with(".xml");
        let chart = from.contains("/charts/chart") && from.ends_with(".xml");
        if chart {
            // The names go on being of the original.
            if let Some((x, _)) = ooxml::chart::modern::without_names(&b, &|n| self.own.get(&n.to_lowercase()).cloned()) {
                b = x;
            }
        }
        if drawing || chart {
            let mut a = Tree::read(&b)?;
            if drawing {
                self.lost |= without_slicers(&mut a.root);
                // And its shapes, the texts of its cells.
                let op = Op::Rename(self.names.1.into());
                a.root.walk_mut(&mut |e| {
                    if let Some(n) = e.attr("textlink").filter(|t| !t.is_empty()).and_then(|t| fix(&t, false, self.names.0, &op)) {
                        e.set_attr("textlink", &n);
                    }
                });
            } else {
                // The chart of the copy shows the data of the copy.
                let _ = fix_tree(&mut a.root, false, self.names.0, &Op::Rename(self.names.1.into()));
            }
            b = a.write();
        }
        if matches!(kind, "comments" | "threadedComment") && memchr::memmem::find(&b, if kind == "comments" { b"tc=" } else { b"id=" }).is_some() {
            let mut a = Tree::read(&b)?;
            crate::threads::renamed(&mut a.root, &mut self.known.remarks);
            b = a.write();
        }
        // And its controls change the cells of the copy.
        if from.ends_with(".vml") && has_controls(&b) {
            if let Ok(mut a) = Tree::read(&well_formed(b.clone())) {
                let op = Op::Rename(self.names.1.into());
                a.root.walk_mut(&mut |e| {
                    if e.local().starts_with("Fmla") && !e.is("FmlaMacro") {
                        if let Some(n) = fix(&e.text(), false, self.names.0, &op) {
                            e.set_text(&n);
                        }
                    }
                });
                b = a.write();
            }
        }
        let new = free_name_after(self.q, from, &mut self.known.free);
        self.room.take(1, b.len())?;
        self.q.set(&new, b);
        self.done.insert(key(from), Some(new.clone()));
        if let Some(t) = self.known.types.get_or_insert_with(|| content_types(self.q)).get(&from.to_ascii_lowercase()) {
            self.known.new.push((new.clone(), t.clone()));
        }
        self.follow(from, &new, &|_| true, depth)?;
        Ok(Some(new))
    }
    /// A part of another workbook.
    fn foreign(&mut self, from: &str, kind: &str, depth: usize) -> Result<Option<String>, Error> {
        let Some(f) = &mut self.from else { return Ok(None) };
        if let Some(p) = f.pictures.get(&key(from)).filter(|_| kind == "image") {
            return Ok(Some(p.clone()));
        }
        let trip = f.trip;
        let mut b = f.q.part(from)?;
        let chart = matches!(kind, "chart" | "chartEx");
        if chart {
            if let Some((x, _)) = ooxml::chart::modern::without_names(&b, &|n| self.own.get(&n.to_lowercase()).cloned()) {
                b = x;
            }
        }
        let mut tree = match kind {
            "drawing" | "chart" | "chartEx" | "diagramData" | "diagramDrawing" | "diagramColors" | "chartUserShapes" => Some(Tree::read(&b)?),
            _ => None,
        };
        if let Some(a) = &mut tree {
            match kind {
                "drawing" => {
                    self.lost |= without_slicers(&mut a.root);
                    trip.drawing(&mut a.root);
                }
                "chart" | "chartEx" => {
                    if !trip.chart(a) {
                        self.lost = true;
                        self.done.insert(key(from), None);
                        return Ok(None);
                    }
                }
                _ => {}
            }
            trip.dress(&mut a.root);
        }
        if kind == "vmlDrawing" && has_controls(&b) {
            if let Ok(mut a) = Tree::read(&well_formed(b.clone())) {
                self.lost |= !trip.controls(&mut a.root);
                b = a.write();
            }
        }
        if matches!(kind, "comments" | "threadedComment") {
            let mut a = Tree::read(&b)?;
            crate::threads::renamed(&mut a.root, &mut self.known.remarks);
            if kind == "threadedComment" {
                crate::threads::bring_people(f.q, self.q, &mut a.root)?;
            }
            b = a.write();
        }
        let new = free_name_after(self.q, from, &mut self.known.free);
        let size = b.len();
        self.room.take(1, size)?;
        self.q.set(&new, b);
        self.done.insert(key(from), Some(new.clone()));
        if let Some(f) = self.from.as_mut().filter(|_| kind == "image") {
            f.pictures.insert(key(from), new.clone());
        }
        let kept = self.follow(from, &new, &|_| true, depth)?;
        if let Some(mut a) = tree {
            self.lost |= crate::sheet_shell::without_missing(&mut a.root, kind == "drawing", &kept);
            let b = a.write();
            // Its colours said one by one take more.
            self.room.take(0, b.len().saturating_sub(size))?;
            self.q.set(&new, b);
        }
        let ext = by_extension(from.rsplit_once('.').map_or("", |x| x.1));
        let of = |t: &HashMap<String, String>| t.get(&from.to_ascii_lowercase()).or_else(|| t.get(&ext)).cloned();
        if self.known.types.is_none() {
            let t = content_types(self.source());
            self.known.types = Some(t);
        }
        let content = self.known.types.as_ref().and_then(of);
        let here = self.known.here.get_or_insert_with(|| content_types(self.q));
        if let Some(c) = content.filter(|c| here.get(&ext) != Some(c)) {
            self.known.new.push((new.clone(), c));
        }
        Ok(Some(new))
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::Editor;
    use crate::{Range, Workbook};

    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..4).flat_map(|f| [(f, 0, format!("c{f}")), (f, 1, (f + 1).to_string())]).collect()).unwrap();
        (l, e)
    }
    /// A drawing whose relationships cannot be read was copied without them, pointing at nothing.
    #[test]
    fn what_cannot_be_read_is_not_copied() {
        let (mut l, mut e) = workbook();
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
        e.insert_image(&mut l, 0, (8, 1), png, "png", (1, 1)).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let rels = q.names().find(|n| n.contains("drawings/_rels/")).unwrap().to_string();
        let mut t = String::from_utf8(q.part(&rels).unwrap()).unwrap();
        let at = t.find("<Relationship ").unwrap();
        t.insert_str(at, &"<R>".repeat(5000));
        t = t.replace("</Relationships>", &("</R>".repeat(5000) + "</Relationships>"));
        q.set(&rels, t.into_bytes());
        let mut e = Editor::from_package(q).unwrap();
        assert!(e.copy_sheet(&mut l, 0).is_err());
        assert_eq!(l.sheets.len(), 1);
    }
    #[test]
    fn charts_pictures_and_notes_go_with_the_copy() {
        let (mut l, mut e) = workbook();
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, 0).unwrap();
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
        e.insert_image(&mut l, 0, (8, 1), png, "png", (1, 1)).unwrap();
        e.set_comment(&mut l, 0, (1, 1), Some("nota".into())).unwrap();
        let (k, lost) = e.copy_sheet(&mut l, 0).unwrap();
        assert_eq!((k, lost), (1, false));
        // A change in the copy leaves the original alone.
        e.set_comment(&mut l, 1, (1, 1), Some("otra".into())).unwrap();
        e.write(&mut l, 1, vec![(0, 1, "50".into())]).unwrap();
        e.remove_object(&mut l, 0, 0).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        assert!(q.exists("xl/charts/chart2.xml"));
        let chart = String::from_utf8(q.part("xl/charts/chart2.xml").unwrap()).unwrap();
        assert!(chart.contains("'Datos (2)'!") && !chart.contains("Datos!"), "{chart}");
        let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert!(types.contains("/xl/charts/chart2.xml") && types.contains("/xl/drawings/drawing2.xml"));
        let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(n.sheets.iter().map(|h| h.objects.len()).collect::<Vec<_>>(), [1, 2]);
        let note = |i: usize| n.sheets[i].comments.values().next().map(|c| c.clone());
        assert_eq!((note(0).as_deref(), note(1).as_deref()), (Some("nota"), Some("otra")));
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!((l.sheets.len(), l.sheets[0].objects.len()), (1, 2));
    }
    /// A total by name in the copy of a month went on adding up the first one, and a name of the sheet was lost.
    #[test]
    fn the_names_of_its_cells_go_with_the_copy() {
        let (mut l, mut e) = workbook();
        let base = l.sheets[0].name.clone();
        e.add_sheet(&mut l, 0).unwrap();
        e.rename(&mut l, 1, &format!("My{base}")).unwrap();
        e.write(&mut l, 0, vec![(20, 0, "5".into()), (21, 0, "6".into())]).unwrap();
        e.write(&mut l, 1, vec![(20, 0, "2".into())]).unwrap();
        for (name, sheet, cells) in [("Hours", None, format!("{base}!$A$21:$A$22")), ("Rate", None, format!("My{base}!$A$21")), ("Own", Some(0), format!("{base}!$A$22")), ("Twice", None, "Hours*2".into())] {
            e.define_name(&mut l, None, name, sheet, &cells).unwrap();
        }
        e.write(&mut l, 0, vec![(20, 1, "=SUMA(Hours)*Rate".into()), (21, 1, "=Own+1".into())]).unwrap();
        let (k, _) = e.copy_sheet(&mut l, 0).unwrap();
        let see = |l: &Workbook, i: usize| [20, 21].map(|f| l.visible(&l.sheets[i], f, 1));
        assert_eq!((see(&l, 0), see(&l, k)), (["22", "7"].map(String::from), ["22", "7"].map(String::from)));
        e.write(&mut l, k, vec![(20, 0, "100".into()), (21, 0, "10".into())]).unwrap();
        assert_eq!((see(&l, 0), see(&l, k)), (["22", "7"].map(String::from), ["220", "11"].map(String::from)));
        // The same in the file, also from a copy of the copy, and those of other sheets are not repeated.
        let (j, _) = e.copy_sheet(&mut l, k).unwrap();
        let n = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(see(&n, j), ["220", "11"]);
        let of = |x: &str| n.names.iter().filter(|m| m.name == x).map(|m| m.sheet).collect::<Vec<_>>();
        assert_eq!((of("Hours").len(), of("Own").len(), of("Rate")), (3, 3, vec![None]));
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.sheets.len(), l.names.iter().count()), (2, 4));
    }
    /// A drawing that the file names and does not have, or that it says is something else.
    #[test]
    fn a_drawing_that_is_not_there() {
        for rels in [None, Some("drawing\" Target=\"../drawings/drawing9.xml"), Some("other\" Target=\"../../docProps/app.xml")] {
            let (l, mut e) = workbook();
            let part = "xl/worksheets/sheet1.xml";
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let s = String::from_utf8(q.part(part).unwrap()).unwrap();
            let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
            q.set(part, s.replace("</worksheet>", &format!("<drawing xmlns:r=\"{r}\" r:id=\"rId1\"/></worksheet>")).into_bytes());
            q.set("docProps/app.xml", b"<a/>".to_vec());
            if let Some(t) = rels {
                q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{r}/{t}\"/></Relationships>").into_bytes());
            }
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            assert_eq!(e.copy_sheet(&mut l, 0).unwrap(), (1, true));
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let copy = String::from_utf8(q.part("xl/worksheets/sheet2.xml").unwrap()).unwrap();
            assert!(!copy.contains("<drawing"), "{copy}");
        }
    }
    /// The highest number a sheet can have: the next one is not after it.
    #[test]
    fn after_the_last_number() {
        let (l, mut e) = workbook();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
        assert!(s.contains("sheetId=\"1\""), "{s}");
        q.set("xl/workbook.xml", s.replace("sheetId=\"1\"", &format!("sheetId=\"{}\"", u32::MAX)).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.copy_sheet(&mut l, 0).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
        assert!(s.contains("sheetId=\"1\"") && s.contains("sheetId=\"2\""), "{s}");
    }
    /// Something that is not a sheet among them does not change which one is removed.
    #[test]
    fn something_else_among_the_sheets() {
        let (mut l, mut e) = workbook();
        e.add_sheet(&mut l, 0).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
        q.set("xl/workbook.xml", s.replace("<sheets>", "<sheets><other/><sheet name=\"no\" sheetId=\"9\" r:id=\"nowhere\"/>").replacen("<sheet ", "<sheeet ", 2).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let first = l.sheets[0].name.clone();
        e.remove_sheet(&mut l, 1).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(l.sheets.iter().map(|h| h.name.clone()).collect::<Vec<_>>(), [first]);
    }
    #[test]
    fn a_copy_of_a_copy() {
        let (mut l, mut e) = workbook();
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, 0).unwrap();
        e.copy_sheet(&mut l, 0).unwrap();
        e.copy_sheet(&mut l, 1).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(n.sheets.iter().map(|h| h.objects.len()).collect::<Vec<_>>(), [1, 1, 1]);
        let charts: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/chart")).map(String::from).collect();
        assert_eq!(charts.len(), 3);
    }
}

#[cfg(test)]
mod knot_tests {
    use crate::edit::Editor;
    use crate::Workbook;
    use ooxml::Package;

    thread_local! {
        /// What `Room` has in a test, instead of what it takes too long to fill.
        pub static ROOM: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
    }
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    /// A sheet with a picture, whose drawing has `each` relationships more to each part of `next`, and each one of
    /// those as many to what follows it.
    fn knot(each: usize, next: &[&str]) -> Vec<u8> {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
        e.insert_image(&mut l, 0, (8, 1), png, "png", (1, 1)).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let mut from = "drawing1.xml".to_string();
        for n in next {
            let rels = format!("xl/drawings/_rels/{from}.rels");
            let t = q.part(&rels).map_or_else(|_| "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into(), |b| String::from_utf8(b).unwrap());
            let more: String = (0..each).map(|k| format!("<Relationship Id=\"k{k}\" Type=\"{R}/{}\" Target=\"{n}\"/>", ["drawing", "chartUserShapes"][k % 2])).collect();
            q.set(&rels, t.replace("</Relationships>", &format!("{more}</Relationships>")).into_bytes());
            let part = format!("xl/drawings/{n}");
            if !q.exists(&part) {
                q.set(&part, b"<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"/>".to_vec());
            }
            from = n.to_string();
        }
        q.write().unwrap()
    }
    fn open(b: &[u8]) -> (Workbook, Editor) {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
    }
    /// What the file has now is what it had.
    fn same(e: &mut Editor, l: &Workbook, before: &Parts) {
        let now = parts(e, l);
        assert_eq!(now.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
        for (n, b) in &now {
            assert!(before[n] == *b, "{n}: {}\n{}", String::from_utf8_lossy(&before[n]), String::from_utf8_lossy(b));
        }
    }
    type Parts = std::collections::BTreeMap<String, Vec<u8>>;
    fn parts(e: &mut Editor, l: &Workbook) -> Parts {
        let mut v: Parts = testdir::package::parts(&e.bytes(l).unwrap()).unwrap().into_iter().collect();
        // Once something was done, it asks for the results to be found again when it is opened.
        let w = v.get_mut("xl/workbook.xml").unwrap();
        *w = String::from_utf8(std::mem::take(w)).unwrap().replace("<calcPr fullCalcOnLoad=\"1\"/>", "").into_bytes();
        v
    }
    fn drawings(b: &[u8]) -> usize {
        Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.starts_with("xl/drawings/") && n.ends_with(".xml")).count()
    }
    /// Those that point at themselves, in a ring, in a fan of several floors, and with the letters of their names changed.
    fn knots() -> [(Vec<u8>, usize); 4] {
        let fan = ["drawing2.xml", "drawing3.xml", "drawing4.xml", "drawing5.xml", "drawing6.xml", "drawing7.xml"];
        [(knot(20, &["drawing1.xml"]), 1), (knot(20, &["drawing2.xml", "drawing3.xml", "drawing1.xml"]), 3), (knot(20, &fan), 7), (knot(20, &["DRAWING1.xml", "Drawing1.xml", "drawing1.XML"]), 1)]
    }
    #[test]
    fn a_copy_of_parts_that_point_at_each_other() {
        for (k, (b, most)) in knots().into_iter().enumerate() {
            let t = testdir::CpuTimer::start();
            let (mut l, mut e) = open(&b);
            let before = parts(&mut e, &l);
            e.copy_sheet(&mut l, 0).unwrap();
            let c = e.bytes(&l).unwrap();
            assert!(drawings(&c) <= 2 * most, "{k}: {}", drawings(&c));
            assert_eq!(open(&c).0.sheets.iter().map(|h| h.objects.len()).collect::<Vec<_>>(), [1, 1]);
            e.undo(&mut l, false);
            same(&mut e, &l, &before);
            assert!(t.elapsed().as_secs() < 5, "{k}: {:?}", t.elapsed());
        }
    }
    /// Many sheets with the same drawing: past what fits there is an error and nothing has changed.
    #[test]
    fn more_than_fits_is_refused() {
        const FULL: &str = "Los dibujos de las hojas ocupan demasiado para copiarlos";
        let (mut from, mut other) = open(&knot(1, &["drawing2.xml"]));
        for i in 0..5 {
            other.copy_sheet(&mut from, i).unwrap();
        }
        let (mut l, mut e) = crate::pivot::tests::workbook(&["1"]);
        let (before, copied) = (parts(&mut e, &l), parts(&mut other, &from));
        // Two drawings each and a picture for all of them.
        for (room, fits) in [((13, 1 << 20), true), ((12, 1 << 20), false), ((13, 4000), false)] {
            ROOM.set(Some(room));
            let done = e.import_sheets(&mut l, 0, &from, &mut other, &[0, 1, 2, 3, 4, 5]);
            assert_eq!(done.as_ref().err().map(|e| e.as_str()), (!fits).then_some(FULL), "{room:?}");
            if fits {
                e.undo(&mut l, false);
            }
            assert_eq!(l.sheets.len(), 1);
            same(&mut e, &l, &before);
        }
        ROOM.set(Some((1, 1 << 20)));
        assert_eq!(other.copy_sheet(&mut from, 0).err().as_deref(), Some(FULL));
        same(&mut other, &from, &copied);
        ROOM.set(None);
    }
    #[test]
    fn sheets_brought_with_parts_that_point_at_each_other() {
        for (k, (b, most)) in knots().into_iter().enumerate() {
            let t = testdir::CpuTimer::start();
            let (from, mut other) = open(&b);
            let (mut l, mut e) = crate::pivot::tests::workbook(&["1"]);
            let before = parts(&mut e, &l);
            e.import_sheets(&mut l, 0, &from, &mut other, &[0]).unwrap();
            let c = e.bytes(&l).unwrap();
            assert!(drawings(&c) <= most, "{k}: {}", drawings(&c));
            assert_eq!(open(&c).0.sheets.iter().map(|h| h.objects.len()).collect::<Vec<_>>(), [0, 1]);
            e.undo(&mut l, false);
            same(&mut e, &l, &before);
            assert!(t.elapsed().as_secs() < 5, "{k}: {:?}", t.elapsed());
        }
    }
}

#[cfg(test)]
mod many_tests {
    use crate::edit::Editor;
    use crate::{Range, Workbook};

    /// A sheet with `n` charts, each one in its part.
    fn many_charts(n: usize) -> (Workbook, Editor) {
        let (mut l, mut e) = crate::pivot::tests::workbook(&["1", "2", "3", "4", "5"]);
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 4, c1: 0 }, 0).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let get = |q: &mut ooxml::Package, p: &str| String::from_utf8(q.part(p).unwrap()).unwrap();
        let (d, r, t, c) = (get(&mut q, "xl/drawings/drawing1.xml"), get(&mut q, "xl/drawings/_rels/drawing1.xml.rels"), get(&mut q, "[Content_Types].xml"), get(&mut q, "xl/charts/chart1.xml"));
        let (a, z) = (d.find("<xdr:oneCellAnchor").or(d.find("<xdr:twoCellAnchor")).unwrap(), d.rfind("</xdr:wsDr>").unwrap());
        let (ra, rz) = (r.find("<Relationship ").unwrap(), r.rfind("</Relationships>").unwrap());
        let id = d[a..z].split("r:id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let (mut dd, mut rr, mut tt) = (String::new(), String::new(), String::new());
        for i in 1..=n {
            dd += &d[a..z].replace(&format!("r:id=\"{id}\""), &format!("r:id=\"q{i}\""));
            rr += &r[ra..rz].replace(&format!("Id=\"{id}\""), &format!("Id=\"q{i}\"")).replace("chart1.xml", &format!("chart{i}.xml"));
            if i > 1 {
                tt += &format!("<Override PartName=\"/xl/charts/chart{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>");
                q.set(&format!("xl/charts/chart{i}.xml"), c.clone().into_bytes());
            }
        }
        q.set("xl/drawings/drawing1.xml", format!("{}{dd}{}", &d[..a], &d[z..]).into_bytes());
        q.set("xl/drawings/_rels/drawing1.xml.rels", format!("{}{rr}{}", &r[..ra], &r[rz..]).into_bytes());
        q.set("[Content_Types].xml", t.replace("</Types>", &format!("{tt}</Types>")).into_bytes());
        let b = q.write().unwrap();
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l.sheets[0].charts().count(), n);
        (l, Editor::new(b, false).unwrap())
    }

    #[test]
    fn copies_every_chart_with_its_type() {
        let (mut l, mut e) = many_charts(12);
        let (k, lost) = e.copy_sheet(&mut l, 0).unwrap();
        assert!(!lost);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(l.sheets[k].charts().count(), 12);
        let t = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        for i in 1..=24 {
            assert!(q.exists(&format!("xl/charts/chart{i}.xml")));
            assert_eq!(t.matches(&format!("\"/xl/charts/chart{i}.xml\"")).count(), 1, "{i}");
        }
        assert_eq!(t.matches("\"/xl/drawings/drawing2.xml\"").count(), 1);
    }

    /// `cargo test --release -p spreadsheet time_many_charts -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_many_charts() {
        for n in [500, 1000, 2000] {
            let (mut l, mut e) = many_charts(n);
            let mut line = format!("{n:5}");
            let mut time = |name: &str, f: &mut dyn FnMut()| {
                let t = std::time::Instant::now();
                f();
                line += &format!("  {name} {:.0}", t.elapsed().as_secs_f64() * 1000.);
            };
            time("rows", &mut || e.insert(&mut l, 0, crate::edit::Axis2::Rows, 2, 1).unwrap());
            time("save", &mut || drop(e.bytes(&l).unwrap()));
            time("undo", &mut || assert!(e.undo(&mut l, false).is_some()));
            time("chart", &mut || assert!(e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 2, c1: 0 }, 0).is_ok()));
            time("copy", &mut || assert!(e.copy_sheet(&mut l, 0).is_ok()));
            time("save", &mut || drop(e.bytes(&l).unwrap()));
            let some: Vec<_> = (0..n / 4).map(crate::objects_many::Item::Object).collect();
            time("duplicate", &mut || assert!(e.duplicate_items(&mut l, 0, &some, (9., 9.)).is_ok()));
            println!("{line}");
        }
    }
}
