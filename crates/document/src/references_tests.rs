//! Cross-references, table of contents options, citations and updating them all.
use crate::edit::*;
use crate::index_tests::{editor_with, p, part, texts};

fn at(p: u32, i: u32) -> Selection {
    (TextPos { p, i }, TextPos { p, i })
}
fn nth(e: &Editor, n: usize) -> u32 {
    (0..n).fold(e.start().p, |q, _| e.neighbor(q, 1).unwrap())
}
fn heading(level: u8, s: &str) -> String {
    format!("<w:p><w:pPr><w:outlineLvl w:val=\"{level}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>")
}
fn caption(n: u8, s: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">Figura </w:t></w:r><w:fldSimple w:instr=\" SEQ Figura \\* ARABIC \"><w:r><w:t>{n}</w:t></w:r></w:fldSimple><w:r><w:t>: {s}</w:t></w:r></w:p>")
}
fn count(s: &str, x: &str) -> usize {
    s.matches(x).count()
}

/// «b» alone says nothing outside its own item: it is «4.b» there, as in LibreOffice and Word.
#[test]
fn numbers_of_items_in_context() {
    let mut e = editor_with(&["uno", "dos", "sub a", "sub b", "fuera"].map(p).concat());
    let v: Vec<u32> = (0..5).map(|n| nth(&e, n)).collect();
    let all = |a: usize, b: usize| (TextPos { p: v[a], i: 0 }, TextPos { p: v[b], i: 1 });
    e.paragraphs_with(all(0, 3), &ParaFormat::List(Some(true))).unwrap();
    e.paragraphs_with(all(2, 3), &ParaFormat::Level(1)).unwrap();
    let b = e.reference_targets().into_iter().find(|t| t.text == "sub b").unwrap();
    // In the list to choose from too.
    assert_eq!(b.number, "2.b");
    for k in 0..5 {
        e.insert_cross_reference(at(v[k], 0), &b, RefShow::Number, true, &|_| None).unwrap();
    }
    e.insert_cross_reference(at(v[2], 0), &b, RefShow::FullNumber, true, &|_| None).unwrap();
    assert_eq!(texts(&e), ["2.buno", "bdos", "2.bbsub a", "bsub b", "2.bfuera"]);
    // In front, one more item: only those that name it change.
    let s = e.write(at(v[0], 0), "cero\n", &[]);
    assert!(s.is_ok());
    let s = e.split(at(v[1], 0)).unwrap();
    e.update_references(s, &|_| None).unwrap();
    assert_eq!(texts(&e).last().unwrap(), "3.bfuera");
}
#[test]
fn references_to_headings_follow_their_text_and_page() {
    let mut e = editor_with(&format!("{}{}", heading(0, "Datos previos"), p("Ver ")));
    let (h, q) = (nth(&e, 0), nth(&e, 1));
    let t = e.reference_targets();
    assert_eq!((t.len(), t[0].text.as_str(), &t[0].kind), (1, "Datos previos", &RefKind::Heading));
    let s = e.insert_cross_reference(at(q, 4), &t[0], RefShow::Text, true, &|_| Some(3)).unwrap();
    let s = e.write(s, " en la ", &[]).unwrap();
    e.insert_cross_reference(s, &t[0], RefShow::Page, true, &|_| Some(3)).unwrap();
    assert_eq!(texts(&e), ["Datos previos", "Ver Datos previos en la 3"]);
    // Both use the same hidden bookmark, which is not offered as one of the user's.
    let x = part(&mut e, "word/document.xml");
    assert_eq!((count(&x, "<w:bookmarkStart"), count(&x, "PAGEREF _Ref")), (1, 1), "{x}");
    assert!(e.bookmarks().is_empty());
    // A number it does not have.
    assert!(e.insert_cross_reference(at(q, 0), &t[0], RefShow::Number, true, &|_| None).is_err());
    // The heading changes and moves: everything is brought up to date in one step.
    e.write(at(h, 5), " muy", &[]).unwrap();
    let (_, u) = e.update_all(at(q, 0), &|_| Some(8)).unwrap();
    assert_eq!((u.fields, u.broken), (2, 0));
    assert_eq!(texts(&e)[1], "Ver Datos muy previos en la 8");
    e.undo(false);
    assert_eq!(texts(&e)[1], "Ver Datos previos en la 3");
    // Its heading gone, a reference keeps its text and it is said.
    e.undo(true);
    e.delete((TextPos { p: h, i: 0 }, TextPos { p: q, i: 0 })).unwrap();
    let start = e.start();
    let (_, u) = e.update_all((start, start), &|_| Some(1)).unwrap();
    assert_eq!((u.fields, u.broken), (0, 2));
    assert_eq!(texts(&e), ["Ver Datos muy previos en la 8"]);
}

