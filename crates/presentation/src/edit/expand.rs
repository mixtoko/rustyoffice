//! Expanding a slide: another one for each of its topics.
use super::*;

impl Editor {
    /// After slide `i`, one for each paragraph of the first level of its text, which is its title;
    /// the paragraphs under it are its text, one level up. Returns how many.
    pub fn expand_slide(&mut self, i: usize) -> R<usize> {
        let body = self.outline(i).body.unwrap_or_default();
        let mut topics: Vec<(String, Vec<(u8, String)>)> = vec![];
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
            for (j, (title, body)) in topics.into_iter().enumerate() {
                let at = e.new_slide(Some(i + j), k)?;
                let body = (!body.is_empty()).then_some(body);
                e.set_outline(at, &OutlineSlide { title: Some(title), body }, false)?;
            }
            Ok(n)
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
        assert!(e.expand_slide(i).is_err());
        let line = |l: u8, t: &str| (l, t.to_string());
        let o = OutlineSlide { title: Some("All".into()), body: Some(vec![line(0, "One"), line(1, "a"), line(2, "b"), line(0, "Two"), line(0, "Three"), line(1, "c")]) };
        e.set_outline(i, &o, false).unwrap();
        e.new_slide(Some(i), k).unwrap();
        assert_eq!((e.expand_slide(i).unwrap(), e.num()), (3, 6));
        assert_eq!(e.outline(i), o);
        assert_eq!((1..4).map(|j| e.title(i + j)).collect::<Vec<_>>(), ["One", "Two", "Three"]);
        assert_eq!(e.outline(i + 1).body.unwrap(), [line(0, "a"), line(1, "b")]);
        assert_eq!(e.outline(i + 3).body.unwrap(), [line(0, "c")]);
        assert!(e.undo(false));
        assert_eq!(e.num(), 3);
    }
}
