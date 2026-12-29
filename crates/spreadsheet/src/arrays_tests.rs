use crate::arrays::Fill;
use crate::edit::{Axis2, Editor};
use crate::{Range, Workbook};
use ooxml::regional::{with_regional, Regional};
use ooxml::Package;

/// A workbook being edited, in the English locale.
struct T {
    l: Workbook,
    e: Editor,
}
fn a1(t: &str) -> Range {
    Range::read(t).unwrap()
}
fn open(b: Vec<u8>) -> T {
    T { l: Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), e: Editor::new(b, false).unwrap() }
}
impl T {
    fn new(v: &[(&str, &str)]) -> T {
        let mut t = open(crate::blank::template("Sheet1").write().unwrap());
        v.iter().for_each(|(p, x)| t.put(p, x));
        t
    }
    fn try_put(&mut self, p: &str, x: &str) -> Result<(), String> {
        let r = a1(p);
        self.e.write(&mut self.l, 0, vec![(r.f0, r.c0, x.into())])
    }
    fn put(&mut self, p: &str, x: &str) {
        self.try_put(p, x).unwrap_or_else(|e| panic!("{p} {x}: {e}"));
    }
    /// What is seen in a range: rows with `/`, columns with `|`.
    fn see(&self, r: &str) -> String {
        let r = a1(r);
        let row = |f: u32| (r.c0..=r.c1).map(|c| self.l.visible(&self.l.sheets[0], f, c)).collect::<Vec<_>>().join("|");
        (r.f0..=r.f1).map(row).collect::<Vec<_>>().join("/")
    }
    fn array(&self, p: &str) -> Option<(String, Fill)> {
        let r = a1(p);
        self.l.sheets[0].array(r.f0, r.c0).map(|a| (a.range.a1(), a.fill))
    }
    fn shown(&self, p: &str) -> String {
        let r = a1(p);
        self.l.edit_text(&self.l.sheets[0], r.f0, r.c0)
    }
    fn undo(&mut self) {
        self.e.undo(&mut self.l, false).unwrap();
    }
    fn redo(&mut self) {
        self.e.undo(&mut self.l, true).unwrap();
    }
    fn saved(&mut self) -> T {
        open(self.e.bytes(&self.l).unwrap())
    }
    fn xml(&mut self, part: &str) -> String {
        let b = self.e.bytes(&self.l).unwrap();
        String::from_utf8(Package::from_bytes(b).unwrap().part(part).unwrap().to_vec()).unwrap()
    }
}
fn en(f: impl FnOnce()) {
    with_regional(Regional::EnUs, f)
}
const FIVE: [(&str, &str); 5] = [("A1", "3"), ("A2", "1"), ("A3", "2"), ("A4", "1"), ("A5", "5")];

