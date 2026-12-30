//! Page setup, page borders, odd and even headers and watermarks.
use crate::edit::*;
use crate::*;
use ooxml::Package;

fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
fn part(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn labels(d: &Document) -> Vec<Label> {
    let mut v = vec![];
    for s in &d.sections {
        for z in s.headers.iter().flatten() {
            paragraphs(z, &mut |p| {
                for t in &p.chunks {
                    if let RunContent::Object(o) = &t.content {
                        if let Drawing::Label(r) = &o.drawing {
                            v.push((**r).clone());
                        }
                    }
                }
            });
        }
    }
    v
}

#[test]
fn page_format_and_landscape_page_in_middle() {
    let mut e = editor_with(&format!("{}{}", p("uno"), p("dos")));
    let s0 = (e.start(), e.start());
    let mut d = PageSetup::from_section(&e.doc.sections[0]);
    d.width = 419.5;
    d.height = 595.3;
    d.margin = [50., 40., 60., 30.];
    d.header_dist = 20.;
    d.footer_dist = 25.;
    d.page_num_format = "lowerRoman".into();
    d.page_num_start = Some(3);
    d.vertical = Vertical::Center;
    e.page_format(s0, &d).unwrap();
    let s = &e.doc.sections[0];
    assert_eq!(PageSetup::from_section(s), d);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:fmt=\"lowerRoman\"") && x.contains("w:start=\"3\"") && x.contains("<w:vAlign w:val=\"center\"/>"), "{x}");
    // Back to plain numbers: nothing left over.
    d.page_num_format = "decimal".into();
    d.page_num_start = None;
    d.vertical = Vertical::Top;
    e.page_format(s0, &d).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(!x.contains("pgNumType") && !x.contains("vAlign"), "{x}");
    // A landscape page in the middle: section break and then the page of the new section.
    let second = e.neighbor(e.start().p, 1).unwrap();
    let s1 = (TextPos { p: second, i: 0 }, TextPos { p: second, i: 0 });
    let s1 = e.section_break(s1).unwrap();
    let mut h = PageSetup::from_section(&e.doc.sections[1]);
    (h.width, h.height) = (h.height, h.width);
    e.page_format(s1, &h).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    assert!(e.doc.sections[0].width < e.doc.sections[0].height && e.doc.sections[1].width > e.doc.sections[1].height);
    assert!(part(&mut e, "word/document.xml").contains("w:orient=\"landscape\""));
    // Wrong sizes are refused without touching anything.
    let mut bad = h.clone();
    bad.margin[1] = 800.;
    assert!(e.page_format(s1, &bad).is_err());
}

#[test]
fn borders_and_line_between_columns() {
    let mut e = editor_with(&p("uno"));
    let s = (e.start(), e.start());
    let l = Side { thickness: 1.5, color: 0x1F4E79, style: BorderStyle::Double, space: 12. };
    e.page_borders(s, Some(l)).unwrap();
    let sec = &e.doc.sections[0];
    assert!(sec.text_borders && sec.borders.iter().all(|b| *b == Some(l)), "{:?}", sec.borders);
    e.columns(s, 2).unwrap();
    e.column_line(s, true).unwrap();
    assert!(e.doc.sections[0].column_line && e.doc.sections[0].columns == 2);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:sep=\"1\"") && x.contains("<w:pgBorders w:offsetFrom=\"text\">"), "{x}");
    // pgBorders goes before cols, as the schema asks.
    assert!(x.find("pgBorders").unwrap() < x.find("w:cols").unwrap());
    e.page_borders(s, None).unwrap();
    e.column_line(s, false).unwrap();
    assert!(e.doc.sections[0].borders.iter().all(Option::is_none) && !e.doc.sections[0].column_line);
}

#[test]
fn even_and_odd() {
    let mut e = editor_with(&p("uno"));
    let s = (e.start(), e.start());
    for footer in [false, true] {
        e.set_header_text(s, footer, &HeaderText { zones: ["a".into(), String::new(), String::new()], more: false }).unwrap();
    }
    e.even_and_odd_headers(s, true).unwrap();
    assert!(e.doc.even_and_odd_headers);
    assert!(e.doc.sections[0].headers[2].is_some() && e.doc.sections[0].footers[2].is_some());
    assert!(part(&mut e, "word/settings.xml").contains("<w:evenAndOddHeaders/>"));
    e.even_and_odd_headers(s, false).unwrap();
    assert!(!e.doc.even_and_odd_headers);
    assert!(!part(&mut e, "word/settings.xml").contains("evenAndOddHeaders"));
    // Undo puts it back, with its headers.
    e.undo(false).unwrap();
    assert!(e.doc.even_and_odd_headers);
}
/// Where there is no header the even pages have none either: an empty one pushed the text of an envelope, which
/// has no margins, to another page.
#[test]
fn even_pages_apart_with_no_header_have_none() {
    let mut e = Editor::blank();
    let s = e.start();
    e.even_and_odd_headers((s, s), true).unwrap();
    assert!(e.doc.even_and_odd_headers);
    assert!(e.doc.sections.iter().all(|s| s.headers.iter().chain(&s.footers).all(Option::is_none)));
}

