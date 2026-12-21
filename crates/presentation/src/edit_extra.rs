//! More editing on the slide trees: rotation, groups, layouts, table rows and columns, and
//! finding text. Kept apart from `edit` so each change stays small and on its own.
use super::*;
use crate::text_edit;

/// Text found in the slides: where it is and the bytes it covers in its paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub slide: usize,
    /// Top-level shape (a table's frame for text in a cell).
    pub shape: u32,
    pub body: u32,
    pub from: BodyPos,
    pub until: BodyPos,
}

/// At most this many results, so a huge presentation stays responsive.
const MAX_MATCHES: usize = 10_000;

pub(super) fn num(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(0., |v| (v / EMU as f64) as f32)
}
fn xfrm_mut(s: &mut Elem) -> Option<&mut Elem> {
    match s.local() {
        "graphicFrame" => s.child_mut("xfrm"),
        "grpSp" => s.child_mut("grpSpPr")?.child_mut("xfrm"),
        _ => s.child_mut("spPr")?.child_mut("xfrm"),
    }
}
fn set_rot(xf: &mut Elem, degrees: f32) {
    let g = degrees.rem_euclid(360.);
    let r = (g as f64 * 60_000.).round() as i64 % 21_600_000;
    if r == 0 {
        xf.remove_attr("rot");
    } else {
        xf.set_attr("rot", &r.to_string());
    }
}
/// Byte ranges of `needle` in `haystack`.
#[cfg(test)]
fn matches(haystack: &str, needle: &str, shift: bool) -> Vec<(usize, usize)> {
    search::Pattern::new(needle, search::Options { caps: shift, ..Default::default() }).map(|p| p.find_matches(haystack)).unwrap_or_default()
}
/// Placeholders that play the same part in different layouts.
fn family(t: &str) -> &str {
    match t {
        "title" | "ctrTitle" => "title",
        "body" | "obj" | "subTitle" => "body",
        t => t,
    }
}
/// The tables of these edits: merged cells would need much more care.
fn unmerged(tbl: &Elem) -> R<()> {
    let mut merged_at = false;
    tbl.walk(&mut |e| {
        if e.is("tc") && ["gridSpan", "rowSpan", "hMerge", "vMerge"].iter().any(|k| e.attr(k).is_some_and(|v| v != "1" && v != "0" && v != "false")) {
            merged_at = true;
        }
    });
    if merged_at {
        return Err("esta tabla tiene celdas combinadas y aún no se pueden añadir ni quitar filas o columnas".into());
    }
    Ok(())
}
/// A copy of a cell with its text emptied, keeping the paragraph and letter formats.
fn empty_cell(a: &mut Tree, tc: &Elem) -> Elem {
    let mut c = a.copy(tc);
    if let Some(tx) = c.child_mut("txBody") {
        let mut first = true;
        tx.children.retain_mut(|h| match h {
            Child::E(p) if p.is("p") => {
                let remaining = std::mem::replace(&mut first, false);
                if remaining {
                    p.children.retain(|x| matches!(x, Child::E(e) if e.is("pPr") || e.is("endParaRPr")));
                }
                remaining
            }
            _ => true,
        });
    }
    c
}
pub(super) fn table_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.child_mut("graphic")?.child_mut("graphicData")?.child_mut("tbl")
}