#[test]
fn formulas_spill() {
    en(|| {
        let all: &[(&str, &str, &str)] = &[
            ("SORT(A1:A5)", "C1:C6", "1/1/2/3/5/"),
            ("UNIQUE(A1:A5)", "C1:C5", "3/1/2/5/"),
            ("FILTER(A1:A5,A1:A5>1)", "C1:C4", "3/2/5/"),
            ("SEQUENCE(2,3)", "C1:F3", "1|2|3|/4|5|6|/|||"),
            ("A1:A5*2", "C1:C6", "6/2/4/2/10/"),
            ("TRANSPOSE(A1:A5)", "C1:H1", "3|1|2|1|5|"),
            ("A1:A3", "C1:C4", "3/1/2/"),
            ("{1,2;3,4}", "C1:E3", "1|2|/3|4|/||"),
            ("{1,2;3,4}+10", "C1:D2", "11|12/13|14"),
            ("MAP(A1:A3,LAMBDA(x,x*x))", "C1:C4", "9/1/4/"),
            ("BYROW(A1:A3,LAMBDA(r,SUM(r)))", "C1:C4", "3/1/2/"),
            ("LET(x,A1:A3,x+1)", "C1:C4", "4/2/3/"),
            ("IF(A1:A5>1,\"y\",\"n\")", "C1:C6", "y/n/y/n/y/"),
            ("IFERROR(1/(A1:A3-1),0)", "C1:C4", "0.5/0/1/"),
            ("IFERROR(FILTER(A1:A5,A1:A5>9),\"none\")", "C1:C2", "none/"),
            ("LEN(A1:A3)", "C1:C4", "1/1/1/"),
            ("ROW(A1:A3)", "C1:C4", "1/2/3/"),
            ("VLOOKUP(A1:A2,A1:A5,1,FALSE)", "C1:C3", "3/1/"),
            ("COUNTIF(A1:A5,A1:A3)", "C1:C4", "1/2/1/"),
            ("SUMIF(A1:A5,{1,2})", "C1:E1", "2|2|"),
            ("INDEX(A1:A5,0)", "C1:C6", "3/1/2/1/5/"),
            ("LARGE(A1:A5,{1;2})", "C1:C3", "5/3/"),
            ("CHOOSE({1,2},A1:A2,A2:A3)", "C1:D2", "3|1/1|2"),
            ("SUM(IF(A1:A5>1,1,0))", "C1:C2", "3/"),
            ("SUM(A1:A5*A1:A5)", "C1:C2", "40/"),
            ("MAX(LEN(A1:A5))", "C1:C2", "1/"),
            ("VSTACK(A1:A2,A5)", "C1:C4", "3/1/5/"),
            ("OFFSET(A1,1,0,2,1)", "C1:C3", "1/2/"),
        ];
        for (f, r, want) in all {
            let mut t = T::new(&FIVE);
            t.put("C1", &format!("={f}"));
            assert_eq!(t.see(r), *want, "{f}");
            assert_eq!(t.shown("C1"), format!("={f}"));
            // The same after saving and opening it.
            let s = t.saved();
            assert_eq!(s.see(r), *want, "{f} saved");
            assert_eq!(s.array("C1"), t.array("C1"), "{f}");
        }
    });
}
#[test]
fn what_gives_one_value_is_a_plain_formula() {
    en(|| {
        for f in ["SUM(A1:A5)", "A1*2", "VLOOKUP(1,A1:B5,1,FALSE)", "SUMPRODUCT(A1:A5*A1:A5)", "SUMPRODUCT((A1:A5>1)*1)", "INDEX(A1:B5,2,1)", "COUNTIF(A1:A5,1)", "IF(A1>1,SUM(A1:A5),0)", "LET(x,A1,x+1)", "XLOOKUP(1,A1:A5,A1:A5)", "TEXTJOIN(\",\",TRUE,A1:A5)", "INDEX(A1:A5,MATCH(2,A1:A5,0))", "SUBTOTAL(9,A1:A5)", "LARGE(A1:A5,2)", "ROW()"] {
            let mut t = T::new(&FIVE);
            t.put("C1", &format!("={f}"));
            assert_eq!(t.array("C1"), None, "{f}");
            assert!(!t.see("C1").starts_with('='), "{f}");
            assert_eq!(t.shown("C1"), format!("={f}"));
        }
    });
}
#[test]
fn it_grows_shrinks_and_is_undone_in_one_step() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.put("C1", "=FILTER(A1:A5,A1:A5>1)");
        t.put("E1", "=SUM(C1:C5)");
        t.put("E2", "=C4");
        assert_eq!(t.see("C1:C5"), "3/2/5//");
        assert_eq!(t.see("E1:E2"), "10/0");
        t.put("A2", "7");
        assert_eq!((t.see("C1:C5"), t.see("E1:E2")), ("3/7/2/5/".into(), "17/5".into()));
        t.undo();
        assert_eq!((t.see("C1:C5"), t.see("E1:E2")), ("3/2/5//".into(), "10/0".into()));
        assert_eq!(t.array("C3"), Some(("C1:C3".into(), Fill::Dynamic)));
        t.redo();
        assert_eq!((t.see("C1:C5"), t.see("E1:E2")), ("3/7/2/5/".into(), "17/5".into()));
        // The formula is deleted with everything it fills.
        t.put("C1", "");
        assert_eq!((t.see("C1:C5"), t.see("E1:E2")), ("////".into(), "0/0".into()));
        assert_eq!(t.array("C1"), None);
        t.undo();
        assert_eq!((t.see("C1:C5"), t.see("E1:E2")), ("3/7/2/5/".into(), "17/5".into()));
    });
}
#[test]
fn something_in_the_way() {
    en(|| {
        let mut t = T::new(&[("A3", "x"), ("A1", "=SEQUENCE(4)"), ("B1", "=SUM(A1:A4)")]);
        assert_eq!((t.see("A1:A4"), t.see("B1")), ("#SPILL!//x/".into(), "#SPILL!".into()));
        t.put("A3", "");
        assert_eq!((t.see("A1:A4"), t.see("B1")), ("1/2/3/4".into(), "10".into()));
        // Writing on it breaks nothing, and what was written stays.
        t.put("A2", "9");
        assert_eq!(t.see("A1:A4"), "#SPILL!/9//");
        t.undo();
        assert_eq!((t.see("A1:A4"), t.see("B1")), ("1/2/3/4".into(), "10".into()));
        // Emptying a cell it fills does nothing.
        t.e.delete(&mut t.l, 0, a1("A2:A3")).unwrap();
        assert_eq!(t.see("A1:A4"), "1/2/3/4");
        // Two that want the same cells.
        t.put("A1", "=SEQUENCE(2)");
        t.put("A4", "=SEQUENCE(1,2)");
        t.put("B2", "=SEQUENCE(4)");
        assert_eq!(t.see("A1:B5"), "1|4/2|#SPILL!/|/1|2/|");
        t.put("A4", "");
        assert_eq!(t.see("A1:B5"), "1|3/2|1/|2/|3/|4");
        // Beyond the end of the sheet.
        t.put("D1048576", "=SEQUENCE(2)");
        assert_eq!(t.see("D1048576"), "#SPILL!");
    });
}
#[test]
fn chains_and_the_hash() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.put("G1", "5");
        t.put("C1", "=SEQUENCE(G1)");
        t.put("D1", "=C1#*10");
        t.put("E1", "=SUM(D1#)");
        t.put("F1", "=SORT(D1#,1,-1)");
        assert_eq!((t.see("D1:D6"), t.see("E1"), t.see("F1:F6")), ("10/20/30/40/50/".into(), "150".into(), "50/40/30/20/10/".into()));
        t.put("G1", "2");
        assert_eq!((t.see("D1:D6"), t.see("E1"), t.see("F1:F6")), ("10/20////".into(), "30".into(), "20/10////".into()));
        t.put("G1", "4");
        assert_eq!((t.see("D1:D6"), t.see("E1"), t.see("F1:F6")), ("10/20/30/40//".into(), "100".into(), "40/30/20/10//".into()));
        t.undo();
        assert_eq!(t.see("C1:F5"), "1|10|30|20/2|20||10/|||/|||/|||");
        assert_eq!((t.shown("D1"), t.shown("E1")), ("=C1#*10".into(), "=SUM(D1#)".into()));
        // Of what is not an array.
        t.put("H1", "=G1#");
        assert_eq!(t.see("H1"), "#REF!");
        t.put("H2", "=Sheet1!C1#/2");
        assert_eq!((t.see("H2:H3"), t.shown("H2")), ("0.5/1".into(), "=Sheet1!C1#/2".into()));
        let s = t.saved();
        assert_eq!(s.see("C1:H3"), t.see("C1:H3"));
        assert_eq!(s.shown("H2"), "=Sheet1!C1#/2");
    });
}
#[test]
fn the_at_sign() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.put("B2", "=@A1:A5");
        t.put("B3", "=@A1:A5*2");
        t.put("B9", "=@A1:A5");
        t.put("B4", "=SUM(@A1:A5,1)");
        t.put("B5", "=@SORT(A1:A5)");
        t.put("C1", "=@A1+@$A$2");
        assert_eq!(t.see("B2:B5"), "1/4/2/1");
        assert_eq!((t.see("B9"), t.see("C1")), ("#VALUE!".into(), "4".into()));
        for (p, f) in [("B2", "=@A1:A5"), ("B3", "=@A1:A5*2"), ("B4", "=SUM(@A1:A5,1)"), ("B5", "=@SORT(A1:A5)"), ("C1", "=A1+$A$2")] {
            assert_eq!(t.shown(p), f);
        }
        // As older programs write it.
        let x = t.xml("xl/worksheets/sheet1.xml");
        assert!(x.contains("<f>A1:A5*2</f>"), "{x}");
        let s = t.saved();
        assert_eq!((s.see("B2:B5"), s.shown("B3"), s.shown("B4")), ("1/4/2/1".into(), "=@A1:A5*2".into(), "=SUM(@A1:A5,1)".into()));
        // Whatever is shown can be typed again.
        for p in ["B2", "B3", "B4", "B5"] {
            let (before, f) = (t.see(p), t.shown(p));
            t.put(p, &f);
            assert_eq!((t.see(p), t.shown(p)), (before, f));
        }
    });
}
#[test]
fn circular_ones() {
    en(|| {
        let mut t = T::new(&[]);
        t.put("A1", "=SEQUENCE(3)+A3");
        assert_eq!(t.see("A1:A3"), "0//");
        let mut t = T::new(&[]);
        t.put("B1", "=COUNT(A1:A9)");
        // It changes size with the cells it fills: it never settles.
        t.put("A1", "=SEQUENCE(1+MOD(B1,3))");
        t.put("C1", "=1+1");
        assert_eq!(t.see("C1"), "2");
        // It reads what another fills, which reads it.
        let mut t = T::new(&[("D1", "2")]);
        t.put("A1", "=SEQUENCE(D1)");
        t.put("C1", "=SEQUENCE(A2)");
        assert_eq!(t.see("A1:C2"), "1||1/2||2");
        t.put("D1", "=C2+1");
        assert_eq!(t.array("B5"), None);
    });
}
#[test]
fn whole_columns_do_not_grow_by_themselves() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.put("C1", "=A:A*2");
        assert_eq!(t.array("C1").unwrap().0, "C1:C5");
        for _ in 0..3 {
            t.put("A2", "4");
            assert_eq!(t.array("C1").unwrap().0, "C1:C5");
        }
        t.put("A6", "4");
        assert_eq!(t.see("C1:C7"), "6/8/4/2/10/8/");
    });
}
#[test]
fn classic_array_formulas() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.e.write_array(&mut t.l, 0, a1("C1:C5"), "=A1:A5*2").unwrap();
        assert_eq!((t.see("C1:C6"), t.array("C3")), ("6/2/4/2/10/".into(), Some(("C1:C5".into(), Fill::Fixed))));
        t.put("A1", "4");
        assert_eq!(t.see("C1:C2"), "8/2");
        // It is changed whole or not at all.
        assert!(t.try_put("C2", "1").is_err() && t.try_put("C1", "1").is_err());
        assert!(t.e.delete(&mut t.l, 0, a1("C2:C3")).is_err());
        assert!(t.e.insert(&mut t.l, 0, Axis2::Rows, 2, 1).is_err());
        t.e.write_array(&mut t.l, 0, a1("C2"), "=A1:A5*3").unwrap();
        assert_eq!(t.see("C1:C5"), "12/3/6/3/15");
        t.undo();
        assert_eq!(t.see("C1:C5"), "8/2/4/2/10");
        t.redo();
        // More cells than values, fewer, and a row for all of them.
        t.e.write_array(&mut t.l, 0, a1("E1:F3"), "=A1:A2").unwrap();
        assert_eq!(t.see("E1:F3"), "4|4/1|1/#N/A|#N/A");
        t.e.write_array(&mut t.l, 0, a1("H1:H2"), "=SEQUENCE(5)").unwrap();
        assert_eq!(t.see("H1:H3"), "1/2/");
        t.e.write_array(&mut t.l, 0, a1("J1"), "=SUM(A1:A5*A1:A5)").unwrap();
        assert_eq!((t.see("J1"), t.array("J1")), ("47".into(), Some(("J1".into(), Fill::Fixed))));
        let mut s = t.saved();
        assert_eq!((s.see("A1:J5"), s.array("C1"), s.array("E3"), s.array("J1")), (t.see("A1:J5"), t.array("C1"), t.array("E3"), t.array("J1")));
        assert!(t.xml("xl/worksheets/sheet1.xml").contains("<f t=\"array\" ref=\"C1:C5\">A1:A5*3</f>"));
        // Inserting above moves it whole, and it goes on.
        s.e.insert(&mut s.l, 0, Axis2::Rows, 0, 2).unwrap();
        s.put("A3", "1");
        assert_eq!((s.see("C3:C4"), s.array("C4").unwrap().0), ("3/3".into(), "C3:C7".into()));
        s.e.delete(&mut s.l, 0, a1("C3:C7")).unwrap();
        assert_eq!((s.see("C3:C4"), s.array("C4")), ("/".into(), None));
        s.undo();
        assert_eq!((s.see("C3:C4"), s.array("C4").unwrap().0), ("3/3".into(), "C3:C7".into()));
    });
}
#[test]
fn as_excel_writes_it() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.put("C1", "=A1:A5*2");
        t.put("E1", "=SEQUENCE(9)");
        t.put("E5", "x");
        let x = t.xml("xl/worksheets/sheet1.xml");
        assert!(x.contains("<c r=\"C1\" cm=\"1\"><f t=\"array\" ref=\"C1:C5\">A1:A5*2</f><v>6</v></c>"), "{x}");
        assert!(x.contains("<c r=\"E1\" t=\"e\" cm=\"1\"><f t=\"array\" ref=\"E1\">_xlfn.SEQUENCE(9)</f><v>#VALUE!</v></c>"), "{x}");
        assert!(t.xml("xl/metadata.xml").contains("fDynamic=\"1\""));
        assert!(t.xml("[Content_Types].xml").contains("sheetMetadata+xml"));
        assert!(t.xml("xl/_rels/workbook.xml.rels").contains("/sheetMetadata\""));
        // The blocked one knows what it waits for after opening the file.
        let mut s = t.saved();
        assert_eq!(s.see("E1:E2"), "#SPILL!/");
        s.put("E5", "");
        assert_eq!(s.see("E1:E3"), "1/2/3");
        // A change elsewhere leaves its formula as it was.
        s.put("A1", "10");
        let mut r = s.saved();
        assert_eq!((r.see("C1:C5"), r.see("E9")), ("20/2/4/2/10".into(), "9".into()));
        r.put("A5", "");
        assert_eq!(r.see("C1:C6"), "20/2/4/2/0/");
    });
}
#[test]
fn files_without_values_or_marks() {
    en(|| {
        let mut q = crate::blank::template("Sheet1");
        let x = "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
            <row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"C1\"><f>_xlfn.SEQUENCE(3)</f></c><c r=\"D1\"><f>SUM(C1:C3)</f></c><c r=\"E1\"><f>A1:A3*2</f></c></row>\
            <row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"E2\"><f>A1:A3*2</f><v>4</v></c><c r=\"F2\"><f t=\"array\" ref=\"F2:F3\">A1:A2+1</f><v>2</v></c></row>\
            </sheetData></worksheet>";
        q.set("xl/worksheets/sheet1.xml", x.as_bytes().to_vec());
        let mut t = open(q.write().unwrap());
        assert_eq!(t.see("C1:F3"), "1|6|2|/2||4|2/3|||");
        assert_eq!((t.shown("E2"), t.array("F3").unwrap().1), ("=@A1:A3*2".into(), Fill::Fixed));
        // Saving a change elsewhere keeps what was computed.
        t.put("A1", "5");
        let s = t.saved();
        assert_eq!(s.see("C1:F3"), "1|6|10|/2||4|6/3|||3");
    });
}
#[test]
fn as_libreoffice_leaves_the_signs() {
    en(|| {
        let mut q = crate::blank::template("Sheet1");
        let x = "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
            <row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:A2\">{1;2}</f><v>1</v></c><c r=\"B1\" t=\"e\"><f t=\"array\" ref=\"B1:B2\">_xlfn.anchorarray(A1)*10</f><v>#NAME?</v></c><c r=\"C1\" t=\"e\"><f>SUM(_xlfn.single(A1:A2),1)</f><v>#NAME?</v></c><c r=\"D1\"><f>B1+C1</f><v>0</v></c></row>\
            <row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"B2\" t=\"e\"><v>#NAME?</v></c></row></sheetData></worksheet>";
        q.set("xl/worksheets/sheet1.xml", x.as_bytes().to_vec());
        let t = open(q.write().unwrap());
        assert_eq!(t.see("A1:D2"), "1|10|2|12/2|20||");
        assert_eq!((t.shown("B1"), t.shown("C1")), ("=A1#*10".into(), "=SUM(@A1:A2,1)".into()));
    });
}
#[test]
fn rows_and_cells_around() {
    en(|| {
        let new = || {
            let mut t = T::new(&FIVE);
            t.put("C2", "=SORT(A1:A5)");
            t.put("D2", "=SUM(C2:C6)");
            t
        };
        // In the middle: it goes on filling the same number of cells.
        let mut t = new();
        t.e.insert(&mut t.l, 0, Axis2::Rows, 3, 1).unwrap();
        assert_eq!((t.see("C1:C8"), t.array("C4").unwrap().0), ("/1/1/2/3/5/0/".into(), "C2:C7".into()));
        t.undo();
        assert_eq!((t.see("C1:C7"), t.array("C4").unwrap().0), ("/1/1/2/3/5/".into(), "C2:C6".into()));
        t.e.insert(&mut t.l, 0, Axis2::Rows, 3, -1).unwrap();
        assert_eq!((t.see("C1:C7"), t.see("D2")), ("/1/2/3/5//".into(), "11".into()));
        // The formula goes away, and its cells with it.
        t.e.insert(&mut t.l, 0, Axis2::Rows, 1, -1).unwrap();
        assert_eq!((t.see("C1:C7"), t.array("C2")), ("//////".into(), None));
        // Cells of its column.
        let mut t = new();
        t.e.insert_cells(&mut t.l, 0, a1("C3"), Axis2::Rows).unwrap();
        assert_eq!(t.see("C1:C7"), "/1/1/2/3/5/");
        t.e.insert_cells(&mut t.l, 0, a1("C1"), Axis2::Rows).unwrap();
        assert_eq!((t.see("C1:C8"), t.array("C5").unwrap().0), ("//1/1/2/3/5/".into(), "C3:C7".into()));
        t.undo();
        assert_eq!((t.see("C1:C7"), t.array("C5").unwrap().0), ("/1/1/2/3/5/".into(), "C2:C6".into()));
        t.e.insert(&mut t.l, 0, Axis2::Columns, 0, 1).unwrap();
        assert_eq!((t.see("D1:D7"), t.shown("D2")), ("/1/1/2/3/5/".into(), "=SORT(B1:B5)".into()));
        let s = t.saved();
        assert_eq!(s.see("A1:F8"), t.see("A1:F8"));
    });
}
#[test]
fn copy_move_fill_and_sort() {
    en(|| {
        let new = || T::new(&[("A1", "3"), ("A2", "1"), ("C1", "=A1:A2+1"), ("D1", "=C1#")]);
        let copy = |t: &T, r: &str, cut| Editor::copy(&t.l, 0, a1(r), String::new(), cut);
        // The formula alone brings the rest; its cells, only their values.
        let mut t = new();
        let k = copy(&t, "C1", false);
        t.e.paste(&mut t.l, 0, a1("F1"), &k, false).unwrap();
        assert_eq!((t.see("F1:F3"), t.shown("F1")), ("5/3/".into(), "=D1:D2+1".into()));
        let mut t = new();
        let k = copy(&t, "C2", false);
        t.e.paste(&mut t.l, 0, a1("F1"), &k, false).unwrap();
        assert_eq!((t.see("F1:F2"), t.shown("F1")), ("2/".into(), "2".into()));
        let k = copy(&t, "C1:C2", false);
        t.e.paste(&mut t.l, 0, a1("H1"), &k, true).unwrap();
        assert_eq!((t.see("H1:H3"), t.array("H1")), ("4/2/".into(), None));
        // Moving takes it whole, and whoever used it follows.
        let k = copy(&t, "C1:C2", true);
        t.e.paste(&mut t.l, 0, a1("C5"), &k, false).unwrap();
        assert_eq!((t.see("C1:D2"), t.see("C5:C7"), t.shown("D1"), t.array("C5").unwrap().0), ("|4/|2".into(), "4/2/".into(), "=C5#".into(), "C5:C6".into()));
        t.undo();
        assert_eq!((t.see("C1:D2"), t.see("C5:C7")), ("4|4/2|2".into(), "//".into()));
        let k = copy(&t, "C1:C2", true);
        t.e.paste(&mut t.l, 0, a1("C2"), &k, false).unwrap();
        assert_eq!((t.see("C1:C4"), t.array("C2").unwrap().0), ("/4/2/".into(), "C2:C3".into()));
        // One row each: they are sorted and filled like any other formula.
        let mut t = T::new(&[("A1", "3"), ("A2", "1"), ("A3", "2"), ("B1", "=A1*{1,10}"), ("B2", "=A2*{1,10}"), ("B3", "=A3*{1,10}")]);
        t.e.sort(&mut t.l, 0, a1("A1:C3"), 0, false).unwrap();
        assert_eq!(t.see("A1:C3"), "1|1|10/2|2|20/3|3|30");
        assert!(new().e.sort(&mut new().l, 0, a1("C1:D2"), 2, false).is_err());
        t.undo();
        assert_eq!(t.see("A1:C3"), "3|3|30/1|1|10/2|2|20");
        t.e.fill_in(&mut t.l, 0, a1("B3"), a1("B3:B5")).unwrap();
        assert_eq!(t.see("B3:C5"), "2|20/0|0/0|0");
    });
}
#[test]
fn merging_and_names() {
    en(|| {
        let mut t = T::new(&FIVE);
        t.e.merge(&mut t.l, 0, a1("C3:D3")).unwrap();
        t.put("C1", "=A1:A5");
        assert_eq!(t.see("C1:C2"), "#SPILL!/");
        t.e.merge(&mut t.l, 0, a1("C3:D3")).unwrap();
        assert_eq!(t.see("C1:C5"), "3/1/2/1/5");
        assert!(t.e.merge(&mut t.l, 0, a1("C3:D3")).is_err());
    });
}
#[test]
fn many_cells_and_many_arrays() {
    en(|| {
        let start = testdir::CpuTimer::start();
        let mut t = T::new(&[("A1", "100000"), ("C1", "=SEQUENCE(A1)"), ("D1", "=C1#*2"), ("E1", "=SUM(D1#)")]);
        assert_eq!((t.see("E1"), t.see("D100000")), ("10000100000".into(), "200000".into()));
        t.put("A1", "200000");
        assert_eq!((t.see("E1"), t.see("D200000")), ("40000200000".into(), "400000".into()));
        t.undo();
        assert_eq!((t.see("E1"), t.see("D100001")), ("10000100000".into(), "".into()));
        let mut t = T::new(&[]);
        let v = (0..5000).map(|f| (f, 1, format!("=A{}+{{1,2,3}}", f + 1))).collect();
        t.e.write(&mut t.l, 0, v).unwrap();
        assert_eq!(t.see("B5000:D5000"), "1|2|3");
        t.put("A5000", "1");
        assert_eq!(t.see("B5000:D5000"), "2|3|4");
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    });
}
#[test]
fn hostile_ranges() {
    let mut x = String::from("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    for f in 1..300 {
        x.push_str(&format!("<row r=\"{f}\"><c r=\"A{f}\" t=\"e\" cm=\"1\"><f t=\"array\" ref=\"A{f}:XFD1048576\">_xlfn.SEQUENCE(1048576)</f><v>#VALUE!</v></c><c r=\"B{f}\"><f t=\"array\" ref=\"B{f}:ALL{}\">A1:A9</f></c></row>", f + 90));
    }
    x.push_str("</sheetData></worksheet>");
    let mut t = T::new(&[("A1", "=SEQUENCE(2)")]);
    let mut q = Package::from_bytes(t.e.bytes(&t.l).unwrap()).unwrap();
    q.set("xl/worksheets/sheet1.xml", x.into_bytes());
    let start = testdir::CpuTimer::start();
    let mut t = open(q.write().unwrap());
    let _ = t.try_put("Z999", "1");
    let _ = t.e.bytes(&t.l);
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}
/// Opens a sheet with these rows (number and cells) and says how long it took.
fn sheet(rows: impl Iterator<Item = (u32, String)>) -> Package {
    let mut x = String::from("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    rows.for_each(|(f, c)| x.push_str(&format!("<row r=\"{f}\">{c}</row>")));
    x.push_str("</sheetData></worksheet>");
    let mut q = crate::blank::template("Sheet1");
    q.set("xl/worksheets/sheet1.xml", x.into_bytes());
    q
}
fn timed(what: &str, start: testdir::CpuTimer) {
    let t = start.elapsed();
    println!("{what}: {t:?}");
    assert!(t.as_secs() < 40, "{what}: {t:?}");
}
#[test]
fn a_tall_array_next_to_many_small_ones() {
    en(|| {
        // Without values, as other programs write them: everything is computed when opening.
        let small = |f: u32| if f % 2 == 1 && f < 100_000 { format!("<c r=\"D{f}\"><f t=\"array\" ref=\"D{f}:E{}\">A{f}:B{f}*2</f></c>", f + 1) } else { String::new() };
        let top = |f: u32| if f == 1 { "<c r=\"C1\"><f>_xlfn.SEQUENCE(100000)</f></c>" } else { "" };
        let total = |f: u32| if f <= 200 { format!("<c r=\"G{f}\"><f>SUM(C:C)+SUM(D:E)</f></c><c r=\"H{f}\"><f>_xlfn.TAKE(_xlfn._xlws.SORT(C:C),1)</f></c>") } else { String::new() };
        let mut q = sheet((1..=100_000).map(|f| (f, format!("<c r=\"A{f}\"><v>1</v></c><c r=\"B{f}\"><v>2</v></c>{}{}{}", top(f), small(f), total(f)))));
        let b = q.write().unwrap();
        let start = testdir::CpuTimer::start();
        let mut t = open(b);
        timed("open", start);
        assert_eq!(t.see("C99999:E100000"), "99999|2|4/100000|2|4");
        assert_eq!((t.see("G200"), t.see("H1")), ("5000650000".into(), "1".into()));
        assert_eq!(t.l.sheets[0].arrays.wide().count(), 50_001);
        // All of them again, and only one.
        let start = testdir::CpuTimer::start();
        let v = (0..100_000).map(|f| (f, 0, "5".to_string())).collect();
        t.e.write(&mut t.l, 0, v).unwrap();
        timed("everything", start);
        assert_eq!(t.see("C99999:E100000"), "99999|10|4/100000|10|4");
        let start = testdir::CpuTimer::start();
        t.put("A99999", "7");
        t.put("J5", "1");
        timed("two cells", start);
        assert_eq!(t.see("D99999:E100000"), "14|4/14|4");
        // Clearing them, back, saving and reading again.
        let start = testdir::CpuTimer::start();
        t.e.delete(&mut t.l, 0, a1("D1:E100000")).unwrap();
        assert_eq!(t.see("D99999:E100000"), "|/|");
        t.undo();
        assert_eq!(t.see("D99999:E100000"), "14|4/14|4");
        timed("clear", start);
        let start = testdir::CpuTimer::start();
        let s = t.saved();
        timed("save", start);
        assert_eq!((s.see("C99999:E100000"), s.l.sheets[0].arrays.wide().count()), ("99999|14|4/100000|14|4".into(), 50_001));
    });
}
#[test]
fn many_blocked_arrays() {
    en(|| {
        // Each one wants a column that has something further down.
        let mut q = sheet((1..=100u32).map(|f| {
            let c: String = (0..400u32).map(|c| if f % 2 == 1 { format!("<c r=\"{}{f}\"><f>_xlfn.SEQUENCE(3)</f></c>", crate::letters(c)) } else { format!("<c r=\"{}{f}\"><v>1</v></c>", crate::letters(c)) }).collect();
            (f, c)
        }));
        let b = q.write().unwrap();
        let start = testdir::CpuTimer::start();
        let mut t = open(b);
        assert_eq!(t.see("A1"), "#SPILL!");
        assert_eq!(t.l.sheets[0].arrays.blocked().count(), 20_000);
        t.e.delete(&mut t.l, 0, a1("B2:B2")).unwrap();
        assert_eq!(t.see("B1:B3"), "#SPILL!/|#SPILL!".replace("|", "/"));
        t.e.delete(&mut t.l, 0, a1("B3:B3")).unwrap();
        assert_eq!(t.see("B1:B3"), "1/2/3");
        timed("blocked", start);
    });
}
#[test]
fn hostile_chains_and_overlaps() {
    en(|| {
        // A row of arrays that read the ones before, and ranges over one another of all sizes.
        let chain: String = (0..16_000u32).map(|c| if c == 0 { "<c r=\"A1\"><f>_xlfn.SEQUENCE(4)</f></c>".into() } else { format!("<c r=\"{}1\"><f t=\"array\" ref=\"{0}1:{0}5\">{}1:{1}4*2</f></c>", crate::letters(c), crate::letters(c - 1)) }).collect();
        let over = |f: u32| (0..200u32).map(|c| format!("<c r=\"{}{f}\"><f t=\"array\" ref=\"{0}{f}:{}{}\">A1:A4*{f}</f></c>", crate::letters(c), crate::letters(c + (f * c) % 300), f + (1 << (c % 16)))).collect::<String>();
        let mut q = sheet((1..=100u32).map(|f| (f, if f == 1 { chain.clone() } else if f > 10 { over(f) } else { String::new() })));
        let b = q.write().unwrap();
        let start = testdir::CpuTimer::start();
        let mut t = open(b);
        let _ = t.try_put("A1", "=SEQUENCE(3)");
        let _ = t.e.bytes(&t.l);
        timed("hostile", start);
        // What is left does not overlap.
        let h = &t.l.sheets[0];
        assert!(h.arrays.wide().all(|a| h.arrays.touching(a.range, |r| r != a.range).is_none()));
    });
}
/// In a broken file, a cell that a fixed array fills has a formula of its own: the array is who
/// gives it its value, and the workbook can be saved whatever is done to it.
#[test]
fn a_formula_under_a_fixed_array() {
    en(|| {
        for own in ["<f>A1+1</f><v>2</v>", "<f>A1+1</f>", "<f t=\"shared\" ref=\"F4:F5\" si=\"0\">A1+1</f><v>2</v>", "<f>Sheet2!A3</f><v>7</v>"] {
            let mut t = T::new(&[("A1", "1"), ("B1", "2")]);
            t.e.add_sheet(&mut t.l, 0).unwrap();
            t.e.write(&mut t.l, 1, vec![(2, 0, "7".into())]).unwrap();
            let mut q = Package::from_bytes(t.e.bytes(&t.l).unwrap()).unwrap();
            let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
            let more = if own.contains("shared") { "<row r=\"5\"><c r=\"F5\"><f t=\"shared\" si=\"0\"/><v>1</v></c></row>" } else { "" };
            let row = format!("<row r=\"4\"><c r=\"E4\"><f t=\"array\" ref=\"E4:F4\">A1:B1*2</f><v>2</v></c><c r=\"F4\">{own}</c></row>{more}</sheetData>");
            q.set("xl/worksheets/sheet1.xml", s.replace("</sheetData>", &row).into_bytes());
            let b = q.write().unwrap();
            for k in 0..6 {
                let mut t = open(b.clone());
                let (l, e) = (&mut t.l, &mut t.e);
                match k {
                    0 => e.write(l, 0, vec![(8, 0, "1".into())]),
                    1 => e.insert(l, 1, Axis2::Rows, 0, -1),
                    2 => e.insert(l, 0, Axis2::Rows, 0, 2),
                    3 => e.insert(l, 0, Axis2::Columns, 0, 1),
                    4 => e.write(l, 0, vec![(0, 0, "5".into())]),
                    _ => e.recalculate_all(l).map(|_| ()),
                }.unwrap();
                let u = t.saved();
                let (f, c) = (if k == 2 { 5 } else { 3 }, if k == 3 { 6 } else { 5 });
                for x in [&t, &u] {
                    assert_eq!(x.l.sheets[0].formula(f, c), None, "{own}, {k}");
                }
                if more != "" && k < 2 {
                    assert_eq!(u.shown("F5"), "=A2+1");
                }
                if k > 3 {
                    assert_eq!(u.see("F4"), "4", "{own}, {k}");
                }
            }
        }
    });
}

