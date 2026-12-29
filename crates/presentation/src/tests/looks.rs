//! Paint, shadows and lines of text as PowerPoint shows them.
use super::*;

const TWO: &str = "<a:gsLst><a:gs pos='0'><a:srgbClr val='FF0000'/></a:gs><a:gs pos='100000'><a:srgbClr val='0000FF'/></a:gs></a:gsLst>";
/// What a slide with those shapes paints, without its background.
fn painted(shapes: &str) -> Vec<Command> {
    make(shapes, "").pages.remove(0).commands.split_off(1)
}
fn look(xfrm: &str, rest: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:nvPr/></p:nvSpPr><p:spPr>{xfrm}<a:prstGeom prst='rect'/>{rest}</p:spPr></p:sp>")
}
/// Where the gradient of a shape of 200 by 100 points at (100, 100) starts and ends.
fn way(attr: &str, turns: &str) -> [i32; 4] {
    let v = painted(&look(&xf(attr), &format!("<a:gradFill {turns}>{TWO}<a:lin ang='0' scaled='0'/></a:gradFill>")));
    let r = |p: (f32, f32), q: (f32, f32)| [p.0, p.1, q.0, q.1].map(|v| v.round() as i32);
    v.iter().find_map(|c| match c {
        Command::Figure(f) => if let Some(Paint::Linear { a, b, .. }) = &f.fill { Some(r(*a, *b)) } else { None },
        _ => None,
    }).unwrap()
}

