use crate::edit::{Axis2, Editor};
use crate::validation::Class;
use crate::{Range, Workbook};
use ooxml::Package;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const X14: &str = "xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"";
const SPARKS: &str = "{05C60535-1F16-4fd2-B633-F4F36F0B64E0}";

fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
/// Two sheets, `Uno` and `Dos`, with numbers in `A1:C6`; `after` goes after the rows of each one, and `parts` are of
/// the first: the kind of their relationship, their path and what they say.
fn book(after: [&str; 2], parts: &[(&str, &str, String)]) -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Dos").unwrap();
    for i in 0..2 {
        e.write(&mut l, i, (0..6).flat_map(|f| (0..3).map(move |c| (f, c, (f * 10 + c).to_string()))).collect()).unwrap();
    }
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let sheets = crate::reader::parts(&mut q, "xl/workbook.xml").unwrap();
    for (p, x) in sheets.iter().zip(after) {
        let s = String::from_utf8(q.part(p).unwrap()).unwrap();
        let end = s.find("</sheetData>").unwrap() + "</sheetData>".len();
        q.set(p, format!("{}{x}</worksheet>", &s[..end]).into_bytes());
    }
    let mut rels = String::new();
    for (k, (kind, path, x)) in parts.iter().enumerate() {
        q.set(path, x.clone().into_bytes());
        rels += &format!("<Relationship Id=\"p{k}\" Type=\"{}\" Target=\"/{path}\"/>", if kind.contains(':') { kind.to_string() } else { format!("{R}/{kind}") });
    }
    let name = sheets[0].rsplit_once('/').unwrap();
    q.set(&format!("{}/_rels/{}.rels", name.0, name.1), format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").into_bytes());
    open(q.write().unwrap())
}
/// A part of what is saved.
fn part(l: &Workbook, e: &mut Editor, p: &str) -> String {
    let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let p = q.names().find(|n| n.eq_ignore_ascii_case(p)).unwrap().to_string();
    String::from_utf8(q.part(&p).unwrap()).unwrap()
}
fn sheet(l: &Workbook, e: &mut Editor, i: usize) -> String {
    let p = e.parts[i].clone();
    part(l, e, &p)
}
/// What each `name="…"` says, in order.
fn said(s: &str, name: &str) -> Vec<String> {
    s.split(&format!(" {name}=\"")).skip(1).map(|x| x.split('"').next().unwrap().replace("&apos;", "'")).collect()
}
/// What there is inside each `<tag>`, in order.
fn inside(s: &str, tag: &str) -> Vec<String> {
    s.split(&format!("<{tag}>")).skip(1).map(|x| x.split("</").next().unwrap().replace("&apos;", "'").replace("&gt;", ">")).collect()
}

