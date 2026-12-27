use super::*;
use document::{Align, Block, Document, Paragraph, RunContent, Table, UnionV};

fn read(s: &str) -> (Document, Vec<String>) {
    let c = to_docx(s.as_bytes()).unwrap();
    let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    (Document::read(&mut q, &part, &n, &mut Default::default()).unwrap(), c.warnings)
}
fn blocks(d: &Document) -> Vec<&Block> {
    d.sections.iter().flat_map(|s| &s.blocks).collect()
}
fn paragraphs(d: &Document) -> Vec<&Paragraph> {
    blocks(d).into_iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect()
}
fn table(d: &Document) -> &Table {
    blocks(d).into_iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap()
}
fn texts(d: &Document) -> Vec<String> {
    paragraphs(d).iter().map(|p| p.text()).collect()
}
fn cell(t: &Table, f: usize, c: usize) -> String {
    let mut o = String::new();
    document::paragraphs(&t.rows[f].cells[c].blocks, &mut |p| {
        o.push_str(&p.text());
        o.push('|');
    });
    o
}

#[test]
fn text_in_every_encoding() {
    let (d, w) = read(r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}{\f1\fcharset204 Arial Cyr;}{\f2\fcharset2 Symbol;}}\uc1 a\'f1o \u8364?\u-10179?\u-8704? \{x\}\~y\emdash\par\f1\'cf\'f0\par\f2\'b7\par\f0\uc2\u26085\'93\'fa.\par}");
    assert_eq!(texts(&d), ["año €😀 {x}\u{a0}y—", "Пр", "•", "日."]);
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn formats_and_styles_say_only_what_differs() {
    let s = r"{\rtf1\deff1{\fonttbl{\f0 Arial;}{\f1 Georgia;}}{\colortbl;\red255\green0\blue0;}{\stylesheet{\ql\fs22\f1 \snext0 Normal;}{\s1\sb240\keepn\b\fs32\f0 \sbasedon0\snext0 heading 1;}}\pard\plain\s1\sb240\keepn\b\fs32\f0 T\'edtulo\par\pard\plain\qj\li720\fi-360\sl360\slmult1\fs22 uno {\b\i dos}{\cf1\ul tres}{\super 2}\b0\par}";
    let (d, _) = read(s);
    let p = paragraphs(&d);
    assert_eq!((p[0].prop.outline, p[0].chunks[0].prop.bold, p[0].chunks[0].prop.size), (Some(0), true, 16.));
    assert_eq!(&*p[0].chunks[0].prop.font, "Arial");
    assert_eq!((p[1].prop.align, p[1].prop.left, p[1].prop.first_line), (Align::Justified, 36., -18.));
    let r: Vec<_> = p[1].chunks.iter().map(|t| (t.prop.bold, t.prop.italic, t.prop.underline.is_some(), t.prop.color, t.prop.position)).collect();
    assert_eq!(r[0], (false, false, false, None, 0));
    assert_eq!(r[1], (true, true, false, None, 0));
    assert_eq!(r[2], (false, false, true, Some(0xFF0000), 0));
    assert!(r[3].4 > 0);
    assert_eq!(&*p[1].chunks[0].prop.font, "Georgia", "the default font");
}

#[test]
fn tables_merged_and_nested() {
    let s = r"{\rtf1{\colortbl;\red255\green255\blue0;}\pard antes\par
\trowd\trgaph100\trhdr\clvmgf\clbrdrt\brdrs\brdrw20\cellx2000\clcbpat1\cellx4000\cellx6000\pard\intbl a\cell b\par b2\cell c\cell\row
\trowd\trgaph100\clvmrg\cellx2000\cellx6000\pard\intbl\cell ancha\cell\row
\pard\intbl x\cell {\pard\intbl\itap2 n1\nestcell n2\nestcell{\*\nesttableprops\trowd\cellx1000\cellx2000\nestrow}{\nonesttables\par}}\pard\intbl fin\cell\row
\pard despu\'e9s\par}";
    let (d, _) = read(s);
    assert_eq!(texts(&d), ["antes", "después"]);
    let t = table(&d);
    assert_eq!(t.rows.len(), 3);
    assert!(t.rows[0].header);
    assert_eq!((cell(t, 0, 0), cell(t, 0, 1), cell(t, 1, 1)), ("a|".into(), "b|b2|".into(), "ancha|".into()));
    assert_eq!((t.rows[0].cells[0].union, t.rows[1].cells[0].union), (UnionV::Start, UnionV::Continue));
    assert_eq!((t.rows[1].cells[1].columns, t.rows[0].cells[1].background), (2, Some(0xFFFF00)));
    let inside = t.rows[2].cells[1].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
    assert_eq!((inside.rows.len(), cell(inside, 0, 1)), (1, "n2|".into()));
    assert_eq!(cell(t, 2, 1), "n1|n2|fin|");
}

