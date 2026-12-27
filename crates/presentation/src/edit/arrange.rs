//! One step up or down in the stack, copies set apart, and the look of a shape or text put on
//! others (format painter).
use super::*;
use crate::text_edit::{LETTER_ATTRS, LETTER_PARTS};
use crate::{GlyphInfo, ParaInfo, Spacing};

/// Look taken from a shape or a text, to put it on others.
#[derive(Clone, Default)]
pub struct Look {
    /// Fill, line and effects.
    parts: Vec<Elem>,
    style: Option<Elem>,
    /// The shape had a look of its own to give (it was not only a text).
    shape: bool,
    rpr: Option<Elem>,
    letter: Option<GlyphInfo>,
    para: Option<ParaInfo>,
}
/// Copies made one after another: what each one changes from the one before.
#[derive(Clone, Copy, Debug, Default)]
pub struct Series {
    pub copies: usize,
    pub step: (f32, f32),
    pub turn: f32,
    pub grow: (f32, f32),
    /// The last copy has the second one; the original stays as it is.
    pub colors: Option<(u32, u32)>,
}
/// The colour at `t` (0 to 1) of the way from `a` to `b`.
pub(super) fn mixed(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |c, k| {
        let (x, y) = ((a >> k & 255) as f32, (b >> k & 255) as f32);
        c << 8 | (x + (y - x) * t).round() as u32
    })
}
const LOOK_PARTS: [&str; 7] = ["noFill", "solidFill", "gradFill", "pattFill", "ln", "effectLst", "effectDag"];

/// Puts the letter format of `l` in some run properties. Links stay.
fn paint_letters(a: &mut Tree, r: &mut Elem, l: &Look, pre: &str) {
    for k in LETTER_ATTRS {
        r.remove_attr(k);
    }
    for k in LETTER_PARTS {
        r.remove(k);
    }
    if let Some(m) = &l.rpr {
        for k in LETTER_ATTRS {
            if let Some(v) = m.attr(k) {
                r.set_attr(k, &v);
            }
        }
        for e in m.elems().filter(|e| LETTER_PARTS.contains(&e.local())) {
            let e = a.copy(e);
            insert(r, e, text_edit::RPR_ORDER);
        }
    }
    // What the original inherited is written, as it may not be the same here.
    let Some(g) = &l.letter else { return };
    let mut fix = |f: TextFormat| text_edit::apply(a, r, &f, pre);
    let own = |k: &str| l.rpr.as_ref().is_some_and(|m| m.attr(k).is_some());
    let has = |v: &[&str]| l.rpr.as_ref().is_some_and(|m| m.elems().any(|e| v.contains(&e.local())));
    if !own("b") {
        fix(TextFormat::Bold(g.bold));
    }
    if !own("i") {
        fix(TextFormat::Italic(g.italic));
    }
    if !own("sz") {
        fix(TextFormat::Size(g.size));
    }
    if !own("cap") && g.caps > 0 {
        fix(TextFormat::Caps(g.caps));
    }
    if !own("spc") && g.spacing != 0. {
        fix(TextFormat::Spacing(g.spacing));
    }
    if !has(&["latin"]) {
        fix(TextFormat::Font(g.font.clone()));
    }
    if !has(&["solidFill", "gradFill", "pattFill", "noFill"]) {
        fix(TextFormat::Color(Some(g.color)));
        if g.opacity < 100 {
            fix(TextFormat::Opacity(g.opacity, g.color));
        }
        if g.outline {
            fix(TextFormat::Outline(true, g.color));
        }
    }
    if g.shadow && !has(&["effectLst"]) {
        fix(TextFormat::Shadow(true));
    }
    fix(TextFormat::Overline(g.overline));
}

