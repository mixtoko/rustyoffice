//! Expanding a slide: another one for each of its topics.
use super::*;

/// The paragraphs of a text shape.
fn paras(root: &Elem, shape: u32) -> impl Iterator<Item = &Elem> {
    root.find(shape).and_then(|f| f.child("txBody")).into_iter().flat_map(|t| t.elems()).filter(|e| e.is("p"))
}
/// Puts in `p` the letters of `model`, with their look. In a title their size is that of titles.
fn put_letters(a: &mut Tree, p: &mut Elem, model: &Elem, title: bool) {
    p.children.retain(|c| matches!(c, Child::E(e) if e.is("pPr")));
    for e in model.elems().filter(|e| !e.is("pPr")) {
        let mut e = a.copy(e);
        if title {
            e.walk_mut(&mut |x| {
                if matches!(x.local(), "rPr" | "endParaRPr") {
                    x.remove_attr("sz");
                }
            });
        }
        p.children.push(Child::E(e));
    }
}

impl Editor {
    /// After slide `i`, one for each paragraph of the first level of its text, which is its title;
    /// the paragraphs under it are its text, one level up. Returns how many.
    pub fn expand_slide(&mut self, i: usize, f: &mut Fonts) -> R<usize> {
        let body = self.outline(i).body.unwrap_or_default();
        let mut topics: Vec<(String, Vec<(u8, String)>)> = vec![];
        let rels = self.rels(i)?;
        let x = &self.xml(i)?.0;
        let pa = x.root.namespace(A);
        let models: Vec<Elem> = outline::shapes(&x.root).1.into_iter().flat_map(|b| paras(&x.root, b)).filter(|p| !outline::shown(p).1.trim().is_empty()).cloned().collect();
        for (level, text) in body.into_iter().filter(|p| !p.1.trim().is_empty()) {
            match topics.last_mut() {
                Some(t) if level > 0 => t.1.push((level - 1, text)),
                _ => topics.push((text, vec![])),
            }
        }
        if topics.is_empty() {
            return Err("esta diapositiva no tiene un texto que repartir".into());
        }
        let k = self.layout_with(&["title", "obj"]);
        let n = topics.len();
        self.group(|e| {
            let mut models = models.iter();
            for (j, (title, body)) in topics.into_iter().enumerate() {
                let at = e.new_slide(Some(i + j), k)?;
                let models: Vec<&Elem> = models.by_ref().take(1 + body.len()).collect();
                let body = (!body.is_empty()).then_some(body);
                e.set_outline(at, &OutlineSlide { title: Some(title), body }, false)?;
                e.letters_of(at, &models, &pa, &rels)?;
                e.refit_placeholders(at, f)?;
            }
            Ok(n)
        })
    }
    /// The title and the lines of slide `i` look like the paragraphs they come from.
    fn letters_of(&mut self, i: usize, models: &[&Elem], pa: &Option<String>, rels: &Relationships) -> R<()> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.make(None, |e| {
            let x = e.touch(i)?;
            if x.0.root.namespace(A) != *pa {
                return Ok(());
            }
            let (title, body) = outline::shapes(&x.0.root);
            let places: Vec<u32> = [title, body].into_iter().flatten().flat_map(|f| paras(&x.0.root, f).filter(|p| !outline::shown(p).1.trim().is_empty()).map(|p| p.id).collect::<Vec<_>>()).collect();
            if places.len() != models.len() {
                return Ok(());
            }
            let rp = prefix(&mut x.0.root, RNS, "r");
            let rid = format!("{rp}:id");
            for (k, (id, model)) in places.into_iter().zip(models).enumerate() {
                let Some(mut p) = x.0.root.find(id).cloned() else { continue };
                put_letters(&mut x.0, &mut p, model, k == 0);
                // Links point through the relationships of each slide.
                p.walk_mut(&mut |l| {
                    if let Some(r) = l.attr(&rid).and_then(|v| rels.get(&v)) {
                        let new = add_rel(&mut x.1, dir_of(&part), &r.kind, &r.target, r.external);
                        l.set_attr(&rid, &new);
                    }
                });
                if let Some(at) = x.0.root.find_mut(id) {
                    *at = p;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_for_each_topic() {
        let mut e = Editor::blank();
        let k = e.layout_with(&["title", "obj"]);
        let i = e.new_slide(Some(0), k).unwrap();
        assert!(e.expand_slide(i, &mut Fonts::default()).is_err());
        let line = |l: u8, t: &str| (l, t.to_string());
        let o = OutlineSlide { title: Some("All".into()), body: Some(vec![line(0, "One"), line(1, "a"), line(2, "b"), line(0, "Two"), line(0, "Three"), line(1, "c")]) };
        e.set_outline(i, &o, false).unwrap();
        e.new_slide(Some(i), k).unwrap();
        assert_eq!((e.expand_slide(i, &mut Fonts::default()).unwrap(), e.num()), (3, 6));
        assert_eq!(e.outline(i), o);
        assert_eq!((1..4).map(|j| e.title(i + j)).collect::<Vec<_>>(), ["One", "Two", "Three"]);
        assert_eq!(e.outline(i + 1).body.unwrap(), [line(0, "a"), line(1, "b")]);
        assert_eq!(e.outline(i + 3).body.unwrap(), [line(0, "c")]);
        assert!(e.undo(false));
        assert_eq!(e.num(), 3);
    }

    #[test]
    fn the_letters_keep_their_look() {
        let mut e = Editor::blank();
        let k = e.layout_with(&["title", "obj"]);
        let i = e.new_slide(Some(0), k).unwrap();
        let o = OutlineSlide { title: Some("All".into()), body: Some(vec![(0, "One two".into()), (1, "a bold b".into()), (0, "Three".into())]) };
        e.set_outline(i, &o, false).unwrap();
        let shape = e.outline_shapes(i).1.unwrap();
        let f = &mut render::Fonts::default();
        let views = e.draw(i, f).unwrap().1;
        let body = views.iter().find(|v| v.id == shape).unwrap().text.as_ref().unwrap().body;
        let at = |p: usize, i: usize| BodyPos { p, i };
        e.format_value(i, shape, body, at(1, 2), at(1, 6), &TextFormat::Bold(true)).unwrap();
        e.format_value(i, shape, body, at(0, 0), at(0, 3), &TextFormat::Color(Some(0xFF0000))).unwrap();
        e.format_value(i, shape, body, at(0, 0), at(0, 7), &TextFormat::Size(12.)).unwrap();
        assert_eq!(e.expand_slide(i, f).unwrap(), 2);
        let views = e.draw(i + 1, f).unwrap().1;
        let looks = |s: u32| views.iter().find(|v| v.id == s).unwrap().text.as_ref().unwrap().checkpoints.iter().map(|h| (h.log.trim().to_string(), h.letter.bold, h.letter.color, h.letter.size)).collect::<Vec<_>>();
        let (t, b) = e.outline_shapes(i + 1);
        let t = looks(t.unwrap());
        assert!(t[0].0 == "One" && t[0].2 == 0xFF0000 && t[0].3 > 20. && t.last().unwrap().2 != 0xFF0000, "{t:?}");
        let b = looks(b.unwrap());
        assert_eq!(b.iter().filter(|h| h.1).map(|h| h.0.as_str()).collect::<Vec<_>>(), ["bold"]);
        assert_eq!(e.title(i + 2), "Three");
    }

    /// A topic is longer than the titles usually are: its letters are as small as it takes, as when it is typed.
    #[test]
    fn a_long_topic_fits_as_a_title() {
        let mut e = Editor::blank();
        let k = e.layout_with(&["title", "obj"]);
        let i = e.new_slide(Some(0), k).unwrap();
        let o = OutlineSlide { title: Some("All".into()), body: Some(vec![(0, "What was agreed in the meeting of the neighbours, with all that was left for another day ".repeat(3))]) };
        e.set_outline(i, &o, false).unwrap();
        e.expand_slide(i, &mut Fonts::default()).unwrap();
        let x = String::from_utf8(e.xml(i + 1).unwrap().0.write()).unwrap();
        assert!(x.contains("fontScale"), "{x}");
    }
}
