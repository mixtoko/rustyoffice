//! Cell hyperlinks: to a web page, to an email address or to another place in the workbook.
use crate::edit::{err, Editor, R};
use crate::areas::{intersect, subtract};
use crate::dump::{around, insert, ORDER};
use crate::edit::Clipboard;
use crate::{Link, Range, Restyle, Sheet, Workbook};
use ooxml::tree::{Elem, Child};
use ooxml::parts::{edit, rels_path};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What is stored for a typed target: web or email outside, `#Sheet!A1` inside.
pub fn is_valid_target(d: &str) -> Result<String, String> {
    let d = d.trim();
    if d.is_empty() {
        return Err("Escribe a dónde lleva el enlace".into());
    }
    if let Some(x) = d.strip_prefix('#') {
        return if x.trim().is_empty() { Err("Escribe la celda o el nombre al que lleva".into()) } else { Ok(d.to_string()) };
    }
    let l = d.to_ascii_lowercase();
    let d = if l.starts_with("www.") { format!("https://{d}") } else if !l.contains(':') && d.contains('@') && !d.contains(' ') { format!("mailto:{d}") } else { d.to_string() };
    if ooxml::is_safe_link(&d) && d.len() < 2000 {
        Ok(d)
    } else {
        Err("Solo se admiten enlaces web (http, https), de correo (mailto) o a un sitio del libro (#Hoja!A1)".into())
    }
}

