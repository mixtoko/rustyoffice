//! What everybody does every day on a text, key by key, and what is left. What is expected is
//! what other word processors leave.
use super::tests::Bench;
use super::*;
use crate::clip;
use document::{Block, RunContent};

const STYLES: &str = "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"H1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/></w:rPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"H2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:outlineLvl w:val=\"1\"/></w:pPr></w:style></w:styles>";
const NUMBERS: &str = "<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"%2)\"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId=\"1\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"none\"/><w:suff w:val=\"nothing\"/><w:lvlText w:val=\"\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>";

/// A paragraph: `H1:text` with a style, `1:text` and `2:text` in a list, `=text` centred.
fn p(s: &str) -> String {
    let (format, t) = match s.split_at_checked(2) {
        Some(("H1", t)) => ("<w:pStyle w:val=\"H1\"/>", &t[1..]),
        Some(("H2", t)) => ("<w:pStyle w:val=\"H2\"/>", &t[1..]),
        Some(("1:", t)) => ("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>", t),
        Some(("2:", t)) => ("<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr>", t),
        _ if s.starts_with('=') => ("<w:jc w:val=\"center\"/>", &s[1..]),
        _ => ("", s),
    };
    format!("<w:p><w:pPr>{format}</w:pPr><w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>")
}
/// Paragraphs, and what begins with `<` as it is.
fn body(v: &[&str]) -> String {
    v.iter().map(|s| if s.starts_with('<') { s.to_string() } else { p(s) }).collect()
}
fn table(cells: [&str; 4]) -> String {
    let c = |s: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p(s));
    format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>", c(cells[0]), c(cells[1]), c(cells[2]), c(cells[3]))
}
fn package(body: &str) -> Vec<u8> {
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.set("word/styles.xml", STYLES.as_bytes().to_vec());
    let part = "word/document.xml";
    ooxml::parts::add_part(&mut q, part, "word/numbering.xml", NUMBERS.as_bytes().to_vec(), "numbering", "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml").unwrap();
    let comment = "<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:comment w:id=\"0\" w:author=\"A\"><w:p><w:r><w:t>nota</w:t></w:r></w:p></w:comment></w:comments>";
    ooxml::parts::add_part(&mut q, part, "word/comments.xml", comment.as_bytes().to_vec(), "comments", "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml").unwrap();
    q.write().unwrap()
}
fn seen(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                let mut s = match p.prop.style.as_str() {
                    "H1" | "H2" => format!("{}:", p.prop.style),
                    _ => String::new(),
                };
                s += &p.mark.as_ref().map(|m| format!("{} ", m.text.trim())).unwrap_or_default();
                if p.prop.align == document::Align::Center {
                    s.push('=');
                }
                for c in &p.chunks {
                    let t = match &c.content {
                        RunContent::Text(t) => t.as_str(),
                        RunContent::Tab => "\t",
                        RunContent::LineBreak => "\n",
                        RunContent::Note(_) => "[note]",
                        RunContent::PageNum => "[page]",
                        RunContent::Field(f) if matches!(f.kind, document::fields::LiveField::PageAt { .. }) => "[page]",
                        _ => "[?]",
                    };
                    s += &if c.prop.bold { format!("*{t}*") } else { t.to_string() };
                }
                out.push(s.replace("**", ""));
            }
            Block::Table(t) => {
                out.push("[".into());
                t.rows.iter().flat_map(|r| &r.cells).for_each(|c| seen(&c.blocks, out));
                out.push("]".into());
            }
        }
    }
}
/// Opens the document, does the steps and says its paragraphs. A step is `@word`, which looks for
/// it, `:text`, or a key with `^`, `+` and `!` before; `3*Down` is three times.
fn after(b: &str, steps: &str) -> Vec<String> {
    let d = done(b, steps);
    let Some(View::Word(v)) = d.app.view() else { panic!() };
    let mut o = vec![];
    v.document().unwrap().sections.iter().for_each(|s| seen(&s.blocks, &mut o));
    o
}
fn done(b: &str, steps: &str) -> Bench {
    let mut d = Bench::new();
    d.open("a.docx", &package(b));
    keys(d, steps)
}
fn keys(mut d: Bench, steps: &str) -> Bench {
    crate::lang::set_global(crate::lang::Lang::En);
    let mut c = clip::Memory::default();
    for s in steps.split(' ') {
        let (n, s) = s.split_once('*').and_then(|(n, s)| Some((n.parse().ok()?, s))).unwrap_or((1, s));
        for _ in 0..n {
            let mut press = |k: Key, m: Mods, t: Option<&str>| {
                match d.app.key(k, m, t) {
                    Some(WindowCommand::Copy(t)) => c = clip::Memory(Some(clip::Offer::new(t, d.app.take_extra()))),
                    Some(WindowCommand::Paste) => d.app.paste_from(&mut c),
                    _ => {}
                }
                d.paint();
            };
            let (ctrl, none) = (Mods { ctrl: true, ..Mods::default() }, Mods::default());
            let write = |t: &str, press: &mut dyn FnMut(Key, Mods, Option<&str>)| t.chars().for_each(|c| press(Key::Char(c), none, Some(&c.to_string())));
            if let Some(w) = s.strip_prefix('@') {
                press(Key::Char('f'), ctrl, None);
                write(w, &mut press);
                press(Key::F3, none, None);
                press(Key::F3, Mods { shift: true, ..none }, None);
                press(Key::Esc, none, None);
                continue;
            }
            if let Some(t) = s.strip_prefix(':') {
                write(t, &mut press);
                continue;
            }
            let k = s.trim_start_matches(['^', '+', '!']);
            let m = Mods { ctrl: s.starts_with('^'), shift: s[..s.len() - k.len()].contains('+'), alt: s[..s.len() - k.len()].contains('!') };
            let k = match k {
                "Enter" => Key::Enter,
                "Tab" => Key::Tab,
                "Backspace" => Key::Backspace,
                "Delete" => Key::Delete,
                "Left" => Key::Left,
                "Right" => Key::Right,
                "Up" => Key::Up,
                "Down" => Key::Down,
                "Home" => Key::Home,
                "End" => Key::End,
                "F12" => Key::F12,
                k => Key::Char(k.chars().next().unwrap()),
            };
            press(k, m, None);
        }
    }
    d
}
#[track_caller]
fn check(b: &[&str], steps: &str, now: &[&str]) {
    assert_eq!(after(&body(b), steps), now, "{steps}");
}

