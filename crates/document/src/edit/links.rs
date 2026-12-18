//! Hyperlinks, bookmarks, cross-references, fields and table of contents.
use super::comments::put_at;
use super::*;

const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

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

impl Editor {
    /// Splits the paragraph at a position all the way to the top. Returns the index where the second part starts.
    fn split_to_top(&mut self, p: &mut Elem, f: &[Font], i: u32) -> usize {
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
    /// New external relationship of the document.
    fn relationship(&mut self, target: &str) -> R<String> {
        let r = ooxml::parts::rels_path(&self.part);
        if !self.q.exists(&r) {
            self.q.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        let id = ooxml::parts::edit(&mut self.q, &r, |a| {
            let used: HashSet<String> = a.root.elems().filter_map(|e| e.attr("Id")).collect();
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
    fn link_elem(&mut self, target: &str) -> R<Elem> {
        let pre = self.pre.clone();
        let mut h = self.e("hyperlink", &[]);
        if let Some(m) = target.strip_prefix('#') {
            h.set_attr(&format!("{pre}:anchor"), m);
        } else {
            let id = self.relationship(target)?;
            h.set_attr("r:id", &id);
        }
        h.set_attr(&format!("{pre}:history"), "1");
        Ok(h)
    }
    pub(super) fn link_elem_pub(&mut self, target: &str) -> R<Elem> {
        self.link_elem(target)
    }
    /// Hyperlink on the selection; with nothing selected, changes the one at the cursor or types `text` linked.
    pub fn set_link(&mut self, sel: Selection, target: &str, text: &str) -> R<Selection> {
        let d = is_valid_target(target).ok_or("esa dirección no vale: pon una web (https://…), un correo o un marcador")?;
        let (a, b) = self.normalized(sel);
        if a.p != b.p {
            return Err("el enlace tiene que estar dentro de un párrafo".into());
        }
        let mut h = self.link_elem(&d)?;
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
                let t: String = if text.trim().is_empty() { d.trim_start_matches("mailto:").to_string() } else { text.chars().filter(|c| !c.is_control()).take(1000).collect() };
                let mut f2 = f.clone();
                let r = e.run(&t, format_at(&x, &f, a.i).as_ref());
                h.children.push(Child::E(r));
                e.paint_link(&mut h);
                put_at(&mut e.tree, &mut x, &mut f2, a.i, vec![h]);
                e.set_paragraph(pp, k, x);
                b.i += t.len() as u32;
                return Ok((b, b));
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
    fn paint_link(&mut self, h: &mut Elem) {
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
    /// Removes the links from the selection or from the cursor, keeping their text.
    pub fn remove_link(&mut self, sel: Selection) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        let ps = self.spans((a, b));
        let mut any = false;
        let r = self.step(sel, false, |e| {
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
                for id in ids {
                    let Some(c) = x.path(id) else { continue };
                    let Some((n, rest)) = c.split_last() else { continue };
                    let Some(parent) = x.at_path_mut(rest) else { continue };
                    let Some(Child::E(mut z)) = parent.children.get(*n).cloned() else { continue };
                    z.walk_mut(&mut |r| {
                        if !r.is("r") {
                            return;
                        }
                        let Some(pr) = r.child_mut("rPr") else { return };
                        if pr.child("rStyle").and_then(|s| s.attr("val")).is_some_and(|v| is_link_style(&v)) {
                            pr.remove("rStyle");
                        }
                        if pr.child("color").and_then(|s| s.attr("val")).is_some_and(|v| matches!(v.to_uppercase().as_str(), "0563C1" | "0000FF" | "000080" | "467886")) {
                            pr.remove("color");
                            pr.remove("u");
                        }
                    });
                    parent.children.splice(*n..*n + 1, z.children.into_iter().filter(|h| !matches!(h, Child::E(y) if y.is("rPr"))));
                }
                e.set_paragraph(pp, k, x);
            }
            Ok(sel)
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
        for p in &self.ids {
            let Some(e) = self.root(*p).find(*p) else { continue };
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
    /// Where a bookmark is, including internal ones such as those of the table of contents.
    pub fn go_to_bookmark(&self, name: &str) -> Option<TextPos> {
        let name = name.trim_start_matches('#');
        let p = self.ids.iter().find(|p| {
            let mut on = false;
            if let Some(e) = self.root(**p).find(**p) {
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
            NewField::Date => ("DATE \\@ \"dd/MM/yyyy\"".to_string(), now().get(..10).map(|f| format!("{}/{}/{}", &f[8..10], &f[5..7], &f[..4])).unwrap_or_default()),
        };
        self.insert_field_xml(sel, &instr, &res)
    }
    pub(super) fn insert_field_xml(&mut self, sel: Selection, instr: &str, res: &str) -> R<Selection> {
        self.step(sel, false, |e| {
            let a = e.delete_sel(sel)?;
            e.reread()?;
            let a = e.outside_deletion(a);
            let (pp, k, mut x) = e.place(a.p)?;
            let mut f = e.fonts(a.p);
            let rpr = format_at(&x, &f, a.i);
            let v = e.field(instr, res, rpr.as_ref());
            put_at(&mut e.tree, &mut x, &mut f, a.i, v);
            e.set_paragraph(pp, k, x);
            e.reread()?;
            let s = TextPos { p: a.p, i: (a.i + res.len() as u32).min(e.len(a.p)) };
            Ok((s, s))
        })
    }
    /// Cross-reference to a bookmark: its text, or the page where it is.
    pub fn insert_reference(&mut self, sel: Selection, name: &str, page: Option<usize>) -> R<Selection> {
        let s = self.go_to_bookmark(name).ok_or("ese marcador ya no está")?;
        match page {
            Some(n) => self.insert_field_xml(sel, &format!("PAGEREF {name} \\h"), &n.to_string()),
            None => {
                let t: String = self.paragraph(s.p).map(|p| p.text()).unwrap_or_default().trim().chars().take(200).collect();
                let t = if t.is_empty() { name.to_string() } else { t };
                self.insert_field_xml(sel, &format!("REF {name} \\h"), &t)
            }
        }
    }

    // ---------- Table of contents ----------

    /// Headings of the body for the table of contents: paragraph, level and text.
    pub fn titles(&self) -> Vec<(u32, u8, String)> {
        let mut v = vec![];
        for s in &self.doc.sections {
            for b in &s.blocks {
                let Block::Paragraph(p) = b else { continue };
                let Some(n) = p.prop.outline.filter(|n| *n < 3) else { continue };
                let t: String = p.text().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
                if !t.is_empty() && p.id != 0 {
                    v.push((p.id, n, t));
                }
            }
        }
        v
    }
    /// The existing table of contents: its element and where it is in the body.
    fn current_toc(&self) -> Option<(u32, usize)> {
        let body = self.tree.root.child("body")?;
        body.children.iter().enumerate().find_map(|(i, h)| {
            let Child::E(x) = h else { return None };
            let g = x.child("sdtPr")?.child("docPartObj")?.child("docPartGallery")?.attr("val")?;
            (x.is("sdt") && g == "Table of Contents").then_some((body.id, i))
        })
    }
    pub fn has_toc(&self) -> bool {
        self.current_toc().is_some()
    }
    /// The new table of contents, with its bookmarks on the headings. `page` gives the page of a paragraph.
    fn build_toc(&mut self, page: &dyn Fn(u32) -> Option<usize>) -> R<Elem> {
        let titles = self.titles();
        let width = self.doc.sections.first().map_or(451., |s| s.width - s.margin[1] - s.margin[3]);
        let pos = ((width * 20.) as i32).to_string();
        let mut sdt = self.xml("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent/></w:sdt>");
        let mut content = vec![];
        let title = self.xml("<w:p><w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>Índice</w:t></w:r></w:p>");
        content.push(title);
        let n = titles.len();
        for (k, (p, level, text)) in titles.into_iter().enumerate() {
            // Each heading carries its bookmark so the table of contents jumps to it.
            let mark = self.toc_bookmark(p);
            let mut para = self.xml(&format!(
                "<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/><w:ind w:left=\"{}\"/></w:pPr></w:p>",
                level as u32 * 220
            ));
            if k == 0 {
                para.children.extend(self.field_begin("TOC \\o \"1-3\" \\h \\z \\u"));
            }
            let mut h = self.e("hyperlink", &[("anchor", &mark), ("history", "1")]);
            let t = self.run(&text, None);
            let tab = self.run("\t", None);
            let num = self.run(&page(p).map_or("?".into(), |n| n.to_string()), None);
            h.children.extend([Child::E(t), Child::E(tab), Child::E(num)]);
            para.children.push(Child::E(h));
            if k + 1 == n {
                let r = self.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
                para.children.push(Child::E(r));
            }
            content.push(para);
        }
        if n == 0 {
            let p = self.xml("<w:p><w:r><w:t>No hay títulos: usa los estilos Título 1, 2 o 3.</w:t></w:r></w:p>");
            content.push(p);
        }
        if let Some(c) = sdt.child_mut("sdtContent") {
            c.children = content.into_iter().map(Child::E).collect();
        }
        Ok(sdt)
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
        self.set_paragraph(pp, i, x);
        name
    }
    /// Puts the table of contents before the paragraph at the cursor, or updates it if there is one.
    pub fn insert_toc(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        if let Some((body, i)) = self.current_toc() {
            return self.step(sel, false, |e| {
                let x = e.build_toc(page)?;
                e.subst(body, i, 1, vec![Child::E(x)]);
                Ok(sel)
            });
        }
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (parent, i, _) = self.place(sel.1.p)?;
        if parent != body {
            return Err("el índice va fuera de tablas y cuadros".into());
        }
        self.step(sel, false, |e| {
            let x = e.build_toc(page)?;
            e.subst(body, i, 0, vec![Child::E(x)]);
            Ok(sel)
        })
    }
}
