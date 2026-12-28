//! What Calc's data tools write, read by LibreOffice and written again by it. Needs LibreOffice:
//! `cargo test -p odf --test libreoffice_calc -- --ignored`.
use spreadsheet::edit::Editor;
use spreadsheet::{Range, Restyle, Workbook};
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Lo(PathBuf);
impl Lo {
    fn new(name: &str) -> Lo {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("calc-lo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("out")).unwrap();
        Lo(d)
    }
    /// The file written again by LibreOffice, in another format.
    fn convert(&self, b: &[u8], from: &str, to: &str) -> Vec<u8> {
        let f = self.0.join(format!("x.{from}"));
        std::fs::write(&f, b).unwrap();
        let st = Command::new("timeout")
            .args(["120", "soffice", &format!("-env:UserInstallation=file://{}", self.0.join("profile").display()), "--headless", "--norestore", "--convert-to", to, "--outdir"])
            .arg(self.0.join("out"))
            .arg(&f)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(st.success());
        std::fs::read(self.0.join("out").join(format!("x.{to}"))).unwrap()
    }
    /// The three ways a workbook of ours goes through LibreOffice.
    fn trips(&self, xlsx: &[u8]) -> Vec<(&'static str, Workbook)> {
        self.trips_bytes(xlsx).into_iter().map(|(how, b)| (how, book(&b))).collect()
    }
    fn trips_bytes(&self, xlsx: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
        let ods = odf::sheets::from_xlsx(xlsx).unwrap().bytes;
        let back = |b: &[u8]| odf::sheets::to_xlsx(b).unwrap().bytes;
        if let Ok(d) = std::env::var("CALC_LO_KEEP") {
            std::fs::write(PathBuf::from(&d).join("ours.xlsx"), xlsx).unwrap();
            std::fs::write(PathBuf::from(&d).join("ours.ods"), &ods).unwrap();
            std::fs::write(PathBuf::from(&d).join("lo.ods"), self.convert(xlsx, "xlsx", "ods")).unwrap();
        }
        vec![
            ("our xlsx, its xlsx", self.convert(xlsx, "xlsx", "xlsx")),
            ("our xlsx, its ods", back(&self.convert(xlsx, "xlsx", "ods"))),
            ("our ods, its xlsx", self.convert(&ods, "ods", "xlsx")),
            ("our ods, its ods", back(&self.convert(&ods, "ods", "ods"))),
        ]
    }
}
impl Drop for Lo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn book(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
fn edited(f: impl FnOnce(&mut Editor, &mut Workbook)) -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = book(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = [["Zona", "Ventas"], ["Norte", "10"], ["Sur", "20"], ["Norte", "30"], ["Este", "5"], ["Oeste", "10"]];
    let v = rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    f(&mut e, &mut l);
    e.bytes(&l).unwrap()
}

#[test]
#[ignore]
fn headers_and_color_filters() {
    let p = |a: &str, b: &str| (a.to_string(), b.to_string());
    let x = edited(|e, l| {
        e.headers_and_footers(l, 0, p("&LIzq&C&A&R&D &T", "&CPágina &P de &N"), Some(p("&CPar", "&C&P")), Some(p("&CPrimera", "&R&F"))).unwrap();
        e.style(l, 0, Range::read("A2:A3").unwrap(), &|_, _| vec![Restyle::Fill(Some(0xFFFF00))]).unwrap();
        e.style(l, 0, Range::read("B3:B4").unwrap(), &|_, _| vec![Restyle::Color(Some(0xFF0000))]).unwrap();
        e.filter_values(l, 0, Range::read("A1:B6")).unwrap();
        e.filter_by_color(l, 0, 0, true, Some(0xFFFF00)).unwrap();
        e.filter_by_color(l, 0, 1, false, Some(0xFF0000)).unwrap();
    });
    let ours = book(&x);
    let shape = |l: &Workbook| (0..6).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
    assert_eq!(shape(&ours), [0, 2]);
    for (what, l) in Lo::new("headers").trips(&x) {
        let (a, b) = (&l.sheets[0], &ours.sheets[0]);
        let texts = |h: &spreadsheet::Sheet| {
            let p = &h.print;
            // LibreOffice writes the font of each part.
            let f = spreadsheet::header_footer::Fields { page: 1, pages: 2, date: "D", time: "T", file: "F", sheet: "S" };
            let t = |s: &str| spreadsheet::header_footer::printed(s, &f);
            [Some((p.header.clone(), p.footer.clone())), p.even.clone(), p.first.clone()].map(|p| p.map(|p| (t(&p.0), t(&p.1))))
        };
        assert_eq!(texts(a), texts(b), "{what}");
        assert_eq!(shape(&l), [0, 2], "{what}");
        let colors = |h: &spreadsheet::Sheet| {
            h.filter.as_ref().map(|g| g.criteria.iter().map(|(c, k)| match k {
                spreadsheet::filter::Criterion::Color { background, color, .. } => (*c, *background, *color),
                k => panic!("{what}: {k:?}"),
            }).collect::<Vec<_>>())
        };
        assert_eq!(colors(a), colors(b), "{what}");
    }
}

#[test]
#[ignore]
fn filter_without_background() {
    let x = edited(|e, l| {
        e.style(l, 0, Range::read("A2:A3").unwrap(), &|_, _| vec![Restyle::Fill(Some(0xFFFF00))]).unwrap();
        e.filter_values(l, 0, Range::read("A1:B6")).unwrap();
        e.filter_by_color(l, 0, 0, true, None).unwrap();
    });
    for (what, l) in Lo::new("nofill").trips(&x) {
        let k = l.sheets[0].filter.as_ref().and_then(|g| g.criteria.get(&0).cloned());
        // LibreOffice writes black in XLSX for «no background»; what it understood is in its ODS.
        assert!(what.ends_with("xlsx") || matches!(k, Some(spreadsheet::filter::Criterion::Color { background: true, color: None, .. })), "{what}: {k:?}");
        assert_eq!((0..6).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>(), [0, 3, 4, 5], "{what}");
    }
}

/// Conditions joined by OR across columns: LibreOffice understands them in ODS, and in XLSX the
/// rows that are seen.
#[test]
#[ignore]
fn filter_joined_by_or() {
    use spreadsheet::filter::{Comparison, Condition, Criterion};
    use spreadsheet::{filter_more::Destination, standard_filter::{Line, Whose}};
    let x = edited(|e, l| {
        let data = [["Nombre", "Importe"], ["Ana", "50"], ["Berta", "10"], ["Carlos", "30"], ["Diana", "40"]];
        e.write(l, 0, data.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32 + 19, c as u32 + 7, t.to_string()))).collect()).unwrap();
        let is = |or, col, op, v: &str| Line { or, col, what: Criterion::Conditions { y: false, list: vec![Condition { op, value: v.into() }] } };
        let lines = [is(false, 7, Comparison::Equals, "*na"), is(false, 8, Comparison::Greater, "45"), is(true, 8, Comparison::LessThan, "20")];
        e.standard_filter(l, 0, Whose::New(Range::read("H20:I24").unwrap()), &lines, &[], Destination::InPlace, false).unwrap();
    });
    let own = book(&x);
    for (what, l) in Lo::new("orfilter").trips(&x) {
        assert_eq!((19..24).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>(), [19, 20, 21], "{what}");
        if what == "our ods, its ods" {
            let (a, b) = (own.sheets[0].filter.as_ref().unwrap(), l.sheets[0].filter.as_ref().unwrap());
            assert_eq!((a.range, a.any.len()), (b.range, b.any.len()), "{what}");
        }
    }
}

