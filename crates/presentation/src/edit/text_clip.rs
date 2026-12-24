//! Letters copied from a text of a slide, with their format and that of their paragraphs.
use super::*;
use crate::text_edit;

#[derive(Clone, Debug)]
pub struct TextClip {
    /// One per paragraph, with only the runs that were chosen.
    paragraphs: Vec<Elem>,
    rels: Relationships,
    /// Those of the text and of the relationships.
    prefix: String,
    prefix_rels: String,
    /// The same as plain text.
    pub text: String,
}

/// Leaves in what comes from another slide only the links that can be followed from this one.
fn relate(e: &mut Elem, c: &TextClip, here: &mut Tree, many: &mut ManyRels, dir: &str, rp: &str) {
    // Extensions may be in a namespace that is not declared here.
    e.walk_mut(&mut |x| {
        x.remove("extLst");
    });
    let prefixes = reference_prefixes(e, &c.prefix_rels);
    let mut wanted = vec![];
    e.walk_mut(&mut |x| wanted.extend(references(x, &prefixes).into_iter().map(|(n, v)| (x.id, n, v))));
    let mut gone = vec![];
    for (id, n, v) in wanted {
        let local = format!("{rp}:{}", n.rsplit(':').next().unwrap_or(&n));
        // Jumps to the next slide and the like name no relationship.
        if v.is_empty() {
            if let Some(x) = e.find_mut(id).filter(|_| n != local) {
                x.remove_attr(&n);
                x.set_attr(&local, "");
            }
            continue;
        }
        let rel = c.rels.get(&v).filter(|r| r.external || many.is(&v, r));
        match (rel, e.find_mut(id)) {
            (Some(r), Some(x)) => {
                let new = many.add(here, dir, r);
                x.remove_attr(&n);
                x.set_attr(&local, &new);
            }
            _ => gone.push(id),
        }
    }
    if !gone.is_empty() {
        e.walk_mut(&mut |x| {
            x.children.retain(|h| !matches!(h, Child::E(c) if gone.contains(&c.id) || c.is("buBlip") && c.elems().any(|b| gone.contains(&b.id))));
        });
    }
}

/// A paragraph that comes from another program.
#[derive(Clone, Debug, Default)]
pub struct NewParagraph {
    /// Its letters: what each piece says, its look and the web page it leads to.
    pub pieces: Vec<(String, Vec<TextFormat>, Option<String>)>,
    /// Each change with the level and the list that it has then.
    pub changes: Vec<(ParaFormat, (usize, u8))>,
}

