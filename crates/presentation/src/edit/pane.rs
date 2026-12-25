//! The objects of a slide as a list: which ones there are, hiding them, giving them another
//! outline and making one of several texts.
use super::*;

/// Shapes told of at most; a slide with more is a map.
const MAX_LISTED: usize = 5000;
/// Characters of the text of a shape in the list.
const MAX_TEXT: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Text,
    Shape,
    Line,
    Picture,
    Table,
    Chart,
    Group,
    Other,
}
/// An object of a slide, as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub id: u32,
    pub name: String,
    /// How its text starts.
    pub text: String,
    pub kind: ObjectKind,
    pub hidden: bool,
}

/// The shape itself, or the first of the ways it is written in.
fn first_way(f: &Elem) -> &Elem {
    if f.is("AlternateContent") { f.elems().find_map(|c| c.elems().next()).unwrap_or(f) } else { f }
}
fn properties(f: &Elem) -> Option<&Elem> {
    first_way(f).elems().find(|e| e.local().starts_with("nv"))?.child("cNvPr")
}
/// What names it, in every way it is written in.
fn each_properties(f: &mut Elem, change: &mut dyn FnMut(&mut Elem)) {
    if f.is("AlternateContent") {
        for way in f.elems_mut() {
            way.elems_mut().for_each(|s| each_properties(s, change));
        }
    } else if let Some(c) = f.elems_mut().find(|e| e.local().starts_with("nv")).and_then(|n| n.child_mut("cNvPr")) {
        change(c);
    }
}
fn is_hidden(f: &Elem) -> bool {
    properties(f).and_then(|c| c.attr("hidden")).is_some_and(|v| matches!(v.as_str(), "1" | "true"))
}
fn kind_of(f: &Elem) -> ObjectKind {
    let f = first_way(f);
    match f.local() {
        "pic" => ObjectKind::Picture,
        "grpSp" => ObjectKind::Group,
        "cxnSp" => ObjectKind::Line,
        "graphicFrame" => match f.child("graphic").and_then(|g| g.child("graphicData")) {
            Some(d) if d.child("tbl").is_some() => ObjectKind::Table,
            Some(d) if d.child("chart").is_some() => ObjectKind::Chart,
            _ => ObjectKind::Other,
        },
        "sp" => {
            let nv = f.child("nvSpPr");
            let holder = nv.and_then(|n| n.child("nvPr")).is_some_and(|n| n.child("ph").is_some());
            let text_box = nv.and_then(|n| n.child("cNvSpPr")).and_then(|c| c.attr("txBox")).is_some_and(|v| matches!(v.as_str(), "1" | "true"));
            if holder || text_box { ObjectKind::Text } else { ObjectKind::Shape }
        }
        _ => ObjectKind::Other,
    }
}
fn start_of_text(f: &Elem) -> String {
    let mut o = String::new();
    if let Some(b) = first_way(f).child("txBody") {
        for p in b.elems().filter(|e| e.is("p")) {
            if !o.is_empty() {
                o.push(' ');
            }
            p.walk(&mut |e| {
                if e.is("t") && o.len() < 4 * MAX_TEXT {
                    o += &e.text();
                }
            });
            if o.len() >= 4 * MAX_TEXT {
                break;
            }
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}
fn is_shape(e: &Elem) -> bool {
    matches!(e.local(), "sp" | "pic" | "graphicFrame" | "grpSp" | "cxnSp" | "contentPart" | "AlternateContent")
}

impl Editor {
    /// The objects of slide `i`, or of the group entered in it, the one in front first.
    pub fn objects(&mut self, i: usize) -> Vec<Object> {
        let Some(t) = self.xml(i).ok().and_then(|x| scoped(&x.0)) else { return vec![] };
        let mut v: Vec<Object> = t
            .elems()
            .filter(|e| is_shape(e))
            .take(MAX_LISTED)
            .map(|f| Object { id: f.id, name: properties(f).and_then(|c| c.attr("name")).unwrap_or_default(), text: start_of_text(f), kind: kind_of(f), hidden: is_hidden(f) })
            .collect();
        v.reverse();
        v
    }
    /// Hides objects, or shows them again. What is hidden stays where it was.
    pub fn set_hidden(&mut self, i: usize, ids: &[u32], on: bool) -> R<()> {
        self.make(None, |e| {
            let t = scoped_mut(&mut e.touch(i)?.0).ok_or("diapositiva sin formas")?;
            for f in t.elems_mut().filter(|f| ids.contains(&f.id) && is_hidden(f) != on) {
                each_properties(f, &mut |c| {
                    if on {
                        c.set_attr("hidden", "1");
                    } else {
                        c.remove_attr("hidden");
                    }
                });
            }
            Ok(())
        })
    }
    /// Gives shapes and pictures another outline of the library. They keep their text, their look
    /// and their place; a picture is seen through it.
    pub fn change_outline(&mut self, i: usize, ids: &[u32], prst: &str) -> R<()> {
        if ooxml::shapes::is_line(prst) || render::geometry::preset(prst, &|_| None, 100., 100.).is_none() {
            return Err("esa forma no vale".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut some = false;
            for id in ids {
                let new = x.0.from_text(&format!("<{pa}:prstGeom prst=\"{prst}\"><{pa}:avLst/></{pa}:prstGeom>"));
                let Ok(f) = Self::shape_mut(&mut x.0, *id) else { continue };
                if !matches!(f.local(), "sp" | "pic") {
                    continue;
                }
                let Some(pr) = f.child_mut("spPr") else { continue };
                if pr.child("prstGeom").is_some_and(|g| ooxml::shapes::is_line(&g.attr("prst").unwrap_or_default())) {
                    continue;
                }
                some = true;
                // The same one, with its handles where they were.
                if pr.child("prstGeom").is_some_and(|g| g.attr("prst").as_deref() == Some(prst)) {
                    continue;
                }
                pr.remove("prstGeom");
                pr.remove("custGeom");
                insert(pr, new, SPPR_ORDER);
            }
            if some { Ok(()) } else { Err("Elige antes una forma o una imagen".into()) }
        })
    }
    /// One text of several, in the order they are read: the first one keeps them all and takes
    /// the room of the others, which go away. Returns the one that stays.
    pub fn join_texts(&mut self, i: usize, boxes: &[(u32, [f32; 4])]) -> R<u32> {
        let mut v: Vec<(u32, [f32; 4])> = vec![];
        {
            let t = self.xml(i).ok().and_then(|x| scoped(&x.0)).ok_or("diapositiva sin formas")?;
            let texts: HashSet<u32> = t.elems().filter(|f| f.is("sp") && f.child("txBody").is_some()).map(|f| f.id).collect();
            v.extend(boxes.iter().filter(|b| texts.contains(&b.0)));
        }
        if v.len() < 2 {
            return Err("hacen falta dos cuadros de texto o más".into());
        }
        // Lines of boxes: those whose middle is within the first one of the line are read across.
        v.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        let mut order: Vec<(u32, [f32; 4])> = vec![];
        while !v.is_empty() {
            let (top, bottom) = (v[0].1[1], v[0].1[1] + v[0].1[3]);
            let middle = |b: &[f32; 4]| b[1] + b[3] / 2.;
            let (mut line, rest): (Vec<_>, Vec<_>) = v.into_iter().enumerate().partition(|(k, b)| *k == 0 || middle(&b.1) > top && middle(&b.1) < bottom);
            line.sort_by(|a, b| a.1 .1[0].total_cmp(&b.1 .1[0]));
            order.extend(line.into_iter().map(|x| x.1));
            v = rest.into_iter().map(|x| x.1).collect();
        }
        let ids: Vec<u32> = order.iter().map(|b| b.0).collect();
        self.free(i, &ids)?;
        let first = order[0].0;
        let room = order.iter().map(|b| [b.1[0], b.1[1], b.1[0] + b.1[2], b.1[1] + b.1[3]]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or_default();
        self.group(|e| {
            e.make(None, |e| {
                let x = e.touch(i)?;
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                let mut more: Vec<Child> = vec![];
                for id in &ids[1..] {
                    let Some(b) = t.elems_mut().find(|f| f.id == *id).and_then(|f| f.child_mut("txBody")) else { continue };
                    // Boxes with nothing written leave no empty line.
                    let mut any = false;
                    b.walk(&mut |e| any |= e.is("t") && !e.text().is_empty() || e.is("fld") || e.is("m"));
                    if any {
                        more.extend(std::mem::take(&mut b.children).into_iter().filter(|c| matches!(c, Child::E(p) if p.is("p"))));
                    }
                }
                let b = t.elems_mut().find(|f| f.id == first).and_then(|f| f.child_mut("txBody")).ok_or("la forma ya no está")?;
                b.children.extend(more);
                Ok(())
            })?;
            e.take_out(i, &ids[1..])?;
            e.set_boxes(i, &[(first, [room[0], room[1], room[2] - room[0], room[3] - room[1]])])
        })?;
        Ok(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(n: usize) -> (Editor, Vec<u32>) {
        let mut e = Editor::from_package(crate::template::drawing()).unwrap();
        let ids = (0..n).map(|k| e.insert_text_box(0, [20. + 100. * (k % 2) as f32, 20. + 60. * (k / 2) as f32, 80., 30.]).unwrap()).collect();
        (e, ids)
    }
    fn write(e: &mut Editor, id: u32, s: &str) {
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    fn part(e: &mut Editor) -> String {
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap().to_vec()).unwrap()
    }

    #[test]
    fn the_list_goes_from_the_front() {
        let (mut e, ids) = with(3);
        write(&mut e, ids[1], "Some words");
        let v = e.objects(0);
        assert_eq!(v.iter().map(|o| o.id).collect::<Vec<_>>(), [ids[2], ids[1], ids[0]]);
        assert!(v[1].text == "Some words" && v[1].kind == ObjectKind::Text && !v[1].hidden && !v[1].name.is_empty(), "{v:?}");
        assert!(e.objects(9).is_empty());
    }
    #[test]
    fn hidden_is_not_drawn_and_comes_back() {
        let (mut e, ids) = with(2);
        let before = part(&mut e);
        e.set_hidden(0, &ids[..1], true).unwrap();
        assert!(part(&mut e).contains("hidden=\"1\"") && e.objects(0)[1].hidden);
        let mut f = Fonts::default();
        assert_eq!(e.draw(0, &mut f).unwrap().1.len(), 1);
        e.set_hidden(0, &ids, false).unwrap();
        assert_eq!((part(&mut e), e.draw(0, &mut f).unwrap().1.len()), (before.clone(), 2));
        e.undo(false);
        assert!(e.objects(0)[1].hidden);
        // Nothing to change is no step.
        let v = e.current_version();
        e.set_hidden(0, &ids[..1], true).unwrap();
        assert_eq!(e.current_version(), v);
    }
    #[test]
    fn another_outline_keeps_the_rest() {
        let (mut e, ids) = with(1);
        write(&mut e, ids[0], "Inside");
        e.change_outline(0, &ids, "ellipse").unwrap();
        let x = part(&mut e);
        assert!(x.contains("prst=\"ellipse\"") && !x.contains("prst=\"rect\"") && x.contains("Inside"), "{x}");
        assert!(e.change_outline(0, &ids, "line").is_err() && e.change_outline(0, &ids, "nothing").is_err() && e.change_outline(0, &[], "star5").is_err());
        e.undo(false);
        assert!(part(&mut e).contains("prst=\"rect\""));
    }
    #[test]
    fn several_texts_become_one() {
        let (mut e, ids) = with(4);
        for (id, s) in ids.iter().zip(["one", "two", "", "four"]) {
            write(&mut e, *id, s);
        }
        let boxes: Vec<(u32, [f32; 4])> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|f| (f.id, f.bbox)).rev().collect();
        let k = e.join_texts(0, &boxes).unwrap();
        assert_eq!(k, ids[0]);
        let o = e.objects(0);
        assert!(o.len() == 1 && o[0].text == "one two four", "{o:?}");
        let b = e.draw(0, &mut Fonts::default()).unwrap().1[0].bbox;
        assert!((b[0] - 20.).abs() < 0.1 && (b[2] - 180.).abs() < 0.1 && b[3] >= 89., "{b:?}");
        e.undo(false);
        assert_eq!(e.objects(0).len(), 4);
        assert!(e.join_texts(0, &boxes[..1]).is_err());
    }
}
