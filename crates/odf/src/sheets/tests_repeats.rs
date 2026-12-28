//! Rows that repeat: kept once from the ODS to the engine, and back.
use super::tests::{ods, workbook};
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::{Range, Workbook};

const AUTO: &str = r##"<style:style style:name="ce1" style:family="table-cell"><style:table-cell-properties fo:background-color="#ff0000"/></style:style><style:style style:name="ce2" style:family="table-cell"><style:table-cell-properties fo:background-color="#00ff00"/></style:style>"##;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn sheet(rows: &str, after: &str) -> Vec<u8> {
    ods(AUTO, &format!("<table:table table:name=\"H\">{rows}</table:table>{after}"), "", "")
}
fn row(n: u32, cells: &str) -> String {
    format!("<table:table-row table:number-rows-repeated=\"{n}\">{cells}</table:table-row>")
}
fn number(n: u32) -> String {
    format!("<table:table-cell office:value-type=\"float\" office:value=\"{n}\"/>")
}
const GAP: &str = "<table:table-cell table:number-columns-repeated=\"3\"/>";
const TEXT: &str = "<table:table-cell office:value-type=\"string\"><text:p>a &lt;c&gt; &amp;</text:p></table:table-cell>";

fn texts(l: &Workbook, rows: &[u32], cols: u32) -> Vec<String> {
    rows.iter().map(|f| (0..cols).map(|c| l.visible(&l.sheets[0], *f, c)).collect::<Vec<_>>().join("|")).collect()
}

/// 500 bytes that ask for twelve million cells took 620 MB.
#[test]
fn a_million_equal_rows_are_kept_once() {
    let rows = format!("{}{}{}", row(1, &number(1)), row(100_000, &format!("{}{GAP}{TEXT}{}", number(7), number(8))), row(1, &number(2)));
    let o = sheet(&rows, "");
    let x = to_xlsx(&o).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    assert!(x.bytes.len() < 600_000, "{}", x.bytes.len());
    let mut l = workbook(&x.bytes);
    let all = ["1|||||", "7||||a <c> &|8", "7||||a <c> &|8", "7||||a <c> &|8", "2|||||"];
    let rows = [0, 1, 50_000, 100_000, 100_001];
    assert_eq!((texts(&l, &rows, 6), l.sheets[0].num_cells(), l.sheets[0].used), (all.map(String::from).to_vec(), 300_002, (100_002, 6)));

    // Back to ODS it is as short as it was.
    let content = part(&from_xlsx(&x.bytes).unwrap().bytes, "content.xml");
    assert!(content.contains("table:number-rows-repeated=\"100000\"") && content.len() < 10_000, "{}", content.len());

    // Changes in the middle: a value, one deleted before others, a new cell in a gap, a column more.
    let mut e = Editor::new(x.bytes, false).unwrap();
    e.write(&mut l, 0, vec![(50_000, 5, "9".into()), (50_000, 1, "x".into())]).unwrap();
    e.delete(&mut l, 0, Range::read("A50002:E50002").unwrap()).unwrap();
    let changed = ["7||||a <c> &|8", "7|x|||a <c> &|9", "|||||8", "7||||a <c> &|8", "2|||||"];
    let rows = [49_999, 50_000, 50_001, 50_002, 100_001];
    assert_eq!(texts(&l, &rows, 6), changed);
    let saved = e.bytes(&l).unwrap();
    assert_eq!(texts(&workbook(&saved), &rows, 6), changed);
    let again = from_xlsx(&saved).unwrap().bytes;
    assert!(part(&again, "content.xml").len() < 10_000);
    assert_eq!(texts(&workbook(&to_xlsx(&again).unwrap().bytes), &rows, 6), changed);
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(texts(&l, &rows, 6), [all[1], all[1], all[1], all[1], all[4]]);
    e.insert(&mut l, 0, spreadsheet::edit::Axis2::Columns, 4, 1).unwrap();
    assert_eq!(texts(&workbook(&e.bytes(&l).unwrap()), &rows, 7)[1], "7|||||a <c> &|8");
}

