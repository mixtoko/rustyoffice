//! What a text works out (numbers of captions and notes, cross-references, indexes, formulas) after
//! any edit: brought up to date, it says what the same document says saved, opened again and brought
//! up to date; it is what is there to be said; undoing leaves it as it was; and ODT says the same as DOCX.
use document::edit::*;
use document::*;
use std::collections::HashMap;

type R = Result<(), String>;
type Edit = (&'static str, fn(&mut Editor) -> R);

fn at(p: u32, i: u32) -> Selection {
    (TextPos { p, i }, TextPos { p, i })
}
fn all(e: &Editor) -> Vec<(u32, String)> {
    let mut v = vec![];
    e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| v.push((p.id, p.text()))));
    v
}
/// The first paragraph of the text that starts so.
fn find(e: &Editor, t: &str) -> Result<u32, String> {
    all(e).into_iter().filter(|x| e.toc_at(x.0).is_none() && x.1.starts_with(t)).map(|x| x.0).next().ok_or_else(|| format!("no {t}"))
}
fn start(e: &Editor, t: &str) -> Result<Selection, String> {
    Ok(at(find(e, t)?, 0))
}
fn end(e: &Editor, t: &str) -> Result<Selection, String> {
    let p = find(e, t)?;
    Ok(at(p, e.len(p)))
}
fn whole(e: &Editor, a: &str, b: &str) -> Result<Selection, String> {
    let q = find(e, b)?;
    Ok((TextPos { p: find(e, a)?, i: 0 }, TextPos { p: q, i: e.len(q) }))
}
/// From the start of a paragraph to that of another.
fn until(e: &Editor, a: &str, b: &str) -> Result<Selection, String> {
    Ok((start(e, a)?.0, start(e, b)?.0))
}

/// The page of each paragraph: one for each heading 1, wherever the indexes go.
fn pages(e: &Editor) -> HashMap<u32, usize> {
    let (mut n, mut m) = (1, HashMap::new());
    e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| {
        n += (p.prop.outline == Some(0)) as usize;
        m.insert(p.id, n);
    }));
    m
}
fn update(e: &mut Editor) -> Updated {
    let m = pages(e);
    let s = (e.start(), e.start());
    e.update_all(s, &|p| m.get(&p).copied()).unwrap().1
}
fn reopened(e: &mut Editor) -> Editor {
    Editor::new(e.held_bytes().unwrap()).unwrap()
}
/// What is seen, notes included.
fn seen(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    let mut one = |p: &Paragraph| v.push(format!("{}{}", p.mark.as_ref().map(|m| m.text.trim().to_string() + "| ").unwrap_or_default(), said(e, p)));
    e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut one));
    e.doc.notes.iter().for_each(|n| paragraphs(&n.blocks, &mut one));
    v
}
/// The same without the empty paragraphs that are only there to end a section: they are not drawn, and in
/// ODT, where they would be one more line, they are left out.
fn drawn(e: &Editor) -> Vec<String> {
    let (mut v, mut n, mut out) = (seen(e), 0, vec![]);
    for (i, s) in e.doc.sections.iter().enumerate() {
        paragraphs(&s.blocks, &mut |_| n += 1);
        if let (true, [.., Block::Paragraph(_), Block::Paragraph(p)]) = (i + 1 < e.doc.sections.len(), &s.blocks[..]) {
            if p.chunks.is_empty() && p.mark.is_none() {
                out.push(n - 1);
            }
        }
    }
    out.into_iter().rev().for_each(|i| drop(v.remove(i)));
    v
}
/// With the marks of the notes.
fn said(e: &Editor, p: &Paragraph) -> String {
    p.chunks.iter().map(|c| match &c.content {
        RunContent::Note(n) => format!("[{}]", e.doc.notes[*n].mark),
        RunContent::Text(t) => t.to_string(),
        _ => String::new(),
    }).collect()
}