#[test]
fn a_gradient_turns_and_is_mirrored_with_its_shape() {
    assert_eq!(way("", ""), [100, 150, 300, 150]);
    assert_eq!(way("flipH='1'", ""), [300, 150, 100, 150]);
    assert_eq!(way("rot='10800000'", ""), [300, 150, 100, 150]);
    assert_eq!(way("rot='10800000' flipH='1'", ""), [100, 150, 300, 150]);
    assert_eq!(way("rot='5400000'", "rotWithShape='1'"), [200, 50, 200, 250]);
    // Without turning, it goes across what the shape takes on the slide.
    assert_eq!(way("rot='5400000'", "rotWithShape='0'"), [150, 150, 250, 150]);
    assert_eq!(way("rot='10800000' flipH='1'", "rotWithShape='0'"), [300, 150, 100, 150]);
}
#[test]
fn a_round_gradient_is_mirrored_too() {
    let v = painted(&look(&xf("flipH='1'"), &format!("<a:gradFill>{TWO}<a:path path='circle'><a:fillToRect r='100000' b='100000'/></a:path></a:gradFill>")));
    let c = v.iter().find_map(|c| match c {
        Command::Figure(f) => if let Some(Paint::Radial { center, .. }) = f.fill { Some(center) } else { None },
        _ => None,
    });
    assert_eq!(c, Some((300., 100.)));
}
#[test]
fn a_rectangular_gradient_of_libreoffice_ends_in_a_line() {
    let of = |attr: &str, said: &str, turns: u8| {
        let ext = format!("<p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><o:odf xmlns:o='urn:rustyoffice:odf' gradient='{said}|rect 50000 50000'/></p:ext></p:extLst></p:nvPr>");
        let fill = format!("<a:gradFill rotWithShape='{turns}'>{TWO}<a:path path='rect'><a:fillToRect l='50000' t='50000' r='50000' b='50000'/></a:path></a:gradFill>");
        let v = painted(&look(&xf(attr), &fill).replace("<p:nvPr/>", &ext));
        v.into_iter().find_map(|c| match c {
            Command::Figure(f) => if let Some(Paint::Rectangular { m, focus, stops }) = f.fill { Some((m, focus, stops)) } else { None },
            _ => None,
        }).unwrap()
    };
    let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01);
    // 200 by 100: a line of 100 in the middle.
    let (m, focus, _) = of("", "rectangular 0 50 50 0", 0);
    assert!(near(&m, &[200., 0., 0., 100., 100., 100.]) && near(&focus, &[0.25, 0.5, 0.75, 0.5]), "{m:?} {focus:?}");
    // One chosen afterwards turns with its shape: it is that of PowerPoint.
    assert_eq!(of("", "rectangular 0 50 50 0", 1).1, [0.5; 4]);
    // The border leaves it half as big, and what is around has the colour of the edge.
    let (m, focus, stops) = of("", "rectangular 0 50 50 50", 0);
    assert!(near(&m, &[200., 0., 0., 150., 100., 75.]) && near(&focus, &[0.375, 0.5, 0.625, 0.5]) && near(&[stops[1].0], &[1. / 3.]), "{m:?} {focus:?} {stops:?}");
    // It covers the shape when turned, and the centre is not mirrored with it.
    let (m, ..) = of("flipH='1'", "square 0 20 50 0", 0);
    assert!(near(&[m[4] + m[0] / 2., m[5] + m[3] / 2.], &[140., 150.]) && m[0] >= 319.9, "{m:?}");
}
#[test]
fn an_elliptical_gradient_of_libreoffice_is_an_ellipse() {
    let of = |attr: &str, said: &str, turns: u8| {
        let ext = format!("<p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><o:odf xmlns:o='urn:rustyoffice:odf' gradient='{said}|circle 50000 50000'/></p:ext></p:extLst></p:nvPr>");
        let half = "</a:gs><a:gs pos='50000'><a:srgbClr val='FF0000'/></a:gs><a:gs pos='50000'><a:srgbClr val='0000FF'/></a:gs>";
        let fill = format!("<a:gradFill rotWithShape='{turns}'>{}<a:path path='circle'><a:fillToRect l='50000' t='50000' r='50000' b='50000'/></a:path></a:gradFill>", TWO.replacen("</a:gs>", half, 1));
        painted(&look(&xf(attr), &fill).replace("<p:nvPr/>", &ext)).into_iter().find_map(|c| match c {
            Command::Figure(f) => if let Some(Paint::Oval { m, stops }) = f.fill { Some((m.map(|v| v.round() as i32), stops)) } else { None },
            _ => None,
        })
    };
    // 200 by 100: it goes through the corners.
    let way = |said: &str| of("", said, 0).unwrap().0;
    assert_eq!(way("ellipsoid 0 50 50 0"), [141, 0, 0, 71, 200, 150]);
    // Turned to the left, as LibreOffice counts; the centre is not mirrored with the shape.
    assert_eq!(of("flipH='1'", "ellipsoid 90 20 50 0", 0).unwrap().0, [0, -141, 71, 0, 140, 150]);
    // Smaller by its border, with the last colour from its edge on.
    assert_eq!(way("ellipsoid 0 50 50 50"), [71, 0, 0, 35, 200, 150]);
    let places = |said: &str| of("", said, 0).unwrap().1.iter().map(|p| (p.0 * 1000.).round() as i32).collect::<Vec<_>>();
    assert_eq!(places("ellipsoid 0 50 50 0"), [0, 500, 500, 1000]);
    assert_eq!(places("ellipsoid 0 50 50 50"), [0, 996, 996, 1000]);
    // The circle they came in gets to the farthest corner, further if it is not in the middle.
    assert_eq!(places("ellipsoid 0 0 50 0"), [0, 922, 922, 1000]);
    // One chosen afterwards is a circle.
    assert!(of("", "ellipsoid 0 50 50 0", 1).is_none());
}
#[test]
fn a_line_with_a_colour_inside_has_the_shadow_of_a_line() {
    let of = |fill: &str| {
        let path = "<a:custGeom><a:pathLst><a:path w='200' h='100' fill='none'><a:moveTo><a:pt x='0' y='0'/></a:moveTo><a:lnTo><a:pt x='100' y='100'/></a:lnTo><a:lnTo><a:pt x='200' y='0'/></a:lnTo></a:path></a:pathLst></a:custGeom>";
        let rest = format!("{fill}<a:ln w='12700'><a:solidFill><a:srgbClr val='0000FF'/></a:solidFill></a:ln><a:effectLst><a:outerShdw blurRad='0' dist='38100'><a:srgbClr val='000000'/></a:outerShdw></a:effectLst>");
        painted(&look(&xf(""), &rest).replace("<a:prstGeom prst='rect'/>", path)).len()
    };
    assert_eq!(of("<a:noFill/>"), of("<a:solidFill><a:srgbClr val='00FF00'/></a:solidFill>"));
}
#[test]
fn a_wide_shadow_has_no_steps() {
    let of = |blur: u32| {
        let v = painted(&look(&xf(""), &format!("<a:solidFill><a:srgbClr val='00FF00'/></a:solidFill><a:effectLst><a:outerShdw blurRad='{blur}' dist='0'><a:srgbClr val='000000'><a:alpha val='50000'/></a:srgbClr></a:outerShdw></a:effectLst>")));
        let picture = v.iter().find_map(|c| match c {
            Command::Figure(f) => if let Some(Paint::Image { data, m, .. }) = &f.fill { Some((data.clone(), *m)) } else { None },
            _ => None,
        });
        (v.len(), picture)
    };
    let (n, none) = of(50_800);
    assert!(none.is_none(), "a narrow one, in layers");
    let (wide, picture) = of(254_000);
    let (png, m) = picture.unwrap();
    assert!(wide == n - 5 && m[4] < 91. && m[4] + m[0] > 309., "{n} {wide} {m:?}");
    // From half its opacity at the edge of the shape to nothing ten points out, little by little.
    let i = render::image_read::decode(&png).unwrap().into_rgba8();
    let at = |x: f32| i.get_pixel(((x - m[4]) / m[0] * i.width() as f32) as u32, i.height() / 2).0[3] as i32;
    let edge: Vec<i32> = (0..8).map(|k| at(90. + 3. * k as f32)).collect();
    assert!(at(200.) > 120 && at(200.) < 135 && (at(100.) - 64).abs() < 12, "{} {}", at(200.), at(100.));
    assert!(edge.windows(2).all(|p| p[1] >= p[0] && p[1] - p[0] < 45), "{edge:?}");
}
/// The base of each line of a box of 200 by 100 points with those properties.
fn bases(body: &str, lines: usize) -> Vec<f32> {
    let p = "<a:p><a:r><a:rPr sz='2000'/><a:t>x</a:t></a:r></a:p>".repeat(lines);
    let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:nvPr/></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody>{body}{p}</p:txBody></p:sp>", xf(""));
    painted(&s).iter().filter_map(|c| if let Command::Text { y, .. } = c { Some(*y) } else { None }).collect()
}
#[test]
fn less_space_between_lines_without_smaller_letters() {
    let step = |fit: &str| {
        let v = bases(&format!("<a:bodyPr>{fit}</a:bodyPr>"), 3);
        v[2] - v[1]
    };
    let whole = step("");
    assert!((step("<a:normAutofit lnSpcReduction='20000'/>") - 0.8 * whole).abs() < 0.1);
    assert!((step("<a:normAutofit fontScale='50000'/>") - 0.5 * whole).abs() < 0.1);
}
#[test]
fn text_that_does_not_fit_goes_out_by_the_other_side() {
    // Ten lines of 20 points in a box of 100.
    let of = |anchor: &str| bases(&format!("<a:bodyPr anchor='{anchor}' tIns='0' bIns='0'/>"), 10);
    let (top, middle, bottom) = (of("t"), of("ctr"), of("b"));
    assert!(top[0] > 100. && top[9] > 250., "{top:?}");
    assert!(bottom[0] < 60. && bottom[9] < 200. && bottom[9] > 185., "{bottom:?}");
    assert!((middle[0] - (top[0] + bottom[0]) / 2.).abs() < 0.1);
}
#[test]
fn the_colour_of_a_link_is_that_of_the_theme() {
    let of = |inside: &str| {
        let run = format!("<a:p><a:r><a:rPr><a:solidFill><a:srgbClr val='00FF00'/></a:solidFill><a:hlinkClick r:id='r9' xmlns:r='r'>{inside}</a:hlinkClick></a:rPr><a:t>x</a:t></a:r></a:p>");
        let mut q = package(&shape("", &xf(""), &run), "");
        q.set("ppt/_rels/m.xml.rels", format!("<Relationships><Relationship Id='r0' Type='{RELS}/theme' Target='t.xml'/></Relationships>").into_bytes());
        q.set("ppt/t.xml", b"<a:theme xmlns:a='a'><a:themeElements><a:clrScheme><a:hlink><a:srgbClr val='123456'/></a:hlink></a:clrScheme></a:themeElements></a:theme>".to_vec());
        q.set("ppt/slides/_rels/s1.xml.rels", format!("<Relationships><Relationship Id='r0' Type='{RELS}/slideLayout' Target='../d.xml'/><Relationship Id='r9' Type='{RELS}/hyperlink' Target='https://example.org' TargetMode='External'/></Relationships>").into_bytes());
        let p = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap();
        assert_eq!(p.pages[0].links.len(), 1);
        p.pages[0].commands.iter().find_map(|c| if let Command::Text { color, .. } = c { Some(*color) } else { None })
    };
    assert_eq!(of(""), Some(0x123456));
    assert_eq!(of(&ooxml::link::keeps_colour("a")), Some(0x00FF00));
}
/// PowerPoint underlines them all, and LibreOffice those that say it.
#[test]
fn a_link_of_libreoffice_is_not_underlined() {
    let lines = |u: &str, odf: bool| {
        let run = format!("<a:p><a:r><a:rPr{u}><a:hlinkClick r:id='r9' xmlns:r='r'/></a:rPr><a:t>x</a:t></a:r></a:p>");
        let mut q = package(&shape("", &xf(""), &run), "");
        q.set("ppt/slides/_rels/s1.xml.rels", format!("<Relationships><Relationship Id='r0' Type='{RELS}/slideLayout' Target='../d.xml'/><Relationship Id='r9' Type='{RELS}/hyperlink' Target='https://example.org' TargetMode='External'/></Relationships>").into_bytes());
        if odf {
            q.set("ppt/presentation.xml", b"<p:presentation xmlns:p='p' xmlns:r='r'><p:sldIdLst><p:sldId id='1' r:id='r0'/></p:sldIdLst><p:sldSz cx='6350000' cy='3810000'/><p:extLst><p:ext uri='urn:rustyoffice:lines'/></p:extLst></p:presentation>".to_vec());
        }
        let p = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0);
        assert_eq!(p.links.len(), 1);
        p.commands.len()
    };
    let (none, one) = (lines(" u='none'", true), lines(" u='sng'", true));
    assert!(one > none);
    assert_eq!([lines("", true), lines("", false), lines(" u='none'", false)], [one; 3]);
}

