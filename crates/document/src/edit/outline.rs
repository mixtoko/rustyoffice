//! What the navigator shows: headings, tables, images, comments and bookmarks, and moving
//! whole chapters.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// With its outline level, from 0.
    Title(u8),
    Table,
    Image,
    Comment,
    Bookmark,
    /// A named section.
    Section,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: EntryKind,
    pub text: String,
    /// Where it is: paragraph and position.
    pub position: TextPos,
    /// Order of the paragraph in the document.
    pub order: usize,
}
const MAX_TEXT: usize = 120;

fn short(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TEXT).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What is only in the XML: alternative texts of drawings and bookmarks of each paragraph.
#[derive(Default)]
struct Extra {
    alts: HashMap<u32, String>,
    marks: HashMap<u32, Vec<String>>,
}
impl Extra {
    fn read(&mut self, e: &Elem, p: u32) {
        let p = if e.is("p") { e.id } else { p };
        if e.is("bookmarkStart") {
            // Word's own (hidden) ones start with _.
            if let Some(n) = e.attr("name").filter(|n| !n.starts_with('_')) {
                self.marks.entry(p).or_default().push(n);
            }
        } else if e.is("drawing") {
            if let Some(d) = e.elems().find(|m| m.is("inline") || m.is("anchor")).and_then(|m| m.child("docPr")).and_then(|d| d.attr("descr")) {
                self.alts.insert(e.id, d);
            }
        }
        for h in e.elems() {
            self.read(h, p);
        }
    }
}

impl Editor {
    /// Position of an editable paragraph in document order.
    pub fn order_of(&self, p: u32) -> Option<usize> {
        self.order.get(&p).copied()
    }
    /// Everything in the body, in order. Computed once and then changed block by block.
    pub fn outline(&self) -> Vec<Entry> {
        let mut x = Extra::default();
        x.read(&self.tree.root, 0);
        let mut v = vec![];
        let (mut tables, mut images) = (0, 0);
        for s in &self.doc.sections {
            for b in &s.blocks {
                self.block_entries(b, &mut tables, &mut images, &x, &mut v);
            }
        }
        v
    }
    /// The content of a body block after changing it: the paragraphs it has and their entries.
    pub fn block_outline(&self, sec: usize, b: usize, tables_before: usize, images_before: usize) -> Option<(Vec<u32>, Vec<Entry>)> {
        let x = self.doc.sections.get(sec)?.blocks.get(b)?;
        let mut ids = vec![];
        paragraphs(std::slice::from_ref(x), &mut |p| ids.push(p.id));
        // One search for the whole block: its element under the body.
        let mut extra = Extra::default();
        if let Some(c) = ids.iter().find(|i| **i != 0).and_then(|i| self.tree.root.path(*i)) {
            if let Some(e) = self.tree.root.at_path(&c[..c.len().min(2)]) {
                extra.read(e, 0);
            }
        }
        let mut v = vec![];
        let (mut t, mut i) = (tables_before, images_before);
        self.block_entries(x, &mut t, &mut i, &extra, &mut v);
        Some((ids, v))
    }
    fn block_entries(&self, b: &Block, tables: &mut usize, images: &mut usize, x: &Extra, v: &mut Vec<Entry>) {
        let mut seen = HashSet::new();
        match b {
            Block::Paragraph(p) => self.entries(p, images, &mut seen, x, v),
            Block::Table(t) => {
                *tables += 1;
                let mut first = None;
                let mut text = String::new();
                let mut inside = vec![];
                paragraphs(std::slice::from_ref(b), &mut |p| {
                    if p.id != 0 && first.is_none() {
                        first = Some(p.id);
                    }
                    if text.len() < MAX_TEXT {
                        text.push_str(&p.text());
                        text.push(' ');
                    }
                    inside.push(p);
                });
                if let Some(p) = first {
                    let f = t.rows.len();
                    let c = t.grid.len().max(t.rows.first().map_or(0, |x| x.cells.len()));
                    v.push(Entry { kind: EntryKind::Table, text: format!("{} ({f}×{c}): {}", ooxml::numbered("Tabla", tables), short(&text)), position: TextPos { p, i: 0 }, order: self.order_of(p).unwrap_or(0) });
                }
                // What is inside the cells counts too.
                for p in inside {
                    self.entries(p, images, &mut seen, x, v);
                }
            }
        }
    }
    fn entries(&self, p: &Paragraph, images: &mut usize, seen: &mut HashSet<String>, x: &Extra, v: &mut Vec<Entry>) {
        if p.id == 0 {
            return;
        }
        let order = self.order_of(p.id).unwrap_or(0);
        let text = p.text();
        if let Some(n) = p.prop.outline {
            if !text.trim().is_empty() {
                let mark = p.mark.as_ref().map(|m| format!("{} ", m.text)).unwrap_or_default();
                v.push(Entry { kind: EntryKind::Title(n), text: short(&format!("{mark}{text}")), position: TextPos { p: p.id, i: 0 }, order });
            }
        }
        for s in self.doc.named_sections.iter().filter(|s| s.first == p.id) {
            v.push(Entry { kind: EntryKind::Section, text: s.section.name.clone(), position: TextPos { p: p.id, i: 0 }, order });
        }
        let mut comments = |v: &mut Vec<Entry>, ids: &str, i: u32| {
            for k in ids.split(' ') {
                if seen.insert(k.to_string()) {
                    if let Some(x) = k.parse::<usize>().ok().and_then(|k| self.doc.comments.get(k)) {
                        let who = if x.author.is_empty() { String::new() } else { format!("{}: ", x.author) };
                        v.push(Entry { kind: EntryKind::Comment, text: short(&format!("{who}{}", x.text)), position: TextPos { p: p.id, i }, order });
                    }
                }
            }
        };
        let mut i = 0u32;
        for t in &p.chunks {
            if let RunContent::Object(o) = &t.content {
                if matches!(o.drawing, Drawing::Image { .. } | Drawing::Placed(..) | Drawing::Chart(_) | Drawing::Rect { .. } | Drawing::Turned(..) | Drawing::Grows(_) | Drawing::Group(_) | Drawing::Figure { .. } | Drawing::Art(_)) {
                    *images += 1;
                    let what = match o.drawing {
                        Drawing::Placed(ref d, ..) if matches!(**d, Drawing::Group(_)) => "Dibujo",
                        Drawing::Image { .. } | Drawing::Placed(..) => "Imagen",
                        Drawing::Chart(_) => "Gráfico",
                        Drawing::Rect { .. } | Drawing::Turned(..) | Drawing::Grows(_) => "Cuadro",
                        Drawing::Art(ref a) if matches!(a.inside.as_deref(), Some(Drawing::Image { .. })) => "Imagen",
                        Drawing::Figure { .. } | Drawing::Art(_) => "Forma",
                        _ => "Dibujo",
                    };
                    // The drawing comes from the sources of the paragraph, without searching the tree.
                    let id = runs(&p.fonts).find(|(a, y)| *a == i && !y.text && y.len == 1).map(|x| x.1.id);
                    let alt = id.and_then(|i| x.alts.get(&i).cloned()).unwrap_or_default();
                    let text = if alt.is_empty() { format!("{what} {images}") } else { format!("{what} {images}: {}", short(&alt)) };
                    v.push(Entry { kind: EntryKind::Image, text, position: TextPos { p: p.id, i }, order });
                }
            }
            if let Some(c) = &t.prop.comment {
                comments(v, c, i);
            }
            i += t.content.len() as u32;
        }
        if let Some(c) = &p.end.comment {
            comments(v, c, i);
        }
        for n in x.marks.get(&p.id).into_iter().flatten() {
            v.push(Entry { kind: EntryKind::Bookmark, text: short(n), position: TextPos { p: p.id, i: 0 }, order });
        }
    }

