//! Pieces of the document with a page of their own: some paragraphs on a sideways page, columns
//! of any width, the whole of another document, and how the notes are numbered.
use super::page_setup::{AFTER_EVEN_AND_ODD, SECTPR_ORDER};
use super::*;
use crate::compare::Patch;

/// Columns of a section, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnLayout {
    pub count: usize,
    pub gap: f32,
    pub line: bool,
    /// One for each column when they are not alike; the last one takes what is left.
    pub widths: Vec<f32>,
}
/// How footnotes or endnotes are numbered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteNumbering {
    /// Word name of the format.
    pub format: String,
    pub start: u32,
    /// The endnotes do not start again on each page.
    pub restart: NoteRestart,
    /// Where they go; only the footnotes have a choice.
    pub place: NotePlace,
}
impl Default for NoteNumbering {
    fn default() -> NoteNumbering {
        NoteNumbering { format: "decimal".into(), start: 1, restart: NoteRestart::Never, place: NotePlace::Foot }
    }
}
/// The most columns of a section.
pub const MAX_SECTION_COLUMNS: usize = 12;

pub(super) fn ends_section(x: &Elem) -> bool {
    x.child("pPr").is_some_and(|q| q.child("sectPr").is_some())
}
/// What an ODT said of the first page of a section, that is apart from the others, and of its headers.
const OF_FIRST: [&str; 3] = ["first", "first-page", "borrowed"];
/// What only the first part of a section cut in several keeps: the headers are inherited by the others.
pub(super) fn goes_on(s: &mut Elem) {
    s.remove("titlePg");
    OF_FIRST.iter().for_each(|k| s.remove_attr(k));
    s.children.retain(|h| !matches!(h, Child::E(y) if y.is("headerReference") || y.is("footerReference")));
    if let Some(n) = s.child_mut("pgNumType") {
        n.remove_attr("start");
    }
}
impl Editor {
    /// The end of a section has just been taken away in this step, and its text is now of the next
    /// one: it starts as the one that went, and shows the headers that it had been taking from it.
    pub(super) fn keep_joined_section(&mut self) -> bool {
        let mut gone: Vec<Elem> = vec![];
        let mut from = usize::MAX;
        let Some(body) = self.tree.root.child("body") else { return false };
        for c in &self.in_progress {
            let mut any = false;
            for h in &c.new_ones {
                let Child::E(e) = h else { continue };
                e.walk(&mut |x| {
                    if x.is("sectPr") && !gone.iter().any(|g| g.id == x.id) && body.find(x.id).is_none() {
                        gone.push(x.clone());
                        any = true;
                    }
                });
            }
            if any {
                let i = if c.parent == body.id { c.i } else { self.tree.root.path(c.parent).and_then(|p| p.get(1).copied()).unwrap_or(0) };
                from = from.min(i);
            }
        }
        let next = body.children.iter().enumerate().skip(from).find_map(|(i, h)| match h {
            Child::E(x) if x.is("sectPr") || ends_section(x) => Some((i, x.clone())),
            _ => None,
        });
        let (Some(first), Some((i, mut x)), body) = (gone.first(), next, body.id) else { return false };
        let s = if x.is("sectPr") { Some(&mut x) } else { x.child_mut("pPr").and_then(|q| q.child_mut("sectPr")) };
        let Some(s) = s else { return false };
        let pre = self.pre.clone();
        let before = s.clone();
        // One that has gone with all its text leaves the next one as it was, but for its headers.
        let whole = self.section_went == Some(true);
        if !whole {
            s.remove("type");
            if let Some(t) = first.child("type") {
                insert(s, self.tree.copy(t), SECTPR_ORDER);
            }
        }
        if let (None, Some(t), false) = (s.child("titlePg"), first.child("titlePg"), whole) {
            insert(s, self.tree.copy(t), SECTPR_ORDER);
            if first.attr("xmlns:ro").is_some_and(|_| OF_FIRST.iter().any(|k| first.attr(k).is_some())) {
                s.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
            }
            for k in OF_FIRST {
                if let Some(v) = first.attr(k) {
                    s.set_attr(&format!("ro:{k}"), &v);
                }
            }
        }
        // The pages are counted as the one that stays says, as Word does; but if it is only the rest of the one that
        // went, cut in two, that is whole again.
        let cut = {
            let (mut a, mut b) = (first.clone(), before.clone());
            goes_on(&mut a);
            for x in [&mut a, &mut b] {
                x.remove("type");
                x.children.retain(|h| !matches!(h, Child::E(y) if y.is("pgNumType") && y.attributes().is_empty()));
            }
            written_same(&a, &b)
        };
        if let Some(n) = first.child("pgNumType").and_then(|n| n.attr("start")).filter(|_| cut) {
            if s.child("pgNumType").is_none() {
                let t = self.e("pgNumType", &[]);
                insert(s, t, SECTPR_ORDER);
            }
            if let Some(t) = s.child_mut("pgNumType").filter(|t| t.attr("start").is_none()) {
                t.set_attr(&format!("{pre}:start"), &n);
            }
        }
        // The last one that says it is the one that was seen.
        for g in gone.iter().rev() {
            for r in g.elems().filter(|r| r.is("headerReference") || r.is("footerReference")) {
                let kind = |x: &Elem| x.attr("type").unwrap_or_else(|| "default".into());
                if !s.elems().any(|y| y.local() == r.local() && kind(y) == kind(r)) {
                    s.children.insert(0, Child::E(self.tree.copy(r)));
                }
            }
        }
        if written_same(&before, s) {
            return false;
        }
        self.subst(body, i, 1, vec![Child::E(x)]);
        true
    }
}
fn written_same(a: &Elem, b: &Elem) -> bool {
    let w = |e: &Elem| {
        let mut o = String::new();
        e.write(&mut o);
        o
    };
    w(a) == w(b)
}
fn turn(e: &mut Editor, s: &mut Elem) {
    let z = s.child("pgSz");
    // Without a size it is an A4 page, as the reader takes it.
    let get = |k: &str, d: i64| z.and_then(|z| z.attr(k)).and_then(|v| v.parse::<i64>().ok()).unwrap_or(d);
    let (w, h) = (get("w", 11906), get("h", 16838));
    let mut z = z.cloned().unwrap_or_else(|| e.e("pgSz", &[]));
    let pre = e.pre.clone();
    z.set_attr(&format!("{pre}:w"), &h.to_string());
    z.set_attr(&format!("{pre}:h"), &w.to_string());
    z.remove_attr("orient");
    if h > w {
        z.set_attr(&format!("{pre}:orient"), "landscape");
    }
    s.remove("pgSz");
    insert(s, z, SECTPR_ORDER);
}