fn base() -> Editor {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    let mut put = |e: &mut Editor, t: &str, style: usize| -> Selection {
        let r = e.write(s, t, &[]).unwrap();
        if style > 0 {
            let k = e.styles().into_iter().filter(|x| x.0.to_lowercase().contains("heading")).nth(style - 1).unwrap().0;
            e.paragraphs_with(r, &ParaFormat::Style(k)).unwrap();
        }
        let end = at(r.1.p, e.len(r.1.p));
        s = e.split(end).unwrap();
        s = e.paragraphs_with(s, &ParaFormat::Style("Normal".into())).unwrap();
        r
    };
    for (t, k) in [("First chapter", 1), ("Alpha text", 0), ("Fig A", 0), ("Section one", 2), ("Second chapter", 1), ("Fig B", 0), ("Beta text", 0), ("Fig C", 0), ("Section two", 2), ("item one", 0), ("item two", 0), ("item sub", 0), ("item three", 0), ("Refs: ", 0), ("Middle", 0), ("Third chapter", 1), ("Gamma text", 0), ("Table here", 0), ("Last text", 0), ("Contents here", 0), ("Figures here", 0), ("Words here", 0), ("The end", 0)] {
        put(&mut e, t, k);
    }
    let h = start(&e, "First chapter").unwrap();
    e.set_chapters(h, Some(&lists_chapters())).unwrap();
    let s = whole(&e, "item one", "item three").unwrap();
    e.paragraphs_with(s, &ParaFormat::List(Some(true))).unwrap();
    let s = start(&e, "item sub").unwrap();
    e.paragraphs_with(s, &ParaFormat::Level(1)).unwrap();
    for (k, name) in ["Fig A", "Fig B", "Fig C"].into_iter().enumerate() {
        let s = start(&e, name).unwrap();
        e.insert_caption(s, "Figure", ["cat", "dog", "bird"][k]).unwrap();
        let look = CaptionLook { chapter: Some('-'), ..Default::default() };
        let s = start(&e, name).unwrap();
        e.insert_caption_with(s, None, "Plate", ["one", "two", "three"][k], &look).unwrap();
    }
    for (t, end_, text) in [("Alpha text", false, "note a"), ("Beta text", false, "note b"), ("Beta text", true, "final b"), ("Gamma text", false, "note c"), ("Gamma text", true, "final c")] {
        let s = end(&e, t).unwrap();
        let s = e.insert_note(s, end_).unwrap();
        e.write(s, text, &[]).unwrap();
    }
    for (t, main) in [("Alpha text", "zebra"), ("Beta text", "ant"), ("Gamma text", "zebra"), ("Section two", "cow")] {
        let s = end(&e, t).unwrap();
        e.insert_index_entry(s, main, "").unwrap();
    }
    let s = start(&e, "Beta text").unwrap();
    e.set_bookmark((s.0, TextPos { i: 4, ..s.0 }), "word").unwrap();
    let s = start(&e, "Table here").unwrap();
    let mut s = e.insert_table(s, 3, 2).unwrap();
    for t in ["2", "3", "4", "5"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.adjacent_cell(s.1, 1).unwrap();
        s = (s.1, s.1);
    }
    s = e.insert_table_formula(s, "=SUM(ABOVE)", None).unwrap();
    let s2 = e.adjacent_cell(s.1, 1).unwrap();
    e.insert_table_formula((s2.1, s2.1), "=A1*B2", None).unwrap();
    let m = pages(&e);
    let page = |p: u32| m.get(&p).copied();
    let targets = e.reference_targets();
    let t = |f: &dyn Fn(&RefTarget) -> bool| targets.iter().find(|t| f(t)).cloned().unwrap_or_else(|| panic!("{targets:#?}"));
    let cap = |n: &str, x: &str| t(&|t| t.kind == RefKind::Caption(n.into()) && t.text.ends_with(x));
    let head = |x: &str| t(&|t| t.kind == RefKind::Heading && t.text == x);
    let refs = [
        (cap("Figure", "dog"), RefShow::Label), (cap("Figure", "dog"), RefShow::Number), (cap("Figure", "bird"), RefShow::Text), (cap("Figure", "dog"), RefShow::CaptionText), (cap("Plate", "two"), RefShow::Label),
        (head("Section two"), RefShow::Text), (head("Section two"), RefShow::Number), (head("Section two"), RefShow::FullNumber), (head("Section two"), RefShow::Page), (head("Third chapter"), RefShow::Number),
        (t(&|t| t.text == "item sub"), RefShow::FullNumber), (t(&|t| t.text == "item three"), RefShow::Number), (t(&|t| t.kind == RefKind::Footnote && t.number == "2"), RefShow::Number),
        (t(&|t| t.kind == RefKind::Endnote && t.text.contains("final c")), RefShow::Number), (t(&|t| t.kind == RefKind::Bookmark), RefShow::Text), (t(&|t| t.kind == RefKind::Bookmark), RefShow::Page),
    ];
    for (x, show) in refs {
        let s = end(&e, "Refs: ").unwrap();
        let s = e.insert_cross_reference(s, &x, show, true, &page).unwrap();
        e.write((s.1, s.1), " / ", &[]).unwrap();
    }
    let s = start(&e, "Contents here").unwrap();
    e.put_toc(s, &TocOptions { title: "Contents".into(), ..Default::default() }, &page).unwrap();
    let s = start(&e, "Figures here").unwrap();
    e.insert_table_of_figures(s, "Figure", "List of figures", &page).unwrap();
    let s = start(&e, "Words here").unwrap();
    e.insert_alphabetical_index(s, "Word index", true, &page).unwrap();
    e
}
fn lists_chapters() -> ListLevels {
    chapter_library("Chapter")[1].clone()
}


