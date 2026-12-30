//! Drop caps, hyphenation, line numbers, columns of their own width and fixed dates through ODT.
use super::tests::{well_formed, odt};
use super::*;
use document::edit::{DropCapSettings, Editor, FieldKind};
use document::typography::{LineNumbers, LineRestart};
use document::{Block, RunContent, Document};

fn open(b: &[u8]) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn paragraphs(d: &Document) -> Vec<&document::Paragraph> {
    d.sections.iter().flat_map(|s| s.blocks.iter()).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect()
}

#[test]
fn word_features_survive_odt() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Erase una vez un rey", &[]).unwrap();
    let s = e.split(s).unwrap();
    let s = e.write(s, "Sin guiones", &[]).unwrap();
    e.set_paragraph_hyphenation(s, false).unwrap();
    e.set_paragraph_line_numbers(s, false).unwrap();
    let s = e.insert_field_of_kind(s, FieldKind::Time, 1, 1).unwrap();
    let first = (e.start(), e.start());
    e.set_drop_cap(first, Some(DropCapSettings { lines: 3, letters: 1, distance: 4. })).unwrap();
    e.set_hyphenation(s, true).unwrap();
    e.set_line_numbers(s, Some(LineNumbers { count_by: 5, start: 1, distance: 0., restart: LineRestart::Page })).unwrap();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    let st = part(&o.bytes, "styles.xml");
    assert!(c.contains("<style:drop-cap style:lines=\"3\" style:length=\"1\" style:distance=\"4pt\"/>"), "{c}");
    assert!(c.contains("fo:hyphenate=\"false\"") && c.contains("text:number-lines=\"false\"") && c.contains("<text:time"), "{c}");
    assert!(st.contains("fo:hyphenate=\"true\"") && st.contains("text:increment=\"5\""), "{st}");
    // The ODT has one paragraph with the letter in it.
    assert!(c.contains(">Erase una vez un rey<"), "{c}");
    let back = to_docx(&o.bytes).unwrap().bytes;
    let d = open(&back);
    assert!(d.hyphenation);
    assert_eq!(d.sections[0].line_numbers.map(|l| l.count_by), Some(5));
    let p = paragraphs(&d);
    assert_eq!(p.iter().map(|p| p.text()).collect::<Vec<_>>(), ["E", "rase una vez un rey", "Sin guiones"]);
    assert_eq!(p[0].prop.drop_cap.map(|d| (d.lines, d.distance)), Some((3, 4.)));
    assert!(p[2].prop.no_hyphenation && p[2].prop.no_line_numbers && !p[1].prop.no_hyphenation);
    assert!(p[2].chunks.iter().any(|t| matches!(&t.content, RunContent::Field(f) if matches!(f.kind, document::fields::LiveField::Date { time: true, .. }))));
}

/// The size of a drop cap that is not that of its lines came back as that of them, and the text under it moved.
#[test]
fn a_drop_cap_keeps_a_size_of_its_own() {
    let docx = |size: u32| {
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let body = format!("<w:p><w:pPr><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"80\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"772\" w:lineRule=\"exact\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"{size}\"/></w:rPr><w:t>E</w:t></w:r></w:p><w:p><w:r><w:t>rase</w:t></w:r></w:p>");
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
        q.write().unwrap()
    };
    for (size, own) in [(96, false), (120, true)] {
        let odt = from_docx(&docx(size)).unwrap().bytes;
        let c = part(&odt, "content.xml");
        assert!(c.contains("ro:size=\"60pt 38.6pt\"") == own, "{size}: {c}");
        let back = part(&to_docx(&odt).unwrap().bytes, "word/document.xml");
        assert!(back.contains(&format!("w:val=\"{size}\"")) && back.contains("w:line=\"772\""), "{size}: {back}");
    }
}

