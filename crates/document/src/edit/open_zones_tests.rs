use super::tracked_wide_tests::{open, p, pp, r, rr, table, cell};
use super::*;
use ooxml::protection::Allows;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
fn from(id: u32, who: &str) -> String {
    format!("<w:permStart w:id=\"{id}\" {who}/>")
}
fn all(id: u32) -> String {
    from(id, "w:edGrp=\"everyone\"")
}
fn to(id: u32) -> String {
    format!("<w:permEnd w:id=\"{id}\"/>")
}
fn doc(kind: &str, body: &str) -> Editor {
    let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let part = q.primary().unwrap();
    q.set(&part, format!("<w:document xmlns:w=\"{W}\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let mut e = open(&q.write().unwrap());
    if !kind.is_empty() {
        let s = (e.start(), e.start());
        e.protect(s, if kind == "comments" { Allows::Comments } else { Allows::Nothing }, "").unwrap();
    }
    e
}
/// «one [two] three», and then «four».
fn line() -> String {
    p(&[r("one "), all(1), r("two"), to(1), r(" three")].concat()) + &p(&r("four"))
}
fn text(e: &Editor) -> String {
    e.ids.iter().map(|p| e.logical(*p)).collect::<Vec<_>>().join("|")
}
fn at(e: &Editor, k: usize, i: u32) -> TextPos {
    TextPos { p: e.ids[k], i }
}
fn xml(e: &mut Editor) -> String {
    let b = e.bytes().unwrap();
    testdir::package::check("zones", &b);
    String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap()).unwrap()
}
#[test]
fn only_inside() {
    for kind in ["readOnly", "comments"] {
        let mut e = doc(kind, &line());
        let zone = (at(&e, 0, 4), at(&e, 0, 7));
        assert_eq!(e.open_zones(), [zone]);
        let was = xml(&mut e);
        // Outside, and what begins or ends outside.
        for (a, b) in [(0, 0), (3, 3), (8, 8), (0, 3), (2, 5), (5, 9), (0, 13)] {
            let s = (at(&e, 0, a), at(&e, 0, b));
            assert!(e.write(s, "x", &[]).is_err(), "{a} {b}");
            assert!(a == b || e.format_value(s, &[CharFormat::Bold(true)]).is_err(), "{a} {b}");
        }
        let four = (at(&e, 1, 0), at(&e, 1, 4));
        assert!(e.write(four, "", &[]).is_err());
        assert_eq!(xml(&mut e), was);
        // Inside, and at its edges.
        for (i, t) in [(4, "one xtwo three|four"), (5, "one txwo three|four"), (7, "one twox three|four")] {
            let s = at(&e, 0, i);
            let d = e.write((s, s), "x", &[]).unwrap();
            assert_eq!((text(&e), d.0.i), (t.into(), i + 1));
            let d = e.write(d, "y", &[]).unwrap();
            assert_eq!(d.0.i, i + 2);
            let x = xml(&mut e);
            let (a, b) = (x.find("permStart").unwrap(), x.find("permEnd").unwrap());
            assert!((a..b).contains(&x.find('x').map(|_| x.find("xy").unwrap()).unwrap()), "{x}");
            while text(&e) != "one two three|four" {
                e.undo(false).unwrap();
            }
        }
        // All of it, and then something else in its place.
        let d = e.write(zone, "", &[]).unwrap();
        assert_eq!(text(&e), "one  three|four");
        assert_eq!(e.open_zones(), [(at(&e, 0, 4), at(&e, 0, 4))]);
        e.write(d, "new", &[]).unwrap();
        assert_eq!(e.open_zones(), [zone]);
        e.format_value(zone, &[CharFormat::Bold(true)]).unwrap();
        // More lines.
        let s = at(&e, 0, 7);
        let d = e.split((s, s)).unwrap();
        e.write(d, "more", &[]).unwrap();
        assert_eq!(text(&e), "one new|more three|four");
        assert_eq!(e.open_zones(), [(at(&e, 0, 4), at(&e, 1, 4))]);
        let s = at(&e, 0, 7);
        e.paste_text((s, s), " a\nb\nc ").unwrap();
        assert_eq!(text(&e), "one new a|b|c |more three|four".replace("c |more", "c |more"));
        let x = xml(&mut e);
        assert_eq!((x.matches("permStart").count(), x.matches("permEnd").count()), (1, 1));
        let mut again = open(&e.bytes().unwrap());
        assert_eq!((text(&again), again.open_zones().len()), (text(&e), 1));
    }
}
#[test]
fn what_is_not_for_everyone_is_closed() {
    let zone = |s: &str, e: &str| p(&[s, &r("two"), e].concat());
    let cells = |s: String| table(1, &[cell("", &p(&(s + &r("two") + &to(1))))]);
    for body in [
        zone(&from(1, "w:ed=\"ana@example.org\""), &to(1)),
        zone(&from(1, "w:edGrp=\"administrators\""), &to(1)),
        zone(&from(1, "w:edGrp=\"everyone\" w:ed=\"ana\""), &to(1)),
        zone(&from(1, "w:edGrp=\"everyone\" w:other=\"x\""), &to(1)),
        zone(&from(1, ""), &to(1)),
        cells(from(1, "w:edGrp=\"everyone\" w:colFirst=\"0\" w:colLast=\"0\"")),
        // Without an end, with two, the other way round, or from one place to another.
        zone(&all(1), ""),
        zone(&all(1), &to(2)),
        zone(&(all(1) + &all(1)), &to(1)),
        zone(&all(1), &(to(1) + &to(1))),
        zone(&to(1), &all(1)),
        p(&all(1)) + &table(1, &[cell("", &p(&(r("two") + &to(1))))]),
        table(2, &[cell("", &p(&(all(1) + &r("two")))) + &cell("", &p(&to(1)))]),
        p(&format!("{}<w:hyperlink w:anchor=\"a\">{}{}</w:hyperlink>", all(1), r("two"), to(1))),
    ] {
        let mut e = doc("readOnly", &body);
        let was = xml(&mut e);
        assert!(e.open_zones().is_empty() && !e.has_open_zones(), "{body}");
        let k = e.ids.iter().position(|p| e.logical(*p).contains("two")).unwrap();
        let s = at(&e, k, 1);
        assert!(e.write((s, s), "x", &[]).is_err(), "{body}");
        assert_eq!(xml(&mut e), was);
    }
    // Neither matters without a protection, nor opens a form.
    let mut e = doc("", &line());
    assert!(e.open_zones().is_empty());
    let s = e.start();
    e.write((s, s), "x", &[]).unwrap();
    let mut e = doc("", &line());
    e.protect((s, s), Allows::Forms, "").unwrap();
    let s = at(&e, 0, 5);
    assert!(e.open_zones().is_empty() && e.write((s, s), "x", &[]).is_err());
}
#[test]
fn whole_paragraphs_and_cells() {
    let body = p(&r("a")) + &all(1) + &p(&r("b")) + &pp("<w:jc w:val=\"right\"/>", &r("c")) + &to(1) + &p(&r("d")) + &table(2, &[cell("", &p(&(all(2) + &r("e") + &to(2)))) + &cell("", &p(&r("f")))]);
    let mut e = doc("readOnly", &body);
    assert_eq!(e.open_zones(), [(at(&e, 1, 0), at(&e, 2, 1)), (at(&e, 4, 0), at(&e, 4, 1))]);
    let both = (at(&e, 1, 0), at(&e, 2, 1));
    e.paragraphs_with(both, &ParaFormat::Align(Align::Center)).unwrap();
    e.paragraphs_with(both, &ParaFormat::Style("+heading 1".into())).unwrap();
    e.paragraphs_with(both, &ParaFormat::List(Some(false))).unwrap_or(both);
    for bad in [(at(&e, 0, 0), at(&e, 1, 1)), (at(&e, 2, 0), at(&e, 3, 0)), (at(&e, 3, 0), at(&e, 3, 0)), (at(&e, 4, 0), at(&e, 5, 1))] {
        assert!(e.paragraphs_with(bad, &ParaFormat::Align(Align::Right)).is_err());
    }
    // The mark of the cell is out of its zone.
    let c = (at(&e, 4, 0), at(&e, 4, 0));
    assert!(e.paragraphs_with(c, &ParaFormat::Align(Align::Right)).is_err());
    e.write(c, "x", &[]).unwrap();
    // The rows and the columns are not of it.
    assert!(e.table(at(&e, 4, 0), false, false).is_err() && e.table(at(&e, 4, 0), true, false).is_err());
    let s = at(&e, 1, 1);
    let d = e.split((s, s)).unwrap();
    e.write(d, "z", &[]).unwrap();
    assert_eq!(text(&e), "a|b|z|c|d|xe|f");
    // All the paragraphs of it, but not the one after.
    let s = (at(&e, 1, 0), at(&e, 3, 1));
    e.write(s, "", &[]).unwrap();
    assert_eq!(text(&e), "a||d|xe|f");
    let s = at(&e, 1, 0);
    assert!(e.write((s, at(&e, 2, 0)), "", &[]).is_err());
    assert_eq!(text(&e), "a||d|xe|f");
    xml(&mut e);
}
/// Each order over all the document, that has a zone in the middle: whatever it does, what is outside
/// stays as it was.
#[test]
fn no_order_goes_round_it() {
    let body = pp("<w:pStyle w:val=\"Heading1\"/>", &r("head one")) + &p(&[r("one "), rr("<w:b/>", "bold "), all(1), r("one two"), to(1), r(" one")].concat()) + &p(&r("one last")) + &table(1, &[cell("", &p(&r("one")))]);
    let outside = |e: &mut Editor| {
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let mut names: Vec<String> = q.names().map(|n| n.to_string()).collect();
        names.sort();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        // Pieces cut in two with the same format say the same.
        let x = x.replace("<w:r w:rsidR=\"00A1\"><w:t xml:space=\"preserve\"/></w:r>", "").replace("</w:t></w:r><w:r w:rsidR=\"00A1\"><w:t xml:space=\"preserve\">", "").replace("<w:pPr/>", "");
        // The end of the line that is cut in the zone is of the zone, and says so before its text.
        let x = match x.find("<w:pPr><w:rPr><w:ins ") {
            Some(k) if x[k..].find("</w:pPr>") == x[k..].find("</w:rPr></w:pPr>").map(|n| n + 8) => format!("{}{}", &x[..k], x[k..].split_once("</w:pPr>").unwrap().1),
            _ => x,
        };
        let (a, b) = (x.find("<w:permStart").unwrap(), x.find("<w:permEnd").unwrap());
        let others: Vec<_> = names.into_iter().filter(|n| ["settings", "footnotes", "header", "footer", "comments", "theme"].iter().any(|k| n.contains(k)) && n.ends_with(".xml")).map(|n| (n.clone(), String::from_utf8(q.part(&n).unwrap()).unwrap())).collect();
        (format!("{}{}", &x[..a], &x[b..]), others)
    };
    type Order = fn(&mut Editor, Selection) -> R<Selection>;
    let orders: Vec<(&str, Order)> = vec![
        ("write", |e, s| e.write(s, "x", &[])),
        ("erase", |e, s| e.write(s, "", &[])),
        ("paste", |e, s| e.paste_text(s, "m\nn")),
        ("html", |e, s| e.paste_html(s, "<p><b>x</b></p><table><tr><td>1</td></tr></table>")),
        ("bold", |e, s| if s.0 == s.1 { Ok(s) } else { e.format_value(s, &[CharFormat::Bold(true)]) }),
        ("style", |e, s| e.paragraphs_with(s, &ParaFormat::Style("+heading 2".into()))),
        ("align", |e, s| e.paragraphs_with(s, &ParaFormat::Align(Align::Center))),
        ("list", |e, s| e.paragraphs_with(s, &ParaFormat::List(None))),
        ("split", |e, s| e.split(s)),
        ("page break", |e, s| e.page_break(s)),
        ("columns", |e, s| e.section_columns(s, 2)),
        ("page colour", |e, s| e.page_color(s, Some(0xFF0000))),
        ("theme", |e, s| e.set_colors_and_fonts(s, "x", [0; 12], "Georgia", "Verdana")),
        ("copy and paste", |e, s| { let c = e.copy(s).ok_or("nothing")?; e.paste(s, &c) }),
        ("bring", |e, s| { let c = Arc::new(e.copy((e.start(), e.final_())).ok_or("nothing")?); let q = e.carry(&c, &[])?.parts.ok_or("nothing")?.whole().map_err(|_| "no")?; e.paste_carried(s, q, false, true).map(|x| x.0) }),
        ("decide", |e, s| { let d = e.write(s, "y", &[])?; e.decide((s.0, d.1), false) }),
        ("replace", |e, s| e.replace("o", "0", None, s).map(|x| x.1)),
        ("sort", |e, s| e.sort_paragraphs(s, &SortBy { keys: vec![(None, false)], between: '\t', numeric: false, match_case: false, header: false })),
    ];
    for ((name, f), tracked) in orders.iter().flat_map(|o| [(o, false), (o, true)]) {
        let e = doc("readOnly", &body);
        let v: Vec<TextPos> = (0..e.ids.len()).flat_map(|k| (0..=e.len(e.ids[k])).step_by(2).map(move |i| (k, i))).map(|(k, i)| at(&e, k, i)).collect();
        let b = { let mut e = e; e.doc.track_changes = tracked; e.bytes().unwrap() };
        let (mut done, mut e) = (0, open(&b));
        let was = outside(&mut e);
        // As they are read again they have the same numbers.
        for (n, a) in v.iter().enumerate() {
            for z in v[n..].iter().step_by(3) {
                if e.steps_since(0) > 0 || e.can().0 {
                    e = open(&b);
                }
                assert_eq!(e.doc.track_changes, tracked);
                // One that could not be does not leave the way open for the next.
                if (0..2).any(|_| f(&mut e, (*a, *z)).is_ok()) {
                    done += 1;
                }
                assert_eq!(outside(&mut e), was, "{name} {a:?} {z:?}");
            }
        }
        println!("{name} {tracked}: {done}");
    }
    // To replace everything does nothing if some of it is outside.
    let mut e = doc("readOnly", &body);
    let was = outside(&mut e);
    let s = (e.start(), e.start());
    let _ = e.replace("one", "1", None, s);
    assert_eq!(outside(&mut e), was);
}

/// Thousands of them, in a paragraph of as many pieces and one inside another, are gone over at once.
#[test]
fn many_of_them_do_not_hang() {
    let n = 9_000;
    let mut line = String::from("<w:p>");
    for k in 0..n {
        line += &format!("<w:permStart w:id=\"{k}\" w:edGrp=\"everyone\"/><w:r><w:t>a</w:t></w:r><w:permEnd w:id=\"{k}\"/><w:r><w:t>b</w:t></w:r>");
    }
    line += "</w:p>";
    let nested = (0..n).map(|k| format!("<w:permStart w:id=\"{k}\" w:edGrp=\"everyone\"/>")).collect::<String>() + &"<w:p/>".repeat(n) + &(0..n).map(|k| format!("<w:permEnd w:id=\"{k}\"/>")).collect::<String>() + "<w:p/>";
    for body in [line, nested] {
        let mut e = doc("readOnly", &body);
        let t = testdir::CpuTimer::start();
        assert_eq!(e.open_zones().len(), n);
        assert!(!e.open_ranges().is_empty());
        let (a, _) = e.open_zones()[1];
        for _ in 0..5 {
            e.write((a, a), "x", &[]).unwrap();
            e.open_ranges();
        }
        assert!(t.elapsed().as_secs_f32() < 20., "{:?}", t.elapsed());
    }
}

/// An order over all that is open of a long document looks at the rest once, and typing does not look at it.
#[test]
fn a_long_one() {
    let n = 5_000;
    let body = p(&r("a")) + &all(1) + &p(&r("b")).repeat(n) + &to(1) + &p(&r("c")).repeat(n);
    let costs = ["", "readOnly"].map(|kind| {
        let mut e = doc(kind, &body);
        e.open_zones();
        let mut v = vec![];
        let mut t = testdir::CpuTimer::start();
        let mut lap = |v: &mut Vec<f32>| {
            v.push(t.elapsed().as_secs_f32());
            t = testdir::CpuTimer::start();
        };
        let s = (at(&e, 1, 0), at(&e, n, 1));
        let s = e.format_value(s, &[CharFormat::Bold(true)]).unwrap();
        lap(&mut v);
        let s = e.paragraphs_with(s, &ParaFormat::Align(Align::Center)).unwrap();
        lap(&mut v);
        for _ in 0..10 {
            e.write((s.0, s.0), "x", &[]).unwrap();
        }
        lap(&mut v);
        e.write(s, "", &[]).unwrap();
        lap(&mut v);
        assert_eq!(e.ids.len(), n + 2);
        v
    });
    println!("{costs:?}");
    for (free, closed) in costs[0].iter().zip(&costs[1]) {
        assert!(*closed < free * 4. + 2., "{costs:?}");
    }
}

/// Where they are, kept while typing, is what there is if it is looked for again.
#[test]
fn where_they_are_is_kept() {
    let nested = p(&[r("a"), all(1), r("b"), all(2), r("c"), to(1), r("d"), to(2), r("e"), all(3), to(3)].concat());
    let blocks = all(4) + &p(&[r("f"), all(5), r("g")].concat()) + &p(&[r("h"), to(5), r("i")].concat()) + &to(4) + &p(&r("j")) + &p(&(all(6) + &to(6)));
    let mut e = doc("readOnly", &(nested + &blocks));
    let mut n = 0;
    for turn in 0..400u32 {
        e.look_for_spans();
        let all = e.open_ranges();
        for p in e.ids.clone() {
            assert_eq!(e.open_in(p), all.get(&p).map_or(&[][..], |v| &v[..]), "{turn}: {}", e.logical(p));
        }
        let k = (turn * 7 % e.ids.len() as u32) as usize;
        let i = turn * 5 % (e.len(e.ids[k]) + 1);
        let s = at(&e, k, i);
        n += match turn % 5 {
            0 | 1 => e.write((s, s), "x", &[]).is_ok(),
            2 => e.write((at(&e, k, i.saturating_sub(1)), s), "", &[]).is_ok(),
            3 => e.split((s, s)).is_ok(),
            _ => e.undo(turn % 2 == 0).is_some(),
        } as u32;
    }
    assert!(n > 100, "{n}");
}
/// Thousands of marks, good, without an end, twice, or one across another: a letter does not go over the
/// document nor over them, neither where it can go nor where it cannot.
#[test]
fn a_letter_costs_the_same_with_thousands() {
    let n = 4_000;
    let line = |k: u32, marks: [String; 2]| p(&[r("a"), marks[0].clone(), r("b"), marks[1].clone(), r(&format!("c{k}"))].concat());
    let bodies: [(&str, String); 5] = [
        ("good", (1..n).map(|k| line(k, [all(k), to(k)])).collect()),
        ("open", (1..n).map(|k| line(k, [all(k), String::new()])).collect()),
        ("twice", (1..n).map(|k| line(k, [all(7), to(7)])).collect()),
        ("across", (1..n).map(|k| line(k, [all(k + 1), if k > 1 { to(k) } else { String::new() }])).collect()),
        ("none", (1..n).map(|k| line(k, [String::new(), String::new()])).collect()),
    ];
    for (name, body) in bodies {
        let mut e = doc("readOnly", &(p(&[r("a"), all(90_000), r("bb"), to(90_000)].concat()) + &body));
        e.look_for_spans();
        let read = open_zones::READ.get();
        let (inside, outside) = (at(&e, 0, 2), at(&e, 0, 0));
        assert!(e.write((outside, outside), "x", &[]).is_err(), "{name}");
        e.look_for_spans();
        let mut s = inside;
        for _ in 0..20 {
            s = e.write((s, s), "x", &[]).unwrap().1;
            e.look_for_spans();
            assert!(!e.open_in(s.p).is_empty());
            assert!(e.write((outside, outside), "x", &[]).is_err());
        }
        assert!(open_zones::READ.get() - read < 1_000, "{name}: {}", open_zones::READ.get() - read);
    }
}

/// Once written there, the one of the format was gone, and the other opened when the file was read again.
#[test]
fn one_in_the_format_of_a_paragraph_is_none() {
    let odd = format!("<w:p><w:pPr>{}<w:jc w:val=\"right\"/></w:pPr>{}</w:p>", all(1), r("four"));
    let mut e = doc("readOnly", &(line() + &all(2) + &p(&r("five")) + &odd + &to(2)));
    assert_eq!(e.open_zones().len(), 2);
    let z = e.open_zones()[1];
    e.write(z, "", &[]).unwrap();
    assert_eq!(e.open_zones().len(), 2);
    let mut e = open(&e.bytes().unwrap());
    assert_eq!(e.open_zones().len(), 2);
}

/// Rows and columns removed at once: what is allowed is looked at in all of them, and not only where the first is.
#[test]
fn chosen_rows_and_columns_partly_outside() {
    let c = |t: &str| cell("", &p(&r(t)));
    let row = |cells: String| format!("<w:tr>{cells}</w:tr>");
    let grid = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>";
    let three = |k: usize| ["a", "b", "c"].map(|x| c(&format!("{x}{k}"))).concat();
    let rows = |open: std::ops::Range<usize>| {
        let v: String = (0..4).map(|k| [if k == open.start { all(1) } else { String::new() }, if k == open.end { to(1) } else { String::new() }, row(three(k))].concat()).collect();
        format!("{}{grid}{v}</w:tbl>{}", p(&r("before")), p(&r("after")))
    };
    let named = |e: &Editor, t: &str| TextPos { p: *e.ids.iter().find(|p| e.logical(**p) == t).unwrap(), i: 0 };
    // The first two rows are open.
    for (from, until) in [("a0", "c2"), ("a1", "c2"), ("a1", "c3"), ("a2", "c3")] {
        let mut e = doc("readOnly", &rows(0..2));
        let was = xml(&mut e);
        let s = (named(&e, from), named(&e, until));
        assert!(e.remove_rows(s).is_err(), "{from} {until}");
        assert_eq!(xml(&mut e), was, "{from} {until}");
    }
    // A column goes through rows that are not open.
    for (from, until) in [("a0", "a1"), ("a0", "b0"), ("b0", "c1")] {
        let mut e = doc("readOnly", &rows(0..2));
        let was = xml(&mut e);
        let s = (named(&e, from), named(&e, until));
        assert!(e.remove_columns(s).is_err(), "{from} {until}");
        assert_eq!(xml(&mut e), was, "{from} {until}");
    }
    // What is allowed of a row or a column alone is allowed at once.
    let mut one = doc("readOnly", &rows(0..2));
    let mut both = doc("readOnly", &rows(0..2));
    let alone = one.table(named(&one, "a0"), false, true).is_ok();
    let s = (named(&both, "a0"), named(&both, "c1"));
    assert_eq!(both.remove_rows(s).is_ok(), alone);
    // Without protection the same choice goes.
    let mut e = doc("", &rows(0..2));
    let s = (named(&e, "a1"), named(&e, "c2"));
    e.remove_rows(s).unwrap();
    assert_eq!(text(&e), "before|a0|b0|c0|a3|b3|c3|after");
    // Only filling in forms, and a control with its content locked in one of the rows that go.
    let mut e = doc("", &rows(0..2));
    let s = (e.start(), e.start());
    e.protect(s, Allows::Forms, "").unwrap();
    let s = (named(&e, "a0"), named(&e, "c1"));
    assert!(e.remove_rows(s).is_err() && e.remove_columns(s).is_err());
    let locked = "<w:sdt><w:sdtPr><w:lock w:val=\"sdtContentLocked\"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>fijo</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    let body = format!("{}{grid}{}{}{}</w:tbl>{}", p(&r("before")), row(three(0)), row([c("a1"), cell("", &(locked.to_string() + &p(""))), c("c1")].concat()), row(three(2)), p(&r("after")));
    let (mut one, mut both) = (doc("", &body), doc("", &body));
    let alone = one.table(named(&one, "a1"), false, true).is_ok();
    let s = (named(&both, "a0"), named(&both, "c1"));
    assert_eq!(both.remove_rows(s).is_ok(), alone, "as removing that row alone");
}