fn paste_before(e: &mut Editor, from: Selection, to: &str, cut: bool) -> R {
    let c = e.copy(from).ok_or("nothing copied")?;
    if cut {
        e.delete(from)?;
    }
    let s = start(e, to)?;
    e.paste(s, &c).map(drop)
}
fn tracked(e: &mut Editor, f: impl FnOnce(&mut Editor) -> R) -> R {
    e.doc.track_changes = true;
    let r = f(e);
    e.doc.track_changes = false;
    r
}
fn resolved(e: &mut Editor, accept: bool) -> R {
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, accept).map(drop)
}
fn styled(e: &mut Editor, t: &str, k: usize) -> R {
    let s = start(e, t)?;
    let k = e.styles().into_iter().filter(|x| x.0.to_lowercase().contains("heading")).nth(k - 1).unwrap().0;
    e.paragraphs_with(s, &ParaFormat::Style(k)).map(drop)
}
fn new_line(e: &mut Editor, before: &str, t: &str) -> Result<Selection, String> {
    let s = start(e, before)?;
    let s = e.split(s)?;
    let p = e.neighbor(s.1.p, -1).ok_or("no line")?;
    e.write(at(p, 0), t, &[])
}

/// Some letters of a paragraph with a word for the index and with a note.
fn copied_letters(e: &mut Editor, a: u32, b: u32) -> R {
    let p = find(e, "Gamma text")?;
    let c = e.copy((TextPos { p, i: a }, TextPos { p, i: b })).ok_or("nothing copied")?;
    e.paste(end(e, "Last text")?, &c).map(drop)
}

