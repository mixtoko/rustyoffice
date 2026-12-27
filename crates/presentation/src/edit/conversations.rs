//! The conversations of the newer versions of PowerPoint: comments with answers, that are resolved, in a
//! part of each slide and with the authors in another one. In the list of a slide the answers go after the
//! comment they are of.
use super::comments::{cut, initials};
use super::*;

const ANS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_NEWER: &str = "http://schemas.microsoft.com/office/powerpoint/2018/8/main";
const REL_COMMENTS: &str = "http://schemas.microsoft.com/office/2018/10/relationships/comments";
const REL_AUTHORS: &str = "http://schemas.microsoft.com/office/2018/10/relationships/authors";
const CT_COMMENTS: &str = "application/vnd.ms-powerpoint.comments+xml";
const CT_AUTHORS: &str = "application/vnd.ms-powerpoint.authors+xml";
/// The extension of a slide that says which are its comments.
const URI: &str = "{6950BFC3-D8DA-4A85-94F7-54DA5524770B}";
/// Answers of a conversation.
const MAX_REPLIES: usize = 1_000;

/// What names the thing that a comment is about, when it is not the slide.
pub(super) const OBJECTS: [&str; 4] = ["deMkLst", "txMkLst", "tcMkLst", "tblMkLst"];
/// Where the conversation of the one at `k` ends.
pub(super) fn end_of(v: &[Comment], k: usize) -> usize {
    (k + 1..v.len()).find(|j| !v[*j].reply).unwrap_or(v.len())
}
/// A new one of the newer kind.
pub(super) fn renew(c: &mut Comment) {
    (c.newer, c.date, c.id) = (true, format!("{}.000", ooxml::when::utc_now()), ooxml::signature_line::new_id());
}
/// A name as `{8-4-4-4-12}` that is always the same for the same text.
fn named(s: &str) -> String {
    let of = |seed: u64| s.bytes().fold(0xcbf2_9ce4_8422_2325 ^ seed, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3).rotate_left(23));
    let (a, b) = (of(0), of(0x9E37_79B9_7F4A_7C15));
    format!("{{{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}}}", a >> 32, a >> 16 & 0xFFFF, a & 0xFFF, b >> 48 & 0x3FFF | 0x8000, b & 0xFFFF_FFFF_FFFF)
}
fn is_newer(kind: &str) -> bool {
    kind.ends_with("/relationships/comments") && kind.contains("microsoft")
}
/// The parts of a slide with conversations.
fn parts(rels: &Tree, dir: &str) -> Vec<String> {
    let mut v: Vec<String> = rels.root.elems().filter(|e| e.attr("Type").is_some_and(|t| is_newer(&t)) && e.attr("TargetMode").as_deref() != Some("External")).filter_map(|e| Some(resolve(dir, &e.attr("Target")?))).collect();
    v.sort();
    v.dedup();
    v
}
fn name(root: &Elem, l: &str) -> String {
    match root.prefix() {
        "" => l.to_string(),
        p => format!("{p}:{l}"),
    }
}
fn paragraph_text(p: &Elem) -> String {
    let mut o = String::new();
    p.walk(&mut |e| {
        if e.is("t") {
            o += &e.text();
        } else if e.is("br") {
            o.push('\n');
        }
    });
    o
}
/// The body of a remark with this text. The paragraphs that say the same stay, with their looks and those
/// they mention.
fn set_text(a: &mut Tree, e: &mut Elem, text: &str, pa: &str) {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let mut new = vec![];
    let mut last = vec![];
    let old = e.child("txBody").cloned();
    if let Some(b) = &old {
        let mut had: Vec<Elem> = b.elems().filter(|p| p.is("p")).cloned().collect();
        // As it is read: without the empty ones at the end.
        while had.last().is_some_and(|p| paragraph_text(p).trim_end().is_empty()) {
            had.pop();
        }
        if had.iter().map(paragraph_text).collect::<Vec<_>>().join("\n").trim_end() == text.trim_end() {
            return;
        }
        while !had.is_empty() && !lines.is_empty() && paragraph_text(&had[0]) == lines[0] {
            new.push(had.remove(0));
            lines.remove(0);
        }
        while had.last().zip(lines.last()).is_some_and(|(p, l)| paragraph_text(p) == **l) {
            last.extend(had.pop());
            lines.pop();
        }
    }
    let body = name(&a.root, "txBody");
    for l in lines {
        let mut p = a.from_text(&format!("<{pa}:p><{pa}:r><{pa}:rPr lang=\"es-ES\"/><{pa}:t/></{pa}:r></{pa}:p>"));
        if let Some(t) = p.child_mut("r").and_then(|r| r.child_mut("t")) {
            t.set_text(l);
        }
        new.push(p);
    }
    new.extend(last.into_iter().rev());
    let had = old.is_some();
    let mut b = old.unwrap_or_else(|| a.from_text(&format!("<{body}><{pa}:bodyPr/><{pa}:lstStyle/></{body}>")));
    b.children.retain(|x| !matches!(x, Child::E(e) if e.is("p")));
    b.children.extend(new.into_iter().map(Child::E));
    if had {
        if let Some(x) = e.child_mut("txBody") {
            *x = b;
        }
    } else {
        let k = e.children.iter().position(|x| matches!(x, Child::E(e) if e.is("extLst"))).unwrap_or(e.children.len());
        e.children.insert(k, Child::E(b));
    }
}
/// The authors, which are added as they are needed.
pub(super) struct People(Tree);
impl People {
    /// The identifier of the one that signs `c`. If the one that it has is of nobody or of somebody else, as in
    /// a slide of another presentation, it is the one with that name.
    fn of(&mut self, c: &Comment, was: Option<String>) -> Option<String> {
        let who = |e: &Elem, k: &str| e.attr(k).unwrap_or_default();
        if let Some(i) = &was {
            if c.author.is_empty() || self.0.root.elems().any(|e| who(e, "id") == *i && cut(&who(e, "name"), usize::MAX).starts_with(&c.author)) {
                return was;
            }
        }
        let nobody = |e: &Elem| matches!(&*who(e, "providerId"), "" | "None");
        if let Some(e) = self.0.root.elems().find(|e| who(e, "name") == c.author && nobody(e) && !who(e, "id").is_empty()) {
            return e.attr("id");
        }
        let id = named(&c.author);
        let mut e = self.0.new(&name(&self.0.root, "author"));
        let short = if c.initials.is_empty() { initials(&c.author) } else { c.initials.clone() };
        for (k, v) in [("id", &id), ("name", &c.author), ("initials", &short), ("userId", &c.author), ("providerId", &"None".to_string())] {
            e.set_attr(k, v);
        }
        let k = self.0.root.children.iter().rposition(|x| matches!(x, Child::E(e) if e.is("author"))).map_or(0, |k| k + 1);
        self.0.root.children.insert(k, Child::E(e));
        Some(id)
    }
}

