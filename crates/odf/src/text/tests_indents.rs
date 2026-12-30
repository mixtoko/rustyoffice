//! Indents of paragraphs with a border, which each format measures to a different place.
use super::tests::odt;
use super::*;
use document::Document;
use ooxml::Package;

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const T: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// 1 pt and 4 pt of space: 5 pt.
const BOX: &str = "<w:pBdr><w:top w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"FF0000\"/><w:left w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"FF0000\"/><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"FF0000\"/><w:right w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"FF0000\"/></w:pBdr>";
const NO_BOX: &str = "<w:pBdr><w:top w:val=\"nil\"/><w:left w:val=\"nil\"/><w:bottom w:val=\"nil\"/><w:right w:val=\"nil\"/></w:pBdr>";

fn ind(left: u32, right: u32) -> String {
    format!("<w:ind w:left=\"{}\" w:right=\"{}\"/>", left * 20, right * 20)
}
fn style(id: &str, parent: &str, pp: &str) -> String {
    let parent = if parent.is_empty() { String::new() } else { format!("<w:basedOn w:val=\"{parent}\"/>") };
    let default = if id == "Normal" { " w:default=\"1\"" } else { "" };
    format!("<w:style w:type=\"paragraph\"{default} w:styleId=\"{id}\"><w:name w:val=\"{id}\"/>{parent}<w:pPr>{pp}</w:pPr></w:style>")
}
fn docx(defaults: &str, styles: &str, pp: &str) -> Vec<u8> {
    let rel = |v: &[(&str, &str)]| v.iter().enumerate().fold(String::from("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"), |o, (i, (k, t))| o + &format!("<Relationship Id=\"r{i}\" Type=\"{T}/{k}\" Target=\"{t}\"/>")) + "</Relationships>";
    let parts = [
        ("_rels/.rels", rel(&[("officeDocument", "word/document.xml")])),
        ("word/_rels/document.xml.rels", rel(&[("styles", "styles.xml"), ("numbering", "numbering.xml")])),
        ("word/styles.xml", format!("<w:styles {W}><w:docDefaults><w:pPrDefault><w:pPr>{defaults}</w:pPr></w:pPrDefault></w:docDefaults>{styles}</w:styles>")),
        ("word/numbering.xml", format!("<w:numbering {W}><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"1000\" w:hanging=\"360\"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>")),
        ("word/document.xml", format!("<w:document {W}><w:body><w:p><w:pPr>{pp}</w:pPr><w:r><w:t>uno</w:t></w:r></w:p></w:body></w:document>")),
    ];
    let v: Vec<(&str, &str)> = parts.iter().map(|(n, x)| (*n, x.as_str())).collect();
    Package::new(&v).write().unwrap()
}
/// Left and right of the first paragraph in Word, to the text.
fn in_word(b: &[u8]) -> (f32, f32) {
    let d = Document::from_package(&mut Package::from_bytes(b.to_vec()).unwrap()).unwrap();
    let document::Block::Paragraph(p) = &d.sections[0].blocks[0] else { panic!() };
    (p.prop.left, p.prop.right)
}
/// Left and right of the first paragraph in ODF, to the border: its own, or that of its styles.
fn in_odf(b: &[u8]) -> (f32, f32) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let all = ["content.xml", "styles.xml"].map(|n| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap());
    let i = all[0].find("uno<").unwrap();
    let tag = &all[0][all[0][..i].rfind("<text:").unwrap()..i];
    let value = |x: &str, k: &str| Some(x.split(&format!("{k}=\"")).nth(1)?.split('"').next()?.to_string());
    let get = |k: &str| {
        let mut at = value(tag, "text:style-name");
        while let Some(n) = at {
            let Some(s) = all.iter().find_map(|x| x.split("<style:style ").find(|s| s.starts_with(&format!("style:name=\"{n}\"")))) else { break };
            let s = s.split("</style:style>").next().unwrap();
            if let Some(v) = value(s, k) {
                return v.trim_end_matches("pt").parse().unwrap();
            }
            at = value(s.split('>').next().unwrap(), "style:parent-style-name");
        }
        let base = all[1].split("<style:default-style style:family=\"paragraph\"").nth(1).and_then(|s| value(s.split("</style:default-style>").next()?, k));
        base.map_or(0., |v| v.trim_end_matches("pt").parse().unwrap())
    };
    (get("fo:margin-left"), get("fo:margin-right"))
}
fn near(a: (f32, f32), b: (f32, f32), what: &str) {
    assert!((a.0 - b.0).abs() < 0.06 && (a.1 - b.1).abs() < 0.06, "{what}: {a:?} {b:?}");
}

