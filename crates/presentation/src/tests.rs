use super::*;
mod looks;
mod tables;

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Minimal presentation with one slide, its layout and its master.
fn make(shapes: &str, more: &str) -> Presentation {
    read(&mut package(shapes, more), &mut Fonts::default(), &mut |_| {}).unwrap()
}
fn package(shapes: &str, more: &str) -> Package {
    let rel = |v: &[(&str, &str)]| {
        let r: String = v.iter().enumerate().map(|(i, (t, d))| format!("<Relationship Id='r{i}' Type='{RELS}/{t}' Target='{d}'/>")).collect();
        format!("<Relationships>{r}</Relationships>")
    };
    let tree = |s: &str| format!("<p:cSld xmlns:p='p' xmlns:a='a'><p:spTree>{s}</p:spTree></p:cSld>");
    let ph = |t: &str, idx: &str, body: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id='1' name='x'/><p:cNvSpPr/><p:nvPr><p:ph type='{t}' {idx}/></p:nvPr></p:nvSpPr>{body}</p:sp>");
    let xfrm = |x: i32, y: i32, w: i32, h: i32| format!("<p:spPr><a:xfrm><a:off x='{x}' y='{y}'/><a:ext cx='{w}' cy='{h}'/></a:xfrm></p:spPr>");
    let master = format!(
        "<p:sldMaster xmlns:p='p' xmlns:a='a'>{}<p:clrMap bg1='dk1' tx1='lt1' bg2='dk2' tx2='lt2'/><p:txStyles><p:titleStyle><a:lvl1pPr algn='ctr'><a:defRPr sz='4400'/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr marL='342900' indent='-342900'><a:buChar char='•'/><a:defRPr sz='2000'/></a:lvl1pPr></p:bodyStyle></p:txStyles></p:sldMaster>",
        tree(&(ph("title", "", &xfrm(0, 0, 6350000, 1270000)) + &ph("body", "idx='1'", &xfrm(0, 1270000, 6350000, 2540000)) + "<p:sp><p:nvSpPr><p:cNvPr id='9' name='y'/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='12700' cy='12700'/></a:xfrm><a:solidFill><a:schemeClr val='bg1'/></a:solidFill></p:spPr></p:sp>"))
    );
    let layout = format!("<p:sldLayout xmlns:p='p' xmlns:a='a'>{}</p:sldLayout>", tree(&ph("body", "idx='1'", &format!("<p:spPr/><p:txBody><a:bodyPr anchor='b'/><a:p><a:r><a:t>Pulsa aquí</a:t></a:r></a:p></p:txBody>"))));
    Package::new(&[
        ("_rels/.rels", &rel(&[("officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", "<p:presentation xmlns:p='p' xmlns:r='r'><p:sldIdLst><p:sldId id='1' r:id='r0'/></p:sldIdLst><p:sldSz cx='6350000' cy='3810000'/></p:presentation>"),
        ("ppt/_rels/presentation.xml.rels", &rel(&[("slide", "slides/s1.xml")])),
        ("ppt/slides/s1.xml", &format!("<p:sld xmlns:p='p' xmlns:a='a' {more}>{}</p:sld>", tree(shapes))),
        ("ppt/slides/_rels/s1.xml.rels", &rel(&[("slideLayout", "../d.xml")])),
        ("ppt/d.xml", &layout),
        ("ppt/_rels/d.xml.rels", &rel(&[("slideMaster", "m.xml")])),
        ("ppt/m.xml", &master),
    ])
}
fn shape(ph: &str, xfrm: &str, text: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/>{text}</p:txBody></p:sp>")
}
fn xf(attr: &str) -> String {
    format!("<a:xfrm {attr}><a:off x='1270000' y='1270000'/><a:ext cx='2540000' cy='1270000'/></a:xfrm>")
}

#[test]
fn inherits_position_font_and_color() {
    let s = shape("<p:ph type='title'/>", "", "<a:p><a:r><a:t>Hola</a:t></a:r></a:p>") + &shape("<p:ph idx='1'/>", "", "<a:p><a:r><a:t>Uno</a:t></a:r></a:p>");
    let p = make(&s, "");
    let g = &p.pages[0];
    assert_eq!((g.width, g.height), (500., 300.));
    // Bullet included; what the layout leaves to be filled does not show.
    assert_eq!(g.text(), "Hola\n•\tUno\n");
    let t = &g.texts[0];
    assert_eq!(t.size, 44.);
    assert!((t.x + t.w / 2. - 250.).abs() < 1., "centrado por el patrón");
    let u = g.texts.last().unwrap();
    assert!(u.size == 20. && (u.x - 34.2).abs() < 0.2, "{u:?}");
    assert!(u.y > 250., "abajo por el diseño: {}", u.y);
    // The master's colour map swaps light for dark.
    let blank = g.commands.iter().any(|o| matches!(o, Command::Text { color: 0xFFFFFF, .. }));
    assert!(blank);
    assert!(g.commands.iter().any(|o| matches!(o, Command::Rect { w, color: 0, .. } if *w == 1.)), "la forma suelta del patrón sí sale");
}
/// The text of a shape that is upside down is seen turned over, not in a mirror.
#[test]
fn text_of_a_shape_upside_down() {
    let turns = |attr: &str| {
        let p = make(&shape("", &(xf(attr) + "<a:prstGeom prst='rect'/>"), "<a:p><a:r><a:t>Hola</a:t></a:r></a:p>"), "");
        let turned = |c: &Command| matches!(c, Command::Text { rotation, .. } if (rotation.abs() - 180.).abs() < 0.1);
        p.pages[0].commands.iter().filter(|c| matches!(c, Command::Text { .. })).all(turned)
    };
    assert!(turns("flipV='1'") && turns("flipV='1' flipH='1'"));
    assert!(!turns("") && !turns("flipH='1'") && !turns("flipV='1' rot='10800000'"));
}
/// The borders that many PDFs draw as very thin boxes, at any zoom and wherever they fall.
#[test]
fn a_box_thinner_than_a_pixel_is_seen() {
    let bar = |w: &str, h: &str| {
        let f = xf("") + "<a:prstGeom prst='rect'><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val='CC0000'/></a:solidFill>";
        let start = f.find("<a:ext ").unwrap();
        let end = start + f[start..].find("/>").unwrap() + 2;
        let f = format!("{}<a:ext cx='{w}' cy='{h}'/>{}", &f[..start], &f[end..]);
        make(&shape("", &f, "<a:p/>"), "").pages[0].commands.clone()
    };
    for (w, h) in [("2540", "1270000"), ("1270000", "2540")] {
        let c = bar(w, h);
        for k in 1..40 {
            let e = k as f32 * 0.11;
            let mut px = vec![0xFFFFFFu32; 1500 * 1500];
            render::Painter::default().paint(&mut render::Canvas::new(&mut px, 1500, 1500), &c, e, k as f32 * 0.37, k as f32 * 0.37);
            let red = px.iter().filter(|p| **p & 0xFFFFFF == 0xCC0000).count();
            assert!(red as f32 >= 100. * e - 1., "{w}x{h} at {e}: {red}");
        }
    }
}
/// What PowerPoint writes for a text box with an equation: it, and its picture for the others.
#[test]
fn a_box_with_an_equation_is_not_written_in() {
    let one = |text: &str| shape("", &(xf("") + "<a:prstGeom prst='rect'><a:avLst/></a:prstGeom>"), &format!("<a:p>{text}</a:p>")).replace("id='2'", "id='20'");
    let s = format!("<mc:AlternateContent xmlns:mc='mc'><mc:Choice Requires='a14'>{}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent></p:spTree>", one("<a:r><a:t>Area: </a:t></a:r><a14:m xmlns:a14='q'/>"), one("<a:r><a:t> </a:t></a:r>"));
    let mut q = Package::from_bytes(crate::edit::Editor::blank().bytes().unwrap()).unwrap();
    let slide = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    q.set("ppt/slides/slide1.xml", slide.replace("</p:spTree>", &s).into_bytes());
    let mut e = crate::edit::Editor::from_package(q).unwrap();
    let (_, v) = e.draw(0, &mut Fonts::default()).unwrap();
    let box_ = v.last().unwrap();
    assert!(box_.text.is_none());
    let at = Default::default();
    assert!(e.write(0, box_.id, 0, at, at, "x", &[]).is_err());
    // It is found, in the box that is seen, and stays as it is when the rest is replaced.
    let other = e.insert_shape(0, 0, [20., 300., 100., 60.]).unwrap();
    e.write(0, other, 0, at, at, "area", &[]).unwrap();
    let found = e.find("area", false);
    assert_eq!(found.iter().map(|m| (m.shape, m.fixed)).collect::<Vec<_>>(), [(box_.id, true), (other, false)]);
    assert!(e.replace(&found[..1], "x").is_err());
    assert_eq!(e.replace(&found, "volumen").unwrap(), 1);
    assert_eq!(e.find("area", false).len(), 1);
    assert_eq!(e.find("volumen", false).len(), 1);
}
#[test]
fn text_ends_or_is_centred_at_its_tab_stop() {
    let t = "<a:p><a:pPr><a:tabLst><a:tab pos='1270000' algn='ctr'/><a:tab pos='2286000' algn='r'/></a:tabLst></a:pPr><a:r><a:t>a\tcoffee\t1.50</a:t></a:r></a:p>";
    let p = make(&shape("", &xf(""), t), "");
    let v: Vec<_> = p.pages[0].commands.iter().filter_map(|o| if let Command::Text { x, size, shape, .. } = o { Some((*x, x + shape.width * size)) } else { None }).collect();
    let [a, word, price] = v[..] else { panic!("{v:?}") };
    assert!(((word.0 + word.1) / 2. - a.0 - 100.).abs() < 0.5 && (price.1 - a.0 - 180.).abs() < 0.5, "{v:?}");
}
/// What ODF fills a tab with goes from the text to the stop, in the letters of the tab.
#[test]
fn a_tab_is_filled_up_to_its_stop() {
    let seen = |tabs: &str, text: &str| {
        let ext = format!("<a:extLst><a:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' tabs='{tabs}'/></a:ext></a:extLst>");
        let t = format!("<a:p><a:pPr><a:tabLst><a:tab pos='1270000' algn='r'/><a:tab pos='1905000' algn='l'/></a:tabLst>{ext}</a:pPr><a:r><a:rPr sz='1000'><a:solidFill><a:srgbClr val='CC0000'/></a:solidFill></a:rPr><a:t>{text}</a:t></a:r></a:p>");
        let p = make(&shape("", &xf(""), &t), "");
        let v: Vec<_> = p.pages[0].commands.iter().filter_map(|o| if let Command::Text { x, size, shape, color, .. } = o { Some((shape.text.to_string(), *x, x + shape.width * size, *color)) } else { None }).collect();
        (v, p.pages[0].text())
    };
    let (v, said) = seen("1270000 . ", "a\t12");
    let [a, dots, number] = &v[..] else { panic!("{v:?}") };
    assert!(dots.0.len() > 10 && dots.0.chars().all(|c| c == '.') && dots.3 == a.3, "{v:?}");
    assert!((dots.1 - a.2).abs() < 0.1 && dots.2 <= number.1 + 0.1 && number.1 - dots.2 < 4., "{v:?}");
    // It is not of the text: neither found nor copied.
    assert!(!said.contains('.'), "{said}");
    // Only the stop that says it, and only while it is in its place.
    let count = |tabs: &str| seen(tabs, "a\tb\tc").0.iter().filter(|t| t.0.starts_with('_')).count();
    assert_eq!([count("1905000 _ "), count("1270000 _ 1905000 _ "), count("1000 _ "), count("")], [1, 2, 0, 0]);
    // Also from right to left.
    let (v, _) = seen("1270000 . ", "\u{5d0}\t\u{5d1}");
    assert!(v.iter().any(|t| t.0.starts_with("...")), "{v:?}");
}
#[test]
fn numbers_have_their_separator_at_a_decimal_stop() {
    let at = |t: &str| {
        let t = format!("<a:p><a:pPr><a:tabLst><a:tab pos='1270000' algn='dec'/></a:tabLst></a:pPr><a:r><a:rPr lang='es-ES'/><a:t>a\t{t}</a:t></a:r></a:p>");
        let p = make(&shape("", &xf(""), &t), "");
        let v: Vec<_> = p.pages[0].commands.iter().filter_map(|o| if let Command::Text { x, size, shape, .. } = o { Some((*x, x + shape.width * size)) } else { None }).collect();
        (v[1].0 - v[0].0, v[1].1 - v[0].0)
    };
    // The whole part ends at the stop, whatever goes after; without a separator, all of it does.
    let (long, short, whole) = (at("12,345 m"), at("12,3"), at("12"));
    assert!((whole.1 - 100.).abs() < 0.5 && (long.0 - whole.0).abs() < 0.5 && (short.0 - whole.0).abs() < 0.5 && short.1 > 101., "{long:?} {short:?} {whole:?}");
}
#[test]
fn rotations_and_groups() {
    let t = "<a:p><a:r><a:t>Giro</a:t></a:r></a:p>";
    let p = make(&shape("", &xf("rot='5400000'"), t), "");
    let Some(Command::Text { rotation, x, y, .. }) = p.pages[0].commands.iter().find(|o| matches!(o, Command::Text { .. })) else { panic!() };
    let x = &{ *x };
    assert_eq!(*rotation, 270.);
    // The top left corner moves to the top right.
    assert!((200. ..250.).contains(x) && (50. ..70.).contains(y), "{x} {y}");
    // The text may turn on its own inside a shape that does not.
    let p = make(&shape("", &xf(""), t).replace("<a:bodyPr/>", "<a:bodyPr rot='5400000'/>"), "");
    let Some(Command::Text { rotation, x: own_x, .. }) = p.pages[0].commands.iter().find(|o| matches!(o, Command::Text { .. })) else { panic!() };
    assert_eq!(*rotation, 270.);
    assert!((own_x - *x).abs() < 0.1, "{own_x} {x}");
    let g = format!("<p:grpSp><p:nvGrpSpPr/><p:grpSpPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='1270000' cy='1270000'/><a:chOff x='1270000' y='1270000'/><a:chExt cx='2540000' cy='1270000'/></a:xfrm></p:grpSpPr>{}</p:grpSp>", shape("", &(xf("") + "<a:solidFill><a:srgbClr val='FF0000'/></a:solidFill>"), t));
    let p = make(&g, "");
    assert!(p.pages[0].commands.iter().any(|o| matches!(o, Command::Rect { x: 0., y: 0., w: 100., h: 100., color: 0xFF0000 })));
}
#[test]
fn numbered_lists_table_and_hidden() {
    let pp = |l: u8, t: &str| format!("<a:p><a:pPr lvl='{l}'><a:buAutoNum type='arabicPeriod'/></a:pPr><a:r><a:t>{t}</a:t></a:r></a:p>");
    let s = shape("", &xf(""), &(pp(0, "a") + &pp(1, "b") + &pp(0, "c") + &pp(1, "d")));
    let tc = |a: &str, t: &str| format!("<a:tc {a}><a:txBody><a:bodyPr/><a:p><a:r><a:t>{t}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>");
    let table = format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id='4' name='t'/></p:nvGraphicFramePr><p:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='254000'/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow='1' bandRow='1'><a:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</a:tableStyleId></a:tblPr><a:tblGrid><a:gridCol w='1270000'/><a:gridCol w='1270000'/></a:tblGrid><a:tr h='1'>{}{}</a:tr><a:tr h='1'>{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        tc("gridSpan='2'", "cab"), tc("hMerge='1'", "no"), tc("", "x"), tc("", "y")
    );
    let p = make(&(s + &table), "show='0'");
    assert_eq!(p.pages[0].text(), "1.\ta\n1.\tb\n2.\tc\n1.\td\ncab\nx\ny\n");
    assert_eq!(p.hidden_items, [true]);
    let header = p.pages[0].commands.iter().find_map(|o| match o { Command::Rect { w, h, color: 0x4472C4, .. } => Some((*w, *h)), _ => None }).unwrap();
    assert!(header.0 == 200. && header.1 > 20., "la fila crece con su texto: {header:?}");
}
#[test]
fn a_free_form_of_four_points_is_not_its_box() {
    let path = |points: &str| format!("{}<a:custGeom><a:pathLst><a:path w='100' h='100'><a:moveTo><a:pt x='20' y='0'/></a:moveTo>{points}<a:close/></a:path></a:pathLst></a:custGeom><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill>", xf(""));
    let p = make(&shape("", &path("<a:lnTo><a:pt x='100' y='0'/></a:lnTo><a:lnTo><a:pt x='80' y='100'/></a:lnTo><a:lnTo><a:pt x='0' y='100'/></a:lnTo>"), ""), "");
    let red = p.pages[0].commands.iter().find_map(|c| match c {
        Command::Figure(f) => matches!(f.fill, Some(Paint::Solid(0xFF0000, _))).then(|| f.contours[0].0.clone()),
        Command::Rect { color: 0xFF0000, .. } => panic!("drawn as its box"),
        _ => None,
    });
    assert_eq!(red.unwrap()[0], (140., 100.));
}

/// Each run is in the language it says, or in that of the style of its paragraph.
#[test]
fn the_language_of_each_run() {
    let run = |a: &str, t: &str| format!("<a:r><a:rPr {a}/><a:t>{t}</a:t></a:r>");
    let runs = run("lang='en-GB'", "one ") + &run("", "dos ") + &run("lang='en-GB' noProof='1'", "x1 ") + "<a:r><a:t>tres</a:t></a:r>";
    let p = make(&format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:cNvSpPr txBox='1'/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr lang='fr-FR'/></a:lvl1pPr></a:lstStyle><a:p>{runs}</a:p></p:txBody></p:sp>", xf("")), "");
    let v: Vec<_> = p.pages[0].texts.iter().map(|t| (t.shape.text.trim().to_string(), t.source.lang)).filter(|t| !t.0.is_empty()).collect();
    let n = document::lang::number;
    let all: Vec<u16> = v.iter().map(|x| x.1).collect();
    assert_eq!(all, [n("en-GB"), n("fr-FR"), document::lang::NO_PROOFING, n("fr-FR")], "{v:?}");
}
/// The text of a field was not written there: it is not spell checked.
#[test]
fn fields_are_not_spell_checked() {
    let p = make(&format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:cNvSpPr txBox='1'/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Hola </a:t></a:r><a:fld id='x' type='other'><a:t>zzyx</a:t></a:fld></a:p></p:txBody></p:sp>", xf("")), "");
    let v: Vec<_> = p.pages[0].texts.iter().map(|t| (t.shape.text.trim().to_string(), t.source.lang == document::lang::NO_PROOFING)).filter(|t| !t.0.is_empty()).collect();
    assert_eq!(v, [("Hola".to_string(), false), ("zzyx".to_string(), true)]);
}
#[test]
fn fontwork_is_drawn_bent_with_its_run_paint() {
    let warp = |prst: &str, rpr: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:cNvSpPr txBox='1'/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst='rect'/><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap='none'><a:prstTxWarp prst='{prst}'><a:avLst/></a:prstTxWarp></a:bodyPr><a:p><a:r>{rpr}<a:t>Hola</a:t></a:r></a:p></p:txBody></p:sp>", xf(""));
    let rpr = "<a:rPr sz='3600'><a:ln w='12700'><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:ln><a:gradFill><a:gsLst><a:gs pos='0'><a:srgbClr val='0000FF'/></a:gs><a:gs pos='100000'><a:srgbClr val='00FF00'/></a:gs></a:gsLst><a:lin ang='5400000'/></a:gradFill><a:effectLst><a:outerShdw dist='38100' dir='2700000'><a:srgbClr val='000000'><a:alpha val='50000'/></a:srgbClr></a:outerShdw></a:effectLst></a:rPr>";
    let p = make(&warp("textWave1", rpr), "");
    let g = &p.pages[0];
    let figures: Vec<&Figure> = g.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some(&**f) } else { None }).collect();
    // A shadow under the letters, then four letters with their gradient and outline.
    let letters: Vec<&&Figure> = figures.iter().filter(|f| matches!(f.fill, Some(Paint::Linear { .. }))).collect();
    assert_eq!(letters.len(), 4);
    assert!(letters.iter().all(|f| f.stroke.is_some_and(|s| s.color == 0xFF0000)));
    assert!(figures.iter().any(|f| matches!(f.fill, Some(Paint::Solid(0, _)))));
    assert!(!g.commands.iter().any(|c| matches!(c, Command::Text { .. })));
    // Searchable, though not spell checked.
    assert_eq!(g.text(), "Hola\n");
    assert_eq!(g.texts[0].source.lang, document::lang::NO_PROOFING);
    // The letters fill the box (100 to 300 by 100 to 200 points).
    let (x0, x1) = letters.iter().flat_map(|f| &f.contours).flat_map(|c| &c.0).fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
    assert!(x0 < 110. && x1 > 290., "{x0} {x1}");
    // Without a warp, or with `textNoShape`, it is ordinary text.
    let p = make(&warp("textNoShape", "<a:rPr sz='3600'/>"), "");
    assert!(p.pages[0].commands.iter().any(|c| matches!(c, Command::Text { .. })));
}

/// Found by the fuzzer: every line of the list that went back to the same slide drew it again; 17 KB
/// took 650 MB.
#[test]
fn a_slide_listed_thousands_of_times() {
    let mut q = crate::template::fresh();
    let x = String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap();
    let one = "<p:sldId id=\"256\" r:id=\"rId2\"/>";
    q.set("ppt/presentation.xml", x.replace(one, &one.repeat(1000)).into_bytes());
    let r = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap();
    // They stay in their place, but only the first ones are drawn.
    assert_eq!(r.pages.len(), 1000);
    assert!(!r.warnings.iter().any(|w| w == "la diapositiva 21 está dañada"));
    assert_eq!(r.warnings.iter().filter(|w| w.ends_with("está dañada")).count(), 1000 - 1 - ooxml::Repeats::MAX);
}

#[test]
fn right_to_left_paragraphs_start_on_the_right() {
    // The box goes from x = 100 to 300.
    let p = make(&shape("", &xf(""), "<a:p><a:pPr algn='r' rtl='1'/><a:r><a:t>שלום עולם</a:t></a:r></a:p><a:p><a:r><a:t>abc שלום עולם</a:t></a:r></a:p>"), "");
    let t = &p.pages[0].texts;
    let x = |s: &str, from: usize| t[from..].iter().find(|x| x.shape.text.contains(s)).map(|x| (x.x, x.x + x.w)).unwrap();
    // Right to left: the first word against the right edge, the second to its left.
    let (a, b) = (x("שלום", 0), x("עולם", 0));
    assert!(a.1 > 280. && b.1 <= a.0 + 0.5, "{a:?} {b:?}");
    // Left to right with Hebrew inside: abc first, then the Hebrew words from right to left.
    let k = t.iter().position(|x| x.shape.text.contains("abc")).unwrap();
    let (c, d, e) = (x("abc", k), x("שלום", k), x("עולם", k));
    assert!(c.0 < 120. && e.1 <= d.0 + 0.5 && c.1 <= e.0 + 0.5, "{c:?} {d:?} {e:?}");
}

#[test]
fn right_to_left_brackets_in_runs_of_their_own_and_physical_sides() {
    // As LibreOffice writes "(2026)" between Hebrew words.
    let runs: String = ["שלום (", "2026", ") עולם"].iter().map(|t| format!("<a:r><a:t>{t}</a:t></a:r>")).collect();
    let p = make(&shape("", &xf(""), &format!("<a:p><a:pPr algn='r' rtl='1'/>{runs}</a:p><a:p><a:pPr rtl='1'/><a:r><a:t>דהו</a:t></a:r></a:p>")), "");
    let t = &p.pages[0].texts;
    let at = |s: &str| t.iter().find(|x| x.shape.text.contains(s)).unwrap_or_else(|| panic!("{s}"));
    let (open, n, close) = (at("("), at("2026"), at(")"));
    assert!(open.x >= n.x + n.w - 0.5 && close.x + close.w <= n.x + 0.5, "{} {} {}", open.x, n.x, close.x);
    // Seen as "(2026)": the opening bracket, on the right, has the glyph of the closing one.
    let g = |t: &PageText, c: char| t.shape.glyphs.iter().find(|g| t.shape.text[g.byte as usize..].starts_with(c)).unwrap().id;
    let mut f = render::Fonts::default();
    let latin = f.shape_text(&open.shape.faces[0], "()");
    assert_eq!((g(open, '('), g(close, ')')), (latin.glyphs[1].id, latin.glyphs[0].id));
    // Without `algn`, on the left, as LibreOffice has it.
    assert!(at("דהו").x < 120.);
}
#[test]
fn right_to_left_lines_keep_the_direction_of_their_paragraph() {
    let one = |ppr: &str, text: &str| make(&shape("", &xf(""), &format!("<a:p><a:pPr {ppr}/><a:r><a:t>{text}</a:t></a:r></a:p>")), "").pages.remove(0).texts;
    let all = |algn: &str| one(&format!("algn='{algn}' rtl='1'"), &"שלום עולם זה מסמך בדיקה ".repeat(6));
    // Justified: every line but the last goes from side to side, and the words do not overlap.
    let t = all("just");
    let mut rows: Vec<f32> = t.iter().map(|x| x.y).collect();
    rows.dedup();
    assert!(rows.len() > 2);
    let ends = |t: &[PageText], y: f32| {
        let mut v: Vec<_> = t.iter().filter(|x| x.y == y).map(|x| (x.x, x.x + x.w, x.shape.text.ends_with(' '), x.shape.width / x.shape.glyphs.len() as f32 * x.size)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(v.windows(2).all(|p| p[0].1 <= p[1].0 + 0.5), "{v:?}");
        // The space that ends the line hangs outside.
        (v[0].0, v.last().unwrap().1)
    };
    for y in &rows[..rows.len() - 1] {
        let (left, right) = ends(&t, *y);
        assert!((right - 292.8).abs() < 1. && left < 107.3 && left > 95., "{left} {right}");
    }
    assert!(ends(&t, *rows.last().unwrap()).0 > 110.);
    // A bracket that starts a line is still of the words before it: on their right, and turned.
    let t = one("algn='l'", "שלום עולם זה מסמך בדיקה גדול מאוד (עם סוגריים) end");
    let (b, w) = (t.iter().find(|x| x.shape.text.contains(')')).unwrap(), t.iter().find(|x| x.shape.text.contains("end")).unwrap());
    assert!(b.x < w.x);
    let g = b.shape.glyphs.iter().find(|g| b.shape.text[g.byte as usize..].starts_with(')')).unwrap().id;
    let mut f = render::Fonts::default();
    assert_eq!(g, f.shape_text(&b.shape.faces[0], "(").glyphs[0].id, "it is seen turned");
    // The number of an item has its full stop on the left.
    let p = make(&shape("", &xf(""), "<a:p><a:pPr marL='342900' indent='-342900' algn='r' rtl='1'><a:buAutoNum type='arabicPeriod'/></a:pPr><a:r><a:t>שלום</a:t></a:r></a:p>"), "");
    let n = p.pages[0].texts.iter().find(|x| x.shape.text.contains('1')).unwrap();
    let dot = f.shape_text(&n.shape.faces[0], ".").glyphs[0].id;
    assert_eq!(n.shape.glyphs[0].id, dot);
}
/// `anchorCtr` centres the text as a block: what was already centred stays where it was.
#[test]
fn text_centred_in_its_box_whatever_its_alignment() {
    let centre = |algn: &str| {
        let t = format!("<a:p><a:pPr algn='{algn}'/><a:r><a:t>Hola</a:t></a:r></a:p>");
        let p = make(&shape("", &xf(""), &t).replace("<a:bodyPr/>", "<a:bodyPr anchorCtr='1'/>"), "");
        let t = &p.pages[0].texts[0];
        t.x + t.w / 2.
    };
    // The box goes from 100 to 300.
    for algn in ["l", "ctr", "r", "just"] {
        assert!((centre(algn) - 200.).abs() < 0.5, "{algn}: {}", centre(algn));
    }
}
#[test]
fn a_bullet_before_a_link_has_the_colour_of_the_text() {
    let run = |more: &str| shape("", &xf(""), &format!("<a:p><a:pPr marL='342900' indent='-342900'><a:buChar char='•'/></a:pPr><a:r><a:rPr lang='es'><a:solidFill><a:srgbClr val='AA3311'/></a:solidFill>{more}</a:rPr><a:t>Web</a:t></a:r></a:p>"));
    let colors = |x: &str| -> Vec<u32> { make(x, "").pages[0].commands.iter().filter_map(|c| if let Command::Text { color, .. } = c { Some(*color) } else { None }).collect() };
    let plain = colors(&run(""));
    let linked = colors(&run("<a:hlinkClick xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships' r:id='' action='ppaction://hlinkshowjump?jump=nextslide'/>"));
    assert_eq!(plain, [0xAA3311, 0xAA3311]);
    assert!(linked[0] == 0xAA3311 && linked[1] != 0xAA3311, "{linked:06X?}");
}
