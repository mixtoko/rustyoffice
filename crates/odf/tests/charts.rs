//! Charts of every kind, with every option, in the three kinds of file: they come back the same
//! from ODF and from LibreOffice (which is skipped if it is not installed).
use ooxml::chart::{data, preset, AxisLine, Blanks, Chart, ErrorBars, ErrorSize, Grouping, Kind, LabelPos, Marker, Marks, Pos, Series, Symbol, Ticks, Trend, TrendKind};
use render::Fonts;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Charts with something of everything, each with a name to say which one fails.
fn samples() -> Vec<(String, Chart)> {
    let names = ["columns", "bars", "lines", "areas", "pie", "scatter", "ring", "radar", "bubbles", "stock", "combined"];
    let new = |k| preset::sample(k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let mut v: Vec<(String, Chart)> = names.iter().enumerate().map(|(k, n)| (n.to_string(), new(k))).collect();
    let mut add = |n: &str, k, f: &dyn Fn(&mut Chart)| {
        let mut g = new(k);
        f(&mut g);
        v.push((n.to_string(), g));
    };
    add("titles and legend", preset::COLUMNS, &|g| {
        (g.title, g.x.title, g.y.title) = (Some("Main".into()), Some("Across".into()), Some("Up".into()));
        g.legend = Some(Pos::Top);
        g.groups[0].gap = 40;
    });
    add("no legend", preset::BARS, &|g| (g.legend, g.groups[0].grouping, g.groups[0].overlap) = (None, Grouping::Pct, 100));
    add("stacked", preset::COLUMNS, &|g| (g.groups[0].grouping, g.groups[0].overlap, g.legend) = (Grouping::Yes, 100, Some(Pos::Left)));
    add("scale", preset::LINES, &|g| {
        (g.y.min, g.y.max, g.y.step, g.y.format) = (Some(-1.), Some(8.), Some(3.), Some("0.00".into()));
        (g.y.minor_grid, g.x.grid) = (true, true);
        g.legend = Some(Pos::Right);
    });
    add("axes in detail", preset::SCATTER, &|g| {
        (g.y.step, g.y.minor_step, g.y.marks, g.y.minor_marks, g.y.line) = (Some(2.), Some(0.5), Marks::Out, Marks::In, AxisLine::Color(0x112233));
        (g.x.cross, g.x.marks, g.x.ticks, g.y.cross) = (Some(1.), Marks::Cross, Ticks::Low, Some(2.));
    });
    add("axes at the end", preset::COLUMNS, &|g| (g.y.at_end, g.y.ticks, g.x.marks, g.groups[0].overlap) = (true, Ticks::High, Marks::Out, 30));
    add("trend and error in detail", preset::SCATTER, &|g| {
        let s = g.series_mut().next().unwrap();
        s.trends = vec![Trend { name: Some("Mine".into()), backward: 0.5, forward: 1., intercept: Some(1.), color: Some(0x334455), ..Trend::new(TrendKind::Linear) }];
        s.errors = vec![ErrorBars { horizontal: true, plus: true, minus: false, cap: true, size: ErrorSize::Fixed(0.25), color: Some(0x556677) }];
    });
    add("separator", preset::PIE, &|g| {
        let s = g.series_mut().next().unwrap();
        (s.labels.value, s.labels.category, s.labels.separator) = (true, true, Some(", ".into()));
    });
    add("hidden cells too", preset::COLUMNS, &|g| g.hidden_cells = true);
    add("logarithm and reversed", preset::COLUMNS, &|g| (g.y.log, g.x.reversed) = (Some(10.), true));
    add("hidden axis", preset::COLUMNS, &|g| (g.y.hidden, g.y.grid) = (true, false));
    add("labels", preset::COLUMNS, &|g| {
        for s in g.series_mut() {
            (s.labels.value, s.labels.pos) = (true, Some(LabelPos::InsideEnd));
        }
    });
    add("labels of slices", preset::PIE, &|g| {
        let s = g.series_mut().next().unwrap();
        (s.labels.percent, s.labels.category, s.labels.pos) = (true, true, Some(LabelPos::Outside));
    });
    add("turned pie", preset::PIE, &|g| {
        g.groups[0].angle = 90.;
        let s = g.series_mut().next().unwrap();
        s.point_explosion = vec![(1, 25)];
        s.point_colors = vec![(0, 0x112233), (1, 0x445566), (2, 0x778899), (3, 0xAABBCC)];
    });
    add("markers", preset::LINES, &|g| {
        for (s, k) in g.series_mut().zip([Symbol::Circle, Symbol::Square, Symbol::Triangle]) {
            s.marker = Some(Marker { symbol: k, size: Some(9.), color: None });
        }
        g.series_mut().next().unwrap().color = Some(0xC00000);
        g.blanks = Blanks::Zero;
    });
    add("smooth", preset::SCATTER, &|g| g.series_mut().for_each(|s| (s.line, s.smooth) = (true, true)));
    for (n, k) in [("linear", TrendKind::Linear), ("log", TrendKind::Log), ("exp", TrendKind::Exp), ("power", TrendKind::Power), ("poly", TrendKind::Poly(3)), ("moving", TrendKind::Moving(2))] {
        add(&format!("trend {n}"), preset::SCATTER, &|g| {
            let on = !matches!(k, TrendKind::Moving(_));
            g.series_mut().next().unwrap().trends = vec![Trend { equation: on, r2: on, ..Trend::new(k) }];
        });
    }
    for (n, k) in [("fixed", ErrorSize::Fixed(0.5)), ("percent", ErrorSize::Percent(10.)), ("deviation", ErrorSize::Deviation(1.)), ("standard", ErrorSize::StandardError)] {
        add(&format!("error {n}"), preset::COLUMNS, &|g| g.series_mut().next().unwrap().errors = vec![ErrorBars { horizontal: false, plus: true, minus: n != "percent", cap: true, size: k.clone(), color: None }]);
    }
    add("second axis", preset::COMBINED, &|g| {
        preset::set_secondary(g, 2, true);
        (g.y2.title, g.y2.max) = (Some("Other".into()), Some(20.));
    });
    add("filled net", preset::RADAR, &|g| (g.groups[0].kind, g.groups[0].markers) = (Kind::Radar { filled: true }, false));
    add("candles", preset::STOCK, &|g| {
        let mut s = g.groups[0].series[0].clone();
        s.name = "O".into();
        s.values = vec![Some(30.), Some(33.), Some(32.), Some(36.)];
        g.groups[0].series.insert(0, s);
        g.groups[0].candles = true;
        let t = renumbered(g);
        data::apply(g, &t, data::SHEET);
    });
    add("surface", preset::SURFACE, &|_| {});
    add("map of lines", preset::SURFACE, &|g| (g.groups[0].kind, g.groups[0].tilt, g.groups[0].angle, g.groups[0].bands) = (Kind::Surface { wire: true }, Some(90.), 0., vec![(1, 0x102030)]));
    add("a hole in the data", preset::LINES, &|g| g.series_mut().next().unwrap().values[1] = None);
    v
}
fn renumbered(g: &Chart) -> data::Table {
    data::table(g)
}

/// What has to stay, one line for each thing.
fn view(g: &Chart) -> Vec<String> {
    let mut v = vec![format!("title {:?}", g.shown_title()), format!("legend {:?} hidden cells {}", g.legend, g.hidden_cells)];
    let round = |x: Option<f64>| x.map(|x| (x * 1e6).round() / 1e6);
    let axes = !g.groups.iter().any(|q| q.kind.is_round());
    if axes {
        let mut a = vec![("x", &g.x), ("y", &g.y)];
        if g.groups.iter().any(|q| q.secondary) {
            a.push(("y2", &g.y2));
        }
        for (n, a) in a {
            if !a.hidden {
                v.push(format!("{n}: texts {:?} end {} cross {:?} marks {:?} {:?} minor {:?}", a.ticks, a.at_end && n != "y2", a.cross.filter(|c| *c != 0.), a.marks, a.minor_marks, round(a.minor_step)));
                // Without one, in ODF it is that grey.
                if let AxisLine::Color(c) = Some(a.line).filter(|l| !matches!(l, AxisLine::Color(0xB3B3B3 | 0x8B8B8B))).unwrap_or_default() {
                    v.push(format!("{n}: line {c:06X}"));
                }
            }
            v.push(format!("{n}: title {:?} min {:?} max {:?} step {:?} log {} reversed {} hidden {} grid {} {}", a.title, round(a.min), round(a.max), round(a.step), a.log.is_some(), a.reversed, a.hidden, a.grid, a.minor_grid));
        }
    }
    for q in &g.groups {
        if matches!(q.kind, Kind::Surface { .. }) {
            v.push(format!("seen from {:?} {} {:?}", q.tilt, q.angle, q.bands));
        }
        v.push(format!("group {:?} {:?} overlap {} secondary {} angle {}", q.kind, q.grouping, if matches!(q.kind, Kind::Bars { .. }) { q.overlap } else { 0 }, q.secondary, if q.kind.is_round() { q.angle.round() } else { 0. }));
        for s in &q.series {
            let xs = if q.kind.is_xy() { format!("{:?}", s.xs) } else { format!("{:?}", s.categories) };
            v.push(format!("  {} {:?} {xs} {:?}", s.name, s.values, if q.kind == Kind::Bubbles { &s.sizes[..] } else { &[] }));
            v.push(format!("  labels {} {} {} smooth {}", s.labels.value, s.labels.percent, s.labels.category, s.smooth));
            if s.labels.value && s.labels.category {
                v.push(format!("  separator {:?}", s.labels.separator));
            }
            v.extend(s.trends.iter().map(|t| format!("  trend {:?} {} {} {:?} {} {} {:?} {:?}", t.kind, t.equation, t.r2, t.name, t.backward, t.forward, t.intercept, t.color)));
            v.extend(s.errors.iter().map(|e| format!("  error {:?} {} {} {}", e.size, e.horizontal, e.plus, e.minus)));
            v.push(format!("  marker {:?} apart {:?} {:?}", mark(q.markers, s), s.explosion, s.point_explosion));
        }
    }
    v
}
/// Only whether it has one, and which if it was chosen.
fn mark(by_default: bool, s: &Series) -> String {
    match s.marker.map(|m| m.symbol) {
        Some(Symbol::Auto) => "some".into(),
        None if by_default => "some".into(),
        None | Some(Symbol::None) => "none".into(),
        Some(s) => format!("{s:?}"),
    }
}

// ---------- The three kinds of file ----------

fn document(v: &[(String, Chart)]) -> Vec<u8> {
    let mut e = document::edit::Editor::new(document::blank::template().write().unwrap()).unwrap();
    let mut s = (e.start(), e.start());
    for (n, g) in v {
        s = e.write(s, n, &[]).unwrap();
        s = e.split(s).unwrap();
        s = e.insert_chart(s, g, data::book(&data::table(g).rows).unwrap()).unwrap();
        s = e.split(s).unwrap();
    }
    e.bytes().unwrap()
}
fn of_document(b: Vec<u8>) -> Vec<Chart> {
    let mut e = document::edit::Editor::new(b).unwrap();
    (1..60_000).filter(|i| e.is_chart(*i)).collect::<Vec<_>>().into_iter().filter_map(|i| Some(e.chart(i)?.0)).collect()
}
fn slides(v: &[(String, Chart)]) -> Vec<u8> {
    let mut f = Fonts::default();
    let mut e = presentation::edit::Editor::blank();
    for (_, g) in v {
        let i = e.num() - 1;
        e.insert_chart(i, g, data::book(&data::table(g).rows).unwrap(), &mut f).unwrap();
        e.new_slide(Some(i), 0).unwrap();
    }
    e.bytes().unwrap()
}
fn of_slides(b: Vec<u8>) -> Vec<Chart> {
    let mut f = Fonts::default();
    let mut e = presentation::edit::Editor::new(b).unwrap();
    let mut o = vec![];
    for i in 0..e.num() {
        for s in 1..400 {
            if e.is_chart(i, s) {
                o.extend(e.chart(i, s, &mut f).map(|x| x.0));
            }
        }
    }
    o
}
/// Each chart with its data in a sheet of its own.
fn sheets(v: &[(String, Chart)]) -> Vec<u8> {
    use spreadsheet::edit::Editor;
    let mut q = spreadsheet::blank::template("S0");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    for (i, (_, g)) in v.iter().enumerate() {
        if i > 0 {
            e.add_sheet(&mut l, i - 1).unwrap();
        }
        let t = data::table(g);
        let text = |v: &data::Value| match v {
            data::Value::Blank => String::new(),
            data::Value::Number(n) => n.to_string().replace('.', ","),
            data::Value::Text(t) => t.clone(),
        };
        e.write(&mut l, i, t.rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, v)| (f as u32, c as u32, text(v)))).collect()).unwrap();
        let k = e.insert_chart(&mut l, i, spreadsheet::Range { f0: 0, c0: 0, f1: t.rows.len() as u32 - 1, c1: t.columns.len() as u32 - 1 }, 0).unwrap();
        let mut g = g.clone();
        data::apply(&mut g, &t, &l.sheets[i].name.clone());
        e.set_chart(&mut l, i, k, &g).unwrap();
    }
    e.bytes(&l).unwrap()
}
fn of_sheets(b: Vec<u8>) -> Vec<Chart> {
    let l = spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    l.sheets.iter().enumerate().flat_map(|(i, h)| h.objects.iter().filter_map(move |o| if let spreadsheet::Content::Chart(g) = &o.content { Some((i, g)) } else { None })).map(|(i, g)| l.refreshed_chart(g, i)).collect()
}

