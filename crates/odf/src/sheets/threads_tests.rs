use crate::sheets::tests::workbook;
use crate::sheets::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::threads::Talk;
use spreadsheet::Workbook;

fn content(b: &[u8]) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap()
}
/// Each thing that was said: its cell, who, when and what.
fn said(l: &Workbook) -> Vec<String> {
    let mut v: Vec<_> = l.sheets.iter().enumerate().flat_map(|(i, h)| h.threads.iter().map(move |(p, t)| (i, *p, t))).collect();
    v.sort_by_key(|x| (x.0, x.1));
    v.iter().flat_map(|(i, p, t)| t.said.iter().map(move |r| format!("{i} {p:?} {} {} {}: {}", t.done, r.date, r.author, r.text))).collect()
}
fn talks() -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    e.write(&mut l, 0, vec![(1, 1, "5".into())]).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    for (i, p, who, what) in [
        (0, (1, 1), "Ana", Talk::New("¿Son <5> & \"seis\"?\nNo lo sé".into())),
        (0, (1, 1), "Bruno", Talk::Reply(" Cinco ".into())),
        (0, (1, 1), "Ana", Talk::Reply("Vale".into())),
        // An empty cell.
        (0, (6, 3), "Bruno", Talk::New("Sola".into())),
        (1, (0, 0), "Ana", Talk::New("Otra hoja".into())),
        (1, (0, 0), "Ana", Talk::Done(true)),
    ] {
        e.talk(&mut l, i, p, who, what).unwrap();
    }
    e.bytes(&l).unwrap()
}

#[test]
fn there_and_back() {
    let x = talks();
    let was = said(&workbook(&x));
    assert_eq!(was.len(), 5);
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = content(&o.bytes);
    // As LibreOffice writes it: inside of the note, whose text says everything for who does not know it.
    assert_eq!((c.matches("<loext:threaded-comment ").count(), c.matches("<loext:reply ").count(), c.matches("<loext:persons>").count()), (3, 2, 1));
    assert!(c.find("<loext:persons>") > c.rfind("</table:table>") && c.contains("loext:resolved=\"true\""), "{c}");
    let note = &c[c.find("</loext:threaded-comment>").unwrap()..];
    assert!(note[..note.find("</office:annotation>").unwrap()].contains("Cinco"), "{note}");
    let back = to_xlsx(&o.bytes).unwrap().bytes;
    testdir::package::check("comments with answers of an ODS", &back);
    assert_eq!(said(&workbook(&back)), was);
    // And nothing changes by saving it more times.
    let again = from_xlsx(&back).unwrap();
    assert_eq!(content(&again.bytes), c);
}

/// Those who are named in a comment, and the accounts of who wrote it.
#[test]
fn mentions_come_back() {
    let mut q = Package::from_bytes(talks()).unwrap();
    let list = ooxml::remarks::people_part(&mut q).unwrap();
    let t = String::from_utf8(q.part(&list).unwrap()).unwrap().replacen("userId=\"Ana\" providerId=\"None\"", "userId=\"S::ana@example.org::1\" providerId=\"AD\"", 1);
    let bruno = ooxml::remarks::people(&mut q).into_iter().find(|p| p.1.name == "Bruno").unwrap().0;
    q.set(&list, t.into_bytes());
    let all: Vec<String> = q.names().map(|n| n.to_string()).filter(|n| n.to_ascii_lowercase().contains("threadedcomments/")).collect();
    let p = all.into_iter().find(|n| String::from_utf8(q.part(n).unwrap()).unwrap().contains("Vale")).unwrap();
    let t = String::from_utf8(q.part(&p).unwrap()).unwrap();
    let mention = |i: usize, id: &str| format!("<mention mentionpersonId=\"{bruno}\" mentionId=\"{{B0000000-0000-4000-8000-00000000000{id}}}\" startIndex=\"{i}\" length=\"4\"/>");
    let t = t.replacen("<text>Vale</text>", &format!("<text>Vale, @Bru y @Bru</text><mentions>{}{}</mentions>", mention(6, "1"), mention(13, "2")), 1);
    q.set(&p, t.into_bytes());
    let x = q.write().unwrap();
    let was = workbook(&x).sheets[0].threads.clone();
    assert_eq!((was[&(1, 1)].said[2].mentions.len(), was[&(1, 1)].said[2].account.is_some()), (2, true));
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let back = to_xlsx(&o.bytes).unwrap().bytes;
    testdir::package::check("mentions of an ODS", &back);
    assert_eq!(workbook(&back).sheets[0].threads, was);
    // Wrong ones do no harm.
    for wrong in ["x", "0 99999999999999999999 {A}", "18446744073709551615 9 {A};;", "0 900 {A}"] {
        let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
        let c = content(&o.bytes);
        let (a, z) = c.split_once("ro:mentions=\"").unwrap();
        q.set("content.xml", format!("{a}ro:mentions=\"{wrong}\"{}", &z[z.find('"').unwrap() + 1..]).into_bytes());
        let l = workbook(&to_xlsx(&q.write().unwrap()).unwrap().bytes);
        assert!(l.sheets[0].threads[&(1, 1)].said[2].mentions.is_empty());
    }
}

