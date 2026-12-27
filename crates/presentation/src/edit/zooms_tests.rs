use super::*;
use crate::ClickAction;

/// A picture that differs in what follows its end.
fn png(c: u8) -> Vec<u8> {
    let mut v = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    v.push(c);
    v
}
fn four() -> Editor {
    let mut e = Editor::blank();
    for _ in 0..3 {
        e.new_slide(Some(0), 0).unwrap();
    }
    e
}
fn slide(b: &[u8], n: usize) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(&format!("ppt/slides/slide{n}.xml")).unwrap()).unwrap()
}
#[test]
fn zooms_are_put_drawn_and_saved() {
    let mut f = Fonts::default();
    let mut e = four();
    let ids = e.insert_zooms(0, &[(2, png(200)), (3, png(100))], true).unwrap();
    assert_eq!(ids.len(), 2);
    let b = e.bytes().unwrap();
    testdir::package::check("zooms", &b);
    for mut e in [e, Editor::new(b).unwrap()] {
        let z = e.zooms(0);
        assert_eq!(z.iter().map(|z| (z.slides.clone(), z.back, z.ms, z.cover)).collect::<Vec<_>>(), [(2..3, true, 1000, false), (3..4, true, 1000, false)]);
        let (page, shapes) = e.draw(0, &mut f).unwrap();
        let there: Vec<_> = page.links.iter().filter_map(|l| e.action_of(&l.target)).collect();
        assert_eq!(there, [ClickAction::Slide(2), ClickAction::Slide(3)]);
        assert_eq!(page.commands.iter().filter(|c| matches!(c, Command::Image { .. })).count(), 2);
        let b: Vec<_> = shapes.iter().filter(|s| z.iter().any(|z| z.shape == s.id)).map(|s| s.bbox).collect();
        assert!(b.len() == 2 && b[0][0] + b[0][2] < b[1][0] && page.links[0].bbox == b[0], "{b:?}");
    }
}
#[test]
fn what_they_say_stays_true() {
    let mut e = four();
    let id = e.insert_zooms(0, &[(2, png(200))], false).unwrap()[0];
    let sid = e.state.slides[2].sid;
    // Of another size: PowerPoint keeps it twice.
    e.set_boxes(0, &[(id, [10., 10., 100., 50.])]).unwrap();
    let s = slide(&e.bytes().unwrap(), 1);
    assert_eq!(s.matches("cx=\"1270000\" cy=\"635000\"").count(), 3, "{s}");
    // The slide moves: it is the same one.
    e.state.slides.swap(2, 3);
    assert_eq!(e.zooms(0)[0].slides, 3..4);
    e.state.slides.swap(2, 3);
    // Without its slide it is a picture, and undoing gives it back.
    e.delete_slide(2).unwrap();
    assert!(e.zooms(0).is_empty());
    let b = e.bytes().unwrap();
    testdir::package::check("a zoom to nowhere", &b);
    let s = slide(&b, 1);
    assert!(!s.contains("sldZmObj") && s.contains("<p:pic>") && !s.contains("hlinksldjump"), "{s}");
    e.undo(false);
    assert!(slide(&e.bytes().unwrap(), 1).contains(&format!("sldId=\"{sid}\"")));
}
#[test]
fn one_that_only_powerpoint_understands() {
    let mut e = four();
    e.insert_zooms(0, &[(2, png(200))], false).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let (a, b) = (x.find("<mc:Fallback>").unwrap(), x.find("</mc:Fallback>").unwrap() + 14);
    q.set("ppt/slides/slide1.xml", format!("{}{}", &x[..a], &x[b..]).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let page = e.draw(0, &mut Fonts::default()).unwrap().0;
    assert_eq!(e.action_of(&page.links[0].target), Some(ClickAction::Slide(2)));
    assert!(page.commands.iter().any(|c| matches!(c, Command::Image { .. })));
}
#[test]
fn a_section_and_a_summary() {
    let mut e = four();
    e.add_section(2, "Two", "One").unwrap();
    let ids: Vec<String> = e.section_ids().iter().map(|s| s.to_string()).collect();
    e.insert_zooms(0, &[(2, png(200))], true).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let old = &x[x.find("<pslz:sldZm>").unwrap()..x.find("</pslz:sldZm>").unwrap() + 13];
    let pr = &old[old.find("<pslz:zmPr").unwrap()..old.find("</pslz:sldZmObj>").unwrap()];
    let section = |id: &str, kind: &str| format!("<z:{kind}ZmObj xmlns:z=\"urn:z\" sectionId=\"{id}\">{}</z:{kind}ZmObj>", pr.replace("pslz:", "z:"));
    for (new, want) in [(format!("<z:sectionZm xmlns:z=\"urn:z\">{}</z:sectionZm>", section(&ids[1].to_lowercase(), "section")), vec![2..4]), (format!("<z:summaryZm xmlns:z=\"urn:z\">{}{}</z:summaryZm>", section(&ids[0], "summary"), section(&ids[1], "summary")), vec![0..2, 2..4])] {
        q.set("ppt/slides/slide1.xml", x.replace(old, &new).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        assert_eq!(e.zooms(0).into_iter().map(|z| z.slides).collect::<Vec<_>>(), want);
        assert!(e.zooms(0).iter().all(|z| z.back));
        // It is kept when something else changes.
        e.insert_text_box(0, [0., 0., 50., 50.]).unwrap();
        assert!(slide(&e.bytes().unwrap(), 1).contains(&new));
    }
}
#[test]
fn pictures_made_again() {
    let mut e = four();
    e.insert_zooms(0, &[(2, png(200)), (3, png(200))], false).unwrap();
    let n = e.renew_zooms(0, &mut |_, k| (k == 3).then(|| png(77))).unwrap();
    assert_eq!(n, 1);
    let page = e.draw(0, &mut Fonts::default()).unwrap().0;
    let seen: Vec<bool> = page.commands.iter().filter_map(|c| if let Command::Image { data, .. } = c { Some(***data == *png(77)) } else { None }).collect();
    assert_eq!(seen, [false, true]);
    testdir::package::check("zooms with new pictures", &e.bytes().unwrap());
    e.undo(false);
    let page = e.draw(0, &mut Fonts::default()).unwrap().0;
    assert!(page.commands.iter().all(|c| !matches!(c, Command::Image { data, .. } if ***data == *png(77))));
}
/// Numbers out of place, thousands of them, or nothing where something should be.
#[test]
fn damaged_ones() {
    let mut e = four();
    e.insert_zooms(0, &[(2, png(200))], true).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let old = &x[x.find("<pslz:sldZmObj").unwrap()..x.find("</pslz:sldZmObj>").unwrap() + 16];
    let id = old.split('"').nth(1).unwrap().to_string();
    for new in [String::new(), "<pslz:sldZmObj/>".into(), old.replace("sldId=\"", "sldId=\"-"), old.replace("sldId=\"", "sldId=\"99999999999"), old.replace("transitionDur=\"1000\"", "transitionDur=\"-4\"").replace("<p166:", "<p166x:").replace("</p166:", "</p166x:").replace("xmlns:p166=", "xmlns:p166x="), old.repeat(3000), format!("<pslz:sldZmObj sldId=\"{id}\"/>").repeat(3000)] {
        q.set("ppt/slides/slide1.xml", x.replace(old, &new).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        e.draw(0, &mut Fonts::default()).unwrap();
        assert!(e.zooms(0).len() <= MOST);
        e.insert_text_box(0, [0., 0., 50., 50.]).unwrap();
        Editor::new(e.bytes().unwrap()).unwrap().draw(0, &mut Fonts::default()).unwrap();
        e.renew_zooms(0, &mut |_, _| None).unwrap();
    }
    assert!(e.insert_zooms(0, &[(99, png(1))], true).is_err() && e.insert_zooms(0, &[], true).is_err());
}
/// As PowerPoint leaves a section zoom that comes back: it does not say so.
#[test]
fn coming_back_goes_without_saying() {
    let mut e = four();
    e.insert_zooms(0, &[(2, png(200))], true).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    q.set("ppt/slides/slide1.xml", x.replace(" returnToParent=\"1\"", "").into_bytes());
    assert!(Editor::new(q.write().unwrap()).unwrap().zooms(0)[0].back);
}
#[test]
fn a_section_zoom_follows_its_section() {
    let mut e = four();
    assert!(e.insert_section_zooms(0, &[(2, png(200))], true).is_err());
    e.add_section(2, "Two", "One").unwrap();
    // Any of its slides will do.
    e.insert_section_zooms(0, &[(3, png(200))], true).unwrap();
    assert_eq!(e.zooms(0).iter().map(|z| (z.slides.clone(), z.back)).collect::<Vec<_>>(), [(2..4, true)]);
    let parts: Vec<String> = e.state.slides.iter().map(|d| d.part.clone()).collect();
    // Its first slide is another: here, and for the programs that do not know zooms.
    e.move_slides(&[2], 4).unwrap();
    let b = e.bytes().unwrap();
    testdir::package::check("a section zoom", &b);
    for e in [&mut e, &mut Editor::new(b.clone()).unwrap()] {
        let page = e.draw(0, &mut Fonts::default()).unwrap().0;
        assert_eq!(page.links.iter().filter_map(|l| e.action_of(&l.target)).collect::<Vec<_>>(), [ClickAction::Slide(2)]);
    }
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let (x, rels) = (slide(&b, 1), String::from_utf8(q.part("ppt/slides/_rels/slide1.xml.rels").unwrap()).unwrap());
    let id = x.split("<a:hlinkClick r:id=\"").nth(1).unwrap().split('"').next().unwrap();
    let rel = rels.split("<Relationship ").find(|r| r.contains(&format!("Id=\"{id}\""))).unwrap();
    assert!(rel.contains(parts[3].rsplit('/').next().unwrap()), "{rel}");
}
#[test]
fn a_summary_of_the_presentation() {
    let mut e = four();
    let to = |v: &[usize]| v.iter().map(|k| (*k, png(*k as u8), format!("Part {k}"))).collect::<Vec<_>>();
    let names = ["Summary", "Summary section", "Before"];
    assert!(e.insert_summary_zoom(&[], names).is_err() && e.insert_summary_zoom(&to(&[9]), names).is_err());
    let at = e.insert_summary_zoom(&to(&[3, 1, 3]), names).unwrap();
    assert_eq!((at, e.num(), e.title(1)), (1, 5, "Summary".to_string()));
    let sections = |e: &Editor| e.sections().into_iter().map(|(i, n)| (i, n.to_string())).collect::<Vec<_>>();
    let want = [(0, "Before".to_string()), (1, "Summary section".into()), (2, "Part 1".into()), (4, "Part 3".into())];
    assert_eq!(sections(&e), want);
    let b = e.bytes().unwrap();
    testdir::package::check("a summary zoom", &b);
    let mut again = Editor::new(b).unwrap();
    for e in [&mut e, &mut again] {
        assert_eq!(sections(e), want);
        assert_eq!(e.zooms(1).into_iter().map(|z| (z.slides, z.back)).collect::<Vec<_>>(), [(2..4, true), (4..5, true)]);
        let (page, shapes) = e.draw(1, &mut Fonts::default()).unwrap();
        assert_eq!(page.links.iter().filter_map(|l| e.action_of(&l.target)).collect::<Vec<_>>(), [ClickAction::Slide(2), ClickAction::Slide(4)]);
        assert_eq!(page.commands.iter().filter(|c| matches!(c, Command::Image { .. })).count(), 2);
        // One shape, with both in it.
        let all = shapes.iter().find(|s| e.zooms(1)[0].shape == s.id).unwrap().bbox;
        assert!(page.links.iter().all(|l| l.bbox[0] >= all[0] - 0.1 && l.bbox[0] + l.bbox[2] <= all[0] + all[2] + 0.1));
        assert_eq!(e.renew_zooms(1, &mut |_, _| Some(png(99))).unwrap(), 2);
        // With one of its sections gone, the other still works.
        e.delete_slide(4).unwrap();
        assert_eq!(e.zooms(1).len(), 1);
        testdir::package::check("a summary with a section less", &e.bytes().unwrap());
    }
    // At the very beginning, with sections that are already there: they stay.
    let mut e = four();
    e.add_section(2, "Two", "One").unwrap();
    assert_eq!(e.insert_summary_zoom(&to(&[0, 2]), names).unwrap(), 0);
    assert_eq!(sections(&e), [(0, "Summary section".to_string()), (1, "One".into()), (3, "Two".into())]);
    e.undo(false);
    assert_eq!((e.num(), sections(&e)), (4, vec![(0, "One".to_string()), (2, "Two".into())]));
}
#[test]
fn rows_of_pictures_fit() {
    for n in [1, 2, 3, 4, 5, 7, 12, 60, 500] {
        let v = in_rows(n, [10., 20., 300., 150.], 16. / 9.);
        assert_eq!(v.len(), n);
        assert!(v.iter().all(|c| c[0] > 9.9 && c[1] > 19.9 && c[0] + c[2] < 310.1 && c[1] + c[3] < 170.1 && c[2] > 1.), "{n}");
    }
}
/// The pictures of a summary change with it, where PowerPoint reads them and where others do.
#[test]
fn a_summary_of_another_size() {
    let mut e = four();
    let to = [0, 1].map(|i| (i, png(i as u8), format!("S{i}")));
    let at = e.insert_summary_zoom(&to, ["Summary", "Summary", "Before"]).unwrap();
    let inner = |e: &mut Editor| {
        let x = e.xml(at).unwrap();
        let z = first(&x.0.root, "summaryZmObj").unwrap();
        let p = first(z, "spPr").unwrap().child("xfrm").unwrap();
        let of = |k: &str, a: &str| p.child(k).unwrap().attr(a).unwrap().parse::<f64>().unwrap();
        [of("off", "x"), of("off", "y"), of("ext", "cx"), of("ext", "cy")]
    };
    let mut f = Fonts::default();
    let s = e.draw(at, &mut f).unwrap().1.iter().max_by(|a, b| (a.bbox[2] * a.bbox[3]).total_cmp(&(b.bbox[2] * b.bbox[3]))).map(|s| (s.id, s.bbox)).unwrap();
    let before = inner(&mut e);
    e.set_boxes(at, &[(s.0, [10., 10., s.1[2] / 2., s.1[3] / 4.])]).unwrap();
    let after = inner(&mut e);
    for (k, by) in [2., 4., 2., 4.].into_iter().enumerate() {
        assert!((before[k] / by - after[k]).abs() < 60., "{before:?} {after:?}");
    }
    // Only moved, they stay as they are.
    e.set_boxes(at, &[(s.0, [50., 60., s.1[2] / 2., s.1[3] / 4.])]).unwrap();
    assert_eq!(inner(&mut e), after);
    testdir::package::check("a summary of another size", &e.bytes().unwrap());
}
/// The same when it is the slide that changes, with all that is on it, or the group that a summary is in.
#[test]
fn a_summary_of_a_slide_of_another_size() {
    let mut e = four();
    let to = [0, 1].map(|i| (i, png(i as u8), format!("S{i}")));
    let at = e.insert_summary_zoom(&to, ["Summary", "Summary", "Before"]).unwrap();
    // The pictures that PowerPoint puts inside the frame, on the slide, and those that others show.
    let both = |e: &mut Editor| {
        let x = e.xml(at).unwrap();
        let of = |p: &Elem, k: &str, a: &str| p.child(k).unwrap().attr(a).unwrap().parse::<f32>().unwrap() / EMU;
        let frame = first(&x.0.root, "graphicFrame").unwrap().child("xfrm").unwrap();
        let mut inner = vec![];
        objects(first(&x.0.root, "summaryZm").unwrap(), &mut inner);
        let inner: Vec<[f32; 4]> = inner.iter().map(|z| {
            let p = first(z, "spPr").unwrap().child("xfrm").unwrap();
            [of(frame, "off", "x") + of(p, "off", "x"), of(frame, "off", "y") + of(p, "off", "y"), of(p, "ext", "cx"), of(p, "ext", "cy")]
        }).collect();
        let seen: Vec<[f32; 4]> = e.draw(at, &mut Fonts::default()).unwrap().0.links.iter().map(|l| l.bbox).collect();
        (inner, seen)
    };
    let same = |(a, b): (Vec<[f32; 4]>, Vec<[f32; 4]>)| {
        assert_eq!((a.len(), b.len()), (2, 2));
        assert!(a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.1), "{a:?} {b:?}");
    };
    same(both(&mut e));
    let (w, h) = e.sizes();
    for (kw, kh) in [(0.5, 0.5), (1., 2.), (0.75, 1.)] {
        e.set_slide_size(w * kw, h * kh, true).unwrap();
        same(both(&mut e));
        testdir::package::check("a summary of a slide of another size", &e.bytes().unwrap());
        e.undo(false);
        same(both(&mut e));
    }
}
#[test]
fn beside_a_title_wherever_it_is() {
    for (title, area) in [(None, (0.27, 0.92)), (Some([0.05, 0.24]), (0.27, 0.92)), (Some([0.25, 0.55]), (0.57, 0.92)), (Some([0.7, 0.9]), (0.06, 0.68)), (Some([0., 1.]), (0.27, 0.92))] {
        let (top, end) = beside_title(title);
        assert!((top - area.0).abs() < 0.001 && (end - area.1).abs() < 0.001, "{title:?}: {top} {end}");
    }
}
