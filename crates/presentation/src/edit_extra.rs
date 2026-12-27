//! More editing on the slide trees: rotation, groups, layouts, table rows and columns, and
//! finding text. Kept apart from `edit` so each change stays small and on its own.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::text_edit;

/// Text found in the slides: where it is and the bytes it covers in its paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub slide: usize,
    /// The shape, in a group or not (a table's frame for text in a cell).
    pub shape: u32,
    /// `Match::NOTES` for the speaker notes, by lines.
    pub body: u32,
    pub from: BodyPos,
    pub until: BodyPos,
    /// In a box with an equation, which is seen as its picture: it is found, but not changed.
    pub fixed: bool,
    /// It is what an equation says, and the place is that of the whole equation.
    pub equation: bool,
    /// In a SmartArt: `body` is which of its shapes, counted from zero.
    pub art: bool,
}

impl Match {
    /// Stands for the notes among the bodies: no element has it.
    pub const NOTES: u32 = u32::MAX - 1;
    /// It is found, but not changed.
    pub fn kept(&self) -> bool {
        self.fixed || self.equation
    }
}

/// The bodies of text of some shapes and of those in their groups, in order.
fn bodies_of<'a>(e: &'a Elem, v: &mut Vec<(u32, &'a Elem, bool)>) {
    for f in e.elems() {
        match f.local() {
            "sp" | "cxnSp" => v.extend(f.child("txBody").map(|t| (f.id, t, false))),
            "graphicFrame" => f.walk(&mut |e| {
                if e.is("tc") {
                    v.extend(e.child("txBody").map(|t| (f.id, t, false)));
                }
            }),
            "grpSp" => bodies_of(f, v),
            // The text is in the first; the other is a picture of it.
            "AlternateContent" => v.extend(f.child("Choice").into_iter().flat_map(|c| c.elems()).filter(|s| s.is("sp")).filter_map(|s| s.child("txBody")).map(|t| (f.id, t, true))),
            _ => {}
        }
    }
}

/// At most this many results, so a huge presentation stays responsive.
const MAX_MATCHES: usize = 10_000;

pub(super) fn num(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(0., |v| (v / EMU as f64) as f32)
}
fn xfrm_mut(s: &mut Elem) -> Option<&mut Elem> {
    match s.local() {
        "graphicFrame" => s.child_mut("xfrm"),
        "grpSp" => s.child_mut("grpSpPr")?.child_mut("xfrm"),
        _ => s.child_mut("spPr")?.child_mut("xfrm"),
    }
}
fn set_rot(xf: &mut Elem, degrees: f32) {
    let g = degrees.rem_euclid(360.);
    let r = (g as f64 * 60_000.).round() as i64 % 21_600_000;
    if r == 0 {
        xf.remove_attr("rot");
    } else {
        xf.set_attr("rot", &r.to_string());
    }
}
/// Byte ranges of `needle` in `haystack`.
#[cfg(test)]
fn matches(haystack: &str, needle: &str, shift: bool) -> Vec<(usize, usize)> {
    search::Pattern::new(needle, search::Options { caps: shift, ..Default::default() }).map(|p| p.find_matches(haystack)).unwrap_or_default()
}
/// Placeholders that play the same part in different layouts.
fn family(t: &str) -> &str {
    match t {
        "title" | "ctrTitle" => "title",
        "body" | "obj" | "subTitle" => "body",
        t => t,
    }
}
/// A copy of a cell with its text emptied, keeping the paragraph and letter formats.
pub(super) fn empty_cell(a: &mut Tree, tc: &Elem) -> Elem {
    let mut c = a.copy(tc);
    if let Some(tx) = c.child_mut("txBody") {
        let mut first = true;
        tx.children.retain_mut(|h| match h {
            Child::E(p) if p.is("p") => {
                let remaining = std::mem::replace(&mut first, false);
                if remaining {
                    p.children.retain(|x| matches!(x, Child::E(e) if e.is("pPr") || e.is("endParaRPr")));
                }
                remaining
            }
            _ => true,
        });
    }
    c
}
/// How many placeholders of its kind a layout has before `k`.
fn order_among(marks: &[(String, Option<String>)], k: usize) -> usize {
    marks[..k].iter().filter(|m| family(&m.0) == family(&marks[k].0)).count()
}
pub(super) fn table_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.child_mut("graphic")?.child_mut("graphicData")?.child_mut("tbl")
}

