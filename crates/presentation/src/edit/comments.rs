//! Comments of the slides, in their classic form (a list of authors for the presentation and a
//! list of notes for each slide). PowerPoint's newer conversations are read, but not changed.
use super::footer::civil;
use super::*;

const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
const CT_AUTHORS: &str = "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
/// Position units of a comment in a point (576 per inch).
const UNITS: f32 = 8.;
pub const MAX_COMMENTS: usize = 1000;
const MAX_AUTHOR: usize = 2000;
pub const MAX_COMMENT_TEXT: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub author: String,
    pub initials: String,
    /// As the file has it: `2026-12-21T10:30:00.000`.
    pub date: String,
    pub text: String,
    /// Place on the slide, in points.
    pub at: (f32, f32),
    /// Part of a conversation of newer programs: only read.
    pub locked: bool,
    /// Its position in the slide's list as the file has it.
    pub(super) from: Option<usize>,
}
/// Now, as comments are dated (universal time).
pub fn now() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let ((y, m, d), t) = (civil(s.div_euclid(86_400)), s.rem_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000", t / 3600, t / 60 % 60, t % 60)
}
fn cut(s: &str, max: usize) -> String {
    s.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).take(max).collect()
}
fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(3).flat_map(|c| c.to_uppercase()).collect()
}
/// Parts of the slide's comments: the classic ones and the newer ones.
fn parts(rels: &Tree, dir: &str) -> (Option<String>, Option<String>) {
    let mut r = (None, None);
    for e in rels.root.elems() {
        let (Some(t), Some(d)) = (e.attr("Type"), e.attr("Target")) else { continue };
        if t.ends_with("/comments") && e.attr("TargetMode").as_deref() != Some("External") {
            let p = Some(resolve(dir, &d));
            if is_classic(&t) { r.0 = p } else { r.1 = p }
        }
    }
    r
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
        let Ok(x) = self.xml(i) else { return vec![] };
        let (classic, newer) = parts(&x.1, dir_of(part));
        if classic.is_none() && newer.is_none() {
            return vec![];
        }
        self.q.refresh();
        let rels = list_rels(&self.pres_rels, dir_of(&self.pres_part));
        let authors = |q: &mut Package, kind: &str| -> Vec<(String, String, String)> {
            let Some(n) = rels.values().find(|r| r.kind == kind && !r.external).and_then(|r| q.xml(&r.target).ok()) else { return vec![] };
            n.children.iter().take(10_000).filter_map(|a| Some((a.attr("id")?.to_string(), a.attr("name").unwrap_or_default().to_string(), a.attr("initials").unwrap_or_default().to_string()))).collect()
        };
        let mut v = vec![];
        if let Some(l) = classic.and_then(|p| self.q.xml(&p).ok()) {
            let who = authors(&mut self.q, "commentAuthors");
            for (k, c) in l.all_items("cm").take(MAX_COMMENTS).enumerate() {
                let a = who.iter().find(|a| Some(a.0.as_str()) == c.attr("authorId"));
                let pos = |k: &str| c.child("pos").and_then(|p| p.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.) / UNITS;
                v.push(Comment {
                    author: a.map_or(String::new(), |a| cut(&a.1, MAX_AUTHOR)),
                    initials: a.map_or(String::new(), |a| cut(&a.2, 20)),
                    date: cut(c.attr("dt").unwrap_or_default(), 40),
                    text: c.child("text").map_or(String::new(), |t| cut(&t.text, MAX_COMMENT_TEXT)),
                    at: (pos("x"), pos("y")),
                    locked: false,
                    from: Some(k),
                });
            }
        }
        if let Some(l) = newer.and_then(|p| self.q.xml(&p).ok()) {
            let who = authors(&mut self.q, "authors");
            let read = |c: &ooxml::xml::Node| {
                let a = who.iter().find(|a| Some(a.0.as_str()) == c.attr("authorId"));
                let mut text = String::new();
                for p in c.child("txBody").into_iter().flat_map(|t| t.all_items("p")) {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    p.walk(&mut |n| {
                        if n.is("t") && text.len() < MAX_COMMENT_TEXT * 4 {
                            text += &n.text;
                        }
                    });
                }
                Comment { author: a.map_or(String::new(), |a| cut(&a.1, MAX_AUTHOR)), initials: a.map_or(String::new(), |a| cut(&a.2, 20)), date: cut(c.attr("created").unwrap_or_default(), 40), text: cut(&text, MAX_COMMENT_TEXT), at: (0., 0.), locked: true, from: None }
            };
            for c in l.all_items("cm") {
                v.push(read(c));
                v.extend(c.child("replyLst").into_iter().flat_map(|l| l.all_items("reply")).map(read));
                if v.len() >= MAX_COMMENTS {
                    break;
                }
            }
        }
        v.truncate(MAX_COMMENTS);
        v
    }
    fn change_comments(&mut self, i: usize, f: impl FnOnce(&mut Vec<Comment>) -> R<()>) -> R<()> {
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
        let c = Comment { initials: initials(&author), author, date: now(), text: cut(text.trim_end(), MAX_COMMENT_TEXT), at, locked: false, from: None };
        self.put_comment(i, c)
    }
    /// The same with everything said, as other formats bring it.
    pub fn put_comment(&mut self, i: usize, c: Comment) -> R<usize> {
        let mut k = 0;
        self.change_comments(i, |v| {
            if v.len() >= MAX_COMMENTS {
                return Err("la diapositiva ya tiene demasiados comentarios".into());
            }
            if v.iter().any(|c| c.locked) {
                return Err("los comentarios de esta diapositiva son conversaciones de PowerPoint: aquí solo se pueden leer".into());
            }
            k = v.len();
            v.push(c);
            Ok(())
        })?;
        Ok(k)
    }
    fn with_comment(&mut self, i: usize, k: usize, f: impl FnOnce(&mut Vec<Comment>)) -> R<()> {
        self.change_comments(i, |v| match v.get(k) {
            None => Err("ese comentario ya no está".into()),
            Some(c) if c.locked => Err("los comentarios de esta diapositiva son conversaciones de PowerPoint: aquí solo se pueden leer".into()),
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
        self.with_comment(i, k, |v| v[k].at = at)
    }
    pub fn delete_comment(&mut self, i: usize, k: usize) -> R<()> {
        self.with_comment(i, k, |v| {
            v.remove(k);
        })
    }
    /// On saving: the comments of a slide, if they changed. `authors` is read the first time.
    pub(super) fn write_comments(&mut self, part: &str, list: &[Comment], rels: &mut Tree, authors: &mut Option<(String, Tree)>, pres_rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>, deleted: &mut Vec<String>) -> R<()> {
        let dir = dir_of(part).to_string();
        let was = parts(rels, &dir).0.filter(|p| self.q.exists(p));
        let list: Vec<&Comment> = list.iter().filter(|c| !c.locked).collect();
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
                    let p = if self.used.insert(key("ppt/commentAuthors.xml")) { "ppt/commentAuthors.xml".to_string() } else { self.free_part("ppt", "commentAuthors", "xml") };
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
                    e
                }
            };
            if let Some(p) = e.child_mut("pos") {
                p.set_attr("x", &((c.at.0 * UNITS).round() as i64).to_string());
                p.set_attr("y", &((c.at.1 * UNITS).round() as i64).to_string());
            }
            if let Some(t) = e.child_mut("text") {
                t.set_text(&c.text);
            }
            out.push(e);
        }
        a.root.children.splice(0..0, out.into_iter().map(Child::E));
        let p = was.unwrap_or_else(|| {
            let p = self.free_part("ppt/comments", "comment", "xml");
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
    #[test]
    fn newer_conversations_are_only_read() {
        let mut e = Editor::blank();
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let add = |q: &mut Package, part: &str, rel: &str| {
            let s = String::from_utf8(q.part(part).unwrap()).unwrap();
            q.set(part, s.replace("</Relationships>", &format!("{rel}</Relationships>")).into_bytes());
        };
        add(&mut q, "ppt/slides/_rels/slide1.xml.rels", "<Relationship Id=\"rId90\" Type=\"http://schemas.microsoft.com/office/2018/10/relationships/comments\" Target=\"../comments/modernComment_1.xml\"/>");
        add(&mut q, "ppt/_rels/presentation.xml.rels", "<Relationship Id=\"rId90\" Type=\"http://schemas.microsoft.com/office/2018/10/relationships/authors\" Target=\"authors.xml\"/>");
        q.set("ppt/authors.xml", b"<p188:authorLst xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"><p188:author id=\"{A}\" name=\"Eva\" initials=\"E\"/></p188:authorLst>".to_vec());
        q.set("ppt/comments/modernComment_1.xml", b"<p188:cmLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"><p188:cm id=\"{1}\" authorId=\"{A}\" created=\"2026-01-02T03:04:05.000\"><p188:replyLst><p188:reply id=\"{2}\" authorId=\"{A}\" created=\"2026-01-03T03:04:05.000\"><p188:txBody><a:p><a:r><a:t>Vale</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst><p188:txBody><a:p><a:r><a:t>Hola</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>".to_vec());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let c = e.comments(0);
        assert_eq!(c.iter().map(|c| (c.author.as_str(), c.text.as_str(), c.locked)).collect::<Vec<_>>(), [("Eva", "Hola", true), ("Eva", "Vale", true)]);
        assert!(e.add_comment(0, "Ana", "x", (0., 0.)).is_err() && e.delete_comment(0, 0).is_err());
        e.hide(0, true).unwrap();
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(e.comments(0).len(), 2);
    }
}