#[test]
fn watermark_test() {
    let mut e = editor_with(&p("uno"));
    let s = (e.start(), e.start());
    assert!(e.current_watermark().is_none());
    let m = Watermark { text: "BORRADOR".into(), font: "Carlito".into(), color: 0xC00000, opacity: 0.5, diagonal: true };
    e.watermark(s, Some(&m)).unwrap();
    let v = labels(&e.doc);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].watermark && v[0].text == "BORRADOR" && v[0].color == 0xC00000 && (v[0].rotation - 45.).abs() < 0.1 && (v[0].opacity - 0.5).abs() < 0.01, "{v:?}");
    assert_eq!(e.current_watermark(), Some(m.clone()));
    // Changing it replaces it, in every header.
    e.title_page(s, true).unwrap();
    let m2 = Watermark { text: "CONFIDENCIAL".into(), diagonal: false, ..m };
    e.watermark(s, Some(&m2)).unwrap();
    let v = labels(&e.doc);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v.iter().all(|r| r.text == "CONFIDENCIAL" && r.rotation == 0.));
    // And it survives saving and reading again.
    let b = e.bytes().unwrap();
    let d = Document::from_package(&mut Package::from_bytes(b).unwrap()).unwrap();
    assert_eq!(labels(&d).len(), 2);
    e.watermark(s, None).unwrap();
    assert!(labels(&e.doc).is_empty() && e.current_watermark().is_none());
    assert!(e.watermark(s, Some(&Watermark { text: "  ".into(), ..m2 })).is_err());
}

#[test]
fn word_label_with_colors_and_opacity() {
    let header = r##"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml"><w:p><w:r><w:pict><v:shape id="PowerPlusWaterMarkObject357" style="position:absolute;width:412pt;height:137pt;rotation:315;z-index:-1;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" fillcolor="silver" stroked="f"><v:fill opacity="32768f"/><v:textpath style="font-family:&quot;Times New Roman&quot;;font-size:1pt" string="MUESTRA"/></v:shape></w:pict></w:r></w:p></w:hdr>"##;
    let mut q = crate::blank::template();
    q.set("word/header1.xml", header.as_bytes().to_vec());
    q.set("word/_rels/document.xml.rels", b"<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdC\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/></Relationships>".to_vec());
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{}<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdC\"/><w:pgBorders><w:top w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"FF0000\"/></w:pgBorders><w:cols w:num=\"2\" w:sep=\"1\"/></w:sectPr></w:body></w:document>", p("x")).into_bytes());
    let d = Document::from_package(&mut Package::from_bytes(q.write().unwrap()).unwrap()).unwrap();
    let v = labels(&d);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].color, &*v[0].font, v[0].watermark), (0xC0C0C0, "Times New Roman", true));
    assert!((v[0].opacity - 0.5).abs() < 0.01 && (v[0].rotation - 45.).abs() < 0.1);
    let s = &d.sections[0];
    assert!(s.text_borders && s.column_line);
    assert_eq!(s.borders[0].map(|l| (l.thickness, l.color, l.space)), Some((1.5, 0xFF0000, 24.)));
    assert!(s.borders[1].is_none());
    assert!(!d.warnings.iter().any(|a| a.contains("marca de agua")), "{:?}", d.warnings);
}

#[test]
fn tabs_with_leader() {
    let style = "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"1440\"/></w:tabs></w:pPr><w:r><w:t>a</w:t></w:r></w:p>";
    let mut e = editor_with(style);
    let s = (e.start(), e.start());
    let t = TabStop { pos: 300., kind: Align::Right, decimal: false, leader: Some('.') };
    e.tab_stops(s, &[t]).unwrap();
    let p = &e.paragraph(e.start().p).unwrap().prop;
    assert_eq!(p.tabs, vec![t]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:val=\"clear\" w:pos=\"1440\"") && x.contains("w:val=\"right\" w:pos=\"6000\" w:leader=\"dot\""), "{x}");
    e.tab_stops(s, &[]).unwrap();
    assert!(e.paragraph(e.start().p).unwrap().prop.tabs.is_empty());
}

