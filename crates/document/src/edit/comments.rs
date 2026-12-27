//! Comments: add them to the selection, reply, change, resolve and remove.
//! Also the common pieces to insert marks at a point of the text and to create parts.
use super::*;

const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Inserts elements at a position of the paragraph, between two runs. Keeps `f` up to date.
pub(super) fn put_at(a: &mut Tree, p: &mut Elem, f: &mut Vec<Font>, i: u32, new_ones: Vec<Elem>) {
    // Next to a field, outside it: inside, it would be lost when the field is updated.
    if let Some((parent, k)) = border(p, f, i).and_then(|(c, m)| split_apart(a, p, &c, m)) {
        if let Some(x) = p.at_path_mut(&parent) {
            x.children.splice(k..k, new_ones.into_iter().map(Child::E));
            return;
        }
    }
    isolate(a, p, f, i);
    let left = runs(f).filter(|(x, y)| y.id != 0 && x + y.len == i && y.len > 0).last().and_then(|(_, y)| unit(p, y.id));
    let right = runs(f).find(|(x, y)| y.id != 0 && *x == i && y.len > 0).and_then(|(_, y)| unit(p, y.id));
    let following = left.is_some();
    let (mut parent, mut k) = match (left, right) {
        (Some(c), _) => (c[..c.len() - 1].to_vec(), c[c.len() - 1] + 1),
        (_, Some(c)) => (c[..c.len() - 1].to_vec(), c[c.len() - 1]),
        _ if i == 0 => (vec![], after_ppr(p)),
        _ => (vec![], p.children.len()),
    };
    // Nothing new inside deleted text: it steps out of the wrapper.
    while p.at_path(&parent).is_some_and(|x| matches!(x.local(), "del" | "moveFrom")) {
        let Some(u) = parent.pop() else { break };
        k = if following { u + 1 } else { u };
    }
    if let Some(x) = p.at_path_mut(&parent) {
        for (n, e) in new_ones.into_iter().enumerate() {
            x.children.insert(k + n, Child::E(e));
        }
    }
}

/// Word paragraph identifier (`w14:paraId`): eight hexadecimal digits below 0x80000000.
pub(super) fn make_para_id(seed: u64) -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut x = t ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    format!("{:08X}", (x as u32 & 0x7FFF_FFFF).max(1))
}

/// How much text of a paragraph each comment is on.
fn covered(p: &Elem) -> HashMap<String, usize> {
    let (mut n, mut v): (usize, HashMap<String, (usize, Option<usize>)>) = (0, HashMap::new());
    p.walk(&mut |x| match x.local() {
        "t" | "delText" => n += x.text().len(),
        "commentRangeStart" => drop(x.attr("id").map(|i| v.insert(i, (n, None)))),
        "commentRangeEnd" => {
            if let Some(i) = x.attr("id") {
                v.entry(i).or_insert((0, None)).1 = Some(n);
            }
        }
        _ => {}
    });
    v.into_iter().map(|(i, (a, b))| (i, b.unwrap_or(n).saturating_sub(a))).collect()
}
/// Without the comments that are also on text that has been left out of a paragraph.
pub(super) fn whole_comments(was: &Elem, now: &mut Elem) {
    let was = covered(was);
    if was.is_empty() {
        return;
    }
    let now_on = covered(now);
    let gone = was.into_iter().filter(|(i, n)| now_on.get(i).is_some_and(|m| m != n)).map(|x| (false, x.0)).collect();
    anchors::drop_anchors(now, &gone);
}

