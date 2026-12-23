//! Pictures, charts, conditional formats and validations of an .xls. The workbook is written by
//! `tests/fixtures/objects.py` and LibreOffice.
use super::*;
use spreadsheet::Content;

const OBJECTS: &[u8] = include_bytes!("../../tests/fixtures/objects.xls");

fn package(b: &[u8]) -> ooxml::Package {
    ooxml::Package::from_bytes(b.to_vec()).unwrap()
}
fn part(q: &mut ooxml::Package, n: &str) -> String {
    String::from_utf8(q.part(n).unwrap()).unwrap()
}

#[test]
fn everything_drawn_gets_through() {
    let c = to_xlsx(OBJECTS).unwrap();
    assert_eq!(c.warnings, ["las formas libres se ven como rectángulos"]);
    let mut q = package(&c.bytes);
    let l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let o = &l.sheets[0].objects;
    let charts: Vec<_> = o.iter().filter_map(|o| if let Content::Chart(g) = &o.content { Some(g) } else { None }).collect();
    assert_eq!(charts.iter().map(|g| g.title.as_deref().unwrap_or("")).collect::<Vec<_>>(), ["Bars", "Stacked", "Lines", "Pie", "Points", "Area"]);
    assert_eq!(charts[0].y.title.as_deref(), Some("Units"));
    assert_eq!((charts[0].y.min, charts[0].y.max), (Some(0.), Some(40.)));
    let pictures: Vec<_> = o.iter().filter_map(|o| if let Content::Image(b) = &o.content { Some(b) } else { None }).collect();
    assert_eq!(pictures.len(), 1);
    assert!(pictures[0].starts_with(b"\x89PNG"));
    let texts: Vec<_> = o.iter().filter_map(|o| if let Content::Shape(s) = &o.content { Some((s.text.as_str(), s.fill)) } else { None }).collect();
    assert_eq!(texts, [("Oval text", Some(0xCCE5FF)), ("Go", Some(0xCCE5FF))]);
}

#[test]
fn chart_details() {
    let c = to_xlsx(OBJECTS).unwrap();
    let mut q = package(&c.bytes);
    let bars = part(&mut q, "xl/charts/chart1.xml");
    for x in ["<c:f>Data!$B$2:$B$5</c:f>", "<c:v>30</c:v>", "<c:v>Apr</c:v>", "4472C4", "<c:showVal val=\"1\"/>", "<c:gapWidth val=\"80\"/>", "formatCode=\"0.00\"", "<c:majorUnit val=\"10\"/>", "<c:legendPos val=\"b\"/>"] {
        assert!(bars.contains(x), "{x}: {bars}");
    }
    let stacked = part(&mut q, "xl/charts/chart2.xml");
    assert!(stacked.contains("<c:barDir val=\"bar\"/><c:grouping val=\"stacked\"/>") && stacked.contains("<c:overlap val=\"100\"/>"));
    let lines = part(&mut q, "xl/charts/chart3.xml");
    assert!(lines.contains("<c:trendlineType val=\"linear\"/><c:dispRSqr val=\"1\"/>"));
    assert_eq!(lines.matches("<c:ser>").count(), 2, "a trend is not a series");
    assert!(part(&mut q, "xl/charts/chart5.xml").contains("<c:xVal>"));
}

#[test]
fn rules_of_the_cells() {
    let c = to_xlsx(OBJECTS).unwrap();
    let mut q = package(&c.bytes);
    let x = part(&mut q, "xl/worksheets/sheet1.xml");
    for t in [
        "<cfRule type=\"cellIs\" operator=\"greaterThan\" stopIfTrue=\"1\" dxfId=\"0\" priority=\"1\"><formula>14</formula>",
        "<formula>B2&lt;$C2</formula>",
        "errorTitle=\"Oops\" error=\"Pick one\" promptTitle=\"Hint\" prompt=\"Yes or no\" sqref=\"A8:A10\"><formula1>&quot;Yes,No,Maybe&quot;</formula1></dataValidation>",
        "<formula1>1</formula1><formula2>10</formula2>",
        "<formula1>$A$2:$A$5</formula1></dataValidation>",
    ] {
        assert!(x.contains(t), "{t}: {x}");
    }
    let s = part(&mut q, "xl/styles.xml");
    assert!(s.contains("<dxfs count=\"2\">") && s.contains("<bgColor rgb=\"FFFFC7CE\"/>") && s.contains("<color rgb=\"FF9C0006\"/>"), "{s}");
}

#[test]
fn pieces_and_sizes_that_lie() {
    // An array says it has more points than it has, and a chart opens levels without end.
    let l = Workbook { biff8: true, palette: PALETTE.to_vec(), ..Default::default() };
    let mut w = vec![];
    for _ in 0..10_000 {
        w.extend_from_slice(&[0x02, 0x10, 0, 0, 0x33, 0x10, 0, 0]);
    }
    let c = chart::read(&l, &mut Records::new(&w)).unwrap();
    assert!(c.xml(&l).ends_with("</c:chartSpace>"));
    assert!(chart::read(&l, &mut Records::new(&[])).is_none());
    assert!(rules::validation(&l, &[0xFF; 40]).is_none());
    let mut r = rules::Conditional::default();
    r.start(&[0xFF; 14]);
    assert!(r.rule(&mut l.clone(), &[1, 1, 0xFF, 0xFF, 0xFF, 0xFF]).is_none());
}

#[test]
fn a_chart_that_shows_what_is_hidden() {
    let l = Workbook { biff8: true, palette: PALETTE.to_vec(), ..Default::default() };
    for (flags, seen) in [(0x0A, "1"), (0x08, "0")] {
        // Chart, begin, ShtProps, end.
        let w = [&[0x02, 0x10, 0, 0, 0x33, 0x10, 0, 0, 0x44, 0x10, 4, 0, flags, 0, 0, 0, 0x34, 0x10, 0, 0][..], &[0x0A, 0, 0, 0]].concat();
        let x = chart::read(&l, &mut Records::new(&w)).unwrap().xml(&l);
        assert!(x.contains(&format!("<c:plotVisOnly val=\"{seen}\"/>")), "{flags}: {x}");
    }
}