impl Editor {
    /// Turns shapes to an angle in degrees, clockwise. `shapes`: id, box (for shapes that
    /// inherit their place) and angle.
    pub fn rotate_shapes(&mut self, i: usize, shapes: &[(u32, [f32; 4], f32)]) -> R<()> {
        if shapes.iter().any(|f| !f.2.is_finite()) {
            return Err("ese giro no vale".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for (id, bbox, g) in shapes {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                if !matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp") {
                    return Err("esta forma no se puede girar".into());
                }
                if xfrm_of(&f).is_none() {
                    set_xfrm(&mut x.0, &mut f, *bbox, &pa);
                }
                if let Some(xf) = xfrm_mut(&mut f) {
                    set_rot(xf, *g);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            // Connectors glued to what turned follow its sites.
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
    /// Another layout for a slide: what has content stays; empty placeholders the new layout
    /// does not have go, and those it has that are missing are added empty.
    pub fn change_layout(&mut self, i: usize, k: usize) -> R<()> {
        let d = self.layouts.get(k).cloned().ok_or("no existe ese diseño")?;
        let part = self.state.slides.get(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let dir = dir_of(&part);
            let mut done = false;
            for r in x.1.root.elems_mut() {
                if r.attr("Type").is_some_and(|t| t.ends_with("/slideLayout")) {
                    r.set_attr("Target", &relative(dir, &d.part));
                    done = true;
                }
            }
            if !done {
                add_rel(&mut x.1, dir, "slideLayout", &d.part, false);
            }
            let pa = prefix(&mut x.0.root, A, "a");
            let pp = x.0.root.prefix().to_string();
            let t = tree_of(&x.0.root).ok_or("diapositiva sin formas")?;
            // id, type, index and whether it holds anything.
            let has: Vec<(u32, String, Option<String>, bool)> = t
                .elems()
                .filter_map(|f| {
                    let (tp, idx) = placeholder_of(f)?;
                    let mut s = String::new();
                    text_of(f, &mut s);
                    let full = !s.trim().is_empty() || !f.is("sp");
                    Some((f.id, tp, idx, full))
                })
                .filter(|m| !matches!(m.1.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))
                .collect();
            let mut used = vec![];
            let mut changes = vec![];
            let mut new_ones = vec![];
            for (tp, idx) in &d.bookmarks {
                let para = has.iter().find(|m| !used.contains(&m.0) && m.2.is_some() && m.2 == *idx && family(&m.1) == family(tp)).or_else(|| has.iter().find(|m| !used.contains(&m.0) && family(&m.1) == family(tp)));
                match para {
                    Some(m) => {
                        used.push(m.0);
                        changes.push((m.0, tp.clone(), idx.clone()));
                    }
                    None => new_ones.push((tp.clone(), idx.clone())),
                }
            }
            let outside: Vec<u32> = has.iter().filter(|m| !used.contains(&m.0) && !m.3).map(|m| m.0).collect();
            for (id, tp, idx) in changes {
                let f = Self::shape_mut(&mut x.0, id)?;
                f.walk_mut(&mut |el| {
                    if el.is("ph") {
                        if tp == "obj" {
                            el.remove_attr("type");
                        } else {
                            el.set_attr("type", &tp);
                        }
                        match &idx {
                            Some(v) => el.set_attr("idx", v),
                            None => el.remove_attr("idx"),
                        }
                    }
                });
            }
            let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
            t.children.retain(|h| !matches!(h, Child::E(f) if outside.contains(&f.id)));
            let mut n = next_cnv(&x.0.root);
            for (tp, idx) in new_ones {
                let name = match tp.as_str() {
                    "title" | "ctrTitle" => "Título",
                    "subTitle" => "Subtítulo",
                    "pic" => "Imagen",
                    _ => "Contenido",
                };
                let idx = idx.map_or(String::new(), |i| format!(" idx=\"{i}\""));
                let kind = if tp == "obj" { String::new() } else { format!(" type=\"{tp}\"") };
                let body = if matches!(tp.as_str(), "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt") { String::new() } else { format!("<{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p><{pa}:endParaRPr lang=\"es-ES\"/></{pa}:p></{pp}:txBody>") };
                let s = format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph{kind}{idx}/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/>{body}</{pp}:sp>");
                n += 1;
                let f = x.0.from_text(&s);
                let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
                // Behind what the slide already has, as the layout would draw it.
                let k = t.children.iter().position(|h| matches!(h, Child::E(f) if !f.is("nvGrpSpPr") && !f.is("grpSpPr"))).unwrap_or(t.children.len());
                t.children.insert(k, Child::E(f));
            }
            Ok(())
        })
    }
    /// A layout drawn as an empty slide that uses it, for the master view.
    pub fn layout_page(&mut self, k: usize, f: &mut Fonts) -> R<(Page, Vec<ShapeView>)> {
        self.synchronize();
        let d = self.layouts.get(k).cloned().ok_or("no existe ese diseño")?;
        let n = Tree::read(template::slide(&d.bookmarks).as_bytes()).map_err(err)?.root.to_node();
        let mut rels = Relationships::new();
        rels.insert("rId1".into(), Relationship { kind: "slideLayout".into(), target: d.part.clone(), external: false });
        let (mut p, v, _) = self.reader.draw(&mut self.q, f, &n, rels, 0, true, None);
        // The hint texts of the placeholders, as Impress shows them in the master.
        p.commands.extend(v.iter().flat_map(|x| x.track.iter().cloned()));
        Ok((p, v))
    }
    /// Adds a row (or column) next to `n`, after it if `behind`, as a copy with no text; or
    /// removes it.
    pub fn table(&mut self, i: usize, id: u32, rows: bool, n: usize, action: Table) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            let tbl = table_mut(&mut f).ok_or("no es una tabla")?;
            unmerged(tbl)?;
            let trs: Vec<usize> = tbl.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("tr"))).map(|x| x.0).collect();
            let ncol = tbl.child("tblGrid").map_or(0, |g| g.elems().filter(|c| c.is("gridCol")).count());
            let mut height = 0.;
            let mut width = 0.;
            if rows {
                let &k = trs.get(n).ok_or("no existe esa fila")?;
                let Child::E(row) = &tbl.children[k] else { return Err("no existe esa fila".into()) };
                height = num(Some(row), "h");
                match action {
                    Table::Remove => {
                        if trs.len() <= 1 {
                            return Err("una tabla necesita al menos una fila".into());
                        }
                        tbl.children.remove(k);
                        height = -height;
                    }
                    Table::Before | Table::Behind => {
                        let mut fresh = x.0.copy(row);
                        let cells: Vec<Elem> = fresh.elems().filter(|c| c.is("tc")).cloned().collect();
                        let empty: Vec<Elem> = cells.iter().map(|c| empty_cell(&mut x.0, c)).collect();
                        fresh.children.retain(|h| !matches!(h, Child::E(c) if c.is("tc")));
                        let k2 = fresh.children.iter().position(|h| matches!(h, Child::E(c) if c.is("extLst"))).unwrap_or(fresh.children.len());
                        fresh.children.splice(k2..k2, empty.into_iter().map(Child::E));
                        let tbl = table_mut(&mut f).ok_or("no es una tabla")?;
                        tbl.children.insert(if action == Table::Behind { k + 1 } else { k }, Child::E(fresh));
                    }
                }
            } else {
                if n >= ncol {
                    return Err("no existe esa columna".into());
                }
                let grid = tbl.child_mut("tblGrid").ok_or("tabla sin columnas")?;
                let gk: Vec<usize> = grid.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("gridCol"))).map(|x| x.0).collect();
                let Child::E(col) = grid.children[gk[n]].clone() else { return Err("no existe esa columna".into()) };
                width = num(Some(&col), "w");
                match action {
                    Table::Remove => {
                        if ncol <= 1 {
                            return Err("una tabla necesita al menos una columna".into());
                        }
                        grid.children.remove(gk[n]);
                        width = -width;
                    }
                    _ => {
                        let c = x.0.copy(&col);
                        let grid = table_mut(&mut f).and_then(|t| t.child_mut("tblGrid")).ok_or("tabla sin columnas")?;
                        grid.children.insert(if action == Table::Behind { gk[n] + 1 } else { gk[n] }, Child::E(c));
                    }
                }
                for k in trs {
                    let tbl = table_mut(&mut f).ok_or("no es una tabla")?;
                    let Child::E(row) = &tbl.children[k] else { continue };
                    let ck: Vec<usize> = row.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if e.is("tc"))).map(|x| x.0).collect();
                    let Some(&j) = ck.get(n) else { continue };
                    let model = match (&row.children[j], action) {
                        (_, Table::Remove) => None,
                        (Child::E(c), _) => Some(c.clone()),
                        _ => None,
                    };
                    let fresh = model.map(|c| empty_cell(&mut x.0, &c));
                    let tbl = table_mut(&mut f).ok_or("no es una tabla")?;
                    let Child::E(row) = &mut tbl.children[k] else { continue };
                    match fresh {
                        None => {
                            row.children.remove(j);
                        }
                        Some(c) => row.children.insert(if action == Table::Behind { j + 1 } else { j }, Child::E(c)),
                    }
                }
            }
            // The frame grows or shrinks with the table.
            if let Some(xf) = f.child_mut("xfrm").and_then(|x| x.child_mut("ext")) {
                let (k, d) = if rows { ("cy", height) } else { ("cx", width) };
                let v = num(Some(xf), k) + d;
                xf.set_attr(k, &emu(v.max(1.)));
            }
            *Self::shape_mut(&mut x.0, id)? = f;
            Ok(())
        })
    }
    /// Text matching `what` in every slide, in order: shapes and table cells.
    pub fn find(&mut self, what: &str, shift: bool) -> Vec<Match> {
        match search::Pattern::new(what, search::Options { caps: shift, ..Default::default() }) {
            Ok(p) if !what.contains('\n') => self.find_pattern(&p),
            _ => vec![],
        }
    }
    /// The same with every option: whole words, regular expressions.
    pub fn find_pattern(&mut self, pattern: &search::Pattern) -> Vec<Match> {
        let mut v = vec![];
        if pattern.empty() {
            return v;
        }
        for d in 0..self.num() {
            let Ok(x) = self.xml(d) else { continue };
            let Some(t) = tree_of(&x.0.root) else { continue };
            for f in t.elems() {
                let mut bodies = vec![];
                if f.is("sp") {
                    bodies.extend(f.child("txBody"));
                } else if f.is("graphicFrame") {
                    f.walk(&mut |e| {
                        if e.is("tc") {
                            bodies.extend(e.child("txBody"));
                        }
                    });
                }
                for tx in bodies {
                    for (p, para) in tx.elems().filter(|e| e.is("p")).enumerate() {
                        for (a, b) in pattern.find_matches_up_to(&text_edit::logical(para), MAX_MATCHES) {
                            v.push(Match { slide: d, shape: f.id, body: tx.id, from: BodyPos { p, i: a }, until: BodyPos { p, i: b } });
                            if v.len() >= MAX_MATCHES {
                                return v;
                            }
                        }
                    }
                }
            }
        }
        v
    }
    /// Replaces found text, last first so that the earlier places stay valid. Returns how many.
    pub fn replace(&mut self, h: &[Match], by: &str) -> R<usize> {
        let v: Vec<(Match, String)> = h.iter().map(|x| (x.clone(), by.to_string())).collect();
        self.replace_each(v)
    }
    /// The same with what the pattern makes of `by` at each place (`$1`, `&`).
    pub fn replace_pattern(&mut self, h: &[Match], pattern: &search::Pattern, by: &str) -> R<usize> {
        let v: Vec<(Match, String)> = h
            .iter()
            .map(|x| {
                let t = self.logical(x.slide, x.body, x.from.p);
                (x.clone(), pattern.substitute(&t, (x.from.i, x.until.i), by))
            })
            .collect();
        self.replace_each(v)
    }
    fn replace_each(&mut self, mut v: Vec<(Match, String)>) -> R<usize> {
        // From the last to the first, so earlier places stay where they were.
        v.sort_by_key(|(a, _)| std::cmp::Reverse((a.slide, a.body, a.from.p, a.from.i)));
        self.group(|e| {
            for (x, by) in &v {
                e.write(x.slide, x.shape, x.body, x.from, x.until, by, &[])?;
                e.close_group();
            }
            Ok(v.len())
        })
    }
}