#[test]
fn the_outline_goes_over_the_lines_of_a_hatch() {
    let s = "<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='1270000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/><a:pattFill prst='horz'><a:fgClr><a:srgbClr val='FF0000'/></a:fgClr><a:bgClr><a:srgbClr val='FFFF00'/></a:bgClr></a:pattFill><a:ln w='50800'><a:solidFill><a:srgbClr val='0000FF'/></a:solidFill></a:ln></p:spPr></p:sp>";
    let c = read(&mut package(s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
    let kinds: String = c.iter().filter_map(|c| match c {
        Command::Figure(f) => Some(if f.stroke.is_some() { if f.fill.is_some() { 'b' } else { 's' } } else { 'f' }),
        Command::Line { color: 0xFF0000, .. } => Some('l'),
        _ => None,
    }).collect();
    assert!(kinds.starts_with("fl") && kinds.ends_with("ls") && !kinds.contains('b'), "{kinds}");
}

#[test]
fn letters_with_a_glow_have_it_under_them() {
    let run = |glow: &str| format!("<a:r><a:rPr sz='2800'>{glow}</a:rPr><a:t>Ab</a:t></a:r>");
    let of = |runs: &str| {
        let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr/><a:p>{runs}</a:p></p:txBody></p:sp>");
        let c = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        c.iter().filter_map(|c| match c {
            Command::Figure(f) if matches!(f.fill, Some(render::Paint::Image { .. })) => Some('g'),
            Command::Text { .. } => Some('t'),
            _ => None,
        }).collect::<String>()
    };
    let glow = run("<a:effectLst><a:glow rad='72000'><a:srgbClr val='00CC00'/></a:glow></a:effectLst>");
    assert!(of(&glow).starts_with("gt") && of(&glow.repeat(2)).starts_with("gt"));
    // Only some of them: not all the text.
    assert!(!of(&(glow + &run(""))).contains('g'));
}

#[test]
fn letters_are_as_wide_and_as_raised_as_odf_says() {
    let of = |kept: &str| {
        let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='5080000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz='2000' baseline='30000'><a:extLst><a:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' letters='{kept}'/></a:ext></a:extLst></a:rPr><a:t>Abc </a:t></a:r><a:r><a:rPr sz='2000'/><a:t>d</a:t></a:r></a:p></p:txBody></p:sp>");
        let c = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        let t: Vec<_> = c.iter().filter_map(|c| if let Command::Text { x, size, shape, .. } = c { Some((*x, *size, shape.look)) } else { None }).collect();
        (t[1].0 - t[0].0, t[0].1, t[0].2, c.iter().filter(|c| matches!(c, Command::Line { .. })).count())
    };
    let (usual, size, look, lines) = of("");
    assert!((size - 13.2).abs() < 0.01 && look == render::LetterLook::default() && lines == 0);
    let (wide, _, look, _) = of("style:text-scale=150%;style:font-relief=embossed");
    assert!((wide / usual - 1.5).abs() < 0.01 && look.stretch == 1.5 && look.relief == 1, "{wide} {usual}");
    assert_eq!(of("style:text-position=30% 100%").1, 20.);
    // They were raised in another way: it is not said of these, nor is it saved.
    for old in ["style:text-position=33% 100%", "style:text-position=-30% 100%", "style:text-position=super 100%"] {
        assert!((of(old).1 - 13.2).abs() < 0.01, "{old}");
    }
    assert_eq!(of("style:text-overline-style=solid;style:text-overline-type=double").3, 2);
}

#[test]
fn hollow_letters_are_drawn_hollow() {
    let of = |line: &str, fill: &str| {
        let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='5080000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz='2000'><a:ln{line}><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:ln>{fill}</a:rPr><a:t>Abc</a:t></a:r></a:p></p:txBody></p:sp>");
        let c = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        c.iter().find_map(|c| if let Command::Text { color, shape, .. } = c { Some((*color, shape.look.outline, shape.look.rim.map(|r| r.0), shape.look.inside(*color))) } else { None }).unwrap()
    };
    let filled = |c: &str| format!("<a:solidFill><a:srgbClr val='{c}'/></a:solidFill>");
    assert_eq!(of(" w='9525'", "<a:noFill/>"), (0xFF0000, true, None, 0xFFFFFF));
    // LibreOffice fills them with white: nothing would be seen on a white page.
    assert_eq!(of("", &filled("FFFFFF")), (0xFF0000, true, None, 0xFFFFFF));
    // Letters of PowerPoint with a line around them have their own colour inside, whatever is behind.
    assert_eq!(of(" w='9525'", &filled("FFFFFF")), (0xFFFFFF, false, Some(0xFF0000), 0xFFFFFF));
    assert_eq!(of(" w='9525'", &filled("00FF00")), (0x00FF00, false, Some(0xFF0000), 0x00FF00));
}

/// Letters can be told from their glow, or from the shadow of their shape: a page on its way to being
/// redacted has neither, only the letters that are taken out.
#[test]
fn what_is_redacted_has_no_glow() {
    let glow = "<a:effectLst><a:glow rad='72000'><a:srgbClr val='00CC00'/></a:glow></a:effectLst>";
    let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/><a:solidFill><a:srgbClr val='FFFFFF'/></a:solidFill>{glow}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz='2800'>{glow}</a:rPr><a:t>Secret</a:t></a:r></a:p></p:txBody></p:sp>");
    let mut q = Package::from_bytes(crate::edit::Editor::blank().bytes().unwrap()).unwrap();
    let slide = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    q.changes.insert("ppt/slides/slide1.xml".to_string(), ("ppt/slides/slide1.xml".to_string(), Some(std::sync::Arc::new(slide.replacen("</p:spTree>", &format!("{s}</p:spTree>"), 1).into_bytes()))));
    let mut e = crate::edit::Editor::new(q.write().unwrap()).unwrap();
    let images = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Figure(f) if matches!(f.fill, Some(render::Paint::Image { .. })))).count();
    let mut f = Fonts::default();
    assert_eq!(images(&e.draw(0, &mut f).unwrap().0.commands), 2);
    assert_eq!(images(&e.unmarked(0, &mut f).unwrap().commands), 0);
}

