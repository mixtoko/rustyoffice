//! Charts: new ones, and changing those there are. Each change goes to a new part and the drawing
//! points to it, so undoing it is undoing the paragraph.
use super::*;
use ooxml::chart::{carry, link, modern, parts, Chart};
use ooxml::chart::parts::{Data, Linked};
use std::collections::{HashMap, HashSet};

const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
/// Size of a new one, in points.
const SIZE: (f32, f32) = (432., 252.);

/// `c:chart` of a drawing, or that of a group with only one.
fn chart_elem(d: &Elem) -> Option<&Elem> {
    let x = data_elem(d)?;
    if let Some(c) = x.child("chart") {
        return Some(c);
    }
    let id = only_frame(x)?;
    x.find(id)?.child("graphic")?.child("graphicData")?.child("chart")
}
fn data_elem(d: &Elem) -> Option<&Elem> {
    d.elems().find(|x| x.is("inline") || x.is("anchor"))?.child("graphic")?.child("graphicData")
}
/// The frame of the only chart of a group.
fn only_frame(x: &Elem) -> Option<u32> {
    let mut found = vec![];
    x.child("wgp")?.walk(&mut |f| if f.is("graphicFrame") && f.child("graphic").and_then(|g| g.child("graphicData")).is_some_and(|g| g.child("chart").is_some()) { found.push(f.id) });
    if let [id] = found[..] { Some(id) } else { None }
}

/// Makes the chart of a drawing the one of that relationship.
fn point_to(a: &mut Tree, d: &mut Elem, g: &Chart, rel: &str) -> Option<()> {
    let x = d.elems_mut().find(|x| x.is("inline") || x.is("anchor"))?.child_mut("graphic")?.child_mut("graphicData")?;
    let x = match only_frame(x) {
        Some(id) => x.find_mut(id)?.child_mut("graphic")?.child_mut("graphicData")?,
        None => x,
    };
    x.child("chart")?;
    if (x.attr("uri").as_deref() == Some(modern::NAMESPACE)) != g.modern.is_some() {
        *x = a.from_text(&parts::data_of(g, rel));
    } else {
        x.child_mut("chart")?.set_attr("r:id", rel);
    }
    Some(())
}
/// The drawings with a chart of Office 2016 that have nothing for the programs that do not know them.
fn alone(root: &Elem) -> Vec<u32> {
    let (mut all, mut chosen) = (vec![], HashSet::new());
    root.walk(&mut |x| {
        if x.is("drawing") && chart_elem(x).is_some_and(|c| c.name.starts_with("cx:") || c.attr("xmlns:cx").is_some()) {
            all.push(x.id);
        }
    });
    if !all.is_empty() {
        root.walk(&mut |x| if x.is("AlternateContent") { x.walk(&mut |y| if y.is("drawing") { chosen.insert(y.id); }) });
    }
    all.retain(|i| !chosen.contains(i));
    all
}
/// A relationship to a chart, also of Office 2016.
fn is_ours(r: &ooxml::Relationship) -> bool {
    matches!(r.kind.as_str(), "chart" | "chartEx")
}

