//! Alphabetical index: entries marked with Word's `XE` field and the `INDEX` field that lists
//! them with their pages, grouped by initial letter.
//!
//! The index is built on demand (Insert > Alphabetical Index, or again to update it): looking for
//! the entries walks the document once, never while typing.
use super::comments::put_at;
use super::*;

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
        pages.sort_unstable();
        pages.dedup();
        v.push(IndexLine::Entry(main, 0, pages));
        for (_, (s, mut p)) in subs {
            p.sort_unstable();
            p.dedup();
            v.push(IndexLine::Entry(s, 1, p));
        }
    }
    v
}

/// The `XE` entries of a paragraph, in order.
fn entries_of(x: &Elem) -> Vec<(String, String)> {
    let mut open: Vec<String> = vec![];
    let mut found = vec![];
    x.walk(&mut |y| match y.local() {
        "fldChar" => match y.attr("fldCharType").as_deref() {
            Some("begin") => open.push(String::new()),
            Some("end") => {
                if let Some(i) = open.pop() {
                    found.extend(parse_xe(&i));
                }
            }
            _ => {}
        },
        "instrText" => {
            if let Some(i) = open.last_mut().filter(|i| i.len() < 2000) {
                i.push_str(&y.text());
            }
        }
        "fldSimple" => found.extend(y.attr("instr").and_then(|i| parse_xe(&i))),
        _ => {}
    });
    found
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
            let (pp, k, mut x) = e.place(a.p)?;
            let mut f = e.fonts(a.p);
            let rpr = format_at(&x, &f, a.i);
            let mut v = e.field(&instr, "", rpr.as_ref());
            // Begin, instruction and end: an entry has no result.
            v.drain(2..4);
            put_at(&mut e.tree, &mut x, &mut f, a.i, v);
            e.set_paragraph(pp, k, x);
            Ok(sel)
        })
    }

    /// The alphabetical index already in the body: first and last of its blocks.
    fn current_index(&self) -> Option<(u32, usize, usize)> {
        let body = self.tree.root.child("body")?;
        let mut start = None;
        let mut depth = 0i32;
        for (i, h) in body.children.iter().enumerate() {
            let Child::E(x) = h else { continue };
            if !x.is("p") && start.is_none() {
                continue;
            }
            // The field instructions of this block, in order.
            let mut ins = String::new();
            let mut events = vec![];
            x.walk(&mut |y| match y.local() {
                "fldChar" => events.push((y.attr("fldCharType").unwrap_or_default(), std::mem::take(&mut ins))),
                "instrText" if ins.len() < 2000 => ins.push_str(&y.text()),
                _ => {}
            });
            for (k, (kind, _)) in events.iter().enumerate() {
                match kind.as_str() {
                    "begin" if start.is_some() => depth += 1,
                    "begin" => {
                        // The instruction comes before the next mark.
                        let instr = events.get(k + 1).map(|e| e.1.as_str()).unwrap_or("");
                        if is_index(instr) {
                            start = Some(i);
                            depth = 1;
                        }
                    }
                    "end" if start.is_some() => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((body.id, start?, i));
                        }
                    }
                    _ => {}
                }
            }
        }
        start.map(|s| (body.id, s, s))
    }
    pub fn has_alphabetical_index(&self) -> bool {
        self.current_index().is_some()
    }

    /// Puts the alphabetical index before the paragraph at the cursor, or updates the one there
    /// is. `page` gives the page of a paragraph.
    pub fn insert_alphabetical_index(&mut self, sel: Selection, title: &str, letters: bool, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        let entries: Vec<(String, String, Option<usize>)> = self.index_entries().into_iter().map(|(p, a, b)| (a, b, page(p))).collect();
        let lines = index_lines(&entries, letters);
        let current = self.current_index();
        let make = |e: &mut Editor| -> R<Vec<Child>> {
            let mut out: Vec<Elem> = vec![];
            if !title.trim().is_empty() {
                let mut t = e.xml("<w:p><w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr></w:p>");
                let mut r = e.xml("<w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr></w:r>");
                r.children.extend(e.content(title.trim()));
                t.children.push(Child::E(r));
                out.push(t);
            }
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
                        let nums: Vec<String> = pages.iter().map(|n| n.to_string()).collect();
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
            let instr = if letters { "INDEX \\h \"A\" \\e \", \"" } else { "INDEX \\e \", \"" };
            let begin = e.field_begin(instr);
            let k = after_ppr(&out[0]);
            out[0].children.splice(k..k, begin);
            let end = e.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
            if let Some(last) = out.last_mut() {
                last.children.push(Child::E(end));
            }
            Ok(out.into_iter().map(Child::E).collect())
        };
        if let Some((body, a, b)) = current {
            // A section break kept in the last paragraph of the old index stays.
            let sect = self.tree.root.child("body").and_then(|x| match x.children.get(b) {
                Some(Child::E(p)) => p.child("pPr").and_then(|r| r.child("sectPr")).cloned(),
                _ => None,
            });
            return self.step(sel, false, |e| {
                let mut v = make(e)?;
                if let (Some(s), Some(Child::E(last))) = (sect, v.last_mut()) {
                    let s = e.tree.copy(&s);
                    if last.child("pPr").is_none() {
                        let ppr = e.e("pPr", &[]);
                        last.children.insert(0, Child::E(ppr));
                    }
                    if let Some(ppr) = last.child_mut("pPr") {
                        insert(ppr, s, PPR_ORDER);
                    }
                }
                e.subst(body, a, b + 1 - a, v);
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
            let v = make(e)?;
            e.subst(body, i, 0, v);
            Ok(sel)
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