/// What cannot be said without a place: arrays, and gaps in a column with a style of its own.
#[test]
fn rows_that_are_written_whole() {
    let columns = "<table:table-column/><table:table-column table:default-cell-style-name=\"ce1\"/><table:table-column/>";
    let rows = row(100, &format!("{}<table:table-cell/><table:table-cell table:style-name=\"ce2\" office:value-type=\"float\" office:value=\"5\"/>", number(3)));
    let l = workbook(&to_xlsx(&sheet(&format!("{columns}{rows}"), "")).unwrap().bytes);
    let h = &l.sheets[0];
    assert_eq!(texts(&l, &[0, 99, 100], 3), ["3||5", "3||5", "||"]);
    assert!(h.style(60, 1) != 0 && h.style(500, 1) == 0 && h.style(60, 2) != h.style(60, 1));
    let array = row(40, "<table:table-cell/><table:table-cell table:number-matrix-columns-spanned=\"1\" table:number-matrix-rows-spanned=\"1\" table:formula=\"of:=SUM([.A1:.A3]*2)\" office:value-type=\"float\" office:value=\"0\"/>");
    let x = to_xlsx(&sheet(&array, "")).unwrap().bytes;
    assert!(part(&x, "xl/worksheets/sheet1.xml").contains("ref=\"B40:B40\""));
    // Formulas are repeated as they are written, each one in its cell.
    let l = workbook(&to_xlsx(&sheet(&row(40, &format!("{}<table:table-cell table:formula=\"of:=[.$A$1]+1\" office:value-type=\"float\" office:value=\"4\"/>", number(3))), "")).unwrap().bytes);
    assert_eq!((l.sheets[0].formula(39, 1).as_deref(), l.sheets[0].formula(20, 1).as_deref()), (Some("$A$1+1"), Some("$A$1+1")));
}

/// LibreOffice gives a column the format that most of its cells have, and leaves out the rows
/// below: a table with borders is not a column with borders. A whole one says all its rows.
#[test]
fn the_format_of_a_column_ends_with_its_rows() {
    let column = "<table:table-column table:number-columns-repeated=\"2\" table:default-cell-style-name=\"ce1\"/>";
    let rows = format!("{}{}", row(3, &format!("{}<table:table-cell/>", number(3))), row(1, "<table:table-cell table:number-columns-repeated=\"2\"/>"));
    let fills = |b: &[u8]| {
        let l = workbook(&to_xlsx(b).unwrap().bytes);
        [(0, 0), (2, 1), (3, 0), (3, 1), (4, 0), (900_000, 1), (0, 2)].map(|(f, c)| l.sheets[0].style(f, c) != 0)
    };
    assert_eq!(fills(&sheet(&format!("{column}{rows}"), "")), [true, true, true, true, false, false, false]);
    let whole = sheet(&format!("{column}{rows}{}", row(1_048_572, "<table:table-cell table:number-columns-repeated=\"2\"/>")), "");
    assert_eq!(fills(&whole), [true, true, true, true, true, true, false]);
    // And that is how it is written, also in the rows with fewer cells than that.
    let o = from_xlsx(&to_xlsx(&whole).unwrap().bytes).unwrap().bytes;
    let t = part(&o, "content.xml");
    assert!(t.contains("table:number-rows-repeated=\"1048573\"><table:table-cell table:number-columns-repeated=\"2\"/>"), "{t}");
    assert_eq!(fills(&o), [true, true, true, true, true, true, false]);
}