#[test]
fn an_array_that_calls_what_does_not_exist() {
    en(|| {
        // With room it takes its cells, and is saved and read so.
        let mut t = T::new(&[("A1", "=SEQUENCE(3)^nobody(1)"), ("C2", "x"), ("C1", "=SEQUENCE(3)^nobody(1)")]);
        assert_eq!(t.see("A1:C3"), "#NAME?||#SPILL!/#NAME?||x/#NAME?||");
        let mut t = t.saved();
        assert_eq!(t.see("A1:C3"), "#NAME?||#SPILL!/#NAME?||x/#NAME?||");
        assert_eq!(t.array("A1").unwrap().0, "A1:A3");
        // What was in the way goes, and comes back.
        t.put("C2", "");
        assert_eq!(t.see("C1:C4"), "#NAME?/#NAME?/#NAME?/");
        t.undo();
        assert_eq!(t.see("C1:C4"), "#SPILL!/x//");
        t.put("A2", "x");
        assert_eq!(t.see("A1:A4"), "#SPILL!/x//");
        // The error that a function of another program had, with room for its cells, is its own.
        let mut x = t.xml("xl/worksheets/sheet1.xml");
        assert_eq!(x.matches("<v>#VALUE!</v>").count(), 2, "{x}");
        let mut q = Package::from_bytes(t.e.bytes(&t.l).unwrap()).unwrap();
        let (a, b) = (x.find("<c r=\"C2\"").unwrap(), x.rfind("</row>").unwrap());
        x.replace_range(a..b, "");
        q.set("xl/worksheets/sheet1.xml", x.into_bytes());
        let t = open(q.write().unwrap());
        assert_eq!(t.see("A1:C3"), "#SPILL!||#VALUE!/x||/||");
    });
}