impl Editor {
    /// Writes them over a range, as one change however many there are.
    pub fn write_paragraphs(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, v: &[NewParagraph], format: &[TextFormat]) -> R<(u32, BodyPos)> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let clean = |s: &str| s.replace(['\n', '\r', '\u{b}', '\u{2029}'], " ").chars().filter(|c| *c == '\t' || !c.is_control()).collect::<String>();
        let lines: Vec<Vec<String>> = v.iter().map(|p| p.pieces.iter().map(|x| clean(&x.0)).collect()).collect();
        let text = lines.iter().map(|l| l.concat()).collect::<Vec<_>>().join("\n");
        self.text_with(i, shape, body, false, |a, rels, t, p| {
            let (from, until) = (from.min(until), from.max(until));
            let end = if from != until { text_edit::replace(a, t, from, until, &text, format, p) } else { text_edit::write(a, t, from, &text, format, p) };
            let r = prefix(&mut a.root, RNS, "r");
            let mut many = ManyRels::of(rels, dir_of(&part));
            let mut found = vec![];
            for (k, (line, para)) in lines.iter().zip(v).enumerate() {
                let mut at = if k == 0 { from.i } else { 0 };
                for (s, (_, looks, link)) in line.iter().zip(&para.pieces) {
                    let (a, b) = (at, at + s.len());
                    at = b;
                    let mut looks = looks.clone();
                    if let Some(l) = link.as_ref().filter(|l| a < b && ooxml::is_safe_link(l)) {
                        let id = many.add(rels, dir_of(&part), &ooxml::Relationship { kind: "hyperlink".into(), target: l.clone(), external: true });
                        looks.push(TextFormat::Link(Some((format!("{r}:id"), id, String::new(), None))));
                    }
                    found.push((BodyPos { p: from.p + k, i: a }, BodyPos { p: from.p + k, i: b }, looks));
                }
            }
            text_edit::format_pieces(a, t, &found, p);
            for (k, para) in v.iter().enumerate() {
                for (f, now) in &para.changes {
                    text_edit::paragraphs_with(a, t, from.p + k, from.p + k, f.clone(), &[*now], p);
                }
            }
            end
        })
    }
    pub fn copy_text(&mut self, i: usize, body: u32, from: BodyPos, until: BodyPos) -> R<TextClip> {
        let rels = self.rels(i)?;
        let x = &self.xml(i)?.0;
        let prefix_rels = x.root.namespace(RNS).unwrap_or_default();
        let tx = x.root.find(body).ok_or("el texto ya no está")?;
        let (paragraphs, prefix) = text_edit::chosen(tx, from, until);
        Ok(TextClip { paragraphs, rels, prefix, prefix_rels, text: text_edit::text_between(tx, from, until) })
    }
    /// Pastes them over a range. What they do not say themselves is as in the place they go to.
    pub fn paste_text(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, c: &TextClip) -> R<(u32, BodyPos)> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.text_with(i, shape, body, false, |a, here, t, p| {
            if p != c.prefix {
                return text_edit::replace(a, t, from, until, &c.text, &[], p);
            }
            let rp = prefix(&mut a.root, RNS, "r");
            let mut many = ManyRels::of(here, dir_of(&part));
            let v = c.paragraphs.iter().map(|x| {
                let mut x = a.copy(x);
                relate(&mut x, c, here, &mut many, dir_of(&part), &rp);
                x
            }).collect();
            text_edit::paste(a, t, from, until, v, p)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(f: impl FnOnce()) -> f64 {
        let t = testdir::CpuTimer::start();
        f();
        t.elapsed().as_secs_f64()
    }
    /// Many pieces, links and lists as one change, and four times as many take about four times as long.
    #[test]
    fn a_long_page_is_written_at_once() {
        let page = |paragraphs: usize, pieces: usize| {
            let mut e = Editor::blank();
            let id = e.insert_text_box(0, [10., 10., 400., 300.]).unwrap();
            let steps = e.versions();
            let piece = |k: usize| match k % 3 {
                0 => (format!("bold{k} "), vec![TextFormat::Bold(true)], None),
                1 => (format!("link{k} "), vec![], Some(format!("https://example.com/{k}"))),
                _ => (format!("pláin{k} "), vec![], None),
            };
            let v: Vec<NewParagraph> = (0..paragraphs).map(|_| NewParagraph { pieces: (0..pieces).map(piece).collect(), changes: vec![(ParaFormat::Bullet(1), (0, 0)), (ParaFormat::Level(1), (0, 1))] }).collect();
            let mut end = (0, BodyPos::default());
            let t = seconds(|| end = e.write_paragraphs(0, id, 0, BodyPos::default(), BodyPos::default(), &v, &[]).unwrap());
            let said = e.lines_of(0, end.0).unwrap();
            assert_eq!((said.len(), end.1), (paragraphs, BodyPos { p: paragraphs - 1, i: said[0].len() }));
            let x = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
            let n = |s: &str| x.matches(s).count();
            assert_eq!((n(" b=\"1\""), n("hlinkClick"), n("lvl=\"1\""), n("<a:buChar")), (paragraphs * pieces.div_ceil(3), paragraphs * ((pieces + 1) / 3), paragraphs, paragraphs));
            // A single step.
            assert!(e.undo(false) && e.versions() == steps);
            t
        };
        for (few, many) in [((100, 5), (400, 5)), ((1, 500), (1, 2000))] {
            let (few, many) = (page(few.0, few.1), page(many.0, many.1));
            assert!(many < few * 9. + 0.05, "{few} {many}");
        }
    }
    #[test]
    fn many_cells_at_once() {
        let table = |rows: usize| {
            let mut e = Editor::blank();
            let id = e.insert_table(0, rows, 10).unwrap();
            let bodies: Vec<u32> = e.cell_texts(0, id).into_keys().collect();
            assert_eq!(bodies.len(), rows * 10);
            let texts = bodies.iter().map(|b| (*b, "one\ntwo")).collect();
            let t = seconds(|| e.write_cells(0, id, &texts).unwrap());
            assert!(e.cell_texts(0, id).values().all(|s| s == "one\ntwo"));
            // Emptied, and again as it was.
            e.write_cells(0, id, &bodies.iter().map(|b| (*b, "")).collect()).unwrap();
            assert!(e.cell_texts(0, id).values().all(|s| s.is_empty()));
            assert!(e.undo(false) && e.cell_texts(0, id).values().all(|s| s == "one\ntwo"));
            assert!(e.undo(false) && e.cell_texts(0, id).values().all(|s| s.is_empty()));
            assert!(e.write_cells(0, 9999, &texts).is_err());
            t
        };
        let (few, many) = (table(25), table(100));
        assert!(many < few * 9. + 0.05, "{few} {many}");
    }
}
