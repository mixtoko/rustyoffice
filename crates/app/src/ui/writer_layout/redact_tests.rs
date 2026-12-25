//! A document with the same name everywhere one can be: once it is redacted, no part of the PDF has it.
use super::super::tests::Bench;
use super::redact_ui::RedactOp;
use super::redact_ui::tests::{inflated, pdf_of, said};
use super::tools_tests::{accept, bench, set, vw};
use super::*;

const NAME: &str = "Quintanilla";

/// A photo whose camera wrote the name in it, and with more after its end.
fn photo() -> Vec<u8> {
    let mut b = vec![];
    image::RgbImage::from_fn(16, 16, |x, _| image::Rgb(if x < 8 { [250, 0, 0] } else { [0, 0, 250] })).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg).unwrap();
    let exif = format!("Exif\0\0{NAME}");
    let mut o = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, exif.len() as u8 + 2];
    o.extend(exif.as_bytes());
    o.extend(&b[2..]);
    o.extend(NAME.as_bytes());
    o
}
fn everywhere() -> Vec<u8> {
    let mut q = document::blank::template();
    let w = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let p = |s: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>");
    // The photo, cropped to its right half, and a drawing that says it with each piece on its own.
    let one = |id: &str, crop: &str| format!(
        r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="900000" cy="900000"/><wp:docPr id="7" name="{NAME}" descr="Foto de {NAME}" title="{NAME}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="7" name="{NAME}.jpg"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{id}"/>{crop}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    );
    let picture = one("rIdPhoto", r#"<a:srcRect l="50000"/>"#) + &one("rIdDrawing", "");
    let shape = format!(
        r##"<w:p><w:r><w:pict xmlns:v="urn:schemas-microsoft-com:vml"><v:shape style="width:200pt;height:40pt" alt="{NAME}"><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"##,
        p(&format!("Cuadro de {NAME}"))
    );
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:outlineLvl w:val="0"/></w:pPr><w:bookmarkStart w:id="1" w:name="{NAME}"/><w:r><w:t>Caso de {NAME}</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>
        <w:p><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve">Texto a la vista </w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t>Quinta</w:t><w:softHyphen/></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>nilla</w:t></w:r></w:p>
        <w:p><w:del w:id="2" w:author="{NAME}"><w:r><w:delText>Borrado {NAME}</w:delText></w:r></w:del><w:ins w:id="3" w:author="{NAME}"><w:r><w:t>Nuevo {NAME}</w:t></w:r></w:ins><w:r><w:rPr><w:vanish/></w:rPr><w:t>oculto {NAME}</w:t></w:r></w:p>
        <w:p><w:hyperlink r:id="rIdWeb" w:tooltip="{NAME}"><w:r><w:t>enlace</w:t></w:r></w:hyperlink><w:hyperlink w:anchor="{NAME}"><w:r><w:t>interno</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="2"/></w:r></w:p>
        <w:p><w:sdt><w:sdtPr><w:alias w:val="{NAME}"/><w:tag w:val="{NAME}"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>{NAME}</w:t></w:r></w:sdtContent></w:sdt></w:p>
        <w:tbl><w:tblPr><w:tblCaption w:val="{NAME}"/><w:tblDescription w:val="{NAME}"/></w:tblPr><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>{picture}{shape}
        <w:sectPr><w:headerReference w:type="default" r:id="rIdHead"/><w:footerReference w:type="default" r:id="rIdFoot"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1400" w:bottom="1400" w:left="1400" w:right="1400" w:header="700" w:footer="700" w:gutter="0"/></w:sectPr>"#,
        p(&format!("Celda {NAME}"))
    );
    let set = |q: &mut ooxml::Package, n: &str, s: String| q.set(n, s.into_bytes());
    set(&mut q, "word/document.xml", format!("<w:document {w}><w:body>{body}</w:body></w:document>"));
    set(&mut q, "word/header1.xml", format!("<w:hdr {w}>{}</w:hdr>", p(&format!("Cabecera {NAME}"))));
    set(&mut q, "word/footer1.xml", format!("<w:ftr {w}>{}</w:ftr>", p(&format!("Pie {NAME}"))));
    set(&mut q, "word/footnotes.xml", format!("<w:footnotes {w}><w:footnote w:id=\"2\">{}</w:footnote></w:footnotes>", p(&format!("Nota {NAME}"))));
    set(&mut q, "word/comments.xml", format!("<w:comments {w}><w:comment w:id=\"0\" w:author=\"{NAME}\" w:initials=\"Q\">{}</w:comment></w:comments>", p(&format!("Comentario {NAME}"))));
    q.set("word/media/photo.jpg", photo());
    set(&mut q, "word/media/drawing.svg", format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="90" height="90"><title>{NAME}</title><text x="5" y="20">Quinta</text><text x="45" y="20">nilla</text></svg>"#));
    q.set("docProps/thumbnail.jpeg", photo());
    set(&mut q, "docProps/core.xml", format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Caso {NAME}</dc:title><dc:creator>{NAME}</dc:creator><dc:subject>{NAME}</dc:subject><cp:keywords>{NAME}</cp:keywords></cp:coreProperties>"#));
    let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let mut more = String::new();
    for (id, kind, to) in [("rIdHead", "header", "header1.xml"), ("rIdFoot", "footer", "footer1.xml"), ("rIdNotes", "footnotes", "footnotes.xml"), ("rIdSaid", "comments", "comments.xml"), ("rIdPhoto", "image", "media/photo.jpg"), ("rIdDrawing", "image", "media/drawing.svg")] {
        more += &format!(r#"<Relationship Id="{id}" Type="{base}/{kind}" Target="{to}"/>"#);
    }
    more += &format!(r#"<Relationship Id="rIdWeb" Type="{base}/hyperlink" Target="https://a.es/{NAME}" TargetMode="External"/>"#);
    rels = rels.replace("</Relationships>", &format!("{more}</Relationships>"));
    set(&mut q, "word/_rels/document.xml.rels", rels);
    let mut types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut more = String::from(r#"<Default Extension="jpg" ContentType="image/jpeg"/><Default Extension="svg" ContentType="image/svg+xml"/><Default Extension="jpeg" ContentType="image/jpeg"/>"#);
    for (part, k) in [("header1", "header"), ("footer1", "footer"), ("footnotes", "footnotes"), ("comments", "comments")] {
        if !types.contains(&format!("/word/{part}.xml")) {
            more += &format!(r#"<Override PartName="/word/{part}.xml" ContentType="{kind}.{k}+xml"/>"#);
        }
    }
    types = types.replace("</Types>", &format!("{more}</Types>"));
    set(&mut q, "[Content_Types].xml", types);
    q.write().unwrap()
}
fn open_it() -> Bench {
    let mut b = bench("");
    let i = b.app.current;
    let App { tabs, fonts, .. } = &mut b.app;
    let Some(View::Word(v)) = tabs.get_mut(i).map(|p| &mut p.view) else { panic!("a document") };
    v.set_editor(document::edit::Editor::new(everywhere()).unwrap(), fonts);
    b.app.tabs[i].title = format!("{NAME}.docx");
    let words = || NAME.to_string();
    b.app.tabs[i].props = Some(Box::new((ooxml::properties::Properties { title: words(), author: words(), words: words(), ..Default::default() }, false)));
    b.paint();
    b
}

#[test]
fn it_is_in_no_part_of_the_pdf() {
    let mut b = open_it();
    // It was read, so that not finding it later means something. Hidden text is not even read.
    let read = format!("{:?}", vw(&mut b).document().unwrap());
    for s in ["Cabecera", "Pie Quin", "Nota Quin", "Comentario", "Borrado", "Nuevo", "Cuadro", "Celda", "Foto de", "a.es/Quin"] {
        assert!(read.contains(s), "{s} is not read");
    }
    b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
    set(&mut b, 0, NAME);
    accept(&mut b);
    let (pdf, name) = pdf_of(&mut b);
    let s = said(&pdf);
    for seen in ["Cabecera", "Pie", "Nota", "Texto a la vista", "Nuevo", "Cuadro", "Celda", "enlace"] {
        assert!(s.contains(seen), "{seen} is still there");
    }
    let s = s.to_lowercase();
    for w in ["quintanilla", "quinta", "nilla", "comentario", "borrado", "oculto"] {
        assert!(!s.contains(w), "{w}: {:?}", s.find(w).map(|i| s.get(i.saturating_sub(60)..i + 60)));
    }
    assert!(!name.to_lowercase().contains("quinta"));
    // Of the photo, only the half that is seen.
    let mut photos = 0;
    let mut at = 0;
    while let Some(i) = pdf[at..].windows(4).position(|w| w == [0xFF, 0xD8, 0xFF, 0xE0]).map(|i| i + at) {
        let im = render::image_read::decode(&pdf[i..]).expect("a JPEG").into_rgb8();
        assert!(im.width() == 8 && im.pixels().all(|p| p[0] < 100 && p[2] > 100));
        (photos, at) = (photos + 1, i + 4);
    }
    assert_eq!(photos, 1);
    // Neither as it is written nor in UTF-16, in a file read as it is: a picture goes without inflating.
    let low = pdf.to_ascii_lowercase();
    let wide: Vec<u8> = "quintanilla".bytes().flat_map(|c| [0, c]).collect();
    assert!(![b"quintanilla".as_slice(), &wide].iter().any(|w| low.windows(w.len()).any(|x| x == *w)));
}

/// The bytes after each `key` of a dictionary, if it is a string: as written or in hexadecimal.
fn values(b: &[u8], key: &str) -> Vec<Vec<u8>> {
    let mut o = vec![];
    for (i, _) in b.windows(key.len()).enumerate().filter(|x| x.1 == key.as_bytes()) {
        let rest = &b[i + key.len()..];
        let rest = &rest[rest.iter().take_while(|c| **c == b' ').count()..];
        match rest {
            [b'<', b'<', ..] => {}
            [b'<', r @ ..] => {
                let h: Vec<u8> = r.iter().take_while(|c| **c != b'>').filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
                o.push(h.chunks(2).map(|c| c[0] << 4 | c.get(1).unwrap_or(&0)).collect());
            }
            [b'(', r @ ..] => {
                let (mut v, mut deep, mut k) = (vec![], 1, 0);
                while k < r.len() {
                    match r[k] {
                        b'\\' if r.get(k + 1).is_some_and(|c| (b'0'..b'8').contains(c)) => {
                            let d: Vec<u8> = r[k + 1..].iter().take(3).take_while(|c| (b'0'..b'8').contains(c)).copied().collect();
                            v.push(d.iter().fold(0u32, |a, c| a * 8 + (*c - b'0') as u32) as u8);
                            k += d.len();
                        }
                        b'\\' => {
                            k += 1;
                            v.extend(r.get(k));
                        }
                        c => {
                            deep += (c == b'(') as i32 - (c == b')') as i32;
                            if deep == 0 {
                                break;
                            }
                            v.push(c);
                        }
                    }
                    k += 1;
                }
                o.push(v);
            }
            _ => {}
        }
    }
    o
}
fn text_of(v: &[u8]) -> String {
    let wide = |v: &[u8]| String::from_utf16_lossy(&v.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>());
    if v.starts_with(&[0xFE, 0xFF]) { wide(&v[2..]) } else { String::from_utf8_lossy(v).into_owned() }
}
/// What each part of a PDF says, taken from its own bytes, inflated: no reader of ours in between.
fn parts(pdf: &[u8], name: &str) -> Vec<(&'static str, String)> {
    let streams = inflated(pdf);
    let mut all = pdf.to_vec();
    streams.iter().for_each(|s| all.extend(s));
    let is = |s: &[u8], w: &[u8]| s.windows(w.len()).any(|x| x == w);
    let hex = |s: &str| -> Vec<u8> { (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect() };
    // The glyphs of each font with their letters, as its ToUnicode says.
    let mut fonts: Vec<std::collections::HashMap<Vec<u8>, String>> = vec![];
    for s in streams.iter().filter(|s| is(s, b"beginbfchar") || is(s, b"beginbfrange")) {
        let s = String::from_utf8_lossy(s);
        assert!(!s.contains("beginbfrange"), "this test does not read them");
        let mut m = std::collections::HashMap::new();
        for b in s.split("beginbfchar").skip(1) {
            let v: Vec<Vec<u8>> = b.split("endbfchar").next().unwrap().split('<').skip(1).filter_map(|x| x.split('>').next()).map(hex).collect();
            for c in v.chunks_exact(2) {
                m.insert(c[0].clone(), text_of(&[&[0xFE, 0xFF], &c[1][..]].concat()));
            }
        }
        fonts.push(m);
    }
    assert!(!fonts.is_empty(), "the fonts say their letters");
    let letters = fonts.iter().flat_map(|m| m.values().cloned()).collect::<Vec<_>>().join("\n");
    // Every string of the pages with each of the fonts: with its own one, it is what is read.
    let mut content = String::new();
    for s in streams.iter().filter(|s| is(s, b" Tf")) {
        let s = String::from_utf8_lossy(s);
        for m in &fonts {
            let bytes = m.keys().next().map_or(2, Vec::len);
            for t in s.split("BT").skip(1) {
                let glyphs = t.split("ET").next().unwrap().split('<').skip(1).filter_map(|x| x.split('>').next()).filter(|x| x.bytes().all(|c| c.is_ascii_hexdigit())).flat_map(hex).collect::<Vec<_>>();
                content.extend(glyphs.chunks_exact(bytes).filter_map(|c| m.get(c)).map(String::as_str));
                content.push('\n');
            }
        }
    }
    let of = |keys: &[&str]| keys.iter().flat_map(|k| values(&all, k)).map(|v| text_of(&v)).collect::<Vec<_>>().join("\n");
    let xmp: String = streams.iter().map(|s| &s[..]).chain([pdf]).filter(|s| is(s, b"<x:xmpmeta")).map(|s| { let s = String::from_utf8_lossy(s); s[s.find("<x:xmpmeta").unwrap()..].split("</x:xmpmeta").next().unwrap().to_string() }).collect();
    vec![
        ("content", content),
        ("ToUnicode", letters),
        ("titles and bookmarks", of(&["/Title"])),
        ("metadata", of(&["/Author", "/Subject", "/Keywords", "/Creator", "/Producer"]) + &xmp),
        ("tags", of(&["/Alt", "/ActualText", "/E", "/T", "/Lang", "/ID"])),
        ("links", of(&["/URI", "/Contents", "/Dest", "/D", "/TU"])),
        ("files", of(&["/F", "/UF", "/Desc"]) + "\n" + name),
        ("everything", String::from_utf8_lossy(&all).into_owned()),
    ]
}

#[test]
fn inflated_bytes_of_every_part() {
    let of = |text: &str| {
        let mut b = open_it();
        b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
        set(&mut b, 0, text);
        accept(&mut b);
        let (pdf, name) = pdf_of(&mut b);
        parts(&pdf, &name)
    };
    // The same document with something else covered: there the name is in every part, so it is looked for well.
    let with = of("Texto a la vista");
    let part = |v: &[(&str, String)], n: &str| v.iter().find(|p| p.0 == n).unwrap().1.clone();
    for n in ["content", "titles and bookmarks", "tags", "links", "files"] {
        assert!(part(&with, n).contains(NAME), "{n}: {:?}", part(&with, n));
    }
    // The heading and the title of the file.
    assert!(part(&with, "titles and bookmarks").lines().any(|l| l == NAME) && part(&with, "titles and bookmarks").contains("Caso de Quin"));
    // Only the name has a Q: covered, not even its glyph stays in the font.
    assert!(part(&with, "ToUnicode").contains('Q'));
    let without = of(NAME);
    assert!(part(&without, "content").replace('\n', " ").contains("Texto a la vista") && !part(&without, "ToUnicode").contains('Q'));
    for (n, s) in without {
        let s = s.to_lowercase();
        for w in ["quintanilla", "quinta", "nilla"] {
            assert!(!s.contains(w), "{n}: {w}");
        }
    }
}

const FAINT: &str = "<w14:textFill xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w14:solidFill><w14:srgbClr w14:val=\"FF0000\"><w14:alpha w14:val=\"60000\"/></w14:srgbClr></w14:solidFill></w14:textFill>";
const TURNED: &str = "<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/>";
/// What a covered word was dressed with does not measure it: two words of other widths, and of as
/// many letters, give the same file.
#[test]
fn what_dresses_a_covered_word_does_not_measure_it() {
    let kinds = [
        ("plain", ""),
        ("underlined", "<w:u w:val=\"single\"/>"),
        ("double", "<w:strike/><w:u w:val=\"double\" w:color=\"FF0000\"/>"),
        ("wave", "<w:dstrike/><w:u w:val=\"wave\"/>"),
        ("shaded", "<w:u w:val=\"single\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFFF00\"/>"),
        ("raised", "<w:position w:val=\"16\"/><w:u w:val=\"single\"/>"),
        ("small and raised", "<w:strike/><w:u w:val=\"single\"/><w:vertAlign w:val=\"superscript\"/>"),
        ("wide", "<w:spacing w:val=\"60\"/><w:w w:val=\"150\"/><w:u w:val=\"thick\"/>"),
        ("boxed", "<w:bdr w:val=\"single\" w:sz=\"8\" w:space=\"1\" w:color=\"FF0000\"/>"),
        ("capitals", "<w:smallCaps/><w:outline/><w:shadow/><w:u w:val=\"single\"/>"),
        ("transparent", FAINT),
        ("transparent and underlined", &format!("<w:strike/><w:u w:val=\"single\"/>{FAINT}")),
        ("turned", TURNED),
        ("turned, transparent and underlined", &format!("<w:u w:val=\"single\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFFF00\"/>{TURNED}{FAINT}")),
    ];
    let mut bad = vec![];
    for ((kind, look), align) in kinds.iter().flat_map(|k| [(k, "left"), (k, "both"), (k, "right")]) {
        let files = ["MMMMMMMMMMMM", "iiiiiiiiiiii"].map(|name| {
            let mut q = document::blank::template();
            let r = |look: &str, t: &str| format!("<w:r><w:rPr>{look}</w:rPr><w:t xml:space=\"preserve\">{t}</w:t></w:r>");
            let more = "de la otra parte y de los testigos que firman con ella ".repeat(3);
            let body = format!("<w:p><w:pPr><w:jc w:val=\"{align}\"/></w:pPr>{}{}{}</w:p><w:p>{}</w:p>", r("", "Firma ante el notario "), r(look, name), r("", &format!(" en nombre {more}")), r(look, name));
            q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>").into_bytes());
            let mut b = bench("");
            let i = b.app.current;
            let App { tabs, fonts, .. } = &mut b.app;
            let Some(View::Word(v)) = tabs.get_mut(i).map(|p| &mut p.view) else { panic!("a document") };
            v.set_editor(document::edit::Editor::new(q.write().unwrap()).unwrap(), fonts);
            b.app.tabs[i].title = "x.docx".into();
            b.paint();
            b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
            set(&mut b, 0, name);
            accept(&mut b);
            let (mut t, _) = b.app.redacted_job().unwrap();
            let dir = testdir::TempDir::new("redact-dressed");
            t.op.created = Some(1);
            t.target = crate::ui::paper::Target::File(dir.path().join("x.pdf"));
            crate::ui::paper::compose(t, "x", &std::sync::atomic::AtomicBool::new(false)).unwrap();
            let mut f = std::fs::read(dir.path().join("x.pdf")).unwrap();
            // The six letters before the name of a font only count the fonts written so far.
            for i in 6..f.len() {
                if f[i] == b'+' && f[i - 6..i].iter().all(|c| c.is_ascii_uppercase()) {
                    f[i - 6..i].fill(b'A');
                }
            }
            f
        });
        assert!(said(&files[0]).contains("notario"), "{kind}");
        if files[0] != files[1] {
            bad.push((kind, align));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
