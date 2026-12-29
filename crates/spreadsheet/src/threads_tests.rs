use super::*;
use crate::edit::Axis2;

const WHO: &str = "{A0000000-0000-4000-8000-000000000001}";

fn empty() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Datos");
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
/// As another program leaves them: a thread in D3 with an answer, and a note in A1.
fn given() -> (Workbook, Editor) {
    let (mut l, mut e) = empty();
    e.set_comment(&mut l, 0, (0, 0), Some("plain".into())).unwrap();
    e.talk(&mut l, 0, (2, 3), "Ana", Talk::New("Look at this".into())).unwrap();
    e.talk(&mut l, 0, (2, 3), "Luis", Talk::Reply("Done & dusted\nyes".into())).unwrap();
    (l, e)
}
fn again(e: &mut Editor, l: &Workbook) -> (Workbook, Editor, Package) {
    let b = e.bytes(l).unwrap();
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    for (a, b) in l.sheets.iter().zip(&n.sheets) {
        assert_eq!((&a.threads, &a.comments), (&b.threads, &b.comments));
    }
    consistent(&mut q);
    (n, Editor::new(b, false).unwrap(), q)
}
/// Every thread has its note, identifiers of its own and persons that are in the list.
fn consistent(q: &mut Package) {
    let (persons, mut ids) = (people(q), HashSet::new());
    let sheets: Vec<String> = q.names().filter(|n| n.starts_with("xl/worksheets/sheet")).map(String::from).collect();
    for s in sheets {
        let mut roots = HashMap::new();
        for p in parts(q, &s) {
            let n = q.xml(&p).unwrap();
            assert!(n.all_items("threadedComment").next().is_some(), "{p} is empty");
            for c in n.all_items("threadedComment") {
                let id = c.attr("id").unwrap().to_string();
                assert!(ids.insert(id.clone()), "twice {id}");
                assert!(persons.contains_key(c.attr("personId").unwrap()));
                let at = c.attr("ref").unwrap().to_string();
                match c.attr("parentId") {
                    None => assert!(roots.insert(at, id).is_none()),
                    Some(k) => assert_eq!(roots.get(&at).map(String::as_str), Some(k)),
                }
            }
        }
        for p in dangling(q, &s, "comments") {
            let n = q.xml(&p).unwrap();
            let authors: Vec<String> = n.child("authors").unwrap().all_items("author").map(|a| a.text.clone()).collect();
            for c in n.child("commentList").unwrap().all_items("comment") {
                let who = &authors[c.num::<usize>("authorId").unwrap()];
                assert_eq!(who.strip_prefix("tc="), roots.remove(c.attr("ref").unwrap()).as_deref());
            }
        }
        assert!(roots.is_empty(), "threads without a note: {roots:?}");
    }
}
fn say(l: &Workbook, i: usize, p: (u32, u32)) -> Vec<(String, String)> {
    l.sheets[i].threads.get(&p).map(|t| t.said.iter().map(|r| (r.author.clone(), r.text.clone())).collect()).unwrap_or_default()
}
fn pair(a: &str, b: &str) -> (String, String) {
    (a.into(), b.into())
}