const EDITS: &[Edit] = &[
    ("the first letters copied", |e| copied_letters(e, 0, 3)),
    ("the last letters copied", |e| copied_letters(e, 6, 10)),
    ("the last letter deleted and typed", |e| {
        let s = end(e, "Section two")?.0;
        let s = e.delete((TextPos { i: s.i - 1, ..s }, s))?;
        e.write(s, "o", &[]).map(drop)
    }),
    ("two paragraphs cut", |e| {
        let (p, q) = (find(e, "Refs: ")?, find(e, "Section two")?);
        e.delete((TextPos { p: q, i: 5 }, TextPos { p, i: 0 })).map(drop)
    }),
    ("a paragraph emptied", |e| e.delete(whole(e, "Gamma text", "Gamma text")?).map(drop)),
    ("a paragraph emptied with changes, accepted", |e| {
        tracked(e, |e| e.delete(whole(e, "Gamma text", "Gamma text")?).map(drop))?;
        resolved(e, true)
    }),
    ("a paragraph moved with changes, accepted", |e| {
        tracked(e, |e| {
            let t = end(e, "Last text")?.0;
            e.move_text(whole(e, "Gamma text", "Gamma text")?, t, false).map(drop)
        })?;
        resolved(e, true)
    }),
    ("nothing", |_| Ok(())),
    ("a letter in a heading", |e| e.write(end(e, "Section two")?, "x", &[]).map(drop)),
    ("a letter in a caption", |e| {
        let p = all(e).into_iter().find(|x| x.1.ends_with(": dog")).ok_or("no caption")?.0;
        e.write(at(p, e.len(p)), "gy", &[]).map(drop)
    }),
    ("a chapter before", |e| {
        new_line(e, "Alpha text", "New chapter")?;
        styled(e, "New chapter", 1)
    }),
    ("a heading split", |e| e.split(at(find(e, "Second chapter")?, 6)).map(drop)),
    ("a heading joined", |e| {
        let (a, b) = (end(e, "Section one")?.0, start(e, "Second chapter")?.0);
        e.delete((a, b)).map(drop)
    }),
    ("a heading made text", |e| {
        let s = start(e, "Section one")?;
        e.paragraphs_with(s, &ParaFormat::Style("Normal".into())).map(drop)
    }),
    ("a heading of another level", |e| styled(e, "Section two", 1)),
    ("a chapter deleted", |e| e.delete(until(e, "Second chapter", "Fig B")?).map(drop)),
    ("a figure before", |e| {
        let s = start(e, "Alpha text")?;
        e.insert_caption(s, "Figure", "mouse").map(drop)
    }),
    ("a figure deleted", |e| e.delete(until(e, "Fig A", "Section one")?).map(drop)),
    ("the figure referred to deleted", |e| e.delete(until(e, "Fig B", "Beta text")?).map(drop)),
    ("a figure cut and pasted before", |e| paste_before(e, until(e, "Fig C", "Section two")?, "Alpha text", true)),
    ("a figure copied before", |e| paste_before(e, until(e, "Fig C", "Section two")?, "Alpha text", false)),
    ("a figure cut and pasted after", |e| paste_before(e, until(e, "Fig A", "Section one")?, "Middle", true)),
    ("a figure moved", |e| {
        let t = start(e, "Middle")?.0;
        e.move_text(until(e, "Fig A", "Section one")?, t, false).map(drop)
    }),
    ("the figure referred to moved", |e| {
        let t = start(e, "Alpha text")?.0;
        e.move_text(until(e, "Fig B", "Beta text")?, t, false).map(drop)
    }),
    ("a chapter moved", |e| {
        let t = start(e, "First chapter")?.0;
        e.move_text(until(e, "Second chapter", "Refs: ")?, t, false).map(drop)
    }),
    ("a chapter cut and pasted", |e| paste_before(e, until(e, "Second chapter", "Refs: ")?, "First chapter", true)),
    ("a chapter copied", |e| paste_before(e, until(e, "Second chapter", "Refs: ")?, "Third chapter", false)),
    ("an item before", |e| {
        let s = end(e, "item one")?;
        let s = e.split(s)?;
        e.write(s, "item new", &[]).map(drop)
    }),
    ("an item deleted", |e| e.delete(until(e, "item two", "item sub")?).map(drop)),
    ("an item up a level", |e| {
        let s = start(e, "item sub")?;
        e.paragraphs_with(s, &ParaFormat::Level(-1)).map(drop)
    }),
    ("items no more", |e| {
        let s = whole(e, "item one", "item two")?;
        e.paragraphs_with(s, &ParaFormat::List(Some(false))).map(drop)
    }),
    ("a list from 5", |e| {
        let s = start(e, "item one")?;
        e.restart_list(s, Some(5)).map(drop)
    }),
    ("a note before", |e| {
        let s = end(e, "First chapter")?;
        let s = e.insert_note(s, false)?;
        e.write(s, "note new", &[]).map(drop)
    }),
    ("a note deleted", |e| {
        let s = end(e, "Alpha text")?.0;
        e.delete((TextPos { p: s.p, i: 10 }, s)).map(drop)
    }),
    ("the notes referred to deleted", |e| e.delete(until(e, "Beta text", "Fig C")?).map(drop)),
    ("a note moved", |e| {
        let t = start(e, "First chapter")?.0;
        e.move_text(whole(e, "Gamma text", "Gamma text")?, t, false).map(drop)
    }),
    ("a note cut and pasted", |e| paste_before(e, until(e, "Beta text", "Fig C")?, "Middle", true)),
    ("a note copied", |e| paste_before(e, until(e, "Beta text", "Fig C")?, "Alpha text", false)),
    ("notes changed of kind", |e| {
        let s = (e.start(), e.start());
        e.convert_notes(s, true, None).map(drop)
    }),
    ("notes with letters from 3", |e| {
        let s = (e.start(), e.start());
        e.set_note_numbering(s, false, &NoteNumbering { format: "lowerLetter".into(), start: 3, restart: NoteRestart::Never, place: NotePlace::Foot }).map(drop)
    }),
    ("the bookmark longer", |e| e.write(at(find(e, "Beta text")?, 2), "zz", &[]).map(drop)),
    ("the bookmark deleted", |e| {
        let p = find(e, "Beta text")?;
        e.delete((TextPos { p, i: 0 }, TextPos { p, i: 5 })).map(drop)
    }),
    ("a cell changed", |e| {
        let p = all(e).into_iter().find(|x| e.in_table(x.0)).ok_or("no cell")?.0;
        e.write(at(p, 1), "0", &[]).map(drop)
    }),
    ("a row more", |e| {
        let p = all(e).into_iter().find(|x| x.1 == "2").ok_or("no cell")?.0;
        e.table(TextPos { p, i: 0 }, false, false).map(drop)
    }),
    ("a row less", |e| {
        let p = all(e).into_iter().find(|x| x.1 == "2").ok_or("no cell")?.0;
        e.table(TextPos { p, i: 0 }, false, true).map(drop)
    }),
    ("the references deleted", |e| e.delete(until(e, "Refs: ", "Middle")?).map(drop)),
    ("the references copied", |e| paste_before(e, until(e, "Refs: ", "Middle")?, "First chapter", false)),
    ("replaced everywhere", |e| {
        let s = (e.start(), e.start());
        e.replace("a", "a", None, s)?;
        e.replace("ext", "exts", None, s).map(drop)
    }),
    ("a section break", |e| e.section_break(start(e, "Second chapter")?).map(drop)),
    ("a page break", |e| e.page_break(start(e, "Second chapter")?).map(drop)),
    ("the numbers of chapters taken off", |e| {
        let s = start(e, "First chapter")?;
        e.set_chapters(s, None).map(drop)
    }),
    ("a figure struck out", |e| tracked(e, |e| e.delete(until(e, "Fig A", "Section one")?).map(drop))),
    ("a figure struck out, accepted", |e| {
        tracked(e, |e| e.delete(until(e, "Fig A", "Section one")?).map(drop))?;
        resolved(e, true)
    }),
    ("a figure struck out, rejected", |e| {
        tracked(e, |e| e.delete(until(e, "Fig A", "Section one")?).map(drop))?;
        resolved(e, false)
    }),
    ("a figure put with changes", |e| tracked(e, |e| e.insert_caption(start(e, "Alpha text")?, "Figure", "mouse").map(drop))),
    ("a figure put with changes, rejected", |e| {
        tracked(e, |e| e.insert_caption(start(e, "Alpha text")?, "Figure", "mouse").map(drop))?;
        resolved(e, false)
    }),
    ("a figure moved with changes", |e| tracked(e, |e| {
        let t = start(e, "Middle")?.0;
        e.move_text(until(e, "Fig A", "Section one")?, t, false).map(drop)
    })),
    ("a figure moved with changes, accepted", |e| {
        tracked(e, |e| {
            let t = start(e, "Middle")?.0;
            e.move_text(until(e, "Fig A", "Section one")?, t, false).map(drop)
        })?;
        resolved(e, true)
    }),
    ("a note struck out", |e| tracked(e, |e| e.delete(until(e, "Alpha text", "Fig A")?).map(drop))),
    ("a note struck out, accepted", |e| {
        tracked(e, |e| e.delete(until(e, "Alpha text", "Fig A")?).map(drop))?;
        resolved(e, true)
    }),
    ("a chapter struck out", |e| tracked(e, |e| e.delete(until(e, "Second chapter", "Fig B")?).map(drop))),
    ("a chapter struck out, accepted", |e| {
        tracked(e, |e| e.delete(until(e, "Second chapter", "Fig B")?).map(drop))?;
        resolved(e, true)
    }),
    ("an item struck out", |e| tracked(e, |e| e.delete(until(e, "item one", "item two")?).map(drop))),
    ("a cell with changes", |e| tracked(e, |e| {
        let p = all(e).into_iter().rfind(|x| x.1 == "4").ok_or("no cell")?.0;
        e.write((TextPos { p, i: 0 }, TextPos { p, i: 1 }), "7", &[]).map(drop)
    })),
    ("a word of a heading with changes", |e| tracked(e, |e| {
        let p = find(e, "Section two")?;
        e.write((TextPos { p, i: 10 }, TextPos { p, i: 11 }), "ooo", &[]).map(drop)
    })),
    ("the bookmark with changes", |e| tracked(e, |e| {
        let p = find(e, "Beta text")?;
        e.write((TextPos { p, i: 1 }, TextPos { p, i: 3 }), "EE", &[]).map(drop)
    })),
];

