//! Tables painted with the styles PowerPoint brings, of which a file only says the identifier.
use super::*;

/// A table of four rows and three columns, of 60 by 20 points each cell, with its corner at (0, 0).
fn table(style: &str, flags: &str, pr: &str, tc_pr: &str) -> Vec<Command> {
    let cell = format!("<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:rPr sz='600'/><a:t>x</a:t></a:r></a:p></a:txBody><a:tcPr>{tc_pr}</a:tcPr></a:tc>");
    let row = format!("<a:tr h='254000'>{}</a:tr>", cell.repeat(3));
    let s = format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id='4' name='t'/></p:nvGraphicFramePr><p:xfrm><a:off x='0' y='0'/><a:ext cx='2286000' cy='1016000'/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr {flags}>{pr}<a:tableStyleId>{style}</a:tableStyleId></a:tblPr><a:tblGrid>{}</a:tblGrid>{}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        "<a:gridCol w='762000'/>".repeat(3),
        row.repeat(4)
    );
    let mut q = package(&s, "");
    q.set("ppt/_rels/m.xml.rels", format!("<Relationships><Relationship Id='r0' Type='{RELS}/theme' Target='t.xml'/></Relationships>").into_bytes());
    q.set("ppt/t.xml", THEME.into());
    read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands
}
/// The fills as they are painted: box, colour and opacity.
fn fills(v: &[Command]) -> Vec<([f32; 4], u32, f32)> {
    let mut o = vec![];
    for c in &v[1..] {
        match c {
            Command::Rect { x, y, w, h, color } if *w > 1. => o.push(([*x, *y, *w, *h], *color, 1.)),
            Command::Figure(f) => {
                if let Some(Paint::Solid(c, a)) = f.fill {
                    let p = &f.contours[0].0;
                    o.push(([p[0].0, p[0].1, p[2].0 - p[0].0, p[2].1 - p[0].1], c, a));
                }
            }
            _ => {}
        }
    }
    o
}
/// The lines from one point to another, in the order they are painted: thickness and colour.
fn lines(v: &[Command], from: (f32, f32), to: (f32, f32)) -> Vec<(f32, u32)> {
    v.iter().filter_map(|c| match c {
        Command::Line { x0, y0, x1, y1, thickness, color, .. } if ((*x0, *y0), (*x1, *y1)) == (from, to) => Some((*thickness, *color)),
        _ => None,
    }).collect()
}
fn inks(v: &[Command]) -> Vec<u32> {
    v.iter().filter_map(|c| if let Command::Text { color, .. } = c { Some(*color) } else { None }).collect()
}
/// Lines of 1, 2 and 3 points, and flat fills, of the colour that asks for them.
const THEME: &str = "<a:theme xmlns:a='a'><a:themeElements><a:clrScheme name='x'><a:dk1><a:srgbClr val='000000'/></a:dk1><a:lt1><a:srgbClr val='FFFFFF'/></a:lt1><a:accent1><a:srgbClr val='4472C4'/></a:accent1></a:clrScheme><a:fmtScheme name='x'><a:fillStyleLst><a:solidFill><a:schemeClr val='phClr'/></a:solidFill><a:solidFill><a:schemeClr val='phClr'/></a:solidFill><a:solidFill><a:schemeClr val='phClr'/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w='12700'><a:solidFill><a:schemeClr val='phClr'/></a:solidFill></a:ln><a:ln w='25400'><a:solidFill><a:schemeClr val='phClr'/></a:solidFill></a:ln><a:ln w='38100'><a:solidFill><a:schemeClr val='phClr'/></a:solidFill></a:ln></a:lnStyleLst></a:fmtScheme></a:themeElements></a:theme>";