impl Editor {
    pub fn theme(&mut self) -> ooxml::theme::Theme {
        let rels = self.q.relationships(&self.part);
        self.q.theme(&rels)
    }
    /// Part of the document a drawing is in, and that of its chart.
    fn chart_parts(&mut self, id: u32) -> Option<(String, String)> {
        let r = self.root(id).find(id).filter(|e| e.is("drawing")).and_then(chart_elem)?.attr("id")?;
        let from = self.part_of_id(id).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let r = self.q.relationships(&from).remove(&r).filter(|r| !r.external)?;
        Some((from, r.target))
    }
    pub fn is_chart(&self, id: u32) -> bool {
        self.root(id).find(id).filter(|e| e.is("drawing")).and_then(chart_elem).is_some()
    }
    /// If the drawing is a chart and nothing else, and not a group with one.
    pub fn is_only_a_chart(&self, id: u32) -> bool {
        self.root(id).find(id).filter(|e| e.is("drawing")).and_then(data_elem).is_some_and(|x| x.child("chart").is_some())
    }
    /// The chart of a drawing, and the workbook with its data.
    pub fn chart(&mut self, id: u32) -> Option<(Chart, Option<Vec<u8>>)> {
        self.q.refresh();
        let part = self.chart_parts(id)?.1;
        let theme = self.theme();
        Some((parts::chart_of(&mut self.q, &part, &theme)?, parts::book_of(&mut self.q, &part)))
    }
    /// Writes a chart in new parts. Returns the id of the relationship.
    fn put_chart(&mut self, from: &str, old: Option<&str>, g: &Chart, book: impl Into<Data>) -> R<String> {
        self.q.refresh();
        let theme = self.theme();
        self.place_chart(from, old, |q, dir, free| parts::put(q, dir, old, g, book, &theme, free))
    }
    #[allow(clippy::type_complexity)]
    fn place_chart(&mut self, from: &str, old: Option<&str>, put: impl FnOnce(&mut Package, &str, &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<parts::Placed, ooxml::Error>) -> R<String> {
        self.q.refresh();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let mut free = |q: &Package, dir: &str, base: &str, ext: &str| (1..).map(|n| format!("{dir}/{base}{n}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default();
        let new = put(&mut self.q, &dir, &mut free).map_err(err)?;
        for (p, t) in &new.types[1..] {
            ooxml::parts::add_type(&mut self.q, p, t).map_err(err)?;
        }
        let b = self.q.part(&new.part).map_err(err)?;
        if ooxml::chart::names_theme(&b) {
            self.needs_theme();
        }
        self.charts.push(new.part.clone());
        self.charts.extend(old.map(String::from));
        ooxml::parts::add_part(&mut self.q, from, &new.part, b.to_vec(), new.kind, &new.types[0].1).map_err(err)
    }
    /// Puts a chart in the line, at the cursor.
    pub fn insert_chart(&mut self, sel: Selection, g: &Chart, book: Vec<u8>) -> R<Selection> {
        let from = self.part_of_id(sel.1.p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let rel = self.put_chart(&from, None, g, Some(book))?;
        self.chart_in_line(sel, &parts::data_of(g, &rel), SIZE, None)
    }
    /// The same with one that came from somewhere else, at the size (in points) it had there if
    /// it fits.
    pub fn paste_chart(&mut self, sel: Selection, xml: &[u8], book: &[u8], size: (f32, f32), description: Option<&str>) -> R<Selection> {
        self.q.refresh();
        let theme = self.theme();
        let (xml, g, book) = carry::received(&ooxml::chart::parts::arriving(&self.q, xml), book, &theme).ok_or("el gráfico copiado no se entiende")?;
        let from = self.part_of_id(sel.1.p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let rel = self.place_chart(&from, None, |q, dir, free| parts::put_xml(q, dir, None, xml, Some(book), free))?;
        self.chart_in_line(sel, &parts::data_of(&g, &rel), size, description)
    }
    /// One of a workbook that stays outside the file, with what it shows now.
    pub fn paste_linked_chart(&mut self, sel: Selection, xml: &[u8], target: &str, size: (f32, f32), description: Option<&str>) -> R<Selection> {
        self.q.refresh();
        let theme = self.theme();
        let (xml, g) = link::received(&parts::arriving(&self.q, xml), &theme).filter(|_| link::is_target(target)).ok_or("el gráfico copiado no se entiende")?;
        let from = self.part_of_id(sel.1.p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let rel = self.place_chart(&from, None, |q, dir, free| parts::put_xml(q, dir, None, xml, Data::Link(target.into()), free))?;
        self.chart_in_line(sel, &parts::data_of(&g, &rel), size, description)
    }
    /// The workbook that a chart is linked to, as the file says it.
    pub fn chart_link(&mut self, id: u32) -> Option<String> {
        self.q.refresh();
        let part = self.chart_parts(id)?.1;
        parts::link_of(&mut self.q, &part)
    }
    /// All the drawings with a linked chart.
    pub fn linked_charts(&mut self) -> Vec<(u32, Linked)> {
        self.q.refresh();
        let mut found = vec![];
        for (name, tree) in std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree))) {
            let rels = self.q.relationships(name);
            if !rels.values().any(is_ours) {
                continue;
            }
            tree.root.walk(&mut |e| {
                if let Some(id) = Some(e).filter(|e| e.is("drawing")).and_then(chart_elem).and_then(|c| c.attr("id")) {
                    found.extend(rels.get(&id).filter(|r| !r.external).map(|r| (e.id, r.target.clone())));
                }
            });
        }
        found.into_iter().filter_map(|(id, part)| Some((id, Linked { target: parts::link_of(&mut self.q, &part)?, part }))).collect()
    }
    /// The charts of those parts, as `linked_charts` says them; nothing for those that do not fit in what is `left`.
    pub fn charts_of(&mut self, v: &[(u32, Linked)], left: &mut usize) -> Vec<Option<Chart>> {
        self.q.refresh();
        let theme = self.theme();
        v.iter().map(|(_, l)| parts::chart_within(&mut self.q, &l.part, &theme, left)).collect()
    }
    /// Several charts at once, as one step. The lists of the package and the document are gone over once, and not
    /// for each one. If one cannot be, none is.
    pub fn set_charts(&mut self, sel: Selection, v: Vec<(u32, Chart, Data)>) -> R<Selection> {
        self.q.refresh();
        let before = (self.q.changes.clone(), self.with_theme);
        let r = self.place_charts(v).and_then(|v| self.point_charts(sel, v));
        if r.is_err() {
            (self.q.changes, self.with_theme) = before;
        }
        r
    }
    /// Writes them in new parts, that nobody points to yet. Returns the relationship of each one.
    fn place_charts(&mut self, v: Vec<(u32, Chart, Data)>) -> R<Vec<(u32, Chart, String)>> {
        let theme = self.theme();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let (mut names, mut types, mut coloured) = (parts::Names::default(), vec![], false);
        // By the part that the drawing is in: what it has, and the new ones.
        let mut hosts: Vec<(String, ooxml::Relationships, Vec<usize>)> = vec![];
        let mut all = Vec::with_capacity(v.len());
        for (k, (id, g, data)) in v.into_iter().enumerate() {
            let part = self.part_of_id(id).map_or(&self.part, |i| &self.others[i].name);
            let h = match hosts.iter().position(|h| h.0 == *part) {
                Some(h) => h,
                None => {
                    hosts.push((part.clone(), self.q.relationships(part), vec![]));
                    hosts.len() - 1
                }
            };
            let d = self.root(id).find(id).filter(|e| e.is("drawing"));
            let old = d.and_then(chart_elem).and_then(|c| hosts[h].1.get(&c.attr("id")?)).filter(|r| !r.external).ok_or("no se encuentra el gráfico")?.target.clone();
            // Word does not put them there.
            if g.modern.is_some() && d.and_then(data_elem).is_some_and(|x| x.child("wgp").is_some()) {
                return Err("ese tipo de gráfico no puede ir dentro de un grupo".into());
            }
            let mut free = |q: &Package, dir: &str, base: &str, ext: &str| names.free(dir, base, ext, |p| q.exists(p));
            let new = parts::put(&mut self.q, &dir, Some(&old), &g, data, &theme, &mut free).map_err(err)?;
            coloured = coloured || ooxml::chart::names_theme(&self.q.shared(&new.part).map_err(err)?);
            self.charts.extend([new.part.clone(), old]);
            types.extend(new.types);
            hosts[h].2.push(k);
            all.push((id, g, new.part, new.kind));
        }
        if coloured {
            self.needs_theme();
        }
        ooxml::parts::add_types(&mut self.q, &types).map_err(err)?;
        let mut rels = vec![String::new(); all.len()];
        for (from, _, which) in hosts {
            let new: Vec<(&str, &str)> = which.iter().map(|k| (&*all[*k].2, all[*k].3)).collect();
            for (k, id) in which.iter().zip(ooxml::parts::add_relationships(&mut self.q, &from, &new).map_err(err)?) {
                rels[*k] = id;
            }
        }
        Ok(all.into_iter().zip(rels).map(|((id, g, ..), rel)| (id, g, rel)).collect())
    }
    fn point_charts(&mut self, sel: Selection, v: Vec<(u32, Chart, String)>) -> R<Selection> {
        // By the closest paragraph that contains each one.
        let mut paragraphs: Vec<(u32, Vec<(u32, Chart, String)>)> = vec![];
        let mut at: HashMap<u32, usize> = HashMap::new();
        for x in v {
            let root = self.root(x.0);
            let c = root.path(x.0).ok_or("no se encuentra el gráfico")?;
            let p = (0..c.len()).rev().filter_map(|k| root.at_path(&c[..k])).find(|e| e.is("p")).ok_or("no se encuentra el párrafo del objeto")?.id;
            let k = *at.entry(p).or_insert(paragraphs.len());
            if k == paragraphs.len() {
                paragraphs.push((p, vec![]));
            }
            paragraphs[k].1.push(x);
        }
        for (p, v) in &paragraphs {
            // It waits for the change to be accepted.
            let struck = self.struck_drawings(*p);
            if v.iter().any(|x| struck.contains(&x.0)) {
                return Err("ese objeto está eliminado".into());
            }
        }
        self.step(sel, false, |e| {
            for (p, v) in paragraphs {
                let (pp, i, mut x) = e.place(p)?;
                for (id, g, rel) in v {
                    e.unrecorded |= e.doc.track_changes && super::changes::rev_of(&x, id).is_none_or(|r| !r.is("ins"));
                    open_alternate(&mut x, id);
                    let d = x.find_mut(id).ok_or("no se encuentra el gráfico")?;
                    e.change_drawing(d, |e, d| point_to(&mut e.tree, d, &g, &rel).ok_or_else(|| "no se encuentra el gráfico".to_string()))?;
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }
    /// The chart of a drawing to take it somewhere else: its part and its workbook.
    pub fn copy_chart(&mut self, id: u32) -> Option<(Vec<u8>, Vec<u8>)> {
        self.q.refresh();
        let part = self.chart_parts(id)?.1;
        self.chart_alone(&part)
    }
    pub(super) fn chart_alone(&mut self, part: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let xml = self.q.part(part).ok()?;
        match parts::book_of(&mut self.q, part) {
            Some(b) => Some((xml, b)),
            None => {
                let theme = self.theme();
                let g = parts::chart_of(&mut self.q, part, &theme)?;
                carry::detached(Some(&xml), &g, &theme).ok()
            }
        }
    }
    /// Writes a chart that came from somewhere else for the part `from`. Returns the id of its
    /// relationship. `None` if it is one of those that Word does not take in a group.
    pub(super) fn put_carried(&mut self, from: &str, xml: &[u8], book: &[u8]) -> R<Option<String>> {
        self.q.refresh();
        let theme = self.theme();
        let (xml, g, book) = carry::received(xml, book, &theme).ok_or("el gráfico copiado no se entiende")?;
        if g.modern.is_some() {
            return Ok(None);
        }
        self.place_chart(from, None, |q, dir, free| parts::put_xml(q, dir, None, xml, Some(book), free)).map(Some)
    }
    fn chart_in_line(&mut self, sel: Selection, data: &str, (w, h): (f32, f32), description: Option<&str>) -> R<Selection> {
        let max = self.text_width(sel.1.p).max(72.);
        let k = (max / w.max(1.)).min(1.);
        let (cx, cy) = (objects::emu(w.max(1.) * k), objects::emu(h.max(1.) * k));
        let n = self.max_docpr() + 1;
        let descr = description.filter(|d| !d.is_empty()).map(|d| format!(" descr=\"{}\"", ooxml::tree::escape(d))).unwrap_or_default();
        let called = ooxml::word("Gráfico");
        self.insert_drawing(
            sel,
            &format!("<w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"{called} {n}\"{descr}/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"{D}/main\">{data}</a:graphic></wp:inline></w:drawing>"),
        )
    }
    /// Leaves the chart as `g` says. Without a workbook, the one it had stays.
    pub fn set_chart(&mut self, sel: Selection, id: u32, g: &Chart, book: impl Into<Data>) -> R<Selection> {
        let (from, old) = self.chart_parts(id).ok_or("no se encuentra el gráfico")?;
        // Word does not put them there.
        let grouped = self.root(id).find(id).and_then(data_elem).is_some_and(|x| x.child("wgp").is_some());
        if g.modern.is_some() && grouped {
            return Err("ese tipo de gráfico no puede ir dentro de un grupo".into());
        }
        let rel = self.put_chart(&from, Some(&old), g, book)?;
        self.with_drawing(sel, id, |e, d| point_to(&mut e.tree, d, g, &rel).ok_or_else(|| "no se encuentra el gráfico".to_string()))
    }
    /// A chart of Office 2016 is written for the programs that know them, with one that looks the same
    /// for the rest. Those that have been changed, or are new, are on their own until the file is saved.
    pub(super) fn dress_modern_charts(&mut self) {
        let all = std::iter::once(&self.tree).chain(self.others.iter().filter(|p| p.dirty).map(|p| &p.tree));
        let bare: Vec<u32> = all.flat_map(|t| alone(&t.root)).collect();
        for id in bare {
            // One that cannot be is left as it is.
            let _ = self.dress(id);
        }
    }
    fn dress(&mut self, id: u32) -> Option<()> {
        let (from, part) = self.chart_parts(id)?;
        let theme = self.theme();
        let g = parts::chart_of(&mut self.q, &part, &theme)?;
        let m = g.modern.as_ref()?;
        let like = g.plain().into_owned();
        let rel = self.put_chart(&from, None, &like, Data::Same).ok()?;
        let shown = self.root(id).find(id)?.clone();
        let mut plain = self.tree.copy(&shown);
        point_to(&mut self.tree, &mut plain, &like, &rel)?;
        let both = modern::choice(&mut self.tree, m, shown, plain);
        let at = self.part_of_id(id);
        *self.elem_mut(id)? = both;
        if let Some(p) = at.and_then(|i| self.others.get_mut(i)) {
            p.dirty = true;
        }
        Some(())
    }
    /// Takes out of the package, to write it, the charts that are no longer in the document.
    /// Returns what there was, to put it back: undoing may need them. In a damaged file they
    /// stay: tidying up never stops it from being saved.
    pub(super) fn without_old_charts(&mut self) -> Option<ooxml::Changes> {
        if self.charts.is_empty() && self.arts_made.is_empty() {
            return None;
        }
        let before = self.q.changes.clone();
        if self.take_charts_out().is_err() {
            self.q.changes = before;
            return None;
        }
        Some(before)
    }
    fn take_charts_out(&mut self) -> R<()> {
        let mut live = HashSet::new();
        let trees = std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree)));
        for (name, tree) in trees {
            let rels = self.q.relationships(name);
            if !rels.values().any(is_ours) {
                continue;
            }
            let mut used = HashSet::new();
            tree.root.walk(&mut |e| {
                if e.is("chart") {
                    used.extend(e.attr("id"));
                }
            });
            live.extend(rels.iter().filter(|(i, r)| is_ours(r) && used.contains(*i)).map(|r| r.1.target.to_lowercase()));
            if rels.iter().any(|(i, r)| is_ours(r) && !used.contains(i)) {
                ooxml::parts::edit(&mut self.q, &ooxml::parts::rels_path(name), |a| {
                    a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| t.ends_with("/chart") || *t == *modern::RELATIONSHIP) && e.attr("Id").is_some_and(|i| !used.contains(&i))));
                    Ok(())
                })
                .map_err(err)?;
            }
        }
        let mut gone = parts::prune(&mut self.q, &self.charts, &live);
        gone.extend(self.take_arts_out()?);
        let types = self.q.part("[Content_Types].xml").and_then(|b| parts::without_types(&b, &gone)).map_err(err)?;
        self.q.set("[Content_Types].xml", types);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::{data, preset};

    fn sample(kind: usize) -> (Chart, Vec<u8>) {
        let g = preset::sample(kind, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let b = data::book(&data::table(&g).rows).unwrap();
        (g, b)
    }
    fn blank() -> (Editor, Selection) {
        let mut e = Editor::new(crate::blank::template().write().unwrap()).unwrap();
        let s = e.start();
        let s = e.write((s, s), "Antes ", &[]).unwrap();
        (e, s)
    }
    fn only(e: &Editor) -> u32 {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
        assert_eq!(v.len(), 1);
        v[0]
    }
    fn names(b: &[u8]) -> Vec<String> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
        let mut v: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).filter(|n| n.contains("chart") || n.contains("embed")).collect();
        v.sort();
        v
    }

    /// The link is outside the file, the look inside; updating it is a step, and breaking it brings the data in.
    #[test]
    fn linked_to_a_workbook() {
        for kind in [0, 3] {
            let (mut g, book) = sample(kind);
            link::name_book(&mut g, "a b.xlsx", "x");
            let xml = link::part(None, &g, &Default::default());
            let (mut e, s) = blank();
            for bad in ["", "http://a/b.xlsx", "file://server/b.xlsx", "file:////server/b.xlsx", "b.xlsx", "smb://a/b"] {
                assert!(e.paste_linked_chart(s, &xml, bad, (300., 200.), None).is_err(), "{bad}");
            }
            const TARGET: &str = "file:///x/a%20b.xlsx";
            let s = e.paste_linked_chart(s, &xml, TARGET, (300., 200.), None).unwrap();
            let id = only(&e);
            assert_eq!(e.linked_charts().into_iter().map(|l| (l.0, l.1.target)).collect::<Vec<_>>(), [(id, TARGET.to_string())]);
            let b = e.bytes().unwrap();
            testdir::package::check("linked chart", &b);
            assert!(!names(&b).iter().any(|n| n.contains("embed")), "{:?}", names(&b));
            let mut again = Editor::new(b).unwrap();
            assert_eq!(again.linked_charts().len(), 1);
            let other = "file:///y/c.xlsx".to_string();
            let s = e.set_charts(s, vec![(id, g.clone(), Data::Link(other.clone()))]).unwrap();
            assert_eq!(e.chart_link(id), Some(other.clone()));
            e.set_charts(s, vec![(id, g, Data::Book(book))]).unwrap();
            assert!(e.linked_charts().is_empty());
            let b = e.bytes().unwrap();
            testdir::package::check("broken link", &b);
            assert!(names(&b).iter().any(|n| n.contains("embed")) && !String::from_utf8_lossy(&b).contains("c.xlsx"));
            e.undo(false).unwrap();
            assert_eq!(e.chart_link(id), Some(other));
            e.undo(false).unwrap();
            assert_eq!(e.chart_link(id).as_deref(), Some(TARGET));
        }
    }
    /// Those of Office 2016: made, changed, turned into another and back, moved, undone and saved, with
    /// one that looks the same for the programs that do not know them.
    #[test]
    fn modern_ones_too() {
        use ooxml::chart::modern::{self, Modern};
        let part = |b: &[u8], n: &str| String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap();
        for k in 0..modern::COUNT {
            let (mut e, s) = blank();
            let (g, book) = sample(preset::COUNT + k);
            e.insert_chart(s, &g, book.clone()).unwrap();
            let b = e.bytes().unwrap();
            testdir::package::check("modern chart", &b);
            assert_eq!(names(&b), ["word/charts/_rels/chartEx1.xml.rels", "word/charts/chart1.xml", "word/charts/chartEx1.xml", "word/embeddings/Microsoft_Excel_Sheet1.xlsx"]);
            let x = part(&b, "word/document.xml");
            assert_eq!((x.matches("<mc:Choice").count(), x.matches("<mc:Fallback").count(), x.matches("<w:drawing").count()), (1, 1, 2), "{x}");
            let ex = part(&b, "word/charts/chartEx1.xml");
            assert!(ex.contains("externalData ") && ex.contains("r:id=\"rId1\""), "{ex}");
            // As it is read again.
            let mut f = Editor::new(b.clone()).unwrap();
            let id = f.doc.sections[0].blocks.iter().find_map(|x| if let Block::Paragraph(p) = x { p.chunks.iter().find_map(|c| matches!(c.content, RunContent::Object(_)).then_some(p.id)) } else { None }).unwrap();
            let id = f.object_at(TextPos { p: id, i: 6 }).unwrap();
            let (h, had) = f.chart(id).unwrap();
            assert_eq!((h.modern.as_ref(), had.as_ref()), (g.modern.as_ref(), Some(&book)), "{k}");
            // Nothing is changed: the same bytes of the document.
            assert_eq!(part(&f.bytes().unwrap(), "word/document.xml"), x);
            // Other data and a title, with one step to come back.
            let mut n = h.clone();
            n.title = Some("Nuevo".into());
            let mut t = data::table(&n);
            t.rows[1][1] = data::Value::Number(77.);
            let (other, sheet) = ooxml::chart::book::updated(had.as_deref(), &h, &data::table(&h), &t).unwrap();
            data::apply(&mut n, &t, &sheet);
            let s2 = f.set_chart((f.start(), f.start()), id, &n, Some(other.clone())).unwrap();
            f.object_size(s2, id, 200., 100.).unwrap();
            let b2 = f.bytes().unwrap();
            testdir::package::check("modern chart", &b2);
            assert_eq!(names(&b2).len(), 4, "{:?}", names(&b2));
            let id2 = f.object_at(TextPos { p: f.paragraph_of(id).unwrap(), i: 6 }).unwrap();
            assert_eq!(id2, id);
            let (m, now) = f.chart(id).unwrap();
            assert_eq!((m.title.as_deref(), m.series().next().unwrap().values[0], now), (Some("Nuevo"), Some(77.), Some(other)), "{k}");
            // As one of the usual ones, and back: its workbook goes along.
            let mut c = m.clone();
            preset::set_kind(&mut c, preset::LINES);
            f.set_chart(s2, id, &c, None).unwrap();
            let b3 = f.bytes().unwrap();
            testdir::package::check("modern chart", &b3);
            assert!(!part(&b3, "word/document.xml").contains("AlternateContent") && !names(&b3).iter().any(|n| n.contains("chartEx")), "{:?}", names(&b3));
            assert!(f.chart(id).unwrap().1.is_some());
            preset::set_kind(&mut c, preset::COUNT + k);
            f.set_chart(s2, id, &c, None).unwrap();
            assert_eq!(f.chart(id).unwrap().0.modern.as_ref().map(modern::index_of), Some(k));
            assert!(f.chart(id).unwrap().1.is_some());
            f.bytes().unwrap();
            for _ in 0..4 {
                f.undo(false).unwrap();
            }
            assert_eq!(f.chart(id).unwrap().0, h);
            assert_eq!(names(&f.bytes().unwrap()), names(&b));
            for _ in 0..4 {
                f.undo(true).unwrap();
            }
            testdir::package::check("modern chart", &f.bytes().unwrap());
            assert!(!matches!(f.chart(id).unwrap().0.modern, None | Some(Modern::Waterfall { links: false, .. })));
        }
    }
    #[test]
    fn insert_change_undo_and_save() {
        let (mut e, s) = blank();
        let (g, book) = sample(preset::COLUMNS);
        let s = e.insert_chart(s, &g, book.clone()).unwrap();
        let id = only(&e);
        assert!(e.is_chart(id));
        let (mut g, b) = e.chart(id).unwrap();
        assert_eq!((b.as_ref(), g.series().count()), (Some(&book), 3));
        let b1 = e.bytes().unwrap();
        assert_eq!(names(&b1), ["word/charts/_rels/chart1.xml.rels", "word/charts/chart1.xml", "word/embeddings/Microsoft_Excel_Sheet1.xlsx"]);

        let colors = |b: Vec<u8>| String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/charts/chart1.xml").unwrap()).unwrap();
        assert!(colors(b1).contains("schemeClr val=\"accent1\""));
        // In a document without a theme, colours by the name they have in it would be drawn black.
        let mut q = crate::blank::template();
        q.delete("word/theme/theme1.xml");
        let mut bare = Editor::new(q.write().unwrap()).unwrap();
        let start = bare.start();
        bare.insert_chart((start, start), &sample(preset::COLUMNS).0, book.clone()).unwrap();
        let x = colors(bare.bytes().unwrap());
        assert!(x.contains("srgbClr val=\"4472C4\"") && !x.contains("schemeClr"), "{x}");

        // Another kind, title and data.
        preset::set_kind(&mut g, preset::LINES);
        g.title = Some("Nuevo".into());
        g.groups[0].series[0].values[0] = Some(99.);
        let other = data::book(&data::table(&g).rows).unwrap();
        e.set_chart(s, id, &g, Some(other.clone())).unwrap();
        let now = |e: &mut Editor| {
            let id = only(e);
            e.chart(id).unwrap()
        };
        let (n, b) = now(&mut e);
        assert_eq!((n.title.as_deref(), preset::kind_of(&n), n.groups[0].series[0].values[0], b), (Some("Nuevo"), preset::LINES, Some(99.), Some(other)));
        // The version before does not stay in the file, nor its data.
        let b2 = e.bytes().unwrap();
        assert_eq!(names(&b2), ["word/charts/_rels/chart2.xml.rels", "word/charts/chart2.xml", "word/embeddings/Microsoft_Excel_Sheet2.xlsx"]);
        let mut f = Editor::new(b2.clone()).unwrap();
        assert_eq!(now(&mut f).0.title.as_deref(), Some("Nuevo"));
        assert!(!String::from_utf8_lossy(&Package::from_bytes(b2).unwrap().part("[Content_Types].xml").unwrap()).contains("chart1.xml"));
        // One step back, also after saving; and forward.
        e.undo(false).unwrap();
        assert_eq!((now(&mut e).0.title, now(&mut e).1), (None, Some(book)));
        assert_eq!(names(&e.bytes().unwrap()).len(), 3);
        e.undo(true).unwrap();
        assert_eq!(now(&mut e).0.title.as_deref(), Some("Nuevo"));
        // Without the chart nothing of it is left.
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert!(names(&e.bytes().unwrap()).is_empty());
    }
    /// Many at once are one step, wherever they are, and if one cannot be none is and nothing of them is left.
    #[test]
    fn many_at_once_or_none() {
        let (mut e, mut s) = blank();
        let (g, book) = sample(preset::LINES);
        for k in 0..12 {
            s = e.insert_chart(s, &g, book.clone()).unwrap();
            // Several in one paragraph, and others apart.
            if k % 4 == 3 {
                s = e.split(s).unwrap();
            }
        }
        let mut ids = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") { ids.push(x.id) });
        assert_eq!(ids.len(), 12);
        let mut n = g.clone();
        n.title = Some("Nuevo".into());
        let titles = |e: &mut Editor| ids.iter().filter(|i| e.chart(**i).unwrap().0.title.is_some()).count();
        let (steps, parts) = (e.done.len(), e.q.names().count());
        let all = || ids.iter().map(|i| (*i, n.clone(), Data::Same)).collect::<Vec<_>>();
        let mut bad = all();
        bad.push((u32::MAX, n.clone(), Data::Same));
        assert!(e.set_charts(s, bad).is_err());
        assert_eq!((titles(&mut e), e.done.len(), e.q.names().count()), (0, steps, parts));
        e.set_charts(s, all()).unwrap();
        assert_eq!((titles(&mut e), e.done.len()), (12, steps + 1));
        testdir::package::check("many charts", &e.bytes().unwrap());
        assert_eq!(names(&e.bytes().unwrap()).iter().filter(|n| n.starts_with("word/charts/chart")).count(), 12);
        e.undo(false).unwrap();
        assert_eq!(titles(&mut e), 0);
    }

    /// A chart copied with its paragraph has a workbook of its own as soon as one of them changes.
    #[test]
    fn a_copied_chart_says_what_its_workbook_says() {
        let mut e = Editor::blank();
        let s = e.start();
        let (g, book) = sample(preset::COLUMNS);
        let p = e.insert_chart((s, s), &g, book).unwrap().1.p;
        let c = e.copy((TextPos { p, i: 0 }, TextPos { p, i: e.len(p) })).unwrap();
        let s = e.split((e.final_(), e.final_())).unwrap();
        e.paste(s, &c).unwrap();
        let ids = |e: &Editor| {
            let mut v = vec![];
            e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
            v
        };
        let first = |e: &mut Editor| {
            ids(e).into_iter().map(|id| {
                let (g, b) = e.chart(id).unwrap();
                assert!(data::book(&data::table(&g).rows).unwrap() == b.unwrap());
                let v = g.series().next().unwrap().values[0];
                v
            }).collect::<Vec<_>>()
        };
        let was = first(&mut e);
        assert_eq!(was.len(), 2);
        let id = ids(&e)[1];
        let mut g = e.chart(id).unwrap().0;
        let mut t = data::table(&g);
        t.rows[1][1] = data::Value::Number(1234.);
        data::apply(&mut g, &t, data::SHEET);
        let s = (e.start(), e.start());
        e.set_chart(s, id, &g, Some(data::book(&t.rows).unwrap())).unwrap();
        assert_eq!(first(&mut e), [was[0], Some(1234.)]);
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(first(&mut again), [was[0], Some(1234.)]);
        e.undo(false);
        assert_eq!(first(&mut e), was);
    }
}
