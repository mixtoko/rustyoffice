//! .xlsb written record by record (`tests/fixtures/generate_xlsb.py`): it is translated and what
//! `spreadsheet` sees is checked.
use ooxml::Package;
use spreadsheet::Workbook;

const MIXED: &[u8] = include_bytes!("fixtures/mixed.xlsb");

fn open(b: &[u8]) -> (Workbook, Package, Vec<String>) {
    let c = binary::xlsb::to_xlsx(b).expect("se traduce");
    let mut q = Package::from_bytes(c.bytes).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).expect("hoja lo lee");
    (l, q, c.warnings)
}

#[test]
fn values_and_formats() {
    assert!(binary::xlsb::is_xlsb(MIXED));
    let (l, _, warnings) = open(MIXED);
    assert!(warnings.is_empty(), "{warnings:?}");
    let n: Vec<(&str, bool)> = l.sheets.iter().map(|h| (h.name.as_str(), h.hidden)).collect();
    assert_eq!(n, [("Datos", false), ("Hoja dos", false), ("Oculta", true)]);
    let h = &l.sheets[0];
    let v = |f, c| l.visible(h, f, c);
    assert_eq!((v(0, 0), v(1, 0), v(1, 1)), ("Título combinado".into(), "Texto con rojo dentro".into(), " espacios & <signos> ".into()));
    assert_eq!((v(1, 3), v(1, 4), v(6, 0)), ("En la celda".into(), "suelta".into(), "Año, ñandú, €".into()));
    assert_eq!((v(2, 0), v(2, 1), v(2, 2)), ("12".into(), "-1.234,56\u{a0}€".replace('\u{a0}', " "), "3,14159".into()));
    assert_eq!((v(2, 3), v(2, 5), v(2, 6)), ("15/03/2023".into(), "VERDADERO".into(), "#¡DIV/0!".into()));
    assert_eq!((v(3, 3), v(4, 2), v(5, 3)), ("sí \"x\"".into(), "14".into(), "ab".into()));
}