#[test]
fn start_answer_change_resolve_and_delete() {
    let (l, mut e) = given();
    let (mut l, mut e, mut q) = again(&mut e, &l);
    assert_eq!(say(&l, 0, (2, 3)), [pair("Ana", "Look at this"), pair("Luis", "Done & dusted\nyes")]);
    assert_eq!(l.sheets[0].comments[&(2, 3)], "Ana:\nLook at this\n\nLuis:\nDone & dusted\nyes");
    // What the programs without threads see.
    let old = dangling(&mut q, "xl/worksheets/sheet1.xml", "comments").remove(0);
    let old = q.xml(&old).unwrap();
    let mut t = String::new();
    old.child("commentList").unwrap().all_items("comment").nth(1).unwrap().walk(&mut |n| if n.is("t") { t += &n.text });
    assert!(t.starts_with("[Comentario encadenado]\n\n") && t.ends_with("\n\nComentario:\n    Look at this\nRespuesta:\n    Done & dusted\nyes"), "{t}");
    // Who is known already is not added again.
    e.talk(&mut l, 0, (2, 3), " Ana ", Talk::Reply("Thanks".into())).unwrap();
    e.talk(&mut l, 0, (2, 3), "", Talk::Edit(1, "Not yet _x0041_".into())).unwrap();
    e.talk(&mut l, 0, (2, 3), "", Talk::Done(true)).unwrap();
    let (mut l, mut e, mut q) = again(&mut e, &l);
    assert_eq!(people(&mut q).len(), 2);
    assert!(l.sheets[0].threads[&(2, 3)].done);
    assert_eq!(say(&l, 0, (2, 3))[1..], [pair("Luis", "Not yet _x0041_"), pair("Ana", "Thanks")]);
    e.talk(&mut l, 0, (2, 3), "", Talk::Delete(1)).unwrap();
    e.talk(&mut l, 0, (2, 3), "", Talk::Done(false)).unwrap();
    let (mut l, mut e, _) = again(&mut e, &l);
    assert_eq!((say(&l, 0, (2, 3)).len(), l.sheets[0].threads[&(2, 3)].done), (2, false));
    e.talk(&mut l, 0, (2, 3), "", Talk::Delete(0)).unwrap();
    let (l2, _, q) = again(&mut e, &l);
    assert_eq!(l2.sheets[0].comments.keys().collect::<Vec<_>>(), [&(0, 0)]);
    assert!(!q.names().any(|n| n.contains("threadedComment")));
    // All of it can be undone, one thing at a time.
    e.undo(&mut l, false).unwrap();
    assert_eq!(say(&l, 0, (2, 3)).len(), 2);
    e.talk(&mut l, 0, (2, 3), "", Talk::Done(true)).unwrap();
    e.undo(&mut l, false).unwrap();
    assert!(!l.sheets[0].threads[&(2, 3)].done);
    e.undo(&mut l, true).unwrap();
    assert!(l.sheets[0].threads[&(2, 3)].done);
    again(&mut e, &l);
}
#[test]
fn what_cannot_be_done() {
    let (mut l, mut e) = given();
    assert!(e.talk(&mut l, 0, (0, 0), "Ana", Talk::New("x".into())).is_err());
    assert!(e.talk(&mut l, 0, (0, 0), "Ana", Talk::Reply("x".into())).is_err());
    assert!(e.talk(&mut l, 0, (2, 3), "Ana", Talk::Reply(" \n".into())).is_err());
    assert!(e.talk(&mut l, 0, (2, 3), "Ana", Talk::Edit(2, "x".into())).is_err());
    let n = e.version();
    e.talk(&mut l, 0, (2, 3), "Ana", Talk::Done(false)).unwrap();
    assert_eq!(e.version(), n);
    // Shown, it is still a thread; with a note in its place, it is not.
    e.show_comment(&mut l, 0, (2, 3), true).unwrap();
    assert!(again(&mut e, &l).0.sheets[0].visible_notes.contains(&(2, 3)));
    e.set_comment(&mut l, 0, (2, 3), Some("a note".into())).unwrap();
    assert!(again(&mut e, &l).0.sheets[0].threads.is_empty());
}
#[test]
fn they_go_with_their_cells() {
    let (mut l, mut e) = given();
    e.talk(&mut l, 0, (2, 3), "", Talk::Done(true)).unwrap();
    let was = l.sheets[0].threads[&(2, 3)].clone();
    e.write(&mut l, 0, (0..5).map(|f| (f, 3, (9 - f).to_string())).collect()).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    assert_eq!(l.sheets[0].threads[&(4, 3)], was);
    e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
    let (mut l, mut e, _) = again(&mut e, &l);
    let at = Range::single(4, 4);
    // Copied, they are others that say the same.
    let c = Editor::copy(&l, 0, at, String::new(), false);
    e.paste(&mut l, 0, Range::single(8, 1), &c, false).unwrap();
    assert_eq!((&l.sheets[0].threads[&(8, 1)], l.sheets[0].threads.len()), (&was, 2));
    again(&mut e, &l);
    // Cut, to here and to another sheet.
    let c = Editor::copy(&l, 0, at, String::new(), true);
    e.paste(&mut l, 0, Range::single(9, 2), &c, false).unwrap();
    assert_eq!((&l.sheets[0].threads[&(9, 2)], l.sheets[0].threads.len()), (&was, 2));
    e.add_sheet(&mut l, 1).unwrap();
    let c = Editor::copy(&l, 0, Range::single(9, 2), String::new(), true);
    e.paste(&mut l, 1, Range::single(0, 0), &c, false).unwrap();
    assert_eq!((&l.sheets[1].threads[&(0, 0)], l.sheets[0].threads.len()), (&was, 1));
    let (mut l, mut e, _) = again(&mut e, &l);
    // A copy of the sheet has its own.
    e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(l.sheets[1].threads, l.sheets[0].threads);
    e.talk(&mut l, 1, (8, 1), "Eva", Talk::Reply("only here".into())).unwrap();
    assert_eq!((l.sheets[0].threads[&(8, 1)].said.len(), l.sheets[1].threads[&(8, 1)].said.len()), (2, 3));
    again(&mut e, &l);
    e.insert(&mut l, 0, Axis2::Rows, 8, -1).unwrap();
    assert!(l.sheets[0].threads.is_empty());
    again(&mut e, &l);
}
#[test]
fn they_are_sorted_with_their_rows() {
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, vec![(0, 0, "3".into()), (1, 0, "1".into()), (2, 0, "2".into())]).unwrap();
    e.talk(&mut l, 0, (0, 0), "Ana", Talk::New("of three".into())).unwrap();
    e.talk(&mut l, 0, (0, 0), "Ana", Talk::Reply("yes".into())).unwrap();
    e.talk(&mut l, 0, (2, 0), "Ana", Talk::New("of two".into())).unwrap();
    e.along(&mut l, 0, Range { f0: 0, f1: 2, c0: 0, c1: 0 }, &|f, c| Some(([2, 0, 1][f as usize], c))).unwrap();
    assert_eq!(say(&l, 0, (2, 0)), [pair("Ana", "of three"), pair("Ana", "yes")]);
    assert_eq!(say(&l, 0, (1, 0)), [pair("Ana", "of two")]);
    again(&mut e, &l);
}
#[test]
fn from_another_workbook() {
    let (mut a, mut ea) = given();
    let (b, mut eb) = given();
    let mut q = Package::from_bytes(eb.bytes(&b).unwrap()).unwrap();
    // The same identifier is of somebody else there, who has an account.
    let list = people_part(&mut q).unwrap();
    let t = String::from_utf8(q.part(&list).unwrap()).unwrap().replace("Ana", "Eva").replacen("\"None\"", "\"AD\"", 1);
    q.set(&list, t.into_bytes());
    let bytes = q.write().unwrap();
    let b = Workbook::from_package(&mut Package::from_bytes(bytes.clone()).unwrap(), &mut |_| {}).unwrap();
    ea.import_sheets(&mut a, 0, &b, &mut Editor::new(bytes, false).unwrap(), &[0]).unwrap();
    assert_eq!(say(&a, 1, (2, 3))[0], pair("Eva", "Look at this"));
    assert_eq!(say(&a, 1, (2, 3))[1].0, "Luis");
    let (_, _, mut q) = again(&mut ea, &a);
    assert_eq!(people(&mut q).len(), 3);
}
/// Threads as a broken or malicious file may bring them.
#[test]
fn from_a_broken_file() {
    let part = |rows: &str| {
        let (l, mut e) = given();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let p = parts(&mut q, "xl/worksheets/sheet1.xml").remove(0);
        let x = format!("<x:ThreadedComments xmlns:x=\"{NS}\">{rows}<x:extLst><x:ext uri=\"k\"/></x:extLst></x:ThreadedComments>");
        q.set(&p, x.into_bytes());
        q.set("xl/persons/person.xml", format!("<p:personList xmlns:p=\"{NS}\"><p:person displayName=\"Ana\" id=\"{WHO}\" userId=\"S::ana\" providerId=\"AD\"/></p:personList>").into_bytes());
        q.write().unwrap()
    };
    let one = |at: &str, id: &str, parent: &str, t: &str| {
        let parent = if parent.is_empty() { String::new() } else { format!(" parentId=\"{parent}\"") };
        format!("<x:threadedComment ref=\"{at}\" dT=\"2026-01-01T10:00:00.00\" personId=\"{WHO}\" id=\"{id}\"{parent}><x:text>{t}</x:text></x:threadedComment>")
    };
    for (rows, said) in [
        // The same identifier twice, a parent that is not there, and the answer before what it answers.
        (one("D3", "{1}", "{9}", "two") + &one("D3", "{1}", "", "one") + &one("D3", "{1}", "{1}", "three"), vec!["one", "two", "three"]),
        // In a circle, and to itself.
        (one("D3", "{1}", "{2}", "a") + &one("D3", "{2}", "{1}", "b") + &one("D3", "{3}", "{3}", "c"), vec!["a", "b", "c"]),
        // Two that answer nobody, and one in no cell.
        (one("D3", "{1}", "", "a") + &one("D3", "{2}", "", "b") + &one("ZZZZ9", "{3}", "", "c"), vec!["a", "b"]),
    ] {
        let b = part(&rows);
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        assert_eq!(say(&l, 0, (2, 3)).into_iter().map(|x| x.1).collect::<Vec<_>>(), said);
        e.talk(&mut l, 0, (2, 3), "Ana", Talk::Reply("last".into())).unwrap();
        e.talk(&mut l, 0, (2, 3), "", Talk::Edit(1, "changed".into())).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let s = &n.sheets[0].threads[&(2, 3)].said;
        assert_eq!((s.len(), s[1].text.as_str(), s.last().unwrap().text.as_str()), (said.len() + 1, "changed", "last"));
        let p = parts(&mut q, "xl/worksheets/sheet1.xml").remove(0);
        let t = String::from_utf8(q.part(&p).unwrap()).unwrap();
        assert!(t.contains("uri=\"k\"") && t.contains("<x:threadedComment") && !t.contains("<threadedComment"));
        // The account of that Ana is not of who signs here.
        assert_eq!(people(&mut q).len(), 2);
    }
    let many = (0..MAX_SAID + 5).map(|k| one("D3", &format!("{{{k}}}"), if k == 0 { "" } else { "{0}" }, "x")).collect::<String>();
    let b = part(&many);
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    assert_eq!(l.sheets[0].threads[&(2, 3)].said.len(), MAX_SAID);
    assert!(e.talk(&mut l, 0, (2, 3), "Ana", Talk::Reply("one more".into())).is_err());
    // Those that are not read are not lost.
    e.talk(&mut l, 0, (2, 3), "", Talk::Done(true)).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let p = parts(&mut q, "xl/worksheets/sheet1.xml").remove(0);
    assert_eq!(q.xml(&p).unwrap().all_items("threadedComment").count(), MAX_SAID + 5);
}
#[test]
fn mentions_stay_where_they_were() {
    let mut a = Tree::read(b"<threadedComment><text>x</text><mentions><mention startIndex='0' length='4'/><mention startIndex='9' length='4'/></mentions></threadedComment>").unwrap();
    keep_mentions(&mut a.root, "@Ana and @Eva", "@Ana, and @Eva");
    assert_eq!(a.root.child("mentions").unwrap().elems().count(), 1);
    keep_mentions(&mut a.root, "@Ana, and @Eva", "x");
    assert!(a.root.child("mentions").is_none());
}
/// Without personal data, the thread still has its note and its persons.
#[test]
fn without_personal_data() {
    let (l, mut e) = given();
    let b = Arc::new(e.bytes(&l).unwrap());
    let b = ooxml::private::People::new(true).remove(&b).unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    consistent(&mut q);
    let t = &n.sheets[0].threads[&(2, 3)];
    assert!(t.said.iter().all(|r| r.author.starts_with("Author") && r.date.is_empty()));
    let names: Vec<String> = q.names().map(String::from).collect();
    for n in names {
        let t = String::from_utf8_lossy(&q.part(&n).unwrap()).into_owned();
        assert!(!t.contains("Ana") && !t.contains("Luis"), "{n}");
    }
}
/// Who wrote them is read once, and not again with the list of all the sheets for each one of them.
#[test]
fn a_workbook_with_thousands_of_sheets() {
    let (l, mut e) = given();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let (sheet, own) = (text(&mut q, "xl/worksheets/sheet1.xml"), text(&mut q, "xl/worksheets/_rels/sheet1.xml.rels"));
    let (mut list, mut rels, mut types) = (String::new(), String::new(), String::new());
    for k in 2..=2500 {
        q.set(&format!("xl/worksheets/sheet{k}.xml"), sheet.clone().into_bytes());
        q.set(&format!("xl/worksheets/_rels/sheet{k}.xml.rels"), own.clone().into_bytes());
        list += &format!("<sheet name=\"S{k}\" sheetId=\"{}\" r:id=\"many{k}\"/>", k + 1000);
        rels += &format!("<Relationship Id=\"many{k}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>");
        types += &format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
    }
    for (n, end, more) in [("xl/workbook.xml", "</sheets>", list), ("xl/_rels/workbook.xml.rels", "</Relationships>", rels), ("[Content_Types].xml", "</Types>", types)] {
        let t = text(&mut q, n).replace(end, &(more + end));
        q.set(n, t.into_bytes());
    }
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let l = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    let t = t.elapsed();
    assert_eq!(l.sheets.len(), 2500);
    assert_eq!(say(&l, 2499, (2, 3)), say(&l, 0, (2, 3)));
    assert!(t.as_secs() < 3, "{t:?}");
}

