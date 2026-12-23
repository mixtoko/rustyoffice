//! Captions (numbered with a `SEQ` field) and the table of figures built from them.
use super::*;

/// The sequence name of a caption label: what Word and LibreOffice accept as an identifier.
pub fn sequence_name(tag: &str) -> String {
    let n: String = tag.trim().chars().take(40).map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    if n.is_empty() { "Ilustracion".into() } else { n }
}

/// The name of a `SEQ` instruction, and whether it just counts on (no switches that restart,
/// repeat or hide the number).
pub(super) fn parse_sequence(instr: &str) -> Option<(String, bool)> {
    let mut w = ooxml::word_fields::words(instr).into_iter();
    if !w.next()?.eq_ignore_ascii_case("SEQ") {
        return None;
    }
    let name = w.next()?;
    let mut plain = true;
    let mut last = String::new();
    for x in w {
        // `\\* ARABIC` is how it is written, the only way we write it.
        plain &= x == "\\*" || last == "\\*" && matches!(x.to_ascii_uppercase().as_str(), "ARABIC" | "MERGEFORMAT");
        last = x;
    }
    Some((name, plain))
}
/// Whether a field instruction is `SEQ name`.
pub(super) fn is_sequence(instr: &str, name: &str) -> bool {
    parse_sequence(instr).is_some_and(|x| x.0 == name)
}
/// The sequence that numbers a paragraph and the number it shows, if it is a caption.
pub(super) fn sequence_of(x: &Elem) -> Option<(String, String)> {
    fields(x).iter().find_map(|c| {
        let (n, _) = parse_sequence(&super::references::instruction(x, c))?;
        let mut t = String::new();
        super::references::field_text(x, c, &mut t);
        Some((n, t))
    })
}

impl Editor {
    fn paragraphs_with_sequence(&self, name: &str) -> Vec<u32> {
        self.body_elems().into_iter().filter(|x| fields(x).iter().any(|c| is_sequence(&super::references::instruction(x, c), name))).map(|x| x.id).collect()
    }

    /// Adds a caption paragraph («Ilustración 3: texto») below the paragraph at the cursor,
    /// or below the table it is in, and renumbers the captions after it.
    pub fn insert_caption(&mut self, sel: Selection, tag: &str, text: &str) -> R<Selection> {
        self.put_caption(sel, sel.1.p, false, tag, text, false)
    }
    /// The same above that paragraph or table, staying on the page where it starts.
    pub fn insert_caption_above(&mut self, sel: Selection, tag: &str, text: &str) -> R<Selection> {
        self.put_caption(sel, sel.1.p, false, tag, text, true)
    }
    /// The one of a picture or a chart, beside the paragraph `p` it is in, also in a cell.
    pub fn insert_object_caption(&mut self, sel: Selection, p: u32, tag: &str, text: &str, above: bool) -> R<Selection> {
        self.put_caption(sel, p, true, tag, text, above)
    }
    fn put_caption(&mut self, sel: Selection, p: u32, object: bool, tag: &str, text: &str, above: bool) -> R<Selection> {
        let tag: String = tag.chars().filter(|c| !c.is_control()).take(40).collect();
        let text: String = text.chars().filter(|c| !c.is_control()).take(1000).collect();
        let name = sequence_name(&tag);
        let k = *self.order.get(&p).ok_or("el cursor no está en el documento")?;
        // Beside the outermost table holding the cursor, else beside its paragraph.
        let r = self.root(p);
        let c = r.path(p).ok_or("el cursor no está en el documento")?;
        let (parent, i) = match (1..c.len()).find(|n| !object && r.at_path(&c[..*n]).is_some_and(|x| x.is("tbl"))) {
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
            let style = id.map_or(String::new(), |id| format!("<w:pStyle w:val=\"{}\"/>", ooxml::tree::escape(&id)));
            let ppr = format!("<w:pPr>{style}{}</w:pPr>", if above { "<w:keepNext/>" } else { "" });
            let rest = if text.trim().is_empty() { String::new() } else { format!(": {}", text.trim()) };
            let x = e.xml(&format!(
                "<w:p>{ppr}<w:r><w:t xml:space=\"preserve\">{} </w:t></w:r><w:fldSimple w:instr=\" SEQ {name} \\* ARABIC \"><w:r><w:t>{}</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                ooxml::tree::escape(&tag),
                before + 1,
                ooxml::tree::escape(&rest)
            ));
            // A picture stays with the caption below it.
            let mut x = x;
            if !above && !e.in_table(p) {
                let (pp, k, mut y) = e.place(p)?;
                // The section ends after the caption, and not between the two.
                if let Some(s) = y.child("pPr").and_then(|q| q.child("sectPr")).cloned() {
                    y.child_mut("pPr").map(|q| q.remove("sectPr"));
                    if let Some(q) = x.child_mut("pPr") {
                        insert(q, s, PPR_ORDER);
                    }
                    e.set_paragraph(pp, k, y.clone());
                    e.pending.all = true;
                }
                let mut drawn = false;
                y.walk(&mut |z| drawn |= matches!(z.local(), "drawing" | "pict" | "object"));
                if drawn {
                    let mut pr = y.child("pPr").cloned().unwrap_or_else(|| e.e("pPr", &[]));
                    pr.remove("keepNext");
                    let keep = e.e("keepNext", &[]);
                    insert(&mut pr, keep, PPR_ORDER);
                    y.remove("pPr");
                    y.children.insert(0, Child::E(pr));
                    e.set_paragraph(pp, k, y);
                }
            }
            let new = x.id;
            e.subst(parent, i + !above as usize, 0, vec![Child::E(x)]);
            let s = TextPos { p: new, i: 0 };
            Ok((s, s))
        })
    }
}
