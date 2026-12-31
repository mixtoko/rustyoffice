use super::super::tests::Bench;
use super::*;

fn vw(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!("not a document") };
    v
}
/// Everything the pages show, joined.
fn seen(b: &Bench) -> String {
    vw(b).pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect::<Vec<_>>().join("")
}
fn c(o: Oc) -> Action {
    Action::MailMerge(o)
}
fn temporal(n: &str) -> PathBuf {
    let d = testdir::shared_file(&format!("mail-merge-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn panel_preview_and_generate() {
    let dir = temporal("a");
    let data = dir.join("gente.csv");
    std::fs::write(&data, "Nombre;Ciudad\nAna;Vigo\nLuis/Pi;Soria\nEva;Jaca\n").unwrap();
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for ch in "Hola ".chars() {
        b.app.key(Key::Char(ch), Mods::default(), Some(&ch.to_string()));
    }
    b.paint();
    // Menu, then the panel without data.
    b.action(Action::Spell(spelling::Oo::Tools));
    assert_eq!(b.action(c(Oc::Open)), None);
    let id = b.app.tabs[0].id;
    assert_eq!(b.action(c(Oc::Choose)), Some(WindowCommand::Merge(Request { id, what: What::Data, name: String::new(), folder: None })));
    b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data.clone())));
    b.wait();
    assert_eq!(b.app.merge.as_ref().unwrap().selected, [0, 1, 2]);
    // The panel takes room from the document.
    assert!(b.app.content[2] < 900. - WIDTH);
    b.action(c(Oc::Insert(0)));
    assert!(seen(&b).contains("Hola «Nombre»"), "{}", seen(&b));
    // Preview: record 1, then the next one, without touching the document.
    b.action(c(Oc::Preview));
    assert!(seen(&b).contains("Hola Ana"), "{}", seen(&b));
    b.action(c(Oc::Record(1)));
    assert!(seen(&b).contains("Hola Luis/Pi"));
    assert_eq!(vw(&b).preview_row(), Some(1));
    // The ribbon says what it did, although there is no cursor.
    assert!(!vw(&b).appearance().font.is_empty() && vw(&b).appearance().size > 0.);
    // Filter by city: only Jaca.
    b.action(c(Oc::FilterMenu));
    b.action(c(Oc::FilterField(1)));
    for ch in "ja".chars() {
        b.app.key(Key::Char(ch), Mods::default(), Some(&ch.to_string()));
    }
    assert_eq!(b.app.merge.as_ref().unwrap().selected, [2]);
    assert!(seen(&b).contains("Hola Eva"));
    b.app.key(Key::Esc, Mods::default(), None);
    // The preview has no cursor; a click goes back to the fields.
    assert!(!vw(&b).with_cursor());
    b.click(200., 200.);
    assert_eq!(vw(&b).preview_row(), None);
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    b.app.key(Key::Char('!'), Mods::default(), Some("!"));
    b.paint();
    assert_eq!(vw(&b).preview_row(), None);
    assert!(seen(&b).contains("Hola «Nombre»!"));
    // The data source is saved with the document.
    let bytes = b.app.tabs[0].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(bytes.clone()).unwrap();
    let part = q.primary().unwrap();
    assert_eq!(document::merge::read_source(&mut q, &part).map(|o| o.path), Some(data.clone()));
    // Whole filter off, one record unticked: two copies in a new document.
    b.action(Action::TextField(FieldId::Merge));
    b.app.key(Key::Backspace, Mods::default(), None);
    b.app.key(Key::Backspace, Mods::default(), None);
    b.app.key(Key::Esc, Mods::default(), None);
    assert_eq!(b.app.merge.as_ref().unwrap().selected, [0, 1, 2]);
    b.action(c(Oc::Toggle(1)));
    b.action(c(Oc::Generate(What::Document)));
    b.wait();
    assert_eq!(b.app.tabs.len(), 2);
    assert!(b.app.tabs[1].title.starts_with("Combinado"));
    assert_eq!(vw(&b).pages.len(), 2);
    assert!(seen(&b).contains("Hola Ana!") && seen(&b).contains("Hola Eva!") && !seen(&b).contains("Luis"));
    assert!(b.app.tabs[1].is_modified());
    // One PDF per record, named by a field.
    b.app.choose(0);
    b.paint();
    b.action(c(Oc::Toggle(1)));
    let Some(WindowCommand::Merge(p)) = b.action(c(Oc::Generate(What::Folder))) else { panic!() };
    let output = temporal("b");
    b.app.handle_event(Event::Merge(Message::Selected(p.id, p.what, output.clone())));
    b.wait();
    let mut v: Vec<String> = std::fs::read_dir(&output).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    assert_eq!(v, ["Ana.pdf", "Eva.pdf", "Luis Pi.pdf"]);
    assert!(std::fs::read(output.join("Ana.pdf")).unwrap().starts_with(b"%PDF"));
    // Reopening keeps the link; without the data file it asks again.
    let doc = dir.join("carta.docx");
    std::fs::write(&doc, &bytes).unwrap();
    let mut b2 = Bench::new();
    b2.app.open(doc.clone());
    b2.wait();
    b2.action(Action::Spell(spelling::Oo::Tools));
    assert_eq!(b2.action(c(Oc::Open)), None);
    // Not before asking.
    assert!(b2.app.dialog.is_some() && !b2.app.combining());
    b2.key(Key::Enter, false);
    b2.wait();
    assert_eq!(b2.app.merge.as_ref().unwrap().selected.len(), 3);
    // What is asked for before the data have been read is done as soon as they are.
    for q in [What::Pdf, What::Folder] {
        let mut b = Bench::new();
        b.app.open(doc.clone());
        b.wait();
        assert_eq!(b.app.merge_with_data(Oc::Generate(q)), None);
        b.key(Key::Enter, false);
        let asked = b.wait_for(|e| matches!(e, Event::Merge(Message::Data { .. })));
        assert!(matches!(asked, Some(WindowCommand::Merge(Request { what, .. })) if what == q));
        assert!(b.app.merge.as_ref().unwrap().waiting.is_none());
    }
    std::fs::remove_file(&data).unwrap();
    let mut b3 = Bench::new();
    b3.app.open(doc);
    b3.wait();
    b3.action(Action::Spell(spelling::Oo::Tools));
    assert!(matches!(b3.action(c(Oc::Open)), Some(WindowCommand::Merge(Request { what: What::Data, folder: None, .. }))));
    assert!(b3.app.merge.as_ref().unwrap().note.as_ref().unwrap().contains("gente.csv"));
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(output);
}

