//! What is pasted into a slide whose own placeholder for it is still empty goes in that one, instead of over it.
use super::*;

/// What a program works out is not filled in.
fn automatic(kind: &str) -> bool {
    matches!(kind, "dt" | "ftr" | "sldNum" | "hdr")
}
/// The part that a text plays: the title, or the content.
fn part_of(kind: &str) -> Option<&'static str> {
    match kind {
        "title" | "ctrTitle" => Some("title"),
        "body" | "obj" | "subTitle" => Some("body"),
        _ => None,
    }
}
fn says_something(s: &Elem) -> bool {
    s.child("txBody").is_some_and(|t| text_edit::lengths(t).any(|n| n > 0))
}
/// Whether something with that placeholder can go in one of another kind.
fn fits(s: &Elem, from: &str, to: &str) -> bool {
    match s.local() {
        "sp" => says_something(s) && part_of(from).is_some_and(|p| part_of(to) == Some(p)),
        "graphicFrame" | "pic" => !automatic(from) && (to == "obj" || to == from && part_of(to).is_none()),
        _ => false,
    }
}
/// The empty placeholder of the slide where each of these shapes goes, if there is one: the place of the
/// placeholder among what the slide has.
pub(super) fn places(root: &Elem, shapes: &[Elem]) -> Vec<Option<usize>> {
    let none = || vec![None; shapes.len()];
    if !shapes.iter().any(|s| placeholder_of(s).is_some()) {
        return none();
    }
    let Some(t) = tree_of(root) else { return none() };
    let mut empty: Vec<(usize, (String, Option<String>))> = t.children.iter().enumerate().filter_map(|(k, h)| match h {
        Child::E(e) if e.is("sp") && !says_something(e) => Some((k, placeholder_of(e).filter(|p| !automatic(&p.0))?)),
        _ => None,
    }).collect();
    shapes.iter().map(|s| {
        let own = placeholder_of(s)?;
        let near = |p: &(String, Option<String>)| if *p == own { 0 } else if p.0 == own.0 { 1 } else { 2 };
        let k = (0..empty.len()).filter(|k| fits(s, &own.0, &empty[*k].1 .0)).min_by_key(|k| near(&empty[*k].1))?;
        Some(empty.remove(k).0)
    }).collect()
}
/// Makes a shape the one of that empty placeholder: with its name, its number and, if it is a text, its place.
pub(super) fn settle(c: &mut Elem, empty: &Elem) {
    let nv = |e: &Elem| e.elems().find(|h| h.local().starts_with("nv")).cloned();
    let Some(from) = nv(empty) else { return };
    let ph = from.child("nvPr").and_then(|n| n.child("ph")).cloned();
    if let Some(to) = c.elems_mut().find(|h| h.local().starts_with("nv")) {
        if let (Some(old), Some(new)) = (to.child_mut("nvPr").and_then(|n| n.child_mut("ph")), ph) {
            *old = new;
        }
        if let (Some(own), Some(its)) = (to.child_mut("cNvPr"), from.child("cNvPr")) {
            for k in ["id", "name"] {
                if let Some(v) = its.attr(k) {
                    own.set_attr(k, &v);
                }
            }
        }
    }
    if c.is("sp") {
        if let Some(sp) = c.child_mut("spPr") {
            sp.remove("xfrm");
            if let Some(x) = xfrm_of(empty) {
                insert(sp, x.clone(), SPPR_ORDER);
            }
        }
    }
}

