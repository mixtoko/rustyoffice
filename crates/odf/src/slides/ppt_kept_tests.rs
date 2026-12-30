//! What only PowerPoint says goes to an ODP and comes back, and nothing that is not known goes with it.
use super::super::{from_pptx, to_pptx};
use super::*;
use presentation::edit::Editor;

const SLIDE: &str = "ppt/slides/slide1.xml";
/// A presentation with that on its slide, and its relationships.
fn deck(objects: &str, rels: &str, change: impl Fn(&str, String) -> String) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    for n in [SLIDE, "ppt/slides/_rels/slide1.xml.rels", "ppt/presentation.xml", "ppt/presProps.xml", "ppt/slideMasters/slideMaster1.xml"] {
        let x = String::from_utf8(q.part(n).unwrap()).unwrap();
        let x = x.replacen("</p:spTree>", &format!("{}</p:spTree>", if n == SLIDE { objects } else { "" }), 1);
        let x = if n.ends_with(".rels") { x.replacen("</Relationships>", &format!("{rels}</Relationships>"), 1) } else { x };
        q.set(n, change(n, x).into_bytes());
    }
    q.write().unwrap()
}
fn shape(cnv: &str, sp: &str, body: &str, text: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\">{cnv}</p:cNvPr><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{sp}</p:spPr><p:txBody><a:bodyPr{body}/><a:lstStyle/>{text}</p:txBody></p:sp>")
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap_or_default()).unwrap()
}
/// Its ODP, and what comes back from it.
fn both(b: &[u8]) -> (String, Vec<u8>) {
    let o = from_pptx(b).unwrap().bytes;
    (part(&o, "content.xml"), to_pptx(&o).unwrap().bytes)
}
/// An ODP with something else in the place of what it says of PowerPoint.
fn saying(o: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(o.to_vec()).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(x.contains(from), "{from}: {x}");
    q.set("content.xml", x.replace(from, to).into_bytes());
    q.write().unwrap()
}

#[test]
fn letters_and_paragraphs_keep_what_only_powerpoint_says() {
    let stops = "<a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>";
    let run = |a: &str, x: &str| format!("<a:r><a:rPr lang=\"es-ES\"{a}>{x}</a:rPr><a:t>uno</a:t></a:r>");
    let text = format!(
        "<a:p><a:pPr algn=\"dist\" fontAlgn=\"ctr\" defTabSz=\"504000\"><a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"hebrew2Minus\"/></a:pPr>{}{}{}<a:fld id=\"{{0C1E7B52-6D0A-4B7E-9C5B-3A0D6E2F9B14}}\" type=\"footer\"><a:rPr/><a:t>pie</a:t></a:fld></a:p>",
        run(" kern=\"1200\" u=\"sng\"", "<a:uLn w=\"9525\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:uLn><a:sym typeface=\"Wingdings\"/>"),
        run(" altLang=\"en-US\"", &format!("<a:gradFill>{stops}<a:lin ang=\"0\" scaled=\"0\"/></a:gradFill><a:ea typeface=\"MS Gothic\"/>")),
        run("", "<a:hlinkMouseOver r:id=\"\" action=\"ppaction://hlinkshowjump?jump=nextslide\"/>"),
    );
    let (_, p) = both(&deck(&shape("", "", " vertOverflow=\"clip\" spcFirstLastPara=\"1\"", &text), "", |_, x| x));
    let s = part(&p, SLIDE);
    for k in [
        "algn=\"dist\"", "fontAlgn=\"ctr\"", "defTabSz=\"504000\"", "<a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"hebrew2Minus\"/>", " kern=\"1200\"", "<a:uLn w=\"9525\">", "<a:sym typeface=\"Wingdings\"/>", " altLang=\"en-US\"", "<a:gradFill><a:gsLst>", "<a:ea typeface=\"MS Gothic\"/>",
        "<a:hlinkMouseOver r:id=\"\" action=\"ppaction://hlinkshowjump?jump=nextslide\"/>", " type=\"footer\">", " vertOverflow=\"clip\"", " spcFirstLastPara=\"1\"",
    ] {
        assert!(s.contains(k), "{k}: {s}");
    }
    assert!(!s.contains("ro:to") && !s.contains("ro:fld") && s.matches("<a:ea ").count() == s.matches("<a:cs ").count(), "{s}");
}