/// What to do with a table row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Before,
    Behind,
    Remove,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(e: &mut Editor, i: usize, id: u32) -> [f32; 4] {
        let mut f = Fonts::default();
        e.draw(i, &mut f).unwrap().1.into_iter().find(|x| x.id == id).unwrap().bbox
    }

    #[test]
    fn matches_ignoring_case() {
        assert_eq!(matches("Año AÑO año", "año", false), vec![(0, 4), (5, 9), (10, 14)]);
        assert_eq!(matches("Año AÑO año", "año", true), vec![(10, 14)]);
        assert!(matches("abc", "", false).is_empty());
    }

    #[test]
    fn rotate_group_and_ungroup() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 100., 100., 50.]).unwrap();
        let b = e.insert_shape(0, 2, [300., 200., 80., 80.]).unwrap();
        e.rotate_shapes(0, &[(a, [100., 100., 100., 50.], 30.)]).unwrap();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!((v.iter().find(|x| x.id == a).unwrap().rotation - 30.).abs() < 0.01);
        let g = e.group_shapes(0, &[(a, [100., 100., 100., 50.]), (b, [300., 200., 80., 80.])]).unwrap();
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!(v.iter().all(|x| x.id != a && x.id != b));
        let c = v.iter().find(|x| x.id == g).unwrap().bbox;
        // The group encloses the turned shape as drawn (its corners stick out of its box).
        let (x0, y0) = (150. - 55.80, 125. - 46.65);
        assert!((c[0] - x0).abs() < 0.1 && (c[1] - y0).abs() < 0.1 && (c[2] - (380. - x0)).abs() < 0.1 && (c[3] - (280. - y0)).abs() < 0.1, "{c:?}");
        // Moving the group moves what it holds; ungrouping keeps them where they are.
        e.set_boxes(0, &[(g, [c[0] + 10., c[1], c[2], c[3]])]).unwrap();
        let loose = e.ungroup(0, g).unwrap();
        assert_eq!(loose.len(), 2);
        let cb = bbox(&mut e, 0, loose[1]);
        assert!((cb[0] - 310.).abs() < 0.1 && (cb[1] - 200.).abs() < 0.1, "{cb:?}");
        assert!(e.group_shapes(0, &[(loose[0], [0.; 4])]).is_err());
        // Placeholders stay out of groups.
        let (_, v) = e.draw(0, &mut f).unwrap();
        let title = v.iter().find(|x| x.placeholder.is_some()).unwrap().id;
        assert!(e.group_shapes(0, &[(title, [0.; 4]), (loose[0], [0.; 4])]).is_err());
        let b = e.bytes().unwrap();
        assert!(Editor::new(b).is_ok());
    }

    #[test]
    fn other_layout_keeps_text() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let title = v.iter().find(|x| x.placeholder.as_deref() == Some("ctrTitle")).unwrap().text.clone().unwrap();
        e.write(0, v[0].id, title.body, BodyPos::default(), BodyPos::default(), "Hola", &[]).unwrap();
        let k = e.layouts().iter().position(|n| n.contains("contenido") || n.contains("Content")).unwrap_or(1);
        assert_ne!(e.layout_of(0), Some(k));
        e.change_layout(0, k).unwrap();
        assert_eq!(e.layout_of(0), Some(k));
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!(v.iter().any(|x| x.placeholder.as_deref() == Some("title") && x.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.log == "Hola"))), "{:?}", v.iter().map(|x| &x.placeholder).collect::<Vec<_>>());
        assert!(!v.iter().any(|x| x.placeholder.as_deref() == Some("subTitle")), "the empty subtitle goes");
        assert!(e.layout_page(k, &mut f).is_ok_and(|(p, v)| !p.commands.is_empty() && !v.is_empty()));
        assert!(Editor::new(e.bytes().unwrap()).is_ok());
    }

    #[test]
    fn table_rows_and_columns() {
        let mut e = Editor::blank();
        let t = e.insert_table(0, 2, 3).unwrap();
        let c0 = bbox(&mut e, 0, t);
        e.table(0, t, true, 0, Table::Behind).unwrap();
        e.table(0, t, false, 2, Table::Behind).unwrap();
        e.table(0, t, false, 0, Table::Remove).unwrap();
        let c1 = bbox(&mut e, 0, t);
        assert!(c1[3] > c0[3] && (c1[2] - c0[2]).abs() < 0.5, "{c0:?} {c1:?}");
        let x = String::from_utf8(e.bytes().unwrap()).unwrap_or_default();
        let _ = x;
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert_eq!(s.matches("<a:tr ").count(), 3);
        assert_eq!(s.matches("<a:gridCol ").count(), 3);
        assert_eq!(s.matches("<a:tc>").count(), 9);
        assert!(e.table(0, t, true, 9, Table::Remove).is_err());
    }

    #[test]
    fn find_and_replace_in_all() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let body = v[0].text.as_ref().unwrap().body;
        e.write(0, v[0].id, body, BodyPos::default(), BodyPos::default(), "Gato y gato", &[]).unwrap();
        let t = e.insert_table(0, 1, 2).unwrap();
        let (_, v) = e.draw(0, &mut f).unwrap();
        let cell = v.iter().find(|x| x.id == t).unwrap().cells[1].text.body;
        e.write(0, t, cell, BodyPos::default(), BodyPos::default(), "otro GATO", &[]).unwrap();
        let h = e.find("gato", false);
        assert_eq!(h.len(), 3, "{h:?}");
        assert_eq!(h[2].shape, t);
        assert_eq!(e.find("gato", true).len(), 1);
        assert_eq!(e.replace(&h, "perro").unwrap(), 3);
        assert!(e.find("gato", false).is_empty());
        assert_eq!(e.find("perro", false).len(), 3);
        // One undo brings everything back.
        e.undo(false);
        assert_eq!(e.find("gato", false).len(), 3);
        // A regular expression with a group in the replacement, and whole words.
        let p = search::Pattern::new("(g)ato", search::Options { regex: true, word: true, ..Default::default() }).unwrap();
        let h = e.find_pattern(&p);
        assert_eq!(h.len(), 3);
        assert_eq!(e.replace_pattern(&h, &p, "$1ata").unwrap(), 3);
        assert_eq!(e.find("gata", false).len(), 3);
        // "GATO" keeps its capital G.
        assert_eq!(e.find("Gata", true).len(), 2);
    }
}
