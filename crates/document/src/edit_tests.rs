use crate::edit::*;
use crate::*;
use ooxml::Package;

pub(crate) fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
pub(crate) fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.logical()));
    }
    v
}
fn xml(e: &mut Editor) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap()
}
fn pos_at(e: &Editor, p: usize, i: u32) -> TextPos {
    let mut s = e.start();
    for _ in 0..p {
        s.p = e.neighbor(s.p, 1).unwrap();
    }
    TextPos { i, ..s }
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}

#[test]
fn type_delete_and_undo() {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for c in ["H", "o", "l", "a", " ", "ñ"] {
        s = e.write(s, c, &[]).unwrap();
    }
    assert_eq!(texts(&e), ["Hola ñ"]);
    s = e.split(s).unwrap();
    s = e.write(s, "a\tb\nc", &[]).unwrap();
    assert_eq!(texts(&e), ["Hola ñ", "a\tb\nc"]);
    s = e.delete_forward(s.1, -1, false).unwrap();
    s = e.delete_forward(s.1, -1, false).unwrap();
    assert_eq!(texts(&e)[1], "a\tb");
    s = e.delete_forward(TextPos { i: 0, ..s.1 }, -1, false).unwrap();
    assert_eq!(texts(&e), ["Hola ña\tb"]);
    assert_eq!(s.1.i, 7);
    let x = xml(&mut e);
    assert!(x.contains("<w:tab/>") && x.contains("xml:space") == x.contains("Hola ñ<") && e.is_modified());
    while e.undo(false).is_some() {}
    assert_eq!(texts(&e), [""]);
    assert!(!e.is_modified());
    while e.undo(true).is_some() {}
    assert_eq!(texts(&e), ["Hola ña\tb"]);
    // The first six letters are a single step.
    let mut n = 0;
    while e.undo(false).is_some() {
        n += 1;
    }
    assert!(n <= 6, "{n}");
}

#[test]
fn format_splits_runs() {
    let mut e = editor_with(&p("uno dos tres"));
    let s = (pos_at(&e, 0, 4), pos_at(&e, 0, 7));
    e.format_value(s, &[CharFormat::Bold(true), CharFormat::Color(Some(0xFF0000)), CharFormat::Size(20.)]).unwrap();
    assert_eq!(texts(&e), ["uno dos tres"]);
    let q = e.paragraph(s.0.p).unwrap();
    let v: Vec<_> = q.chunks.iter().map(|t| (matches!(&t.content, RunContent::Text(x) if x == "dos"), t.prop.bold, t.prop.size)).collect();
    assert_eq!(v, [(false, false, 11.), (true, true, 20.), (false, false, 11.)]);
    // What is typed after inherits, and removing it leaves no trace in the rest.
    let t = e.write((s.1, s.1), "X", &[]).unwrap();
    assert!(e.paragraph(s.0.p).unwrap().chunks.iter().any(|t| matches!(&t.content, RunContent::Text(x) if x == "dosX")));
    e.write(t, "Y", &[CharFormat::Bold(false)]).unwrap();
    assert!(e.paragraph(s.0.p).unwrap().chunks.iter().any(|t| matches!(&t.content, RunContent::Text(x) if x == "Y") && !t.prop.bold));
    xml(&mut e);
}

#[test]
fn nothing_is_lost() {
    let unusual = "<w:p w:rsidR=\"00AA\"><w:pPr><w:jc w:val=\"center\"/><w:cosaRara w:val=\"7\"/></w:pPr><w:bookmarkStart w:id=\"1\" w:name=\"aqui\"/><w:r><w:t>antes </w:t></w:r><w:hyperlink r:id=\"rId9\"><w:r><w:t>enlace</w:t></w:r></w:hyperlink><w:bookmarkEnd w:id=\"1\"/><w:r><w:t> después</w:t></w:r></w:p>";
    let mut e = editor_with(unusual);
    // At the end of a link, typing goes outside it.
    e.write((pos_at(&e, 0, 12), pos_at(&e, 0, 12)), "!", &[]).unwrap();
    let x = xml(&mut e);
    assert!(x.contains("cosaRara") && x.contains("aqui") && x.contains("00AA") && x.contains("<w:t>enlace</w:t>"), "{x}");
    assert_eq!(texts(&e), ["antes enlace! después"]);
    let s = e.split((pos_at(&e, 0, 8), pos_at(&e, 0, 8))).unwrap();
    assert_eq!(texts(&e), ["antes en", "lace! después"]);
    assert_eq!(s.1, pos_at(&e, 1, 0));
    let x = xml(&mut e);
    assert_eq!(x.matches("w:hyperlink r:id").count(), 2);
    assert_eq!(x.matches("bookmarkStart").count(), 1);
    e.delete((pos_at(&e, 0, 6), pos_at(&e, 1, 4))).unwrap();
    assert_eq!(texts(&e), ["antes ! después"]);
    assert!(!xml(&mut e).contains("hyperlink"));
}

#[test]
fn sections_and_tables() {
    let t = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"100\"/><w:gridCol w:w=\"100\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let mut e = editor_with(&format!("<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>primera</w:t></w:r></w:p>{}{t}{}", p("medio"), p("fin")));
    assert_eq!(e.doc.sections.len(), 2);
    e.split((pos_at(&e, 0, 3), pos_at(&e, 0, 3))).unwrap();
    assert_eq!((e.doc.sections.len(), texts(&e)[..2].join("|")), (2, "pri|mera".into()));
    // Deleting across the whole table takes it away; between cells it only empties.
    let (a, b) = (pos_at(&e, 3, 0), pos_at(&e, 4, 1));
    e.delete((a, b)).unwrap();
    assert_eq!(texts(&e), ["pri", "mera", "medio", "", "", "fin"]);
    e.undo(false);
    let c = pos_at(&e, 3, 1);
    e.table(c, false, false).unwrap();
    e.table(c, true, false).unwrap();
    assert_eq!(texts(&e), ["pri", "mera", "medio", "a", "", "b", "", "", "", "fin"]);
    e.table(c, true, true).unwrap();
    e.table(pos_at(&e, 4, 0), false, true).unwrap();
    assert_eq!(texts(&e).len(), 6);
    xml(&mut e);
    // Backspace after a table does not break it.
    let f = pos_at(&e, 5, 0);
    assert_eq!(e.delete_forward(f, -1, false).unwrap().1, f);
    e.delete((pos_at(&e, 2, 2), f)).unwrap();
    assert_eq!(texts(&e), ["pri", "mera", "mefin"]);
    xml(&mut e);
}

#[test]
fn lists_styles_and_new_tables() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Título", &[]).unwrap();
    let k = e.styles().into_iter().find(|x| x.1 == "Título 1").unwrap().0;
    let s = e.paragraphs_with(s, &ParaFormat::Style(k)).unwrap();
    assert_eq!(e.paragraph(s.1.p).unwrap().end.size, 18.);
    let s = e.split(s).unwrap();
    assert_eq!(e.paragraph(s.1.p).unwrap().end.size, 11.);
    let s = e.write(s, "uno", &[]).unwrap();
    let s = e.paragraphs_with(s, &ParaFormat::List(Some(true))).unwrap();
    let s = e.split(s).unwrap();
    let s = e.write(s, "dos", &[]).unwrap();
    assert_eq!(e.paragraph(s.1.p).unwrap().mark.as_ref().unwrap().text, "2.");
    let s = e.paragraphs_with(s, &ParaFormat::Level(1)).unwrap();
    assert_eq!(e.paragraph(s.1.p).unwrap().mark.as_ref().unwrap().text, "a.");
    let s = e.split(s).unwrap();
    // Out of the inside of the list, and then out of it.
    let s = e.split(s).unwrap();
    assert_eq!(e.paragraph(s.1.p).unwrap().mark.as_ref().unwrap().text, "2.");
    let s = e.split(s).unwrap();
    assert!(e.paragraph(s.1.p).unwrap().mark.is_none());
    let s = e.paragraphs_with(s, &ParaFormat::Align(Align::Center)).unwrap();
    let s = e.insert_table(s, 2, 3).unwrap();
    assert!(e.in_table(s.1.p));
    let s = e.write(s, "celda", &[]).unwrap();
    let s = e.insert_image(s, b"\x89PNG\r\n\x1a\nnada".to_vec(), "png", 100, 50).unwrap();
    assert_eq!(e.logical(s.1.p), "celda\u{1}");
    let b = e.bytes().unwrap();
    let mut f = Editor::new(b).unwrap();
    assert_eq!(texts(&f), texts(&e));
    assert!(f.styles().iter().any(|x| x.1 == "Título 1" && !x.0.starts_with('+')));
    f.remove_table(pos_at(&f, 5, 0)).unwrap();
    xml(&mut f);
}

/// A page break in a cell is a step of its own, not the end of what was being typed.
#[test]
fn a_break_in_a_cell_is_undone_alone() {
    let mut e = editor_with(&p("uno"));
    let at = pos_at(&e, 0, 3);
    let s = e.insert_table((at, at), 1, 1).unwrap();
    let s = e.write(s, "celda", &[]).unwrap();
    let c = s.1.p;
    for b in ["\u{c}", "\u{b}"] {
        e.write((TextPos { p: c, i: 5 }, TextPos { p: c, i: 5 }), b, &[]).unwrap();
        assert_ne!(e.logical(c), "celda");
        e.undo(false).unwrap();
        assert_eq!(e.logical(c), "celda");
    }
}

#[test]
fn paste_and_replace() {
    let mut e = editor_with(&format!("{}{}", p("Casa casa"), p("otra <w:b/>").replace("<w:b/>", "CASA")));
    let s = e.paste_text((pos_at(&e, 0, 4), pos_at(&e, 0, 4)), "1\r\n2\n3").unwrap();
    assert_eq!(texts(&e), ["Casa1", "2", "3 casa", "otra CASA"]);
    assert_eq!(s.1, pos_at(&e, 2, 1));
    let (n, _) = e.replace("casa", "piso", None, s).unwrap();
    assert_eq!((n, texts(&e).join("|")), (3, "Piso1|2|3 piso|otra PISO".into()));
    let r = e.copy((pos_at(&e, 0, 4), pos_at(&e, 2, 1))).unwrap();
    let s = e.paste((pos_at(&e, 3, 5), pos_at(&e, 3, 5)), &r).unwrap();
    assert_eq!(texts(&e).join("|"), "Piso1|2|3 piso|otra 1|2|3PISO");
    assert_eq!(s.1, pos_at(&e, 5, 1));
    let r = e.copy((pos_at(&e, 0, 0), pos_at(&e, 0, 2))).unwrap();
    let s = e.paste((pos_at(&e, 4, 1), pos_at(&e, 4, 1)), &r).unwrap();
    assert_eq!((texts(&e)[4].as_str(), s.1.i), ("2Pi", 3));
    xml(&mut e);
}

#[test]
fn word_breaks() {
    assert_eq!(skip("hola mundo", 10, -1, true), 5);
    assert_eq!(skip("hola mundo", 0, 1, true), 5);
    assert_eq!(skip("e\u{301}a", 0, 1, false), 3);
    assert_eq!(skip("ae\u{301}", 4, -1, false), 1);
    assert_eq!(find_in("ÁRBOL árbol", "árbol"), [(0, 6), (7, 13)]);
}

/// A guide is always over something, and has what a file needs.
fn whole_guides(e: &Editor, when: &str) {
    e.tree.root.walk(&mut |x| {
        if x.is("ruby") {
            let parts: String = x.elems().map(|y| y.local()).collect::<Vec<_>>().join(" ");
            let bad = {
                let mut n = 0;
                x.walk(&mut |y| n += usize::from(y.is("ruby")));
                n > 1
            } || x.child("rubyBase").is_none_or(|b| b.elems().next().is_none());
            assert!(parts == "rubyPr rt rubyBase" && !bad, "{when}: {parts}");
        }
    });
}

