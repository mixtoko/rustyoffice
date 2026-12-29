use super::*;
use crate::ClickAction;
use render::Fonts;

const PNG: [u8; 67] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

fn other() -> Editor {
    let mut o = Editor::blank();
    o.new_slide(Some(0), 1).unwrap();
    o.insert_image(1, PNG.to_vec(), "png", 40, 30).unwrap();
    let s = o.insert_shape(1, 0, [10., 10., 50., 50.]).unwrap();
    o.set_click_action(1, &[s], Some(&ClickAction::Slide(0))).unwrap();
    o.set_notes(1, "a note").unwrap();
    o.set_theme(2).unwrap();
    o.duplicate(0).unwrap();
    o
}
fn masters(e: &mut Editor, c: Class) -> Vec<String> {
    e.ensure_masters();
    e.masters().iter().filter(|m| m.class == c).map(|m| m.name.clone()).collect()
}
/// Every relationship of the file leads to something, and every part is typed.
fn sound(b: &[u8]) -> Vec<String> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    for n in names.iter().filter(|n| !n.ends_with(".rels") && !n.ends_with('/')) {
        for r in q.relationships(n).values() {
            assert!(r.external || q.exists(&r.target), "{n} -> {}", r.target);
        }
    }
    for s in types.split("PartName=\"/").skip(1).filter_map(|s| s.split('"').next()) {
        assert!(q.exists(s), "typed and missing: {s}");
    }
    names
}