#[test]
fn an_array_with_an_unknown_function_and_another_error() {
    en(|| {
        for (f, seen) in [
            ("=E1:E3^(1/0)*nobody(1)", "#DIV/0!/#DIV/0!/#DIV/0!"),
            ("=E1:E3/(E1:E3-1)*nobody(1)", "#DIV/0!/#NAME?/#NAME?"),
            ("=E1:E3*{\"a\";\"b\";\"c\"}*nobody(1)", "#VALUE!/#VALUE!/#VALUE!"),
            ("=E1:E3*nobody(1)", "#NAME?/#NAME?/#NAME?"),
            ("=IF(E1:E3>1,nobody(1),0)", "0/#NAME?/#NAME?"),
        ] {
            let mut t = T::new(&[("E1", "1"), ("E2", "2"), ("E3", "3"), ("A1", f)]);
            assert_eq!(t.see("A1:A3"), seen, "{f}");
            let t = t.saved();
            assert_eq!(t.see("A1:A3"), seen, "{f}");
            assert_eq!(t.array("A1").unwrap().0, "A1:A3", "{f}");
        }
    });
}

/// One that reads the cells it would fill is a 0, and it is so when it is opened again, though what
/// it calls does not exist. A file that says nothing of one that does not read itself shows its text.
#[test]
fn a_circular_array_with_an_unknown_function() {
    en(|| {
        for f in ["=B1:C3*2", "=B1:C3*nobody(1)", "=UNIQUE(B1:C3)+nobody(1)"] {
            let mut t = T::new(&[("B1", "1"), ("B2", "2"), ("B3", "3"), ("A1", f)]);
            assert_eq!(t.see("A1:B3"), "0|1/|2/|3", "{f}");
            assert_eq!(t.saved().see("A1:B3"), "0|1/|2/|3", "{f}");
        }
        let mut t = T::new(&[("E1", "1"), ("A1", "=E1:E3*nobody(1)")]);
        let x = t.xml("xl/worksheets/sheet1.xml").replace("<v>#NAME?</v>", "");
        let mut q = Package::from_bytes(t.e.bytes(&t.l).unwrap()).unwrap();
        q.set("xl/worksheets/sheet1.xml", x.into_bytes());
        assert_eq!(open(q.write().unwrap()).see("A1"), "=E1:E3*nobody(1)");
    });
}