#[test]
fn a_style_that_is_only_named() {
    // Themed 2: its colour is behind the whole table, and its bands are a veil over it.
    let v = table("{d113a9d2-9d6b-4929-aa2d-f23b5ee8cbe7}", "firstRow='1' bandRow='1'", "", "");
    let f = fills(&v);
    assert_eq!(f[0], ([0., 0., 180., 80.], 0x4472C4, 1.));
    // The master of these tests swaps light and dark, but `lt1` is that of the theme.
    let bands: Vec<_> = f[1..].iter().map(|f| (f.0[1], f.1, f.2)).collect();
    assert_eq!(bands, [20., 20., 20., 60., 60., 60.].map(|y| (y, 0xFFFFFF, 0.2)));
    assert_eq!(inks(&v), [0xFFFFFF; 12], "white letters over a dark table");
    assert_eq!(lines(&v, (0., 20.), (60., 20.)), [(3., 0xFFFFFF)], "a line under the header");
    assert!(lines(&v, (60., 0.), (60., 20.)).is_empty() && lines(&v, (60., 40.), (60., 60.)).is_empty(), "and none between columns");
}
#[test]
fn the_default_style_has_the_colours_of_office() {
    let v = table("{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}", "firstRow='1' bandRow='1'", "", "");
    let of_row = |k: usize| fills(&v)[k * 3].1;
    assert_eq!([of_row(0), of_row(1), of_row(2), of_row(3)], [0x4472C4, 0xCFD5EA, 0xE9EBF5, 0xCFD5EA]);
}
#[test]
fn the_line_of_the_stronger_part_is_on_top() {
    // Themed 1: under the header a white line, wider than that of the row below it.
    let v = table("{3C2FFA5D-87B4-456A-9821-1D502468CF0F}", "firstRow='1' bandRow='1'", "", "");
    let l = lines(&v, (60., 20.), (120., 20.));
    assert_eq!(l, [(1., 0x4472C4), (2., 0xFFFFFF)]);
    // Light 3 ends its rows with a double line above the totals.
    let v = table("{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}", "firstRow='1' lastRow='1'", "", "");
    let third = 4. / 3.;
    for y in [60. - third, 60. + third] {
        assert_eq!(lines(&v, (0., y), (60., y)), [(third, 0x4472C4)], "{y}");
    }
    // `tx1` does go through the map of the master, which swaps light and dark.
    assert_eq!(inks(&v)[..4], [0x4472C4, 0x4472C4, 0x4472C4, 0xFFFFFF], "the header in its colour");
}
#[test]
fn the_background_of_the_table() {
    // Its own instead of that of its style; and a cell without fill lets it be seen.
    let own = "<a:solidFill><a:srgbClr val='00FF00'/></a:solidFill>";
    let v = table("{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}", "", own, "<a:noFill/>");
    assert_eq!(fills(&v), [([0., 0., 180., 80.], 0x00FF00, 1.)]);
    // With a shadow, under it.
    let shadow = format!("{own}<a:effectLst><a:outerShdw dist='127000' dir='0'><a:srgbClr val='0000FF'/></a:outerShdw></a:effectLst>");
    let v = table("{2D5ABB26-0587-4C30-8999-92F81FD0307C}", "", &shadow, "");
    let f = fills(&v);
    assert!(f.len() == 2 && f[0].0[0] == 10. && f[0].1 == 0x0000FF && f[1].1 == 0x00FF00, "{f:?}");
    // One that nobody knows is painted without any.
    assert!(fills(&table("{00000000-1111-2222-3333-444444444444}", "firstRow='1'", "", "")).is_empty());
}
#[test]
fn a_picture_with_a_transparent_colour() {
    use ooxml::picture::Look;
    let mut e = crate::edit::Editor::blank();
    let id = e.insert_image(0, render::image_write::fast_png(&[255, 255, 255, 255, 9, 9, 9, 255], 2, 1).unwrap(), "png", 200, 100).unwrap();
    e.set_picture_look(0, &[id], Look { clear: Some([255; 3]), ..Look::default() }).unwrap();
    let part = "ppt/slides/slide1.xml";
    let change = "<a:clrChange><a:clrFrom><a:srgbClr val=\"FFFFFF\"/></a:clrFrom><a:clrTo><a:srgbClr val=\"FFFFFF\"><a:alpha val=\"0\"/></a:srgbClr></a:clrTo></a:clrChange>";
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    assert!(String::from_utf8(q.part(part).unwrap()).unwrap().contains(change));
    let p = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap();
    let look = p.pages[0].commands.iter().find_map(|c| match c {
        Command::Figure(f) => match &f.fill {
            Some(Paint::Image { look, .. }) => Some(look.look()),
            _ => None,
        },
        _ => None,
    });
    assert_eq!(look.unwrap().clear, Some([255; 3]));
    // Changing something else of the picture leaves it.
    let mut e = crate::edit::Editor::new(q.write().unwrap()).unwrap();
    let id = e.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
    let l = e.picture_look(0, id).unwrap();
    assert_eq!(l.clear, Some([255; 3]));
    e.set_picture_look(0, &[id], Look { bright: 0.2, ..l }).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    assert!(String::from_utf8(q.part(part).unwrap()).unwrap().contains(change));
}
#[test]
fn a_cell_has_the_lines_of_its_hatch() {
    let of = |fill: &str| table(ooxml::table_styles::PLAIN, "", "", fill);
    let red = |v: &[Command]| v.iter().filter(|c| format!("{c:?}").contains(&0xFF0000.to_string())).count();
    let hatch = "<a:pattFill prst='cross'><a:fgClr><a:srgbClr val='FF0000'/></a:fgClr><a:bgClr><a:srgbClr val='FFFFFF'><a:alpha val='0'/></a:srgbClr></a:bgClr></a:pattFill>";
    assert_eq!(red(&of("")), 0);
    assert!(red(&of(hatch)) >= 12, "{}", red(&of(hatch)));
}

