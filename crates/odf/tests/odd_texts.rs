//! Unusual texts and numbers in every place of a workbook where somebody writes: what is taken can be saved as
//! XLSX and as ODS, and is read again.
use spreadsheet::edit::Editor;
use spreadsheet::shapes::Shape;
use spreadsheet::{Range, Restyle, Workbook};

type Act = fn(&mut Editor, &mut Workbook, &str) -> Result<(), String>;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn put(e: &mut Editor, l: &mut Workbook, c: &str, t: &str) -> Result<(), String> {
    let p = spreadsheet::cell_ref(c).unwrap();
    e.write(l, 0, vec![(p.0, p.1, t.to_string())])
}
fn bring(e: &mut Editor, l: &mut Workbook, x: &str) -> Result<(), String> {
    let c = spreadsheet::brought::choices(x.as_bytes())?;
    let b = spreadsheet::brought::extract(x.as_bytes(), &c.list.get(c.best).ok_or("nothing")?.which)?;
    e.put_brought(l, 0, (5, 0), &b, None).map(drop)
}
fn change_chart(e: &mut Editor, l: &mut Workbook, f: impl Fn(&mut ooxml::chart::Chart)) -> Result<(), String> {
    let k = e.insert_chart(l, 0, r("A1:B4"), 0)?;
    let spreadsheet::Content::Chart(g) = &l.sheets[0].objects[k].content else { return Err(String::new()) };
    let mut g = (**g).clone();
    f(&mut g);
    e.set_chart(l, 0, k, &g)
}