fn drawn() -> Vec<u8> {
    use spreadsheet::shapes::{Place, Shape};
    use spreadsheet::sparklines::{Class, Group};
    edited(|e, l| {
        e.write(l, 0, vec![(10, 0, "1".into()), (10, 1, "-2".into()), (10, 2, "3".into()), (11, 0, "4".into()), (11, 1, "5".into()), (11, 2, "2".into())]).unwrap();
        let g = Group { class: Class::Column, series: 0x112233, negative: Some(0xFF0000), height: Some(0x00AA00), min: Some(-4.), ..Default::default() };
        let r = |s| Range::read(s).unwrap();
        e.insert_sparklines(l, 0, r("D11:D12"), (0, r("A11:C12")), &g).unwrap();
        e.insert_sparklines(l, 0, r("E11"), (0, r("A11:C11")), &Group { last: Some(0xFF00FF), ..Default::default() }).unwrap();
        let mut s = Shape::new("ellipse");
        (s.text, s.bold, s.size, s.color) = ("Uno & dos\nTres".into(), true, 14., 0xAA0000);
        e.insert_shape(l, 0, [300., 20., 160., 90.], &s).unwrap();
        let mut s = Shape::new("wedgeRoundRectCallout");
        (s.fill, s.across, s.down, s.width) = (None, Place::End, Place::End, 4.);
        s.text = "Nota".into();
        e.insert_shape(l, 0, [500., 20., 120., 60.], &s).unwrap();
        let mut s = Shape::new("straightConnector1");
        s.heads.1 = true;
        s.flip.1 = true;
        e.insert_shape(l, 0, [300., 130., 200., 50.], &s).unwrap();
    })
}

#[test]
#[ignore]
fn shapes_and_sparklines() {
    use spreadsheet::shapes::{Outline, Place, Shape};
    use spreadsheet::sparklines::Class;
    for (what, l) in Lo::new("drawn").trips(&drawn()) {
        let h = &l.sheets[0];
        let v: Vec<_> = h.sparklines.iter().map(|m| (m.cell, m.data.a1(), m.group.class, m.group.series, m.group.negative, m.group.height, m.group.last, m.group.min)).collect();
        assert_eq!(
            v,
            [
                ((10, 3), "A11:C11".to_string(), Class::Column, 0x112233, Some(0xFF0000), Some(0x00AA00), None, Some(-4.)),
                ((10, 4), "A11:C11".to_string(), Class::Line, 0x376092, None, None, Some(0xFF00FF), None),
                ((11, 3), "A12:C12".to_string(), Class::Column, 0x112233, Some(0xFF0000), Some(0x00AA00), None, Some(-4.)),
            ],
            "{what}"
        );
        let shapes: Vec<(&Shape, [f64; 4])> = h.objects.iter().filter_map(|o| if let spreadsheet::Content::Shape(s) = &o.content { Some((&**s, spreadsheet::objects::bbox(h, &o.anchor))) } else { None }).collect();
        assert_eq!(shapes.len(), 3, "{what}");
        // Its columns are not as wide as ours to the pixel.
        let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 4. + y * 0.25);
        let (s, b) = shapes[0];
        assert!(matches!(&s.outline, Outline::Preset(p, _) if p == "ellipse"), "{what}: {:?}", s.outline);
        assert_eq!((s.text.as_str(), s.bold, s.size, s.color, s.fill, s.border, s.across, s.down), ("Uno & dos\nTres", true, 14., 0xAA0000, Some(0xDDE8F7), Some(0x3A6EA5), Place::Middle, Place::Middle), "{what}");
        assert!(near(b, [300., 20., 160., 90.]), "{what}: {b:?}");
        let (s, b) = shapes[1];
        assert!(matches!(&s.outline, Outline::Preset(p, _) if p == "wedgeRoundRectCallout"), "{what}: {:?}", s.outline);
        assert_eq!((s.text.as_str(), s.fill, s.across, s.down), ("Nota", None, Place::End, Place::End), "{what}");
        assert!((s.width - 4.).abs() < 0.2 && near(b, [500., 20., 120., 60.]), "{what}: {b:?} {}", s.width);
        let (s, b) = shapes[2];
        assert!(s.line && s.heads == (false, true) && s.flip == (false, true), "{what}: {s:?}");
        assert!(near(b, [300., 130., 200., 50.]), "{what}: {b:?}");
    }
}

#[test]
#[ignore]
fn data_tables_and_scenarios() {
    let r = |s: &str| Range::read(s).unwrap();
    let x = edited(|e, l| {
        let rows = [("D1", "=B2*10+B3"), ("F1", "=B2*10+B3"), ("C2", "1"), ("C3", "2"), ("G1", "3"), ("H1", "4"), ("F2", "7"), ("C6", "=B3*2"), ("D5", "8"), ("E5", "9"), ("J1", "=B2*2")];
        e.write(l, 0, rows.iter().map(|(a, t)| (r(a).f0, r(a).c0, t.to_string())).collect()).unwrap();
        e.insert_data_table(l, 0, r("C1:D3"), None, Some((1, 1))).unwrap();
        e.insert_data_table(l, 0, r("F1:H2"), Some((1, 1)), Some((2, 1))).unwrap();
        e.insert_data_table(l, 0, r("C5:E6"), Some((2, 1)), None).unwrap();
        e.save_scenario(l, 0, "Bajo", "poco", &[r("B2:B3")]).unwrap();
        e.write(l, 0, vec![(1, 1, "7".into()), (2, 1, "texto".into())]).unwrap();
        e.save_scenario(l, 0, "Alto", "", &[r("B2:B3")]).unwrap();
        e.show_scenario(l, 0, 0).unwrap();
    });
    let ours = book(&x);
    for (what, l) in Lo::new("tables").trips(&x) {
        let seen = |a: &str| l.visible(&l.sheets[0], r(a).f0, r(a).c0);
        assert_eq!(["D2", "D3", "G2", "H2", "D6", "E6"].map(seen), ["30", "40", "37", "47", "16", "18"], "{what}");
        if what.ends_with("ods") {
            let mut v = l.sheets[0].data_tables.clone();
            let mut w = ours.sheets[0].data_tables.clone();
            v.sort_by_key(|t| (t.range.f0, t.range.c0));
            w.sort_by_key(|t| (t.range.f0, t.range.c0));
            assert_eq!(v, w, "{what}");
        }
        let s = &l.sheets[0].scenarios;
        assert_eq!(s.iter().map(|s| (s.name.as_str(), s.cells.clone())).collect::<Vec<_>>(), ours.sheets[0].scenarios.iter().map(|s| (s.name.as_str(), s.cells.clone())).collect::<Vec<_>>(), "{what}");
    }
}

