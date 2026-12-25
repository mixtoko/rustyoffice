use super::*;
use crate::edit::Editor;
use crate::edit_tests::editor_with;

fn said(e: &Editor) -> Said {
    let mut out = Said::default();
    for s in &e.doc.sections {
        let mut k = 0;
        while k < s.blocks.len() {
            let (v, next) = units(&s.blocks, k, None);
            let (x, n) = read(&e.doc, &v, false, &|_| Some("7".into()));
            assert_eq!(n, v.len());
            out.phrases.extend(x.phrases);
            out.paragraphs.extend(x.paragraphs);
            k = next;
        }
    }
    out
}
fn texts(e: &Editor) -> Vec<String> {
    said(e).phrases.into_iter().map(|f| f.text).collect()
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>")
}

#[test]
fn sentences_of_a_paragraph() {
    let v = |s: &str| {
        let mut a = 0;
        sentences(s, 0).into_iter().map(|b| s[std::mem::replace(&mut a, b)..b].trim().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(v("Hola. ¿Qué tal? «Bien.» Son 3.5 y rust.org, etc. y más… Fin"), ["Hola.", "¿Qué tal?", "«Bien.»", "Son 3.5 y rust.org, etc. y más…", "Fin"]);
    assert_eq!(v("El Sr. López vio a A. Pérez. 1. No"), ["El Sr. López vio a A. Pérez.", "1. No"]);
    assert_eq!(v("Un verso\nOtro verso\nque sigue"), ["Un verso", "Otro verso\nque sigue"]);
    assert_eq!(v("これは本です。あれは？はい"), ["これは本です。", "あれは？", "はい"]);
    assert_eq!(v(""), [""]);
}
#[test]
fn long_ones_are_cut_where_they_breathe() {
    let s = "palabra ñandú, ".repeat(200);
    let v = pieces(&s, 0, s.len());
    assert!(v.iter().all(|x| x.1 - x.0 <= LONGEST) && v.windows(2).all(|w| w[0].1 == w[1].0));
    assert!(v[..v.len() - 1].iter().all(|x| s[x.0..x.1].ends_with(',')));
    // Without a space there is no word to break, but a letter is never broken.
    let s = "ñ".repeat(1000);
    assert_eq!(pieces(&s, 0, s.len()).iter().map(|x| s[x.0..x.1].len()).sum::<usize>(), 2000);
}
#[test]
fn only_what_is_seen() {
    let run = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let body = format!(
        "<w:p>{}<w:r><w:rPr><w:vanish/></w:rPr><w:t>oculto </w:t></w:r><w:del w:id=\"1\" w:author=\"a\"><w:r><w:delText>borrado </w:delText></w:r></w:del><w:ins w:id=\"2\" w:author=\"a\">{}</w:ins>\
         <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>REF algo</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>\
         <w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
        run("Uno, "),
        run("puesto, "),
        run("resultado, "),
        run("99")
    );
    let e = editor_with(&body);
    assert_eq!(texts(&e), ["Uno, puesto, resultado, 7"]);
    // The place of a word is counted with what is not said.
    let f = &said(&e).phrases[0];
    let at = f.text.find("puesto").unwrap();
    let (a, b) = f.source(at, at + 6).unwrap();
    assert_eq!(&e.logical(a.p)[a.i as usize..b.i as usize], "puesto");
    let n = f.text.len();
    let (a, b) = f.source(n - 1, n).unwrap();
    assert_eq!(b.i - a.i, 1);
}
#[test]
fn tables_by_cells() {
    let cell = |pr: &str, s: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\"/>{pr}</w:tcPr>{}</w:tc>", p(s));
    let body = format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>{}", cell("<w:vMerge w:val=\"restart\"/>", "a"), cell("", "b"), cell("<w:vMerge/>", "x"), cell("", ""), p("fin"));
    assert_eq!(texts(&editor_with(&body)), ["a", "b", "fin"]);
}
#[test]
fn notes_go_after_their_sentence() {
    let mut e = editor_with(&p("Primera frase. Segunda frase."));
    let q = e.start().p;
    let at = TextPos { p: q, i: 13 };
    let s = e.insert_note((at, at), false).unwrap();
    e.write(s, "De la nota. Y más.", &[]).unwrap();
    let r = said(&e);
    let v: Vec<&str> = r.phrases.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(v, ["Primera frase.", "1. De la nota.", "Y más.", "Segunda frase."]);
    assert!(r.phrases.iter().all(|f| f.para == 0));
    let f = &r.phrases[1];
    let (a, b) = f.source(6, 8).unwrap();
    assert!(!e.in_body(a.p));
    assert_eq!(&e.logical(a.p)[a.i as usize..b.i as usize], "la");
    // Going on from the second sentence does not go back to the note.
    let k = e.logical(q).find("Segunda").unwrap() as u32;
    assert_eq!(r.place(TextPos { p: q, i: k }), Some((3, 0)));
    // With the cursor in the note, it is read by itself.
    let (own, _) = read(&e.doc, &units(&e.doc.notes[0].blocks, 0, None).0, true, &|_| None);
    assert_eq!(own.phrases[0].text, "1. De la nota.");
    assert_eq!(own.place(TextPos { p: a.p, i: a.i }), Some((0, 6)));
}
#[test]
fn places_go_and_come() {
    let e = editor_with(&format!("{}<w:p/>{}", p("Una fra\u{ad}se, con   más. Otra ñu."), p("Fin")));
    let r = said(&e);
    let q = e.start().p;
    assert_eq!(r.phrases[0].text, "Una frase, con   más.");
    let words: Vec<&str> = r.phrases[0].words(3).map(|w| &r.phrases[0].text[w.0..w.1]).collect();
    assert_eq!(words, ["frase,", "con", "más."]);
    // Over the optional hyphen.
    let (a, b) = r.phrases[0].source(4, 9).unwrap();
    assert_eq!(&e.logical(q)[a.i as usize..b.i as usize], "fra\u{ad}se");
    let k = e.logical(q).find("ñu").unwrap() as u32;
    assert_eq!(r.place(TextPos { p: q, i: k }), Some((1, 5)));
    assert_eq!(r.phrases[1].word_start(7), 5);
    // At its end, what comes after it.
    assert_eq!(r.phrases.len(), 3);
    assert_eq!(r.place(TextPos { p: q, i: e.len(q) }).map(|x| x.1), Some(0));
}
#[test]
fn numbers_of_lists_and_languages() {
    let mut e = editor_with(&format!("{}<w:p><w:r><w:rPr><w:lang w:val=\"en-GB\"/></w:rPr><w:t>All of this is English</w:t></w:r><w:r><w:rPr><w:lang w:val=\"fr-FR\"/></w:rPr><w:t> voilà</w:t></w:r></w:p>", p("Leche. Pan.")));
    let s = e.start();
    e.paragraphs_with((s, s), &crate::edit::ParaFormat::List(Some(true))).unwrap();
    let r = said(&e);
    let v: Vec<&str> = r.phrases.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(v, ["1. Leche.", "Pan.", "All of this is English voilà"]);
    assert_eq!(r.place(TextPos { p: s.p, i: 0 }), Some((0, 0)));
    let (a, b) = r.phrases[0].source(0, 2).unwrap();
    assert_eq!((a.i, b.i), (0, 0));
    assert_eq!(lang::name(r.phrases[2].lang).as_deref(), Some("en-GB"));
    // Bullets are not said.
    e.paragraphs_with((s, s), &crate::edit::ParaFormat::List(Some(false))).unwrap();
    assert_eq!(texts(&e)[0], "Leche.");
}
/// Whatever a document has, a phrase is one line without orders for anybody.
#[test]
fn nothing_that_is_no_text() {
    let e = editor_with(&p("a\u{85}b\u{9b}c\u{202e}d\u{fffc} e\nf"));
    let v = texts(&e);
    assert_eq!(v.concat(), "abcd e f");
    assert!(!v[0].contains(char::is_control));
    assert!(texts(&editor_with(&p("———  ☺ • "))).is_empty());
}

