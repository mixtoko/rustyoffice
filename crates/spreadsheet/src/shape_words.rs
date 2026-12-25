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
/// Those, and the ones of a SmartArt, that are only read.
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
    /// Writes over pieces of the texts of the shapes of a sheet, as one step, and gives them a look; with
    /// `keep`, only the look.
    pub fn replace_in_shapes(&mut self, l: &mut Workbook, i: usize, v: &[(InShape, String)], keep: bool, look: &[TextFormat]) -> R<()> {
        let mut by_object: BTreeMap<usize, BTreeMap<usize, Vec<&(InShape, String)>>> = BTreeMap::new();
        for x in v.iter().filter(|x| x.0.sheet == i) {
            by_object.entry(x.0.object).or_default().entry(x.0.member).or_default().push(x);
        }
        if by_object.is_empty() {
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
                let items: Vec<usize> = by_object.keys().copied().collect();
                s.read_those_again(l, i, &items)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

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
