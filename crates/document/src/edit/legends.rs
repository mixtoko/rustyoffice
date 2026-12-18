//! Captions (numbered with a `SEQ` field) and the table of figures built from them.
use super::*;

/// The sequence name of a caption label: what Word and LibreOffice accept as an identifier.
pub fn sequence_name(tag: &str) -> String {
    let n: String = tag.trim().chars().take(40).map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    if n.is_empty() { "Ilustracion".into() } else { n }
}

/// Whether a field instruction is `SEQ name`.
fn is_sequence(instr: &str, name: &str) -> bool {
    let mut t = instr.split_whitespace();
    t.next().is_some_and(|x| x.eq_ignore_ascii_case("SEQ")) && t.next().is_some_and(|x| x.trim_matches('"') == name)
}

/// Whether the paragraph holds a `SEQ name` field, simple or complex.
fn has_sequence(x: &Elem, name: &str) -> bool {
    let mut on = false;
    x.walk(&mut |y| {
        if (y.is("fldSimple") && y.attr("instr").is_some_and(|i| is_sequence(&i, name))) || (y.is("instrText") && is_sequence(&y.text(), name)) {
            on = true;
        }
    });
    on
}

impl Editor {
    fn paragraphs_with_sequence(&self, name: &str) -> Vec<u32> {
        self.ids.iter().copied().filter(|p| self.place(*p).is_ok_and(|(_, _, x)| has_sequence(&x, name))).collect()
    }

    /// Adds a caption paragraph («Ilustración 3: texto») below the paragraph at the cursor,
    /// or below the table it is in, and renumbers the captions after it.
    pub fn insert_caption(&mut self, sel: Selection, tag: &str, text: &str) -> R<Selection> {
        let tag: String = tag.chars().filter(|c| !c.is_control()).take(40).collect();
        let text: String = text.chars().filter(|c| !c.is_control()).take(1000).collect();
        let name = sequence_name(&tag);
        let p = sel.1.p;
        let k = *self.order.get(&p).ok_or("el cursor no está en el documento")?;
        // Below the outermost table holding the cursor, else below its paragraph.
        let r = self.root(p);
        let c = r.path(p).ok_or("el cursor no está en el documento")?;
        let (parent, i) = match (1..c.len()).find(|n| r.at_path(&c[..*n]).is_some_and(|x| x.is("tbl"))) {
            Some(n) => (r.at_path(&c[..n - 1]).ok_or("tabla sin padre")?.id, c[n - 1]),
            None => {
                let (pp, i, _) = self.place(p)?;
                (pp, i)
            }
        };
        let con = self.paragraphs_with_sequence(&name);
        let before = con.iter().filter(|q| self.order.get(q).is_some_and(|o| *o <= k)).count();
        let after: Vec<u32> = con.iter().copied().filter(|q| self.order.get(q).is_some_and(|o| *o > k)).collect();
        let style = self.styles().into_iter().find(|e| e.0 == "+caption" || e.1 == "Leyenda").map(|e| e.0);
        self.step(sel, false, |e| {
            // Later captions move up by one (only simple fields carry a result we can renumber).
            for (j, q) in after.iter().enumerate() {
                let (pp, i, mut x) = e.place(*q)?;
                let n = (before + j + 2).to_string();
                let mut changes = false;
                for f in x.elems_mut().filter(|f| f.is("fldSimple") && f.attr("instr").is_some_and(|i| is_sequence(&i, &name))) {
                    if let Some(t) = f.elems_mut().filter(|r| r.is("r")).find_map(|r| r.elems_mut().find(|t| t.is("t"))) {
                        set_t(t, &n);
                        changes = true;
                    }
                }
                if changes {
                    e.set_paragraph(pp, i, x);
                }
            }
            let id = match &style {
                Some(k) => Some(e.style_id(k)?),
                None => None,
            };
            let ppr = id.map_or(String::new(), |id| format!("<w:pPr><w:pStyle w:val=\"{}\"/></w:pPr>", ooxml::tree::escape(&id)));
            let rest = if text.trim().is_empty() { String::new() } else { format!(": {}", text.trim()) };
            let x = e.xml(&format!(
                "<w:p>{ppr}<w:r><w:t xml:space=\"preserve\">{} </w:t></w:r><w:fldSimple w:instr=\" SEQ {name} \\* ARABIC \"><w:r><w:t>{}</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                ooxml::tree::escape(&tag),
                before + 1,
                ooxml::tree::escape(&rest)
            ));
            let new = x.id;
            e.subst(parent, i + 1, 0, vec![Child::E(x)]);
            let s = TextPos { p: new, i: 0 };
            Ok((s, s))
        })
    }

