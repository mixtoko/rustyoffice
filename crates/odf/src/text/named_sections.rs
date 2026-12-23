//! Named sections. In the model they are marks between the blocks (`Block::Open`, `Block::Close`),
//! because in ODF one may go over changes of page, which in Word are sections of their own.
use super::dom::{E, H};
use super::model::*;
use ooxml::named_section::{clean_name, hide_text, NamedSection, SectionKey, ALGORITHM, KEY};
use ooxml::tree::Tree;
use std::collections::{HashMap, HashSet};

/// Name of the sections of ODF that only carry the columns of one of Word.
pub const ONLY_COLUMNS: &str = "Columnas";

// ---------- ODF ----------

/// The one a `text:section` is, unless it is only there for its columns.
pub fn from_odt(c: &E, d: &mut Doc) -> Option<NamedSection> {
    let name = c.attr("text:name").unwrap_or("");
    let protected = c.attr("text:protected") == Some("true");
    let hidden = match c.attr("text:display") {
        Some("none") => true,
        Some("condition") => {
            d.warn("Las secciones que se ocultan con una condición se quedan como están ahora.");
            c.attr("text:is-hidden") == Some("true")
        }
        _ => false,
    };
    let hash = c.attr("text:protection-key").filter(|k| !k.trim().is_empty());
    let key = hash.and_then(|k| SectionKey::read(k, c.attr("text:protection-key-digest-algorithm")));
    if hash.is_some() && key.is_none() {
        d.warn("La contraseña de alguna sección protegida no se entiende: queda protegida sin ella.");
    }
    if c.child("text:section-source").is_some() || c.child("office:dde-source").is_some() {
        d.warn("Las secciones enlazadas a otro archivo se guardan con su contenido, sin el enlace.");
    }
    if !hidden && !protected && name.strip_prefix(ONLY_COLUMNS).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(NamedSection { name: clean_name(name), hidden, protected, key })
}
/// The attributes of its `text:section`, with a name that is not repeated.
pub fn odt_attributes(s: &NamedSection, used: &mut HashSet<String>, counts: &mut HashMap<String, u32>) -> String {
    let base = if s.name.is_empty() { ooxml::word("Sección") } else { &s.name };
    let mut name = base.to_string();
    let n = counts.entry(base.to_string()).or_insert(1);
    while !used.insert(name.clone()) {
        *n += 1;
        name = format!("{base} ({n})");
    }
    format!(
        " text:name=\"{}\"{}{}{}",
        super::dom::xml_escape(&name),
        if s.protected { " text:protected=\"true\"" } else { "" },
        s.key.as_ref().map_or(String::new(), |k| k.odt_attributes()),
        if s.hidden { " text:display=\"none\"" } else { "" }
    )
}

// ---------- Marks ----------

/// The section the blocks are, if they are all in only one.
pub fn whole(b: &[Block]) -> Option<(&NamedSection, &[Block])> {
    let (Some(Block::Open(s)), Some(Block::Close(_))) = (b.first(), b.last()) else { return None };
    let mut depth = 0;
    for (i, x) in b.iter().enumerate() {
        match x {
            Block::Open(_) => depth += 1,
            Block::Close(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (i + 1 == b.len()).then(|| (&**s, &b[1..i]));
        }
    }
    None
}
/// Those left open by these blocks, after the ones that already were.
pub fn left_open(before: &[NamedSection], b: &[Block]) -> Vec<NamedSection> {
    let mut v = before.to_vec();
    for x in b {
        match x {
            Block::Open(s) => v.push((**s).clone()),
            Block::Close(_) => {
                v.pop();
            }
            _ => {}
        }
    }
    v
}
/// Whether something outside the hidden sections is there to be seen.
pub fn any_visible<'a>(b: impl IntoIterator<Item = &'a Block>) -> bool {
    let mut open: Vec<bool> = vec![];
    b.into_iter().any(|x| {
        match x {
            Block::Open(s) => open.push(s.hidden),
            Block::Close(_) => {
                open.pop();
            }
            _ => return !open.contains(&true),
        }
        false
    })
}
/// Goes on with a section that the end of a page section had cut in two.
pub fn goes_on(before: Option<&mut Section>, blocks: &[Block], s: &NamedSection) -> bool {
    let Some(b) = before.filter(|_| blocks.is_empty()) else { return false };
    if !matches!(b.blocks.last(), Some(Block::Close(n)) if !n.is_empty() && *n == s.name) {
        return false;
    }
    b.blocks.pop();
    true
}

