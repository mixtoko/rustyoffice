//! What is set on objects (text frame, crop, effects, tables, links, comments) goes to ODP and
//! back without changing.
use super::*;
use presentation::edit::*;
use presentation::{ClickAction, Fit, Shadow, ShapeView, Spacing, JUMPS};

/// 2x2 pixels.
const PNG64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFElEQVR4nGP8z8Dwn4GBgYGJAQoAHgQCAbyTTGkAAAAASUVORK5CYII=";

const LOOK: ooxml::picture::Look = ooxml::picture::Look { bright: -0.1, contrast: 0.3, tone: ooxml::picture::Tone::Grey, alpha: 0.5, clear: None };

pub fn sample() -> Vec<u8> {
    let mut e = Editor::blank();
    let mut f = render::Fonts::default();
    let empty = e.layouts().iter().position(|n| n == "En blanco").unwrap();
    for i in 0..3 {
        e.new_slide(Some(i), empty).unwrap();
    }
    e.delete_slide(0).unwrap();
    // A box with its frame and its paragraphs.
    let b = e.insert_shape(0, 0, [40., 40., 300., 160.]).unwrap();
    let (_, shapes) = e.draw(0, &mut f).unwrap();
    let body = shapes.iter().find(|s| s.id == b).unwrap().text.as_ref().unwrap().body;
    let (body, p) = e.write(0, b, body, BodyPos::default(), BodyPos::default(), "Uno", &[]).unwrap();
    let (body, p) = e.split(0, b, body, p, p).unwrap();
    let (body, p) = e.write(0, b, body, p, p, "Dos", &[]).unwrap();
    let (body, p) = e.split(0, b, body, p, p).unwrap();
    let (body, _) = e.write(0, b, body, p, p, "Tres x2", &[]).unwrap();
    let act = [(0, 0); 3];
    let body = e.paragraphs(0, b, body, 0, 1, ParaFormat::Number("alphaUcPeriod", 3), &act).unwrap();
    let body = e.paragraphs(0, b, body, 2, 2, ParaFormat::Sign(SIGNS[2]), &act).unwrap();
    let body = e.paragraphs(0, b, body, 0, 2, ParaFormat::Spacing { line: Some(Spacing::Lines(1.5)), before: Some(Spacing::Points(6.)), after: Some(Spacing::Points(3.)) }, &act).unwrap();
    let body = e.format_value(0, b, body, BodyPos { p: 2, i: 6 }, BodyPos { p: 2, i: 7 }, &TextFormat::Baseline(30)).unwrap();
    let mixed = [TextFormat::UnderlineKind(Some(document::Underline::Wave), Some(0x00AA00)), TextFormat::DoubleStrike, TextFormat::Caps(2), TextFormat::Spacing(1.5), TextFormat::Highlight(Some(0xFFFF00))];
    let body = e.format_values(0, b, body, BodyPos { p: 2, i: 0 }, BodyPos { p: 2, i: 4 }, &mixed).unwrap();
    let body = e.link(0, b, body, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 3 }, Some(&ClickAction::Slide(2))).unwrap();
    e.link(0, b, body, BodyPos { p: 1, i: 0 }, BodyPos { p: 1, i: 3 }, Some(&ClickAction::Jump(0))).unwrap();
    e.set_text_frame(0, &[b], FrameChange { insets: [Some(14.), Some(7.), Some(21.), Some(3.)], fit: Some(Fit::None), wrap: Some(true), anchor: Some(2), columns: Some(2), gap: Some(20.), ..Default::default() }).unwrap();
    e.set_shadow(0, &[b], Some(Shadow { color: 0x102030, opacity: 0.4, blur: 6., distance: 10., angle: 45. })).unwrap();
    e.set_keep_ratio(0, &[b], true).unwrap();
    // Pictures.
    let png = crate::text::base64(PNG64).unwrap();
    let p1 = e.insert_image(0, png.clone(), "png", 200, 200).unwrap();
    e.set_boxes(0, &[(p1, [400., 40., 200., 100.])]).unwrap();
    e.set_crop(0, p1, [0.25, 0., 0.1, 0.5], [400., 40., 200., 100.]).unwrap();
    let p2 = e.insert_image(0, png, "png", 200, 200).unwrap();
    e.set_boxes(0, &[(p2, [640., 40., 200., 100.])]).unwrap();
    e.set_corner(0, &[(p2, [640., 40., 200., 100.])], 20.).unwrap();
    e.set_transparency(0, &[p2], 40).unwrap();
    e.set_keep_ratio(0, &[p2], false).unwrap();
    e.set_picture_look(0, &[p1], LOOK).unwrap();
    // What a click does.
    for (i, ids, c) in [(0, p1, ClickAction::Slide(1)), (0, p2, ClickAction::Web("https://example.org/a?b=1&c=2".into())), (0, b, ClickAction::Jump(4))] {
        e.set_click_action(i, &[ids], Some(&c)).unwrap();
    }
    // A table.
    let t = e.insert_table(1, 4, 4).unwrap();
    let styled = TableLook { style: ooxml::table_styles::id(ooxml::table_styles::Family::Medium, 2), flags: [true, true, true, true, false, false] };
    e.set_table_look(1, t, &styled, true).unwrap();
    e.merge_cells(1, t, CellRange::new((1, 1), (2, 2))).unwrap();
    e.set_cells(1, t, CellRange::new((3, 1), (3, 1)), CellChange { fill: Some(Some(0x00FF00)), outside: [Some(Some((3., 0xFF0000, 0))); 4], anchor: Some(1), margins: [Some(10.), None, None, None], ..Default::default() }).unwrap();
    let c0 = e.draw(1, &mut f).unwrap().1.iter().find(|s| s.id == t).unwrap().cells[0].text.body;
    e.write(1, t, c0, BodyPos::default(), BodyPos::default(), "Cabecera", &[]).unwrap();
    // Comments.
    e.add_comment(0, "Ana Pérez", "Falta la fuente\ny el año", (10., 20.)).unwrap();
    e.add_comment(2, "Luis", "<Bien> & \"claro\"", (300., 200.)).unwrap();
    e.bytes().unwrap()
}