/// The look of a shape, or only that of its text at `at` (body and place).
pub(super) fn look_of(s: &Elem, at: Option<(u32, BodyPos)>, shape: bool) -> Look {
    let mut l = Look::default();
    if shape && matches!(s.local(), "sp" | "cxnSp" | "pic") {
        l.shape = true;
        l.parts = s.child("spPr").into_iter().flat_map(|p| p.elems()).filter(|e| LOOK_PARTS.contains(&e.local())).cloned().collect();
        l.style = s.child("style").cloned();
    }
    let (body, pos) = at.unwrap_or_default();
    let body = if body == 0 { s.child("txBody") } else { s.find(body) };
    l.rpr = body.and_then(|b| text_edit::letters_at(b, pos)).cloned();
    l
}
impl Look {
    /// Without the alignment and the spacing of the paragraphs.
    pub(super) fn without_lines(&self) -> Look {
        Look { para: None, ..self.clone() }
    }
}
/// Puts a look on a shape.
pub(super) fn wear(a: &mut Tree, s: &mut Elem, l: &Look, pa: &str) {
    let line = s.is("cxnSp");
    if l.shape && matches!(s.local(), "sp" | "cxnSp" | "pic") {
        let pic = s.is("pic");
        if let Some(sp) = s.child_mut("spPr") {
            for k in LOOK_PARTS.iter().filter(|k| !(line || pic) || matches!(**k, "ln" | "effectLst" | "effectDag")) {
                // The ends of a line are its own.
                if *k == "ln" && line && !l.parts.iter().any(|p| p.is("ln")) {
                    continue;
                }
                sp.remove(k);
            }
            // Its picture goes too: a shape has a single fill.
            if !line && !pic {
                sp.remove("blipFill");
            }
            for p in &l.parts {
                if (line || pic) && !matches!(p.local(), "ln" | "effectLst" | "effectDag") {
                    continue;
                }
                let p = a.copy(p);
                insert(sp, p, SPPR_ORDER);
            }
        }
        if let Some(st) = &l.style {
            s.remove("style");
            let mut st = a.copy(st);
            st.name = if s.prefix().is_empty() { "style".into() } else { format!("{}:style", s.prefix()).into() };
            insert(s, st, SP_ORDER);
        } else if s.child("style").is_some() && !pic {
            // Without a style, what it did not say would come out as before.
            let missing: Vec<&str> = [("ln", "ln"), ("solidFill", "noFill")].iter().filter(|(k, _)| if *k == "ln" { !l.parts.iter().any(|p| p.is("ln")) } else { !l.parts.iter().any(|p| p.local().ends_with("Fill")) }).map(|m| m.1).collect();
            s.remove("style");
            if let Some(sp) = s.child_mut("spPr") {
                for m in missing.into_iter().filter(|m| !(line && *m == "noFill")) {
                    let n = if m == "ln" { a.from_text(&format!("<{pa}:ln><{pa}:noFill/></{pa}:ln>")) } else { a.new(&format!("{pa}:noFill")) };
                    insert(sp, n, SPPR_ORDER);
                }
            }
        }
    }
    if let Some(mut tx) = s.child("txBody").cloned() {
        let end = BodyPos { p: text_edit::para_count(&tx).saturating_sub(1), i: usize::MAX };
        Editor::paint_text(a, &mut tx, BodyPos::default(), end, l, pa, true);
        *s.child_mut("txBody").expect("txBody") = tx;
    }
}

/// How far a pasted shape goes from an identical one, in EMU: 12 pt.
const ASIDE: i64 = 152_400;

/// The most that a place changes on its way through points, in EMU.
const ROUNDING: u64 = 200;