#[test]
fn what_was_found_stays_chosen_in_a_document_just_opened() {
    check(&["uno", "dos tres", "cuatro"], "@tres :x", &["uno", "dos x", "cuatro"]);
    check(&["uno", "dos tres", "cuatro"], "@tres Right :x", &["uno", "dos tresx", "cuatro"]);
    check(&["uno", "dos tres", "cuatro"], "@tres Delete", &["uno", "dos ", "cuatro"]);
}
#[test]
fn bold_over_a_mixture_is_bold() {
    check(&["H1:uno", "dos", "tres"], "2*+Down ^b", &["H1:*uno*", "*dos*", "tres"]);
    check(&["uno", "dos"], "+Right ^b ^a ^b", &["*uno*", "*dos*"]);
    check(&["uno", "dos"], "+Right ^b ^a ^b ^b", &["uno", "dos"]);
}
#[test]
fn a_line_pasted_with_its_end_leaves_what_follows_as_it_was() {
    // The line that comes after what was copied gives nothing.
    check(&["uno", "=dos", "tres"], "+Down ^c ^End ^v", &["uno", "=dos", "tresuno", ""]);
    check(&["uno", "=dos", "H1:tres"], "+Down ^c Down ^v", &["uno", "=dos", "uno", "H1:*tres*"]);
    // Whole or in part, the last one is now of the one it falls in, unless that was empty.
    check(&["1:uno", "1:dos", "tres"], "+Down +End ^c ^End ^v", &["1. uno", "2. dos", "tresuno", "dos"]);
    check(&["1:uno", "1:dos", "tres"], "+Down +End ^c ^End Enter ^v", &["1. uno", "2. dos", "tres", "3. uno", "4. dos"]);
    check(&["H1:uno", "tres"], "+End ^c ^End Enter ^v", &["H1:*uno*", "tres", "H1:*uno*"]);
    check(&["H1:uno", "tres"], "+Right ^c ^End Enter ^v", &["H1:*uno*", "tres", "u"]);
}
#[test]
fn tab_before_a_heading_of_libreoffice_is_a_tab() {
    let h = "<w:p><w:pPr><w:pStyle w:val=\"H1\"/><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>";
    let v = after(&body(&[h, "dos"]), "Tab");
    assert!(v[0].contains('\t') && v[0].starts_with("H1:"), "{v:?}");
    check(&["1:uno", "1:dos"], "Down Tab", &["1. uno", "a) dos"]);
}

