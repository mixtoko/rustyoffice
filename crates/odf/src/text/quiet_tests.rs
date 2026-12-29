//! What a DOCX has and an ODT was left without, with nothing said.
use super::tests_roundtrip::docx;
use super::*;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn saved(body: &str) -> (String, Converted) {
    let c = from_docx(&docx(body, "", "", "", "")).unwrap();
    super::tests::well_formed(&c.bytes);
    (part(&c.bytes, "content.xml"), c)
}
const RECT: &str = "<a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>";
fn anchored(h: &str, v: &str) -> String {
    let axis = |k: &str, (from, at): (&str, &str)| format!("<wp:position{k} relativeFrom=\"{from}\">{}</wp:position{k}>", if at.parse::<i32>().is_ok() { format!("<wp:posOffset>{at}</wp:posOffset>") } else { format!("<wp:align>{at}</wp:align>") });
    format!("<w:p><w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"2\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>{}{}<wp:extent cx=\"635000\" cy=\"254000\"/><wp:wrapNone/><wp:docPr id=\"1\" name=\"S\"/>{RECT}</wp:anchor></w:drawing></w:r></w:p>", axis("H", h.split_once(' ').unwrap()), axis("V", v.split_once(' ').unwrap()))
}

#[test]
fn a_shape_in_a_margin_of_the_page_stays_in_it() {
    for (h, v, horizontal, vertical) in [
        ("rightMargin -180000", "bottomMargin 90000", "page-end-margin", "loext:vertical-rel=\"page-content-bottom\""),
        ("leftMargin 180000", "topMargin 90000", "page-start-margin", "loext:vertical-rel=\"page-content-top\""),
        ("outsideMargin 180000", "page 90000", "page-end-margin", "style:vertical-rel=\"page\""),
        ("insideMargin 180000", "margin 90000", "page-start-margin", "style:vertical-rel=\"page-content\""),
        ("rightMargin center", "bottomMargin bottom", "page-end-margin", "loext:vertical-rel=\"page-content-bottom\""),
    ] {
        let (x, c) = saved(&anchored(h, v));
        assert!(x.contains(&format!("style:horizontal-rel=\"{horizontal}\"")) && x.contains(vertical), "{h} {v}: {x}");
        assert_eq!(x.contains("from-inside"), h.contains("side"), "{x}");
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        let back = part(&to_docx(&c.bytes).unwrap().bytes, "word/document.xml");
        for (k, p) in [("H", h), ("V", v)] {
            let (from, at) = p.split_once(' ').unwrap();
            assert!(back.contains(&format!("<wp:position{k} relativeFrom=\"{from}\"><wp:{}>{at}<", if at.parse::<i32>().is_ok() { "posOffset" } else { "align" })), "{p}: {back}");
        }
    }
}

/// RTF has no margins to measure from: the place is said from the edge of the paper.
#[test]
fn a_shape_in_a_margin_goes_to_rtf_from_the_edge_of_the_paper() {
    let page = "<w:sectPr><w:pgSz w:w=\"12000\" w:h=\"16000\"/><w:pgMar w:top=\"1000\" w:right=\"2000\" w:bottom=\"3000\" w:left=\"1000\"/></w:sectPr>";
    for (h, v, at) in [("rightMargin -127000", "bottomMargin 63500", "\\shpleft9800\\shptop13100"), ("rightMargin right", "topMargin bottom", "\\shpleft11000\\shptop600"), ("leftMargin 0", "bottomMargin center", "\\shpleft0\\shptop14300")] {
        let rtf = String::from_utf8(to_rtf(&docx(&(anchored(h, v) + page), "", "", "", ""), &mut |_, _| None).unwrap().bytes).unwrap();
        assert!(rtf.contains(at) && rtf.contains("\\shpbxpage") && rtf.contains("\\shpbypage"), "{h} {v}: {rtf}");
    }
}