/// Wherever border and indent are said: the text stays in Word, the border is where it was in ODF,
/// and saving again and again moves nothing.
#[test]
fn from_word_and_back_many_times() {
    let normal = style("Normal", "", "");
    let of = |pp: &str| format!("{normal}{}", style("S", "Normal", pp));
    let s = "<w:pStyle w:val=\"S\"/>";
    let num = "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>";
    let none = "<w:numPr><w:numId w:val=\"0\"/></w:numPr>";
    let both = format!("{BOX}{}", ind(72, 36));
    for (what, defaults, styles, pp, odf) in [
        ("indent in the style", String::new(), of(&ind(72, 36)), format!("{s}{BOX}"), Some((67., 31.))),
        ("border in the style", String::new(), of(&both), format!("{s}{}", ind(108, 50)), Some((103., 45.))),
        ("both in the style", String::new(), of(&both), s.into(), Some((67., 31.))),
        ("both in the paragraph", String::new(), normal.clone(), both.clone(), Some((67., 31.))),
        ("no indent", String::new(), normal.clone(), BOX.into(), Some((-5., -5.))),
        ("border taken away", String::new(), of(&both), format!("{s}{NO_BOX}"), Some((72., 36.))),
        ("border of the parent", String::new(), format!("{normal}{}{}", style("P", "Normal", BOX), style("S", "P", &ind(72, 36))), s.into(), Some((67., 31.))),
        ("indent of the parent", String::new(), format!("{normal}{}{}", style("P", "Normal", &ind(72, 36)), style("S", "P", BOX)), s.into(), Some((67., 31.))),
        ("indent of the defaults", ind(72, 36), normal.clone(), BOX.into(), Some((67., 31.))),
        ("border of the defaults", BOX.into(), normal.clone(), ind(72, 36), Some((67., 31.))),
        ("indent of the default style", String::new(), style("Normal", "", &ind(72, 36)), BOX.into(), Some((67., 31.))),
        ("a list", String::new(), normal.clone(), format!("{num}{BOX}"), Some((45., -5.))),
        ("a list and a style with border", String::new(), of(&both), format!("{s}{num}"), Some((45., 31.))),
        ("the list of the style", String::new(), of(&format!("{num}{BOX}")), s.into(), Some((45., -5.))),
        ("the list of the style taken off", String::new(), of(&format!("{num}{BOX}")), format!("{s}{none}"), Some((-5., -5.))),
        ("the list taken off, with its indent", String::new(), of(&format!("{num}{both}")), format!("{s}{none}"), Some((67., 31.))),
        ("the list taken off without border", String::new(), of(num), format!("{s}{none}"), Some((0., 0.))),
        ("the list taken off in a style", String::new(), format!("{}{}", of(&format!("{num}{BOX}")), style("T", "S", none)), "<w:pStyle w:val=\"T\"/>".into(), Some((-5., -5.))),
        ("a list without border", String::new(), normal.clone(), num.into(), None),
        ("nothing", String::new(), of(&ind(72, 36)), s.into(), Some((72., 36.))),
    ] {
        let mut d = docx(&defaults, &styles, &pp);
        let (first, numbers) = (in_word(&d), marked(&d));
        for turn in 0..4 {
            let o = from_docx(&d).unwrap().bytes;
            if let Some(e) = odf {
                near(in_odf(&o), e, &format!("{what}, ODF, {turn}"));
            }
            d = to_docx(&o).unwrap().bytes;
            near(in_word(&d), first, &format!("{what}, Word, {turn}"));
            assert_eq!(marked(&d), numbers, "{what}, {turn}");
        }
        if what.contains("taken off") {
            let r = to_rtf(&d, &mut |_, _| None).unwrap().bytes;
            let r = String::from_utf8(r).unwrap();
            let p = &r[r.rfind("\\pard").unwrap()..];
            assert!(!p.contains("\\ls") && !p.contains("\\li1000"), "{what}: {p}");
        }
    }
}
/// Whether the first paragraph has a number.
fn marked(b: &[u8]) -> bool {
    let d = Document::from_package(&mut Package::from_bytes(b.to_vec()).unwrap()).unwrap();
    let document::Block::Paragraph(p) = &d.sections[0].blocks[0] else { panic!() };
    p.mark.is_some()
}

