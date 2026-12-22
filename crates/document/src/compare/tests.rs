use super::*;
use crate::edit::Editor;
use crate::{Block, Document, RunContent};

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

/// Document with a body and, if there are any, footnotes (from 1 on).
pub(super) fn file(body: &str, notes: &[String]) -> Vec<u8> {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr></w:body></w:document>").into_bytes());
    if !notes.is_empty() {
        let v: String = notes.iter().enumerate().map(|(i, n)| format!("<w:footnote w:id=\"{}\">{n}</w:footnote>", i + 1)).collect();
        ooxml::parts::add_part(&mut q, "word/document.xml", "word/footnotes.xml", format!("<w:footnotes {NS}>{v}</w:footnotes>").into_bytes(), "footnotes", "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml").unwrap();
    }
    q.write().unwrap()
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>")
}
fn table(rows: &[&[&str]]) -> String {
    let r: String = rows.iter().map(|r| format!("<w:tr>{}</w:tr>", r.iter().map(|c| format!("<w:tc><w:tcPr/>{}</w:tc>", p(c))).collect::<String>())).collect();
    format!("<w:tbl><w:tblPr/><w:tblGrid/>{r}</w:tbl>")
}
/// What a document says, with its structure.
pub(super) fn shape(d: &Document) -> String {
    fn blocks(v: &[Block], o: &mut String) {
        for b in v {
            match b {
                Block::Paragraph(p) => {
                    for r in &p.chunks {
                        match &r.content {
                            RunContent::Text(t) => o.push_str(t),
                            RunContent::Object(_) => o.push_str("[obj]"),
                            RunContent::Tab => o.push('\t'),
                            RunContent::LineBreak => o.push_str("[br]"),
                            RunContent::PageBreak => o.push_str("[page]"),
                            _ => o.push_str("[?]"),
                        }
                        if let Some(l) = &r.prop.link {
                            *o += &format!("<{l}>");
                        }
                    }
                    o.push_str("¶\n");
                }
                Block::Table(t) => {
                    o.push_str("[table\n");
                    for r in &t.rows {
                        o.push_str("[row\n");
                        for c in &r.cells {
                            o.push_str("[cell\n");
                            blocks(&c.blocks, o);
                        }
                    }
                    o.push_str("table]\n");
                }
            }
        }
    }
    let mut o = String::new();
    d.sections.iter().for_each(|s| blocks(&s.blocks, &mut o));
    for n in &d.notes {
        o.push_str("[note\n");
        blocks(&n.blocks, &mut o);
    }
    for s in &d.sections {
        s.headers.iter().chain(&s.footers).flatten().for_each(|z| blocks(z, &mut o));
    }
    o
}
fn open(b: &[u8]) -> Editor {
    let mut e = Editor::new(b.to_vec()).unwrap();
    e.author = "Ana".into();
    e
}
fn work(a: &[u8], b: &[u8], task: Task) -> (Editor, Report) {
    let mut e = open(a);
    let s = e.snapshot();
    let p = run(s, Package::from_bytes(b.to_vec()).unwrap(), task).unwrap();
    let r = p.report.clone();
    let sel = (e.start(), e.start());
    e.apply_patch(sel, p).unwrap();
    (e, r)
}
fn resolved(e: &mut Editor, accept: bool) -> String {
    let (s, v) = ((e.start(), e.start()), e.version());
    e.resolve_all_changes(s, accept).unwrap();
    assert!(!e.doc.has_changes);
    let r = shape(&e.doc);
    if e.version() != v {
        e.undo(false).unwrap();
    }
    r
}
fn xml(e: &mut Editor) -> String {
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    String::from_utf8(q.part("word/document.xml").unwrap()).unwrap()
}
/// Compares and checks what has to hold always. Returns the XML with the changes.
pub(super) fn check(a: &[u8], b: &[u8]) -> (String, Report) {
    let (wa, wb) = (shape(&open(a).doc), shape(&open(b).doc));
    let (mut e, r) = work(a, b, Task::Compare);
    let x = xml(&mut e);
    assert_eq!(resolved(&mut e, true), wa, "accept all\n{x}");
    assert_eq!(resolved(&mut e, false), wb, "reject all\n{x}");
    // The same after saving and opening.
    let mut again = open(&e.bytes().unwrap());
    assert_eq!(resolved(&mut again, true), wa, "accept all, reopened\n{x}");
    assert_eq!(resolved(&mut again, false), wb, "reject all, reopened\n{x}");
    if wa == wb {
        assert!(!e.doc.has_changes, "{x}");
    }
    // One step.
    if e.can().0 {
        e.undo(false);
    }
    assert!(!e.can().0);
    assert_eq!(shape(&e.doc), wa);
    let before = xml(&mut open(a));
    assert_eq!(xml(&mut e), before);
    (x, r)
}
fn both(a: &str, b: &str) -> (String, Report) {
    check(&file(a, &[]), &file(b, &[]))
}