#[test]
fn a_chart_that_came_with_a_slide_leaves_with_it() {
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::RING, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    let mut o = Editor::blank();
    o.insert_chart(0, &g, book, &mut Fonts::default()).unwrap();
    let mut e = Editor::blank();
    let charts = |e: &mut Editor| sound(&e.bytes().unwrap()).iter().filter(|n| n.contains("chart") || n.contains("embeddings")).count();
    e.import_slides(&mut o, &[0], 1, false).unwrap();
    let with = charts(&mut e);
    assert!(with >= 2, "the chart and its workbook");
    assert!(e.undo(false));
    assert_eq!(charts(&mut e), 0, "undone");
    assert!(e.undo(true));
    assert_eq!(charts(&mut e), with, "done again");
    e.delete_slide(1).unwrap();
    assert_eq!(charts(&mut e), 0, "deleted");
}
#[test]
fn a_pasted_shape_brings_nothing_else_of_its_slide() {
    let mut e = Editor::blank();
    e.set_notes(0, "a note").unwrap();
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::RING, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    let mut f = Fonts::default();
    e.insert_chart(0, &g, book, &mut f).unwrap();
    e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let id = e.draw(0, &mut f).unwrap().1.iter().find(|s| s.bbox == [10., 10., 50., 50.]).unwrap().id;
    let names = |e: &mut Editor| sound(&e.bytes().unwrap()).into_iter().collect::<HashSet<_>>();
    let before = names(&mut e);
    e.duplicate_shapes(0, &[(id, [10., 10., 50., 50.], 0.)], 1, (5., 5.), 0.).unwrap();
    let c = e.copy(0, &[(id, [10., 10., 50., 50.])]).unwrap();
    e.paste(0, &c).unwrap();
    assert_eq!(names(&mut e), before);
}
#[test]
fn an_undone_master_is_not_in_the_file() {
    let mut e = Editor::blank();
    e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    let before = sound(&e.bytes().unwrap());
    e.ensure_masters();
    e.copy_master(MASTER).unwrap();
    assert!(sound(&e.bytes().unwrap()).len() > before.len());
    // Back to before the masters were looked at.
    assert!(e.undo(false) && e.undo(false));
    assert_eq!(sound(&e.bytes().unwrap()).len(), before.len());
}
#[test]
fn slides_come_with_their_design() {
    let mut e = Editor::blank();
    let mut o = other();
    assert_eq!(e.import_slides(&mut o, &[2, 0], 1, true).unwrap(), [1, 2]);
    assert_eq!((e.num(), masters(&mut e, Class::Master).len(), masters(&mut e, Class::Theme).len()), (3, 2, 2));
    assert_eq!(e.notes(1), "a note");
    assert_eq!(e.layouts().len(), 20);
    let (p, v) = e.draw(1, &mut Fonts::default()).unwrap();
    assert!(v.len() >= 3 && !p.commands.is_empty());
    // The link follows the slide that came too.
    let id = v.iter().find(|f| f.bbox == [10., 10., 50., 50.]).unwrap().id;
    assert_eq!(e.click_action(1, id), Some(ClickAction::Slide(2)));
    let b = e.bytes().unwrap();
    sound(&b);
    let mut r = Editor::new(b).unwrap();
    assert_eq!((r.num(), masters(&mut r, Class::Master).len(), r.notes(1)), (3, 2, "a note".to_string()));
    // Once more: the design is there already.
    e.import_slides(&mut o, &[0], 3, true).unwrap();
    assert_eq!(masters(&mut e, Class::Master).len(), 2);
    // One step each; without them, the file has nothing of theirs.
    assert!(e.undo(false) && e.undo(false));
    assert_eq!((e.num(), masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 1, 10));
    let names = sound(&e.bytes().unwrap());
    assert_eq!(names.iter().filter(|n| n.to_lowercase().contains("slidemasters/slidemaster") && !n.contains("_rels")).count(), 1);
    assert!(e.undo(true));
    assert_eq!((e.num(), masters(&mut e, Class::Master).len()), (3, 2));
    e.draw(1, &mut Fonts::default()).unwrap();
    sound(&e.bytes().unwrap());
}
#[test]
fn slides_take_the_design_here() {
    let mut e = Editor::blank();
    let mut o = other();
    o.poner_tamano(480., 540.).unwrap();
    e.import_slides(&mut o, &[2], 0, false).unwrap();
    assert_eq!((e.num(), masters(&mut e, Class::Master).len()), (2, 1));
    assert_eq!(e.layout_of(0), Some(1));
    // Kept its shape, in the middle of the wider page; its link has nowhere to go.
    let (w, _) = e.sizes();
    let v = e.draw(0, &mut Fonts::default()).unwrap().1;
    assert!(v.iter().any(|f| (f.bbox[0] - ((w - 480.) / 2. + 10.)).abs() < 0.1 && (f.bbox[2] - 50.).abs() < 0.1), "{:?}", v.iter().map(|f| f.bbox).collect::<Vec<_>>());
    let b = e.bytes().unwrap();
    sound(&b);
    assert!(e.import_slides(&mut o, &[99], 0, false).is_err());
}
#[test]
fn slides_travel_as_bytes() {
    let mut o = other();
    let b = o.slides_bytes(&[2]).unwrap();
    let mut c = Editor::new(b).unwrap();
    assert_eq!((c.num(), masters(&mut c, Class::Master).len(), c.notes(0)), (1, 1, "a note".to_string()));
    // Back where they came from, the design is the same.
    o.import_slides(&mut c, &[0], 3, true).unwrap();
    assert_eq!((o.num(), masters(&mut o, Class::Master).len()), (4, 1));
}
/// One has the design of the empty presentation they travel in, and another does not.
#[test]
fn slides_of_two_designs_travel_together() {
    let mut e = Editor::blank();
    e.ensure_masters();
    let m = e.copy_master(MASTER).unwrap();
    e.set_background(m, Background::Color(0x112233)).unwrap();
    let k = e.layouts().len() - 9;
    e.new_slide(Some(0), k).unwrap();
    let mut c = Editor::new(e.slides_bytes(&[0, 1]).unwrap()).unwrap();
    assert_eq!((c.num(), masters(&mut c, Class::Master).len()), (2, 2));
}
#[test]
fn masters_are_added_named_and_deleted() {
    let mut e = Editor::blank();
    e.ensure_masters();
    let m = e.copy_master(MASTER).unwrap();
    assert_eq!((masters(&mut e, Class::Master).len(), masters(&mut e, Class::Layout).len()), (2, 20));
    e.rename_master(m, " Mine ").unwrap();
    assert_eq!(masters(&mut e, Class::Master)[1], "Mine");
    assert!(e.undo(false));
    assert_ne!(masters(&mut e, Class::Master)[1], "Mine");
    assert!(e.undo(true));
    // Changing the copy leaves the first one as it was.
    e.set_background(m, Background::Color(0x112233)).unwrap();
    assert!(!e.has_background(MASTER) || e.background_color(MASTER) != Some(0x112233));
    // A slide with a layout of the new master: it cannot be deleted.
    let k = e.layouts().len() - 9;
    let i = e.new_slide(Some(0), k).unwrap();
    assert!(e.delete_master(m).is_err());
    let b = e.bytes().unwrap();
    sound(&b);
    let mut r = Editor::new(b).unwrap();
    assert_eq!(masters(&mut r, Class::Master)[1], "Mine");
    e.delete_slide(i).unwrap();
    e.delete_master(m).unwrap();
    assert_eq!((masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 10));
    sound(&e.bytes().unwrap());
    assert!(e.delete_master(MASTER).is_err(), "one has to stay");
    // Layouts too.
    let l = e.copy_master(MASTER + 2).unwrap();
    e.rename_master(l, "Own layout").unwrap();
    assert!(e.layouts().contains(&"Own layout".to_string()));
    sound(&e.bytes().unwrap());
    e.delete_master(l).unwrap();
    assert_eq!(e.layouts().len(), 10);
    // And one from nothing.
    let n = e.new_master(false).unwrap();
    assert_eq!(e.masters()[n - MASTER].class, Class::Master);
    let mut r = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(masters(&mut r, Class::Master).len(), 2);
    while e.undo(false) {}
    assert_eq!((masters(&mut e, Class::Master).len(), e.is_modified()), (1, false));
}