/// It takes the same cells when the workbook has names, as one with a filter does: a name might be a function.
#[test]
fn an_unknown_function_in_a_workbook_with_names() {
    en(|| {
        let mut t = T::new(&[("E1", "1")]);
        t.e.define_name(&mut t.l, None, "rate", None, "Sheet1!$E$1").unwrap();
        t.e.define_name(&mut t.l, None, "broken", None, "LAMBDA(x,x/0)").unwrap();
        t.put("A1", "=SEQUENCE(3)+nobody(1)");
        t.put("B1", "=SEQUENCE(3)*broken(1)");
        t.put("C2", "x");
        t.put("C1", "=SEQUENCE(3)+nobody(1)");
        let seen = "#NAME?|#DIV/0!|#SPILL!/#NAME?|#DIV/0!|x/#NAME?|#DIV/0!|";
        assert_eq!(t.see("A1:C3"), seen);
        assert_eq!(t.saved().see("A1:C3"), seen);
    });
}

/// It reads one that has no room, whose error the file writes as `#VALUE!`.
#[test]
fn an_array_with_an_unknown_function_reads_one_without_room() {
    en(|| {
        for f in ["=A1:A3+nobody(1)", "=A1:A3&nobody(1)", "=nobody(1)+A1:A3"] {
            let mut t = T::new(&[("A2", "x"), ("A1", "=SEQUENCE(3)"), ("D1", f)]);
            let seen = t.see("A1:D4");
            assert!(seen.starts_with("#SPILL!|"), "{seen}");
            let t = t.saved();
            assert_eq!(t.see("A1:D4"), seen, "{f}");
            assert_eq!(t.array("D1").unwrap().0, "D1:D3", "{f}");
        }
    });
}