/// LibreOffice leaves empty the change of what had no format of its own.
#[test]
fn a_format_put_on_plain_letters_can_be_rejected() {
    let mut e = editor_with("<w:p><w:r><w:rPr><w:u w:val='single'/><w:rPrChange w:id='0' w:author='Ana'></w:rPrChange></w:rPr><w:t>a</w:t></w:r></w:p>");
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, false).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(!x.contains("<w:u ") && !x.contains("rPrChange"), "{x}");
    e.undo(false).unwrap();
    e.resolve_all_changes(s, true).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("<w:u ") && !x.contains("rPrChange"), "{x}");
}

/// LibreOffice writes the entries of its indexes so: the stop of the paragraph, and the one of the
/// style, a twentieth of a point away, cleared.
#[test]
fn a_cleared_tab_stop_does_not_take_the_one_beside_it() {
    for tabs in ["<w:tab w:val='right' w:leader='dot' w:pos='9637'/><w:tab w:val='clear' w:pos='9638'/>", "<w:tab w:val='clear' w:pos='9638'/><w:tab w:val='right' w:leader='dot' w:pos='9637'/>"] {
        let e = editor_with(&format!("<w:p><w:pPr><w:tabs>{tabs}</w:tabs></w:pPr><w:r><w:t>a</w:t></w:r></w:p>"));
        let t = &e.paragraph(e.start().p).unwrap().prop.tabs;
        assert_eq!(t, &[TabStop { pos: 481.85, kind: Align::Right, decimal: false, leader: Some('.') }], "{tabs}");
    }
}

#[test]
fn paragraph_with_exact_spacing_and_breaks() {
    let mut e = editor_with(&p("uno"));
    let s = (e.start(), e.start());
    let mut d = e.paragraph(e.start().p).unwrap().prop.clone();
    d.line_spacing = LineRule::Exact(14.);
    d.keep_lines = true;
    d.page_break_before = true;
    e.paragraphs_with(s, &ParaFormat::Change(Box::new(ParaChange::between(&PropP::default(), &d)))).unwrap();
    let pr = &e.paragraph(e.start().p).unwrap().prop;
    assert_eq!(*pr, d);
    assert!(pr.keep_lines && pr.page_break_before && pr.line_spacing == LineRule::Exact(14.));
    d.line_spacing = LineRule::AtLeast(20.);
    e.paragraphs_with(s, &ParaFormat::Change(Box::new(ParaChange::between(&PropP::default(), &d)))).unwrap();
    assert_eq!(e.paragraph(e.start().p).unwrap().prop.line_spacing, LineRule::AtLeast(20.));
}