#[test]
fn references_to_captions_notes_and_numbered_paragraphs() {
    let mut e = editor_with(&format!("{}{}{}{}", caption(1, "Mapa"), p("Uno"), p("Dos"), p("Ver ")));
    let (one, two, q) = (nth(&e, 1), nth(&e, 2), nth(&e, 3));
    e.paragraphs_with((TextPos { p: one, i: 0 }, TextPos { p: two, i: 0 }), &ParaFormat::List(Some(true))).unwrap();
    let n = e.insert_note(at(two, 3), false).unwrap();
    e.write(n, "la nota", &[]).unwrap();
    let t = e.reference_targets();
    let kinds: Vec<_> = t.iter().map(|t| (t.kind.clone(), t.number.as_str(), t.text.as_str())).collect();
    assert_eq!(kinds, [(RefKind::Caption("Figura".into()), "1", "Figura 1: Mapa"), (RefKind::Numbered, "1", "Uno"), (RefKind::Numbered, "2", "Dos"), (RefKind::Footnote, "1", "la nota")]);
    let page = |_: u32| Some(1);
    for (k, show, want) in [(0, RefShow::Label, "Figura 1"), (0, RefShow::CaptionText, "Mapa"), (0, RefShow::Number, "1"), (0, RefShow::Text, "Figura 1: Mapa"), (2, RefShow::Number, "2"), (3, RefShow::Number, "1"), (3, RefShow::Page, "1")] {
        let before = e.logical(q);
        e.insert_cross_reference(at(q, e.len(q)), &t[k], show, true, &page).unwrap();
        assert_eq!(e.logical(q), format!("{before}{want}"), "{show:?}");
        e.undo(false);
        assert_eq!(e.logical(q), before);
    }
    e.insert_cross_reference(at(q, 4), &t[0], RefShow::Label, true, &page).unwrap();
    e.insert_cross_reference(at(q, 0), &t[3], RefShow::Number, false, &page).unwrap();
    e.insert_cross_reference(at(q, 0), &t[2], RefShow::Number, true, &page).unwrap();
    assert_eq!(e.logical(q), "21Ver Figura 1");
    // Another caption and another item before: all of them count one more.
    let first = nth(&e, 0);
    e.split(at(one, 3)).unwrap();
    e.insert_caption(at(first, 0), "Figura", "Plano").unwrap();
    let c = nth(&e, 1);
    let _ = c;
    let (_, u) = e.update_all(at(q, 0), &page).unwrap();
    assert_eq!(e.logical(q), "31Ver Figura 1", "{u:?}");
    // It survives saving and opening.
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    let s = e.start();
    let (_, u) = e.update_all((s, s), &page).unwrap();
    assert_eq!((u.fields, u.broken), (0, 0));
}

#[test]
fn table_of_contents_options() {
    let mut e = editor_with(&format!("{}{}{}{}", heading(0, "Uno"), heading(1, "Dos"), heading(2, "Tres"), p("Texto")));
    let q = nth(&e, 3);
    let o = TocOptions { title: "Contenido".into(), levels: 2, leader: Some('-'), links: false, pages: true, styles: vec![], marks: None, ..Default::default() };
    e.put_toc(at(q, 0), &o, &|_| Some(4)).unwrap();
    assert_eq!(texts(&e)[3..6], ["Contenido", "Uno\t4", "Dos\t4"]);
    assert_eq!(e.toc_options().unwrap(), o);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("TOC \\o &quot;1-2&quot; \\z \\u") && x.contains("w:leader=\"hyphen\"") && !x.contains("<w:hyperlink"), "{x}");
    // Updating keeps them; changing them, too.
    e.update_all(at(q, 0), &|_| Some(5)).unwrap();
    assert_eq!(texts(&e)[3..6], ["Contenido", "Uno\t5", "Dos\t5"]);
    assert_eq!(e.toc_options().unwrap(), o);
    let o = TocOptions { title: String::new(), levels: 9, leader: None, links: true, pages: false, styles: vec![], marks: None, ..Default::default() };
    e.put_toc(at(q, 0), &o, &|_| Some(5)).unwrap();
    assert_eq!(texts(&e), ["Uno", "Dos", "Tres", "Uno", "Dos", "Tres", "Texto"]);
    let back = e.toc_options().unwrap();
    assert_eq!((back.levels, back.links, back.pages, back.title.as_str()), (9, true, false, ""));
}