/// One that is answered here goes back with what it had.
#[test]
fn one_of_an_ods_is_answered() {
    let b = to_xlsx(&from_xlsx(&talks()).unwrap().bytes).unwrap().bytes;
    let (mut l, mut e) = (workbook(&b), Editor::new(b, false).unwrap());
    e.talk(&mut l, 0, (6, 3), "Carla", Talk::Reply("Ya no".into())).unwrap();
    e.talk(&mut l, 0, (1, 1), "Ana", Talk::Done(true)).unwrap();
    let was = said(&l);
    let b = to_xlsx(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes).unwrap().bytes;
    assert_eq!(said(&workbook(&b)), was);
    assert!(was.iter().any(|s| s.ends_with("Carla: Ya no")), "{was:?}");
}

/// What the file says wrong does no harm: neither the note nor the workbook is lost.
#[test]
fn what_is_not_right() {
    // Only once: each one is written at its own time.
    let first = talks();
    let good = from_xlsx(&first).unwrap().bytes;
    let c = content(&good);
    let id = |k: usize| {
        let t = c.match_indices("loext:id=\"").nth(k).unwrap().0 + 10;
        c[t..t + 38].to_string()
    };
    let changed = |f: &dyn Fn(&str) -> String| {
        let mut q = Package::from_bytes(good.clone()).unwrap();
        q.set("content.xml", f(&c).into_bytes());
        let x = to_xlsx(&q.write().unwrap()).unwrap().bytes;
        testdir::package::check("wrong comments", &x);
        said(&workbook(&x))
    };
    let all = said(&workbook(&first));
    let texts = |v: &[String]| v.iter().map(|s| s.rsplit(": ").next().unwrap().to_string()).collect::<Vec<_>>();
    // The same identifier twice, one that is not, and none.
    for to in [id(1), "x\"y".replace('"', "&quot;"), String::new()] {
        assert_eq!(changed(&|c| c.replace(&id(0), &to)), all, "{to}");
    }
    // Nobody in the list: who wrote the note is known.
    let v = changed(&|c| format!("{}{}", &c[..c.find("<loext:persons>").unwrap()], &c[c.find("</loext:persons>").unwrap() + 16..]));
    assert_eq!(texts(&v), texts(&all));
    assert!(v[0].contains(" Ana: "), "{v:?}");
    // A date that is not one is none.
    let v = changed(&|c| c.replace("loext:date-time=\"2", "loext:date-time=\"&lt;"));
    assert_eq!(texts(&v), texts(&all));
}
/// A file whose identifiers are like the ones made here, just where they would go on, with as many wrong ones.
#[test]
fn identifiers_like_the_new_ones() {
    const N: usize = 40_000;
    let good = from_xlsx(&talks()).unwrap().bytes;
    let c = content(&good);
    let a = c.find("</loext:threaded-comment>").unwrap();
    let (row, end) = (c[..a].rfind("<table:table-row").unwrap(), a + c[a..].find("</table:table-row>").unwrap() + 18);
    let ids: Vec<String> = (0..N).map(|k| format!("{{52555354-0000-4000-8000-{:012X}}}", N + k)).chain((0..N).map(|_| "no".into())).collect();
    let mut rows = String::new();
    for v in ids.chunks(900) {
        rows += "<table:table-row><table:table-cell><office:annotation><loext:threaded-comment><loext:text>r</loext:text>";
        v.iter().for_each(|id| rows += &format!("<loext:reply loext:id=\"{id}\"><loext:text>x</loext:text></loext:reply>"));
        rows += "</loext:threaded-comment><text:p>r</text:p></office:annotation></table:table-cell></table:table-row>";
    }
    let mut q = Package::from_bytes(good.clone()).unwrap();
    q.set("content.xml", format!("{}{rows}{}", &c[..row], &c[end..]).into_bytes());
    let b = q.write().unwrap();
    let clock = testdir::CpuTimer::start();
    let x = to_xlsx(&b).unwrap().bytes;
    let took = clock.elapsed();
    let mut q = Package::from_bytes(x).unwrap();
    // All the sheets that have some.
    let parts: Vec<String> = q.names().into_iter().filter(|n| n.to_ascii_lowercase().contains("threadedcomment")).map(|n| n.to_string()).collect();
    let x: String = parts.iter().map(|p| String::from_utf8(q.part(p).unwrap()).unwrap()).collect();
    let all: Vec<&str> = x.split(" id=\"").skip(1).map(|p| &p[..38]).collect();
    assert!(all.len() > 2 * N);
    assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
    assert!(took.as_secs() < 20, "{took:?}");
}
