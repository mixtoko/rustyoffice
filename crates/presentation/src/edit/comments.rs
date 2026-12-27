//! Comments of the slides, in their classic form (a list of authors for the presentation and a
//! list of notes for each slide), and what they share with PowerPoint's newer conversations, which are
//! written in `conversations`.
use ooxml::light_sort::LightSort as _;
use super::*;

const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
const CT_AUTHORS: &str = "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
/// The extension of a comment that says which one it answers.
const URI_THREADS: &str = "{C676402C-5697-4E1C-873F-D02D1690AC5C}";
const NS_THREADS: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
/// Position units of a comment in a point (576 per inch).
const UNITS: f32 = 8.;
pub const MAX_COMMENTS: usize = 1000;
const MAX_AUTHOR: usize = 2000;
pub const MAX_COMMENT_TEXT: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub author: String,
    pub initials: String,
    /// As the file has it: `2026-12-21T10:30:00.000`. By the clock of the place, or in universal time if it
    /// is `newer`.
    pub date: String,
    pub text: String,
    /// Place on the slide, in points.
    pub at: (f32, f32),
    /// Of a conversation of newer programs: only these are resolved.
    pub newer: bool,
    /// It answers the last one before it that does not.
    pub reply: bool,
    pub done: bool,
    /// It goes with an object or a text, and has no place of its own.
    pub tied: bool,
    /// The name of a new one in its conversation.
    pub(super) id: String,
    /// Its position in the slide's list as the file has it.
    pub(super) from: Option<usize>,
}
/// Now, as comments are dated (local time, as PowerPoint writes it).
pub fn now() -> String {
    format!("{}.000", document::edit::now().trim_end_matches('Z'))
}
pub(super) fn cut(s: &str, max: usize) -> String {
    s.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).take(max).collect()
}
pub(super) fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(3).flat_map(|c| c.to_uppercase()).collect()
}
/// Part of the classic comments of a slide.
fn classic_part(rels: &Tree, dir: &str) -> Option<String> {
    rels.root.elems().find(|e| e.attr("Type").is_some_and(|t| is_classic(&t)) && e.attr("TargetMode").as_deref() != Some("External")).and_then(|e| Some(resolve(dir, &e.attr("Target")?)))
}
/// The comments of a slide with these relationships, both kinds.
pub(crate) fn read(q: &mut Package, rels: &Relationships, pres_rels: &Relationships) -> Vec<Comment> {
    let mut parts: Vec<&str> = rels.values().filter(|r| r.kind == "comments" && !r.external).map(|r| r.target.as_str()).collect();
    parts.light_sort();
    let authors = |q: &mut Package, kind: &str| -> Vec<(String, String, String)> {
        let Some(n) = pres_rels.values().find(|r| r.kind == kind && !r.external).and_then(|r| q.xml(&r.target).ok()) else { return vec![] };
        n.children.iter().take(10_000).filter_map(|a| Some((a.attr("id")?.to_string(), a.attr("name").unwrap_or_default().to_string(), a.attr("initials").unwrap_or_default().to_string()))).collect()
    };
    let (mut v, mut seen) = (vec![], 0);
    for p in parts {
        let Ok(l) = q.xml(p) else { continue };
        let newer = l.all_items("cm").next().is_some_and(|c| c.attr("id").is_some());
        let who = authors(q, if newer { "authors" } else { "commentAuthors" });
        let of = |c: &ooxml::xml::Node, date: &str| {
            let a = who.iter().find(|a| Some(a.0.as_str()) == c.attr("authorId"));
            Comment { author: a.map_or(String::new(), |a| cut(&a.1, MAX_AUTHOR)), initials: a.map_or(String::new(), |a| cut(&a.2, 20)), date: cut(c.attr(date).unwrap_or_default(), 40), ..Default::default() }
        };
        if !newer {
            let roots = roots(&l);
            let mut one = vec![];
            for (k, c) in l.all_items("cm").take(MAX_COMMENTS).enumerate() {
                let pos = |k: &str| c.child("pos").and_then(|p| p.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.) / UNITS;
                one.push(Comment { reply: roots[k] != k, text: c.child("text").map_or(String::new(), |t| cut(&t.text, MAX_COMMENT_TEXT)), at: (pos("x"), pos("y")), from: Some(k), ..of(c, "dt") });
            }
            // Each answer goes after the one it answers.
            one.light_sort_by_key(|c| c.from.map(|k| (roots[k], c.reply, k)));
            v.extend(one);
            continue;
        }
        for c in l.all_items("cm") {
            let tied = conversations::OBJECTS.iter().any(|n| c.child(n).is_some());
            let pos = |k: &str| c.child("pos").filter(|_| !tied).and_then(|p| p.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.) / EMU;
            let done = matches!(c.attr("status"), Some("resolved" | "closed"));
            let one = Comment { text: newer_text(c), at: (pos("x"), pos("y")), newer: true, done, tied, ..of(c, "created") };
            let answers = c.child("replyLst").into_iter().flat_map(|l| l.all_items("reply"));
            let all = std::iter::once(one).chain(answers.map(|r| Comment { text: newer_text(r), newer: true, reply: true, ..of(r, "created") }));
            // Those that are not read keep their number: they are written again as they are.
            for c in all.take(MAX_COMMENTS - seen) {
                v.push(Comment { from: Some(seen), ..c });
                seen += 1;
            }
        }
    }
    v
}
/// The comment that each one of a classic list answers, as PowerPoint 2013 says it, or itself.
fn roots(l: &ooxml::xml::Node) -> Vec<usize> {
    let name = |n: &ooxml::xml::Node| Some((n.attr("authorId")?.to_string(), n.attr("idx")?.to_string()));
    let all: Vec<_> = l.all_items("cm").take(MAX_COMMENTS).collect();
    let mut places = std::collections::HashMap::new();
    for (k, c) in all.iter().enumerate() {
        if let Some(n) = name(c) {
            places.entry(n).or_insert(k);
        }
    }
    let parent = |c: &ooxml::xml::Node| {
        let info = c.child("extLst")?.all_items("ext").find_map(|e| e.child("threadingInfo"))?;
        places.get(&name(info.child("parentCm")?)?).copied()
    };
    let up: Vec<usize> = all.iter().enumerate().map(|(k, c)| parent(c).unwrap_or(k)).collect();
    // One that starts it answers nobody; what goes round in circles answers nobody either.
    let top = |k: usize| std::iter::successors(Some(k), |k| Some(up[*k])).take(8).find(|k| up[*k] == *k).unwrap_or(k);
    (0..up.len()).map(top).collect()
}
fn newer_text(c: &ooxml::xml::Node) -> String {
    let mut text = String::new();
    for (k, p) in c.child("txBody").into_iter().flat_map(|t| t.all_items("p")).enumerate() {
        if k > 0 {
            text.push('\n');
        }
        p.walk(&mut |n| {
            if n.is("t") && text.len() < MAX_COMMENT_TEXT * 4 {
                text += &n.text;
            } else if n.is("br") {
                text.push('\n');
            }
        });
    }
    cut(text.trim_end(), MAX_COMMENT_TEXT)
}
pub(super) fn is_classic(kind: &str) -> bool {
    kind.ends_with("/relationships/comments") && !kind.contains("microsoft")
}