const PLACES: &[(&str, Act)] = &[
    ("typed", |e, l, t| put(e, l, "D1", t)),
    ("typed as text", |e, l, t| put(e, l, "D1", &format!("'{t}"))),
    ("in a text cell", |e, l, t| {
        e.style(l, 0, r("D1"), &|_, _| vec![Restyle::Format("@".into())])?;
        put(e, l, "D1", t)
    }),
    ("formula", |e, l, t| put(e, l, "D1", &format!("=\"{}\"&A2", t.replace('"', "\"\"")))),
    ("pasted", |e, l, t| e.paste_text(l, 0, (3, 3), t).map(|_| ())),
    ("pasted page", |e, l, t| {
        let t = t.replace('&', "&amp;").replace('<', "&lt;");
        let p = spreadsheet::clip_table::read_html(&format!("<table><tr><td>{t}</td><td><b>{t}</b>a</td></tr></table>")).ok_or("")?;
        e.paste_table(l, 0, (3, 3), &p, true).map(|_| ())
    }),
    ("upper case", |e, l, t| {
        put(e, l, "D1", &format!("'{t}"))?;
        e.change_texts(l, 0, &[r("D1")], &|t| t.to_uppercase())
    }),
    ("longer", |e, l, t| {
        put(e, l, "D1", &format!("'{t}"))?;
        e.change_texts(l, 0, &[r("D1")], &|t| format!("{t}{t}\r\u{1}"))
    }),
    ("joined", |e, l, t| {
        put(e, l, "D1", &format!("'{t}"))?;
        put(e, l, "D2", &format!("'{t}"))?;
        e.merge_keeping(l, 0, r("D1:D2"), spreadsheet::merging::Keep::Joined)
    }),
    ("filled", |e, l, t| {
        put(e, l, "D1", t)?;
        e.fill_in(l, 0, r("D1"), r("D1:D9"))
    }),
    ("sorted", |e, l, t| {
        put(e, l, "A3", t)?;
        e.sort(l, 0, r("A1:B4"), 0, true)
    }),
    ("table", |e, l, t| {
        put(e, l, "A1", t)?;
        put(e, l, "B1", &format!("'{t}"))?;
        e.create_table(l, 0, r("A1:B4"), true, None).map(|_| ())
    }),
    ("table header", |e, l, t| {
        e.create_table(l, 0, r("A1:B4"), true, None)?;
        put(e, l, "D3", "=SUMA(Tabla1[n])")?;
        put(e, l, "B1", t)
    }),
    ("table name", |e, l, t| {
        e.create_table(l, 0, r("A1:B4"), true, None)?;
        let x = spreadsheet::TableSettings { name: t.into(), ..spreadsheet::TableSettings::of(&l.sheets[0].tables[0]) };
        e.set_table(l, 0, 0, &x)
    }),
    ("filter", |e, l, t| {
        put(e, l, "A3", t)?;
        e.filter_values(l, 0, Some(r("A1:B4")))?;
        e.filter_column(l, 0, 0, Some(vec![t.into()]))
    }),
    ("sheet", |e, l, t| {
        put(e, l, "D1", "=Hoja1!A2")?;
        e.rename(l, 0, t)
    }),
    ("name", |e, l, t| {
        e.define_name(l, None, t, None, "Hoja1!$A$1")?;
        put(e, l, "D1", &format!("={t}"))
    }),
    ("name of a text", |e, l, t| e.define_name(l, None, "nombre", None, &format!("=\"{}\"", t.replace('"', "\"\"")))),
    ("note", |e, l, t| e.set_comment(l, 0, (1, 1), Some(t.into()))),
    ("thread", |e, l, t| {
        use spreadsheet::threads::Talk;
        e.talk(l, 0, (1, 1), t, Talk::New(t.into()))?;
        e.talk(l, 0, (1, 1), "b", Talk::Reply(t.into()))
    }),
    ("link", |e, l, t| e.link(l, 0, (1, 1), Some(t.into()), None)),
    ("web link", |e, l, t| e.link_with_tip(l, 0, (1, 1), Some(format!("https://e.org/{t}")), Some(t.into()), t.into())),
    ("place link", |e, l, t| e.link_with_tip(l, 0, (1, 1), Some("#Hoja1!A1".into()), Some(t.into()), t.into())),
    ("validation list", |e, l, t| {
        let v = spreadsheet::validation::Validation { ranges: vec![r("D1")], class: spreadsheet::validation::Class::List, f1: format!("\"{}\"", t.replace('"', "\"\"")), dropdown: true, ..Default::default() };
        e.validate(l, 0, r("D1"), Some(v))
    }),
    ("validation messages", |e, l, t| {
        let m = Some((t.to_string(), t.to_string()));
        let v = spreadsheet::validation::Validation { ranges: vec![r("D1")], class: spreadsheet::validation::Class::Whole, operator: "equal".into(), f1: "1".into(), input: m.clone(), error: m, ..Default::default() };
        e.validate(l, 0, r("D1"), Some(v))
    }),
    ("condition", |e, l, t| {
        use spreadsheet::rules::{Definition, NewRule, RuleSource};
        let d = Definition { kind: "containsText".into(), operator: "containsText".into(), text: t.into(), ..Default::default() };
        let x = Definition { kind: "cellIs".into(), operator: "equal".into(), formulas: vec![format!("\"{}\"", t.replace('"', "\"\""))], ..Default::default() };
        e.conditional(l, 0, [d, x].map(|d| NewRule { ranges: vec![r("A1:B4")], source: RuleSource::New(d, Some(Default::default())) }).to_vec())
    }),
    ("header", |e, l, t| e.headers_and_footers(l, 0, (format!("&L{t}"), format!("&C{t}")), None, None)),
    ("simple header", |e, l, t| e.set_header_footer(l, 0, true, t, true)),
    ("scenario", |e, l, t| {
        put(e, l, "A2", t)?;
        e.save_scenario(l, 0, t, t, &[r("A2:B2")])
    }),
    ("allowed range", |e, l, t| e.set_allowed_ranges(l, 0, vec![spreadsheet::allowed_ranges::Allowed::new(t.into(), vec![r("A1")])])),
    ("cell style", |e, l, t| e.new_cell_style(l, 0, r("A1"), t)),
    // Excel takes 255 letters in one.
    ("number format", |e, l, t| if t.chars().count() > 200 { Err(String::new()) } else { e.style(l, 0, r("B2"), &|_, _| vec![Restyle::Format(t.into())]) }),
    ("number format of a text", |e, l, t| if t.chars().count() > 200 { Err(String::new()) } else { e.style(l, 0, r("B2"), &|_, _| vec![Restyle::Format(format!("0\"{t}\""))]) }),
    ("font", |e, l, t| e.style(l, 0, r("B2"), &|_, _| vec![Restyle::Font(t.into())])),
    ("shape", |e, l, t| {
        let k = e.insert_shape(l, 0, [40., 30., 100., 40.], &Shape { text: t.into(), ..Shape::new("rect") })?;
        e.set_description(l, 0, k, t)?;
        e.rename_item(l, 0, k, t)
    }),
    ("chart of it", |e, l, t| {
        put(e, l, "A2", t)?;
        put(e, l, "B1", t)?;
        put(e, l, "B2", t)?;
        change_chart(e, l, |_| {})
    }),
    ("chart title", |e, l, t| change_chart(e, l, |g| g.title = Some(t.into()))),
    ("pivot", |e, l, t| {
        use spreadsheet::pivot::{Data, Definition, Function};
        put(e, l, "A2", t)?;
        put(e, l, "B1", t)?;
        let mut d = Definition::fresh(0, r("A1:B4"));
        (d.rows, d.values) = (vec![0], vec![Data::new(1, Function::Sum)]);
        e.create_pivot(l, &d, spreadsheet::Target::NewSheet)?;
        // Read again: the pivot goes on with what the file says of it.
        Ok(())
    }),
    ("tracked", |e, l, t| {
        e.record_changes(l, true)?;
        put(e, l, "A2", t)?;
        put(e, l, "A2", "b")?;
        put(e, l, "A2", &format!("'{t}"))
    }),
    ("opened CSV", |e, l, t| {
        let b = format!("a;b\n{t};\"{}\"\n1;=A1\n", t.replace('"', "\"\"")).into_bytes();
        *l = spreadsheet::csv::read(spreadsheet::csv::decode(b.clone()), "a".into());
        *e = Editor::new(b, true).map_err(|m| m.to_string())?;
        e.to_excel(l)
    }),
    ("brought from an XML", |e, l, t| {
        let t = t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        bring(e, l, &format!("<r><d a=\"{t}\"><b>{t}</b></d><d a=\"1\"><b><![CDATA[{t}]]></b></d></r>"))
    }),
    ("brought from a page", |e, l, t| {
        let t = t.replace('&', "&amp;").replace('<', "&lt;");
        bring(e, l, &format!("<html><table><tr><th>{t}<th>b<tr><td>{t}<td>1</table></html>"))
    }),
    ("properties", |e, l, t| {
        let p = ooxml::properties::Properties { title: t.into(), subject: t.into(), author: t.into(), words: t.into(), comments: t.into(), category: t.into(), last: t.into(), ..Default::default() };
        (*l, *e) = read(&ooxml::properties::set_in_ooxml(e.bytes(l)?, &p)?)?;
        let o = ods(&e.bytes(l)?)?;
        (*l, *e) = read(&odf::sheets::to_xlsx(&ooxml::properties::set_in_odf(o, &p)?)?.bytes)?;
        Ok(())
    }),
    ("array", |e, l, t| e.write_array(l, 0, r("D1:E2"), &format!("=A1:B2&\"{}\"", t.replace('"', "\"\""))).map(|_| ())),
];

