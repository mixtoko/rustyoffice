//! The style of a pivot table: choosing it, what it shows of it, and making one from a colour.
use crate::edit::{Editor, R};
use crate::pivot::{Form, Shape};
use crate::pivot_styles::{sample_look, Parts, PARTS};
use crate::slicer_styles::{letters_on, lighten};
use crate::styles::{Side, Stroke};
use crate::table_styles::{Element, Look};
use crate::{Range, Workbook};
use ooxml::theme::Color;
use ooxml::parts::edit;
use ooxml::tree::{insert, Tree};
use ooxml::xml::Node;

/// What a new table gets, like in Excel.
pub const DEFAULT: &str = "PivotStyleLight16";
/// The built-in ones: the family and how many it has.
pub const FAMILIES: [(&str, usize); 3] = [("Light", 28), ("Medium", 28), ("Dark", 28)];

#[derive(Clone, Debug, PartialEq)]
pub struct PivotStyle {
    pub name: Option<String>,
    pub row_headers: bool,
    pub col_headers: bool,
    pub row_stripes: bool,
    pub col_stripes: bool,
    /// To write it with a new style in that colour, named with this text and a number. What is read
    /// never has it.
    pub paint: Option<(String, Color)>,
}
impl Default for PivotStyle {
    fn default() -> PivotStyle {
        PivotStyle { name: Some(DEFAULT.into()), row_headers: true, col_headers: true, row_stripes: false, col_stripes: false, paint: None }
    }
}
const SHOWN: [&str; 4] = ["showRowHeaders", "showColHeaders", "showRowStripes", "showColStripes"];
impl PivotStyle {
    fn shown(&self) -> [bool; 4] {
        [self.row_headers, self.col_headers, self.row_stripes, self.col_stripes]
    }
    pub(crate) fn read(t: &Node) -> PivotStyle {
        let i = t.child("pivotTableStyleInfo");
        let [row_headers, col_headers, row_stripes, col_stripes] = SHOWN.map(|k| i.is_some_and(|i| matches!(i.attr(k), Some("1" | "true"))));
        PivotStyle { name: i.and_then(|i| i.attr("name")).map(String::from), row_headers, col_headers, row_stripes, col_stripes, paint: None }
    }
}
/// Leaves the style in a table, if it is not the one it has.
pub(crate) fn put(a: &mut Tree, s: &PivotStyle) {
    if PivotStyle::read(&a.root.to_node()) == *s {
        return;
    }
    if a.root.child("pivotTableStyleInfo").is_none() {
        let pre = Some(a.root.prefix()).filter(|p| !p.is_empty()).map_or(String::new(), |p| format!("{p}:"));
        let e = a.from_text(&format!("<{pre}pivotTableStyleInfo showLastColumn=\"1\"/>"));
        insert(&mut a.root, e, crate::pivot_edit::ORDER);
    }
    let Some(e) = a.root.child_mut("pivotTableStyleInfo") else { return };
    match &s.name {
        Some(n) => e.set_attr("name", n),
        None => {
            e.remove_attr("name");
        }
    }
    for (k, on) in SHOWN.iter().zip(s.shown()) {
        e.set_attr(k, if on { "1" } else { "0" });
    }
}