/// Everything the engine sees of the objects, as text.
pub fn seen(b: Vec<u8>) -> Vec<String> {
    let mut e = Editor::new(b).unwrap();
    let mut f = render::Fonts::default();
    let mut o = vec![];
    let r = |v: f32| (v * 5.).round() / 5.;
    for i in 0..e.num() {
        let (_, shapes): (_, Vec<ShapeView>) = e.draw(i, &mut f).unwrap();
        for s in &shapes {
            let mut l = s.look.clone();
            if let Some(s) = &mut l.shadow {
                (s.blur, s.distance, s.angle, s.opacity) = (r(s.blur), r(s.distance), s.angle.round(), (s.opacity * 100.).round());
            }
            l.corner = l.corner.map(r);
            l.crop = l.crop.map(|c| c.map(|v| (v * 100.).round()));
            if let Some(p) = e.picture_look(i, s.id) {
                o.push(format!("  {:.2} {:.2} {:?} {:.2}", p.bright, p.contrast, p.tone, p.alpha));
            }
            o.push(format!("{i} {} {:?} {l:?} {:?}", s.rotation, s.bbox.map(r), e.click_action(i, s.id)));
            for t in s.text.iter().chain(s.cells.iter().map(|c| &c.text)) {
                let mut fr = t.frame.clone();
                (fr.insets, fr.gap) = (fr.insets.map(r), r(fr.gap));
                o.push(format!("  {fr:?}"));
                for (k, p) in t.paragraphs.iter().enumerate() {
                    let text = e.logical(i, t.body, k);
                    let rises: Vec<i8> = t.checkpoints.iter().filter(|h| h.para == k && h.end > h.begin).map(|h| h.letter.rise).collect();
                    let kinds: Vec<_> = t.checkpoints.iter().filter(|h| h.para == k && h.end > h.begin).map(|h| (h.letter.line, h.letter.line_color, h.letter.double_strike, h.letter.caps, h.letter.spacing, h.letter.fill)).collect();
                    let color: Vec<_> = t.checkpoints.iter().filter(|h| h.para == k && h.end > h.begin).map(|h| (h.letter.color, h.letter.bold)).collect();
                    o.push(format!("    {text:?} {} {} {:?} {:?} {:?} {:?} {} {} {} {} {rises:?} {color:?} {kinds:?} {:?}", p.align, p.level, p.line, p.before, p.after, p.sign, p.bullet, p.start, r(p.left), r(p.indent), e.link_range(i, t.body, BodyPos { p: k, i: 1 }).map(|l| l.0)));
                }
            }
            for c in &s.cells {
                o.push(format!("  cell {} {} {} {} {:?}", c.row, c.col, c.rows, c.cols, c.bbox.map(r)));
            }
            if let Some(l) = e.table_look(i, s.id) {
                o.push(format!("  {l:?}"));
            }
        }
        for c in e.comments(i).iter() {
            o.push(format!("  {} {} {} {:?} {:?}", c.author, c.initials, c.date, c.text, (r(c.at.0), r(c.at.1))));
        }
    }
    o
}
/// Which cells of the table have a fill of their own.
fn cell_xml(b: &[u8]) -> Vec<bool> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let s = String::from_utf8(q.part("ppt/slides/slide2.xml").unwrap()).unwrap();
    s.split("<a:tcPr").skip(1).map(|c| c.split("</a:tcPr>").next().unwrap().ends_with("Fill>")).collect()
}

