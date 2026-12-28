use super::super::tests::Bench;
use super::*;
use crate::ui::shared::{files::Op, Cmd};
use ::document::{Paragraph, RunContent};
use ::presentation::edit::{OutlineSlide, ParaFormat, TextFormat};

/// Three slides: with rich notes, without them, and without a title.
fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.load_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    e.set_outline(0, &OutlineSlide { title: Some("La célula & <más>".into()), body: None }, false).unwrap();
    e.set_outline(1, &OutlineSlide { title: Some("Sin notas".into()), body: None }, false).unwrap();
    e.set_notes(0, "Hola a todos\nuno\ndos\ndentro\ntres\nfin").unwrap();
    e.format_notes(0, 0..4, &TextFormat::Bold(true)).unwrap();
    e.format_note_lines(0, 13..20, ParaFormat::Bullet(2)).unwrap();
    e.format_note_lines(0, 28..32, ParaFormat::Bullet(2)).unwrap();
    e.format_note_lines(0, 21..27, ParaFormat::Bullet(1)).unwrap();
    e.format_note_lines(0, 21..27, ParaFormat::Level(1)).unwrap();
    e.set_notes(2, "Preguntas\tal final").unwrap();
    b.paint();
    b
}
fn paragraphs(b: &mut Bench) -> Vec<Paragraph> {
    let Some(View::Word(w)) = b.app.view() else { panic!("a document") };
    let mut v = vec![];
    document::paragraphs(&w.document().unwrap().sections[0].blocks, &mut |p| v.push(p.clone()));
    v
}
fn run(b: &mut Bench, pictures: bool) {
    b.app.make(Action::Shared(Cmd::File(Op::NotesToText(pictures))));
    b.wait();
    b.paint();
}

#[test]
fn what_is_to_be_said() {
    let mut b = bench();
    run(&mut b, false);
    assert_eq!(b.app.tabs.len(), 2);
    assert!(b.app.tabs[1].path.as_os_str().is_empty(), "it is a new one");
    let v = paragraphs(&mut b);
    let title = format!("{} 3", crate::lang::tr("Diapositiva {}").replace(" {}", ""));
    assert_eq!(v.iter().map(|p| p.logical()).collect::<Vec<_>>(), ["1. La célula & <más>", "Hola a todos", "uno", "dos", "dentro", "tres", "fin", &title, "Preguntas\tal final"]);
    assert_eq!((v[0].prop.outline, v[7].prop.outline), (Some(0), Some(0)));
    let bold: String = v[1].chunks.iter().filter(|c| c.prop.bold).filter_map(|c| if let RunContent::Text(t) = &c.content { Some(t.as_str()) } else { None }).collect();
    assert_eq!(bold, "Hola");
    // The numbers go on after the bullet inside the second.
    let lists: Vec<_> = v[1..7].iter().map(|p| p.prop.num).collect();
    assert!(lists[0].is_none() && lists[5].is_none() && lists[1] == lists[2] && lists[1] == lists[4] && lists[3] != lists[1], "{lists:?}");
    assert_eq!((lists[1].unwrap().1, lists[3]), (0, Some((1, 1))));
}
#[test]
fn each_slide_with_its_picture() {
    let mut b = bench();
    run(&mut b, true);
    assert_eq!(b.app.tabs.len(), 2, "{:?}", b.app.tabs[0].note);
    assert!(b.app.tabs[0].filming.is_none() && b.app.tabs[0].conversion.is_none());
    let v = paragraphs(&mut b);
    let pictures = v.iter().filter(|p| p.chunks.iter().any(|c| matches!(c.content, RunContent::Object(_)))).count();
    assert_eq!(pictures, 3);
    assert!(v.iter().any(|p| p.logical() == "2. Sin notas"));
}
#[test]
fn without_notes_there_is_nothing_to_say() {
    let mut b = Bench::new();
    b.app.new_presentation();
    run(&mut b, false);
    assert_eq!(b.app.tabs.len(), 1);
    assert!(b.app.tabs[0].note.is_some());
}
#[test]
fn it_can_be_stopped() {
    let mut b = bench();
    b.app.make(Action::Shared(Cmd::File(Op::NotesToText(true))));
    b.app.make(Action::Cancel);
    b.wait();
    assert_eq!(b.app.tabs.len(), 1);
    assert!(b.app.tabs[0].filming.is_none());
}
#[test]
fn kinds_of_numbers() {
    assert_eq!([numbers("arabicPeriod"), numbers("alphaLcParenR"), numbers("romanUcPeriod")], [("decimal", '.'), ("lowerLetter", ')'), ("upperRoman", '.')]);
}