/// Random edits: the text comes out as in a simple model, everything can be undone and it saves well.
#[test]
fn random() {
    let chunks = ["<w:r><w:t>hola </w:t></w:r>", "<w:hyperlink r:id=\"x\"><w:r><w:rPr><w:b/></w:rPr><w:t>enlace ñ</w:t></w:r></w:hyperlink>", "<w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/></w:r>", "<w:ins w:id=\"1\"><w:r><w:t>nuevo</w:t></w:r></w:ins>", "<w:sdt><w:sdtPr><w:id w:val=\"5\"/></w:sdtPr><w:sdtContent><w:r><w:t>control</w:t></w:r></w:sdtContent></w:sdt>", "<w:r><w:t></w:t></w:r>", "<w:r><w:rPr><w:b/></w:rPr><w:ruby><w:rubyPr><w:hps w:val=\"10\"/></w:rubyPr><w:rt><w:r><w:t>guía</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>bajo</w:t></w:r><w:r><w:t>ñ</w:t></w:r></w:rubyBase></w:ruby></w:r>"];
    for seed in 1..200u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut r = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as usize
        };
        let body: String = (0..4).map(|_| format!("<w:p>{}</w:p>", (0..r(5)).map(|_| chunks[r(chunks.len())]).collect::<String>())).collect();
        let mut e = editor_with(&body);
        let initial = texts(&e);
        let mut hist = vec![];
        for _ in 0..40 {
            let t = texts(&e);
            let mut position = || {
                let p = r(t.len());
                let c: Vec<usize> = t[p].char_indices().map(|c| c.0).chain([t[p].len()]).collect();
                (p, c[r(c.len())])
            };
            let (mut a, mut b) = (position(), position());
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            let s = (pos_at(&e, a.0, a.1 as u32), pos_at(&e, b.0, b.1 as u32));
            let mut want = t.clone();
            let new = ["Z", "q w", "t\tu", "ñ\n"][r(4)];
            let queue = want[b.0][b.1..].to_string();
            want[a.0].truncate(a.1);
            want.drain(a.0 + 1..=b.0);
            let op = r(6);
            let d = match op {
                0 => {
                    want[a.0] += &queue;
                    e.delete(s)
                }
                1 => {
                    want.insert(a.0 + 1, queue);
                    e.split(s)
                }
                2 => {
                    want = t.clone();
                    e.format_value(s, &[CharFormat::Italic(true)])
                }
                3 => {
                    let z = &mut want[a.0];
                    *z += "uno";
                    want.insert(a.0 + 1, format!("dos{queue}"));
                    e.paste_text(s, "uno\ndos")
                }
                4 => {
                    want = t.clone();
                    let c = e.copy(s).unwrap();
                    let v: Vec<String> = if a.0 == b.0 { vec![t[a.0][a.1..b.1].into()] } else { (a.0..=b.0).map(|k| if k == a.0 { t[k][a.1..].into() } else if k == b.0 { t[k][..b.1].into() } else { t[k].clone() }).collect() };
                    let w = &mut want[a.0];
                    let rest = w.split_off(a.1);
                    let n = v.len();
                    *w += &v[0];
                    for (k, l) in v.into_iter().enumerate().skip(1) {
                        want.insert(a.0 + k, l);
                    }
                    want[a.0 + n - 1] += &rest;
                    e.paste((s.0, s.0), &c)
                }
                _ => {
                    want[a.0] += &format!("{new}{queue}");
                    e.write(s, new, if op == 5 { &[] } else { &[CharFormat::Bold(true)] })
                }
            };
            let d = d.unwrap_or_else(|m| panic!("{seed} op {op}: {m}"));
            assert_eq!(texts(&e), want, "semilla {seed} op {op} {a:?} {b:?}");
            assert!(e.exists(d.1));
            whole_guides(&e, &format!("seed {seed} op {op}"));
            hist.push(want);
            if r(8) == 0 {
                e.bytes().unwrap();
            }
        }
        e.bytes().unwrap();
        while e.undo(false).is_some() {}
        assert_eq!(texts(&e), initial, "semilla {seed}");
        while e.undo(true).is_some() {}
        assert_eq!(&texts(&e), hist.last().unwrap());
    }
}
#[test]
fn paper_per_section() {
    use ooxml::paper::Page;
    let mut e = editor_with("<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\" w:code=\"1\"/></w:sectPr></w:pPr><w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r></w:p>");
    let s = e.final_();
    assert_eq!(e.section_of(e.start().p), 0);
    assert_eq!(e.section_of(s.p), 1);
    e.page((s, s), Page::Paper(0)).unwrap();
    e.page((s, s), Page::Rotated(true)).unwrap();
    e.page((s, s), Page::Margins(1)).unwrap();
    let m = |e: &Editor, i: usize| { let s = &e.doc.sections[i]; (s.width.round(), s.height.round(), s.margin[0]) };
    assert_eq!(m(&e, 0), (612., 792., 72.));
    assert_eq!(m(&e, 1), (842., 595., 36.));
    let i = e.start();
    e.page((i, i), Page::Paper(2)).unwrap();
    assert_eq!(m(&e, 0), (420., 595., 72.));
    let other = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!((m(&other, 0), m(&other, 1)), (m(&e, 0), m(&e, 1)));
    for _ in 0..4 {
        e.undo(false).unwrap();
    }
    assert_eq!(m(&e, 0), (612., 792., 72.));
}
/// A header with this on the left and on the right.
fn header(left: &str, right: &str) -> HeaderText {
    HeaderText { zones: [left.into(), String::new(), right.into()], more: false }
}
#[test]
fn new_header_and_footer() {
    let mut e = editor_with("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
    let i = e.start();
    assert_eq!(e.header_text(i.p, true), Default::default());
    e.set_header_text((i, i), false, &header("Informe <2026> & más", "")).unwrap();
    e.set_header_text((i, i), true, &header("Pie", "\u{E000}")).unwrap();
    let other = Editor::new(e.bytes().unwrap()).unwrap();
    for e in [&e, &other] {
        let p = e.start().p;
        assert_eq!(e.header_text(p, false), header("Informe <2026> & más", ""));
        assert_eq!(e.header_text(p, true), header("Pie", "\u{E000}"));
    }
    e.set_header_text((i, i), true, &header("", "")).unwrap();
    assert_eq!(e.header_text(i.p, true), Default::default());
    e.undo(false).unwrap();
    assert_eq!(e.header_text(i.p, true).zones[0], "Pie");
    e.bytes().unwrap();
}
/// With each letter in a header all the document was read again.
#[test]
fn typing_in_a_header_reads_only_that_part() {
    let mut e = editor_with(&["<w:p><w:r><w:t>uno</w:t></w:r></w:p>", "<w:p><w:r><w:t>dos</w:t></w:r></w:p>"].concat());
    let i = e.start();
    // Two sections that show the same ones.
    let i = e.section_break((i, i)).unwrap().0;
    let i = TextPos { p: e.neighbor(i.p, -1).unwrap_or(i.p), i: 0 };
    e.set_header_text((i, i), false, &header("Informe", "\u{E000}")).unwrap();
    e.set_header_text((i, i), true, &header("Pie", "")).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    let story = |e: &Editor, s: usize, footer: bool| {
        let s = &e.doc.sections[s];
        let mut v = vec![];
        paragraphs((if footer { &s.footers } else { &s.headers })[0].as_ref().unwrap(), &mut |p| v.push((p.id, p.text())));
        v
    };
    let foot = story(&e, 0, true)[0].0;
    let s = e.insert_table((TextPos { p: foot, i: 3 }, TextPos { p: foot, i: 3 }), 2, 2).unwrap();
    let cell = s.1;
    for at in [TextPos { p: foot, i: 1 }, cell] {
        let mut s = (at, at);
        e.take_change();
        for c in ["a", "b"] {
            s = e.write(s, c, &[]).unwrap();
            assert_eq!((e.take_change(), e.reread_alone), (Change::Story, true), "{c}");
        }
        s = e.split(s).unwrap();
        assert_eq!((e.take_change(), e.reread_alone), (Change::Story, true));
        s = e.write(s, "c", &[]).unwrap();
        assert!(e.reread_alone);
        s = e.delete((TextPos { i: 0, ..s.1 }, s.1)).unwrap();
        e.delete_forward(s.1, -1, false).unwrap();
        assert!(e.reread_alone);
        let v = story(&e, 0, true);
        assert_eq!(v, story(&e, 1, true));
        assert!(v.iter().any(|x| x.1.contains("ab")), "{v:?}");
        // What is saved says the same.
        let o = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(story(&o, 1, true).iter().map(|x| &x.1).eq(v.iter().map(|x| &x.1)));
    }
}
/// All that was in the table of the body was read again, with the tables inside others.
#[test]
fn typing_in_a_cell_reads_only_that_cell() {
    let mut e = Editor::blank();
    let at = e.start();
    // The style gives the first row and the odd ones another look.
    let look = e.table_looks("").into_iter().find(|l| l.own.is_some_and(|o| o.0 == LookKind::Bands)).unwrap();
    let look = TableLook { style: look.style, parts: [true, false, true, false, true, false] };
    let mut s = e.insert_table_as((at, at), 3, 2, true, &NewLook::Style(look)).unwrap();
    s = e.write(s, "fuera", &[]).unwrap();
    s = e.split(s).unwrap();
    s = e.insert_table(s, 2, 2).unwrap();
    for row in 0..3 {
        for c in ["a", " b", "ñ"] {
            s = e.write(s, c, &[]).unwrap();
            assert!(e.cell_alone, "{row} {c}");
            assert!(matches!(e.take_change(), Change::Paragraph(0, 0) | Change::All));
        }
        s = e.split(s).unwrap();
        assert!(e.cell_alone);
        s = e.write(s, "c", &[CharFormat::Bold(true)]).unwrap();
        assert!(e.cell_alone);
        let from = TextPos { i: 0, ..s.1 };
        s = e.delete((from, s.1)).unwrap();
        s = e.delete_forward(s.1, -1, false).unwrap();
        assert!(e.cell_alone);
        assert!(e.paragraph(s.1.p).unwrap().text().ends_with("a bñ"));
        e.take_change();
        let p = e.neighbor(s.1.p, 1).unwrap();
        s = (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    }
}
#[test]
fn next_to_a_field_types_outside() {
    let field = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> SAVEDATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>hoy</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let one = "<w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText> SAVEDATE </w:instrText><w:fldChar w:fldCharType=\"separate\"/><w:t>hoy</w:t><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let simple = "<w:fldSimple w:instr=\"SAVEDATE\"><w:r><w:t>hoy</w:t></w:r></w:fldSimple>";
    for (k, c) in [field, one, simple].iter().enumerate() {
        for (before, following) in [("", ""), ("<w:r><w:t>A</w:t></w:r>", "<w:r><w:t>B</w:t></w:r>"), ("<w:r><w:tab/></w:r>", "")] {
            for s in ["x", "x\ty"] {
                let mut e = editor_with(&format!("<w:p>{before}{c}{following}</w:p>"));
                let p = e.start().p;
                let n = if before.is_empty() { 0 } else { 1 };
                let pos_at = |i| (TextPos { p, i }, TextPos { p, i });
                e.write(pos_at(n + 3), s, &[]).unwrap();
                e.write(pos_at(n), s, &[]).unwrap();
                let a = match n { 0 => "", _ if before.contains("tab") => "\t", _ => "A" };
                let b = if following.is_empty() { "" } else { "B" };
                assert_eq!(e.logical(p), format!("{a}{s}hoy{s}{b}"), "{k} {before}");
                // Without the field, everything else must remain.
                let x = xml(&mut e);
                let (begin, end) = if k == 2 { ("<w:fldSimple", "</w:fldSimple>") } else { ("<w:fldChar w:fldCharType=\"begin\"/>", "<w:fldChar w:fldCharType=\"end\"/>") };
                let inside = &x[x.find(begin).unwrap()..x.find(end).unwrap()];
                assert!(!inside.contains(">x"), "{k} {inside}");
                // It can be split right there and everything undone.
                e.write(pos_at(n + s.len() as u32 + 3), "", &[]).unwrap();
                while e.can().0 {
                    e.undo(false);
                }
                assert_eq!(e.logical(p), format!("{a}hoy{b}"));
            }
        }
        let mut e = editor_with(&format!("<w:p><w:r><w:t>A</w:t></w:r>{c}<w:r><w:t>B</w:t></w:r></w:p>"));
        let p = e.start().p;
        let s = e.write((TextPos { p, i: 1 }, TextPos { p, i: 4 }), "ayer", &[]).unwrap();
        assert_eq!(e.logical(p), "AayerB");
        assert!(!xml(&mut e).contains("DATE"), "{k}");
        e.split(s).unwrap();
        e.undo(false);
        e.undo(false);
        e.delete((TextPos { p, i: 0 }, TextPos { p, i: 5 })).unwrap();
        assert!(!xml(&mut e).contains("fld"), "{k}");
        e.undo(false);
        e.split((TextPos { p, i: 4 }, TextPos { p, i: 4 })).unwrap();
        let x = xml(&mut e);
        assert!(x.find("B</w:t>").unwrap() > x.rfind("<w:p>").unwrap() && (k == 2 || x.rfind("\"end\"").unwrap() < x.rfind("<w:p>").unwrap()), "{x}");
    }
}
#[test]
fn next_to_a_word_emoji() {
    let ac = "<w:r><mc:AlternateContent xmlns:mc=\"m\"><mc:Choice Requires=\"w16se\"><w16se:symEx xmlns:w16se=\"s\"/></mc:Choice><mc:Fallback><w:t>😀</w:t></mc:Fallback></mc:AlternateContent></w:r>";
    let mut e = editor_with(&format!("<w:p>{ac}</w:p>"));
    let f = e.final_();
    e.write((f, f), " yo", &[]).unwrap();
    let i = e.start();
    e.write((i, i), "y ", &[]).unwrap();
    assert_eq!(e.logical(i.p), "y 😀 yo");
    let x = xml(&mut e);
    assert!(x.contains("<w:t>😀</w:t></mc:Fallback>") && x.contains("symEx"), "{x}");
    e.delete((TextPos { p: i.p, i: 2 }, TextPos { p: i.p, i: 6 })).unwrap();
    assert_eq!(e.logical(i.p), "y  yo");
    assert!(!xml(&mut e).contains("AlternateContent"));
}
#[test]
fn linked_control_is_unlinked() {
    let pr = "<w:sdtPr><w:alias w:val=\"T\"/><w:showingPlcHdr/><w:dataBinding w:xpath=\"x\"/></w:sdtPr>";
    let mut e = editor_with(&format!("<w:sdt>{pr}<w:sdtContent><w:p><w:r><w:t>viejo</w:t></w:r></w:p></w:sdtContent></w:sdt><w:p><w:sdt>{pr}<w:sdtContent><w:r><w:t>otro</w:t></w:r></w:sdtContent></w:sdt><w:r><w:t>fuera</w:t></w:r></w:p>"));
    let (a, b) = (e.start(), e.final_());
    e.write((b, b), "x", &[]).unwrap();
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 2);
    assert!(!e.unlinked);
    e.write((a, a), "x", &[]).unwrap();
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 1);
    assert!(std::mem::take(&mut e.unlinked));
    // Once: it is no longer linked.
    e.write((a, a), "y", &[]).unwrap();
    assert!(!e.unlinked);
    let d = TextPos { p: b.p, i: 2 };
    e.write((d, d), "x", &[]).unwrap();
    assert!(std::mem::take(&mut e.unlinked));
    let x = xml(&mut e);
    assert!(!x.contains("dataBinding") && !x.contains("showingPlcHdr") && x.contains("alias"));
    while e.can().0 {
        e.undo(false);
    }
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 2);
}
#[test]
fn undo_to_limit_stays_modified() {
    let mut e = editor_with("<w:p/>");
    for _ in 0..MAX_STEPS + 5 {
        let f = e.final_();
        e.split((f, f)).unwrap();
    }
    while e.can().0 {
        e.undo(false);
    }
    assert!(e.is_modified());
}

// ---------- Track changes ----------

fn tracking(body: &str) -> Editor {
    let mut e = editor_with(body);
    e.author = "Ana".into();
    e.doc.track_changes = true;
    e
}
fn changes(e: &Editor) -> Vec<(String, RevisionKind)> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let (Some(c), RunContent::Text(x)) = (&t.prop.change, &t.content) {
                    v.push((x.to_string(), c.kind));
                }
            }
        });
    }
    v
}

#[test]
fn track_typing_and_deleting() {
    let mut e = tracking(&p("Hola mundo"));
    let mut s = (pos_at(&e, 0, 5), pos_at(&e, 0, 5));
    for c in ["n", "u", "e", "v", "o", " "] {
        s = e.write(s, c, &[]).unwrap();
    }
    assert_eq!(texts(&e), ["Hola nuevo mundo"]);
    assert_eq!(changes(&e), [("nuevo ".to_string(), RevisionKind::Inserted)]);
    assert!(e.doc.has_changes);
    let x = xml(&mut e);
    assert!(x.contains("w:author=\"Ana\"") && x.matches("<w:ins ").count() == 1, "{x}");
    // Deleting your own text really removes it; earlier text is left struck through.
    s = e.delete_forward(s.1, -1, false).unwrap();
    assert_eq!(texts(&e), ["Hola nuevomundo"]);
    let mut c = TextPos { i: 4, ..s.1 };
    for _ in 0..4 {
        c = e.delete_forward(c, -1, false).unwrap().1;
    }
    assert_eq!(c.i, 0);
    assert_eq!(texts(&e), ["Hola nuevomundo"]);
    assert_eq!(changes(&e), [("Hola".to_string(), RevisionKind::Deleted), ("nuevo".to_string(), RevisionKind::Inserted)]);
    let x = xml(&mut e);
    assert_eq!(x.matches("<w:del ").count(), 1, "los borrados seguidos van juntos: {x}");
    assert!(x.contains(">Hola</w:delText>"), "{x}");
    // Delete skips deleted text.
    let d = e.delete_forward(TextPos { i: 10, ..c }, 1, false).unwrap();
    assert_eq!(d.1.i, 11);
    // Reading the saved file again gives the same.
    let b = e.bytes().unwrap();
    let mut another = Editor::new(b).unwrap();
    assert_eq!(texts(&another), ["Hola nuevomundo"]);
    assert_eq!(changes(&another), changes(&e));
    assert!(another.doc.track_changes, "el registro sigue activo al abrirlo");
    another.doc.track_changes = false;
    // Accepting everything leaves the text as it looks accepted.
    let s0 = (another.start(), another.start());
    another.resolve_all_changes(s0, true).unwrap();
    assert_eq!(texts(&another), [" nuevoundo"]);
    let x = xml(&mut another);
    assert!(!x.contains("<w:ins") && !x.contains("<w:del") && !x.contains("delText"), "{x}");
    another.undo(false).unwrap();
    another.resolve_all_changes(s0, false).unwrap();
    assert_eq!(texts(&another), ["Hola mundo"]);
    assert!(changes(&another).is_empty());
    while e.undo(false).is_some() {}
    assert_eq!(texts(&e), ["Hola mundo"]);
    assert!(!xml(&mut e).contains("<w:ins"));
}

#[test]
fn track_paragraphs_and_resolve_one() {
    let mut e = tracking(&format!("{}{}", p("uno"), p("dos")));
    let s = (pos_at(&e, 0, 3), pos_at(&e, 0, 3));
    let s = e.split(s).unwrap();
    e.write(s, "medio", &[]).unwrap();
    assert_eq!(texts(&e), ["uno", "medio", "dos"]);
    assert!(xml(&mut e).contains("<w:rPr><w:ins "));
    // Deleting between paragraphs marks the paragraph mark as deleted.
    e.delete((pos_at(&e, 1, 5), pos_at(&e, 2, 1))).unwrap();
    assert_eq!(texts(&e), ["uno", "medio", "dos"]);
    assert!(xml(&mut e).contains("<w:rPr><w:del "));
    // Next change from the beginning: the inserted paragraph break.
    let c = e.next_change(e.start(), 1).unwrap();
    assert_eq!((c.0.i, c.1.i), (3, 3));
    let c2 = e.next_change(c.1, 1).unwrap();
    assert_eq!((c2.0.i, c2.1.i), (0, 5));
    // Rejecting the paragraph insertion joins the first two.
    e.decide(c, false).unwrap();
    assert_eq!(texts(&e), ["unomedio", "dos"]);
    // Accepting the deletion of the mark joins with the next one.
    e.resolve_all_changes((e.start(), e.start()), true).unwrap();
    assert_eq!(texts(&e), ["unomedioos"]);
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(texts(&e), ["uno", "medio", "dos"]);
}

#[test]
fn type_next_to_deleted_untracked() {
    let mut e = editor_with("<w:p><w:r><w:t>ab</w:t></w:r><w:del w:id='1' w:author='Luis'><w:r><w:delText>XY</w:delText></w:r></w:del><w:r><w:t>cd</w:t></w:r></w:p>");
    assert_eq!(texts(&e), ["abXYcd"]);
    // Typed right after deleted text is not left deleted.
    e.write((pos_at(&e, 0, 4), pos_at(&e, 0, 4)), "z", &[]).unwrap();
    e.write((pos_at(&e, 0, 3), pos_at(&e, 0, 3)), "q", &[]).unwrap();
    assert_eq!(texts(&e), ["abXqYzcd"]);
    assert_eq!(changes(&e).iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["X", "Y"]);
    e.resolve_all_changes((e.start(), e.start()), true).unwrap();
    assert_eq!(texts(&e), ["abqzcd"]);
}

#[test]
fn copy_without_deleted() {
    let e = editor_with("<w:p><w:r><w:t>ab</w:t></w:r><w:del w:id='1' w:author='Luis'><w:r><w:delText>XY</w:delText></w:r></w:del><w:ins w:id='2' w:author='Luis'><w:r><w:t>cd</w:t></w:r></w:ins></w:p>");
    let r = e.copy((e.start(), e.final_())).unwrap();
    let mut o = String::new();
    r.0[0].write(&mut o);
    assert!(!o.contains("XY") && !o.contains("ins") && o.contains("cd"), "{o}");
}

// ---------- Comments, notes, links, bookmarks, table of contents and paragraph ----------

fn part(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    Package::from_bytes(b).unwrap().part(n).map(|x| String::from_utf8(x.to_vec()).unwrap()).unwrap_or_default()
}

