//! Cell hyperlinks: to a web page, to an email address or to another place in the workbook.
use crate::edit::{err, Editor, R};
use crate::validation::subtract;
use crate::dump::{around, insert, ORDER};
use crate::{Link, Restyle, Workbook, Range};
use ooxml::tree::{Elem, Child};
use ooxml::parts::{edit, rels_path};
use std::collections::BTreeSet;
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
    /// Sets (`Some`) or removes (`None`) the link of a cell; with text, writes it into the cell.
    pub fn link(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), target: Option<String>, text: Option<String>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda enlaces: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.protected {
            return Err("La hoja está protegida".into());
        }
        let target = target.map(|d| is_valid_target(&d)).transpose()?;
        let existing = h.link(f, c).is_some();
        let cell = Range::single(f, c);
        self.whole(l, (i, cell), |s, l| {
            s.dump(l)?;
            let part = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&part).map_err(err)?).map_err(err)?;
            let mut removed: BTreeSet<String> = BTreeSet::new();
            let mut new_id = None;
            // A new relationship for the external target.
            if let Some(d) = target.as_ref().filter(|d| !d.starts_with('#')) {
                let r = rels_path(&part);
                if !s.package.exists(&r) {
                    s.package.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
                }
                new_id = Some(
                    edit(&mut s.package, &r, |a| {
                        let used: BTreeSet<String> = a.root.elems().filter_map(|e| e.attr("Id")).collect();
                        let id = (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default();
                        let pre = a.root.prefix().to_string();
                        let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                        e.set_attr("Id", &id);
                        e.set_attr("Type", KIND);
                        e.set_attr("Target", d);
                        e.set_attr("TargetMode", "External");
                        a.root.children.push(Child::E(e));
                        Ok(id)
                    })
                    .map_err(err)?,
                );
            }
            let (n, ()) = around(
                &x,
                |a, pre| {
                    let mut old: Vec<Elem> = a.root.child("hyperlinks").map(|b| b.elems().filter(|e| e.is("hyperlink")).cloned().collect()).unwrap_or_default();
                    let block = a.root.child("hyperlinks").map(|b| b.childless());
                    a.root.remove("hyperlinks");
                    // The ones that cover the cell keep the rest of their range.
                    let mut remaining = vec![];
                    for e in old.drain(..) {
                        let Some(r) = e.attr("ref").and_then(|r| Range::read(&r)) else {
                            remaining.push(e);
                            continue;
                        };
                        if !r.contains(f, c) {
                            remaining.push(e);
                            continue;
                        }
                        let rest = subtract(r, cell);
                        if rest.is_empty() {
                            if let Some(id) = e.attr("r:id").or_else(|| e.attr("id")) {
                                removed.insert(id);
                            }
                        }
                        for g in rest {
                            let mut x = a.copy(&e);
                            x.set_attr("ref", &g.a1());
                            remaining.push(x);
                        }
                    }
                    if let Some(d) = &target {
                        let mut e = a.new(&format!("{pre}hyperlink"));
                        e.set_attr("ref", &cell.a1());
                        match (&new_id, d.strip_prefix('#')) {
                            (Some(id), _) => e.set_attr("r:id", id),
                            (None, Some(position)) => e.set_attr("location", position),
                            _ => {}
                        }
                        if let Some(t) = text.as_ref().filter(|t| !t.is_empty()) {
                            e.set_attr("display", t);
                        }
                        remaining.push(e);
                    }
                    if remaining.is_empty() {
                        return Ok(());
                    }
                    let mut b = match block {
                        Some(b) => a.copy(&b),
                        None => a.new(&format!("{pre}hyperlinks")),
                    };
                    // The r: prefix has to be declared in the sheet.
                    if !a.root.attr("xmlns:r").is_some_and(|v| v == REL) && new_id.is_some() {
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
            s.package.set(&part, n.into_bytes());
            // The relationships nobody uses any more.
            if !removed.is_empty() {
                let used: BTreeSet<String> = {
                    let t = String::from_utf8_lossy(&s.package.part(&part).map_err(err)?).into_owned();
                    removed.iter().filter(|id| t.contains(&format!("\"{id}\""))).cloned().collect()
                };
                let r = rels_path(&part);
                if s.package.exists(&r) {
                    edit(&mut s.package, &r, |a| {
                        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").as_deref() == Some(KIND) && e.attr("Id").is_some_and(|id| removed.contains(&id) && !used.contains(&id))));
                        Ok(())
                    })
                    .map_err(err)?;
                }
            }
            let h = Arc::make_mut(&mut l.sheets[i]);
            let mut v = vec![];
            for e in h.links.drain(..) {
                if e.range.contains(f, c) {
                    v.extend(subtract(e.range, cell).into_iter().map(|r| Link { range: r, target: e.target.clone() }));
                } else {
                    v.push(e);
                }
            }
            if let Some(d) = &target {
                v.push(Link { range: cell, target: d.clone() });
            }
            h.links = v;
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                s.unrecorded(|s| s.write(l, i, vec![(f, c, t)]))?;
            }
            // With the look of a link, as Excel and Calc leave it.
            if target.is_some() && !existing {
                s.unrecorded(|s| s.style(l, i, cell, &|_, _| vec![Restyle::Color(Some(0x0563C1)), Restyle::Underline(true)]))?;
            }
            Ok(())
        })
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
