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