#[test]
fn restart_and_continue_lists() {
    let mut e = editor_with(&format!("{}{}{}{}{}", p("a"), p("b"), p("medio"), p("c"), p("d")));
    let all_items = |e: &Editor| {
        let mut v = vec![];
        let mut q = Some(e.start().p);
        while let Some(x) = q {
            v.push(x);
            q = e.neighbor(x, 1);
        }
        v
    };
    let ps = all_items(&e);
    assert_eq!(ps.len(), 5);
    let s = |p: u32| (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    e.paragraphs_with((s(ps[0]).0, s(ps[1]).1), &ParaFormat::List(Some(true))).unwrap();
    e.paragraphs_with((s(ps[3]).0, s(ps[4]).1), &ParaFormat::List(Some(true))).unwrap();
    let marks = |e: &Editor| all_items(e).iter().map(|p| e.paragraph(*p).and_then(|x| x.mark.as_ref().map(|m| m.text.clone())).unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(marks(&e), ["1.", "2.", "", "1.", "2."]);
    // From any of its paragraphs.
    e.restart_list(s(ps[4]), None).unwrap();
    assert_eq!(marks(&e), ["1.", "2.", "", "3.", "4."]);
    e.undo(false);
    e.restart_list(s(ps[3]), None).unwrap();
    assert_eq!(marks(&e), ["1.", "2.", "", "3.", "4."]);
    e.restart_list(s(ps[4]), Some(7)).unwrap();
    assert_eq!(marks(&e), ["1.", "2.", "", "3.", "7."]);
    assert!(e.restart_list(s(ps[2]), Some(1)).is_err());
    assert!(e.restart_list(s(ps[0]), None).is_err());
    // It stays so after saving and opening again.
    let b = e.bytes().unwrap();
    let f = Editor::new(b).unwrap();
    assert_eq!(marks(&f), ["1.", "2.", "", "3.", "7."]);
}

/// The number of the chapter, its own kind of number and separator, and starting again in each chapter.
#[test]
fn captions_with_the_chapter() {
    use crate::edit::CaptionLook;
    let h = |n: &str, t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/>{n}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let mut e = editor_with(&["Uno", "a", "b", "Dos", "c"].map(|t| if t.len() > 1 { h("", t) } else { p(t) }).concat());
    let all = |e: &Editor| {
        let (mut v, mut q) = (vec![], Some(e.start().p));
        while let Some(x) = q {
            v.push((x, e.paragraph(x).unwrap().text()));
            q = e.neighbor(x, 1);
        }
        v
    };
    let at = |e: &Editor, t: &str| {
        let p = all(e).into_iter().find(|x| x.1 == t).unwrap().0;
        (TextPos { p, i: 0 }, TextPos { p, i: 0 })
    };
    let look = CaptionLook { chapter: Some('-'), format: "lowerRoman", separator: ". ".into(), above: false };
    let s = at(&e, "a");
    assert!(e.insert_caption_with(s, None, "Mapa", "x", &look).is_err(), "the headings have no number");
    for t in ["Uno", "Dos"] {
        let s = at(&e, t);
        e.paragraphs_with(s, &ParaFormat::List(Some(true))).unwrap();
    }
    let s = at(&e, "Dos");
    e.restart_list(s, None).unwrap();
    for t in ["c", "b", "a"] {
        let s = at(&e, t);
        e.insert_caption_with(s, None, "Mapa", &t.to_uppercase(), &look).unwrap();
    }
    let captions = |e: &Editor| all(e).into_iter().map(|x| x.1).filter(|t| t.starts_with("Mapa")).collect::<Vec<_>>();
    let want = ["Mapa 1-i. A", "Mapa 1-ii. B", "Mapa 2-i. C"];
    assert_eq!(captions(&e), want);
    assert_eq!(e.caption_labels(), [("Mapa".to_string(), look.clone())]);
    let mut f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!((captions(&f), f.caption_labels()), (want.map(String::from).to_vec(), e.caption_labels()));
    let x = part(&mut f, "word/document.xml");
    assert!(x.contains("STYLEREF 1 \\s") && x.contains("SEQ Mapa \\* roman \\s 1"), "{x}");
    // Without the second chapter, all of them are of the first one.
    let s = at(&f, "Dos");
    f.paragraphs_with(s, &ParaFormat::Change(Box::new(crate::edit::ParaChange { outline: Some(None), ..Default::default() }))).unwrap();
    let s = f.start();
    f.update_references((s, s), &|_| None).unwrap();
    assert_eq!(captions(&f), ["Mapa 1-i. A", "Mapa 1-ii. B", "Mapa 1-iii. C"]);
    f.undo(false);
    assert_eq!(captions(&f), want);
}

#[test]
fn captions_and_table_of_figures() {
    let mut e = editor_with(&format!("{}{}", p("imagen uno"), p("imagen dos")));
    let one = e.start().p;
    let two = e.neighbor(one, 1).unwrap();
    let s = |p: u32| (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    let texts = |e: &Editor| {
        let mut v = vec![];
        let mut q = Some(e.start().p);
        while let Some(x) = q {
            v.push(e.paragraph(x).unwrap().text());
            q = e.neighbor(x, 1);
        }
        v
    };
    e.insert_caption(s(two), "Ilustración", "Segunda").unwrap();
    e.insert_caption(s(one), "Ilustración", "Primera").unwrap();
    assert_eq!(texts(&e), ["imagen uno", "Ilustración 1: Primera", "imagen dos", "Ilustración 2: Segunda"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("SEQ Ilustración \\* ARABIC"), "{x}");
    let st = part(&mut e, "word/styles.xml");
    assert!(st.contains("w:val=\"Caption\""), "{st}");
    // The table of figures goes before the cursor and is updated in place.
    let begin = e.start().p;
    e.insert_table_of_figures(s(begin), "Ilustración", "Índice de ilustraciones", &|_| Some(3)).unwrap();
    let t = texts(&e);
    assert_eq!(t[..3], ["Índice de ilustraciones", "Ilustración 1: Primera\t3", "Ilustración 2: Segunda\t3"]);
    let begin = e.start().p;
    e.insert_table_of_figures(s(begin), "Ilustración", "Índice de ilustraciones", &|_| Some(4)).unwrap();
    let t = texts(&e);
    assert_eq!(t.len(), 7);
    assert_eq!(t[1], "Ilustración 1: Primera\t4");
    // Undo takes the caption away.
    e.undo(false);
    e.undo(false);
    e.undo(false);
    assert_eq!(texts(&e), ["imagen uno", "imagen dos", "Ilustración 1: Segunda"]);
}

#[test]
fn captions_carry_only_the_number_of_the_chapter() {
    use crate::edit::{chapter_library, CaptionLook};
    let h = |t: &str| format!("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}", p("Uno"), p("a"), h("x")));
    let first = (e.start(), e.start());
    let k = e.styles().into_iter().find(|s| s.1 == "Título 1").unwrap().0;
    e.paragraphs_with(first, &ParaFormat::Style(k)).unwrap();
    let mut l = chapter_library("Capítulo")[0].clone();
    l[0].text = "Capítulo %1.".into();
    e.set_chapters(first, Some(&l)).unwrap();
    assert_eq!(e.paragraph(first.0.p).unwrap().mark.as_ref().unwrap().text, "Capítulo 1.");
    let a = e.neighbor(first.0.p, 1).unwrap();
    let s = (TextPos { p: a, i: 0 }, TextPos { p: a, i: 0 });
    let look = CaptionLook { chapter: Some('-'), ..Default::default() };
    e.insert_caption_with(s, None, "Figura", "x", &look).unwrap();
    e.insert_caption_with(s, None, "Figura", "y", &look).unwrap();
    e.update_references(s, &|_| Some(1)).unwrap();
    let t: Vec<String> = [1, 2].iter().scan(a, |q, _| { *q = e.neighbor(*q, 1)?; Some(e.paragraph(*q)?.text()) }).collect();
    assert_eq!(t, ["Figura 1-1: y", "Figura 1-2: x"]);
}

#[test]
fn gutter_and_mirrored_margins() {
    let mut e = editor_with(&p("uno"));
    let s = (e.start(), e.start());
    let was = PageSetup::from_section(&e.doc.sections[0]);
    e.page_format(s, &PageSetup { margin: [70., 60., 50., 40.], gutter: 30., ..was.clone() }).unwrap();
    let d = &e.doc.sections[0];
    assert_eq!((d.margin, d.gutter), ([70., 60., 50., 70.], 30.));
    // Another change of the page leaves the gutter as it was.
    let now = PageSetup::from_section(d);
    assert_eq!((now.margin, now.gutter), ([70., 60., 50., 40.], 30.));
    e.page_format(s, &PageSetup { vertical: Vertical::Center, ..now }).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("w:gutter=\"600\""));
    e.mirror_margins(s, true).unwrap();
    assert!(e.doc.mirrored);
    let d = &e.doc.sections[0];
    assert_eq!((d.margins(true, 1), d.margins(true, 2), d.margins(false, 2)), ([70., 60., 50., 70.], [70., 70., 50., 60.], [70., 60., 50., 70.]));
    let settings = part(&mut e, "word/settings.xml");
    let at = |k: &str| settings.find(k).unwrap_or(usize::MAX);
    assert!(at("mirrorMargins") < at("<w:defaultTabStop") && at("mirrorMargins") < at("<w:compat"), "{settings}");
    e.undo(false);
    assert!(!e.doc.mirrored);
    e.undo(true);
    assert!(e.doc.mirrored);
    e.mirror_margins(s, false).unwrap();
    assert!(!part(&mut e, "word/settings.xml").contains("mirrorMargins"));
    // One that leaves no room for the text.
    assert!(e.page_format(s, &PageSetup { gutter: 1400., ..was }).is_err());
    // At the top.
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/settings.xml").unwrap().to_vec()).unwrap();
    let open = x.find("<w:settings").unwrap();
    let k = open + x[open..].find('>').unwrap();
    let x = if x[..k].ends_with('/') { format!("{}><w:gutterAtTop/></w:settings>", &x[..k - 1]) } else { format!("{}<w:gutterAtTop/>{}", &x[..=k], &x[k + 1..]) };
    q.set("word/settings.xml", x.into_bytes());
    let e = Editor::new(q.write().unwrap()).unwrap();
    let d = &e.doc.sections[0];
    assert_eq!((d.margin, PageSetup::from_section(d).margin), ([100., 60., 50., 40.], [70., 60., 50., 40.]));
}