/// « [page]» as LibreOffice writes it, between other words.
const FIELD: &str = "<w:p><w:r><w:t xml:space=\"preserve\">uno dos </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"></w:fldChar></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE \\* ARABIC </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:r><w:t>tres</w:t></w:r></w:p>";
#[test]
fn a_page_number_goes_with_its_text() {
    check(&[FIELD, "cuatro"], "+End Delete", &["", "cuatro"]);
    check(&[FIELD, "cuatro"], "+End :x", &["x", "cuatro"]);
    check(&[FIELD, "cuatro"], "3*+Right ^c ^End ^v", &["uno dos [page]tres", "cuatrouno"]);
    check(&[FIELD, "cuatro"], "+End ^c ^End ^v", &["uno dos [page]tres", "cuatrouno dos [page]tres"]);
}

#[test]
fn selecting_past_the_first_line_or_the_last_takes_the_rest_of_it() {
    check(&["uno dos"], "@dos +Up :x", &["xdos"]);
    check(&["uno dos"], "3*Right +Down :x", &["unox"]);
}
#[test]
fn backspace_takes_the_number_then_the_indent_then_the_paragraph() {
    let i = |s: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let (a, b) = (i("uno"), i("dos"));
    let b = [&*a, &*b, "tres"];
    let left = |steps: &str| {
        let d = done(&body(&b), steps);
        let Some(View::Word(v)) = d.app.view() else { panic!() };
        let mut o = vec![];
        document::all_paragraphs(v.document().unwrap(), &mut |p| o.push((p.logical(), p.prop.num.is_some(), p.prop.left + p.prop.first_line)));
        o.truncate(2);
        o
    };
    let p = |s: &str, n, left| (s.to_string(), n, left);
    assert_eq!(left("Down Home Backspace"), [p("uno", true, 18.), p("dos", false, 36.)]);
    assert_eq!(left("Down Home 2*Backspace"), [p("uno", true, 18.), p("dos", false, 0.)]);
    assert_eq!(left("Down Home 3*Backspace"), [p("unodos", true, 18.), p("tres", false, 0.)]);
    assert_eq!(left("Down Home Backspace ^z"), [p("uno", true, 18.), p("dos", true, 18.)]);
}

#[test]
fn tab_over_several_items_changes_their_level() {
    check(&["1:uno", "1:dos", "1:tres"], "Down +Down +End Tab", &["1. uno", "a) dos", "b) tres"]);
    check(&["1:uno", "1:dos", "tres"], "+End Tab", &["1. \t", "2. dos", "tres"]);
    check(&["uno", "1:dos", "tres"], "Down +Down Tab", &["uno", "\ttres"]);
}
#[test]
fn a_selection_that_goes_into_a_table_takes_it_whole() {
    let t = table(["a1", "b1", "a2", "b2"]);
    let b = ["uno", &*t, "dos", "tres"];
    let all = ["[", "a1", "b1", "a2", "b2", "]"];
    let now = |before: &[&'static str], after: &[&'static str]| [before, &all, after].concat();
    check(&b, "Right +Down Delete", &["u", "dos", "tres"]);
    check(&b, "Right +Down :x", &["ux", "dos", "tres"]);
    check(&b, "End +Right Delete", &["uno", "dos", "tres"]);
    // The next key goes past it, and going back leaves it.
    check(&b, "Right 2*+Down Delete", &["uos", "tres"]);
    check(&b, "Right +Down +Up Delete", &["uo", "[", "a1", "b1", "a2", "b2", "]", "dos", "tres"]);
    check(&b, "@dos Left 2*+Up Delete", &["dos", "tres"]);
    check(&b, "+Down ^b", &["*uno*", "[", "*a1*", "*b1*", "*a2*", "*b2*", "]", "dos", "tres"]);
    // From inside it, the same.
    check(&b, "@a2 Right +Down +End Delete", &["uno", "", "tres"]);
    // And it is copied and pasted with the text.
    check(&b, "+Down ^x ^End ^v", &["", "dos", "tresuno", "[", "a1", "b1", "a2", "b2", "]", ""]);
    check(&b, "Right +Down ^x ^v", &now(&["uno"], &["", "dos", "tres"]));
    check(&b, "Right +Down Delete ^z", &now(&["uno"], &["dos", "tres"]));
}
#[test]
fn the_button_of_the_list_puts_it_on_all_that_is_chosen() {
    check(&["1:uno", "dos"], "+Down +End F12", &["1. uno", "2. dos"]);
    check(&["1:uno", "1:dos"], "+Down +End F12", &["uno", "dos"]);
}
#[test]
fn a_note_is_a_word_for_the_keys() {
    let n = "<w:p><w:r><w:t>uno</w:t></w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:r><w:t>dos</w:t></w:r></w:p>";
    check(&[n], "^+Right :x", &["x[page]dos"]);
    check(&[n], "^End ^Backspace :x", &["uno [page]x"]);
}

