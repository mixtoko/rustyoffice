use super::super::super::tests::Bench;
use super::*;

/// A letter whose settings say that its data are there.
fn letter(rel: &str, connection: &str, query: &str) -> Vec<u8> {
    let mut e = document::edit::Editor::blank();
    e.set_merge_source(Some(&Origin { path: "/x.csv".into(), sheet: None })).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let esc = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;");
    let set = |q: &mut ooxml::Package, part: &str, f: &dyn Fn(String) -> String| {
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        let y = f(x.clone());
        assert_ne!(x, y);
        q.set(part, y.into_bytes());
    };
    set(&mut q, "word/_rels/settings.xml.rels", &|x| x.replace("file:///x.csv", &esc(rel)));
    set(&mut q, "word/settings.xml", &|x| x.replace("<w:query w:val=\"SELECT * FROM /x.csv\"/>", &format!("<w:connectString w:val=\"{}\"/><w:query w:val=\"{}\"/>", esc(connection), esc(query))));
    q.write().unwrap()
}
fn open(b: &mut Bench, dir: &Path, bytes: &[u8]) {
    let doc = dir.join("carta.docx");
    std::fs::write(&doc, bytes).unwrap();
    b.app.open(doc);
    b.wait();
}
fn note(b: &Bench) -> String {
    b.app.merge.as_ref().unwrap().note.clone().unwrap_or_default()
}

#[test]
fn another_computer_is_never_looked_at() {
    let dir = testdir::TempDir::new("merge-far");
    for (rel, connection, query) in [
        ("file://server/x/a.csv", "", ""),
        ("\\\\server\\x\\a.csv", "", ""),
        ("//server/x/a.csv", "", ""),
        ("file:///%5C%5Cserver%5Cx%5Ca.csv", "", ""),
        ("", "Provider=X;Data Source=\\\\server\\x\\a.xlsx;Mode=Read", ""),
        ("", "", "SELECT * FROM \\\\server\\x\\a.csv"),
        ("", "", "SELECT * FROM file://server/x/a.csv"),
        ("smb://server/x/a.csv", "", ""),
        ("https://server/x/a.csv", "", ""),
        ("/dev/zero.csv", "", ""),
    ] {
        let mut b = Bench::new();
        open(&mut b, &dir, &letter(rel, connection, query));
        let r = b.app.merge_with_data(Oc::Generate(What::Pdf));
        let said = format!("{rel} {connection} {query}: {}", note(&b));
        assert!(matches!(r, Some(WindowCommand::Merge(Request { what: What::Data, folder: None, .. }))), "{said}");
        assert!(b.app.dialog.is_none() && !b.app.combining(), "{said}");
        assert!(note(&b).ends_with("elige dónde están los datos"), "{said}");
    }
}

#[test]
fn a_file_is_asked_about_before_reading_it() {
    let dir = testdir::TempDir::new("merge-ask");
    std::fs::write(dir.join("gente.csv"), "Nombre;Ciudad\nAna;Vigo\n").unwrap();
    // As the check gives it.
    let data = file_link::check("gente.csv", Some(&dir)).unwrap();
    // From its folder, too.
    let bytes = letter("gente.csv", "", "");
    let mut b = Bench::new();
    open(&mut b, &dir, &bytes);
    assert_eq!(b.app.merge_cmd(Oc::Open), None);
    let d = b.app.dialog.as_ref().unwrap();
    assert!(d.content().rows(d).iter().flatten().any(|c| matches!(c, Control::Label(s) if s == "gente.csv")));
    b.key(Key::Esc, false);
    b.wait();
    let p = b.app.merge.as_ref().unwrap();
    assert!(p.data.is_none() && !p.loading && !p.asking);
    // Asked for again, and accepted.
    b.app.merge_cmd(Oc::Close);
    assert_eq!(b.app.merge_with_data(Oc::Preview), None);
    b.key(Key::Enter, false);
    b.wait();
    assert_eq!(b.app.merge_origin().map(|o| o.path), Some(data.clone()));
    // In this tab it is not asked about again.
    b.app.merge_cmd(Oc::Close);
    assert_eq!(b.app.merge_cmd(Oc::Open), None);
    assert!(b.app.dialog.is_none());
    b.wait();
    assert!(b.app.merge_origin().is_some());
    // Another document is another question, unless the person chose the file.
    let mut e = document::edit::Editor::blank();
    e.set_merge_source(Some(&Origin { path: data.clone(), sheet: None })).unwrap();
    let other = e.bytes().unwrap();
    let apart = testdir::TempDir::new("merge-ask-2");
    open(&mut b, &apart, &other);
    b.app.merge_accepted.retain(|a| a.0.is_some());
    b.app.merge_cmd(Oc::Open);
    assert!(b.app.dialog.is_some() && !b.app.combining());
    b.key(Key::Esc, false);
    b.app.merge_cmd(Oc::Close);
    b.app.data_chosen(&data);
    assert_eq!(b.app.merge_cmd(Oc::Open), None);
    assert!(b.app.dialog.is_none());
    b.wait();
    assert!(b.app.merge_origin().is_some());
}

#[cfg(unix)]
#[test]
fn a_file_changed_while_asking_is_not_read() {
    let dir = testdir::TempDir::new("merge-swap");
    let (a, b_file) = (dir.join("a.csv"), dir.join("b.csv"));
    std::fs::write(&a, "Nombre\nAna\n").unwrap();
    std::fs::write(&b_file, "Clave\nsecreto\n").unwrap();
    let mut b = Bench::new();
    open(&mut b, &dir, &letter("a.csv", "", ""));
    b.app.merge_cmd(Oc::Open);
    std::fs::remove_file(&a).unwrap();
    std::os::unix::fs::symlink(&b_file, &a).unwrap();
    b.key(Key::Enter, false);
    b.wait();
    assert!(b.app.dialog.is_some() && b.app.merge_origin().is_none());
}