/// Before what there was, if something has been copied: then it is not known here which one the references are about.
const COPIED: &str = "(copied)";
/// What the text says that is not what is there to be said. With `live`, only what follows without being asked.
fn untrue(e: &Editor, was: &[String], live: bool) -> Vec<String> {
    let mut o = vec![];
    let copied = was[0] == COPIED;
    let mut must = |what: &str, is: &str, should: String| if is != should && !(copied && what.starts_with("reference")) { o.push(format!("{what}: {is:?}, not {should:?}")) };
    let v: Vec<(u32, &Paragraph)> = { let mut v = vec![]; e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| v.push((p.id, p)))); v };
    let page = pages(e);
    let text: Vec<(u32, String, String, Option<u8>)> = v.iter().map(|(k, p)| (*k, p.mark.as_ref().map(|m| m.text.trim().to_string()).unwrap_or_default(), p.text().split_whitespace().collect::<Vec<_>>().join(" "), p.prop.outline)).collect();
    // The indexes, apart from the rest.
    let line = |t: &str| text.iter().position(|x| x.2 == t);
    let (a, b, c, d) = (line("Contents"), line("Contents here"), line("List of figures"), line("Figures here"));
    let (Some(a), Some(b), Some(c), Some(d)) = (a, b, c, d) else { return vec!["the indexes are gone".into()] };
    let body: Vec<_> = text.iter().enumerate().filter(|(i, _)| !(a..b).contains(i) && !(c..d).contains(i)).map(|x| x.1).collect();
    // Captions.
    let (mut chapter, mut figure, mut plate, mut fig_lines) = (String::from("0"), 0, 0, vec![]);
    for (k, mark, t, level) in &body {
        if *level == Some(0) && !(t.is_empty() && mark.is_empty()) {
            chapter = mark.trim_matches(|c: char| !c.is_ascii_digit()).to_string();
            if chapter.is_empty() {
                chapter = "0".into();
            }
            plate = 0;
        }
        if let Some((n, rest)) = t.strip_prefix("Figure ").and_then(|t| t.split_once(':')) {
            figure += 1;
            must("caption", n, figure.to_string());
            fig_lines.push((t.clone(), page.get(k).copied().unwrap_or(0), rest.to_string()));
        }
        if let Some((n, _)) = t.strip_prefix("Plate ").and_then(|t| t.split_once(':')).filter(|_| !live) {
            plate += 1;
            must("caption with chapter", n, format!("{chapter}-{plate}"));
        }
    }
    // References.
    let twice = std::cell::Cell::new(false);
    let only = |f: &dyn Fn(&str) -> bool| {
        let mut i = body.iter().filter(|x| f(&x.2));
        let x = i.next();
        // It is not known which one it is about.
        twice.set(i.next().is_some());
        x.filter(|_| !twice.get())
    };
    let caption = |x: &str| only(&|t| t.starts_with("Figure ") && t.split_once(": ").is_some_and(|t| t.1.starts_with(x)));
    let number = |t: &str| t.split_once(':').map(|t| t.0.rsplit(' ').next().unwrap_or("").to_string());
    let trim = |s: &str| s.trim_end_matches('.').to_string();
    let head = |x: &str| only(&|t| t.starts_with(x));
    let note = |x: &str| {
        let v: Vec<&Note> = e.doc.notes.iter().filter(|n| { let mut t = String::new(); paragraphs(&n.blocks, &mut |p| t += &p.text()); t.ends_with(x) }).collect();
        twice.set(v.len() > 1);
        v.first().filter(|_| v.len() == 1).map(|n| n.mark.clone())
    };
    let refs = |v: &[String]| v.iter().find_map(|l| l.strip_prefix("Refs: ").map(|l| l.trim_end().trim_end_matches(" /").split(" / ").map(String::from).collect::<Vec<_>>())).unwrap_or_default();
    let old = refs(was);
    let now: Vec<Vec<String>> = body.iter().filter_map(|l| l.2.strip_prefix("Refs: ").map(|l| l.trim_end().trim_end_matches(" /").split(" / ").map(String::from).collect())).collect();
    // `None` if it is gone: then it says what it said. The second one, if it is not known.
    let once = |x: Option<String>| (x, twice.replace(false));
    let should = [
        once(caption("dog").and_then(|t| t.2.split_once(':')).map(|t| t.0.into())),
        once(caption("dog").and_then(|t| number(&t.2))),
        once(caption("bird").map(|t| t.2.clone())),
        once(caption("dog").and_then(|t| t.2.split_once(": ")).map(|t| t.1.into())),
        once(only(&|t| t.starts_with("Plate ") && t.ends_with(": two")).and_then(|t| t.2.split_once(':')).map(|t| t.0.into())),
        once(only(&|t| t.starts_with("Section") && !t.contains("one")).map(|t| t.2.clone())),
        once(head("Section two").map(|t| trim(&t.1)).filter(|t| !t.is_empty())),
        once(head("Section two").map(|t| trim(&t.1)).filter(|t| !t.is_empty())),
        once(head("Section two").and_then(|t| page.get(&t.0)).map(|n| n.to_string())),
        once(head("Third chapter").map(|t| trim(&t.1)).filter(|t| !t.is_empty())),
        once(None),
        once(head("item three").map(|t| trim(&t.1)).filter(|t| !t.is_empty())),
        once(note("note b")),
        once(note("final c")),
        once(only(&|t| t.starts_with("Be") || t.starts_with("BE")).map(|t| t.2.split(' ').next().unwrap_or("").to_string())),
        once(only(&|t| t.starts_with("Be") || t.starts_with("BE")).and_then(|t| page.get(&t.0)).map(|n| n.to_string())),
    ];
    for now in &now {
        for (i, (x, _)) in should.iter().enumerate().filter(|(i, x)| !x.1 && *i != 10 && (!live || *i < 3)) {
            if let (Some(is), Some(x)) = (now.get(i), x.as_ref().or(old.get(i))) {
                must(&format!("reference {i}"), is, x.clone());
            }
        }
    }
    if live {
        return o;
    }
    let joined = |v: &[(u32, String, String, Option<u8>)]| v.iter().map(|x| x.2.replace('\t', "")).collect::<Vec<_>>();
    let heads: Vec<String> = body.iter().filter(|x| x.3.is_some_and(|n| n < 3) && !x.2.is_empty()).map(|x| format!("{} {} {}", x.1, x.2, page[&x.0]).trim_start().to_string()).collect();
    must("contents", &joined(&text[a + 1..b]).join("|"), heads.join("|"));
    must("list of figures", &joined(&text[c + 1..d]).join("|"), fig_lines.iter().map(|x| format!("{} {}", x.0, x.1)).collect::<Vec<_>>().join("|").replace("", if fig_lines.is_empty() { "No hay leyendas de este tipo." } else { "" }));
    // The words of the index go with the text they are in.
    if let (Some(a), Some(b)) = (line("Word index"), line("Words here")) {
        let mut v: Vec<(&str, Vec<usize>)> = vec![("ant", vec![]), ("cow", vec![]), ("zebra", vec![])];
        for (k, _, t, _) in body.iter().filter(|t| !t.2.starts_with("Refs: ")) {
            for (n, of) in [(2, "lpha text"), (2, "amma text"), (1, "ection tw"), (0, "eta text"), (0, "ezzta text")] {
                if t.contains(of) {
                    v[n].1.push(page[k]);
                }
            }
        }
        v.retain_mut(|x| { x.1.sort(); x.1.dedup(); !x.1.is_empty() });
        let should: Vec<String> = v.iter().flat_map(|x| [x.0[..1].to_uppercase(), format!("{}, {}", x.0, x.1.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "))]).collect();
        if !should.is_empty() && !body.iter().any(|t| ["text", "exts", "texts"].contains(&&*t.2) || t.2.starts_with("BE") || t.2.contains("zz")) {
            must("word index", &joined(&text[a + 1..b]).join("|"), should.join("|"));
        }
    }
    let cells: Vec<Vec<String>> = e.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).flat_map(|t| &t.rows).map(|r| r.cells.iter().map(|c| { let mut t = String::new(); paragraphs(&c.blocks, &mut |p| t += &p.text()); t }).collect()).collect();
    if let Some((last, rest)) = cells.split_last() {
        let n = |r: usize, c: usize| cells.get(r).and_then(|r| r.get(c)).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.);
        must("sum", &last[0], (0..rest.len()).map(|r| n(r, 0)).sum::<f64>().to_string());
        if rest.len() > 1 {
            must("product", &last[1], (n(0, 0) * n(1, 1)).to_string());
        }
    }
    o
}
fn first_difference(a: &[String], b: &[String]) -> Option<String> {
    if a == b {
        return None;
    }
    let i = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    Some(format!("line {i}: {:?}, not {:?}", a.get(i), b.get(i)))
}
/// ODF says of a struck out paragraph that it is as the one it is in: its number may be another.
fn same_as_odt(track: bool, a: &[String], b: &[String]) -> Option<String> {
    let plain = |v: &[String]| v.iter().map(|x| if track { x.split_once("| ").map_or(x.clone(), |x| x.1.into()) } else { x.clone() }).collect::<Vec<_>>();
    first_difference(&plain(a), &plain(b))
}
fn part(e: &mut Editor) -> Vec<u8> {
    ooxml::Package::from_bytes(e.held_bytes().unwrap()).unwrap().part("word/document.xml").unwrap().to_vec()
}