/// How far a whole column goes depends on the last row with something anywhere: what is typed further down
/// makes the array longer, and the workbook is saved with those cells.
#[test]
fn a_whole_column_with_an_error_first_is_saved() {
    en(|| {
        for (first, f) in [("zone", "=A:A*2"), ("=1/0", "=A:A"), ("=nothere", "=A:A"), ("1", "=A:A*nobody(1)")] {
            let mut t = T::new(&[("A1", first), ("A2", "2"), ("A3", "3"), ("C1", f)]);
            assert_eq!(t.array("C1").unwrap().0, "C1:C3", "{f}");
            t.put("B9", "x");
            let was = t.array("C1").unwrap().0;
            assert_eq!(was, "C1:C9", "{f}");
            let seen = t.see("A1:C12");
            let mut t = t.saved();
            assert_eq!((t.see("A1:C12"), t.array("C1").unwrap().0), (seen, was), "{f}");
            t.put("A3", "4");
            assert_eq!(t.array("C1").unwrap().0, "C1:C9", "{f}");
            t.saved();
        }
    });
}

#[test]
fn an_error_that_takes_other_cells_does_not_stop_saving() {
    en(|| {
        // The second one reads the first, that has no room, and calls what does not exist.
        let mut t = T::new(&[("A1", "=SEQUENCE(3)"), ("A2", "x"), ("C1", "=A1:A3+nobody(1)"), ("C5", "mine"), ("E1", "7")]);
        assert_eq!(t.see("A1"), "#SPILL!");
        let r = t.saved();
        assert_eq!(r.see("A2"), "x");
        assert_eq!(r.see("C5:E5"), "mine||");
        assert_eq!(r.see("E1"), "7");
        assert_eq!(r.l.sheets[0].formula(0, 2).as_deref(), t.l.sheets[0].formula(0, 2).as_deref());
        // What somebody wrote is looked at as always.
        let b = t.e.bytes(&t.l).unwrap();
        t.put("C5", "other");
        assert!(crate::edit::Editor::verify(&std::sync::Arc::new(b), &t.l, |_| ()).is_err());
    });
}

/// One of a whole column that had one row, with an error, takes more when it is read: they are its own
/// cells, whatever they say, and the workbook is saved. What is not of an array is looked at as always.
#[test]
fn a_whole_column_of_one_row_with_an_error_is_saved() {
    en(|| {
        for (first, f) in [("zone", "=A:A*2"), ("=1/0", "=A:A"), ("=nothere", "=A:A"), ("zone", "=A:A*nobody(1)")] {
            let mut t = T::new(&[("A1", first), ("C1", f), ("B9", "x"), ("D12", "mine")]);
            let r = t.saved();
            assert_eq!((r.see("A1:C1"), r.see("B9"), r.see("D12")), (t.see("A1:C1"), "x".into(), "mine".into()), "{f}");
            assert_eq!(r.l.sheets[0].formula(0, 2).as_deref(), t.l.sheets[0].formula(0, 2).as_deref(), "{f}");
            let b = std::sync::Arc::new(t.e.bytes(&t.l).unwrap());
            t.put("C5", "written");
            assert!(crate::edit::Editor::verify(&b, &t.l, |_| ()).is_err(), "{f}");
        }
    });
}

/// It makes something else of the error, and reads an array that is tried again when the file is opened.
#[test]
fn an_array_that_hides_the_error_of_an_unknown_function() {
    en(|| {
        for (f, seen) in [("=IFERROR(A1:A3*nobody(1),0)", "0/0/0"), ("=IFERROR(A1:A3*nobody(1),\"none\")", "none/none/none"), ("=ISERROR(A1:A3*nobody(1))", "TRUE/TRUE/TRUE"), ("=IFERROR(B1:B3,A1:A3*nobody(1))", "1/2/#NAME?")] {
            let mut t = T::new(&[("A1", "=TRANSPOSE(nothere)"), ("B1", "1"), ("B2", "2"), ("B3", "=1/0"), ("C1", f)]);
            assert_eq!(t.see("C1:C3"), seen, "{f}");
            let r = t.saved();
            assert_eq!((r.see("C1:C3"), r.array("C1").unwrap().0), (seen.into(), "C1:C3".into()), "{f}");
        }
        // What a file has of a function that is not known here is not changed for what is computed.
        let mut t = T::new(&[("A1", "=TRANSPOSE(nothere)"), ("C1", "=IFERROR(A1:A3*nobody(1),0)")]);
        let x = t.xml("xl/worksheets/sheet1.xml").replace("<v>0</v>", "<v>6</v>");
        let mut q = Package::from_bytes(t.e.bytes(&t.l).unwrap()).unwrap();
        q.set("xl/worksheets/sheet1.xml", x.into_bytes());
        let mut r = open(q.write().unwrap());
        assert_eq!(r.see("C1:C3"), "6/6/6");
        assert_eq!(r.saved().see("C1:C3"), "6/6/6");
    });
}