impl Editor {
    /// Takes the links out of `cells` and puts others, each with the text it shows if it says one.
    /// The links that cover more than those cells keep the rest.
    pub(crate) fn put_links(&mut self, l: &mut Workbook, i: usize, cells: &[Range], new: Vec<(Link, String)>) -> R<()> {
        let left = |r: Range| {
            if !cells.iter().any(|g| intersect(*g, r).is_some()) {
                return None;
            }
            Some(cells.iter().fold(vec![r], |v, g| v.into_iter().flat_map(|r| subtract(r, *g)).collect::<Vec<_>>()))
        };
        if new.is_empty() && !l.sheets[i].links.iter().any(|x| left(x.range).is_some()) {
            return Ok(());
        }
        let part = self.parts[i].clone();
        self.package.refresh();
        // The relationships of the external targets: the same one for all that go to the same place.
        let mut ids: HashMap<&str, String> = HashMap::new();
        if new.iter().any(|x| !x.0.target.starts_with('#')) {
            let r = rels_path(&part);
            if !self.package.exists(&r) {
                self.package.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
            }
            edit(&mut self.package, &r, |a| {
                let mut used: BTreeSet<String> = ooxml::parts::used_ids(&a.root).into_iter().collect();
                let pre = a.root.prefix().to_string();
                let mut n = 0;
                for (x, _) in new.iter().filter(|x| !x.0.target.starts_with('#')) {
                    if ids.contains_key(&x.target[..]) {
                        continue;
                    }
                    let id = loop {
                        n += 1;
                        let id = format!("rId{n}");
                        if used.insert(id.clone()) {
                            break id;
                        }
                    };
                    let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                    e.set_attr("Id", &id);
                    e.set_attr("Type", KIND);
                    e.set_attr("Target", &x.target);
                    e.set_attr("TargetMode", "External");
                    a.root.children.push(Child::E(e));
                    ids.insert(&x.target, id);
                }
                Ok(())
            })
            .map_err(err)?;
        }
        let x = crate::chunks::text(&self.package.part(&part).map_err(err)?).map_err(err)?;
        let mut removed: BTreeSet<String> = BTreeSet::new();
        let (n, ()) = around(
            &x,
            |a, pre| {
                let old: Vec<Elem> = a.root.child("hyperlinks").map(|b| b.elems().filter(|e| e.is("hyperlink")).cloned().collect()).unwrap_or_default();
                let block = a.root.child("hyperlinks").map(|b| b.childless());
                a.root.remove("hyperlinks");
                let mut remaining = vec![];
                for e in old {
                    let Some(rest) = e.attr("ref").and_then(|r| Range::read(&r)).and_then(left) else {
                        remaining.push(e);
                        continue;
                    };
                    if rest.is_empty() {
                        removed.extend(e.attr("r:id").or_else(|| e.attr("id")));
                    }
                    for g in rest {
                        let mut x = a.copy(&e);
                        x.set_attr("ref", &g.a1());
                        remaining.push(x);
                    }
                }
                for (x, text) in &new {
                    let mut e = a.new(&format!("{pre}hyperlink"));
                    e.set_attr("ref", &x.range.a1());
                    match (ids.get(&x.target[..]), x.target.strip_prefix('#')) {
                        (Some(id), _) => e.set_attr("r:id", id),
                        (None, Some(position)) => e.set_attr("location", position),
                        _ => {}
                    }
                    if !text.is_empty() {
                        e.set_attr("display", text);
                    }
                    remaining.push(e);
                }
                for id in remaining.iter().filter_map(|e| e.attr("r:id").or_else(|| e.attr("id"))) {
                    removed.remove(&id);
                }
                if remaining.is_empty() {
                    return Ok(());
                }
                let mut b = match block {
                    Some(b) => a.copy(&b),
                    None => a.new(&format!("{pre}hyperlinks")),
                };
                // The r: prefix has to be declared in the sheet.
                if !a.root.attr("xmlns:r").is_some_and(|v| v == REL) && !ids.is_empty() {
                    b.set_attr("xmlns:r", REL);
                }
                b.children.extend(remaining.into_iter().map(Child::E));
                insert(&mut a.root, b, ORDER);
                Ok(())
            },
            |f, _, o| {
                o.push_str(f);
                Ok(())
            },
        )
        .map_err(err)?;
        // The relationships nobody uses any more.
        self.package.set(&part, n.into_bytes());
        let r = rels_path(&part);
        if !removed.is_empty() && self.package.exists(&r) {
            edit(&mut self.package, &r, |a| {
                a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").as_deref() == Some(KIND) && e.attr("Id").is_some_and(|id| removed.contains(&id))));
                Ok(())
            })
            .map_err(err)?;
        }
        let h = Arc::make_mut(&mut l.sheets[i]);
        let old = std::mem::take(&mut h.links);
        h.links = old
            .into_iter()
            .flat_map(|x| match left(x.range) {
                Some(v) => v.into_iter().map(|range| Link { range, target: x.target.clone() }).collect(),
                None => vec![x],
            })
            .chain(new.into_iter().map(|x| x.0))
            .collect();
        Ok(())
    }
    /// Sets (`Some`) or removes (`None`) the link of a cell; with text, writes it into the cell.
    pub fn link(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), target: Option<String>, text: Option<String>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda enlaces: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        crate::protection::allowed(h, crate::protection::Permission::InsertHyperlinks)?;
        if !l.is_open(h, f, c) {
            return Err("La hoja está protegida: estas celdas no se pueden cambiar".into());
        }
        let target = target.map(|d| is_valid_target(&d)).transpose()?;
        let existing = h.link(f, c).is_some();
        let cell = Range::single(f, c);
        self.whole(l, (i, cell), |s, l| {
            let new = target.iter().map(|t| (Link { range: cell, target: t.clone() }, text.clone().unwrap_or_default())).collect();
            s.put_links(l, i, &[cell], new)?;
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                s.unrecorded(|s| s.write(l, i, vec![(f, c, t)]))?;
            }
            // With the look of a link, as Excel and Calc leave it.
            if target.is_some() && !existing && !l.sheets[i].forbids(crate::protection::Permission::FormatCells) {
                s.unrecorded(|s| s.style(l, i, cell, &|_, _| vec![Restyle::Color(Some(0x0563C1)), Restyle::Underline(true)]))?;
            }
            Ok(())
        })
    }
}

/// Links pasted at once: those that a sheet can have in Excel.
const MOST: usize = 65_530;

/// The links of `r`, counted from its corner.
pub(crate) fn copied(h: &Sheet, r: Range) -> Vec<Link> {
    let own = |x: &Link| {
        let p = intersect(x.range, r)?;
        Some(Link { range: Range { f0: p.f0 - r.f0, f1: p.f1 - r.f0, c0: p.c0 - r.c0, c1: p.c1 - r.c0 }, target: x.target.clone() })
    };
    h.links.iter().filter_map(own).collect()
}
/// The same link seen from another sheet: a cell without its sheet is of the one it was in.
fn from_away(t: &str, sheet: &str) -> String {
    match t.strip_prefix('#') {
        Some(x) if !x.contains('!') && Range::read(x).is_some() => format!("#{}!{x}", crate::functions::quote_sheet(sheet)),
        _ => t.to_string(),
    }
}