#[test]
fn a_pattern_behind_the_text_goes_as_the_colour_that_is_seen() {
    let shd = |v: &str, c: &str, f: &str| format!("<w:shd w:val=\"{v}\" w:color=\"{c}\" w:fill=\"{f}\"/>");
    for (v, c, f, seen) in [
        ("pct15", "auto", "auto", "#d9d9d9"),
        ("pct50", "FF0000", "0000FF", "#800080"),
        ("pct12", "auto", "FFFFFF", "#dfdfdf"),
        ("solid", "C00000", "FFFF00", "#c00000"),
        ("solid", "auto", "auto", "#000000"),
        ("diagStripe", "FF0000", "0000FF", "#5400ab"),
        ("clear", "FF0000", "00FF00", "#00ff00"),
    ] {
        let s = shd(v, c, f);
        for body in [
            format!("<w:p><w:r><w:rPr>{s}</w:rPr><w:t>a</w:t></w:r></w:p>"),
            format!("<w:p><w:pPr>{s}</w:pPr><w:r><w:t>a</w:t></w:r></w:p>"),
            format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr>{s}</w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"),
            format!("<w:tbl><w:tblPr>{s}</w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"),
        ] {
            let x = saved(&body).0.to_lowercase();
            assert!(x.contains(&format!("fo:background-color=\"{seen}\"")), "{v} {c} {f}: {x}");
        }
    }
    // What says nothing, or something that cannot be read, puts no colour.
    for s in [shd("clear", "auto", "auto"), shd("nil", "auto", "auto"), shd("pct500", "FF0000", "auto"), shd("clear", "auto", "ñandú"), shd("pctx", "zzzzzz", "xxxxxx")] {
        let x = saved(&format!("<w:p><w:pPr>{s}</w:pPr><w:r><w:rPr>{s}</w:rPr><w:t>a</w:t></w:r></w:p>")).0;
        assert!(!x.contains("background-color=\"#"), "{s}: {x}");
    }
}

#[test]
fn a_reference_to_a_note_that_is_not_there_is_saved_as_its_text() {
    let field = |to: &str| format!("<w:fldSimple w:instr=\" NOTEREF {to} \\h \"><w:r><w:t>7</w:t></w:r></w:fldSimple>");
    let (x, c) = saved(&format!("<w:p><w:r><w:t xml:space=\"preserve\">see </w:t></w:r>{}</w:p>", field("lost")));
    assert!(x.contains("see 7") && !x.contains("note-ref"), "{x}");
    assert_eq!(c.warnings, ["Las referencias a notas que no existen se guardan en ODT como texto."]);
}

