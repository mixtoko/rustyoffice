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
        let mut note = |n: String| {
            let low = n.trim().to_lowercase();
            if let Err(k) = v.binary_search_by(|x| x.0.cmp(&low)) {
                v.insert(k, (low, n.trim().to_string()));
            }
        };
        for i in self.pages_with_letters() {
            let Ok(x) = self.xml(i) else { continue };
            each(&x.0.root, &mut note);
            self.chart_trees(i).iter().for_each(|c| each(&c.2.root, &mut note));
            if let Some(t) = self.notes_there(i) {
                each(&t.root, &mut note);
            }
        }
        v.into_iter().map(|x| x.1).collect()
    }
    /// The charts of a page, by the relationship they have there.
    fn chart_trees(&mut self, i: usize) -> Vec<(String, String, Tree)> {
        let Some(dir) = self.d(i).map(|d| dir_of(&d.part).to_string()) else { return vec![] };
        let Ok(x) = self.xml(i) else { return vec![] };
        let mut all: Vec<_> = list_rels(&x.1, &dir).into_iter().filter(|(_, r)| !r.external && matches!(r.kind.as_str(), "chart" | "chartEx")).map(|(id, r)| (id, r.target)).collect();
        if all.is_empty() {
            return vec![];
        }
        all.sort();
        self.q.refresh();
        all.into_iter().filter_map(|(id, p)| Some((id, Tree::read(&self.q.part(&p).ok()?).ok()?, p))).map(|(id, t, p)| (id, p, t)).collect()
    }
    /// The notes of a slide, if it has them.
    fn notes_there(&mut self, i: usize) -> Option<Arc<Tree>> {
        let has = self.state.slides.get(i)?.notes.is_some() || self.notes_part(i).is_some_and(|p| self.q.exists(&p));
        has.then(|| self.notes_tree(i).ok()).flatten()
    }
    /// Puts a font where another one is, also in the masters and the themes. Returns in how many places.
    pub fn replace_typeface(&mut self, from: &str, to: &str) -> R<usize> {
        let to = to.trim();
        if to.is_empty() || to.starts_with('+') {
            return Err("Escribe el nombre de una fuente".into());
        }
        let pages = self.pages_with_letters();
        let mut copied = designs::Copied::default();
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
                for (id, part, mut t) in e.chart_trees(i) {
                    let n = change(&mut t.root, from, to);
                    if n == 0 {
                        continue;
                    }
                    // In a part of its own, as any other change of a chart: undoing goes back to the one before.
                    let new = e.copy_once(&part, &mut copied)?;
                    e.q.set(&new, t.write());
                    let dir = dir_of(&e.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
                    if let Some(r) = e.touch(i)?.1.root.elems_mut().find(|r| r.attr("Id").as_deref() == Some(&id)) {
                        r.set_attr("Target", &relative(&dir, &new));
                    }
                    e.charts.extend([part, new]);
                    all += n;
                }
                if let Some(mut t) = e.notes_there(i) {
                    let mut used = false;
                    each(&t.root, &mut |n| used |= same(&n, from));
                    if used {
                        all += change(&mut Arc::make_mut(&mut t).root, from, to);
                        Arc::make_mut(&mut e.state.slides[i]).notes = Some(t);
                    }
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
    #[test]
    fn also_in_charts_and_notes() {
        use ooxml::chart::{data, preset};
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        for k in [0, preset::COUNT] {
            let g = preset::sample(k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
            e.insert_chart(0, &g, data::book(&data::table(&g).rows).unwrap(), &mut f).unwrap();
        }
        e.set_notes(0, "Say it slowly").unwrap();
        e.format_notes(0, 0..3, &TextFormat::Font("Georgia".into())).unwrap();
        // The letters of its charts, as other programs say them.
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let charts: Vec<String> = q.names().filter(|n| n.starts_with("ppt/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
        assert!(charts.len() >= 2);
        for c in &charts {
            let x = String::from_utf8(q.part(c).unwrap().to_vec()).unwrap();
            let (p, end) = if x.contains("</cx:chartSpace>") { ("cx", "</cx:chartSpace>") } else { ("c", "</c:chartSpace>") };
            let own = format!("<{p}:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr><a:latin typeface=\"Garamond\"/></a:defRPr></a:pPr><a:endParaRPr/></a:p></{p}:txPr>");
            let before = ["<c:externalData", "<cx:fmtOvrs", end].iter().find_map(|k| x.find(k)).unwrap();
            q.set(c, format!("{}{own}{}", &x[..before], &x[before..]).into_bytes());
        }
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let was = e.typefaces();
        assert!(["Garamond", "Georgia"].iter().all(|n| was.contains(&n.to_string())), "{was:?}");
        assert!(e.replace_typeface("garamond", "Verdana").unwrap() >= 2);
        assert_eq!(e.replace_typeface("Georgia", "Courier New").unwrap(), 1);
        let now = e.typefaces();
        assert!(!now.iter().any(|n| was.contains(n) && ["Garamond", "Georgia"].contains(&&**n)) && now.contains(&"Verdana".to_string()), "{now:?}");
        let b = e.bytes().unwrap();
        testdir::package::check("fonts of charts", &b);
        let q = Package::from_bytes(b.clone()).unwrap();
        assert_eq!(q.names().filter(|n| n.starts_with("ppt/charts/chart") && n.ends_with(".xml")).count(), charts.len(), "the old ones leave");
        let mut again = Editor::new(b).unwrap();
        assert_eq!(again.typefaces(), now);
        assert_eq!(again.notes(0), "Say it slowly");
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(e.typefaces(), was);
        assert_eq!(Editor::new(e.bytes().unwrap()).unwrap().typefaces(), was);
    }
}