/// What each entry is made of is kept, also what Word cannot say, and goes on when it is brought up to date.
#[test]
fn entries_made_of_other_things() {
    use ooxml::toc_entry::{Entries, Part};
    let mut e = editor_with(&format!("{}{}{}", heading(0, "Uno"), heading(1, "Dos"), p("Texto")));
    let q = nth(&e, 2);
    let first = vec![Part::Text, Part::Say(" · p. ".into()), Part::Page];
    let entries = Entries::default().with(Some(0), first, true).with(Some(1), vec![Part::Say("– ".into()), Part::Stop(850), Part::Text], true);
    let o = TocOptions { title: "Índice".into(), entries, ..Default::default() };
    e.put_toc(at(q, 0), &o, &|_| Some(4)).unwrap();
    assert_eq!(texts(&e)[2..5], ["Índice", "Uno · p. 4", "– \tDos"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("ro:entry=") && x.contains("w:val=\"left\" w:pos=\"850\"") && x.contains(" \\n 2-2"), "{x}");
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(e.toc_options().unwrap(), o);
    let q = nth(&e, 5);
    e.update_all(at(q, 0), &|_| Some(5)).unwrap();
    assert_eq!(texts(&e)[2..5], ["Índice", "Uno · p. 5", "– \tDos"]);
    // What Word can say is in its field, and nowhere else.
    let o = TocOptions { entries: Entries::from_word("TOC \\p \" - \"").0, ..o };
    e.put_toc(at(q, 0), &o, &|_| Some(6)).unwrap();
    assert_eq!(texts(&e)[3..5], ["Uno - 6", "Dos - 6"]);
    let x = part(&mut e, "word/document.xml");
    assert!(!x.contains("ro:entry") && x.contains(" \\p &quot; - &quot;"), "{x}");
    assert_eq!(e.toc_options().unwrap(), o);
}

/// Each chapter may have its own table of contents, besides that of the document.
#[test]
fn tables_of_contents_of_a_chapter() {
    let body = [heading(0, "A"), heading(1, "a1"), p("x"), heading(0, "B"), heading(1, "b1"), p("y"), heading(1, "b2")].concat();
    let mut e = editor_with(&body);
    let page = |_| Some(1);
    let own = TocOptions { title: String::new(), scope: TocScope::Chapter, ..Default::default() };
    let a = nth(&e, 0);
    e.put_toc_of(at(a, 0), None, &TocOptions { title: String::new(), ..Default::default() }, &page).unwrap();
    assert_eq!(e.toc_count(), 1);
    let find = |e: &Editor, t: &str| (0..texts(e).len()).map(|n| nth(e, n)).find(|p| e.logical(*p) == t).unwrap();
    // From the heading, under it; from the text, before it.
    let b = find(&e, "B");
    e.put_toc_of(at(b, 0), None, &own, &page).unwrap();
    let x = find(&e, "x");
    e.put_toc_of(at(x, 0), None, &own, &page).unwrap();
    let all = ["A\t1", "a1\t1", "B\t1", "b1\t1", "b2\t1", "A", "a1", "A\t1", "a1\t1", "x", "B", "B\t1", "b1\t1", "b2\t1", "b1", "y", "b2"];
    assert_eq!(texts(&e), all);
    assert_eq!((e.toc_count(), e.toc_at(find(&e, "x")), e.toc_options_of(1).unwrap().scope), (3, None, TocScope::Chapter));
    // A new heading goes in its own and in that of the document; saved and opened, too.
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let y = find(&e, "y");
    e.paragraphs_with(at(y, 0), &ParaFormat::Style("+heading 2".into())).unwrap();
    for _ in 0..2 {
        let (_, u) = e.update_all(at(y, 0), &page).unwrap();
        assert_eq!(u.indexes, 3);
        assert_eq!(texts(&e).iter().filter(|t| *t == "y\t1").count(), 2);
        let x = part(&mut e, "word/document.xml");
        assert_eq!((x.matches("\"_Chapter").count(), x.matches(" \\b _Chapter").count()), (2, 2), "{x}");
        assert_eq!(x.matches("<w:bookmarkStart").count(), x.matches("<w:bookmarkEnd").count());
    }
    // Out of any chapter there is none to list.
    let mut e = editor_with(&(p("z") + &body));
    let z = nth(&e, 0);
    assert!(e.put_toc_of(at(z, 0), None, &own, &page).is_err());
    assert_eq!(e.toc_count(), 0);
}

/// Brought up to date all at once, reading the document once, they are as one after another.
#[test]
fn many_tables_of_contents_at_once() {
    let mut e = editor_with(&(0..6).map(|c| [heading(0, &format!("C{c}")), p("x"), heading(1, &format!("c{c}")), p("y")].concat()).collect::<String>());
    let own = TocOptions { title: "Aquí".into(), scope: TocScope::Chapter, ..Default::default() };
    for c in 0..6 {
        let q = (0..texts(&e).len()).map(|n| nth(&e, n)).find(|q| e.logical(*q) == format!("C{c}")).unwrap();
        e.put_toc_of(at(q, 0), None, &own, &|_| Some(1)).unwrap();
    }
    let s = e.start();
    e.put_toc_of((s, s), None, &TocOptions::default(), &|_| Some(1)).unwrap();
    let was = e.bytes().unwrap();
    let page = |p: u32| Some(p as usize % 7 + 2);
    let said = |e: &Editor| texts(e).iter().map(|t| t.split('\t').next().unwrap().to_string()).collect::<Vec<_>>();
    let mut other = Editor::new(was.clone()).unwrap();
    for k in 0..other.toc_count() {
        let (s, o) = (other.start(), other.toc_options_of(k).unwrap());
        other.put_toc_of((s, s), Some(k), &o, &page).unwrap();
    }
    let mut e = Editor::new(was).unwrap();
    let (before, s) = (texts(&e), e.start());
    let (_, u) = e.update_all((s, s), &page).unwrap();
    assert_eq!((u.indexes, e.toc_count()), (7, 7));
    assert_eq!(said(&e), said(&other));
    let x = part(&mut e, "word/document.xml");
    assert_eq!((x.matches("\"_Chapter").count(), x.matches(" \\b _Chapter").count()), (6, 6));
    assert_eq!(x.matches("<w:bookmarkStart").count(), x.matches("<w:bookmarkEnd").count());
    assert_ne!(texts(&e), before);
    e.undo(false).unwrap();
    assert_eq!(texts(&e), before);
}
/// Another program may have left the end of the bookmark of a chapter between two paragraphs, before a
/// table that is loose in the text.
#[test]
fn the_bookmark_of_a_chapter_was_a_block() {
    let r = |s: &str| format!("<w:r>{s}</w:r>");
    let f = |k: &str| r(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let toc = format!("<w:p>{}{}{}{}{}</w:p>", f("begin"), r("<w:instrText>TOC \\o \"1-3\" \\b _Chapter7</w:instrText>"), f("separate"), r("<w:t>viejo</w:t>"), f("end"));
    let (a, b) = ("<w:bookmarkStart w:id=\"7\" w:name=\"_Chapter7\"/>", "<w:bookmarkEnd w:id=\"7\"/>");
    let mut e = editor_with(&[a.into(), heading(0, "Uno"), b.into(), toc, p("x"), heading(1, "Dos"), heading(0, "Tres")].concat());
    let s = e.start();
    e.update_all((s, s), &|_| Some(3)).unwrap();
    assert_eq!(texts(&e), ["Uno", "Uno\t3", "Dos\t3", "x", "Dos", "Tres"]);
}

/// That of Word that keeps to a bookmark goes on doing so.
#[test]
fn a_table_of_contents_of_a_bookmark() {
    let r = |s: &str| format!("<w:r>{s}</w:r>");
    let f = |k: &str| r(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let toc = format!("<w:p>{}{}{}{}{}</w:p>", f("begin"), r("<w:instrText>TOC \\o \"1-3\" \\b parte</w:instrText>"), f("separate"), r("<w:t>viejo</w:t>"), f("end"));
    let marked = heading(0, "Dos").replacen("<w:r>", "<w:bookmarkStart w:id=\"7\" w:name=\"parte\"/><w:r>", 1);
    let after = heading(0, "Cuatro").replacen("<w:r>", "<w:bookmarkEnd w:id=\"7\"/><w:r>", 1);
    let mut e = editor_with(&[toc, heading(0, "Uno"), marked, heading(1, "Tres"), after].concat());
    let s = e.start();
    e.update_all((s, s), &|_| Some(3)).unwrap();
    assert_eq!(texts(&e), ["Dos\t3", "Tres\t3", "Uno", "Dos", "Tres", "Cuatro"]);
    assert_eq!(e.toc_options().unwrap().scope, TocScope::Bookmark("parte".into()));
}

#[test]
fn loose_table_of_contents_keeps_what_is_around_it() {
    let r = |s: &str| format!("<w:r>{s}</w:r>");
    let f = |k: &str| r(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let toc = format!(
        "<w:p>{}{}{}{}</w:p><w:p>{}</w:p><w:p>{}{}</w:p>",
        r("<w:t>Antes</w:t>"), f("begin") + &r("<w:instrText> TOC \\o \"1-1\" \\t \"Epígrafe,2\" </w:instrText>"), f("separate"), r("<w:t>viejo</w:t>"), r("<w:t>viejo</w:t>"), f("end"), r("<w:t>Después</w:t>")
    );
    let mut e = editor_with(&format!("{toc}{}{}", heading(0, "Uno"), heading(1, "Dos")));
    assert!(e.has_toc());
    let s = e.start();
    e.update_all((s, s), &|_| Some(2)).unwrap();
    assert_eq!(texts(&e), ["Antes", "Uno\t2", "Después", "Uno", "Dos"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("Epígrafe,2") && count(&x, "fldChar ") == 3, "{x}");
}

#[test]
fn table_of_figures_updates_with_the_rest() {
    let mut e = editor_with(&format!("{}{}{}", p("Hola"), caption(1, "Uno"), caption(1, "Dos")));
    let s = e.start();
    e.insert_table_of_figures((s, s), "Figura", "Índice de figuras", &|_| Some(1)).unwrap();
    e.update_all((s, s), &|_| Some(6)).unwrap();
    assert_eq!(texts(&e)[..3], ["Índice de figuras", "Figura 1: Uno\t6", "Figura 2: Dos\t6"]);
    assert!(!e.has_toc());
}

fn source(tag: &str, who: &str, title: &str, year: &str) -> Source {
    let mut s = Source { tag: tag.into(), kind: "Book".into(), title: title.into(), year: year.into(), ..Default::default() };
    ooxml::bibliography::set_authors(&mut s, who);
    s
}
fn cite(tag: &str) -> Citation {
    Citation { items: vec![(tag.into(), String::new())] }
}

#[test]
fn citations_and_bibliography() {
    let mut e = editor_with(&format!("{}{}", p("Según  y "), p("Fin")));
    let (a, b) = (nth(&e, 0), nth(&e, 1));
    e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2001")).unwrap();
    e.set_source(at(a, 0), &source("Alba", "Alba, Ana", "Alfa", "1999")).unwrap();
    e.insert_citation(at(a, 10), &cite("Alba")).unwrap();
    let s = e.insert_citation(at(a, 7), &cite("Ruiz")).unwrap();
    assert_eq!(texts(&e)[0], "Según (Ruiz, 2001) y (Alba, 1999)");
    assert_eq!(s.1.i as usize, "Según (Ruiz, 2001)".len());
    e.insert_bibliography(at(b, 0), "Bibliografía").unwrap();
    // Its title is a heading, for the table of contents.
    assert_eq!(e.paragraph(nth(&e, 1)).unwrap().prop.outline, Some(0));
    assert_eq!(texts(&e)[1..4], ["Bibliografía", "Alba, A. (1999). Alfa.", "Ruiz, L. (2001). Zeta."]);
    // Another style changes everything, and undoing it too.
    e.set_citation_style(at(a, 0), CitationStyle::Ieee).unwrap();
    assert_eq!(texts(&e)[..4], ["Según [1] y [2]", "Bibliografía", "[1]\tL. Ruiz, Zeta, 2001.", "[2]\tA. Alba, Alfa, 1999."]);
    e.undo(false);
    assert_eq!(e.citation_style(), CitationStyle::Apa);
    assert_eq!(texts(&e)[0], "Según (Ruiz, 2001) y (Alba, 1999)");
    e.undo(true);
    assert_eq!(e.citation_style(), CitationStyle::Ieee);
    // A source that changes; saved and opened, it is all there.
    e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Eta", "2002")).unwrap();
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    assert_eq!((e.sources().len(), e.citation_style()), (2, CitationStyle::Ieee));
    let s = e.start();
    e.update_all((s, s), &|_| Some(1)).unwrap();
    assert_eq!(texts(&e)[2], "[1]\tL. Ruiz, Eta, 2002.");
    e.delete_source((s, s), "Alba").unwrap();
    // What is cited and no longer known keeps its text.
    e.update_all((s, s), &|_| Some(1)).unwrap();
    assert_eq!(texts(&e)[0], "Según [1] y [2]");
    assert!(e.set_source((s, s), &Source::default()).is_err());
}

/// The text of a citation is written again: a note put inside it goes after it, and stays.
#[test]
fn a_note_inside_a_citation_goes_after_it() {
    for simple in [false, true] {
        let mut e = editor_with(&p("Según  y más"));
        let a = nth(&e, 0);
        e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2001")).unwrap();
        e.insert_citation(at(a, 6), &cite("Ruiz")).unwrap();
        if simple {
            let field = "<w:p><w:r><w:t xml:space=\"preserve\">Según </w:t></w:r><w:fldSimple w:instr=\" CITATION Ruiz \"><w:r><w:t>(Ruiz, 2001)</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\"> y más</w:t></w:r></w:p>";
            e = editor_with(field);
            let a = nth(&e, 0);
            e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2001")).unwrap();
        }
        let a = nth(&e, 0);
        let was = texts(&e)[0].clone();
        e.insert_note(at(a, 9), false).unwrap();
        // What there is before the note.
        let before = |e: &Editor| {
            let v = &e.paragraph(nth(e, 0)).unwrap().chunks;
            let k = v.iter().position(|c| matches!(c.content, crate::RunContent::Note(_))).expect("no note");
            v[..k].iter().map(|c| c.content.len()).sum::<usize>()
        };
        assert_eq!(before(&e), "Según (Ruiz, 2001)".len());
        e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2002")).unwrap();
        e.update_all(at(a, 0), &|_| Some(1)).unwrap();
        let now = texts(&e)[0].clone();
        assert!(now.starts_with("Según (Ruiz, 2002)") && now.ends_with(" y más") && before(&e) == "Según (Ruiz, 2002)".len(), "{now:?}");
        while e.can().0 && texts(&e)[0] != was {
            e.undo(false);
        }
        assert_eq!(texts(&e)[0], was);
    }
}

/// A citation goes apart from the word before it, and the heading above is the title of the list.
#[test]
fn a_citation_after_a_word_and_a_bibliography_under_its_heading() {
    let heading = "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>Obras citadas</w:t></w:r></w:p>";
    let mut e = editor_with(&format!("{}{heading}{}", p("Según (él"), p("Fin")));
    let (a, b) = (nth(&e, 0), nth(&e, 2));
    e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2001")).unwrap();
    e.insert_citation(at(a, 8), &cite("Ruiz")).unwrap();
    assert_eq!(texts(&e)[0], "Según ((Ruiz, 2001)él");
    e.insert_citation(at(a, e.len(a)), &cite("Ruiz")).unwrap();
    assert_eq!(texts(&e)[0], "Según ((Ruiz, 2001)él (Ruiz, 2001)");
    e.insert_bibliography(at(b, 0), "Bibliografía").unwrap();
    assert_eq!(texts(&e)[1..], ["Obras citadas", "Ruiz, L. (2001). Zeta.", "Fin"]);
}

/// A style that is not written here: nothing of what is cited is written again.
#[test]
fn citations_in_another_style_stay_as_they_are() {
    let mut e = editor_with(&format!("{}{}", p("Según "), p("Fin")));
    let (a, b) = (nth(&e, 0), nth(&e, 1));
    e.set_source(at(a, 0), &source("Ruiz", "Ruiz, Luis", "Zeta", "2001")).unwrap();
    e.set_source(at(a, 0), &source("Alba", "Alba, Ana", "Alfa", "1999")).unwrap();
    e.insert_citation(at(a, 7), &cite("Ruiz")).unwrap();
    e.insert_bibliography(at(b, 0), "Bibliografía").unwrap();
    // As Word leaves it with GOST.
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let name = "customXml/item1.xml";
    let x = String::from_utf8(q.part(name).unwrap()).unwrap();
    let gost = "SelectedStyle=\"\\GostName.XSL\" StyleName=\"GOST - Name Sort\"";
    let x = x.replace("SelectedStyle=\"\\APASixthEditionOfficeOnline.xsl\" StyleName=\"APA\"", gost);
    assert!(x.contains(gost), "{x}");
    q.set(name, x.into_bytes());
    let name = "word/document.xml";
    let x = String::from_utf8(q.part(name).unwrap()).unwrap().replace("(Ruiz, 2001)", "(Ruiz)").replace("Ruiz, L. (2001). ", "Ruiz, Luis. ");
    q.set(name, x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let before = texts(&e);
    assert_eq!(before[0], "Según (Ruiz)");
    let s = e.start();
    let (_, u) = e.update_all((s, s), &|_| Some(1)).unwrap();
    assert_eq!((u.fields, u.foreign_style.as_deref()), (0, Some("GOST - Name Sort")));
    assert_eq!(texts(&e), before);
    // A new one is written, and the others stay.
    let a = nth(&e, 0);
    e.insert_citation(at(a, e.len(a)), &cite("Alba")).unwrap();
    assert_eq!(texts(&e)[0], "Según (Ruiz) (Alba, 1999)");
    assert_eq!(texts(&e)[1..], before[1..]);
    let b = e.bytes().unwrap();
    assert!(String::from_utf8(ooxml::Package::from_bytes(b.clone()).unwrap().part("customXml/item1.xml").unwrap()).unwrap().contains(gost));
    // Another style only if it is asked for.
    let mut e = Editor::new(b).unwrap();
    e.set_citation_style((s, s), CitationStyle::Apa).unwrap();
    assert_eq!((texts(&e)[0].as_str(), e.foreign_citation_style()), ("Según (Ruiz, 2001) (Alba, 1999)", None));
}

#[test]
fn a_picture_stays_with_the_caption_below_it() {
    let mut e = editor_with(&format!("{}{}", p("Uno"), p("Dos")));
    let a = nth(&e, 0);
    e.insert_image(at(a, 3), b"\x89PNG\r\n\x1a\nnada".to_vec(), "png", 100, 50).unwrap();
    let a = nth(&e, 0);
    e.insert_caption(at(a, 0), "Figura", "Plano").unwrap();
    assert!(e.paragraph(nth(&e, 0)).unwrap().prop.keep_next);
    let b = nth(&e, 2);
    e.insert_caption(at(b, 0), "Figura", "Sin nada").unwrap();
    assert!(!e.paragraph(nth(&e, 2)).unwrap().prop.keep_next);
}

#[test]
fn a_table_of_contents_lists_what_is_marked_for_it() {
    let field = |i: &str, r: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {i} </w:instrText></w:r>{r}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let old = "<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>old</w:t></w:r>";
    let heading = |t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>{t}</w:t></w:r>{}</w:p>", field(&format!("TC \"in {t}\" \\l 2"), ""));
    let cell = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>c</w:t></w:r>{}</w:p></w:tc></w:tr></w:tbl>", field("TC cell \\f c \\l 9", ""));
    let other = format!("<w:p><w:r><w:t>x</w:t></w:r>{}</w:p>", field("TC \"of a\" \\f A", ""));
    for (instr, expected) in [
        ("TOC \\o \"1-3\"", vec!["One", "Two"]),
        ("TOC \\o \"1-3\" \\f", vec!["One", "in One", "cell", "Two", "in Two"]),
        ("TOC \\o \"1-3\" \\f C \\h", vec!["One", "in One", "cell", "Two", "in Two"]),
        ("TOC \\f \\l \"1-3\" \\h", vec!["in One", "in Two"]),
        ("TOC \\h \\f a", vec!["of a"]),
        ("TOC \\h", vec!["One", "Two"]),
    ] {
        let mut e = editor_with(&format!("<w:p>{}</w:p>{}{cell}{other}{}<w:p/>", field(instr, old), heading("One"), heading("Two")));
        for _ in 0..2 {
            let s = (e.start(), e.start());
            e.insert_toc(s, &|_| Some(7)).unwrap();
            let v: Vec<String> = e.doc.sections[0].blocks.iter().filter_map(|b| if let crate::Block::Paragraph(p) = b { p.text().strip_suffix("\t7").map(String::from) } else { None }).collect();
            assert_eq!(v, expected, "{instr}");
        }
    }
}

/// A figure that comes, goes or moves takes its number with it, and what refers to it says so.
#[test]
fn references_follow_the_figures() {
    let mut e = editor_with(&["uno", "dos", "ver "].map(p).concat());
    let find = |e: &Editor, t: &str| (0..).map(|n| nth(e, n)).find(|p| e.logical(*p).contains(t)).unwrap();
    let a = find(&e, "uno");
    e.insert_caption(at(a, 0), "Figura", "Mapa").unwrap();
    let (q, t) = (find(&e, "ver"), e.reference_targets());
    e.insert_cross_reference(at(q, 4), &t[0], RefShow::Label, true, &|_| None).unwrap();
    assert_eq!(e.logical(q), "ver Figura 1");
    // One before, by itself.
    e.split(at(a, 0)).unwrap();
    let first = nth(&e, 0);
    e.insert_caption(at(first, 0), "Figura", "Plano").unwrap();
    let mapa = find(&e, "Mapa");
    assert_eq!((e.logical(mapa).as_str(), e.logical(q).as_str()), ("Figura 2: Mapa", "ver Figura 2"));
    // All in one step.
    e.undo(false);
    assert_eq!((e.logical(mapa).as_str(), e.logical(q).as_str()), ("Figura 1: Mapa", "ver Figura 1"));
    e.undo(true);
    // The first one deleted with the text above it.
    let plano = find(&e, "Plano");
    e.write((TextPos { p: first, i: 0 }, TextPos { p: nth(&e, 2), i: 0 }), "", &[]).unwrap();
    assert!(!e.exists(at(plano, 0).0) || !e.logical(plano).contains("Plano"));
    assert_eq!((e.logical(mapa).as_str(), e.logical(q).as_str()), ("Figura 1: Mapa", "ver Figura 1"));
    e.undo(false);
    assert_eq!(e.logical(q), "ver Figura 2");
    // Only its letters, which leaves the paragraph empty.
    let plano = find(&e, "Plano");
    e.write((TextPos { p: plano, i: 0 }, TextPos { p: plano, i: e.len(plano) }), "", &[]).unwrap();
    assert_eq!((e.logical(plano).as_str(), e.logical(mapa).as_str(), e.logical(q).as_str()), ("", "Figura 1: Mapa", "ver Figura 1"));
    e.undo(false);
    assert_eq!(e.logical(mapa), "Figura 2: Mapa");
    // And moved below the other one.
    let plano = find(&e, "Plano");
    while e.logical(nth(&e, 3)) != e.logical(plano) {
        e.move_paragraphs(at(plano, 0), false).unwrap();
    }
    assert_eq!((e.logical(plano).as_str(), e.logical(mapa).as_str(), e.logical(q).as_str()), ("Figura 2: Plano", "Figura 1: Mapa", "ver Figura 1"));
    // Typing in one of them does not ask for anything.
    e.write(at(mapa, e.len(mapa)), "s", &[]).unwrap();
    assert_eq!(e.logical(mapa), "Figura 1: Mapas");
}
/// One whose field is locked keeps what it says, and counts for the others.
#[test]
fn a_locked_caption_stays() {
    let locked = caption(1, "b").replace("<w:fldSimple ", "<w:fldSimple w:fldLock=\"1\" ");
    let mut e = editor_with(&[p("uno"), caption(1, "a"), locked, caption(3, "c")].concat());
    let first = nth(&e, 0);
    e.insert_caption(at(first, 0), "Figura", "new").unwrap();
    assert_eq!(texts(&e), ["uno", "Figura 1: new", "Figura 2: a", "Figura 1: b", "Figura 4: c"]);
}
