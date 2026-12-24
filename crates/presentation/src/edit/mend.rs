//! Slides that 0.3.0 to 0.7.0 left out of order: the first animation of a slide whose transition is
//! in an `mc:AlternateContent` (any that does not last 500, 750 or 1000 ms) was written before it, and the
//! schema asks for it after. They are put right on being read to be changed and on saving.
use super::{Editor, R};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;

/// What is said of a presentation that would be mended on saving.
pub const DAMAGED: &str = "este archivo lo escribió una versión anterior y puede que otros programas no lo abran: guárdalo para repararlo";

/// Whether the animations of a slide are before its transition.
pub(crate) fn out_of_order(sld: &Node) -> bool {
    let Some(t) = sld.children.iter().position(|h| h.is("timing")) else { return false };
    sld.children[t..].iter().any(|h| h.is("transition") || h.is("AlternateContent") && h.children.iter().any(|c| c.child("transition").is_some()))
}

/// Puts the animations after the transition. `true` if they were not.
pub(super) fn put_in_order(sld: &mut Elem) -> bool {
    let at = |f: &dyn Fn(&Elem) -> bool, last: bool| {
        let mut v = sld.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if f(e))).map(|x| x.0);
        if last { v.next_back() } else { v.next() }
    };
    let (Some(t), Some(l)) = (at(&|e| e.is("timing"), false), at(&crate::transition::holds, true)) else { return false };
    if t > l {
        return false;
    }
    let e = sld.children.remove(t);
    sld.children.insert(l, e);
    true
}

impl Editor {
    /// Reads the slides that have to be mended, for them to be written as they should be.
    pub(super) fn load_out_of_order(&mut self) -> R<()> {
        let list = self.out_of_order.clone();
        let list = list.get_or_init(|| {
            let mut v = vec![];
            for p in &self.originals {
                let Ok(b) = self.q.part(p) else { continue };
                // Looking at the text is enough for nearly all.
                let sign = std::str::from_utf8(&b).map_or(true, |s| s.rfind(":timing>").is_some_and(|t| s[t..].contains("transition")));
                if sign && Tree::read(&b).is_ok_and(|mut a| put_in_order(&mut a.root)) {
                    v.push(p.clone());
                }
            }
            v
        });
        for i in 0..if list.is_empty() { 0 } else { self.num() } {
            if self.d(i).is_some_and(|d| d.x.is_none() && list.contains(&d.part)) {
                self.load(i)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::Effect;
    use crate::transition::{Direction, Kind, Transition};
    use ooxml::Package;

    const PART: &str = "ppt/slides/slide1.xml";
    fn text(b: &[u8], part: &str) -> String {
        String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(part).unwrap()).unwrap()
    }
    fn in_order(s: &str) -> bool {
        s.rfind("</mc:AlternateContent>").unwrap() < s.find("<p:timing>").unwrap() && s.matches("<p:timing>").count() == 1
    }
    /// With the transition of the menu (700 ms) and then an animation, in two slides alike.
    fn animated() -> Vec<u8> {
        let mut e = Editor::blank();
        e.set_transition(0, Transition { kind: Kind::Push, dir: Direction::Left, ms: 700 }).unwrap();
        let id = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        e.set_effect(0, &[id], Some((Effect::Appear, false))).unwrap();
        e.duplicate_slides(&[0]).unwrap();
        e.bytes().unwrap()
    }
    /// As 0.7.0 wrote it: the animations before the transition.
    fn damaged() -> Vec<u8> {
        let mut q = Package::from_bytes(animated()).unwrap();
        for p in [PART, "ppt/slides/slide2.xml"] {
            let s = String::from_utf8(q.part(p).unwrap()).unwrap();
            let (a, b) = (s.find("<mc:AlternateContent").unwrap(), s.find("<p:timing>").unwrap());
            let end = b + s[b..].find("</p:timing>").unwrap() + "</p:timing>".len();
            q.set(p, format!("{}{}{}{}", &s[..a], &s[b..end], &s[a..b], &s[end..]).into_bytes());
        }
        q.write().unwrap()
    }

    #[test]
    fn an_animation_goes_after_the_transition() {
        assert!(in_order(&text(&animated(), PART)));
    }

    #[test]
    fn what_was_saved_out_of_order_is_mended() {
        let (good, bad) = (animated(), damaged());
        assert!(!in_order(&text(&bad, PART)));
        let read = |b: &[u8]| crate::read(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut Default::default(), &mut |_| {}).unwrap();
        assert_eq!(read(&bad).warnings.first().map(String::as_str), Some(DAMAGED));
        assert!(!read(&good).warnings.iter().any(|a| a == DAMAGED));
        // Without touching it, after changing only the other slide, and after undoing it.
        let mut e = Editor::new(bad.clone()).unwrap();
        for step in 0..3 {
            match step {
                1 => e.set_transition(1, Transition { kind: Kind::Wipe, dir: Direction::Left, ms: 700 }).unwrap(),
                2 => assert!(e.undo(false)),
                _ => {}
            }
            let b = e.bytes().unwrap();
            assert_eq!(text(&b, PART), text(&good, PART), "{step}");
            assert!(in_order(&text(&b, "ppt/slides/slide2.xml")), "{step}");
            assert!(read(&b).warnings.iter().all(|a| a != DAMAGED));
        }
        // One that is well is left as it is.
        let mut e = Editor::new(good.clone()).unwrap();
        e.bytes().unwrap();
        assert!((0..2).all(|i| e.d(i).unwrap().x.is_none()));
    }
}
