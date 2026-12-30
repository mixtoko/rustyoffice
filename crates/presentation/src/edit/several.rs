//! What is asked for several slides at a time, as one step to undo, and slides put back as their
//! layout says.
use super::*;

/// What a run keeps when its look is taken away: its language and its links.
fn plain_run(r: &mut Elem) {
    let extra: Vec<String> = r.list().into_iter().map(|a| a.0.to_string()).filter(|n| !matches!(n.as_str(), "lang" | "altLang") && !n.starts_with("xmlns")).collect();
    extra.iter().for_each(|n| r.remove_attr(n));
    r.children.retain(|c| matches!(c, Child::E(e) if e.is("hlinkClick") || e.is("hlinkMouseOver")));
}
/// A shape of a slide with only what it says, and the place and look of its placeholder.
fn plain_shape(s: &mut Elem) {
    if let Some(pr) = s.child_mut("spPr") {
        pr.children.clear();
        pr.remove_attr("bwMode");
    }
    s.remove("style");
    let Some(body) = s.child_mut("txBody") else { return };
    for e in body.elems_mut() {
        if e.is("bodyPr") {
            let names: Vec<String> = e.list().into_iter().map(|a| a.0.to_string()).filter(|n| !n.starts_with("xmlns")).collect();
            names.iter().for_each(|n| e.remove_attr(n));
            e.children.clear();
        } else if e.is("lstStyle") {
            e.children.clear();
        } else if e.is("p") {
            for x in e.elems_mut() {
                if x.is("pPr") {
                    let names: Vec<String> = x.list().into_iter().map(|a| a.0.to_string()).filter(|n| !matches!(n.as_str(), "lvl" | "rtl") && !n.starts_with("xmlns")).collect();
                    names.iter().for_each(|n| x.remove_attr(n));
                    x.children.clear();
                } else if x.is("endParaRPr") {
                    plain_run(x);
                } else if matches!(x.local(), "r" | "br" | "fld") {
                    if let Some(r) = x.child_mut("rPr") {
                        plain_run(r);
                    }
                }
            }
        }
    }
}

