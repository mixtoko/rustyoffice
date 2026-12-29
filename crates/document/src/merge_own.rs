//! What each copy of a mail merge has of its own besides the text: its notes, its headers and
//! footers, and its lists, which start again. The data go there too.
use super::*;
use ooxml::parts::{add_parts, rels_path};

const TYPES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
/// Headers and footers of the copies together: each one is a part of the file.
const MAX_STORIES: usize = 20_000;

/// What a marker stands for, with its number in the lists of [`Own`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum What {
    Footnote,
    Endnote,
    List,
    /// Relationship of a header or a footer with fields.
    Story,
    /// The same of an empty one: 0 for a header and 1 for a footer.
    Blank,
    /// The number of the note or of the list that is being written.
    Itself,
}
const LETTERS: [(char, What); 6] = [('f', What::Footnote), ('e', What::Endnote), ('l', What::List), ('s', What::Story), ('b', What::Blank), ('i', What::Itself)];

fn mark_of(w: What, k: usize) -> String {
    let c = LETTERS.iter().find(|x| x.1 == w).map_or('i', |x| x.0);
    format!("{OWN}{c}{k}{OWN}")
}
/// What is between two marks, and what goes after.
pub(super) fn read_mark(s: &str) -> (Piece, &str) {
    let (m, rest) = s[OWN.len_utf8()..].split_once(OWN).unwrap_or_default();
    let mut c = m.chars();
    let w = c.next().and_then(|x| LETTERS.iter().find(|y| y.0 == x)).map_or(What::Itself, |x| x.1);
    (Piece::Own(w, c.as_str().parse().unwrap_or(usize::MAX)), rest)
}

