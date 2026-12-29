//! Comments with answers: what each person says goes in `threadedCommentN.xml`, and who they are in the
//! persons of the workbook. The programs that do not know them show the note that goes along, which
//! says the same.
use crate::edit::{err, Editor, R};
use crate::labels::label;
use crate::structure::{dangling, remove_part};
use crate::{cell_ref, letters, Range, Workbook};
use ooxml::light_sort::LightSort as _;
use ooxml::parts::add_part;
use ooxml::remarks::{first, is_done, of_node, people_part, People};
pub(crate) use ooxml::remarks::people;
pub use ooxml::remarks::{Mention, Person, Remark, Thread, MAX_SAID};
use ooxml::signature_line::new_id;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;
use ooxml::{Error, Package};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";
const REL: &str = "http://schemas.microsoft.com/office/2017/10/relationships/";
/// Letters of each one that is written.
pub const MAX_TEXT: usize = 30_000;
/// What can be done in a thread; each remark by its position.
#[derive(Clone, Debug, PartialEq)]
pub enum Talk {
    New(String),
    Reply(String),
    Edit(usize, String),
    /// The first one goes with all its answers.
    Delete(usize),
    Done(bool),
}

pub(crate) type Threads = BTreeMap<(u32, u32), Arc<Thread>>;
/// What goes in the note for the programs without threads.
fn old_note(t: &Thread) -> String {
    let mut o = format!("[{}]\n\n{}", label("Comentario encadenado"), label("Este programa muestra el comentario con sus respuestas, pero lo que se cambie aquí se perderá al abrir el archivo con uno que las admita."));
    for (k, r) in t.said.iter().enumerate() {
        o.push_str(if k == 0 { "\n\n" } else { "\n" });
        o.push_str(label(if k == 0 { "Comentario:" } else { "Respuesta:" }));
        o.push_str("\n    ");
        o.push_str(&r.text);
        if o.len() > MAX_TEXT * 4 {
            break;
        }
    }
    o
}