/// Does some edits one after the other, and says what is wrong after them.
fn wrong_after(bytes: &[u8], name: &str, edits: &[&Edit]) -> Vec<String> {
    let mut bad: Vec<String> = vec![];
    {
        let mut e = Editor::new(bytes.to_vec()).unwrap();
        let (mut was, xml) = (seen(&e), part(&mut e));
        let first = was.clone();
        let mut say = |x: String| bad.push(format!("{name}: {x}"));
        for (k, (_, f)) in edits.iter().enumerate() {
            if k > 0 {
                update(&mut e);
                was = seen(&e);
            }
            if edits[..=k].iter().any(|x| x.0.contains("copied")) {
                was.insert(0, COPIED.into());
            }
            if let Err(x) = f(&mut e) {
                if edits.len() == 1 {
                    say(format!("it could not be done: {x}"));
                }
            }
        }
        // With changes marked, what is struck out counts or not depending on what it is.
        let track = !e.list_changes().is_empty();
        if !track {
            untrue(&e, &was, true).into_iter().for_each(|x| say(format!("at once, {x}")));
        }
        let (after, after_drawn) = (seen(&e), drawn(&e));
        let mut f = reopened(&mut e);
        first_difference(&seen(&f), &after).into_iter().for_each(|x| say(format!("opened again, {x}")));
        let odt = |e: &mut Editor| {
            let o = odf::text::from_docx(&e.held_bytes().unwrap()).unwrap();
            Editor::new(odf::text::to_docx(&o.bytes).unwrap().bytes).unwrap()
        };
        let mut g = odt(&mut e);
        same_as_odt(track, &drawn(&g), &after_drawn).into_iter().for_each(|x| say(format!("as ODT, {x}")));
        update(&mut e);
        let (done, done_drawn) = (seen(&e), drawn(&e));
        if !track {
            untrue(&e, &was, false).into_iter().for_each(|x| say(format!("up to date, {x}")));
        }
        update(&mut f);
        first_difference(&seen(&f), &done).into_iter().for_each(|x| say(format!("opened again and up to date, {x}")));
        update(&mut g);
        Some(&g).filter(|_| !track).and_then(|g| first_difference(&drawn(g), &done_drawn)).into_iter().for_each(|x| say(format!("as ODT and up to date, {x}")));
        let again = update(&mut e);
        if again.fields > 0 {
            say(format!("up to date twice, {} fields changed", again.fields));
        }
        first_difference(&seen(&e), &done).into_iter().for_each(|x| say(format!("up to date twice, {x}")));
        let g = odt(&mut e);
        same_as_odt(track, &drawn(&g), &done_drawn).into_iter().for_each(|x| say(format!("up to date and as ODT, {x}")));
        let last = part(&mut e);
        let mut n = 0;
        while e.undo(false).is_some() {
            n += 1;
        }
        first_difference(&seen(&e), &first).into_iter().for_each(|x| say(format!("undone, {x}")));
        if part(&mut e) != xml {
            say("undone, it is not the same file".into());
        }
        (0..n).for_each(|_| _ = e.undo(true));
        first_difference(&seen(&e), &done).into_iter().for_each(|x| say(format!("done again, {x}")));
        if part(&mut e) != last {
            say("done again, it is not the same file".into());
        }
    }
    bad
}

#[test]
fn what_is_worked_out_is_right_after_any_edit() {
    let bytes = base().bytes().unwrap();
    let bad: Vec<String> = EDITS.iter().flat_map(|x| wrong_after(&bytes, x.0, &[x])).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// The same after several, at random: `STALE=2000` for more of them.
#[test]
fn and_after_several() {
    let bytes = base().bytes().unwrap();
    let n: u64 = std::env::var("STALE").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut bad = vec![];
    for k in 0..n {
        let mut x = k.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |m: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % m
        };
        let v: Vec<&Edit> = (0..2 + next(4)).map(|_| &EDITS[next(EDITS.len())]).collect();
        let name = v.iter().map(|x| x.0).collect::<Vec<_>>().join(" + ");
        bad.extend(wrong_after(&bytes, &format!("{k}: {name}"), &v));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