/// Rows of five numbers under a hundred columns with a format: the empty ones are not cells of each
/// row when the columns say it already, and never without a limit.
#[test]
fn long_tables_with_formatted_columns_stay_small() {
    let rows: String = (0..20_000).map(|i| format!("<table:table-row>{}<table:table-cell table:number-columns-repeated=\"95\"/></table:table-row>", number(i).repeat(5))).collect();
    let column = "<table:table-column table:number-columns-repeated=\"100\" table:default-cell-style-name=\"ce1\"/>";
    let end = row(1_048_576 - 20_000, "<table:table-cell table:number-columns-repeated=\"100\"/>");
    let cells = |b: &[u8]| {
        let x = to_xlsx(b).unwrap().bytes;
        let l = workbook(&x);
        (part(&x, "xl/worksheets/sheet1.xml").matches("<c ").count(), l.sheets[0].style(19_999, 99) != 0, l.sheets[0].style(900_000, 99) != 0)
    };
    let whole = sheet(&format!("{column}{rows}{end}"), "");
    assert_eq!(cells(&whole), (100_000, true, true));
    // Ours, also without its last rows, as they were written until 0.5.0.
    let mut q = Package::from_bytes(sheet(&format!("{column}{rows}"), "")).unwrap();
    q.set("meta.xml", b"<office:document-meta><meta:generator>RustyOffice</meta:generator></office:document-meta>".to_vec());
    assert_eq!(cells(&q.write().unwrap()), (100_000, true, true));
    // Too many to give each one its format: the columns keep it.
    let (n, inside, _) = cells(&sheet(&format!("{column}{rows}"), ""));
    assert!(n < 700_000 && inside, "{n}");
}

/// LibreOffice names the style of a condition as it is seen, not as it is kept.
#[test]
fn styles_of_conditions_by_the_name_people_see() {
    let style = "<style:style style:name=\"Bad_5f_1\" style:display-name=\"Bad_1\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffc7ce\"/></style:style>";
    let rule = "<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address=\"H.A1:H.A3\"><calcext:condition calcext:apply-style-name=\"Bad_1\" calcext:value=\"=3\" calcext:base-cell-address=\"H.A1\"/></calcext:conditional-format></calcext:conditional-formats>";
    let b = ods(AUTO, &format!("<table:table table:name=\"H\">{}{rule}</table:table>", row(3, &number(3))), style, "");
    let s = part(&to_xlsx(&b).unwrap().bytes, "xl/styles.xml").to_lowercase();
    assert!(s.contains("ffc7ce"), "{s}");
}

/// The header of a table and the source of a pivot table in the middle of the copies.
#[test]
fn tables_over_the_copies() {
    let table = "<table:database-ranges><table:database-range table:name=\"T\" table:target-range-address=\"H.A30:H.E90\" table:display-filter-buttons=\"true\"/></table:database-ranges>";
    let x = to_xlsx(&sheet(&row(200, &format!("{TEXT}{GAP}{}", number(6))), table)).unwrap().bytes;
    let t = part(&x, "xl/tables/table1.xml");
    assert!(t.contains("name=\"a &lt;c&gt; &amp;\"") && t.contains("name=\"6\""), "{t}");
}

/// Equal rows are one in the ODS, except where something over them has its place.
#[test]
fn equal_rows_with_something_over_them() {
    let x = to_xlsx(&sheet(&row(60, &format!("{}{}", number(1), number(2))), "")).unwrap().bytes;
    let (mut l, mut e) = (workbook(&x), Editor::new(x, false).unwrap());
    e.merge(&mut l, 0, Range::read("D10:E12").unwrap()).unwrap();
    e.set_comment(&mut l, 0, (20, 0), Some("note".into())).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
    let back = workbook(&to_xlsx(&o).unwrap().bytes);
    let h = &back.sheets[0];
    assert_eq!((h.merged.clone(), h.comments.keys().copied().collect::<Vec<_>>(), h.used), (l.sheets[0].merged.clone(), vec![(20, 0)], (60, 2)));
    let all: Vec<u32> = (0..61).collect();
    assert_eq!(texts(&back, &all, 3), texts(&l, &all, 3));
    assert!(part(&o, "content.xml").matches("<table:table-row").count() < 12);
}