/// The line stops inside its arrowheads, whose tips are where it ended.
#[test]
fn a_line_does_not_go_through_its_arrowheads() {
    let of = |tips: &str| {
        let s = format!("<p:cxnSp><p:nvCxnSpPr><p:cNvPr id='4' name='t'/><p:cNvCxnSpPr/><p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' tips='{tips}'/></p:ext></p:extLst></p:nvPr></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x='0' y='1270000'/><a:ext cx='1270000' cy='0'/></a:xfrm><a:prstGeom prst='line'/><a:ln w='25400'><a:solidFill><a:srgbClr val='FF0000'><a:alpha val='50000'/></a:srgbClr></a:solidFill><a:tailEnd type='triangle' w='lg' len='lg'/></a:ln></p:spPr></p:cxnSp>");
        let c = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        let of = |filled: bool| c.iter().find_map(|c| if let Command::Figure(f) = c { (f.fill.is_some() == filled).then(|| f.contours[0].0.clone()) } else { None }).unwrap();
        (of(true), of(false).last().unwrap().0)
    };
    let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    // Five times the line: ten points.
    let (head, end) = of("");
    assert!(near(head[0], (100., 100.)) && near(head[1], (90., 95.)) && (end - 92.).abs() < 0.01, "{head:?} {end}");
    let (head, end) = of("25400;;1 254000 381000 0");
    assert!(near(head[0], (100., 100.)) && near(head[1], (70., 90.)) && (end - 76.).abs() < 0.01, "{head:?} {end}");
    let (head, end) = of("25400;;1 254000 381000 1");
    assert!(near(head[0], (115., 100.)) && near(head[1], (85., 90.)) && (end - 91.).abs() < 0.01, "{head:?} {end}");
    // Those of a line of another width, or of another size, are not its.
    for other in ["12700;;1 254000 381000 0", "25400;;0 254000 381000 0", "25400;;1 0 381000 0", "x"] {
        assert_eq!(of(other).1, 92., "{other}");
    }
}

