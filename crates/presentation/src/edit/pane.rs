//! The objects of a slide as a list: which ones there are, hiding them, giving them another
//! outline and making one of several texts.
use super::*;
use crate::{GlyphInfo, ParaInfo, Spacing};
use std::collections::HashMap;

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

/// How a paragraph is seen, and its letters by stretches.
type SeenParagraph = Option<(ParaInfo, Vec<(usize, usize, GlyphInfo)>)>;

/// What has to be written for letters seen as `now` to be as `was`.
fn letters_to(was: &GlyphInfo, now: &GlyphInfo) -> Vec<TextFormat> {
    let far = |a: f32, b: f32| (a - b).abs() > 0.15;
    let mut v = vec![];
    if was.font != now.font {
        v.push(TextFormat::Font(was.font.clone()));
    }
    if far(was.size, now.size) {
        v.push(TextFormat::Size(was.size));
    }
    if was.bold != now.bold {
        v.push(TextFormat::Bold(was.bold));
    }
    if was.italic != now.italic {
        v.push(TextFormat::Italic(was.italic));
    }
    if (was.line, was.line_color) != (now.line, now.line_color) {
        v.push(TextFormat::UnderlineKind(was.line, was.line_color));
    }
    if (was.strike, was.double_strike) != (now.strike, now.double_strike) {
        v.push(if was.double_strike { TextFormat::DoubleStrike } else { TextFormat::Strike(was.strike) });
    }
    if was.color != now.color {
        v.push(TextFormat::Color(Some(was.color)));
    }
    if was.outline != now.outline {
        v.push(TextFormat::Outline(was.outline, was.color));
    }
    if was.opacity != now.opacity {
        v.push(TextFormat::Opacity(was.opacity, was.color));
    }
    if was.shadow != now.shadow {
        v.push(TextFormat::Shadow(was.shadow));
    }
    if was.overline != now.overline {
        v.push(TextFormat::Overline(was.overline));
    }
    if was.fill != now.fill {
        v.push(TextFormat::Highlight(was.fill));
    }
    if was.caps != now.caps {
        v.push(TextFormat::Caps(was.caps));
    }
    if far(was.spacing, now.spacing) {
        v.push(TextFormat::Spacing(was.spacing));
    }
    if was.rise != now.rise {
        v.push(TextFormat::Baseline(was.rise));
    }
    v
}
/// The same for a paragraph.
fn paragraph_to(was: &ParaInfo, now: &ParaInfo) -> Vec<ParaFormat> {
    let far = |a: f32, b: f32| (a - b).abs() > 0.05;
    let other = |a: Spacing, b: Spacing| match (a, b) {
        (Spacing::Lines(a), Spacing::Lines(b)) | (Spacing::Points(a), Spacing::Points(b)) => (a - b).abs() > 0.005,
        _ => true,
    };
    let mut v = vec![];
    if was.rtl != now.rtl {
        v.push(ParaFormat::Direction(was.rtl, if was.rtl { 2 } else { 0 }));
    }
    if was.align != now.align || was.rtl != now.rtl {
        v.push(ParaFormat::Align(was.align));
    }
    if (was.bullet, &was.sign) != (now.bullet, &now.sign) || was.bullet == 2 && was.start != now.start {
        match (was.bullet, was.sign.chars().next(), text_edit::number_kind(&was.sign)) {
            (0, ..) => v.push(ParaFormat::Bullet(0)),
            (2, _, Some(k)) => v.push(ParaFormat::Number(k, was.start)),
            (1, Some(c), _) => v.push(ParaFormat::Sign(c)),
            (k, ..) => v.push(ParaFormat::Bullet(k)),
        }
    }
    if was.bullet != 0 && (was.sign_color != now.sign_color || (was.sign_size - now.sign_size).abs() > 0.005) {
        v.push(ParaFormat::SignLook { color: Some(was.sign_color), size: Some(was.sign_size) });
    }
    let some = |a: Spacing, b: Spacing| other(a, b).then_some(a);
    let (line, before, after) = (some(was.line, now.line), some(was.before, now.before), some(was.after, now.after));
    if line.is_some() || before.is_some() || after.is_some() {
        v.push(ParaFormat::Spacing { line, before, after });
    }
    if far(was.left, now.left) || far(was.indent, now.indent) {
        v.push(ParaFormat::Indent { left: Some(was.left), first: Some(was.indent) });
    }
    if far(was.right, now.right) {
        v.push(ParaFormat::Right(was.right));
    }
    if was.tabs != now.tabs {
        v.push(ParaFormat::Tabs(was.tabs.as_slice().into()));
    }
    v
}