/// A paragraph with a box that floats beside it, at its start, and what the box says.
fn boxed(t: &str, inside: &str) -> String {
    let w = "xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"";
    format!("<w:p><w:r><w:drawing><wp:anchor {w} distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"2\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\"><wp:posOffset>3000000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx=\"1500000\" cy=\"900000\"/><wp:wrapSquare wrapText=\"bothSides\"/><wp:docPr id=\"5\" name=\"B\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1500000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t>{t}</w:t></w:r></w:p>", inside.split(' ').map(p).collect::<String>())
}
#[test]
fn what_floats_is_not_in_the_way_of_the_keys() {
    let b = boxed("dos", "caja");
    let b = ["uno", &*b, "tres"];
    check(&b, "End Delete :x", &["unox[?]dos", "tres"]);
    check(&b, "Down Home Backspace :x", &["unox[?]dos", "tres"]);
    check(&b, "End +Down +Home Delete :x", &["unox[?]dos", "tres"]);
    check(&b, "Down Home Delete", &["uno", "[?]os", "tres"]);
    check(&b, "Down Home Enter", &["uno", "", "[?]dos", "tres"]);
    // One press for each letter, without going into the box.
    check(&b, "5*Right :x", &["uno", "[?]dxos", "tres"]);
    check(&b, "8*Right :x", &["uno", "[?]dos", "xtres"]);
}
#[test]
fn the_keys_stay_in_the_text_of_a_box() {
    let left = |steps: &str| {
        let d = done(&body(&["uno", &boxed("dos", "aa bb"), "tres"]), steps);
        let Some(View::Word(v)) = d.app.view() else { panic!() };
        let mut o = vec![];
        document::all_paragraphs(v.document().unwrap(), &mut |p| o.push(p.text()));
        o
    };
    assert_eq!(left("@bb ^End :x"), ["uno", "dos", "aa", "bbx", "tres"]);
    assert_eq!(left("@bb ^Home :x"), ["uno", "dos", "xaa", "bb", "tres"]);
    assert_eq!(left("@bb 2*^Home :x"), ["xuno", "dos", "aa", "bb", "tres"]);
    assert_eq!(left("@bb End 2*Right :x"), ["uno", "dos", "aa", "bbx", "tres"]);
    assert_eq!(left("@aa Home Left :x"), ["uno", "dos", "xaa", "bb", "tres"]);
    assert_eq!(left("@aa Home Backspace"), ["uno", "dos", "aa", "bb", "tres"]);
    assert_eq!(left("@bb 3*Down :x"), ["uno", "dos", "aa", "bbx", "tres"]);
    assert_eq!(left("@aa ^+End Delete"), ["uno", "dos", "", "tres"]);
}
#[test]
fn down_goes_from_a_column_to_the_next_one() {
    let (a, b) = ("<w:p><w:pPr><w:sectPr><w:type w:val=\"continuous\"/></w:sectPr></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>", "<w:p><w:pPr><w:sectPr><w:type w:val=\"continuous\"/><w:cols w:num=\"2\" w:space=\"400\"/></w:sectPr></w:pPr><w:r><w:t>d</w:t></w:r></w:p>");
    let v = [a, "a", "b", "c", b];
    let last = "<w:p><w:pPr><w:sectPr><w:type w:val=\"continuous\"/></w:sectPr></w:pPr><w:r><w:t>tres</w:t></w:r></w:p>";
    let v = [&v[..], &[last]].concat();
    check(&v, "3*Down :x", &["uno", "a", "b", "xc", "d", "tres"]);
    check(&v, "3*Down Up :x", &["uno", "a", "xb", "c", "d", "tres"]);
    check(&v, "4*Down :x", &["uno", "a", "b", "c", "xd", "tres"]);
    check(&v, "5*Down :x", &["uno", "a", "b", "c", "d", "tresx"]);
    // One line in each.
    let v = [a, "b", b, last];
    check(&v, "2*Down :x", &["uno", "b", "xd", "tres"]);
    check(&v, "3*Down 2*Up :x", &["uno", "xb", "d", "tres"]);
}
#[test]
fn a_change_of_format_is_tracked() {
    let kinds = |steps: &str| {
        let mut d = Bench::new();
        d.open("a.docx", &package(&body(&["uno dos", "tres"])));
        d.app.edit_word(|e, s| {
            e.doc.track_changes = true;
            Ok(s)
        });
        let mut d = keys(d, steps);
        let mut b = vec![];
        d.app.edit_word(|e, s| {
            b = e.bytes()?;
            Ok(s)
        });
        let t = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
        (t.matches("<w:rPrChange").count(), t.matches("<w:pPrChange").count())
    };
    assert_eq!(kinds("@uno ^b"), (1, 0));
    assert_eq!(kinds("@uno ^b ^i"), (1, 0));
    assert_eq!(kinds("^e"), (0, 1));
    // What was just written has no other format to go back to.
    assert_eq!(kinds(":x +Left ^b"), (0, 0));
}