/// The comments on no text of LibreOffice: only the reference, sometimes several together.
#[test]
fn comments_at_a_point_reply_resolve_and_delete() {
    let mut e = editor_with(&format!("{}<w:p/>", p("Hola mundo cruel")));
    let at = |e: &Editor, i| (pos_at(e, 0, i), pos_at(e, 0, i));
    for (i, t) in [(7, "uno"), (8, "dos")] {
        e.set_comment(at(&e, i), t).unwrap();
    }
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut x = xml(&mut e);
    while let Some(i) = x.find("<w:commentRange") {
        let end = i + x[i..].find("/>").unwrap() + 2;
        x.replace_range(i..end, "");
    }
    q.set("word/document.xml", x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let shown = |e: &Editor| -> Vec<(String, String)> {
        let q = e.paragraph(e.start().p).unwrap();
        q.chunks.iter().filter_map(|t| if let RunContent::Text(s) = &t.content { Some((s.clone(), t.prop.comment.as_deref()?.to_string())) } else { None }).collect()
    };
    assert_eq!(shown(&e), [("mundo".to_string(), "1 0".to_string())]);
    assert_eq!((texts(&e), e.comment_at(pos_at(&e, 0, 7))), (vec!["Hola mundo cruel".to_string(), String::new()], Some(1)));
    let s = at(&e, 0);
    e.reply(s, 0, "respuesta").unwrap();
    let r = e.doc.comments.iter().position(|c| c.text == "respuesta").unwrap();
    assert_eq!(e.doc.comments[r].parent, Some(0));
    assert_eq!(shown(&e)[0].1.split(' ').count(), 3);
    e.resolve_comment(s, 1, true).unwrap();
    assert!(e.doc.comments[1].resolved);
    // Typing next to it leaves it in its place.
    e.write(at(&e, 0), "Ay ", &[]).unwrap();
    assert_eq!(shown(&e)[0].0, "mundo");
    e.delete_comment(s, 0).unwrap();
    assert_eq!((shown(&e), e.doc.comments[0].text.as_str()), (vec![("mundo".to_string(), "0".to_string())], "dos"));
    e.undo(false).unwrap();
    assert_eq!(e.doc.comments.len(), 3);
    while e.undo(false).is_some() {}
    assert_eq!(shown(&e), [("mundo".to_string(), "1 0".to_string())]);
}

/// The numbers of the notes the text leads to, and those there are.
fn note_numbers(e: &mut Editor) -> (Vec<String>, Vec<(String, String)>) {
    let b = e.bytes().unwrap();
    testdir::package::check("with notes", &b);
    let mut q = Package::from_bytes(b).unwrap();
    let mut refs = vec![];
    ooxml::tree::Tree::read(&q.part("word/document.xml").unwrap()).unwrap().root.walk(&mut |x| {
        if x.is("footnoteReference") {
            refs.extend(x.attr("id"));
        }
    });
    let t = ooxml::tree::Tree::read(&q.part("word/footnotes.xml").unwrap()).unwrap();
    let text = |n: &ooxml::tree::Elem| {
        let mut o = String::new();
        n.walk(&mut |x| if x.is("t") { o += &x.text() });
        o.trim().to_string()
    };
    (refs, t.root.elems().filter(|n| n.attr("type").is_none()).map(|n| (n.attr("id").unwrap(), text(n))).collect())
}
#[test]
fn a_copied_note_is_another_note() {
    let mut e = editor_with(&p("Hola mundo"));
    let s = e.insert_note((pos_at(&e, 0, 4), pos_at(&e, 0, 4)), false).unwrap();
    e.write(s, "la nota", &[]).unwrap();
    let clip = e.copy((pos_at(&e, 0, 2), pos_at(&e, 0, 7))).unwrap();
    let end = pos_at(&e, 0, 11);
    e.paste((end, end), &clip).unwrap();
    let (refs, notes) = note_numbers(&mut e);
    assert_eq!((refs.len(), notes.len()), (2, 2), "{refs:?} {notes:?}");
    assert_ne!(refs[0], refs[1]);
    assert!(notes.iter().all(|n| n.1 == "la nota"), "{notes:?}");
    e.undo(false);
    let (refs, notes) = note_numbers(&mut e);
    assert_eq!((refs.len(), notes.len()), (1, 1));
    // What is cut and put elsewhere is still the same one.
    let s = (pos_at(&e, 0, 4), pos_at(&e, 0, 5));
    let clip = e.copy(s).unwrap();
    e.delete(s).unwrap();
    e.paste((pos_at(&e, 0, 0), pos_at(&e, 0, 0)), &clip).unwrap();
    assert_eq!(note_numbers(&mut e), (refs, notes));
    // In a note there are no notes.
    let inside = e.insert_note((pos_at(&e, 0, 6), pos_at(&e, 0, 6)), false).unwrap();
    e.paste(inside, &clip).unwrap();
    assert_eq!(note_numbers(&mut e).0.len(), 2);
}
/// Up to 0.5.0 they could be put there, and other programs do not open it.
#[test]
fn notes_and_comments_of_a_header_go_to_their_place() {
    let mut e = editor_with(&p("Cuerpo"));
    let at = |e: &Editor, i| (pos_at(e, 0, i), pos_at(e, 0, i));
    for t in ["usada", "perdida"] {
        let s = e.insert_note(at(&e, 6), false).unwrap();
        e.write(s, t, &[]).unwrap();
    }
    e.set_comment((pos_at(&e, 0, 0), pos_at(&e, 0, 6)), "del encabezado").unwrap();
    e.set_header_text(at(&e, 0), false, &header("Arriba", "")).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let name = q.names().find(|n| ["word/header", "word/encabezado"].iter().any(|k| n.starts_with(k))).unwrap().to_string();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let body = text(&mut q, "word/document.xml");
    // The text keeps only the mark of a note, and the header has those of both and the comment.
    let mark = |id: &str| format!("<w:footnoteReference w:id=\"{id}\"/>");
    let ids: Vec<&str> = body.split("<w:footnoteReference w:id=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
    let (lost, used) = (ids[0], ids[1]);
    let i = body.find("<w:commentReference").unwrap();
    let comment = &body[i..i + body[i..].find("/>").unwrap() + 2];
    let head = text(&mut q, &name).replacen("<w:t", &format!("{comment}{}{}<w:t", mark(used), mark(lost)), 1);
    q.set("word/document.xml", body.replace(&mark(lost), "").replace(comment, "").into_bytes());
    q.set(&name, head.into_bytes());
    assert!(edit::damaged(&mut q));
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    assert!(e.mend() && !e.is_modified());
    let b = e.bytes().unwrap();
    // Once saved there is nothing else to say.
    assert!(!e.mend());
    testdir::package::check("mended", &b);
    let mut q = Package::from_bytes(b).unwrap();
    let (body, head) = (text(&mut q, "word/document.xml"), text(&mut q, &name));
    assert!(!head.contains("Reference"), "{head}");
    // One of them was still in the text, and this is all there is of the other.
    assert!(head.contains(" (perdida)") && !head.contains("usada"), "{head}");
    assert!(body.contains(comment) && body.contains(&mark(used)), "{body}");
    assert!(!edit::damaged(&mut q));
    let mut o = Editor::from_package(q).unwrap();
    assert!(!o.mend() && o.doc.comments[0].text == "del encabezado");
    assert_eq!(o.comment_at(o.start()), e.comment_at(e.start()));
}
/// A small file cannot ask for more memory than there is, nor for minutes.
#[test]
fn thousands_of_marks_in_a_header() {
    const N: usize = 100_000;
    let mut e = editor_with(&p("Cuerpo"));
    let at = |e: &Editor| (e.start(), e.start());
    let s = e.insert_note(at(&e), false).unwrap();
    e.write(s, &"larga ".repeat(20_000), &[]).unwrap();
    e.set_header_text(at(&e), false, &header("Arriba", "")).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let name = q.names().find(|n| ["word/header", "word/encabezado"].iter().any(|k| n.starts_with(k))).unwrap().to_string();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let body = text(&mut q, "word/document.xml");
    let i = body.find("<w:footnoteReference").unwrap();
    let mark = &body[i..i + body[i..].find("/>").unwrap() + 2];
    let marks: String = (0..N).map(|k| format!("<w:r>{mark}</w:r><w:r><w:commentReference w:id=\"{k}\"/></w:r>")).collect();
    let head = text(&mut q, &name).replacen("</w:p>", &format!("{marks}</w:p>"), 1);
    let half: String = (0..N / 2).map(|k| format!("<w:r><w:commentReference w:id=\"{k}\"/></w:r>")).collect();
    q.set("word/document.xml", body.replace(mark, "").replacen("</w:p>", &format!("{half}</w:p>"), 1).into_bytes());
    q.set(&name, head.into_bytes());
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let mut e = Editor::new(b).unwrap();
    let d = t.elapsed();
    assert!(d.as_secs_f32() < 6., "{d:?}");
    e.q.refresh();
    let i = e.others.iter().position(|p| p.name == name).unwrap();
    let head = String::from_utf8(e.others[i].tree.write()).unwrap();
    assert_eq!((head.matches("larga larga").count() > 0, head.matches(" (larga").count(), head.matches("Reference").count()), (true, 1, 0));
    assert_eq!(xml(&mut e).matches("<w:commentReference").count(), N);
}
/// A picture, after a shape and in a document opened again.
#[test]
fn drawings_have_numbers_of_their_own() {
    let mut e = editor_with(&p("Hola"));
    let at = |e: &Editor| (e.start(), e.start());
    let ids = |e: &mut Editor| -> Vec<String> {
        let mut v: Vec<String> = xml(e).split("<wp:docPr id=\"").skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect();
        v.sort();
        v
    };
    let distinct = |v: &[String]| v.windows(2).all(|w| w[0] != w[1]);
    for k in 0..3 {
        e.insert_image(at(&e), crate::edit::mend_tests::PNG.to_vec(), "png", 4, 4).unwrap();
        if k == 1 {
            let f = NewShape { kind: ShapeKind::Rounded, fill: None, shape_outline: None, text: String::new(), width: 50., height: 50., x: None, y: 0. };
            e.insert_shape(at(&e), &f).unwrap();
        }
    }
    let v = ids(&mut e);
    assert!(v.len() == 4 && distinct(&v), "{v:?}");
    let clip = e.copy((e.start(), TextPos { i: 2, ..e.start() })).unwrap();
    e.paste(at(&e), &clip).unwrap();
    let v = ids(&mut e);
    assert!(v.len() > 4 && distinct(&v), "{v:?}");
}
/// Word knows them by their name, in the language of who made the document.
#[test]
fn copied_text_takes_its_comments() {
    let mut e = editor_with(&[p("uno dos tres"), p("cuatro")].concat());
    e.set_comment((pos_at(&e, 0, 4), pos_at(&e, 0, 7)), "nota").unwrap();
    e.reply((e.start(), e.start()), 0, "vale").unwrap();
    e.resolve_comment((e.start(), e.start()), 0, true).unwrap();
    let all = |e: &Editor| e.doc.comments.iter().map(|c| (c.text.clone(), c.parent.map(|p| e.doc.comments[p].text.clone()), c.resolved)).collect::<Vec<_>>();
    let clip = e.copy((pos_at(&e, 0, 0), pos_at(&e, 0, 8))).unwrap();
    let to = pos_at(&e, 1, 6);
    e.paste((to, to), &clip).unwrap();
    assert_eq!(texts(&e), ["uno dos tres", "cuatrouno dos "]);
    let two = [("nota".to_string(), None, true), ("vale".to_string(), Some("nota".to_string()), false)];
    assert_eq!(all(&e), [two.clone(), two.clone()].concat());
    let (first, copy) = (e.comment_at(pos_at(&e, 0, 5)).unwrap(), e.comment_at(pos_at(&e, 1, 11)).unwrap());
    assert_ne!(first, copy);
    // Each one is on its own: and so they are read again.
    let mut o = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(all(&o), [two.clone(), two.clone()].concat());
    o.delete_comment((o.start(), o.start()), copy).unwrap();
    assert_eq!(all(&o), two);
    // Half of what it is on does not take it; and undoing takes the copy away.
    e.undo(false).unwrap();
    assert_eq!(all(&e), two);
    let clip = e.copy((pos_at(&e, 0, 0), pos_at(&e, 0, 5))).unwrap();
    e.paste((to, to), &clip).unwrap();
    assert_eq!(all(&e), two);
}
#[test]
fn copying_thousands_of_comments() {
    const N: usize = 6000;
    let mut e = editor_with(&p("uno dos"));
    e.set_comment((pos_at(&e, 0, 0), pos_at(&e, 0, 3)), "nota").unwrap();
    e.resolve_comment((e.start(), e.start()), 0, true).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let text = |q: &mut ooxml::Package, n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let id = e.doc.comments[0].id.clone();
    let again = |s: &str, from: &str, to: &str, new: &dyn Fn(usize, &str) -> String| {
        let (i, j) = (s.find(from).unwrap(), s.rfind(to).unwrap() + to.len());
        format!("{}{}{}", &s[..i], (0..N).map(|k| new(k, &s[i..j])).collect::<String>(), &s[j..])
    };
    let numbered = |k: usize, x: &str| x.replace(&format!("w:id=\"{id}\""), &format!("w:id=\"{}\"", k + 10));
    let body = again(&text(&mut q, "word/document.xml"), "<w:p>", "</w:p>", &numbered);
    q.set("word/document.xml", body.into_bytes());
    let all = text(&mut q, "word/comments.xml");
    let i = all.find("paraId=\"").unwrap() + 8;
    let para = all[i..i + 8].to_string();
    let own = |k: usize, x: &str| x.replace(&para, &format!("{:08X}", k + 1));
    q.set("word/comments.xml", again(&all, "<w:comment ", "</w:comment>", &|k, x| own(k, &numbered(k, x))).into_bytes());
    let ext = text(&mut q, "word/commentsExtended.xml");
    q.set("word/commentsExtended.xml", again(&ext, "<w15:commentEx ", "/>", &own).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    assert_eq!((e.doc.comments.len(), e.doc.comments.iter().filter(|c| c.resolved).count()), (N, N));
    let whole = e.whole_text(e.start().p).unwrap();
    let t = testdir::CpuTimer::start();
    let clip = e.copy(whole).unwrap();
    e.paste((whole.1, whole.1), &clip).unwrap();
    let d = t.elapsed();
    assert_eq!((e.doc.comments.len(), e.doc.comments.iter().filter(|c| c.resolved).count()), (2 * N, 2 * N));
    assert!(d.as_secs_f32() < 2., "{d:?}");
}
#[test]
fn copying_part_of_an_index_with_text() {
    let field = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let index = format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:pPr><w:pStyle w:val=\"T1\"/></w:pPr>{}<w:r><w:instrText>TOC \\h</w:instrText></w:r>{}<w:r><w:t>capa</w:t></w:r></w:p><w:p><w:r><w:t>capb</w:t></w:r>{}</w:p></w:sdtContent></w:sdt>", field("begin"), field("separate"), field("end"));
    let mut e = editor_with(&[p("uno dos"), index, p("fin")].concat());
    assert_eq!(texts(&e), ["uno dos", "capa", "capb", "fin"]);
    for (from, to, now) in [((0, 3), (1, 2), vec!["fin dos", "ca"]), ((2, 2), (3, 2), vec!["finpb", "fi"])] {
        let clip = e.copy((pos_at(&e, from.0, from.1), pos_at(&e, to.0, to.1))).unwrap();
        let at = pos_at(&e, 3, 3);
        e.paste((at, at), &clip).unwrap();
        assert_eq!(texts(&e)[3..], now);
        let x = xml(&mut e);
        assert_eq!((x.matches("fldChar ").count(), x.matches("instrText>").count()), (3, 2), "{x}");
        e.undo(false).unwrap();
    }
}
#[test]
fn comments_have_the_styles_of_the_document() {
    let mut e = editor_with(&p("Hola mundo"));
    e.set_comment((pos_at(&e, 0, 0), pos_at(&e, 0, 4)), "uno").unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
    assert!(styles.contains("annotation text") && styles.contains("annotation reference"), "{styles}");
    q.set("word/styles.xml", styles.replace("CommentText", "Textocomentario").replace("CommentReference", "Refdecomentario").into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    e.set_comment((pos_at(&e, 0, 5), pos_at(&e, 0, 9)), "dos").unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let part = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    assert_eq!(part(&mut q, "word/styles.xml").matches("annotation text").count(), 1);
    assert!(part(&mut q, "word/comments.xml").contains("\"Textocomentario\"") && part(&mut q, "word/document.xml").contains("\"Refdecomentario\""));
}
#[test]
fn comments_reply_resolve_and_delete() {
    let mut e = editor_with(&p("Hola mundo cruel"));
    e.author = "Ana Pi".into();
    let s = (pos_at(&e, 0, 5), pos_at(&e, 0, 10));
    e.set_comment(s, "Revisar\nesto").unwrap();
    assert_eq!(texts(&e), ["Hola mundo cruel"]);
    assert_eq!(e.doc.comments.len(), 1);
    let c = &e.doc.comments[0];
    assert_eq!((c.author.as_str(), c.text.as_str(), c.initials.as_str()), ("Ana Pi", "Revisar\nesto", "AP"));
    assert_eq!(e.comment_at(pos_at(&e, 0, 7)), Some(0));
    assert_eq!(e.comment_at(pos_at(&e, 0, 12)), None);
    // With nothing selected, the word at the cursor.
    e.set_comment((pos_at(&e, 0, 13), pos_at(&e, 0, 13)), "otro").unwrap();
    assert_eq!(e.comment_at(pos_at(&e, 0, 12)), Some(1));
    let s0 = (e.start(), e.start());
    e.reply(s0, 0, "De acuerdo").unwrap();
    assert_eq!(e.doc.comments.len(), 3);
    let r = e.doc.comments.iter().position(|c| c.text == "De acuerdo").unwrap();
    assert_eq!(e.doc.comments[r].parent, Some(0));
    e.resolve_comment(s0, 0, true).unwrap();
    assert!(e.doc.comments[0].resolved);
    e.edit_comment(s0, 0, "Revisado").unwrap();
    assert_eq!(e.doc.comments[0].text, "Revisado");
    assert!(e.doc.comments[0].resolved, "cambiar el texto no pierde lo resuelto");
    // After saving and opening again everything is still there.
    let b = e.bytes().unwrap();
    let mut o = Editor::new(b).unwrap();
    let v: Vec<(String, Option<usize>, bool)> = o.doc.comments.iter().map(|c| (c.text.clone(), c.parent, c.resolved)).collect();
    assert_eq!(v.len(), 3);
    assert!(v.contains(&("Revisado".into(), None, true)) && v.contains(&("De acuerdo".into(), Some(0), false)));
    let x = part(&mut o, "word/_rels/document.xml.rels");
    assert!(x.contains("commentsExtended") && x.contains("schemas.microsoft.com/office/2011"), "{x}");
    // Deleting the first one takes its reply and its marks.
    o.delete_comment((o.start(), o.start()), 0).unwrap();
    assert_eq!(o.doc.comments.len(), 1);
    assert_eq!(o.doc.comments[0].text, "otro");
    let x = xml(&mut o);
    assert_eq!(x.matches("commentRangeStart").count(), 1, "{x}");
    assert_eq!(x.matches("commentReference").count(), 1, "{x}");
    assert_eq!(texts(&o), ["Hola mundo cruel"]);
    while o.undo(false).is_some() {}
    assert_eq!(o.doc.comments.len(), 3);
    while e.undo(false).is_some() {}
    assert!(e.doc.comments.is_empty());
    assert!(!xml(&mut e).contains("comment"));
}

#[test]
fn footnotes_and_endnotes() {
    let mut e = editor_with(&format!("{}{}", p("Primero"), p("Segundo")));
    let s = e.insert_note((pos_at(&e, 0, 7), pos_at(&e, 0, 7)), false).unwrap();
    assert_eq!(e.doc.notes.len(), 1);
    assert_eq!(e.doc.notes[0].mark, "1");
    // The cursor ends up in the note, and typing goes into it.
    assert!(!e.in_body(s.1.p));
    e.write(s, "Fuente: yo", &[]).unwrap();
    assert_eq!(e.note_reference(s.1.p).map(|r| r.i), Some(8));
    let t = |e: &Editor| e.doc.notes.iter().map(|n| { let mut v = vec![]; paragraphs(&n.blocks, &mut |p| v.push(p.text())); v.join("|") }).collect::<Vec<_>>();
    assert_eq!(t(&e), ["1 Fuente: yo"]);
    e.insert_note((pos_at(&e, 0, 0), pos_at(&e, 0, 0)), false).unwrap();
    // The numbering follows the order of the text.
    assert_eq!(e.doc.notes.iter().map(|n| n.mark.as_str()).collect::<Vec<_>>().len(), 2);
    e.insert_note((pos_at(&e, 1, 7), pos_at(&e, 1, 7)), true).unwrap();
    assert!(e.doc.notes.iter().any(|n| n.final_));
    let b = e.bytes().unwrap();
    let o = Editor::new(b).unwrap();
    assert_eq!(o.doc.notes.len(), 3);
    assert!(t(&o).iter().any(|x| x.ends_with("Fuente: yo")));
    while e.undo(false).is_some() {}
    assert!(e.doc.notes.is_empty());
}

/// In a document with notes, a new one has the style, the mark and the gap of the others.
#[test]
fn a_new_footnote_is_like_the_others() {
    let mut e = editor_with(&format!("{}{}", p("Primero"), p("Segundo")));
    e.insert_note((pos_at(&e, 0, 7), pos_at(&e, 0, 7)), false).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/footnotes.xml").unwrap()).unwrap();
    let i = x.find("w:id=\"1\">").unwrap() + 9;
    let theirs = "<w:p><w:pPr><w:pStyle w:val=\"FootnoteText\"/><w:ind w:hanging=\"340\" w:left=\"340\"/></w:pPr><w:r><w:rPr><w:rStyle w:val=\"Mark\"/></w:rPr><w:footnoteRef/></w:r><w:r><w:tab/><w:t>suya</w:t></w:r></w:p></w:footnote></w:footnotes>";
    q.set("word/footnotes.xml", format!("{}{theirs}", &x[..i]).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let s = e.insert_note((pos_at(&e, 1, 7), pos_at(&e, 1, 7)), false).unwrap();
    e.write(s, "mía", &[]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/footnotes.xml").unwrap()).unwrap();
    let mine = &x[x.find("w:id=\"2\"").unwrap()..];
    assert!(["\"FootnoteText\"", "w:left=\"340\"", "\"Mark\"", "<w:tab/>", "mía"].iter().all(|s| mine.contains(s)) && !mine.contains("w:sz") && !mine.contains("suya"), "{mine}");
}

#[test]
fn links_bookmarks_and_references() {
    let mut e = editor_with(&format!("{}{}", p("Ver la web de antes"), p("Aquí")));
    e.set_link((pos_at(&e, 0, 4), pos_at(&e, 0, 10)), "ejemplo.org", "").unwrap();
    assert_eq!(e.link_at(pos_at(&e, 0, 5)).as_deref(), Some("https://ejemplo.org"));
    assert_eq!(texts(&e)[0], "Ver la web de antes");
    assert!(e.set_link((pos_at(&e, 0, 0), pos_at(&e, 0, 2)), "javascript:alert(1)", "").is_err());
    // Change the target from the cursor.
    e.set_link((pos_at(&e, 0, 6), pos_at(&e, 0, 6)), "https://otro.es", "").unwrap();
    assert_eq!(e.link_at(pos_at(&e, 0, 5)).as_deref(), Some("https://otro.es"));
    e.remove_link((pos_at(&e, 0, 6), pos_at(&e, 0, 6))).unwrap();
    assert_eq!(e.link_at(pos_at(&e, 0, 5)), None);
    assert!(!xml(&mut e).contains("hyperlink"));
    // New link with nothing selected: types the text.
    e.set_link((pos_at(&e, 1, 5), pos_at(&e, 1, 5)), "ana@correo.es", "").unwrap();
    assert_eq!(texts(&e)[1], "Aquíana@correo.es");
    assert_eq!(e.link_at(pos_at(&e, 1, 8)).as_deref(), Some("mailto:ana@correo.es"));
    e.set_bookmark((pos_at(&e, 0, 0), pos_at(&e, 0, 3)), "inicio del texto").unwrap();
    assert_eq!(e.bookmarks().iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["inicio_del_texto"]);
    assert!(e.set_bookmark((pos_at(&e, 0, 0), pos_at(&e, 0, 0)), "inicio del texto").is_err());
    e.insert_reference((pos_at(&e, 1, 0), pos_at(&e, 1, 0)), "inicio_del_texto", None, true).unwrap();
    assert!(texts(&e)[1].starts_with("VerAquí"), "{:?}", texts(&e));
    e.insert_reference((pos_at(&e, 1, 0), pos_at(&e, 1, 0)), "inicio_del_texto", Some(7), true).unwrap();
    assert!(texts(&e)[1].starts_with("7Ver"));
    let x = xml(&mut e);
    assert!(x.contains("PAGEREF inicio_del_texto") && x.contains("REF inicio_del_texto"));
    e.insert_field((pos_at(&e, 1, 0), pos_at(&e, 1, 0)), NewField::Pages, 3, 12).unwrap();
    assert!(texts(&e)[1].starts_with("\u{1}7Ver"), "{:?}", texts(&e));
}

#[test]
fn an_index_takes_the_empty_paragraph_it_was_asked_for_in() {
    let t = |s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr>{s}</w:p>");
    let mut e = editor_with(&format!("{}{}{}", p("Portada"), t(""), t("<w:r><w:t>Uno</w:t></w:r>")));
    let at = pos_at(&e, 1, 0);
    let s = e.insert_toc((at, at), &|_| Some(2)).unwrap();
    assert_eq!(texts(&e).iter().filter(|x| x.is_empty()).count(), 0, "{:?}", texts(&e));
    assert_eq!(e.logical(s.1.p), "Uno");
    e.undo(false).unwrap();
    assert_eq!(texts(&e), ["Portada", "", "Uno"]);
    // At the end there would be nowhere to write.
    let mut e = editor_with(&format!("{}{}", t("<w:r><w:t>Uno</w:t></w:r>"), t("")));
    let at = pos_at(&e, 1, 0);
    e.insert_toc((at, at), &|_| Some(2)).unwrap();
    assert_eq!(texts(&e).last().map(String::as_str), Some(""));
}
#[test]
fn merged_cells_and_breaks_from_a_web_page() {
    let mut e = editor_with(&p("x"));
    let s = (e.start(), e.start());
    e.paste_html(s, "<p>a<br>b</p><table><tr><td rowspan=2>1</td><td colspan=2>2</td></tr><tr><td><p>4</p><p>5</p></td><td>6</td></tr></table>").unwrap();
    let v = texts(&e);
    assert!(v.contains(&"a\nb".to_string()) && ["4", "5", "6"].iter().all(|x| v.contains(&x.to_string())), "{v:?}");
    let x = xml(&mut e);
    assert!(x.contains("w:gridSpan w:val=\"2\"") && x.matches("<w:tc>").count() == 5, "{x}");
    let Some(Block::Table(t)) = e.doc.sections[0].blocks.iter().find(|b| matches!(b, Block::Table(_))) else { panic!() };
    assert_eq!(t.rows.len(), 2);
}
#[test]
fn the_room_for_a_drawing_is_that_of_its_column() {
    let mut e = editor_with(&p("x"));
    let whole = e.room_in_line(e.start())[0];
    let at = (e.start(), e.start());
    e.columns(at, 3).unwrap();
    let k = e.room_in_line(e.start())[0];
    assert!(k < whole / 3. && k > whole / 5., "{whole} {k}");
}
/// A date has its room in a column that was as wide as it, also in a table that fills the page.
#[test]
fn what_is_pasted_from_a_sheet_is_not_broken() {
    let page = |widths: &[u32], first: &str| {
        let cells = |t: &str| widths.iter().map(|_| format!("<td>{t}</td>")).collect::<String>();
        format!("<meta name=ProgId content=Excel.Sheet><style>td{{font-size:11pt;font-family:Calibri}}</style><table>{}<tr>{}</tr><tr>{}</tr></table>", widths.iter().map(|w| format!("<col style='width:{w}pt'>")).collect::<String>(), cells(first), cells("x"))
    };
    let table = |html: &str| {
        let mut e = editor_with(&p("x"));
        let room = e.text_width(e.start().p);
        e.paste_html((e.start(), e.start()), html).unwrap();
        let Some(Block::Table(t)) = e.doc.sections[0].blocks.iter().find(|b| matches!(b, Block::Table(_))) else { panic!() };
        (t.grid.clone(), t.rows[0].cells[0].margin, room)
    };
    let (v, m, room) = table(&page(&[56, 150], "03/02/2026"));
    assert!((v[0] - 70.2).abs() < 0.2 && (v[1] - 160.8).abs() < 0.2 && m[1] == 5.4 && v.iter().sum::<f32>() < room, "{v:?} {m:?} {room}");
    // Narrower than its text in the font of the document.
    let (v, ..) = table(&page(&[40, 150], "03/02/2026"));
    assert!(v[0] > 62., "{v:?}");
    // One that fills the page: less room at the sides, and those with more than they need give it.
    let k = (room / 57.) as usize;
    let (v, m, _) = table(&page(&vec![56; k], "03/02/2026"));
    assert!(v.iter().sum::<f32>() <= room + 0.1 && m[1] < 5.4 && m[3] < 5.4 && v.iter().all(|w| w - m[1] - m[3] > 53.), "{v:?} {m:?} {room}");
    let mut wide = vec![56; 3];
    wide.push(1000);
    let (v, m, _) = table(&page(&wide, "03/02/2026"));
    assert!(v.iter().sum::<f32>() <= room + 0.1 && v[0] - m[1] - m[3] > 49. && v[3] > v[0], "{v:?} {m:?}");
    // Past what there is, they are all smaller, and none is nothing.
    let (v, ..) = table(&page(&[56; 40], "03/02/2026"));
    assert!(v.iter().sum::<f32>() <= room + 0.1 && v.iter().all(|w| *w >= 3.), "{v:?}");
}
/// What a page says behind a paragraph and around it, and the lines of the cells of a table by its class.
#[test]
fn a_page_with_all_its_look_has_its_frames() {
    let page = "<style>.note{background:#fff2cc;border:1px solid #d6b656} table.t td{border:1px solid #999;background:#eee} table.t th{background:#0b5394;color:#fff}</style><p class=note>a</p><div style='background:white'><p>b</p></div><div class=note><p>c</p><p>d</p></div><table class=t><tr><th>e</th></tr><tr><td>f</td></tr></table>";
    let paste = |keep: bool| {
        let mut e = editor_with(&p("x"));
        e.paste_html_as((e.start(), e.start()), page, keep).unwrap();
        testdir::package::check("pasted", &e.bytes().unwrap());
        let v: Vec<_> = e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.text(), p.prop.background, p.prop.borders.iter().flatten().count())) } else { None }).collect();
        let Some(Block::Table(t)) = e.doc.sections[0].blocks.iter().find(|b| matches!(b, Block::Table(_))) else { panic!() };
        (v, t.rows.iter().map(|r| (r.cells[0].background, r.cells[0].borders.iter().flatten().count())).collect::<Vec<_>>())
    };
    let (v, t) = paste(true);
    let is = |k: usize| (v[k].0.as_str(), v[k].1, v[k].2);
    assert_eq!([is(0), is(1), is(2), is(3)], [("a", Some(0xFFF2CC), 4), ("b", None, 0), ("c", Some(0xFFF2CC), 4), ("d", Some(0xFFF2CC), 4)]);
    assert_eq!(t, [(Some(0x0B5394), 0), (Some(0xEEEEEE), 4)]);
    let (v, t) = paste(false);
    assert!(v.iter().all(|x| x.1.is_none() && x.2 == 0), "{v:?}");
    assert_eq!(t[1], (Some(0xEEEEEE), 4));
}
#[test]
fn a_pasted_table_has_its_lines_and_its_widths() {
    let page = "<meta name=ProgId content=Excel.Sheet><style>.a{border:.5pt solid windowtext;font-size:14pt;font-family:Arial;background:yellow}.b{border-left:none}</style><table><col width=80><col width=160><tr><td class=a>1</td><td class=b>2</td></tr><tr><td rowspan=2 class=a>3</td><td>4</td></tr><tr><td>5</td></tr></table>";
    let mut e = editor_with(&p("x"));
    e.paste_html((e.start(), e.start()), page).unwrap();
    let x = xml(&mut e);
    let grid = |x: &str| x.split("<w:gridCol w:w=\"").skip(1).map(|t| t.split('"').next().unwrap().parse().unwrap()).collect::<Vec<i32>>();
    // What it says is for the text: the room at its sides goes besides.
    assert_eq!(grid(&x), [1416, 2616], "{x}");
    assert!(!x.contains("w:tblBorders") && x.contains("<w:sz w:val=\"28\"/>") && x.contains("w:ascii=\"Arial\""), "{x}");
    let Some(Block::Table(t)) = e.doc.sections[0].blocks.iter().find(|b| matches!(b, Block::Table(_))) else { panic!() };
    let has = |r: usize, c: usize| t.rows[r].cells[c].borders.each_ref().map(Option::is_some);
    assert_eq!((has(0, 0), has(0, 1), has(1, 0), has(2, 0), has(2, 1)), ([true; 4], [false; 4], [true; 4], [true; 4], [false; 4]));
    // Wider than the page, it is made to fit; and with one that says nothing, they are all alike.
    let wide = |w: &str| {
        let mut e = editor_with(&p("x"));
        e.paste_html((e.start(), e.start()), &format!("<table><tr><td width=3000>1</td><td {w}>2</td></tr></table>")).unwrap();
        let x = xml(&mut e);
        assert!(x.contains("w:tblBorders"));
        grid(&x)
    };
    let v = wide("width=1000");
    assert!(v[0] > v[1] * 2 && v.iter().sum::<i32>() < 12_000, "{v:?}");
    let v = wide("");
    assert_eq!(v[0], v[1]);
    // As it was seen there: without lines if it had none.
    let mut e = editor_with(&p("x"));
    e.paste_html_as((e.start(), e.start()), "<p style='text-align:center;font-size:18pt;font-family:Georgia'>a</p><table><tr><td>1</td></tr></table>", true).unwrap();
    let x = xml(&mut e);
    assert!(!x.contains("Borders") && x.contains("<w:jc w:val=\"center\"/>") && x.contains("Georgia") && x.contains("<w:sz w:val=\"36\"/>"), "{x}");
}
#[test]
fn toc_with_headings() {
    let t = |n: u8, s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}{}", p("Portada"), t(0, "Uno"), p("texto"), t(1, "Uno y medio")));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    e.insert_toc(s, &|_| Some(4)).unwrap();
    let v = texts(&e);
    assert!(v.iter().any(|x| x.contains("Uno\t4")) && v.iter().any(|x| x.contains("Uno y medio\t4")), "{v:?}");
    let x = xml(&mut e);
    assert!(x.contains("Table of Contents") && x.contains("w:anchor=\"_Toc") && x.contains("w:leader=\"dot\""));
    let m = x.split("w:anchor=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let target = e.go_to_bookmark(&m).unwrap();
    assert_eq!(e.logical(target.p), "Uno");
    // Updating does not add another one: it changes the existing one.
    e.insert_toc((e.start(), e.start()), &|_| Some(9)).unwrap();
    let v = texts(&e);
    assert!(v.iter().any(|x| x.contains("Uno\t9")) && !v.iter().any(|x| x.contains("\t4")), "{v:?}");
    assert_eq!(xml(&mut e).matches("Table of Contents").count(), 1);
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert!(!xml(&mut e).contains("Table of Contents"));
}

#[test]
fn paragraph_columns_and_sections() {
    let mut e = editor_with(&format!("{}{}", p("uno"), p("dos")));
    let side = Side { thickness: 0.5, color: 0, style: BorderStyle::Simple, space: 4. };
    let d = PropP { left: 36., first_line: -18., before: 6., after: 12., line_spacing: LineRule::Multiple(1.5), align: Align::Justified, keep_next: true, widow_control: false, borders: [Some(side); 4], background: Some(0xFFEE00), keep_lines: true, ..e.paragraph(pos_at(&e, 0, 0).p).unwrap().prop.clone() };
    let change = ParaChange::between(&e.paragraph(pos_at(&e, 0, 0).p).unwrap().prop, &d);
    e.paragraphs_with((pos_at(&e, 0, 1), pos_at(&e, 0, 1)), &ParaFormat::Change(Box::new(change))).unwrap();
    assert_eq!(e.paragraph(pos_at(&e, 0, 0).p).unwrap().prop, d);
    e.columns((e.start(), e.start()), 2).unwrap();
    assert_eq!(e.doc.sections[0].columns, 2);
    e.section_break((pos_at(&e, 0, 3), pos_at(&e, 0, 3))).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    e.undo(false).unwrap();
    assert_eq!(e.doc.sections.len(), 1);
    e.column_break((pos_at(&e, 1, 1), pos_at(&e, 1, 1))).unwrap();
    assert!(xml(&mut e).contains("w:type=\"column\""));
    e.title_page((e.start(), e.start()), true).unwrap();
    assert!(e.doc.sections[0].title_page && e.doc.sections[0].headers[1].is_some());
}

#[test]
fn a_page_with_thousands_of_lists_makes_a_few_hundred() {
    let mut e = Editor::blank();
    let s = e.start();
    let t = std::time::Instant::now();
    e.paste_html((s, s), &"<ol><li>x</li></ol>".repeat(19_000)).unwrap();
    println!("{:?}", t.elapsed());
    let mut v = vec![];
    e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| v.extend(p.prop.num.map(|n| n.0))));
    let total = v.len();
    v.sort_unstable();
    v.dedup();
    assert_eq!((total, v.len()), (19_000, 500));
}
#[test]
fn a_pasted_list_begins_where_it_says() {
    let marks = |html: &str| {
        let mut e = Editor::blank();
        e.paste_html((e.start(), e.start()), html).unwrap();
        // As it is saved.
        let e = Editor::new(e.bytes().unwrap()).unwrap();
        let mut v = vec![];
        paragraphs(&e.doc.sections[0].blocks, &mut |p| v.extend(p.mark.as_ref().map(|m| m.text.to_string())));
        v
    };
    assert_eq!(marks("<ol start=\"3\"><li>a<ol><li>b</li></ol></li><li>c</li></ol><p>x</p><ol><li>d</li></ol>"), ["3.", "a.", "4.", "1."]);
    assert_eq!(marks("<ol start=0><li>a</li><li>b</li></ol>"), ["0.", "1."]);
    for no in ["-2", "x", "99999999999", "40000", ""] {
        assert_eq!(marks(&format!("<ol start='{no}'><li>a</li></ol>")), ["1."], "{no}");
    }
    assert_eq!(marks("<ul start=5><li>a</li></ul>"), ["•"]);
}
#[test]
fn paste_html_and_export() {
    let mut e = editor_with(&p("Antes después"));
    let h = "<h2>Tema</h2><p>Texto <b>fuerte</b> y <a href='https://a.es'>web</a></p><ul><li>uno</li><li>dos</li></ul><table><tr><td>x</td><td>y</td></tr></table>";
    e.paste_html((pos_at(&e, 0, 6), pos_at(&e, 0, 6)), h).unwrap();
    let v = texts(&e);
    assert_eq!(v[0], "Antes Tema");
    assert!(v.contains(&"Texto fuerte y web".to_string()) && v.contains(&"uno".to_string()) && v.contains(&"x".to_string()), "{v:?}");
    assert!(v.last().unwrap().ends_with("después"));
    let mut two = editor_with(&p(""));
    two.paste_html((two.start(), two.start()), "<ol><li>a<ol><li>b</li></ol></li></ol><ol><li>c</li></ol>").unwrap();
    let mut nums = vec![];
    crate::paragraphs(&two.doc.sections[0].blocks, &mut |p| nums.extend(p.prop.num));
    assert_eq!((nums[0].1, nums[1].1, nums[0].0 == nums[1].0, nums[0].0 == nums[2].0), (0, 1, true, false));
    let txt = crate::export::plain_text(&e.doc);
    assert!(txt.contains("x\ty\n") && txt.contains("Texto fuerte y web\n"), "{txt}");
    let html = crate::export::html(&e.doc, "Prueba <1>");
    assert!(html.contains("<title>Prueba &lt;1&gt;</title>") && html.contains("<b>fuerte</b>") && html.contains("<a href=\"https://a.es\">web</a>") && html.contains("<ul>") && html.contains("<table"), "{html}");
    // Copy the selection as HTML.
    let k = v.iter().position(|x| x.starts_with("Texto")).unwrap();
    let c = e.html_of((pos_at(&e, k, 6), pos_at(&e, k, 12)));
    assert!(c.contains("<p><b>fuerte</b></p>"), "{c}");
    e.undo(false).unwrap();
    assert_eq!(texts(&e), ["Antes después"]);
}