#[test]
fn shapes_keep_what_only_powerpoint_says() {
    let ln = "<a:ln w=\"50000\" cmpd=\"tri\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:headEnd type=\"triangle\" w=\"lg\" len=\"sm\"/></a:ln>";
    let fx = "<a:effectLst><a:innerShdw blurRad=\"63500\"><a:srgbClr val=\"000000\"/></a:innerShdw></a:effectLst><a:sp3d prstMaterial=\"metal\"><a:bevelT w=\"63500\"/></a:sp3d>";
    let theme = "<a:solidFill><a:schemeClr val=\"accent1\"><a:shade val=\"50000\"/></a:schemeClr></a:solidFill>";
    let first = shape("<a:hlinkHover r:id=\"\" action=\"ppaction://hlinkshowjump?jump=lastslide\"/>", &format!("{theme}{ln}{fx}"), "", "<a:p/>").replace("<p:cNvSpPr/>", "<p:cNvSpPr><a:spLocks noTextEdit=\"1\"/></p:cNvSpPr>");
    let (_, p) = both(&deck(&first, "", |_, x| x));
    let s = part(&p, SLIDE);
    for k in ["cmpd=\"tri\"", "w=\"lg\"", "len=\"sm\"", "<a:innerShdw blurRad=\"63500\">", "<a:bevelT w=\"63500\"/>", theme, "noTextEdit=\"1\"", "<a:hlinkHover r:id=\"\" action=\"ppaction://hlinkshowjump?jump=lastslide\"/>"] {
        assert!(s.contains(k), "{k}: {s}");
    }
    // Neither the text that it shows nor how it does it take it away.
    let s = shape("<a:hlinkHover r:id=\"\" action=\"ppaction://hlinkshowjump?jump=lastslide\" tooltip=\"Go\" highlightClick=\"1\"/>", "", "", "<a:p/>");
    let (_, p) = both(&deck(&s, "", |_, x| x));
    assert!(part(&p, SLIDE).contains("<a:hlinkHover r:id=\"\" action=\"ppaction://hlinkshowjump?jump=lastslide\" tooltip=\"Go\"/>"), "{}", part(&p, SLIDE));
    let s = part(&both(&deck(&first, "", |_, x| x)).1, SLIDE);
    // In the order they have in the file.
    let at = |k: &str| s.rfind(k).unwrap();
    assert!(at("<a:prstGeom") < at(theme) && at(theme) < at("<a:ln w=\"") && at("<a:ln w=\"") < at("<a:innerShdw") && at("<a:innerShdw") < at("<a:sp3d"), "{s}");
}

#[test]
fn the_document_keeps_its_settings() {
    let b = deck("", "", |n, x| match n {
        "ppt/presentation.xml" => x.replacen("<p:presentation ", "<p:presentation showSpecialPlsOnTitleSld=\"0\" ", 1),
        "ppt/presProps.xml" => {
            let at = x.find("<p:presentationPr").unwrap();
            let end = at + x[at..].find('>').unwrap();
            format!("{}{}><p:showPr><p:present/><p:penClr><a:srgbClr val=\"00FF00\"/></p:penClr></p:showPr><p:clrMru><a:srgbClr val=\"123456\"/></p:clrMru></p:presentationPr>", &x[..at], x[at..end].trim_end_matches('/'))
        }
        "ppt/slideMasters/slideMaster1.xml" => x.replacen("<p:txStyles>", "<p:hf hdr=\"0\" dt=\"0\"/><p:txStyles>", 1),
        SLIDE => x.replacen("<p:sld ", "<p:sld showMasterPhAnim=\"0\" ", 1),
        _ => x,
    });
    let (_, p) = both(&b);
    for (n, k) in [("ppt/presentation.xml", " showSpecialPlsOnTitleSld=\"0\""), ("ppt/presProps.xml", "<p:penClr><a:srgbClr val=\"00FF00\"/></p:penClr></p:showPr><p:clrMru>"), ("ppt/slideMasters/slideMaster1.xml", "<p:hf hdr=\"0\" dt=\"0\"/><p:txStyles>"), (SLIDE, " showMasterPhAnim=\"0\"")] {
        assert!(part(&p, n).contains(k), "{k}: {}", part(&p, n));
    }
}

#[test]
fn clicks_of_powerpoint_come_back_and_run_nothing() {
    let rel = "<Relationship Id=\"rId77\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"calc.exe\" TargetMode=\"External\"/>";
    for (link, back) in [
        ("<a:hlinkClick r:id=\"\" action=\"ppaction://macro?name=Mi &amp; macro\"/>", "action=\"ppaction://macro?name=Mi &amp; macro\"/>"),
        ("<a:hlinkClick r:id=\"rId77\" action=\"ppaction://program\" tooltip=\"Calcular\"/>", "action=\"ppaction://program\" tooltip=\"Calcular\"/>"),
        ("<a:hlinkClick r:id=\"\" action=\"ppaction://hlinkshowjump?jump=nextslide\" highlightClick=\"1\" history=\"0\"/>", "jump=nextslide\" highlightClick=\"1\" history=\"0\"/>"),
    ] {
        let (o, p) = both(&deck(&shape(link, "", "", "<a:p/>"), rel, |_, x| x));
        assert!(!o.contains("presentation:action=\"execute\""), "{o}");
        let s = part(&p, SLIDE);
        assert!(s.contains(back), "{back}: {s}\n{o}");
        assert_eq!(part(&p, "ppt/slides/_rels/slide1.xml.rels").contains("Target=\"calc.exe\" TargetMode=\"External\""), link.contains("program"));
    }
}