    /// The table of figures that is already there for `name`: its element and place in the body.
    fn current_table_of_figures(&self, name: &str) -> Option<(u32, usize)> {
        let body = self.tree.root.child("body")?;
        body.children.iter().enumerate().find_map(|(i, h)| {
            let Child::E(x) = h else { return None };
            let g = x.child("sdtPr")?.child("docPartObj")?.child("docPartGallery")?.attr("val")?;
            let mut own = false;
            x.walk(&mut |y| {
                if y.is("instrText") && y.text().contains(&format!("\\c \"{name}\"")) {
                    own = true;
                }
            });
            (x.is("sdt") && g == "Table of Figures" && own).then_some((body.id, i))
        })
    }

    /// Puts the table of figures for a caption label before the cursor, or updates it.
    /// `page` gives the page of a paragraph.
    pub fn insert_table_of_figures(&mut self, sel: Selection, tag: &str, title: &str, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let name = sequence_name(tag);
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        let entries: Vec<(u32, String)> = self.paragraphs_with_sequence(&name).into_iter().filter_map(|p| Some((p, self.paragraph(p)?.text()))).take(5000).collect();
        let make = |e: &mut Editor| -> R<Elem> {
            let width = e.doc.sections.first().map_or(451., |s| s.width - s.margin[1] - s.margin[3]);
            let pos = ((width * 20.) as i32).to_string();
            let mut sdt = e.xml("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Figures\"/></w:docPartObj></w:sdtPr><w:sdtContent/></w:sdt>");
            let mut content = vec![];
            if !title.trim().is_empty() {
                let mut t = e.xml("<w:p><w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr></w:p>");
                let r = e.xml("<w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr></w:r>");
                let mut r = r;
                r.children.extend(e.content(title.trim()));
                t.children.push(Child::E(r));
                content.push(t);
            }
            let mut para = e.xml(&format!("<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/></w:pPr></w:p>"));
            para.children.extend(e.field_begin(&format!("TOC \\h \\z \\c \"{name}\"")));
            let n = entries.len();
            for (k, (p, text)) in entries.iter().enumerate() {
                if k > 0 {
                    para = e.xml(&format!("<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/></w:pPr></w:p>"));
                }
                let mark = e.toc_bookmark(*p);
                let mut h = e.e("hyperlink", &[("anchor", &mark), ("history", "1")]);
                let t = e.run(text, None);
                let tab = e.run("\t", None);
                let num = e.run(&page(*p).map_or("?".into(), |n| n.to_string()), None);
                h.children.extend([Child::E(t), Child::E(tab), Child::E(num)]);
                para.children.push(Child::E(h));
                if k + 1 < n {
                    content.push(para.clone());
                }
            }
            if n == 0 {
                let r = e.run("No hay leyendas de este tipo.", None);
                para.children.push(Child::E(r));
            }
            let end = e.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
            para.children.push(Child::E(end));
            content.push(para);
            if let Some(c) = sdt.child_mut("sdtContent") {
                c.children = content.into_iter().map(Child::E).collect();
            }
            Ok(sdt)
        };
        if let Some((body, i)) = self.current_table_of_figures(&name) {
            return self.step(sel, false, |e| {
                let x = make(e)?;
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
            let x = make(e)?;
            e.subst(body, i, 0, vec![Child::E(x)]);
            Ok(sel)
        })
    }
}