/// Fields, the marks of the notes and the lists inside of others are also in HTML and in text.
#[test]
fn export_what_is_not_plain_letters() {
    let field = |t: &str, shows: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>{t}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{shows}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let mut e = editor_with(&format!("<w:p><w:r><w:t>By </w:t></w:r>{}{}</w:p>{}", field("AUTHOR", "Ana & Co"), field("DATE \\@ \"yyyy\"", "1999"), p("end")));
    let year = crate::fields::Field { kind: crate::fields::LiveField::Date { picture: Some("yyyy".into()), time: false }, cached: String::new(), case: None }.value(&Default::default(), "en-US");
    let at = pos_at(&e, 1, 3);
    let n = e.insert_note((at, at), false).unwrap();
    e.write(n, "Said there", &[]).unwrap();
    let (text, html) = (crate::export::plain_text(&e.doc), crate::export::html(&e.doc, ""));
    assert!(text.starts_with(&format!("By Ana & Co{year}\nend1\n")), "{text}");
    assert!(html.contains(&format!("<p>By Ana &amp; Co{year}</p>\n<p>end<sup>1</sup></p>")), "{html}");

    let mut e = editor_with(&p(""));
    e.paste_html((e.start(), e.start()), "<ol><li>a<ol><li>b</li><li>c</li></ol></li><li>d</li></ol><p>x</p><ul><li>e<ul><li>f</li></ul></li></ul>").unwrap();
    let html = crate::export::html(&e.doc, "").replace('\n', "");
    let tags = |t: &str| html.matches(t).count();
    assert!(html.contains("<li>b</li><li>c</li></ol></li><li>d</li></ol><p>x</p><ul><li>e<ul><li>f</li></ul></li></ul>"), "{html}");
    assert_eq!((tags("<li"), tags("<ol"), tags("<ul")), (tags("</li>"), tags("</ol>"), tags("</ul>")));
    // A list that goes on after something else, one that starts again, and one that skips a level.
    let mut o = String::new();
    let item = |t: &str, level: usize, mark: &str| {
        let mut q = Paragraph::default();
        q.prop.num = Some((1, level));
        q.mark = Some(Mark { picture: None, text: mark.into(), number: (0, mark.len() as u16 - 1), prop: Default::default(), align: Align::Left, tab: true, space: false });
        q.chunks.push(Run { prop: Default::default(), content: RunContent::Text(t.into()) });
        Block::Paragraph(q)
    };
    crate::export::html_blocks(&[item("a", 0, "3."), item("b", 3, "a)"), item("c", 0, "1.")], &mut o);
    assert_eq!(o.replace('\n', ""), "<ol start=\"3\"><li>a<ol type=\"a\"><li>b</li></ol></li></ol><ol><li>c</li></ol>");
    // Headings are headings: LibreOffice gives all of them a numbering, that may show nothing.
    let mut d = Document::default();
    d.sections.push(Section { blocks: vec![item("One", 0, " "), item("Two", 0, "2."), item("three", 0, "•")], ..Default::default() });
    for b in &mut d.sections[0].blocks[..2] {
        if let Block::Paragraph(p) = b {
            p.prop.outline = Some(0);
        }
    }
    let html = crate::export::html(&d, "").replace('\n', "");
    assert!(html.contains("<body><h1>One</h1><h1>2. Two</h1><ul><li>three</li></ul>"), "{html}");
    assert_eq!(crate::export::plain_text(&d), "One\n2. Two\n• three\n");
    let md = String::from_utf8(crate::plain::from_document(&d, crate::plain::Format::Markdown, None, "").0).unwrap();
    assert!(md.starts_with("# One\n") && md.contains("Two") && md.contains("- three"), "{md}");
}