/// Written by something that leaves the values to whoever opens it.
#[test]
fn formulas_never_computed() {
    let rows = row(1, &format!("{}<table:table-cell table:formula=\"of:=[.A1]*2\"/><table:table-cell table:formula=\"of:=[.A1]*3\" office:value-type=\"string\" office:string-value=\"\"/>", number(21)));
    let l = workbook(&to_xlsx(&sheet(&rows, "")).unwrap().bytes);
    assert_eq!(texts(&l, &[0], 3), ["21|42|"]);
}

/// The errors that only the engine has are the same after saving.
#[test]
fn the_newer_errors_come_back() {
    for (e, said) in ["#CALC!", "#SPILL!", "#GETTING_DATA", "#BUSY!", "#CONNECT!", "#PYTHON!", "#OF_TOMORROW!"].map(|e| (e, e)).into_iter().chain([("1+1", "#VALUE!")]) {
        let mut q = Package::from_bytes(to_xlsx(&sheet(&row(1, &number(1)), "")).unwrap().bytes).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let a = s[..s.find("<v>").unwrap()].rfind("<c").unwrap();
        let b = a + s[a..].find("</c>").unwrap();
        q.set("xl/worksheets/sheet1.xml", format!("{}<c r=\"A1\" t=\"e\"><v>{e}</v>{}", &s[..a], &s[b..]).into_bytes());
        let x = to_xlsx(&from_xlsx(&q.write().unwrap()).unwrap().bytes).unwrap().bytes;
        assert!(part(&x, "xl/worksheets/sheet1.xml").contains(&format!("<v>{said}</v>")), "{}", part(&x, "xl/worksheets/sheet1.xml"));
    }
}

/// What says nothing to ODF and has no value is still what somebody wrote.
#[test]
fn a_formula_that_cannot_be_written_stays_as_text() {
    let x = to_xlsx(&sheet(&row(1, &number(1)), "")).unwrap().bytes;
    let mut q = Package::from_bytes(x).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let (a, b) = (s.find("<v>").unwrap(), s.find("</v>").unwrap() + 4);
    q.set("xl/worksheets/sheet1.xml", format!("{}<f>[</f>{}", &s[..a], &s[b..]).into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap();
    assert_eq!(o.warnings.len(), 1);
    let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(l.visible(&l.sheets[0], 0, 0), "=[");
}

/// And here it is still that formula, seen in the language of whoever opens it.
#[test]
fn a_formula_that_cannot_be_written_opens_as_it_was() {
    let b = spreadsheet::blank::template("H").write().unwrap();
    let mut l = workbook(&b);
    let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "=1+1".into()), (1, 0, "=1+2".into())]).unwrap();
    // Nobody can type them, but a file may bring them, with no value.
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let s = s.replace("<f>1+1</f><v>2</v>", "<f>SUM(_xlfn.ANCHORARRAY(re)-5,B'  2 &lt;d'accord )</f>").replace("<f>1+2</f><v>3</v>", "<f>SUM(B'x y')</f>");
    assert!(s.contains("accord") && s.contains("x y"));
    q.set("xl/worksheets/sheet1.xml", s.into_bytes());
    let x = q.write().unwrap();
    let l = workbook(&x);
    let seen = |l: &spreadsheet::Workbook| [0, 1].map(|f| (l.visible(&l.sheets[0], f, 0), l.edit_text(&l.sheets[0], f, 0)));
    let before = seen(&l);
    assert!(before[0].0.contains("re#"), "{before:?}");
    let o = from_xlsx(&x).unwrap().bytes;
    assert_eq!(seen(&workbook(&to_xlsx(&o).unwrap().bytes)), before);
    // Written by somebody else since then, what counts is the text.
    let mut q = Package::from_bytes(o).unwrap();
    let s = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(s.contains("<text:p>=SUM("));
    q.set("content.xml", s.replace("<text:p>=SUM(", "<text:p>Nota (").into_bytes());
    let l = workbook(&to_xlsx(&q.write().unwrap()).unwrap().bytes);
    assert!(l.visible(&l.sheets[0], 0, 0).starts_with("Nota ("));
}

