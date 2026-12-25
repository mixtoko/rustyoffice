use super::super::super::tests::Bench;
use super::*;

fn text(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_ascii_lowercase()) };
        b.app.key(k, Mods::default(), (c != '\n').then(|| c.to_string()).as_deref());
    }
}
fn vw(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!("not a document") };
    v
}
fn seen(b: &Bench) -> String {
    vw(b).pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect::<Vec<_>>().join("|")
}
fn act(b: &mut Bench, a: Act) {
    match a {
        // From its menu.
        Act::Open(o) => {
            b.action(if o == Open::Envelope { Action::InsertMenu } else { Action::FileMenu });
            b.action(Action::Dialog(a));
        }
        a => {
            b.app.make(Action::Dialog(a));
        }
    }
    b.paint();
}
fn set(b: &mut Bench, id: u8, s: &str) {
    b.app.dialog.as_mut().unwrap().set(id, s);
}
fn notice(b: &Bench) -> String {
    b.app.dialog.as_ref().and_then(|d| d.note.clone()).unwrap_or_default()
}

#[test]
fn envelope_of_the_document() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    text(&mut b, "Ana Gil");
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    act(&mut b, Act::Open(Open::Envelope));
    // The addressee is the selection; Enter adds a line instead of accepting.
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TO), "Ana Gil");
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    text(&mut b, "\nVigo");
    b.app.paste("\r\nSpain");
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TO), "Ana Gil\nVigo\nSpain");
    set(&mut b, FROM, "Luis");
    // Every size moves the positions; a wrong number is explained and nothing is lost.
    act(&mut b, Act::Choose(SIZE_ID, 4));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TO_X), mm(Envelope::positions(324., 229.).0 .0));
    let x = b.app.dialog.as_ref().unwrap().text(TO_X).to_string();
    set(&mut b, TO_X, "nada");
    act(&mut b, Act::Accept);
    assert!(notice(&b).contains("Destinatario"), "{}", notice(&b));
    set(&mut b, TO_X, &x);
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    assert!(b.app.dialog.is_none(), "{}", notice(&b));
    b.paint();
    assert_eq!(vw(&b).pages.len(), 2);
    let p = &vw(&b).pages[0];
    assert!((p.width - 918.4).abs() < 0.2 && (p.height - 649.1).abs() < 0.2, "{} {}", p.width, p.height);
    assert!(seen(&b).contains("Spain") && seen(&b).contains("Luis"));
    // Again: what it has, to change it. It is still one envelope.
    b.click(700., 500.);
    act(&mut b, Act::Open(Open::Envelope));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TO), "Ana Gil\nVigo\nSpain");
    set(&mut b, TO, "Eva");
    act(&mut b, Act::Choose(ORIENTATION, 1));
    act(&mut b, Act::Accept);
    b.paint();
    assert_eq!(vw(&b).pages.len(), 2);
    assert!(vw(&b).pages[0].height > vw(&b).pages[0].width);
    assert!(seen(&b).contains("Eva") && !seen(&b).contains("Spain"));
    // A document of its own, of a custom size.
    act(&mut b, Act::Open(Open::Envelope));
    act(&mut b, Act::Choose(WHERE, 1));
    act(&mut b, Act::Choose(SIZE_ID, ENVELOPES.len() as u16));
    set(&mut b, WIDTH, "200 mm");
    set(&mut b, HEIGHT_ID, "10");
    act(&mut b, Act::Choose(ORIENTATION, 0));
    act(&mut b, Act::Accept);
    b.wait();
    assert_eq!(b.app.tabs.len(), 2, "{}", notice(&b));
    assert!((vw(&b).pages[0].width - 200. / 25.4 * 72.).abs() < 0.2);
    // What was typed in the dialog is not lost by closing without a word.
    assert!(vw(&b).is_modified());
}

/// The fields are chosen from a list: the usual ones, or those of the file with the data.
#[test]
fn fields_from_a_list() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    act(&mut b, Act::Open(Open::Labels));
    act(&mut b, Act::Choose(FILL, 2));
    act(&mut b, Act::Choose(FIELD, 1));
    act(&mut b, Act::Choose(FIELD, 2));
    let first = b.app.dialog.as_ref().unwrap().text(TEXT).to_string();
    assert_eq!(first.matches('«').count(), 2, "{first}");
    // Enter goes on in the text, below.
    b.app.key(Key::Enter, Mods::default(), None);
    let dir = testdir::TempDir::new("labels-fields");
    let data = dir.join("people.csv");
    std::fs::write(&data, "Who;Town\nAna;Vigo\nLuis;Lugo\n").unwrap();
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::Files(tab, what)) = b.app.make(Action::Dialog(Act::Button(DATA))) else { panic!("asks for a file") };
    assert_eq!(tab, id);
    b.app.slides_files(tab, what, vec![data]);
    b.wait_for(|e| matches!(e, Event::Merge(crate::ui::mail_merge::Message::Names(..))));
    act(&mut b, Act::Choose(FIELD, 2));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXT), format!("{first}\n«Town»"));
    set(&mut b, TEXT, "«Who»\n«Town»");
    act(&mut b, Act::Accept);
    b.wait_for(|e| matches!(e, Event::Merge(crate::ui::mail_merge::Message::Data { .. })));
    b.paint();
    assert_eq!(b.app.merge_names(), ["Who", "Town"]);
    // One that is not data says so, and the list stays.
    act(&mut b, Act::Open(Open::Labels));
    act(&mut b, Act::Choose(FILL, 2));
    let Some(WindowCommand::Files(tab, what)) = b.app.make(Action::Dialog(Act::Button(DATA))) else { panic!("asks for a file") };
    b.app.slides_files(tab, what, vec![dir.join("none.csv")]);
    b.wait_for(|e| matches!(e, Event::Merge(crate::ui::mail_merge::Message::Names(..))));
    assert!(!notice(&b).is_empty());
    act(&mut b, Act::Choose(FIELD, 1));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXT), "«Who»");
    // Those of the document it was asked from go to the new one.
    let tabs = b.app.tabs.len();
    act(&mut b, Act::Accept);
    b.wait_for(|e| matches!(e, Event::Merge(crate::ui::mail_merge::Message::Data { .. })));
    assert_eq!((b.app.tabs.len(), b.app.merge_names()), (tabs + 1, vec!["Who".to_string(), "Town".to_string()]));
}