#[test]
fn file_names() {
    let d = temporal("c");
    std::fs::write(d.join("Ana.pdf"), b"x").unwrap();
    let mut u = Default::default();
    assert_eq!(threads::file(&d, "Ana", 0, &mut u), d.join("Ana (2).pdf"));
    // Where case does not count (Windows, macOS), Ana.pdf must not be overwritten.
    let distinguishes = !d.join("ANA.PDF").exists();
    assert_eq!(threads::file(&d, "ana", 0, &mut u), d.join(if distinguishes { "ana.pdf" } else { "ana (3).pdf" }));
    assert_eq!(threads::file(&d, " ../a:b\n", 0, &mut u), d.join("a b.pdf"));
    assert_eq!(threads::file(&d, "", 4, &mut u), d.join("Registro 5.pdf"));
    let _ = std::fs::remove_dir_all(d);
}
/// Amounts, dates and codes come out as they are in the CSV.
#[test]
fn csv_records_keep_their_text() {
    let dir = temporal("csv");
    let data = dir.join("cartas.csv");
    std::fs::write(&data, "Nombre;Importe;Fecha;CP\nAna;1.045,50 €;03/02/2026;08001\n").unwrap();
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.action(Action::Spell(spelling::Oo::Tools));
    b.action(c(Oc::Open));
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data)));
    b.wait();
    for i in 0..4 {
        b.action(c(Oc::Insert(i)));
    }
    b.action(c(Oc::Preview));
    assert!(seen(&b).contains("Ana1.045,50 €03/02/202608001"), "{}", seen(&b));
    // The buttons of the ribbon look at what their menus have.
    ribbon::in_test(true);
    b.paint();
    b.paint();
    let still = seen(&b);
    ribbon::in_test(false);
    assert!(still.contains("Ana1.045,50 €03/02/202608001"), "{still}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The preview has the lines that the merged document will have.
#[test]
fn the_preview_has_no_line_for_an_empty_field() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| {
        let s = e.write(s, "Hola", &[])?;
        let s = e.split(s)?;
        let s = e.insert_merge_field(s, "Piso")?;
        let s = e.split(s)?;
        let s = e.insert_merge_field(s, "Ciudad")?;
        let s = e.split(s)?;
        e.write(s, "Fin", &[])
    });
    let data = document::merge::Data::new_ones([["Piso", "Ciudad", "Otro"], ["", "Vigo", ""], ["3º", "Soria", ""], ["", "", "x"], ["", "Jaca", ""]].map(|r| r.map(String::from).to_vec()));
    let mut f = Fonts::default();
    let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
    let mut lines = |rows: &[usize]| {
        v.set_preview(&mut f, &data, rows).unwrap();
        let mut o: Vec<(i32, String)> = vec![];
        for t in &v.pages[0].texts {
            match o.last_mut().filter(|x| x.0 == t.y as i32) {
                Some(x) => x.1 += &t.shape.text,
                None => o.push((t.y as i32, t.shape.text.to_string())),
            }
        }
        o.into_iter().map(|x| x.1).collect::<Vec<_>>().join("|")
    };
    let seen = [&[0][..], &[1], &[2], &[1], &[0], &[3]].map(&mut lines);
    assert_eq!(seen, ["Hola|Vigo|Fin", "Hola|3º|Soria|Fin", "Hola|Fin", "Hola|3º|Soria|Fin", "Hola|Vigo|Fin", "Hola|Jaca|Fin"]);
    v.exit_preview();
    assert!(v.pages[0].texts.iter().any(|t| &*t.shape.text == "«Piso»"));
}