/// The shape itself, or the first of the ways it is written in.
fn first_way(f: &Elem) -> &Elem {
    if f.is("AlternateContent") { f.elems().find_map(|c| c.elems().next()).unwrap_or(f) } else { f }
}
pub(super) fn properties(f: &Elem) -> Option<&Elem> {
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
            // Each one changed, by the number connectors know it by, with the outline it had.
            let mut was: HashMap<u32, Option<String>> = HashMap::new();
            for id in ids {
                let new = x.0.from_text(&format!("<{pa}:prstGeom prst=\"{prst}\"><{pa}:avLst/></{pa}:prstGeom>"));
                let Ok(f) = Self::shape_mut(&mut x.0, *id) else { continue };
                if !matches!(f.local(), "sp" | "pic") {
                    continue;
                }
                let own = stroke::cnv(f);
                let Some(pr) = f.child_mut("spPr") else { continue };
                if pr.child("prstGeom").is_some_and(|g| ooxml::shapes::is_line(&g.attr("prst").unwrap_or_default())) {
                    continue;
                }
                some = true;
                // The same one, with its handles where they were.
                if pr.child("prstGeom").is_some_and(|g| g.attr("prst").as_deref() == Some(prst)) {
                    continue;
                }
                if let Some(own) = own {
                    was.insert(own, pr.child("prstGeom").and_then(|g| g.attr("prst")));
                }
                pr.remove("prstGeom");
                pr.remove("custGeom");
                insert(pr, new, SPPR_ORDER);
            }
            if !some {
                return Err("Elige antes una forma o una imagen".into());
            }
            // Not every outline has the same connection sites: the ends go to the nearest one.
            let mut glued = false;
            x.0.root.walk_mut(&mut |e| {
                if !matches!(e.local(), "stCxn" | "endCxn") {
                    return;
                }
                let Some(old) = e.attr("id").and_then(|n| n.parse().ok()).and_then(|n: u32| was.get(&n)) else { return };
                let k = e.attr("idx").and_then(|k| k.parse().ok()).unwrap_or(0);
                e.set_attr("idx", &ooxml::shapes::site_in(old.as_deref(), Some(prst), k).to_string());
                glued = true;
            });
            if glued {
                stroke::reconnect(&mut x.0);
            }
            Ok(())
        })
    }
    /// How the text of some shapes is seen, paragraph by paragraph, with what it inherits.
    fn seen_looks(&mut self, i: usize, ids: &[u32], fonts: &mut Fonts) -> R<HashMap<u32, Vec<SeenParagraph>>> {
        let mut o = HashMap::new();
        for f in self.draw(i, fonts)?.1.into_iter().filter(|f| ids.contains(&f.id)) {
            let Some(t) = f.text else { continue };
            let mut v: Vec<SeenParagraph> = t.paragraphs.into_iter().map(|p| Some((p, vec![]))).collect();
            for c in t.checkpoints {
                let Some(Some((_, letters))) = v.get_mut(c.para) else { continue };
                match letters.last_mut() {
                    Some(l) if l.1 == c.begin && l.2 == c.letter => l.1 = c.end,
                    _ => letters.push((c.begin, c.end, c.letter)),
                }
            }
            o.insert(f.id, v);
        }
        Ok(o)
    }
    /// Writes in the text of shape `id` what it lacks to be seen as it was.
    fn keep_looks(&mut self, i: usize, id: u32, was: &[SeenParagraph], fonts: &mut Fonts) -> R<()> {
        // The bullets and margins first: they do not change how the letters are.
        let Some(now) = self.seen_looks(i, &[id], fonts)?.remove(&id) else { return Ok(()) };
        let (mut letters, mut paragraphs) = (vec![], vec![]);
        for (p, (was, now)) in was.iter().zip(&now).enumerate() {
            let (Some(was), Some(now)) = (was, now) else { continue };
            paragraphs.extend(paragraph_to(&was.0, &now.0).into_iter().map(|f| (p, f)));
            let mut from = 0;
            for (a, b, g) in &was.1 {
                while now.1.get(from).is_some_and(|n| n.1 <= *a) {
                    from += 1;
                }
                for (c, d, n) in now.1[from..].iter().take_while(|n| n.0 < *b) {
                    let v = letters_to(g, n);
                    if !v.is_empty() {
                        letters.push((BodyPos { p, i: *a.max(c) }, BodyPos { p, i: *b.min(d) }, v));
                    }
                }
            }
        }
        if letters.is_empty() && paragraphs.is_empty() {
            return Ok(());
        }
        self.text(i, id, 0, false, |a, t, pre| {
            text_edit::format_pieces(a, t, &letters, pre);
            for (p, f) in paragraphs {
                text_edit::paragraphs_with(a, t, p, p, f, &[], pre);
            }
        })?;
        Ok(())
    }
    /// What some objects say, to tell of them with words: their text and the descriptions of their
    /// pictures, in the order they are in the slide.
    pub fn words_of(&mut self, i: usize, ids: &[u32]) -> String {
        const MOST: usize = 250;
        fn go(f: &Elem, o: &mut String, depth: usize) {
            let f = first_way(f);
            if o.len() > 4 * MOST || depth > 20 {
                return;
            }
            if matches!(f.local(), "pic" | "graphicFrame") {
                *o += &properties(f).and_then(|c| c.attr("descr")).unwrap_or_default();
                o.push(' ');
            }
            if f.is("grpSp") {
                f.elems().filter(|e| is_shape(e)).for_each(|e| go(e, o, depth + 1));
                return;
            }
            f.walk(&mut |e| match e.local() {
                "p" => o.push(' '),
                "t" if o.len() <= 4 * MOST => *o += &e.text(),
                _ => {}
            });
        }
        let mut o = String::new();
        if let Some(t) = self.xml(i).ok().and_then(|x| scoped(&x.0)) {
            t.elems().filter(|f| is_shape(f) && ids.contains(&f.id)).for_each(|f| go(f, &mut o, 0));
        }
        let o = o.split_whitespace().collect::<Vec<_>>().join(" ");
        match o.char_indices().nth(MOST) {
            None => o,
            // Up to a whole word, if there is one.
            Some((end, _)) => format!("{}…", o[..end].rsplit_once(' ').map_or(&o[..end], |x| x.0)),
        }
    }
    /// One text of several, in the order they are read: the first one keeps them all and takes
    /// the room of the others, which go away. The letters and the paragraphs are seen as they were,
    /// also where that came from the box they were in. Returns the one that stays.
    pub fn join_texts(&mut self, i: usize, boxes: &[(u32, [f32; 4])], fonts: &mut Fonts) -> R<u32> {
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
        let mut before = self.seen_looks(i, &ids, fonts)?;
        self.group(|e| {
            let looks = e.make(None, |e| {
                let x = e.touch(i)?;
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                let mut more: Vec<Child> = vec![];
                let mut looks: Vec<SeenParagraph> = vec![];
                for id in &ids {
                    let Some(b) = t.elems_mut().find(|f| f.id == *id).and_then(|f| f.child_mut("txBody")) else { continue };
                    // Boxes with nothing written leave no empty line.
                    let mut any = false;
                    b.walk(&mut |e| any |= e.is("t") && !e.text().is_empty() || e.is("fld") || e.is("m"));
                    if any {
                        let (own, rest): (Vec<Child>, Vec<Child>) = std::mem::take(&mut b.children).into_iter().partition(|c| matches!(c, Child::E(p) if p.is("p")));
                        b.children = rest;
                        let mut seen = before.remove(id).unwrap_or_default();
                        seen.resize_with(own.len(), Default::default);
                        looks.extend(seen);
                        more.extend(own);
                    }
                }
                if more.is_empty() {
                    return Ok(looks);
                }
                let b = t.elems_mut().find(|f| f.id == first).and_then(|f| f.child_mut("txBody")).ok_or("la forma ya no está")?;
                b.children.retain(|c| !matches!(c, Child::E(p) if p.is("p")));
                b.children.extend(more);
                Ok(looks)
            })?;
            e.take_out(i, &ids[1..])?;
            e.set_boxes(i, &[(first, [room[0], room[1], room[2] - room[0], room[3] - room[1]])])?;
            e.keep_looks(i, first, &looks, fonts)
        })?;
        Ok(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextView;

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
        let k = e.join_texts(0, &boxes, &mut Fonts::default()).unwrap();
        assert_eq!(k, ids[0]);
        let o = e.objects(0);
        assert!(o.len() == 1 && o[0].text == "one two four", "{o:?}");
        let b = e.draw(0, &mut Fonts::default()).unwrap().1[0].bbox;
        assert!((b[0] - 20.).abs() < 0.1 && (b[2] - 180.).abs() < 0.1 && b[3] >= 89., "{b:?}");
        e.undo(false);
        assert_eq!(e.objects(0).len(), 4);
        assert!(e.join_texts(0, &boxes[..1], &mut Fonts::default()).is_err());
    }
    /// Its letters and paragraphs as they are seen, by what they say.
    fn looks(e: &mut Editor) -> Vec<(String, f32, u32, bool, u8, u8, String)> {
        let v = e.draw(0, &mut Fonts::default()).unwrap().1;
        let of = |t: &TextView| t.checkpoints.iter().map(|c| (c, &t.paragraphs[c.para])).map(|(c, p)| (c.log.trim().to_string(), c.letter.size, c.letter.color, c.letter.bold, p.align, p.bullet, p.sign.clone())).collect::<Vec<_>>();
        v.iter().filter_map(|f| f.text.as_ref()).flat_map(of).collect()
    }
    #[test]
    fn joined_they_are_seen_as_they_were() {
        let mut e = Editor::blank();
        let v = e.draw(0, &mut Fonts::default()).unwrap().1;
        let ids: Vec<u32> = v.iter().map(|f| f.id).collect();
        assert!(ids.len() >= 2);
        write(&mut e, ids[0], "Title");
        write(&mut e, ids[1], "Under");
        let own = e.insert_text_box(0, [20., 400., 200., 30.]).unwrap();
        write(&mut e, own, "Loose");
        e.paragraphs(0, own, 0, 0, 0, ParaFormat::Sign('★'), &[(0, 0)]).unwrap();
        let was = looks(&mut e);
        assert!(was.len() == 3 && was[0].1 != was[1].1 && was[1].1 != was[2].1, "{was:?}");
        let boxes: Vec<(u32, [f32; 4])> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|f| (f.id, f.bbox)).collect();
        e.join_texts(0, &boxes, &mut Fonts::default()).unwrap();
        assert_eq!(looks(&mut e), was);
        e.undo(false);
        assert_eq!(e.objects(0).len(), ids.len() + 1, "one step");
    }
    #[test]
    fn an_empty_first_box_leaves_no_line() {
        let (mut e, ids) = with(3);
        write(&mut e, ids[2], "Only");
        let boxes: Vec<(u32, [f32; 4])> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|f| (f.id, f.bbox)).collect();
        assert_eq!(e.join_texts(0, &boxes, &mut Fonts::default()).unwrap(), ids[0]);
        let v = e.draw(0, &mut Fonts::default()).unwrap().1;
        assert_eq!(v[0].text.as_ref().unwrap().paragraphs.len(), 1);
        // All empty: one empty paragraph.
        let (mut e, _) = with(2);
        let boxes: Vec<(u32, [f32; 4])> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|f| (f.id, f.bbox)).collect();
        e.join_texts(0, &boxes, &mut Fonts::default()).unwrap();
        assert_eq!(part(&mut e).matches("<a:p>").count() + part(&mut e).matches("<a:p/>").count(), 1);
    }
    #[test]
    fn connectors_go_to_a_site_there_is() {
        let mut e = Editor::from_package(crate::template::drawing()).unwrap();
        let a = e.insert_shape(0, 0, [50., 50., 100., 100.]).unwrap();
        let b = e.insert_shape(0, 0, [300., 50., 100., 100.]).unwrap();
        e.change_outline(0, &[a], "ellipse").unwrap();
        let side = |shape, position| Some(Union { shape, position });
        e.insert_line(0, (150., 100.), (300., 100.), ["none", "none"], [side(a, 3), side(b, 1)]).unwrap();
        let idx = |e: &mut Editor| part(e).split("<a:stCxn").nth(1).and_then(|s| s.split("idx=\"").nth(1)).and_then(|s| s.split('"').next()?.parse::<usize>().ok()).unwrap();
        assert_eq!(idx(&mut e), 6, "an ellipse has eight");
        let end = |e: &mut Editor| e.draw(0, &mut Fonts::default()).unwrap().1[2].bbox;
        let line = end(&mut e);
        for (prst, k) in [("rect", 3), ("ellipse", 6), ("diamond", 3)] {
            e.change_outline(0, &[a], prst).unwrap();
            assert_eq!((idx(&mut e), end(&mut e)), (k, line), "{prst}");
        }
        e.undo(false);
        assert_eq!(idx(&mut e), 6);
    }
    #[test]
    fn what_they_say_in_words() {
        let (mut e, ids) = with(3);
        write(&mut e, ids[0], "One  thing");
        write(&mut e, ids[2], &"another ".repeat(60));
        let s = e.words_of(0, &ids);
        assert!(s.starts_with("One thing another") && s.ends_with("another…") && s.chars().count() < 252, "{s}");
        assert_eq!(e.words_of(0, &ids[1..2]), "");
    }
}
