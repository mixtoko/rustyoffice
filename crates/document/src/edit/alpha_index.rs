//! Alphabetical index: entries marked with Word's `XE` field and the `INDEX` field that lists
//! them with their pages, grouped by initial letter.
//!
//! The index is built on demand (Insert > Alphabetical Index, or again to update it): looking for
//! the entries walks the document once, never while typing.
use super::*;

/// The gallery of the control around an index and its title.
const GALLERY: &str = "Index";
/// Most entries an index lists.
const MAX_ENTRIES: usize = 20_000;

pub use ooxml::word_fields::{parse_xe, xe_instruction};
use ooxml::word_fields::clean;

/// Key to sort and merge entries: case and accents do not count, as in a dictionary; ñ goes
/// after n, as in Spanish.
pub fn sort_key(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => o.push('a'),
            'é' | 'è' | 'ê' | 'ë' => o.push('e'),
            'í' | 'ì' | 'î' | 'ï' => o.push('i'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => o.push('o'),
            'ú' | 'ù' | 'û' | 'ü' => o.push('u'),
            'ç' => o.push('c'),
            'ñ' => o.push_str("n\u{ff}"),
            c => o.push(c),
        }
    }
    o
}
/// The letter an entry goes under: `#` for numbers and symbols.
pub fn initial(s: &str) -> String {
    match s.chars().next() {
        Some(c) if c.to_lowercase().eq("ñ".chars()) => "Ñ".into(),
        Some(_) => match sort_key(s).chars().next() {
            Some(k) if k.is_alphabetic() => k.to_uppercase().collect(),
            _ => "#".into(),
        },
        None => "#".into(),
    }
}

/// A line of the index.
#[derive(Clone, Debug, PartialEq)]
pub enum IndexLine {
    /// The letter heading a group.
    Letter(String),
    /// Text, level (0 main entry, 1 sub-entry) and the pages, already sorted.
    Entry(String, u8, Vec<usize>),
}

/// The lines of the index of some entries (main, sub-entry, page), sorted and grouped.
pub fn index_lines(entries: &[(String, String, Option<usize>)], letters: bool) -> Vec<IndexLine> {
    use std::collections::BTreeMap;
    // main key → (text, its pages, sub-entries key → (text, pages)).
    type Subs = BTreeMap<String, (String, Vec<usize>)>;
    let mut m: BTreeMap<String, (String, Vec<usize>, Subs)> = BTreeMap::new();
    for (main, sub, page) in entries.iter().take(MAX_ENTRIES) {
        let e = m.entry(sort_key(main)).or_insert_with(|| (main.clone(), vec![], BTreeMap::new()));
        if sub.is_empty() {
            e.1.extend(page);
        } else {
            e.2.entry(sort_key(sub)).or_insert_with(|| (sub.clone(), vec![])).1.extend(page);
        }
    }
    let mut v = vec![];
    let mut letter = String::new();
    for (_, (main, mut pages, subs)) in m {
        let l = initial(&main);
        if letters && l != letter {
            v.push(IndexLine::Letter(l.clone()));
            letter = l;
        }
        pages.light_sort();
        pages.dedup();
        v.push(IndexLine::Entry(main, 0, pages));
        for (_, (s, mut p)) in subs {
            p.light_sort();
            p.dedup();
            v.push(IndexLine::Entry(s, 1, p));
        }
    }
    v
}

/// The `XE` entries of a paragraph, in order.
fn entries_of(x: &Elem) -> Vec<(String, String)> {
    fields_of(x, &parse_xe)
}
/// What is read of the instructions of its fields, in order.
pub(super) fn fields_of<T>(x: &Elem, read: &dyn Fn(&str) -> Option<T>) -> Vec<T> {
    let mut open: Vec<String> = vec![];
    let mut found = vec![];
    x.walk(&mut |y| match y.local() {
        "fldChar" => match y.attr("fldCharType").as_deref() {
            Some("begin") => open.push(String::new()),
            Some("end") => {
                if let Some(i) = open.pop() {
                    found.extend(read(&i));
                }
            }
            _ => {}
        },
        "instrText" => {
            if let Some(i) = open.last_mut().filter(|i| i.len() < 2000) {
                i.push_str(&y.text());
            }
        }
        "fldSimple" => found.extend(y.attr("instr").and_then(|i| read(&i))),
        _ => {}
    });
    found
}

/// Whether there is an element of those names in another.
fn holds(x: &Elem, names: &[&str]) -> bool {
    let mut on = false;
    x.walk(&mut |y| on |= names.contains(&y.local()));
    on
}
fn shown_text(x: &Elem) -> String {
    let mut s = String::new();
    x.walk(&mut |y| {
        if y.is("t") {
            s.push_str(&y.text())
        }
    });
    s
}

