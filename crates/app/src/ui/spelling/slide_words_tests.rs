use super::*;
use crate::ui::tests::Bench;
use crate::ui::writer_layout::dialog::Value;
use crate::ui::writer_layout::{tools::Tool, Am};
use crate::word_view::spelling::tests::dictionary;

const SPANISH: &str = "es-ES";
const ENGLISH: &str = "en-US";

/// A slide with a text being written, and dictionaries of two languages.
fn bench(text: &str) -> Bench {
    let mut b = Bench::new();
    {
        let mut r = b.app.spell.rev.lock().unwrap();
        r.with_dictionary(SPANISH, dictionary());
        r.with_dictionary(ENGLISH, ::spellcheck::Dictionary::from_strs("SET UTF-8\n", "4\nhouse\nworld\nthe\nhello\n").unwrap());
    }
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    let v = b.app.slides().unwrap();
    let f = v.shapes()[0].clone();
    let c = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
    b.click(c.0, c.1);
    b.type_text(text);
    b
}
fn wrong(b: &mut Bench) -> Vec<(String, String)> {
    b.paint();
    let (v, f) = b.app.slides_and_fonts().unwrap();
    let page = v.edited_page(f).unwrap();
    v.misspellings.from_page(v.current, &page).unwrap().iter().map(|e| (e.word.clone(), e.lang.clone())).collect()
}
fn choose(b: &mut Bench, from: BodyPos, to: BodyPos) {
    let t = b.app.slides().unwrap().text.as_mut().unwrap();
    (t.anchor, t.cur) = (from, to);
}
fn speak(b: &mut Bench, tag: &str) {
    let l = crate::ui::writer_layout::tools::languages(&::spellcheck::available()).iter().position(|l| l == tag);
    let i = match tag {
        "" => 0,
        "zxx" => 1,
        _ => l.unwrap() as u8 + 2,
    };
    b.action(Action::WriterLayout(Am::Tool(Tool::LanguageMenu)));
    b.action(Action::WriterLayout(Am::Tool(Tool::Language(i))));
}
fn xml(b: &mut Bench, part: &str) -> String {
    let bytes = b.app.slides().unwrap().bytes_while_typing().unwrap();
    String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part(part).unwrap()).unwrap()
}
fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|x| (x.0.into(), x.1.into())).collect()
}

#[test]
fn each_text_in_its_language() {
    let mut b = bench("hola casaa house world ");
    assert_eq!(wrong(&mut b), pairs(&[("casaa", SPANISH), ("house", SPANISH), ("world", SPANISH)]));
    let at = |i| BodyPos { p: 0, i };
    choose(&mut b, at(11), at(22));
    speak(&mut b, ENGLISH);
    assert_eq!(wrong(&mut b), pairs(&[("casaa", SPANISH)]));
    assert_eq!(b.app.slide_language(), Some(document::lang::number(ENGLISH)));
    // It is what the letters say too, and is saved.
    assert_eq!(b.app.letters_now().unwrap().lang, Some(document::lang::number(ENGLISH)));
    let x = xml(&mut b, "ppt/slides/slide1.xml");
    assert_eq!(x.matches("lang=\"en-US\"").count(), 1, "{x}");
    // What is typed after it goes on in it.
    choose(&mut b, at(22), at(22));
    b.type_text(" hello casa ");
    assert_eq!(wrong(&mut b), pairs(&[("casaa", SPANISH), ("casa", ENGLISH)]));
    // One for all goes over them.
    b.app.choose_lang(Some(ENGLISH.into()));
    assert_eq!(wrong(&mut b).len(), 3);
    b.app.choose_lang(None);
    // Nothing chosen: the paragraph, and the cursor stays.
    speak(&mut b, "zxx");
    assert_eq!(wrong(&mut b), []);
    let t = b.app.slides().unwrap().text.clone().unwrap();
    assert!(t.cur == t.anchor && t.cur.i > 22, "{:?}", t.cur);
    assert!(xml(&mut b, "ppt/slides/slide1.xml").contains("noProof=\"1\""));
    b.action(Action::Undo);
    assert_eq!(wrong(&mut b), pairs(&[("casaa", SPANISH), ("casa", ENGLISH)]));
    // That of the document.
    speak(&mut b, "");
    assert_eq!(wrong(&mut b).iter().filter(|w| w.1 == SPANISH).count(), 4);
    assert_eq!(b.app.slide_language(), Some(UNSPECIFIED));
}

#[test]
fn undone_the_cursor_stays_where_it_was() {
    let mut b = bench("hola casaa house world");
    let at = BodyPos { p: 0, i: 6 };
    choose(&mut b, at, at);
    speak(&mut b, ENGLISH);
    for a in [Action::Undo, Action::Redo, Action::Undo] {
        b.app.make(a);
        let t = b.app.slides().unwrap().text.clone().unwrap();
        assert_eq!((t.anchor, t.cur), (at, at));
    }
    // What the user had chosen is still chosen.
    let to = BodyPos { p: 0, i: 10 };
    choose(&mut b, at, to);
    speak(&mut b, ENGLISH);
    b.app.make(Action::Undo);
    let t = b.app.slides().unwrap().text.clone().unwrap();
    assert_eq!((t.anchor, t.cur), (at, to));
}