/// The places measured in what LibreOffice draws.
#[test]
fn from_odf_and_back_many_times() {
    let named = |n: &str, more: &str, pp: &str| format!("<style:style style:name=\"{n}\" style:family=\"paragraph\"{more}><style:paragraph-properties {pp}/></style:style>");
    let of = |p: &str| format!(" style:parent-style-name=\"{p}\"");
    let list = "<text:list-style style:name=\"K\"><text:list-level-style-number text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"listtab\" fo:text-indent=\"-18pt\" fo:margin-left=\"100pt\"/></style:list-level-properties></text:list-level-style-number></text:list-style>";
    let edge = "fo:border=\"1pt solid #000000\" fo:padding=\"20pt\"";
    let bare = "fo:border=\"none\" fo:padding=\"20pt\"";
    let (left, both) = ("fo:margin-left=\"50pt\" fo:margin-right=\"30pt\"", format!("{edge} fo:margin-left=\"50pt\" fo:margin-right=\"30pt\""));
    let k = " style:list-style-name=\"K\"";
    let background = "fo:background-color=\"#ffff00\"";
    for (what, styles, auto, listed, word) in [
        ("both in the paragraph", String::new(), named("A", "", &both), false, (71., 51.)),
        ("border in the style", named("S", "", edge), named("A", &of("S"), left), false, (71., 51.)),
        ("indent in the style", named("S", "", left), named("A", &of("S"), edge), false, (71., 51.)),
        ("both in the style", named("S", "", &both), named("A", &of("S"), "fo:text-align=\"center\""), false, (71., 51.)),
        ("border of the parent", named("P", "", edge) + &named("S", &of("P"), left), named("A", &of("S"), "fo:text-align=\"center\""), false, (71., 51.)),
        ("border taken away", named("S", "", &both), named("A", &of("S"), "fo:border=\"none\""), false, (50., 30.)),
        ("a wider border without padding", named("S", "", &both), named("A", &of("S"), "fo:border=\"2pt solid #000000\""), false, (52., 32.)),
        ("padding of a background", String::new(), named("A", "", &format!("{bare} {background} {left}")), false, (70.25, 50.25)),
        ("padding in the style", named("S", "", bare), named("A", &of("S"), &format!("{background} {left}")), false, (70.25, 50.25)),
        ("background in the style", named("S", "", background), named("A", &of("S"), &format!("{bare} {left}")), false, (70.25, 50.25)),
        ("another background", named("S", "", &format!("{bare} fo:background-color=\"#00ffff\"")), named("A", &of("S"), &format!("{background} {left}")), false, (70.25, 50.25)),
        ("a list", list.into(), named("A", "", edge), true, (121., 21.)),
        ("a list and a style with border", list.to_string() + &named("S", "", edge), named("A", &of("S"), "fo:text-align=\"center\""), true, (121., 21.)),
        ("the list of the style", list.to_string() + &named("S", k, edge), named("A", &of("S"), "fo:text-align=\"center\""), true, (121., 21.)),
        ("the list and the indent of the style", list.to_string() + &named("S", k, &both), named("A", &of("S"), "fo:text-align=\"center\""), true, (71., 51.)),
    ] {
        let p = "<text:p text:style-name=\"A\">uno</text:p>";
        let body = if listed { format!("<text:list text:style-name=\"K\"><text:list-item>{p}</text:list-item></text:list>") } else { p.to_string() };
        let mut o = odt(&styles, &auto, &body, "");
        for turn in 0..4 {
            let d = to_docx(&o).unwrap().bytes;
            near(in_word(&d), word, &format!("{what}, Word, {turn}"));
            o = from_docx(&d).unwrap().bytes;
        }
    }
}