/// Leaves documents with changes, comments, notes and a table of contents in `FOLIO_MUESTRAS` to open them with LibreOffice.
#[test]
#[ignore]
fn samples_for_libreoffice() {
    let Ok(dir) = std::env::var("FOLIO_MUESTRAS") else { return };
    let t = |n: u8, s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}{}", t(0, "Capítulo uno"), p("Hola mundo cruel y bello"), t(1, "Sección"), p("Otro párrafo")));
    e.author = "Ana Pi".into();
    e.doc.track_changes = true;
    let s = e.write((pos_at(&e, 1, 5), pos_at(&e, 1, 5)), "nuevo ", &[]).unwrap();
    e.delete((pos_at(&e, 1, 0), pos_at(&e, 1, 4))).unwrap();
    let _ = s;
    e.split((pos_at(&e, 3, 5), pos_at(&e, 3, 5))).unwrap();
    e.doc.track_changes = false;
    e.set_comment((pos_at(&e, 1, 11), pos_at(&e, 1, 16)), "Comentario de prueba").unwrap();
    e.reply((e.start(), e.start()), 0, "Respuesta").unwrap();
    let n = e.insert_note((pos_at(&e, 1, 3), pos_at(&e, 1, 3)), false).unwrap();
    e.write(n, "Texto de la nota", &[]).unwrap();
    e.insert_note((pos_at(&e, 3, 2), pos_at(&e, 3, 2)), true).unwrap();
    e.insert_toc((e.start(), e.start()), &|_| Some(1)).unwrap();
    e.set_link((pos_at(&e, 0, 0), pos_at(&e, 0, 0)), "https://ejemplo.org", "web").unwrap_or((e.start(), e.start()));
    let end = e.normalized((e.start(), e.start())).0;
    let _ = end;
    let n = texts(&e).len();
    let l = e.len(pos_at(&e, n - 1, 0).p);
    let s = e.paste_html((pos_at(&e, n - 1, l), pos_at(&e, n - 1, l)), "<p>Pegado <b>fuerte</b> <a href='https://a.es'>web</a></p><table><tr><td>a</td><td>b</td></tr></table>").unwrap();
    let s = e.insert_field(s, NewField::Pages, 1, 1).unwrap();
    let s = e.title_page(s, true).unwrap();
    e.columns(s, 2).unwrap();
    std::fs::write(format!("{dir}/muestra.docx"), e.bytes().unwrap()).unwrap();
}

#[test]
fn note_in_deleted_text_and_comments_without_relayout() {
    let mut e = tracking(&p("Hola mundo"));
    e.delete((pos_at(&e, 0, 0), pos_at(&e, 0, 4))).unwrap();
    e.doc.track_changes = false;
    // Inside deleted text, the note goes after it.
    let s = e.insert_note((pos_at(&e, 0, 2), pos_at(&e, 0, 2)), false).unwrap();
    assert!(!e.in_body(s.1.p));
    assert_eq!(e.doc.notes.len(), 1);
    e.set_comment((pos_at(&e, 0, 6), pos_at(&e, 0, 10)), "Uno").unwrap();
    e.take_change();
    // Changing the text of a comment does not move the document.
    e.edit_comment((e.start(), e.start()), 0, "Dos").unwrap();
    assert_eq!(e.take_change(), Change::Comments);
    assert_eq!(e.doc.comments[0].text, "Dos");
    e.resolve_comment((e.start(), e.start()), 0, true).unwrap();
    assert_eq!(e.take_change(), Change::Comments);
    assert!(e.doc.comments[0].resolved);
    e.undo(false).unwrap();
    assert!(!e.doc.comments[0].resolved);
}

#[test]
fn find_with_options() {
    use crate::edit::{find_with, Search};
    let t = "Casa casas CASA, casa";
    assert_eq!(find_with(t, "casa", Search::default()).len(), 4);
    assert_eq!(find_with(t, "casa", Search { caps: true, word: false, regex: false, ..Default::default() }).len(), 2);
    assert_eq!(find_with(t, "casa", Search { caps: false, word: true, regex: false, ..Default::default() }), [(0, 4), (11, 15), (17, 21)]);
    let mut e = editor_with(&format!("{}{}", p("Casa casas casa"), p("casa")));
    e.search = Search { caps: true, word: true, regex: false, ..Default::default() };
    let (n, _) = e.replace("casa", "piso", None, (e.start(), e.start())).unwrap();
    assert_eq!(n, 2);
    assert_eq!(texts(&e), ["Casa casas piso", "piso"]);
    // Everything done at once is undone at once.
    e.undo(false).unwrap();
    assert_eq!(texts(&e), ["Casa casas casa", "casa"]);
    // With a regular expression each place gets its own replacement.
    e.search = Search { caps: false, word: false, regex: true, ..Default::default() };
    let (n, _) = e.replace("(c)(asa)", "$2-$1", None, (e.start(), e.start())).unwrap();
    assert_eq!(n, 4);
    assert_eq!(texts(&e), ["asa-C asa-cs asa-c", "asa-c"]);
    assert!(e.replace("(", "x", None, (e.start(), e.start())).is_err());
}

#[test]
fn note_after_comment_without_comment() {
    let mut e = editor_with(&p("Hola mundo bonito"));
    e.set_comment((pos_at(&e, 0, 11), pos_at(&e, 0, 17)), "Ojo").unwrap();
    let s = e.insert_note((pos_at(&e, 0, 17), pos_at(&e, 0, 17)), false).unwrap();
    e.write(s, "Cita", &[]).unwrap();
    let mut v = vec![];
    paragraphs(&e.doc.notes[0].blocks, &mut |p| v.extend(p.chunks.iter().map(|t| t.prop.comment.clone())));
    assert!(v.iter().all(|c| c.is_none()), "{v:?}");
}

#[test]
fn from_the_header() {
    let mut e = editor_with(&p("Cuerpo"));
    let s = (e.start(), e.start());
    e.set_header_text(s, false, &header("Arriba", "")).unwrap();
    let z = e.doc.sections[0].headers[0].clone().unwrap();
    let mut id = 0;
    paragraphs(&z, &mut |p| id = p.id);
    assert!(e.in_story(id));
    let s = (TextPos { p: id, i: 6 }, TextPos { p: id, i: 6 });
    // Fields, different first page and no page breaks in the header.
    let s = e.insert_field(s, NewField::Page, 3, 9).unwrap();
    assert!(e.write(s, "\u{c}", &[]).is_err());
    // Word does not open a document with a comment or a note there.
    assert!(e.set_comment((TextPos { p: id, i: 0 }, TextPos { p: id, i: 6 }), "no").is_err());
    let body = e.start();
    e.insert_note((body, body), false).unwrap();
    let clip = e.copy((e.start(), TextPos { i: 3, ..e.start() })).unwrap();
    let s = e.paste(s, &clip).unwrap();
    let parts = testdir::package::parts(&e.bytes().unwrap()).unwrap();
    let with_notes: Vec<&str> = parts.iter().filter(|p| String::from_utf8_lossy(&p.1).contains("footnoteReference")).map(|p| p.0.as_str()).collect();
    assert_eq!(with_notes, ["word/document.xml"]);
    e.title_page(s, true).unwrap();
    assert!(e.doc.sections[0].title_page);
    let o = Editor::new(e.bytes().unwrap()).unwrap();
    assert!(o.doc.sections[0].title_page && o.doc.sections[0].headers[1].is_some());
}

#[test]
fn letter_case() {
    let c = |k: LetterCase, t: &str| k.apply(t, 0, t.len());
    assert_eq!(c(LetterCase::Upper, "straße ñu"), "STRASSE ÑU");
    assert_eq!(c(LetterCase::Sentence, "HOLA. ADIÓS A RUST.ORG ¿QUÉ TAL? ¡BIEN!"), "Hola. Adiós a rust.org ¿qué tal? ¡Bien!");
    assert_eq!(c(LetterCase::Title, "el mar de l'àvia"), "El Mar De L'àvia");
    assert_eq!(c(LetterCase::Toggle, "aBc"), "AbC");
    assert_eq!(c(LetterCase::Lower, "ΟΔΟΣ"), "οδος");
    // What goes before decides.
    assert_eq!(LetterCase::Title.apply("hola", 2, 4), "la");
    assert_eq!(LetterCase::Sentence.apply("Uno. dos", 5, 8), "Dos");
    let mut t = "hola gran mundo".to_string();
    let mut v = vec![];
    for _ in 0..4 {
        t = c(LetterCase::next(&t), &t);
        v.push(t.clone());
    }
    assert_eq!(v, ["Hola gran mundo", "Hola Gran Mundo", "HOLA GRAN MUNDO", "hola gran mundo"]);
}