// ---------- DOCX ----------

/// The one a content control is.
pub fn from_sdt(x: &E) -> Option<NamedSection> {
    let p = x.child("w:sdtPr").filter(|_| x.is("w:sdt"))?;
    let val = |k: &str| p.child(k).and_then(|x| x.attr("w:val"));
    NamedSection::read(val("w:tag"), val("w:alias"), val("w:lock"), [KEY, ALGORITHM].map(|k| p.attr(&format!("ro:{k}"))))
}
/// The content of a hidden one, as it was before hiding it.
pub fn shown(e: &E) -> E {
    let mut e = e.clone();
    show(&mut e);
    e
}
fn show(e: &mut E) {
    if e.is("w:rPr") {
        e.h.retain(|h| !matches!(h, H::E(x) if x.is("w:vanish") && x.attr("w:val").is_none()));
        for h in &mut e.h {
            let H::E(x) = h else { continue };
            if x.is("w:vanish") && x.attr("w:val") == Some("on") {
                x.a.iter_mut().for_each(|a| a.1 = "0".into());
            }
        }
        return;
    }
    for h in &mut e.h {
        if let H::E(x) = h {
            // Another one inside is shown when it is read.
            if from_sdt(x).is_none_or(|s| !s.hidden) {
                show(x);
            }
        }
    }
}
/// The sections being written to a DOCX.
#[derive(Default)]
pub struct Controls {
    open: Vec<Open>,
    next: u32,
}
struct Open {
    section: NamedSection,
    /// Where its content starts, once something has been written in it.
    from: Option<usize>,
    /// It goes on from the page section before.
    again: bool,
}
impl Controls {
    pub fn open(&mut self, s: &NamedSection) {
        self.open.push(Open { section: s.clone(), from: None, again: false });
    }
    /// Before anything is written, those that were waiting for it.
    pub fn start(&mut self, o: &mut String) {
        for x in self.open.iter_mut().filter(|x| x.from.is_none()) {
            self.next += 1;
            o.push_str("<w:sdt>");
            o.push_str(&x.section.properties(1_800_000_000 + self.next));
            o.push_str("<w:sdtContent>");
            x.from = Some(o.len());
        }
    }
    pub fn close(&mut self, o: &mut String) {
        if self.open.last().is_some_and(|x| x.from.is_none() && !x.again) {
            self.start(o);
            o.push_str("<w:p/>");
        }
        if let Some(x) = self.open.pop() {
            finish(&x, o);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
    /// A page section ends: they are cut there, and go on in the next one.
    pub fn cut(&mut self, o: &mut String) {
        for x in self.open.iter_mut().rev() {
            finish(x, o);
            x.again |= x.from.take().is_some();
        }
    }
}
fn finish(x: &Open, o: &mut String) {
    let Some(from) = x.from else { return };
    if x.section.hidden {
        let xml = format!("<x>{}</x>", &o[from..]);
        if let Ok(mut t) = Tree::read(xml.as_bytes()) {
            hide_text(&mut t.root, true);
            o.truncate(from);
            let mut new = String::with_capacity(xml.len() * 2);
            t.root.write(&mut new);
            o.push_str(new.strip_prefix("<x>").and_then(|s| s.strip_suffix("</x>")).unwrap_or_default());
        }
    }
    o.push_str("</w:sdtContent></w:sdt>");
}
