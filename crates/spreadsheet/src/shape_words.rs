//! The words of the shapes of a sheet, to look for them and to change some without opening their text.
use crate::edit::{Editor, R};
use crate::objects::anchor;
use crate::shape_write::{is_drawn, places, size_of, BAD};
use crate::shapes::Shape;
use crate::{Content, Sheet, Workbook};
use ooxml::light_sort::LightSort;
use ooxml::text_edit::{self as text, BodyPos, TextFormat};
use ooxml::tree::{Elem, Tree};
use std::collections::BTreeMap;

/// A piece of the text of a shape: the place of the shape among the objects of its sheet and, in a
/// group, in it; and from where to where.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct InShape {
    pub sheet: usize,
    pub object: usize,
    pub member: usize,
    pub a: BodyPos,
    pub b: BodyPos,
}
impl InShape {
    /// The same shape.
    pub fn shape(&self) -> (usize, usize, usize) {
        (self.sheet, self.object, self.member)
    }
}

/// The shapes with text that can be changed, with the place of each one, from a given one on.
pub fn with_words(h: &Sheet, from: usize) -> impl Iterator<Item = (usize, usize, &Shape)> {
    readable(h, from).filter(|x| !h.objects[x.0].art)
}
/// Those, and the ones of a SmartArt, whose text is not edited but can be written over.
pub fn readable(h: &Sheet, from: usize) -> impl Iterator<Item = (usize, usize, &Shape)> {
    let some = |s: &&Shape| !s.text.is_empty() && !s.line;
    h.objects.iter().enumerate().skip(from).flat_map(move |(k, o)| {
        let (one, group) = match &o.content {
            Content::Shape(s) => (Some(&**s), &[][..]),
            Content::Group(v) => (None, &v[..]),
            _ => (None, &[][..]),
        };
        let inside = group.iter().enumerate().filter_map(|(m, x)| if let Content::Shape(s) = &x.1 { Some((m, &**s)) } else { None });
        one.map(|s| (0, s)).into_iter().chain(inside).filter(move |x| some(&x.1)).map(move |(m, s)| (k, m, s))
    })
}