/// An ODP can say anything there.
#[test]
fn what_is_not_known_does_not_go_in() {
    let s = shape("", "", " vertOverflow=\"clip\"", "<a:p><a:r><a:rPr kern=\"1200\"/><a:t>uno</a:t></a:r></a:p>");
    let o = from_pptx(&deck(&s, "", |_, x| x)).unwrap().bytes;
    let x = part(&o, "content.xml");
    let of = |k: &str| {
        let a = x.match_indices("ro:ppt=\"").map(|a| a.0 + 8).map(|a| &x[a..a + x[a..].find('"').unwrap()]).find(|v| v.starts_with(k)).unwrap();
        a.to_string()
    };
    let (letters, whole) = (of("&lt;a:rPr"), of("&lt;p:sp"));
    let long = format!("&lt;a:rPr kern=&quot;{}&quot;/>", "9".repeat(5000));
    let deep = format!("&lt;a:rPr>{}{}&lt;/a:rPr>", "&lt;a:ln>".repeat(200), "&lt;/a:ln>".repeat(200));
    for bad in [
        "&lt;a:rPr", "&lt;a:rPr/>&lt;a:evil/>", "&lt;p:sp>&lt;p:nvSpPr/>&lt;/p:sp>", "&lt;a:rPr onclick=&quot;x&quot; r:id=&quot;rId1&quot;/>", "&lt;a:rPr>&lt;a:evil/>&lt;/a:rPr>", "&lt;a:rPr>&lt;a:ln>&lt;a:solidFill r:embed=&quot;evil&quot;/>&lt;/a:ln>&lt;/a:rPr>",
        "&lt;a:rPr ro:fld=&quot;evil x&quot;/>", "&lt;a:rPr>&lt;a:hlinkMouseOver ro:to=&quot;javascript:evil&quot;/>&lt;/a:rPr>", &long, &deep, "", "&lt;!DOCTYPE evil>",
    ] {
        let p = to_pptx(&saying(&o, &letters, bad)).unwrap().bytes;
        let s = part(&p, SLIDE);
        assert!(Node::read(s.as_bytes()).is_ok() && s.contains("uno") && !s.contains("evil") && !s.contains("9999999999") && !s.contains("onclick"), "{bad}: {s}");
        let p = to_pptx(&saying(&o, &whole, bad)).unwrap().bytes;
        assert!(Node::read(part(&p, SLIDE).as_bytes()).is_ok());
    }
    // Nor what is of another kind of object.
    let p = to_pptx(&saying(&o, &whole, "&lt;p:pic>&lt;p:style>&lt;a:lnRef idx=&quot;2&quot;/>&lt;/p:style>&lt;/p:pic>")).unwrap().bytes;
    assert!(!part(&p, SLIDE).contains("p:style"));
}

#[test]
fn pieces_go_in_their_place() {
    let put = |rule: &Rule, own: &str, s: &str| {
        let mut o = format!("<x/>{s}");
        put(rule, &Some(own.into()), 4, &mut o, &mut |_| None);
        o
    };
    // One of each kind of fill, between the line and the font.
    assert_eq!(put(&LETTERS, "<a:rPr kern=\"0\"><a:pattFill prst=\"pct5\"/><a:sym typeface=\"S\"/></a:rPr>", "<a:defRPr sz=\"100\"><a:ln/><a:solidFill/><a:latin typeface=\"L\"/></a:defRPr>"), "<x/><a:defRPr sz=\"100\" kern=\"0\"><a:ln/><a:pattFill prst=\"pct5\"/><a:latin typeface=\"L\"/><a:sym typeface=\"S\"/></a:defRPr>");
    assert_eq!(put(&PARAGRAPH, "<a:pPr algn=\"dist\"><a:buAutoNum type=\"hebrew2Minus\"/></a:pPr>", "<a:pPr algn=\"just\"/>"), "<x/><a:pPr algn=\"dist\"/>");
    let mut own: Own = Some("<a:rPr kern=\"0\"/>".into());
    join(&LETTERS, &mut own, &Some("<a:rPr kern=\"1200\" altLang=\"en-US\"/>".into()));
    assert_eq!(own.as_deref(), Some("<a:rPr kern=\"0\" altLang=\"en-US\"/>"));
}