/// The address and the greeting take the columns that look like it, and all the letters go to the printer.
#[test]
fn address_greeting_and_print() {
    let dir = temporal("blocks");
    let data = dir.join("people.csv");
    std::fs::write(&data, "Nombre;Apellidos;Calle;CP;Ciudad\nAna;Paz;Real 1;36200;Vigo\nEva;Gil;Sol 2;42001;Soria\n").unwrap();
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.action(c(Oc::Open));
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data)));
    b.wait();
    // Labels and envelopes are offered with the same address.
    b.app.make(Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Labels)));
    b.paint();
    let shown = b.app.dialog.as_ref().unwrap().fields.values().any(|f| f.text == "«Nombre» «Apellidos»\n«Calle»\n«CP» «Ciudad»");
    assert!(shown);
    b.key(Key::Esc, false);
    // From the menus, and not only from the ribbon.
    use crate::ui::ribbon::parts::{part, Part};
    for a in [part(Part::Fields), part(Part::Address), part(Part::Greeting)] {
        assert!(b.app.menu_with(a).is_some(), "{a:?}");
    }
    b.app.make(part(Part::Address));
    b.key(Key::Enter, false);
    b.app.make(part(Part::Greeting));
    b.action(c(Oc::Preview));
    let s = seen(&b);
    assert!(s.contains("Ana Paz") && s.contains("Real 1") && s.contains("36200 Vigo") && s.contains("Estimado/a Ana Paz:"), "{s}");
    b.app.make(c(Oc::Print));
    b.wait();
    assert_eq!(b.app.tabs.len(), 2);
    assert!(b.app.tabs[1].title.starts_with("Combinado") && b.app.modal());
}