/// One that reads whole columns goes as far as the sheet does, also when what is written is in another column
/// or another sheet, and comes back when that is taken away.
#[test]
fn a_whole_column_grows_with_the_sheet() {
    en(|| {
        for (first, f) in [("zone", "=A:A*2"), ("3", "=A:A*2"), ("=1/0", "=A:A")] {
            let mut t = T::new(&[("A1", first), ("C1", f), ("G1", "=ROWS(C1#)")]);
            assert_eq!((t.array("C1").unwrap().0, t.see("G1")), ("C1".into(), "1".into()), "{f}");
            t.put("B9", "x");
            assert_eq!((t.array("C1").unwrap().0, t.see("G1")), ("C1:C9".into(), "9".into()), "{f}");
            let seen = t.see("A1:G12");
            assert_eq!(t.saved().see("A1:G12"), seen, "{f}");
            t.put("B9", "");
            assert_eq!((t.array("C1").unwrap().0, t.see("G1")), ("C1".into(), "1".into()), "{f}");
        }
    });
}
/// Rows inserted through an array whose first cell has an error, which said that the file was damaged.
#[test]
fn rows_go_through_an_array_with_an_error_first() {
    en(|| {
        for (first, f) in [("zone", "=A:A*2"), ("zone", "=A1:A2*2"), ("=1/0", "=A1:A2*2"), ("7", "=A1:A2*2")] {
            for n in [1, 3] {
                let mut t = T::new(&[("A1", first), ("A2", "5"), ("C1", f)]);
                let was = t.see("A1:C2");
                t.e.insert(&mut t.l, 0, crate::edit::Axis2::Rows, 1, n).unwrap_or_else(|e| panic!("{first} {f}: {e}"));
                let last = 2 + n;
                assert_eq!((t.array("C1").unwrap().0, t.see(&format!("C{last}"))), (format!("C1:C{last}"), "10".into()), "{first} {f}");
                let seen = t.see("A1:C9");
                assert_eq!(t.saved().see("A1:C9"), seen, "{first} {f}");
                t.e.insert(&mut t.l, 0, crate::edit::Axis2::Rows, 1, -n).unwrap();
                assert_eq!(t.see("A1:C2"), was, "{first} {f}");
                t.e.insert(&mut t.l, 0, crate::edit::Axis2::Rows, 1, n).unwrap();
                t.e.undo(&mut t.l, false).unwrap();
                assert_eq!(t.see("A1:C2"), was, "{first} {f}");
            }
        }
    });
}
/// Whatever is done to a sheet with an array that shows errors, with its place free or taken: nothing says that the
/// workbook is damaged, what is saved is what is seen and undoing leaves what there was.
#[test]
fn any_edit_goes_through_an_array_with_errors() {
    type Edit = (&'static str, fn(&mut Editor, &mut Workbook) -> Result<(), String>);
    let edits: &[Edit] = &[
        ("rows", |e, l| e.insert(l, 0, Axis2::Rows, 1, 2)),
        ("rows out", |e, l| e.insert(l, 0, Axis2::Rows, 2, -2)),
        ("rows apart", |e, l| e.whole(l, (0, a1("A2:A5")), |e, l| e.insert_rows_at(l, 0, vec![1, 4]))),
        ("rows out apart", |e, l| e.remove_rows_at(l, 0, vec![1, 4])),
        ("columns", |e, l| e.insert(l, 0, Axis2::Columns, 1, 1)),
        ("columns out", |e, l| e.insert(l, 0, Axis2::Columns, 1, -1)),
        ("the first column out", |e, l| e.insert(l, 0, Axis2::Columns, 0, -1)),
        ("cells down", |e, l| e.insert_cells(l, 0, a1("A2:B3"), Axis2::Rows)),
        ("cells right", |e, l| e.insert_cells(l, 0, a1("A2:A3"), Axis2::Columns)),
        ("cells up", |e, l| e.remove_cells(l, 0, a1("A2:B3"), Axis2::Rows)),
        ("cells left", |e, l| e.remove_cells(l, 0, a1("A2:A3"), Axis2::Columns)),
        ("sort", |e, l| e.sort(l, 0, a1("A2:B6"), 0, true)),
        ("repeated", |e, l| e.remove_duplicates(l, 0, a1("A1:B6"), &[1], true).map(drop)),
        ("merge", |e, l| e.merge(l, 0, a1("A8:B9"))),
        ("merge over it", |e, l| e.merge(l, 0, a1("D2:E3"))),
        ("table", |e, l| e.create_table(l, 0, a1("A1:B6"), true, None).map(drop)),
        ("table and rows", |e, l| {
            e.create_table(l, 0, a1("A1:B6"), true, None)?;
            e.insert(l, 0, Axis2::Rows, 2, 1)
        }),
        ("pivot", |e, l| {
            let d = crate::pivot::Definition { rows: vec![1], values: vec![crate::pivot::Data::new(0, crate::pivot::Function::Sum)], ..crate::pivot::Definition::fresh(0, a1("A1:B6")) };
            e.create_pivot(l, &d, crate::pivot_edit::Target::NewSheet).map(drop)
        }),
        ("copy the sheet", |e, l| e.copy_sheet(l, 0).map(drop)),
        ("sheet out", |e, l| e.remove_sheet(l, 1)),
        ("move the sheet", |e, l| e.move_sheet(l, 0, 1)),
        ("rename", |e, l| e.rename(l, 0, "Other")),
        ("drag", |e, l| e.drag_cells(l, 0, a1("A2:A3"), a1("G2:G3"), false).map(drop)),
    ];
    en(|| {
        let mut wrong = vec![];
        for f in ["=A1:A3*2", "=A:A*2", "=1/A1:A4", "=A1:B3/(A1:B3-1)*NOBODY(A4)", "=IFERROR(A1:A4/0,B1:B2)", "=NOBODY(1)*A1:A3", "=Sheet2!A1:B3*A1"] {
            for taken in [None, Some("D3"), Some("E2")] {
                for (name, edit) in edits {
                    let mut t = T::new(&[("A1", "zone"), ("B1", "kind"), ("A2", "1"), ("B2", "x"), ("A3", "2"), ("B3", "y"), ("A5", "4"), ("B5", "x"), ("A6", "3"), ("B6", "z")]);
                    t.e.add_sheet(&mut t.l, 0).unwrap();
                    if let Some(p) = taken {
                        t.put(p, "here");
                    }
                    t.put("D1", f);
                    let what = format!("{f}, {taken:?}, {name}");
                    let was = t.see("A1:H12");
                    let done = t.e.done.len();
                    match edit(&mut t.e, &mut t.l) {
                        Err(x) if x.contains("dañado") => wrong.push(format!("{what}: {x}")),
                        Err(x) => println!("{what}: {x}"),
                        Ok(()) => {
                            let k = t.saved();
                            for (a, b) in t.l.sheets.iter().zip(&k.l.sheets) {
                                let see = |l: &Workbook, h: &crate::Sheet| (0..14).flat_map(|f| (0..9).map(move |c| (f, c))).map(|(f, c)| l.visible(h, f, c)).collect::<Vec<_>>().join("|");
                                let (x, y) = (see(&t.l, a), see(&k.l, b));
                                if x != y {
                                    wrong.push(format!("{what}, saved:\n  {x}\n  {y}"));
                                }
                            }
                        }
                    }
                    while t.e.done.len() > done {
                        t.e.undo(&mut t.l, false).unwrap();
                    }
                    if t.see("A1:H12") != was {
                        wrong.push(format!("{what}, undone:\n  {was}\n  {}", t.see("A1:H12")));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    });
}
/// The formulas that look at an array with an error get another result when its rows move: it has to go to the file, that
/// otherwise is not the workbook and is not saved.
#[test]
fn what_looks_at_an_array_is_saved_after_moving_it() {
    let edits: [(&str, Axis2, u32, i64); 6] = [("a row", Axis2::Rows, 1, 1), ("a row out", Axis2::Rows, 1, -1), ("the last row out", Axis2::Rows, 2, -1), ("the first row out", Axis2::Rows, 0, -1), ("a column out", Axis2::Columns, 0, -1), ("a column", Axis2::Columns, 1, 1)];
    en(|| {
        for f in ["=A1:A3*2", "=1/A1:A3", "=A:A*2"] {
            for look in ["=COUNT(D1:D9)", "=COUNT(D:D)", "=SUM(IFERROR(D1:D9,0))", "=SUM(D2:D3)", "=SUM(D2:D9)", "=AVERAGE(D2:D3)", "=MAX(D3:D9)", "=ROWS(D1:D3)", "=IFERROR(D1,0)+B1", "=D2+1", "=COUNT(D1:D3)+COLUMN(C1)", "=OFFSET(A1,1,1)"] {
                for (name, axis, en, n) in edits {
                    for opened in [true, false] {
                        let what = format!("{f}, {look}, {name}, {opened}");
                        let mut t = T::new(&[("A1", "zone"), ("B1", "4"), ("A2", "5"), ("A3", "6"), ("D1", f), ("G12", look)]);
                        t.e.add_sheet(&mut t.l, 0).unwrap();
                        t.e.write(&mut t.l, 1, vec![(0, 0, "=COUNT(Sheet1!D1:D9)".into()), (1, 0, "=Sheet1!D2".into())]).unwrap();
                        let k = t.saved();
                        if opened {
                            t = k;
                        }
                        t.e.insert(&mut t.l, 0, axis, en, n).unwrap_or_else(|x| panic!("{what}: {x}"));
                        let b = t.e.bytes(&t.l).unwrap_or_else(|x| panic!("{what}: {x}"));
                        let k = open(b);
                        let other = |t: &T| [0, 1].map(|f| t.l.visible(&t.l.sheets[1], f, 0).to_string());
                        assert_eq!((t.see("A1:H14"), other(&t)), (k.see("A1:H14"), other(&k)), "{what}");
                        let whole = t.e.recalculate_all(&mut t.l).map(|_| (t.see("A1:H14"), other(&t))).unwrap();
                        assert_eq!((k.see("A1:H14"), other(&k)), whole, "{what}, computed again");
                    }
                }
            }
        }
    });
}
/// A function that does not exist, given a range: the result is the same in a workbook with names and without them.
#[test]
fn a_range_in_a_function_that_does_not_exist() {
    en(|| {
        for (f, want) in [
            ("=OFFSET(A1,0,0,3,1)/0+SUMM(A1:A3)", "#VALUE!/#VALUE!/#VALUE!/"),
            ("=OFFSET(B1,0,0,3,1)*SUMM(A1:A3)", "#NAME?/#NAME?/#NAME?/"),
            ("=IFERROR(SUMM(A1:A2),7)+OFFSET(B1,0,0,3,1)", "#VALUE!/9/14/"),
            ("=IFERROR(SUMM(A1:A2),7)", "7///"),
            ("=COUNT(OFFSET(B1,0,0,3,1)*SUMM(A1:A3))", "0///"),
            ("=SUMM(A1:A3)", "#NAME?///"),
            ("=SUM(B2:B3)+SUMM(A1:A3)", "#NAME?///"),
        ] {
            for named in [false, true] {
                let mut t = T::new(&[("A1", "zone"), ("B1", "n"), ("A2", "South"), ("B2", "2"), ("A3", "East"), ("B3", "7")]);
                if named {
                    t.e.define_name(&mut t.l, None, "other", None, "Sheet1!$B$2").unwrap();
                }
                t.put("A15", f);
                assert_eq!(t.see("A15:A18"), want, "{f} {named}");
                assert_eq!(t.saved().see("A15:A18"), want, "{f} {named}, saved");
                t.e.recalculate_all(&mut t.l).unwrap();
                assert_eq!(t.see("A15:A18"), want, "{f} {named}, computed again");
            }
        }
    });
}
/// One that reads what it fills and calls a function that does not exist shows a 0, before saving it and after.
#[test]
fn a_circular_one_with_a_function_that_does_not_exist() {
    en(|| {
        for f in ["=SORT(TRANSPOSE(A1:C1)*my.udf(A1))", "=TRANSPOSE(A1:C1)*my.udf(A1:A3)", "=A2:A4+my.udf(A1)", "=my.udf(A1:A3)", "=A1+my.udf(1)"] {
            for named in [false, true] {
                let mut t = T::new(&[("B1", "4"), ("C1", "5")]);
                if named {
                    t.e.define_name(&mut t.l, None, "other", None, "Sheet1!$B$2").unwrap();
                }
                t.put("A1", f);
                let was = t.see("A1:C4");
                assert_eq!((was.as_str(), t.saved().see("A1:C4")), ("0|4|5/||/||/||", was.clone()), "{f} {named}");
            }
        }
    });
}
/// What a whole column and whole rows share, in any order.
#[test]
fn whole_columns_and_whole_rows_cross() {
    en(|| {
        for (f, before, after) in [("=SUM(A:A 3:3)", "4", "5"), ("=SUM(3:3 A:A)", "4", "5"), ("=SUM(A:B 2:3)", "30", "31"), ("=SUM(A2:C3 $3:3)", "20", "21"), ("=SUM(1:1 2:2)", "#NULL!", "#NULL!"), ("=A:A 3:3", "4", "5")] {
            let mut t = T::new(&[("A1", "1"), ("A2", "2"), ("A3", "4"), ("B2", "8"), ("B3", "16"), ("E9", f)]);
            assert_eq!((t.see("E9").as_str(), t.shown("E9").as_str()), (before, f));
            t.put("A3", "5");
            let k = t.saved();
            assert_eq!((t.see("E9").as_str(), k.see("E9").as_str(), k.shown("E9").as_str()), (after, after, f));
        }
    });
}
/// An array of a function that is not known here has no value once what it reads changes. Who read the cells that it
/// had gave a number as if they were empty.
#[test]
fn who_reads_an_array_that_is_not_known_has_no_value_either() {
    let sheet = "<row r=\"1\"><c r=\"A1\"><v>3</v></c><c r=\"D1\" cm=\"1\"><f t=\"array\" ref=\"D1:E2\">_xlfn.GROUPBY(A1:A2,A1:A2,_xleta.SUM,0,0)</f><v>1</v></c><c r=\"E1\"><v>1</v></c><c r=\"G1\"><f>SUM(E1:E2)</f><v>4</v></c></row><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"D2\"><v>3</v></c><c r=\"E2\"><v>3</v></c></row>";
    let mut q = crate::blank::template("H");
    let part = "xl/worksheets/sheet1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let rows = if s.contains("<sheetData/>") { "<sheetData/>" } else { "<sheetData></sheetData>" };
    assert!(s.contains(rows), "{s}");
    q.set(part, s.replace(rows, &format!("<sheetData>{sheet}</sheetData>")).into_bytes());
    let meta = "<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\"><metadataTypes count=\"1\"><metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" cellMeta=\"1\"/></metadataTypes><futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>";
    q.set("xl/metadata.xml", meta.as_bytes().to_vec());
    let rels = "xl/_rels/workbook.xml.rels";
    let s = String::from_utf8(q.part(rels).unwrap()).unwrap();
    q.set(rels, s.replace("</Relationships>", "<Relationship Id=\"meta\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata\" Target=\"metadata.xml\"/></Relationships>").into_bytes());
    let b = q.write().unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 0, 6), "4");
    e.write(&mut l, 0, vec![(0, 0, "5".into())]).unwrap();
    // It shows what it is, and so does who reads its cells.
    assert!(l.visible(&l.sheets[0], 0, 3).starts_with('=') && l.visible(&l.sheets[0], 0, 6).starts_with('='), "{}", l.visible(&l.sheets[0], 0, 6));
    let s = String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(part).unwrap()).unwrap();
    assert!(s.contains("ref=\"D1:E2\"") && !s.contains("SUM(E1:E2)</f><v>"), "{s}");
    e.undo(&mut l, false).unwrap();
    assert_eq!(["D1", "E2", "G1"].map(|c| crate::Range::read(c).map(|r| l.visible(&l.sheets[0], r.f0, r.c0)).unwrap()), ["1", "3", "4"]);
}