struct Format {
    ext: &'static str,
    odf: &'static str,
    /// Filters of LibreOffice, for each one.
    filters: [&'static str; 2],
    make: fn(&[(String, Chart)]) -> Vec<u8>,
    read: fn(Vec<u8>) -> Vec<Chart>,
    to_odf: fn(&[u8]) -> Vec<u8>,
    from_odf: fn(&[u8]) -> Vec<u8>,
}
const FORMATS: [Format; 3] = [
    Format { ext: "docx", odf: "odt", filters: ["docx:MS Word 2007 XML", "odt:writer8"], make: document, read: of_document, to_odf: |b| odf::text::from_docx(b).unwrap().bytes, from_odf: |b| odf::text::to_docx(b).unwrap().bytes },
    Format { ext: "pptx", odf: "odp", filters: ["pptx:Impress MS PowerPoint 2007 XML", "odp:impress8"], make: slides, read: of_slides, to_odf: |b| odf::slides::from_pptx(b).unwrap().bytes, from_odf: |b| odf::slides::to_pptx(b).unwrap().bytes },
    Format { ext: "xlsx", odf: "ods", filters: ["xlsx:Calc MS Excel 2007 XML", "ods:calc8"], make: sheets, read: of_sheets, to_odf: |b| odf::sheets::from_xlsx(b).unwrap().bytes, from_odf: |b| odf::sheets::to_xlsx(b).unwrap().bytes },
];

/// What is different, except what `known` says that cannot be the same.
fn compare(what: &str, expected: &[(String, Chart)], got: &[Chart], known: &dyn Fn(&str, &str, &str) -> bool, bad: &mut Vec<String>) {
    if got.len() != expected.len() {
        bad.push(format!("{what}: {} charts instead of {}", got.len(), expected.len()));
        return;
    }
    for ((n, a), b) in expected.iter().zip(got) {
        // The colours that were chosen.
        for (x, y) in a.series().zip(b.series()) {
            if x.color.is_some() && x.color != y.color || !x.point_colors.iter().all(|c| y.point_colors.contains(c)) {
                bad.push(format!("{what}, {n}: colours of {}: {:?} {:?}", x.name, y.color, y.point_colors));
            }
        }
        let (a, b) = (view(a), view(b));
        for i in 0..a.len().max(b.len()) {
            let (x, y) = (a.get(i).map_or("", |s| s), b.get(i).map_or("", |s| s));
            // An automatic mark becomes the one it was drawn with.
            let marks = x.contains("marker \"some\"") && !y.contains("marker \"none\"") && x.split(" apart ").last() == y.split(" apart ").last();
            if x != y && !marks && !known(n, x, y) {
                bad.push(format!("{what}, {n}:\n   {x}\n   {y}"));
            }
        }
    }
}

#[test]
fn odf_and_back() {
    let v = samples();
    let mut bad = vec![];
    for f in &FORMATS {
        let b = (f.make)(&v);
        compare(f.ext, &v, &(f.read)(b.clone()), &|_, _, _| false, &mut bad);
        compare(f.odf, &v, &(f.read)((f.from_odf)(&(f.to_odf)(&b))), &|_, _, _| false, &mut bad);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Those of Office 2016, some with more than what they come with.
fn modern_ones() -> Vec<(String, Chart)> {
    use ooxml::chart::modern::{self, Modern};
    (0..modern::COUNT)
        .map(|k| {
            let mut g = preset::sample(preset::COUNT + k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
            g.title = Some(format!("One & \"two\" {k}"));
            if let Some(Modern::Waterfall { totals, .. }) = &mut g.modern {
                *totals = vec![3];
            }
            g.series_mut().next().unwrap().color = Some(0x336699);
            (format!("modern {k}"), g)
        })
        .collect()
}
/// They come back from ODF as what they are, and there they look like something.
#[test]
fn modern_ones_in_odf_and_back() {
    let v = modern_ones();
    for f in &FORMATS[..2] {
        let b = (f.make)(&v);
        let theirs = (f.to_odf)(&b);
        // As the file says them: a funnel has no axis of values, nor its lines.
        let modern = |b: Vec<u8>| {
            let mut v: Vec<Chart> = (f.read)(b).into_iter().filter(|g| g.modern.is_some()).collect();
            v.dedup_by(|a, b| a.title == b.title);
            v
        };
        let v = modern(b);
        assert_eq!(v.len(), modern_ones().len());
        testdir::package::check("modern charts", &theirs);
        let mut c = (f.from_odf)(&theirs);
        for again in 0..2 {
            testdir::package::check("modern charts", &c);
            let got = modern(c.clone());
            assert_eq!(got.len(), v.len(), "{}", f.ext);
            for (n, (a, b)) in v.iter().zip(&got).enumerate() {
                assert_eq!((&a.modern, &a.title, a.legend, view(a)), (&b.modern, &b.title, b.legend, view(b)), "{} {n} {again}", f.ext);
                let (x, y) = (a.series().next().unwrap(), b.series().next().unwrap());
                assert_eq!((x.color, &x.levels), (y.color, &y.levels));
            }
            c = (f.from_odf)(&(f.to_odf)(&c));
        }
    }
}
/// What LibreOffice shows and saves is something, and in the slides, where it knows them, the same.
#[test]
fn modern_ones_in_libreoffice() {
    if !Path::new(SOFFICE).exists() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-modern-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let v = modern_ones();
    let mut bad = vec![];
    for f in &FORMATS {
        let b = (f.make)(&v);
        let (own, theirs) = (dir.join(format!("a.{}", f.ext)), dir.join(format!("a.{}", f.odf)));
        std::fs::write(&own, &b).unwrap();
        std::fs::write(&theirs, (f.to_odf)(&b)).unwrap();
        for p in [&own, &theirs] {
            for (k, filter) in f.filters.iter().enumerate() {
                let b = convert(&dir, filter, p);
                let b = if k == 1 { (f.from_odf)(&b) } else { b };
                let got = (f.read)(b);
                for (n, a) in &v {
                    let of: Vec<&Chart> = got.iter().filter(|g| g.title == a.title).collect();
                    let values = |g: &Chart| g.series().next().map(|s| s.values.clone());
                    let same = of.iter().any(|g| g.modern.as_ref().map(std::mem::discriminant) == a.modern.as_ref().map(std::mem::discriminant) && values(g) == values(a));
                    let some = of.iter().any(|g| g.series().any(|s| s.values.iter().flatten().any(|v| *v != 0.)));
                    println!("{} {filter} {n}: {}", p.extension().unwrap().display(), if same { "same" } else if some { "like" } else { "NOTHING" });
                    if !some {
                        bad.push(format!("{} {filter} {n}", p.display()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
}

const SOFFICE: &str = "/usr/bin/soffice";
/// Converts with its own profile, without a window.
fn convert(dir: &Path, filter: &str, file: &Path) -> Vec<u8> {
    let ext = filter.split(':').next().unwrap();
    let output = dir.join(format!("out-{ext}-{}", file.extension().unwrap().to_str().unwrap()));
    std::fs::create_dir_all(&output).unwrap();
    let st = Command::new("timeout")
        .args(["120", SOFFICE])
        .arg(format!("-env:UserInstallation=file://{}", dir.join("profile").display()))
        .args(["--headless", "--norestore", "--convert-to", filter, "--outdir"])
        .arg(&output)
        .arg(file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "soffice: {filter}: {st:?}");
    std::fs::read(output.join(file.with_extension(ext).file_name().unwrap())).unwrap()
}

#[test]
fn libreoffice_and_back() {
    if !Path::new(SOFFICE).exists() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-charts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // It has no surfaces: it opens them empty and saves columns.
    let v: Vec<_> = samples().into_iter().filter(|c| !matches!(c.1.groups[0].kind, Kind::Surface { .. })).collect();
    let mut bad = vec![];
    for f in &FORMATS {
        let b = (f.make)(&v);
        let (own, theirs) = (dir.join(format!("a.{}", f.ext)), dir.join(format!("a.{}", f.odf)));
        std::fs::write(&own, &b).unwrap();
        std::fs::write(&theirs, (f.to_odf)(&b)).unwrap();
        // Ours read by LibreOffice, and what it writes read by us; from both kinds of file.
        for (n, p) in [(f.ext, &own), (f.odf, &theirs)] {
            for (k, filter) in f.filters.iter().enumerate() {
                let b = convert(&dir, filter, p);
                let b = if k == 1 { (f.from_odf)(&b) } else { b };
                // Writer writes the lows of a stock chart before the highs, each with its name.
                let known = |chart: &str, a: &str, b: &str| (chart == "stock" || chart == "candles") && n == "docx" && k == 0 && a.trim()[..1].contains(['A', 'B']) && b.trim()[..1].contains(['A', 'B'])
                    // It writes the automatic step of the small marks as a number.
                    || a.contains(" minor None") && a.split(" minor ").next() == b.split(" minor ").next()
                    // And the automatic colour of a trend line.
                    || a.contains(" trend ") && a.strip_suffix("None").is_some_and(|a| b.starts_with(a));
                compare(&format!("{n} to {}", [f.ext, f.odf][k]), &v, &(f.read)(b), &known, &mut bad);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
}
