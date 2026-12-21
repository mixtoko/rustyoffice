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
        let ods = odf::sheets::from_xlsx(xlsx).unwrap().bytes;
        let back = |b: &[u8]| book(&odf::sheets::to_xlsx(b).unwrap().bytes);
        if let Ok(d) = std::env::var("CALC_LO_KEEP") {
            std::fs::write(PathBuf::from(&d).join("ours.xlsx"), xlsx).unwrap();
            std::fs::write(PathBuf::from(&d).join("ours.ods"), &ods).unwrap();
            std::fs::write(PathBuf::from(&d).join("lo.ods"), self.convert(xlsx, "xlsx", "ods")).unwrap();
        }
        vec![
            ("our xlsx, its xlsx", book(&self.convert(xlsx, "xlsx", "xlsx"))),
            ("our xlsx, its ods", back(&self.convert(xlsx, "xlsx", "ods"))),
            ("our ods, its xlsx", book(&self.convert(&ods, "ods", "xlsx"))),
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