impl Editor {
    /// The comments of a slide, in the order of the file.
    pub fn comments(&mut self, i: usize) -> Arc<Vec<Comment>> {
        if i >= MASTER {
            return Default::default();
        }
        let Some(d) = self.state.slides.get(i) else { return Default::default() };
        if let Some(c) = &d.comments {
            return c.clone();
        }
        let part = d.part.clone();
        if let Some(c) = self.comments_read.get(&part) {
            return c.clone();
        }
        let c = Arc::new(self.read_comments(i, &part));
        self.comments_read.insert(part, c.clone());
        c
    }
    fn read_comments(&mut self, i: usize, part: &str) -> Vec<Comment> {
        self.q.refresh();
        // The slide itself is not read if it was not needed yet.
        let rels = match self.state.slides.get(i).and_then(|d| d.x.as_deref()) {
            Some(x) => list_rels(&x.1, dir_of(part)),
            None => self.q.relationships(part),
        };
        let own = self.pres_links().all.clone();
        read(&mut self.q, &rels, &own)
    }
    pub(super) fn change_comments(&mut self, i: usize, f: impl FnOnce(&mut Vec<Comment>) -> R<()>) -> R<()> {
        let mut v = (*self.comments(i)).clone();
        f(&mut v)?;
        self.load(i)?;
        self.make(None, |e| {
            let n = e.next_version;
            e.next_version += 1;
            let d = Arc::make_mut(e.state.slides.get_mut(i).ok_or("no existe esa diapositiva")?);
            d.comments = Some(Arc::new(v));
            d.show = n;
            Ok(())
        })
    }
    /// Adds a comment. Returns its position.
    pub fn add_comment(&mut self, i: usize, author: &str, text: &str, at: (f32, f32)) -> R<usize> {
        let author = cut(author.trim(), MAX_AUTHOR);
        let author = if author.is_empty() { "?".into() } else { author };
        let mut c = Comment { initials: initials(&author), author, date: now(), text: cut(text.trim_end(), MAX_COMMENT_TEXT), at, ..Default::default() };
        if self.has_conversations(i) {
            conversations::renew(&mut c);
        }
        self.put_comment(i, c)
    }
    /// The same with everything said, as other formats bring it.
    pub fn put_comment(&mut self, i: usize, c: Comment) -> R<usize> {
        let mut k = 0;
        self.change_comments(i, |v| {
            if v.len() >= MAX_COMMENTS {
                return Err("la diapositiva ya tiene demasiados comentarios".into());
            }
            k = v.len();
            v.push(c);
            Ok(())
        })?;
        Ok(k)
    }
    pub(super) fn with_comment(&mut self, i: usize, k: usize, f: impl FnOnce(&mut Vec<Comment>)) -> R<()> {
        self.change_comments(i, |v| match v.get(k) {
            None => Err("ese comentario ya no está".into()),
            _ => {
                f(v);
                Ok(())
            }
        })
    }
    pub fn edit_comment(&mut self, i: usize, k: usize, text: &str) -> R<()> {
        self.with_comment(i, k, |v| v[k].text = cut(text.trim_end(), MAX_COMMENT_TEXT))
    }
    pub fn move_comment(&mut self, i: usize, k: usize, at: (f32, f32)) -> R<()> {
        if self.comments(i).get(k).is_some_and(|c| c.tied) {
            return Err("ese comentario va con un objeto o un texto de la diapositiva: no se puede mover".into());
        }
        self.with_comment(i, k, |v| v[k].at = at)
    }
    /// One that starts a conversation goes with its answers.
    pub fn delete_comment(&mut self, i: usize, k: usize) -> R<()> {
        self.with_comment(i, k, |v| {
            let end = conversations::end_of(v, k);
            v.drain(k..if v[k].reply { k + 1 } else { end });
        })
    }
    /// On saving: the comments of a slide, if they changed. `authors` is read the first time.
    pub(super) fn write_comments(&mut self, part: &str, list: &[Comment], rels: &mut Tree, authors: &mut Option<(String, Tree)>, pres_rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>, deleted: &mut Vec<String>) -> R<()> {
        let dir = dir_of(part).to_string();
        let was = classic_part(rels, &dir).filter(|p| self.q.exists(p));
        let list: Vec<&Comment> = list.iter().filter(|c| !c.newer).collect();
        if list.is_empty() {
            rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| is_classic(&t))));
            if let Some(p) = was {
                self.q.delete(&p);
                written.push(p.clone());
                deleted.push(p);
            }
            return Ok(());
        }
        const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
        let new_part = |root: &str| Tree::read(format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:{root} {NS}/>").as_bytes()).map_err(err);
        if authors.is_none() {
            let pdir = dir_of(&self.pres_part).to_string();
            let p = list_rels(pres_rels, &pdir).into_values().find(|r| r.kind == "commentAuthors" && !r.external).map(|r| r.target).filter(|p| self.q.exists(p));
            *authors = Some(match p {
                Some(p) => {
                    let t = Tree::read(&self.q.part(&p).map_err(err)?).map_err(err)?;
                    (p, t)
                }
                None => {
                    let p = self.saved_part("", "ppt", "commentAuthors", "xml");
                    add_rel(pres_rels, &pdir, "commentAuthors", &p, false);
                    new_ct.push((p.clone(), CT_AUTHORS.into()));
                    (p, new_part("cmAuthorLst")?)
                }
            });
        }
        let people = &mut authors.as_mut().expect("authors").1;
        let mut a = match &was {
            Some(p) => Tree::read(&self.q.part(p).map_err(err)?).map_err(err)?,
            None => new_part("cmLst")?,
        };
        let old: Vec<Elem> = a.root.elems().filter(|e| e.is("cm")).cloned().collect();
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("cm")));
        let pp = a.root.namespace(P).unwrap_or_else(|| a.root.prefix().to_string());
        let name = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
        let mut out = vec![];
        // The one that the answers after it are for.
        let mut first = (String::new(), String::new());
        for c in list {
            let mut e = match c.from.and_then(|k| old.get(k)) {
                Some(e) => e.clone(),
                None => {
                    let known = people.root.elems().position(|p| p.attr("name").as_deref() == Some(&c.author));
                    let k = match known {
                        Some(k) => k,
                        None => {
                            let n = people.root.elems().count();
                            let id = people.root.elems().filter_map(|p| p.attr("id")?.parse::<u32>().ok()).max().map_or(0, |m| m.saturating_add(1));
                            let pre = people.root.prefix().to_string();
                            let mut p = people.new(&if pre.is_empty() { "cmAuthor".into() } else { format!("{pre}:cmAuthor") });
                            for (k, v) in [("id", id.to_string()), ("name", c.author.clone()), ("initials", c.initials.clone()), ("lastIdx", "0".into()), ("clrIdx", (n % 8).to_string())] {
                                p.set_attr(k, &v);
                            }
                            people.root.children.push(Child::E(p));
                            n
                        }
                    };
                    let p = people.root.elems_mut().nth(k).expect("author");
                    let idx = p.attr("lastIdx").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1);
                    p.set_attr("lastIdx", &idx.to_string());
                    let mut e = a.from_text(&format!("<{0}><{1} x=\"0\" y=\"0\"/><{2}/></{0}>", name("cm"), name("pos"), name("text")));
                    for (k, v) in [("authorId", p.attr("id").unwrap_or_default()), ("dt", c.date.clone()), ("idx", idx.to_string())] {
                        if !v.is_empty() {
                            e.set_attr(k, &v);
                        }
                    }
                    if c.reply && !first.0.is_empty() {
                        let of = format!("<p15:threadingInfo xmlns:p15=\"{NS_THREADS}\"><p15:parentCm authorId=\"{}\" idx=\"{}\"/></p15:threadingInfo>", ooxml::tree::escape(&first.0), ooxml::tree::escape(&first.1));
                        let list = a.from_text(&format!("<{0}><{1} uri=\"{URI_THREADS}\">{of}</{1}></{0}>", name("extLst"), name("ext")));
                        e.children.push(Child::E(list));
                    }
                    e
                }
            };
            if !c.reply {
                first = (e.attr("authorId").unwrap_or_default(), e.attr("idx").unwrap_or_default());
            }
            if let Some(p) = e.child_mut("pos") {
                p.set_attr("x", &((c.at.0 * UNITS).round() as i64).to_string());
                p.set_attr("y", &((c.at.1 * UNITS).round() as i64).to_string());
            }
            if let Some(t) = e.child_mut("text") {
                t.set_text(&c.text);
            }
            out.push(e);
        }
        // Those that were too many to be read.
        out.extend(old.into_iter().skip(MAX_COMMENTS));
        a.root.children.splice(0..0, out.into_iter().map(Child::E));
        let p = was.unwrap_or_else(|| {
            let p = self.saved_part(part, "ppt/comments", "comment", "xml");
            new_ct.push((p.clone(), CT_COMMENTS.into()));
            add_rel(rels, &dir, "comments", &p, false);
            p
        });
        put(&mut self.q, written, &p, a.write());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Classic comments are answered as PowerPoint 2013 does it.
    #[test]
    fn answers_of_classic_comments() {
        let mut e = Editor::blank();
        e.add_comment(0, "Ana", "One", (72., 36.)).unwrap();
        e.add_comment(0, "Ana", "Two", (0., 0.)).unwrap();
        assert_eq!(e.reply_comment(0, 0, "Luis", "To one").unwrap(), 1);
        assert_eq!(e.reply_comment(0, 1, "Ana", "To one again").unwrap(), 2);
        assert!(e.resolve_comment(0, 0, true).is_err());
        e.duplicate(0).unwrap();
        let all = [("One", false), ("To one", true), ("To one again", true), ("Two", false)];
        let of = |e: &mut Editor, i: usize| e.comments(i).iter().map(|c| (c.text.clone(), c.reply)).collect::<Vec<_>>();
        let same = |v: Vec<(String, bool)>, to: &[(&str, bool)]| assert_eq!(v.iter().map(|c| (c.0.as_str(), c.1)).collect::<Vec<_>>(), to);
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        for i in [0, 1] {
            same(of(&mut e, i), &all);
            same(of(&mut r, i), &all);
        }
        let x = String::from_utf8(r.q.part("ppt/comments/comment1.xml").unwrap()).unwrap();
        assert_eq!(x.matches("<p15:parentCm authorId=\"0\" idx=\"1\"/>").count(), 2, "{x}");
        // One more after opening it, and one less.
        r.reply_comment(0, 3, "Luis", "To two").unwrap();
        r.delete_comment(0, 0).unwrap();
        let mut r = Editor::new(r.bytes().unwrap()).unwrap();
        same(of(&mut r, 0), &[("Two", false), ("To two", true)]);
        // Written in another order, answering an answer, themselves, each other or nobody.
        let cm = |idx: u8, parent: u8| format!("<p:cm authorId=\"0\" idx=\"{idx}\"><p:pos x=\"0\" y=\"0\"/><p:text>{idx}</p:text><p:extLst><p:ext uri=\"u\"><p15:threadingInfo xmlns:p15=\"{NS_THREADS}\"><p15:parentCm authorId=\"0\" idx=\"{parent}\"/></p15:threadingInfo></p:ext></p:extLst></p:cm>");
        let list = [(3, 2), (1, 9), (2, 1), (4, 4), (5, 6), (6, 5)].map(|(a, b)| cm(a, b)).concat();
        r.q.set("ppt/comments/comment1.xml", format!("<p:cmLst xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">{list}</p:cmLst>").into_bytes());
        r.comments_read.clear();
        same(of(&mut r, 0), &[("1", false), ("3", true), ("2", true), ("4", false), ("5", false), ("6", false)]);
    }
    #[test]
    fn add_change_and_save() {
        let mut e = Editor::blank();
        assert!(e.comments(0).is_empty());
        e.add_comment(0, "Ana Ruiz", "Uno & dos\nlínea", (72., 36.)).unwrap();
        e.add_comment(0, "Luis", "Otro", (0., 0.)).unwrap();
        e.add_comment(0, "Ana Ruiz", "Tercero", (10., 20.)).unwrap();
        let k = e.duplicate(0).unwrap();
        assert_eq!(e.comments(k).len(), 3);
        e.delete_comment(k, 0).unwrap();
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        let c = r.comments(0);
        assert_eq!((c.len(), c[0].author.as_str(), c[0].initials.as_str(), c[0].text.as_str(), c[0].at), (3, "Ana Ruiz", "AR", "Uno & dos\nlínea", (72., 36.)));
        assert_eq!(c[0].date.len(), 23);
        assert_eq!(r.comments(1).iter().map(|c| c.text.clone()).collect::<Vec<_>>(), ["Otro", "Tercero"]);
        // What is not changed is written as it was, with its number.
        let before = String::from_utf8(r.q.part("ppt/comments/comment1.xml").unwrap()).unwrap();
        assert!(before.contains("idx=\"2\""), "{before}");
        r.edit_comment(0, 0, "Cambiado").unwrap();
        r.undo(false);
        assert!(!r.is_modified());
        r.edit_comment(0, 0, "Cambiado").unwrap();
        r.delete_comment(1, 1).unwrap();
        r.delete_comment(1, 0).unwrap();
        let b = r.bytes().unwrap();
        // Undone after saving, everything is still there.
        r.undo(false);
        assert_eq!(r.comments(1).len(), 1);
        let mut s = Editor::new(b).unwrap();
        assert_eq!((s.comments(0)[0].text.as_str(), s.comments(1).len()), ("Cambiado", 0));
        assert!(!s.q.exists("ppt/comments/comment2.xml"));
        assert!(!String::from_utf8(s.q.part("[Content_Types].xml").unwrap()).unwrap().contains("comment2"));
        let a = String::from_utf8(s.q.part("ppt/commentAuthors.xml").unwrap()).unwrap();
        assert_eq!(a.matches("cmAuthor ").count(), 2);
        // A deleted slide takes its comments with it.
        s.delete_slide(0).unwrap();
        let s = Editor::new(s.bytes().unwrap()).unwrap();
        assert!(!s.q.exists("ppt/comments/comment1.xml"));
    }
}