#[test]
fn letter_case_in_the_document() {
    let mut e = editor_with("<w:p><w:r><w:t xml:space=\"preserve\">una gro</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>ße casa</w:t></w:r></w:p>");
    // The word at the cursor, with its two formats.
    let c = pos_at(&e, 0, 6);
    e.letter_case((c, c), Some(LetterCase::Upper)).unwrap();
    assert_eq!(texts(&e), ["una GROSSE casa"]);
    assert!(xml(&mut e).contains("<w:b/></w:rPr><w:t>SSE casa"));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 10));
    let s = e.letter_case(s, None).unwrap();
    assert_eq!(texts(&e), ["UNA GROSSE casa"]);
    let s = e.letter_case(s, None).unwrap();
    assert_eq!(texts(&e), ["una grosse casa"]);
    e.letter_case(s, None).unwrap();
    assert_eq!(texts(&e), ["Una grosse casa"]);
    while e.undo(false).is_some() {}
    assert_eq!(texts(&e), ["una große casa"]);
    // Tracked: the old text is struck out and the new one inserted, each with its format.
    e.doc.track_changes = true;
    e.letter_case((pos_at(&e, 0, 0), pos_at(&e, 0, 11)), Some(LetterCase::Upper)).unwrap();
    let x = xml(&mut e);
    assert!(x.contains("<w:delText xml:space=\"preserve\">una gro</w:delText>") && x.contains("<w:t>UNA GRO</w:t>") && x.contains("<w:t xml:space=\"preserve\">SSE </w:t>") && x.matches("<w:b/>").count() == 3, "{x}");
}

#[test]
fn all_the_character_formats() {
    let mut e = editor_with(&p("letras"));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 6));
    let c = |e: &Editor| e.paragraph(e.start().p).unwrap().chunks[0].prop.clone();
    e.format_value(s, &[CharFormat::Position(1), CharFormat::SmallCaps(true), CharFormat::Spacing(1.5), CharFormat::Raise(-3.), CharFormat::DoubleStrike(true), CharFormat::UnderlineKind(Some(Underline::Wave), Some(0xFF0000))]).unwrap();
    let x = c(&e);
    assert!(x.position == 1 && x.small_caps && !x.caps && x.char_spacing == 1.5 && x.raise == -3. && x.double_strike && !x.strike, "{x:?}");
    assert_eq!((x.underline, x.underline_color), (Some(Underline::Wave), Some(0xFF0000)));
    e.format_value(s, &[CharFormat::Caps(true), CharFormat::Strike(true), CharFormat::Position(0), CharFormat::UnderlineKind(Some(Underline::Thick), None)]).unwrap();
    let x = c(&e);
    assert!(x.position == 0 && !x.small_caps && x.caps && !x.double_strike && x.strike && x.underline == Some(Underline::Thick) && x.underline_color.is_none(), "{x:?}");
    e.format_value(s, &[CharFormat::Hidden(true)]).unwrap();
    assert!(xml(&mut e).contains("<w:vanish w:val=\"1\"/>"));
}

#[test]
fn copy_the_format() {
    let mut e = editor_with(&format!("<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val=\"FF0000\"/></w:rPr><w:t>rojo entero</w:t></w:r></w:p>{}{}", p("uno dos tres"), p("otro más")));
    // Some letters: only their look, on the word clicked.
    let f = e.pick_format((pos_at(&e, 0, 0), pos_at(&e, 0, 4))).unwrap();
    let c = pos_at(&e, 1, 5);
    e.brush((c, c), &f).unwrap();
    let q = e.paragraph(c.p).unwrap();
    assert_eq!(q.chunks.iter().map(|x| x.prop.bold).collect::<Vec<_>>(), [false, true, false]);
    assert_eq!((q.chunks[1].prop.color, q.prop.align), (Some(0xFF0000), Align::Left));
    // The paragraph, when nothing was selected.
    let c = pos_at(&e, 0, 2);
    let f = e.pick_format((c, c)).unwrap();
    let c = pos_at(&e, 2, 1);
    e.brush((c, c), &f).unwrap();
    let q = e.paragraph(c.p).unwrap();
    assert!(q.prop.align == Align::Center && q.chunks.iter().all(|x| x.prop.bold));
    e.undo(false);
    e.undo(false);
    assert_eq!(texts(&e), ["rojo entero", "uno dos tres", "otro más"]);
    assert!(!e.is_modified());
}

fn marks(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()));
    }
    v
}

#[test]
fn lists_to_choose() {
    let mut e = editor_with(&["uno", "dos", "tres", "fuera"].map(p).concat());
    let all = (pos_at(&e, 0, 0), pos_at(&e, 2, 1));
    let one = |e: &Editor, n| (pos_at(e, n, 0), pos_at(e, n, 0));
    e.set_list(all, &number_library()[1]).unwrap();
    assert_eq!(marks(&e), ["1)", "2)", "3)", ""]);
    e.paragraphs_with(one(&e, 1), &ParaFormat::Level(1)).unwrap();
    assert_eq!(marks(&e), ["1)", "a)", "2)", ""]);
    // With just the cursor, the whole list changes and each keeps its level.
    e.set_list(one(&e, 2), &number_library()[3]).unwrap();
    assert_eq!(marks(&e), ["1.", "1.1.", "2.", ""]);
    // The next one goes on from it.
    e.set_list(one(&e, 3), &number_library()[3]).unwrap();
    assert_eq!(marks(&e), ["1.", "1.1.", "2.", "3."]);
    // Made to measure, on top of what there is.
    let (mut l, n) = e.list_levels(pos_at(&e, 1, 0).p).unwrap();
    assert_eq!((n, &l), (1, &number_library()[3]));
    l[1] = ListLevel { format: "upperRoman".into(), text: "Art. %2 -".into(), start: 4, left: 90., hanging: 30., look: MarkLook { bold: Some(true), color: Some(0xC00000), font: Some("Liberation Mono".into()), align: 2, follow: 1, ..Default::default() } };
    e.set_list(one(&e, 1), &l).unwrap();
    assert_eq!(marks(&e), ["1.", "Art. IV -", "2.", "3."]);
    let q = e.paragraph(pos_at(&e, 1, 0).p).unwrap();
    assert_eq!((q.prop.left, q.prop.first_line), (90., -30.));
    let look = |e: &Editor| {
        let m = e.paragraph(pos_at(e, 1, 0).p).unwrap().mark.clone().unwrap();
        (m.prop.bold, m.prop.color, m.align, m.tab, m.space, m.prop.font.to_string())
    };
    assert_eq!(look(&e), (true, Some(0xC00000), Align::Right, false, true, "Liberation Mono".to_string()));
    let mut f = Editor::new(e.bytes().unwrap()).unwrap();
    let at = pos_at(&f, 1, 0).p;
    assert_eq!((look(&f), &f.list_levels(at).unwrap().0), (look(&e), &l));
    e.set_list(one(&e, 0), &bullet_library()[5]).unwrap();
    assert_eq!(marks(&e), ["✓", "–", "✓", "✓"]);
    // Saved and read again.
    let f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(marks(&f), marks(&e));
    e.undo(false);
    e.undo(false);
    assert_eq!(marks(&e), ["1.", "1.1.", "2.", "3."]);
}

#[test]
fn numbering_of_headings() {
    let mut e = editor_with(&["Uno", "texto", "Dos", "Tres", "Cuatro"].map(p).concat());
    let one = |e: &Editor, n| (pos_at(e, n, 0), pos_at(e, n, 0));
    let style = |e: &mut Editor, n: usize, name: &str| {
        let k = e.styles().into_iter().find(|s| s.1 == name).unwrap().0;
        e.paragraphs_with(one(e, n), &ParaFormat::Style(k)).unwrap();
    };
    style(&mut e, 0, "Título 1");
    style(&mut e, 2, "Título 2");
    style(&mut e, 4, "Título 1");
    assert!(e.chapters().is_none());
    let s = one(&e, 0);
    e.set_chapters(s, Some(&chapter_library("Capítulo")[0])).unwrap();
    assert_eq!(marks(&e), ["1", "", "1.1", "", "2"]);
    // Styles made afterwards are numbered too.
    style(&mut e, 3, "Título 3");
    assert_eq!(marks(&e), ["1", "", "1.1", "1.1.1", "2"]);
    style(&mut e, 3, "Título 4");
    assert_eq!(marks(&e)[3], "1.1.1.1");
    assert_eq!(e.chapters().unwrap(), chapter_library("Capítulo")[0]);
    e.set_chapters(s, Some(&chapter_library("Capítulo")[2])).unwrap();
    assert_eq!(marks(&e)[..3], ["Capítulo 1", "", "1.1"]);
    let f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(marks(&f), marks(&e));
    e.set_chapters(s, None).unwrap();
    assert!(marks(&e).iter().all(String::is_empty) && e.chapters().is_none());
    e.undo(false);
    assert_eq!(marks(&e)[4], "Capítulo 2");
    while e.undo(false).is_some() {}
    assert!(!e.is_modified() && marks(&e).iter().all(String::is_empty));
}

/// Typing in cells, notes and paragraphs with notes only touches their block; in the debug build
/// every fast read is also compared with reading the whole document.
#[test]
fn typing_in_cells_notes_and_joins_is_local() {
    let cell = |t: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p(t));
    let li = |t: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let tbl = |x: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}<w:tc><w:tcPr/>{x}</w:tc></w:tr></w:tbl>", cell("a"), cell("b"), cell("c"));
    let mut e = editor_with(&[p("uno"), li("lista"), tbl(&li("en celda")), li("sigue"), tbl(&p("otra")), p("dos"), p("tres")].concat());
    e.take_change();
    let at = |e: &Editor, t: &str| {
        let mut r = None;
        paragraphs(&e.doc.sections[0].blocks, &mut |x| if x.logical() == t && r.is_none() { r = Some(x.id) });
        TextPos { p: r.unwrap(), i: 0 }
    };
    for (t, block) in [("a", 2), ("en celda", 2), ("otra", 4), ("sigue", 3), ("dos", 5)] {
        let s = at(&e, t);
        let s = e.write((s, s), "x", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(0, block), "{t}");
        e.write(s, "y", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(0, block), "{t}");
    }
    e.undo(false).unwrap();
    assert_eq!(e.take_change(), Change::Paragraph(0, 5));
    // Backspace at the start joins two paragraphs, undo parts them again.
    let s = at(&e, "tres");
    let s = e.delete_forward(s, -1, false).unwrap();
    assert_eq!((e.take_change(), texts(&e).last().unwrap().as_str(), s.0.i), (Change::Join(0, 5), "dostres", 3));
    e.undo(false).unwrap();
    assert_eq!((e.take_change(), texts(&e).last().unwrap().as_str()), (Change::Split(0, 5), "tres"));
    e.undo(true).unwrap();
    assert_eq!(e.take_change(), Change::Join(0, 5));
    // Joining to a list or splitting one changes the numbers after it.
    let s = at(&e, "xysigue");
    e.split((s, s)).unwrap();
    assert_eq!(e.take_change(), Change::All);
    // A note: its text and that of the paragraph it is in.
    let s = at(&e, "uno");
    e.insert_note((TextPos { i: 3, ..s }, TextPos { i: 3, ..s }), false).unwrap();
    assert_eq!(e.take_change(), Change::All);
    let n = e.doc.notes[0].blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
    let s = TextPos { p: n, i: e.len(n) };
    e.write((s, s), "nota", &[]).unwrap();
    assert_eq!(e.take_change(), Change::Paragraph(0, 0));
    let s = TextPos { i: 1, ..e.start() };
    e.write((s, s), "z", &[]).unwrap();
    assert_eq!(e.take_change(), Change::Paragraph(0, 0));
    assert_eq!(e.end_of(n).p, n);
    assert_eq!(e.end_of(s.p).p, *e.doc.sections[0].blocks.iter().rev().find_map(|b| if let Block::Paragraph(p) = b { Some(&p.id) } else { None }).unwrap());
}

#[test]
fn a_paragraph_change_touches_only_what_it_says() {
    let ppr = "<w:pPr><w:keepNext/><w:pBdr><w:top w:val=\"wave\" w:sz=\"12\" w:space=\"1\" w:color=\"FF0000\"/><w:between w:val=\"single\" w:sz=\"4\"/></w:pBdr><w:tabs><w:tab w:val=\"bar\" w:pos=\"300\"/><w:tab w:val=\"left\" w:leader=\"heavy\" w:pos=\"2000\"/></w:tabs><w:spacing w:beforeAutospacing=\"1\" w:after=\"100\"/><w:ind w:start=\"500\" w:hanging=\"200\"/></w:pPr>";
    let mut e = editor_with(&format!("<w:p>{ppr}<w:r><w:t>uno</w:t></w:r></w:p>{}", p("dos")));
    let was = xml(&mut e);
    let sel = (pos_at(&e, 0, 0), pos_at(&e, 1, 1));
    let side = Side { thickness: 1.5, color: 0x00AA00, style: BorderStyle::Dashed, space: 3. };
    let now = e.paragraph(sel.0.p).unwrap().prop.clone();
    let mut to = now.clone();
    to.left = 40.;
    to.borders[2] = Some(side);
    to.tabs.push(TabStop { pos: 200., kind: Align::Left, decimal: true, leader: Some('.') });
    to.outline = Some(2);
    to.no_hyphenation = true;
    let c = ParaChange::between(&now, &to);
    assert_eq!((c.right, c.keep_next, c.before, c.background), (None, None, None, None));
    e.paragraph_format(sel, &c, None).unwrap();
    let x = xml(&mut e);
    for s in ["w:val=\"wave\"", "<w:between ", "w:val=\"bar\"", "w:leader=\"heavy\"", "w:beforeAutospacing=\"1\"", "w:hanging=\"200\"", "w:left=\"800\"", "<w:keepNext/>"] {
        assert!(x.contains(s), "{s}: {x}");
    }
    assert!(!x.contains("w:start="));
    assert_eq!(e.paragraph(sel.0.p).unwrap().prop, to);
    // The second one only got what changed.
    let q = &e.paragraph(sel.1.p).unwrap().prop;
    assert!(q.left == 40. && q.borders[2] == Some(side) && q.outline == Some(2) && !q.keep_next && q.first_line == 0.);
    e.undo(false).unwrap();
    assert_eq!(xml(&mut e), was);
    // Nothing to change, no step.
    let n = e.undo_step_count();
    e.paragraph_format(sel, &ParaChange::default(), None).unwrap();
    assert_eq!(e.undo_step_count(), n);
}
#[test]
fn format_and_drop_cap_are_one_step() {
    let mut e = editor_with(&p("Érase una vez"));
    let was = xml(&mut e);
    let at = pos_at(&e, 0, 0);
    let cap = edit::DropCapSettings { lines: 3, letters: 1, distance: 4. };
    let d = ParaChange { after: Some(10.), keep_lines: Some(true), ..Default::default() };
    let s = e.paragraph_format((at, at), &d, Some(Some(cap))).unwrap();
    assert_eq!(e.drop_cap_at(s.1.p), Some(cap));
    assert_eq!(e.paragraph(s.1.p).unwrap().prop.after, 10.);
    e.undo(false).unwrap();
    assert_eq!(xml(&mut e), was);
}
#[test]
fn text_after_a_note_mark_is_not_raised() {
    let mut e = editor_with(&p("uno"));
    let at = pos_at(&e, 0, 3);
    let s = e.insert_note((at, at), false).unwrap();
    let back = e.note_reference(s.1.p).unwrap();
    e.write((back, back), " dos", &[]).unwrap();
    let x = xml(&mut e);
    assert!(x.contains("> dos</w:t>") && x.matches("superscript").count() == 1, "{x}");
}
#[test]
fn a_page_break_starts_a_paragraph() {
    let mut e = editor_with(&p("unodos"));
    let was = xml(&mut e);
    let at = pos_at(&e, 0, 3);
    let s = e.page_break((at, at)).unwrap();
    assert_eq!(xml(&mut e).matches("<w:br w:type=\"page\"/>").count(), 1);
    assert!(e.paragraph(s.1.p).unwrap().text() == "dos" && s.1.i == 0);
    // Going back removes the break first and joins the paragraphs after.
    let s = e.delete_forward(s.1, -1, false).unwrap();
    assert!(!xml(&mut e).contains("w:br "));
    e.delete_forward(s.1, -1, false).unwrap();
    assert_eq!(e.paragraph(pos_at(&e, 0, 0).p).unwrap().text(), "unodos");
    for _ in 0..3 {
        e.undo(false).unwrap();
    }
    assert_eq!(xml(&mut e), was);
    // A table put there stays on the new page, and the break before a heading is not a heading.
    let mut e = editor_with("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>");
    let at = pos_at(&e, 0, 0);
    e.page_break((at, at)).unwrap();
    let x = xml(&mut e);
    assert!(x.find("w:br ").unwrap() < x.find("Heading1").unwrap() && x.matches("Heading1").count() == 1, "{x}");
    // That of a section, neither: numbered headings go on as they were. In the middle of one, both parts are.
    for (i, headings) in [(0, 1), (2, 2)] {
        let mut e = editor_with("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>");
        let was = xml(&mut e);
        let at = pos_at(&e, 0, i);
        e.section_break((at, at)).unwrap();
        let x = xml(&mut e);
        assert!(x.matches("Heading1").count() == headings && x.matches("<w:sectPr").count() == 2, "{x}");
        e.undo(false).unwrap();
        assert_eq!(xml(&mut e), was);
    }
}