/// Another workbook: LibreOffice reads the cells we keep of it, and we the ones it keeps.
#[test]
#[ignore]
fn other_workbooks() {
    let dir = std::env::temp_dir().join(format!("calc-lo-books-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let other = edited(|_, _| {});
    std::fs::write(dir.join("otro libro.xlsx"), &other).unwrap();
    let at = dir.join("[otro libro.xlsx]Hoja1").display().to_string();
    let x = edited(|e, l| {
        e.write(l, 0, vec![(0, 3, format!("='{at}'!B2*2")), (1, 3, format!("=SUMA('{at}'!$B$2:$B$6)")), (2, 3, format!("='{at}'!A6"))]).unwrap();
        let t = l.asked_of(0).take(&book(&other)).unwrap();
        e.update_books(l, vec![(0, None, t)]).unwrap();
    });
    for (how, l) in Lo::new("books").trips(&x) {
        let see = |f: u32| l.visible(&l.sheets[0], f, 3);
        assert_eq!((see(0), see(1), see(2)), ("20".into(), "75".into(), "Oeste".into()), "{how}");
        assert_eq!((l.sheets.len(), l.books.list.len()), (1, 1), "{how}");
        // LibreOffice may write the way there from the folder of the file.
        let path = |p: &str| p.trim_start_matches("../").trim_start_matches('/').to_string();
        assert_eq!(path(&l.books.path_text(0)), path(&dir.join("otro libro.xlsx").display().to_string()), "{how}");
        assert!(l.editable(&l.sheets[0], 0, 3).ends_with("[otro libro.xlsx]Hoja1'!B2*2"), "{how}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[path = "../src/sheets/controls_sample_tests.rs"]
mod sample;
/// Data brought from a page: LibreOffice has it as a link to external data, and writes it again as one.
#[test]
#[ignore]
fn data_from_a_page() {
    use spreadsheet::brought::{extract, Which};
    let page = "<table id=t><tr><td>1</td><td>b</td></tr><tr><td>2</td><td>d</td></tr></table>";
    let b = extract(page.as_bytes(), &Which::Table(1)).unwrap();
    let at = |t: &str, w: Which| (t.to_string(), w);
    let from = [at("file:///nowhere/a%20b.html", Which::Id("t".into())), at("https://x.invalid/p?a=1&b=2", Which::Table(3))];
    let x = edited(|e, l| {
        for (i, (t, w)) in from.iter().enumerate() {
            e.put_brought(l, 0, (10 + 5 * i as u32, 1), &b, Some((t, w))).unwrap();
        }
    });
    let ods = odf::sheets::from_xlsx(&x).unwrap();
    assert!(ods.warnings.is_empty(), "{:?}", ods.warnings);
    let lo = Lo::new("page").convert(&ods.bytes, "ods", "ods");
    let content = String::from_utf8(ooxml::Package::from_bytes(lo.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert_eq!(content.matches("<table:cell-range-source ").count(), 2, "{content}");
    let r = odf::sheets::to_xlsx(&lo).unwrap();
    let (l, mut e) = (book(&r.bytes), Editor::new(r.bytes, false).unwrap());
    // It says the way from the workbook to a file.
    let whole = |t: String| if t.starts_with("../") { format!("file:///{}", t.trim_start_matches("../")) } else { t };
    let v: Vec<_> = e.brought(&l).0.into_iter().map(|k| (k.range.a1(), whole(k.target), k.which)).collect();
    assert_eq!(v, [("B11:C12".to_string(), from[0].0.clone(), from[0].1.clone()), ("B16:C17".to_string(), from[1].0.clone(), from[1].1.clone())]);
    assert_eq!(l.visible(&l.sheets[0], 11, 2), "d");
}
/// LibreOffice finds in our ODS the controls of the sheet, with their cells, and writes them again.
#[test]
#[ignore]
fn form_controls() {
    use spreadsheet::controls::{Kind, State};
    let lo = Lo::new("controls");
    let ods = odf::sheets::from_xlsx(&sample::controls_sample()).unwrap().bytes;
    let l = book(&odf::sheets::to_xlsx(&lo.convert(&ods, "ods", "ods")).unwrap().bytes);
    let v = &l.sheets[0].controls;
    let kinds: Vec<Kind> = v.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Kind::Check, Kind::Check, Kind::Radio, Kind::Radio, Kind::Button, Kind::Label, Kind::Group, Kind::Drop, Kind::List, Kind::Spin, Kind::Scroll]);
    assert_eq!((0..4).map(|k| l.control_state(0, k)).collect::<Vec<_>>(), [State::On, State::Off, State::Off, State::On]);
    assert_eq!(l.control_choice(0, &v[7]), 3);
    assert_eq!(l.control_items(0, &v[8], 0, 9), ["uno", "dos", "tres"]);
    assert_eq!((v[0].text.as_str(), v[10].value), ("Pagado & más", [5, 1, 10]));
}
/// The controls made here are found by LibreOffice in our XLSX and in our ODS, with their cells.
#[test]
#[ignore]
fn controls_made_here() {
    use spreadsheet::controls::{Control, Kind, State, KINDS};
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, [(0, "uno"), (1, "dos"), (2, "tres")].map(|(f, t)| (f, 5, t.to_string())).to_vec()).unwrap();
    for (k, kind) in KINDS.into_iter().enumerate() {
        let n = k as u32;
        let bar = matches!(kind, Kind::Spin | Kind::Scroll);
        let list = matches!(kind, Kind::List | Kind::Drop);
        let c = Control {
            kind,
            text: if n < 3 { format!("n.º {n} & <más>") } else { String::new() },
            link: if kind == Kind::Group { String::new() } else { format!("$H${}", n + 1) },
            source: if list { "$F$1:$F$3".into() } else { String::new() },
            value: if bar { [0, 0, 40] } else { [0; 3] },
            step: if bar { [2, 5] } else { [1, 10] },
            anchor: [1, 0, 3 * n, 0, if kind == Kind::Scroll { 4 } else { 2 }, 0, 3 * n + if kind == Kind::Scroll { 1 } else { 2 }, 0],
            ..Default::default()
        };
        e.insert_control(&mut l, 0, c).unwrap();
    }
    e.press_control(&mut l, 0, 0).unwrap();
    e.press_control(&mut l, 0, 1).unwrap();
    for (k, n) in [(3, 2), (4, 3), (5, 6), (6, 9)] {
        assert!(e.set_control(&mut l, 0, k, n).unwrap());
    }
    // And moved with their rows.
    e.insert(&mut l, 0, spreadsheet::edit::Axis2::Rows, 1, 2).unwrap();
    let x = e.bytes(&l).unwrap();
    for (how, l) in Lo::new("controls-new").trips(&x) {
        let v = &l.sheets[0].controls;
        if how.ends_with("xlsx") {
            // LibreOffice writes only the check boxes there.
            assert_eq!((v[0].kind, l.control_state(0, 0)), (Kind::Check, State::On), "{how}");
            continue;
        }
        assert_eq!(v.iter().map(|c| c.kind).collect::<Vec<_>>(), KINDS, "{how}");
        assert_eq!((l.control_state(0, 0), l.control_state(0, 1)), (State::On, State::On), "{how}");
        assert_eq!((v[0].text.as_str(), l.control_choice(0, &v[3]), l.control_choice(0, &v[4])), ("n.º 0 & <más>", 2, 3), "{how}");
        assert_eq!(l.control_items(0, &v[3], 0, 9), ["uno", "", "", "dos", "tres"], "{how}");
        assert_eq!([5, 6].map(|k| (l.control_number(0, &v[k]), v[k].value[2], v[k].step[0])), [(Some(6.), 40, 2), (Some(9.), 40, 2)], "{how}");
        assert_eq!((v[6].step[1], v[1].anchor[2]), (5, 5), "{how}");
    }
}

/// LibreOffice has no calculated fields: it opens the workbook with the values that were there,
/// and the other tables and values are kept.
#[test]
#[ignore]
fn calculated_field() {
    use spreadsheet::pivot::{Data, Definition, Function};
    let x = edited(|e, l| {
        let mut d = Definition::fresh(0, Range::read("A1:B6").unwrap());
        d.rows = vec![0];
        let k = d.set_calculated(l, None, "Con IVA", "=Ventas*2+1", ooxml::regional::current()).unwrap();
        d.values = vec![Data::new(1, Function::Sum), Data::new(k, Function::Sum)];
        e.create_pivot(l, &d, spreadsheet::Target::Cell(0, 0, 4)).unwrap();
    });
    for (how, l) in Lo::new("calculated").trips(&x) {
        // Each total from the sums, not adding its cells.
        let totals: Vec<String> = [4, 5, 6].map(|c| l.visible(&l.sheets[0], 6, c)).into();
        assert_eq!(totals[1..], ["75", "151"], "{how}: {totals:?}");
    }
}

/// The forms of a pivot table are those LibreOffice reads and writes. In its compact form subtotals
/// are always in the row of the item, and in XLSX it leaves out where they are and the empty rows.
#[test]
#[ignore]
fn forms_of_a_pivot_table() {
    use spreadsheet::pivot::{Data, Definition, Form, Function, Shape};
    let lo = Lo::new("forms");
    for shape in Shape::ALL {
        for (top, blank) in [(true, false), (false, true)] {
            let form = Form { shape, top, blank, ..Form::default() };
            let x = edited(|e, l| {
                e.write(l, 0, ["Mes", "a", "b", "a", "a", "b"].iter().enumerate().map(|(f, t)| (f as u32, 2, t.to_string())).collect()).unwrap();
                let mut d = Definition::fresh(0, Range::read("A1:C6").unwrap());
                (d.rows, d.values, d.form) = (vec![0, 2], vec![Data::new(1, Function::Sum)], form);
                e.create_pivot(l, &d, spreadsheet::Target::Cell(0, 0, 4)).unwrap();
            });
            for (how, back) in lo.trips_bytes(&x).into_iter().filter(|w| top || w.0 == "our ods, its ods") {
                let l = book(&back);
                let d = Editor::new(back, false).unwrap().read_pivot(&l, 0, 0).unwrap();
                let top = top || shape != Shape::Outline;
                assert_eq!((d.form.shape, d.form.top, d.form.blank), (shape, top, blank), "{how}");
                assert_eq!((d.rows, d.forms.len()), (vec![0, 2], 0), "{how}");
            }
        }
    }
}

/// The values in the rows or in the columns, at any place, and the names given to fields and items.
#[test]
#[ignore]
fn values_and_names_of_a_pivot_table() {
    use spreadsheet::pivot::{Data, Definition, Form, Function, Shape};
    let lo = Lo::new("values");
    for (shape, on_rows, at) in [(Shape::Tabular, true, 9), (Shape::Tabular, true, 0), (Shape::Tabular, true, 1), (Shape::Compact, true, 9), (Shape::Outline, true, 1), (Shape::Tabular, false, 0)] {
        let x = edited(|e, l| {
            e.write(l, 0, ["Mes", "a", "b", "a", "a", "b"].iter().enumerate().map(|(f, t)| (f as u32, 2, t.to_string())).collect()).unwrap();
            let mut d = Definition::fresh(0, Range::read("A1:C6").unwrap());
            (d.rows, d.values, d.form) = (vec![0, 2], vec![Data::new(1, Function::Sum), Data::new(1, Function::Max)], Form { shape, top: shape != Shape::Tabular, ..Form::default() });
            if !on_rows {
                (d.rows, d.columns) = (vec![0], vec![2]);
            }
            d.place_values(on_rows, at);
            d.names.insert(2, "The month".into());
            d.item_names.insert(2, [("a".to_string(), "First".to_string())].into());
            e.create_pivot(l, &d, spreadsheet::Target::Cell(0, 0, 4)).unwrap();
        });
        let was = book(&x);
        let d = Editor::new(x.clone(), false).unwrap().read_pivot(&was, 0, 0).unwrap();
        let grid = |l: &Workbook| (0..24).map(|f| (4..12).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>().join("|")).collect::<Vec<_>>();
        for (how, back) in lo.trips_bytes(&x) {
            let l = book(&back);
            let n = Editor::new(back, false).unwrap().read_pivot(&l, 0, 0).unwrap();
            // It makes the table again when it reads the XLSX: each thing is where we put it. It says
            // the value in the subtotals also when it is over them.
            if shape != Shape::Outline && on_rows && at > 0 {
                let plain = |v: Vec<String>| v.iter().map(|x| x.replace("The month", "Mes").replace("First", "a").replace("Datos", "Valores")).collect::<Vec<_>>();
                assert_eq!(plain(grid(&l)), plain(grid(&was)), "{how} {shape:?} {at}");
            }
            assert_eq!((n.on_rows, n.position, &n.rows, &n.columns), (d.on_rows, d.position, &d.rows, &d.columns), "{how}");
            // It does not read them from an XLSX.
            if how == "our ods, its ods" {
                assert_eq!((&n.names, &n.item_names), (&d.names, &d.item_names), "{how}");
            }
        }
    }
}

/// The months of a pivot table are in their order, and the points of its chart say all their names.
#[test]
#[ignore]
fn months_and_chart_of_a_pivot_table() {
    use spreadsheet::pivot::{Data, Definition, Form, Function, Order, Shape};
    let lo = Lo::new("months");
    for shape in Shape::ALL {
        for down in [false, true] {
            let x = edited(|e, l| {
                e.write(l, 0, ["Mes", "feb", "feb", "abr", "ene", "abr"].iter().enumerate().map(|(f, t)| (f as u32, 2, t.to_string())).collect()).unwrap();
                let mut d = Definition::fresh(0, Range::read("A1:C6").unwrap());
                (d.rows, d.values, d.form) = (vec![2, 0], vec![Data::new(1, Function::Sum), Data::new(1, Function::Max)], Form { shape, ..Form::default() });
                d.place_values(true, 9);
                if down {
                    d.order.insert(2, Order { descending: true, by: None });
                }
                e.create_pivot(l, &d, spreadsheet::Target::Cell(0, 0, 4)).unwrap();
                e.insert_pivot_chart(l, 0, 0, 0).unwrap();
            });
            let months = |l: &Workbook| {
                let mut v: Vec<String> = (0..24).map(|f| l.visible(&l.sheets[0], f, 4).trim().to_string()).filter(|t| ["ene", "feb", "abr"].contains(&t.as_str())).collect();
                v.dedup();
                v
            };
            let was = book(&x);
            assert_eq!(months(&was), if down { ["abr", "feb", "ene"] } else { ["ene", "feb", "abr"] });
            // Down, in an XLSX it puts them by their letters.
            for (how, back) in lo.trips_bytes(&x).into_iter().filter(|w| !down || w.0.starts_with("our ods")) {
                let l = book(&back);
                assert_eq!(months(&l), months(&was), "{how} {shape:?} {down}");
                let said = |l: &Workbook| l.sheets[0].charts().flat_map(|(_, c)| l.drawn_chart(c, 0).series().map(|s| (s.name.clone(), s.categories.clone(), s.levels.clone(), s.values.clone())).collect::<Vec<_>>()).collect::<Vec<_>>();
                // It names the points as we do; of an XLSX it takes the cells one by one.
                if how.starts_with("our ods") {
                    assert_eq!(said(&l), said(&was), "{how} {shape:?} {down}");
                } else {
                    assert!(said(&l)[0].1.len() >= said(&was)[0].1.len(), "{how} {shape:?}");
                }
            }
        }
    }
}

/// Every kind of line and of underline is still a line after LibreOffice has written it.
#[test]
#[ignore]
fn lines_and_underlines() {
    use spreadsheet::styles::Stroke::{self, *};
    use spreadsheet::BorderSide;
    const LINES: [Stroke; 13] = [Hair, Points, Dashed, DashDot, DashDotDot, Thin, Double, SlantDashDot, MediumDashDotDot, MediumDashDot, MediumDashed, Medium, Thick];
    let x = edited(|e, l| {
        let texts = LINES.iter().enumerate().flat_map(|(i, s)| [(i as u32 * 2, 3, format!("{s:?}")), (i as u32 * 2, 5, "Texto 12".to_string())]).collect();
        e.write(l, 0, texts).unwrap();
        e.style(l, 0, Range::read("D1:D26").unwrap(), &|f, _| if f % 2 == 0 { vec![Restyle::Border(BorderSide::Down, Some((LINES[f as usize / 2], 0)))] } else { vec![] }).unwrap();
        e.style(l, 0, Range::read("F1:F26").unwrap(), &|f, _| if f % 2 == 0 && f < 16 { vec![Restyle::Underlined { double: f & 2 != 0, accounting: f & 4 != 0 }, Restyle::Rotation(if f < 8 { 0 } else { 45 })] } else { vec![] }).unwrap();
        e.width(l, 0, 3, 5, 150.).unwrap();
    });
    let looks = |l: &Workbook| {
        let h = &l.sheets[0];
        let lines: Vec<_> = (0..13).map(|i| l.styles.border(l.styles.style(h.style(i * 2, 3))).bottom.map(|b| b.0)).collect();
        let under: Vec<_> = (0..8).map(|i| { let f = l.styles.font(l.styles.style(h.style(i * 2, 5))); (f.underline, f.double, f.accounting) }).collect();
        (lines, under)
    };
    let ours = looks(&book(&x));
    assert_eq!(ours.0, LINES.map(Some));
    for (way, l) in Lo::new("lines").trips(&x) {
        let (lines, under) = looks(&l);
        for (a, b) in ours.0.iter().zip(&lines) {
            let same = match (way, a.unwrap()) {
                // It has no finer line than its usual one, and its own ODS none with slanted dashes.
                ("our xlsx, its ods", Hair) => Thin,
                ("our xlsx, its ods", SlantDashDot) => MediumDashed,
                ("our ods, its xlsx", SlantDashDot) => MediumDashDot,
                (_, a) => a,
            };
            assert_eq!(*b, Some(same), "{way}");
        }
        // It has no underlines of accounting: they are left as usual ones.
        assert!(under.iter().zip(&ours.1).all(|(a, b)| (a.0, a.1) == (b.0, b.1)), "{way}: {under:?}");
    }
}

/// The colours of the areas of a chart and what its legend leaves out.
#[test]
#[ignore]
fn chart_areas_and_legend() {
    use ooxml::chart::{AxisLine::*, Chart, Look};
    let chart = |l: &Workbook| -> Chart {
        let spreadsheet::Content::Chart(g) = &l.sheets[0].objects[0].content else { panic!("no chart") };
        (**g).clone()
    };
    let area = Look { fill: Color(0xEEEEFF), line: Color(0x123456) };
    let wall = Look { fill: Color(0xFFFFCC), line: None };
    let x = edited(|e, l| {
        e.write(l, 0, (0..6).map(|f| (f, 2, if f == 0 { "Otra".into() } else { f.to_string() })).collect()).unwrap();
        let k = e.insert_chart(l, 0, Range::read("A1:C6").unwrap(), 0).unwrap();
        let mut g = chart(l);
        (g.area, g.wall) = (area, wall);
        g.groups[0].series[0].unlisted = true;
        e.set_chart(l, 0, k, &g).unwrap();
    });
    for (way, l) in Lo::new("areas").trips(&x) {
        let g = chart(&l);
        // Of the data, not saying the border is having none.
        assert_eq!((g.area, g.wall.fill), (area, wall.fill), "{way}");
        assert!(matches!(g.wall.line, None | Automatic), "{way}: {:?}", g.wall);
        assert_eq!(g.series().map(|s| s.unlisted).collect::<Vec<_>>(), [true, false], "{way}");
    }
}

/// SUBTOTAL and AGGREGATE over rows hidden in every way: by a filter, by hand, by a folded group.
#[test]
#[ignore]
fn totals_over_hidden_rows() {
    use spreadsheet::filter::{Comparison, Condition, Criterion};
    use spreadsheet::filter_more::Destination;
    let but = |n: &str| Some(Criterion::Conditions { y: false, list: vec![Condition { op: Comparison::NotEquals, value: n.into() }] });
    let r = |s: &str| Range::read(s).unwrap();
    // Rows 2 to 9 have 1, 2, 4… in B, so that each sum says which rows it counted. The filters
    // leave out row 4 (the 4), and row 6 (the 16) is hidden by hand.
    type Do = Box<dyn Fn(&mut Editor, &mut Workbook, usize)>;
    let hand = |e: &mut Editor, l: &mut Workbook, i: usize| e.show_rows(l, i, true, &[(5, 5)], false).unwrap();
    let list = move |e: &mut Editor, l: &mut Workbook, i: usize| e.filter_values(l, i, Some(r("A1:B9"))).unwrap();
    let filter = move |e: &mut Editor, l: &mut Workbook, i: usize| e.filter_by(l, i, 0, but("c"), None).unwrap();
    let table = move |e: &mut Editor, l: &mut Workbook, i: usize| { e.create_table(l, i, r("A1:B9"), true, None).unwrap(); };
    let in_table = move |e: &mut Editor, l: &mut Workbook, i: usize| e.filter_table(l, i, 0, 0, but("c")).unwrap();
    let advanced = move |e: &mut Editor, l: &mut Workbook, i: usize| { e.advanced_filter(l, i, r("A1:B9"), Some((i, r("L1:L2"))), Destination::InPlace, false).unwrap(); };
    let fold = move |e: &mut Editor, l: &mut Workbook, i: usize| { e.group(l, i, true, 5, 6, true).unwrap(); e.group_button(l, i, true, 7).unwrap(); };
    let ways: Vec<(&str, Do)> = vec![
        ("hand", Box::new(move |e, l, i| hand(e, l, i))),
        ("buttons, hand", Box::new(move |e, l, i| { list(e, l, i); hand(e, l, i) })),
        ("filter", Box::new(move |e, l, i| { list(e, l, i); filter(e, l, i) })),
        ("filter, hand", Box::new(move |e, l, i| { list(e, l, i); filter(e, l, i); hand(e, l, i) })),
        ("hand, filter", Box::new(move |e, l, i| { hand(e, l, i); list(e, l, i); filter(e, l, i) })),
        ("filter, hand below", Box::new(move |e, l, i| { list(e, l, i); filter(e, l, i); e.show_rows(l, i, true, &[(9, 9)], false).unwrap() })),
        ("table buttons, hand", Box::new(move |e, l, i| { table(e, l, i); hand(e, l, i) })),
        ("table", Box::new(move |e, l, i| { table(e, l, i); in_table(e, l, i) })),
        ("table, hand", Box::new(move |e, l, i| { table(e, l, i); in_table(e, l, i); hand(e, l, i) })),
        ("advanced", Box::new(move |e, l, i| advanced(e, l, i))),
        ("advanced, hand", Box::new(move |e, l, i| { advanced(e, l, i); hand(e, l, i) })),
        ("folded", Box::new(move |e, l, i| fold(e, l, i))),
        ("buttons, folded", Box::new(move |e, l, i| { list(e, l, i); fold(e, l, i) })),
        ("filter, folded", Box::new(move |e, l, i| { list(e, l, i); filter(e, l, i); fold(e, l, i) })),
    ];
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = book(&b);
    let mut e = Editor::new(b, false).unwrap();
    for i in 0..ways.len() {
        if i > 0 {
            e.add_sheet(&mut l, i - 1).unwrap();
        }
        let mut v: Vec<(u32, u32, String)> = vec![(0, 0, "Letra".into()), (0, 1, "N".into()), (0, 11, "Letra".into()), (1, 11, "<>c".into())];
        for (k, t) in ["a", "b", "c", "d", "e", "f", "g", "h", "i"].iter().enumerate() {
            v.push((k as u32 + 1, 0, t.to_string()));
            v.push((k as u32 + 1, 1, (1 << k).to_string()));
            v.push((k as u32 + 1, 3, if k == 6 { "=1/0".into() } else if k == 7 { "=SUBTOTALES(9;D2:D4)".into() } else { (1 << k).to_string() }));
        }
        for k in 1..=11 {
            v.push((20 + k, 0, format!("=SUBTOTALES({k};B2:B10)")));
            v.push((20 + k, 1, format!("=SUBTOTALES({};B2:B10)", k + 100)));
        }
        for o in 0..8 {
            v.push((21 + o, 2, format!("=AGREGAR(9;{o};B2:B10)")));
            v.push((21 + o, 3, format!("=AGREGAR(9;{o};D2:D10)")));
            v.push((21 + o, 4, format!("=AGREGAR(14;{o};B2:B10;5)")));
        }
        e.write(&mut l, i, v).unwrap();
        ways[i].1(&mut e, &mut l, i);
    }
    let x = e.bytes(&l).unwrap();
    let seen = |l: &Workbook, i: usize| (0..5).map(|c| (21..32).map(|f| l.visible(&l.sheets[i], f, c)).collect::<Vec<_>>()).collect::<Vec<_>>();
    let again = |b: Vec<u8>| { let mut l = book(&b); Editor::new(b, false).unwrap().recalculate_all(&mut l).unwrap(); l };
    let ods = odf::sheets::from_xlsx(&x).unwrap().bytes;
    let mut all = vec![("ours", l), ("xlsx again", again(x.clone())), ("ods again", again(odf::sheets::to_xlsx(&ods).unwrap().bytes))];
    let lo = Lo::new("totals");
    std::fs::create_dir_all(lo.0.join("profile/user")).unwrap();
    // What it computes, not what the file says.
    let always = ["OOXMLRecalcMode", "ODFRecalcMode"].map(|n| format!("<item oor:path=\"/org.openoffice.Office.Calc/Formula/Load\"><prop oor:name=\"{n}\" oor:op=\"fuse\"><value>0</value></prop></item>")).concat();
    std::fs::write(lo.0.join("profile/user/registrymodifications.xcu"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<oor:items xmlns:oor=\"http://openoffice.org/2001/registry\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">{always}</oor:items>")).unwrap();
    all.extend(lo.trips(&x));
    // What SUM counts, with 9 and with 109, as Excel says it: every row hidden under a filter that is
    // on is of the filter, and with only its buttons it is hidden by hand.
    let sums = [(511, 495), (511, 495), (507, 507), (491, 491), (507, 507), (251, 251), (511, 495), (507, 507), (491, 491), (507, 507), (491, 491), (511, 463), (511, 463), (459, 459)];
    for (i, (way, _)) in ways.iter().enumerate() {
        let own = seen(&all[0].1, i);
        assert_eq!((own[0][8].as_str(), own[1][8].as_str()), (&*sums[i].0.to_string(), &*sums[i].1.to_string()), "{way}");
        for (what, l) in &all {
            // From XLSX, LibreOffice does not read the filters of the tables nor the advanced one, and
            // takes what is hidden by hand under the buttons of a filter for filtered.
            if what.starts_with("our xlsx") && (way.starts_with("table") || way.starts_with("advanced") || way.starts_with("buttons")) {
                assert_eq!((&seen(l, i)[1], &seen(l, i)[2]), (&own[1], &own[2]), "{way}, {what}");
            } else {
                assert_eq!(seen(l, i), own, "{way}, {what}");
            }
        }
    }
}
/// A line that goes straight across or down is still straight after LibreOffice, three times over.
#[test]
#[ignore = "needs LibreOffice"]
fn straight_lines() {
    use spreadsheet::shapes::Shape;
    let boxes = [[60., 150., 200., 0.], [300., 40., 0., 160.], [60., 180., 200., 0.], [340., 40., 0., 160.]];
    let mut b = edited(|e, l| {
        for (k, at) in boxes.into_iter().enumerate() {
            let s = Shape { flip: (k == 2, k == 3), heads: (false, k > 1), ..Shape::new(if k > 1 { "straightConnector1" } else { "line" }) };
            e.insert_shape(l, 0, at, &s).unwrap();
        }
    });
    let lo = Lo::new("straight");
    let check = |l: &Workbook, what: &str| {
        let h = &l.sheets[0];
        assert_eq!(h.objects.len(), 4, "{what}");
        for (k, o) in h.objects.iter().enumerate() {
            let b = spreadsheet::objects::bbox(h, &o.anchor);
            // LibreOffice measures in hundredths of a millimetre, and its columns are not as wide.
            assert!(b[3 - k % 2].abs() < 0.2 && b[2 + k % 2] > 150., "{what}: {b:?}");
            let spreadsheet::Content::Shape(s) = &o.content else { panic!("{what}: {:?}", o.content) };
            assert!(s.line && s.flip == (k == 2, k == 3) && s.heads == (false, k > 1), "{what}: {k} {s:?}");
        }
    };
    for n in 0..3 {
        for (what, l) in lo.trips(&b) {
            check(&l, &format!("{n} {what}"));
        }
        let ods = lo.convert(&odf::sheets::from_xlsx(&b).unwrap().bytes, "ods", "ods");
        b = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    }
}

/// Two boxes, a turned ellipse and a picture of lines between them: glued to the same sites after each trip.
#[test]
#[ignore = "necesita LibreOffice"]
fn glued_lines_go_through() {
    use spreadsheet::joints::Join;
    use spreadsheet::shapes::Shape;
    let j = |object: usize, site: usize| Some(Join { object, member: 0, site });
    let b = edited(|e, l| {
        e.insert_shape(l, 0, [100., 100., 100., 60.], &Shape::new("rect")).unwrap();
        e.insert_shape(l, 0, [400., 300., 120., 60.], &Shape::new("ellipse")).unwrap();
        for (preset, a, b) in [("straightConnector1", 3, 1), ("bentConnector3", 3, 2), ("bentConnector3", 2, 0), ("curvedConnector3", 3, 2), ("bentConnector3", 0, 0)] {
            // The middle of its sides, among the eight of an ellipse.
            let near = |k: usize, p| l.sheets[0].join_near(p, 1., None).filter(|n| n.join.object == k).unwrap();
            let one = near(0, [(150., 100.), (100., 130.), (150., 160.), (200., 130.)][a]);
            let two = near(1, [(460., 300.), (400., 330.), (460., 360.), (520., 330.)][b]);
            e.insert_line(l, 0, [one.at, two.at], [Some(one.join), Some(two.join)], &Shape::new(preset)).unwrap();
        }
        e.insert_line(l, 0, [(300., 500.), (100., 600.)], [None; 2], &Shape::new("bentConnector3")).unwrap();
        e.turn_shape(l, 0, 1, 90.).unwrap();
    });
    let first = book(&b);
    let lo = Lo::new("glued");
    let mut all = lo.trips(&b);
    all.push(("ours", book(&odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&b).unwrap().bytes).unwrap().bytes)));
    for (trip, l) in all {
        let (h, was) = (&l.sheets[0], &first.sheets[0]);
        assert_eq!(h.objects.len(), 8, "{trip}");
        let glued = |h: &spreadsheet::Sheet, k: usize| if let spreadsheet::Content::Shape(s) = &h.objects[k].content { s.joins.map(|j| j.map(|j| j.1)) } else { [None; 2] };
        // LibreOffice does not read what the lines of an XLSX are glued to, nor writes it there.
        if !trip.starts_with("our ods, its ods") && trip != "ours" {
            continue;
        }
        // It has other columns: where the ends are is said by the shapes.
        for k in 2..7 {
            let (a, b) = (h.line_ends(k).unwrap_or_else(|| panic!("{trip}: {k} is not a line")), was.line_ends(k).unwrap());
            for n in 0..2 {
                let of = |h: &spreadsheet::Sheet, p| h.join_near(p, 3., None).map(|x| (x.join, (x.at.0 - p.0).hypot(x.at.1 - p.1) < 3.));
                assert_eq!(of(h, a[n]), of(was, b[n]), "{trip}, {k}: {a:?} {b:?}");
            }
            assert_eq!(glued(h, k), glued(was, k), "{trip}, {k}");
        }
        assert_eq!(glued(h, 7), [None; 2]);
        // They are of the shapes that they were.
        let mut e = Editor::new(b.clone(), false).unwrap();
        assert_eq!(e.line_joins(&first, 0, 2), [j(0, 3), j(1, 2)]);
    }
}

/// A line glued to a slanted point of an ellipse, that LibreOffice numbers without describing it.
#[test]
#[ignore = "necesita LibreOffice"]
fn a_line_at_a_point_of_an_ellipse_stays_there() {
    use spreadsheet::shapes::Shape;
    let b = edited(|e, l| {
        e.insert_shape(l, 0, [100., 100., 200., 100.], &Shape::new("ellipse")).unwrap();
        let near = l.sheets[0].join_near((129.3, 114.6), 2., None).unwrap();
        assert_eq!(near.join.site, 1);
        e.insert_line(l, 0, [near.at, (500., 400.)], [Some(near.join), None], &Shape::new("line")).unwrap();
    });
    let mut ods = ooxml::Package::from_bytes(odf::sheets::from_xlsx(&b).unwrap().bytes).unwrap();
    let x = String::from_utf8(ods.part("content.xml").unwrap()).unwrap();
    let a = x.find("<draw:glue-point ").unwrap();
    let x = format!("{}{}", &x[..a], &x[a + x[a..].find("/>").unwrap() + 2..]);
    // Its ellipse with its eight points, of which the second one is up and to the left.
    let old = x.split_once("draw:glue-points=\"").unwrap().1.split('"').next().unwrap();
    let x = x.replacen(old, "2646 0 775 387 0 1323 775 2259 2646 2646 4517 2259 5292 1323 4517 387", 1);
    ods.set("content.xml", x.replace("draw:start-glue-point=\"4\"", "draw:start-glue-point=\"5\"").into_bytes());
    let lo = Lo::new("ellipse");
    let theirs = lo.convert(&ods.write().unwrap(), "ods", "ods");
    let start = |b: &[u8]| {
        let l = book(&odf::sheets::to_xlsx(b).unwrap().bytes);
        let spreadsheet::Content::Shape(s) = &l.sheets[0].objects[1].content else { panic!() };
        // Its rows are of another height: where it begins is said by the ellipse.
        let p = l.sheets[0].line_ends(1).unwrap()[0];
        (l.sheets[0].join_near(p, 4., None).map(|n| n.join.site), s.joins[0].map(|j| j.1), p)
    };
    let was = start(&theirs);
    assert_eq!((was.0, was.1), (Some(1), Some(1)), "{was:?}");
    // Read here, saved and opened there again.
    let ours = odf::sheets::from_xlsx(&odf::sheets::to_xlsx(&theirs).unwrap().bytes).unwrap().bytes;
    if let Ok(d) = std::env::var("CALC_LO_KEEP") {
        std::fs::write(PathBuf::from(d).join("ours.ods"), &ours).unwrap();
    }
    let now = start(&lo.convert(&ours, "ods", "ods"));
    assert_eq!((now.0, now.1), (Some(1), Some(1)), "{was:?} {now:?}");
}

/// A formula that looks at an array with an error in its first cell, saved, opened, with a row less and saved again: it is
/// saved, and LibreOffice, that shows what the file says, shows what is seen here.
#[test]
#[ignore = "needs LibreOffice"]
fn what_looks_at_an_array_after_removing_a_row() {
    use spreadsheet::edit::Axis2;
    let lo = Lo::new("array-row");
    let looks = ["=CONTAR(E1:E9)", "=FILAS(E1:E3)", "=SUMA(E2:E3)", "=SUMA(E2:E9)", "=PROMEDIO(E2:E3)", "=E2"];
    for array in ["=A1:A3*2", "=4/A1:A4"] {
        for (at, n) in [(1, -1), (0, 1), (1, 1)] {
            let b = spreadsheet::blank::template("Hoja1").write().unwrap();
            let (mut l, mut e) = (book(&b), Editor::new(b, false).unwrap());
            let data = ["zona", "1", "2", "4", "8"].iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string()));
            e.write(&mut l, 0, data.collect()).unwrap();
            e.write(&mut l, 0, vec![(0, 4, array.into())]).unwrap();
            e.write(&mut l, 0, looks.iter().enumerate().map(|(k, t)| (6 + k as u32, 6, t.to_string())).collect()).unwrap();
            let b = e.bytes(&l).unwrap();
            let (mut l, mut e) = (book(&b), Editor::new(b, false).unwrap());
            e.insert(&mut l, 0, Axis2::Rows, at, n).unwrap();
            let b = e.bytes(&l).unwrap_or_else(|x| panic!("{array}, {n} at {at}: {x}"));
            let csv = String::from_utf8(lo.convert(&b, "xlsx", "csv")).unwrap();
            let theirs: Vec<Vec<&str>> = csv.lines().map(|x| x.split(',').collect()).collect();
            for k in 0..looks.len() {
                let f = (6 + k as i64 + n) as u32;
                let ours = l.visible(&l.sheets[0], f, 6).to_string();
                // It calls a reference that is lost in another way.
                let one = |t: &str| if t.starts_with('#') { "an error".to_string() } else { t.to_string() };
                assert_eq!(one(theirs[f as usize][6]), one(&ours), "{array}, {n} at {at}, {}", looks[k]);
            }
        }
    }
}
/// Whole columns and whole rows with a space between them, in any order, computed by it.
#[test]
#[ignore]
fn whole_columns_and_whole_rows_cross() {
    let lo = Lo::new("cross");
    let all = ["=SUMA(B:B 3:3)", "=SUMA(3:3 B:B)", "=SUMA(A:B 2:4)", "=SUMA(A1:B4 $3:3)", "=SUMA(1:1 2:2)"];
    let b = edited(|e, l| e.write(l, 0, all.iter().enumerate().map(|(k, t)| (9 + k as u32, 4, t.to_string())).collect()).unwrap());
    let ours = book(&b);
    let seen = |l: &Workbook| (0..all.len()).map(|k| l.visible(&l.sheets[0], 9 + k as u32, 4).to_string()).collect::<Vec<_>>();
    assert_eq!(seen(&ours), ["20", "20", "60", "20", "#¡NULO!"]);
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    assert_eq!(seen(&book(&odf::sheets::to_xlsx(&ods).unwrap().bytes)), seen(&ours));
    // Without their results, for it to work them out.
    let mut p = ooxml::Package::from_bytes(b).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let mut x = String::from_utf8(p.part(part).unwrap().to_vec()).unwrap();
    while let Some(i) = x.find("</f><v>") {
        let end = i + x[i..].find("</v>").unwrap() + 4;
        x.replace_range(i + 4..end, "");
    }
    p.set(part, x.into_bytes());
    let csv = String::from_utf8(lo.convert(&p.write().unwrap(), "xlsx", "csv")).unwrap();
    let theirs: Vec<&str> = csv.lines().skip(9).filter_map(|x| x.split(',').nth(4)).collect();
    println!("{theirs:?}");
    assert_eq!(theirs[..4], ["20", "20", "60", "20"]);
    assert!(theirs[4].starts_with(['#', 'E']), "{theirs:?}");
}