impl Editor {
    /// Whether pasting there would bring links or take away those there are.
    pub(crate) fn links_change(&self, l: &Workbook, i: usize, dest: Range, new: bool) -> bool {
        let h = &l.sheets[i];
        !self.is_csv() && crate::protection::allowed(h, crate::protection::Permission::InsertHyperlinks).is_ok() && (new || h.links.iter().any(|x| intersect(x.range, dest).is_some()))
    }
    /// Puts in `dest`, instead of its links, those of what was copied, in each repetition of
    /// `rows` by `cols` cells. With `keep`, those there are stay where nothing arrives.
    pub(crate) fn bring_links(&mut self, l: &mut Workbook, i: usize, dest: Range, what: &Clipboard, transpose: bool, keep: bool) -> R<()> {
        if !self.links_change(l, i, dest, !what.links.is_empty()) {
            return Ok(());
        }
        let (rows, cols) = Self::one_target(l, dest, what, transpose)?;
        let name = l.sheets.get(what.sheet).filter(|_| what.sheet != i).map(|h| h.name.clone());
        let times = ((dest.f1 - dest.f0) / rows + 1) as usize * ((dest.c1 - dest.c0) / cols + 1) as usize;
        if times.saturating_mul(what.links.len()) > MOST {
            return Err("Son demasiados enlaces de una vez: pega solo las fórmulas o los valores".into());
        }
        let mut v = vec![];
        for x in &what.links {
            let g = if transpose { Range { f0: x.range.c0, f1: x.range.c1, c0: x.range.f0, c1: x.range.f1 } } else { x.range };
            let target = name.as_ref().map_or_else(|| x.target.clone(), |n| from_away(&x.target, n));
            for f in (dest.f0..=dest.f1).step_by(rows as usize) {
                for c in (dest.c0..=dest.c1).step_by(cols as usize) {
                    let r = Range { f0: g.f0 + f, f1: g.f1.saturating_add(f), c0: g.c0 + c, c1: g.c1.saturating_add(c) };
                    v.extend(intersect(r, dest).map(|range| (Link { range, target: target.clone() }, String::new())));
                }
            }
        }
        let cells: Vec<Range> = if keep { v.iter().map(|x| x.0.range).collect() } else { vec![dest] };
        self.put_links(l, i, &cells, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }

    #[test]
    fn targets() {
        assert_eq!(is_valid_target("www.ejemplo.es").unwrap(), "https://www.ejemplo.es");
        assert_eq!(is_valid_target("ana@ejemplo.es").unwrap(), "mailto:ana@ejemplo.es");
        assert_eq!(is_valid_target("#Hoja2!A1").unwrap(), "#Hoja2!A1");
        assert!(is_valid_target("file:///etc/passwd").is_err());
        assert!(is_valid_target("javascript:alert(1)").is_err());
        assert!(is_valid_target("").is_err());
    }

    #[test]
    fn set_change_and_remove() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.link(&mut l, 0, (0, 0), Some("https://ejemplo.es/a?b=1&c=2".into()), Some("Web".into())).unwrap();
        e.link(&mut l, 0, (1, 0), Some("#Hoja1!C5".into()), None).unwrap();
        assert_eq!(l.sheets[0].link(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].link(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        assert_eq!(r.sheets[0].link(1, 0), Some("#Hoja1!C5"));
        assert_eq!(r.visible(&r.sheets[0], 0, 0), "Web");
        // Changing leaves a single relationship; removing deletes it.
        e.link(&mut l, 0, (0, 0), Some("mailto:ana@ejemplo.es".into()), None).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].link(0, 0), Some("mailto:ana@ejemplo.es"));
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let rels = String::from_utf8(q.part("xl/worksheets/_rels/sheet1.xml.rels").unwrap().to_vec()).unwrap();
        assert_eq!(rels.matches("hyperlink").count(), 1);
        e.link(&mut l, 0, (0, 0), None, None).unwrap();
        e.link(&mut l, 0, (1, 0), None, None).unwrap();
        let r = reread(&mut e, &l);
        assert!(r.sheets[0].links.is_empty());
        // Undo in one step, together with the text.
        for _ in 0..5 {
            e.undo(&mut l, false).unwrap();
        }
        assert_eq!(l.visible(&l.sheets[0], 0, 0), "");
        assert!(l.sheets[0].links.is_empty());
    }
}