/// The last paragraph of a section carries its settings, and typing in it is still local.
#[test]
fn typing_where_a_section_ends_is_local() {
    let end = |t: &str| format!("<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"9000\" w:h=\"9000\"/></w:sectPr></w:pPr>{t}</w:p>");
    let mut e = editor_with(&[p("uno"), end("<w:r><w:t>dos</w:t></w:r>"), end(""), p("tres")].concat());
    e.take_change();
    for (s, i, n) in [(0, 1, 3), (1, 0, 0)] {
        let Block::Paragraph(q) = &e.doc.sections[s].blocks[i] else { panic!() };
        let at = TextPos { p: q.id, i: n };
        let r = e.write((at, at), "x", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(s, i));
        e.insert_note(r, false).unwrap();
        e.take_change();
        e.write(r, "y", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(s, i));
    }
    let sizes: Vec<f32> = e.doc.sections.iter().map(|s| s.width).collect();
    assert_eq!((sizes.len(), sizes[0], sizes[1]), (3, 450., 450.));
}

/// A column break leaves what comes after it in another paragraph, as a page break does, and what
/// is inserted fits in the column.
#[test]
fn a_leaflet_in_columns() {
    let mut e = editor_with(&p("uno"));
    e.columns((e.start(), e.start()), 3).unwrap();
    let s = e.column_break((pos_at(&e, 0, 3), pos_at(&e, 0, 3))).unwrap();
    let s = e.write(s, "dos", &[]).unwrap();
    e.paragraphs_with(s, &ParaFormat::Style("+heading 1".into())).unwrap();
    let styles: Vec<bool> = e.doc.sections[0].blocks.iter().map(|b| matches!(b, Block::Paragraph(p) if p.prop.outline == Some(0))).collect();
    assert_eq!((texts(&e), styles), (vec!["uno".to_string(), "\u{b}dos".into()], vec![false, true]));
    let column = e.text_width(s.1.p);
    let all = e.doc.sections[0].width - e.doc.sections[0].margin[1] - e.doc.sections[0].margin[3];
    assert!(column > 72. && column < all / 3., "{column}");
    let s = e.insert_image(s, b"\x89PNG\r\n\x1a\nnada".to_vec(), "png", 4000, 4000).unwrap();
    let x = xml(&mut e);
    let cx: f32 = x.split("cx=\"").nth(1).and_then(|t| t.split('"').next()).unwrap().parse().unwrap();
    assert!((cx / 12700. - column).abs() < 0.1, "{cx}");
    // Going back from the top of the column takes the break away.
    let s = TextPos { i: 1, ..s.1 };
    e.delete_forward(s, -1, false).unwrap();
    assert!(texts(&e)[1].starts_with("dos"));
}

#[test]
fn a_change_of_only_spaces_is_not_shown_as_a_paragraph_mark() {
    let mut e = tracking(&p("uno"));
    e.write((pos_at(&e, 0, 3), pos_at(&e, 0, 3)), "  ", &[]).unwrap();
    assert_eq!(e.list_changes().iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["··"]);
}

/// What is put in a cell fits in it.
#[test]
fn a_picture_fits_in_its_cell() {
    let cell = |w: u32, t: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{t}</w:tc>");
    let table = |a: &str, b: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"6000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell(2000, a), cell(6000, b));
    let mut e = editor_with(&format!("{}{}", table(&p("foto"), &format!("{}{}", table(&p("dentro"), &p("")), p("nombre"))), p("fin")));
    let ids: Vec<(u32, String)> = {
        let mut v = vec![];
        all_paragraphs(&e.doc, &mut |p| v.push((p.id, p.text())));
        v
    };
    let id = |t: &str| ids.iter().find(|x| x.1 == t).unwrap().0;
    let (photo, inner, name) = (e.text_width(id("foto")), e.text_width(id("dentro")), e.text_width(id("nombre")));
    assert!((photo - 100. + 10.8).abs() < 0.1 && (name - 300. + 10.8).abs() < 0.1, "{photo} {name}");
    // The one inside is as its own grid says, but not wider than the cell with much.
    assert!(inner < name && inner > 20., "{inner}");
    let s = TextPos { p: id("foto"), i: 4 };
    e.insert_image((s, s), b"\x89PNG\r\n\x1a\nnada".to_vec(), "png", 900, 900).unwrap();
    let x = xml(&mut e);
    let cx: f32 = x.split("cx=\"").nth(1).and_then(|t| t.split('"').next()).unwrap().parse().unwrap();
    assert!((cx / 12700. - photo).abs() < 0.1, "{cx}");
}

/// A table in a cell of another, forty times: the width is found in one go down.
#[test]
fn the_width_of_a_cell_inside_many() {
    let mut e = editor_with("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"1000\"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>");
    let s = std::mem::take(&mut e.doc.sections[0].blocks);
    let Block::Table(outer) = s[0].clone() else { panic!() };
    let Block::Paragraph(q) = &outer.rows[0].cells[0].blocks[0] else { panic!() };
    // Every table takes the whole width: each level loses the margins of its cell.
    let nested = |levels: usize| {
        let mut b = vec![Block::Paragraph(Paragraph { id: 9999, ..q.clone() })];
        for _ in 0..levels {
            let mut t = outer.clone();
            t.rows[0].cells[0].blocks = b;
            b = vec![s[1].clone(), Block::Table(t)];
        }
        b
    };
    let one = |w: f32| (w * 0.75 - 10.8).max(4.);
    let t = std::time::Instant::now();
    for levels in [1, 2, 40] {
        let w = (0..levels).fold(450., |w, _| one(w));
        assert!((super::edit::room_in_cell(&nested(levels), 9999, 450.) - w).abs() < 0.1, "{levels}");
    }
    assert!(t.elapsed().as_secs() < 40);
}

#[test]
fn places_inside_a_letter_and_past_the_end() {
    let mut e = editor_with("<w:p><w:r><w:t></w:t></w:r></w:p>");
    let s = e.start();
    e.write((s, s), "a»é", &[]).unwrap();
    let at = |i| TextPos { i, ..s };
    assert_eq!([0, 1, 2, 3, 4, 5, 9].map(|i| e.whole_letters(at(i)).i), [0, 1, 1, 3, 3, 5, 5]);
    e.write((at(2), at(4)), "ñ", &[]).unwrap();
    assert_eq!(e.logical(s.p), "añé");
    e.delete((at(4), at(2))).unwrap();
    assert_eq!(e.logical(s.p), "aé");
    // The same as in its text as a whole, also beside what is not text.
    let e = editor_with("<w:p><w:r><w:tab/><w:t>é</w:t><w:tab/><w:br/><w:t>a</w:t></w:r><w:r><w:t>»</w:t><w:tab/></w:r></w:p>");
    let s = e.start();
    let t = e.logical(s.p);
    for i in 0..t.len() + 3 {
        let near = (0..=i.min(t.len())).rev().find(|i| t.is_char_boundary(*i)).unwrap();
        assert_eq!(e.whole_letters(TextPos { i: i as u32, ..s }).i as usize, near, "{i}");
    }
}

/// At the start of a paragraph a table goes before it, so one can be put above a title.
#[test]
fn a_table_goes_before_the_paragraph_that_starts_there() {
    let shape = |i: u32| {
        let mut e = editor_with(&format!("{}{}", p("Uno"), p("Dos")));
        let at = pos_at(&e, 0, i);
        e.insert_table((at, at), 1, 1).unwrap();
        e.doc.sections[0].blocks.iter().map(|b| if let Block::Paragraph(p) = b { p.text() } else { "tabla".into() }).collect::<Vec<_>>()
    };
    assert_eq!(shape(0), ["tabla", "Uno", "Dos"]);
    assert_eq!(shape(3), ["Uno", "tabla", "Dos"]);
}

#[test]
fn replies_follow_one_another() {
    let mut e = editor_with(&p("Hola mundo"));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 4));
    e.set_comment(s, "Pregunta").unwrap();
    for t in ["Una", "Dos", "Tres"] {
        let last = e.doc.comments.len() - 1;
        e.reply(s, last, t).unwrap();
    }
    let ids: Vec<String> = e.doc.comments.iter().map(|c| c.id.clone()).collect();
    let x = xml(&mut e);
    for m in ["commentRangeStart", "commentRangeEnd", "commentReference"] {
        let at: Vec<usize> = ids.iter().map(|i| x.find(&format!("<w:{m} w:id=\"{i}\"")).unwrap()).collect();
        assert!(at.is_sorted(), "{m}: {x}");
    }
    assert!(e.doc.comments[1..].iter().all(|c| c.parent == Some(0)));
}

/// Typing in a paragraph with a comment, a field, a control or a picture reads only it (the debug
/// build compares it with reading everything), and not when the rest depends on it.
#[test]
fn paragraphs_with_more_than_text_are_read_alone() {
    let r = |t: &str| format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>");
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let field = |i: &str| format!("{}<w:r><w:instrText>{i}</w:instrText></w:r>{}{}{}", fc("begin"), fc("separate"), r("7"), fc("end"));
    let start = "<w:commentRangeStart w:id=\"0\"/>";
    let end = "<w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r>";
    let shape = "<w:r><w:pict><v:rect xmlns:v=\"urn:schemas-microsoft-com:vml\" style=\"width:40pt;height:20pt\"/></w:pict></w:r>";
    let sdt = format!("<w:sdt><w:sdtPr><w:tag w:val=\"a\"/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", r("ctl"));
    let simple = format!("<w:fldSimple w:instr=\" PAGE \">{}</w:fldSimple>", r("1"));
    let equation = "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x</m:t></m:r></m:oMath>";
    let table = |x: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p>{x}</w:p></w:tc><w:tc>{}</w:tc></w:tr></w:tbl>", p("otra"));
    let type_in = |body: &str, comment: bool| {
        let mut e = editor_with(&[p("cero"), body.to_string(), p("fin")].concat());
        if comment {
            let s = (pos_at(&e, 1, 1), pos_at(&e, 1, 3));
            e.set_comment(s, "Pregunta").unwrap();
        }
        e.take_change();
        let mut alone = vec![];
        for i in [0, 1, 2, 4] {
            let at = pos_at(&e, 1, i);
            e.write((at, at), "x", &[]).unwrap();
            assert_eq!(e.take_change(), Change::Paragraph(0, 1), "{body}");
            alone.push(e.reread_alone);
        }
        alone.iter().all(|a| *a)
    };
    for x in [field(" PAGE "), field(" REF a "), field(" DATE "), shape.into(), sdt, simple, equation.into(), field(" PAGE ") + shape] {
        let x = format!("{}{x}{}", r("uno "), r(" dos"));
        assert!(type_in(&format!("<w:p>{x}</w:p>"), false), "{x}");
        assert!(type_in(&table(&x), false), "in a table: {x}");
    }
    assert!(type_in(&p("uno dos"), true), "a comment");
    // A field that goes on in the next paragraph depends on it. A comment does not.
    let two = |a: &str, b: &str| format!("<w:p>{}{a}{}</w:p><w:p>{}{b}{}</w:p>", r("uno "), r("dos"), r("tres "), r("cuatro"));
    assert!(!type_in(&two(&(fc("begin") + "<w:r><w:instrText> REF a </w:instrText></w:r>" + &fc("separate")), &fc("end")), false));
    assert!(type_in(&two(start, end), false));
}

/// Paragraphs and tables with notes are read alone too (the debug build compares it with reading
/// everything): Enter and Backspace around a note do not move the others.
#[test]
fn paragraphs_with_notes_are_read_alone() {
    let cell = |t: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p(t));
    let tbl = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}</w:tr></w:tbl>", cell("celda"));
    let mut e = editor_with(&[p("cero"), p("uno dos"), tbl, p("tres")].concat());
    for (n, i, end) in [(3, 4, false), (2, 5, false), (1, 7, true), (1, 3, false), (0, 4, false)] {
        let at = pos_at(&e, n, i);
        let s = e.insert_note((at, at), end).unwrap();
        e.write(s, &format!("nota {n}"), &[]).unwrap();
    }
    e.take_change();
    let marks = |e: &Editor| e.doc.notes.iter().map(|n| n.mark.clone()).collect::<Vec<_>>();
    let before = (marks(&e), xml(&mut e));
    assert_eq!(before.0, ["1", "2", "i", "3", "4"]);
    for i in [0, 2, 3, 4, 6, 8] {
        let at = pos_at(&e, 1, i);
        let s = e.write((at, at), "x", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(0, 1));
        let s = e.split(s).unwrap();
        assert_eq!(e.take_change(), Change::Split(0, 1), "{i}");
        e.delete_forward(s.1, -1, false).unwrap();
        assert_eq!(e.take_change(), Change::Join(0, 1), "{i}");
        assert_eq!(marks(&e), before.0);
        (0..3).for_each(|_| assert!(e.undo(false).is_some()));
        e.take_change();
    }
    // In the text of a note, which is saved.
    for (i, block) in [(1, 1), (4, 3)] {
        let id = e.doc.notes[i].blocks[0..1].iter().map(|b| if let Block::Paragraph(p) = b { p.id } else { 0 }).next().unwrap();
        let at = TextPos { p: id, i: e.len(id) };
        e.write((at, at), " más", &[]).unwrap();
        assert_eq!(e.take_change(), Change::Paragraph(0, block));
        assert!(e.reread_alone, "{i}");
        let o = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(matches!(&o.doc.notes[i].blocks[0], Block::Paragraph(p) if p.text().ends_with(" más")));
        e.undo(false).unwrap();
        e.take_change();
    }
    let at = pos_at(&e, 2, 2);
    e.write((at, at), "x", &[]).unwrap();
    assert_eq!(e.take_change(), Change::Paragraph(0, 2));
    e.undo(false).unwrap();
    // Enter and Backspace in a cell and in a note.
    e.take_change();
    let note = e.doc.notes[3].blocks.iter().map(|b| if let Block::Paragraph(p) = b { p.id } else { 0 }).next().unwrap();
    for (s, block) in [(pos_at(&e, 2, 2), 2), (TextPos { p: note, i: 3 }, 2)] {
        let s = e.split((s, s)).unwrap();
        assert_eq!((e.take_change(), e.reread_alone), (Change::Block(0, block), true));
        let s = e.write(s, "y", &[]).unwrap();
        assert_eq!((e.take_change(), e.reread_alone), (Change::Paragraph(0, block), true));
        let s = e.delete((TextPos { i: 0, ..s.1 }, s.1)).unwrap();
        let s = e.delete_forward(s.1, -1, false).unwrap();
        e.take_change();
        assert!(e.reread_alone);
        // Several in a row: an empty paragraph is cut in two.
        let end = TextPos { i: e.len(s.1.p), p: s.1.p };
        let mut at = (end, end);
        for _ in 0..3 {
            at = e.split(at).unwrap();
            assert_eq!((e.take_change(), e.reread_alone), (Change::Block(0, block), true));
        }
        (0..3).for_each(|_| assert!(e.undo(false).is_some()));
        (0..4).for_each(|_| assert!(e.undo(false).is_some()));
        assert_eq!((marks(&e), xml(&mut e)), before);
        e.take_change();
    }
    e.write((at, at), "x", &[]).unwrap();
    e.undo(false).unwrap();
    assert_eq!((marks(&e), xml(&mut e)), before);
    // Without the note, those after it count one less.
    let (a, b) = (pos_at(&e, 1, 3), pos_at(&e, 1, 4));
    e.delete((a, b)).unwrap();
    assert_eq!(marks(&e), ["1", "i", "2", "3"]);
}

#[test]
fn typing_after_hiding_the_selection() {
    for (from, to, seen) in [((0, 4), (0, 7), "uno x tres"), ((0, 8), (0, 12), "uno dos x"), ((0, 0), (0, 12), "x"), ((0, 8), (1, 6), "uno dos x")] {
        for backwards in [false, true] {
            let mut e = editor_with(&[p("uno dos tres"), p("cuatro")].concat());
            let (a, b) = (pos_at(&e, from.0, from.1), pos_at(&e, to.0, to.1));
            let s = if backwards { (b, a) } else { (a, b) };
            let s = e.format_value(s, &[CharFormat::Hidden(true)]).unwrap();
            assert_eq!(s, (a, a));
            e.write(s, "x", &[]).unwrap();
            assert_eq!(texts(&e)[0], seen);
            let x = xml(&mut e);
            assert!(x.contains("vanish"), "{x}");
            (0..2).for_each(|_| assert!(e.undo(false).is_some()));
            assert_eq!(texts(&e), ["uno dos tres", "cuatro"]);
        }
    }
}