fn place(n: Option<impl AsRef<str>>) -> Option<(u32, u32)> {
    cell_ref(n?.as_ref())
}
fn clean(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end().chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_TEXT).collect()
}
/// The threads of a part.
pub(crate) fn read(n: &Node, people: &People, o: &mut Threads) {
    ooxml::remarks::read(n, people, cell_ref, o);
}
/// The parts with the threads of a sheet, always in the same order.
pub(crate) fn parts(q: &mut Package, sheet: &str) -> Vec<String> {
    let mut v = dangling(q, sheet, "threadedComment");
    v.light_sort();
    v.dedup();
    v
}
/// A part of notes or threads that changed. One of threads that has none goes.
pub(crate) fn put(q: &mut Package, sheet: &str, part: &str, a: &Tree) -> R<()> {
    if a.root.is("ThreadedComments") && a.root.elems().next().is_none() {
        return remove_part(q, sheet, part).map_err(err);
    }
    q.set(part, a.write());
    Ok(())
}
/// The same remarks with other identifiers, for a copy of their sheet: `new` has those that were given.
pub(crate) fn renamed(root: &mut Elem, new: &mut HashMap<String, String>) {
    let mut other = |i: &str| new.entry(i.to_string()).or_insert_with(new_id).clone();
    root.walk_mut(&mut |e| {
        if e.is("author") {
            if let Some(i) = e.text().strip_prefix("tc=").map(|i| other(i)) {
                e.set_text(&format!("tc={i}"));
            }
            return;
        }
        let keys: &[&str] = if e.is("threadedComment") { &["id", "parentId"] } else if e.is("mention") { &["mentionId"] } else { return };
        for k in keys {
            if let Some(i) = e.attr(k).filter(|i| !i.is_empty()) {
                e.set_attr(k, &other(&i));
            }
        }
    });
}
/// The persons of the threads that come from another workbook, in the list of this one.
pub(crate) fn bring_people(from: &mut Package, q: &mut Package, root: &mut Elem) -> Result<(), Error> {
    let Some(theirs) = people_part(from) else { return Ok(()) };
    let theirs = Tree::read(&from.part(&theirs)?)?;
    let them: HashMap<String, &Elem> = theirs.root.elems().filter(|e| e.is("person")).filter_map(|e| Some((e.attr("id")?, e))).collect();
    let mut here: Option<(String, Tree)> = None;
    let mut known: HashMap<String, String> = HashMap::new();
    let mut failed = None;
    root.walk_mut(&mut |e| {
        for k in ["personId", "mentionpersonId"] {
            let Some(id) = e.attr(k) else { continue };
            let Some(p) = them.get(&id).filter(|_| failed.is_none()) else { continue };
            if !known.contains_key(&id) {
                if here.is_none() {
                    match list(q) {
                        Ok(x) => here = Some(x),
                        Err(x) => {
                            failed = Some(x);
                            return;
                        }
                    }
                }
                let Some((_, a)) = &mut here else { return };
                let same = |x: &Elem, k: &str| x.attr(k) == p.attr(k);
                let all = ["displayName", "userId", "providerId"];
                let there = a.root.elems().find(|x| x.is("person") && all.iter().all(|k| same(x, k))).and_then(|x| x.attr("id"));
                let own = match there {
                    Some(i) => i,
                    None => {
                        let i = if a.root.elems().any(|x| same(x, "id")) { new_id() } else { id.clone() };
                        let who = all.map(|k| p.attr(k).unwrap_or_default());
                        add_person(a, &who[0], &i, &who[1], &who[2]);
                        i
                    }
                };
                known.insert(id.clone(), own);
            }
            e.set_attr(k, &known[&id]);
        }
    });
    if let Some(e) = failed {
        return Err(e);
    }
    if let Some((p, a)) = here {
        q.set(&p, a.write());
    }
    Ok(())
}
/// The list of persons, made if there is none.
fn list(q: &mut Package) -> Result<(String, Tree), Error> {
    if let Some(p) = people_part(q) {
        let a = Tree::read(&q.part(&p)?)?;
        return Ok((p, a));
    }
    let main = q.primary()?;
    let p = free(q, "xl/persons/person");
    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<personList xmlns=\"{NS}\"/>").into_bytes();
    add_part(q, &main, &p, b.clone(), &format!("{REL}person"), "application/vnd.ms-excel.person+xml")?;
    Ok((p, Tree::read(&b)?))
}
fn add_person(a: &mut Tree, name: &str, id: &str, user: &str, provider: &str) {
    let mut e = a.new(&named(&a.root, "person"));
    for (k, v) in [("displayName", name), ("id", id), ("userId", user), ("providerId", provider)] {
        e.set_attr(k, v);
    }
    // Before the extensions.
    let k = a.root.children.iter().rposition(|x| matches!(x, Child::E(e) if e.is("person"))).map_or(0, |k| k + 1);
    a.root.children.insert(k, Child::E(e));
}
fn free(q: &Package, stem: &str) -> String {
    std::iter::once(format!("{stem}.xml")).chain((1..).map(|k| format!("{stem}{k}.xml"))).find(|p| !q.exists(p)).unwrap_or_default()
}
/// The name of an element as those of its part are written.
fn named(root: &Elem, n: &str) -> String {
    match root.prefix() {
        "" => n.to_string(),
        p => format!("{p}:{n}"),
    }
}
/// The mentions of people that are where they were, with another text.
fn keep_mentions(e: &mut Elem, was: &str, now: &str) {
    let same = was.encode_utf16().zip(now.encode_utf16()).take_while(|(a, b)| a == b).count();
    let Some(m) = e.child_mut("mentions") else { return };
    let n = |e: &Elem, k: &str| e.attr(k).and_then(|v| v.parse::<usize>().ok());
    m.children.retain(|x| !matches!(x, Child::E(e) if !n(e, "startIndex").zip(n(e, "length")).is_some_and(|(a, b)| a.saturating_add(b) <= same)));
    if m.elems().next().is_none() {
        e.remove("mentions");
    }
}
/// Identifiers of their own for all of them, and the first one as the one that the rest answer.
fn put_in_order(own: &mut [Elem], mut used: HashSet<String>) {
    let mut root = String::new();
    for (k, e) in own.iter_mut().enumerate() {
        let id = e.attr("id").filter(|i| !i.trim().is_empty() && !used.contains(i)).unwrap_or_else(new_id);
        if e.attr("id").as_deref() != Some(&id) {
            e.set_attr("id", &id);
        }
        used.insert(id.clone());
        if k == 0 {
            e.remove_attr("parentId");
            root = id;
        } else if e.attr("parentId").as_deref() != Some(&root) {
            e.set_attr("parentId", &root);
        }
    }
}