#[test]
fn find_a_recipient_and_shade_the_fields() {
    let dir = temporal("find");
    let data = dir.join("gente.csv");
    std::fs::write(&data, "Nombre;Ciudad\nAna;Vigo\nLuis;Soria\nEva;Vigo\nZoe;Jaca\n").unwrap();
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.key(Key::Char('a'), Mods::default(), Some("a"));
    b.paint();
    // Without the panel it opens it, and says what is missing.
    b.action(c(Oc::Find));
    assert!(b.app.dialog.is_none() && b.app.merge.as_ref().unwrap().note.is_some());
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data)));
    b.wait();
    b.action(c(Oc::Insert(0)));
    b.app.key(Key::Char('-'), Mods::default(), Some("-"));
    b.action(c(Oc::Insert(1)));
    b.action(c(Oc::Shade));
    let tints = |b: &mut Bench| {
        let v = vw(b);
        assert!(v.shades_merge());
        let mut o = vec![];
        v.pages.iter().for_each(|g| v.paint_forms(g, &mut o));
        o.iter().map(|x| if let Command::Overlay { w, .. } = x { *w } else { 0. }).collect::<Vec<_>>()
    };
    let wide = tints(&mut b);
    assert_eq!(wide.len(), 2);
    // Only on screen: it is not a change.
    let version = vw(&b).version();
    let find = |b: &mut Bench, s: &str| b.app.find_recipient(s);
    find(&mut b, "VIGO").unwrap();
    b.paint();
    assert_eq!(vw(&b).preview_row(), Some(0));
    // The values are shaded where they are now.
    let now = tints(&mut b);
    assert!(now.len() == 2 && now[0] < wide[0] && now[1] < wide[1], "{now:?} {wide:?}");
    find(&mut b, "vigo").unwrap();
    assert_eq!(vw(&b).preview_row(), Some(2));
    find(&mut b, "vigo").unwrap();
    assert_eq!(vw(&b).preview_row(), Some(0));
    find(&mut b, "jaca").unwrap();
    find(&mut b, "jaca").unwrap();
    assert_eq!(vw(&b).preview_row(), Some(3));
    assert!(b.app.merge.as_ref().unwrap().note.as_deref().unwrap().contains("jaca"));
    assert!(find(&mut b, "nadie").unwrap_err().contains("nadie") && find(&mut b, "").is_err());
    b.app.make(c(Oc::Toggle(1)));
    assert_ne!(find(&mut b, "Soria").unwrap_err(), find(&mut b, "nadie").unwrap_err());
    assert_eq!(vw(&b).version(), version);
    // From the dialog, which remembers it.
    b.action(c(Oc::Find));
    assert!(b.app.dialog.is_some());
    b.app.key(Key::Esc, Mods::default(), None);
    b.action(c(Oc::Preview));
    assert_eq!(tints(&mut b), wide);
    b.action(c(Oc::Shade));
    assert!(!vw(&b).shades_merge());
}

/// The preview fills in the notes, the headers and the footers too, and goes back to the fields.
#[test]
fn the_preview_has_the_data_in_headers_and_notes() {
    let dir = temporal("beside");
    let data = dir.join("gente.csv");
    std::fs::write(&data, "Nombre;Ciudad\nAna;Vigo\nLuis;Soria\n").unwrap();
    let mut e = document::edit::Editor::blank();
    let s = (e.start(), e.start());
    let s = e.insert_merge_field(s, "Nombre").unwrap();
    e.set_header_text(s, false, &document::edit::HeaderText { zones: ["Head:".into(), String::new(), String::new()], ..Default::default() }).unwrap();
    let mut heads = vec![];
    document::all_paragraphs(&e.doc, &mut |p| if p.text() == "Head:" { heads.push((p.id, p.logical().len() as u32)) });
    let (p, i) = heads[0];
    let at = document::edit::TextPos { p, i };
    e.insert_merge_field((at, at), "Ciudad").unwrap();
    let n = e.insert_note(s, false).unwrap();
    e.insert_merge_field(n, "Ciudad").unwrap();
    let doc = dir.join("carta.docx");
    std::fs::write(&doc, e.bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(doc);
    b.wait();
    b.click(300., 300.);
    b.action(c(Oc::Open));
    let id = b.app.tabs[0].id;
    b.action(c(Oc::Choose));
    b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data)));
    b.wait();
    b.action(c(Oc::Preview));
    let count = |b: &Bench, t: &str| seen(b).matches(t).count();
    assert_eq!((count(&b, "Ana"), count(&b, "Head:Vigo"), count(&b, "Vigo"), count(&b, "«")), (1, 1, 2, 0), "{}", seen(&b));
    b.action(c(Oc::Record(1)));
    assert_eq!((count(&b, "Luis"), count(&b, "Head:Soria"), count(&b, "Soria"), count(&b, "Vigo")), (1, 1, 2, 0), "{}", seen(&b));
    b.action(c(Oc::Preview));
    assert_eq!((count(&b, "«Nombre»"), count(&b, "«Ciudad»")), (1, 2), "{}", seen(&b));
}