/// The line around a picture, put on one that had none, or another one, and saved in both formats.
#[test]
fn the_border_of_a_picture_is_saved_and_read_again() {
    for own in ["", " fo:border=\"none\" fo:padding=\"0cm\" style:shadow=\"none\"", " fo:border=\"1pt solid #0000ff\"", " fo:border=\"2pt dotted #0000ff\""] {
        for anchor in ["as-char", "paragraph"] {
            let auto = format!(r#"<style:style style:name="f" style:family="graphic" style:parent-style-name="Graphics"><style:graphic-properties{own}/></style:style>"#);
            let body = format!(r#"<text:p>a<draw:frame draw:name="i" draw:style-name="f" text:anchor-type="{anchor}" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#);
            let word = to_docx(&super::tests::odt("", &auto, &body, "")).unwrap().bytes;
            for (dash, drawing, in_odt) in [("solid", "", "fo:border=\"3pt solid #00aa00\""), ("dash", "dash", "fo:border=\"3pt dashed #00aa00\""), ("sysDot", "sysDot", "fo:border=\"3pt dotted #00aa00\""), ("lgDashDot", "lgDashDot", "draw:stroke=\"dash\"")] {
                let mut e = document::edit::Editor::new(word.clone()).unwrap();
                let p = e.start().p;
                let id = (0..4).find_map(|i| e.object_at(document::edit::TextPos { p, i })).unwrap();
                let s = (e.start(), e.start());
                e.object_line(s, id, Some((3., 0x00AA00)), Some(dash)).unwrap();
                let c = from_docx(&e.bytes().unwrap()).unwrap();
                assert!(c.warnings.is_empty(), "{:?}", c.warnings);
                let x = part(&c.bytes, "content.xml");
                assert!(x.contains(in_odt), "{own} {anchor} {dash}: {x}");
                let back = part(&to_docx(&c.bytes).unwrap().bytes, "word/document.xml");
                assert!(back.contains("<a:ln w=\"38") && back.contains("00AA00") && back.contains(&format!("prstDash val=\"{drawing}\"")) != drawing.is_empty(), "{own} {anchor} {dash}: {back}");
            }
        }
    }
}

/// Every protection goes to ODT and comes back; what an ODT cannot hold is told.
#[test]
fn a_protection_goes_and_comes_back() {
    let hash = "w:cryptAlgorithmSid=\"4\" w:cryptSpinCount=\"10\" w:hash=\"AAAAAAAAAAAAAAAAAAAAAAAAAAA=\" w:salt=\"AAAAAAAAAAAAAAAAAAAAAA==\"";
    for (edit, item, told) in [("forms", "ProtectForm", false), ("readOnly", "LoadReadonly", false), ("comments", "WordProtection", true), ("trackedChanges", "WordProtection", true)] {
        for lock in ["", hash] {
            let c = from_docx(&docx("<w:p><w:r><w:t>uno</w:t></w:r></w:p>", "", &format!("<w:documentProtection w:edit=\"{edit}\" w:enforcement=\"1\" {lock}/>"), "", "")).unwrap();
            super::tests::well_formed(&c.bytes);
            let x = part(&c.bytes, "settings.xml");
            assert!(x.contains(&format!("config:name=\"{item}\"")), "{edit}: {x}");
            assert_eq!(c.warnings.len(), usize::from(told || !lock.is_empty()), "{edit} {lock}: {:?}", c.warnings);
            let back = part(&to_docx(&c.bytes).unwrap().bytes, "word/settings.xml");
            assert!(back.contains(&format!("w:edit=\"{edit}\"")) && back.contains("w:enforcement=\"1\""), "{back}");
            assert_eq!(back.contains("AAAAAAAAAAAAAAAAAAAAAAAAAAA="), !lock.is_empty(), "{back}");
        }
    }
    // One that is not in force is none.
    let c = from_docx(&docx("<w:p/>", "", "<w:documentProtection w:edit=\"readOnly\" w:enforcement=\"0\"/>", "", "")).unwrap();
    assert!(!part(&c.bytes, "settings.xml").contains("LoadReadonly") && c.warnings.is_empty());
}

/// What may be changed of a protected document is not in ODT, and it is said; without protection it says nothing.
#[test]
fn the_zones_of_a_protection_are_lost_and_said() {
    let lock = "<w:documentProtection w:edit=\"readOnly\" w:enforcement=\"1\"/>";
    let (a, b) = ("<w:permStart w:id=\"1\" w:edGrp=\"everyone\"/>", "<w:permEnd w:id=\"1\"/>");
    let run = "<w:r><w:t>uno</w:t></w:r>";
    for body in [format!("<w:p>{a}{run}{b}</w:p>"), format!("{a}<w:p>{run}</w:p>{b}")] {
        assert_eq!(from_docx(&docx(&body, "", lock, "", "")).unwrap().warnings.len(), 1);
        assert!(from_docx(&docx(&body, "", "", "", "")).unwrap().warnings.is_empty());
    }
}

#[test]
fn a_protection_goes_to_rtf() {
    for (edit, said) in [("forms", "\\formprot"), ("readOnly", "\\readprot"), ("comments", "\\annotprot"), ("trackedChanges", "\\revprot")] {
        let d = docx("<w:p><w:r><w:t>uno</w:t></w:r></w:p>", "", &format!("<w:documentProtection w:edit=\"{edit}\" w:enforcement=\"1\"/>"), "", "");
        let rtf = String::from_utf8(to_rtf(&d, &mut |_, _| None).unwrap().bytes).unwrap();
        assert!(rtf.contains(said), "{edit}: {rtf}");
    }
}

/// Whatever the ODT says of its protection, it is that of a document or none.
#[test]
fn a_protection_of_an_odt_that_says_too_much() {
    let c = from_docx(&docx("<w:p/>", "", "<w:documentProtection w:edit=\"comments\" w:enforcement=\"1\"/>", "", "")).unwrap();
    let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
    let x = String::from_utf8(q.part("settings.xml").unwrap()).unwrap();
    let from = x.find("WordProtection").unwrap();
    let (a, b) = (x[from..].find('>').unwrap() + from + 1, x[from..].find("</").unwrap() + from);
    for (v, stays) in [("edit=comments|enforcement=1|".repeat(100_000), true), ("edit=other".into(), false), ("|=|".into(), false), (format!("edit=comments|enforcement=1|cryptAlgorithmSid=4|cryptSpinCount=4000000000|hash={}", "A".repeat(100_000)), true)] {
        q.set("settings.xml", format!("{}{v}{}", &x[..a], &x[b..]).into_bytes());
        let back = part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/settings.xml");
        assert_eq!(back.contains("documentProtection"), stays, "{back}");
        assert!(back.len() < 10_000);
    }
}

#[test]
fn a_simple_field_that_is_a_link_is_one() {
    let (x, c) = saved("<w:p><w:fldSimple w:instr=\" HYPERLINK &quot;https://b.org/&quot; \"><w:r><w:t>aquí</w:t></w:r></w:fldSimple><w:fldSimple w:instr=\" HYPERLINK &quot;https://c.org/&quot; \"/></w:p>");
    assert!(x.contains("xlink:href=\"https://b.org/\"") && x.contains("aquí") && !x.contains("c.org"), "{x}");
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
}

#[test]
fn numbers_of_the_lines_of_some_sections() {
    let s = |n: &str| format!("<w:sectPr>{n}</w:sectPr>");
    let p = |t: &str, n: &str| format!("<w:p><w:pPr>{}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>", s(n));
    let of = |a: &str, b: &str| saved(&(p("uno", a) + "<w:p><w:r><w:t>dos</w:t></w:r></w:p>" + &s(b)));
    let five = "<w:lnNumType w:countBy=\"5\" w:restart=\"continuous\"/>";
    // Only in one of them: the other has none.
    for (a, b) in [(five, ""), ("", five)] {
        let (x, c) = of(a, b);
        assert!(c.warnings.is_empty() && x.contains("text:number-lines=\"false\""), "{:?} {x}", c.warnings);
        assert!(part(&c.bytes, "styles.xml").contains("text:increment=\"5\""));
    }
    let (x, c) = of(five, five);
    assert!(c.warnings.is_empty() && !x.contains("text:number-lines=\"false\""), "{x}");
    for other in ["<w:lnNumType w:countBy=\"2\" w:restart=\"continuous\"/>", "<w:lnNumType w:countBy=\"5\" w:restart=\"newSection\"/>"] {
        assert!(of(five, other).1.warnings[0].contains("numeración de líneas"));
    }
}

/// What an ODT has no place for is told, each thing with its words, and only if it is there.
#[test]
fn what_does_not_fit_is_told() {
    let run = |p: &str| format!("<w:p xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:r><w:rPr>{p}</w:rPr><w:t>uno</w:t></w:r></w:p>");
    let par = |p: &str| format!("<w:p><w:pPr>{p}</w:pPr><w:r><w:t>uno</w:t></w:r></w:p>");
    let row = |r: &str, c: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:trPr>{r}</w:trPr><w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/>{c}</w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>");
    let end = |x: &str| format!("<w:p><w:r><w:t>uno</w:t></w:r></w:p><w:sectPr>{x}</w:sectPr>");
    for (body, told) in [
        (run("<w14:glow w14:rad=\"1000\"/>"), "efectos de las letras"),
        (run("<w14:textFill><w14:gradFill/></w14:textFill>"), "efectos de las letras"),
        (run("<w:effect w:val=\"shimmer\"/>"), "animaciones"),
        (run("<w:fitText w:val=\"900\"/>"), "ajustado a un ancho"),
        (run("<w:bdr w:val=\"wave\" w:sz=\"4\" w:color=\"auto\"/>"), "triples y ondulados"),
        (par("<w:tabs><w:tab w:val=\"bar\" w:pos=\"900\"/></w:tabs>"), "barra"),
        (par("<w:pBdr><w:bar w:val=\"single\" w:sz=\"4\"/></w:pBdr>"), "barra"),
        (par("<w:mirrorIndents/>"), "cambian de lado"),
        (row("<w:hidden/>", ""), "filas ocultas"),
        (row("", "<w:tcBorders><w:tl2br w:val=\"single\" w:sz=\"4\"/></w:tcBorders>"), "diagonales"),
        (end("<w:paperSrc w:first=\"2\" w:other=\"1\"/>"), "bandeja"),
        (end("<w:pgNumType w:fmt=\"numberInDash\"/>"), "formato que ODT no tiene"),
        (end("<w:pgBorders w:display=\"firstPage\"><w:top w:val=\"single\" w:sz=\"4\"/></w:pgBorders>"), "primera página"),
    ] {
        let w = saved(&body).1.warnings;
        assert!(w.len() == 1 && w[0].contains(told), "{told}: {w:?}");
    }
    for body in [
        run("<w14:textOutline><w14:noFill/></w14:textOutline><w:effect w:val=\"none\"/>"),
        par("<w:tabs><w:tab w:val=\"left\" w:pos=\"900\"/></w:tabs><w:mirrorIndents w:val=\"0\"/><w:textAlignment w:val=\"auto\"/>"),
        row("<w:hidden w:val=\"0\"/>", "<w:tcBorders><w:tl2br w:val=\"nil\"/></w:tcBorders>"),
        end("<w:paperSrc w:first=\"7\" w:other=\"7\"/><w:pgBorders w:display=\"allPages\"><w:top w:val=\"single\" w:sz=\"4\"/></w:pgBorders>"),
        "<w:p><w:fldSimple w:instr=\"FILENAME\"><w:r><w:t>b.docx</w:t></w:r></w:fldSimple></w:p>".into(),
    ] {
        assert!(saved(&body).1.warnings.is_empty(), "{body}");
    }
}

#[test]
fn what_a_style_or_a_list_loses_is_told_only_if_used() {
    let lists = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"upperRoman\"/><w:lvlText w:val=\"%1.\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:isLgl/><w:lvlText w:val=\"%1.%2\"/></w:lvl></w:abstractNum><w:num w:numId=\"3\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"Raro\"><w:name w:val=\"Raro\"/><w:rPr><w:effect w:val=\"lights\"/></w:rPr></w:style>";
    let of = |p: &str| from_docx(&docx(&format!("<w:p><w:pPr>{p}</w:pPr><w:r><w:t>uno</w:t></w:r></w:p>"), styles, "", lists, "")).unwrap().warnings;
    assert!(of("").is_empty(), "{:?}", of(""));
    let w = of("<w:pStyle w:val=\"Raro\"/>");
    assert!(w.len() == 1 && w[0].contains("animaciones"), "{w:?}");
    let w = of("<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"3\"/></w:numPr>");
    assert!(w.len() == 1 && w[0].contains("pasa a cifras"), "{w:?}");
}

/// Letters with the style of a paragraph, and a paragraph with one of letters, have none, as in Word.
#[test]
fn a_style_of_the_other_kind_is_not_named() {
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"Pe\"><w:name w:val=\"Pe\"/></w:style><w:style w:type=\"character\" w:styleId=\"Ce\"><w:name w:val=\"Ce\"/><w:rPr><w:i/></w:rPr></w:style>";
    let of = |p: &str, r: &str| {
        let body = format!("<w:p><w:pPr><w:pStyle w:val=\"{p}\"/></w:pPr><w:r><w:rPr><w:rStyle w:val=\"{r}\"/></w:rPr><w:t>uno</w:t></w:r><w:r><w:rPr><w:rStyle w:val=\"{r}\"/><w:b/></w:rPr><w:t>dos</w:t></w:r></w:p>");
        let c = from_docx(&docx(&body, styles, "", "", "")).unwrap();
        testdir::package::check("styles", &c.bytes);
        part(&c.bytes, "content.xml")
    };
    let x = of("Ce", "Pe");
    assert!(!x.contains("\"Pe\"") && !x.contains("\"Ce\"") && x.contains("uno"), "{x}");
    // Each one in its place is named.
    let x = of("Pe", "Ce");
    assert!(x.contains("\"Pe\"") && x.contains("\"Ce\""), "{x}");
}

/// Looked at once, however deep or many.
#[test]
fn looking_for_what_is_lost_takes_no_time() {
    let t = testdir::CpuTimer::start();
    let many = "<w:style w:type=\"character\" w:styleId=\"S\"><w:rPr><w:effect w:val=\"lights\"/></w:rPr></w:style>".repeat(20_000);
    let used = "<w:p><w:r><w:rPr><w:rStyle w:val=\"S\"/><w:effect w:val=\"lights\"/></w:rPr><w:t>a</w:t></w:r></w:p>".repeat(5000);
    let w = from_docx(&docx(&used, &many, "", "", "")).unwrap().warnings;
    assert_eq!(w.len(), 1);
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}

/// A dash with lengths that have no name is the same one after going to DOCX and back.
#[test]
fn the_border_of_a_picture_with_a_dash_of_its_own() {
    let dash = "<draw:stroke-dash draw:name=\"D\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"600%\" draw:distance=\"250%\"/>";
    let auto = "<style:style style:name=\"f\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"dash\" draw:stroke-dash=\"D\" svg:stroke-width=\"3pt\" svg:stroke-color=\"#00aa00\"/></style:style>";
    let body = "<text:p>a<draw:frame draw:name=\"i\" draw:style-name=\"f\" text:anchor-type=\"as-char\" svg:width=\"4cm\" svg:height=\"2cm\"><draw:image xlink:href=\"Pictures/a.png\"/></draw:frame></text:p>";
    let mut b = super::tests::odt(dash, auto, body, "");
    for _ in 0..2 {
        let word = to_docx(&b).unwrap().bytes;
        let x = part(&word, "word/document.xml");
        assert!(x.contains("<a:ds d=\"600000\" sp=\"250000\"/>"), "{x}");
        let c = from_docx(&word).unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        let s = part(&c.bytes, "styles.xml");
        assert!(s.contains("draw:dots1-length=\"600%\" draw:distance=\"250%\""), "{s}");
        b = c.bytes;
    }
}

/// The dashes are looked for by name: many pictures with many dashes are not their product.
#[test]
fn many_pictures_and_many_dashes() {
    let n = 4000;
    let dashes: String = (0..n * 5).map(|i| format!("<draw:stroke-dash draw:name=\"D{i}\" draw:dots1=\"1\" draw:dots1-length=\"600%\" draw:distance=\"250%\"/>")).collect();
    let last = n * 5 - 1;
    let auto = format!("<style:style style:name=\"f\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"dash\" draw:stroke-dash=\"D{last}\" svg:stroke-width=\"3pt\" svg:stroke-color=\"#00aa00\"/></style:style>");
    let body = "<text:p><draw:frame draw:style-name=\"f\" text:anchor-type=\"as-char\" svg:width=\"4cm\" svg:height=\"2cm\"><draw:image xlink:href=\"Pictures/a.png\"/></draw:frame></text:p>".repeat(n);
    let b = super::tests::odt(&dashes, &auto, &body, "");
    let t = testdir::CpuTimer::start();
    let d = super::odt_read::read(&b).unwrap();
    assert_eq!(d.sections[0].blocks.len(), n);
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}

/// A damaged file that says an attribute twice does not give one that nobody opens.
#[test]
fn an_attribute_said_twice_is_written_once() {
    let body = "<w:p><w:r><w:rPr><w14:textOutline w14:w=\"9525\" U=\"a\" U=\"b\"><w14:solidFill/></w14:textOutline></w:rPr><w:t>uno</w:t></w:r></w:p>";
    let q = saved(body).1.bytes;
    let mut back = ooxml::Package::from_bytes(crate::text::to_docx(&q).unwrap().bytes).unwrap();
    let x = String::from_utf8(back.part("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(x.contains("w14:textOutline") && x.matches(" U=").count() == 1, "{x}");
}

fn said(body: &str) -> Vec<String> {
    from_docx(&docx(&body.replacen("<w:p>", "<w:p xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">", 1), "", "", "", "")).unwrap().warnings
}
/// A DOCX with one more part, that its document names.
fn with_part(kind: &str, x: &str) -> Vec<u8> {
    let body = "<w:p><w:commentRangeStart w:id=\"0\"/><w:r><w:t>a</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r></w:p>";
    let mut q = ooxml::Package::from_bytes(docx(body, "", "", "", "")).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let more = format!("<Relationship Id=\"c\" Type=\"{base}/comments\" Target=\"comments.xml\"/><Relationship Id=\"p\" Type=\"{kind}\" Target=\"more/part.xml\"/></Relationships>");
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &more).into_bytes());
    q.set("word/comments.xml", b"<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:comment w:id=\"0\" w:author=\"A\"><w:p><w:r><w:t>hm</w:t></w:r></w:p></w:comment></w:comments>".to_vec());
    q.set("word/more/part.xml", x.as_bytes().to_vec());
    q.write().unwrap()
}

#[test]
fn what_an_equation_loses_is_said() {
    let boxed = |pr: &str| format!("<w:p><m:oMath><m:borderBox>{pr}<m:e><m:r><m:t>x</m:t></m:r></m:e></m:borderBox></m:oMath></w:p>");
    assert_eq!(said(&boxed("")), ["Los marcos de las ecuaciones se guardan en ODT, pero LibreOffice no los enseña."]);
    assert_eq!(said(&boxed("<m:borderBoxPr><m:hideTop m:val=\"0\"/></m:borderBoxPr>")).len(), 1);
    for pr in ["hideTop", "strikeBLTR"] {
        assert_eq!(said(&boxed(&format!("<m:borderBoxPr><m:{pr} m:val=\"1\"/></m:borderBoxPr>"))), ["Los tachados y los marcos incompletos de las ecuaciones se guardan en ODT como un marco entero."]);
    }
    let matrix = |side: &str| format!("<w:p><m:oMath><m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val=\"1\"/><m:mcJc m:val=\"{side}\"/></m:mcPr></m:mc></m:mcs></m:mPr><m:mr><m:e><m:r><m:t>x</m:t></m:r></m:e></m:mr></m:m></m:oMath></w:p>");
    assert_eq!(said(&matrix("left")), ["La alineación de las columnas de las matrices no se guarda en ODT."]);
    assert!(said(&matrix("center")).is_empty());
}

#[test]
fn what_old_forms_tags_and_moves_lose_is_said() {
    let form = |x: &str| format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"T\"/>{x}<w:helpText w:type=\"text\" w:val=\"Help\"/><w:textInput/></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>a</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>");
    assert!(said(&form("<w:enabled/><w:calcOnExit w:val=\"0\"/>")).is_empty());
    for x in ["<w:enabled w:val=\"0\"/>", "<w:entryMacro w:val=\"M\"/>", "<w:statusText w:type=\"text\" w:val=\"S\"/>", "<w:calcOnExit/>"] {
        assert_eq!(said(&form(x)), ["Las macros, los textos de la barra de estado y otras opciones de los campos de formulario antiguos no se guardan en ODT."], "{x}");
    }
    let r = "<w:r><w:t>a</w:t></w:r>";
    for t in ["smartTag", "customXml"] {
        assert_eq!(said(&format!("<w:p><w:{t} w:uri=\"u\" w:element=\"e\">{r}</w:{t}></w:p>")), ["Las etiquetas XML y las etiquetas inteligentes puestas en el texto no se guardan en ODT, solo lo que tienen dentro."]);
    }
    let moved = |k: &str, r: &str| format!("<w:{k} w:id=\"1\" w:author=\"A\" w:date=\"2026-01-01T00:00:00Z\">{r}</w:{k}>");
    let v = said(&format!("<w:p>{}</w:p><w:p>{}</w:p>", moved("moveFrom", "<w:r><w:delText>a</w:delText></w:r>"), moved("moveTo", r)));
    assert_eq!(v, ["El texto movido con el control de cambios se guarda en ODT como eliminado de un sitio e insertado en otro."]);
}

#[test]
fn reactions_and_building_blocks_are_said() {
    let reaction = "http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible";
    let ext = |x: &str| format!("<e:commentsExtensible xmlns:e=\"http://schemas.microsoft.com/office/word/2018/wordml/cex\"><e:commentExtensible e:durableId=\"1\" e:dateUtc=\"2026-01-01T00:00:00Z\">{x}</e:commentExtensible></e:commentsExtensible>");
    let one = "<e:extLst><x xmlns:cr=\"http://schemas.microsoft.com/office/comments/2020/reactions\"><cr:reactions><cr:reaction reactionType=\"1\"><cr:reactionInfo dateUtc=\"2026-01-01T00:00:00Z\"/></cr:reaction></cr:reactions></x></e:extLst>";
    assert!(from_docx(&with_part(reaction, &ext(""))).unwrap().warnings.is_empty());
    assert_eq!(from_docx(&with_part(reaction, &ext(one))).unwrap().warnings, ["Las reacciones a los comentarios no se guardan en ODT."]);
    let glossary = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/glossaryDocument";
    let parts = |kind: &str| format!("<w:glossaryDocument xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:docParts><w:docPart><w:docPartPr><w:name w:val=\"Sign\"/><w:types><w:type w:val=\"{kind}\"/></w:types></w:docPartPr><w:docPartBody><w:p/></w:docPartBody></w:docPart></w:docParts></w:glossaryDocument>");
    // The hints of the content controls are not anybody's.
    assert!(from_docx(&with_part(glossary, &parts("bbPlcHdr"))).unwrap().warnings.is_empty());
    assert_eq!(from_docx(&with_part(glossary, &parts("normal"))).unwrap().warnings, ["Los bloques de texto guardados con el documento (Autotexto y elementos rápidos) no se guardan en ODT."]);
}

/// The number of an entry in italics, the pages of a bookmark or a text instead of it.
#[test]
fn an_index_entry_keeps_what_word_says_of_it() {
    let x = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> XE \"Rome:Forum\" \\i \\t \"See Italy\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:r><w:t>a</w:t></w:r></w:p>";
    let c = from_docx(&docx(x, "", "", "", "")).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let back = part(&to_docx(&c.bytes).unwrap().bytes, "word/document.xml").replace("&quot;", "\"");
    assert!(back.contains("XE \"Rome:Forum\" \\i \\t \"See Italy\""), "{back}");
}

#[test]
fn ink_is_said() {
    let ink = "<w:p><w:r><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:wpi=\"http://schemas.microsoft.com/office/word/2010/wordprocessingInk\" Requires=\"wpi\"><w:drawing><wp:inline><wp:extent cx=\"635000\" cy=\"254000\"/><wp:docPr id=\"1\" name=\"I\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingInk\"><w14:contentPart xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" r:id=\"rId90\"/></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent></w:r></w:p>";
    let v = said(ink);
    assert!(v.iter().any(|w| w == "La tinta se guarda en ODT como una imagen: allí ya no se puede cambiar."), "{v:?}");
}

/// What an ODT keeps for Word and an RTF does not: it was said that the RTF kept it.
#[test]
fn an_rtf_says_what_it_loses() {
    let rtf = |body: &str| to_rtf(&docx(body, "", "", "", ""), &mut |_, _| None).unwrap();
    let cell = |x: &str, row: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr>{row}<w:tc><w:tcPr>{x}</w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>");
    for (body, what) in [
        (cell("<w:tcBorders><w:tl2br w:val=\"single\" w:sz=\"4\"/></w:tcBorders>", ""), "Las diagonales de las celdas no se guardan en RTF."),
        (cell("", "<w:trPr><w:hidden/></w:trPr>"), "Las filas ocultas de las tablas se ven en RTF."),
        ("<w:p><w:r><w:rPr><w:fitText w:val=\"900\"/></w:rPr><w:t>a</w:t></w:r></w:p>".into(), "El texto ajustado a un ancho se guarda en RTF con su ancho normal."),
        ("<w:p><w:pPr><w:mirrorIndents/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>".into(), "Las sangrías que cambian de lado en las páginas pares se guardan en RTF como las de las impares."),
    ] {
        assert_eq!(rtf(&body).warnings, [what], "{body}");
    }
    // This it does have.
    let c = rtf(&cell("<w:tcBorders><w:top w:val=\"triple\" w:sz=\"12\"/></w:tcBorders>", ""));
    assert!(c.warnings.is_empty() && String::from_utf8_lossy(&c.bytes).contains("\\brdrtriple"), "{:?}", c.warnings);
    let x = "<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>";
    let mut q = ooxml::Package::from_bytes(with_part("http://schemas.microsoft.com/office/2011/relationships/commentsExtended", x)).unwrap();
    q.set("word/comments.xml", b"<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:comment w:id=\"0\" w:author=\"A\"><w:p w14:paraId=\"00000001\"><w:r><w:t>hm</w:t></w:r></w:p></w:comment></w:comments>".to_vec());
    for (done, said) in [(0, 0), (1, 1)] {
        q.set("word/more/part.xml", format!("<w15:commentsEx xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\"><w15:commentEx w15:paraId=\"00000001\" w15:done=\"{done}\"/></w15:commentsEx>").into_bytes());
        let w = to_rtf(&q.write().unwrap(), &mut |_, _| None).unwrap().warnings;
        assert_eq!(w.iter().filter(|w| w.contains("comentarios sueltos")).count(), said, "{w:?}");
    }
}

/// What only LibreOffice has: it went with nothing said.
#[test]
fn what_only_a_text_of_libreoffice_has_is_said() {
    let said = |body: &str| to_docx(&super::tests::odt("", "", body, "")).unwrap().warnings;
    assert!(said("<text:p>a</text:p>").is_empty());
    for (body, what) in [
        ("<text:p><text:execute-macro text:name=\"Standard.M.a\">m</text:execute-macro></text:p>", crate::left_behind::MACRO),
        ("<text:p><text:dde-connection text:connection-name=\"q\">m</text:dde-connection></text:p>", crate::left_behind::DDE),
        ("<text:p>a<draw:frame svg:width=\"2cm\" svg:height=\"1cm\"><draw:floating-frame xlink:href=\"a.html\"/></draw:frame></text:p>", crate::left_behind::PAGES),
        ("<text:p>a<draw:frame svg:width=\"2cm\" svg:height=\"1cm\"><draw:plugin xlink:href=\"a.mp4\"/></draw:frame></text:p>", crate::left_behind::FILMS),
    ] {
        assert_eq!(said(body), [what], "{body}");
    }
}