/// The threads of `given`, where Ana has an account and Luis is mentioned.
fn with_mentions() -> (Workbook, Editor) {
    let (l, mut e) = given();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let list = people_part(&mut q).unwrap();
    let t = String::from_utf8(q.part(&list).unwrap()).unwrap().replacen("userId=\"Ana\" providerId=\"None\"", "userId=\"S::ana@example.org::1\" providerId=\"AD\"", 1);
    assert!(t.contains("\"AD\""));
    let luis = people(&mut q).into_iter().find(|p| p.1.name == "Luis").unwrap().0;
    q.set(&list, t.into_bytes());
    let p = parts(&mut q, "xl/worksheets/sheet1.xml").remove(0);
    let t = String::from_utf8(q.part(&p).unwrap()).unwrap();
    let t = t.replacen("<text>Look at this</text>", &format!("<text>@Luis look, @nobody</text><mentions><mention mentionpersonId=\"{luis}\" mentionId=\"{{B0000000-0000-4000-8000-000000000001}}\" startIndex=\"0\" length=\"5\"/><mention mentionpersonId=\"{{C}}\" mentionId=\"{{D}}\" startIndex=\"12\" length=\"7\"/></mentions>"), 1);
    q.set(&p, t.into_bytes());
    let b = q.write().unwrap();
    (Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}
#[test]
fn a_copied_thread_keeps_its_mentions_and_accounts() {
    let seen = |l: &Workbook, i: usize, p: (u32, u32)| {
        let t = &l.sheets[i].threads[&p].said;
        (t[0].account.as_ref().map(|a| (a.name.clone(), a.user.clone(), a.provider.clone())), t[0].mentions.iter().map(|m| (m.start, m.length, m.who.name.clone())).collect::<Vec<_>>(), t[1].account.is_none())
    };
    let whole = (Some(("Ana".to_string(), "S::ana@example.org::1".to_string(), "AD".to_string())), vec![(0, 5, "Luis".to_string())], true);
    let at = Range::single(2, 3);
    for cut in [false, true] {
        let (mut l, mut e) = with_mentions();
        assert_eq!(seen(&l, 0, (2, 3)), whole);
        e.add_sheet(&mut l, 0).unwrap();
        let c = Editor::copy(&l, 0, at, String::new(), cut);
        e.paste(&mut l, 1, Range::single(5, 1), &c, false).unwrap();
        assert_eq!(seen(&l, 1, (5, 1)), whole, "cut: {cut}");
        assert_eq!(l.sheets[0].threads.contains_key(&(2, 3)), !cut);
        let (l, _, mut q) = again(&mut e, &l);
        assert_eq!(seen(&l, 1, (5, 1)), whole, "cut: {cut}");
        assert_eq!(people(&mut q).len(), 2);
    }
}