/// The body with tables and notes, whose paragraphs are in another part.
fn long(n: usize) -> Editor {
    let cell = |i: usize| format!("<w:tc><w:tcPr/><w:p><w:r><w:t>c{i}</w:t></w:r></w:p></w:tc>");
    let body: String = (0..n)
        .map(|i| match i % 7 {
            3 => format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"100\"/><w:gridCol w:w=\"100\"/></w:tblGrid><w:tr>{0}{0}</w:tr><w:tr>{0}{0}</w:tr></w:tbl>", cell(i)),
            5 => format!("<w:p><w:r><w:t>with note {i}</w:t></w:r><w:r><w:footnoteReference w:id=\"{i}\"/></w:r></w:p>"),
            _ => p(&format!("paragraph {i}")),
        })
        .collect();
    let mut q = Package::from_bytes(editor_with(&body).bytes().unwrap()).unwrap();
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let notes: String = (0..n).filter(|i| i % 7 == 5).map(|i| format!("<w:footnote w:id=\"{i}\">{}{}</w:footnote>", p("one"), p("two"))).collect();
    ooxml::parts::add_part(&mut q, "word/document.xml", "word/footnotes.xml", format!("<w:footnotes xmlns:w=\"{w}\">{notes}</w:footnotes>").into_bytes(), "footnotes", "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml").unwrap();
    Editor::new(q.write().unwrap()).unwrap()
}
#[test]
fn elements_are_found_from_anywhere() {
    let mut e = long(150);
    let mut ids = vec![];
    e.tree.root.walk(&mut |x| ids.push((None, x.id)));
    for (i, p) in e.others.iter().enumerate() {
        p.tree.root.walk(&mut |x| ids.push((Some(i), x.id)));
    }
    ids.retain(|x| x.1 != 0);
    assert!(ids.iter().any(|x| x.0.is_some()) && ids.len() > 1000);
    let check = |e: &Editor, (part, id): (Option<usize>, u32)| {
        let root = part.map_or(&e.tree.root, |i| &e.others[i].tree.root);
        assert!(e.path(id) == root.path(id) && e.part_of_id(id) == part, "{part:?} {id}");
    };
    // In order, backwards, and jumping from one place to another.
    ids.iter().for_each(|x| check(&e, *x));
    ids.iter().rev().for_each(|x| check(&e, *x));
    let mut k = 1usize;
    for _ in 0..2000 {
        k = k * 48271 % 2147483647;
        check(&e, ids[k % ids.len()]);
        check(&e, ids[(k + k % 5) % ids.len()]);
    }
    // And after what was there is gone.
    let s = (pos_at(&e, 20, 0), pos_at(&e, 60, 0));
    e.delete(s).unwrap();
    assert!(e.path(u32::MAX).is_none());
    e.undo(false).unwrap();
    ids.iter().rev().step_by(3).for_each(|x| check(&e, *x));
}
#[test]
fn a_change_to_all_the_text_does_not_go_over_it_for_each_paragraph() {
    let mut e = long(12_000);
    let all = (e.start(), e.end_of(e.start().p));
    let t = testdir::CpuTimer::start();
    e.format_value(all, &[CharFormat::Bold(true)]).unwrap();
    e.undo(false).unwrap();
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

#[test]
fn a_comment_on_a_word_that_begins_with_an_accent() {
    let mut e = Editor::blank();
    let at = e.start();
    let s = e.write((at, at), "Índice de años", &[]).unwrap();
    e.set_comment((at, at), "ojo").unwrap();
    let t = e.doc.sections[0].blocks.iter().find_map(|b| if let crate::Block::Paragraph(p) = b { p.chunks.iter().find(|t| t.prop.comment.is_some()) } else { None }).unwrap();
    assert_eq!(format!("{:?}", t.content), format!("{:?}", crate::RunContent::Text("Índice".into())));
    // At the end it is the last one.
    e.set_comment(s, "otro").unwrap();
    assert_eq!(e.doc.comments.len(), 2);
}
/// Twenty tables one inside another, and there is always a cell for the cursor.
#[test]
fn tables_inside_tables_end() {
    let mut e = Editor::blank();
    let at = e.start();
    let mut s = (at, at);
    let mut n = 0;
    while let Ok(x) = e.insert_table(s, 1, 1) {
        (s, n) = (x, n + 1);
        assert!(n < 100);
    }
    assert!(n > 5, "{n}");
    e.write(s, "dentro", &[]).unwrap();
}
/// With each letter in a text box all the document was read again.
#[test]
fn typing_in_a_text_box_reads_only_its_paragraph() {
    let vml = "<w:r><w:pict><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\" id=\"b1\" type=\"#_x0000_t202\" style=\"position:absolute;width:120pt;height:80pt\"><v:textbox><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>";
    let mut e = editor_with(&format!("<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two </w:t></w:r>{vml}<w:r><w:t> three</w:t></w:r></w:p><w:p><w:r><w:t>four</w:t></w:r></w:p>"));
    let mut p = 0;
    all_paragraphs(&e.doc, &mut |x| if x.text() == "box" { p = x.id });
    assert!(p != 0);
    let at = TextPos { p, i: 1 };
    let mut s = (at, at);
    let texts = |e: &Editor| {
        let mut v = vec![];
        all_paragraphs(&e.doc, &mut |x| v.push(x.text()));
        v
    };
    let before = texts(&e);
    e.take_change();
    for (c, kind) in [("a", Change::Paragraph(0, 1)), ("\n", Change::Block(0, 1)), ("b", Change::Paragraph(0, 1))] {
        s = if c == "\n" { e.split(s).unwrap() } else { e.write(s, c, &[]).unwrap() };
        assert_eq!((e.take_change(), e.reread_alone), (kind, true), "{c:?}");
    }
    assert_eq!(texts(&e).iter().filter(|t| ["ba", "box"].contains(&t.as_str())).count(), 2, "{:?}", texts(&e));
    // Backspace: the letter, and then the paragraph.
    s = e.delete_forward(s.1, -1, false).unwrap();
    assert_eq!((e.take_change(), e.reread_alone), (Change::Paragraph(0, 1), true));
    e.delete_forward(s.1, -1, false).unwrap();
    assert_eq!((e.take_change(), e.reread_alone), (Change::Block(0, 1), true));
    while e.undo(false).is_some() {}
    assert_eq!(texts(&e), before);
    e.bytes().unwrap();
}

/// Undoing what was erased brings it back without taking what had been typed before it.
#[test]
fn typing_and_erasing_are_undone_apart() {
    let mut e = editor_with("<w:p/>");
    let at = e.start();
    let mut s = (at, at);
    for c in ["one ", "t", "w", "o"] {
        s = e.write(s, c, &[]).unwrap();
    }
    for _ in 0..2 {
        s = e.delete_forward(s.1, -1, false).unwrap();
    }
    s = e.write(s, "x", &[]).unwrap();
    s = e.delete_forward(s.1, -1, true).unwrap();
    e.write(s, "y", &[]).unwrap();
    let mut seen = vec![texts(&e)[0].clone()];
    for _ in 0..5 {
        assert!(e.undo(false).is_some());
        seen.push(texts(&e)[0].clone());
    }
    assert_eq!(seen, ["one y", "one ", "one tx", "one t", "one two", ""]);
    while e.undo(true).is_some() {}
    assert_eq!(texts(&e)[0], "one y");
}

/// What is struck out is not typed over again: it is the next letter that goes.
#[test]
fn typing_over_what_is_struck_out() {
    let gone = "<w:del w:id=\"9\" w:author=\"Ana\"><w:r><w:delText>xy</w:delText></w:r></w:del>";
    for tracks in [true, false] {
        let mut e = tracking(&format!("<w:p>{gone}<w:r><w:t>casa</w:t></w:r></w:p>"));
        e.doc.track_changes = tracks;
        let mut s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
        for c in ["p", "e", "r", "o", "s"] {
            s = e.write_over(s, c, &[]).unwrap();
        }
        // From the start again, over what was just written.
        s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
        s = e.write_over(s, "z", &[]).unwrap();
        assert_eq!(s.0, s.1);
        let all = (e.start(), e.start());
        e.resolve_all_changes(all, true).unwrap();
        assert_eq!(e.logical(e.start().p), "zeros", "{tracks}");
    }
}
/// Typing over what is selected is a single step, also when it takes several paragraphs.
#[test]
fn typing_over_a_selection_is_undone_at_once() {
    let mut e = editor_with("<w:p><w:r><w:t>one two</w:t></w:r></w:p><w:p><w:r><w:t>three</w:t></w:r></w:p>");
    let (a, b) = (pos_at(&e, 0, 4), pos_at(&e, 1, 2));
    for to in [TextPos { i: 7, ..a }, b] {
        let mut s = (a, to);
        for c in ["n", "e", "w"] {
            s = e.write(s, c, &[]).unwrap();
        }
        assert!(texts(&e)[0].starts_with("one new"));
        assert_eq!(e.undo(false), Some((a, to)));
        assert_eq!(texts(&e), ["one two", "three"]);
        assert!(!e.can().0);
        e.undo(true);
        assert!(texts(&e)[0].starts_with("one new"));
        e.undo(false);
    }
}
/// With the changes tracked, what is typed over is struck once, letter by letter.
#[test]
fn typing_over_with_the_changes_tracked() {
    let mut e = tracking(&p("casa vieja"));
    let mut s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    for c in ["p", "e", "r", "o"] {
        s = e.write_over(s, c, &[]).unwrap();
    }
    let of = |kind| changes(&e).into_iter().filter(|c| c.1 == kind).map(|c| c.0).collect::<String>();
    assert_eq!((of(RevisionKind::Inserted), of(RevisionKind::Deleted)), ("pero".to_string(), "casa".to_string()));
    assert_eq!(e.paragraph(s.1.p).unwrap().logical().len(), 14);
}

/// Words cut, pasted or dragged do not leave two spaces, nor get stuck to those beside.
#[test]
fn words_with_their_spaces() {
    let with = |t: &str| {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), t, &[]).unwrap();
        e
    };
    // The one between bars goes where the `|` is.
    let moved = |t: &str, copies: bool| {
        let (a, b) = (t.find('<').unwrap(), t.find('>').unwrap());
        let plain = t.replace(['<', '>', '|'], "");
        let less = |i: usize| t[..i].matches(['<', '>', '|']).count();
        let mut e = with(&plain);
        let p = e.start().p;
        let at = |i: usize| TextPos { p, i: (i - less(i)) as u32 };
        let s = (at(a), at(b));
        assert!(e.whole_words(s), "{t}");
        let r = e.move_words(s, at(t.find('|').unwrap()), copies).unwrap();
        let word = &e.logical(p)[r.0.i as usize..r.1.i as usize];
        assert_eq!(word, &t[a + 1..b], "{t}");
        let now = e.logical(p);
        e.undo(false).unwrap();
        assert_eq!(e.logical(p), plain, "in one step: {t}");
        now
    };
    assert_eq!(moved("<uno> dos tres|", false), "dos tres uno");
    assert_eq!(moved("<uno> dos| tres", false), "dos uno tres");
    assert_eq!(moved("|uno <dos> tres", false), "dos uno tres");
    assert_eq!(moved("|uno dos <tres>", true), "tres uno dos tres");
    assert_eq!(moved("a |uno <dos>, tres", false), "a dos uno, tres");
    assert_eq!(moved("uno (<dos> tres) x|", false), "uno (tres) x dos");
    assert_eq!(moved("<uno> do|s", true), "uno dounos");
    let mut e = with("uno dos tres, pan");
    let p = e.start().p;
    let s = |a, b| (TextPos { p, i: a }, TextPos { p, i: b });
    assert!(!e.whole_words(s(0, 2)) && !e.whole_words(s(0, 4)) && !e.whole_words(s(3, 7)));
    let c = e.copy(s(8, 12)).unwrap();
    e.cut_words(s(8, 12)).unwrap();
    assert_eq!(e.logical(p), "uno dos, pan");
    let r = e.paste_words(s(0, 0), &c).unwrap();
    assert_eq!((e.logical(p).as_str(), r.1.i), ("tres uno dos, pan", 4));
}

/// The paragraph of a cell that another one covers is not seen: in a list, its number was missing.
#[test]
fn a_list_does_not_count_covered_cells() {
    let cell = |m: &str, t: &str| format!("<w:tc><w:tcPr>{m}</w:tcPr>{}</w:tc>", p(t));
    let row = |m: &str, a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", cell(m, a), cell("", b));
    let body = [p("a"), format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}{}</w:tbl>", row("<w:vMerge w:val=\"restart\"/>", "b", "c"), row("<w:vMerge/>", "", "d")), p("e")].concat();
    let v = crate::edit::number_library().remove(0);
    for k in 0..2 {
        let mut e = editor_with(&body);
        let all = (pos_at(&e, 0, 0), pos_at(&e, 5, 1));
        if k == 0 { e.paragraphs_with(all, &ParaFormat::List(Some(true))) } else { e.set_list(all, &v) }.unwrap();
        let mut marks = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| marks.extend(p.mark.as_ref().map(|m| m.text.clone())));
        assert_eq!(marks.len(), 5, "{marks:?}");
        assert!(marks[4].contains(['5', 'e', 'v']), "{marks:?}");
    }
}

/// Nor when the numbers come with the style, or with the file.
#[test]
fn the_paragraph_of_a_covered_cell_has_no_number() {
    let n = |t: &str| p(t).replace("<w:p>", "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>");
    let row = |m: &str, a: &str, b: &str| format!("<w:tr><w:tc><w:tcPr>{m}</w:tcPr>{}</w:tc><w:tc>{}</w:tc></w:tr>", n(a), n(b));
    let table = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}{}{}</w:tbl>", row("<w:vMerge w:val=\"restart\"/>", "b", "c"), row("<w:vMerge/>", "", "d"), row("", "e", "f"));
    let mut e = editor_with(&p("a"));
    e.set_list((e.start(), e.start()), &crate::edit::number_library().remove(0)).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let at = x.find("<w:sectPr").unwrap();
    q.set("word/document.xml", format!("{}{table}{}{}", &x[..at], n("g"), &x[at..]).into_bytes());
    let e = Editor::new(q.write().unwrap()).unwrap();
    let mut marks = vec![];
    crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| marks.push((p.text(), p.mark.as_ref().map(|m| m.text.clone()))));
    assert_eq!(marks.len(), 8);
    assert!(marks.iter().all(|m| m.1.is_none() == m.0.is_empty()), "{marks:?}");
    assert!(marks[7].1.as_ref().is_some_and(|m| m.contains('7')), "{marks:?}");
}

/// The big letter that begins a paragraph is a paragraph of its own, which nobody sees as one: there was a number less.
#[test]
fn a_list_does_not_count_a_drop_cap() {
    let letter = "<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/></w:pPr><w:r><w:t>O</w:t></w:r></w:p>";
    let v = crate::edit::number_library().remove(0);
    for k in 0..2 {
        let mut e = editor_with(&[&p("a"), letter, &p("nce"), &p("b")].concat());
        let all = (pos_at(&e, 0, 0), pos_at(&e, 3, 1));
        if k == 0 { e.paragraphs_with(all, &ParaFormat::List(Some(true))) } else { e.set_list(all, &v) }.unwrap();
        let mut marks = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| marks.extend(p.mark.as_ref().map(|m| m.text.to_string())));
        assert!(marks.len() == 3 && marks[2].contains('3'), "{marks:?}");
        assert!(e.undo(false).is_some());
    }
}

/// The drop cap of a paragraph that changes with others: its own space, its height and its size are those of its
/// lines, and its style, that of the rest of its paragraph.
#[test]
fn a_drop_cap_goes_with_its_paragraph() {
    let kept = "w:before=\"0\" w:after=\"0\" w:line=\"772\" w:lineRule=\"exact\"";
    let letter = format!("<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:numPr><w:numId w:val=\"0\"/></w:numPr><w:spacing {kept}/></w:pPr><w:r><w:rPr><w:sz w:val=\"96\"/></w:rPr><w:t>O</w:t></w:r></w:p>");
    let v = crate::edit::number_library().remove(0);
    for k in 0..6 {
        let mut e = editor_with(&(p("a") + &letter + &p("nce") + &p("b")));
        let all = (pos_at(&e, 0, 0), pos_at(&e, 3, 1));
        let style = e.styles().into_iter().find(|s| s.1 == "heading 1").map_or("Title".into(), |s| s.0);
        match k {
            0 => e.paragraphs_with(all, &ParaFormat::List(Some(true))),
            1 => e.set_list(all, &v),
            2 => e.paragraphs_with(all, &ParaFormat::Style(style)),
            3 => e.more_spacing(all, true),
            4 => e.paragraphs_with(all, &ParaFormat::LineSpacing(2.)),
            _ => e.paragraphs_with(all, &ParaFormat::Change(Box::new(ParaChange { before: Some(20.), ..Default::default() }))),
        }
        .unwrap();
        let mut seen = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| seen.push(p.prop.style.clone()));
        assert!(seen[1] == seen[2], "{k}: {seen:?}");
        let x = xml(&mut e);
        assert!(x.contains(kept) && x.contains("w:val=\"96\""), "{k}: {x}");
    }
}

/// The paragraph that ends a section of an ODT document, that was not there and nobody sees, took a number.
#[test]
fn a_list_does_not_count_the_end_of_a_section() {
    let end = "<w:p xmlns:ro=\"urn:rustyoffice:odf\" ro:end=\"1\"><w:pPr><w:spacing w:line=\"20\" w:lineRule=\"exact\"/><w:sectPr/></w:pPr></w:p>";
    let v = crate::edit::number_library().remove(0);
    for k in 0..2 {
        let mut e = editor_with(&[&p("a"), end, &p("b")].concat());
        let all = (pos_at(&e, 0, 0), pos_at(&e, 2, 1));
        if k == 0 { e.paragraphs_with(all, &ParaFormat::List(Some(true))) } else { e.set_list(all, &v) }.unwrap();
        let mut marks = vec![];
        e.doc.sections.iter().for_each(|s| crate::paragraphs(&s.blocks, &mut |p| marks.extend(p.mark.as_ref().map(|m| m.text.to_string()))));
        assert!(marks.len() == 2 && marks[1].contains('2'), "{marks:?}");
    }
}
