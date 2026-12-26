use super::tracked_wide_tests::{cell, open, p, pp, r, rr, table};
use super::*;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
fn doc(styles: &str, colors: Option<[u32; 12]>, body: &str) -> Editor {
    let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let part = q.primary().unwrap();
    q.set(&part, format!("<w:document xmlns:w=\"{W}\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let rels = q.relationships(&part);
    let s = rels.values().find(|r| r.kind == "styles").unwrap().target.clone();
    q.set(&s, format!("<w:styles xmlns:w=\"{W}\">{styles}</w:styles>").into_bytes());
    if let Some(c) = colors {
        let t = ooxml::theme::xml("x", &c, "Georgia", "Verdana").into_bytes();
        match rels.values().find(|r| r.kind == "theme") {
            Some(r) => q.set(&r.target.clone(), t),
            None => drop(ooxml::parts::add_part(&mut q, &part, "word/theme/theme1.xml", t, "theme", "application/vnd.openxmlformats-officedocument.theme+xml").unwrap()),
        }
    }
    open(&q.write().unwrap())
}
const RED: [u32; 12] = [0x111111, 0xFFFFFF, 0x330000, 0xFFEEEE, 0xCC0000, 0xDD5500, 0xAA7700, 0x990033, 0x552200, 0x776600, 0x0000AA, 0x550055];
const THERE: &str = r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/><w:sz w:val="26"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="80" w:line="300" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="H1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="400"/><w:ind w:left="300" w:hanging="100"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:rFonts w:asciiTheme="majorHAnsi" w:hAnsiTheme="majorHAnsi"/><w:i/><w:color w:val="000000" w:themeColor="accent1" w:themeShade="80"/><w:sz w:val="40"/></w:rPr></w:style>
<w:style w:type="paragraph" w:customStyle="1" w:styleId="Own"><w:name w:val="Own"/><w:basedOn w:val="H1"/><w:pPr><w:jc w:val="right"/><w:shd w:val="clear" w:color="auto" w:fill="000000" w:themeFill="accent2" w:themeFillTint="33"/></w:pPr></w:style>
<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:u w:val="single"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="Mine"><w:name w:val="Mine"/><w:basedOn w:val="Strong"/><w:rPr><w:color w:val="000000" w:themeColor="text2"/></w:rPr></w:style>
<w:style w:type="table" w:default="1" w:styleId="TN"><w:name w:val="Normal Table"/></w:style>
<w:style w:type="table" w:styleId="Grid"><w:name w:val="Table Grid"/><w:rPr><w:color w:val="000000" w:themeColor="accent3"/></w:rPr><w:tblPr><w:tblBorders><w:top w:val="double" w:sz="8" w:space="0" w:color="auto" w:themeColor="accent1"/></w:tblBorders></w:tblPr></w:style>"#;
const HERE: &str = r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:b/><w:sz w:val="20"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:ind w:firstLine="500"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="Heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:pageBreakBefore/><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="1" w:color="00FF00"/></w:pBdr><w:tabs><w:tab w:val="left" w:pos="900"/></w:tabs><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:caps/><w:color w:val="00FF00"/><w:sz w:val="60"/></w:rPr></w:style>
<w:style w:type="character" w:styleId="S2"><w:name w:val="Strong"/><w:rPr><w:strike/></w:rPr></w:style>
<w:style w:type="table" w:default="1" w:styleId="TN"><w:name w:val="Normal Table"/></w:style>
<w:style w:type="table" w:styleId="Grid"><w:name w:val="Table Grid"/><w:rPr><w:color w:val="00FF00"/></w:rPr></w:style>"#;

fn body() -> String {
    [
        p(&[r("plain "), rr("<w:rStyle w:val=\"Strong\"/>", "strong "), rr("<w:b/><w:color w:val=\"000000\" w:themeColor=\"accent1\"/>", "accent")].concat()),
        pp("<w:pStyle w:val=\"H1\"/>", &r("heading")),
        pp("<w:pStyle w:val=\"H1\"/><w:ind w:firstLine=\"50\"/>", &rr("<w:i w:val=\"0\"/>", "straight")),
        pp("<w:pStyle w:val=\"Own\"/>", &[r("own "), rr("<w:rStyle w:val=\"Mine\"/>", "mine")].concat()),
        table(1, &[cell("", &p(&r("cell")))]).replace("<w:tblPr/>", "<w:tblPr><w:tblStyle w:val=\"Grid\"/></w:tblPr>"),
        p(&r("last")),
    ]
    .concat()
}
/// How each letter and its paragraph are seen.
fn seen(d: &crate::Document) -> Vec<String> {
    fn blocks(v: &[Block], o: &mut Vec<String>) {
        for b in v {
            match b {
                Block::Paragraph(p) => {
                    let mut q = p.prop.clone();
                    q.style = String::new();
                    // An element that is not there and one that says nothing are the same.
                    o.extend(p.chunks.iter().filter_map(|c| if let crate::RunContent::Text(t) = &c.content { Some(format!("{t:?} {:?} {q:?}", c.prop)) } else { None }));
                }
                Block::Table(t) => t.rows.iter().for_each(|r| r.cells.iter().for_each(|c| blocks(&c.blocks, o))),
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
    }
    let mut o = vec![];
    d.sections.iter().for_each(|s| blocks(&s.blocks, &mut o));
    o
}
fn brought(from: &mut Editor, to: &mut Editor, at: Selection, keep: bool) {
    let c = Arc::new(from.copy((from.start(), from.final_())).unwrap());
    let q = from.carry(&c, &[]).unwrap().parts.unwrap().whole().unwrap();
    to.paste_carried(at, q, false, keep).unwrap();
}

#[test]
fn it_is_seen_as_it_was() {
    let mut a = doc(THERE, Some(RED), &body());
    let was = seen(&a.doc);
    assert!(was.len() == 9 && was[2].contains(&format!("Some({})", 0xCC0000)), "{was:#?}");
    let mut b = doc(HERE, None, &(p(&r("here")) + &p("")));
    let mine = seen(&b.doc);
    let end = b.final_();
    let steps = b.bytes().unwrap();
    brought(&mut a, &mut b, (end, end), true);
    let now = seen(&b.doc);
    assert_eq!(now[0], mine[0]);
    for (a, b) in was.iter().zip(&now[1..]) {
        assert_eq!(a, b);
    }
    // A heading is still one of this document.
    let x = b.bytes().unwrap();
    testdir::package::check("as it was", &x);
    assert_eq!(seen(&open(&x).doc), now);
    let s = b.list_styles();
    assert_eq!(s.iter().filter(|s| s.para.outline == Some(0) && s.id == "Heading1" && s.uses == 2).count(), 1);
    // The table brought its own style, and once only.
    let styles = |e: &mut Editor| String::from_utf8(Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/styles.xml").unwrap()).unwrap();
    assert_eq!(styles(&mut b).matches("Table Grid (2)").count(), 1);
    let end = b.final_();
    brought(&mut a, &mut b, (end, end), true);
    assert!(!styles(&mut b).contains("(3)") && styles(&mut b).matches("Table Grid (2)").count() == 1);
    b.undo(false).unwrap();
    // One step.
    b.undo(false).unwrap();
    assert!(b.bytes().unwrap() == steps);
}
#[test]
fn with_the_look_of_here_nothing_is_said() {
    let mut a = doc(THERE, Some(RED), &body());
    let mut b = doc(HERE, None, &p(""));
    let end = b.final_();
    brought(&mut a, &mut b, (end, end), false);
    let x = String::from_utf8(Package::from_bytes(b.bytes().unwrap()).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("w:themeColor=\"accent1\"") && !x.contains("w:sz ") && !x.contains("Verdana"), "{x}");
}
/// In the middle of a paragraph only the letters are what they were.
#[test]
fn some_words_in_a_line() {
    let mut a = doc(THERE, Some(RED), &pp("<w:pStyle w:val=\"H1\"/>", &r("heading")));
    let mut b = doc(HERE, None, &p(&r("abcd")));
    let start = a.start();
    let c = Arc::new(a.copy((TextPos { i: 1, ..start }, TextPos { i: 4, ..start })).unwrap());
    let q = a.carry(&c, &[]).unwrap().parts.unwrap().whole().unwrap();
    let at = TextPos { i: 2, ..b.start() };
    b.paste_carried((at, at), q, c.is_partial(), true).unwrap();
    let Block::Paragraph(p) = &b.doc.sections[0].blocks[0] else { panic!() };
    let v: Vec<_> = p.chunks.iter().filter_map(|c| if let crate::RunContent::Text(t) = &c.content { Some((t.as_str(), &*c.prop.font, c.prop.size, c.prop.bold, c.prop.italic, c.prop.caps)) } else { None }).collect();
    assert_eq!(v, [("ab", "Arial", 10., true, false, false), ("ead", "Georgia", 20., false, true, false), ("cd", "Arial", 10., true, false, false)]);
    assert_eq!(p.prop.outline, None);
}
/// The same styles and the same theme say nothing more.
#[test]
fn between_two_that_are_alike() {
    let mut a = doc(THERE, Some(RED), &body());
    let mut b = doc(THERE, Some(RED), &p(""));
    let end = b.final_();
    brought(&mut a, &mut b, (end, end), true);
    assert_eq!(seen(&b.doc)[..9], seen(&a.doc)[..]);
    let x = String::from_utf8(Package::from_bytes(b.bytes().unwrap()).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(!x.contains("w:sz ") && !x.contains("rFonts") && !x.contains("(2)"), "{x}");
}
#[test]
fn what_is_broken_does_not_hang() {
    // Styles based on each other, and names that are nothing.
    let odd = r#"<w:style w:type="paragraph" w:default="1" w:styleId="a"><w:name w:val="Normal"/><w:basedOn w:val="b"/><w:pPr><w:tabs><w:tab/></w:tabs><w:numPr/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="b"><w:basedOn w:val="a"/><w:rPr><w:color w:themeColor="nothing"/><w:rFonts w:asciiTheme=""/><w:sz/></w:rPr></w:style><w:style/><w:style w:type="table" w:styleId="t"><w:name/></w:style>"#;
    let mut a = doc(odd, None, &(pp("<w:pStyle w:val=\"b\"/>", &r("x")) + &pp("<w:pStyle w:val=\"zz\"/>", &rr("<w:rStyle w:val=\"b\"/>", "y"))));
    for here in [odd, HERE, ""] {
        let mut b = doc(here, None, &p(""));
        let end = b.final_();
        brought(&mut a, &mut b, (end, end), true);
        testdir::package::check("odd styles", &b.bytes().unwrap());
    }
}

/// Heavy styles under thousands of others and of words: it is said that it is too much, soon.
#[test]
fn styles_that_say_too_much() {
    let tabs: String = (0..2_000).map(|k| format!("<w:tab w:val=\"left\" w:pos=\"{k}\"/>")).collect();
    let odd: String = (0..2_000).map(|k| format!("<w:odd{k}/>")).collect();
    let heavy = format!("<w:style w:type=\"paragraph\" w:styleId=\"H\"><w:name w:val=\"H\"/><w:pPr><w:tabs>{tabs}</w:tabs></w:pPr><w:rPr>{odd}</w:rPr></w:style>");
    let many: String = (0..5_000).map(|k| format!("<w:style w:type=\"paragraph\" w:styleId=\"S{k}\"><w:name w:val=\"S{k}\"/><w:basedOn w:val=\"H\"/></w:style>")).collect();
    let body: String = (0..5_000).map(|k| pp(&format!("<w:pStyle w:val=\"S{k}\"/>"), &r("a"))).collect();
    let mut q = Package::from_bytes(doc(&(heavy + &many), None, &body).bytes().unwrap()).unwrap();
    let t = testdir::CpuTimer::start();
    let mut e = doc(HERE, None, "<w:p/>");
    let (here, target) = e.looks_here(e.start().p);
    assert!(keep_look::keep(&mut q, &here, &target).is_err());
    assert!(t.elapsed().as_secs_f32() < 20., "{:?}", t.elapsed());
    assert_eq!(text_of(&e), "");
}
fn text_of(e: &Editor) -> String {
    e.ids.iter().map(|p| e.logical(*p)).collect()
}

/// What the style of the tables says is looked at once, however many there are.
#[test]
fn many_tables_of_a_heavy_style() {
    let odd = "<w:b/>".repeat(100_000);
    let grid = format!("<w:style w:type=\"table\" w:styleId=\"Grid\"><w:name w:val=\"Heavy\"/><w:rPr>{odd}</w:rPr></w:style>");
    let one = table(1, &[cell("", &p(&r("a")))]).replace("<w:tblPr/>", "<w:tblPr><w:tblStyle w:val=\"Grid\"/></w:tblPr>");
    let t = testdir::CpuTimer::start();
    // Also to open it.
    let mut q = Package::from_bytes(doc(&grid, None, &one.repeat(3_000)).bytes().unwrap()).unwrap();
    let mut e = doc(HERE, None, "<w:p/>");
    let (here, target) = e.looks_here(e.start().p);
    keep_look::keep(&mut q, &here, &target).unwrap();
    assert!(t.elapsed().as_secs_f32() < 15., "{:?}", t.elapsed());
}