/// Tabs count from the text in ODF and from the margin in Word.
#[test]
fn tabs_inside_a_border() {
    let auto = "<style:style style:name=\"A\" style:family=\"paragraph\"><style:paragraph-properties fo:border=\"1pt solid #000000\" fo:padding=\"20pt\" fo:margin-left=\"50pt\"><style:tab-stops><style:tab-stop style:position=\"100pt\"/></style:tab-stops></style:paragraph-properties></style:style>";
    let mut o = odt("", auto, "<text:p text:style-name=\"A\">uno<text:tab/>dos</text:p>", "");
    for _ in 0..3 {
        let d = to_docx(&o).unwrap().bytes;
        let x = String::from_utf8(Package::from_bytes(d.clone()).unwrap().part("word/document.xml").unwrap()).unwrap();
        assert!(x.contains("w:pos=\"3420\"") && x.contains("w:left=\"1420\""), "{x}");
        o = from_docx(&d).unwrap().bytes;
    }
}

/// A list that starts at its second level: the first one has no item, so nothing is counted there.
#[test]
fn a_list_that_starts_deeper_does_not_count_the_level_above() {
    let num = |i: u32| format!("<w:numPr><w:ilvl w:val=\"{i}\"/><w:numId w:val=\"1\"/></w:numPr>");
    let pp = format!("{}</w:pPr><w:r><w:t>deep</w:t></w:r></w:p><w:p><w:pPr>{}", num(1), num(0));
    let b = from_docx(&docx("", &style("Normal", "", ""), &pp)).unwrap().bytes;
    let mut q = Package::from_bytes(b).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let tags: Vec<&str> = x.split('<').filter(|t| t.starts_with("text:list") && !t.starts_with("text:list-") || t.starts_with("text:list-item") || t.starts_with("text:list-header")).map(|t| t.split([' ', '>']).next().unwrap()).collect();
    assert_eq!(tags, ["text:list", "text:list-header", "text:list", "text:list-item", "text:list-item"]);
}