/// What the tools do with numbers that are nearly too big, or that nothing is left of.
const BIG: &[(&str, Act)] = &[
    ("linear series", |e, l, t| {
        put(e, l, "D1", "1E308")?;
        e.fill_series(l, 0, r("D1:D9"), false, spreadsheet::data::Series::Linear, number(t), None).map(|_| ())
    }),
    ("geometric series", |e, l, t| {
        put(e, l, "D1", "1E308")?;
        e.fill_series(l, 0, r("D1:D9"), false, spreadsheet::data::Series::Geometric, number(t), None).map(|_| ())
    }),
    ("long series", |e, l, t| {
        put(e, l, "D1", "1E308")?;
        e.fill_series(l, 0, r("D1:D2000"), false, spreadsheet::data::Series::Geometric, number(t), None).map(|_| ())
    }),
    ("filled down", |e, l, t| {
        put(e, l, "D1", "1E308")?;
        put(e, l, "D2", t)?;
        e.fill_in(l, 0, r("D1:D2"), r("D1:D99"))
    }),
    ("filled far", |e, l, t| {
        put(e, l, "D1", "1E308")?;
        put(e, l, "D2", t)?;
        e.fill_in(l, 0, r("D1:D2"), r("D1:D2000"))
    }),
    ("multiplied", |e, l, t| {
        use spreadsheet::paste::{Operation, Special};
        put(e, l, "D1", t)?;
        let c = Editor::copy(l, 0, r("D1"), String::new(), false);
        for operation in [Operation::Add, Operation::Subtract, Operation::Multiply, Operation::Divide, Operation::Multiply, Operation::Multiply] {
            e.paste_special(l, 0, r("A1:D9"), &c, Special { operation, ..Default::default() })?;
        }
        Ok(())
    }),
    ("statistics", |e, l, t| {
        for c in ["D1", "D2", "D3"] {
            put(e, l, c, t)?;
        }
        put(e, l, "D4", "-1E308")?;
        e.statistics(l, 0, r("D1:D4"), false).map(|_| ())
    }),
    ("consolidated", |e, l, t| {
        use spreadsheet::pivot::{Data, Definition, Function};
        for c in ["B2", "B3", "B4"] {
            put(e, l, c, t)?;
        }
        let mut d = Definition::fresh(0, r("A1:B4"));
        d.rows = vec![0];
        d.values = Function::all().map(|f| Data::new(1, f)).collect();
        e.create_pivot(l, &d, spreadsheet::Target::NewSheet).map(|_| ())
    }),
    ("random", |e, l, t| e.fill_random(l, 0, &[r("D1:D9")], spreadsheet::sheet_extras::Spread::Normal(number(t), number(t).abs()), Some(2), 7)),
    ("chart of them", |e, l, t| {
        for c in ["B2", "B3", "B4"] {
            put(e, l, c, t)?;
        }
        change_chart(e, l, |_| {})
    }),
];
fn number(t: &str) -> f64 {
    t.parse().unwrap()
}
fn read(b: &[u8]) -> Result<(Workbook, Editor), String> {
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?, &mut |_| {}).map_err(|e| e.to_string())?;
    Ok((l, Editor::new(b.to_vec(), false).map_err(|e| e.to_string())?))
}
fn again(l: &mut Workbook, e: &mut Editor) -> Result<Vec<u8>, String> {
    put(e, l, "F9", "1").and_then(|()| e.bytes(l))
}
fn ods(b: &[u8]) -> Result<Vec<u8>, String> {
    let x = spreadsheet::for_ods_and(b)?.0;
    Ok(odf::sheets::from_xlsx(x.as_ref().unwrap_or(&b.to_vec()))?.bytes)
}
/// Every cell as it is seen, without what no letter draws.
fn seen(l: &Workbook) -> Vec<String> {
    let clean = |t: String| t.chars().filter(|c| *c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect::<String>();
    let all = Range { f0: 0, c0: 0, f1: 99, c1: 99 };
    let cells = |h: &std::sync::Arc<spreadsheet::Sheet>| h.in_range(all).map(|c| (c.0, c.1.col as u32)).filter(|p| *p != (8, 5)).map(|(f, c)| format!("{}{}={}", spreadsheet::letters(c), f + 1, clean(l.visible(h, f, c)))).filter(|t| !t.ends_with('=')).collect::<Vec<_>>();
    l.sheets.iter().flat_map(|h| std::iter::once(h.name.clone()).chain(cells(h)).collect::<Vec<_>>()).collect()
}
fn same(a: &[String], b: &Workbook, what: &str) -> Result<(), String> {
    let b = seen(b);
    let cut = |t: Option<&String>| t.map(|t| t.chars().take(40).collect::<String>());
    match (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i)) {
        Some(i) => Err(format!("{what} says {:?}, and not {:?}", cut(b.get(i)), cut(a.get(i)))),
        None => Ok(()),
    }
}
fn round(e: &mut Editor, l: &mut Workbook) -> Result<(), String> {
    let was = seen(l);
    let b = e.bytes(l).map_err(|m| format!("not saved: {m}"))?;
    let (mut m, mut f) = read(&b).map_err(|m| format!("not read: {m}"))?;
    same(&was, &m, "XLSX")?;
    let b = again(&mut m, &mut f).map_err(|m| format!("not saved again: {m}"))?;
    let o = ods(&b).map_err(|m| format!("not saved as ODS: {m}"))?;
    let x = odf::sheets::to_xlsx(&o).map_err(|m| format!("ODS not read: {m}"))?.bytes;
    let (mut m, mut f) = read(&x).map_err(|m| format!("XLSX of the ODS not read: {m}"))?;
    same(&was, &m, "ODS")?;
    let b = again(&mut m, &mut f).map_err(|m| format!("not saved after ODS: {m}"))?;
    ods(&b).map(|_| ()).map_err(|m| format!("not saved as ODS again: {m}"))
}