#[test]
fn a_design_takes_the_place_of_the_one_there_is() {
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    for l in [1, 3, 5] {
        e.new_slide(Some(e.num() - 1), l).unwrap();
    }
    // A slide without its text: it does not come back.
    let (_, v) = e.draw(1, &mut f).unwrap();
    e.delete_shapes(1, &[v[1].id]).unwrap();
    let names: Vec<_> = (0..4).map(|i| e.layout_of(i).map(|k| e.layouts()[k].clone())).collect();
    let steps = e.done.len();
    let mut o = Editor::from_package(crate::designs::designed(2, "Calibri")).unwrap();
    e.apply_design(&mut o, None).unwrap();
    assert_eq!(e.done.len(), steps + 1);
    assert_eq!((masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 10));
    assert_eq!((0..4).map(|i| e.layout_of(i).map(|k| e.layouts()[k].clone())).collect::<Vec<_>>(), names);
    let theme = crate::designs::DESIGNS[2].colors;
    assert_eq!(e.colors_and_fonts(0).unwrap(), (theme, "Calibri".into(), "Calibri".into()));
    let (p, v) = e.draw(1, &mut f).unwrap();
    assert_eq!(v.len(), 1);
    assert!(p.commands.iter().any(|c| matches!(c, Command::Rect { color, .. } if *color == theme[4]) || matches!(c, Command::Figure(_))));
    let b = e.bytes().unwrap();
    sound(&b);
    let mut r = Editor::new(b.clone()).unwrap();
    assert_eq!((r.num(), masters(&mut r, Class::Master).len(), masters(&mut r, Class::Theme).len()), (4, 1, 1));
    // Only for one: two masters.
    let mut o = Editor::from_package(crate::designs::designed(7, "Calibri")).unwrap();
    e.apply_design(&mut o, Some(&[2])).unwrap();
    assert_eq!(masters(&mut e, Class::Master).len(), 2);
    assert_ne!(e.colors_and_fonts(0), e.colors_and_fonts(2));
    sound(&e.bytes().unwrap());
    assert!(e.undo(false) && e.undo(false));
    assert_eq!((masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 10));
    assert_ne!(e.colors_and_fonts(0).unwrap().0, theme);
    sound(&e.bytes().unwrap());
}
#[test]
fn the_text_of_a_table_is_read_on_a_dark_design() {
    let mut f = Fonts::default();
    let mut e = Editor::from_package(crate::designs::designed(1, "Calibri")).unwrap();
    let t = e.chart_theme(0, &mut f).unwrap();
    let c = crate::designs::DESIGNS[1].colors;
    // The text of the slide is light; "dark 1" is still the dark one.
    assert_eq!((t.by_name("tx1"), t.by_name("dk1"), t.by_name("lt1")), (Some(c[1]), Some(c[0]), Some(c[1])));
}
#[test]
fn colors_and_letters_by_hand() {
    let mut e = Editor::blank();
    let mut c = e.colors_and_fonts(0).unwrap().0;
    c[4] = 0x123456;
    e.set_colors_and_fonts("Mine", c, "Georgia", "Arial").unwrap();
    let mut r = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(r.colors_and_fonts(0).unwrap(), (c, "Georgia".into(), "Arial".into()));
    assert!(e.undo(false));
    assert_ne!(e.colors_and_fonts(0).unwrap().0, c);
}
#[test]
fn a_long_text_gets_smaller_in_a_new_presentation() {
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    let id = e.draw(1, &mut f).unwrap().1[1].id;
    let long = "A sentence long enough to take more than a whole line of the slide, twice over.\n".repeat(9);
    e.write(1, id, 0, BodyPos::default(), BodyPos::default(), &long, &[]).unwrap();
    assert!(e.refit(1, id, &mut f).unwrap());
    let t = e.draw_shape(1, id, &mut f).unwrap().1.text.unwrap();
    assert!(t.scale < 1. && t.height <= t.bbox[3] + 1., "{} {}", t.scale, t.height);
}
#[test]
fn a_new_chart_follows_the_colors() {
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    let theme = e.chart_theme(0, &mut f).unwrap();
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &theme);
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    let id = e.insert_chart(0, &g, book, &mut f).unwrap();
    let mut c = theme.colors;
    c[4] = 0x123456;
    e.set_colors_and_fonts("Mine", c, "Arial", "Arial").unwrap();
    assert_eq!(e.chart(0, id, &mut f).unwrap().0.series().next().unwrap().color, Some(0x123456));
}

