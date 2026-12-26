use super::*;
use document::equations::syntax;
use render::Command;

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
fn run(s: &str) -> String {
    format!("<m:r><a:rPr lang=\"en-US\" i=\"1\"><a:latin typeface=\"Cambria Math\"/></a:rPr><m:t>{s}</m:t></m:r>")
}
/// As PowerPoint writes it.
fn shape(id: u32, x: u32, paragraphs: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Box {id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>", x * 12_700)
}
fn inline(m: &str) -> String {
    format!("<a:p><a:r><a:rPr lang=\"en-US\" sz=\"2400\"/><a:t>Area </a:t></a:r><a14:m><m:oMath xmlns:m=\"{M}\">{m}</m:oMath></a14:m><a:r><a:rPr lang=\"en-US\" sz=\"2400\"/><a:t> of it</a:t></a:r></a:p>")
}
fn display(m: &str, jc: &str) -> String {
    format!("<a:p><a14:m><m:oMathPara xmlns:m=\"{M}\">{jc}<m:oMath>{m}</m:oMath></m:oMathPara></a14:m><a:endParaRPr lang=\"en-US\"/></a:p>")
}
fn pair(id: u32, s: &str) -> String {
    format!("<mc:AlternateContent xmlns:mc=\"{}\"><mc:Choice xmlns:a14=\"{SPACE_A14}\" Requires=\"a14\">{s}</mc:Choice><mc:Fallback xmlns=\"\"><p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Box {id}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>OLD</a:t></a:r></a:p></p:txBody></p:sp></mc:Fallback></mc:AlternateContent>", ooxml::math_run::SPACE_MC)
}
fn with(shapes: &str) -> Editor {
    let mut q = template::fresh();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    q.set("ppt/slides/slide1.xml", x.replacen("</p:spTree>", &format!("{shapes}</p:spTree>"), 1).into_bytes());
    Editor::from_package(q).unwrap()
}
fn slide(b: &[u8]) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap()
}
/// Number and text of the shapes that have some, in order.
fn texts(e: &mut Editor) -> Vec<(u32, crate::TextView)> {
    let v = e.draw(0, &mut Fonts::default()).unwrap().1;
    v.into_iter().filter_map(|f| Some((f.id, f.text.filter(|t| t.checkpoints.iter().any(|c| c.end > c.begin))?))).collect()
}
fn at(p: usize, i: usize) -> BodyPos {
    BodyPos { p, i }
}