impl Editor {
    /// Whether what is said here goes in conversations: there are some in the slide, or the presentation has
    /// them and the slide has nothing of the other kind.
    pub(super) fn has_conversations(&mut self, i: usize) -> bool {
        let v = self.comments(i);
        v.iter().any(|c| c.newer) || v.is_empty() && self.pres_links().all.values().any(|r| r.kind == "authors" && !r.external)
    }
    /// Answers the comment at `k`, or the one that this one answers. Returns its position.
    pub fn reply_comment(&mut self, i: usize, k: usize, author: &str, text: &str) -> R<usize> {
        let list = self.comments(i);
        list.get(k).ok_or("ese comentario ya no está")?;
        let first = (0..=k).rev().find(|j| !list[*j].reply).unwrap_or(0);
        let end = end_of(&list, first);
        if list.len() >= MAX_COMMENTS || end - first > MAX_REPLIES {
            return Err("la diapositiva ya tiene demasiados comentarios".into());
        }
        let author = cut(author.trim(), 200);
        let author = if author.is_empty() { "?".into() } else { author };
        let mut c = Comment { initials: initials(&author), author, text: cut(text.trim_end(), MAX_COMMENT_TEXT), reply: true, ..Default::default() };
        if list[first].newer {
            renew(&mut c);
        } else {
            (c.at, c.date) = (list[first].at, now());
        }
        self.change_comments(i, |v| {
            v.insert(end, c);
            Ok(())
        })?;
        Ok(end)
    }
    /// Ends the conversation of the one at `k`, or opens it again.
    pub fn resolve_comment(&mut self, i: usize, k: usize, done: bool) -> R<()> {
        if self.comments(i).get(k).is_some_and(|c| !c.newer || c.reply) {
            return Err("ese comentario no se puede resolver".into());
        }
        self.with_comment(i, k, |v| v[k].done = done)
    }
    /// The comments of a slide for a copy of it. The part of the conversations is copied too, as it was read:
    /// they know their place in it.
    pub(super) fn comments_copy(&mut self, i: usize) -> Option<Arc<Vec<Comment>>> {
        let v: Vec<Comment> = self.comments(i).iter().map(|c| Comment { from: c.from.filter(|_| c.newer), ..c.clone() }).collect();
        let changed = self.state.slides.get(i).is_some_and(|d| d.comments.is_some());
        (changed || !v.is_empty()).then(|| Arc::new(v))
    }
    /// The conversations of a slide on saving, if its comments changed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_conversations(&mut self, d: &Slide, list: &[Comment], xml: &mut std::borrow::Cow<Tree>, rels: &mut Tree, people: &mut Option<(String, Tree)>, pres_rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>, deleted: &mut Vec<String>) -> R<()> {
        let dir = dir_of(&d.part).to_string();
        let was: Vec<String> = parts(rels, &dir).into_iter().filter(|p| self.q.exists(p)).collect();
        let list: Vec<&Comment> = list.iter().filter(|c| c.newer).collect();
        if list.is_empty() && was.is_empty() {
            return Ok(());
        }
        let trees = was.iter().map(|p| Tree::read(&self.q.part(p).map_err(err)?).map_err(err)).collect::<R<Vec<_>>>()?;
        // All of them in the first part, in the order they were read.
        let mut trees = trees.into_iter();
        let mut a = match trees.next() {
            Some(a) => a,
            None => Tree::read(format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p188:cmLst xmlns:a=\"{ANS}\" xmlns:r=\"{RNS}\" xmlns:p188=\"{NS_NEWER}\"/>").as_bytes()).map_err(err)?,
        };
        let is_one = |x: &Child| matches!(x, Child::E(e) if e.is("cm"));
        let (own, rest): (Vec<Child>, Vec<Child>) = std::mem::take(&mut a.root.children).into_iter().partition(is_one);
        a.root.children = rest;
        let mut old: Vec<Elem> = own.into_iter().filter_map(|x| if let Child::E(e) = x { Some(e) } else { None }).collect();
        for t in trees {
            old.extend(t.root.elems().filter(|e| e.is("cm")).map(|e| {
                let mut e = a.copy(e);
                e.declare_from(&t.root, &[]);
                e
            }));
        }
        let replies = |e: &Elem| e.child("replyLst").into_iter().flat_map(|l| l.elems()).filter(|r| r.is("reply")).cloned().collect::<Vec<Elem>>();
        let answers: Vec<Vec<Elem>> = old.iter().map(replies).collect();
        // Of each one that there was, its comment and which answer it is.
        let known: Vec<(usize, Option<usize>)> = answers.iter().enumerate().flat_map(|(n, v)| std::iter::once((n, None)).chain((0..v.len()).map(move |k| (n, Some(k))))).collect();
        // The first answer of each one that was not read.
        let mut before = 0;
        let unread: Vec<usize> = answers.iter().map(|v| {
            before += 1;
            let k = MAX_COMMENTS.saturating_sub(before).min(v.len());
            before += v.len();
            k
        }).collect();
        if people.is_none() {
            let pdir = dir_of(&self.pres_part).to_string();
            let p = list_rels(pres_rels, &pdir).into_values().find(|r| r.kind == "authors" && !r.external).map(|r| r.target).filter(|p| self.q.exists(p));
            *people = Some(match p {
                Some(p) => {
                    let t = Tree::read(&self.q.part(&p).map_err(err)?).map_err(err)?;
                    (p, t)
                }
                None => {
                    let p = self.saved_part("", "ppt", "authors", "xml");
                    add_rel(pres_rels, &pdir, REL_AUTHORS, &p, false);
                    new_ct.push((p.clone(), CT_AUTHORS.into()));
                    (p, Tree::read(format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p188:authorLst xmlns:p188=\"{NS_NEWER}\"/>").as_bytes()).map_err(err)?)
                }
            });
        }
        let Some((people_part, tree)) = people.take() else { return Ok(()) };
        let mut who = People(tree);
        // The slide is another one if it is a copy, and each one is told by its name.
        let copied = d.fresh;
        let mut used = HashSet::new();
        let mut count = 0;
        let mut id_of = |had: Option<String>| {
            count += 1;
            let had = had.filter(|i| !i.trim().is_empty());
            let id = match had {
                Some(i) if !copied => i,
                i => named(&format!("{} {}", d.part, i.unwrap_or_else(|| count.to_string()))),
            };
            let id = if used.contains(&id) { named(&format!("{} {id} {count}", d.part)) } else { id };
            used.insert(id.clone());
            id
        };
        let scope = a.root.namespace(ANS).filter(|p| !p.is_empty()).unwrap_or_else(|| prefix(&mut a.root, ANS, "a"));
        let mut write = |a: &mut Tree, c: &Comment, e: Option<Elem>| {
            let mut e = e.unwrap_or_else(|| {
                let mut e = a.new(&name(&a.root, if c.reply { "reply" } else { "cm" }));
                e.set_attr("created", &c.date);
                e.set_attr("id", &c.id);
                e
            });
            let id = id_of(e.attr("id"));
            e.set_attr("id", &id);
            if let Some(i) = who.of(c, e.attr("authorId")) {
                e.set_attr("authorId", &i);
            }
            set_text(a, &mut e, &c.text, &scope);
            e
        };
        let mut out: Vec<Elem> = vec![];
        let mut k = 0;
        while k < list.len() {
            let c = list[k];
            let end = (k + 1..list.len()).find(|j| !list[*j].reply).unwrap_or(list.len());
            let there = c.from.and_then(|f| known.get(f)).filter(|x| x.1.is_none()).map(|x| x.0);
            let mut e = write(&mut a, c, there.map(|n| old[n].clone()));
            if there.is_none() && !c.tied {
                let slide = a.from_text(&format!("<pc:sldMkLst xmlns:pc=\"http://schemas.microsoft.com/office/powerpoint/2013/main/command\"><pc:docMk/><pc:sldMk cId=\"{}\" sldId=\"{}\"/></pc:sldMkLst>", creation(&xml.root), d.sid));
                e.children.insert(0, Child::E(slide));
            }
            if copied {
                e.walk_mut(&mut |x| {
                    if x.is("sldMk") {
                        x.set_attr("sldId", &d.sid.to_string());
                    }
                });
            }
            if c.done != matches!(e.attr("status").as_deref(), Some("resolved" | "closed")) {
                if c.done {
                    e.set_attr("status", "resolved");
                } else {
                    e.remove_attr("status");
                }
            }
            place(&mut a, &mut e, c);
            // Its answers, and those that were too many to be read.
            let mut said = vec![];
            for r in &list[k + 1..end] {
                let had = r.from.and_then(|f| known.get(f)).and_then(|x| answers.get(x.0)?.get(x.1?).cloned());
                said.push(write(&mut a, r, had));
            }
            if let Some(n) = there {
                said.extend_from_slice(&answers[n][unread[n]..]);
            }
            set_replies(&mut a, &mut e, said);
            out.push(e);
            k = end;
        }
        out.extend(known.iter().skip(MAX_COMMENTS).filter(|x| x.1.is_none()).map(|x| old[x.0].clone()));
        *people = Some((people_part, who.0));
        let empty = out.is_empty();
        a.root.children.splice(0..0, out.into_iter().map(Child::E));
        // What is left without any goes, and one of them has them all.
        let gone = if empty { &was[..] } else { was.get(1..).unwrap_or_default() };
        for p in gone {
            rels.root.children.retain(|x| !matches!(x, Child::E(e) if e.attr("Type").is_some_and(|t| is_newer(&t)) && e.attr("Target").is_some_and(|t| resolve(&dir, &t) == *p)));
            self.q.delete(p);
            written.push(p.clone());
            deleted.push(p.clone());
        }
        if empty {
            point(xml, None);
            return Ok(());
        }
        let p = was.into_iter().next().unwrap_or_else(|| {
            let p = self.saved_part(&d.part, "ppt/comments", "modernComment_", "xml");
            new_ct.push((p.clone(), CT_COMMENTS.into()));
            p
        });
        put(&mut self.q, written, &p, a.write());
        let rid = list_rels(rels, &dir).into_iter().find(|(_, r)| r.kind == "comments" && r.target == p).map(|r| r.0);
        let rid = rid.unwrap_or_else(|| add_rel(rels, &dir, REL_COMMENTS, &p, false));
        point(xml, Some(&rid));
        Ok(())
    }
}
/// The number that names a slide, whatever its place.
fn creation(root: &Elem) -> String {
    let mut n = None;
    if let Some(c) = root.child("cSld").and_then(|c| c.child("extLst")) {
        c.walk(&mut |e| {
            if e.is("creationId") && n.is_none() {
                n = e.attr("val").filter(|v| v.parse::<u32>().is_ok());
            }
        });
    }
    n.unwrap_or_else(|| "0".into())
}
/// Where it is on the slide, if it is not of an object: after what says what it is about.
fn place(a: &mut Tree, e: &mut Elem, c: &Comment) {
    if c.tied || c.at == (0., 0.) && e.child("pos").is_none() {
        return;
    }
    let emu = |v: f32| (v * EMU).round() as i64;
    // What was read stays as it is, to the last unit.
    let there = |k: &str| e.child("pos").and_then(|p| p.attr(k)?.parse::<f32>().ok()).unwrap_or(0.) / EMU;
    if e.child("pos").is_some() && (there("x"), there("y")) == c.at {
        return;
    }
    if e.child("pos").is_none() {
        let p = a.new(&name(&a.root, "pos"));
        let k = e.children.iter().position(|x| matches!(x, Child::E(e) if matches!(e.local(), "replyLst" | "txBody" | "extLst"))).unwrap_or(e.children.len());
        e.children.insert(k, Child::E(p));
    }
    if let Some(p) = e.child_mut("pos") {
        p.set_attr("x", &emu(c.at.0).to_string());
        p.set_attr("y", &emu(c.at.1).to_string());
    }
}
fn set_replies(a: &mut Tree, e: &mut Elem, said: Vec<Elem>) {
    if said.is_empty() {
        e.remove("replyLst");
        return;
    }
    if e.child("replyLst").is_none() {
        let l = a.new(&name(&a.root, "replyLst"));
        let k = e.children.iter().position(|x| matches!(x, Child::E(e) if matches!(e.local(), "txBody" | "extLst"))).unwrap_or(e.children.len());
        e.children.insert(k, Child::E(l));
    }
    if let Some(l) = e.child_mut("replyLst") {
        l.children.retain(|x| !matches!(x, Child::E(e) if e.is("reply")));
        l.children.splice(0..0, said.into_iter().map(Child::E));
    }
}
/// The slide says which relationship is that of its comments.
fn point(xml: &mut std::borrow::Cow<Tree>, rid: Option<&str>) {
    let ours = |e: &Elem| e.is("ext") && e.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(URI));
    let has = xml.root.child("extLst").is_some_and(|l| l.elems().any(ours));
    if rid.is_none() && !has {
        return;
    }
    let x = xml.to_mut();
    if let Some(l) = x.root.child_mut("extLst") {
        l.children.retain(|c| !matches!(c, Child::E(e) if ours(e)));
    }
    if let Some(rid) = rid {
        let p = |l: &str| name(&x.root, l);
        let e = format!("<{0} uri=\"{URI}\"><p188:commentRel xmlns:p188=\"{NS_NEWER}\" xmlns:r=\"{RNS}\" r:id=\"{rid}\"/></{0}>", p("ext"));
        let list = p("extLst");
        let e = x.from_text(&e);
        if x.root.child("extLst").is_none() {
            let l = x.new(&list);
            x.root.children.push(Child::E(l));
        }
        if let Some(l) = x.root.child_mut("extLst") {
            l.children.push(Child::E(e));
        }
    } else if x.root.child("extLst").is_some_and(|l| l.elems().next().is_none()) {
        x.root.remove("extLst");
    }
}

#[cfg(test)]
#[path = "conversations_tests.rs"]
mod tests;