/// Where a text ends the first time that another says it, as whole words.
fn first_place(s: &str, text: &str) -> Option<usize> {
    let (first, last) = (text.chars().next()?, text.chars().next_back()?);
    s.match_indices(text).map(|(i, t)| (i, i + t.len())).find_map(|(a, b)| {
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let apart = !(first.is_alphanumeric() && letter(s[..a].chars().next_back())) && !(last.is_alphanumeric() && letter(s[b..].chars().next()));
        apart.then_some(b)
    })
}
/// The instruction of an index with letters or without them: the rest that it says goes on.
fn with_letters(instr: Option<String>, letters: bool) -> String {
    let Some(old) = instr else { return if letters { "INDEX \\h \"A\" \\e \", \"" } else { "INDEX \\e \", \"" }.into() };
    let mut o = String::from("INDEX");
    let words = ooxml::word_fields::words(&old);
    let mut had = false;
    let mut w = words.iter().skip(1).peekable();
    while let Some(x) = w.next() {
        // What a switch takes, if it takes something.
        let value = if x.starts_with('\\') { w.next_if(|v| !v.starts_with('\\')) } else { None };
        if x.eq_ignore_ascii_case("\\h") {
            had = true;
            if !letters {
                continue;
            }
        }
        o.push(' ');
        o += x;
        if let Some(v) = value {
            o += &format!(" \"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
        }
    }
    if letters && !had {
        o += " \\h \"A\"";
    }
    o
}
/// Whether a field instruction is `INDEX`.
fn is_index(instr: &str) -> bool {
    instr.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("INDEX"))
}

impl Editor {
    /// The index entries of the body: paragraph, main entry and sub-entry.
    pub fn index_entries(&self) -> Vec<(u32, String, String)> {
        let mut v = vec![];
        for p in &self.ids {
            if !self.in_body(*p) || v.len() >= MAX_ENTRIES {
                continue;
            }
            let Ok((_, _, x)) = self.place(*p) else { continue };
            v.extend(entries_of(&x).into_iter().map(|(a, b)| (*p, a, b)));
        }
        v
    }

    /// Marks an index entry at the end of the selection (an `XE` field, which is not seen).
    pub fn insert_index_entry(&mut self, sel: Selection, main: &str, sub: &str) -> R<Selection> {
        let main = clean(main);
        if main.is_empty() {
            return Err("escribe el texto de la entrada".into());
        }
        let instr = xe_instruction(&main, sub);
        let (_, b) = self.normalized(sel);
        self.step(sel, false, |e| {
            let a = e.outside_deletion(b);
            e.put_entry(a, &instr)?;
            Ok(sel)
        })
    }

    /// Marks the entry in every paragraph of the body that says `text`, after the first time it does, as
    /// whole words and with the same capitals. Returns how many are new.
    pub fn insert_index_entries(&mut self, sel: Selection, text: &str, main: &str, sub: &str) -> R<(Selection, usize)> {
        let (main, text) = (clean(main), text.trim());
        if main.is_empty() || text.is_empty() {
            return Err("escribe el texto de la entrada".into());
        }
        let instr = xe_instruction(&main, sub);
        let entry = parse_xe(&instr);
        let mut at: Vec<TextPos> = vec![];
        for p in &self.ids {
            if at.len() >= MAX_ENTRIES || !self.in_body(*p) {
                continue;
            }
            let Some(t) = self.paragraph(*p).map(|x| x.logical()) else { continue };
            let Some(i) = first_place(&t, text) else { continue };
            let known = self.place(*p).is_ok_and(|(_, _, x)| entries_of(&x).into_iter().any(|e| Some(e) == entry));
            if !known {
                at.push(TextPos { p: *p, i: i as u32 });
            }
        }
        let n = at.len();
        if n == 0 {
            return Ok((sel, 0));
        }
        let s = self.step(sel, false, |e| {
            let at: Vec<TextPos> = at.into_iter().map(|a| e.outside_deletion(a)).collect();
            for a in at {
                e.put_entry(a, &instr)?;
            }
            Ok(sel)
        })?;
        Ok((s, n))
    }
    fn put_entry(&mut self, a: TextPos, instr: &str) -> R<()> {
        let (pp, k, mut x) = self.place(a.p)?;
        let mut f = self.fonts(a.p);
        let rpr = format_at(&x, &f, a.i);
        let mut v = self.field(instr, "", rpr.as_ref());
        // Begin, instruction and end: an entry has no result.
        v.drain(2..4);
        self.put_new(&mut x, &mut f, a.i, v);
        self.set_paragraph(pp, k, x);
        Ok(())
    }