#[test]
fn a_shape_and_the_notes() {
    let mut b = bench("house casaa ");
    b.key(Key::Esc, false);
    assert!(b.app.slides().unwrap().text.is_none() && !b.app.slides().unwrap().sel.is_empty());
    speak(&mut b, ENGLISH);
    assert_eq!(wrong(&mut b), pairs(&[("casaa", ENGLISH)]));
    b.app.slides().unwrap().sel.clear();
    // Nothing to give a language to.
    b.action(Action::WriterLayout(Am::Tool(Tool::LanguageMenu)));
    assert!(b.app.menu.is_none());
    let n = b.app.slides().unwrap().position.notes;
    b.click(n[0] + 30., n[1] + 20.);
    b.type_text("hola casa\nhouse casaa ");
    let seen = |b: &mut Bench| {
        b.paint();
        b.app.spell.seen.iter().map(|v| v.2.clone()).collect::<Vec<_>>()
    };
    assert_eq!(seen(&mut b), ["house", "casaa"]);
    b.action(Action::WriterLayout(Am::Tool(Tool::LanguageMenu)));
    assert!(b.app.menu.is_some());
    speak(&mut b, ENGLISH);
    assert_eq!(seen(&mut b), ["casaa"]);
    assert_eq!(b.app.slide_language(), Some(document::lang::number(ENGLISH)));
    let place = b.app.spell.seen[0].0;
    let lang = b.app.other_word_at(place[0] + 1., place[1] + 1.).unwrap().2;
    assert_eq!(lang, ENGLISH);
    speak(&mut b, "zxx");
    assert_eq!(seen(&mut b), [""; 0]);
}

#[test]
fn synonyms_in_a_slide_and_its_notes() {
    let dir = testdir::TempDir::new("slide-thesaurus");
    std::fs::create_dir_all(&dir).unwrap();
    let (idx, dat) = ::spellcheck::thesaurus::write_files(&dir, "th_yy", &[("mundo", &[("(sust.)", &["orbe", "planeta"])])]).unwrap();
    ::spellcheck::thesaurus::install(SPANISH, ::spellcheck::thesaurus::Thesaurus::open(&idx, &dat).unwrap());
    let ctrl = Mods { ctrl: true, ..Default::default() };
    let mut b = bench("Hola Mundo");
    speak(&mut b, SPANISH);
    let second = |b: &mut Bench| {
        let note = b.app.tabs[b.app.current].note.clone();
        let d = b.app.writer_layout.dialog.as_mut().unwrap_or_else(|| panic!("{note:?}"));
        let Some((_, Value::Choose(x, v))) = d.fields.get_mut(1) else { panic!() };
        *x = 1;
        let v = v.clone();
        b.paint();
        b.app.make(Action::WriterLayout(Am::Accept));
        assert!(b.app.writer_layout.dialog.is_none());
        v
    };
    b.app.key(Key::F7, ctrl, None);
    assert_eq!(second(&mut b), ["Orbe", "Planeta"]);
    let text = |b: &mut Bench| {
        let v = b.app.slides().unwrap();
        let body = v.shapes()[0].text.as_ref().unwrap().body;
        v.editor.as_mut().unwrap().logical(0, body, 0)
    };
    assert_eq!(text(&mut b), "Hola Planeta");
    b.action(Action::Undo);
    assert_eq!(text(&mut b), "Hola Mundo");
    b.key(Key::Esc, false);
    let n = b.app.slides().unwrap().position.notes;
    b.click(n[0] + 30., n[1] + 20.);
    b.type_text("el mundo");
    speak(&mut b, SPANISH);
    b.app.key(Key::F7, ctrl, None);
    assert_eq!(second(&mut b), ["orbe", "planeta"]);
    assert_eq!(b.app.slides().unwrap().notes_of(0), "el planeta");
}

/// The language and what is done to the letters go in the same place of the file: one does not take the other out.
#[test]
fn with_the_other_formats_of_the_letters() {
    use crate::ui::letters::Change;
    let mut b = bench("hola house ");
    let at = |i| BodyPos { p: 0, i };
    choose(&mut b, at(5), at(10));
    let n = document::lang::number;
    b.app.change_letters(&[Change::Outline(true), Change::Language(n(ENGLISH)), Change::Shadow(true), Change::Opacity(40, None)]);
    let look = |b: &mut Bench| {
        let l = b.app.letters_now().unwrap();
        (l.lang, l.fx.map(|x| (x.outline, x.shadow, x.opacity)))
    };
    assert_eq!(look(&mut b), (Some(n(ENGLISH)), Some((true, true, 40))));
    assert_eq!(wrong(&mut b), []);
    let x = xml(&mut b, "ppt/slides/slide1.xml");
    assert_eq!(x.matches("lang=\"en-US\"").count(), 1, "{x}");
    b.app.change_letters(&[Change::Outline(false), Change::Opacity(100, None)]);
    assert_eq!(look(&mut b), (Some(n(ENGLISH)), Some((false, true, 100))));
    speak(&mut b, "zxx");
    assert_eq!(look(&mut b), (Some(document::lang::NO_PROOFING), Some((false, true, 100))));
}

/// Where a stretch ends the next one starts, and past the last one it is the language of all.
#[test]
fn each_letter_in_its_stretch() {
    let s = crate::sheet_view::spelling::SheetMisspellings::default();
    let n = document::lang::number;
    let v = [(3, n("en-US")), (3, n("fr-FR")), (7, n("de-DE"))];
    let codes: Vec<String> = [0, 2, 3, 6, 7].iter().map(|i| s.code_at(*i, &v)).collect();
    assert_eq!(codes, ["en-US", "en-US", "de-DE", "de-DE", &*s.code()]);
}