#[test]
fn lists_new_and_old() {
    let s = r"{\rtf1{\fonttbl{\f0 Arial;}{\f3\fcharset2 Symbol;}}{\*\listtable{\list{\listlevel\levelnfc0\levelstartat3{\leveltext\'02\'00.;}{\levelnumbers\'01;}\fi-360\li720}{\listlevel\levelnfc4\levelstartat1{\leveltext\'04\'00.\'01);}{\levelnumbers\'01\'03;}\li1440\fi-360}\listid77}}{\*\listoverridetable{\listoverride\listid77\listoverridecount0\ls1}}
{\listtext 3.\tab}\pard\ls1\fi-360\li720 uno\par{\listtext 4.\tab}dos\par\pard\ls1\ilvl1 sub\par
\pard{\pntext\f3\'b7\tab}{\*\pn\pnlvlblt\pnf3\pnindent0{\pntxtb\'b7}}\fi-200\li300 punto\par{\pntext\f3\'b7\tab}otro\par\pard no\par}";
    let (d, _) = read(s);
    let marks: Vec<_> = paragraphs(&d).iter().map(|p| (p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default(), p.text())).collect();
    let marks: Vec<(&str, &str)> = marks.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(marks, [("3.", "uno"), ("4.", "dos"), ("4.a)", "sub"), ("•", "punto"), ("•", "otro"), ("", "no")]);
    assert_eq!(paragraphs(&d)[3].prop.left, 15.);
}

#[test]
fn sections_headers_notes_and_fields() {
    let s = r#"{\rtf1\paperw11906\paperh16838\margl1000\margr1100\margt1200\margb1300{\header\pard cabeza {\field{\*\fldinst PAGE}{\fldrslt 1}}\par}{\footer pie\par}
uno{\super\chftn}{\footnote\pard\plain{\super\chftn} la nota\par}\par \sect\sectd\sbknone\cols2\colsx300 {\field{\*\fldinst{HYPERLINK "https://a.es/"}}{\fldrslt{\ul enlace}}}\par}"#;
    let (d, _) = read(s);
    assert_eq!(d.sections.len(), 2);
    let a = &d.sections[0];
    assert_eq!((a.width.round(), a.margin), (595., [60., 55., 65., 50.]));
    assert_eq!((d.sections[1].columns, d.sections[1].blocks.len()), (2, 1));
    assert_eq!(a.blocks.len(), 1, "no empty paragraph for the section");
    let h: String = a.headers.iter().flatten().flat_map(|z| z.iter()).filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
    assert!(h.starts_with("cabeza "), "{h}");
    assert!(a.headers.iter().flatten().flat_map(|z| z.iter()).any(|b| matches!(b, Block::Paragraph(p) if p.chunks.iter().any(|c| matches!(c.content, RunContent::PageNum)))));
    assert_eq!(d.notes.len(), 1);
    let mut n = String::new();
    document::paragraphs(&d.notes[0].blocks, &mut |p| n.push_str(&p.text()));
    assert_eq!(n, "1 la nota");
    let p = paragraphs(&d);
    assert_eq!(p[1].chunks[0].prop.link.as_deref(), Some("https://a.es/"));
    // LibreOffice puts the endnotes of an RTF on a page of their own.
    assert!(d.endnotes_apart);
}