/// The text of the paragraphs with what is `+inserted+` and what is `-deleted-`, tracking on.
fn tracked(b: &[&str], steps: &str) -> Vec<String> {
    let mut d = Bench::new();
    d.open("a.docx", &package(&body(b)));
    d.app.edit_word(|e, s| {
        e.doc.track_changes = true;
        Ok(s)
    });
    let d = keys(d, steps);
    let Some(View::Word(v)) = d.app.view() else { panic!() };
    let mut o = vec![];
    document::all_paragraphs(v.document().unwrap(), &mut |p| {
        let mut s = String::new();
        for c in &p.chunks {
            let RunContent::Text(t) = &c.content else { continue };
            let m = c.prop.change.as_ref().map_or("", |c| if c.kind == document::RevisionKind::Deleted { "-" } else { "+" });
            s += &format!("{m}{t}{m}");
        }
        o.push(s.replace("++", "").replace("--", ""));
    });
    o
}
#[test]
fn with_the_changes_tracked_the_cursor_passes_what_is_struck_out() {
    assert_eq!(tracked(&["uno dos tres"], "@dos Delete :x"), ["uno -dos-+x+ tres"]);
    assert_eq!(tracked(&["uno dos tres"], "@dos Backspace :x"), ["uno +x+-dos- tres"]);
    assert_eq!(tracked(&["uno dos tres"], "@dos :xy"), ["uno -dos-+xy+ tres"]);
    assert_eq!(tracked(&["uno", "dos", "tres"], "Right 2*+Down :x"), ["u-no-", "-dos-", "-tr-+x+es"]);
}
#[test]
fn what_is_pasted_with_the_changes_tracked_is_marked() {
    assert_eq!(tracked(&["uno", "dos"], "+End ^c ^End ^v"), ["uno", "dos+uno+"]);
    assert_eq!(tracked(&["uno", "dos"], "+Down +End ^c ^End ^v"), ["uno", "dos+uno+", "+dos+"]);
}

/// On «dos», a bookmark and a comment.
const MARKED: &str = "<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r><w:bookmarkStart w:id=\"7\" w:name=\"sitio\"/><w:commentRangeStart w:id=\"0\"/><w:r><w:t>dos</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:bookmarkEnd w:id=\"7\"/><w:r><w:t xml:space=\"preserve\"> tres</w:t></w:r></w:p>";
#[test]
fn a_bookmark_and_a_comment_go_with_their_text() {
    let left = |steps: &str| {
        let mut d = done(&body(&[MARKED, "cuatro"]), steps);
        let mut b = vec![];
        d.app.edit_word(|e, s| {
            b = e.bytes()?;
            Ok(s)
        });
        let text = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
        (text.matches("bookmarkStart").count(), text.matches("bookmarkEnd").count(), text.matches("commentReference").count())
    };
    assert_eq!(left("@dos Delete"), (0, 0, 0));
    assert_eq!(left("@dos :x"), (0, 0, 0));
    assert_eq!(left("+Down Delete"), (0, 0, 0));
    // Not with only a part of it, and undoing brings them back.
    assert_eq!(left("@do Delete"), (1, 1, 1));
    assert_eq!(left("@dos Delete ^z"), (1, 1, 1));
    // What is cut takes them along. A name can only be once, but a comment is copied with its text.
    assert_eq!(left("@dos ^x ^End ^v"), (1, 1, 1));
    assert_eq!(left("@dos ^c ^End ^v"), (1, 1, 2));
    assert_eq!(left("@do ^c ^End ^v"), (1, 1, 1));
    assert_eq!(left("+Down ^x ^End ^v ^v"), (1, 1, 2));
}