/// Without a background, the shadow of a table is that of its cells and its lines, under all of them.
#[test]
fn a_table_without_background_has_a_shadow() {
    let shadow = "<a:effectLst><a:outerShdw blurRad='0' dist='63500' dir='0'><a:srgbClr val='808080'/></a:outerShdw></a:effectLst>";
    let line = "<a:lnB w='12700'><a:solidFill><a:srgbClr val='000000'/></a:solidFill></a:lnB>";
    let of = |pr: &str, tc: &str| table("{2D5ABB26-0587-4C30-8999-92F81FD0307C}", "", pr, tc);
    let shades = |v: &[Command]| v.iter().filter_map(|c| if let Command::Figure(f) = c { Some(f.contours.len()).filter(|_| matches!(f.fill, Some(Paint::Solid(0x808080, _)))) } else { None }).collect::<Vec<_>>();
    assert_eq!(shades(&of(shadow, line)), [12]);
    let v = of(shadow, &format!("{line}<a:solidFill><a:srgbClr val='FF0000'/></a:solidFill>"));
    assert_eq!(shades(&v), [24]);
    let place = |k: &dyn Fn(&Command) -> bool| v.iter().position(k).unwrap();
    assert!(place(&|c| matches!(c, Command::Figure(_))) < place(&|c| matches!(c, Command::Rect { color: 0xFF0000, .. })));
    assert!(shades(&of("", line)).is_empty());
    // That of the background, if it has one.
    assert_eq!(shades(&of(&format!("<a:solidFill><a:srgbClr val='00FF00'/></a:solidFill>{shadow}"), line)), [1]);
}
/// The hatch of a cell is the one it carries, not the nearest of PowerPoint.
#[test]
fn the_exact_hatch_of_a_cell() {
    let lines = |ext: &str| {
        let v = table("{2D5ABB26-0587-4C30-8999-92F81FD0307C}", "", "", &format!("<a:pattFill prst='horz'><a:fgClr><a:srgbClr val='0000AA'/></a:fgClr><a:bgClr><a:srgbClr val='FFFFFF'/></a:bgClr></a:pattFill>{ext}"));
        v.iter().filter(|c| matches!(c, Command::Line { color: 0x0000AA, .. })).count()
    };
    let exact = "<a:extLst><a:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' hatch='0 127000 1'/></a:ext></a:extLst>";
    // Every 10 points in cells of 20, or every 3.
    assert!(lines(exact) <= 12 * 3 && lines("") >= 12 * 5, "{} {}", lines(exact), lines(""));
}
/// A table with a merged cell of three lines in its first column, and a turned one: LibreOffice's or not.
#[test]
fn a_table_of_libreoffice_makes_room_as_there() {
    let cell = |attr: &str, text: &str, pr: &str| format!("<a:tc {attr}><a:txBody><a:bodyPr/>{text}</a:txBody><a:tcPr {pr}/></a:tc>");
    let p = |t: &str| format!("<a:p><a:r><a:rPr sz='1000'/><a:t>{t}</a:t></a:r></a:p>");
    let row = |a: String, b: String| format!("<a:tr h='381000'>{a}{b}</a:tr>");
    let of = |ours: bool, turned: &str| {
        let rows = row(cell("rowSpan='2'", &p("a").repeat(3), ""), cell("", &p("b"), turned)) + &row(cell("vMerge='1'", "", ""), cell("", &p("c"), "")) + &row(cell("", &p("d"), ""), cell("", &p("e"), ""));
        let s = format!("<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id='4' name='t'/></p:nvGraphicFramePr><p:xfrm><a:off x='0' y='0'/><a:ext cx='1524000' cy='1143000'/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w='762000'/><a:gridCol w='762000'/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
        let mut q = package(&s, "");
        if ours {
            q.set("ppt/presentation.xml", b"<p:presentation xmlns:p='p' xmlns:r='r'><p:sldIdLst><p:sldId id='1' r:id='r0'/></p:sldIdLst><p:sldSz cx='6350000' cy='3810000'/><p:extLst><p:ext uri='urn:rustyoffice:lines'/></p:extLst></p:presentation>".to_vec());
        }
        let v = read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        v.iter().filter_map(|c| if let Command::Text { x, y, .. } = c { Some((*x, *y)) } else { None }).collect::<Vec<_>>()
    };
    // Three letters of the merged cell, and `b`, `c`, `d` and `e`: `c` is in the second row, and `d` in the third.
    let (there, here) = (of(false, ""), of(true, ""));
    assert!((there[4].1 - there[3].1 - 30.).abs() < 0.1 && (there[5].1 - there[3].1 - 60.).abs() < 0.1, "{there:?}");
    let rows = (here[4].1 - here[3].1, here[5].1 - here[4].1);
    let whole = here[2].1 - here[0].1 + 12.2 + 7.2;
    assert!((rows.1 - whole).abs() < 0.5 && (rows.0 + rows.1 - (90. - (90. - whole) / 2.)).abs() < 0.5, "{here:?}");
    // What is turned stays at the left in LibreOffice, and where it is told to in PowerPoint.
    for (turned, wanted) in [("vert='vert'", [false, true]), ("vert='vert270' anchor='b'", [false, true]), ("vert='vert270'", [true, true]), ("vert='vert' anchor='b'", [true, true])] {
        assert_eq!([false, true].map(|o| of(o, turned)[3].0 < 90.), wanted, "{turned}");
    }
}
/// A word wider than its cell is broken by letters, however short it is, and each line is filled.
#[test]
fn a_short_word_in_a_narrow_cell() {
    let mut f = Fonts::default();
    let s = |w: u32| format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='a'/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='{}' cy='1270000'/></a:xfrm></p:spPr><p:txBody><a:bodyPr lIns='0' rIns='0'/><a:p><a:r><a:rPr sz='2000'/><a:t>iiiiiiiiii mm</a:t></a:r></a:p></p:txBody></p:sp>", w * 12_700);
    let mut rows = |w: u32| {
        let mut q = package(&s(w), "");
        let v = read(&mut q, &mut f, &mut |_| {}).unwrap().pages.remove(0).commands;
        let mut o: Vec<(f32, usize)> = vec![];
        for c in &v {
            if let Command::Text { y, shape, .. } = c {
                match o.last_mut() {
                    Some(l) if l.0 == *y => l.1 += shape.glyphs.len(),
                    _ => o.push((*y, shape.glyphs.len())),
                }
            }
        }
        o.iter().map(|l| l.1).collect::<Vec<_>>()
    };
    let narrow = rows(30);
    assert!(narrow.len() >= 3 && narrow[0] >= 5 && narrow[0] < 10, "{narrow:?}");
    let wide = rows(300);
    assert_eq!(wide.len(), 1, "{wide:?}");
}
/// But not for a rounding, nor when what does not fit is the font that takes the place of another.
#[test]
fn a_word_that_fills_its_box() {
    let mut f = Fonts::default();
    // The narrowest box, in tenths of a point, that keeps the word in a line.
    let mut least = |face: &str| {
        let mut lines = |w: u32| {
            let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='a'/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='{}' cy='1270000'/></a:xfrm></p:spPr><p:txBody><a:bodyPr lIns='0' rIns='0'/><a:p><a:r><a:rPr sz='2000'><a:latin typeface='{face}'/></a:rPr><a:t>Resultado</a:t></a:r></a:p></p:txBody></p:sp>", w * 1_270);
            let v = read(&mut package(&s, ""), &mut f, &mut |_| {}).unwrap().pages.remove(0).commands;
            v.iter().filter_map(|c| if let Command::Text { y, .. } = c { Some(y.to_bits()) } else { None }).collect::<std::collections::HashSet<_>>().len()
        };
        let v: Vec<u32> = (400..1400).collect();
        let k = v.partition_point(|w| lines(*w) > 1);
        v[k] as f32 / 10.
    };
    let l = Fonts::default().find("Carlito", false, false);
    let real = Fonts::default().width(&l, "Resultado") * 20.;
    assert!((least("Carlito") - real).abs() < 0.25, "{real}");
    let l = Fonts::default().find("Una Fuente Que No Hay", false, false);
    let real = Fonts::default().width(&l, "Resultado") * 20.;
    let got = least("Una Fuente Que No Hay");
    assert!(got < real * 0.9 && got > real * 0.8, "{got} {real}");
}
/// Turned text that needs more lines than there is room for across makes its row taller, and is not over the cell beside it.
#[test]
fn a_row_grows_with_its_turned_text() {
    let cell = |text: &str, pr: &str| format!("<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:rPr sz='1200'/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr {pr}/></a:tc>");
    let words = "word ".repeat(40);
    for way in ["vert", "vert270"] {
        let rows = format!("<a:tr h='508000'>{}{}</a:tr><a:tr h='254000'>{}{}</a:tr>", cell("a", ""), cell(&words, &format!("vert='{way}'")), cell("b", ""), cell("c", ""));
        let s = format!("<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id='4' name='t'/></p:nvGraphicFramePr><p:xfrm><a:off x='0' y='0'/><a:ext cx='1524000' cy='762000'/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w='762000'/><a:gridCol w='762000'/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
        let v = read(&mut package(&s, ""), &mut Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands;
        let xs: Vec<f32> = v.iter().filter_map(|c| if let Command::Text { x, rotation, .. } = c { (*rotation != 0.).then_some(*x) } else { None }).collect();
        assert!(xs.len() > 2 && xs.iter().all(|x| (60. ..=120.).contains(x)), "{way}: {xs:?}");
        let y = |t: &str| v.iter().find_map(|c| if let Command::Text { y, shape, .. } = c { (shape.text.trim() == t).then_some(*y) } else { None }).unwrap();
        assert!(y("b") - y("a") > 200., "{way}: {} {}", y("a"), y("b"));
    }
}
