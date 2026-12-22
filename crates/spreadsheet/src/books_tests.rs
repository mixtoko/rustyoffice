use super::*;
use crate::edit::Editor;
use ooxml::regional::{with_regional, Regional};

fn load(b: &[u8]) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    q.path = Some("/docs/cuentas/uno.xlsx".into());
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
}
fn book(v: &[(&str, &str)]) -> (Workbook, Editor) {
    let (mut l, mut e) = load(&crate::blank::template("Hoja1").write().unwrap());
    put(&mut l, &mut e, v);
    (l, e)
}
fn put(l: &mut Workbook, e: &mut Editor, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::cell_ref(c).unwrap();
        e.write(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn see(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.visible(&l.sheets[0], p.0, p.1)
}
fn bar(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.editable(&l.sheets[0], p.0, p.1)
}
fn file(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.sheets[0].formula(p.0, p.1).unwrap_or_default()
}
fn update(l: &mut Workbook, e: &mut Editor, k: usize, other: &Workbook) {
    let t = l.asked_of(k).take(other).unwrap();
    e.update_books(l, vec![(k, None, t)]).unwrap();
}
/// A file with those `externalReferences`, those links and those cells.
fn made(refs: &str, links: &[(&str, &str, &str)], cells: &str) -> Vec<u8> {
    let mut q = crate::blank::template("Hoja1");
    let mut put = |p: &str, f: &dyn Fn(String) -> String| {
        let s = String::from_utf8(q.part(p).unwrap()).unwrap();
        q.set(p, f(s).into_bytes());
    };
    put("xl/workbook.xml", &|s| s.replace("</sheets>", &format!("</sheets><externalReferences>{refs}</externalReferences>")));
    put("xl/worksheets/sheet1.xml", &|s| s.replace("<sheetData/>", &format!("<sheetData>{cells}</sheetData>")));
    let rels: String = links.iter().map(|(id, _, _)| format!("<Relationship Id=\"{id}\" Type=\"x/externalLink\" Target=\"externalLinks/{id}.xml\"/>")).collect();
    put("xl/_rels/workbook.xml.rels", &|s| s.replace("</Relationships>", &format!("{rels}</Relationships>")));
    for (id, target, inside) in links {
        q.set(&format!("xl/externalLinks/{id}.xml"), format!("<externalLink xmlns=\"m\"><externalBook xmlns:r=\"r\" r:id=\"rId1\">{inside}</externalBook></externalLink>").into_bytes());
        q.set(&format!("xl/externalLinks/_rels/{id}.xml.rels"), format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"x/externalLinkPath\" Target=\"{target}\" TargetMode=\"External\"/></Relationships>").into_bytes());
    }
    q.write().unwrap()
}
const REF: &str = "<externalReference xmlns:r=\"r\" r:id=\"e1\"/>";

#[test]
fn typed_updated_kept() {
    with_regional(Regional::EnUs, || {
        let (other, _) = book(&[("A1", "10"), ("A2", "20"), ("B1", "hola")]);
        let (mut l, mut e) = book(&[("A1", "='[mi otro.xlsx]Hoja1'!A1*2"), ("A2", "=SUM('[mi otro.xlsx]Hoja1'!A1:A3)"), ("A3", "='[mi otro.xlsx]Hoja1'!B1&\"!\""), ("A4", "=A1+1")]);
        assert_eq!((l.books.list.len(), &*l.books.list[0].target), (1, "mi%20otro.xlsx"));
        assert_eq!(file(&l, "A1"), "[1]Hoja1!A1*2");
        // Nobody has read it: it is not a zero.
        assert_eq!(see(&l, "A1"), "='[mi otro.xlsx]Hoja1'!A1*2");
        assert_eq!(l.far_waiting(), [0]);
        // Saved like that, it is still not known.
        let (l2, _) = load(&e.bytes(&l).unwrap());
        assert_eq!((see(&l2, "A1"), l2.far_waiting()), ("='[mi otro.xlsx]Hoja1'!A1*2".into(), vec![0]));
        update(&mut l, &mut e, 0, &other);
        let all = |l: &Workbook| ["A1", "A2", "A3", "A4"].map(|c| see(l, c)).join("/");
        assert_eq!(all(&l), "20/30/hola!/21");
        assert!(l.far_waiting().is_empty());
        let b = e.bytes(&l).unwrap();
        let (mut l2, mut e2) = load(&b);
        assert_eq!((all(&l2), bar(&l2, "A1")), ("20/30/hola!/21".into(), "='[mi otro.xlsx]Hoja1'!A1*2".into()));
        assert_eq!(l2.books.path_text(0), "mi otro.xlsx");
        // Written again, the link is not added twice.
        put(&mut l2, &mut e2, &[("A5", "='[mi otro.xlsx]Hoja1'!A2")]);
        assert_eq!((l2.books.list.len(), see(&l2, "A5")), (1, "20".into()));
        put(&mut l2, &mut e2, &[("A6", "='[mi otro.xlsx]Hoja1'!A9")]);
        assert_eq!(l2.far_waiting(), [0]);
        update(&mut l2, &mut e2, 0, &other);
        assert_eq!(see(&l2, "A6"), "0");
        e2.bytes(&l2).unwrap();
        let (l3, _) = load(&e2.bytes(&l2).unwrap());
        assert_eq!((l3.books.list.len(), all(&l3)), (1, "20/30/hola!/21".into()));
        // Undone, what it was before.
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.far_waiting(), [0]);
        assert!(see(&l, "A2").starts_with("=SUM("));
        e.undo(&mut l, true).unwrap();
        assert_eq!(all(&l), "20/30/hola!/21");
    });
}
#[test]
fn ways_of_writing_it() {
    with_regional(Regional::EsEs, || {
        let (mut l, mut e) = book(&[("A1", "='file:///docs/cuentas/x%20y.ods'#$Datos.A1"), ("A2", "='file:///otra/z.ods'#$'Dos hojas'.B2:C3"), ("A3", "=SUMA([z.ods]Datos!A1;1)"), ("A4", "='/otra/[z.ods]Datos'!A1"), ("A5", "=\"[z.ods]Datos!A1\"")]);
        assert_eq!(["A1", "A2", "A3", "A4", "A5"].map(|c| file(&l, c)).join("  "), "[1]Datos!A1  '[2]Dos hojas'!B2:C3  SUM([2]Datos!A1,1)  [2]Datos!A1  \"[z.ods]Datos!A1\"");
        assert_eq!(l.books.list.iter().map(|b| &*b.target).collect::<Vec<_>>(), ["x%20y.ods", "file:///otra/z.ods"]);
        assert_eq!(bar(&l, "A2"), "='/otra/[z.ods]Dos hojas'!B2:C3");
        for t in ["='http://x.com/[a.xlsx]H'!A1", "='\\\\srv\\d\\[a.xlsx]H'!A1", "='smb://srv/d/a.ods'#$H.A1", "='file://srv/d/a.ods'#$H.A1", "='/run/user/1/gvfs/[a.xlsx]H'!A1", "='//srv/d/[a.xlsx]H'!A1"] {
            assert!(e.write(&mut l, 0, vec![(8, 0, t.into())]).is_err(), "{t}");
        }
        assert_eq!(l.books.list.len(), 2);
        // A cell pasted from elsewhere with one of those stays as text.
        e.paste_text(&mut l, 0, (9, 0), "='http://x.com/[a.xlsx]H'!A1").unwrap();
        assert_eq!(file(&l, "A10"), "");
    });
}
#[test]
fn not_used_not_written() {
    let (mut l, mut e) = book(&[("A1", "=[b.xlsx]H!A1"), ("A1", "5")]);
    let (l2, _) = load(&e.bytes(&l).unwrap());
    assert!(l2.books.is_empty());
    // It was in the file and then it was undone.
    put(&mut l, &mut e, &[("A1", "=[b.xlsx]H!A1")]);
    assert_eq!(load(&e.bytes(&l).unwrap()).0.books.list.len(), 1);
    e.undo(&mut l, false).unwrap();
    let b = e.bytes(&l).unwrap();
    assert!(load(&b).0.books.is_empty());
    assert!(!Package::from_bytes(b).unwrap().names().any(|n| n.contains("externalLink")));
}
#[test]
fn source_changed_broken_and_moved() {
    with_regional(Regional::EnUs, || {
        let (other, _) = book(&[("A1", "7")]);
        let (mut l, mut e) = book(&[("A1", "=[a.xlsx]Hoja1!A1"), ("A2", "=[b.xlsx]Hoja1!A1+1"), ("A3", "=[b.xlsx]Nada!A1")]);
        let t = l.asked_of(1).take(&other).unwrap();
        assert_eq!(t.lost, ["Nada"]);
        e.update_books(&mut l, vec![(1, Some("/lejos/c.xlsx".into()), t)]).unwrap();
        assert_eq!((see(&l, "A2"), see(&l, "A3"), bar(&l, "A2")), ("8".into(), "#REF!".into(), "='/lejos/[c.xlsx]Hoja1'!A1+1".into()));
        // What cannot be computed is not turned into a value.
        assert!(e.break_book(&mut l, 0).is_err());
        assert_eq!(e.break_book(&mut l, 1), Ok(2));
        assert_eq!((see(&l, "A2"), file(&l, "A2"), l.books.list.len()), ("8".into(), String::new(), 1));
        assert_eq!(load(&e.bytes(&l).unwrap()).0.books.list.len(), 1);
        // Saved in another folder, it still reads the same file.
        e.place_books(&mut l, Path::new("/docs/cuentas/dentro"));
        assert_eq!(l.books.list[0].target, "file:///docs/cuentas/a.xlsx");
        e.place_books(&mut l, Path::new("/docs/cuentas"));
        assert_eq!(l.books.path_text(0), "/docs/cuentas/a.xlsx");
        let b = e.bytes(&l).unwrap();
        assert_eq!(load(&b).0.books.list[0].target, "file:///docs/cuentas/a.xlsx");
    });
}
#[test]
fn those_of_a_file() {
    with_regional(Regional::EnUs, || {
        let data = "<sheetNames><sheetName val=\"H\"/><sheetName val=\"Sin\"/></sheetNames><definedNames><definedName name=\"n\" refersTo=\"=H!$A$1\"/></definedNames><sheetDataSet><sheetData sheetId=\"0\"><row r=\"1\"><cell r=\"A1\"><v>3</v></cell><cell r=\"B1\" t=\"str\"><v>x &amp; y</v></cell><cell r=\"C1\" t=\"b\"><v>1</v></cell><cell r=\"D1\" t=\"e\"><v>#DIV/0!</v></cell></row></sheetData></sheetDataSet>";
        let f = |c: &str, f: &str, v: &str| format!("<c r=\"{c}\"><f>{f}</f>{v}</c>");
        let cells = format!("<row r=\"1\">{}{}{}{}</row><row r=\"2\">{}{}{}</row>", f("A1", "[1]H!A1+[1]H!Z9", ""), f("B1", "[1]H!B1", ""), f("C1", "IF([1]H!C1,1,2)", ""), f("D1", "[1]H!D1", ""), f("A2", "[1]Sin!A1", "<v>44</v>"), f("B2", "[1]!n", "<v>45</v>"), f("C2", "SUM([1]H:Sin!A1)", "<v>46</v>"));
        let b = made(REF, &[("e1", "otro.xlsx", data)], &cells);
        let (mut l, mut e) = load(&b);
        let all = |l: &Workbook| ["A1", "B1", "C1", "D1", "A2", "B2", "C2"].map(|c| see(l, c)).join("/");
        assert_eq!(all(&l), "3/x & y/1/#DIV/0!/44/45/46");
        put(&mut l, &mut e, &[("A5", "1")]);
        // Nothing of the link has changed: neither has its part.
        let part = |b: Vec<u8>| String::from_utf8(Package::from_bytes(b).unwrap().part("xl/externalLinks/e1.xml").unwrap()).unwrap();
        assert_eq!(part(e.bytes(&l).unwrap()), part(b));
        let (other, _) = book(&[("A1", "4")]);
        let mut other = other;
        Arc::make_mut(&mut other.sheets[0]).name = "h".into();
        update(&mut l, &mut e, 0, &other);
        assert!(see(&l, "A1") == "4" && see(&l, "A2") == "#REF!" && file(&l, "B2") == "[1]!n", "{}", all(&l));
        let b = e.bytes(&l).unwrap();
        assert!(part(b.clone()).contains("<definedName name=\"n\""));
        assert_eq!(see(&load(&b).0, "A1"), "4");
    });
}
#[test]
fn hostile() {
    // Many times the same part, a program, missing ones, network targets.
    let refs = REF.repeat(5_000);
    let cells = "<row r=\"1\"><c r=\"A1\"><f>[2]H!A1</f></c><c r=\"B1\"><f>[4999]H!A1</f><v>9</v></c><c r=\"C1\"><f>SUM([1]H!A:XFD)</f></c><c r=\"D1\"><f>[1]H!A1:XFD1048576</f></c></row>";
    let data = |r: &str| format!("<sheetNames><sheetName val=\"H\"/><sheetName val=\"H\"/></sheetNames><sheetDataSet><sheetData sheetId=\"0\"><row r=\"1\"><cell r=\"{r}\"><v>1</v></cell><cell r=\"A1\"><v>2</v></cell><cell r=\"A1\"><v>3</v></cell></row></sheetData><sheetData sheetId=\"77\"/><sheetData sheetId=\"-1\"/></sheetDataSet>");
    for r in ["XFD1048576", "ZZZZ1", "A0", "A99999999999", "", "A1:B2"] {
        let (mut l, mut e) = load(&made(&refs, &[("e1", "http://x.com/a.xlsx", &data(r))], cells));
        assert_eq!(l.books.list.len(), MAX_BOOKS);
        assert!(is_network(&l.books.list[0].target) && !l.books.list[1].is_file);
        put(&mut l, &mut e, &[("A9", "=B1+1")]);
        e.books_dirty = true;
        e.recalculate_all(&mut l).unwrap();
        e.bytes(&l).unwrap();
    }
    for t in ["//x/a.xlsx", "\\\\x\\a.xlsx", "file://x/a.xlsx", "file:///\\\\x\\a.xlsx", "%5C%5Cx/a.xlsx", "smb://x/a.xlsx", "https:x", "javascript:x", "/run/user/1000/gvfs/smb/a.xlsx", "\\\\?\\UNC\\x\\a.xlsx"] {
        assert!(is_network(t), "{t}");
    }
    for t in ["a.xlsx", "../a.xlsx", "/a/b.xlsx", "file:///a/b.xlsx", "file:///C:\\a\\b.xlsx", "C:\\a.xlsx", "file://localhost/a.xlsx", "a%3Ab.xlsx/x"] {
        assert!(!is_network(t) || t.contains("%3A"), "{t}");
    }
    // One that reads itself: only what is kept counts, there is nothing to go round.
    let (mut l, mut e) = book(&[("A1", "=[uno.xlsx]Hoja1!A1+1")]);
    for n in 1..4 {
        let same = l.clone();
        update(&mut l, &mut e, 0, &same);
        assert!(see(&l, "A1").starts_with('=') || see(&l, "A1") == n.to_string());
    }
    // More cells than are kept.
    let (l, _) = book(&[("A1", "=SUM([b.xlsx]Hoja1!A:XFD)")]);
    let mut big = Sheet { name: "Hoja1".into(), loaded: true, ..Default::default() };
    big.set_many((0..=MAX_KEPT as u32 / 4).flat_map(|f| (0..4).map(move |c| (f, c, Some(Cell { datum: 0, col: c as u16, style: 0, kind: Kind::Num, formula: false }), None))).collect());
    let other = Workbook { sheets: vec![Arc::new(big)], ..Default::default() };
    assert!(l.asked_of(0).take(&other).is_err());
}