#[test]
fn parts_and_formulas() {
    let (_, mut q, _) = open(MIXED);
    // Nothing binary is left, and what was XML is as it was.
    assert!(!q.names().any(|n| n.ends_with(".bin")), "{:?}", q.names().collect::<Vec<_>>());
    let part = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let mut old = Package::from_bytes(MIXED.to_vec()).unwrap();
    for n in ["xl/drawings/drawing1.xml", "xl/media/image1.png", "xl/drawings/vmlDrawing1.vml"] {
        assert_eq!(q.part(n).unwrap(), old.part(n).unwrap());
    }
    let s = part(&mut q, "xl/worksheets/sheet1.xml");
    for x in [
        "<c r=\"B5\"><f>A5*2</f><v>4</v></c>",
        "<f>IF($A$4&gt;0,&quot;sí &quot;&quot;x&quot;&quot;&quot;,'Hoja dos'!A1&amp;Total)</f>",
        "<f t=\"array\" ref=\"C5\">SUM(A4:A6*{1;2;3})</f>",
        "<f>SUM(A:A)&gt;10</f>",
        "<f>_xlfn.CONCAT(&quot;a&quot;,&quot;b&quot;)</f>",
        "<mergeCell ref=\"A1:C1\"/>",
        "<pane xSplit=\"1\" ySplit=\"2\" topLeftCell=\"B3\" activePane=\"bottomRight\" state=\"frozen\"/>",
        "<autoFilter ref=\"A2:E7\"/>",
        "<hyperlink ref=\"A7\" r:id=\"rId1\" tooltip=\"Ir a la web\"/>",
        "<drawing r:id=\"rId2\"/><legacyDrawing r:id=\"rId3\"/></worksheet>",
    ] {
        assert!(s.contains(x), "{x}\n{s}");
    }
    let w = part(&mut q, "xl/workbook.xml");
    assert!(w.contains("<definedName name=\"Total\">Datos!$B$6</definedName><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">Datos!$A$1:$G$21</definedName></definedNames>"), "{w}");
    let c = part(&mut q, "xl/comments1.xml");
    assert!(c.contains("<author>Ana</author>") && c.contains("<comment ref=\"A3\" authorId=\"0\">") && c.contains("Ojo con esto"), "{c}");
    let r = q.relationships("xl/worksheets/sheet1.xml");
    assert_eq!((r.len(), r["rId4"].target.as_str()), (4, "xl/comments1.xml"));
    assert!(!part(&mut q, "[Content_Types].xml").contains("ms-excel"));
}

/// Corrupted variants: no panics or hangs, and whatever comes out is well formed.
#[test]
fn broken_files() {
    let mut s = 0x1234_5678_9ABC_DEF1u64;
    let mut random = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let names = ["xl/workbook.bin", "xl/styles.bin", "xl/sharedStrings.bin", "xl/worksheets/sheet1.bin", "xl/worksheets/sheet1.bin", "xl/comments1.bin"];
    let t = std::time::Instant::now();
    for _ in 0..1500 {
        let mut q = Package::from_bytes(MIXED.to_vec()).unwrap();
        for _ in 0..1 + random() % 3 {
            let n = names[random() as usize % names.len()];
            let mut b = q.part(n).unwrap();
            for _ in 0..1 + random() % 6 {
                let i = random() as usize % b.len();
                b[i] = match random() % 4 {
                    0 => 0xFF,
                    1 => 0,
                    _ => random() as u8,
                };
            }
            if random() % 10 == 0 {
                b.truncate(random() as usize % b.len());
            }
            b.push(0);
            q.set(n, b);
        }
        if let Ok(c) = binary::xlsb::to_xlsx(&q.write().unwrap()) {
            let mut q = Package::from_bytes(c.bytes).unwrap();
            for n in q.names().filter(|n| n.ends_with(".xml") || n.ends_with(".rels")).map(String::from).collect::<Vec<_>>() {
                q.xml(&n).unwrap_or_else(|e| panic!("{n}: {e}"));
            }
        }
    }
    assert!(t.elapsed().as_secs() < 60);
}

/// The links and drawings of a damaged file whose relationships are not there: Excel would not
/// open what pointed to them.
#[test]
fn relationships_that_are_missing_are_not_written() {
    testdir::package::check("whole", &binary::xlsb::to_xlsx(MIXED).unwrap().bytes);
    let mut q = Package::from_bytes(MIXED.to_vec()).unwrap();
    q.set("xl/worksheets/_rels/sheet1.bin.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    let b = binary::xlsb::to_xlsx(&q.write().unwrap()).unwrap().bytes;
    testdir::package::check("without relationships", &b);
    let l = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(l.sheets.len(), 3);
}

/// As many links as Excel allows in a sheet, each with a relationship of its own.
#[test]
fn a_sheet_full_of_links() {
    const N: u32 = 65_530;
    let mut q = Package::from_bytes(MIXED.to_vec()).unwrap();
    let mut b = q.part("xl/worksheets/sheet1.bin").unwrap();
    let mut rels = String::from("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for i in 0..N {
        b.extend([0xEE, 3, 44]);
        [i, i, 0, 0, 6].iter().for_each(|n| b.extend(n.to_le_bytes()));
        format!("r{i:05}").encode_utf16().for_each(|u| b.extend(u.to_le_bytes()));
        b.extend([0; 12]);
        rels += &format!("<Relationship Id=\"r{i:05}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"http://x/{i}\" TargetMode=\"External\"/>");
    }
    q.set("xl/worksheets/sheet1.bin", b);
    q.set("xl/worksheets/_rels/sheet1.bin.rels", (rels + "</Relationships>").into_bytes());
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let b = binary::xlsb::to_xlsx(&b).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 4, "{:?}", t.elapsed());
    let x = String::from_utf8(Package::from_bytes(b).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert_eq!(x.matches(" r:id=\"r0").count() + x.matches(" r:id=\"r1").count(), 20_000);
    assert!(x.contains(&format!(" r:id=\"r{}\"", N - 1)));
}

/// A formula that cannot be translated keeps its value, and it is told.
#[test]
fn formulas_that_are_lost_are_told() {
    let mut q = Package::from_bytes(MIXED.to_vec()).unwrap();
    let mut b = q.part("xl/worksheets/sheet1.bin").unwrap();
    // The function of =SUM(B4:B6), by another number that none has.
    let sum = [0x25, 3, 0, 0, 0, 5, 0, 0, 0, 1, 0xC0, 1, 0xC0, 0x42, 1, 4, 0];
    let i = b.windows(sum.len()).position(|w| w == sum).unwrap();
    b[i + 16] = 0x70;
    q.set("xl/worksheets/sheet1.bin", b);
    let (l, _, warnings) = open(&q.write().unwrap());
    assert_eq!(l.visible(&l.sheets[0], 3, 2), "12");
    assert_eq!(warnings, ["1 fórmulas no se pudieron traducir y se quedan como valor"]);
}

/// With more records after the one of the filter of the first sheet.
fn with_filters(v: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut q = Package::from_bytes(MIXED.to_vec()).unwrap();
    let b = q.part("xl/worksheets/sheet1.bin").unwrap().to_vec();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        let from = i;
        let mut t = b[i] as u16;
        i += 1;
        if t & 0x80 != 0 {
            t = t & 0x7F | (b[i] as u16) << 7;
            i += 1;
        }
        let (mut n, mut k) = (0usize, 0);
        loop {
            n |= ((b[i] & 0x7F) as usize) << (7 * k);
            (i, k) = (i + 1, k + 1);
            if b[i - 1] & 0x80 == 0 {
                break;
            }
        }
        i += n;
        // There is only one page setup: the new one.
        if t != 478 || v.iter().all(|x| x.0 != 478) {
            o.extend(&b[from..i]);
        }
        if t == 161 {
            for (t, d) in v {
                o.extend([*t as u8 | 0x80, (*t >> 7) as u8, d.len() as u8]);
                o.extend(d);
            }
        }
    }
    q.set("xl/worksheets/sheet1.bin", o);
    q.write().unwrap()
}
fn wide(s: &str) -> Vec<u8> {
    let u: Vec<u16> = s.encode_utf16().collect();
    [(u.len() as u32).to_le_bytes().to_vec(), u.iter().flat_map(|c| c.to_le_bytes()).collect()].concat()
}

#[test]
fn what_the_filter_lets_through() {
    let column = |n: u8| (163, vec![n, 0, 0, 0, 0, 0]);
    let end = (164, vec![]);
    let records = [
        column(0), (165, vec![1, 0, 0, 0, 0, 0, 0, 0]), (167, wide("a & b")), (167, wide("_x0041_")), (166, vec![]), end.clone(),
        column(1), (172, vec![0; 4]), (174, [vec![4, 6], (-1.5f64).to_le_bytes().to_vec()].concat()), (174, [vec![6, 5], vec![0; 8], wide("x*")].concat()), (173, vec![]), end.clone(),
        column(2), (170, [vec![2], 25f64.to_le_bytes().to_vec(), vec![0; 8]].concat()), end.clone(),
    ];
    let (l, mut q, warnings) = open(&with_filters(&records));
    assert!(warnings.is_empty(), "{warnings:?}");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let f = "<autoFilter ref=\"A2:E7\"><filterColumn colId=\"0\"><filters blank=\"1\"><filter val=\"a &amp; b\"/><filter val=\"_x005F_x0041_\"/></filters></filterColumn>\
        <filterColumn colId=\"1\"><customFilters and=\"1\"><customFilter operator=\"greaterThanOrEqual\" val=\"-1.5\"/><customFilter operator=\"notEqual\" val=\"x*\"/></customFilters></filterColumn>\
        <filterColumn colId=\"2\"><top10 top=\"0\" percent=\"1\" val=\"25\"/></filterColumn></autoFilter>";
    assert!(s.contains(f), "{s}");
    assert_eq!(l.sheets[0].filter.as_ref().map(|f| f.criteria.len()), Some(3));
    // With "or"; and blanks that are asked for together with something else cannot be said.
    let custom = |any: u8| [column(1), (172, vec![any, 0, 0, 0]), (174, [vec![12, 2], vec![0; 8]].concat()), (174, [vec![4, 2], 3f64.to_le_bytes().to_vec()].concat()), (173, vec![]), end.clone()];
    let (_, mut q, warnings) = open(&with_filters(&custom(1)));
    assert!(warnings.is_empty(), "{warnings:?}");
    let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(x.contains("<filterColumn colId=\"1\"><filters blank=\"1\"><filter val=\"3\"/></filters></filterColumn></autoFilter>"), "{x}");
    let (_, mut q, warnings) = open(&with_filters(&custom(0)));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap().contains("filterColumn"));
    // One by colour: it is said, and the others come.
    let (_, mut q, warnings) = open(&with_filters(&[&[column(3), (168, vec![0; 8]), end.clone(), (166, vec![]), (165, vec![0; 8])][..], &records].concat()));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains(f), "{s}");
}

/// Whether the comments are printed, and where, as the page setup says it.
#[test]
fn where_the_comments_are_printed() {
    let setup = |flags: u16| {
        let mut d: Vec<u8> = [9u32, 100, 600, 600, 1, 1, 1, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
        d.extend(flags.to_le_bytes());
        d.extend([0; 4]);
        let (l, mut q, _) = open(&with_filters(&[(478, d)]));
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let p = &l.sheets[0].print;
        let says = s.split("cellComments=\"").nth(1).and_then(|s| s.split('"').next()).map(String::from);
        (says, p.comments, p.notes_in_place)
    };
    assert_eq!(setup(0), (None, false, false));
    // Without the first bit the other one says nothing.
    assert_eq!(setup(0x100), (None, false, false));
    assert_eq!(setup(0x20), (Some("asDisplayed".into()), false, true));
    assert_eq!(setup(0x120), (Some("atEnd".into()), true, false));
}