/// The box that a shape says it has, in EMU.
pub(super) fn box_of(s: &Elem) -> Option<[i64; 4]> {
    let f = xfrm_of(s)?;
    let n = |e: &str, a: &str| f.child(e)?.attr(a)?.parse::<i64>().ok();
    Some([n("off", "x")?, n("off", "y")?, n("ext", "cx")?, n("ext", "cy")?])
}
/// What is pasted exactly over the same shapes goes a little aside, so that it can be seen. `inherited`: where
/// those that do not say it are.
pub(super) fn step_aside(x: &mut Tree, new: &[u32], inherited: &[[i64; 4]]) {
    let place = |s: &Elem| Some((s.local().to_string(), box_of(s)?));
    let Some(t) = scoped(x) else { return };
    let ours: std::collections::HashSet<u32> = new.iter().copied().collect();
    let (pasted, there): (Vec<&Elem>, Vec<&Elem>) = t.elems().filter(|e| xfrm_of(e).is_some()).partition(|e| ours.contains(&e.id));
    let there: std::collections::HashSet<_> = there.into_iter().filter_map(place).collect();
    let pasted: Vec<_> = pasted.into_iter().filter_map(place).collect();
    if pasted.is_empty() {
        return;
    }
    let same = |a: &[i64; 4], b: &[i64; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= ROUNDING);
    let taken = |d: i64| pasted.iter().all(|(k, [a, b, w, h])| {
        let at = [a.saturating_add(d), b.saturating_add(d), *w, *h];
        k == "sp" && inherited.iter().any(|b| same(&at, b)) || there.contains(&(k.clone(), at))
    });
    let d = (0..200).map(|k| k * ASIDE).find(|d| !taken(*d)).unwrap_or(0);
    if d == 0 {
        return;
    }
    for id in new {
        let Ok(s) = Editor::shape_mut(x, *id) else { continue };
        let kind = match s.local() {
            "graphicFrame" => None,
            "grpSp" => Some("grpSpPr"),
            _ => Some("spPr"),
        };
        let own = match kind {
            Some(k) => s.child_mut(k),
            None => Some(s),
        };
        let Some(off) = own.and_then(|p| p.child_mut("xfrm")).and_then(|f| f.child_mut("off")) else { continue };
        for a in ["x", "y"] {
            if let Some(v) = off.attr(a).and_then(|v| v.parse::<i64>().ok()) {
                off.set_attr(a, &v.saturating_add(d).to_string());
            }
        }
    }
}

