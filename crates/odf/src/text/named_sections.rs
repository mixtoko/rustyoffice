//! Named sections. In the model they are marks between the blocks (`Block::Open`, `Block::Close`),
//! because in ODF one may go over changes of page, which in Word are sections of their own.
use super::dom::{E, H};
use super::model::*;
use ooxml::named_section::{clean_name, hide_text, NamedSection, SectionKey, SectionLink};
use ooxml::tree::Tree;
use super::kept::{Kept, Row};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Name of the sections of ODF that only carry the columns of one of Word.
pub const ONLY_COLUMNS: &str = "Columnas";
/// Style of the empty paragraph that ODF has under the last columns when endnotes come after them.
pub const COLUMNS_END: &str = "Columns End";

// ---------- ODF ----------

/// The numbering of its notes is another element: its names go with this before them.
const NOTES: [(&str, &str); 2] = [("footnote", "footnote-"), ("endnote", "endnote-")];
/// `HERE` is that it has notes of its own, whatever it says of them.
const HERE: &str = "here";
static SECTION: &[Row] = &[
    ("text:display", 1, "true"),
    ("text:condition", 1, ""),
    ("text:is-hidden", 1, "false"),
    ("fo:background-color", 2, "transparent"),
    ("fo:margin-left", 3, "0cm"),
    ("fo:margin-right", 3, "0cm"),
    ("style:writing-mode", 4, "page"),
    ("style:editable", 5, "false"),
    (UNBALANCED, 6, "false"),
    ("footnote-here", 7, ""),
    ("footnote-text:start-value", 7, ""),
    ("footnote-style:num-format", 7, ""),
    ("footnote-style:num-prefix", 7, ""),
    ("footnote-style:num-suffix", 7, ""),
    ("footnote-style:num-letter-sync", 7, "false"),
    ("endnote-here", 8, ""),
    ("endnote-text:start-value", 8, ""),
    ("endnote-style:num-format", 8, ""),
    ("endnote-style:num-prefix", 8, ""),
    ("endnote-style:num-suffix", 8, ""),
    ("endnote-style:num-letter-sync", 8, "false"),
];
/// Its columns are filled one after another.
pub const UNBALANCED: &str = "text:dont-balance-text-columns";

/// What a `text:section` and its style say that a DOCX cannot.
fn look(c: &E, props: Option<&E>, hidden: bool, known: bool) -> Option<String> {
    let mut attrs: Vec<(String, &str)> = c.a.iter().filter(|a| a.0 != "text:style-name" && !(known && CONDITIONS.contains(&&*a.0))).map(|a| (a.0.clone(), a.1.as_str())).collect();
    if let Some(p) = props {
        attrs.extend(p.a.iter().map(|a| (a.0.clone(), a.1.as_str())));
        for n in p.elems().filter(|n| n.is("text:notes-configuration")).take(2) {
            let Some((_, before)) = NOTES.iter().find(|k| n.attr("text:note-class") == Some(k.0)) else { continue };
            attrs.push((format!("{before}{HERE}"), "1"));
            attrs.extend(n.a.iter().map(|a| (format!("{before}{}", a.0), a.1.as_str())));
        }
    }
    Kept::from_attrs(SECTION, attrs.iter().map(|(n, x)| (n.as_str(), *x)), &[], || if hidden { HIDDEN.into() } else { String::new() }).word().map(|w| ooxml::xml::unescape(w.as_bytes()).into_owned())
}
const HIDDEN: &str = " text:display=\"none\"";
/// Those of a condition that is known (`NamedSection::condition`).
const CONDITIONS: [&str; 3] = ["text:display", "text:condition", "text:is-hidden"];

/// The file it comes from, that goes before what it holds.
pub fn source(s: &NamedSection) -> String {
    let Some(l) = &s.link else { return String::new() };
    let mut o = format!("<text:section-source xlink:type=\"simple\" xlink:href=\"{}\"", super::dom::xml_escape(&l.href));
    for (k, v) in [("text:section-name", &l.part), ("text:filter-name", &l.filter)].into_iter().filter(|x| !x.1.is_empty()) {
        let _ = write!(o, " {k}=\"{}\"", super::dom::xml_escape(v));
    }
    o + "/>"
}