/// A style given to the text after its drop cap leaves the letters as they were, and they came back in its colour.
#[test]
fn a_drop_cap_does_not_take_the_look_of_a_style_given_to_the_text() {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let frame = "<w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"80\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/>";
    // The same with the style in the letters too: then there is nothing to say.
    let body: String = ["", "<w:pStyle w:val=\"Red\"/>"].map(|style| format!("<w:p><w:pPr>{style}{frame}</w:pPr><w:r><w:t>E</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val=\"Red\"/></w:pPr><w:r><w:t>rase</w:t></w:r></w:p>")).concat();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap();
    q.set("word/styles.xml", styles.replace("</w:styles>", "<w:style w:type=\"paragraph\" w:styleId=\"Red\"><w:name w:val=\"Red\"/><w:rPr><w:b/><w:color w:val=\"C00000\"/></w:rPr></w:style></w:styles>").into_bytes());
    let odt = from_docx(&q.write().unwrap()).unwrap().bytes;
    let c = part(&odt, "content.xml");
    assert_eq!(c.matches("fo:font-weight=\"normal\"").count(), 1, "{c}");
    let d = open(&to_docx(&odt).unwrap().bytes);
    let looks: Vec<_> = paragraphs(&d).iter().map(|p| (p.text(), p.chunks[0].prop.color, p.chunks[0].prop.bold)).collect();
    let red = looks[1].1;
    assert!(looks[0].1 != red && !looks[0].2 && looks[1].2, "{looks:?}");
    assert_eq!(looks[2..].iter().map(|l| (l.1, l.2)).collect::<Vec<_>>(), [(red, true); 2], "{looks:?}");
}

#[test]
fn libreoffice_features_reach_word() {
    let styles = "<text:linenumbering-configuration text:number-lines=\"true\" text:offset=\"0.5cm\" style:num-format=\"1\" text:number-position=\"left\" text:increment=\"1\" text:restart-on-page=\"true\"/>";
    let autos = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:paragraph-properties><style:drop-cap style:lines=\"2\" style:length=\"word\" style:distance=\"0.2cm\"/></style:paragraph-properties><style:text-properties fo:hyphenate=\"true\"/></style:style>";
    let body = "<text:p text:style-name=\"P1\">Hola mundo</text:p><text:p>Hoy es <text:date text:fixed=\"true\">1/1/2000</text:date> y <text:date>2/2/2002</text:date></text:p>";
    let master_pages = "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>";
    let b = odt(styles, autos, body, master_pages);
    let x = to_docx(&b).unwrap().bytes;
    let doc = part(&x, "word/document.xml");
    assert!(doc.contains("w:dropCap=\"drop\"") && doc.contains("<w:lnNumType w:countBy=\"1\" w:distance=\"283\" w:restart=\"newPage\"/>"), "{doc}");
    assert!(part(&x, "word/settings.xml").contains("<w:autoHyphenation/>"));
    let numbered = |said: &str| part(&to_docx(&odt(&styles.replace(" text:number-lines=\"true\"", said), autos, body, master_pages)).unwrap().bytes, "word/document.xml").contains("<w:lnNumType ");
    assert!(numbered("") && !numbered(" text:number-lines=\"false\""));
    let d = open(&x);
    let p = paragraphs(&d);
    assert_eq!(p[0].text(), "Hola");
    assert_eq!(p[1].text(), " mundo");
    // The fixed date stays as it was written; the other one is a live field.
    assert!(p[2].text().contains("1/1/2000"));
    assert!(p[2].chunks.iter().any(|t| matches!(t.content, RunContent::Field(_))));
    // Hyphenation is only where LibreOffice had it.
    assert!(!p[1].prop.no_hyphenation && p[2].prop.no_hyphenation);
}

#[test]
fn columns_of_their_own_width() {
    let styles = "";
    let b = odt(styles, "", "<text:p>Uno</text:p>", "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pmc\"/>");
    // The page layout with columns goes into styles.xml.
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let st = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
    let st = st.replace(
        "<style:page-layout style:name=\"pm2\">",
        "<style:page-layout style:name=\"pmc\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" fo:margin-top=\"2cm\" fo:margin-bottom=\"2cm\" fo:margin-left=\"2cm\" fo:margin-right=\"2cm\"><style:columns fo:column-count=\"2\" fo:column-gap=\"1cm\"><style:column style:rel-width=\"2*\" fo:start-indent=\"0cm\" fo:end-indent=\"0.5cm\"/><style:column style:rel-width=\"1*\" fo:start-indent=\"0.5cm\" fo:end-indent=\"0cm\"/></style:columns></style:page-layout-properties></style:page-layout><style:page-layout style:name=\"pm2\">",
    );
    q.set("styles.xml", st.into_bytes());
    let b = q.write().unwrap();
    let x = to_docx(&b).unwrap().bytes;
    let d = open(&x);
    let w = &d.sections[0].column_widths;
    assert_eq!(w.len(), 2, "{}", part(&x, "word/document.xml"));
    // 17 cm of text: 2/3 and 1/3 of it, minus half the gap each.
    let cm = 72. / 2.54;
    assert!((w[0].0 - (17. * 2. / 3. - 0.5) * cm).abs() < 1. && (w[1].0 - (17. / 3. - 0.5) * cm).abs() < 1., "{w:?}");
    assert!((w[0].1 - cm).abs() < 0.5, "{w:?}");
    // And back to ODT with the same widths.
    let o = from_docx(&x).unwrap();
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("<style:column style:rel-width="), "{st}");
    let again = open(&to_docx(&o.bytes).unwrap().bytes);
    let v = &again.sections[0].column_widths;
    assert!(v.len() == 2 && (v[0].0 - w[0].0).abs() < 1. && (v[1].0 - w[1].0).abs() < 1., "{v:?} {w:?}");
}