impl Editor {
    /// Starts a thread in a cell, answers in it, changes it or deletes it. `author` signs what is new.
    pub fn talk(&mut self, l: &mut Workbook, i: usize, cell: (u32, u32), author: &str, what: Talk) -> R<()> {
        let h = self.may_talk(l, i)?;
        let there = h.threads.get(&cell).cloned();
        if what == Talk::Done(there.as_ref().is_some_and(|t| t.done)) {
            return Ok(());
        }
        let said = there.as_ref().map_or(0, |t| t.said.len());
        match &what {
            Talk::New(_) if h.comments.contains_key(&cell) => return Err("Esa celda ya tiene un comentario".into()),
            Talk::New(_) => {}
            Talk::Edit(k, _) | Talk::Delete(k) if *k < said => {}
            Talk::Reply(_) if said >= MAX_SAID => return Err("Ese comentario ya tiene demasiadas respuestas".into()),
            Talk::Reply(_) | Talk::Done(_) if said > 0 => {}
            _ => return Err("ese comentario ya no está".into()),
        }
        if let Talk::New(t) | Talk::Reply(t) | Talk::Edit(_, t) = &what {
            if clean(t).trim().is_empty() {
                return Err("Escribe algo en el comentario".into());
            }
        }
        if what == Talk::Delete(0) {
            return self.set_comment(l, i, cell, None);
        }
        self.whole(l, (i, Range::single(cell.0, cell.1)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let who = if matches!(what, Talk::New(_) | Talk::Reply(_)) { s.person(author)? } else { String::new() };
            s.rewrite(l, i, cell, |own, a| {
                match what {
                    Talk::New(t) | Talk::Reply(t) => own.push(said_now(a, &who, &format!("{}.00", ooxml::when::utc_now()), &clean(&t))),
                    Talk::Edit(k, t) => {
                        let text = a.new(&named(&a.root, "text"));
                        let e = own.get_mut(k).ok_or("ese comentario ya no está")?;
                        let (mut was, now) = (e.child("text").map(Elem::text).unwrap_or_default(), clean(&t));
                        ooxml::unescape(&mut was);
                        keep_mentions(e, &was, &now);
                        if e.child("text").is_none() {
                            e.children.insert(0, Child::E(text));
                        }
                        if let Some(x) = e.child_mut("text") {
                            x.set_text(&ooxml::escape_x(&now));
                        }
                    }
                    Talk::Delete(k) => {
                        if k < own.len() {
                            own.remove(k);
                        }
                    }
                    Talk::Done(on) => {
                        if let Some(e) = own.first_mut() {
                            e.set_attr("done", if on { "1" } else { "0" });
                        }
                    }
                }
                Ok(())
            })
        })
    }
    /// A whole thread in a cell, in place of what it had: the same people said it, and then.
    pub(crate) fn put_thread(&mut self, l: &mut Workbook, i: usize, cell: (u32, u32), t: &Thread) -> R<()> {
        self.may_talk(l, i)?;
        if t.said.is_empty() {
            return Ok(());
        }
        self.whole(l, (i, Range::single(cell.0, cell.1)), |s, l| {
            s.unrecorded(|s| s.set_comment(l, i, cell, None))?;
            s.dump(l)?;
            s.package.refresh();
            let mut who = vec![];
            // Each person is looked for only once.
            let mut found: HashMap<*const Person, String> = HashMap::new();
            let mut here = |s: &mut Editor, p: &Arc<Person>| -> R<String> {
                if let Some(i) = found.get(&Arc::as_ptr(p)) {
                    return Ok(i.clone());
                }
                let i = s.known_person(p)?;
                found.insert(Arc::as_ptr(p), i.clone());
                Ok(i)
            };
            for r in &t.said {
                let author = match &r.account {
                    Some(p) => here(s, p)?,
                    None if r.author.is_empty() => String::new(),
                    None => s.person(&r.author)?,
                };
                who.push((author, r.mentions.iter().map(|m| here(s, &m.who)).collect::<R<Vec<_>>>()?));
            }
            s.rewrite(l, i, cell, |own, a| {
                for (r, (who, named)) in t.said.iter().zip(&who) {
                    let mut e = said_now(a, who, &r.date, &clean(&r.text));
                    mention(a, &mut e, r, named);
                    own.push(e);
                }
                if let Some(e) = own.first_mut().filter(|_| t.done) {
                    e.set_attr("done", "1");
                }
                Ok(())
            })
        })
    }
    /// The thread of a cell goes from its part. The note is still there.
    pub(crate) fn drop_thread(&mut self, l: &mut Workbook, i: usize, cell: (u32, u32)) -> R<()> {
        self.dump(l)?;
        self.package.refresh();
        self.rewrite(l, i, cell, |own, _| {
            own.clear();
            Ok(())
        })
    }
    fn may_talk<'a>(&self, l: &'a Workbook, i: usize) -> R<&'a crate::Sheet> {
        if self.is_csv() {
            return Err("Un CSV no guarda comentarios: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        Ok(h)
    }
    /// The identifier of somebody without an account, who is added to the persons if missing.
    fn person(&mut self, name: &str) -> R<String> {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(255).collect();
        let name = if name.is_empty() { "?" } else { &name };
        let (p, mut a) = list(&mut self.package).map_err(err)?;
        let nobody = |e: &Elem| e.attr("providerId").is_none_or(|p| p.is_empty() || p == "None");
        let known = |e: &&Elem| e.is("person") && e.attr("displayName").is_some_and(|mut n| {
            ooxml::unescape(&mut n);
            n == name
        }) && nobody(e);
        if let Some(i) = a.root.elems().find(known).and_then(|e| e.attr("id")).filter(|i| !i.is_empty()) {
            return Ok(i);
        }
        let id = new_id();
        let name = ooxml::escape_x(name);
        add_person(&mut a, &name, &id, &name, "None");
        self.package.set(&p, a.write());
        self.package.refresh();
        Ok(id)
    }
    /// The identifier of one of the persons of a workbook, with their account, who is added if missing.
    fn known_person(&mut self, w: &Person) -> R<String> {
        if !w.has_account() {
            return self.person(&w.name);
        }
        let (p, mut a) = list(&mut self.package).map_err(err)?;
        let all = [("displayName", &w.name), ("userId", &w.user), ("providerId", &w.provider)];
        let same = |e: &&Elem| e.is("person") && all.iter().all(|(k, v)| {
            let mut t = e.attr(k).unwrap_or_default();
            ooxml::unescape(&mut t);
            t == **v
        });
        if let Some(i) = a.root.elems().find(same).and_then(|e| e.attr("id")).filter(|i| !i.is_empty()) {
            return Ok(i);
        }
        let id = new_id();
        let [name, user, provider] = all.map(|x| ooxml::escape_x(x.1));
        add_person(&mut a, &name, &id, &user, &provider);
        self.package.set(&p, a.write());
        self.package.refresh();
        Ok(id)
    }
    /// Changes the remarks of a cell, the first one first, and leaves the workbook and the note as they say.
    fn rewrite(&mut self, l: &mut Workbook, i: usize, cell: (u32, u32), f: impl FnOnce(&mut Vec<Elem>, &mut Tree) -> R<()>) -> R<()> {
        let sheet = self.parts[i].clone();
        let q = &mut self.package;
        let here = |x: &Child| matches!(x, Child::E(e) if e.is("threadedComment") && place(e.attr("ref")) == Some(cell));
        let mut found: Option<(String, Tree)> = None;
        for p in parts(q, &sheet) {
            let a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
            let has = a.root.children.iter().any(here);
            if has || found.is_none() {
                found = Some((p, a));
            }
            if has {
                break;
            }
        }
        let (part, mut a) = match found {
            Some(x) => x,
            None => {
                let p = (1..).map(|k| format!("xl/threadedComments/threadedComment{k}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
                let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<ThreadedComments xmlns=\"{NS}\"/>").into_bytes();
                add_part(q, &sheet, &p, b.clone(), &format!("{REL}threadedComment"), "application/vnd.ms-excel.threadedcomments+xml").map_err(err)?;
                (p, Tree::read(&b).map_err(err)?)
            }
        };
        let (own, rest): (Vec<Child>, Vec<Child>) = std::mem::take(&mut a.root.children).into_iter().partition(here);
        a.root.children = rest;
        let mut own: Vec<Elem> = own.into_iter().filter_map(|x| if let Child::E(e) = x { Some(e) } else { None }).collect();
        if !own.is_empty() {
            let k = first(&own, |e| e.attr("parentId").is_some_and(|i| !i.is_empty()));
            let e = own.remove(k);
            own.insert(0, e);
        }
        f(&mut own, &mut a)?;
        put_in_order(&mut own, a.root.elems().filter_map(|e| e.attr("id")).collect());
        let name = format!("{}{}", letters(cell.1), cell.0 + 1);
        own.iter_mut().for_each(|e| e.set_attr("ref", &name));
        let thread = {
            let people = people(q);
            let v: Vec<Node> = own.iter().map(Elem::to_node).collect();
            Thread { done: v.first().is_some_and(is_done), said: v.iter().take(MAX_SAID).map(|n| of_node(n, &people)).collect() }
        };
        let root = own.first().and_then(|e| e.attr("id"));
        // In order of rows and columns, as Excel leaves them.
        let after = |x: &Child| matches!(x, Child::E(e) if !e.is("threadedComment") || place(e.attr("ref")).is_some_and(|p| p > cell));
        let k = a.root.children.iter().position(after).unwrap_or(a.root.children.len());
        a.root.children.splice(k..k, own.into_iter().map(Child::E));
        put(q, &sheet, &part, &a)?;
        q.refresh();
        let Some(root) = root else {
            if let Some(h) = l.sheets.get_mut(i) {
                Arc::make_mut(h).threads.remove(&cell);
            }
            return Ok(());
        };
        self.unrecorded(|s| s.note(l, i, cell, Some(Some(old_note(&thread))), None, Some(&format!("tc={root}"))))?;
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.comments.insert(cell, thread.shown());
        h.threads.insert(cell, Arc::new(thread));
        Ok(())
    }
}
/// The persons that a remark mentions, by their identifiers here, where its text still has them.
fn mention(a: &mut Tree, e: &mut Elem, r: &Remark, named_ids: &[String]) {
    let long = clean(&r.text).encode_utf16().count();
    let mut v = a.new(&named(&a.root, "mentions"));
    for (m, id) in r.mentions.iter().zip(named_ids).filter(|(m, _)| m.start.checked_add(m.length).is_some_and(|n| n <= long)) {
        let mut x = a.new(&named(&a.root, "mention"));
        for (k, t) in [("mentionpersonId", id.clone()), ("mentionId", new_id()), ("startIndex", m.start.to_string()), ("length", m.length.to_string())] {
            x.set_attr(k, &t);
        }
        v.children.push(Child::E(x));
    }
    if !v.children.is_empty() {
        e.children.push(Child::E(v));
    }
}
/// A remark that is new in the part.
fn said_now(a: &mut Tree, who: &str, date: &str, text: &str) -> Elem {
    let mut e = a.new(&named(&a.root, "threadedComment"));
    for (k, v) in [("ref", "A1"), ("dT", date), ("personId", who), ("id", &new_id())] {
        if !v.is_empty() {
            e.set_attr(k, v);
        }
    }
    let mut t = a.new(&named(&a.root, "text"));
    t.set_text(&ooxml::escape_x(text));
    e.children.push(Child::E(t));
    e
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