/// An XLSX of `n` sheets, each with a drawing of its own with `times` pictures, all the same one.
fn same_picture(n: usize, times: usize, bytes: usize) -> Vec<u8> {
    use std::fmt::Write;
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut q = spreadsheet::blank::template("H1");
    let mut picture = render::image_write::png(&[90; 4 * 2 * 3], 4, 2, image::ExtendedColorType::Rgb8).unwrap();
    picture.resize(bytes, 0);
    q.set("xl/media/image1.png", picture);
    let text = |q: &mut ooxml::Package, p: &str| String::from_utf8(q.part(p).unwrap()).unwrap();
    let sheet = text(&mut q, "xl/worksheets/sheet1.xml").replace("</worksheet>", &format!("<drawing xmlns:r=\"{R}\" r:id=\"d\"/></worksheet>"));
    let (mut list, mut wb, mut kinds) = (String::new(), String::new(), String::from("<Default Extension=\"png\" ContentType=\"image/png\"/>"));
    let one = format!("<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"900000\" cy=\"900000\"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"Logo\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"i\"/></xdr:blipFill><xdr:spPr/></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>");
    for i in 1..=n {
        q.set(&format!("xl/worksheets/sheet{i}.xml"), sheet.clone().into_bytes());
        q.set(&format!("xl/worksheets/_rels/sheet{i}.xml.rels"), format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"d\" Type=\"{R}/drawing\" Target=\"../drawings/drawing{i}.xml\"/></Relationships>").into_bytes());
        q.set(&format!("xl/drawings/drawing{i}.xml"), format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{R}\">{}</xdr:wsDr>", one.repeat(times)).into_bytes());
        q.set(&format!("xl/drawings/_rels/drawing{i}.xml.rels"), format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"i\" Type=\"{R}/image\" Target=\"../media/image1.png\"/></Relationships>").into_bytes());
        let _ = write!(kinds, "<Override PartName=\"/xl/drawings/drawing{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>");
        if i > 1 {
            let _ = write!(kinds, "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
            let _ = write!(list, "<sheet name=\"H{i}\" sheetId=\"{}\" r:id=\"own{i}\" xmlns:r=\"{R}\"/>", i + 50);
            let _ = write!(wb, "<Relationship Id=\"own{i}\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>");
        }
    }
    for (p, end, more) in [("xl/workbook.xml", "</sheets>", list), ("xl/_rels/workbook.xml.rels", "</Relationships>", wb), ("[Content_Types].xml", "</Types>", kinds)] {
        let s = text(&mut q, p).replace(end, &(more + end));
        q.set(p, s.into_bytes());
    }
    q.write().unwrap()
}
/// A picture that many drawings show is in memory, and in the ODS, once: a file of a few KB does
/// not take gigabytes, and in the ODS none is missing.
#[test]
fn the_same_picture_in_many_drawings() {
    let b = same_picture(60, 3, 10 << 20);
    assert!(b.len() < 1 << 20, "{}", b.len());
    let t = testdir::CpuTimer::start();
    let l = workbook(&b);
    let all: Vec<_> = l.sheets.iter().flat_map(|h| &h.objects).filter_map(|o| match &o.content {
        spreadsheet::Content::Image(p) => Some(&p.data),
        _ => None,
    }).collect();
    let mut different: Vec<_> = all.iter().map(|d| std::sync::Arc::as_ptr(d)).collect();
    different.sort_unstable();
    different.dedup();
    println!("{} shown, {} in memory, {:?}", all.len(), different.len(), t.elapsed());
    let o = from_xlsx(&b).unwrap();
    let mut q = ooxml::Package::from_bytes(o.bytes.clone()).unwrap();
    let kept = q.names().filter(|n| n.to_lowercase().starts_with("pictures/")).count();
    let frames = String::from_utf8(q.part("content.xml").unwrap()).unwrap().matches("<draw:image ").count();
    println!("ods: {frames} shown, {kept} files, {} bytes, {:?}, {:?}", o.bytes.len(), o.warnings, t.elapsed());
    assert_eq!((all.len(), different.len()), (180, 1));
    assert_eq!((frames, kept), (180, 1));
}