#[test]
fn pictures_changes_and_text_boxes() {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::new(4, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let hex: String = png.into_inner().iter().map(|b| format!("{b:02x}")).collect();
    let s = format!(
        r"{{\rtf1{{\*\revtbl{{Unknown;}}{{Ana;}}}}a{{\*\shppict{{\pict\picwgoal1440\pichgoal720\pngblip {hex}}}}}{{\nonshppict{{\pict\wmetafile8 00}}}}\par quedan {{\deleted\revauthdel1 fuera}}{{\revised\revauth1 nuevas}}\par{{\shp{{\*\shpinst\shpleft0{{\sp{{\sn x}}{{\sv 1}}}}{{\shptxt \pard en la caja\par}}}}{{\shprslt no}}}}fin\par}}"
    );
    let (d, w) = read(&s);
    assert!(w.is_empty(), "{w:?}");
    let p = paragraphs(&d);
    assert_eq!(p[0].chunks.len(), 2, "one picture, not its copy");
    assert!(d.has_changes);
    assert_eq!(texts(&d)[2..], ["fin"]);
    let x = xml(&s);
    assert!(x.contains("<wps:txbx><w:txbxContent>") && x.contains("en la caja"));
}

fn xml(s: &str) -> String {
    let mut q = ooxml::Package::from_bytes(to_docx(s.as_bytes()).unwrap().bytes).unwrap();
    String::from_utf8(q.part("word/document.xml").unwrap()).unwrap()
}
#[test]
fn floating_shapes_keep_their_place() {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::new(4, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let hex: String = png.into_inner().iter().map(|b| format!("{b:02x}")).collect();
    let place = r"\*\shpinst\shpleft1440\shptop0\shpright2880\shpbottom720\shpwr3\shpfblwtxt1\shpbxpage\shpbypara";
    // A picture behind the text, a box with a fill and a turned figure.
    let x = xml(&format!(r"{{\rtf1 a{{\shp{{{place}{{\sp{{\sn shapeType}}{{\sv 75}}}}{{\sp{{\sn pib}}{{\sv {{\pict\pngblip {hex}}}}}}}}}{{\shprslt{{\pict\pngblip {hex}}}}}}}b\par}}"));
    assert_eq!((x.matches("<wp:anchor").count(), x.matches("<wp:inline").count()), (1, 0), "{x}");
    for s in ["behindDoc=\"1\"", "relativeFrom=\"page\"><wp:posOffset>914400<", "relativeFrom=\"paragraph\"><wp:posOffset>0<", "<wp:extent cx=\"914400\" cy=\"457200\"/>", "<wp:wrapNone/>", "r:embed=\"media1\""] {
        assert!(x.contains(s), "{s}: {x}");
    }
    let x = xml(&format!(r"{{\rtf1{{\shp{{{place}{{\sp{{\sn shapeType}}{{\sv 202}}}}{{\sp{{\sn fillColor}}{{\sv 255}}}}{{\sp{{\sn fLine}}{{\sv 0}}}}{{\sp{{\sn posh}}{{\sv 2}}}}{{\shptxt caja\par}}}}}}\par}}"));
    for s in ["FF0000", "<a:ln><a:noFill/></a:ln>", "<wp:align>center</wp:align>", "caja"] {
        assert!(x.contains(s), "{s}: {x}");
    }
    // A group is one, with what it has inside in its units.
    let x = xml(&format!(r"{{\rtf1{{\shpgrp{{{place}{{\sp{{\sn groupLeft}}{{\sv 0}}}}{{\sp{{\sn groupTop}}{{\sv 0}}}}{{\sp{{\sn groupRight}}{{\sv 100}}}}{{\sp{{\sn groupBottom}}{{\sv 100}}}}{{\shp{{\*\shpinst{{\sp{{\sn shapeType}}{{\sv 3}}}}{{\sp{{\sn relLeft}}{{\sv 50}}}}{{\sp{{\sn relTop}}{{\sv 0}}}}{{\sp{{\sn relRight}}{{\sv 100}}}}{{\sp{{\sn relBottom}}{{\sv 50}}}}}}}}}}}}\par}}"));
    for s in ["prst=\"ellipse\"", "<wp:posOffset>914400<", "<wp:extent cx=\"914400\" cy=\"457200\"/>", "behindDoc=\"1\"", "<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"63500\" cy=\"63500\"/>", "<a:off x=\"31750\" y=\"0\"/><a:ext cx=\"31750\" cy=\"31750\"/>"] {
        assert!(x.contains(s), "{s}: {x}");
    }
}

/// Groups inside groups, turned and hidden shapes, and what they are called.
#[test]
fn groups_are_groups() {
    let sp = |v: &[(&str, &str)]| v.iter().map(|(n, v)| format!(r"{{\sp{{\sn {n}}}{{\sv {v}}}}}")).collect::<String>();
    let rel = |r: [i32; 4]| sp(&[("relLeft", &r[0].to_string()), ("relTop", &r[1].to_string()), ("relRight", &r[2].to_string()), ("relBottom", &r[3].to_string())]);
    let units = |r: [i32; 4]| sp(&[("groupLeft", &r[0].to_string()), ("groupTop", &r[1].to_string()), ("groupRight", &r[2].to_string()), ("groupBottom", &r[3].to_string())]);
    let shp = |x: String| format!(r"{{\shp{{\*\shpinst{x}}}}}");
    let text = r"{\shptxt dentro\par}";
    let a = shp(rel([0, 0, 1000, 2000]) + &sp(&[("shapeType", "202"), ("wzName", "Uno"), ("wzDescription", "a & b")]) + text);
    // On its side, and turned over in the group.
    let b = shp(rel([1000, 0, 3000, 1000]) + &sp(&[("shapeType", "1"), ("rotation", "5898240"), ("fRelFlipH", "1"), ("fRelFlipV", "0")]));
    let c = shp(rel([0, 0, 9, 9]) + &sp(&[("shapeType", "3"), ("fHidden", "1")]));
    let inner = format!(r"{{\shpgrp{{\*\shpinst{}{}{a}{b}{c}}}}}", rel([2000, 0, 4000, 2000]), units([0, 0, 4000, 4000]));
    let empty = r"{\shpgrp{\*\shpinst}}";
    let s = format!(r"{{\rtf1 antes{{\shpgrp{{\*\shpinst\shpleft0\shptop0\shpright4000\shpbottom2000{}{}{inner}{empty}}}}}{empty} despues\par}}", units([0, 0, 4000, 2000]), sp(&[("wzName", "Todo")]));
    let x = xml(&s);
    assert_eq!(["<wp:anchor", "<wpg:wgp", "<wpg:grpSp>", "<wps:wsp"].map(|k| x.matches(k).count()), [1, 1, 1, 2], "{x}");
    for k in [r#"name="Todo""#, r#"name="Uno" descr="a &amp; b""#, r#"<a:off x="1270000" y="0"/><a:ext cx="1270000" cy="1270000"/><a:chOff x="0" y="0"/><a:chExt cx="2540000" cy="2540000"/>"#, r#"<a:xfrm rot="5400000" flipH="1"><a:off x="952500" y="-317500"/><a:ext cx="635000" cy="1270000"/>"#] {
        assert!(x.contains(k), "{k}: {x}");
    }
    assert!(x.find("antes").unwrap() < x.find("<wpg:wgp").unwrap() && x.find("</wpg:wgp>").unwrap() < x.find("despues").unwrap());
    assert!(losses(s.as_bytes()).is_empty());
    // The units it does not say are those of its place.
    let x = xml(&format!(r"{{\rtf1{{\shpgrp{{\*\shpinst\shpleft100\shptop100\shpright1100\shpbottom1100{}}}}}\par}}", shp(r"\shpleft100\shptop100\shpright600\shpbottom600".to_string() + &sp(&[("shapeType", "1")]))));
    assert!(x.contains(r#"<a:chOff x="63500" y="63500"/><a:chExt cx="635000" cy="635000"/>"#) && x.contains(r#"<a:off x="63500" y="63500"/><a:ext cx="317500" cy="317500"/>"#), "{x}");
    // The largest numbers still fit.
    let x = xml(&format!(r"{{\rtf1{{\shpgrp{{\*\shpinst\shpright900\shpbottom900{}{}}}}}\par}}", units([i32::MIN, 0, i32::MAX, 9]), shp(rel([i32::MIN, 0, i32::MAX, 9]) + &sp(&[("shapeType", "1")]))));
    assert!(x.contains("cx=\"1905000000\"") && x.contains("<wps:wsp"), "{x}");
}

#[test]
fn what_our_own_export_writes_comes_back() {
    use document::edit::{CharFormat, Editor};
    let mut e = Editor::blank();
    let s = e.start();
    let s = e.write((s, s), "Hola {ñ} ", &[]).unwrap();
    e.write(s, "negrita", &[CharFormat::Bold(true)]).unwrap();
    let r = document::rtf::rtf(&e.doc);
    let (d, _) = read(&r);
    assert_eq!(texts(&d), ["Hola {ñ} negrita"]);
    assert!(paragraphs(&d)[0].chunks[1].prop.bold);
    assert_eq!(paragraphs(&d)[0].chunks[0].prop.size, 11.);
}

#[test]
fn broken_input_never_fails() {
    let good = r"{\rtf1{\fonttbl{\f0 A;}}\trowd\cellx100\intbl a\cell\row{\field{\*\fldinst PAGE}{\fldrslt 1}}{\footnote x}{\pict\pngblip 89504e}{\header h}\sect{\*\pn\pnlvlbody}\u-10179?\'f1}";
    for n in 0..good.len() {
        let _ = to_docx(&good.as_bytes()[..n]);
    }
    let deep = format!(r"{{\rtf1{}", r"{\shpgrp{\*\shpinst".repeat(60));
    assert!(to_docx(deep.as_bytes()).is_ok());
    for s in [r"{\rtf1{\shp\sp\sn a\sv b\shptxt c\pict}d}", r"{\rtf1{\shp{\sp{\sn pVertices}{\sv 8;9999;(1,x);;(}}{\sp{\sn shapeType}{\sv -9}}}}", r"{\rtf1{\shp{\shptxt{\shp{\shptxt x}}}}", r"{\rtf1", r"{\rtf1}}}}", r"{\rtf1\cell\row\nestrow\nestcell}", r"{\rtf1\intbl a\row b}", r"{\rtf1\bin99999999 a}", r"{\rtf1\'", r"{\rtf1\u}", r"{\rtf1{\*\listtable{\listlevel{\leveltext\'ff a;}}}\ls9 x}", r"{\rtf1{\footnote{\footnote{\header{\footnote x}}}}}", r"{\rtf1{\shp{\shptxt{\shp{\shptxt{\shp{\shptxt{\shp{\shptxt{\shp{\shptxt{\shp{\shptxt x}}}}}}}}}}}}}"] {
        let c = to_docx(s.as_bytes()).unwrap();
        let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
        let part = q.primary().unwrap();
        q.xml(&part).unwrap();
    }
    let deep = format!("{{\\rtf1{}x{}\\par y}}", "{\\b ".repeat(20_000), "}".repeat(20_000));
    let (d, _) = read(&deep);
    assert_eq!(texts(&d), ["x", "y"]);
    assert!(to_docx(b"hola").is_err());
}

/// Lists written by RustyWriter are lists when read again, not text.
#[test]
fn exported_lists_are_lists() {
    use document::edit::{Editor, ParaFormat};
    let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let level = |l: usize, f: &str, t: &str| format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{f}\"/><w:lvlText w:val=\"{t}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", 1 + l, 720 * (l + 1));
    let numbering = format!(
        "<w:numbering {w}><w:abstractNum w:abstractNumId=\"0\">{}{}{}</w:abstractNum><w:abstractNum w:abstractNumId=\"1\">{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num><w:num w:numId=\"3\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"7\"/></w:lvlOverride></w:num></w:numbering>",
        level(0, "upperRoman", "%1;"), level(1, "lowerLetter", "(%1-%2) ñ"), level(2, "decimal", "%3 €"), level(0, "bullet", "\u{F0B7}")
    );
    let mut e = Editor::blank();
    let s = e.start();
    e.paragraphs_with((s, s), &ParaFormat::List(Some(true))).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let item = |n: usize, l: usize| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr></w:pPr><w:r><w:t>x{n}{l}</w:t></w:r></w:p>");
    let body: String = [(1, 0), (1, 1), (1, 1), (2, 0), (1, 0), (1, 2), (3, 0), (3, 0)].iter().map(|x| item(x.0, x.1)).collect();
    assert!(q.exists("word/numbering.xml"));
    q.set("word/numbering.xml", numbering.into_bytes());
    q.set("word/document.xml", format!("<w:document {w}><w:body>{body}<w:p/><w:sectPr/></w:body></w:document>").into_bytes());
    let e = Editor::from_package(q).unwrap();
    let r = document::rtf::rtf(&e.doc);
    assert_eq!((r.matches("\\listid1}").count(), r.matches("{\\listoverride\\").count(), r.matches("{\\listtext").count()), (1, 3, 8), "{r}");
    let (d, warnings) = read(&r);
    assert!(warnings.is_empty(), "{warnings:?}");
    let marks = |d: &Document| paragraphs(d).iter().map(|p| (p.mark.as_ref().map(|m| m.text.clone()), p.text(), p.prop.num.map(|n| n.1), p.prop.left, p.prop.first_line)).collect::<Vec<_>>();
    assert_eq!(marks(&d)[..8], marks(&e.doc)[..8]);
    assert_eq!(marks(&d)[1].0.as_deref(), Some("(I-b) ñ"));
    // On the clipboard too.
    let c = document::rtf::blocks(&e.doc.sections[0].blocks[..2], e.doc.lists.clone());
    assert_eq!(marks(&read(&c).0)[1].0.as_deref(), Some("(I-b) ñ"));
    if let Some(p) = std::env::var_os("RTF_OUTPUT") {
        std::fs::write(p, r).unwrap();
    }
}

#[test]
fn cell_margins_and_a_title_written_twice() {
    let s = r"{\rtf1\ansi{\info{\upr{\title Hidden}{\*\ud{\title Hidden}}}}{\upr{old}{\*\ud{new}}}\par\trowd\clpadfl3\clpadl40\clpadft3\clpadt108\clpadfr3\clpadr200\cltxbtlr\cellx2000\cellx4000\intbl a\cell b\cell\row\pard c\par}";
    assert_eq!(texts(&read(s).0), ["new", "c"]);
    let mut q = ooxml::Package::from_bytes(to_docx(s.as_bytes()).unwrap().bytes).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let mar = r#"<w:tcMar><w:top w:w="40" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:right w:w="200" w:type="dxa"/></w:tcMar><w:textDirection w:val="btLr"/>"#;
    assert_eq!(x.matches(mar).count(), 1, "{x}");
}

/// As LibreOffice writes a list: the size only in the base style, and the indent of the style and
/// the one of the list added up.
#[test]
fn lists_of_libreoffice_keep_their_size_and_indent() {
    let s = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times;}{\f1 Arial;}}{\stylesheet{\s0\f1\fs20 Normal;}{\s80\sbasedon0\li720\lin720 List Paragraph;}{\s81\sbasedon0\fs24 Big;}}
{\*\listtable{\list\listtemplateid1{\listlevel\levelnfc0\leveljc0\levelstartat1\levelfollow0{\leveltext \'02\'00.;}{\levelnumbers\'01;}\fi-360\li700}\listid1}}{\listoverridetable{\listoverride\listid1\listoverridecount0\ls1}}
\pard\plain \s80\li720\lin720{\listtext\pard\plain 1.\tab}\ilvl0\ls1 \fi-360\li1420\lin1420{\b a}{b}\par
\pard\plain \s80\li720\lin720\ilvl0\ls1 \fi-360\li1420\lin1420\li300\lin300 c\par
\pard\plain \s80\ilvl0\ls1 \li1420\lin1420 d\par
\pard\plain \s81 e\par
\pard\plain \s80\fs30 f\par}";
    let d = read(s).0;
    let v: Vec<_> = paragraphs(&d).iter().map(|p| (p.text(), p.prop.left, p.chunks[0].prop.size)).collect();
    let v: Vec<_> = v.iter().map(|x| (x.0.as_str(), x.1, x.2)).collect();
    assert_eq!(v[..5], [("ab", 35., 10.), ("c", 15., 10.), ("d", 71., 10.), ("e", 0., 12.), ("f", 0., 15.)]);
}

#[test]
fn page_borders_from_the_text_or_the_paper() {
    for (option, from) in [("", "text"), ("\\pgbrdropt32", "page")] {
        let x = xml(&format!(r"{{\rtf1\sectd{option}\pgbrdrt\brdrs\brdrw20\brsp480 a\par}}"));
        assert!(x.contains(&format!("<w:pgBorders w:offsetFrom=\"{from}\"><w:top w:val=\"single\"")), "{x}");
    }
}

#[test]
fn uncommon_looks_margins_and_data() {
    let s = r"{\rtf1\ansi{\info{\title T}{\subject A & b}{\keywords k}{\operator Eva}{\creatim\yr2024\mo1\dy2\hr3\min4}{\revtim\yr99999\mo1\dy2}}{\*\listtable{\list{\listlevel\levelnfc0\levelstartat1{\leveltext\'02\'00.;}{\levelnumbers\'01;}\li720\fi-360}\listid7}}{\*\listoverridetable{\listoverride\listid7\ls1}}\margmirror\revisions\sectd\guttersxn400\pard\plain{\accdot x}{\embo x}{\impr x}{\chbrdr\brdrs\brdrw20\brsp20 x}\par\pard\plain\ls1\b{\b0 thin}\par{\field{\*\fldinst{ FORMTEXT }{\*\formfield{\fftype0\fftypetxt1\ffmaxlen10{\*\ffname F}{\*\ffformat 0.00}{\*\ffdeftext Ana}{\*\ffhelptext Name}}}}{\fldrslt Eva}}\par}";
    let b = to_docx(s.as_bytes()).unwrap().bytes;
    testdir::package::check("an RTF", &b);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let mut part = |n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let x = part("word/document.xml");
    for k in ["<w:em w:val=\"dot\"/>", "<w:emboss/>", "<w:imprint/>", "<w:bdr w:val=\"single\" w:sz=\"8\" w:space=\"1\"", "w:gutter=\"400\"", "<w:rPr><w:b/></w:rPr></w:pPr><w:r><w:t xml:space=\"preserve\">thin", "<w:helpText w:type=\"text\" w:val=\"Name\"/><w:textInput><w:type w:val=\"number\"/><w:default w:val=\"Ana\"/><w:maxLength w:val=\"10\"/><w:format w:val=\"0.00\"/>"] {
        assert!(x.contains(k), "{k}: {x}");
    }
    assert!(part("word/settings.xml").contains("<w:mirrorMargins/><w:trackRevisions/>"));
    let core = part("docProps/core.xml");
    assert!(core.contains("<dc:subject>A &amp; b</dc:subject><cp:keywords>k</cp:keywords><cp:lastModifiedBy>Eva</cp:lastModifiedBy><dcterms:created xsi:type=\"dcterms:W3CDTF\">2024-01-02T03:04:00Z<") && !core.contains("modified"), "{core}");
}

/// LibreOffice does not write the text of its shapes in `\shptxt`.
#[test]
fn words_of_the_shapes_of_libreoffice() {
    let shape = |p: &str| format!(r"{{\field{{\*\fldinst SHAPE }}{{\fldrslt{{\shp{{\*\shpinst\shpleft919\shptop1048\shpright2480\shpbottom1785\shpwr3\shpz0{{\sp{{\sn shapeType}}{{\sv 3}}}}{{\sp{{\sn fillColor}}{{\sv 65535}}}}{p}}}}}}}}}");
    let words = |t: &str| format!(r"{{\sp{{\sn gtextUNICODE}}{{\sv {t}}}}}{{\sp{{\sn gtextFont}}{{\sv Liberation Serif}}}}{{\sp{{\sn gtextSize}}{{\sv 786432}}}}");
    let x = xml(&format!(r"{{\rtf1\ansi {}a\par}}", shape(&words(r"Rojo 1\u186\'ba \{a\} \\ <&\u10 ?b"))));
    let one = |t: &str| format!("<w:p><w:r><w:rPr><w:rFonts w:ascii=\"Liberation Serif\" w:hAnsi=\"Liberation Serif\" w:cs=\"Liberation Serif\"/><w:sz w:val=\"24\"/></w:rPr><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>");
    let want = format!("<w:txbxContent>{}{}</w:txbxContent>", one("Rojo 1º {a} \\ &lt;&amp;"), one("b"));
    assert!(x.contains(&want) && x.contains("prst=\"ellipse\""), "{x}");
    // What has a text of its own keeps it, and nothing is nothing.
    let x = xml(&format!(r"{{\rtf1\ansi {}{}a\par}}", shape(&(words("no") + r"{\shptxt\pard bien\par}")), shape(&words(""))));
    assert!(x.contains("bien") && !x.contains(">no<") && x.matches("<w:txbxContent>").count() == 1, "{x}");
}

/// What is written for each line does not grow with the font, nor without end with the lines.
#[test]
fn the_words_of_the_shapes_have_a_limit() {
    let shape = |font: usize, lines: usize| format!(r"{{\shp{{\*\shpinst\shpleft919\shptop1048\shpright2480\shpbottom1785{{\sp{{\sn shapeType}}{{\sv 3}}}}{{\sp{{\sn gtextUNICODE}}{{\sv {}z}}}}{{\sp{{\sn gtextFont}}{{\sv {}}}}}}}}}", r"a\'0b".repeat(lines), "F".repeat(font));
    let x = xml(&format!(r"{{\rtf1\ansi {}a\par}}", shape(20_000, 2_000)));
    assert!(x.len() < 1 << 20 && !x.contains(&"F".repeat(65)) && x.matches(">a</w:t>").count() == 2_001, "{}", x.len());
    // All the shapes together: the text is all there, and the last ones have it in one line.
    let x = xml(&format!(r"{{\rtf1\ansi {}a\par}}", shape(60, 2_000).repeat(30)));
    let (lines, letters) = (x.matches(">a</w:t>").count(), x.matches('z').count());
    assert!(x.len() < 6 << 20 && (5_000..=10_001).contains(&lines), "{} {lines}", x.len());
    assert!(x.contains("a a a a z<") && letters >= 30, "{letters}");
}

#[test]
fn what_would_be_missed_is_said_before_writing_it_again() {
    let lost = |s: &str| losses(format!("{{\\rtf1\\ansi {s}}}").as_bytes());
    // What Word and LibreOffice write for themselves is no loss.
    assert!(lost("{\\*\\generator Riched20;}{\\*\\themedata 504b}{\\*\\pnseclvl1\\pndec{\\pntxta .}}{\\stylesheet{\\s0 Normal;}{\\*\\ts11\\tsrowd Table;}}hola {\\b que tal}\\par").is_empty());
    assert!(lost("{\\upr{a}{\\*\\ud{b}}}\\par").is_empty());
    for (x, said) in [
        ("\\pard\\absw3000\\posx200 marco\\par", "marco"),
        ("{\\shp{\\*\\shpinst{\\sp{\\sn shapeType}{\\sv 202}}{\\shptxt {\\shpgrp{\\*\\shpinst{\\shp{\\*\\shpinst{\\sp{\\sn shapeType}{\\sv 1}}}}}}b\\par}}}a\\par", "agrupadas"),
        ("{\\*\\invented 1234}a\\par", "no se conocen"),
        ("{\\*\\userprops{\\propname a}}a\\par", "propiedades"),
        ("{\\b\\*\\oldcprops\\b0 a}\\par", "formato"),
        ("{\\object\\objemb{\\*\\objclass X}{\\*\\objdata 0105}{\\result a}}\\par", "objetos"),
    ] {
        let l = lost(x);
        assert!(l.len() == 1 && l[0].contains(said), "{x}: {l:?}");
        // What is read is the same.
        assert!(to_docx(format!("{{\\rtf1\\ansi {x}}}").as_bytes()).is_ok());
    }
    // Within what is thrown away nothing counts twice, and junk says nothing.
    assert_eq!(lost("{\\*\\invented{\\*\\another a}\\posx3}a").len(), 1);
    assert!(losses(b"junk").is_empty());
}
/// The words of a table with its own place are of each row, and rows with another are another table.
#[test]
fn tables_with_text_around() {
    let row = |more: &str, t: &str| format!("\\trowd{more}\\trgaph108\\cellx1500\\pard\\intbl {t}\\cell\\row");
    let one = "\\tdfrmtxtLeft141\\tdfrmtxtRight200\\tdfrmtxtTop60\\tdfrmtxtBottom80\\tpvpara\\tphmrg\\tposx-300\\tposnegx-300\\tposy200\\tabsnoovrlp1";
    let two = "\\tpvpg\\tphpg\\tposxr\\tposyb";
    let (d, w) = read(&format!("{{\\rtf1\\pard before\\par{}{}{}{}\\pard around\\par{}\\pard end\\par}}", row(one, "a"), row(one, "b"), row(two, "c"), row("", "d"), row("\\tposnegx300\\tposnegy40", "e")));
    assert!(w.is_empty(), "{w:?}");
    let v: Vec<_> = blocks(&d).into_iter().filter_map(|b| if let Block::Table(t) = b { Some((t.rows.len(), t.float.as_deref().copied())) } else { None }).collect();
    assert_eq!(v.iter().map(|t| t.0).collect::<Vec<_>>(), [2, 1, 1, 1]);
    use document::{Place, RelativeTo::*};
    let a = v[0].1.unwrap();
    // The place is that of the letters, and here that of the edge.
    assert_eq!((a.h, a.v, a.distance, a.overlap), ((Margin, Place::Offset(-20.4)), (Text, Place::Offset(10.)), [3., 10., 4., 7.05], false));
    let b = v[1].1.unwrap();
    assert_eq!((b.h, b.v, b.overlap), ((Page, Place::Aligned(1.)), (Page, Place::Aligned(1.)), true));
    assert!(v[2].1.is_none());
    let c = v[3].1.unwrap();
    assert_eq!((c.h, c.v), ((Text, Place::Offset(-20.4)), (Margin, Place::Offset(-2.))));
    // Nothing breaks with what makes no sense.
    read(&format!("{{\\rtf1{}{}\\par}}", row("\\tposx-2147483648\\tposy2147483647\\tdfrmtxtTop-99999999\\tposnegx-2147483648", "a"), row("\\tposx\\tposnegy\\tphpg", "b")));
}

#[test]
fn a_phonetic_guide() {
    let s = r#"{\rtf1\ansi a {\field{\*\fldinst{\b\fs24 EQ \\* jc2 \\* "Font:MS Mincho" \\* hps10 \\o\\ad(\\s\\up 9(\u12392?\u12358?),\u26481?)}}{\fldrslt }} b {\field{\*\fldinst{EQ \\f(1,2)}}{\fldrslt half}}\par}"#;
    let (d, _) = read(s);
    let p = &paragraphs(&d)[0];
    assert_eq!(p.text(), "a 東 b half");
    let r = p.chunks.iter().find_map(|c| c.prop.ruby.as_ref().map(|r| (r, c))).unwrap();
    assert_eq!((r.0.text.as_str(), r.0.prop.size, r.0.raise, r.1.prop.size, r.1.prop.bold), ("とう", 5., Some(9.), 12., true));
}

#[test]
fn the_protection_of_the_document() {
    let settings = |s: &str| {
        let c = to_docx(format!("{{\\rtf1\\ansi {s}\\pard a\\par}}").as_bytes()).unwrap();
        String::from_utf8(ooxml::Package::from_bytes(c.bytes).unwrap().part("word/settings.xml").unwrap().to_vec()).unwrap()
    };
    for (word, edit) in [("\\formprot", "forms"), ("\\readprot\\enforceprot1\\protlevel3", "readOnly"), ("\\annotprot\\enforceprot1", "comments"), ("\\revprot\\enforceprot1", "trackedChanges")] {
        let s = settings(word);
        assert!(s.contains(&format!("w:edit=\"{edit}\" w:enforcement=\"1\"/>")), "{word}: {s}");
        // With a password that is not read, it is there and cannot be lifted.
        let s = settings(&format!("{word}{{\\*\\passwordhash 010000004c0000}}"));
        assert!(s.contains("w:hash="), "{word}: {s}");
    }
    assert!(!settings("\\readprot\\enforceprot0").contains("documentProtection"));
}

/// The colour of a bullet, said again in a group with the end of the paragraph for LibreOffice.
#[test]
fn a_colour_said_twice_is_of_the_level_only() {
    let list = |end: &str| format!(r"{{\rtf1\ansi{{\colortbl;\red217\green98\blue43;\red0\green0\blue255;}}{{\*\listtable{{\list{{\listlevel\levelnfc23\levelstartat1{{\leveltext\'01\u8226 ?;}}{{\levelnumbers;}}\cf1\li720\fi-360}}\listid7}}}}{{\*\listoverridetable{{\listoverride\listid7\ls1}}}}\pard\plain\ls1 one{end}}}");
    assert!(!xml(&list(r"{\cf1\par}")).contains("<w:color"), "{}", xml(&list(r"{\cf1\par}")));
    assert!(xml(&list(r"{\cf2\par}")).contains(r#"<w:color w:val="0000FF"/>"#));
}