/// The notes of a kind: the part around them, and those that are in the text.
#[derive(Clone, Debug)]
struct Notes {
    part: String,
    before: String,
    after: String,
    first: u32,
    all: Vec<Vec<Piece>>,
}
/// A header or a footer with fields.
#[derive(Clone, Debug)]
struct Story {
    rel: String,
    part: String,
    header: bool,
    pieces: Vec<Piece>,
}
/// The lists of the text, each with its number and what the one of another copy is.
#[derive(Clone, Debug)]
struct Lists {
    part: String,
    before: String,
    after: String,
    first: usize,
    all: Vec<(String, Vec<Piece>)>,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Own {
    notes: [Option<Notes>; 2],
    stories: Vec<Story>,
    /// An empty header and an empty footer are needed.
    blanks: [bool; 2],
    lists: Option<Lists>,
}
/// What is being written besides the text.
pub(super) struct Out {
    /// Next number for a drawing.
    pub id: u32,
    itself: usize,
    notes: [(u32, String); 2],
    lists: String,
    stories: Vec<String>,
    stories_len: usize,
    rels: Vec<String>,
    names: Vec<String>,
    blanks: [String; 2],
}
impl Out {
    pub fn weight(&self) -> usize {
        self.notes.iter().map(|n| n.1.len()).sum::<usize>() + self.lists.len() + self.stories_len
    }
}

/// The part written around where [`BODY`] is.
fn around(t: &Tree) -> Result<(String, String), String> {
    let s = String::from_utf8(t.write()).map_err(|e| e.to_string())?;
    let (a, b) = s.split_once(BODY).ok_or("el documento está dañado")?;
    Ok((a.into(), b.into()))
}
fn related(q: &mut Package, part: &str, kind: &str) -> Option<(String, Tree)> {
    let r = q.relationships(part).into_values().find(|r| r.kind == kind && !r.external)?;
    let t = Tree::read(&q.part(&r.target).ok()?).ok()?;
    Some((r.target, t))
}
fn unfit(e: &Elem) -> bool {
    let mut bad = false;
    e.walk(&mut |x| bad |= x.children.iter().any(|h| matches!(h, Child::T(t) if t.contains(RESERVED))));
    bad
}
fn as_pieces(e: &Elem) -> Vec<Piece> {
    let mut s = String::new();
    e.write(&mut s);
    pieces(&s)
}
/// Puts another value in an attribute, whatever its prefix.
fn set(e: &mut Elem, local: &str, v: &str) {
    if let Some((n, _)) = e.attributes().into_iter().find(|a| a.0.rsplit(':').next() == Some(local)) {
        e.set_attr(&n, v);
    }
}
/// Marks what is only for the copies after the first one.
fn later(e: Elem) -> [Child; 3] {
    let m = || Child::T(LATER.to_string().into());
    [m(), Child::E(e), m()]
}
fn insert_later(parent: &mut Elem, e: Elem, order: &[&str]) {
    let id = e.id;
    ooxml::tree::insert(parent, e, order);
    if let Some(i) = parent.child_at(id) {
        if let Child::E(e) = parent.children.remove(i) {
            parent.children.splice(i..i, later(e));
        }
    }
}

impl Own {
    /// Marks in the body what each copy has of its own, and takes it from its parts.
    pub fn read(q: &mut Package, part: &str, body: &mut Elem, pre: &str, fields: &mut Vec<Field>) -> Result<Own, String> {
        let mut o = Own::default();
        o.read_notes(q, part, body, pre, fields)?;
        o.read_stories(q, part, body, pre, fields)?;
        o.read_lists(q, part, body, pre)?;
        Ok(o)
    }
    fn read_notes(&mut self, q: &mut Package, part: &str, body: &mut Elem, pre: &str, fields: &mut Vec<Field>) -> Result<(), String> {
        for (i, (kind, reference, w)) in [("footnotes", "footnoteReference", What::Footnote), ("endnotes", "endnoteReference", What::Endnote)].into_iter().enumerate() {
            let mut any = false;
            body.walk(&mut |x| any |= x.is(reference));
            let Some((name, mut t)) = any.then(|| related(q, part, kind)).flatten().filter(|t| t.1.root.prefix() == pre) else { continue };
            if unfit(&t.root) {
                return Err("el documento tiene caracteres de uso privado que no se pueden combinar".into());
            }
            let there: HashMap<String, Elem> = t.root.elems().filter(|x| x.attr("type").is_none_or(|t| t == "normal")).filter_map(|x| Some((x.attr("id")?, x.clone()))).collect();
            let first = t.root.elems().filter_map(|x| x.attr("id")?.parse::<u32>().ok()).max().unwrap_or(0).saturating_add(1);
            let (mut all, mut used) = (vec![], std::collections::HashSet::new());
            // Many marks of the same long note are as many copies of it.
            let mut weight = 0usize;
            body.walk_mut(&mut |x| {
                let Some((id, n)) = x.attr("id").filter(|_| x.is(reference)).and_then(|id| there.get_key_value(&id)) else { return };
                if weight > MAX_OUTPUT / 8 {
                    return;
                }
                let mut s = String::new();
                n.write(&mut s);
                weight += s.len();
                let mut n = n.clone();
                clear(&mut n);
                set(&mut n, "id", &mark_of(What::Itself, 0));
                mark(&mut n, pre, fields);
                set(x, "id", &mark_of(w, all.len()));
                all.push(as_pieces(&n));
                used.insert(id.clone());
            });
            if weight > MAX_OUTPUT / 8 {
                return Err("el resultado sería demasiado grande: elige menos registros".into());
            }
            if all.is_empty() {
                continue;
            }
            t.root.children.retain(|h| !matches!(h, Child::E(x) if x.attr("id").is_some_and(|i| used.contains(&i))));
            t.root.children.push(Child::T(BODY.to_string().into()));
            let (before, after) = around(&t)?;
            self.notes[i] = Some(Notes { part: name, before, after, first, all });
        }
        Ok(())
    }
    fn read_stories(&mut self, q: &mut Package, part: &str, body: &mut Elem, pre: &str, fields: &mut Vec<Field>) -> Result<(), String> {
        let rels = q.relationships(part);
        let is_story = |x: &Elem| matches!(x.local(), "headerReference" | "footerReference");
        let mut ids = vec![];
        body.walk(&mut |x| if let Some(id) = x.attr("id").filter(|id| is_story(x) && !ids.contains(id)) { ids.push(id) });
        for id in ids {
            let Some(r) = rels.get(&id).filter(|r| !r.external && matches!(r.kind.as_str(), "header" | "footer")) else { continue };
            let Some(mut t) = q.part(&r.target).ok().and_then(|b| Tree::read(&b).ok()).filter(|t| t.root.prefix() == pre) else { continue };
            let mut any = false;
            t.root.walk(&mut |x| any |= x.is("p") && !xml_fields(x).is_empty());
            if !any {
                continue;
            }
            if unfit(&t.root) {
                return Err("el documento tiene caracteres de uso privado que no se pueden combinar".into());
            }
            clear(&mut t.root);
            mark(&mut t.root, pre, fields);
            let s = String::from_utf8(t.write()).map_err(|e| e.to_string())?;
            let m = mark_of(What::Story, self.stories.len());
            body.walk_mut(&mut |x| if is_story(x) && x.attr("id").as_deref() == Some(&id) { set(x, "id", &m) });
            self.stories.push(Story { rel: id, part: r.target.clone(), header: r.kind == "header", pieces: pieces(&s) });
        }
        // A section without a header has the one of the section before, which for the first section of a
        // copy is the last one of another copy: there it has an empty one, as in the first copy.
        let mut sections = vec![];
        body.walk(&mut |x| if x.is("sectPr") { sections.push((x.id, x.elems().filter(|y| is_story(y)).cloned().collect::<Vec<_>>())) });
        let Some(((first, own), others)) = sections.split_first() else { return Ok(()) };
        let key = |x: &Elem| (x.local().to_string(), x.attr("type").unwrap_or_else(|| "default".into()));
        let mut there: std::collections::HashSet<_> = own.iter().map(key).collect();
        for x in others.iter().flat_map(|s| &s.1) {
            if there.insert(key(x)) {
                let k = x.is("footerReference") as usize;
                self.blanks[k] = true;
                let mut x = x.clone();
                set(&mut x, "id", &mark_of(What::Blank, k));
                if let Some(s) = body.find_mut(*first) {
                    s.children.splice(0..0, later(x));
                }
            }
        }
        Ok(())
    }
    fn read_lists(&mut self, q: &mut Package, part: &str, body: &mut Elem, pre: &str) -> Result<(), String> {
        let Some((name, mut t)) = related(q, part, "numbering").filter(|t| t.1.root.prefix() == pre && !unfit(&t.1.root)) else { return Ok(()) };
        let styles = related(q, part, "styles").map(|s| Styled::read(&s.1.root, &t.root)).unwrap_or_default();
        let val = |x: &Elem, n: &str| x.child(n).and_then(|y| y.attr("val"));
        let nums: HashMap<String, Elem> = t.root.elems().filter(|x| x.is("num")).filter_map(|x| Some((x.attr("numId")?, x.clone()))).collect();
        let mut used: Vec<String> = vec![];
        let mut number = |n: &str| {
            let k = used.iter().position(|u| u == n).unwrap_or_else(|| {
                used.push(n.to_string());
                used.len() - 1
            });
            mark_of(What::List, k)
        };
        let mut new = 0;
        let mut elem = |name: &str| {
            new += 1;
            Elem::new(u32::MAX - new, &format!("{pre}:{name}"))
        };
        body.walk_mut(&mut |p| {
            if !p.is("p") {
                return;
            }
            let own = p.child("pPr").and_then(|x| x.child("numPr"));
            if let Some(n) = own.and_then(|x| val(x, "numId")) {
                if nums.contains_key(&n) {
                    let m = number(&n);
                    if let Some(x) = p.child_mut("pPr").and_then(|x| x.child_mut("numPr")).and_then(|x| x.child_mut("numId")) {
                        set(x, "val", &m);
                    }
                }
                return;
            }
            // The list is of the style: the paragraph has to say which one is the one of the copy.
            let style = p.child("pPr").and_then(|x| val(x, "pStyle"));
            let Some(s) = styles.of(style.as_deref()).filter(|s| nums.contains_key(&s.num)) else { return };
            let level = own.and_then(|x| val(x, "ilvl")).unwrap_or_else(|| s.level.clone());
            let has_level = own.is_some_and(|x| x.child("ilvl").is_some());
            let mut id = elem("numId");
            id.set_attr(&format!("{pre}:val"), &number(&s.num));
            let ppr = p.child_mut("pPr").expect("it has a style");
            // With the number in the paragraph, the indents of the list would win over those of the style.
            if let Some(ind) = s.indent.as_ref().filter(|_| ppr.child("ind").is_none()) {
                insert_later(ppr, ind.clone(), crate::edit::PPR_ORDER);
            }
            let mut l = elem("ilvl");
            l.set_attr(&format!("{pre}:val"), &level);
            match ppr.child_mut("numPr") {
                Some(x) => {
                    if !has_level {
                        insert_later(x, l, &["ilvl", "numId", "numberingChange", "ins"]);
                    }
                    insert_later(x, id, &["ilvl", "numId", "numberingChange", "ins"]);
                }
                None => {
                    let mut x = elem("numPr");
                    x.children = vec![Child::E(l), Child::E(id)];
                    insert_later(ppr, x, crate::edit::PPR_ORDER);
                }
            }
        });
        if used.is_empty() {
            return Ok(());
        }
        let mut begun = std::collections::HashSet::new();
        let all = used.into_iter().map(|n| {
            let num = &nums[&n];
            let base = val(num, "abstractNumId").unwrap_or_default();
            let mut x = num.childless();
            x.attributes().iter().filter(|a| !a.0.ends_with("numId")).for_each(|a| x.remove_attr(a.0.rsplit(':').next().unwrap_or_default()));
            set(&mut x, "numId", &mark_of(What::Itself, 0));
            x.children = num.children.clone();
            // Those that go on with the numbers of another one go on in the copy too.
            if begun.insert(base.clone()) {
                for (l, start) in starts(&t.root, &base) {
                    let has = x.elems_mut().find(|y| y.is("lvlOverride") && y.attr("ilvl").as_deref() == Some(&l));
                    let mut s = elem("startOverride");
                    s.set_attr(&format!("{pre}:val"), &start);
                    match has {
                        Some(y) if y.child("startOverride").is_some() => {}
                        Some(y) => {
                            if let Some(own) = y.child("lvl").map(|z| val(z, "start").unwrap_or_else(|| "0".into())) {
                                s.set_attr(&format!("{pre}:val"), &own);
                            }
                            y.children.insert(0, Child::E(s));
                        }
                        None => {
                            let mut y = elem("lvlOverride");
                            y.set_attr(&format!("{pre}:ilvl"), &l);
                            y.children.push(Child::E(s));
                            x.children.push(Child::E(y));
                        }
                    }
                }
            }
            let p = as_pieces(&x);
            (n, p)
        }).collect();
        let first = nums.keys().filter_map(|n| n.parse::<usize>().ok()).max().unwrap_or(0) + 1;
        let at = t.root.children.iter().rposition(|h| matches!(h, Child::E(x) if x.is("num"))).map_or(0, |i| i + 1);
        t.root.children.insert(at, Child::T(BODY.to_string().into()));
        let (before, after) = around(&t)?;
        self.lists = Some(Lists { part: name, before, after, first, all });
        Ok(())
    }

