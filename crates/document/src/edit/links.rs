//! Hyperlinks, bookmarks, cross-references, fields and table of contents.
use super::comments::put_at;
use super::*;

pub(super) const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Fields that can be inserted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewField {
    Page,
    Pages,
    Date,
}

/// Address accepted for a link: web, email or a bookmark (`#name`).
pub fn is_valid_target(s: &str) -> Option<String> {
    let s: String = s.trim().chars().filter(|c| !c.is_control()).take(2000).collect();
    if s.is_empty() || s.contains(char::is_whitespace) && !s.starts_with('#') {
        return None;
    }
    let l = s.to_lowercase();
    if l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") {
        return Some(s);
    }
    if let Some(m) = s.strip_prefix('#') {
        return (!m.is_empty()).then(|| s.clone());
    }
    if s.contains('@') && !s.contains('/') {
        return Some(format!("mailto:{s}"));
    }
    // Without a scheme, as in the browser.
    (s.contains('.') && !s.contains(':')).then(|| format!("https://{s}"))
}
/// Valid bookmark name.
pub fn bookmark_name(s: &str) -> String {
    let mut n: String = s.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    if !n.chars().next().is_some_and(char::is_alphabetic) {
        n.insert(0, 'M');
        n.truncate(40);
    }
    n
}
fn is_link_style(v: &str) -> bool {
    let v = v.to_lowercase();
    v.contains("hyperlink") || v.contains("hipervnculo") || v.contains("hipervínculo") || v.contains("internetlink")
}

