//! The fonts that the presentation names, and one changed for another in all of it.
use super::*;

/// The letters of a text. Bullets keep theirs: in a font of signs, another one has other signs.
const LETTERS: [&str; 3] = ["latin", "ea", "cs"];
/// What says how the old font was.
const OF_THE_FONT: [&str; 3] = ["panose", "pitchFamily", "charset"];

fn each(e: &Elem, f: &mut dyn FnMut(String)) {
    if LETTERS.contains(&e.local()) {
        // The ones with a sign are those of the theme, whatever they are.
        if let Some(n) = e.attr("typeface").filter(|n| !n.trim().is_empty() && !n.starts_with('+')) {
            f(n);
        }
    }
    e.elems().for_each(|h| each(h, f));
}
fn change(e: &mut Elem, from: &str, to: &str) -> usize {
    let mut n = 0;
    if LETTERS.contains(&e.local()) && e.attr("typeface").is_some_and(|t| same(&t, from)) {
        e.set_attr("typeface", to);
        OF_THE_FONT.iter().for_each(|a| e.remove_attr(a));
        n = 1;
    }
    n + e.elems_mut().map(|h| change(h, from, to)).sum::<usize>()
}
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Editor {
    /// The slides, their masters and layouts, and the themes.
    fn pages_with_letters(&mut self) -> impl Iterator<Item = usize> {
        self.ensure_masters();
        (0..self.num()).chain(MASTER..MASTER + self.state.infos.len())
    }
    /// The names of the fonts there are in it, in order.
    pub fn typefaces(&mut self) -> Vec<String> {
        let mut v: Vec<(String, String)> = vec![];
        for i in self.pages_with_letters() {
            let Ok(x) = self.xml(i) else { continue };
            each(&x.0.root, &mut |n| {
                let low = n.trim().to_lowercase();
                if let Err(k) = v.binary_search_by(|x| x.0.cmp(&low)) {
                    v.insert(k, (low, n.trim().to_string()));
                }
            });
        }
        v.into_iter().map(|x| x.1).collect()
    }
    /// Puts a font where another one is, also in the masters and the themes. Returns in how many places.
    pub fn replace_typeface(&mut self, from: &str, to: &str) -> R<usize> {
        let to = to.trim();
        if to.is_empty() || to.starts_with('+') {
            return Err("Escribe el nombre de una fuente".into());
        }
        let pages = self.pages_with_letters();
        self.make(None, |e| {
            let mut all = 0;
            for i in pages {
                let mut used = false;
                if let Ok(x) = e.xml(i) {
                    each(&x.0.root, &mut |n| used |= same(&n, from));
                }
                if used {
                    all += change(&mut e.touch(i)?.0.root, from, to);
                }
            }
            if all == 0 { Err("Esa fuente no está en la presentación".into()) } else { Ok(all) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_changes_everywhere_and_comes_back() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        e.new_slide(Some(0), 1).unwrap();
        let id = e.insert_text_box(1, [40., 40., 300., 60.]).unwrap();
        let body = e.draw(1, &mut f).unwrap().1.into_iter().find(|s| s.id == id).unwrap().text.unwrap().body;
        e.write(1, id, body, BodyPos::default(), BodyPos::default(), "Some words", &[TextFormat::Font("Georgia".into())]).unwrap();
        let theme = e.colors_and_fonts(0).unwrap();
        let was = e.typefaces();
        assert!(was.contains(&"Georgia".to_string()) && was.contains(&theme.2), "{was:?}");
        assert!(e.replace_typeface("GEORGIA", "Verdana").unwrap() > 0);
        assert!(e.replace_typeface(&theme.2, "Courier New").unwrap() > 0);
        let now = e.typefaces();
        assert!(!now.contains(&"Georgia".to_string()) && now.contains(&"Verdana".to_string()), "{now:?}");
        assert_eq!(e.colors_and_fonts(0).unwrap().2, "Courier New");
        // What is saved has them, and it takes two undos to be as it was.
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(again.typefaces(), now);
        assert!(e.undo(false));
        assert!(e.undo(false));
        assert_eq!(e.typefaces(), was);
        assert!(e.replace_typeface("Nothing", "Verdana").is_err());
        assert!(e.replace_typeface("Georgia", " ").is_err() && e.replace_typeface("Georgia", "+mn-lt").is_err());
        assert_eq!(e.typefaces(), was);
    }
}