impl Editor {
    /// Turns shapes to an angle in degrees, clockwise. `shapes`: id, box (for shapes that
    /// inherit their place) and angle.
    pub fn rotate_shapes(&mut self, i: usize, shapes: &[(u32, [f32; 4], f32)]) -> R<()> {
        if shapes.iter().any(|f| !f.2.is_finite()) {
            return Err("ese giro no vale".into());
        }
        self.free(i, &shapes.iter().map(|s| s.0).collect::<Vec<_>>())?;
        self.turn(i, shapes)
    }
    /// The same, also for what is protected.
    pub(super) fn turn(&mut self, i: usize, shapes: &[(u32, [f32; 4], f32)]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for (id, bbox, g) in shapes {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                if !matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp") {
                    return Err("esta forma no se puede girar".into());
                }
                if xfrm_of(&f).is_none() {
                    set_xfrm(&mut x.0, &mut f, *bbox, &pa);
                }
                if let Some(xf) = xfrm_mut(&mut f) {
                    set_rot(xf, *g);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            // Connectors glued to what turned follow its sites.
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
    /// Another layout for a slide: what has content stays; empty placeholders the new layout
    /// does not have go, and those it has that are missing are added empty.
    pub fn change_layout(&mut self, i: usize, k: usize) -> R<()> {
        self.put_layout(i, k, true)
    }
    /// The same; without `complete`, what the slide does not have stays out: a picture may have
    /// taken the place of its text.
    pub(super) fn put_layout(&mut self, i: usize, k: usize, complete: bool) -> R<()> {
        let lang = crate::text_language();
        // Edited layouts may have other placeholders now.
        if self.state.generation > 0 {
            self.designs_changed();
        }
        let d = self.layouts.get(k).cloned().ok_or("no existe ese diseño")?;
        let part = self.state.slides.get(i).ok_or("no existe esa diapositiva")?.part.clone();
        let before = self.layout_of(i).and_then(|k| self.layouts.get(k)).map_or(vec![], |l| l.bookmarks.clone());
        self.make(None, |e| {
            let x = e.touch(i)?;
            let dir = dir_of(&part);
            let mut done = false;
            for r in x.1.root.elems_mut() {
                if r.attr("Type").is_some_and(|t| t.ends_with("/slideLayout")) {
                    r.set_attr("Target", &relative(dir, &d.part));
                    done = true;
                }
            }
            if !done {
                add_rel(&mut x.1, dir, "slideLayout", &d.part, false);
            }
            let pa = prefix(&mut x.0.root, A, "a");
            let pp = x.0.root.prefix().to_string();
            let t = tree_of(&x.0.root).ok_or("diapositiva sin formas")?;
            // id, type, index and whether it holds anything.
            let has: Vec<(u32, String, Option<String>, bool)> = t
                .elems()
                .filter_map(|f| {
                    let (tp, idx) = placeholder_of(f)?;
                    let mut s = String::new();
                    text_of(f, &mut s);
                    let full = !s.trim().is_empty() || !f.is("sp");
                    Some((f.id, tp, idx, full))
                })
                .filter(|m| !matches!(m.1.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))
                .collect();
            let mut used = vec![];
            let mut changes = vec![];
            let mut new_ones = vec![];
            // Each goes to the place with its number, or to the one with its order: the text of the
            // right column stays at the right, though a picture took the place of the left one.
            let mut taken: Vec<Option<u32>> = d.bookmarks.iter().map(|(tp, idx)| Some(has.iter().find(|m| m.2.is_some() && m.2 == *idx && family(&m.1) == family(tp))?.0)).collect();
            for by_order in [true, false] {
                for (k, (tp, _)) in d.bookmarks.iter().enumerate().filter(|_| !before.is_empty() || !by_order) {
                    if taken[k].is_none() {
                        let own = order_among(&d.bookmarks, k);
                        taken[k] = has.iter().find(|m| !taken.contains(&Some(m.0)) && family(&m.1) == family(tp) && (!by_order || before.iter().position(|b| b.1 == m.2 && family(&b.0) == family(&m.1)).map(|b| order_among(&before, b)) == Some(own))).map(|m| m.0);
                    }
                }
            }
            for ((tp, idx), m) in d.bookmarks.iter().zip(taken) {
                match m {
                    Some(m) => {
                        used.push(m);
                        changes.push((m, tp.clone(), idx.clone()));
                    }
                    None if complete => new_ones.push((tp.clone(), idx.clone())),
                    None => {}
                }
            }
            let outside: Vec<u32> = has.iter().filter(|m| !used.contains(&m.0) && !m.3).map(|m| m.0).collect();
            for (id, tp, idx) in changes {
                let f = Self::shape_mut(&mut x.0, id)?;
                f.walk_mut(&mut |el| {
                    if el.is("ph") {
                        if tp == "obj" {
                            el.remove_attr("type");
                        } else {
                            el.set_attr("type", &tp);
                        }
                        match &idx {
                            Some(v) => el.set_attr("idx", v),
                            None => el.remove_attr("idx"),
                        }
                    }
                });
            }
            let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
            let gone = crate::animation::ids_of(t, &outside);
            t.children.retain(|h| !matches!(h, Child::E(f) if outside.contains(&f.id)));
            crate::animation::prune(&mut x.0.root, &gone);
            stroke::reconnect(&mut x.0);
            let mut n = next_cnv(&x.0.root);
            for (tp, idx) in new_ones {
                let name = match tp.as_str() {
                    "title" | "ctrTitle" => ooxml::word("Título"),
                    "subTitle" => ooxml::word("Subtítulo"),
                    "pic" => ooxml::word("Imagen"),
                    _ => ooxml::word("Contenido"),
                };
                let idx = idx.map_or(String::new(), |i| format!(" idx=\"{i}\""));
                let kind = if tp == "obj" { String::new() } else { format!(" type=\"{tp}\"") };
                let body = if matches!(tp.as_str(), "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt") { String::new() } else { format!("<{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p><{pa}:endParaRPr lang=\"{lang}\"/></{pa}:p></{pp}:txBody>") };
                let s = format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph{kind}{idx}/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/>{body}</{pp}:sp>");
                n += 1;
                let f = x.0.from_text(&s);
                let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
                // Behind what the slide already has, as the layout would draw it.
                let k = t.children.iter().position(|h| matches!(h, Child::E(f) if !f.is("nvGrpSpPr") && !f.is("grpSpPr"))).unwrap_or(t.children.len());
                t.children.insert(k, Child::E(f));
            }
            Ok(())
        })
    }
    /// A layout drawn as an empty slide that uses it, for the master view.
    pub fn layout_page(&mut self, k: usize, f: &mut Fonts) -> R<(Page, Vec<ShapeView>)> {
        self.synchronize();
        let d = self.layouts.get(k).cloned().ok_or("no existe ese diseño")?;
        let n = Tree::read(template::slide(&d.bookmarks).as_bytes()).map_err(err)?.root.to_node();
        let mut rels = Relationships::new();
        rels.insert("rId1".into(), Relationship { kind: "slideLayout".into(), target: d.part.clone(), external: false });
        let (mut p, v, _) = self.reader.draw(&mut self.q, f, n, rels, 0, true, None);
        // The hint texts of the placeholders, as Impress shows them in the master.
        p.commands.extend(v.iter().flat_map(|x| x.track.iter().cloned()));
        Ok((p, v))
    }
    /// Text matching `what` in every slide, in order: shapes, also those in groups, table cells
    /// and speaker notes.
    pub fn find(&mut self, what: &str, shift: bool) -> Vec<Match> {
        match search::Pattern::new(what, search::Options { caps: shift, ..Default::default() }) {
            Ok(p) if !what.contains('\n') => self.find_pattern(&p),
            _ => vec![],
        }
    }
    /// The shapes with text of a slide and the bodies of these, in the order in which they are searched.
    pub fn bodies_in_order(&mut self, slide: usize) -> Vec<(u32, u32)> {
        let mut v = vec![];
        if let Some(t) = self.xml(slide).ok().and_then(|x| tree_of(&x.0.root)) {
            bodies_of(t, &mut v);
        }
        v.iter().map(|b| (b.0, b.1.id)).collect()
    }
    /// The same with every option: whole words, regular expressions.
    pub fn find_pattern(&mut self, pattern: &search::Pattern) -> Vec<Match> {
        let mut v = vec![];
        if pattern.no_text() {
            return v;
        }
        for d in 0..self.num() {
            let Ok(x) = self.xml(d) else { continue };
            let mut bodies = vec![];
            if let Some(t) = tree_of(&x.0.root) {
                bodies_of(t, &mut bodies);
            }
            for (shape, tx, fixed) in bodies {
                for (p, para) in tx.elems().filter(|e| e.is("p")).enumerate() {
                    let said = crate::equation::Told::of(para);
                    for (a, b) in pattern.find_matches_up_to(&said.text, MAX_MATCHES) {
                        let (a, b, equation) = said.place(a, b);
                        let found = Match { slide: d, shape, body: tx.id, from: BodyPos { p, i: a }, until: BodyPos { p, i: b }, fixed, equation, art: false };
                        // Twice in the same equation is one place.
                        if equation && v.last() == Some(&found) {
                            continue;
                        }
                        v.push(found);
                        if v.len() >= MAX_MATCHES {
                            return v;
                        }
                    }
                }
            }
            for (shape, texts) in self.art_texts(d) {
                for t in texts.iter() {
                    for (p, line) in t.said.iter().enumerate() {
                        for (a, b) in pattern.find_matches_up_to(line, MAX_MATCHES) {
                            v.push(Match { slide: d, shape, body: t.member as u32, from: BodyPos { p, i: a }, until: BodyPos { p, i: b }, fixed: !t.changes, equation: false, art: true });
                            if v.len() >= MAX_MATCHES {
                                return v;
                            }
                        }
                    }
                }
            }
            for (p, line) in self.notes_text(d).split('\n').enumerate() {
                for (a, b) in pattern.find_matches_up_to(line, MAX_MATCHES) {
                    v.push(Match { slide: d, shape: 0, body: Match::NOTES, from: BodyPos { p, i: a }, until: BodyPos { p, i: b }, fixed: false, equation: false, art: false });
                    if v.len() >= MAX_MATCHES {
                        return v;
                    }
                }
            }
        }
        v
    }
    /// Replaces found text, last first so that the earlier places stay valid. Returns how many.
    pub fn replace(&mut self, h: &[Match], by: &str) -> R<usize> {
        self.replace_each(h.iter().map(|x| (x, by.to_string())).collect(), false, &[])
    }
    /// The same with what the pattern makes of `by` at each place (`$1`, `&`).
    pub fn replace_pattern(&mut self, h: &[Match], pattern: &search::Pattern, by: &str) -> R<usize> {
        self.replace_look(h, pattern, by, &Default::default())
    }
    /// The same, and what is found takes a look. With a look and no text, only the look changes.
    pub fn replace_look(&mut self, h: &[Match], pattern: &search::Pattern, by: &str, look: &search::Format) -> R<usize> {
        let format = look_changes(look);
        let keep = by.is_empty() && !format.is_empty();
        let mut v: Vec<(&Match, String)> = vec![];
        // The text of the last one: there may be thousands in the same.
        let mut last: ((usize, u32, u32), Vec<String>) = ((usize::MAX, 0, 0), vec![]);
        for x in h {
            let t = if keep {
                String::new()
            } else {
                if last.0 != (x.slide, x.shape, x.body) {
                    let lines = if x.art {
                        let said = self.art_texts(x.slide).into_iter().find(|t| t.0 == x.shape).map(|t| t.1);
                        said.and_then(|t| t.iter().find(|t| t.member == x.body as usize).map(|t| t.said.clone())).unwrap_or_default()
                    } else if x.body == Match::NOTES { self.notes_text(x.slide).split('\n').map(String::from).collect() } else { self.lines_of(x.slide, x.body).unwrap_or_default() };
                    last = ((x.slide, x.shape, x.body), lines);
                }
                pattern.substitute(last.1.get(x.from.p).map_or("", |s| s), (x.from.i, x.until.i), by)
            };
            v.push((x, t));
        }
        self.replace_each(v, keep, &format)
    }
    fn replace_each(&mut self, mut v: Vec<(&Match, String)>, keep: bool, format: &[TextFormat]) -> R<usize> {
        if !v.is_empty() && v.iter().all(|x| x.0.kept()) {
            return Err("no se puede editar".into());
        }
        v.retain(|x| !x.0.kept());
        // From the last to the first, so earlier places stay where they were.
        v.light_sort_by_key(|(a, _)| std::cmp::Reverse((a.slide, a.body == Match::NOTES, a.art, if a.art { a.shape } else { 0 }, a.body, a.from.p, a.from.i)));
        self.fonts_at_the_end(|e| {
            for some in v.chunk_by(|a, b| a.0.slide == b.0.slide).filter_map(|c| c.split(|x| x.0.body != Match::NOTES).next()) {
                e.replace_in_notes(some, keep, format)?;
            }
            // Those of a SmartArt all together: it gets other parts.
            for some in v.chunk_by(|a, b| (a.0.slide, a.0.art, a.0.shape) == (b.0.slide, b.0.art, b.0.shape)).filter(|c| c[0].0.art) {
                e.replace_in_art(some, keep, format)?;
            }
            // Those of a text all together: each time it is copied.
            for some in v.chunk_by(|a, b| (a.0.slide, a.0.shape, a.0.body) == (b.0.slide, b.0.shape, b.0.body)) {
                let Some((x, _)) = some.first().filter(|x| x.0.body != Match::NOTES && !x.0.art) else { continue };
                e.text(x.slide, x.shape, x.body, false, |a, t, p| {
                    text_edit::replace_found(a, t, some.iter().map(|(x, by)| (x.from, x.until, by.as_str())), keep, format, p);
                })?;
            }
            Ok(v.len())
        })
    }
}

/// What a look asks for changes in the letters.
pub fn look_changes(f: &search::Format) -> Vec<TextFormat> {
    let mut v = vec![];
    v.extend(f.font.clone().map(TextFormat::Font));
    v.extend(f.size.map(TextFormat::Size));
    v.extend(f.bold.map(TextFormat::Bold));
    v.extend(f.italic.map(TextFormat::Italic));
    v.extend(f.underline.map(TextFormat::Underline));
    v.extend(f.strike.map(TextFormat::Strike));
    v.extend(f.color.map(|c| TextFormat::Color(Some(c))));
    v
}

/// What to do with a table row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Before,
    Behind,
    Remove,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(e: &mut Editor, i: usize, id: u32) -> [f32; 4] {
        let mut f = Fonts::default();
        e.draw(i, &mut f).unwrap().1.into_iter().find(|x| x.id == id).unwrap().bbox
    }

    #[test]
    fn matches_ignoring_case() {
        assert_eq!(matches("Año AÑO año", "año", false), vec![(0, 4), (5, 9), (10, 14)]);
        assert_eq!(matches("Año AÑO año", "año", true), vec![(10, 14)]);
        assert!(matches("abc", "", false).is_empty());
    }

    #[test]
    fn the_right_column_stays_at_the_right() {
        let mut e = Editor::blank();
        let two = e.layouts.iter().position(|l| l.bookmarks.iter().filter(|b| b.0 == "obj").count() == 2).unwrap();
        e.change_layout(0, two).unwrap();
        let mut f = Fonts::default();
        let v = e.draw(0, &mut f).unwrap().1;
        let mut columns: Vec<_> = v.iter().filter(|x| x.placeholder.as_deref() == Some("obj")).map(|x| (x.id, x.bbox)).collect();
        columns.light_sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let [left, right] = columns[..] else { panic!("{columns:?}") };
        // A picture took the place of the left one, and the presentation gets a design.
        e.delete_shapes(0, &[left.0]).unwrap();
        e.apply_design(&mut Editor::from_package(crate::designs::designed(2, "Calibri")).unwrap(), None).unwrap();
        assert!(bbox(&mut e, 0, right.0)[0] > e.sizes().0 * 0.4, "{:?}", bbox(&mut e, 0, right.0));
        // The missing one comes back at its place.
        let k = e.layout_of(0).unwrap();
        e.change_layout(0, k).unwrap();
        assert!(bbox(&mut e, 0, right.0)[0] > e.sizes().0 * 0.4);
    }

    #[test]
    fn rotate_group_and_ungroup() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 100., 50.]).unwrap();
        let b = e.insert_shape(0, 2, [300., 200., 80., 80.]).unwrap();
        e.rotate_shapes(0, &[(a, [100., 100., 100., 50.], 30.)]).unwrap();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!((v.iter().find(|x| x.id == a).unwrap().rotation - 30.).abs() < 0.01);
        let g = e.group_shapes(0, &[(a, [100., 100., 100., 50.]), (b, [300., 200., 80., 80.])]).unwrap();
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!(v.iter().all(|x| x.id != a && x.id != b));
        let c = v.iter().find(|x| x.id == g).unwrap().bbox;
        // The group encloses the turned shape as drawn (its corners stick out of its box).
        let (x0, y0) = (150. - 55.80, 125. - 46.65);
        assert!((c[0] - x0).abs() < 0.1 && (c[1] - y0).abs() < 0.1 && (c[2] - (380. - x0)).abs() < 0.1 && (c[3] - (280. - y0)).abs() < 0.1, "{c:?}");
        // Moving the group moves what it holds; ungrouping keeps them where they are.
        e.set_boxes(0, &[(g, [c[0] + 10., c[1], c[2], c[3]])]).unwrap();
        let loose = e.ungroup(0, g).unwrap();
        assert_eq!(loose.len(), 2);
        let cb = bbox(&mut e, 0, loose[1]);
        assert!((cb[0] - 310.).abs() < 0.1 && (cb[1] - 200.).abs() < 0.1, "{cb:?}");
        assert!(e.group_shapes(0, &[(loose[0], [0.; 4])]).is_err());
        // Placeholders stay out of groups.
        let (_, v) = e.draw(0, &mut f).unwrap();
        let title = v.iter().find(|x| x.placeholder.is_some()).unwrap().id;
        assert!(e.group_shapes(0, &[(title, [0.; 4]), (loose[0], [0.; 4])]).is_err());
        let b = e.bytes().unwrap();
        assert!(Editor::new(b).is_ok());
    }

    #[test]
    fn other_layout_keeps_text() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let title = v.iter().find(|x| x.placeholder.as_deref() == Some("ctrTitle")).unwrap().text.clone().unwrap();
        e.write(0, v[0].id, title.body, BodyPos::default(), BodyPos::default(), "Hola", &[]).unwrap();
        let k = e.layouts().iter().position(|n| n.contains("contenido") || n.contains("Content")).unwrap_or(1);
        assert_ne!(e.layout_of(0), Some(k));
        e.change_layout(0, k).unwrap();
        assert_eq!(e.layout_of(0), Some(k));
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!(v.iter().any(|x| x.placeholder.as_deref() == Some("title") && x.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.log == "Hola"))), "{:?}", v.iter().map(|x| &x.placeholder).collect::<Vec<_>>());
        assert!(!v.iter().any(|x| x.placeholder.as_deref() == Some("subTitle")), "the empty subtitle goes");
        assert!(e.layout_page(k, &mut f).is_ok_and(|(p, v)| !p.commands.is_empty() && !v.is_empty()));
        assert!(Editor::new(e.bytes().unwrap()).is_ok());
    }

    #[test]
    fn table_rows_and_columns() {
        let mut e = Editor::blank();
        let t = e.insert_table(0, 2, 3).unwrap();
        let c0 = bbox(&mut e, 0, t);
        e.table(0, t, true, 0, Table::Behind).unwrap();
        e.table(0, t, false, 2, Table::Behind).unwrap();
        e.table(0, t, false, 0, Table::Remove).unwrap();
        let c1 = bbox(&mut e, 0, t);
        // The one added made room for itself in the slide, and what is taken away does not come back.
        assert!(c1[3] > c0[3] && c1[2] > c0[2] * 0.7 && c1[2] < c0[2], "{c0:?} {c1:?}");
        let x = String::from_utf8(e.bytes().unwrap()).unwrap_or_default();
        let _ = x;
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert_eq!(s.matches("<a:tr ").count(), 3);
        assert_eq!(s.matches("<a:gridCol ").count(), 3);
        assert_eq!(s.matches("<a:tc>").count(), 9);
        assert!(e.table(0, t, true, 9, Table::Remove).is_err());
    }

    #[test]
    fn find_and_replace_in_all() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let body = v[0].text.as_ref().unwrap().body;
        e.write(0, v[0].id, body, BodyPos::default(), BodyPos::default(), "Gato y gato", &[]).unwrap();
        let t = e.insert_table(0, 1, 2).unwrap();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let cell = v.iter().find(|x| x.id == t).unwrap().cells[1].text.body;
        e.write(0, t, cell, BodyPos::default(), BodyPos::default(), "otro GATO", &[]).unwrap();
        let h = e.find("gato", false);
        assert_eq!(h.len(), 3, "{h:?}");
        assert_eq!(h[2].shape, t);
        assert_eq!(e.find("gato", true).len(), 1);
        assert_eq!(e.replace(&h, "perro").unwrap(), 3);
        assert!(e.find("gato", false).is_empty());
        assert_eq!(e.find("perro", false).len(), 3);
        // One undo brings everything back.
        e.undo(false);
        assert_eq!(e.find("gato", false).len(), 3);
        // A regular expression with a group in the replacement, and whole words.
        let p = search::Pattern::new("(g)ato", search::Options { regex: true, word: true, ..Default::default() }).unwrap();
        let h = e.find_pattern(&p);
        assert_eq!(h.len(), 3);
        assert_eq!(e.replace_pattern(&h, &p, "$1ata").unwrap(), 3);
        assert_eq!(e.find("gata", false).len(), 3);
        // "GATO" keeps its capital G.
        assert_eq!(e.find("Gata", true).len(), 2);
    }

    #[test]
    fn finds_and_replaces_in_groups_and_notes() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let ids: Vec<u32> = (0..3).map(|k| e.insert_shape(0, 0, [20. + 120. * k as f32, 300., 100., 60.]).unwrap()).collect();
        for (k, t) in ["un gato", "gato y gato", "suelto gato"].iter().enumerate() {
            e.write(0, ids[k], 0, BodyPos::default(), BodyPos::default(), t, &[]).unwrap();
        }
        let inner = e.group_shapes(0, &[(ids[0], [20., 300., 100., 60.]), (ids[1], [140., 300., 100., 60.])]).unwrap();
        e.set_notes(0, "Hablar del gato.\nY del Gato otra vez, gato.").unwrap();
        e.format_notes(0, 0..6, &TextFormat::Bold(true)).unwrap();
        e.duplicate(0).unwrap();
        let h = e.find("gato", false);
        assert_eq!(h.len(), 14, "{h:?}");
        assert_eq!(h.iter().filter(|m| m.body == Match::NOTES).map(|m| (m.slide, m.from.p, m.from.i)).collect::<Vec<_>>(), [(0, 0, 11), (0, 1, 6), (0, 1, 21), (1, 0, 11), (1, 1, 6), (1, 1, 21)]);
        // Into its group to show it, and out for one that is in none.
        let within = h.iter().find(|m| m.slide == 0 && m.shape == ids[1]).unwrap().shape;
        e.reach(0, within).unwrap();
        assert_eq!(e.inside_of(), Some((0, &[inner][..])));
        assert!(e.draw(0, &mut f).unwrap().1.iter().any(|s| s.id == within));
        e.reach(0, ids[2]).unwrap();
        assert!(e.inside_of().is_none());
        assert_eq!(e.replace(&h, "perrito").unwrap(), 14);
        assert!(e.find("gato", false).is_empty());
        assert_eq!(e.notes(1), "Hablar del perrito.\nY del perrito otra vez, perrito.");
        assert!(e.rich_notes(0).text == e.notes(1));
        e.undo(false);
        assert_eq!(e.find("gato", false).len(), 14);
        // Saved and read again, with what was found in the notes of the file.
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        let h = e.find("Gato", true);
        assert_eq!(h.len(), 2);
        let look = search::Format { bold: Some(true), ..Default::default() };
        e.replace_look(&h, &search::Pattern::new("Gato", Default::default()).unwrap(), "", &look).unwrap();
        assert_eq!(e.notes(0), "Hablar del gato.\nY del Gato otra vez, gato.");
        assert_eq!(e.replace(&h, "Pez").unwrap(), 2);
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(e.find("Pez", true).len(), 2);
    }

    /// Hundreds of changes in a paragraph leave it in one piece, with its look: in as many as
    /// changes, each one would take longer than the one before.
    #[test]
    fn many_changes_do_not_split_the_text() {
        let mut e = Editor::blank();
        let id = e.insert_shape(0, 0, [20., 300., 100., 60.]).unwrap();
        let text = "un gato, ".repeat(300);
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), &text, &[]).unwrap();
        e.set_notes(0, &format!("{text}\n{text}")).unwrap();
        e.format_notes(0, 0..text.len(), &TextFormat::Bold(true)).unwrap();
        let h = e.find("gato", false);
        assert_eq!(e.replace(&h, "perrito").unwrap(), 900);
        let after = "un perrito, ".repeat(300);
        assert!(e.notes(0) == format!("{after}\n{after}"));
        let look = e.rich_notes(0).runs;
        assert!(look.len() <= 3 && look[0].1.bold && !look.last().unwrap().1.bold, "{look:?}");
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        for part in ["ppt/slides/slide1.xml", "ppt/notesSlides/notesSlide1.xml"] {
            let x = String::from_utf8(q.part(part).unwrap()).unwrap();
            assert!(x.matches("perrito").count() >= 300 && x.matches("<a:r>").count() < 10, "{part}");
        }
        e.undo(false);
        assert_eq!(e.find("gato", false).len(), 900);
    }
    /// Longer notes than can be written here, from another program: a change does not cut them.
    #[test]
    fn very_long_notes_are_not_cut() {
        let mut e = Editor::blank();
        e.set_notes(0, &"a".repeat(100_000)).unwrap();
        let h = e.find("a", false);
        e.replace(&h[..1], "bcd").unwrap();
        let now = e.notes(0);
        assert_eq!(now.len(), 100_002);
        e.set_notes(0, &now.replace("bcd", "xyz")).unwrap();
        assert_eq!(e.notes(0).len(), 100_002);
    }

    #[test]
    fn replaces_the_look() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let (id, body) = (v[0].id, v[0].text.as_ref().unwrap().body);
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), "gato y gato", &[]).unwrap();
        let p = search::Pattern::new("gato", Default::default()).unwrap();
        let look = search::Format { bold: Some(true), color: Some(0xC00000), size: Some(33.), ..Default::default() };
        let h = e.find_pattern(&p);
        let looks = |e: &mut Editor, f: &mut Fonts| {
            let (_, v) = e.draw(0, f).unwrap();
            v[0].text.as_ref().unwrap().checkpoints.iter().filter(|c| c.letter.bold && c.letter.color == 0xC00000 && c.letter.size == 33.).map(|c| c.log.clone()).collect::<Vec<_>>()
        };
        // Only the look of the second one, then text and look of both, each in one step.
        e.replace_look(&h[1..], &p, "", &look).unwrap();
        assert_eq!(looks(&mut e, &mut f), ["gato"]);
        assert_eq!(e.replace_look(&h, &p, "un pez", &look).unwrap(), 2);
        assert_eq!(e.logical(0, body, 0), "un pez y un pez");
        assert_eq!(looks(&mut e, &mut f).concat().matches("pez").count(), 2);
        e.undo(false);
        assert_eq!(e.logical(0, body, 0), "gato y gato");
        e.undo(false);
        assert!(looks(&mut e, &mut f).is_empty());
    }
}