#[test]
fn picture_watermark_through_odt() {
    // A 1x1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15,
        0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00,
        0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Texto", &[]).unwrap();
    e.set_picture_watermark(s, Some(document::edit::PictureWatermark { bytes: PNG.to_vec(), ext: "png", width: 100, height: 50, washout: true })).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("draw:color-mode=\"watermark\"") && st.contains("style:run-through=\"background\""), "{st}");
    let d = open(&to_docx(&o.bytes).unwrap().bytes);
    let mut found = None;
    for z in d.sections[0].headers.iter().flatten() {
        document::paragraphs(z, &mut |p| {
            for t in &p.chunks {
                if let RunContent::Object(o) = &t.content {
                    found = Some((matches!(o.drawing, document::Drawing::Washout(_)), o.anchor.as_ref().is_some_and(|a| a.behind), o.width));
                }
            }
        });
    }
    let (washed, behind, w) = found.expect("picture");
    assert!(washed && behind && w > 300., "{found:?}");
}

/// Brightness and colours of a picture, whole and cropped, through ODT.
#[test]
fn picture_look_through_odt() {
    use ooxml::picture::{Look, Tone};
    let png = crate::text::base64("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFElEQVR4nGP8z8Dwn4GBgYGJAQoAHgQCAbyTTGkAAAAASUVORK5CYII=").unwrap();
    let id = |d: &Document| {
        let mut v = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| {
            v.extend(p.chunks.iter().filter_map(|c| match &c.content {
                RunContent::Object(o) => Some(o.drawing.clone()),
                _ => None,
            }));
        });
        v
    };
    let want = Look { bright: 0.2, contrast: -0.1, tone: Tone::Grey, alpha: 0.6, clear: None };
    for crop in [[0.; 4], [0.25, 0., 0., 0.5]] {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let s = e.insert_image(s, png.clone(), "png", 100, 50).unwrap();
        let x = e.object_at(e.start()).expect("the picture");
        let s = e.set_picture_look(s, x, want).unwrap();
        e.crop_object(s, x, crop).unwrap();
        assert_eq!(e.object_info(x).unwrap().look, want);
        e.describe_object((e.start(), e.start()), x, Some("Logo <1>"), "Un logotipo").unwrap();
        let said = |e: &Editor| e.object_info(e.object_at(e.start()).unwrap()).map(|i| (i.name, i.alt_text)).unwrap();
        assert_eq!(said(&e), ("Logo <1>".into(), "Un logotipo".into()));
        let o = from_docx(&e.bytes().unwrap()).unwrap();
        well_formed(&o.bytes);
        let docx = to_docx(&o.bytes).unwrap().bytes;
        assert_eq!(said(&Editor::new(docx.clone()).unwrap()), said(&e));
        let d = open(&docx);
        let v = id(&d);
        let [document::Drawing::Image { clip, look, .. }] = &v[..] else { panic!("{v:?}") };
        assert!((look.bright - want.bright).abs() < 0.003 && Look { bright: want.bright, ..*look } == want, "{look:?}");
        assert!(clip.iter().zip(crop).all(|(a, b)| (a - b).abs() < 0.01), "{clip:?}");
    }
}
#[test]
fn a_transparent_colour_goes_to_odt() {
    let mut e = Editor::blank();
    let s = e.insert_image((e.start(), e.start()), crate::two_pixels(), "png", 100, 50).unwrap();
    let x = e.object_at(e.start()).unwrap();
    e.set_picture_look(s, x, ooxml::picture::Look { clear: Some([255; 3]), ..Default::default() }).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    assert_eq!(crate::first_pixels(&o.bytes), [0], "and the one with its colour is not there");
}
#[test]
fn margins_of_cells_turned_text_and_forms_of_a_date() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.insert_table(s, 1, 2).unwrap();
    e.set_cell_margins(s, [3., 6., 9., 12.], true).unwrap();
    e.turn_cell_text(s, -1).unwrap();
    let mut s = (e.start(), e.start());
    let pictures = document::fields::date_pictures("es-ES");
    for p in &pictures {
        s = e.insert_date(s, p, "es-ES", true).unwrap();
    }
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&odt);
    let back = to_docx(&odt).unwrap().bytes;
    let d = open(&back);
    let Some(document::Block::Table(t)) = d.sections[0].blocks.iter().find(|b| matches!(b, document::Block::Table(_))) else { panic!() };
    let c = &t.rows[0].cells;
    assert_eq!((c[0].margin, c[1].margin), ([3., 6., 9., 12.], [3., 6., 9., 12.]));
    assert_eq!((c[0].turn, c[1].turn), (-1, 0));
    // Each one says the same date in the same form, whatever quotes it needs.
    let shown = |p: &str| document::fields::format_date(1_800_000_000, p, "es-ES");
    let mut again = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| {
        for c in &p.chunks {
            if let RunContent::Field(f) = &c.content {
                if let document::fields::LiveField::Date { picture: Some(p), .. } = &f.kind {
                    again.push(shown(p));
                }
            }
        }
    });
    assert_eq!(again, pictures.iter().map(|p| shown(p)).collect::<Vec<_>>());
}