/// Text that LibreOffice fits to its frame fills it, inside its margins, with its lines together.
#[test]
fn a_text_fitted_to_its_frame_is_stretched() {
    let of = |frame: &str, body: &str| {
        let line = |t: &str| format!("<a:p><a:r><a:rPr sz='1200'/><a:t>{t}</a:t></a:r></a:p>");
        let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/><p:cNvSpPr/><p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' frame='{frame}'/></p:ext></p:extLst></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'/><a:noFill/></p:spPr><p:txBody><a:bodyPr lIns='127000' tIns='0' rIns='0' bIns='0'{body}</a:bodyPr>{}{}</p:txBody></p:sp>", line("HHHHHHHH"), line("HHHH"));
        let p = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0);
        assert!(p.texts.iter().any(|t| &*t.shape.text == "HHHHHHHH"));
        let letters: Vec<[f32; 4]> = p.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some(f.contours.iter().flat_map(|c| &c.0).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])) } else { None }).collect();
        letters
    };
    let fits = "><a:normAutofit/>";
    for frame in ["tsl000;2540000 1270000;draw:fit-to-size=true", "tsl000;2540000 1270000;draw:fit-to-size=all"] {
        let v = of(frame, fits);
        assert_eq!(v.len(), 12);
        let (first, last, below) = (v[0], v[7], v[11]);
        assert!(first[0] > 10. && first[0] < 14. && last[2] > 194. && last[2] <= 200., "{v:?}");
        // Half as long, and in the lower half of the frame.
        assert!((below[2] - 105.).abs() < 3. && first[1] < 20. && first[3] < 50. && below[1] > 50. && below[3] > 80. && below[3] < 100., "{v:?}");
    }
    // Neither one that only shrinks, nor one that no longer fits itself.
    for (frame, body) in [("tsl000;2540000 1270000;draw:fit-to-size=shrink-to-fit", fits), ("tsl000;2540000 1270000;draw:fit-to-size=true", "><a:noAutofit/>"), ("", fits)] {
        assert!(of(frame, body).is_empty(), "{frame} {body}");
    }
}
/// The curve of a connector that comes from ODF is the one of LibreOffice, with handles half as long again.
#[test]
fn a_curved_connector_of_libreoffice() {
    let s = "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id='4' name='t'/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm flipH='1'><a:off x='0' y='0'/><a:ext cx='1270000' cy='1270000'/></a:xfrm><a:prstGeom prst='PRST'><a:avLst/></a:prstGeom><a:ln w='12700'><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:ln></p:spPr></p:cxnSp>";
    let path_of = |s: &str, ours: bool, prst: &str| {
        let mut q = package(&s.replace("PRST", prst), "");
        if ours {
            q.set("ppt/presentation.xml", b"<p:presentation xmlns:p='p' xmlns:r='r'><p:sldIdLst><p:sldId id='1' r:id='r0'/></p:sldIdLst><p:sldSz cx='6350000' cy='3810000'/><p:extLst><p:ext uri='urn:rustyoffice:lines'/></p:extLst></p:presentation>".to_vec());
        }
        let v = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        v.into_iter().find_map(|c| if let Command::Figure(f) = c { f.stroke.is_some().then(|| f.contours[0].0.clone()) } else { None }).unwrap()
    };
    let path = |ours: bool, prst: &str| path_of(s, ours, prst);
    // How far it goes before it is a tenth of the way down: from the right, for it is mirrored.
    let early = |v: &[(f32, f32)]| 100. - v.iter().find(|p| p.1 >= 10.).unwrap().0;
    let (there, here) = (path(false, "curvedConnector3"), path(true, "curvedConnector3"));
    assert_eq!((here[0], here[here.len() - 1]), ((100., 0.), (0., 100.)));
    // Its handles are at 75 and 25: that of PowerPoint is still at 28.
    assert!((early(&here) - 32.5).abs() < 1.5 && early(&there) < 30., "{} {}", early(&there), early(&here));
    // With five legs both draw the same.
    assert_eq!(path(true, "curvedConnector5"), path(false, "curvedConnector5"));
    assert_ne!(path(true, "curvedConnector4"), path(false, "curvedConnector4"));
    // Unless LibreOffice draws it as PowerPoint does.
    let s = s.replace("<p:nvPr/>", "<p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><o:odf xmlns:o='urn:rustyoffice:odf' rounded='1'/></p:ext></p:extLst></p:nvPr>");
    assert_eq!(path_of(&s, true, "curvedConnector3"), there);
}