/// A column with a formula of its own in each row, twice, and all that is done with it.
#[test]
fn many_formulas() {
    let n: u32 = std::env::var("BOOKS_ROWS").ok().and_then(|n| n.parse().ok()).unwrap_or(100_000);
    let (mut l, mut e) = book(&[]);
    let (mut other, mut e2) = book(&[]);
    e2.write(&mut other, 0, (0..n).map(|f| (f, 0, f.to_string())).collect()).unwrap();
    let t = testdir::CpuTimer::start();
    let mut last = t.elapsed();
    let mut step = |what: &str| {
        let now = t.elapsed();
        println!("{what}: {:?}", now - last);
        last = now;
    };
    for c in [2, 3] {
        e.write(&mut l, 0, (0..n).map(|f| (f, c, format!("='[x.xlsx]Hoja1'!A{}*{c}", f + 1))).collect()).unwrap();
        step("typed");
    }
    assert_eq!((l.far_waiting(), l.far_uses()), (vec![0], vec![2 * n as usize]));
    step("dialog");
    let taken = l.asked_of(0).take(&other).unwrap();
    e.update_books(&mut l, vec![(0, None, taken)]).unwrap();
    step("updated");
    assert!(l.far_waiting().is_empty());
    assert_eq!(l.visible(&l.sheets[0], n - 1, 3), ((n - 1) * 3).to_string());
    e.bytes(&l).unwrap();
    step("saved");
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
/// Many that name many workbooks, one after the other and pasted.
#[test]
fn many_books() {
    let (mut l, mut e) = book(&[]);
    let f = |k: usize| format!("='/d{}/[l{k}.xlsx]H'!A{}", k % 7, k + 1);
    let t = testdir::CpuTimer::start();
    let text: Vec<String> = (0..30_000).map(|k| f(k % MAX_BOOKS)).collect();
    e.paste_text(&mut l, 0, (0, 0), &text.join("\n")).unwrap();
    assert_eq!((l.books.list.len(), l.far_uses()[999]), (MAX_BOOKS, 30));
    assert!(e.write(&mut l, 0, vec![(0, 1, "=[otro.xlsx]H!A1".into())]).is_err());
    // By the name alone, now that it is in the list, wherever it is.
    e.write(&mut l, 0, vec![(0, 1, "=[L999.XLSX]H!A1".into())]).unwrap();
    assert_eq!(file(&l, "B1"), "'[1000]H'!A1");
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
/// A copy in another folder writes the links from there; the file itself, as they were.
#[test]
fn a_copy_elsewhere() {
    let b = made(REF, &[("e1", "y.xlsx", "<sheetNames><sheetName val=\"H\"/></sheetNames>")], "<row r=\"1\"><c r=\"A1\"><f>[1]H!A1</f><v>4</v></c></row>");
    let target = |b: Vec<u8>| {
        let mut q = Package::from_bytes(b).unwrap();
        q.relationships("xl/externalLinks/e1.xml").values().map(|r| (r.kind.clone(), r.target.clone())).collect::<Vec<_>>()
    };
    let is = |t: &str| vec![("externalLinkPath".to_string(), t.to_string())];
    let (mut l, mut e) = load(&b);
    let old = l.books.clone();
    e.place_books(&mut l, Path::new("/copias"));
    assert_eq!(target(e.bytes(&l).unwrap()), is("file:///docs/cuentas/y.xlsx"));
    e.restore_books(&mut l, old);
    for _ in 0..2 {
        e.place_books(&mut l, Path::new("/docs/cuentas"));
        assert_eq!(target(e.bytes(&l).unwrap()), is("y.xlsx"));
    }
    // Two copies, one after the other.
    for d in ["/copias", "/docs"] {
        let old = l.books.clone();
        e.place_books(&mut l, Path::new(d));
        e.bytes(&l).unwrap();
        e.restore_books(&mut l, old);
    }
    assert_eq!(target(e.bytes(&l).unwrap()), is("y.xlsx"));
}
/// Two at a time are one step, and a formula written while they were read is not taken as empty.
#[test]
fn several_in_one_step() {
    with_regional(Regional::EnUs, || {
        let (a, _) = book(&[("A1", "1"), ("B1", "9")]);
        let (b, _) = book(&[("A1", "2")]);
        let (mut l, mut e) = book(&[("A1", "=[a.xlsx]Hoja1!A1"), ("A2", "=[b.xlsx]Hoja1!A1"), ("A3", "=A1+A2")]);
        let v = vec![(0, None, l.asked_of(0).take(&a).unwrap()), (1, None, l.asked_of(1).take(&b).unwrap())];
        put(&mut l, &mut e, &[("A4", "=[a.xlsx]Hoja1!B1")]);
        e.update_books(&mut l, v).unwrap();
        let all = |l: &Workbook| ["A1", "A2", "A3", "A4"].map(|c| see(l, c)).join("/");
        assert_eq!((all(&l), l.far_waiting()), ("1/2/3/=[a.xlsx]Hoja1!B1".into(), vec![0]));
        update(&mut l, &mut e, 0, &a);
        assert_eq!((all(&l), l.far_waiting()), ("1/2/3/9".into(), vec![]));
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.far_waiting(), [0, 1]);
        assert!(see(&l, "A1").starts_with('=') && see(&l, "A2").starts_with('='));
    });
}