fn all_right(places: &[(&str, Act)], texts: &[String]) {
    let blank = spreadsheet::blank::template("Hoja1").write().unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| for _ in 0..4 {
        s.spawn(|| loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some((place, act)) = places.get(k) else { return };
            let mut taken = 0;
            // The longest ones, only where the text of a cell goes.
            for t in texts.iter().filter(|t| k < 12 || t.len() < 10_000) {
                let short: String = t.chars().take(20).collect();
                let one = || {
                    let (mut l, mut e) = read(&blank).unwrap();
                    for (c, x) in [("A1", "a"), ("B1", "n"), ("A2", "x"), ("B2", "1"), ("A3", "y"), ("B3", "2"), ("A4", "z"), ("B4", "3")] {
                        put(&mut e, &mut l, c, x).unwrap();
                    }
                    // What is refused at once has not been written: nothing is lost later.
                    let taken = act(&mut e, &mut l, t).is_ok();
                    (taken, round(&mut e, &mut l))
                };
                match std::panic::catch_unwind(one) {
                    Ok((ok, r)) => {
                        taken += ok as usize;
                        if let Err(m) = r {
                            found.lock().unwrap().push(format!("{place} {short:?}: {m}"));
                        }
                    }
                    Err(_) => found.lock().unwrap().push(format!("{place} {short:?}: it closes")),
                }
            }
            assert!(taken > 0, "{place} takes nothing");
        });
    });
    let found = found.into_inner().unwrap();
    assert!(found.is_empty(), "{} not saved:\n{}", found.len(), found.join("\n"));
}
#[test]
fn everywhere_in_a_workbook() {
    all_right(PLACES, &testdir::odd::texts());
}
#[test]
fn numbers_at_the_end() {
    all_right(BIG, &["1E308", "-1E308", "1E-308", "5E-324", "0", "-0", "2", "-1.5"].map(String::from));
}