impl Editor {
    /// Whether a shape of a slide is a picture or a video that is not in a placeholder.
    pub fn loose_picture(&mut self, i: usize, shape: u32) -> bool {
        let Ok(x) = self.xml(i) else { return false };
        let sound = |e: &Elem| e.elems().find_map(|h| h.child("nvPr")).is_some_and(|n| n.child("audioFile").is_some());
        x.0.root.find(shape).is_some_and(|e| e.is("pic") && placeholder_of(e).is_none() && !sound(e))
    }
    /// Where the shapes of a slide that do not say their own place are, as it is copied.
    pub(super) fn inherited_places(&mut self, i: usize) -> Vec<[i64; 4]> {
        if i >= MASTER {
            return vec![];
        }
        let without: Vec<Elem> = match self.xml(i).ok().and_then(|x| tree_of(&x.0.root)) {
            Some(t) => t.elems().filter(|e| e.is("sp") && xfrm_of(e).is_none() && placeholder_of(e).is_some()).cloned().collect(),
            None => return vec![],
        };
        if without.is_empty() {
            return vec![];
        }
        let Some(above) = self.around_texts(i) else { return vec![] };
        without.iter().filter_map(|s| above.models(s).into_iter().find_map(|m| arrange::box_of(m))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::Fonts;

    type Seen = Vec<(u32, Option<String>, [f32; 4], String)>;
    fn seen(e: &mut Editor, i: usize) -> Seen {
        let v = e.draw(i, &mut Fonts::default()).unwrap().1;
        v.iter().map(|f| {
            let text = f.text.as_ref().map_or(String::new(), |t| e.text_between(i, t.body, BodyPos::default(), BodyPos { p: 99, i: 0 }));
            (f.id, f.placeholder.clone(), f.bbox, text)
        }).collect()
    }
    fn say(e: &mut Editor, i: usize, k: usize, s: &str) {
        let v = e.draw(i, &mut Fonts::default()).unwrap().1;
        let (shape, body) = (v[k].id, v[k].text.as_ref().unwrap().body);
        e.write(i, shape, body, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    fn copied(e: &mut Editor, i: usize, k: &[usize]) -> Clip {
        let v = seen(e, i);
        let s: Vec<_> = k.iter().map(|k| (v[*k].0, v[*k].2)).collect();
        e.copy(i, &s).unwrap()
    }
    /// A title and a content with text, and after them a slide of the same layout with nothing.
    fn deck() -> Editor {
        let mut e = Editor::blank();
        for i in 0..2 {
            e.new_slide(Some(i), 1).unwrap();
        }
        say(&mut e, 1, 0, "Trip");
        say(&mut e, 1, 1, "One\nTwo");
        e
    }

    #[test]
    fn what_is_pasted_fills_the_empty_placeholder() {
        let mut e = deck();
        let clip = copied(&mut e, 1, &[0, 1]);
        let (from, was) = (seen(&mut e, 1), seen(&mut e, 2));
        assert_eq!((from.len(), was.len()), (2, 2));
        let ids = e.paste(2, &clip).unwrap();
        let now = seen(&mut e, 2);
        let of = |v: &Seen| v.iter().map(|x| (x.1.clone(), x.2, x.3.clone())).collect::<Vec<_>>();
        assert_eq!(of(&now), of(&from));
        assert_eq!(ids, now.iter().map(|x| x.0).collect::<Vec<_>>());
        // It takes its place from the layout, as the one that was there.
        let b = e.bytes().unwrap();
        testdir::package::check("pasted in placeholders", &b);
        let x = String::from_utf8(Package::from_bytes(b).unwrap().part("ppt/slides/slide3.xml").unwrap()).unwrap();
        // (The one that is there is that of the slide.)
        assert!(x.matches("<a:off").count() == 1 && x.contains("Trip"), "{x}");
        // One step, and back.
        assert!(e.undo(false));
        assert_eq!(seen(&mut e, 2), was);
        assert!(e.undo(true));
        assert_eq!(of(&seen(&mut e, 2)), of(&from));
        // With text in them already, they stay and the copy goes aside, where it is seen.
        e.paste(2, &clip).unwrap();
        let v = seen(&mut e, 2);
        assert_eq!(v.len(), 4);
        assert!(v[2].1.is_none() && (v[2].2[0] - v[0].2[0] - 12.).abs() < 0.1 && (v[2].2[1] - v[0].2[1] - 12.).abs() < 0.1, "{v:?}");
    }
    #[test]
    fn over_itself_it_goes_aside_the_first_time() {
        let mut e = deck();
        let clip = copied(&mut e, 1, &[0]);
        for k in 1..4 {
            e.paste(1, &clip).unwrap();
            let v = seen(&mut e, 1);
            assert!((v.last().unwrap().2[0] - v[0].2[0] - 12. * k as f32).abs() < 0.1, "{v:?}");
        }
        // A copy in the same slide is a copy, also with something empty in it.
        let mut e = deck();
        say(&mut e, 2, 0, "Title");
        let v = seen(&mut e, 2);
        e.duplicate_shapes(2, &[(v[0].0, v[0].2, 0.)], 1, (5., 5.), 0.).unwrap();
        assert_eq!(seen(&mut e, 2).len(), 3);
    }
    #[test]
    fn only_what_fits_in_it() {
        // A title does not go in a content, nor the other way round; what is empty fills nothing.
        let mut e = deck();
        say(&mut e, 2, 0, "Other");
        let clip = copied(&mut e, 1, &[0]);
        e.paste(2, &clip).unwrap();
        let v = seen(&mut e, 2);
        assert!(v.len() == 3 && v[1].3.trim().is_empty(), "{v:?}");
        let mut e = deck();
        let clip = copied(&mut e, 2, &[1]);
        e.paste(2, &clip).unwrap();
        assert_eq!(seen(&mut e, 2).len(), 3);
        // A loose shape stays loose.
        let mut e = deck();
        let r = e.insert_shape(1, 0, [10., 10., 50., 50.]).unwrap();
        let clip = e.copy(1, &[(r, [10., 10., 50., 50.])]).unwrap();
        e.paste(2, &clip).unwrap();
        assert_eq!(seen(&mut e, 2).len(), 3);
        // And in another presentation it is the same.
        let mut e = deck();
        let clip = copied(&mut e, 1, &[1]);
        let b = e.clip_bytes(1, &clip).unwrap();
        let mut o = deck();
        o.paste_bytes(2, &b).unwrap();
        let v = seen(&mut o, 2);
        assert!(v.len() == 2 && v[1].3 == "One\nTwo", "{v:?}");
    }
}