/// The boxes of the letters of a text along its shape, and how many figures have a line.
fn along(says: &str, geometry: &str, text: &str) -> (Vec<[f32; 4]>, usize) {
    let lines: String = text.split('/').map(|t| format!("<a:p><a:r><a:rPr sz='1200'/><a:t>{t}</a:t></a:r></a:p>")).collect();
    let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/><p:cNvSpPr/><p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' curved='{says}'/></p:ext></p:extLst></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x='1270000' y='1270000'/><a:ext cx='2540000' cy='1270000'/></a:xfrm>{geometry}<a:noFill/><a:ln w='12700'><a:solidFill><a:srgbClr val='00FF00'/></a:solidFill></a:ln></p:spPr><p:txBody><a:bodyPr/>{lines}</p:txBody></p:sp>");
    let p = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0);
    let figures: Vec<&Figure> = p.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some(&**f) } else { None }).collect();
    let bbox = |f: &Figure| f.contours.iter().flat_map(|c| &c.0).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    // What it says is where it is drawn, for who looks for it.
    if let (Some(t), Some(b)) = (p.texts.first(), figures.iter().filter(|f| f.fill.is_some()).map(|f| bbox(f)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])) {
        assert!(t.x <= b[0] + 0.1 && t.x > b[0] - 2. && t.y <= b[1] + 0.1 && t.y > b[1] - 2., "{} {} {b:?}", t.x, t.y);
    }
    (figures.iter().filter(|f| f.fill.is_some()).map(|f| bbox(f)).collect(), figures.iter().filter(|f| f.stroke.is_some()).count())
}
const OPEN: &str = "<a:custGeom><a:pathLst><a:path w='200' h='100' fill='none'><a:moveTo><a:pt x='0' y='0'/></a:moveTo><a:lnTo><a:pt x='200' y='0'/></a:lnTo><a:moveTo><a:pt x='0' y='100'/></a:moveTo><a:lnTo><a:pt x='200' y='100'/></a:lnTo></a:path></a:pathLst></a:custGeom>";

