//! What hangs from a sheet when it is copied: its drawings with their charts and pictures,
//! and its notes. Each part gets a copy of its own; pictures are shared.
use ooxml::light_sort::LightSort as _;
use crate::structure::{fix, fix_tree, Op};
use ooxml::form_controls::{has_controls, well_formed};
use ooxml::parts::{add_type, rels_path};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::{Error, Package};
use std::collections::HashMap;

/// Parts that belong to a single one, by the kind of the relationship.
const OWN: &[&str] = &[
    "drawing", "vmlDrawing", "comments", "chart", "chartEx", "chartStyle", "chartColorStyle", "themeOverride", "chartUserShapes", "package", "oleObject", "printerSettings",
    "diagramData", "diagramLayout", "diagramQuickStyle", "diagramColors", "diagramDrawing",
];
/// Relationships of the sheet that its copy keeps.
pub(crate) const OF_SHEET: &[&str] = &["drawing", "vmlDrawing", "comments", "image", "package", "oleObject", "printerSettings"];
/// A chart hangs from a drawing, and its data from the chart: no more is needed.
const DEPTH: usize = 6;

/// `xl/charts/chart3.xml` → the first `xl/charts/chartN.xml` that is not there.
pub(crate) fn free_name(q: &Package, part: &str) -> String {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("", part));
    let (stem, ext) = name.split_once('.').unwrap_or((name, "xml"));
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    (1..).map(|k| format!("{dir}/{stem}{k}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default()
}
fn content_type(q: &mut Package, part: &str) -> Option<String> {
    let t = q.xml("[Content_Types].xml").ok()?;
    let r = t.all_items("Override").find(|o| o.attr("PartName").is_some_and(|p| p.trim_start_matches('/').eq_ignore_ascii_case(part)));
    r.and_then(|o| o.attr("ContentType").map(String::from))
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

pub(crate) struct Copier<'a> {
    pub q: &'a mut Package,
    /// The sheet and its copy.
    pub names: (&'a str, &'a str),
    /// The cells of each hidden name of a chart, by the name in small letters.
    pub own: HashMap<String, String>,
    /// The charts that were copied, and what they are called: many frames may show the same.
    pub charts: HashMap<String, String>,
    /// Something of the original does not go.
    pub lost: bool,
}
impl Copier<'_> {
    /// The relationships that `part` keeps from `from`, with copies of what is its own.
    pub fn relationships(&mut self, from: &str, part: &str, keeps: &dyn Fn(&str) -> bool, depth: usize) -> Result<(), Error> {
        let rels = self.q.relationships(from);
        let mut ids: Vec<&String> = rels.iter().filter(|r| r.1.external || keeps(&r.1.kind)).map(|r| r.0).collect();
        if ids.is_empty() {
            // Those that cannot be read are not none: the copy would point at nothing.
            let path = rels_path(from);
            return if self.q.exists(&path) { self.q.xml(&path).map(|_| ()) } else { Ok(()) };
        }
        ids.light_sort();
        // The full type of each one: its last segment is not enough to write it.
        let types: HashMap<String, String> =
            self.q.xml(&rels_path(from))?.all_items("Relationship").filter_map(|x| Some((x.attr("Id")?.to_string(), x.attr("Type")?.to_string()))).collect();
        let mut t = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for id in ids {
            let r = &rels[id];
            let target = if r.external {
                r.target.clone()
            } else if OWN.contains(&r.kind.as_str()) {
                match self.part(&r.target, depth + 1)? {
                    Some(p) => format!("/{p}"),
                    None => continue,
                }
            } else {
                format!("/{}", r.target)
            };
            let esc = ooxml::tree::escape;
            let mode = if r.external { " TargetMode=\"External\"" } else { "" };
            t += &format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{mode}/>", esc(id), esc(types.get(id).map_or("", |t| t)), esc(&target));
        }
        self.q.set(&rels_path(part), (t + "</Relationships>").into_bytes());
        Ok(())
    }
    pub fn of_sheet(&mut self, from: &str, part: &str) -> Result<(), Error> {
        self.relationships(from, part, &|k| OF_SHEET.contains(&k), 0)
    }
    fn part(&mut self, from: &str, depth: usize) -> Result<Option<String>, Error> {
        if depth > DEPTH || !self.q.exists(from) {
            self.lost = true;
            return Ok(None);
        }
        if let Some(p) = self.charts.get(from) {
            return Ok(Some(p.clone()));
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
            } else {
                // The chart of the copy shows the data of the copy.
                let _ = fix_tree(&mut a.root, false, self.names.0, &Op::Rename(self.names.1.into()));
            }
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
        let new = free_name(self.q, from);
        self.q.set(&new, b);
        if let Some(t) = content_type(self.q, from) {
            add_type(self.q, &new, &t)?;
        }
        self.relationships(from, &new, &|_| true, depth)?;
        if chart {
            self.charts.insert(from.into(), new.clone());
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