/// A master with a button that goes to a slide, as templates have: the slide may not come to another
/// file, or may be deleted, and no link leads to where there is nothing.
#[test]
fn the_buttons_of_a_master_lead_somewhere() {
    let mut o = other();
    o.ensure_masters();
    let master = o.entries()[0].part.clone();
    let mut q = Package::from_bytes(o.bytes().unwrap()).unwrap();
    let slide = q.relationships("ppt/presentation.xml").into_values().find(|r| r.kind == "slide" && r.target.ends_with("slide1.xml")).unwrap().target;
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let xml = text(&mut q, &master);
    let button = "<p:sp><p:nvSpPr><p:cNvPr id=\"900\" name=\"Home\"><a:hlinkClick r:id=\"rIdHome\" action=\"ppaction://hlinksldjump\"/></p:cNvPr><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"500000\" cy=\"500000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:sp>";
    assert!(xml.contains("</p:spTree>"));
    q.set(&master, xml.replace("</p:spTree>", &format!("{button}</p:spTree>")).into_bytes());
    let rels = rels_path(&master);
    let r = text(&mut q, &rels).replace("</Relationships>", &format!("<Relationship Id=\"rIdHome\" Type=\"{REL}/slide\" Target=\"/{slide}\"/></Relationships>"));
    q.set(&rels, r.into_bytes());
    let file = q.write().unwrap();
    sound(&file);
    let buttons = |b: &[u8]| {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slidemasters/slidemaster")).map(String::from).collect();
        let v: Vec<String> = names.iter().map(|n| text(&mut q, n)).collect();
        (v.iter().filter(|x| x.contains("name=\"Home\"")).count(), v.iter().filter(|x| x.contains("hlinksldjump")).count())
    };
    // To another file: the button comes, and leads nowhere.
    let mut e = Editor::blank();
    let mut from = Editor::new(file.clone()).unwrap();
    e.import_slides(&mut from, &[1], 1, true).unwrap();
    for _ in 0..2 {
        let b = e.bytes().unwrap();
        sound(&b);
        testdir::package::check("slides with the button of their master", &b);
        assert_eq!(buttons(&b), (1, 0));
    }
    // Here: as long as its slide is there; back if the slide comes back.
    let mut e = Editor::new(file).unwrap();
    assert_eq!(buttons(&e.bytes().unwrap()), (1, 1));
    let k = e.state.slides.iter().position(|d| key(&d.part) == key(&slide)).unwrap();
    e.delete_slide(k).unwrap();
    let b = e.bytes().unwrap();
    sound(&b);
    testdir::package::check("a presentation without the slide of the button", &b);
    assert_eq!(buttons(&b), (1, 0));
    assert!(e.undo(false));
    assert_eq!(buttons(&e.bytes().unwrap()), (1, 1));
}

