//! The styles of tables and pivot tables that somebody made in Excel (`tableStyles`): each part
//! points to one of the differential formats of the file.
use crate::pivot_styles::{Parts, PARTS};
use crate::styles::Styles;
use crate::table_styles::{Element, Style};
use ooxml::xml::Node;

/// More than these are not read.
const MAX_STYLES: usize = 2000;

#[derive(Clone, Debug)]
pub struct OwnStyle {
    name: String,
    /// It is among those to choose for pivot tables.
    pub(crate) for_pivots: bool,
    pub(crate) table: Style,
    pub(crate) pivot: Parts,
}

/// The parts of a pivot table with the letter each has in `PARTS`. The others are only of tables.
const OF_PIVOT: [(&str, char); 26] = [
    ("pageFieldLabels", 'P'),
    ("pageFieldValues", 'Q'),
    ("wholeTable", 'W'),
    ("firstColumnStripe", 'c'),
    ("secondColumnStripe", 'C'),
    ("firstRowStripe", 'r'),
    ("secondRowStripe", 'R'),
    ("firstColumn", 'F'),
    ("headerRow", 'H'),
    ("firstHeaderCell", 'E'),
    ("firstSubtotalColumn", 'x'),
    ("secondSubtotalColumn", 'y'),
    ("thirdSubtotalColumn", 'z'),
    ("blankRow", 'b'),
    ("firstSubtotalRow", 's'),
    ("secondSubtotalRow", 'S'),
    ("thirdSubtotalRow", 'u'),
    ("firstColumnSubheading", 'i'),
    ("secondColumnSubheading", 'j'),
    ("thirdColumnSubheading", 'k'),
    ("firstRowSubheading", '1'),
    ("secondRowSubheading", '2'),
    ("thirdRowSubheading", '3'),
    ("lastColumn", 'L'),
    ("totalRow", 'T'),
    // Nothing of a pivot table has it.
    ("lastHeaderCell", ' '),
];

pub(crate) fn read(e: &Styles, n: &Node) -> Vec<OwnStyle> {
    let formats: Vec<&Node> = n.child("dxfs").map(|x| x.children.iter().collect()).unwrap_or_default();
    let element = |d: &Node| {
        let x = e.read_dxf(d);
        let lines = x.border.map_or([None; 6], |b| {
            let [h, v] = d.child("border").map_or([None; 2], |n| ["horizontal", "vertical"].map(|k| e.read_side(n, k)));
            [b.left, b.right, b.up, b.bottom, h, v]
        });
        Element { fill: x.fill, color: x.color, bold: x.bold == Some(true), lines }
    };
    n.child("tableStyles")
        .into_iter()
        .flat_map(|x| x.all_items("tableStyle"))
        .take(MAX_STYLES)
        .filter_map(|s| {
            let mut o = OwnStyle { name: s.attr("name")?.into(), for_pivots: !matches!(s.attr("pivot"), Some("0" | "false")), table: Style::default(), pivot: Parts::default() };
            for x in s.all_items("tableStyleElement").take(64) {
                let Some(kind) = x.attr("type") else { continue };
                let size = x.num::<u32>("size").unwrap_or(1).clamp(1, 9);
                let look = x.num::<usize>("dxfId").and_then(|i| formats.get(i)).map(|d| element(d)).unwrap_or_default();
                if let Some(i) = OF_PIVOT.iter().find(|k| k.0 == kind).and_then(|k| PARTS.find(k.1)) {
                    o.pivot.looks[i] = look;
                }
                let t = &mut o.table;
                let stripe = match kind {
                    "wholeTable" => (&mut t.whole, None),
                    "firstColumnStripe" => (&mut t.column_stripe, Some(0)),
                    "secondColumnStripe" => (&mut t.second_column_stripe, Some(1)),
                    "firstRowStripe" => (&mut t.row_stripe, Some(2)),
                    "secondRowStripe" => (&mut t.second_row_stripe, Some(3)),
                    "firstColumn" => (&mut t.first_column, None),
                    "lastColumn" => (&mut t.last_column, None),
                    "headerRow" => (&mut t.header, None),
                    "totalRow" => (&mut t.totals, None),
                    "firstHeaderCell" => (&mut t.corners[0], None),
                    "lastHeaderCell" => (&mut t.corners[1], None),
                    "firstTotalCell" => (&mut t.corners[2], None),
                    "lastTotalCell" => (&mut t.corners[3], None),
                    _ => continue,
                };
                *stripe.0 = look;
                if let Some(k) = stripe.1 {
                    t.sizes[k] = size;
                    o.pivot.sizes[k] = size;
                }
            }
            Some(o)
        })
        .collect()
}