impl Workbook {
    /// Where the shapes of a sheet say something, at most `most` times; only in some of its objects, if
    /// they are given, in order.
    pub fn find_in_shapes(&self, i: usize, p: &search::Pattern, only: Option<&[usize]>, most: usize) -> Vec<InShape> {
        let mut v = vec![];
        let Some(h) = self.sheets.get(i).filter(|_| !p.no_text()) else { return v };
        for (object, member, s) in readable(h, 0).filter(|x| only.is_none_or(|v| v.binary_search(&x.0).is_ok())) {
            let Some(w) = s.text_written() else { continue };
            for (k, said) in text::said(&w.body).enumerate() {
                let at = |i| BodyPos { p: k, i };
                // An equation is not written over.
                v.extend(p.find_matches_up_to(&said.text, most - v.len()).into_iter().filter(|x| !said.text[x.0..x.1].contains(ooxml::math_run::MARK)).map(|(a, b)| InShape { sheet: i, object, member, a: at(a), b: at(b) }));
                if v.len() >= most {
                    return v;
                }
            }
        }
        v
    }
}
impl Editor {
    /// What names the parts of a SmartArt, those it names, and its size in points.
    fn art_parts(&mut self, l: &Workbook, i: usize, k: usize) -> Option<(ooxml::xml::Node, ooxml::Relationships, (f32, f32))> {
        let d = self.drawing(i)?;
        let h = l.sheets.get(i)?;
        let o = h.objects.get(k).filter(|o| o.art)?;
        self.package.refresh();
        let ids = self.package.xml(&d).ok()?.children.get(o.n)?.find("relIds")?.clone();
        let [_, _, w, t] = crate::objects::bbox(h, &o.anchor);
        Some((ids, self.package.relationships(&d), (w as f32 * 0.75, t as f32 * 0.75)))
    }
    /// Which shapes of a SmartArt can be written over: those whose text is also in its data.
    pub fn art_that_changes(&mut self, l: &Workbook, i: usize, k: usize) -> Vec<usize> {
        self.art_parts(l, i, k).map_or(vec![], |(ids, rels, size)| ooxml::smartart::agree(&mut self.package, &ids, &rels, size))
    }
    /// Writes over pieces of the texts of the shapes of a sheet, as one step, and gives them a look; with
    /// `keep`, only the look.
    pub fn replace_in_shapes(&mut self, l: &mut Workbook, i: usize, v: &[(InShape, String)], keep: bool, look: &[TextFormat]) -> R<()> {
        let mut by_object: BTreeMap<usize, BTreeMap<usize, Vec<&(InShape, String)>>> = BTreeMap::new();
        let mut arts: BTreeMap<usize, Vec<ooxml::smartart::Found<'_>>> = BTreeMap::new();
        let is_art = |k: usize| l.sheets.get(i).and_then(|h| h.objects.get(k)).is_some_and(|o| o.art);
        for x in v.iter().filter(|x| x.0.sheet == i) {
            if is_art(x.0.object) {
                arts.entry(x.0.object).or_default().push((x.0.member, x.0.a, x.0.b, &x.1));
            } else {
                by_object.entry(x.0.object).or_default().entry(x.0.member).or_default().push(x);
            }
        }
        if by_object.is_empty() && arts.is_empty() {
            return Ok(());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.touch_drawing(l, i, |t, h| {
                    for (k, members) in &mut by_object {
                        let o = h.objects.get(*k).filter(|o| !o.art).ok_or(BAD)?;
                        let n = o.n;
                        let at = anchor(t, n).and_then(|e| crate::equations::held(e, is_drawn)).ok_or(BAD)?;
                        let ids = places(at, size_of(h, o));
                        // Out of the tree while it is changed, which needs the tree for what is new.
                        for (m, found) in members {
                            let id = ids.get(*m).copied().flatten().ok_or(BAD)?;
                            let body = |t: &mut Tree, x: Elem| anchor(t, n)?.find_mut(id)?.child_mut("txBody").map(|b| std::mem::replace(b, x));
                            let mut tx = body(t, Elem::new(0, "txBody")).ok_or(BAD)?;
                            let pre = text::pre(&tx);
                            found.light_sort_by_key(|x| std::cmp::Reverse(x.0));
                            text::replace_found(t, &mut tx, found.iter().map(|x| (x.0.a, x.0.b, x.1.as_str())), keep, look, &pre);
                            body(t, tx);
                        }
                    }
                    Ok(())
                })?;
                for (k, found) in &arts {
                    let (ids, rels, size) = s.art_parts(l, i, *k).ok_or(BAD)?;
                    ooxml::smartart::replace(&mut s.package, &ids, &rels, size, found, keep, look).ok_or(BAD)?;
                }
                // The parts of one may be those of others too: a copy of its sheet shares them.
                if !arts.is_empty() {
                    for j in (0..l.sheets.len()).filter(|j| *j != i) {
                        let others: Vec<usize> = l.sheets[j].objects.iter().enumerate().filter(|x| x.1.art).map(|x| x.0).collect();
                        if !others.is_empty() {
                            s.read_those_again(l, j, &others)?;
                        }
                    }
                }
                let mut items: Vec<usize> = by_object.keys().copied().collect();
                if !arts.is_empty() {
                    items.extend(l.sheets[i].objects.iter().enumerate().filter(|x| x.1.art).map(|x| x.0));
                }
                items.light_sort();
                s.read_those_again(l, i, &items)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;
    use ooxml::parts;

    fn pattern(s: &str) -> search::Pattern {
        search::Pattern::new(s, Default::default()).unwrap()
    }
    fn texts(l: &Workbook) -> Vec<String> {
        with_words(&l.sheets[0], 0).map(|x| x.2.text.clone()).collect()
    }

    #[test]
    fn found_and_changed_also_in_groups() {
        let (mut l, mut e) = workbook(&["1"]);
        for (k, t) in ["a cat, a cat\nand a Cat", "", "cat", "dog", "one cat"].iter().enumerate() {
            e.insert_shape(&mut l, 0, [k as f64 * 200., 10., 150., 80.], &Shape { text: t.to_string(), ..Shape::new("rect") }).unwrap();
        }
        let g = e.group_items(&mut l, 0, &[1, 2, 3]).unwrap();
        let found = l.find_in_shapes(0, &pattern("cat"), None, 100);
        assert_eq!(found.len(), 5);
        assert!(found.windows(2).all(|w| w[0] < w[1]) && found.iter().any(|x| (x.object, x.member) == (g, 1)));
        assert_eq!(l.find_in_shapes(0, &pattern("cat"), None, 2).len(), 2);
        let steps = |e: &mut Editor, l: &mut Workbook| std::iter::from_fn(|| e.undo(l, false)).count();
        let v: Vec<_> = found.iter().map(|x| (*x, "horse".to_string())).collect();
        e.replace_in_shapes(&mut l, 0, &v, false, &[TextFormat::Bold(true)]).unwrap();
        let mut now = texts(&l);
        now.sort();
        assert_eq!(now, ["a horse, a horse\nand a horse", "dog", "horse", "one horse"]);
        let b = e.bytes(&l).unwrap();
        testdir::package::check("words of shapes", &b);
        let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap();
        assert_eq!(x.matches("<a:rPr sz=\"1100\" b=\"1\"").count(), 5);
        // Only their look.
        let found = l.find_in_shapes(0, &pattern("dog"), None, 100);
        let v: Vec<_> = found.iter().map(|x| (*x, String::new())).collect();
        e.replace_in_shapes(&mut l, 0, &v, true, &[TextFormat::Italic(true)]).unwrap();
        assert!(texts(&l).contains(&"dog".to_string()));
        // Each one is a step.
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert!(texts(&l).contains(&"one cat".to_string()));
        // The value of the cell, the five shapes and the group.
        assert_eq!(steps(&mut e, &mut l), 7);
    }
    /// A sheet with a SmartArt: a list where `Plan` has two texts under it, drawn in the shape below, and
    /// another `Plan` after it. Without `drawn`, it only has its data.
    fn with_art(drawn: bool) -> (Workbook, Editor) {
        const A: &str = "http://schemas.openxmlformats.org/drawingml/2006";
        let (mut l, mut e) = workbook(&["1"]);
        e.insert_shape(&mut l, 0, [600., 10., 150., 80.], &Shape { text: "a plan".into(), ..Shape::new("rect") }).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let run = |t: &str| format!("<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{t}</a:t></a:r></a:p>");
        let (mut pts, mut links) = ("<dgm:pt modelId=\"1\" type=\"doc\"/>".to_string(), String::new());
        for (id, up, t) in [(2, 1, "Plan"), (3, 2, "Think of a plan"), (4, 2, "Write"), (5, 1, "Plan")] {
            pts += &format!("<dgm:pt modelId=\"{id}\"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/>{}</dgm:t></dgm:pt>", run(t));
            links += &format!("<dgm:cxn modelId=\"1{id}\" srcId=\"{up}\" destId=\"{id}\" srcOrd=\"{id}\" destOrd=\"0\"/>");
        }
        // What is drawn of each: the first one of those that say the same is drawn the last.
        for (from, to, at) in [(5, 21, 0), (4, 22, 1), (3, 22, 0), (2, 23, 0)] {
            links += &format!("<dgm:cxn modelId=\"2{from}\" type=\"presOf\" srcId=\"{from}\" destId=\"{to}\" srcOrd=\"0\" destOrd=\"{at}\"/>");
        }
        for id in 21..24 {
            pts += &format!("<dgm:pt modelId=\"{id}\" type=\"pres\"/>");
        }
        let drawing = parts::add_part(&mut q, "xl/drawings/drawing1.xml", "xl/diagrams/drawing1.xml", vec![], "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "application/vnd.ms-office.drawingml.diagramDrawing+xml").unwrap();
        let ext = if drawn { format!("<dgm:extLst><a:ext uri=\"http://schemas.microsoft.com/office/drawing/2008/diagram\"><dsp:dataModelExt xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" relId=\"{drawing}\" minVer=\"{A}/diagram\"/></a:ext></dgm:extLst>") } else { String::new() };
        let data = format!("<dgm:dataModel xmlns:dgm=\"{A}/diagram\" xmlns:a=\"{A}/main\"><dgm:ptLst>{pts}</dgm:ptLst><dgm:cxnLst>{links}</dgm:cxnLst><dgm:bg/><dgm:whole/>{ext}</dgm:dataModel>");
        let shape = |id: u32, y: u32, texts: &[&str]| format!("<dsp:sp modelId=\"{id}\"><dsp:nvSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x=\"0\" y=\"{y}\"/><a:ext cx=\"900000\" cy=\"300000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></dsp:spPr><dsp:txBody><a:bodyPr/><a:lstStyle/>{}</dsp:txBody></dsp:sp>", texts.iter().map(|t| run(t)).collect::<String>());
        let shapes = shape(21, 700_000, &["Plan"]) + &shape(22, 350_000, &["Think of a plan", "Write"]) + &shape(23, 0, &["Plan"]);
        q.set("xl/diagrams/drawing1.xml", format!("<dsp:drawing xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\" xmlns:a=\"{A}/main\"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>{shapes}</dsp:spTree></dsp:drawing>").into_bytes());
        let id = parts::add_part(&mut q, "xl/drawings/drawing1.xml", "xl/diagrams/data1.xml", data.into_bytes(), "http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData", "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml").unwrap();
        parts::edit(&mut q, "xl/drawings/drawing1.xml", |t| {
            let x = t.from_text(&format!("<xdr:absoluteAnchor xmlns:xdr=\"{A}/spreadsheetDrawing\" xmlns:a=\"{A}/main\"><xdr:pos x=\"0\" y=\"400000\"/><xdr:ext cx=\"900000\" cy=\"1000000\"/><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"90\" name=\"D\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{A}/diagram\"><dgm:relIds xmlns:dgm=\"{A}/diagram\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:dm=\"{id}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:absoluteAnchor>"));
            t.root.children.push(ooxml::tree::Child::E(x));
            Ok(())
        })
        .unwrap();
        let b = q.write().unwrap();
        (Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
    }
    /// What its data and its drawing say, in order.
    fn said(e: &mut Editor, l: &Workbook) -> [Vec<String>; 2] {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        ["data1", "drawing1"].map(|n| {
            let x = String::from_utf8(q.part(&format!("xl/diagrams/{n}.xml")).unwrap()).unwrap();
            x.split("<a:t>").skip(1).map(|t| t.split("</a:t>").next().unwrap().to_string()).collect()
        })
    }
    #[test]
    fn the_words_of_a_smartart_change_in_its_data_and_in_its_drawing() {
        let (mut l, mut e) = with_art(true);
        let before = said(&mut e, &l);
        let found = l.find_in_shapes(0, &pattern("plan"), None, 100);
        assert_eq!(found.iter().map(|x| (x.object, x.member)).collect::<Vec<_>>(), [(0, 0), (1, 0), (1, 1), (1, 2)]);
        assert_eq!(e.art_that_changes(&l, 0, 1), [0, 1, 2]);
        // Only one of the two that say the same, the one that is drawn there.
        e.replace_in_shapes(&mut l, 0, &[(found[1], "Do & mend".into())], false, &[TextFormat::Bold(true)]).unwrap();
        assert_eq!(said(&mut e, &l), [["Plan", "Think of a plan", "Write", "Do &amp; mend"].map(String::from).to_vec(), ["Do &amp; mend", "Think of a plan", "Write", "Plan"].map(String::from).to_vec()]);
        assert_eq!(l.find_in_shapes(0, &pattern("Do & mend"), None, 9).len(), 1);
        e.undo(&mut l, false);
        assert_eq!(said(&mut e, &l), before);
        // All, with that of a shape, in one step.
        let v: Vec<_> = l.find_in_shapes(0, &pattern("plan"), None, 100).into_iter().map(|x| (x, "idea".to_string())).collect();
        e.replace_in_shapes(&mut l, 0, &v, false, &[]).unwrap();
        assert_eq!(said(&mut e, &l), [["idea", "Think of a idea", "Write", "idea"].map(String::from).to_vec(), ["idea", "Think of a idea", "Write", "idea"].map(String::from).to_vec()]);
        assert!(l.find_in_shapes(0, &pattern("plan"), None, 9).is_empty() && l.find_in_shapes(0, &pattern("idea"), None, 9).len() == 4);
        testdir::package::check("words of a SmartArt", &e.bytes(&l).unwrap());
        e.undo(&mut l, false);
        assert_eq!((said(&mut e, &l), l.find_in_shapes(0, &pattern("plan"), None, 9).len()), (before.clone(), 4));
        e.undo(&mut l, true);
        assert_eq!(l.find_in_shapes(0, &pattern("idea"), None, 9).len(), 4);
        e.undo(&mut l, false);
        // In a copy of the sheet, whatever the copy shares.
        let (j, _) = e.copy_sheet(&mut l, 0).unwrap();
        let v: Vec<_> = l.find_in_shapes(j, &pattern("Write"), None, 100).into_iter().map(|x| (x, "Draw".to_string())).collect();
        e.replace_in_shapes(&mut l, j, &v, false, &[]).unwrap();
        let b = e.bytes(&l).unwrap();
        let again = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        for i in 0..l.sheets.len() {
            let there = |l: &Workbook| ["Write", "Draw"].map(|t| l.find_in_shapes(i, &pattern(t), None, 9).len());
            assert_eq!(there(&l), there(&again), "{i}");
        }
        assert_eq!(l.find_in_shapes(j, &pattern("Draw"), None, 9).len(), 1);
    }
    #[test]
    fn a_smartart_with_only_its_data_changes_too() {
        let (mut l, mut e) = with_art(false);
        let v: Vec<_> = l.find_in_shapes(0, &pattern("Plan"), None, 100).into_iter().filter(|x| x.object == 1).map(|x| (x, "Idea".to_string())).collect();
        assert_eq!(v.len(), 3);
        e.replace_in_shapes(&mut l, 0, &v, false, &[]).unwrap();
        assert_eq!(said(&mut e, &l)[0], ["Idea", "Think of a Idea", "Write", "Idea"]);
        assert_eq!(l.find_in_shapes(0, &pattern("Idea"), None, 9).len(), 3);
    }
    #[test]
    fn a_smartart_whose_drawing_says_something_else_stays() {
        let (l, mut e) = with_art(true);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("xl/diagrams/data1.xml").unwrap()).unwrap().replace(">Write<", ">Other<");
        q.set("xl/diagrams/data1.xml", x.into_bytes());
        let b = q.write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        assert_eq!(e.art_that_changes(&l, 0, 1), [0, 2]);
        let before = said(&mut e, &l);
        let v = vec![(l.find_in_shapes(0, &pattern("Write"), None, 9)[0], "Draw".to_string())];
        assert!(e.replace_in_shapes(&mut l, 0, &v, false, &[]).is_err());
        assert_eq!(said(&mut e, &l), before);
    }
    #[test]
    fn a_protected_sheet_and_places_that_are_not() {
        let (mut l, mut e) = workbook(&["1"]);
        e.insert_shape(&mut l, 0, [0., 10., 150., 80.], &Shape { text: "cat".into(), ..Shape::new("rect") }).unwrap();
        let x = l.find_in_shapes(0, &pattern("cat"), None, 9)[0];
        for bad in [InShape { object: 7, ..x }, InShape { member: 3, ..x }] {
            assert!(e.replace_in_shapes(&mut l, 0, &[(bad, "x".into())], false, &[]).is_err());
        }
        let far = InShape { a: BodyPos { p: 9, i: 900 }, b: BodyPos { p: 90, i: 901 }, ..x };
        let _ = e.replace_in_shapes(&mut l, 0, &[(far, "x".into())], false, &[]);
        e.bytes(&l).unwrap();
    }
    #[test]
    fn many_shapes_are_not_slow() {
        let time = |n: usize| {
            let (mut l, mut e) = workbook(&["1"]);
            e.insert_shape(&mut l, 0, [0., 10., 150., 80.], &Shape { text: "a cat".into(), ..Shape::new("rect") }).unwrap();
            let mut k = 1;
            while k < n {
                let all: Vec<_> = (0..k.min(n - k)).map(crate::objects_many::Item::Object).collect();
                e.duplicate_items(&mut l, 0, &all, (5., 5.)).unwrap();
                k += all.len();
            }
            let t = testdir::CpuTimer::start();
            let found = l.find_in_shapes(0, &pattern("cat"), None, 100_000);
            assert_eq!(found.len(), n);
            let v: Vec<_> = found.iter().map(|x| (*x, "dog".to_string())).collect();
            e.replace_in_shapes(&mut l, 0, &v, false, &[]).unwrap();
            t.elapsed().as_secs_f64()
        };
        let (few, many) = (time(400), time(4000));
        println!("{few} {many}");
        assert!(many < few * 25. + 0.05, "{few} {many}");
    }
}