/// Files whose lists are inside of others: the relationships that nobody asked to remove stay,
/// and the new ones do not take an identifier that is already there.
#[test]
fn lists_inside_of_lists() {
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let wrap = |s: &str, name: &str| {
        let i = s.find(&format!("<{name}")).unwrap();
        let open = &s[i..=i + s[i..].find('>').unwrap()];
        format!("{}{open}{}</{name}>", &s[..i], &s[i..])
    };
    let file = Editor::blank().bytes().unwrap();
    let mut q = Package::from_bytes(file.clone()).unwrap();
    let x = wrap(&text(&mut q, "ppt/presentation.xml"), "p:presentation");
    q.set("ppt/presentation.xml", x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    testdir::package::check("a list of slides inside of another", &e.bytes().unwrap());

    let mut q = Package::from_bytes(file).unwrap();
    let n = "ppt/slides/_rels/slide1.xml.rels";
    let x = wrap(&text(&mut q, n), "Relationships");
    q.set(n, x.into_bytes());
    let mut o = Editor::new(q.write().unwrap()).unwrap();
    let mut e = Editor::blank();
    e.import_slides(&mut o, &[0], 1, true).unwrap();
    testdir::package::check("relationships inside of others", &e.bytes().unwrap());
}
/// A slide that names the same chart thousands of times: a copy of it has one, whatever way it is made.
#[test]
fn a_chart_named_many_times_is_copied_once() {
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::RING, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    e.insert_chart(0, &g, book, &mut f).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let (slide, rels) = ("ppt/slides/slide1.xml", "ppt/slides/_rels/slide1.xml.rels");
    let (x, r) = (text(&mut q, slide), text(&mut q, rels));
    // As many frames, each one with its relationship.
    let frame = &x[x.find("<p:graphicFrame").unwrap()..x.find("</p:graphicFrame>").unwrap() + 17];
    let id = frame.split("r:id=\"").nth(1).unwrap().split('"').next().unwrap();
    let rel = r.split("<Relationship ").find(|t| t.contains(&format!("Id=\"{id}\""))).unwrap().split("/>").next().unwrap();
    let number = frame.split("<p:cNvPr id=\"").nth(1).unwrap().split('"').next().unwrap();
    let (mut frames, mut more) = (String::new(), String::new());
    for k in 0..400 {
        frames += &frame.replace(&format!("r:id=\"{id}\""), &format!("r:id=\"k{k}\"")).replace(&format!("<p:cNvPr id=\"{number}\""), &format!("<p:cNvPr id=\"{}\"", 1000 + k));
        more += &format!("<Relationship {}/>", rel.replace(&format!("Id=\"{id}\""), &format!("Id=\"k{k}\"")));
    }
    q.set(slide, x.replace("</p:spTree>", &format!("{frames}</p:spTree>")).into_bytes());
    q.set(rels, r.replace("</Relationships>", &format!("{more}</Relationships>")).into_bytes());
    let b = q.write().unwrap();
    let charts = |e: &mut Editor| sound(&e.bytes().unwrap()).iter().filter(|n| n.starts_with("ppt/charts/chart") && n.ends_with(".xml")).count();
    let open = || Editor::new(b.clone()).unwrap();

    let mut e = open();
    e.duplicate(0).unwrap();
    assert_eq!(charts(&mut e), 2);
    e.undo(false);
    assert_eq!(charts(&mut e), 1);
    // Several slides at once count together.
    e.duplicate_slides(&[0]).unwrap();
    e.duplicate_slides(&[0, 1]).unwrap();
    assert_eq!((e.num(), charts(&mut e)), (4, 4));

    let mut e = open();
    let shapes: Vec<_> = e.draw(0, &mut f).unwrap().1.iter().map(|s| (s.id, s.bbox)).collect();
    assert!(shapes.len() > 400);
    let c = e.copy(0, &shapes).unwrap();
    e.paste(0, &c).unwrap();
    assert_eq!(charts(&mut e), 2);
    e.undo(false);
    assert_eq!(charts(&mut e), 1);

    let mut other = Editor::blank();
    other.import_slides(&mut open(), &[0], 1, true).unwrap();
    assert_eq!(charts(&mut other), 1);
}
/// Past what fits, nothing is copied and nothing is left behind.
#[test]
fn copies_that_do_not_fit() {
    let mut e = Editor::blank();
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::RING, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    e.insert_chart(0, &g, book, &mut Fonts::default()).unwrap();
    let names = |e: &mut Editor| sound(&e.bytes().unwrap()).into_iter().collect::<HashSet<_>>();
    let before = names(&mut e);
    for (parts, bytes, fits) in [(0, 0, true), (MAX_PARTS, 0, false), (0, MAX_BYTES, false)] {
        let mut c = Copied { parts, bytes, ..Default::default() };
        assert_eq!(e.duplicate_within(0, &mut c).is_ok(), fits);
        if fits {
            e.undo(false);
        }
        assert_eq!(e.num(), 1);
        assert_eq!(names(&mut e), before);
    }
}
/// "Here" is the design of the slide before, though another one has just come; and a title with
/// text is not taken for the heading of a section, that has the same places.
#[test]
fn the_design_here_is_that_of_the_slide_before() {
    let mut e = Editor::blank();
    e.import_slides(&mut other(), &[2], 1, true).unwrap();
    e.import_slides(&mut other(), &[2], 1, false).unwrap();
    let v: Vec<usize> = (0..3).map(|i| e.layout_of(i).unwrap()).collect();
    let master = |i: usize| e.layouts[v[i]].master.clone();
    assert_eq!(master(1), master(0));
    assert_ne!(master(2), master(0));
    let mut l = e.layouts[1].clone();
    assert_eq!((l.kind.as_str(), e.layouts[2].kind.as_str()), ("obj", "secHead"));
    l.name = "Inhalt".into();
    l.bookmarks[1].0 = "body".into();
    for kind in ["obj", "tx", "", "cust"] {
        l.kind = kind.into();
        assert_eq!(e.similar_layout(Some(&l), &|_| true), Some(1), "{kind}");
    }
    l.kind = "secHead".into();
    assert_eq!(e.similar_layout(Some(&l), &|_| true), Some(2));
}
/// The columns of a table change with it on a page of another size.
#[test]
fn a_table_fits_the_page_it_goes_to() {
    let mut o = Editor::blank();
    let (w, h) = o.sizes();
    o.poner_tamano(w / 2., h / 2.).unwrap();
    let id = o.insert_table(0, 2, 3).unwrap();
    let widths = |e: &mut Editor, i: usize| -> Vec<f32> { e.draw(i, &mut Fonts::default()).unwrap().1.iter().flat_map(|f| f.cells.iter().map(|c| c.bbox[2])).collect() };
    let before = widths(&mut o, 0);
    assert!(before.len() == 6 && id > 0);
    let mut e = Editor::blank();
    e.import_slides(&mut o, &[0], 1, false).unwrap();
    let after = widths(&mut e, 1);
    assert!(before.iter().zip(&after).all(|(a, b)| (a * 2. - b).abs() < 0.5), "{before:?} {after:?}");
}

/// The part `name` of a file, and its relationships.
fn part_and_rels(b: &[u8], name: &str) -> (String, String) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    [name.to_string(), rels_path(name)].map(|n| String::from_utf8(q.part(&n).unwrap()).unwrap()).into()
}
/// Two slides; the first one has, in its notes, a picture, a drawn box, a link of a word and one to the other slide.
fn with_drawn_notes(text: &str) -> Editor {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.set_notes(0, "word").unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let n = "ppt/notesSlides/notesSlide1.xml";
    let more = concat!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"20\" name=\"Photo\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId7\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"21\" name=\"Drawn box\"><a:hlinkClick r:id=\"rId9\" action=\"ppaction://hlinksldjump\"/></p:cNvPr><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:sp></p:spTree>"
    );
    let x = String::from_utf8(q.part(n).unwrap()).unwrap().replace("</p:spTree>", more);
    let (a, b) = x.split_at(x.find("word").unwrap());
    let run = a.rfind("<a:t>").unwrap();
    // Its letters are a link.
    let head = a[..run].rsplit_once("<a:r>").unwrap().0;
    let x = format!("{head}<a:r><a:rPr lang=\"en-US\"><a:hlinkClick r:id=\"rId8\"/></a:rPr><a:t>{}", b.replacen("word", text, 1));
    q.set(n, x.into_bytes());
    let r = String::from_utf8(q.part(&rels_path(n)).unwrap()).unwrap();
    let rel = |id: &str, kind: &str, to: &str| format!("<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{to}\"/>");
    let more = rel("rId7", "image", "../media/photo.png") + &rel("rId8", "hyperlink", "https://example.org/x\" TargetMode=\"External") + &rel("rId9", "slide", "../slides/slide2.xml") + "</Relationships>";
    q.set(&rels_path(n), r.replace("</Relationships>", &more).into_bytes());
    q.set("ppt/media/photo.png", PNG.to_vec());
    let t = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    if !t.contains("Extension=\"png\"") {
        q.set("[Content_Types].xml", t.replacen("<Default ", "<Default Extension=\"png\" ContentType=\"image/png\"/><Default ", 1).into_bytes());
    }
    Editor::new(q.write_linked().unwrap()).unwrap()
}
/// That the notes with the name `n` have all that was drawn in them.
fn drawn_notes(b: &[u8], n: &str, other: &str) {
    sound(b);
    let (x, r) = part_and_rels(b, n);
    assert!(x.contains("Drawn box") && x.contains("Photo") && x.contains("hlinksldjump"), "{x}");
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let rels = q.relationships(n);
    let named = |after: &str| {
        let s = &x[x.find(after).unwrap() + after.len()..];
        rels.get(s.split('"').next().unwrap()).unwrap_or_else(|| panic!("{r}")).clone()
    };
    assert_eq!(q.part(&named("<a:blip r:embed=\"").target).unwrap(), PNG);
    assert_eq!(named("<a:rPr lang=\"en-US\"><a:hlinkClick r:id=\"").target, "https://example.org/x");
    assert_eq!(named("name=\"Drawn box\"><a:hlinkClick r:id=\"").target, other);
    assert_eq!(rels.values().filter(|r| r.kind == "notesMaster").count(), 1);
}
#[test]
fn a_copy_of_a_slide_has_what_was_drawn_in_its_notes() {
    // Also when there is nothing written in them.
    for text in ["word", " "] {
        let mut e = with_drawn_notes(text);
        e.duplicate(0).unwrap();
        // A copy of the copy, before saving.
        e.duplicate(1).unwrap();
        let b = e.bytes().unwrap();
        for n in 2..4 {
            drawn_notes(&b, &format!("ppt/notesSlides/notesSlide{n}.xml"), "ppt/slides/slide2.xml");
        }
        assert!(b == e.bytes().unwrap());
    }
    let mut e = with_drawn_notes("word");
    e.duplicate(0).unwrap();
    assert_eq!(e.strip(super::strip::Strip { notes: true, ..Default::default() }).unwrap(), [0, 0, 2]);
    assert!(!sound(&e.bytes().unwrap()).iter().any(|n| n.contains("notesSlide") || n.contains("photo")));
}
#[test]
fn a_slide_brought_has_what_was_drawn_in_its_notes() {
    let mut o = with_drawn_notes("word");
    let mut e = Editor::blank();
    e.import_slides(&mut o, &[0, 1], 1, true).unwrap();
    drawn_notes(&e.bytes().unwrap(), "ppt/notesSlides/notesSlide1.xml", "ppt/slides/slide3.xml");
    assert!(!e.take_links_left());
    let mut e = Editor::blank();
    let b = o.copy_slides(&[0, 1]).unwrap();
    e.paste_slides(&b, 1, true).unwrap();
    drawn_notes(&e.bytes().unwrap(), "ppt/notesSlides/notesSlide1.xml", "ppt/slides/slide3.xml");
}
#[test]
fn a_link_to_a_custom_show_does_not_start_another() {
    let shows = |e: &mut Editor, name: &str| {
        let s = ShowSettings { custom: vec![CustomShow { name: name.into(), slides: vec![0] }], ..Default::default() };
        e.set_show_settings(&s).unwrap();
    };
    let mut o = Editor::blank();
    o.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    shows(&mut o, "Short");
    let mut q = Package::from_bytes(o.bytes().unwrap()).unwrap();
    let p = "ppt/slides/slide1.xml";
    let x = String::from_utf8(q.part(p).unwrap()).unwrap();
    let at = x.rfind("<p:cNvPr ").unwrap();
    let end = at + x[at..].find("/>").unwrap();
    q.set(p, format!("{}><a:hlinkClick r:id=\"\" action=\"ppaction://customshow?id=0&amp;return=true\"/></p:cNvPr>{}", &x[..end], &x[end + 2..]).into_bytes());
    let mut o = Editor::new(q.write_linked().unwrap()).unwrap();
    let links = |e: &mut Editor| {
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        (1..=e.num()).filter(|k| String::from_utf8(q.part(&format!("ppt/slides/slide{k}.xml")).unwrap()).unwrap().contains("customshow?id=0")).count()
    };
    assert_eq!(links(&mut o), 1);
    // Another one with that number is another show; the same one is a version of the presentation.
    for (name, left) in [("Other", true), ("Short", false)] {
        let mut e = Editor::blank();
        shows(&mut e, name);
        e.import_slides(&mut o, &[0], 1, true).unwrap();
        assert_eq!((e.take_links_left(), links(&mut e)), (left, usize::from(!left)), "{name}");
    }
    // From another window, slides and shapes; and in the same one.
    let b = o.copy_slides(&[0]).unwrap();
    let mut e = Editor::blank();
    shows(&mut e, "Other");
    e.paste_slides(&b, 1, true).unwrap();
    assert_eq!((e.take_links_left(), links(&mut e)), (true, 0));
    let s = o.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
    let c = o.copy(0, &[(s, [100., 100., 200., 100.])]).unwrap();
    let shapes = o.clip_bytes(0, &c).unwrap();
    e.paste_bytes(0, &shapes).unwrap();
    assert_eq!((e.take_links_left(), links(&mut e)), (true, 0));
    o.paste_slides(&b, 1, true).unwrap();
    assert_eq!((o.take_links_left(), links(&mut o)), (false, 2));
}
#[test]
fn links_to_slides_that_do_not_come_are_told() {
    let mut o = other();
    // Both slides: the link still leads to the other one.
    let mut e = Editor::blank();
    e.import_slides(&mut o, &[0, 2], 1, true).unwrap();
    assert!(!e.take_links_left());
    e.import_slides(&mut o, &[2], 1, true).unwrap();
    assert_eq!([e.take_links_left(), e.take_links_left()], [true, false]);
    // The same from another window, where only what was copied is known.
    for (picked, left) in [(&[0, 2][..], false), (&[2], true)] {
        let b = o.copy_slides(picked).unwrap();
        let mut e = Editor::blank();
        e.paste_slides(&b, 1, true).unwrap();
        assert_eq!(e.take_links_left(), left, "{picked:?}");
        sound(&e.bytes().unwrap());
    }
    // Those of a file are not left leading nowhere.
    sound(&o.slides_bytes(&[2]).unwrap());
    // Where it was copied from, nothing is lost.
    let b = o.copy_slides(&[2]).unwrap();
    o.paste_slides(&b, 3, true).unwrap();
    assert!(!o.take_links_left());
}
#[test]
fn the_button_of_a_master_leads_to_the_slide_that_came() {
    let mut o = Editor::blank();
    o.new_slide(Some(0), 1).unwrap();
    o.ensure_masters();
    let s = o.insert_shape(MASTER, 0, [10., 10., 50., 50.]).unwrap();
    o.set_click_action(MASTER, &[s], Some(&ClickAction::Slide(1))).unwrap();
    let mut o = Editor::new(o.bytes().unwrap()).unwrap();
    let mut e = Editor::blank();
    e.import_slides(&mut o, &[0, 1], 1, true).unwrap();
    assert!(!e.take_links_left());
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let all: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slidemasters/slidemaster")).map(String::from).collect();
    let to: Vec<String> = all.iter().flat_map(|n| q.relationships(n).into_values()).filter(|r| r.kind == "slide").map(|r| r.target).collect();
    assert_eq!(to, ["ppt/slides/slide3.xml"]);
}
#[test]
fn what_was_drawn_in_a_master_is_told_when_another_takes_its_place() {
    let designed = |k| Editor::from_package(crate::designs::designed(k, "Calibri")).unwrap();
    // The pieces of a design go with it.
    let mut e = designed(2);
    e.apply_design(&mut designed(3), None).unwrap();
    assert!(!e.take_drawings_left());
    type Draw = fn(&mut Editor, usize);
    let all: [Draw; 3] = [
        |e, i| { e.insert_image(i, PNG.to_vec(), "png", 40, 30).unwrap(); },
        |e, i| { e.insert_shape(i, 0, [10., 10., 50., 50.]).unwrap(); },
        |e, i| { e.insert_text_box(i, [10., 10., 50., 50.]).unwrap(); },
    ];
    for (k, draw) in all.iter().enumerate() {
        for i in [MASTER, MASTER + 1] {
            let mut e = Editor::blank();
            e.ensure_masters();
            draw(&mut e, i);
            let mut e = Editor::new(e.bytes().unwrap()).unwrap();
            // Only for some slides, the master stays.
            e.new_slide(Some(0), 1).unwrap();
            e.apply_design(&mut designed(2), Some(&[1])).unwrap();
            assert!(!e.take_drawings_left());
            e.apply_design(&mut designed(3), None).unwrap();
            assert_eq!([e.take_drawings_left(), e.take_drawings_left()], [true, false], "{k} {i}");
        }
    }
    // The same logo in the new one.
    let logo = || {
        let mut e = Editor::blank();
        e.ensure_masters();
        e.insert_image(MASTER, PNG.to_vec(), "png", 40, 30).unwrap();
        e
    };
    let mut e = logo();
    e.apply_design(&mut logo(), None).unwrap();
    assert!(!e.take_drawings_left());
}