/// A contract: headings and clauses take their numbers from their styles, and some have none.
#[test]
fn numbers_of_the_styles_are_seen_in_odt() {
    let style = |id: &str, more: &str| format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{id}\"/>{more}</w:style>");
    let num = |n: u32, l: u32| format!("<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr>");
    let styles = [
        style("Clause", &format!("<w:pPr>{}</w:pPr>", num(1, 0))),
        style("Sub", &format!("<w:pPr>{}</w:pPr>", num(1, 1))),
        style("Son", "<w:basedOn w:val=\"Sub\"/>"),
        style("Plain", &format!("<w:basedOn w:val=\"Clause\"/><w:pPr>{}</w:pPr>", num(0, 0))),
    ]
    .concat();
    let p = |s: &str, more: &str, t: &str| format!("<w:pStyle w:val=\"{s}\"/>{more}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p><w:p><w:pPr>");
    let body = [p("Clause", "", "one"), p("Sub", "", "two"), p("Son", "", "three"), p("Sub", &num(0, 0), "four"), p("Plain", "", "five"), "<w:pStyle w:val=\"Clause\"/>".into()].concat();
    let o = from_docx(&docx("", &styles, &body)).unwrap().bytes;
    super::tests::well_formed(&o);
    let c = String::from_utf8(Package::from_bytes(o.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    let depth = |t: &str| {
        let s = &c[..c.find(&format!(">{t}<")).unwrap()];
        s.matches("<text:list-item").count() - s.matches("</text:list-item").count()
    };
    assert_eq!(["one", "two", "three", "four", "five", "uno"].map(depth), [1, 2, 2, 0, 0, 1], "{c}");
    assert!(c.contains("text:continue-list="), "{c}");
}
/// A damaged file with a style twice: only one goes, and other programs open what is saved.
#[test]
fn a_style_that_is_twice_is_written_once() {
    let s = "<w:style w:type=\"paragraph\" w:styleId=\"Uno\"><w:name w:val=\"Uno\"/></w:style>";
    let b = from_docx(&docx("", &s.repeat(2), "<w:pStyle w:val=\"Uno\"/>")).unwrap().bytes;
    testdir::package::check("a style twice", &b);
}

/// The numbers of a list are the ones that were seen, also after levels that have no item: there LibreOffice
/// counts one where a DOCX can say that it begins.
#[test]
fn lists_that_skip_levels_keep_their_numbers() {
    let level = |i: usize| format!("<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%{}.\"/><w:lvlJc w:val=\"left\"/></w:lvl>", i + 1);
    let num = |id: u32, levels: &[u32]| format!("<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"0\"/>{}</w:num>", levels.iter().map(|l| format!("<w:lvlOverride w:ilvl=\"{l}\"><w:startOverride w:val=\"1\"/></w:lvlOverride>")).collect::<String>());
    let nums = format!("<w:numbering {W}><w:abstractNum w:abstractNumId=\"0\">{}</w:abstractNum>{}</w:numbering>", (0..4).map(level).collect::<String>(), [num(1, &[]), num(2, &[0]), num(3, &[0, 1, 2]), num(4, &[0]), num(5, &[1])].concat() + &format!("<w:num w:numId=\"6\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"7\"/>{}</w:lvlOverride></w:num>", level(0)));
    // The number of the list and the level of each paragraph, what is seen and how many times it has to be said.
    let cases: [(&[(u32, u32)], &[&str], usize); 11] = [
        (&[(2, 1), (2, 1), (4, 1), (4, 2), (4, 1)], &["1.", "2.", "3.", "1.", "4."], 0),
        // Another list that begins by its second level goes on with it until there is one of the first.
        (&[(2, 1), (2, 1), (4, 1), (4, 2), (4, 0), (4, 1)], &["1.", "2.", "3.", "1.", "1.", "1."], 0),
        (&[(2, 1), (2, 0), (2, 0)], &["1.", "1.", "2."], 1),
        (&[(3, 0), (3, 2), (3, 1), (3, 1), (3, 0), (3, 1)], &["1.", "1.", "1.", "2.", "2.", "1."], 1),
        (&[(2, 1), (2, 0), (2, 0), (4, 1), (4, 0), (4, 0)], &["1.", "1.", "2.", "1.", "1.", "2."], 2),
        (&[(1, 1), (1, 0), (1, 0)], &["1.", "2.", "3."], 0),
        (&[(2, 0), (2, 1), (2, 0), (2, 1)], &["1.", "1.", "2.", "1."], 0),
        // Beginning again only in a deeper level is not another list, nor has it to be said where it does anyway.
        (&[(2, 0), (2, 1), (2, 0), (5, 1), (5, 0)], &["1.", "1.", "2.", "1.", "3."], 0),
        (&[(1, 0), (3, 0), (3, 2), (3, 1), (3, 0)], &["1.", "1.", "1.", "1.", "2."], 1),
        // What comes after one that began at its number goes on with it.
        (&[(1, 0), (1, 0), (6, 0), (1, 0), (1, 1), (1, 0)], &["1.", "2.", "7.", "8.", "1.", "9."], 0),
        (&[(1, 0), (2, 0), (2, 0), (1, 0), (2, 0)], &["1.", "1.", "2.", "3.", "4."], 0),
    ];
    for (items, seen, said) in cases {
        let pp = items.iter().map(|(n, l)| format!("<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr>")).collect::<Vec<_>>().join("</w:pPr><w:r><w:t>x</w:t></w:r></w:p><w:p><w:pPr>");
        let mut q = Package::from_bytes(docx("", &style("Normal", "", ""), &pp)).unwrap();
        q.set("word/numbering.xml", nums.clone().into_bytes());
        let mut b = q.write().unwrap();
        for round in 0..3 {
            let e = document::edit::Editor::new(b.clone()).unwrap();
            let mut labels = vec![];
            document::paragraphs(&e.doc.sections[0].blocks, &mut |p| labels.extend(p.mark.as_ref().map(|m| m.text.to_string())));
            assert_eq!(labels, seen, "{items:?} {round}");
            let o = from_docx(&b).unwrap().bytes;
            let x = String::from_utf8(Package::from_bytes(o.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
            // Back from an ODT, what begins again is a list of its own.
            if round == 0 {
                assert_eq!(x.matches("<text:list-item text:start-value=\"1\">").count(), said, "{items:?} {x}");
            }
            b = to_docx(&o).unwrap().bytes;
        }
    }
}

/// A list that changes a level of its definition keeps it, and the others stay as they were.
#[test]
fn a_list_with_a_level_of_its_own() {
    let level = |format: &str, text: &str| format!("<w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/></w:lvl>");
    let nums = format!("<w:numbering {W}><w:abstractNum w:abstractNumId=\"0\">{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\">{}</w:lvlOverride></w:num></w:numbering>", level("decimal", "%1."), level("upperRoman", "(%1)"));
    let pp = [1, 2].map(|n| format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{n}\"/></w:numPr>")).join("</w:pPr><w:r><w:t>x</w:t></w:r></w:p><w:p><w:pPr>");
    let mut q = Package::from_bytes(docx("", &style("Normal", "", ""), &pp)).unwrap();
    q.set("word/numbering.xml", nums.into_bytes());
    let o = from_docx(&q.write().unwrap()).unwrap().bytes;
    let e = document::edit::Editor::new(to_docx(&o).unwrap().bytes).unwrap();
    let mut labels = vec![];
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| labels.extend(p.mark.as_ref().map(|m| m.text.to_string())));
    assert_eq!(labels, ["1.", "(I)"]);
}

/// LibreOffice has a rule for the texts that come from Word, by which it measures as Word does. Ours
/// are measured to the border, and must not say it; those that it saves with it are read so.
#[test]
fn indents_measured_to_the_text() {
    const RULE: &str = "config:name=\"InvertBorderSpacing\" config:type=\"boolean\">";
    let b = from_docx(&docx("", &style("Normal", "", ""), &format!("{BOX}{}", ind(30, 40)))).unwrap().bytes;
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let settings = text(&mut q, "settings.xml");
    assert!(settings.contains(&format!("{RULE}false")), "{settings}");
    assert_eq!((in_odf(&b), in_word(&to_docx(&b).unwrap().bytes)), ((25., 35.), (30., 40.)));
    q.set("settings.xml", settings.replace(&format!("{RULE}false"), &format!("{RULE}true")).into_bytes());
    // Those of ours up to 0.9 said it, and were measured to the border all the same.
    assert_eq!(in_word(&to_docx(&q.write().unwrap()).unwrap().bytes), (30., 40.));
    let meta = text(&mut q, "meta.xml");
    q.set("meta.xml", meta.replace(">RustyOffice<", ">LibreOffice/25.8<").into_bytes());
    let d = to_docx(&q.write().unwrap()).unwrap().bytes;
    assert_eq!(in_word(&d), (25., 35.));
    // And written again, it is seen in the same place.
    assert_eq!(in_odf(&from_docx(&d).unwrap().bytes), (20., 30.));
}

/// Word has the padding in whole points and the one of LibreOffice is in centimetres. Each time that
/// the file was saved, the paragraph moved a bit further to the left.
#[test]
fn an_odd_padding_does_not_move_the_paragraph() {
    let pp = r##"<style:paragraph-properties fo:margin-left="1cm" fo:margin-right="1cm" fo:padding-left="0.199cm" fo:padding-right="0.31cm" fo:border-left="1.39pt solid #e0a800" fo:border-right="0.71pt solid #e0a800"/>"##;
    let named = format!(r#"<style:style style:name="Note" style:family="paragraph">{pp}</style:style>"#);
    let auto = format!(r#"<style:style style:name="P1" style:family="paragraph">{pp}</style:style>"#);
    let mut b = odt(&named, &auto, r#"<text:p text:style-name="Note">a</text:p><text:p text:style-name="P1">b</text:p>"#, "");
    for _ in 0..3 {
        b = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
    }
    let mut p = Package::from_bytes(b).unwrap();
    for part in ["styles.xml", "content.xml"] {
        let x = String::from_utf8(p.part(part).unwrap().to_vec()).unwrap();
        for side in ["left", "right"] {
            let v: f32 = x.split_once(&format!("fo:margin-{side}=\"")).and_then(|v| v.1.split_once("pt")).and_then(|v| v.0.parse().ok()).unwrap();
            assert!((v - 28.35).abs() < 0.06, "{part} {side} {v}");
        }
    }
}