/// The shape goes from (100, 100) to (300, 200), and its two lines go to the right.
#[test]
fn a_text_goes_along_the_lines_of_its_shape() {
    let near = |a: f32, b: f32| (a - b).abs() < 2.5;
    let (v, lines) = along("style=rotate;adjust=left", OPEN, "HHH/HH");
    assert_eq!((v.len(), lines), (5, 1), "{v:?}");
    // One paragraph over each.
    assert!(near(v[0][0], 101.) && near(v[0][3], 100.) && v[0][1] < 93. && near(v[3][0], 101.) && near(v[3][3], 200.), "{v:?}");
    let at = |says: &str| along(says, OPEN, "HHH").0;
    let (left, right, centre) = (at("style=rotate;adjust=left;start=127000"), at("style=rotate;adjust=right;start=127000"), at("style=rotate;adjust=center;start=127000"));
    assert!(near(left[0][0], 111.) && near(right[2][2], 289.) && near((centre[0][0] + centre[2][2]) / 2., 200.), "{left:?} {right:?} {centre:?}");
    let all = at("style=rotate;adjust=autosize");
    assert!(near(all[0][0], 106.) && all[2][2] > 285. && all[2][2] < 301. && all[0][3] - all[0][1] > 40., "{all:?}");
    let up = at("style=rotate;adjust=left;distance=127000");
    assert!(near(up[0][3], 90.), "{up:?}");
    // From the other end, and below.
    let back = at("style=rotate;adjust=left;mirror=true");
    assert!(near(back[0][2], 299.) && near(back[0][1], 100.) && back[0][3] > 107., "{back:?}");
    // What does not fit is not seen, but each line begins again.
    let (long, _) = along("style=rotate;adjust=right", OPEN, &format!("{}/H", "H".repeat(60)));
    assert!(long.len() > 20 && long.len() < 30 && near(long[0][0], 101.) && long[long.len() - 1][3] > 199., "{long:?}");
    assert_eq!(along("style=rotate;hide-form=true", OPEN, "HHH").1, 0);
    assert_eq!(along("style=rotate;outline=true;hide-form=true", OPEN, "HHH").1, 3);
    // Without it, as always.
    assert!(along("", OPEN, "HHH").0.is_empty());
}
#[test]
fn a_text_along_a_closed_shape_begins_below_and_turns_left() {
    let of = |prst: &str| along("style=rotate;adjust=left", &format!("<a:prstGeom prst='{prst}'><a:avLst/></a:prstGeom>"), "HHH").0;
    for prst in ["rect", "ellipse"] {
        let v = of(prst);
        assert!(v[0][2] < 200.5 && v[0][2] > 197. && v[1][2] < v[0][0] && v[0][1] > 198., "{prst}: {v:?}");
    }
    let v = of("roundRect");
    assert!(v[0][0] > 199.5 && v[1][0] > v[0][2] && v[0][3] < 201., "{v:?}");
}
#[test]
fn how_the_letters_stand_along_a_shape() {
    // Upwards to the right, at 45 degrees.
    let up = "<a:custGeom><a:pathLst><a:path w='200' h='100' fill='none'><a:moveTo><a:pt x='0' y='100'/></a:moveTo><a:lnTo><a:pt x='100' y='0'/></a:lnTo></a:path></a:pathLst></a:custGeom>";
    let of = |stand: &str, more: &str| along(&format!("style={stand};adjust=left{more}"), up, "H").0;
    let size = |b: [f32; 4]| (b[2] - b[0], b[3] - b[1]);
    let (turned, upright, x, y) = (of("rotate", "")[0], of("upright", "")[0], of("slant-x", "")[0], of("slant-y", "")[0]);
    let (w, h) = size(upright);
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let is = |b: [f32; 4], a: (f32, f32)| (size(b).0 - a.0).abs() < 0.3 && (size(b).1 - a.1).abs() < 0.3;
    assert!(is(turned, ((w + h) * k, (w + h) * k)) && is(x, (w + h * k, h * k)) && is(y, (w * k, h + w * k)), "{turned:?} {upright:?} {x:?} {y:?}");
    // The upright one is centred where it begins; the slanted one leans back.
    assert!(((upright[0] + upright[2]) / 2. - 100.).abs() < 0.5 && x[0] < upright[0] - 4.);
    // The shadow first: moved along the letter, or leaning.
    let moved = of("rotate", ";shadow=slant;shadow-offset-x=127000;shadow-offset-y=0");
    assert_eq!(moved.len(), 2);
    assert!((moved[0][0] - moved[1][0] - 10. * k).abs() < 0.1 && (moved[1][1] - moved[0][1] - 10. * k).abs() < 0.1, "{moved:?}");
    let leans = of("upright", ";shadow=none;shadow-offset-x=108000;shadow-offset-y=18000");
    assert!((size(leans[0]).0 - w - h * 0.25).abs() < 0.3 && (size(leans[0]).1 - h * 0.433).abs() < 0.3, "{leans:?}");
    assert_eq!(of("rotate", ";shadow=normal;shadow-offset-x=127000").len(), 1);
}