impl OwnStyle {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}
impl Styles {
    /// A style of tables made by somebody, by its name.
    pub(crate) fn own_style(&self, name: &str) -> Option<&OwnStyle> {
        self.own_styles.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

/// Which of the two stripes a line is of, and where the stripe begins and ends.
pub(crate) fn stripe(k: u32, sizes: [u32; 2]) -> (usize, u32, u32) {
    let [a, b] = sizes.map(|s| s.max(1));
    let begin = k - k % (a + b);
    if k - begin < a { (0, begin, begin + a - 1) } else { (1, begin + a, begin + a + b - 1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::pivot::{Data, Definition, Function};
    use crate::{Range, Target, Workbook};

    const FORMATS: &str = "<dxfs count=\"5\">\
        <dxf><border><left style=\"thin\"><color rgb=\"FF111111\"/></left><horizontal style=\"thin\"><color rgb=\"FF222222\"/></horizontal></border></dxf>\
        <dxf><font><b/><color rgb=\"FFFFFFFF\"/></font><fill><patternFill><bgColor rgb=\"FF800000\"/></patternFill></fill></dxf>\
        <dxf><fill><patternFill><bgColor rgb=\"FFFFEEDD\"/></patternFill></fill></dxf>\
        <dxf><fill><patternFill><bgColor rgb=\"FF00AA00\"/></patternFill></fill></dxf>\
        <dxf><fill><patternFill><bgColor rgb=\"FF0000AA\"/></patternFill></fill></dxf></dxfs>\
        <tableStyles count=\"1\"><tableStyle name=\"Mine\" count=\"7\"><tableStyleElement type=\"wholeTable\" dxfId=\"0\"/><tableStyleElement type=\"headerRow\" dxfId=\"1\"/>\
        <tableStyleElement type=\"firstRowStripe\" size=\"2\" dxfId=\"2\"/><tableStyleElement type=\"totalRow\" dxfId=\"3\"/><tableStyleElement type=\"lastColumn\" dxfId=\"4\"/>\
        <tableStyleElement type=\"secondRowStripe\" dxfId=\"99\"/><tableStyleElement type=\"other\" dxfId=\"1\"/></tableStyle></tableStyles>";

    /// A workbook with a table at A1:C5 and a pivot table from E3 on, both with a style of its own.
    fn made() -> Vec<u8> {
        let b = crate::blank::template("Data").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let rows = ["Region;Fruit;Sales", "North;Pears;10", "South;Pears;20", "North;Kiwis;5", "East;Kiwis;7"];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:C5").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1], vec![Data::new(2, Function::Sum)]);
        e.create_pivot(&mut l, &d, Target::Cell(0, 2, 4)).unwrap();
        e.create_table(&mut l, 0, Range::read("A1:C5").unwrap(), true, Some(crate::table_styles::DEFAULT)).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.starts_with("xl/tables/") || n.starts_with("xl/pivottables/pivottable")).map(String::from).collect();
        assert_eq!(names.len(), 2);
        for n in names {
            let x = String::from_utf8(q.part(&n).unwrap().to_vec()).unwrap();
            q.set(&n, x.replace("TableStyleMedium2", "Mine").replace("PivotStyleLight16", "mine").replace("showRowStripes=\"0\"", "showRowStripes=\"1\"").into_bytes());
        }
        let mut t = ooxml::tree::Tree::read(&q.part("xl/styles.xml").unwrap()).unwrap();
        t.root.remove("dxfs");
        t.root.remove("tableStyles");
        let x = String::from_utf8(t.write()).unwrap();
        q.set("xl/styles.xml", x.replacen("</styleSheet>", &format!("{FORMATS}</styleSheet>"), 1).into_bytes());
        q.write().unwrap()
    }
    fn read_back(b: &[u8]) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
    }

    #[test]
    fn painted_as_they_say() {
        let l = read_back(&made());
        let h = &l.sheets[0];
        let fill = |f: u32, c: u32| h.styled(&l.styles, f, c).and_then(|x| x.fill);
        // The table: header, and stripes of two rows and of one.
        assert_eq!((0..5).map(|f| fill(f, 1)).collect::<Vec<_>>(), [Some(0x800000), Some(0xFFEEDD), Some(0xFFEEDD), None, Some(0xFFEEDD)]);
        let head = h.styled(&l.styles, 0, 0).unwrap();
        assert!(head.bold && head.color == Some(0xFFFFFF));
        let a = h.styled(&l.styles, 2, 0).unwrap().borders;
        assert_eq!((a[0].map(|x| x.1), a[1], a[2].map(|x| x.1)), (Some(0x111111), None, Some(0x222222)));
        // The pivot table: two rows of headers, three regions and the totals.
        let r = h.pivots[0];
        assert_eq!((r.f0..=r.f1).map(|f| fill(f, r.c0 + 1)).collect::<Vec<_>>(), [Some(0x800000), Some(0x800000), Some(0xFFEEDD), Some(0xFFEEDD), None, Some(0x00AA00)], "{r:?}");
        assert_eq!((fill(r.f0 + 2, r.c1), fill(r.f1, r.c1)), (Some(0x0000AA), Some(0x00AA00)));
    }

    /// In an ODS, that has no place for the style, the look stays in the cells.
    #[test]
    fn their_look_goes_to_an_ods() {
        let b = crate::tables_ods::for_ods(&made()).unwrap().unwrap();
        let l = read_back(&b);
        let h = &l.sheets[0];
        let r = h.pivots[0];
        for (f, c) in [(0, 1), (r.f0, r.c0)] {
            assert_eq!(l.styles.style(h.style(f, c)).fill, Some(0x800000), "{f} {c}");
        }
    }

    #[test]
    fn stripes_of_several_lines() {
        assert_eq!((0..7).map(|k| stripe(k, [2, 1])).collect::<Vec<_>>(), [(0, 0, 1), (0, 0, 1), (1, 2, 2), (0, 3, 4), (0, 3, 4), (1, 5, 5), (0, 6, 7)]);
        assert_eq!((stripe(4, [0, 0]).0, stripe(5, [0, 0]).0), (0, 1));
    }
}