impl Editor {
    /// Gives an effect to these shapes, or takes away all they have. The text of a placeholder with
    /// several paragraphs comes or goes one by one, unless it already had an effect.
    pub fn animate(&mut self, i: usize, ids: &[u32], effect: Option<(crate::animation::Effect, bool)>) -> R<()> {
        self.group(|e| {
            let had: Vec<u32> = e.animation_list(i).iter().filter_map(|x| x.shape).collect();
            e.set_effect(i, ids, effect)?;
            let Some((kind, _)) = effect.filter(|x| !x.0.emphasis() && !x.0.moves()) else { return Ok(()) };
            for id in ids.iter().filter(|id| !had.contains(id)) {
                let body = e.xml(i)?.0.root.find(*id).and_then(placeholder_of).is_some_and(|p| matches!(p.0.as_str(), "body" | "obj"));
                if body && e.by_paragraphs(i, *id) == Some(false) {
                    if let Some(k) = e.animation_list(i).iter().rposition(|x| x.shape == Some(*id) && x.effect == Some(kind)) {
                        e.set_text_build(i, k, Some(1))?;
                    }
                }
            }
            Ok(())
        })
    }
    /// The same layout for all of them.
    pub fn change_layouts(&mut self, slides: &[usize], k: usize, f: &mut Fonts) -> R<()> {
        self.group(|e| slides.iter().try_for_each(|i| {
            e.change_layout(*i, k)?;
            e.refit_placeholders(*i, f)
        }))
    }
    /// In another place, or with letters of another size, what is written has to fit again.
    pub(super) fn refit_placeholders(&mut self, i: usize, f: &mut Fonts) -> R<()> {
        let t = tree_mut(&mut self.touch(i)?.0.root).ok_or("diapositiva sin formas")?;
        let ids: Vec<u32> = t.elems().filter(|s| s.is("sp") && placeholder_of(s).is_some_and(|p| !matches!(p.0.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))).map(|s| s.id).collect();
        ids.into_iter().try_for_each(|id| self.refit(i, id, f).map(|_| ()))
    }
    /// The same background for all of them, with its picture once.
    pub fn set_backgrounds(&mut self, slides: &[usize], f: Background) -> R<()> {
        let Some((first, rest)) = slides.split_first() else { return Ok(()) };
        self.group(|e| {
            e.set_background(*first, f)?;
            for i in rest {
                let before = e.colors_behind(*i);
                e.copy_background(*first, *i)?;
                e.keep_legible(*i, &before)?;
            }
            Ok(())
        })
    }
    /// Puts the placeholders of some slides back: the place, the size and the look that their layout
    /// says, and those that were deleted. What is written stays, with its levels and its links.
    pub fn reset_slides(&mut self, slides: &[usize], f: &mut Fonts) -> R<()> {
        self.group(|e| {
            for &i in slides {
                let k = e.layout_of(i).ok_or("la diapositiva no tiene diseño")?;
                e.make(None, |e| {
                    let t = tree_mut(&mut e.touch(i)?.0.root).ok_or("diapositiva sin formas")?;
                    for s in t.elems_mut().filter(|s| s.is("sp")) {
                        if placeholder_of(s).is_some_and(|p| !matches!(p.0.as_str(), "dt" | "ftr" | "sldNum" | "hdr")) {
                            plain_shape(s);
                        }
                    }
                    Ok(())
                })?;
                e.change_layout(i, k)?;
                e.refit_placeholders(i, f)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one point.
    const PNG: [u8; 67] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

    fn four() -> Editor {
        let mut e = Editor::blank();
        for i in 0..3 {
            e.new_slide(Some(i), 1).unwrap();
        }
        e
    }
    fn xml(e: &mut Editor, i: usize) -> String {
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        String::from_utf8(q.part(&format!("ppt/slides/slide{}.xml", i + 1)).unwrap()).unwrap()
    }

    #[test]
    fn a_layout_and_a_background_for_several() {
        let mut e = four();
        e.change_layouts(&[1, 3], 3, &mut Fonts::default()).unwrap();
        assert_eq!([1, 2, 3].map(|i| e.layout_of(i)), [Some(3), Some(1), Some(3)]);
        assert!(e.undo(false));
        assert_eq!([1, 2, 3].map(|i| e.layout_of(i)), [Some(1); 3], "one step");
        let png = PNG.to_vec();
        e.set_backgrounds(&[0, 2, 3], Background::Image(png, "png".into())).unwrap();
        assert_eq!([0, 1, 2, 3].map(|i| e.has_background(i)), [true, false, true, true]);
        let q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert_eq!(q.names().filter(|n| n.contains("media/")).count(), 1, "the picture goes once");
        e.set_backgrounds(&[0, 2, 3], Background::Color(0x101010)).unwrap();
        assert_eq!([0, 1, 2, 3].map(|i| e.background_color(i)), [Some(0x101010), None, Some(0x101010), Some(0x101010)]);
        assert!(e.undo(false));
        assert_eq!(e.background_color(3), None);
    }

    #[test]
    fn a_slide_as_its_layout_says() {
        let mut e = four();
        let mut f = Fonts::default();
        let id = |e: &mut Editor, f: &mut Fonts, kind: &str| e.draw(1, f).unwrap().1.iter().find(|s| s.placeholder.as_deref() == Some(kind)).map(|s| (s.id, s.bbox, s.text.as_ref().map(|t| t.body)));
        let (title, place, body) = id(&mut e, &mut f, "title").unwrap();
        let at = BodyPos::default();
        let body = e.write(1, title, body.unwrap(), at, at, "Un título", &[]).unwrap().0;
        e.set_boxes(1, &[(title, [10., 10., 100., 40.])]).unwrap();
        e.set_color(1, &[title], false, Some(0xFF0000)).unwrap();
        let end = e.text_end(1, body);
        e.format_value(1, title, body, at, end, &TextFormat::Bold(true)).unwrap();
        let text = e.draw(1, &mut f).unwrap().1.iter().find(|s| s.id != title).unwrap().id;
        e.delete_shapes(1, &[text]).unwrap();
        let before = xml(&mut e, 1);
        assert!(before.contains("b=\"1\"") && before.contains("FF0000"), "{before}");
        e.reset_slides(&[1, 2], &mut f).unwrap();
        let x = xml(&mut e, 1);
        assert!(x.contains("Un título") && x.contains("lang=") && !x.contains("b=\"1\"") && !x.contains("FF0000") && !x.contains("a:xfrm><a:off x=\"1"), "{x}");
        assert_eq!(id(&mut e, &mut f, "title").unwrap().1, place);
        assert_eq!(e.draw(1, &mut f).unwrap().1.len(), 2, "the deleted one is back");
        assert!(e.undo(false));
        assert_eq!(xml(&mut e, 1), before, "one step");
    }

    /// A text that had been made smaller to fit went out of its box, and with another size when it was opened again.
    #[test]
    fn what_is_put_back_fits_again() {
        let (mut e, mut f) = (four(), Fonts::default());
        let text = |e: &mut Editor, f: &mut Fonts| e.draw(1, f).unwrap().1.pop().unwrap();
        let s = text(&mut e, &mut f);
        let at = BodyPos::default();
        let body = e.write(1, s.id, s.text.unwrap().body, at, at, &["Several words for a line"; 12].join("\n"), &[]).unwrap().0;
        assert!(e.refit(1, s.id, &mut f).unwrap() && body > 0);
        for reset in [true, false] {
            let before = xml(&mut e, 1);
            if reset { e.reset_slides(&[1], &mut f) } else { e.change_layouts(&[1], 0, &mut f) }.unwrap();
            let t = text(&mut e, &mut f).text.unwrap();
            assert!(t.scale < 1. && t.height <= t.bbox[3] + 0.5, "{reset}: {} {} {:?}", t.scale, t.height, t.bbox);
            assert!(e.undo(false));
            assert_eq!(xml(&mut e, 1), before, "one step");
        }
    }
}