    /// Moves a heading up (`d < 0`) or down with everything hanging from it, above or below
    /// the neighbouring chapter of the same level. With tracking, what was there stays struck out.
    /// Leaves the cursor on the heading.
    pub fn move_chapter(&mut self, sel: Selection, title: u32, d: i32) -> R<Selection> {
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let level = |id: u32| self.paragraph(id).and_then(|p| p.prop.outline).filter(|_| self.paragraph(id).is_some_and(|p| !p.text().trim().is_empty()));
        // Level of each child of the body; what is not a heading, none.
        let tracks = self.doc.track_changes;
        let block = |h: &Child| matches!(h, Child::E(x) if resolve::is_block(x));
        let gone = |h: &Child| tracks && matches!(h, Child::E(x) if resolve::is_block(x) && self.is_gone(x));
        let levels: Vec<Option<u8>> = body.children.iter().map(|h| if let Child::E(x) = h { if x.is("p") && !gone(h) { level(x.id) } else { None } } else { None }).collect();
        let body_end = body.children.iter().rposition(|h| matches!(h, Child::E(x) if x.is("sectPr"))).unwrap_or(body.children.len());
        let k = body.children.iter().position(|h| matches!(h, Child::E(x) if x.id == title)).ok_or("solo se mueven los títulos del cuerpo")?;
        let n = levels[k].ok_or("eso no es un título")?;
        let end = |from: usize| (from + 1..body_end).find(|j| levels[*j].is_some_and(|m| m <= n)).unwrap_or(body_end);
        let (a, b) = (k, end(k));
        let (x, y, z) = if d < 0 {
            // The previous one of the same level, without crossing into one of a higher level.
            let ant = (0..a).rev().find(|j| levels[*j].is_some_and(|m| m <= n)).filter(|j| levels[*j] == Some(n)).ok_or("no hay otro capítulo encima")?;
            (ant, a, b)
        } else {
            if b >= body_end || levels[b] != Some(n) {
                return Err("no hay otro capítulo debajo".into());
            }
            (a, b, end(b))
        };
        // A section change inside would also move the paper.
        let short = body.children[x..z].iter().any(|h| matches!(h, Child::E(e) if e.child("pPr").is_some_and(|q| q.child("sectPr").is_some())));
        if short {
            return Err("el capítulo cruza un cambio de sección".into());
        }
        let id = body.id;
        if tracks {
            // Without what is struck out at its end, nor the end of one that goes on in what is after it.
            let (from, to) = (k, (k..end(k)).rev().find(|j| block(&body.children[*j]) && !gone(&body.children[*j])).unwrap_or(k) + 1);
            let goes_on = |j: usize| matches!(&body.children[j], Child::E(x) if x.is("p") && resolve::mark_change(x).is_some_and(resolve::deletes));
            let place = if d < 0 {
                // Before what is struck out over it, that is joined to it.
                (0..x).rev().take_while(|j| !block(&body.children[*j]) || gone(&body.children[*j])).filter(|j| block(&body.children[*j]) && goes_on(*j)).last().unwrap_or(x)
            } else {
                (y..z).rev().find(|j| block(&body.children[*j]) && !gone(&body.children[*j])).map_or(z, |j| j + 1)
            };
            if goes_on(to - 1) || d > 0 && goes_on(place - 1) || (0..if d < 0 { place } else { from }).rev().find(|j| block(&body.children[*j]) && !gone(&body.children[*j])).is_some_and(goes_on) {
                // It is one line with what is beside it.
                return Err("eso no es un título".into());
            }
            let moved: Vec<Elem> = body.children[from..to].iter().filter(|h| block(h) && !gone(h)).filter_map(|h| if let Child::E(x) = h { Some(x.clone()) } else { None }).collect();
            return self.step(sel, false, |e| {
                e.pending.all = true;
                let (new, ids) = e.copies(&tracked_blocks::joined(moved), title)?;
                let at = TextPos { p: ids.get(&title).copied().unwrap_or(title), i: 0 };
                // What comes later first, for the places of the other to be the same.
                if d < 0 {
                    e.put_struck(id, from, to - from, vec![]);
                    e.put_struck(id, place, 0, new);
                } else {
                    e.put_struck(id, place, 0, new);
                    e.end_before(id, place, false);
                    e.put_struck(id, from, to - from, vec![]);
                }
                Ok((at, at))
            });
        }
        let at = TextPos { p: title, i: 0 };
        let mut v: Vec<Child> = body.children[y..z].to_vec();
        v.extend(body.children[x..y].iter().cloned());
        self.step(sel, false, |e| {
            e.subst(id, x, z - x, v);
            Ok((at, at))
        })
    }