    /// Makes room for the parts of the copies that are going to be written.
    pub fn begin(&self, q: &mut Package, part: &str, copies: usize) -> Result<Out, String> {
        let e = |e: Error| e.to_string();
        let too_big = "el resultado sería demasiado grande: elige menos registros";
        if copies.saturating_mul(self.stories.len()) > MAX_STORIES {
            return Err(too_big.into());
        }
        if self.lists.as_ref().is_some_and(|l| l.all.len().saturating_mul(copies).saturating_add(l.first) > i32::MAX as usize) {
            return Err(too_big.into());
        }
        let mut o = Out {
            id: 100_000,
            itself: 0,
            notes: [0, 1].map(|i| (self.notes[i].as_ref().map_or(0, |n| n.first), String::new())),
            lists: String::new(),
            stories: vec![],
            stories_len: 0,
            rels: self.stories.iter().map(|s| s.rel.clone()).collect(),
            names: self.stories.iter().map(|s| s.part.clone()).collect(),
            blanks: Default::default(),
        };
        if copies < 2 {
            return Ok(o);
        }
        let kinds = [("header", format!("{TYPES}.header+xml")), ("footer", format!("{TYPES}.footer+xml"))];
        let free = |q: &Package, stem: &str| (0..).map(|k| if k == 0 { format!("{stem}.xml") } else { format!("{stem}_{k}.xml") }).find(|n| !q.exists(n)).unwrap_or_default();
        let mut new = vec![];
        for c in 1..copies {
            for s in &self.stories {
                let n = free(q, &format!("{}m{c}", s.part.strip_suffix(".xml").unwrap_or(&s.part)));
                let k = &kinds[!s.header as usize];
                new.push((n, vec![], k.0, k.1.as_str()));
            }
        }
        let dir = part.rsplit_once('/').map_or("word", |d| d.0);
        for (i, (k, content)) in kinds.iter().enumerate().filter(|k| self.blanks[k.0]) {
            let tag = ["hdr", "ftr"][i];
            let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{tag} xmlns:w=\"{W}\"><w:p/></w:{tag}>");
            new.push((free(q, &format!("{dir}/{k}m0")), x.into_bytes(), *k, content.as_str()));
        }
        if new.is_empty() {
            return Ok(o);
        }
        let names: Vec<String> = new.iter().map(|n| n.0.clone()).collect();
        let stories = (copies - 1) * self.stories.len();
        let mut ids = add_parts(q, part, new).map_err(e)?;
        let mut rest = ids.split_off(stories).into_iter();
        for (b, _) in o.blanks.iter_mut().zip(self.blanks).filter(|b| b.1) {
            *b = rest.next().unwrap_or_default();
        }
        // What they have inside, such as the logo, is the same.
        for (i, n) in names[..stories].iter().enumerate() {
            let r = rels_path(&self.stories[i % self.stories.len()].part);
            if q.exists(&r) {
                let b = q.shared(&r).map_err(e)?;
                q.set_shared(&rels_path(n), b);
            }
        }
        o.rels.extend(ids);
        o.names.extend(names.into_iter().take(stories));
        Ok(o)
    }
}