/// A format up to the last column is the one of the row, but not of the empty cells before it.
#[test]
fn the_cells_before_a_format_up_to_the_end_do_not_have_it() {
    const RED: u32 = 0xff0000;
    const GREEN: u32 = 0x00ff00;
    let cell = |style: &str, n: u32| {
        let style = if style.is_empty() { String::new() } else { format!(" table:style-name=\"{style}\"") };
        format!("<table:table-cell{style} table:number-columns-repeated=\"{n}\"/>")
    };
    let column = |style: &str, n: u32| format!("<table:table-column table:default-cell-style-name=\"{style}\" table:number-columns-repeated=\"{n}\"/>");
    let plain = column("Default", 16_384);
    let green = column("Default", 1) + &column("ce2", 2) + &column("Default", 16_381);
    let one_by_one = "<table:table-cell/><table:table-cell/><table:table-cell/>".to_string();
    // Columns, the three cells before, those with the format and where they end, and what A, B and C have.
    let none = [None; 3];
    let some = [
        (&plain, one_by_one.clone(), 16_384, none),
        (&plain, cell("", 3), 16_384, none),
        (&plain, cell("Default", 3), 16_384, none),
        (&plain, cell("ce2", 3), 16_384, [Some(GREEN); 3]),
        (&plain, cell("ce2", 1) + &cell("", 1) + &cell("Default", 1), 16_384, [Some(GREEN), None, None]),
        (&green, one_by_one, 16_384, [None, Some(GREEN), Some(GREEN)]),
        (&green, cell("", 3), 16_384, [None, Some(GREEN), Some(GREEN)]),
        (&green, cell("", 1) + &cell("Default", 1) + &cell("", 1), 16_384, [None, None, Some(GREEN)]),
        (&plain, cell("", 3), 900, none),
        (&green, cell("", 3), 900, [None, Some(GREEN), Some(GREEN)]),
    ];
    for (k, (columns, before, end, first)) in some.into_iter().enumerate() {
        let after = if end < 16_384 { cell("", 16_384 - end) } else { String::new() };
        let rows = format!("{columns}{}{}{}", row(1, &number(1)), row(1, &format!("{before}{}{}{after}", cell("ce1", 1), cell("ce1", end - 4))), row(1, &number(2)));
        let x = to_xlsx(&sheet(&rows, "")).unwrap();
        let again = to_xlsx(&from_xlsx(&x.bytes).unwrap().bytes).unwrap();
        for b in [x.bytes, again.bytes] {
            let l = workbook(&b);
            let fill = |c: u32| l.styles.style(l.sheets[0].style(1, c)).fill.map(|c| c & 0xffffff);
            assert_eq!([0, 1, 2].map(fill), first, "{k}");
            assert_eq!([3, 4, end - 1].map(fill), [Some(RED); 3], "{k}");
            assert_eq!(fill(16_383), (end == 16_384).then_some(RED), "{k}");
        }
    }
    // As many as those of a sheet of LibreOffice of before.
    let rows = format!("{plain}{}", row(1, &format!("{}{}", cell("", 1000), cell("ce1", 15_384))));
    let l = workbook(&to_xlsx(&sheet(&rows, "")).unwrap().bytes);
    let fill = |c: u32| l.styles.style(l.sheets[0].style(0, c)).fill.map(|c| c & 0xffffff);
    assert_eq!([0, 500, 999, 1000, 16_383].map(fill), [None, None, None, Some(RED), Some(RED)]);
}