#[test]
fn it_is_read_and_drawn_in_its_line_with_its_size_and_colour() {
    let red = run("A").replace("lang=\"en-US\" i=\"1\">", "lang=\"en-US\" sz=\"4000\" i=\"1\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>");
    let mut e = with(&pair(9, &shape(9, 100, &inline(&red))));
    let (id, t) = texts(&mut e).remove(0);
    let marks: Vec<(&str, f32)> = t.checkpoints.iter().map(|c| (c.log.as_str(), c.size)).collect();
    assert_eq!(marks.iter().find(|m| m.0 == "\u{1}"), Some(&("\u{1}", 40.)), "{marks:?}");
    assert_eq!(marks.iter().map(|m| m.0).collect::<String>(), "Area \u{1} of it");
    let page = e.page(0, &mut Fonts::default()).unwrap();
    assert!(page.commands.iter().any(|c| matches!(c, Command::Text { color: 0xFF0000, size, .. } if *size == 40.) || matches!(c, Command::Figure(f) if matches!(f.fill, Some(render::Paint::Solid(0xFF0000, _))))), "no red letters");
    // What is searched and read aloud says it.
    let said: String = page.texts.iter().map(|t| t.shape.text.to_string()).collect();
    assert!(said.contains('A') && !said.contains('\u{1}') && !said.contains("OLD"), "{said}");
    assert_eq!(e.text_between(0, t.body, at(0, 0), at(0, 99)), "Area A of it");
    assert_eq!(syntax::write(&e.equation_at(0, t.body, at(0, 5)).unwrap().root), "A");
    assert!(e.equation_at(0, t.body, at(0, 4)).is_none() && e.equation_at(0, t.body, at(1, 0)).is_none());
    assert_eq!(e.shape_label(0, id).unwrap().1.trim(), "Area A of it");
}
#[test]
fn alone_it_is_where_it_says() {
    let place = |jc: &str| {
        let mut e = with(&pair(9, &shape(9, 0, &display(&run("x"), jc))));
        texts(&mut e)[0].1.checkpoints[0].x
    };
    let jc = |v: &str| format!("<m:oMathParaPr><m:jc m:val=\"{v}\"/></m:oMathParaPr>");
    let (l, c, r) = (place(&jc("left")), place(&jc("centerGroup")), place(&jc("right")));
    assert!(l < 20. && (90. ..110.).contains(&c) && r > 170., "{l} {c} {r}");
    assert_eq!(c, place(""));
}
#[test]
fn what_is_not_touched_is_written_as_it_came() {
    let one = pair(9, &shape(9, 0, &inline(&run("a"))));
    let two = pair(10, &shape(10, 300, &display(&run("b"), "")));
    let bare = shape(11, 500, &inline(&run("c"))).replace("<a14:m>", &format!("<a14:m xmlns:a14=\"{SPACE_A14}\">"));
    let group = format!("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"20\" name=\"G\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}</p:grpSp>", pair(12, &shape(12, 0, &inline(&run("d")))));
    let mut e = with(&format!("{one}{two}{bare}{group}"));
    let all = slide(&e.bytes().unwrap());
    // One changes; the others stay byte by byte.
    let v = texts(&mut e);
    e.write(0, v[0].0, v[0].1.body, at(0, 0), at(0, 0), "The ", &[]).unwrap();
    let b = e.bytes().unwrap();
    let s = slide(&b);
    for x in [&two, &bare, &group] {
        assert!(all.contains(x.as_str()) && s.contains(x.as_str()), "{x}\n{s}");
    }
    assert!(!s.contains(&one) && s.matches("Requires=\"a14\"").count() == 3);
    let new = &s[s.find("The Area").unwrap()..];
    let instead = &new[new.find("<mc:Fallback>").unwrap()..new.find("</mc:Fallback>").unwrap()];
    assert!(instead.contains("r:embed=") && instead.contains("descr=\"The Area a of it\"") && !instead.contains("OLD"), "{instead}");
    let q = Package::from_bytes(b).unwrap();
    assert_eq!(q.names().filter(|n| n.starts_with("ppt/media/")).count(), 1);
    // As it was, it is written as it came again.
    e.undo(false);
    assert_eq!(slide(&e.bytes().unwrap()), all);
}
#[test]
fn put_changed_and_undone() {
    let mut e = Editor::blank();
    let mut fonts = Fonts::default();
    let id = e.insert_text_box(0, [100., 100., 400., 60.]).unwrap();
    let (body, end) = e.write(0, id, 0, at(0, 0), at(0, 0), "Sea ", &[]).unwrap();
    let steps = e.undo_steps();
    let f = syntax::read("{a} over {b} + sqrt{x}");
    let (_, end) = e.insert_equation(0, id, body, end, end, &f, &[TextFormat::Size(30.), TextFormat::Color(Some(0x0000FF))]).unwrap();
    assert_eq!((end, e.undo_steps()), (at(0, 5), steps + 1));
    e.write(0, id, body, end, end, " fin", &[]).unwrap();
    let read = |e: &mut Editor| e.equation_at(0, body, at(0, 4)).map(|q| syntax::write(&q.root));
    assert_eq!(read(&mut e).as_deref(), Some("a over b + sqrt{x}"));
    e.change_equation(0, id, body, at(0, 4), &syntax::read("{a} over {b} + sqrt{y}")).unwrap();
    assert_eq!(read(&mut e).as_deref(), Some("a over b + sqrt{y}"));
    // Its letters are as those before.
    let c = texts(&mut e)[0].1.checkpoints.iter().find(|c| c.log == "\u{1}").map(|c| (c.size, c.letter.color));
    assert_eq!(c, Some((30., 0x0000FF)));
    // Saved and opened, it is the same.
    let mut o = Editor::new(e.bytes().unwrap()).unwrap();
    let (_, t) = texts(&mut o).remove(0);
    assert_eq!(o.lines_of(0, t.body).unwrap(), ["Sea \u{1} fin"]);
    assert_eq!(o.equation_at(0, t.body, at(0, 4)).map(|q| syntax::write(&q.root)).as_deref(), Some("a over b + sqrt{y}"));
    assert!(e.undo(false) && read(&mut e).as_deref() == Some("a over b + sqrt{x}"));
    // The same again changes nothing.
    let n = e.undo_steps();
    e.change_equation(0, id, body, at(0, 4), &f).unwrap();
    assert_eq!(e.undo_steps(), n);
    // With nothing in it, it goes.
    e.change_equation(0, id, body, at(0, 4), &vec![]).unwrap();
    assert_eq!(e.lines_of(0, body).unwrap(), ["Sea  fin"]);
    // A box for one: as wide as it is, in the middle.
    let (id, body, _) = e.insert_equation_box(0, &f, &mut fonts).unwrap();
    let v = e.draw(0, &mut fonts).unwrap().1.into_iter().find(|v| v.id == id).unwrap();
    let k = &v.text.as_ref().unwrap().checkpoints[0];
    assert!((v.bbox[0] + v.bbox[2] / 2. - 480.).abs() < 1. && v.bbox[2] < 120., "{:?}", v.bbox);
    assert!(k.x >= v.bbox[0] && k.x + k.shape.width * k.size <= v.bbox[0] + v.bbox[2] + 0.5, "{} {:?}", k.x, v.bbox);
    assert!(e.equation_at(0, body, at(0, 0)).unwrap().block);
    assert!(e.undo(false) && e.draw(0, &mut fonts).unwrap().1.iter().all(|v| v.id != id));
}
#[test]
fn what_it_says_is_found_and_not_replaced() {
    let m = format!("<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>", run("alpha"), run("beta"));
    let mut e = with(&pair(9, &shape(9, 0, &inline(&m))));
    let v = e.find("beta", false);
    assert_eq!(v.iter().map(|m| (m.from.i, m.until.i, m.kept())).collect::<Vec<_>>(), [(5, 6, true)]);
    assert!(e.replace(&v, "x").is_err());
    let v = e.find("of", false);
    assert_eq!(v.iter().map(|m| (m.from.i, m.until.i, m.kept())).collect::<Vec<_>>(), [(7, 9, false)]);
    e.replace(&v, "in").unwrap();
    let body = v[0].body;
    assert_eq!(e.lines_of(0, body).unwrap(), ["Area \u{1} in it"]);
    // Through what goes from the letters to it, all of it.
    let v = e.find("ea al", false);
    assert!(v.iter().all(|m| (m.from.i, m.until.i, m.kept()) == (2, 6, true)), "{v:?}");
}
#[test]
fn the_outline_keeps_them() {
    let title = shape(9, 0, &inline(&run("a"))).replacen("<p:nvPr/>", "<p:nvPr><p:ph type=\"title\"/></p:nvPr>", 1);
    let mut q = template::fresh();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let tree = x.find("</p:grpSpPr>").or_else(|| x.find("<p:grpSpPr/>")).unwrap();
    let head = if x[tree..].starts_with("</p:grpSpPr>") { tree + 12 } else { tree + 12 };
    q.set("ppt/slides/slide1.xml", format!("{}{}{}", &x[..head], pair(9, &title), &x[x.find("</p:spTree>").unwrap()..]).into_bytes());
    let mut e = Editor::from_package(q).unwrap();
    let mut o = e.outline(0);
    assert_eq!((o.title.as_deref(), e.title(0).as_str()), (Some("Area a of it"), "Area a of it"));
    let body = {
        let v = e.xml(0).unwrap();
        tree_of(&v.0.root).unwrap().elems().find_map(|f| f.child("txBody")).unwrap().id
    };
    for (said, line) in [("The Area a of it", "The Area \u{1} of it"), ("The Area a of them", "The Area \u{1} of them"), ("The Area b of them", "The Area b of them")] {
        o.title = Some(said.into());
        e.set_outline(0, &o, false).unwrap();
        assert_eq!(e.lines_of(0, body).unwrap(), [line]);
        assert_eq!(e.outline(0).title.as_deref(), Some(said));
    }
}
#[test]
fn copied_with_the_shape_and_the_slide() {
    let mut e = with(&pair(9, &shape(9, 100, &inline(&run("a")))));
    let (id, t) = texts(&mut e).remove(0);
    let c = e.copy(0, &[(id, [100., 100., 200., 100.])]).unwrap();
    assert_eq!(c.text, "Area a of it");
    e.paste(0, &c).unwrap();
    e.duplicate(0).unwrap();
    let k = e.copy_text(0, t.body, at(0, 2), at(0, 7)).unwrap();
    assert_eq!(k.text, "ea a ");
    let end = e.text_end(0, t.body);
    e.paste_text(0, id, t.body, end, end, &k, false).unwrap();
    assert_eq!(e.lines_of(0, t.body).unwrap(), ["Area \u{1} of itea \u{1} "]);
    let b = e.bytes().unwrap();
    let mut o = Editor::new(b).unwrap();
    assert_eq!(texts(&mut o).iter().map(|t| t.1.checkpoints.iter().filter(|c| c.log == "\u{1}").count()).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(o.draw(1, &mut Fonts::default()).unwrap().1.iter().filter_map(|v| v.text.as_ref()).flat_map(|t| &t.checkpoints).filter(|c| c.log == "\u{1}").count(), 2);
}
#[test]
fn a_hundred_and_hostile_ones() {
    let seconds = |n: usize| {
        let mut e = with(&(0..n).map(|k| pair(100 + k as u32, &shape(100 + k as u32, k as u32 % 500, &inline(&format!("<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>", run("a"), run("b")))))).collect::<String>());
        let mut f = Fonts::default();
        e.draw(0, &mut f).unwrap();
        let t = testdir::CpuTimer::start();
        for _ in 0..3 {
            e.draw(0, &mut f).unwrap();
        }
        e.touch(0).unwrap();
        e.made().unwrap();
        t.elapsed().as_secs_f64()
    };
    let (few, many) = (seconds(20), seconds(200));
    assert!(many < few * 25. + 0.1, "{few} {many}");
    // Very deep, with no content, or not closed as it should be: something is drawn and saved.
    let deep = format!("{}{}{}", "<m:rad><m:e>".repeat(3000), run("x"), "</m:e></m:rad>".repeat(3000));
    for m in [deep.as_str(), "", "<m:f/>", "<m:m><m:mr/></m:m>", "<m:nary/>"] {
        for p in [inline(m), display(m, "")] {
            let mut e = with(&pair(9, &shape(9, 0, &p)));
            let _ = e.draw(0, &mut Fonts::default());
            if e.xml(0).is_ok() {
                e.touch(0).unwrap();
                e.bytes().unwrap();
            }
        }
    }
}
/// One that says nothing is not taken along with what is next to it.
#[test]
fn an_empty_one_is_not_lost_with_the_words_beside_it() {
    let mut e = with(&pair(9, &shape(9, 0, &inline("<m:unknown/>"))));
    let v = e.find("Area ", false);
    assert_eq!(v.iter().map(|m| (m.from.i, m.until.i, m.kept())).collect::<Vec<_>>(), [(0, 5, false)]);
    e.replace(&v, "Size ").unwrap();
    let v = e.find(" of", false);
    e.replace(&v, " in").unwrap();
    assert_eq!(e.lines_of(0, v[0].body).unwrap(), ["Size \u{1} in it"]);
    // Through it, it is of it.
    assert!(e.find("Size  in", false).is_empty());
    // In the outline.
    let mut a = Tree::read(format!("<a:p xmlns:a=\"{A}\" xmlns:a14=\"{SPACE_A14}\"><a:r><a:t>ab</a:t></a:r><a14:m><m:oMath xmlns:m=\"{M}\"/></a14:m><a:r><a:t>cd</a:t></a:r></a:p>").as_bytes()).unwrap();
    let p = a.root.clone();
    for (s, left) in [("a□cd", "a\u{1}cd"), ("ab x□cd", "ab x\u{1}cd"), ("ab□xd", "ab\u{1}xd"), ("□", "\u{1}"), ("x□y", "x\u{1}y"), ("abcd", "abcd")] {
        assert_eq!(text_edit::logical(&outline::changed(&mut a, "a", &p, 0, s)), left, "{s}");
    }
}
/// What was seen of one that is changed or deleted does not stay in the file.
#[test]
fn the_old_picture_goes() {
    let mut e = with("");
    let new = |s: &str| crate::equation::read_syntax(s);
    let (id, body, _) = e.insert_equation_box(0, &new("a over b"), &mut Fonts::default()).unwrap();
    let pictures = |b: &[u8]| -> Vec<Vec<u8>> {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        assert_eq!(String::from_utf8(q.part("ppt/slides/_rels/slide1.xml.rels").unwrap()).unwrap().matches("/image\"").count(), q.names().filter(|n| n.contains("media/")).count());
        let v: Vec<String> = q.names().filter(|n| n.contains("media/")).map(String::from).collect();
        v.iter().map(|n| q.part(n).unwrap()).collect()
    };
    let first = e.bytes().unwrap();
    let old = pictures(&first);
    assert_eq!(old.len(), 1);
    for again in [false, true] {
        let mut e = if again { Editor::new(first.clone()).unwrap() } else { std::mem::replace(&mut e, Editor::blank()) };
        let (id, body) = if again { let (id, t) = texts(&mut e).remove(0); (id, t.body) } else { (id, body) };
        e.change_equation(0, id, body, at(0, 0), &new("c over d")).unwrap();
        let now = pictures(&e.bytes().unwrap());
        assert!(now.len() == 1 && now != old, "{again}");
        e.delete_shapes(0, &[id]).unwrap();
        assert!(pictures(&e.bytes().unwrap()).is_empty(), "{again}");
    }
}
/// With another prefix, what is written in it is not changed.
#[test]
fn another_prefix() {
    let m = format!("<a:p><a14:m><q:oMath xmlns:q=\"{M}\">{}</q:oMath></a14:m></a:p>", run("a").replace("m:", "q:"));
    let mut e = with(&pair(9, &shape(9, 0, &m)));
    let (id, t) = texts(&mut e).remove(0);
    let row = crate::equation::read_syntax("a + \"see m:t and <m: \" over b");
    e.change_equation(0, id, t.body, at(0, 0), &row).unwrap();
    let b = e.bytes().unwrap();
    assert!(slide(&b).contains("see m:t and &lt;m: "), "{}", slide(&b));
    let mut o = Editor::new(b).unwrap();
    let t = texts(&mut o).remove(0).1;
    let q = o.equation_at(0, t.body, at(0, 0)).unwrap();
    assert_eq!(syntax::write(&q.root), syntax::write(&row));
}