/// What LibreOffice says of a fontwork counts only when its shape says so.
#[test]
fn a_fontwork_of_libreoffice_fills_its_arch() {
    let of = |says: &str, prst: &str| {
        let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/><p:cNvSpPr/><p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' warped='{says}'/></p:ext></p:extLst></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='2540000'/></a:xfrm><a:prstGeom prst='rect'/><a:noFill/></p:spPr><p:txBody><a:bodyPr><a:prstTxWarp prst='{prst}'><a:avLst/></a:prstTxWarp></a:bodyPr><a:p><a:pPr algn='ctr'/><a:r><a:rPr sz='1200'/><a:t>Hx</a:t></a:r></a:p></p:txBody></p:sp>");
        let p = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0);
        p.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some(f.contours.iter().flat_map(|c| &c.0).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])) } else { None }).collect::<Vec<_>>()
    };
    let wide = |v: &[[f32; 4]]| v[1][2] - v[0][0];
    let (whole, own, other) = (of("scale=path", "textArchUp"), of("mode=path;scale=shape", "textArchUp"), of("", "textArchUp"));
    assert!(wide(&whole) > 150. && wide(&own) < 25. && own[0][0] < 10. && other[0][0] > 80., "{whole:?} {own:?} {other:?}");
    let (middle, right) = (of("scale=shape;side=center", "textArchUp"), of("scale=shape;side=right", "textArchUp"));
    assert!((middle[0][0] + middle[1][2] - 200.).abs() < 8. && right[1][2] > 190., "{middle:?} {right:?}");
    // Every letter as high as the others.
    let high = |v: &[[f32; 4]]| (v[1][3] - v[1][1]) / (v[0][3] - v[0][1]);
    assert!(high(&of("same=true", "textPlain")) > 0.98 && high(&of("same=false", "textPlain")) < 0.9);
}

#[test]
fn even_lines_do_not_depend_on_the_font() {
    let rows = |font: &str, even: &str| {
        let row = format!("<a:p><a:r><a:rPr sz='2000'><a:latin typeface='{font}'/></a:rPr><a:t>x</a:t></a:r></a:p>");
        let ext = format!("<p:nvPr><p:extLst><p:ext uri='urn:rustyoffice:odf'><o:odf xmlns:o='urn:rustyoffice:odf' {even}/></p:ext></p:extLst></p:nvPr>");
        // The one after it goes on as always.
        let one = |ext: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id='4' name='t'/><p:cNvSpPr/>{ext}</p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='5080000' cy='2540000'/></a:xfrm></p:spPr><p:txBody><a:bodyPr tIns='0'/>{}</p:txBody></p:sp>", row.repeat(2));
        let c = read(&mut package(&(one(&ext) + &one("")), ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        c.iter().filter_map(|c| if let Command::Text { y, .. } = c { Some(*y) } else { None }).collect::<Vec<_>>()
    };
    for font in ["Carlito", "DejaVu Sans"] {
        let (even, usual) = (rows(font, "even='1'"), rows(font, ""));
        assert!((even[0] - 20.).abs() < 0.01 && (even[1] - 44.).abs() < 0.01, "{even:?}");
        assert!(even[2..] == usual[2..] && usual[..2] == usual[2..], "{even:?} {usual:?}");
    }
}

/// LibreOffice writes its lines with no width at all: they are seen, and with heads that can be seen too.
#[test]
fn a_line_with_no_width_is_seen() {
    let of = |w: &str| {
        let v = painted(&look(&xf(""), &format!("<a:ln {w}><a:solidFill><a:srgbClr val='3465A4'/></a:solidFill><a:tailEnd type='triangle'/></a:ln>")).replace("prst='rect'", "prst='line'"));
        let thick = v.iter().find_map(|c| if let Command::Figure(f) = c { f.stroke.as_ref().map(|t| t.thickness) } else { None });
        let head = v.iter().find_map(|c| match c {
            Command::Figure(f) if f.stroke.is_none() => Some(f.contours.iter().flat_map(|c| &c.0).fold([f32::MAX, f32::MIN], |b, p| [b[0].min(p.0), b[1].max(p.0)])),
            _ => None,
        });
        (thick.unwrap(), head.map(|b| b[1] - b[0]).unwrap())
    };
    let (none, thin, thick) = (of("w='0'"), of("w='12700'"), of("w='50800'"));
    assert_eq!((none.0, thin.0, thick.0), (0.5, 1., 4.));
    // The same head up to two points, and in proportion from there.
    assert!(none.1 > 4. && (none.1 - thin.1).abs() < 0.1 && thick.1 > 1.8 * none.1, "{none:?} {thin:?} {thick:?}");
}