impl Editor {
    /// Puts the objects of a slide one over another as `order` says, from the bottom to the top. What
    /// it does not name keeps its place.
    pub fn stack(&mut self, i: usize, order: &[u32]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let ranks: std::collections::HashMap<u32, usize> = order.iter().enumerate().map(|(k, id)| (*id, k)).collect();
            let rank = |c: &Child| match c {
                Child::E(f) => ranks.get(&f.id).copied(),
                _ => None,
            };
            let mut named: Vec<Option<Child>> = vec![None; order.len()];
            for c in &t.children {
                if let Some(k) = rank(c) {
                    named[k] = Some(c.clone());
                }
            }
            let mut named = named.into_iter().flatten();
            for c in t.children.iter_mut().filter(|c| rank(c).is_some()) {
                if let Some(n) = named.next() {
                    *c = n;
                }
            }
            Ok(())
        })
    }
    /// Copies of some shapes on the same slide, each one `d` further than the last and turned
    /// `turn` more. Returns those of the last copy.
    pub fn duplicate_shapes(&mut self, i: usize, shapes: &[(u32, [f32; 4], f32)], copies: usize, d: (f32, f32), turn: f32) -> R<Vec<u32>> {
        self.duplicate_series(i, shapes, Series { copies, step: d, turn, ..Default::default() })
    }
    /// The same, each copy also larger or smaller than the one before, and with a colour on the way
    /// from one to another.
    pub fn duplicate_series(&mut self, i: usize, shapes: &[(u32, [f32; 4], f32)], s: Series) -> R<Vec<u32>> {
        let boxes: Vec<(u32, [f32; 4])> = shapes.iter().map(|s| (s.0, s.1)).collect();
        let clip = self.copy(i, &boxes)?;
        // As pasted: those that are still there, in the same order.
        let found: Vec<&(u32, [f32; 4], f32)> = {
            let t = scoped(&self.xml(i)?.0).ok_or("diapositiva sin formas")?;
            let there: std::collections::HashSet<u32> = t.elems().map(|e| e.id).collect();
            shapes.iter().filter(|s| there.contains(&s.0)).collect()
        };
        // They grow as one: from the corner of all of them.
        let edge = |k: usize| (found.iter().map(|s| s.1[k]).fold(f32::MAX, f32::min), found.iter().map(|s| s.1[k] + s.1[k + 2]).fold(f32::MIN, f32::max));
        let sides = [edge(0), edge(1)];
        let copies = s.copies.clamp(1, 100);
        self.group(|e| {
            let mut ids = vec![];
            for k in 1..=copies {
                ids = e.paste_apart(i, &clip)?;
                let share = k as f32 / copies as f32;
                let k = k as f32;
                let (step, grow) = ([s.step.0, s.step.1], [s.grow.0, s.grow.1]);
                let one = |b: [f32; 4]| {
                    let mut b = b;
                    for a in 0..2 {
                        let (from, to) = sides[a];
                        let was = to - from;
                        // A line on one axis does not grow on the other, and nothing is turned over.
                        let by = if was > 0.01 { ((was + grow[a] * k).max(1f32.min(was)) / was).max(0.) } else { 1. };
                        b[a] = from + (b[a] - from) * by + step[a] * k;
                        b[a + 2] *= by;
                    }
                    b
                };
                let moved: Vec<(u32, [f32; 4])> = ids.iter().zip(&found).map(|(id, s)| (*id, one(s.1))).collect();
                e.put_boxes(i, &moved)?;
                if s.turn != 0. {
                    let turned: Vec<(u32, [f32; 4], f32)> = moved.iter().zip(&found).map(|(m, f)| (m.0, m.1, f.2 + s.turn * k)).collect();
                    e.turn(i, &turned)?;
                }
                if let Some((a, b)) = s.colors {
                    // A line has no fill, and a picture keeps what it shows through.
                    e.color_sites(i, &ids, &|s| (!s.is("pic")).then(|| s.is("cxnSp")), Some(mixed(a, b, share)))?;
                }
            }
            Ok(ids)
        })
    }
    /// The look of a shape, or only that of its text at `at` (body and place) while writing.
    pub fn pick_look(&mut self, i: usize, id: u32, at: Option<(u32, BodyPos)>, letter: Option<GlyphInfo>, para: Option<ParaInfo>) -> R<Look> {
        let mut s = self.xml(i)?.0.clone();
        let mut f = Self::shape_mut(&mut s, id)?.clone();
        let mut v = sites_mut(&mut f);
        let s = v.first_mut().ok_or("la forma ya no está")?;
        Ok(Look { letter, para, ..look_of(s, at, at.is_none()) })
    }
    /// Puts a look on whole shapes. What a shape cannot take (the fill of a line) is left out.
    pub fn put_look(&mut self, i: usize, ids: &[u32], l: &Look) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    wear(&mut x.0, s, l, &pa);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Puts the letter format of a look on a stretch of text; if whole paragraphs are chosen,
    /// their alignment and spacing too.
    pub fn put_look_on_text(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, l: &Look) -> R<u32> {
        self.text(i, shape, body, false, |a, t, p| {
            let whole = from.i == 0 && until.i >= text_edit::len(t, until.p);
            Self::paint_text(a, t, from, until, l, p, whole);
        })
        .map(|r| r.0)
    }
    fn paint_text(a: &mut Tree, tx: &mut Elem, from: BodyPos, until: BodyPos, l: &Look, pre: &str, paragraphs: bool) {
        if l.letter.is_some() || l.rpr.is_some() {
            text_edit::format_with(a, tx, from, until, pre, &mut |a, r| paint_letters(a, r, l, pre));
        }
        let Some(p) = l.para.as_ref().filter(|_| paragraphs) else { return };
        let some = |s: Spacing| Some(s);
        for f in [ParaFormat::Align(p.align), ParaFormat::Spacing { line: some(p.line), before: some(p.before), after: some(p.after) }] {
            text_edit::paragraphs_with(a, tx, from.p, until.p, f, &[], pre);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(e: &mut Editor) -> Vec<u32> {
        e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|s| s.id).collect()
    }
    /// The copy of a placeholder is a box of its own, with the letters, the bullets and the margins that
    /// it had from the layout and the master.
    #[test]
    fn the_copy_of_a_placeholder_looks_like_it() {
        let mut e = Editor::blank();
        e.new_slide(Some(0), 1).unwrap();
        let mut f = Fonts::default();
        let look = |e: &mut Editor, f: &mut Fonts, id: u32| {
            let (_, s) = e.draw_shape(1, id, f).unwrap();
            let t = s.text.unwrap();
            let signs = t.paragraphs.iter().map(|p| (p.level, p.align, p.bullet, p.left, p.indent, p.line, p.before)).collect::<Vec<_>>();
            let letters = t.checkpoints.iter().map(|h| (h.log.clone(), h.size, h.letter.clone(), (h.x - s.bbox[0]).round(), (h.y - s.bbox[1]).round())).collect::<Vec<_>>();
            (signs, letters, t.frame.insets, t.frame.anchor)
        };
        let ids: Vec<u32> = tree_of(&e.xml(1).unwrap().0.root).unwrap().elems().filter(|s| placeholder_of(s).is_some()).map(|s| s.id).collect();
        assert_eq!(ids.len(), 2);
        for id in ids {
            let (_, s) = e.draw_shape(1, id, &mut f).unwrap();
            let bbox = s.bbox;
            e.write(1, id, s.text.as_ref().unwrap().body, BodyPos::default(), BodyPos::default(), "Some words\nand more", &[]).unwrap();
            let was = look(&mut e, &mut f, id);
            let new = e.duplicate_shapes(1, &[(id, bbox, 0.)], 1, (0., 0.), 0.).unwrap();
            assert_eq!(look(&mut e, &mut f, new[0]), was);
        }
        // As it is saved: only one of each in the slide.
        let s = String::from_utf8(e.xml(1).unwrap().0.write()).unwrap();
        assert_eq!(s.matches("<p:ph").count(), 2);
    }
    #[test]
    fn a_stack_in_another_order() {
        let mut e = Editor::blank();
        let v: Vec<u32> = (0..4).map(|k| e.insert_shape(0, 0, [10. * k as f32, 0., 10., 10.]).unwrap()).collect();
        let base = order(&mut e);
        let n = base.len() - 4;
        assert_eq!(base[n..], v);
        e.stack(0, &[v[3], v[0], v[2], v[1]]).unwrap();
        assert_eq!(order(&mut e)[n..], [v[3], v[0], v[2], v[1]]);
        // What is not named stays where it was.
        e.stack(0, &[v[1], v[3]]).unwrap();
        assert_eq!(order(&mut e)[n..], [v[1], v[0], v[2], v[3]]);
    }
    #[test]
    fn copies_set_apart() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 50., 40.]).unwrap();
        let n = e.done.len();
        let last = e.duplicate_shapes(0, &[(a, [100., 100., 50., 40.], 0.)], 3, (20., 10.), 15.).unwrap();
        assert_eq!(e.done.len(), n + 1);
        let v = e.draw(0, &mut Fonts::default()).unwrap().1;
        let s = v.iter().find(|s| s.id == last[0]).unwrap();
        assert!((s.bbox[0] - 160.).abs() < 0.01 && (s.bbox[1] - 130.).abs() < 0.01 && (s.rotation - 45.).abs() < 0.01);
        let count = v.len();
        e.undo(false);
        assert_eq!(order(&mut e).len(), count - 3);
    }
    #[test]
    fn copies_that_grow_and_change_colour() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 50., 40.]).unwrap();
        let b = e.insert_shape(0, 0, [150., 100., 50., 40.]).unwrap();
        let u = [None, None];
        let c = e.insert_line(0, (100., 200.), (200., 200.), ["none", "none"], u).unwrap();
        let v = [(a, [100., 100., 50., 40.], 0.), (b, [150., 100., 50., 40.], 0.), (c, [100., 200., 100., 0.], 0.)];
        let n = e.done.len();
        let s = Series { copies: 4, step: (10., 0.), grow: (20., -30.), colors: Some((0xFF0000, 0x0000FF)), ..Default::default() };
        let last = e.duplicate_series(0, &v, s).unwrap();
        assert_eq!(e.done.len(), n + 1);
        let now = e.draw(0, &mut Fonts::default()).unwrap().1;
        let at = |k: usize| now.iter().find(|s| s.id == last[k]).unwrap().bbox;
        // 100 wide in all, and 180 the last one: they are still side by side.
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.05);
        assert!(near(at(0), [140., 100., 90., 0.4]) && near(at(1), [230., 100., 90., 0.4]), "{:?} {:?}", at(0), at(1));
        assert!(near(at(2), [140., 101., 180., 0.]), "{:?}", at(2));
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        for c in ["BF0040", "800080", "4000BF", "0000FF"] {
            assert_eq!(s.matches(&format!("val=\"{c}\"")).count(), 3, "{c}");
        }
        e.undo(false);
        assert_eq!(order(&mut e).len(), now.len() - 12);
        assert_eq!((mixed(0, 0xFFFFFF, 0.5), mixed(0x102030, 0x102030, 0.3)), (0x808080, 0x102030));
    }
    #[test]
    fn pictures_keep_their_background_in_coloured_copies() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 50., 40.]).unwrap();
        let png = e.insert_image(0, b"\x89PNG\r\n\x1a\n".to_vec(), "png", 50, 40).unwrap();
        let v = [(a, [100., 100., 50., 40.], 0.), (png, [200., 100., 50., 40.], 0.)];
        let s = Series { copies: 1, colors: Some((0, 0x123456)), ..Default::default() };
        e.duplicate_series(0, &v, s).unwrap();
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert_eq!((s.matches("val=\"123456\"").count(), s.matches("<p:pic>").count()), (1, 2), "{s}");
    }
    #[test]
    fn copied_connectors_join_the_copies() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 50., 40.]).unwrap();
        let b = e.insert_shape(0, 0, [300., 100., 50., 40.]).unwrap();
        let u = |shape| Some(Union { shape, position: 3 });
        let c = e.insert_line(0, (150., 120.), (300., 120.), ["none", "none"], [u(a), u(b)]).unwrap();
        let box_of = |e: &mut Editor, id| e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().bbox;
        let cb = box_of(&mut e, c);
        let new = e.duplicate_shapes(0, &[(a, [100., 100., 50., 40.], 0.), (b, [300., 100., 50., 40.], 0.), (c, cb, 0.)], 1, (0., 200.), 0.).unwrap();
        assert!((box_of(&mut e, new[2])[1] - cb[1] - 200.).abs() < 0.5);
        assert_eq!(e.joins(0, new[2]).map(|j| j.map(|j| j.shape)), [Some(new[0]), Some(new[1])]);
    }
    #[test]
    fn painter_on_shapes_and_text() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let a = e.insert_shape(0, 0, [100., 100., 50., 40.]).unwrap();
        let b = e.insert_text_box(0, [200., 100., 200., 40.]).unwrap();
        e.set_color(0, &[a], false, Some(0x123456)).unwrap();
        let body = |e: &mut Editor, f: &mut Fonts, id| e.draw(0, f).unwrap().1.iter().find(|s| s.id == id).unwrap().text.clone().unwrap();
        let t = body(&mut e, &mut f, a);
        e.write(0, a, t.body, BodyPos::default(), BodyPos::default(), "modelo", &[TextFormat::Bold(true), TextFormat::Size(30.)]).unwrap();
        let t2 = body(&mut e, &mut f, b);
        e.write(0, b, t2.body, BodyPos::default(), BodyPos::default(), "otro texto", &[]).unwrap();
        let t = body(&mut e, &mut f, a);
        let l = e.pick_look(0, a, None, Some(t.checkpoints[0].letter.clone()), Some(t.paragraphs[0].clone())).unwrap();
        e.put_look(0, &[b], &l).unwrap();
        let t2 = body(&mut e, &mut f, b);
        let g = &t2.checkpoints[0].letter;
        assert_eq!((g.bold, g.size, g.color, t2.paragraphs[0].align), (true, 30., t.checkpoints[0].letter.color, 1));
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert_eq!(s.matches("<a:solidFill><a:srgbClr val=\"123456\"/></a:solidFill>").count(), 2);
        // Only on a word of another text.
        e.undo(false);
        let l = e.pick_look(0, a, Some((t.body, BodyPos::default())), Some(t.checkpoints[0].letter.clone()), None).unwrap();
        e.put_look_on_text(0, b, t2.body, BodyPos { p: 0, i: 5 }, BodyPos { p: 0, i: 10 }, &l).unwrap();
        let t2 = body(&mut e, &mut f, b);
        let bold: Vec<bool> = t2.checkpoints.iter().map(|c| c.letter.bold).collect();
        assert_eq!(bold, [false, true]);
    }
}