impl Editor {
    /// Part related to the document, created empty if it is missing, and loaded to edit it.
    pub(super) fn editable_part(&mut self, kind: &str, name: &str, content: &str, is_blank: &str, rel: Option<&str>) -> R<usize> {
        if let Some(p) = self.part_of(kind) {
            return self.load_part(&p).ok_or_else(|| "no se puede leer una parte del documento".into());
        }
        self.q.refresh();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let p = format!("{dir}/{name}.xml");
        if self.q.exists(&p) {
            return Err("el documento tiene una parte suelta con ese nombre".into());
        }
        let part = self.part.clone();
        let id = ooxml::parts::add_part(&mut self.q, &part, &p, is_blank.as_bytes().to_vec(), kind, content).map_err(err)?;
        if let Some(t) = rel {
            let r = ooxml::parts::rels_path(&part);
            ooxml::parts::edit(&mut self.q, &r, |a| {
                for e in a.root.elems_mut() {
                    if e.attr("Id").as_deref() == Some(id.as_str()) {
                        e.set_attr("Type", t);
                    }
                }
                Ok(())
            })
            .map_err(err)?;
        }
        self.load_part(&p).ok_or_else(|| "no se puede leer una parte nueva".into())
    }
    fn comment_parts(&mut self) -> R<usize> {
        let is_blank = format!("{HEADER}<w:comments xmlns:w=\"{W}\" xmlns:w14=\"{W14}\"/>");
        self.editable_part("comments", "comments", "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml", &is_blank, None)
    }
    fn extended_parts(&mut self) -> R<usize> {
        let is_blank = format!("{HEADER}<w15:commentsEx xmlns:w15=\"{W15}\"/>");
        self.editable_part(
            "commentsExtended",
            "commentsExtended",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml",
            &is_blank,
            Some("http://schemas.microsoft.com/office/2011/relationships/commentsExtended"),
        )
    }
    /// Adds a child at the end of the root of another part, so it can be undone.
    pub(super) fn add_to_part(&mut self, k: usize, e: Elem) {
        let r = &self.others[k].tree.root;
        let (id, n) = (r.id, r.children.len());
        self.subst(id, n, 0, vec![Child::E(e)]);
    }
    /// Replaces an element, wherever it is.
    pub(super) fn change_elem(&mut self, id: u32, new: Option<Elem>) {
        let r = self.root(id);
        let Some(c) = r.path(id) else { return };
        let Some((k, rest)) = c.split_last() else { return };
        let Some(parent) = r.at_path(rest).map(|x| x.id) else { return };
        self.subst(parent, *k, 1, new.into_iter().map(Child::E).collect());
    }
    /// The styles of the text of a comment and of its mark. A document has them under its own
    /// identifiers; if it does not, they are made.
    fn comment_styles(&mut self) -> (String, String) {
        let mut one = |name: &str, id: &str, kind: &str, rest: &str| {
            let Ok(i) = self.styles_part() else { return id.to_string() };
            let named = |s: &&Elem| s.is("style") && s.attr("type").as_deref() == Some(kind) && s.child("name").and_then(|n| n.attr("val")).is_some_and(|n| n.eq_ignore_ascii_case(name));
            if let Some(id) = self.others[i].tree.root.elems().find(named).and_then(|s| s.attr("styleId")) {
                return id;
            }
            let id = self.free_id(i, id);
            let s = format!("<w:style xmlns:w=\"{W}\" w:type=\"{kind}\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/>{rest}</w:style>");
            // Without them it is only another look.
            let _ = self.insert_style(&s);
            id
        };
        let text = one("annotation text", "CommentText", "paragraph", "<w:pPr><w:spacing w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>");
        let mark = one("annotation reference", "CommentReference", "character", "<w:rPr><w:sz w:val=\"16\"/><w:szCs w:val=\"16\"/></w:rPr>");
        (text, mark)
    }
    /// The run in the text that leads to a comment.
    fn comment_mark(&mut self, id: &str) -> Elem {
        let style = ooxml::tree::escape(&self.comment_styles().1);
        self.xml(&format!("<w:r><w:rPr><w:rStyle w:val=\"{style}\"/></w:rPr><w:commentReference w:id=\"{id}\"/></w:r>"))
    }
    /// Paragraphs of a comment with its text.
    fn comment_paragraphs(&mut self, text: &str, para_id: &str) -> Vec<Child> {
        let (style, mark) = self.comment_styles();
        let [style, mark] = [&style, &mark].map(|s| ooxml::tree::escape(s));
        let lines: Vec<&str> = text.split('\n').collect();
        let n = lines.len();
        let mut v = vec![];
        for (i, l) in lines.into_iter().enumerate() {
            let mut p = self.e("p", &[]);
            if i + 1 == n {
                p.set_attr("w14:paraId", para_id);
            }
            let pp = self.xml(&format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>"));
            p.children.push(Child::E(pp));
            if i == 0 {
                let r = self.xml(&format!("<w:r><w:rPr><w:rStyle w:val=\"{mark}\"/></w:rPr><w:annotationRef/></w:r>"));
                p.children.push(Child::E(r));
            }
            if !l.is_empty() {
                let r = self.run(l, None);
                p.children.push(Child::E(r));
            }
            v.push(Child::E(p));
        }
        v
    }
    /// The root of a part has to know what `w14` is, and older programs that they can go without it.
    fn knows_w14(&mut self, k: usize) {
        let root = &mut self.others[k].tree.root;
        let known = |r: &Elem| (r.attr("xmlns:w14"), r.attr("Ignorable"));
        let before = known(root);
        ignorable(root, "w14", W14);
        self.others[k].dirty |= known(&self.others[k].tree.root) != before;
    }
    fn new_comment(&mut self, k: usize, id: &str, text: &str) -> String {
        let para = make_para_id(self.next_rev + self.next);
        self.knows_w14(k);
        let pre = self.pre.clone();
        let mut c = self.e("comment", &[("id", id)]);
        c.set_attr(&format!("{pre}:author"), &self.author.clone());
        c.set_attr(&format!("{pre}:date"), &now());
        let begin: String = self.author.split_whitespace().filter_map(|p| p.chars().next()).take(3).collect();
        c.set_attr(&format!("{pre}:initials"), &begin);
        let t: String = text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
        c.children = self.comment_paragraphs(&t, &para);
        self.add_to_part(k, c);
        para
    }
    /// Comment on the selection; with nothing selected, on the word at the cursor, that stays where it was: what is typed
    /// next does not go over the word.
    pub fn set_comment(&mut self, sel: Selection, text: &str) -> R<Selection> {
        let (mut a, mut b) = self.normalized(sel);
        let nothing = a == b;
        if nothing {
            let t = self.logical(a.p);
            let i = a.i as usize;
            let has_letters = |w: &(usize, usize)| t[w.0..w.1].contains(char::is_alphanumeric);
            let mut word = ooxml::word_ends::word_at(&t, i);
            // After a space or a sign, on the word before.
            let mut k = i;
            while k > 0 && !has_letters(&word) {
                k = ooxml::word_ends::next_word(&t, k, -1);
                let w = ooxml::word_ends::word_at(&t, k);
                if has_letters(&w) && w.0 < i {
                    word = w;
                }
            }
            if !t[word.0..word.1].trim().is_empty() {
                (a.i, b.i) = (word.0 as u32, word.1 as u32);
            }
        }
        if a == b {
            return Err("elige el texto que quieres comentar".into());
        }
        // Word does not open a document with one of them in a header, nor LibreOffice in a note.
        if !self.in_body(a.p) {
            return Err("los comentarios solo se ponen en el texto del documento".into());
        }
        let k = self.comment_parts()?;
        self.on_comments(sel, |e| {
            let id = e.annotation_id();
            let begin = e.e("commentRangeStart", &[("id", &id)]);
            let end = e.e("commentRangeEnd", &[("id", &id)]);
            let r = e.comment_mark(&id);
            let (pb, ib, mut x) = e.place(b.p)?;
            let mut f = e.fonts(b.p);
            put_at(&mut e.tree, &mut x, &mut f, b.i, vec![end, r]);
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
            e.new_comment(k, &id, text);
            Ok(if nothing { sel } else { (a, b) })
        })
    }
    /// Elements of the documents that carry a comment identifier.
    fn comment_marks(&self, id: &str) -> Vec<(u32, &'static str)> {
        let mut v = vec![];
        let mut inspect = |r: &Elem| {
            r.walk(&mut |x| {
                let what = match x.local() {
                    "commentRangeStart" => "ini",
                    "commentRangeEnd" => "fin",
                    "commentReference" => "ref",
                    _ => return,
                };
                if x.attr("id").as_deref() == Some(id) {
                    v.push((x.id, what));
                }
            })
        };
        inspect(&self.tree.root);
        self.others.iter().filter(|p| !p.name.contains("comments")).for_each(|p| inspect(&p.tree.root));
        v
    }
    fn comment_elem(&self, idx: usize) -> R<(String, u32, usize)> {
        let c = self.doc.comments.get(idx).ok_or("ese comentario ya no está")?;
        let k = self.others.iter().position(|p| p.tree.root.local() == "comments").ok_or("no hay comentarios")?;
        let mut e = None;
        self.others[k].tree.root.walk(&mut |x| {
            if e.is_none() && x.is("comment") && x.attr("id").as_deref() == Some(c.id.as_str()) {
                e = Some(x.id);
            }
        });
        Ok((c.id.clone(), e.ok_or("ese comentario ya no está")?, k))
    }
    /// `w14:paraId` of the last paragraph of a comment, setting it if it has none.
    fn para_id_of(&mut self, elem: u32) -> String {
        let Some(mut c) = self.root(elem).find(elem).cloned() else { return String::new() };
        if let Some(p) = c.elems().filter(|x| x.is("p")).last() {
            if let Some(i) = p.attr("paraId") {
                return i;
            }
        }
        let new = make_para_id(elem as u64);
        let Some(p) = c.elems_mut().filter(|x| x.is("p")).last() else { return String::new() };
        p.set_attr("w14:paraId", &new);
        if let Some(k) = self.part_of_id(elem) {
            self.knows_w14(k);
        }
        self.change_elem(elem, Some(c));
        new
    }
    /// Sets or changes the entry of a comment in `commentsExtended`.
    fn set_extended(&mut self, para: &str, parent: Option<&str>, done: Option<bool>) -> R<()> {
        let k = self.extended_parts()?;
        let mut exists = None;
        self.others[k].tree.root.walk(&mut |x| {
            if x.is("commentEx") && x.attr("paraId").as_deref() == Some(para) {
                exists = Some(x.clone());
            }
        });
        let pre = self.others[k].tree.root.prefix().to_string();
        let mut e = match &exists {
            Some(x) => x.clone(),
            None => {
                let mut e = self.tree.new(&format!("{pre}:commentEx"));
                e.set_attr(&format!("{pre}:paraId"), para);
                e.set_attr(&format!("{pre}:done"), "0");
                e
            }
        };
        if let Some(p) = parent {
            e.set_attr(&format!("{pre}:paraIdParent"), p);
        }
        if let Some(h) = done {
            e.set_attr(&format!("{pre}:done"), if h { "1" } else { "0" });
        }
        match exists {
            Some(x) => self.change_elem(x.id, Some(e)),
            None => self.add_to_part(k, e),
        }
        Ok(())
    }
    /// The comments of copied text that are still where it was copied from: here they are others that
    /// say the same, with their answers. Only the ones that are whole in what was copied.
    pub(super) fn copy_comments(&mut self, v: &mut [Elem]) -> R<()> {
        let mut parts: HashMap<String, u8> = HashMap::new();
        let mut order = vec![];
        for y in v.iter() {
            y.walk(&mut |x| {
                let bit = match x.local() {
                    "commentRangeStart" => 1,
                    "commentRangeEnd" => 2,
                    "commentReference" => 4,
                    _ => return,
                };
                if let Some(id) = x.attr("id") {
                    *parts.entry(id.clone()).or_insert_with(|| {
                        order.push(id);
                        0
                    }) |= bit;
                }
            });
        }
        order.retain(|id| parts[id] == 7);
        if order.is_empty() {
            return Ok(());
        }
        let mut here = HashSet::new();
        self.tree.root.walk(&mut |x| if matches!(x.local(), "commentReference" | "commentRangeStart") { here.extend(x.attr("id")) });
        order.retain(|id| here.contains(id));
        let Some(k) = self.others.iter().position(|p| p.tree.root.is("comments")) else { return Ok(()) };
        // All of them at once: a document may have thousands, and each look at the part goes over it.
        let was: HashMap<String, Elem> = {
            let wanted: HashSet<&String> = order.iter().collect();
            self.others[k].tree.root.elems().filter(|x| x.is("comment")).filter_map(|c| Some((c.attr("id").filter(|i| wanted.contains(i))?, c.clone()))).collect()
        };
        let mut new: HashMap<String, (String, usize)> = HashMap::new();
        let mut copies = vec![];
        for id in order {
            let Some(c) = was.get(&id) else { continue };
            let mut c = self.tree.copy(c);
            c.walk_mut(&mut |x| {
                x.remove_attr("paraId");
                x.remove_attr("textId");
            });
            let Some((name, _)) = c.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) else { continue };
            let own = self.annotation_id();
            c.set_attr(&name, &own);
            new.insert(id, (own, copies.len()));
            copies.push(c);
        }
        if copies.is_empty() {
            return Ok(());
        }
        // Whom each one answers, if it has come too, and whether it was done.
        let said: Vec<(usize, bool, Option<usize>)> = self.doc.comments.iter().filter_map(|c| {
            let to = c.parent.and_then(|p| self.doc.comments.get(p)).and_then(|p| new.get(&p.id)).map(|x| x.1);
            Some((new.get(&c.id)?.1, c.resolved, to)).filter(|x| x.1 || x.2.is_some())
        }).collect();
        if !said.is_empty() {
            let named: HashSet<usize> = said.iter().flat_map(|x| [Some(x.0), x.2]).flatten().collect();
            let mut paras: HashMap<usize, String> = HashMap::new();
            let mut used = HashSet::new();
            self.others[k].tree.root.walk(&mut |x| used.extend(x.attr("paraId").filter(|_| x.is("p"))));
            for n in named {
                let seed = copies[n].id as u64;
                let Some(para) = (0..).map(|i| make_para_id(seed + (i << 32))).find(|p| used.insert(p.clone())) else { continue };
                if let Some(p) = copies[n].elems_mut().filter(|x| x.is("p")).last() {
                    p.set_attr("w14:paraId", &para);
                    paras.insert(n, para);
                }
            }
            self.knows_w14(k);
            let ext = self.extended_parts()?;
            let pre = self.others[ext].tree.root.prefix().to_string();
            // What is answered goes before its answers.
            let about: HashMap<usize, (bool, Option<usize>)> = said.into_iter().map(|x| (x.0, (x.1, x.2))).collect();
            let mut entries = vec![];
            for n in 0..copies.len() {
                let Some(para) = paras.get(&n) else { continue };
                let (done, to) = about.get(&n).copied().unwrap_or_default();
                let mut e = self.tree.new(&format!("{pre}:commentEx"));
                e.set_attr(&format!("{pre}:paraId"), para);
                if let Some(p) = to.and_then(|t| paras.get(&t)) {
                    e.set_attr(&format!("{pre}:paraIdParent"), p);
                }
                e.set_attr(&format!("{pre}:done"), if done { "1" } else { "0" });
                entries.push(Child::E(e));
            }
            let r = &self.others[ext].tree.root;
            let (id, n) = (r.id, r.children.len());
            self.subst(id, n, 0, entries);
        }
        let r = &self.others[k].tree.root;
        let (id, n) = (r.id, r.children.len());
        self.subst(id, n, 0, copies.into_iter().map(Child::E).collect());
        for y in v {
            y.walk_mut(&mut |x| {
                if !matches!(x.local(), "commentRangeStart" | "commentRangeEnd" | "commentReference") {
                    return;
                }
                let Some((name, id)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) else { return };
                if let Some((own, _)) = new.get(&*id) {
                    x.set_attr(&name, own);
                }
            });
        }
        Ok(())
    }
    /// Replies to a comment: another one on the same marked text.
    pub fn reply(&mut self, sel: Selection, idx: usize, text: &str) -> R<Selection> {
        let root = self.doc.comments.get(idx).and_then(|c| c.parent).unwrap_or(idx);
        let (_, elem, k) = self.comment_elem(root)?;
        // The marks go after those of the last reply, or of the comment.
        let marks = |i: &usize| self.comment_marks(&self.doc.comments[*i].id);
        let replies = (0..self.doc.comments.len()).rev().filter(|i| self.doc.comments[*i].parent == Some(root));
        let marks = replies.chain([root]).map(|i| marks(&i)).find(|m| !m.is_empty()).unwrap_or_default();
        self.on_comments(sel, |e| {
            let id = e.annotation_id();
            for (m, what) in marks {
                let new = match what {
                    "ini" => e.e("commentRangeStart", &[("id", &id)]),
                    "fin" => e.e("commentRangeEnd", &[("id", &id)]),
                    _ => e.comment_mark(&id),
                };
                let r = e.root(m);
                let Some(c) = r.path(m) else { continue };
                // The reference goes in its run: the new one, after it.
                let c = if what == "ref" && c.len() > 1 { c[..c.len() - 1].to_vec() } else { c };
                let Some((i, rest)) = c.split_last() else { continue };
                let Some(parent) = r.at_path(rest).map(|x| x.id) else { continue };
                e.subst(parent, i + 1, 0, vec![Child::E(new)]);
            }
            let parent = e.para_id_of(elem);
            let para = e.new_comment(k, &id, text);
            e.set_extended(&parent, None, None)?;
            e.set_extended(&para, Some(&parent), None)?;
            Ok(sel)
        })
    }
    pub fn edit_comment(&mut self, sel: Selection, idx: usize, text: &str) -> R<Selection> {
        let (_, elem, _) = self.comment_elem(idx)?;
        self.on_comments(sel, |e| {
            let mut c = e.root(elem).find(elem).cloned().ok_or("ese comentario ya no está")?;
            let para = c.elems().filter(|x| x.is("p")).last().and_then(|p| p.attr("paraId")).unwrap_or_else(|| make_para_id(elem as u64));
            let t: String = text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
            c.children = e.comment_paragraphs(&t, &para);
            e.change_elem(elem, Some(c));
            Ok(sel)
        })
    }
    pub fn resolve_comment(&mut self, sel: Selection, idx: usize, done: bool) -> R<Selection> {
        let (_, elem, _) = self.comment_elem(idx)?;
        self.on_comments(sel, |e| {
            let para = e.para_id_of(elem);
            e.set_extended(&para, None, Some(done))?;
            Ok(sel)
        })
    }
    /// Removes a comment with its replies and its marks in the text.
    pub fn delete_comment(&mut self, sel: Selection, idx: usize) -> R<Selection> {
        let mut all_items = vec![idx];
        all_items.extend((0..self.doc.comments.len()).filter(|i| self.doc.comments[*i].parent == Some(idx)));
        let v: Vec<(String, u32)> = all_items.iter().filter_map(|i| self.comment_elem(*i).ok()).map(|x| (x.0, x.1)).collect();
        self.on_comments(sel, |e| {
            e.erase_comments(v);
            Ok(sel)
        })
    }
    /// Removes every comment of the document.
    pub fn delete_all_comments(&mut self, sel: Selection) -> R<Selection> {
        let v: Vec<(String, u32)> = (0..self.doc.comments.len()).filter_map(|i| self.comment_elem(i).ok()).map(|x| (x.0, x.1)).collect();
        if v.is_empty() {
            return Err("no hay comentarios".into());
        }
        self.on_comments(sel, |e| {
            e.erase_comments(v);
            Ok(sel)
        })
    }
    fn erase_comments(&mut self, v: Vec<(String, u32)>) {
        let e = self;
        for (cid, elem) in v {
            let para = e.root(elem).find(elem).and_then(|c| c.elems().filter(|x| x.is("p")).last().and_then(|p| p.attr("paraId")));
            for (m, what) in e.comment_marks(&cid) {
                // The reference takes its run along if the run holds nothing else.
                let r = e.root(m);
                let removes = match r.path(m) {
                    Some(c) if what == "ref" && c.len() > 1 => r.at_path(&c[..c.len() - 1]).filter(|t| t.is("r") && t.elems().all(|x| matches!(x.local(), "rPr" | "commentReference"))).map_or(m, |t| t.id),
                    _ => m,
                };
                e.change_elem(removes, None);
            }
            e.change_elem(elem, None);
            if let Some(p) = para {
                let mut ex = None;
                for o in &e.others {
                    o.tree.root.walk(&mut |x| {
                        if x.is("commentEx") && x.attr("paraId").as_deref() == Some(p.as_str()) {
                            ex = Some(x.id);
                        }
                    });
                }
                if let Some(x) = ex {
                    e.change_elem(x, None);
                }
            }
        }
    }
    /// Comment that spans a position.
    pub fn comment_at(&self, s: TextPos) -> Option<usize> {
        let p = self.paragraph(s.p)?;
        let mut q = 0;
        let mut last = None;
        for t in &p.chunks {
            let end = q + t.content.len() as u32;
            if let Some(c) = &t.prop.comment {
                if q <= s.i && s.i <= end {
                    last = c.split(' ').filter_map(|i| i.parse().ok()).next();
                    if s.i < end {
                        break;
                    }
                }
            }
            q = end;
        }
        last.or_else(|| p.end.comment.as_ref()?.split(' ').next()?.parse().ok())
    }
}