#[test]
fn labels_with_a_record_each() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    act(&mut b, Act::Open(Open::Labels));
    text(&mut b, "«Nombre»\n«Ciudad»");
    act(&mut b, Act::Choose(FILL, 2));
    b.paint();
    act(&mut b, Act::Accept);
    b.wait();
    b.paint();
    assert_eq!(b.app.tabs.len(), 2);
    assert_eq!(seen(&b).matches("«Nombre»").count(), 21);
    // The panel is open, waiting for the data.
    let id = b.app.tabs[1].id;
    assert_eq!(b.app.merge.as_ref().map(|p| p.of()), Some(id));
    let dir = testdir::TempDir::new("labels-merge");
    let data = dir.join("gente.csv");
    let rows: String = (1..=25).map(|i| format!("Persona{i}.;Ciudad{i}.\n")).collect();
    std::fs::write(&data, format!("Nombre;Ciudad\n{rows}")).unwrap();
    b.app.load_labels_data(document::merge::Origin { path: data, sheet: None });
    b.wait();
    // From the panel, the first label again on all of them: nothing changes.
    b.paint();
    b.action(Action::MailMerge(mail_merge::Oc::CopyLabel));
    b.paint();
    assert_eq!((seen(&b).matches("«Nombre»").count(), seen(&b).matches("«NEXT»").count()), (21, 20));
    b.action(Action::MailMerge(mail_merge::Oc::Preview));
    let s = seen(&b);
    assert!((1..=21).all(|i| s.contains(&format!("Persona{i}."))) && !s.contains("Persona22."), "{s}");
    // The preview follows the record.
    b.app.make(Action::MailMerge(mail_merge::Oc::Record(5)));
    b.paint();
    let s = seen(&b);
    assert!(!s.contains("Persona1.") && s.contains("Persona25."), "{s}");
    b.action(Action::MailMerge(mail_merge::Oc::Generate(mail_merge::What::Document)));
    b.wait();
    b.paint();
    assert_eq!(vw(&b).pages.len(), 2);
    let s = seen(&b);
    assert!((1..=25).all(|i| s.matches(&format!("Persona{i}.")).count() == 1) && !s.contains('«'), "{s}");
}

#[test]
fn custom_sheet_and_cards() {
    // Without any document open.
    let mut b = Bench::new();
    act(&mut b, Act::Open(Open::Labels));
    b.paint();
    act(&mut b, Act::Choose(SHEET, LABELS.len() as u16));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(COLS), "3");
    set(&mut b, COLS, "9");
    set(&mut b, TEXT, "hola");
    act(&mut b, Act::Accept);
    assert!(notice(&b).contains("ancho"), "{}", notice(&b));
    set(&mut b, COLS, "2");
    act(&mut b, Act::Choose(FILL, 1));
    set(&mut b, FILL_ROW, "2");
    act(&mut b, Act::Accept);
    b.wait();
    b.paint();
    assert_eq!(seen(&b).matches("hola").count(), 1);
    act(&mut b, Act::Open(Open::Cards));
    set(&mut b, CARD, "Ana Gil");
    set(&mut b, CARD + 5, "ana@example.com");
    act(&mut b, Act::Accept);
    b.wait();
    b.paint();
    assert_eq!(b.app.tabs.len(), 2);
    assert_eq!((seen(&b).matches("Ana| |Gil").count(), vw(&b).pages.len()), (10, 1), "{}", seen(&b));
}

#[test]
fn custom_sheet_in_the_settings() {
    let (letter, s) = custom_sheet("1;2;5;101.6;50.8;4;12.7;4.8;0").unwrap();
    assert!(letter && s.paper == LETTER && s.cols == 2 && (s.pitch.0 - 106.4).abs() < 1e-9);
    assert!(custom_sheet("1;2").is_none() && custom_sheet("0;a;5;1;1;1;1;1;1").is_none() && custom_sheet("0;NaN;5;1;1;1;1;1;1").is_none());
}