impl Editor {
    /// The selected paragraphs go on pages of their own, turned the other way; the text before
    /// and after stays as it was.
    pub fn turned_page(&mut self, sel: Selection) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        if !self.in_body(a.p) || !self.in_body(b.p) {
            return Err("esto va en el texto del documento".into());
        }
        self.step(sel, false, |e| {
            e.not_recorded();
            let blank = e.e("sectPr", &[]);
            let body = e.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
            let place = |p: u32| e.tree.root.path(p).and_then(|c| c.get(1).copied()).ok_or("no se encuentra el párrafo");
            let (i, j) = (place(a.p)?, place(b.p)?);
            let id = body.id;
            let elem = |k: usize| match body.children.get(k) {
                Some(Child::E(x)) => Some(x),
                _ => None,
            };
            if (i..j).any(|k| elem(k).is_some_and(ends_section)) {
                return Err("la selección pasa de una sección a otra".into());
            }
            // The definition of this section, and whether the selection reaches its end.
            let at = (j..body.children.len()).find(|k| elem(*k).is_some_and(|x| x.is("sectPr") || ends_section(x)));
            let def = match at.and_then(elem) {
                Some(x) if x.is("sectPr") => x.clone(),
                Some(x) => x.child("pPr").and_then(|q| q.child("sectPr")).cloned().ok_or("sección no válida")?,
                None => blank,
            };
            let previous = (0..i).rev().find_map(|k| elem(k).map(|x| (k, x)));
            let first = previous.is_none_or(|p| ends_section(p.1));
            let first_of_all = previous.is_none();
            let previous = previous.map(|(k, x)| (k, x.clone()));
            let after = ((j + 1)..at.unwrap_or(body.children.len())).any(|k| elem(k).is_some()) || at.and_then(elem).is_some_and(|x| ends_section(x) && at != Some(j));
            let last = elem(j).cloned().ok_or("no se encuentra el párrafo")?;
            let missing = at.is_none();
            let end = body.children.len();

            let next_page = |e: &mut Editor, s: &mut Elem| {
                s.remove("type");
                let t = e.e("type", &[("val", "nextPage")]);
                insert(s, t, SECTPR_ORDER);
            };
            let mut middle = e.tree.copy(&def);
            turn(e, &mut middle);
            if !first {
                goes_on(&mut middle);
            }
            if !first_of_all {
                next_page(e, &mut middle);
            }
            // From the end, so that the places before stay valid.
            if after {
                let mut rest = def.clone();
                goes_on(&mut rest);
                next_page(e, &mut rest);
                match at.and_then(|k| e.tree.root.child("body").and_then(|b| b.children.get(k)).cloned().map(|x| (k, x))) {
                    Some((k, Child::E(mut x))) => {
                        if x.is("sectPr") {
                            x = rest;
                        } else if let Some(q) = x.child_mut("pPr") {
                            q.remove("sectPr");
                            insert(q, rest, PPR_ORDER);
                        }
                        e.subst(id, k, 1, vec![Child::E(x)]);
                    }
                    _ => e.subst(id, end, 0, vec![Child::E(rest)]),
                }
                e.close_section(id, j, last, middle);
            } else if at == Some(j) {
                let mut x = last;
                if let Some(q) = x.child_mut("pPr") {
                    q.remove("sectPr");
                    insert(q, middle, PPR_ORDER);
                }
                e.touched.insert(x.id);
                e.subst(id, j, 1, vec![Child::E(x)]);
            } else {
                e.subst(id, at.unwrap_or(end), usize::from(!missing), vec![Child::E(middle)]);
            }
            if let (false, Some((k, x))) = (first, previous) {
                let before = e.tree.copy(&def);
                e.close_section(id, k, x, before);
            }
            e.pending.all = true;
            Ok(sel)
        })
    }
    /// The paragraph at `i` ends a section; after anything else goes an empty one that does.
    pub(super) fn close_section(&mut self, body: u32, i: usize, mut x: Elem, s: Elem) {
        let own = x.is("p");
        let mut p = if own { x.clone() } else { self.e("p", &[]) };
        if p.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            p.children.insert(0, Child::E(q));
        }
        if let Some(q) = p.child_mut("pPr") {
            insert(q, s, PPR_ORDER);
        }
        if own {
            x = p;
            self.touched.insert(x.id);
            self.subst(body, i, 1, vec![Child::E(x)]);
        } else {
            self.subst(body, i + 1, 0, vec![Child::E(p)]);
        }
    }

    /// The columns of the cursor's section, as they are.
    pub fn column_layout(&self, p: u32) -> ColumnLayout {
        let Some(s) = self.doc.sections.get(self.section_of(p)) else { return ColumnLayout { count: 1, gap: 36., line: false, widths: vec![] } };
        ColumnLayout { count: s.columns, gap: s.column_widths.first().map_or(s.column_gap, |c| c.1), line: s.column_line, widths: s.column_widths.iter().map(|c| c.0).collect() }
    }
    pub fn set_column_layout(&mut self, sel: Selection, c: &ColumnLayout) -> R<Selection> {
        let s = self.doc.sections.get(self.section_of(sel.1.p)).ok_or("no hay sección")?;
        let room = s.width - s.margin[1] - s.margin[3];
        let n = c.count.clamp(1, MAX_SECTION_COLUMNS);
        let gaps = c.gap * (n - 1) as f32;
        let mut widths = c.widths.clone();
        if !widths.is_empty() {
            widths.resize(n, 0.);
            let used: f32 = widths[..n - 1].iter().sum();
            widths[n - 1] = room - gaps - used;
        }
        if !(0. ..=1500.).contains(&c.gap) || (room - gaps) / (n as f32) < 14. || widths.iter().any(|w| !w.is_finite() || *w < 14.) {
            return Err("esas columnas no caben en la página".into());
        }
        let line = c.line;
        let tw = |v: f32| ((v * 20.).round() as i64).to_string();
        let mut x = self.e("cols", &[("num", &n.to_string()), ("space", &tw(c.gap))]);
        if line && n > 1 {
            x.set_attr(&format!("{}:sep", self.pre), "1");
        }
        if n > 1 && !widths.is_empty() {
            x.set_attr(&format!("{}:equalWidth", self.pre), "0");
            for (i, w) in widths.iter().enumerate() {
                let k = if i + 1 < n { self.e("col", &[("w", &tw(*w)), ("space", &tw(c.gap))]) } else { self.e("col", &[("w", &tw(*w))]) };
                x.children.push(Child::E(k));
            }
        }
        self.put_columns(sel, x)
    }

    /// How the notes are numbered: footnotes, or endnotes.
    pub fn note_numbering(&mut self, endnotes: bool) -> NoteNumbering {
        let (name, usual) = if endnotes { ("endnotePr", "lowerRoman") } else { ("footnotePr", "decimal") };
        let restart = self.doc.note_rules[usize::from(endnotes)].restart;
        let place = if endnotes { NotePlace::Foot } else { self.doc.note_place };
        let settings = self.setup_settings_part().ok();
        let of_section = self.tree.root.child("body").and_then(|b| b.elems().find_map(|x| if x.is("sectPr") { Some(x) } else { x.child("pPr")?.child("sectPr") }));
        let val = |n: &str| [of_section, settings.map(|k| &self.others[k].tree.root)].into_iter().flatten().find_map(|x| x.child(name)?.child(n)?.attr("val"));
        NoteNumbering { format: val("numFmt").unwrap_or_else(|| usual.into()), start: val("numStart").and_then(|v| v.parse().ok()).unwrap_or(1), restart, place }
    }
    fn number_notes(&mut self, x: &mut Elem, endnotes: bool, n: &NoteNumbering) {
        let restart = match n.restart {
            NoteRestart::Page if !endnotes => "eachPage",
            NoteRestart::Section => "eachSect",
            _ => "continuous",
        };
        let place = match n.place {
            NotePlace::Foot => "pageBottom",
            NotePlace::Beneath => "beneathText",
            NotePlace::End => "docEnd",
        };
        let mut v = vec![("numFmt", n.format.clone()), ("numStart", n.start.clamp(1, 32767).to_string()), ("numRestart", restart.to_string())];
        // The place of the endnotes is not touched.
        if !endnotes {
            v.push(("pos", place.to_string()));
        }
        for (tag, v) in v {
            x.remove(tag);
            // What is usual goes without saying.
            if matches!(&*v, "continuous" | "pageBottom") {
                continue;
            }
            let y = self.e(tag, &[("val", &v)]);
            insert(x, y, &["pos", "numFmt", "numStart", "numRestart", "footnote", "endnote"]);
        }
    }
    /// Where that one goes in the settings, in their order.
    pub(super) fn after_even_and_odd(&self, k: usize, name: &str) -> usize {
        let r = &self.others[k].tree.root;
        let from = AFTER_EVEN_AND_ODD.iter().position(|t| *t == name).map_or(0, |i| i + 1);
        r.children.iter().position(|h| matches!(h, Child::E(y) if AFTER_EVEN_AND_ODD[from..].contains(&y.local()))).unwrap_or(r.children.len())
    }
    /// It goes in the settings and in every section: each program looks in one of them.
    pub fn set_note_numbering(&mut self, sel: Selection, endnotes: bool, n: &NoteNumbering) -> R<Selection> {
        let k = self.setup_settings_part()?;
        let name = if endnotes { "endnotePr" } else { "footnotePr" };
        self.step(sel, false, |e| {
            e.not_recorded();
            let r = &e.others[k].tree.root;
            let id = r.id;
            let old = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is(name)));
            let mut x = match old.map(|i| &r.children[i]) {
                Some(Child::E(x)) => x.clone(),
                _ => e.e(name, &[]),
            };
            e.number_notes(&mut x, endnotes, n);
            match old {
                Some(i) => e.subst(id, i, 1, vec![Child::E(x)]),
                None => {
                    let i = e.after_even_and_odd(k, name);
                    e.subst(id, i, 0, vec![Child::E(x)]);
                }
            }
            let body = e.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
            let id = body.id;
            let ends: Vec<(usize, Elem)> = body.children.iter().enumerate().filter_map(|(i, h)| if let Child::E(x) = h { (x.is("sectPr") || ends_section(x)).then(|| (i, x.clone())) } else { None }).collect();
            for (i, mut x) in ends {
                let s = if x.is("sectPr") { Some(&mut x) } else { x.child_mut("pPr").and_then(|q| q.child_mut("sectPr")) };
                let Some(s) = s else { continue };
                let mut y = s.child(name).cloned().unwrap_or_else(|| e.e(name, &[]));
                e.number_notes(&mut y, endnotes, n);
                s.remove(name);
                insert(s, y, SECTPR_ORDER);
                e.subst(id, i, 1, vec![Child::E(x)]);
            }
            // The numbers are everywhere in the text.
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })
    }

    /// Puts at the cursor the whole of another document, read by `compare::run`.
    pub fn insert_document(&mut self, sel: Selection, p: Patch) -> R<Selection> {
        if p.version != self.version() {
            return Err("el documento ha cambiado mientras se leía el otro: repítelo".into());
        }
        if !self.in_body(sel.1.p) {
            return Err("esto va en el texto del documento".into());
        }
        self.as_one(|e| {
            let mut at = sel;
            let len = e.len(at.1.p);
            // At either end of a paragraph there is no need to split it.
            let whole = at.0 == at.1 && (at.1.i == 0 || at.1.i >= len);
            if !whole {
                at = e.split(at)?;
            }
            let after = whole && at.1.i > 0;
            e.put_patch(at, p, |e, mut new| {
                let (parent, i, x) = e.place(at.1.p)?;
                let tracked = e.doc.track_changes;
                if tracked {
                    for y in &mut new {
                        if let Child::E(y) = y {
                            e.mark_pasted(std::slice::from_mut(y), false);
                        }
                    }
                }
                let empty = !tracked && whole && !after && len == 0 && !ends_section(&x) && !x.elems().any(|y| !y.is("pPr"));
                // What follows the cursor must still be there to go on writing.
                let ends_well = matches!(new.last(), Some(Child::E(y)) if y.is("p"));
                let target = new.iter().rev().find_map(|h| if let Child::E(y) = h { y.is("p").then_some(y.id) } else { None });
                if after && !ends_well {
                    let y = e.e("p", &[]);
                    new.push(Child::E(y));
                }
                e.subst(parent, i + usize::from(after), usize::from(empty && ends_well), new);
                Ok(target)
            })
        })
    }
}
