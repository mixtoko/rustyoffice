use super::super::tests::Bench;
use super::*;
use crate::lang::set_global;

const APPS: [fn(&mut App); 4] = [App::new_document, App::new_workbook, App::new_presentation, App::new_drawing];

fn bench(k: usize) -> Bench {
    let mut b = Bench::new();
    APPS[k](&mut b.app);
    b.wait();
    b.paint();
    b
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        b.paint();
    }
}
fn shown(b: &Bench) -> String {
    let g = b.app.shared.guide.open.as_ref().expect("the guide");
    g.chosen().map_or(String::new(), |i| g.topics.borrow()[i].title.clone())
}

/// Every order the topics name is in the menus of their programs, and every text in braces is
/// one of the interface, in every language.
#[test]
fn orders_and_texts_exist() {
    let mut wrong = vec![];
    for l in Lang::ALL {
        set_global(l);
        let t = texts(l).unwrap();
        for s in t.0.lines() {
            let s = s.split('\t').next().unwrap();
            for k in keys(s) {
                let known = match k.strip_prefix('=') {
                    Some(n) => ::spreadsheet::catalog::by_en_name(n).is_some(),
                    None => lang::is_known(k) || lang::is_known(&format!("     {k}")),
                };
                assert!(known, "{l:?}: {{{k}}} is not a text of the interface: {s}");
            }
        }
        for (k, (kind, name, _)) in KINDS.iter().enumerate() {
            let mut on = false;
            let mut paths = 0;
            for s in t.0.lines() {
                if let Some(v) = s.strip_prefix("= ") {
                    on = v.split(' ').any(|x| x == *name);
                } else if let Some((_, path)) = s.split_once('\t').filter(|_| on) {
                    if super::super::menus::find(*kind, path).is_none() {
                        wrong.push(format!("{l:?} {name}: no order is at {path}"));
                    }
                    paths += 1;
                }
            }
            let v = topics(k, &t);
            assert!((12..=45).contains(&v.len()), "{name}: {}", v.len());
            assert_eq!(v.iter().flat_map(|t| &t.steps).filter(|s| s.order.is_some()).count(), paths);
            for t in &v {
                assert!((1..=6).contains(&t.steps.len()), "{l:?} {}", t.title);
                assert!(!t.title.contains(['{', '|']) && t.steps.iter().all(|s| !s.text.contains(['{', '}', '\t'])), "{l:?} {}", t.title);
            }
        }
    }
    set_global(Lang::Es);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
/// The languages say the same, line by line.
#[test]
fn languages_match() {
    let spanish = texts(Lang::Es).unwrap().0;
    let own: Vec<&str> = spanish.lines().map(|l| l.split('\t').next().unwrap()).filter(|l| !l.is_empty()).collect();
    for l in Lang::ALL.into_iter().filter(|l| *l != Lang::Es) {
        let t = texts(l).unwrap().1.unwrap();
        for (i, (s, es)) in t.lines().zip(&own).enumerate() {
            let mark = |s: &str| s.get(..2).filter(|m| ["= ", "* "].contains(m)).map(String::from);
            assert_eq!(mark(s), mark(es), "{l:?}, line {i}: {s} | {es}");
            let bare = |s: &str| s.split_once(" | ").map_or(s.to_string(), |p| p.0.to_string());
            assert_eq!(keys(&bare(s)).count(), keys(&bare(es)).count(), "{l:?}, line {i}: {s} | {es}");
            assert!(!s.contains('\t'), "{l:?}: {s}");
        }
        assert_eq!(t.lines().count(), own.len(), "{l:?}");
    }
}
#[test]
fn f1_finds_and_does() {
    let mut b = bench(0);
    b.key(Key::F1, false);
    assert_eq!(shown(&b), "Abrir y guardar");
    // By its title, by the name LibreOffice gives it and by what its steps say.
    write(&mut b, "horizontal");
    assert_eq!(shown(&b), "Poner una página en horizontal");
    b.app.dialog.as_mut().unwrap().set(SEARCH, "");
    write(&mut b, "correspondencia");
    assert_eq!(shown(&b), "Hacer cartas para muchas personas");
    b.app.dialog.as_mut().unwrap().set(SEARCH, "");
    write(&mut b, "salto de columna");
    assert_eq!(shown(&b), "Escribir en columnas");
    // Enter goes to the first order, Down to the next, and Enter does it.
    b.key(Key::Enter, false);
    b.key(Key::Down, false);
    assert_eq!(b.app.dialog.as_ref().unwrap().focus, STEPS + 1);
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none() && b.app.shared.guide.open.is_none(), "nothing stays in memory");
    assert!(b.app.tabs[0].is_modified(), "the break is there");
    // It opens where it was left.
    b.key(Key::F1, false);
    assert_eq!(shown(&b), "Escribir en columnas");
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none() && b.app.shared.guide.open.is_none());
}
#[test]
fn keyboard_goes_everywhere() {
    let mut b = bench(1);
    b.key(Key::F1, false);
    let focus = |b: &Bench| b.app.dialog.as_ref().unwrap().focus;
    assert_eq!(focus(&b), SEARCH);
    b.key(Key::Down, false);
    assert_eq!((focus(&b), shown(&b).as_str()), (LIST, "Abrir y guardar"));
    b.key(Key::Down, false);
    assert_eq!(shown(&b), "Deshacer un error");
    b.key(Key::PageDown, false);
    b.key(Key::Up, false);
    b.key(Key::PageUp, false);
    b.key(Key::Up, false);
    assert_eq!(focus(&b), SEARCH);
    // Typing in the list goes on looking.
    b.key(Key::Down, false);
    write(&mut b, "pdf");
    assert_eq!((focus(&b), shown(&b).as_str()), (SEARCH, "Guardar como PDF"));
    // Another program: its topics are read, its orders are not done here.
    b.app.dialog_action(Act::Choose(TABS, 0));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(SEARCH, "");
    b.paint();
    assert_eq!(shown(&b), "Abrir y guardar");
    b.app.dialog_action(Act::Button(STEPS));
    assert_eq!(b.app.dialog.as_ref().unwrap().note.as_deref(), Some("Abre antes un documento de RustyWriter"));
    b.app.dialog.as_mut().unwrap().set(SEARCH, "zzzz");
    b.paint();
    assert_eq!(shown(&b), "");
    b.key(Key::Enter, false);
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none());
}
/// Over a dialog it is only read, and the dialog is still there when it closes.
#[test]
fn over_a_dialog() {
    let mut b = bench(1);
    b.action(Action::Dialog(Act::Open(dialog::Open::Format)));
    let title = b.app.dialog.as_ref().unwrap().access_title();
    b.key(Key::F1, false);
    assert_eq!(shown(&b), "Abrir y guardar");
    b.key(Key::Enter, false);
    b.key(Key::Enter, false);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some() && b.app.shared.chosen.is_none());
    b.key(Key::Esc, false);
    assert_eq!(b.app.dialog.as_ref().unwrap().access_title(), title);
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none());
}
/// Without a document it opens too, with the topics of the program.
#[test]
fn without_a_document() {
    let mut b = Bench::new();
    b.app.suite.component = Component::Calc;
    b.paint();
    b.key(Key::F1, false);
    assert_eq!(shown(&b), "Abrir y guardar");
    b.key(Key::Enter, false);
    b.key(Key::Enter, false);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
}
/// `docs/guide.md` and `docs/guide.es.md` say the same as the program, with the keys of each
/// order. `tools/guide.sh` writes them.
#[test]
fn documentation_is_up_to_date() {
    for (l, file, all, head) in [
        (Lang::En, "guide.md", "Every program", include_str!("head.en.md")),
        (Lang::Es, "guide.es.md", "Todos los programas", include_str!("head.es.md")),
    ] {
        set_global(l);
        // The names of the functions are those of the regional settings.
        ooxml::regional::set_for_thread(Some(if l == Lang::En { ooxml::regional::Regional::EnUs } else { ooxml::regional::Regional::EsEs }));
        let t = texts(l).unwrap();
        let mut o = head.replace("\r\n", "\n");
        let every: Vec<Vec<Topic>> = (0..KINDS.len()).map(|k| topics(k, &t)).collect();
        let common = |t: &Topic| every.iter().all(|v| v.iter().any(|x| x.title == t.title));
        // What is the same in the four programs goes once, before them.
        for k in (0..=KINDS.len()).rev().take(1).chain(0..KINDS.len()) {
            o += &format!("\n## {}\n", KINDS.get(k).map_or(all, |k| k.2.name()));
            let b = bench(k % KINDS.len());
            b.app.key_set.set(Some(crate::ui::keys::Set::Usual));
            for t in every.get(k).unwrap_or(&every[0]).iter().filter(|t| common(t) == (k == KINDS.len())) {
                o += &format!("\n### {}\n\n", t.title);
                for (i, s) in t.steps.iter().enumerate() {
                    let path = s.order.as_ref().map_or(String::new(), |o| match lang::shortcut(b.app.keys_of(o.action)) {
                        k if k.is_empty() => format!("**{}**", o.path),
                        k => format!("**{}** ({k})", o.path),
                    });
                    o += &format!("{}. {}\n", i + 1, [s.text.as_str(), &path].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "));
                }
            }
        }
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(file);
        if std::env::var_os("RUSTYOFFICE_WRITE_GUIDE").is_some() {
            std::fs::write(&p, &o).unwrap();
        }
        let now = std::fs::read_to_string(&p).unwrap_or_default().replace("\r\n", "\n");
        assert!(now == o, "docs/{file} is behind the guide: run tools/guide.sh");
    }
    ooxml::regional::set_for_thread(None);
    set_global(Lang::Es);
}

// ---------- Every topic, followed ----------

/// What there is before following a topic: something to work on, and what the steps ask to choose.
fn ready_for(kind: usize, title: &str) -> Bench {
    use super::super::impress::{Op, OpX};
    let mut b = bench(kind);
    match kind {
        0 => {
            b.app.paste("Uno\nDos palabras\n");
            if title.starts_with("Pasar texto") {
                b.app.make(Action::All);
            } else if title.contains("tabla") {
                b.app.make(Action::Table(2, 2));
            }
            if title.contains("datos") || title.contains("Pegar") || title.contains("horizontal") {
                b.app.make(Action::All);
            }
        }
        1 => {
            b.app.paste("Nombre\tImporte\nAna Ruiz\t10\nLuis Gil\t20\nAna Ruiz\t10\n");
            b.paint();
        }
        _ => {
            let shapes = if title.contains("formas") || title.contains("detrás") { 2 } else { 1 };
            for i in 0..shapes {
                b.app.make(Action::Impress(Op::Extra(OpX::Place(i))));
                b.paint();
                b.app.key(Key::Enter, Mods::default(), None);
                b.paint();
            }
            if !title.contains("traer") {
                b.app.make(Action::All);
            }
        }
    }
    b.paint();
    b
}
/// What needs a file or the mouse, or is in a dialog of its own: topic and step, tried by hand.
const BY_HAND: &[(&str, usize)] = &[("Rellenar un PDF", 2), ("Hacer cartas para muchas personas", 4), ("Rodear una imagen con texto", 1), ("Rodear una imagen con texto", 2), ("Escribir notas para quien presenta", 3), ("Poner un vídeo o música", 2), ("Mover varios objetos a la vez", 2), ("Meter una hoja de cálculo", 4), ("Cambiar la letra", 3), ("Cambiar el idioma o el tamaño del programa", 1)];
/// Whether a text of the interface is on screen or in the dialog that is open, looking in its
/// tabs and choosing from its lists as somebody following the step would.
fn there(b: &mut Bench, w: &str) -> bool {
    let sees = |b: &mut Bench| {
        lang::take_drawn();
        b.paint();
        lang::take_drawn().iter().any(|x| x.contains(w))
    };
    if sees(b) {
        return true;
    }
    let Some(d) = b.app.dialog.as_ref() else { return false };
    for c in d.access_controls().0.into_iter().filter(|c| matches!(c.kind, dialog::Ctl::Tabs | dialog::Ctl::Combo)) {
        for i in 0..c.options {
            b.app.dialog_action(Act::Choose(c.id, i as u16));
            if sees(b) {
                return true;
            }
        }
        b.app.dialog_action(Act::Choose(c.id, c.value as u16));
    }
    false
}
#[test]
fn every_topic_can_be_followed() {
    let t = texts(Lang::Es).unwrap();
    let mut bad = vec![];
    for k in 0..KINDS.len() {
        // The sentences as they are in the file, with what they name.
        let named = |s: &str| -> Vec<String> {
            t.0.lines().map(|l| l.split('\t').next().unwrap()).find(|l| filled(l, l, quoted) == s).map_or(vec![], |l| keys(l).filter(|k| !k.starts_with(['='])).map(word).collect())
        };
        for topic in topics(k, &t) {
            let mut b = ready_for(k, &topic.title);
            for (i, s) in topic.steps.iter().enumerate() {
                if BY_HAND.contains(&(topic.title.as_str(), i + 1)) {
                    continue;
                }
                if b.app.show.is_some() {
                    b.app.key(Key::Esc, Mods::default(), None);
                }
                let place = format!("{} | {} | {}", KINDS[k].1, topic.title, i + 1);
                let done = s.order.as_ref().map(|o| (o, b.app.ready(o.menu, o.action)));
                match done {
                    Some((o, None)) => bad.push(format!("{place}: {} cannot be done", o.path)),
                    Some((_, Some(a))) => {
                        (b.app.menu, b.app.dialog, b.app.prompt) = (None, None, None);
                        b.app.menu_pos = (20., 60.);
                        b.app.make(a);
                        b.paint();
                    }
                    None => {}
                }
                for w in named(&s.text) {
                    if !there(&mut b, &w) {
                        bad.push(format!("{place}: «{w}» is not there"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// What a topic promises has to be what its order and its buttons leave: the number of the pages in
/// the footer, and not in the text, and the letterhead on the first page alone.
#[test]
fn headers_and_footers_end_where_the_guide_says() {
    let t = texts(Lang::Es).unwrap();
    let all = topics(0, &t);
    let begin = |title: &str| -> Bench {
        let topic = all.iter().find(|x| x.title == title).unwrap();
        let orders: Vec<_> = topic.steps.iter().filter_map(|s| s.order.as_ref()).collect();
        assert_eq!(orders.len(), 1, "{title}: all of it is in one dialog");
        let mut b = bench(0);
        write(&mut b, "Texto");
        let a = b.app.ready(orders[0].menu, orders[0].action).unwrap();
        b.app.make(a);
        b.paint();
        b
    };
    // «Páginas», «Primera página diferente» and the tabs of the dialog.
    const PAGES: Act = Act::Button(11);
    const FIRST: Act = Act::Toggle(4);
    const FIRST_PAGE: Act = Act::Choose(7, 1);
    // The text of the document, and each header or footer with the pages it is for.
    let end = |mut b: Bench| -> (String, Vec<(String, String)>) {
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let k = b.app.current;
        let mut p = ::ooxml::Package::from_bytes(b.app.tabs[k].bytes().unwrap()).unwrap();
        let mut part = |n: &str| String::from_utf8(p.part(n).unwrap()).unwrap();
        let (body, rels) = (part("word/document.xml"), part("word/_rels/document.xml.rels"));
        let after = |s: &str, k: &str| s.split_once(k).and_then(|x| x.1.split_once('"')).map(|x| x.0.to_string()).unwrap();
        let stories = body
            .split('<')
            .filter(|e| e.starts_with("w:headerReference") || e.starts_with("w:footerReference"))
            .map(|e| {
                let id = format!("Id=\"{}\"", after(e, "r:id=\""));
                let rel = rels.split('<').find(|r| r.contains(&id)).unwrap();
                (after(e, "w:type=\""), part(after(rel, "Target=\"").trim_start_matches('/')))
            })
            .collect();
        (body, stories)
    };

    let mut b = begin("Numerar las páginas");
    b.app.dialog_action(PAGES);
    let (body, stories) = end(b);
    assert!(body.contains("Texto") && !body.contains("PAGE"), "{body}");
    assert!(matches!(&stories[..], [(k, x)] if k == "default" && x.contains("PAGE") && x.contains("NUMPAGES")), "{stories:?}");

    let mut b = begin("Poner un membrete");
    b.app.dialog_action(FIRST);
    b.app.dialog_action(FIRST_PAGE);
    b.app.dialog.as_mut().unwrap().set(1, "Mi empresa");
    let (body, stories) = end(b);
    assert!(body.contains("titlePg"));
    let on: Vec<&str> = stories.iter().filter(|s| s.1.contains("Mi empresa")).map(|s| s.0.as_str()).collect();
    assert_eq!(on, ["first"], "{stories:?}");
}