#[test]
fn a_transparent_colour_goes_to_odp() {
    let mut e = Editor::blank();
    for clear in [Some([255; 3]), Some([9; 3]), None] {
        let p = e.insert_image(0, crate::two_pixels(), "png", 200, 100).unwrap();
        e.set_picture_look(0, &[p], ooxml::picture::Look { clear, ..Default::default() }).unwrap();
    }
    let o = from_pptx(&e.bytes().unwrap()).unwrap();
    assert_eq!(crate::first_pixels(&o.bytes), [0, 255, 255]);
}
/// What is behind a table in a themed style goes to its cells, tinged by their bands.
#[test]
fn a_themed_table_goes_to_odp() {
    let mut e = Editor::blank();
    let t = e.insert_table(0, 3, 2).unwrap();
    let style = "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}";
    e.set_table_look(0, t, &TableLook { style: style.into(), flags: [true, false, true, false, false, false] }, true).unwrap();
    let o = from_pptx(&e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert_eq!(x.matches("<table:table-cell").count(), 6);
    let cells = x.split("<style:style ").filter(|s| s.contains("style:family=\"table-cell\"") && (s.contains("draw:fill=\"solid\"") || s.contains("draw:fill=\"gradient\""))).count();
    assert!(cells >= 2, "header, band and none: {cells} {x}");
    // And back it is the same style again, that other programs find in the file.
    let mut e = Editor::new(to_pptx(&o.bytes).unwrap().bytes).unwrap();
    let id = e.draw(0, &mut render::Fonts::default()).unwrap().1.last().unwrap().id;
    assert_eq!(e.table_look(0, id).unwrap().style, style);
}
#[test]
fn objects_go_to_odp_and_back() {
    let a = sample();
    let odp = from_pptx(&a).unwrap();
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    let back = to_pptx(&odp.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let (x, y) = (seen(a.clone()), seen(back.bytes.clone()));
    for (x, y) in x.iter().zip(&y) {
        assert_eq!(x, y);
    }
    assert_eq!(x.len(), y.len());
    // Only the cell filled by hand says so: the rest is in the style.
    assert_eq!(cell_xml(&back.bytes).iter().filter(|f| **f).count(), 1, "{:?}", cell_xml(&back.bytes));
    assert_eq!(JUMPS.len(), 6);
}
#[test]
fn objects_go_to_a_drawing_and_back() {
    // Once: its comments carry the time they were made.
    let a = sample();
    let back = to_pptx(&from_pptx_drawing(&a).unwrap().bytes).unwrap();
    let (x, y) = (seen(a), seen(back.bytes));
    // Drawings have no show, so its moves are lost, and only those.
    for (x, y) in x.iter().zip(&y).filter(|(x, _)| !x.contains("Jump")) {
        assert_eq!(x, y);
    }
}
#[test]
fn names_of_pages_in_links() {
    let pages = ["Inicio".to_string(), "page2".into(), "Los datos".into()];
    let f = |s: &str| super::links::from_href(s, &pages);
    assert_eq!(f("#Inicio").as_deref(), Some("#slide:0"));
    assert_eq!(f("#Los%20datos").as_deref(), Some("#slide:2"));
    assert_eq!(f("#Diapositiva 2").as_deref(), Some("#slide:1"));
    assert_eq!(f("#page#action?jump=endshow").as_deref(), Some("#show:endshow"));
    assert_eq!(f("https://example.org").as_deref(), Some("https://example.org"));
    for bad in ["#Diapositiva 9", "#otra", "#7", "inside.pdf", "javascript:x", "#action?jump=quit"] {
        assert_eq!(f(bad), None, "{bad}");
    }
}
#[test]
#[ignore = "writes the sample to look at it with other programs"]
fn write_sample() {
    let Ok(d) = std::env::var("SAMPLE_DIR") else { return };
    let a = sample();
    std::fs::write(format!("{d}/objects.odp"), from_pptx(&a).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/objects.odg"), from_pptx_drawing(&a).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/objects.pptx"), a).unwrap();
    // What another program saved, as it is read.
    for f in ["odp", "pptx"] {
        if let Ok(b) = std::fs::read(format!("{d}/back.{f}")) {
            let b = if f == "odp" { to_pptx(&b).unwrap().bytes } else { b };
            std::fs::write(format!("{d}/back.{f}.txt"), seen(b).join("\n")).unwrap();
        }
    }
    std::fs::write(format!("{d}/objects.txt"), seen(sample()).join("\n")).unwrap();
}

#[test]
fn links_to_files() {
    let mut e = Editor::blank();
    let files = ["report 1.pdf", "../data/b.xlsx#Sheet1", "file:///home/ana/c.odt", "C:\\docs\\d.docx"];
    let ids: Vec<u32> = files.iter().map(|f| {
        let id = e.insert_shape(0, 0, [10., 10., 100., 50.]).unwrap();
        e.set_click_action(0, &[id], Some(&ClickAction::File(f.to_string()))).unwrap();
        id
    }).collect();
    let body = e.draw(0, &mut Default::default()).unwrap().1.iter().find(|s| s.id == ids[0]).unwrap().text.as_ref().unwrap().body;
    let (body, end) = e.write(0, ids[0], body, BodyPos::default(), BodyPos::default(), "text", &[]).unwrap();
    e.link(0, ids[0], body, BodyPos::default(), end, Some(&ClickAction::File("t.pdf".into()))).unwrap();
    assert!(e.set_click_action(0, &[ids[0]], Some(&ClickAction::File("javascript:x".into()))).is_err());
    let targets = |b: Vec<u8>| -> Vec<String> {
        let mut e = Editor::new(b).unwrap();
        let p = e.draw(0, &mut Default::default()).unwrap().0;
        p.links.iter().filter_map(|l| match e.action_of(&l.target)? {
            ClickAction::File(f) => Some(f),
            _ => None,
        }).collect()
    };
    let pptx = e.bytes().unwrap();
    let first = targets(pptx.clone());
    assert_eq!(first.len(), 5);
    let odp = from_pptx(&pptx).unwrap().bytes;
    let x = draw_tests::part(&odp, "content.xml");
    // In ODF the document counts as a folder.
    for h in ["\"../report%201.pdf\"", "\"../../data/b.xlsx#Sheet1\"", "\"file:///home/ana/c.odt\"", "\"file:///C:/docs/d.docx\"", "\"../t.pdf\""] {
        assert!(x.contains(&format!("xlink:href={h}")), "{h}");
    }
    let back = to_pptx(&odp).unwrap().bytes;
    let mut again = targets(back);
    again.sort();
    let mut want = vec!["report%201.pdf", "../data/b.xlsx#Sheet1", "file:///home/ana/c.odt", "file:///C:/docs/d.docx", "t.pdf"];
    want.sort();
    assert_eq!(again, want);
}
#[test]
fn title_file_and_author() {
    let mut e = Editor::blank();
    e.set_path(Some("/tmp/Talk.pptx"));
    e.set_author("Ada");
    let id = e.insert_text_box(0, [50., 50., 600., 40.]).unwrap();
    let body = e.draw(0, &mut Default::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
    let start = presentation::edit::BodyPos::default();
    for f in [TextField::Author, TextField::File, TextField::Title] {
        e.insert_field(0, id, body, start, start, f, &[]).unwrap();
    }
    let footer = presentation::edit::Footer { text: Some("&[title] - &[file]".into()), ..Default::default() };
    e.set_footer(&[0], &footer, false).unwrap();
    e.poner_nombre_pagina(0, "Start").unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let x = draw_tests::part(&odp, "content.xml");
    for t in ["<loext:page-name>", "<text:file-name text:display=\"name-and-extension\">Talk.pptx<", "<text:author-name text:fixed=\"true\">Ada<", "ro:fields="] {
        assert!(x.contains(t), "{t} in {x}");
    }
    // LibreOffice puts a space before the author each time.
    let spaced = super::tests::relayout(&odp, &|n, x| if n == "content.xml" { x.replace(">Ada<", ">  Ada<") } else { x });
    let again = from_pptx(&to_pptx(&spaced).unwrap().bytes).unwrap().bytes;
    assert!(draw_tests::part(&again, "content.xml").contains(">Ada</text:author-name>"));
    let mut e = Editor::new(to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!(e.footer(0), footer);
    e.set_path(Some("Other.odp"));
    let t = e.draw(0, &mut Default::default()).unwrap().0.text();
    assert!(t.matches("Other.odp").count() == 2 && t.matches("Start").count() == 2 && t.contains("Ada"), "{t}");
}
#[test]
fn numbers_of_the_slides() {
    let mut e = Editor::blank();
    let id = e.insert_text_box(0, [50., 50., 300., 40.]).unwrap();
    let body = e.draw(0, &mut Default::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
    let start = presentation::edit::BodyPos::default();
    let (body, end) = e.insert_field(0, id, body, start, start, TextField::Number, &[]).unwrap();
    e.insert_field(0, id, body, end, end, TextField::Count, &[]).unwrap();
    e.duplicate(0).unwrap();
    e.set_first_number(7).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let x = draw_tests::part(&odp, "content.xml");
    assert!(x.contains("ro:first-number=\"7\"") && x.contains("<text:page-count>"));
    let mut e = Editor::new(to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!(e.first_number(), 7);
    let text = |e: &mut Editor| e.draw(1, &mut Default::default()).unwrap().0.text();
    assert!(text(&mut e).contains("82"));
    // It is written again when there are more.
    let before = e.version(1);
    e.duplicate(0).unwrap();
    assert!(e.version(1) != before && text(&mut e).contains("83"));
}

/// The place and the size of every kind of object stay protected, in slides and in drawings.
#[test]
fn protected_objects_stay_so() {
    let mut e = Editor::blank();
    let boxes = [[100., 100., 80., 60.], [300., 100., 80., 60.], [100., 300., 80., 60.]];
    let ids: Vec<u32> = boxes.iter().map(|b| e.insert_shape(0, 0, *b).unwrap()).collect();
    let line = e.insert_line(0, (10., 10.), (90., 50.), ["none", "none"], [None, None]).unwrap();
    let curve = e.insert_freeform(0, &[(500., 100.), (550., 150.), (600., 90.)], false).unwrap();
    let text = e.insert_text_box(0, [500., 300., 100., 40.]).unwrap();
    let picture = e.insert_image(0, crate::text::base64(PNG64).unwrap(), "png", 20, 20).unwrap();
    let table = e.insert_table(0, 2, 2).unwrap();
    let group = e.group_shapes(0, &[(ids[0], boxes[0]), (ids[1], boxes[1])]).unwrap();
    for (k, id) in [ids[2], line, curve, text, picture, table, group].into_iter().enumerate() {
        e.set_lock(0, &[id], Some(k % 3 != 1), Some(k % 3 != 2)).unwrap();
    }
    let locks = |b: Vec<u8>| -> Vec<(bool, bool)> {
        let v = Editor::new(b).unwrap().draw(0, &mut render::Fonts::default()).unwrap().1;
        v.iter().filter(|s| s.placeholder.is_none()).map(|s| (s.lock.place, s.lock.size)).collect()
    };
    let b = e.bytes().unwrap();
    let was = locks(b.clone());
    assert_eq!(was.len(), 7);
    assert!(was.iter().all(|l| l.0 || l.1));
    let odp = super::from_pptx(&b).unwrap();
    assert_eq!(locks(super::to_pptx(&odp.bytes).unwrap().bytes), was);
    let odg = super::from_pptx_drawing(&b).unwrap();
    assert_eq!(locks(super::to_pptx(&odg.bytes).unwrap().bytes), was);
}

/// A gradient of a turned or mirrored shape is seen the same in ODF, where it does neither.
#[test]
fn gradients_of_turned_shapes() {
    use super::model::{Fill, Rect};
    let mut e = Editor::blank();
    e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    let base = e.bytes().unwrap();
    let with = |attr: &str, turns: &str, way: &str| {
        let mut q = ooxml::Package::from_bytes(base.clone()).unwrap();
        let n = "ppt/slides/slide1.xml";
        let s = String::from_utf8(q.part(n).unwrap()).unwrap();
        // The one just put in is the last.
        let (pr, end) = (s.rfind("<a:xfrm").unwrap(), s.rfind("</a:prstGeom>").unwrap() + 13);
        let fill = format!("<a:gradFill{turns}><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>{way}</a:gradFill>");
        q.set(n, format!("{}<a:xfrm {attr}{}{fill}{}", &s[..pr], &s[pr + 7..end], &s[end..]).into_bytes());
        q.write().unwrap()
    };
    let gradient = |b: &[u8]| match super::tests::pptx_model(b).slides[0].shapes.last().unwrap() {
        super::model::Shape { fill: Some(Fill::Gradient(g)), bbox, .. } => (g.clone(), *bbox),
        f => panic!("{f:?}"),
    };
    let line = "<a:lin ang=\"1800000\" scaled=\"0\"/>";
    // In ODF angles go the other way, from below.
    for (attr, turns, own, page) in [
        ("", "", 30., 60.),
        ("flipH=\"1\"", "", 30., 300.),
        ("rot=\"5400000\"", "", 30., 330.),
        ("rot=\"5400000\" flipV=\"1\"", "", 30., 30.),
        ("rot=\"5400000\"", " rotWithShape=\"0\"", 30., 60.),
        ("rot=\"10800000\" flipH=\"1\"", " rotWithShape=\"0\"", 30., 300.),
    ] {
        let a = with(attr, turns, line);
        assert!((gradient(&a).0.angle - own).abs() < 0.1, "{attr}{turns} {}", gradient(&a).0.angle);
        let odp = from_pptx(&a).unwrap().bytes;
        let x = draw_tests::part(&odp, "styles.xml") + &draw_tests::part(&odp, "content.xml");
        assert!(x.contains(&format!("draw:angle=\"{page}deg\"")), "{attr}{turns} {x}");
        let back = gradient(&to_pptx(&odp).unwrap().bytes);
        let seen = |(g, b): &(super::model::Gradient, Rect)| g.on_page(b).angle;
        assert!((seen(&back) - seen(&gradient(&a))).abs() < 0.2, "{attr}{turns}");
    }
    // The centre of a round one goes to another corner.
    let b = Rect { x: 0, y: 0, w: 200, h: 100, rot: 90., fh: true, fv: false };
    let g = gradient(&with("", "", "<a:path path=\"circle\"><a:fillToRect r=\"100000\" b=\"100000\"/></a:path>")).0;
    let c = g.on_page(&b);
    assert!((c.center.0 - 1.).abs() < 0.001 && (c.center.1 - 1.).abs() < 0.001, "{:?}", c.center);
    // Back to the shape, it is mirrored with it but does not turn.
    let inside = c.in_shape(&b);
    assert!(inside.stays && inside.center.0.abs() < 0.001 && (inside.center.1 - 1.).abs() < 0.001, "{:?}", inside.center);
    assert_eq!(inside.on_page(&b), c);
}
/// The colour of a link of a slide is that of the theme unless it says otherwise, there and back.
#[test]
fn colours_of_links() {
    use presentation::edit::TextFormat;
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [10., 10., 300., 50.]).unwrap();
    let body = e.draw(0, &mut Default::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
    let (body, end) = e.write(0, id, body, BodyPos::default(), BodyPos::default(), "web", &[TextFormat::Color(Some(0xAA5500))]).unwrap();
    let body = e.link(0, id, body, BodyPos::default(), end, Some(&ClickAction::Web("https://example.org".into()))).unwrap();
    let ink = |b: Vec<u8>| Editor::new(b).unwrap().draw(0, &mut Default::default()).unwrap().0.commands.iter().find_map(|c| if let render::Command::Text { color, .. } = c { Some(*color) } else { None }).unwrap();
    let there = |b: &[u8]| to_pptx(&from_pptx(b).unwrap().bytes).unwrap().bytes;
    let plain = e.bytes().unwrap();
    assert!(ink(plain.clone()) != 0xAA5500 && ink(plain.clone()) == ink(there(&plain)));
    e.format_value(0, id, body, BodyPos::default(), end, &TextFormat::Color(Some(0xAA5500))).unwrap();
    let own = e.bytes().unwrap();
    assert_eq!((ink(own.clone()), ink(there(&own))), (0xAA5500, 0xAA5500));
}

/// The link taken away from a text of an ODP leaves nothing of its look: neither blue nor underlined.
#[test]
fn a_link_taken_away_leaves_no_look() {
    let mut e = Editor::blank();
    let id = e.insert_text_box(0, [10., 10., 300., 50.]).unwrap();
    let (body, end) = e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "web", &[]).unwrap();
    e.link(0, id, body, BodyPos::default(), end, Some(&ClickAction::Web("https://example.org".into()))).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let mut e = Editor::new(to_pptx(&odp).unwrap().bytes).unwrap();
    let drawn = |e: &mut Editor| {
        let (page, shapes) = e.draw(0, &mut Default::default()).unwrap();
        let ink = page.commands.iter().find_map(|c| if let render::Command::Text { color, .. } = c { Some(*color) } else { None });
        let s = shapes.into_iter().find(|s| s.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.end > h.begin))).unwrap();
        (ink.unwrap(), s.id, s.text.unwrap().body)
    };
    let (ink, id, body) = drawn(&mut e);
    assert_eq!(ink, 0x0563C1);
    e.link(0, id, body, BodyPos::default(), end, None).unwrap();
    assert_eq!(drawn(&mut e).0, 0);
    let x = draw_tests::part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    assert!(!x.contains("u=\"sng\"") && !x.contains("0563C1"), "{x}");
}

/// The number of a slide with words of its own keeps them in ODF, which only says whether it is seen;
/// an empty place for it shows none.
#[test]
fn a_slide_number_with_words() {
    let mut e = Editor::blank();
    let ids = [0, 1, 2];
    ids[1..].iter().for_each(|k| assert_eq!(e.new_slide(Some(k - 1), 6).unwrap(), *k));
    e.set_footer(&ids, &presentation::edit::Footer { number: true, ..Default::default() }, false).unwrap();
    let place = |e: &mut Editor, i: usize| {
        let s = e.draw(i, &mut Default::default()).unwrap().1.into_iter().find(|s| s.placeholder.as_deref() == Some("sldNum")).unwrap();
        (s.id, s.text.unwrap().body)
    };
    let (f, c) = place(&mut e, 1);
    e.write(1, f, c, BodyPos::default(), BodyPos::default(), "Page ", &[]).unwrap();
    let (f, c) = place(&mut e, 2);
    let end = e.text_end(2, c);
    e.delete_text(2, f, c, BodyPos::default(), end).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let mut back = Editor::new(to_pptx(&odp).unwrap().bytes).unwrap();
    let said: Vec<String> = ids.iter().map(|i| back.draw(*i, &mut Default::default()).unwrap().0.text()).collect();
    assert_eq!(said.iter().map(|t| t.trim()).collect::<Vec<_>>(), ["1", "Page 2", ""]);
}

/// Slides born in ODF keep the lines of the font shown, there and back; those of PowerPoint, theirs.
#[test]
fn whose_lines_they_are() {
    let marked = |b: &[u8]| draw_tests::part(b, "ppt/presentation.xml").contains("urn:rustyoffice:lines");
    let ppt = Editor::blank().bytes().unwrap();
    assert!(!marked(&ppt));
    let odp = from_pptx(&ppt).unwrap().bytes;
    assert!(!marked(&to_pptx(&odp).unwrap().bytes));
    let odg = from_pptx_drawing(&Editor::blank_drawing().bytes().unwrap()).unwrap().bytes;
    assert!(!marked(&to_pptx(&odg).unwrap().bytes));
    // As any other program writes them.
    let content = draw_tests::part(&odp, "content.xml");
    assert!(content.contains(" ro:lines=\"even\""));
    let mut z = ooxml::Package::from_bytes(odp).unwrap();
    z.set("content.xml", content.replacen(" ro:lines=\"even\"", "", 1).into_bytes());
    let plain = z.write().unwrap();
    let from_odf = to_pptx(&plain).unwrap().bytes;
    assert!(marked(&from_odf));
    // What is not known of the font is as tall as what is shown in its place, also when typing, without the
    // gap that some fonts ask for.
    let mut e = Editor::new(from_odf).unwrap();
    let id = e.insert_text_box(0, [50., 50., 300., 40.]).unwrap();
    let mut f = render::Fonts::default();
    let body = e.draw(0, &mut f).unwrap().1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
    e.write(0, id, body, BodyPos::default(), BodyPos::default(), "x", &[TextFormat::Font("Nothing Like It".into()), TextFormat::Size(20.)]).unwrap();
    let c = f.find("Nothing Like It", false, false);
    let t = e.draw(0, &mut f).unwrap().1.into_iter().find(|s| s.id == id).unwrap().text.unwrap();
    assert!((t.checkpoints[0].h - (c.ascent + c.descent) * 20.).abs() < 0.1, "{}", t.checkpoints[0].h);
    e.set_guides(vec![]).unwrap();
    assert!(marked(&to_pptx(&from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes));
}
/// LibreOffice fills with blue the cells of a table without a style that say nothing.
#[test]
fn a_table_without_a_style_has_no_fill_in_odp() {
    let mut e = Editor::blank();
    e.insert_table(0, 2, 2).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let (a, b) = (s.find("<a:tableStyleId>").unwrap(), s.find("</a:tableStyleId>").unwrap());
    q.set("ppt/slides/slide1.xml", format!("{}{}", &s[..a], &s[b + 17..]).into_bytes());
    let o = from_pptx(&q.write().unwrap()).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(o.bytes).unwrap().part("content.xml").unwrap()).unwrap();
    let cells: Vec<&str> = x.split("<style:style ").filter(|s| s.contains("style:family=\"table-cell\"")).collect();
    assert!(!cells.is_empty() && cells.iter().all(|c| c.contains("draw:fill=\"none\"")), "{cells:?}");
}