#[test]
fn words_of_a_paragraph() {
    let (x, r) = both(&p("El perro negro corre mucho"), &p("El gato negro corre"));
    assert!(x.contains("<w:delText>gato</w:delText>") && x.contains("<w:t>perro</w:t>"), "{x}");
    assert_eq!((r.insertions, r.deletions), (2, 1));
    // However the runs are cut, and with their format.
    let cut = "<w:p><w:r><w:t>El pe</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">rro </w:t></w:r><w:r><w:t>corre</w:t></w:r></w:p>";
    let (x, r) = both(cut, &p("El perro corre"));
    assert!(!x.contains("w:ins") && r.format_only == 1, "{x}");
    let (x, _) = both(&p("El corre"), cut);
    assert!(x.contains("<w:rPr><w:b/></w:rPr><w:delText"), "{x}");
}
#[test]
fn whole_paragraphs() {
    let (u, d, t) = (p("uno"), p("dos"), p("tres"));
    for (a, b) in [
        (format!("{u}{d}{t}"), format!("{u}{t}")),
        (format!("{u}{t}"), format!("{u}{d}{t}")),
        // At the end and at the start.
        (format!("{u}{d}{t}"), u.clone()),
        (u.clone(), format!("{u}{d}{t}")),
        (t.clone(), format!("{u}{d}{t}")),
        (u.clone(), d.clone()),
        ("<w:p/>".into(), format!("{u}{d}")),
        (format!("{u}<w:p/><w:p/>{d}"), format!("{u}<w:p/>{d}<w:p/>")),
        (format!("{u}{d}"), format!("{d}{u}")),
    ] {
        both(&a, &b);
    }
}
#[test]
fn format_of_whole_paragraphs() {
    let title = "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>Título nuevo</w:t></w:r></w:p>";
    // Rejecting an inserted heading does not leave its format to the next paragraph.
    let (mut e, _) = work(&file(&format!("{title}{}", p("texto")), &[]), &file(&p("texto"), &[]), Task::Compare);
    e.resolve_all_changes((e.start(), e.start()), false).unwrap();
    let x = xml(&mut e);
    assert!(!x.contains("w:jc"), "{x}");
    // And one by one.
    let (mut e, _) = work(&file(&format!("{title}{}", p("texto")), &[]), &file(&p("texto"), &[]), Task::Compare);
    let c = e.next_change(e.start(), 1).unwrap();
    e.decide(c, false).unwrap();
    assert!(!e.doc.has_changes, "a whole paragraph is one change");
    assert!(!xml(&mut e).contains("w:jc"));
    assert_eq!(shape(&e.doc), "texto¶\n");
    e.undo(false).unwrap();
    e.decide(c, true).unwrap();
    assert!(!e.doc.has_changes && xml(&mut e).contains("w:jc"));
}
#[test]
fn tables() {
    let t = table(&[&["a", "b"], &["uno dos tres", "x"], &["fin", "y"]]);
    let end = p("tras la tabla");
    let (x, _) = both(&format!("{t}{end}"), &format!("{}{end}", table(&[&["a", "b"], &["uno cinco tres", "x"], &["fin", "y"]])));
    assert!(!x.contains("trPr"), "only the word: {x}");
    let (x, _) = both(&format!("{t}{end}"), &format!("{}{end}", table(&[&["a", "b"], &["fin", "y"]])));
    assert!(x.contains("<w:trPr><w:ins "), "{x}");
    both(&format!("{}{end}", table(&[&["a", "b"], &["fin", "y"]])), &format!("{t}{end}"));
    // Another number of columns: rows go whole.
    both(&format!("{t}{end}"), &format!("{}{end}", table(&[&["a"], &["uno dos tres"], &["fin"]])));
    both(&end, &format!("{t}{end}"));
    both(&format!("{t}{end}"), &end);
    both(&format!("{t}<w:p/>"), &p("nada"));
    both(&p("nada"), &format!("{}{t}{t}<w:p/>", p("antes")));
    // One row is one change.
    let (mut e, _) = work(&file(&format!("{t}{end}"), &[]), &file(&format!("{}{end}", table(&[&["a", "b"], &["fin", "y"]])), &[]), Task::Compare);
    let c = e.next_change(e.start(), 1).unwrap();
    e.decide(c, false).unwrap();
    assert!(!e.doc.has_changes);
    assert!(!shape(&e.doc).contains("uno"));
}
#[test]
fn notes_links_and_fields() {
    let r = |n: u32| format!("<w:r><w:footnoteReference w:id=\"{n}\"/></w:r>");
    let par = |s: &str, more: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>{more}</w:p>");
    // A note whose text changes: inside the note.
    let a = file(&par("Con una nota", &r(1)), &[p("la nota nueva")]);
    let b = file(&par("Con una nota", &r(1)), &[p("la nota vieja")]);
    let (x, _) = check(&a, &b);
    assert!(!x.contains("w:ins"), "{x}");
    // A note only in one.
    let c = file(&par("Con una nota", ""), &[]);
    check(&c, &b);
    check(&b, &c);
    check(&file(&par("Con una nota", &format!("{}{}", r(1), r(2))), &[p("otra"), p("la nota vieja")]), &b);
    // Links and fields go whole.
    let l = |t: &str| format!("<w:p><w:r><w:t>Ver </w:t></w:r><w:hyperlink w:anchor=\"m\"><w:r><w:t>{t}</w:t></w:r></w:hyperlink><w:r><w:t> y más</w:t></w:r></w:p>");
    both(&l("aquí"), &l("allí"));
    both(&l("aquí"), &p("Ver y más"));
    both(&p("Ver y más"), &l("aquí"));
    let f = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>REF x</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{t}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    both(&par("Campo ", &f("uno")), &par("Campo ", &f("dos")));
    both(&par("Campo ", &f("uno")), &par("Otro campo ", ""));
    // One that spans paragraphs, like a table of contents.
    let toc = |v: &[&str]| {
        let mut s = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText>TOC</w:instrText><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>Índice</w:t></w:r></w:p>".to_string();
        v.iter().for_each(|x| s += &p(x));
        s + "<w:p><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>"
    };
    both(&format!("{}{}", toc(&["a", "b"]), p("texto")), &format!("{}{}", toc(&["a", "c", "d"]), p("texto cambiado")));
}
#[test]
fn styles_lists_and_pictures_come_along() {
    let mut q = Package::from_bytes(file(
        &format!("{}<w:p><w:pPr><w:pStyle w:val=\"Raro\"/><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>Con estilo</w:t></w:r><w:r><w:drawing><a:x xmlns:a=\"u\" r:embed=\"rIdImg\"/></w:drawing></w:r></w:p>{}", p("uno"), p("dos")),
        &[],
    ))
    .unwrap();
    ooxml::parts::edit(&mut q, "word/styles.xml", |t| {
        for s in ["<w:style xmlns:w='u' w:type='paragraph' w:styleId='Base'><w:name w:val='Mi base'/></w:style>", "<w:style xmlns:w='u' w:type='paragraph' w:styleId='Raro'><w:name w:val='Mi estilo'/><w:basedOn w:val='Base'/><w:rPr><w:b/></w:rPr></w:style>"] {
            let x = t.from_text(s);
            t.root.children.push(Child::E(x));
        }
        Ok(())
    })
    .unwrap();
    let num = format!("<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"*\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>");
    ooxml::parts::add_part(&mut q, "word/document.xml", "word/numbering.xml", num.into_bytes(), "numbering", "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml").unwrap();
    let id = ooxml::parts::add_part(&mut q, "word/document.xml", "word/media/a.png", b"\x89PNG no de verdad".to_vec(), "image", "image/png").unwrap();
    ooxml::parts::edit(&mut q, "word/document.xml", |t| {
        t.root.walk_mut(&mut |x| if x.is("x") { x.set_attr("r:embed", &id) });
        Ok(())
    })
    .unwrap();
    let b = q.write().unwrap();
    let a = file(&format!("{}{}", p("uno"), p("dos")), &[]);
    let (mut e, r) = work(&a, &b, Task::Compare);
    assert_eq!((r.deletions, r.lost), (1, 0));
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
    assert!(styles.contains("Mi estilo") && styles.contains("Mi base") && styles.contains("w:basedOn w:val=\"Base\""), "{styles}");
    let rels = q.relationships("word/document.xml");
    assert!(rels.values().any(|r| r.kind == "numbering"));
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let i = x.find("r:embed=\"").unwrap() + 9;
    let target = &rels[&x[i..i + x[i..].find('"').unwrap()]].target;
    assert_eq!(q.part(target).unwrap(), b"\x89PNG no de verdad");
    // Twice the same picture is not brought twice, nor marked.
    let (_, r) = work(&b, &b, Task::Compare);
    assert_eq!(r, Report::default());
}
#[test]
fn earlier_changes_count_as_accepted() {
    let tracked = "<w:p><w:r><w:t>uno </w:t></w:r><w:ins w:id=\"1\" w:author=\"Luis\"><w:r><w:t>dos</w:t></w:r></w:ins><w:del w:id=\"2\" w:author=\"Luis\"><w:r><w:delText>tres</w:delText></w:r></w:del></w:p>";
    let (mut e, r) = work(&file(tracked, &[]), &file(&p("uno"), &[]), Task::Compare);
    assert!(r.accepted);
    assert_eq!(resolved(&mut e, true), "uno dos¶\n");
    assert_eq!(resolved(&mut e, false), "uno¶\n");
    assert!(!xml(&mut e).contains("Luis"));
    let (_, r) = work(&file(&p("uno dos"), &[]), &file(tracked, &[]), Task::Compare);
    assert!(r.accepted && r.insertions == 0 && r.deletions == 0);
}
#[test]
fn an_edited_document_refuses_the_result() {
    let a = file(&p("uno"), &[]);
    let mut e = open(&a);
    let s = e.snapshot();
    let c = run(s, Package::from_bytes(file(&p("dos"), &[])).unwrap(), Task::Compare).unwrap();
    let sel = (e.start(), e.start());
    e.write(sel, "z", &[]).unwrap();
    assert!(e.apply_patch(sel, c).is_err());
}
#[test]
fn headers() {
    let with = |h: Option<&str>| {
        let mut q = Package::from_bytes(file(&p("texto"), &[])).unwrap();
        if let Some(h) = h {
            let id = ooxml::parts::add_part(&mut q, "word/document.xml", "word/header1.xml", format!("<w:hdr {NS}>{}</w:hdr>", p(h)).into_bytes(), "header", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
            let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
            q.set("word/document.xml", x.replace("<w:sectPr>", &format!("<w:sectPr><w:headerReference w:type=\"default\" r:id=\"{id}\"/>")).into_bytes());
        }
        q.write().unwrap()
    };
    let (_, r) = check(&with(Some("Informe final")), &with(Some("Informe borrador")));
    assert!(!r.stories && r.insertions == 1);
    let (_, r) = work(&with(Some("Informe")), &with(None), Task::Compare);
    assert!(r.stories);
}

// ---------- Generated documents ----------

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n.max(1)
    }
}
#[derive(Clone)]
enum Piece {
    Word(String),
    Raw(&'static str),
    Note(String),
}
#[derive(Clone)]
enum Part {
    P(Vec<Piece>),
    T(Vec<Vec<Vec<Part>>>),
}
const WORDS: &[&str] = &["casa", "perro", "de", "la", "que", "y", "ñandú", "año", "sol", "mar", "3,5", "él", "日本", "fin.", "(ver)", "a", "&amp;"];
fn any_piece(d: &mut Dice) -> Piece {
    match d.roll(24) {
        0 => Piece::Raw("<w:r><w:tab/></w:r>"),
        1 => Piece::Raw("<w:r><w:br/><w:t>x</w:t></w:r>"),
        2 => Piece::Raw("<w:hyperlink w:anchor=\"m\"><w:r><w:t>enlace</w:t></w:r></w:hyperlink>"),
        3 => Piece::Raw("<w:bookmarkStart w:id=\"7\" w:name=\"m\"/><w:bookmarkEnd w:id=\"7\"/>"),
        4 => Piece::Raw("<w:r><w:noBreakHyphen/></w:r>"),
        5 => Piece::Note(WORDS[d.roll(WORDS.len())].into()),
        6 => Piece::Raw("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>REF x</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>campo</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>"),
        7 => Piece::Raw("<w:sdt><w:sdtContent><w:r><w:t>control</w:t></w:r></w:sdtContent></w:sdt>"),
        _ => Piece::Word(WORDS[d.roll(WORDS.len())].into()),
    }
}
fn any_part(d: &mut Dice, depth: usize) -> Part {
    if d.roll(6) == 0 && depth < 2 {
        let (r, c) = (1 + d.roll(4), 1 + d.roll(3));
        return Part::T((0..r).map(|_| (0..c).map(|_| any_parts(d, 2, depth + 1)).collect()).collect());
    }
    let n = d.roll(12);
    Part::P((0..n).map(|_| any_piece(d)).collect())
}
/// Some blocks that end in a paragraph.
fn any_parts(d: &mut Dice, n: usize, depth: usize) -> Vec<Part> {
    let mut v: Vec<Part> = (0..d.roll(n)).map(|_| any_part(d, depth)).collect();
    v.push(Part::P((0..d.roll(6)).map(|_| any_piece(d)).collect()));
    v
}
fn mutate(d: &mut Dice, v: &mut Vec<Part>, depth: usize) {
    for _ in 0..1 + d.roll(4) {
        let k = d.roll(v.len());
        match d.roll(5) {
            0 => v.insert(k, any_part(d, depth)),
            1 if k + 1 < v.len() => {
                v.remove(k);
            }
            2 if k + 1 < v.len() => {
                let x = v.remove(k);
                let j = d.roll(v.len());
                v.insert(j, x);
            }
            _ => match &mut v[k] {
                Part::P(w) => {
                    for _ in 0..1 + d.roll(3) {
                        let i = d.roll(w.len() + 1);
                        match d.roll(3) {
                            0 if i < w.len() => {
                                w.remove(i);
                            }
                            1 if i < w.len() => w[i] = any_piece(d),
                            _ => w.insert(i, any_piece(d)),
                        }
                    }
                }
                Part::T(t) => {
                    let r = d.roll(t.len());
                    match d.roll(4) {
                        0 => t.insert(r, (0..t[r].len()).map(|_| any_parts(d, 2, depth + 1)).collect()),
                        1 if t.len() > 1 => {
                            t.remove(r);
                        }
                        2 => t.iter_mut().for_each(|r| r.push(any_parts(d, 1, depth + 1))),
                        _ => {
                            let c = d.roll(t[r].len());
                            mutate(d, &mut t[r][c], depth + 1);
                        }
                    }
                }
            },
        }
    }
}
fn write(d: &mut Dice, v: &[Part], notes: &mut Vec<String>) -> String {
    let mut o = String::new();
    for x in v {
        match x {
            Part::P(w) => {
                o += "<w:p>";
                if d.roll(4) == 0 {
                    o += "<w:pPr><w:jc w:val=\"center\"/></w:pPr>";
                }
                for (i, w) in w.iter().enumerate() {
                    match w {
                        Piece::Word(w) => {
                            let space = if i > 0 { " " } else { "" };
                            let f = ["", "<w:rPr><w:b/></w:rPr>", "<w:rPr><w:i/></w:rPr>"][d.roll(3)];
                            // Cut anywhere, as programs do.
                            match w.char_indices().nth(1).filter(|_| !w.starts_with('&') && d.roll(3) == 0) {
                                Some((k, _)) => o += &format!("<w:r>{f}<w:t xml:space=\"preserve\">{space}{}</w:t></w:r><w:r><w:t>{}</w:t></w:r>", &w[..k], &w[k..]),
                                None => o += &format!("<w:r>{f}<w:t xml:space=\"preserve\">{space}{w}</w:t></w:r>"),
                            }
                        }
                        Piece::Raw(s) => o += s,
                        Piece::Note(s) => {
                            notes.push(p(s));
                            o += &format!("<w:r><w:footnoteReference w:id=\"{}\"/></w:r>", notes.len());
                        }
                    }
                }
                o += "</w:p>";
            }
            Part::T(t) => {
                o += "<w:tbl><w:tblPr/><w:tblGrid/>";
                for r in t {
                    o += "<w:tr>";
                    for c in r {
                        o += &format!("<w:tc><w:tcPr/>{}</w:tc>", write(d, c, notes));
                    }
                    o += "</w:tr>";
                }
                o += "</w:tbl>";
            }
        }
    }
    o
}
fn save(d: &mut Dice, v: &[Part]) -> Vec<u8> {
    let mut notes = vec![];
    let body = write(d, v, &mut notes);
    file(&body, &notes)
}

#[test]
fn generated_documents() {
    for seed in 1..400u64 {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let base = any_parts(&mut d, 12, 0);
        let mut other = base.clone();
        if seed % 5 == 0 {
            other = any_parts(&mut d, 12, 0);
        } else {
            mutate(&mut d, &mut other, 0);
        }
        let (a, b) = (save(&mut d, &base), save(&mut d, &other));
        println!("seed {seed}");
        check(&a, &b);
        // Without a budget the result is coarser, but it still holds.
        if seed % 7 == 0 {
            check(&b, &a);
        }
    }
}
#[test]
fn broken_input_does_not_panic() {
    let good = file(&p("uno"), &[]);
    for body in [
        "<w:p><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
        "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r></w:p>",
        "<w:tbl/>",
        "<w:tbl><w:tr/></w:tbl><w:p/>",
        "<w:tbl><w:tr><w:tc/></w:tr></w:tbl>",
        "<w:sdt/><w:sdt><w:sdtContent/></w:sdt><w:p/>",
        "<w:p><w:r><w:footnoteReference w:id=\"99\"/><w:drawing r:id=\"nada\"/></w:r><w:hyperlink r:id=\"x\"/></w:p>",
        "<w:p><w:pPr><w:pStyle w:val=\"no\"/><w:numPr><w:numId w:val=\"8\"/></w:numPr></w:pPr></w:p><w:ins><w:p/></w:ins>",
        "<w:p><w:ins><w:del><w:ins/></w:del></w:ins><w:del/></w:p><w:del><w:p/></w:del>",
        "",
    ] {
        let odd = file(body, &[]);
        for task in [Task::Compare, Task::Combine] {
            for (a, b) in [(&good, &odd), (&odd, &good), (&odd, &odd)] {
                let Ok(mut e) = Editor::new(a.clone()) else { continue };
                let s = e.snapshot();
                if let Ok(c) = run(s, Package::from_bytes(b.clone()).unwrap(), task) {
                    let sel = (e.start(), e.start());
                    e.apply_patch(sel, c).unwrap();
                    e.bytes().unwrap();
                }
            }
        }
    }
    let mut e = open(&good);
    let s = e.snapshot();
    assert!(run(s, Package::new(&[]), Task::Compare).is_err());
}

// ---------- Combine ----------

fn ins(a: &str, s: &str) -> String {
    format!("<w:ins w:id=\"1\" w:author=\"{a}\" w:date=\"2026-01-01T00:00:00Z\"><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:ins>")
}
fn del(a: &str, s: &str) -> String {
    format!("<w:del w:id=\"2\" w:author=\"{a}\" w:date=\"2026-01-01T00:00:00Z\"><w:r><w:delText xml:space=\"preserve\">{s}</w:delText></w:r></w:del>")
}
fn run_of(s: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>")
}
fn par(s: &str) -> String {
    format!("<w:p>{s}</w:p>")
}

#[test]
fn combine_two_reviews() {
    let original = p("El perro corre por el campo");
    let mine = par(&format!("{}{}{}{}", run_of("El "), del("Ana", "perro"), ins("Ana", "gato"), run_of(" corre por el campo")));
    let hers = par(&format!("{}{}{}{}", run_of("El perro corre "), ins("Eva", "deprisa "), del("Eva", "por el "), run_of("campo")));
    let (mut e, r) = work(&file(&mine, &[]), &file(&hers, &[]), Task::Combine);
    assert_eq!((r.insertions, r.deletions, r.missed), (1, 1, 0));
    assert_eq!(resolved(&mut e, true), "El gato corre deprisa campo¶\n");
    assert_eq!(resolved(&mut e, false), "El perro corre por el campo¶\n");
    let x = xml(&mut e);
    assert!(x.contains("w:author=\"Eva\" w:date=\"2026-01-01T00:00:00Z\"") && x.contains("w:author=\"Ana\""), "{x}");
    // Again: they are already here.
    let b = e.bytes().unwrap();
    let (mut again, r) = work(&b, &file(&hers, &[]), Task::Combine);
    assert_eq!((r.insertions, r.deletions), (0, 0));
    assert_eq!(resolved(&mut again, true), "El gato corre deprisa campo¶\n");
    // Into the original.
    let (mut e, _) = work(&file(&original, &[]), &file(&hers, &[]), Task::Combine);
    assert_eq!(resolved(&mut e, true), "El perro corre deprisa campo¶\n");
    // Nothing recorded, nothing brought.
    let (e, r) = work(&file(&original, &[]), &file(&p("Otra cosa"), &[]), Task::Combine);
    assert!(!e.doc.has_changes && r == Report::default());
}
#[test]
fn combine_paragraphs_rows_and_strays() {
    let mark = |k: &str, s: &str| format!("<w:p><w:pPr><w:rPr><w:{k} w:id=\"5\" w:author=\"Eva\"/></w:rPr></w:pPr>{s}</w:p>");
    let doc = |v: &[String]| file(&v.concat(), &[]);
    let base = [p("uno"), p("dos"), p("tres")];
    // A new paragraph, one deleted, and one cut in two.
    let hers = doc(&[p("uno"), mark("ins", &ins("Eva", "nuevo")), mark("del", &del("Eva", "dos")), p("tres")]);
    let (mut e, r) = work(&doc(&base), &hers, Task::Combine);
    assert_eq!(r.missed, 0);
    assert_eq!(resolved(&mut e, true), "uno¶\nnuevo¶\ntres¶\n");
    assert_eq!(resolved(&mut e, false), "uno¶\ndos¶\ntres¶\n");
    let cut = doc(&[p("uno"), mark("ins", &run_of("d")), p("os"), p("tres")]);
    let (mut e, _) = work(&doc(&base), &cut, Task::Combine);
    assert_eq!(resolved(&mut e, true), "uno¶\nd¶\nos¶\ntres¶\n");
    assert_eq!(resolved(&mut e, false), "uno¶\ndos¶\ntres¶\n");
    // Text that differs and was not recorded stays as it is here.
    let hers = doc(&[p("uno"), par(&format!("{}{}", run_of("dos de otra forma"), ins("Eva", " y más"))), p("tres")]);
    let (mut e, _) = work(&doc(&[p("uno"), p("dos de esta forma"), p("tres")]), &hers, Task::Combine);
    assert_eq!(resolved(&mut e, true), "uno¶\ndos de esta forma y más¶\ntres¶\n");
    let (_, r) = work(&doc(&base), &doc(&[p("uno"), par(&format!("{}{}", run_of("nada que ver con lo de aquí"), del("Eva", " fuera"))), p("tres")]), Task::Combine);
    assert_eq!(r.missed, 1);
    // Rows.
    let row = |m: &str, s: &str| format!("<w:tr><w:trPr>{m}</w:trPr><w:tc><w:tcPr/>{}</w:tc></w:tr>", par(s));
    let t = |r: &[String]| format!("<w:tbl><w:tblPr/><w:tblGrid/>{}</w:tbl>{}", r.concat(), p("fin"));
    let (i, d) = ("<w:ins w:id=\"8\" w:author=\"Eva\"/>", "<w:del w:id=\"9\" w:author=\"Eva\"/>");
    let mine = file(&t(&[row("", &run_of("a")), row("", &run_of("b"))]), &[]);
    let hers = file(&t(&[row("", &run_of("a")), row(i, &ins("Eva", "n")), row(d, &del("Eva", "b"))]), &[]);
    let (mut e, r) = work(&mine, &hers, Task::Combine);
    assert_eq!((r.insertions, r.missed), (1, 0));
    assert_eq!(resolved(&mut e, true), "[table\n[row\n[cell\na¶\n[row\n[cell\nn¶\ntable]\nfin¶\n");
    assert_eq!(resolved(&mut e, false), "[table\n[row\n[cell\na¶\n[row\n[cell\nb¶\ntable]\nfin¶\n");
}
#[test]
fn generated_reviews() {
    // A review is a comparison: combining it into the old version gives the new one.
    for seed in 1..200u64 {
        let mut d = Dice(seed.wrapping_mul(0xD134_2543_DE82_EF95) | 1);
        let base = any_parts(&mut d, 10, 0);
        let mut other = base.clone();
        mutate(&mut d, &mut other, 0);
        let (old, new) = (save(&mut d, &base), save(&mut d, &other));
        println!("seed {seed}");
        let (mut review, _) = work(&new, &old, Task::Compare);
        let review = review.bytes().unwrap();
        let (mut e, r) = work(&old, &review, Task::Combine);
        assert_eq!(resolved(&mut e, false), shape(&open(&old).doc));
        if r.missed == 0 {
            assert_eq!(resolved(&mut e, true), shape(&open(&new).doc), "{}", xml(&mut e));
        }
    }
}

/// 500 pages, about 12 paragraphs each. In release: `cargo test --release -p document -- --ignored five_hundred --nocapture`.
#[test]
#[ignore]
fn five_hundred_pages() {
    let mut d = Dice(77);
    let words: Vec<String> = (0..4000).map(|i| format!("{}{}", WORDS[i % 13], i % 311)).collect();
    let line = |d: &mut Dice| -> String { (0..40).map(|_| words[d.roll(words.len())].replace("&amp;", "y")).collect::<Vec<_>>().join(" ") };
    let v: Vec<String> = (0..6000).map(|_| line(&mut d)).collect();
    let body = |v: &[String]| file(&v.iter().enumerate().map(|(i, s)| if i % 50 == 49 { table(&[&[s, "b"], &["c", "d"]]) } else { p(s) }).collect::<String>(), &[]);
    let a = body(&v);
    let mut few = v.clone();
    for _ in 0..300 {
        let k = d.roll(few.len());
        few[k] = few[k].replacen(' ', " cambio ", 1 + d.roll(4));
    }
    let every: Vec<String> = v.iter().map(|s| s.replacen(' ', " otro ", 3)).collect();
    let mut moved = v.clone();
    moved.rotate_left(2500);
    let none: Vec<String> = (0..6000).map(|_| line(&mut d)).collect();
    let same = vec!["de la que y de la que".to_string(); 6000];
    let same2 = vec!["de la y que de la que".to_string(); 5500];
    let same = body(&same);
    for (name, a, b) in [("few", &a, body(&few)), ("every paragraph", &a, body(&every)), ("moved", &a, body(&moved)), ("nothing in common", &a, body(&none)), ("all alike", &same, body(&same2))] {
        let mut e = open(a);
        let t = std::time::Instant::now();
        let s = e.snapshot();
        let t1 = t.elapsed();
        let c = run(s, Package::from_bytes(b).unwrap(), Task::Compare).unwrap();
        let t2 = t.elapsed();
        let sel = (e.start(), e.start());
        let r = c.report.clone();
        e.apply_patch(sel, c).unwrap();
        let t3 = t.elapsed();
        e.resolve_all_changes(sel, true).unwrap();
        println!("{name}: snapshot {t1:?}, compare {:?}, apply {:?}, accept all {:?}, {r:?}", t2 - t1, t3 - t2, t.elapsed() - t3);
        assert!(t2 - t1 < std::time::Duration::from_secs(10));
    }
}

/// Writes the comparison of two files, to look at it with other programs:
/// `COMPARE_A=new.docx COMPARE_B=old.docx COMPARE_OUT=out.docx cargo test -p document -- --ignored write_comparison`.
#[test]
#[ignore]
fn write_comparison() {
    let v = |k: &str| std::env::var(k).unwrap();
    let (a, b) = (std::fs::read(v("COMPARE_A")).unwrap(), std::fs::read(v("COMPARE_B")).unwrap());
    let (mut e, r) = work(&a, &b, Task::Compare);
    println!("{r:?}");
    std::fs::write(v("COMPARE_OUT"), e.bytes().unwrap()).unwrap();
}
#[test]
fn relationships_are_read_as_the_package_reads_them() {
    let mut q = Package::from_bytes(file(&p("uno"), &[])).unwrap();
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://example.org/\" TargetMode=\"External\"/>\
        <Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://later.example/\" TargetMode=\"External\"/>\
        <x:Relationship xmlns:x=\"urn:x\" x:Id=\"rId8\" x:Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" x:Target=\"https://prefixed.example/\" x:TargetMode=\"External\"/>\
        </Relationships>";
    q.set("word/_rels/document.xml.rels", rels.as_bytes().to_vec());
    let r = super::side::rels_of(&mut q, "word/document.xml");
    assert_eq!(r.get("rId9").map(|r| r.target.as_str()), Some("https://example.org/"));
    assert!(!r.contains_key("rId8"));
    assert_eq!(q.relationships("word/document.xml").get("rId9").map(|r| r.target.as_str()), Some("https://example.org/"));
}