/// The letters of what was a link do not look like one.
pub(super) fn unlinked(z: &mut Elem) {
    z.walk_mut(&mut |r| {
        if !r.is("r") {
            return;
        }
        if let Some(pr) = r.child_mut("rPr") {
            without_look(pr);
        }
    });
}
fn without_look(pr: &mut Elem) {
    if pr.child("rStyle").and_then(|s| s.attr("val")).is_some_and(|v| is_link_style(&v)) {
        pr.remove("rStyle");
    }
    if pr.child("color").and_then(|s| s.attr("val")).is_some_and(|v| matches!(v.to_uppercase().as_str(), "0563C1" | "0000FF" | "000080" | "467886")) {
        pr.remove("color");
        pr.remove("u");
    }
}
/// The format of what is typed at a position: after a link, that of its letters without the look of a link.
pub(super) fn format_typed(p: &Elem, f: &[Font], i: u32) -> Option<Elem> {
    let mut r = format_at(p, f, i)?;
    if leaves_link(p, f, i) {
        without_look(&mut r);
    }
    Some(r).filter(|r| !r.children.is_empty())
}
/// From where to where a link goes in the text of its paragraph.
fn link_span(p: &Elem, f: &[Font], id: u32) -> Option<(u32, u32)> {
    let mut its = HashSet::new();
    p.find(id)?.walk(&mut |x| {
        its.insert(x.id);
    });
    runs(f).filter(|(_, x)| x.id != 0 && x.len > 0 && its.contains(&x.id)).map(|(a, x)| (a, a + x.len)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

impl Editor {
    /// Splits the paragraph at a position all the way to the top. Returns the index where the second part starts.
    pub(super) fn split_to_top(&mut self, p: &mut Elem, f: &[Font], i: u32) -> usize {
        let Some((c, m)) = point(p, f, i) else {
            return if i == 0 { after_ppr(p) } else { p.children.len() };
        };
        let Some(e) = p.at_path_mut(&c[..1]) else { return p.children.len() };
        if c.len() == 1 {
            return c[0] + !matches!(m, Cut::Before) as usize;
        }
        let n = cut(&mut self.tree, e, &c[1..], m);
        let excess = stub(e);
        let mut pos = c[0];
        if excess {
            p.children.remove(pos);
        } else {
            pos += 1;
        }
        if !stub(&n) {
            p.children.insert(pos, Child::E(n));
        }
        pos
    }
    /// New external relationship of a part.
    pub(super) fn relationship(&mut self, part: &str, target: &str) -> R<String> {
        let r = ooxml::parts::rels_path(part);
        if !self.q.exists(&r) {
            self.q.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        let id = ooxml::parts::edit(&mut self.q, &r, |a| {
            let used = ooxml::parts::used_ids(&a.root);
            let id = (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default();
            let pre = a.root.prefix().to_string();
            let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
            e.set_attr("Id", &id);
            e.set_attr("Type", &format!("{R_NS}/hyperlink"));
            e.set_attr("Target", target);
            e.set_attr("TargetMode", "External");
            a.root.children.push(Child::E(e));
            Ok(id)
        })
        .map_err(err)?;
        self.q.refresh();
        if self.tree.root.attr("xmlns:r").is_none() {
            self.tree.root.set_attr("xmlns:r", R_NS);
        }
        Ok(id)
    }
    fn link_elem(&mut self, part: &str, target: &str) -> R<Elem> {
        let pre = self.pre.clone();
        let mut h = self.e("hyperlink", &[]);
        if let Some(m) = target.strip_prefix('#') {
            h.set_attr(&format!("{pre}:anchor"), m);
        } else {
            let id = self.relationship(part, target)?;
            if part != self.part {
                h.set_attr("xmlns:r", R_NS);
            }
            h.set_attr("r:id", &id);
        }
        h.set_attr(&format!("{pre}:history"), "1");
        Ok(h)
    }
    pub(super) fn link_elem_pub(&mut self, target: &str) -> R<Elem> {
        self.link_elem(&self.part.clone(), target)
    }
    /// Hyperlink on the selection; with nothing selected, changes the one at the cursor or types `text` linked.
    pub fn set_link(&mut self, sel: Selection, target: &str, text: &str) -> R<Selection> {
        let d = is_valid_target(target).ok_or("esa dirección no vale: pon una web (https://…), un correo o un marcador")?;
        self.link_to(sel, d, text)
    }
    /// The same, to a file. It is only written: who opens it is who asks.
    pub fn set_file_link(&mut self, sel: Selection, target: &str, text: &str) -> R<Selection> {
        let d = target.trim().replace(' ', "%20");
        if !ooxml::is_file_link(&d) {
            return Err("ese no es el nombre de un archivo".into());
        }
        self.link_to(sel, d, text)
    }
    /// The same, to the paragraph of a heading, whatever is written in it later.
    pub fn set_heading_link(&mut self, sel: Selection, heading: u32, text: &str) -> R<Selection> {
        let n = len(&self.fonts(heading));
        self.as_one(|e| {
            let mut name = String::new();
            e.step(sel, false, |e| {
                name = e.hidden_bookmark(heading, 0, n)?;
                e.reread()?;
                Ok(sel)
            })?;
            e.link_to(sel, format!("#{name}"), text)
        })
    }
    fn link_to(&mut self, sel: Selection, d: String, text: &str) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        if a.p != b.p {
            return Err("el enlace tiene que estar dentro de un párrafo".into());
        }
        let mut h = self.link_elem(&self.part_at(a.p), &d)?;
        self.step(sel, false, |e| {
            let (pp, k, mut x) = e.place(a.p)?;
            let f = e.fonts(a.p);
            let mut b = b;
            if a == b {
                // The link already at the cursor changes its target.
                let inside = runs(&f).filter(|(i, y)| y.id != 0 && *i <= a.i && a.i <= i + y.len).find_map(|(_, y)| {
                    let c = x.path(y.id)?;
                    (1..c.len()).find_map(|n| x.at_path(&c[..n]).filter(|z| z.is("hyperlink")).map(|z| z.id))
                });
                if let Some(id) = inside.filter(|id| e.is_kept_link(&x, *id)) {
                    // Another link with the same text, and this one struck out.
                    let s = link_span(&x, &f, id).ok_or("no se encuentra el enlace")?;
                    let gone: u32 = runs(&f).filter(|(i, y)| y.deleted && *i >= s.0 && *i < a.i).map(|(i, y)| y.len.min(a.i - i)).sum();
                    let at = e.redo_stretch(&mut x, s, Some(h))?;
                    e.set_paragraph(pp, k, x);
                    let c = TextPos { i: at + a.i - s.0 - gone, ..a };
                    return Ok((c, c));
                }
                if let Some(id) = inside {
                    let old = x.find_mut(id).ok_or("no se encuentra el enlace")?;
                    old.remove_attr("anchor");
                    old.remove_attr("r:id");
                    for (k2, v) in h.attr("anchor").map(|v| ("anchor", v)).into_iter().chain(h.attr("r:id").map(|v| ("r:id", v))) {
                        let n = if k2 == "r:id" { "r:id".to_string() } else { format!("{}:{k2}", e.pre) };
                        old.set_attr(&n, &v);
                    }
                    e.set_paragraph(pp, k, x);
                    return Ok(sel);
                }
                // Inside what is struck out, after it.
                let a = e.outside_deletion(a);
                b = a;
                let t: String = if text.trim().is_empty() { d.trim_start_matches("mailto:").to_string() } else { text.chars().filter(|c| !c.is_control()).take(1000).collect() };
                let r = e.run(&t, format_at(&x, &f, a.i).as_ref());
                h.children.push(Child::E(r));
                e.paint_link(&mut h);
                if e.doc.track_changes {
                    e.wrap_inserted(&mut h);
                    open_at(&mut x, &f, a.i);
                    b.i = e.put_outside(&mut x, &f, a.i, h, false) + t.len() as u32;
                    e.set_paragraph(pp, k, x);
                    return Ok((b, b));
                }
                // Not in what somebody has inserted, where there can be no links.
                open_at(&mut x, &f, a.i);
                b.i = e.put_outside(&mut x, &f, a.i, h, false) + t.len() as u32;
                e.set_paragraph(pp, k, x);
                return Ok((b, b));
            }
            if e.doc.track_changes {
                let gone: u32 = runs(&f).filter(|(i, y)| y.deleted && *i < b.i && i + y.len > a.i).map(|(i, y)| (i + y.len).min(b.i) - i.max(a.i)).sum();
                let at = e.redo_stretch(&mut x, (a.i, b.i), Some(h))?;
                e.set_paragraph(pp, k, x);
                return Ok((TextPos { i: at, ..a }, TextPos { i: at + b.i - a.i - gone, ..a }));
            }
            let kb = e.split_to_top(&mut x, &f, b.i);
            let n0 = x.children.len();
            let ka = e.split_to_top(&mut x, &f, a.i);
            let kb = kb + (x.children.len() - n0);
            let middle: Vec<Child> = x.children.drain(ka..kb).collect();
            for m in middle {
                match m {
                    // No links inside links.
                    Child::E(y) if y.is("hyperlink") => h.children.extend(y.children),
                    o => h.children.push(o),
                }
            }
            e.paint_link(&mut h);
            x.children.insert(ka, Child::E(h));
            e.set_paragraph(pp, k, x);
            Ok((a, b))
        })
    }
    /// Where a picture or a shape takes who clicks it: its own link, or that of the text it is in.
    pub fn object_link(&self, id: u32) -> Option<String> {
        self.doc_object_link(id).map(|l| l.to_string())
    }
    fn doc_object_link(&self, id: u32) -> Option<Arc<str>> {
        let root = self.root(id);
        let c = root.path(id)?;
        let p = (0..c.len()).rev().find_map(|k| root.at_path(&c[..k]).filter(|x| x.is("p")))?.id;
        let p = self.paragraph(p)?;
        let mut i = 0;
        for r in &p.chunks {
            if matches!(r.content, RunContent::Object(_)) && runs(&p.fonts).any(|(a, y)| a == i && y.id == id) {
                return r.prop.link.clone();
            }
            i += r.content.len() as u32;
        }
        None
    }
    /// Gives a picture or a shape a link, or takes it away.
    pub fn set_object_link(&mut self, sel: Selection, id: u32, target: Option<&str>) -> R<Selection> {
        let d = match target {
            Some(t) => Some(is_valid_target(t).ok_or("esa dirección no vale: pon una web (https://…), un correo o un marcador")?),
            None => None,
        };
        let part = self.part_at(id);
        let rel = d.map(|d| self.relationship(&part, &d)).transpose()?;
        self.as_one(|e| {
            let wrapped = rel.is_none().then(|| {
                let root = e.root(id);
                let c = root.path(id)?;
                (0..c.len()).rev().find_map(|k| root.at_path(&c[..k]).filter(|x| x.is("hyperlink"))).map(|x| x.id)
            });
            let s = e.with_drawing(sel, id, |e, d| {
                let m = super::objects::frame_mut(d).ok_or("dibujo no válido")?;
                // LibreOffice writes it in both places.
                if let Some(x) = super::objects::figure_mut(m).and_then(|f| f.child_mut("nvPicPr")).and_then(|x| x.child_mut("cNvPr")) {
                    x.remove("hlinkClick");
                }
                let x = m.child_mut("docPr").ok_or("dibujo no válido")?;
                x.remove("hlinkClick");
                if let Some(r) = &rel {
                    let h = e.tree.from_text(&format!("<a:hlinkClick xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{R_NS}\" r:id=\"{r}\"/>"));
                    x.children.insert(0, Child::E(h));
                }
                Ok(())
            })?;
            let Some(Some(link)) = wrapped else { return Ok(s) };
            // It was in the link of the text.
            let root = e.root(link);
            let c = root.path(link).ok_or("no se encuentra el enlace")?;
            let p = (0..c.len()).rev().find_map(|k| root.at_path(&c[..k]).filter(|x| x.is("p"))).ok_or("no se encuentra el enlace")?.id;
            e.step(s, false, |e| {
                let (pp, k, mut x) = e.place(p)?;
                let c = x.path(link).ok_or("no se encuentra el enlace")?;
                let (n, rest) = c.split_last().ok_or("no se encuentra el enlace")?;
                let parent = x.at_path_mut(rest).ok_or("no se encuentra el enlace")?;
                if let Child::E(h) = parent.children.remove(*n) {
                    parent.children.splice(*n..*n, h.children);
                }
                e.set_paragraph(pp, k, x);
                Ok(s)
            })
        })
    }
    /// Formats a single run.
    pub(super) fn format_run(&mut self, r: &mut Elem, v: &[CharFormat]) {
        let mut pr = match r.child("rPr") {
            Some(p) => p.clone(),
            None => self.e("rPr", &[]),
        };
        self.character(&mut pr, v);
        r.remove("rPr");
        r.children.insert(0, Child::E(pr));
    }
    /// Link colour and underline on the runs.
    pub(super) fn paint_link(&mut self, h: &mut Elem) {
        let mut v = vec![];
        h.walk(&mut |r| {
            if r.is("r") {
                v.push(r.id);
            }
        });
        for id in v {
            let Some(mut r) = h.find(id).cloned() else { continue };
            self.format_run(&mut r, &[CharFormat::Color(Some(0x0563C1)), CharFormat::Underline(true)]);
            if let Some(x) = h.find_mut(id) {
                *x = r;
            }
        }
    }
    /// With the changes tracked, a link with something that this author has not just inserted.
    fn is_kept_link(&self, p: &Elem, id: u32) -> bool {
        self.doc.track_changes && p.find(id).is_some_and(|z| !self.not_own(z).is_empty()) && changes::rev_of(p, id).is_none_or(|r| !r.is("ins") || !self.is_own(r))
    }
    /// Removes the links from the selection or from the cursor, keeping their text.
    pub fn remove_link(&mut self, sel: Selection) -> R<Selection> {
        let (a, b) = self.reach(sel);
        let ps = self.spans((a, b));
        let mut any = false;
        let r = self.step(sel, false, |e| {
            let mut to = [sel.0, sel.1];
            for p in ps {
                let f = e.fonts(p);
                let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { len(&f) });
                let (pp, k, mut x) = e.place(p)?;
                let mut ids = vec![];
                for (i, y) in runs(&f).filter(|(i, y)| y.id != 0 && *i <= h && d <= i + y.len) {
                    let _ = i;
                    if let Some(c) = x.path(y.id) {
                        for n in 1..c.len() {
                            if let Some(z) = x.at_path(&c[..n]).filter(|z| z.is("hyperlink")) {
                                if !ids.contains(&z.id) {
                                    ids.push(z.id);
                                }
                            }
                        }
                    }
                }
                if ids.is_empty() {
                    continue;
                }
                any = true;
                let (kept, ids): (Vec<u32>, Vec<u32>) = ids.into_iter().partition(|id| e.is_kept_link(&x, *id));
                for id in ids {
                    let Some(c) = x.path(id) else { continue };
                    let Some((n, rest)) = c.split_last() else { continue };
                    let Some(parent) = x.at_path_mut(rest) else { continue };
                    let Some(Child::E(mut z)) = parent.children.get(*n).cloned() else { continue };
                    unlinked(&mut z);
                    parent.children.splice(*n..*n + 1, z.children.into_iter().filter(|h| !matches!(h, Child::E(y) if y.is("rPr"))));
                }
                e.set_paragraph(pp, k, x);
                // The same text without a link, and that of the link struck out.
                for id in kept {
                    e.reread()?;
                    let f = e.fonts(p);
                    let (pp, k, mut x) = e.place(p)?;
                    let Some((d, h)) = link_span(&x, &f, id) else { continue };
                    let at = e.redo_stretch(&mut x, (d, h), None)?;
                    e.set_paragraph(pp, k, x);
                    let gone = |i: u32| runs(&f).filter(|(a, y)| y.deleted && *a >= d && *a < i).map(|(a, y)| y.len.min(i - a)).sum::<u32>();
                    for t in to.iter_mut().filter(|t| t.p == p && t.i > d) {
                        t.i = if t.i <= h { at + t.i - d - gone(t.i) } else { at + t.i - d - gone(h) };
                    }
                }
            }
            Ok((to[0], to[1]))
        })?;
        if !any {
            return Err("ahí no hay ningún enlace".into());
        }
        Ok(r)
    }
    /// Target of the link at a position.
    pub fn link_at(&self, s: TextPos) -> Option<String> {
        let p = self.paragraph(s.p)?;
        let mut q = 0;
        for t in &p.chunks {
            let end = q + t.content.len() as u32;
            if q <= s.i && s.i <= end && t.prop.link.is_some() {
                return t.prop.link.as_deref().map(String::from);
            }
            q = end;
        }
        None
    }

    // ---------- Bookmarks and references ----------

    /// Bookmarks of the document with the paragraph they start in; not the internal ones (`_…`).
    pub fn bookmarks(&self) -> Vec<(String, TextPos)> {
        let mut v = vec![];
        let all = self.paragraph_elems();
        for p in &self.ids {
            let Some(e) = all.get(p) else { continue };
            e.walk(&mut |x| {
                if x.is("bookmarkStart") {
                    if let Some(n) = x.attr("name").filter(|n| !n.starts_with('_')) {
                        v.push((n, TextPos { p: *p, i: 0 }));
                    }
                }
            });
        }
        v
    }
    /// Every paragraph in the tree of its part, to look at all of them in one go.
    pub(super) fn paragraph_elems(&self) -> HashMap<u32, &Elem> {
        let mut m = HashMap::with_capacity(self.ids.len());
        for r in [&self.tree.root].into_iter().chain(self.others.iter().map(|p| &p.tree.root)) {
            r.walk(&mut |x| {
                if x.is("p") {
                    m.insert(x.id, x);
                }
            });
        }
        m
    }
    /// Where a bookmark is, including internal ones such as those of the table of contents.
    pub fn go_to_bookmark(&self, name: &str) -> Option<TextPos> {
        let name = name.trim_start_matches('#');
        let all = self.paragraph_elems();
        let p = self.ids.iter().find(|p| {
            let mut on = false;
            if let Some(e) = all.get(p) {
                e.walk(&mut |x| on |= x.is("bookmarkStart") && x.attr("name").as_deref() == Some(name));
            }
            on
        })?;
        Some(TextPos { p: *p, i: 0 })
    }
    pub fn set_bookmark(&mut self, sel: Selection, name: &str) -> R<Selection> {
        let n = bookmark_name(name);
        if self.go_to_bookmark(&n).is_some() {
            return Err(format!("ya hay un marcador «{n}»"));
        }
        let (a, b) = self.normalized(sel);
        self.step(sel, false, |e| {
            let id = e.annotation_id();
            let begin = e.e("bookmarkStart", &[("id", &id), ("name", &n)]);
            let end = e.e("bookmarkEnd", &[("id", &id)]);
            let (pb, ib, mut x) = e.place(b.p)?;
            let mut f = e.fonts(b.p);
            put_at(&mut e.tree, &mut x, &mut f, b.i, vec![end]);
            if a.p == b.p {
                put_at(&mut e.tree, &mut x, &mut f, a.i, vec![begin]);
                e.set_paragraph(pb, ib, x);
            } else {
                e.set_paragraph(pb, ib, x);
                let (pa, ia, mut y) = e.place(a.p)?;
                let mut f = e.fonts(a.p);
                put_at(&mut e.tree, &mut y, &mut f, a.i, vec![begin]);
                e.set_paragraph(pa, ia, y);
            }
            Ok(sel)
        })
    }
    /// Complex field with its last result already set.
    pub(super) fn field(&mut self, instr: &str, result: &str, rpr: Option<&Elem>) -> Vec<Elem> {
        let mut v = vec![];
        let pr = |e: &mut Self| rpr.map(|r| e.tree.copy(r));
        for (k, x) in [("begin", ""), ("instr", instr), ("separate", ""), ("res", result), ("end", "")] {
            let mut r = self.e("r", &[]);
            if let Some(p) = pr(self) {
                r.children.push(Child::E(p));
            }
            match k {
                "instr" => {
                    let mut t = self.e("instrText", &[]);
                    t.set_text(&format!(" {x} "));
                    t.set_attr("xml:space", "preserve");
                    r.children.push(Child::E(t));
                }
                "res" => r.children.extend(self.content(x)),
                _ => {
                    let f = self.e("fldChar", &[("fldCharType", k)]);
                    r.children.push(Child::E(f));
                }
            }
            v.push(r);
        }
        v
    }
    /// Page number, total pages or date at the cursor.
    pub fn insert_field(&mut self, sel: Selection, c: NewField, page: usize, total: usize) -> R<Selection> {
        let (instr, res) = match c {
            NewField::Page => ("PAGE".to_string(), page.to_string()),
            NewField::Pages => ("NUMPAGES".to_string(), total.to_string()),
            NewField::Date => {
                let language = self.language_here(sel.1);
                let picture = crate::fields::default_picture(&language, false);
                (format!("DATE \\@ \"{picture}\""), crate::fields::now_as(&picture, &language))
            }
        };
        self.insert_field_xml(sel, &instr, &res)
    }
    /// The language of the text at a place, or of what is typed in an empty paragraph, if it has its own.
    pub fn language_at(&self, at: TextPos) -> Option<String> {
        Self::language_in(self.paragraph(at.p)?, at.i)
    }
    /// The same, with the paragraph at hand.
    pub(super) fn language_in(p: &Paragraph, i: u32) -> Option<String> {
        let mut end = 0;
        let here = p.chunks.iter().find(|t| {
            if let crate::RunContent::Text(x) = &t.content {
                end += x.len() as u32;
            }
            i <= end
        });
        let empty = p.chunks.is_empty().then_some(p.end.lang);
        here.into_iter().chain(p.chunks.first()).map(|t| t.prop.lang).chain(empty).find_map(crate::lang::name).map(|l| l.to_string())
    }
    /// [`Editor::language_at`], or that of an empty paragraph, or the one new text is marked with.
    pub(super) fn language_here(&self, at: TextPos) -> String {
        self.language_at(at).or_else(|| crate::lang::name(self.paragraph(at.p)?.end.lang).map(|l| l.to_string())).unwrap_or_else(|| ooxml::text_language().to_string())
    }
    /// The date of today in one of Word's pictures: as text, or as a field that is updated.
    pub fn insert_date(&mut self, sel: Selection, picture: &str, language: &str, updated: bool) -> R<Selection> {
        let shown = crate::fields::now_as(picture, language);
        if updated {
            return self.insert_field_xml(sel, &format!("DATE \\@ \"{}\"", picture.replace(['"', '\\'], "")), &shown);
        }
        // Its own undo step, apart from what is typed before and after.
        self.close_step();
        let s = self.write(sel, &shown, &[])?;
        self.close_step();
        Ok(s)
    }
    /// Whether the letter after a place is in a link.
    pub(super) fn in_link_at(&self, at: TextPos) -> bool {
        let f = self.fonts(at.p);
        let x = runs(&f).find(|(a, x)| at.i >= *a && at.i < a + x.len).map(|x| x.1.id);
        x.is_some_and(|id| id != 0 && self.place(at.p).is_ok_and(|(_, _, p)| in_link(&p, id)))
    }
    /// Whether a link is being written over, up to a place.
    pub fn is_over_link(&self, at: TextPos) -> bool {
        self.over_link.is_some_and(|l| l.0 == at)
    }
    /// It goes on up to another place, after what was written has been corrected.
    pub fn goes_on_over_link(&mut self, at: TextPos) {
        let ends = self.place(at.p).is_ok_and(|(_, _, p)| leaves_link(&p, &self.fonts(at.p), at.i));
        self.over_link = ends.then_some((at, true));
    }
    /// Where the cursor goes when the step made since the mark is undone and when it is done again,
    /// instead of over what it changed.
    pub fn step_leaves_cursor(&mut self, mark: u64, undone: Selection, done: Selection) {
        let gap = self.done.iter().rev().find(|u| u.id < mark).and_then(|u| u.gap.as_ref()?.moved(undone.1, done.1));
        if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) {
            (u.before, u.after, u.gap) = (undone, done, gap);
        }
    }
    /// What is typed next is not undone together with what came before.
    pub fn close_step(&mut self) {
        if let Some(u) = self.done.last_mut() {
            u.opened = false;
        }
    }
    pub(super) fn insert_field_xml(&mut self, sel: Selection, instr: &str, res: &str) -> R<Selection> {
        self.step(sel, false, |e| e.put_field(sel, instr, res))
    }
    /// A field in place of the selection, inside a step.
    pub(super) fn put_field(&mut self, sel: Selection, instr: &str, res: &str) -> R<Selection> {
        self.put_field_runs(sel, |e, rpr| e.field(instr, res, rpr))
    }
    /// The same for one made of any runs, which shows `res`.
    pub(super) fn put_field_runs(&mut self, sel: Selection, runs: impl FnOnce(&mut Self, Option<&Elem>) -> Vec<Elem>) -> R<Selection> {
        let sel = self.out_of_cap(sel);
        let look = self.look_of(sel);
        let a = self.delete_before(sel)?;
        self.reread()?;
        let a = self.outside_deletion(a);
        let (pp, k, mut x) = self.place(a.p)?;
        let mut f = self.fonts(a.p);
        // Inside the result of another field it would be lost with it: after that field.
        let worked_out = |c: &&Field| !super::contents::first_word(&super::references::instruction(&x, c), "HYPERLINK");
        let a = fields(&x).iter().filter(worked_out).filter_map(|c| super::references::result_span(&f, c)).find(|(b, e)| *b < a.i && a.i < *e).map_or(a, |(_, e)| TextPos { p: a.p, i: e });
        let rpr = look.unwrap_or_else(|| format_typed(&x, &f, a.i));
        let v = runs(self, rpr.as_ref());
        let before = len(&f);
        let at = self.put_new(&mut x, &mut f, a.i, v);
        self.set_paragraph(pp, k, x);
        self.reread()?;
        // One that is worked out, as a page number, takes a single place.
        let s = TextPos { p: a.p, i: (at + self.len(a.p).saturating_sub(before)).min(self.len(a.p)) };
        Ok((s, s))
    }
    /// Cross-reference to a bookmark: its text, or the page where it is.
    pub fn insert_reference(&mut self, sel: Selection, name: &str, page: Option<usize>, link: bool) -> R<Selection> {
        let s = self.go_to_bookmark(name).ok_or("ese marcador ya no está")?;
        let link = if link { " \\h" } else { "" };
        match page {
            Some(n) => self.insert_field_xml(sel, &format!("PAGEREF {name}{link}"), &self.page_label(n)),
            None => {
                // What is marked; if only a place is, its paragraph.
                let marked = self.bookmark_text(name);
                let t = marked.unwrap_or_else(|| self.paragraph(s.p).map(|p| p.text()).unwrap_or_default().trim().chars().take(200).collect());
                let t = if t.is_empty() { name.to_string() } else { t };
                self.insert_field_xml(sel, &format!("REF {name}{link}"), &t)
            }
        }
    }

    pub(super) fn field_begin(&mut self, instr: &str) -> Vec<Child> {
        let mut v = self.field(instr, "", None);
        v.truncate(3);
        v.into_iter().map(Child::E).collect()
    }
    /// `_Toc…` bookmark of a heading, setting it if it has none.
    pub(super) fn toc_bookmark(&mut self, p: u32) -> String {
        let Ok((pp, i, mut x)) = self.place(p) else { return String::new() };
        if let Some(n) = x.elems().filter(|y| y.is("bookmarkStart")).filter_map(|y| y.attr("name")).find(|n| n.starts_with("_Toc")) {
            return n;
        }
        let id = self.annotation_id();
        let name = format!("_Toc{}", 100_000_000 + id.parse::<u64>().unwrap_or(0));
        let begin = self.e("bookmarkStart", &[("id", &id), ("name", &name)]);
        let end = self.e("bookmarkEnd", &[("id", &id)]);
        let k = after_ppr(&x);
        x.children.insert(k, Child::E(begin));
        x.children.push(Child::E(end));
        // The bookmark does not change the text: it can also go in a protected section.
        let before = std::mem::replace(&mut self.on_sections, true);
        self.set_paragraph(pp, i, x);
        self.on_sections = before;
        name
    }
}