fn shapes() -> String {
    let one = |id: u32, t: &str| format!("<xdr:sp macro=\"\" textlink=\"{t}\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"B{id}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp>");
    let at = |t: &str, f: u32| format!("<xdr:{t}><xdr:col>5</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:{t}>");
    let all: String = ["$B$5", "Uno!$C$6", "Dos!$A$1", ""].iter().zip(2..).map(|(t, id)| format!("<xdr:twoCellAnchor>{}{}{}<xdr:clientData/></xdr:twoCellAnchor>", at("from", id), at("to", id + 1), one(id, t))).collect();
    format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{all}</xdr:wsDr>")
}
/// A shape that shows a cell went on naming the place where it was.
#[test]
fn the_text_of_a_shape_follows_its_cell() {
    let rel = format!("<drawing xmlns:r=\"{R}\" r:id=\"p0\"/>");
    let new = || book([&rel, ""], &[("drawing", "xl/drawings/drawing1.xml", shapes())]);
    type Change = fn(&mut Workbook, &mut Editor);
    let cases: [(Change, [&str; 4]); 6] = [
        (|l, e| e.insert(l, 0, Axis2::Rows, 2, 3).unwrap(), ["$B$8", "Uno!$C$9", "Dos!$A$1", ""]),
        (|l, e| e.insert(l, 0, Axis2::Columns, 0, -1).unwrap(), ["$A$5", "Uno!$B$6", "Dos!$A$1", ""]),
        (|l, e| e.insert(l, 1, Axis2::Rows, 0, 1).unwrap(), ["$B$5", "Uno!$C$6", "Dos!$A$2", ""]),
        (|l, e| e.rename(l, 1, "Tres").unwrap(), ["$B$5", "Uno!$C$6", "Tres!$A$1", ""]),
        // Cut and pasted, with nothing else that names them.
        (|l, e| assert_eq!(e.drag_cells(l, 0, r("B5:C6"), r("E11"), false).unwrap(), r("E11")), ["$E$11", "Uno!$F$12", "Dos!$A$1", ""]),
        (
            |l, e| {
                let what = Editor::copy(l, 0, r("B5"), String::new(), true);
                e.paste(l, 1, r("G9"), &what, false).unwrap();
            },
            ["'Dos'!$G$9", "Uno!$C$6", "Dos!$A$1", ""],
        ),
    ];
    for (k, (change, want)) in cases.iter().enumerate() {
        let (mut l, mut e) = new();
        change(&mut l, &mut e);
        assert_eq!(said(&part(&l, &mut e, "xl/drawings/drawing1.xml"), "textlink"), *want, "case {k}");
        e.undo(&mut l, false).unwrap();
        assert_eq!(said(&part(&l, &mut e, "xl/drawings/drawing1.xml"), "textlink"), ["$B$5", "Uno!$C$6", "Dos!$A$1", ""], "undo of case {k}");
    }
    // In a copy of the sheet they show the cells of the copy.
    let (mut l, mut e) = new();
    e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(said(&part(&l, &mut e, "xl/drawings/drawing2.xml"), "textlink"), ["$B$5", "'Uno (2)'!$C$6", "Dos!$A$1", ""]);
}
/// What a sheet was going to consolidate from another one moved with the rows of the first.
#[test]
fn the_cells_to_consolidate_are_of_the_sheet_they_say() {
    let x = "<dataConsolidate function=\"sum\"><dataRefs count=\"3\"><dataRef ref=\"A1:B4\" sheet=\"Dos\"/><dataRef ref=\"A2:B4\" sheet=\"Uno\"/><dataRef ref=\"A3:B4\" sheet=\"Uno\" r:id=\"p9\"/></dataRefs></dataConsolidate>".replace(" r:id", &format!(" xmlns:r=\"{R}\" r:id"));
    let refs = |l: &Workbook, e: &mut Editor| {
        let s = sheet(l, e, 0);
        let s = s.split("<dataConsolidate").nth(1).unwrap().to_string();
        said(&s, "ref").into_iter().zip(said(&s, "sheet")).map(|(a, b)| format!("{b} {a}")).collect::<Vec<_>>()
    };
    let (mut l, mut e) = book([&x, ""], &[]);
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    assert_eq!(refs(&l, &mut e), ["Dos A1:B4", "Uno A3:B5", "Uno A3:B4"]);
    e.insert(&mut l, 1, Axis2::Rows, 1, 2).unwrap();
    e.rename(&mut l, 1, "Tres").unwrap();
    assert_eq!(refs(&l, &mut e), ["Tres A1:B6", "Uno A3:B5", "Uno A3:B4"]);
    e.drag_cells(&mut l, 1, r("A1:B6"), r("H1"), false).unwrap();
    assert_eq!(refs(&l, &mut e), ["Tres H1:I6", "Uno A3:B5", "Uno A3:B4"]);
    e.insert(&mut l, 0, Axis2::Rows, 2, -3).unwrap();
    assert_eq!(refs(&l, &mut e), ["Tres H1:I6", "Uno A3:B4"]);
}
fn sparklines(v: &[(&str, &str)]) -> String {
    let all: String = v.iter().map(|(f, c)| format!("<x14:sparkline><xm:f>{f}</xm:f><xm:sqref>{c}</xm:sqref></x14:sparkline>")).collect();
    format!("<extLst><ext uri=\"{SPARKS}\" {X14}><x14:sparklineGroups><x14:sparklineGroup><x14:sparklines>{all}</x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst>")
}
/// A sparkline whose cell went away stayed in the file without a cell, one of another sheet did not follow the cells
/// that were cut, and that of a copied sheet drew the numbers of the first.
#[test]
fn sparklines_follow_their_cells() {
    let (mut l, mut e) = book([&sparklines(&[("Uno!A2:C2", "E2"), ("Uno!A5:C5", "E5")]), &sparklines(&[("Uno!A1:C1", "E1")])], &[]);
    e.drag_cells(&mut l, 0, r("A1:C1"), r("H9"), false).unwrap();
    assert_eq!(inside(&sheet(&l, &mut e, 1), "xm:f"), ["Uno!H9:J9"]);
    e.insert(&mut l, 0, Axis2::Rows, 1, -1).unwrap();
    let s = sheet(&l, &mut e, 0);
    assert_eq!((inside(&s, "xm:f"), inside(&s, "xm:sqref")), (vec!["Uno!A4:C4".to_string()], vec!["E4".to_string()]));
    let (k, _) = e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(inside(&sheet(&l, &mut e, k), "xm:f"), ["'Uno (2)'!A4:C4"]);
    assert_eq!(l.sheets[k].sparklines[0].cell, (3, 4));
    // Without any, there is nothing left of them.
    e.insert(&mut l, 0, Axis2::Rows, 3, -1).unwrap();
    let s = sheet(&l, &mut e, 0);
    assert!(!s.contains("sparkline") && !s.contains("<ext "), "{s}");
}
/// The table and the cache of a pivot table are not in the sheets: cutting the cells they name left them behind.
#[test]
fn a_pivot_table_and_a_column_of_a_table_follow_what_is_cut() {
    let cache = "<pivotCacheDefinition xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cacheSource type=\"worksheet\"><worksheetSource ref=\"A1:C6\" sheet=\"Uno\"/></cacheSource><cacheFields count=\"0\"/></pivotCacheDefinition>";
    let table = "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"T\" displayName=\"T\" ref=\"K1:L3\"><tableColumns count=\"2\"><tableColumn id=\"1\" name=\"a\"/><tableColumn id=\"2\" name=\"b\"><calculatedColumnFormula>Dos!$B$2*2</calculatedColumnFormula></tableColumn></tableColumns></table>";
    let rel = format!("<tableParts xmlns:r=\"{R}\" count=\"1\"><tablePart r:id=\"p1\"/></tableParts>");
    let (mut l, mut e) = book([&rel, ""], &[("other", "xl/pivotCache/pivotCacheDefinition1.xml", cache.into()), ("table", "xl/tables/table1.xml", table.into())]);
    let source = |l: &Workbook, e: &mut Editor| {
        let s = part(l, e, "xl/pivotCache/pivotCacheDefinition1.xml");
        format!("{} {}", said(&s, "sheet")[0], said(&s, "ref")[0])
    };
    e.drag_cells(&mut l, 0, r("A1:C6"), r("B10"), false).unwrap();
    assert_eq!(source(&l, &mut e), "Uno B10:D15");
    let what = Editor::copy(&l, 0, r("B10:D15"), String::new(), true);
    e.paste(&mut l, 1, r("F20"), &what, false).unwrap();
    assert_eq!(source(&l, &mut e), "Dos F20:H25");
    e.drag_cells(&mut l, 1, r("B2"), r("D3"), false).unwrap();
    assert_eq!(inside(&part(&l, &mut e, "xl/tables/table1.xml"), "calculatedColumnFormula"), ["Dos!$D$3*2"]);
    for _ in 0..3 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(source(&l, &mut e), "Uno A1:C6");
}
/// The box of a note whose row was deleted stayed, over the note of the row that took its place.
#[test]
fn the_box_of_a_note_goes_with_its_row() {
    let (mut l, mut e) = book(["", ""], &[]);
    for f in [2, 3] {
        e.set_comment(&mut l, 0, (f, 0), Some(format!("n{f}"))).unwrap();
    }
    let (mut l, mut e) = open(e.bytes(&l).unwrap());
    e.insert(&mut l, 0, Axis2::Rows, 2, -1).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let vml = q.names().find(|n| n.ends_with(".vml")).unwrap().to_string();
    assert_eq!(inside(&String::from_utf8(q.part(&vml).unwrap()).unwrap(), "x:Row"), ["2"]);
}
/// Excel keeps apart the validations that name another sheet: they were not read, and typing over them, cutting
/// their cells or giving those another validation left both.
#[test]
fn the_validations_of_the_extension_are_like_the_others() {
    let ext = |v: &[(&str, &str)]| {
        let all: String = v.iter().map(|(f, c)| format!("<x14:dataValidation type=\"list\" allowBlank=\"1\" showErrorMessage=\"1\" id=\"k\"><x14:formula1><xm:f>{f}</xm:f></x14:formula1><xm:sqref>{c}</xm:sqref></x14:dataValidation>")).collect();
        format!("<extLst><ext uri=\"{{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}}\" {X14}><x14:dataValidations count=\"{}\">{all}</x14:dataValidations></ext></extLst>", v.len())
    };
    let dv = "<dataValidations count=\"1\"><dataValidation type=\"whole\" sqref=\"C1:C3\"><formula1>1</formula1><formula2>$C$6</formula2></dataValidation></dataValidations>";
    let new = || book([&format!("{dv}{}", ext(&[("Dos!$A$1:$A$3", "A2:A4"), ("Dos!$B$1:$B$2", "B2")])), ""], &[]);
    let (mut l, mut e) = new();
    let h = &l.sheets[0];
    let v = h.validation(2, 0).unwrap();
    assert_eq!((v.class, v.options(&l, h, (2, 0))), (Class::List, ["0", "10", "20"].map(String::from).to_vec()));
    // Without that of one cell, the others are where they were, as they were.
    e.validate(&mut l, 0, r("A3"), None).unwrap();
    let s = sheet(&l, &mut e, 0);
    assert_eq!(inside(&s, "xm:sqref"), ["A2 A4", "B2"]);
    assert_eq!((said(&s, "id").len(), said(&s, "count")), (2, vec!["1".into(), "2".into()]));
    let whole = l.sheets[0].validation(1, 2).cloned();
    e.validate(&mut l, 0, r("B2"), whole).unwrap();
    let s = sheet(&l, &mut e, 0);
    assert_eq!((inside(&s, "xm:sqref"), l.sheets[0].validations.len()), (vec!["A2 A4".into()], 3));
    e.validate(&mut l, 0, r("A1:C6"), None).unwrap();
    assert!(!sheet(&l, &mut e, 0).contains("alidation") && l.sheets[0].validations.is_empty());
    // Cut and taken to another sheet: what they look at goes on being where it was.
    let (mut l, mut e) = new();
    let what = Editor::copy(&l, 0, r("A3:C3"), String::new(), true);
    e.paste(&mut l, 1, r("D9"), &what, false).unwrap();
    let say = |l: &Workbook, i: usize| l.sheets[i].validations.iter().map(|v| format!("{} {} {}", v.ranges.iter().map(|r| r.a1()).collect::<Vec<_>>().join("+"), v.f1, v.f2)).collect::<Vec<_>>();
    assert_eq!(say(&l, 0), ["C1:C2 1 $C$6", "A2+A4 Dos!$A$1:$A$3 ", "B2 Dos!$B$1:$B$2 "]);
    assert_eq!(say(&l, 1), ["F9 1 'Uno'!$C$6", "D9 Dos!$A$1:$A$3 "]);
    let (again, _) = open(e.bytes(&l).unwrap());
    assert_eq!((say(&again, 0), say(&again, 1)), (say(&l, 0), say(&l, 1)));
}
/// A conditional format that is cut to another sheet compared with the cells that were there.
#[test]
fn a_rule_that_is_cut_goes_on_looking_at_the_same() {
    let cf = "<conditionalFormatting sqref=\"A1:A6\"><cfRule type=\"expression\" priority=\"1\"><formula>AND(A1&gt;$C$1,A1&lt;B1)</formula></cfRule></conditionalFormatting>";
    let (mut l, mut e) = book([cf, ""], &[]);
    let what = Editor::copy(&l, 0, r("A3:A4"), String::new(), true);
    e.paste(&mut l, 1, r("E8"), &what, false).unwrap();
    assert_eq!(inside(&sheet(&l, &mut e, 1), "formula")[0].replace("&lt;", "<"), "AND(E8>'Uno'!$C$1,E8<'Uno'!B3)");
    assert_eq!(l.sheets[1].conditional[0].ranges, [r("E8:E9")]);
}
/// The filters that each person has of a shared book, and the cells of an XML map, stayed where they were.
#[test]
fn filters_of_each_person_and_cells_of_a_map_follow_their_cells() {
    let views = "<namedSheetViews xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2019/namedsheetviews\" xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><namedSheetView name=\"Mine\" id=\"{0}\"><nsvFilter filterId=\"{1}\" ref=\"A1:C6\" tableId=\"0\"><columnFilter colId=\"0\"/><columnFilter colId=\"2\"/><sortRules><sortRule colId=\"1\"><sortCondition ref=\"B1:B6\"/></sortRule></sortRules></nsvFilter></namedSheetView></namedSheetViews>";
    let map = "<singleXmlCells xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><singleXmlCell id=\"1\" r=\"B8\" connectionId=\"0\"/><singleXmlCell id=\"2\" r=\"C9\" connectionId=\"0\"/></singleXmlCells>";
    let kind = "http://schemas.microsoft.com/office/2019/04/relationships/namedSheetView";
    let (mut l, mut e) = book(["", ""], &[(kind, "xl/namedSheetViews/namedSheetView1.xml", views.into()), ("tableSingleCells", "xl/tables/tableSingleCells1.xml", map.into())]);
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    e.insert(&mut l, 1, Axis2::Rows, 0, 5).unwrap();
    // The first column of the filter goes away, and one of the cells.
    e.insert(&mut l, 0, Axis2::Columns, 0, -1).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 10, -1).unwrap();
    let s = part(&l, &mut e, "xl/namedSheetViews/namedSheetView1.xml");
    assert_eq!((said(&s, "ref"), said(&s, "colId")), (vec!["A3:B8".to_string(), "A3:A8".into()], vec!["1".to_string(), "0".into()]));
    assert_eq!(said(&part(&l, &mut e, "xl/tables/tableSingleCells1.xml"), "r"), ["A10"]);
}
/// A table that is changed keeps how it was sorted, the columns without a button and what is not known of its filter.
#[test]
fn the_sort_and_the_hidden_buttons_of_a_table_outlive_its_changes() {
    let table = "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"T\" displayName=\"T\" ref=\"A1:C6\"><autoFilter ref=\"A1:C6\"><filterColumn colId=\"0\" hiddenButton=\"1\"/><filterColumn colId=\"1\" hiddenButton=\"1\"><customFilters><customFilter operator=\"greaterThan\" val=\"0\"/></customFilters></filterColumn><filterColumn colId=\"2\"><iconFilter iconSet=\"3Arrows\" iconId=\"1\"/></filterColumn></autoFilter><sortState ref=\"A2:C6\"><sortCondition descending=\"1\" ref=\"C2:C6\"/></sortState><tableColumns count=\"3\"><tableColumn id=\"1\" name=\"0\"/><tableColumn id=\"2\" name=\"1\"/><tableColumn id=\"3\" name=\"2\"/></tableColumns></table>";
    let new = |icon: bool| book(["<tableParts count=\"1\"><tablePart r:id=\"p0\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/></tableParts>", ""], &[("table", "xl/tables/table1.xml", if icon { table.into() } else { table.replace("<filterColumn colId=\"2\"><iconFilter iconSet=\"3Arrows\" iconId=\"1\"/></filterColumn>", "") })]);
    let saved = |l: &Workbook, e: &mut Editor| part(l, e, "xl/tables/table1.xml");
    let icon = "<iconFilter iconSet=\"3Arrows\" iconId=\"1\"/>";

    let (mut l, mut e) = new(true);
    e.write(&mut l, 0, vec![(0, 2, "Total".into())]).unwrap();
    let x = saved(&l, &mut e);
    assert_eq!(said(&x, "name"), ["T", "0", "1", "Total"], "{x}");
    assert!(x.contains("<sortState ref=\"A2:C6\"><sortCondition descending=\"1\" ref=\"C2:C6\"/></sortState>"), "{x}");
    assert_eq!((said(&x, "colId"), said(&x, "hiddenButton").len()), (vec!["0".into(), "1".into(), "2".into()], 2), "{x}");
    assert!(x.contains(icon), "{x}");

    // Without its first column.
    let (mut l, mut e) = new(false);
    e.insert(&mut l, 0, Axis2::Columns, 0, -1).unwrap();
    let x = saved(&l, &mut e);
    assert!(x.contains("<filterColumn colId=\"0\" hiddenButton=\"1\"><customFilters>"), "{x}");
    assert_eq!(said(&x, "colId").len(), 1, "{x}");

    // With one more.
    let (mut l, mut e) = new(false);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    let x = saved(&l, &mut e);
    assert_eq!((said(&x, "colId"), said(&x, "hiddenButton").len()), (vec!["0".into(), "2".into()], 2), "{x}");
    assert!(x.contains("<sortState ref=\"A2:D6\">"), "{x}");
}
/// `Jan` could be a column: here it goes between quotes, and Excel writes it without them.
#[test]
fn the_pages_of_a_copied_sheet_are_its_own() {
    let mut q = crate::blank::template("Jan");
    let x = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
    let names = "<definedNames><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">Jan!$A$1:$B$5,'Jan'!$D$1:$E$4</definedName><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">Jan!$A:$A,Jan!$1:$2</definedName></definedNames>";
    q.set("xl/workbook.xml", x.replace("</sheets>", &format!("</sheets>{names}")).into_bytes());
    let (mut l, mut e) = open(q.write().unwrap());
    e.copy_sheet(&mut l, 0).unwrap();
    let x = part(&l, &mut e, "xl/workbook.xml").replace("&apos;", "'");
    let (_, copy) = x.split_once("localSheetId=\"1\"").unwrap();
    assert!(copy.contains("'Jan (2)'!$A$1:$B$5,'Jan (2)'!$D$1:$E$4<") && copy.contains("'Jan (2)'!$A:$A,'Jan (2)'!$1:$2<"), "{x}");
    assert!(!copy.contains("Jan!"), "{x}");
}
/// A filter that says the same columns over and over takes what it is long, not its square.
#[test]
fn a_filter_with_the_same_columns_many_times() {
    let icon = "<iconFilter iconSet=\"3Arrows\" iconId=\"1\"/>";
    let filter = |times: usize| {
        let all: String = (0..times).flat_map(|_| 0..16_000).map(|c| format!("<filterColumn colId=\"{c}\" hiddenButton=\"1\">{icon}</filterColumn>")).collect();
        format!("<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" ref=\"A1:WQJ6\"><autoFilter ref=\"A1:WQJ6\">{all}</autoFilter></table>")
    };
    let time = |times: usize| {
        let x = filter(times);
        let mut a = ooxml::tree::Tree::read(x.as_bytes()).unwrap();
        let g = crate::filter::Filter::read(&a.root.child("autoFilter").unwrap().to_node(), &[]).unwrap();
        let t = testdir::CpuTimer::start();
        let e = g.write(&mut a, "");
        assert_eq!(e.elems().filter(|x| x.attr("hiddenButton").is_some() && x.child("iconFilter").is_some()).count(), 16_000);
        t.elapsed()
    };
    let (one, many) = (time(1), time(12));
    assert!(many.as_secs() < 3, "{one:?} {many:?}");
}