    /// The alphabetical index already in the body.
    fn current_index(&self) -> Option<super::contents::Found> {
        // Its title is one paragraph.
        self.find_index("", &is_index).map(|z| super::contents::Found { title: z.title.min(1), ..z })
    }
    /// Whether the index there is groups its entries under their letter; `None` without one.
    pub fn alphabetical_index_letters(&self) -> Option<bool> {
        let z = self.current_index()?;
        Some(self.instruction_of_index(&z)?.contains("\\h"))
    }
    fn instruction_of_index(&self, z: &super::contents::Found) -> Option<String> {
        let Some(Child::E(x)) = self.tree.root.find(z.parent)?.children.get(z.i) else { return None };
        // The entries have fields inside too: only up to the end of its own instruction.
        super::contents::instruction_in(x, &is_index)
    }
    pub fn has_alphabetical_index(&self) -> bool {
        self.current_index().is_some()
    }

    /// Puts the alphabetical index before the paragraph at the cursor, or updates the one there
    /// is. `page` gives the page of a paragraph.
    pub fn insert_alphabetical_index(&mut self, sel: Selection, title: &str, letters: bool, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        self.alphabetical_index(sel, Some(title), letters, page)
    }
    /// Brings up to date the alphabetical index there is, with the title it has.
    pub(super) fn update_alphabetical_index(&mut self, sel: Selection, letters: bool, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        self.alphabetical_index(sel, None, letters, page)
    }
    /// The title of the index there is; `None` without an index.
    pub fn alphabetical_index_title(&self) -> Option<String> {
        let z = self.current_index()?;
        let p = self.title_of_index(&z)?;
        Some(shown_text(&p).trim().to_string())
    }
    /// The title of an index, without the start of the field: it is its first paragraph, unless
    /// that is already a letter or an entry.
    fn title_of_index(&self, z: &super::contents::Found) -> Option<Elem> {
        if z.title > 0 {
            return self.index_title(z).into_iter().next();
        }
        let Child::E(x) = self.tree.root.find(z.parent)?.children.get(z.i)? else { return None };
        if !x.is("p") || z.n < 2 {
            return None;
        }
        let t = shown_text(x);
        let t = t.trim();
        let ppr = x.child("pPr");
        let style = ppr.and_then(|p| p.child("pStyle")).and_then(|s| s.attr("val")).unwrap_or_default();
        // Word calls its entries `Index1`; ours hang.
        let entry = style.ends_with(|c: char| c.is_ascii_digit()) || ppr.and_then(|p| p.child("ind")).is_some_and(|i| i.attr("hanging").is_some());
        if entry || t.chars().count() < 2 || t.ends_with(|c: char| c.is_numeric()) {
            return None;
        }
        let mut p = x.clone();
        let start = x.children.iter().rposition(|h| matches!(h, Child::E(r) if holds(r, &["fldChar", "instrText"])))?;
        let mut k = 0;
        p.children.retain(|h| {
            k += 1;
            k > start + 1 || matches!(h, Child::E(x) if x.is("pPr"))
        });
        Some(p)
    }
    fn alphabetical_index(&mut self, sel: Selection, title: Option<&str>, letters: bool, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        if sel.0 != sel.1 && self.current_index().is_none() {
            return self.as_one(|e| {
                let s = e.index_room(sel)?;
                e.alphabetical_index(s, title, letters, page)
            });
        }
        let entries: Vec<(String, String, Option<usize>)> = self.index_entries().into_iter().map(|(p, a, b)| (a, b, page(p))).collect();
        let lines = index_lines(&entries, letters);
        let current = self.current_index();
        let old: Vec<Elem> = current.as_ref().and_then(|z| self.title_of_index(z)).into_iter().collect();
        let title: Option<String> = title.map(|t| t.chars().filter(|c| !c.is_control()).take(200).collect());
        let titles = |e: &mut Editor| match &title {
            Some(t) => e.title_paragraphs(t, old.clone(), 28),
            None => old.clone(),
        };
        let instr = with_letters(current.as_ref().and_then(|z| self.instruction_of_index(z)), letters);
        let make = |e: &mut Editor, mut out: Vec<Elem>| -> R<Vec<Elem>> {
            for l in &lines {
                let p = match l {
                    IndexLine::Letter(s) => {
                        let mut p = e.xml("<w:p><w:pPr><w:keepNext/><w:spacing w:before=\"120\" w:after=\"40\"/></w:pPr></w:p>");
                        let mut r = e.xml("<w:r><w:rPr><w:b/></w:rPr></w:r>");
                        r.children.extend(e.content(s));
                        p.children.push(Child::E(r));
                        p
                    }
                    IndexLine::Entry(s, level, pages) => {
                        let left = 220 + *level as u32 * 220;
                        let mut p = e.xml(&format!("<w:p><w:pPr><w:spacing w:after=\"0\"/><w:ind w:left=\"{left}\" w:hanging=\"220\"/></w:pPr></w:p>"));
                        let nums: Vec<String> = pages.iter().map(|n| e.page_label(*n)).collect();
                        let text = if nums.is_empty() { s.clone() } else { format!("{s}, {}", nums.join(", ")) };
                        let r = e.run(&text, None);
                        p.children.push(Child::E(r));
                        p
                    }
                };
                out.push(p);
            }
            if lines.is_empty() {
                let mut p = e.xml("<w:p></w:p>");
                let r = e.run("No hay entradas de índice: márcalas con Insertar > Entrada de índice.", None);
                p.children.push(Child::E(r));
                out.push(p);
            }
            let begin = e.field_begin(&instr);
            let k = after_ppr(&out[0]);
            out[0].children.splice(k..k, begin);
            let end = e.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
            if let Some(last) = out.last_mut() {
                last.children.push(Child::E(end));
            }
            Ok(out)
        };
        if let Some(z) = current {
            return self.step(sel, false, |e| {
                let t = titles(e);
                // The title goes before the field, in the control of both: Word takes away what is in
                // the field when it updates it. Where a section ends in it there is no control.
                let whole = z.control || t.is_empty();
                let own = !whole && !e.ends_section(&z);
                let (before, inside) = if whole { (t.clone(), vec![]) } else if own { (vec![], vec![]) } else { (vec![], t.clone()) };
                let v = make(e, inside)?;
                e.replace_index(&z, before, v);
                if let Some(z) = e.current_index().filter(|_| own) {
                    let v = t.into_iter().chain(e.index_blocks(&z)).collect();
                    let x = e.index_control(GALLERY, v);
                    e.subst(z.parent, z.i, z.n, vec![Child::E(x)]);
                }
                Ok(sel)
            })
            .map(|s| if self.exists(s.1) { s } else { (self.start(), self.start()) });
        }
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (parent, i, _) = self.place(sel.1.p)?;
        if parent != body {
            return Err("el índice va fuera de tablas y cuadros".into());
        }
        self.step(sel, false, |e| {
            let t = titles(e);
            let v = make(e, vec![])?;
            let v = if t.is_empty() { v } else { vec![e.index_control(GALLERY, t.into_iter().chain(v).collect())] };
            Ok(e.put_index(sel, body, i, v.into_iter().map(Child::E).collect()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xe_instructions() {
        assert_eq!(parse_xe(" XE \"Fruta:Manzana\" "), Some(("Fruta".into(), "Manzana".into())));
        assert_eq!(parse_xe("XE \"Río\""), Some(("Río".into(), String::new())));
        assert_eq!(parse_xe("xe \"Hora\\: 10\""), Some(("Hora: 10".into(), String::new())));
        assert_eq!(parse_xe("XE \"\""), None);
        assert_eq!(parse_xe("INDEX \\h \"A\""), None);
        assert_eq!(parse_xe(&xe_instruction("a:b", "c")), Some(("a:b".into(), "c".into())));
    }

    #[test]
    fn lines_sorted_and_grouped() {
        let e = |a: &str, b: &str, p: usize| (a.to_string(), b.to_string(), Some(p));
        let v = index_lines(&[e("pera", "", 3), e("Árbol", "", 2), e("árbol", "", 2), e("Pera", "verde", 5), e("ñu", "", 1), e("nube", "", 9), e("1984", "", 4), e("Árbol", "", 7)], true);
        assert_eq!(
            v,
            vec![
                IndexLine::Letter("#".into()),
                IndexLine::Entry("1984".into(), 0, vec![4]),
                IndexLine::Letter("A".into()),
                IndexLine::Entry("Árbol".into(), 0, vec![2, 7]),
                IndexLine::Letter("N".into()),
                IndexLine::Entry("nube".into(), 0, vec![9]),
                IndexLine::Letter("Ñ".into()),
                IndexLine::Entry("ñu".into(), 0, vec![1]),
                IndexLine::Letter("P".into()),
                IndexLine::Entry("pera".into(), 0, vec![3]),
                IndexLine::Entry("verde".into(), 1, vec![5]),
            ]
        );
    }
}