/// Word's frames are boxes in ODT, in their place and with their text.
#[test]
fn frames_of_word_are_boxes() {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let docx = |body: &str, styles: &str| {
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}</w:body></w:document>").into_bytes());
        if !styles.is_empty() {
            q.set("word/styles.xml", format!("<w:styles {ns}>{styles}</w:styles>").into_bytes());
        }
        q.write().unwrap()
    };
    let p = |pr: &str, t: &str| format!("<w:p><w:pPr>{pr}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let content = |b: &[u8]| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap();
    let a = r#"<w:framePr w:w="3600" w:hSpace="180" w:wrap="around" w:vAnchor="page" w:hAnchor="page" w:x="7000" w:y="1500"/>"#;
    let b = r#"<w:framePr w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:xAlign="right" w:y="1"/>"#;
    let style = r#"<w:style w:type="paragraph" w:styleId="Sobre"><w:name w:val="envelope address"/><w:pPr><w:framePr w:w="7920" w:h="1980" w:hRule="exact" w:hSpace="180" w:wrap="auto" w:hAnchor="page" w:xAlign="center" w:yAlign="bottom"/></w:pPr></w:style>"#;
    let body = [p(a, "Sra. Pérez"), p(a, "Calle Mayor 1"), p("", "Texto"), p(b, "7"), p(r#"<w:pStyle w:val="Sobre"/>"#, "SOBRE")].concat();
    let out = from_docx(&docx(&body, style)).unwrap().bytes;
    let x = content(&out);
    assert_eq!(x.matches("<draw:text-box").count(), 3, "{x}");
    let of = |t: &str| {
        let i = x.find(t).unwrap();
        let i = x[..i].rfind("<draw:frame").unwrap();
        x[i..i + x[i..].find("</draw:frame>").unwrap()].to_string()
    };
    let f = of("Calle Mayor");
    assert!(f.contains("Sra. Pérez") && f.contains("svg:x=\"347.17pt\"") && f.contains("fo:min-height"), "{f}");
    assert!(of("SOBRE").contains("svg:height=\"104.66pt\""), "{}", of("SOBRE"));
    assert!(x.contains("style:vertical-pos=\"bottom\" style:vertical-rel=\"page-content\" style:horizontal-pos=\"center\" style:horizontal-rel=\"page\""), "{x}");
    // And they open again as boxes, with the text that was not in them apart.
    let e = Editor::new(to_docx(&out).unwrap().bytes).unwrap();
    let mut n = 0;
    document::all_paragraphs(&e.doc, &mut |p| n += p.chunks.iter().filter(|c| matches!(&c.content, document::RunContent::Text(t) if t == "Texto")).count());
    assert_eq!(n, 1);
    // Only frames, before a table, many of them and with odd sizes: nothing is lost.
    let odd = r#"<w:framePr w:w="-1" w:h="NaN" w:hRule="exact" w:x="1e99" w:y="99999999999999999999" w:hSpace="-4" w:xAlign="?"/>"#;
    let many: String = (0..2000).map(|i| p(&format!("<w:framePr w:x=\"{i}\"/>"), &format!("m{i};"))).collect();
    let body = p(odd, "raro") + "<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>" + &many;
    let x = content(&from_docx(&docx(&body, "")).unwrap().bytes);
    assert!(x.contains("raro") && (0..2000).all(|i| x.contains(&format!(">m{i};<"))));
}