/// Going through a whole document, from the middle and back.
#[test]
fn a_reading_goes_on_and_back() {
    let sect = "<w:p><w:pPr><w:sectPr/></w:pPr></w:p>";
    let e = editor_with(&format!("{}<w:p/>{}{sect}<w:p/>{}", p("Primero. Segundo."), p("Tercero. Cuatro cinco."), p("Seis. Siete.")));
    let none: Shown = &|_| None;
    let at = |s: &str| {
        let mut v = None;
        crate::all_paragraphs(&e.doc, &mut |q| v = v.or(q.logical().find(s).map(|i| TextPos { p: q.id, i: i as u32 })));
        v.unwrap()
    };
    let text = |c: &mut Course, i: usize| c.get(&e.doc, i, none).map(|f| f.text.clone());
    let (mut c, i, b) = Course::new(&e.doc, at("cinco"), None, None, none).unwrap();
    assert_eq!((text(&mut c, i).as_deref(), b), (Some("Cuatro cinco."), 7));
    assert_eq!(text(&mut c, i + 1).as_deref(), Some("Seis."));
    assert_eq!(text(&mut c, i + 3), None);
    assert_eq!(c.after(&e.doc, i, none), Some(i + 1));
    assert_eq!(c.after(&e.doc, i + 1, none), None);
    // Its start, the one before, and there it stays.
    let (k, put) = c.before(&e.doc, i, true, none);
    assert_eq!((text(&mut c, k).as_deref(), put), (Some("Tercero."), 0));
    let (k, put) = c.before(&e.doc, k, false, none);
    assert_eq!((text(&mut c, k).as_deref(), put), (Some("Primero."), 2));
    assert_eq!(c.before(&e.doc, k, false, none), (0, 0));
    assert_eq!((c.after(&e.doc, 0, none), c.after(&e.doc, 2, none)), (Some(2), Some(4)));
    // Back across the end of a section.
    let (mut c, i, _) = Course::new(&e.doc, at("Seis"), None, None, none).unwrap();
    let (k, _) = c.before(&e.doc, i, false, none);
    assert_eq!(text(&mut c, k).as_deref(), Some("Tercero."));
}
#[test]
fn a_selection_is_read_alone() {
    let e = editor_with(&format!("{}{}", p("Uno dos. Tres."), p("Cuatro cinco. Seis.")));
    let none: Shown = &|_| None;
    let a = e.start();
    let b = TextPos { p: e.neighbor(a.p, 1).unwrap(), i: 0 };
    let read = |from: TextPos, to: TextPos| {
        let (mut c, i, at) = Course::new(&e.doc, from, Some(to), None, none).unwrap();
        let mut v = vec![];
        for k in i.. {
            let Some(f) = c.get(&e.doc, k, none) else { break };
            v.push(f.text[if k == i { at } else { 0 }..].to_string());
        }
        v
    };
    assert_eq!(read(TextPos { i: 4, ..a }, TextPos { i: 6, ..b }), ["dos.", "Tres.", "Cuatro"]);
    assert_eq!(read(TextPos { i: 0, ..a }, TextPos { i: 3, ..a }), ["Uno"]);
    assert_eq!(read(TextPos { i: 9, ..a }, b), ["Tres."]);
    assert!(read(TextPos { i: 8, ..a }, TextPos { i: 9, ..a }).concat().trim().is_empty());
}
/// Any text: every word comes from where it says, and from any place there is somewhere to begin.
#[test]
fn any_text_knows_where_it_comes_from() {
    const PIECES: [&str; 16] = ["a", "Ñu", "😀", ". ", "! ", "\u{ad}", "\u{200f}", " ", "\u{a0}", "。", "»", "3.", "Sr. ", "e\u{301}", ",", "\u{e000}"];
    let mut seed = 7u32;
    for n in 0..200 {
        let s: String = (0..n * 3)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                PIECES[(seed >> 16) as usize % PIECES.len()]
            })
            .collect();
        let e = editor_with(&p(&s));
        let (q, r) = (e.start().p, said(&e));
        let all = e.logical(q);
        for f in &r.phrases {
            assert!(f.text.len() <= LONGEST && !f.text.contains(char::is_control));
            for (a, b) in f.words(0) {
                let (x, y) = f.source(a, b).unwrap();
                let own: String = all[x.i as usize..y.i as usize].chars().filter(|c| !mute(*c)).collect();
                assert_eq!(own, f.text[a..b]);
            }
        }
        for (i, _) in all.char_indices() {
            let (k, at) = r.place(TextPos { p: q, i: i as u32 }).unwrap();
            assert!(k == r.phrases.len() || r.phrases[k].text.get(at..).is_some());
        }
    }
}
/// The paragraph `like` as many times as asked, each with its own number.
fn many(like: &Block, n: usize) -> impl Iterator<Item = Block> + '_ {
    (0..n).map(move |i| {
        let mut b = like.clone();
        if let Block::Paragraph(p) = &mut b {
            p.id = 1_000_000 + i as u32;
        }
        b
    })
}
/// A table of one column with a paragraph in each cell.
fn tall(e: &mut Editor, n: usize) {
    let Block::Table(t) = &mut e.doc.sections[0].blocks[0] else { unreachable!() };
    let row = t.rows[0].clone();
    let like = row.cells[0].blocks[0].clone();
    t.rows = many(&like, n)
        .map(|b| {
            let mut r = row.clone();
            r.cells[0].blocks = vec![b];
            r
        })
        .collect();
}
fn one_cell(s: &str) -> String {
    format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"2000\"/></w:tcPr>{s}</w:tc></w:tr></w:tbl>{}", p("Fin."))
}
/// How long the window waits for the longest of the first readings, in milliseconds.
fn wait_of(e: &Editor, from: u32, n: usize) -> (u128, usize) {
    let none: Shown = &|_| None;
    let t = testdir::CpuTimer::start();
    let (mut c, i, _) = Course::new(&e.doc, TextPos { p: from, i: 0 }, None, None, none).unwrap();
    let mut worst = t.elapsed();
    for k in i..i + n {
        let t = testdir::CpuTimer::start();
        c.get(&e.doc, k, none);
        worst = worst.max(t.elapsed());
    }
    (worst.as_millis(), c.phrases.iter().map(|f| f.text.len()).sum())
}
fn size(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}
#[test]
fn a_note_cited_very_often() {
    let mut e = editor_with(&p("Una frase."));
    let q = e.start().p;
    let s = e.insert_note((TextPos { p: q, i: 10 }, TextPos { p: q, i: 10 }), false).unwrap();
    e.write(s, &"De la nota larga. ".repeat(300), &[]).unwrap();
    let n = size("CITED", 100_000);
    let Block::Paragraph(p) = &mut e.doc.sections[0].blocks[0] else { unreachable!() };
    let cite = p.chunks.iter().find(|t| matches!(t.content, RunContent::Note(_))).unwrap().clone();
    p.chunks.extend(std::iter::repeat_n(cite, n));
    let r = wait_of(&e, q, 400);
    eprintln!("cited {n}: {r:?}");
    assert!(r.0 < 300 && r.1 < 20_000, "{r:?}");
}
#[test]
fn a_table_without_an_end() {
    let mut e = editor_with(&one_cell(&p("Una celda con algo.")));
    let n = size("CELLS", 100_000);
    tall(&mut e, n);
    let r = wait_of(&e, 1_000_000, 2000);
    eprintln!("cells {n}: {r:?}");
    assert!(r.0 < 300 && r.1 < 1_000_000, "{r:?}");
}
#[test]
fn a_paragraph_without_an_end() {
    let n = size("RUNS", 100_000);
    for s in ["Hola. Adiós. ", "a\n", ".\n\n\n", "\n"] {
        let mut e = editor_with(&p("x"));
        let q = e.start().p;
        let Block::Paragraph(p) = &mut e.doc.sections[0].blocks[0] else { unreachable!() };
        let mut run = p.chunks[0].clone();
        run.content = RunContent::Text(s.into());
        p.chunks = std::iter::repeat_n(run, n).collect();
        p.chunks.push(e_run("fin", &p.chunks[0]));
        let r = wait_of(&e, q, 10);
        eprintln!("runs {n} of {s:?}: {r:?}");
        assert!(r.0 < 1500, "{r:?}");
    }
}
fn e_run(s: &str, like: &Run) -> Run {
    Run { content: RunContent::Text(s.into()), ..like.clone() }
}
/// Back over what has nothing to say, and in a table by parts, with the same phrases as onwards.
#[test]
fn back_through_a_long_one() {
    let none: Shown = &|_| None;
    let mut e = editor_with(&format!("{}{}<w:p/>{}", p("Antes."), one_cell(&p("Una celda.")), p("Después.")));
    let first = e.start().p;
    let t = e.doc.sections[0].blocks.remove(1);
    e.doc.sections[0].blocks.insert(0, t);
    tall(&mut e, 1300);
    e.doc.sections[0].blocks.swap(0, 1);
    let gap = e.doc.sections[0].blocks.iter().find(|b| matches!(b, Block::Paragraph(p) if p.logical().is_empty())).unwrap().clone();
    let at = e.doc.sections[0].blocks.len() - 1;
    e.doc.sections[0].blocks.splice(at..at, many(&gap, size("EMPTY", 100_000)).map(|mut b| {
        if let Block::Paragraph(p) = &mut b {
            p.id += 1_000_000;
        }
        b
    }));
    let (mut c, i, _) = Course::new(&e.doc, TextPos { p: first, i: 0 }, None, None, none).unwrap();
    let mut on = vec![];
    while let Some(f) = c.get(&e.doc, i + on.len(), none) {
        on.push(f.text.clone());
    }
    assert_eq!(on.len(), 1303);
    let last = match e.doc.sections[0].blocks.last() {
        Some(Block::Paragraph(p)) => p.id,
        _ => unreachable!(),
    };
    let (mut c, mut i, _) = Course::new(&e.doc, TextPos { p: last, i: 0 }, None, None, none).unwrap();
    let t = testdir::CpuTimer::start();
    let mut back = vec![];
    for _ in 0..on.len() {
        back.push(c.get(&e.doc, i, none).unwrap().text.clone());
        i = c.before(&e.doc, i, false, none).0;
    }
    eprintln!("back: {:?}", t.elapsed());
    back.reverse();
    assert_eq!(back, on);
    // From the middle of the table, only what is after it is read.
    let (mut c, i, _) = Course::new(&e.doc, TextPos { p: 1_000_900, i: 0 }, None, None, none).unwrap();
    let mut left = 0;
    while c.get(&e.doc, i + left, none).is_some() {
        left += 1;
    }
    assert_eq!(left, 402);
    // And only the cells that are asked for.
    let only = [1_000_003, 1_000_004, 1_001_200].into();
    let (mut c, i, _) = Course::new(&e.doc, TextPos { p: 1_000_003, i: 0 }, None, Some(&only), none).unwrap();
    assert!(c.get(&e.doc, i + 2, none).is_some() && c.get(&e.doc, i + 3, none).is_none());
}