impl Template {
    pub(super) fn write_own(&self, w: What, k: usize, c: &Cursor, s: &mut Out, o: &mut String) {
        let note = |i: usize| self.own.notes[i].as_ref().and_then(|n| n.all.get(k)).map(|n| (i, n));
        match w {
            What::Itself => *o += &s.itself.to_string(),
            What::Story => *o += s.rels.get(c.copy * self.own.stories.len() + k).map_or("", String::as_str),
            What::Blank => *o += s.blanks.get(k).map_or("", String::as_str),
            What::List => {
                let Some(l) = &self.own.lists else { return };
                match c.copy {
                    0 => *o += l.all.get(k).map_or("", |x| x.0.as_str()),
                    n => *o += &(l.first + (n - 1) * l.all.len() + k).to_string(),
                }
            }
            What::Footnote | What::Endnote => {
                let Some((i, n)) = note((w == What::Endnote) as usize) else { return };
                s.itself = s.notes[i].0 as usize;
                s.notes[i].0 += 1;
                *o += &s.itself.to_string();
                let mut x = std::mem::take(&mut s.notes[i].1);
                // With the data of the place where its mark is.
                self.write_pieces(n, &mut c.clone(), s, &mut x);
                s.notes[i].1 = x;
            }
        }
    }
    /// The headers, the footers and the lists of a copy.
    pub(super) fn write_beside(&self, c: &Cursor, s: &mut Out) {
        for x in &self.own.stories {
            let mut t = String::new();
            self.write_pieces(&x.pieces, &mut c.clone(), s, &mut t);
            s.stories_len += t.len();
            s.stories.push(t);
        }
        if let Some(l) = self.own.lists.as_ref().filter(|_| c.copy > 0) {
            let mut t = std::mem::take(&mut s.lists);
            for (k, (_, x)) in l.all.iter().enumerate() {
                s.itself = l.first + (c.copy - 1) * l.all.len() + k;
                self.write_pieces(x, &mut c.clone(), s, &mut t);
            }
            s.lists = t;
        }
    }
    /// Leaves in the package what has been written.
    pub(super) fn finish(&self, q: &mut Package, s: Out) {
        for (n, (_, x)) in self.own.notes.iter().zip(&s.notes) {
            if let Some(n) = n {
                q.set(&n.part, format!("{}{x}{}", n.before, n.after).into_bytes());
            }
        }
        if let Some(l) = self.own.lists.as_ref().filter(|_| !s.lists.is_empty()) {
            q.set(&l.part, format!("{}{}{}", l.before, s.lists, l.after).into_bytes());
        }
        for (n, x) in s.names.iter().zip(s.stories) {
            q.set(n, x.into_bytes());
        }
    }
}

