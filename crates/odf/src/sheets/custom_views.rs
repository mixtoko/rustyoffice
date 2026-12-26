//! The custom views of a workbook. ODS has nothing like them: they go in the settings, in a set of
//! our own that other programs skip, as XLSX writes them. What is read from there is written again
//! element by element, only with what a view may have.
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

pub(super) const SET: &str = "rustyoffice:custom-views";
/// Views of a workbook, and elements of those of a sheet.
const MAX: usize = 255;
const MAX_ELEMENTS: usize = 100_000;

pub(super) fn is_own_name(n: &str) -> bool {
    n.starts_with("Z_") && n.contains("_.wvu.")
}
/// Of the settings, by the name of the sheet.
#[derive(Default)]
pub(super) struct Kept {
    workbook: String,
    sheets: HashMap<String, (String, String)>,
}

/// An element and what is inside, without prefixes. Relations are of another package.
fn write(n: &Node, left: &mut usize, o: &mut String) {
    if *left == 0 || n.is("extLst") || n.is("AlternateContent") {
        return;
    }
    *left -= 1;
    let _ = write!(o, "<{}", n.name);
    for (k, v) in n.attributes().filter(|a| !a.0.contains(':') && a.0 != "xmlns") {
        let _ = write!(o, " {k}=\"{}\"", escape(v));
    }
    let _ = write!(o, ">{}", escape(&n.text));
    n.children.iter().for_each(|c| write(c, left, o));
    let _ = write!(o, "</{}>", n.name);
}
fn list(n: Option<&Node>, name: &str, item: &str, fits: impl Fn(&Node) -> bool) -> String {
    let (mut o, mut left) = (String::new(), MAX_ELEMENTS);
    n.iter().flat_map(|n| n.all_items(item)).filter(|x| fits(x)).take(MAX).for_each(|x| write(x, &mut left, &mut o));
    if o.is_empty() || name.is_empty() { o } else { format!("<{name}>{o}</{name}>") }
}

// ---------- Writing ----------

#[derive(Default)]
pub(super) struct Written {
    workbook: String,
    names: HashMap<usize, String>,
    sheets: String,
}
impl Written {
    /// `ids` are the numbers of the sheets, that here go by their place.
    pub fn workbook(&mut self, w: &Node) {
        let ids: Vec<&str> = w.child("sheets").iter().flat_map(|s| s.all_items("sheet")).map(|s| s.attr("sheetId").unwrap_or("")).collect();
        let Some(v) = w.child("customWorkbookViews") else { return };
        let mut v = v.clone();
        for x in &mut v.children {
            let i = x.attr("activeSheetId").and_then(|k| ids.iter().position(|i| *i == k)).unwrap_or(0);
            x.set_attr("activeSheetId", &(i + 1).to_string());
        }
        self.workbook = list(Some(&v), "customWorkbookViews", "customWorkbookView", |_| true);
    }
    pub fn name(&mut self, sheet: usize, name: &str, formula: &str) {
        let _ = write!(self.names.entry(sheet).or_default(), "<definedName name=\"{}\">{}</definedName>", escape(name), escape(formula));
    }
    /// Those of a sheet. Whether something had to be left out: a filter by colour points to a
    /// format of the workbook, and those are others here.
    pub fn sheet(&mut self, i: usize, name: &str, w: &Node) -> bool {
        let Some(v) = w.child("customSheetViews").filter(|_| !self.workbook.is_empty()) else { return false };
        let mut v = v.clone();
        let mut lost = false;
        for f in v.children.iter_mut().flat_map(|x| x.children.iter_mut()).filter(|f| f.is("autoFilter")) {
            f.children.retain(|c| {
                let keep = c.child("colorFilter").is_none();
                lost |= !keep;
                keep
            });
        }
        let v = list(Some(&v), "customSheetViews", "customSheetView", |_| true);
        if !v.is_empty() {
            let _ = write!(self.sheets, "<config:config-item-map-entry config:name=\"{}\">{}{}</config:config-item-map-entry>", escape(name), item("Views", &v), item("Names", &self.names.remove(&i).unwrap_or_default()));
        }
        lost
    }
    /// The set of the settings, or nothing.
    pub fn settings(&self) -> String {
        if self.workbook.is_empty() {
            return String::new();
        }
        format!("<config:config-item-set config:name=\"{SET}\">{}<config:config-item-map-named config:name=\"Sheets\">{}</config:config-item-map-named></config:config-item-set>", item("Workbook", &self.workbook), self.sheets)
    }
}
fn item(name: &str, xml: &str) -> String {
    format!("<config:config-item config:name=\"{name}\" config:type=\"string\">{}</config:config-item>", escape(xml))
}