/// The attributes of its `text:section`, those of its style and what goes inside it, with what was kept.
pub fn odt_look(s: &NamedSection, own: &mut String) -> (String, String) {
    let (mut style, mut inside) = (String::new(), String::new());
    let Some(l) = &s.look else { return (style, inside) };
    let mut all = std::mem::take(own);
    Kept::from_word(SECTION, l).put(SECTION, &mut all);
    let mut notes = [String::new(), String::new()];
    for (n, x) in super::kept::written(&all) {
        let to = match NOTES.iter().position(|k| n.starts_with(k.1)) {
            Some(i) => {
                let _ = write!(notes[i], " {}=\"{}\"", &n[NOTES[i].1.len()..], super::dom::xml_escape(&x));
                continue;
            }
            None if n.starts_with("fo:") || n.starts_with("style:") || n == UNBALANCED => &mut style,
            None => &mut *own,
        };
        let _ = write!(to, " {n}=\"{}\"", super::dom::xml_escape(&x));
    }
    for (k, x) in NOTES.iter().zip(notes) {
        if let Some(x) = x.strip_prefix(&format!(" {HERE}=\"1\"")) {
            let _ = write!(inside, "<text:notes-configuration text:note-class=\"{}\"{x}/>", k.0);
        }
    }
    (style, inside)
}

/// The one a `text:section` is, with the properties of its style, unless it is only there for its columns.
pub fn from_odt(c: &E, props: Option<&E>, d: &mut Doc) -> Option<NamedSection> {
    let name = c.attr("text:name").unwrap_or("");
    let protected = c.attr("text:protected") == Some("true");
    let hidden = match c.attr("text:display") {
        Some("none") => true,
        Some("condition") => c.attr("text:is-hidden") == Some("true"),
        _ => false,
    };
    let hash = c.attr("text:protection-key").filter(|k| !k.trim().is_empty());
    let key = hash.and_then(|k| SectionKey::read(k, c.attr("text:protection-key-digest-algorithm")));
    if hash.is_some() && key.is_none() {
        d.warn("La contraseña de alguna sección protegida no se entiende: queda protegida sin ella.");
    }
    let condition = c.attr("text:condition").filter(|_| c.attr("text:display") == Some("condition"));
    let condition = ooxml::named_section::condition(condition);
    let source = c.child("text:section-source");
    let link = source.and_then(|s| SectionLink::read(s.attr("xlink:href"), s.attr("text:section-name"), s.attr("text:filter-name")));
    if source.is_some() && link.is_none() || c.child("office:dde-source").is_some() {
        d.warn("Las secciones enlazadas a otro archivo se guardan con su contenido, sin el enlace.");
    }
    if !hidden && !protected && name.strip_prefix(ONLY_COLUMNS).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(NamedSection { name: clean_name(name), hidden, protected, key, look: look(c, props, hidden, condition.is_some()), condition, link })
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
    let hidden = match &s.condition {
        Some(c) => format!(" text:condition=\"{}\" text:display=\"condition\"{}", super::dom::xml_escape(c), if s.hidden { " text:is-hidden=\"true\"" } else { "" }),
        None => if s.hidden { HIDDEN.into() } else { String::new() },
    };
    format!(
        " text:name=\"{}\"{}{}{hidden}",
        super::dom::xml_escape(&name),
        if s.protected { " text:protected=\"true\"" } else { "" },
        s.key.as_ref().map_or(String::new(), |k| k.odt_attributes())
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
    NamedSection::read(val("w:tag"), val("w:alias"), val("w:lock"), |k| p.attr(&format!("ro:{k}")).map(String::from))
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
pub struct Open {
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
    /// For another part of the document, such as a header: none is open there. They come `back` after it.
    pub fn apart(&mut self) -> Vec<Open> {
        std::mem::take(&mut self.open)
    }
    pub fn back(&mut self, around: Vec<Open>) {
        self.open = around;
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