/// Where each level of a list starts; those of a list with a style are where the style is made.
fn starts(numbering: &Elem, id: &str) -> Vec<(String, String)> {
    let all = || numbering.elems().filter(|x| x.is("abstractNum"));
    let Some(mut a) = all().find(|x| x.attr("abstractNumId").as_deref() == Some(id)) else { return vec![] };
    if let Some(s) = a.child("numStyleLink").and_then(|x| x.attr("val")) {
        a = all().find(|x| x.child("styleLink").and_then(|y| y.attr("val")).as_ref() == Some(&s)).unwrap_or(a);
    }
    a.elems().filter(|x| x.is("lvl")).filter_map(|x| Some((x.attr("ilvl")?, x.child("start").and_then(|y| y.attr("val")).unwrap_or_else(|| "0".into())))).collect()
}

/// The list of each paragraph style that has one.
#[derive(Default)]
struct Styled {
    by: HashMap<String, InStyle>,
}
struct InStyle {
    num: String,
    level: String,
    indent: Option<Elem>,
}
impl Styled {
    fn read(styles: &Elem, numbering: &Elem) -> Styled {
        let val = |x: &Elem, n: &str| x.child(n).and_then(|y| y.attr("val"));
        let all: HashMap<String, &Elem> = styles.elems().filter(|x| x.is("style") && x.attr("type").as_deref() == Some("paragraph")).filter_map(|x| Some((x.attr("styleId")?, x))).collect();
        let of_list = |num: &str, style: &str| {
            let n = numbering.elems().find(|x| x.is("num") && x.attr("numId").as_deref() == Some(num))?;
            let a = val(n, "abstractNumId")?;
            let a = numbering.elems().find(|x| x.is("abstractNum") && x.attr("abstractNumId").as_ref() == Some(&a))?;
            a.elems().find(|x| x.is("lvl") && val(x, "pStyle").as_deref() == Some(style))?.attr("ilvl")
        };
        let mut by = HashMap::new();
        for id in all.keys() {
            let (mut at, mut level, mut indent) = (id.clone(), None, None::<Elem>);
            // The style, and those it is based on.
            for _ in 0..20 {
                let Some(s) = all.get(&at) else { break };
                let ppr = s.child("pPr");
                if let Some(i) = ppr.and_then(|p| p.child("ind")) {
                    match &mut indent {
                        None => indent = Some(i.clone()),
                        Some(x) => for (n, v) in i.attributes() {
                            if x.attr(n.rsplit(':').next().unwrap_or_default()).is_none() {
                                x.set_attr(&n, &v);
                            }
                        },
                    }
                }
                let n = ppr.and_then(|p| p.child("numPr"));
                level = level.or_else(|| n.and_then(|n| val(n, "ilvl")));
                if let Some(num) = n.and_then(|n| val(n, "numId")) {
                    let level = of_list(&num, id).or_else(|| of_list(&num, &at)).or(level).unwrap_or_else(|| "0".into());
                    by.insert(id.clone(), InStyle { num, level, indent });
                    break;
                }
                match val(s, "basedOn") {
                    Some(b) => at = b,
                    None => break,
                }
            }
        }
        Styled { by }
    }
    fn of(&self, style: Option<&str>) -> Option<&InStyle> {
        self.by.get(style?)
    }
}