/// How a style made from a colour paints each part.
fn painted(c: Color) -> [(&'static str, char, Element); 8] {
    let line = |s: Stroke, c: Color| -> Side { Some((s, c)) };
    let (soft, light, band) = (lighten(c, 0.4), lighten(c, 0.7), lighten(c, 0.88));
    let dark = Some(0x202020);
    let part = |fill, color, bold, lines| Element { fill, color, bold, lines };
    let edge = line(Stroke::Thin, soft);
    let strong = part(Some(c), Some(letters_on(c)), true, [None; 6]);
    [
        ("wholeTable", 'W', part(None, dark, false, [edge, edge, edge, edge, None, None])),
        ("headerRow", 'H', strong),
        ("totalRow", 'T', strong),
        ("firstRowStripe", 'r', part(Some(band), None, false, [None; 6])),
        ("firstColumnStripe", 'c', part(Some(band), None, false, [None; 6])),
        ("firstSubtotalRow", 's', part(Some(light), dark, true, [None; 6])),
        ("firstRowSubheading", '1', part(Some(light), dark, true, [None; 6])),
        ("secondRowSubheading", '2', part(None, dark, true, [None, None, None, line(Stroke::Thin, light), None, None])),
    ]
}
fn parts_of(c: Color) -> Parts {
    let mut p = Parts::default();
    for (_, letter, e) in painted(c) {
        if let Some(i) = PARTS.find(letter) {
            p.looks[i] = e;
        }
    }
    p
}

impl Editor {
    /// Makes the style that `s` asks for, and says which one the table ends up with.
    pub(crate) fn pivot_style_made(&mut self, l: &mut Workbook, s: &PivotStyle) -> R<PivotStyle> {
        let Some((base, color)) = &s.paint else { return Ok(s.clone()) };
        let color = &ooxml::theme::picked::plain(*color);
        let used = |n: &str| l.styles.own_styles.iter().any(|s| s.name().eq_ignore_ascii_case(n)) || l.styles.slicer_styles.iter().any(|s| s.name.eq_ignore_ascii_case(n));
        let name = (1..).map(|n| format!("{base} {n}")).find(|n| !used(n)).unwrap_or_default();
        self.with_dxfs(l, |t| {
            let p = Some(t.tree.root.prefix()).filter(|p| !p.is_empty()).map_or(String::new(), |p| format!("{p}:"));
            let mut o = String::new();
            for (kind, _, e) in painted(*color) {
                let mut x = format!("<{p}dxf>");
                if e.bold || e.color.is_some() {
                    let bold = if e.bold { format!("<{p}b/>") } else { String::new() };
                    let color = e.color.map(|c| format!("<{p}color rgb=\"FF{c:06X}\"/>")).unwrap_or_default();
                    x += &format!("<{p}font>{bold}{color}</{p}font>");
                }
                if let Some(c) = e.fill {
                    x += &format!("<{p}fill><{p}patternFill patternType=\"solid\"><{p}fgColor rgb=\"FF{c:06X}\"/><{p}bgColor rgb=\"FF{c:06X}\"/></{p}patternFill></{p}fill>");
                }
                if e.lines.iter().any(|l| l.is_some()) {
                    let sides = ["left", "right", "top", "bottom"].iter().zip(e.lines).filter_map(|(s, l)| Some(format!("<{p}{s} style=\"thin\"><{p}color rgb=\"FF{:06X}\"/></{p}{s}>", l?.1)));
                    x += &format!("<{p}border>{}</{p}border>", sides.collect::<String>());
                }
                let x = t.tree.from_text(&(x + &format!("</{p}dxf>")));
                o += &format!("<{p}tableStyleElement type=\"{kind}\" dxfId=\"{}\"/>", t.add_dxf(x)?);
            }
            t.add_table_style(&format!("<{p}tableStyle name=\"{}\" table=\"0\" count=\"{}\">{o}</{p}tableStyle>", crate::clip_table::escape(&name), painted(*color).len()));
            t.forget_said();
            t.is_modified = true;
            Ok(0)
        })?;
        Ok(PivotStyle { name: Some(name), paint: None, ..s.clone() })
    }
    /// The style of a table, also of one that cannot be computed here.
    pub fn pivot_style(&mut self, l: &Workbook, sheet: usize, k: usize) -> R<PivotStyle> {
        let part = l.sheets.get(sheet).and_then(|h| h.pivot_parts.get(k)).ok_or("No existe esa tabla dinámica")?;
        Ok(PivotStyle::read(&self.package.xml(part).map_err(|e| e.to_string())?))
    }
    /// Changes the style of a table and nothing else: its data stays as it was.
    pub fn style_pivot(&mut self, l: &mut Workbook, sheet: usize, k: usize, s: &PivotStyle) -> R<()> {
        let h = l.sheets.get(sheet).ok_or("No existe esa hoja")?;
        crate::protection::allowed(h, crate::protection::Permission::PivotTables)?;
        let (part, at) = h.pivot_parts.get(k).cloned().zip(h.pivots.get(k).copied()).ok_or("No existe esa tabla dinámica")?;
        self.whole(l, (sheet, at), |e, l| {
            let s = e.pivot_style_made(l, s)?;
            edit(&mut e.package, &part, |a| {
                put(a, &s);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
            e.look_again(l, sheet, k);
            Ok(())
        })
    }
}
impl Workbook {
    /// The styles for pivot tables that the workbook brings.
    pub fn own_pivot_styles(&self) -> Vec<String> {
        self.styles.own_styles.iter().filter(|s| s.for_pivots).map(|s| s.name().to_string()).collect()
    }
    /// The cells of a small table with that style and form, to choose them by.
    pub fn pivot_sample(&self, s: &PivotStyle, f: Form) -> Vec<Vec<Look>> {
        let parts = s.paint.as_ref().map(|p| parts_of(p.1));
        // The label of an item, its rows, its subtotal, an empty row, and the grand total.
        let mut rows = String::new();
        for _ in 0..2 {
            rows += if f.shape == Shape::Tabular { "" } else { "g" };
            rows += "pp";
            rows += if f.subtotal && !(f.top && f.shape != Shape::Tabular) { "s" } else { "" };
            rows += if f.blank { "b" } else { "" };
        }
        rows.push('t');
        let r = Range { f0: 0, c0: 0, f1: rows.len() as u32, c1: 4 };
        let Some(x) = sample_look(s, parts, r, &rows, &self.styles) else { return vec![vec![Look::default(); 5]; rows.len() + 1] };
        (0..=r.f1).map(|f| (0..=r.c1).map(|c| x.at(f, c).unwrap_or_default()).collect()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::{Data, Definition, Function};
    use crate::Target;

    fn read(b: Vec<u8>) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
    }
    #[test]
    fn chosen_made_and_undone() {
        let b = crate::blank::template("Data").write().unwrap();
        let (mut l, mut e) = (read(b.clone()), Editor::new(b, false).unwrap());
        let rows = ["Region;Fruit;Sales", "North;Pears;10", "South;Pears;20", "North;Kiwis;5"];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:C4").unwrap());
        (d.rows, d.values) = (vec![0, 1], vec![Data::new(2, Function::Sum)]);
        e.create_pivot(&mut l, &d, Target::Cell(0, 0, 4)).unwrap();
        let fill = |l: &Workbook, f: u32| l.sheets[0].styled(&l.styles, f, 4).and_then(|x| x.fill);
        assert_eq!(e.read_pivot(&l, 0, 0).unwrap().style, PivotStyle::default());
        let was = (fill(&l, 0), fill(&l, 1));
        // Only the style: what changed in the source is not looked at.
        e.write(&mut l, 0, vec![(1, 2, "1000".into())]).unwrap();
        let cells = |l: &Workbook| (0..9).map(|f| l.visible(&l.sheets[0], f, 6)).collect::<Vec<_>>();
        let before = cells(&l);
        let mine = PivotStyle { row_stripes: true, paint: Some(("Mine".into(), 0x800000)), ..PivotStyle::default() };
        e.style_pivot(&mut l, 0, 0, &mine).unwrap();
        assert_eq!((fill(&l, 0), cells(&l)), (Some(0x800000), before));
        assert_eq!((l.own_pivot_styles(), e.pivot_style(&l, 0, 0).unwrap()), (vec!["Mine 1".to_string()], PivotStyle { name: Some("Mine 1".into()), paint: None, ..mine.clone() }));
        let l2 = read(e.bytes(&l).unwrap());
        assert!((0..9).all(|f| fill(&l2, f) == fill(&l, f)));
        // The sample is as the table will be.
        let s = l.pivot_sample(&mine, d.form);
        assert_eq!((s.len(), s[0][0].fill, s[0][0].color), (8, Some(0x800000), Some(0xFFFFFF)));
        assert_eq!(l.pivot_sample(&e.pivot_style(&l, 0, 0).unwrap(), d.form), s);
        e.undo(&mut l, false).unwrap();
        assert_eq!(((fill(&l, 0), fill(&l, 1)), l.own_pivot_styles().len()), (was, 0));
        e.undo(&mut l, true).unwrap();
        assert_eq!(fill(&l, 0), Some(0x800000));
        // With other changes, and one of the built-in ones.
        d.style = PivotStyle { name: Some("PivotStyleDark2".into()), ..PivotStyle::default() };
        d.form.shape = Shape::Compact;
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!(e.read_pivot(&l, 0, 0).unwrap(), d);
        assert!(fill(&l, 0).is_some_and(|c| c != 0x800000));
        // Another one of its own does not take the name.
        d.style.paint = Some(("mine".into(), 0x00FF00));
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!((fill(&l, 0), l.own_pivot_styles().len()), (Some(0x00FF00), 2));
        d.style = PivotStyle { name: None, ..PivotStyle::default() };
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!((fill(&l, 0), e.read_pivot(&l, 0, 0).unwrap().style.name), (None, None));
    }
}