    /// Puts a heading, with those hanging from it, one level up (`d < 0`) or down.
    pub fn shift_chapter(&mut self, sel: Selection, title: u32, d: i32) -> R<Selection> {
        let titles: Vec<(u32, u8)> = self.ids.iter().filter(|p| self.in_body(**p)).filter_map(|p| Some((*p, self.paragraph(*p).filter(|x| !x.text().trim().is_empty())?.prop.outline?))).collect();
        let k = titles.iter().position(|t| t.0 == title).ok_or("eso no es un título")?;
        let n = titles[k].1;
        let chapter = || titles[k..].iter().enumerate().take_while(|(i, t)| *i == 0 || t.1 > n).map(|x| *x.1);
        let deepest = chapter().map(|t| t.1).max().unwrap_or(n);
        if d < 0 && n == 0 || d > 0 && deepest >= 8 {
            return Err("ese título no puede cambiar más de nivel".into());
        }
        let v: Vec<(u32, u8)> = chapter().map(|(p, l)| (p, if d < 0 { l - 1 } else { l + 1 })).collect();
        self.as_one(|e| {
            let mut styles: HashMap<u8, String> = HashMap::new();
            for (_, l) in &v {
                if !styles.contains_key(l) {
                    styles.insert(*l, e.heading_style(*l).ok_or("eso no es un título")?);
                }
            }
            e.step(sel, false, |e| {
                for (p, l) in &v {
                    let (pp, i, mut x) = e.place(*p)?;
                    if x.child("pPr").is_none() {
                        let q = e.e("pPr", &[]);
                        x.children.insert(0, Child::E(q));
                    }
                    let s = e.e("pStyle", &[("val", &styles[l])]);
                    if let Some(q) = x.child_mut("pPr") {
                        q.remove("pStyle");
                        q.remove("outlineLvl");
                        insert(q, s, PPR_ORDER);
                    }
                    e.set_paragraph(pp, i, x);
                }
                Ok(sel)
            })
        })
    }
}