// ---------- Reading ----------

fn value(n: &Node, name: &str) -> Option<Node> {
    let t = &n.all_items("config-item").find(|i| i.attr("name") == Some(name))?.text;
    Node::read(format!("<x>{t}</x>").as_bytes()).ok()
}
impl Kept {
    pub fn read(settings: &Node) -> Kept {
        let Some(s) = settings.all_items("config-item-set").find(|s| s.attr("name") == Some(SET)) else { return Kept::default() };
        let w = value(s, "Workbook");
        let mut k = Kept { workbook: list(w.as_ref().and_then(|w| w.child("customWorkbookViews")), "customWorkbookViews", "customWorkbookView", |_| true), sheets: HashMap::new() };
        let sheets = s.all_items("config-item-map-named").find(|m| m.attr("name") == Some("Sheets"));
        for e in sheets.iter().flat_map(|m| m.all_items("config-item-map-entry")) {
            let (Some(name), Some(v)) = (e.attr("name"), value(e, "Views")) else { continue };
            let v = list(v.child("customSheetViews"), "customSheetViews", "customSheetView", |_| true);
            let own = |x: &Node| x.attr("name").is_some_and(is_own_name) && x.children.is_empty();
            // Several for each view.
            let mut names = String::new();
            for x in value(e, "Names").iter().flat_map(|n| n.all_items("definedName")).filter(|x| own(x)).take(4 * MAX) {
                let _ = write!(names, "<definedName name=\"{}\" localSheetId=\"#\" hidden=\"1\">{}</definedName>", escape(x.attr("name").unwrap_or("")), escape(x.text.trim()));
            }
            k.sheets.insert(name.into(), (v, names));
        }
        k
    }
    /// For the workbook, once its sheets have been written.
    pub fn workbook(&mut self) -> String {
        std::mem::take(&mut self.workbook)
    }
    /// The views of a sheet, and its names.
    pub fn sheet(&mut self, i: usize, name: &str) -> (String, String) {
        if self.workbook.is_empty() {
            return Default::default();
        }
        let (v, names) = self.sheets.remove(name).unwrap_or_default();
        (v, names.replace("localSheetId=\"#\"", &format!("localSheetId=\"{i}\"")))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::workbook;
    use super::super::{from_xlsx, to_xlsx};
    use super::*;
    use spreadsheet::edit::Editor;
    use spreadsheet::filter::Criterion;
    use spreadsheet::views::Look;
    use spreadsheet::Range;

    fn look() -> Look {
        Look { zoom: 1.5, paged: true, origin: (2, 0), panes: Default::default(), selected: Range::single(4, 1) }
    }
    fn hidden(l: &spreadsheet::Workbook) -> (Vec<u32>, Vec<u32>) {
        ((0..12).filter(|f| l.sheets[1].height.size(*f) == 0.).collect(), (0..12).filter(|c| l.sheets[1].width.size(*c) == 0.).collect())
    }
    #[test]
    fn views_through_ods() {
        let b = spreadsheet::blank::template("Hoja <1> & 'más'").write().unwrap();
        let mut l = workbook(&b);
        let mut e = Editor::new(b, false).unwrap();
        // The numbers of the sheets are not their places.
        let i = e.add_sheet(&mut l, 0).unwrap();
        e.move_sheet(&mut l, i, 0).unwrap();
        e.write(&mut l, 1, (0..8).map(|f| (f, 0, ["Mes", "ene", "feb"][if f == 0 { 0 } else { 1 + f as usize % 2 }].to_string())).collect()).unwrap();
        e.save_view(&mut l, "Todo", true, 0, &[look(); 2]).unwrap();
        e.filter_by(&mut l, 1, 0, Some(Criterion::Values(["ene".to_string()].into())), Some(Range { f0: 0, c0: 0, f1: 7, c1: 0 })).unwrap();
        e.show_rows(&mut l, 1, true, &[(9, 10)], false).unwrap();
        e.show_rows(&mut l, 1, false, &[(3, 5)], false).unwrap();
        let seen = hidden(&l);
        e.save_view(&mut l, "Enero & <co>", true, 1, &[look(); 2]).unwrap();
        e.show_view(&mut l, 0).unwrap();
        assert_eq!(hidden(&l), (vec![], vec![]));

        let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
        let text = |n: &str| String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part(n).unwrap()).unwrap();
        assert!(!text("content.xml").contains("wvu"));
        // And twice, as when it is saved again.
        let o = from_xlsx(&to_xlsx(&o.bytes).unwrap().bytes).unwrap();
        let x = to_xlsx(&o.bytes).unwrap().bytes;
        let mut l = workbook(&x);
        let mut e = Editor::new(x, false).unwrap();
        assert_eq!(e.custom_views().iter().map(|v| v.name.clone()).collect::<Vec<_>>(), ["Todo", "Enero & <co>"]);
        let s = e.show_view(&mut l, 1).unwrap();
        assert_eq!((s.active, s.looks), (Some(1), vec![Some(look()); 2]));
        assert_eq!(hidden(&l), seen);
        assert!(l.sheets[1].filter.as_ref().is_some_and(|g| g.active()));
    }
    /// «Only the table is seen», with nothing of a million rows in the file.
    #[test]
    fn hidden_down_to_the_end() {
        let b = spreadsheet::blank::template("H").write().unwrap();
        let mut l = workbook(&b);
        let mut e = Editor::new(b, false).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "a".into()), (9, 2, "3".into())]).unwrap();
        e.save_view(&mut l, "B", true, 0, &[look()]).unwrap();
        e.show_rows(&mut l, 0, true, &[(12, spreadsheet::MAX_ROWS - 1)], false).unwrap();
        e.show_rows(&mut l, 0, false, &[(4, spreadsheet::MAX_COLS - 1)], false).unwrap();
        e.save_view(&mut l, "A", true, 0, &[look()]).unwrap();
        for k in [0, 1, 0, 1] {
            let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
            assert!(o.bytes.len() < 60_000, "{}", o.bytes.len());
            let x = to_xlsx(&o.bytes).unwrap().bytes;
            (l, e) = (workbook(&x), Editor::new(x, false).unwrap());
            let seen = |l: &spreadsheet::Workbook| [11, 12, 5000, 900_000, spreadsheet::MAX_ROWS - 1].map(|f| l.sheets[0].height.size(f) > 0.).into_iter().chain([3, 4, 1000, spreadsheet::MAX_COLS - 1].map(|c| l.sheets[0].width.size(c) > 0.)).collect::<Vec<_>>();
            let only = [true, false, false, false, false, true, false, false, false];
            // As it was saved, and with the other one.
            assert_eq!(seen(&l), if k == 0 { only } else { [true; 9] }, "{k}");
            e.show_view(&mut l, k).unwrap();
            assert_eq!(seen(&l), if k == 1 { only } else { [true; 9] }, "{k}");
        }
    }
    #[test]
    fn nothing_strange_is_taken() {
        let read = |t: &str| {
            let n = Node::read(format!("<s><config-item-set name=\"{SET}\">{t}</config-item-set></s>").as_bytes()).unwrap();
            Kept::read(&n)
        };
        assert!(read("<config-item name=\"Workbook\">&lt;no</config-item>").workbook().is_empty());
        let mut k = read(concat!(
            "<config-item name=\"Workbook\">&lt;customWorkbookViews&gt;&lt;p:customWorkbookView xmlns:p=\"u\" p:id=\"rId1\" name=\"A\"/&gt;&lt;other/&gt;&lt;/customWorkbookViews&gt;</config-item>",
            "<config-item-map-named name=\"Sheets\"><config-item-map-entry name=\"H\"><config-item name=\"Views\">&lt;sheetData/&gt;</config-item>",
            "<config-item name=\"Names\">&lt;definedName name=\"Z_1_.wvu.Rows\"&gt;H!$1:$2&lt;/definedName&gt;&lt;definedName name=\"Auto_Open\"&gt;1&lt;/definedName&gt;</config-item></config-item-map-entry></config-item-map-named>"
        ));
        assert_eq!(k.sheet(3, "H"), (String::new(), "<definedName name=\"Z_1_.wvu.Rows\" localSheetId=\"3\" hidden=\"1\">H!$1:$2</definedName>".into()));
        assert_eq!(k.workbook(), "<customWorkbookViews><customWorkbookView name=\"A\"></customWorkbookView></customWorkbookViews>");
    }
}
